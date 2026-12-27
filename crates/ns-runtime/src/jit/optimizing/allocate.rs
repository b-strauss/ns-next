//! Register allocation over the optimizing compiler's graph
//! (`docs/design/execution.md`, "One tier, an SSA graph, the macro
//! assembler"): a linear scan in the order values are defined, over the
//! positions `liveness` numbers, the kind of Maglev's straight-forward
//! allocator -- each block entered with the state its way in leaves, a
//! merge's state decided where it is first reached and every way into it
//! given the moves that bring its own state there.
//!
//! **Where a value is.** In one of `Roles::allocatable`, or in its frame
//! word. A value lives only between two frame nodes (`graph`), so no
//! register's value outlives one; within that stretch, when no register
//! is free, the value whose next use in a register is farthest goes to
//! its frame word. A value has no frame slot of its own: it is a bytecode
//! register's value, and "in its frame word" means that every bytecode
//! register bound to it holds it in its frame word -- the spill stores it
//! into each that does not -- so a later use reloads it from any of them.
//! A value bound to no register -- a tagging (`Node::FloatToTagged`), a
//! `Float` constant's tagged word, both placed at the start of their use's
//! step and reused while no frame node or leaf call comes between, a
//! constant, the receiver on its way to its `Copy` -- has no frame word to
//! go to: in a graph that holds a `Float64` it goes to a raw slot of its
//! own, a word of the raw area (`r[vm.machine.raw-area]`), and no
//! description of an interrupt point names it, since such a value lives
//! across no frame node. It may live across a poll or an allocation, at
//! which the frame stands while a collection runs: a tagged one's slot is
//! named there (`StandingValues`), and the collector reads no other word of
//! the area. A graph without a `Float64` has no raw area
//! (`allocate`), and none of those values but a constant or the receiver,
//! each used at the very next node: never chosen while a bound value is.
//! A `Copy` of a value in its frame word reloads it, so that the new
//! binding, whose frame word does not hold it yet, never stands beside a
//! value said to be in its frame word.
//!
//! **Write-backs.** Before a frame node every binding whose frame word
//! does not hold its value yet is stored (`DirtyPoint`), so that the frame
//! is the interpreter's (decision 2); a back edge's poll records the same
//! stores for its cold path alone ("A poll writes nothing back",
//! `execution.md`, "Safepoints and the depth limit"). A trap, where a guard
//! fails (`PointKind::Trap`), stores nothing: its description says which
//! machine register holds a value its frame word does not, and the exit
//! reads it there. A way into a merge stores each binding the merge does not
//! carry on. A store left out would leave a word the collector traces other
//! than the interpreter's -- an object kept alive that a `WeakArray` would show
//! gone.
//!
//! **A `Float64`** (`r[vm.machine.raw-area]`). A raw double never lies in
//! a frame word: it is in one of `Roles::float_allocatable`, or in its
//! raw slot, a word of the frame's raw area past its registers, which
//! the collector never reads. A value gets its slot the first time it is
//! stored, one no value it is live beside holds -- a phi's none a value
//! live where its merge's ways leave holds either. It is stored where its
//! register would not keep it -- before a frame node it lives past, and
//! for every register bound to it at an interrupt point, whose
//! description names it by the slot (`DirtyPoint::raw_stores`; a poll's
//! on its way out alone), but for a trap's, which names the float register
//! of one its slot does not hold -- before a leaf call that
//! clobbers its register with no survivor free, and on the way into a
//! merge, whose top finds every `Float64` in its slot; it is loaded back
//! where a node reads it. No frame word is ever stored from a float
//! register.
//!
//! **A `Float64`'s shadow** (`r[vm.machine.float-shadow]`). What a frame
//! word of a register bound to a `Float64` holds is the value's tagged
//! word, its shadow, or nothing of it: the word it was decoded from
//! (`Node::TaggedToFloat`), or the one a tagging (`Node::FloatToTagged`)
//! answered, which the tagging stores into every register bound to its
//! input (`Tagging`) and takes from such a register where one holds it.
//! A register whose binding is clean holds the shadow; one a merge gives
//! the shadow on some ways only, or a frame node keeps that holds nothing
//! of it, holds the shadow or the mark (`Word::NO_SHADOW_BITS`, stored by
//! `Move::Mark`), which a tagging and an exit test; a `Copy` copies the
//! word (`Move::CopyWord`). A loop's head counts a frame entering at its
//! poll's entry as a way in whose words hold the shadows, and a back edge
//! stores its marks before its poll (`Allocator::marks_before_poll`). So
//! a value the program has seen as a `Float` stays that `Float`: no
//! tagging and no exit boxes it a second time.
//!
//! Nothing here emits code, and no move takes a temporary but the idioms'
//! scratch register (`Spot::Scratch`) and the float scratch registers
//! (`Roles::float_scratch`), as `Roles::allocatable` requires.
use std::collections::{BTreeMap, BTreeSet};

use ns_assembler::{FloatRegister, Register};

use super::graph::{BlockId, Graph, Node, Representation, ScopeId, Standing, ValueId};
use super::liveness::{
    Binding, Intervals, Positions, Shadow, bind, brought_shadow, copied_shadow, marked_at_frame,
    poll_target, stored_shadow, word_of,
};
use super::plan::EliminatedId;
use crate::bytecode::leftovers::SortedRanges;
use crate::jit::macro_assembler::Roles;

/// Where a value is at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Location {
    Register(Register),
    /// A `Float64` in one of `Roles::float_allocatable`.
    FloatRegister(FloatRegister),
    /// A `Float64` in its raw slot, the word of the frame's raw area this
    /// many words above the stack pointer -- or, in the allocation only,
    /// the word of a value bound to no register, put there where no
    /// register is free for it.
    RawSlot(u16),
    /// A register's location in an interrupt point's metadata, never a
    /// value's: the `Float64` whose shadow the register's frame word
    /// holds, unless it holds the mark, where the value has none and is
    /// in this raw slot (`r[vm.machine.float-shadow]`).
    ShadowOrRawSlot(u16),
    /// `ShadowOrRawSlot` for a value that is in this float register, at a
    /// trap, which stores nothing on its way out.
    ShadowOrFloatRegister(FloatRegister),
    /// The frame word of every bytecode register bound to the value.
    FrameWord,
    /// A block the compile never creates, which an exit that finds it
    /// live materializes (`docs/design/execution.md`, "Inlining"): a
    /// register's location in an interrupt point's metadata, never a
    /// value's in the allocation, which holds the block's `nil` like any
    /// other value.
    EliminatedBlock(EliminatedId),
}

/// A place a move reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    Machine(Register),
    /// The idioms' scratch register (`Roles::idiom_scratch`), which breaks
    /// a cycle of moves.
    Scratch,
}

/// A place a raw copy (`Move::CopyRaw`) reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RawSpot {
    /// The raw slot this many words above the stack pointer.
    Slot(u16),
    /// The float scratch register that holds a raw slot's word while a
    /// cycle of raw copies is broken (`Roles::float_scratch`'s second; the
    /// copy itself goes through the first).
    Scratch,
}

/// One move the code at a position makes, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    /// Stores `value`, held in `from`, into `register`'s frame word.
    Store {
        value: ValueId,
        from: Register,
        register: u16,
    },
    /// Loads `value` from `register`'s frame word into `into`.
    Load {
        value: ValueId,
        register: u16,
        into: Register,
    },
    /// Copies `value` from one place to another.
    Transfer {
        value: ValueId,
        from: Spot,
        into: Spot,
    },
    /// Stores the `Float64` `value`, held in `from`, into the raw slot
    /// `slot`.
    StoreRaw {
        value: ValueId,
        from: FloatRegister,
        slot: u16,
    },
    /// Loads the `Float64` `value` from the raw slot `slot` into `into`.
    LoadRaw {
        value: ValueId,
        slot: u16,
        into: FloatRegister,
    },
    /// Copies the `Float64` `value` from one raw slot, or the raw copies'
    /// scratch, to another, through a float scratch register.
    CopyRaw {
        value: ValueId,
        from: RawSpot,
        into: RawSpot,
    },
    /// Stores `value`, bound to no register and held in `from`, into its
    /// raw slot `slot`.
    StoreWordRaw {
        value: ValueId,
        from: Register,
        slot: u16,
    },
    /// Loads `value`, bound to no register, from its raw slot `slot` into
    /// `into`.
    LoadWordRaw {
        value: ValueId,
        slot: u16,
        into: Register,
    },
    /// Copies the `Float64` `value` from one float register to another.
    TransferFloat {
        value: ValueId,
        from: FloatRegister,
        into: FloatRegister,
    },
    /// Stores the mark, which says a `Float64` has no shadow yet, into
    /// `register`'s frame word (`r[vm.machine.float-shadow]`).
    Mark { register: u16 },
    /// Copies the frame word of `from`, bound to the `Float64` `value`,
    /// into `into`'s, bound to it by a `Copy`: the value's shadow, or the
    /// shadow or the mark, through the idioms' scratch register.
    CopyWord {
        value: ValueId,
        from: u16,
        into: u16,
    },
}

/// What a tagging (`Node::FloatToTagged`) takes its input's tagged word
/// from and stores it into (`r[vm.machine.float-shadow]`): the frame word
/// of a register bound to the input that holds its shadow -- `certain`,
/// or else the shadow or the mark, a box made where it holds the mark --
/// or, where none does, a box made; and every register bound to the input
/// whose frame word does not hold the shadow for certain, which the word
/// the tagging answers goes into, so that it is the value's shadow from
/// then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tagging {
    pub(crate) source: Option<TaggingSource>,
    pub(crate) stores: Vec<u16>,
}

/// The frame word a tagging takes its input's shadow from (`Tagging`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaggingSource {
    pub(crate) register: u16,
    pub(crate) certain: bool,
}

/// What the word of a `Float64` for the blocks alone
/// (`Node::FloatForBlocks`) is taken from and stored into: where the frame
/// made such a block, the first of `sources` that holds the shadow, a box
/// made where none does, and into every register of `stores`, those bound to
/// the input whose word does not hold the shadow for certain, so that a
/// later tagging finds the same `Float`; and where the frame made none, the
/// mark into each of `marks`, those of `stores` that held nothing of the
/// shadow, so that all hold the shadow or the mark either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForBlocks {
    /// Each a register whose frame word the collector keeps current in a
    /// frame that made the block, whichever of the node's scopes did; one
    /// alone where it holds the shadow for certain.
    pub(crate) sources: Vec<TaggingSource>,
    pub(crate) stores: Vec<u16>,
    pub(crate) marks: Vec<u16>,
}

/// The state a block is entered with, which every way into it brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// The values in machine registers.
    pub(crate) machine: Vec<(Register, ValueId)>,
    /// What each bytecode register is bound to, and whether its frame
    /// word holds it.
    pub(crate) bindings: Vec<Binding>,
    /// The `Float64`s in float registers.
    pub(crate) floats: Vec<(FloatRegister, ValueId)>,
    /// The values their raw slots hold: `Float64`s, and values bound to no
    /// register.
    pub(crate) in_slot: Vec<ValueId>,
}

/// Which interrupt point a `DirtyPoint` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointKind {
    /// The frame node at this index of the block's nodes.
    Frame { node: usize },
    /// The poll of the block's back edge.
    Poll,
    /// A trap: the failure of the integer fast path at this index of
    /// the block's nodes, or, for `None`, of the block's end
    /// (`Graph::end_trap`). It writes nothing back: the exit reads every
    /// value where the trap left it, in a machine register as well.
    Trap { node: Option<usize> },
}

/// Where an interrupt point finds the double of a `Float64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DoubleAt {
    /// In its raw slot.
    Slot(u16),
    /// In a float register, at a trap alone, whose exit reads it there.
    Register(FloatRegister),
}

/// What an interrupt point's frame words do not hold: every binding whose
/// frame word does not hold its value there. A frame node and a poll
/// store it before the point; a trap stores nothing, and its description
/// says in which register the value is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DirtyPoint {
    pub(crate) position: u32,
    pub(crate) block: BlockId,
    pub(crate) kind: PointKind,
    /// Each register whose word does not hold its value, the value and
    /// where it is.
    pub(crate) stores: Vec<(u16, ValueId, Location)>,
    /// Each `Float64` to store into its raw slot there: the value, the
    /// float register it is in and its slot. A frame node's are stored
    /// before it, a poll's on its way out alone, and a trap has none.
    pub(crate) raw_stores: Vec<(ValueId, FloatRegister, u16)>,
    /// Each register bound to a `Float64` whose frame word does not hold
    /// its shadow for certain there, its value, where the double is, and
    /// whether the word holds the shadow or the mark: what the metadata
    /// describes as that place, or as its shadow unless the word holds the
    /// mark. One value is in one place, however many registers it is
    /// bound to.
    pub(crate) raw_registers: Vec<(u16, ValueId, DoubleAt, bool)>,
}

impl DirtyPoint {
    /// The registers whose values the point leaves where they are: a
    /// trap's, every other point storing them into their frame words.
    pub(crate) fn left_in_registers(&self) -> &[(u16, ValueId, Location)] {
        match self.kind {
            PointKind::Trap { .. } => &self.stores,
            PointKind::Frame { .. } | PointKind::Poll => &[],
        }
    }
}

/// Where every value is at every position, and the moves and stores the
/// code makes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Allocation {
    pub(crate) positions: Positions,
    /// For each value, where it is from each of these positions on, in
    /// ascending order: its definition, each block it enters, each move.
    pub(crate) location_at: Vec<Vec<(u32, Location)>>,
    /// Each interrupt point's write-back, in the order of the positions.
    pub(crate) dirty_at: Vec<DirtyPoint>,
    /// The moves at each position: at a use position before the node or
    /// the end reads its operands, at a node's definition position after
    /// it, at an end's definition position on the way into the successor.
    pub(crate) moves: BTreeMap<u32, Vec<Move>>,
    /// Each block's entry state, `None` for a block not in the order.
    pub(crate) entries: Vec<Option<Entry>>,
    pub(crate) allocatable: &'static [Register],
    pub(crate) survive_leaf_calls: usize,
    pub(crate) float_allocatable: &'static [FloatRegister],
    /// How many of `float_allocatable`, its last, survive a leaf call.
    pub(crate) float_survive_leaf_calls: usize,
    /// Each `Float64`'s raw slot, and each raw slot of a value bound to no
    /// register (`Location::RawSlot`), by its id, `None` for a value never
    /// stored.
    pub(crate) raw_slot_of: Vec<Option<u16>>,
    /// The raw area's size in words: one past the highest slot.
    pub(crate) raw_slots: u16,
    /// Each back edge's poll, by its position: every value live there, as
    /// a frame going back into the code at the poll after its safepoint
    /// finds it again (`emit`'s poll entry).
    pub(crate) poll_values: BTreeMap<u32, Vec<PolledValue>>,
    /// Each tagging's source and stores, by its node's use position.
    pub(crate) taggings: BTreeMap<u32, Tagging>,
    /// Each `Node::FloatForBlocks`'s registers, by its use position.
    pub(crate) for_blocks: BTreeMap<u32, ForBlocks>,
    /// What the code past each trap and each poll reads, by its position:
    /// where a frame that stands there keeps it (`StandingValues`).
    pub(crate) standing_at: BTreeMap<u32, StandingValues>,
    ranges: Vec<Vec<(u32, u32)>>,
}

/// A value live at a back edge's poll: the machine register it is in, if
/// it is in one -- for a `Float64`, the float register and the raw slot
/// that hold it, either or both -- every bytecode register bound to it --
/// each of whose frame words holds it once the poll's write-back stored
/// the dirty ones, a `Float64`'s once the exit boxed it there -- and of
/// those the ones whose frame words the code after the poll takes to hold
/// it, which it may read it back from; and whether the code past the poll
/// reads it at all: it is live into the loop's head, or the input of a
/// phi there that is, rather than live only for the stores of its dirty
/// bindings, the poll's on its way out and the merge's on its way in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PolledValue {
    pub(crate) value: ValueId,
    pub(crate) machine: Option<Register>,
    pub(crate) float: Option<FloatRegister>,
    pub(crate) slot: Option<u16>,
    pub(crate) bound: Vec<u16>,
    pub(crate) clean: Vec<u16>,
    /// For a `Float64`, the registers bound to it whose frame words hold
    /// its shadow, or the shadow or the mark, at the poll: those whose
    /// words the code past it takes for its shadow.
    pub(crate) shadowed: Vec<u16>,
    pub(crate) read_on: bool,
}

/// Where the tagged words lie that the code at a poll or a trap goes on
/// reading, for a frame that stands there while a collection runs: found
/// with one look at each machine register, binding and raw slot. A
/// `Float64`'s bits, in a float register or a raw slot, are none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StandingValues {
    /// The machine registers that hold one, a bit a register's number.
    pub(crate) registers: u32,
    /// The bytecode registers whose frame words the code takes to hold a
    /// live value, or a live `Float64`'s shadow or its mark, ascending.
    pub(crate) words: Vec<u16>,
    /// The raw slots of the values bound to no register.
    pub(crate) raw_slots: Vec<u16>,
    /// The bytecode registers whose values a trap leaves in machine
    /// registers (`DirtyPoint::left_in_registers`), ascending: their frame
    /// words hold whatever lay there before. None at a poll, which stores
    /// them on its way out.
    #[cfg(debug_assertions)]
    pub(crate) unwritten: Vec<u16>,
}

/// The allocatable registers that hold a value live at each position,
/// where the code emitted for it runs, which a debug build holds against
/// a temporary
/// (`MacroAssembler::hold_values`): `Allocation::held_registers`.
#[cfg(debug_assertions)]
pub(crate) struct HeldRegisters {
    /// Where each position's registers begin in `registers`, and one past
    /// the last position's end.
    starts: Vec<usize>,
    registers: Vec<Register>,
    /// Where each position's float registers begin in `floats`, and one
    /// past the last position's end.
    float_starts: Vec<usize>,
    floats: Vec<FloatRegister>,
    /// At each position, the first value live there that no record
    /// places yet, which `Allocation::location_of` refuses.
    unplaced: Vec<Option<ValueId>>,
}

#[cfg(debug_assertions)]
impl HeldRegisters {
    /// The registers holding a value live at `position`, in the order of
    /// the values; none past every value's last range.
    pub(crate) fn held_at(&self, position: u32) -> &[Register] {
        let index = usize::try_from(position).expect("internal: a position fits a usize");
        let Some(unplaced) = self.unplaced.get(index) else {
            return &[];
        };
        if let Some(value) = unplaced {
            panic!("internal: {value:?} is not placed at {position}");
        }
        &self.registers[self.starts[index]..self.starts[index + 1]]
    }

    /// The float registers holding a `Float64` live at `position`; none
    /// past every value's last range.
    pub(crate) fn floats_held_at(&self, position: u32) -> &[FloatRegister] {
        let index = usize::try_from(position).expect("internal: a position fits a usize");
        if index + 1 >= self.float_starts.len() {
            return &[];
        }
        &self.floats[self.float_starts[index]..self.float_starts[index + 1]]
    }
}

impl Allocation {
    /// Where `value`, live at `position`, is there.
    pub(crate) fn location_of(&self, value: ValueId, position: u32) -> Location {
        let records = &self.location_at[value.index()];
        let before = records.partition_point(|(from, _)| *from <= position);
        assert!(
            before > 0,
            "internal: {value:?} is not placed at {position}"
        );
        records[before - 1].1
    }

    /// The machine register that holds `value` at `position`, if one does:
    /// none past the value's last range, where another value may be in the
    /// register it was in, so that a frame node's read of a value its frame
    /// word holds asks here before it reads the register instead.
    pub(crate) fn register_holding(&self, value: ValueId, position: u32) -> Option<Register> {
        let live = self.ranges[value.index()]
            .iter()
            .any(|(start, end)| *start <= position && position < *end);
        match live.then(|| self.location_of(value, position)) {
            Some(Location::Register(register)) => Some(register),
            _ => None,
        }
    }

    /// How many values live at `position` are in their frame words.
    #[cfg(test)]
    pub(crate) fn in_frame_word_at(&self, position: u32) -> usize {
        (0..self.location_at.len())
            .map(|index| ValueId(u32::try_from(index).expect("internal: a value id fits a u32")))
            .filter(|value| {
                let ranges = &self.ranges[value.index()];
                ranges
                    .iter()
                    .any(|(start, end)| *start <= position && position < *end)
                    && self.location_of(*value, position) == Location::FrameWord
            })
            .count()
    }

    /// The allocatable registers that hold a value live at each position,
    /// by position, those of each in the order of the values: each value
    /// asked at every position of its ranges (`Allocation::location_of`).
    /// The oracle of `held_registers`, which answers the same in one sweep.
    #[cfg(test)]
    pub(crate) fn registers_held_by_position(&self) -> BTreeMap<u32, Vec<Register>> {
        let mut held: BTreeMap<u32, Vec<Register>> = BTreeMap::new();
        for (index, ranges) in self.ranges.iter().enumerate() {
            let value = ValueId(u32::try_from(index).expect("internal: a value id fits a u32"));
            let live: std::collections::BTreeSet<u32> = ranges
                .iter()
                .flat_map(|(start, end)| *start..*end)
                .collect();
            for position in live {
                match self.location_of(value, position) {
                    Location::Register(register) => {
                        held.entry(position).or_default().push(register);
                    }
                    Location::FrameWord
                    | Location::EliminatedBlock(_)
                    | Location::FloatRegister(_)
                    | Location::RawSlot(_)
                    | Location::ShadowOrRawSlot(_)
                    | Location::ShadowOrFloatRegister(_) => {}
                }
            }
        }
        held
    }

    /// The registers held at every position (`HeldRegisters::held_at`), found
    /// in one sweep over the positions: the emitter asks at every node,
    /// and asking each value at each would take the square of the body.
    #[cfg(debug_assertions)]
    pub(crate) fn held_registers(&self) -> HeldRegisters {
        let span = self
            .ranges
            .iter()
            .flatten()
            .map(|(_, end)| *end)
            .max()
            .unwrap_or(0);
        let span = usize::try_from(span).expect("internal: a position fits a usize");
        // What changes at each position: a value's range ends or starts
        // there, or a record places the value anew.
        let mut ending: Vec<Vec<ValueId>> = vec![Vec::new(); span];
        let mut starting: Vec<Vec<ValueId>> = vec![Vec::new(); span];
        let mut placing: Vec<Vec<(ValueId, Location)>> = vec![Vec::new(); span];
        for (index, (ranges, records)) in self.ranges.iter().zip(&self.location_at).enumerate() {
            let value = ValueId(u32::try_from(index).expect("internal: a value id fits a u32"));
            for (start, end) in ranges {
                if let Some(starting) = starting.get_mut(*start as usize) {
                    starting.push(value);
                }
                if let Some(ending) = ending.get_mut(*end as usize) {
                    ending.push(value);
                }
            }
            debug_assert!(
                records.windows(2).all(|pair| pair[0].0 <= pair[1].0),
                "internal: {value:?}'s places ascend"
            );
            for (from, location) in records {
                if let Some(placing) = placing.get_mut(*from as usize) {
                    placing.push((value, *location));
                }
            }
        }
        let value_count = self.location_at.len();
        // How many of each value's ranges hold the position: a value is
        // live where any does.
        let mut live = vec![0i32; value_count];
        let mut place: Vec<Option<Location>> = vec![None; value_count];
        // The live values in a register, and those placed nowhere yet,
        // by their ids, so that each position answers in the values' order.
        let mut in_register: BTreeMap<ValueId, Register> = BTreeMap::new();
        let mut in_float_register: BTreeMap<ValueId, FloatRegister> = BTreeMap::new();
        let mut unplaced: std::collections::BTreeSet<ValueId> = std::collections::BTreeSet::new();
        let mut held = HeldRegisters {
            starts: Vec::with_capacity(span + 1),
            registers: Vec::new(),
            float_starts: Vec::with_capacity(span + 1),
            floats: Vec::new(),
            unplaced: Vec::with_capacity(span),
        };
        let mut touched: Vec<ValueId> = Vec::new();
        for position in 0..span {
            for value in &ending[position] {
                live[value.index()] -= 1;
                touched.push(*value);
            }
            for value in &starting[position] {
                live[value.index()] += 1;
                touched.push(*value);
            }
            for (value, location) in &placing[position] {
                place[value.index()] = Some(*location);
                touched.push(*value);
            }
            for value in touched.drain(..) {
                in_register.remove(&value);
                in_float_register.remove(&value);
                unplaced.remove(&value);
                if live[value.index()] > 0 {
                    match place[value.index()] {
                        Some(Location::Register(register)) => {
                            in_register.insert(value, register);
                        }
                        Some(Location::FloatRegister(register)) => {
                            in_float_register.insert(value, register);
                        }
                        Some(
                            Location::FrameWord
                            | Location::EliminatedBlock(_)
                            | Location::RawSlot(_)
                            | Location::ShadowOrRawSlot(_)
                            | Location::ShadowOrFloatRegister(_),
                        ) => {}
                        None => {
                            unplaced.insert(value);
                        }
                    }
                }
            }
            held.starts.push(held.registers.len());
            held.registers.extend(in_register.values().copied());
            held.float_starts.push(held.floats.len());
            held.floats.extend(in_float_register.values().copied());
            held.unplaced.push(unplaced.first().copied());
        }
        held.starts.push(held.registers.len());
        held.float_starts.push(held.floats.len());
        held
    }

    /// The moves at `position`.
    pub(crate) fn moves_at(&self, position: u32) -> &[Move] {
        self.moves.get(&position).map_or(&[], Vec::as_slice)
    }
}

/// The allocation of `graph`'s values to `roles.allocatable` over
/// `intervals`. Every value is placed; none fails to be.
///
/// A graph without a `Float64` is allocated over no float register, by
/// an allocator instantiated without the float register class
/// (`Allocator`'s `FLOATS`), so that no position asks after a `Float64`,
/// a raw slot or a shadow: a copy computing no `Float` pays nothing for
/// them (`docs/design/execution.md`, "What unboxed floats moved").
pub(crate) fn allocate(graph: &Graph, intervals: &Intervals, roles: &Roles) -> Allocation {
    if graph.holds_float64() {
        allocate_with::<true>(graph, intervals, roles)
    } else {
        allocate_with::<false>(graph, intervals, roles)
    }
}

/// `allocate` by an allocator that knows the float register class, or
/// knows that the graph holds no `Float64` (`FLOATS`).
fn allocate_with<const FLOATS: bool>(
    graph: &Graph,
    intervals: &Intervals,
    roles: &Roles,
) -> Allocation {
    debug_assert!(
        FLOATS
            || graph
                .values
                .iter()
                .all(|value| value.representation != Representation::Float64),
        "internal: a graph holding a Float64 is allocated over no float register"
    );
    let (float_allocatable, float_survivors) = if FLOATS {
        (roles.float_allocatable, roles.float_survive_leaf_calls)
    } else {
        (&[][..], 0)
    };
    let mut allocator = Allocator::<FLOATS> {
        graph,
        intervals,
        allocatable: roles.allocatable,
        survivors: roles.survive_leaf_calls,
        float_allocatable,
        float_survivors,
        slot_users: Vec::new(),
        state: State::empty(
            roles.allocatable.len(),
            float_allocatable.len(),
            intervals.register_count,
        ),
        exits: BTreeMap::new(),
        allocation: Allocation {
            positions: intervals.positions.clone(),
            location_at: vec![Vec::new(); graph.values.len()],
            dirty_at: Vec::new(),
            moves: BTreeMap::new(),
            entries: vec![None; graph.blocks.len()],
            allocatable: roles.allocatable,
            survive_leaf_calls: roles.survive_leaf_calls,
            float_allocatable,
            float_survive_leaf_calls: float_survivors,
            raw_slot_of: vec![None; graph.values.len()],
            raw_slots: 0,
            poll_values: BTreeMap::new(),
            taggings: BTreeMap::new(),
            for_blocks: BTreeMap::new(),
            standing_at: BTreeMap::new(),
            ranges: intervals.ranges.clone(),
        },
    };
    for block in &intervals.positions.order {
        allocator.block(*block);
    }
    debug_assert!(
        allocator.exits.is_empty(),
        "internal: every way into a block was taken"
    );
    let used = u16::try_from(allocator.slot_users.len())
        .expect("internal: a raw area's slots are counted in 16 bits");
    allocator.allocation.raw_slots = used;
    allocator.allocation
}

/// Empties each of `slots` whose value is dead at `position`: a loop of
/// its own for each register class, so that the general registers' loop
/// stays as tight as it is where a graph has no float register.
fn free_dead_slots(slots: &mut [Option<ValueId>], intervals: &Intervals, position: u32) {
    for slot in slots {
        if slot.is_some_and(|value| !intervals.live_at(value, position)) {
            *slot = None;
        }
    }
}

/// What the code holds at a position.
#[derive(Debug, Clone)]
struct State {
    /// The value in each allocatable register, by its index.
    machine: Vec<Option<ValueId>>,
    /// The `Float64` in each of `Roles::float_allocatable`, by its index.
    floats: Vec<Option<ValueId>>,
    /// The values whose raw slots hold them: `Float64`s, and values bound
    /// to no register.
    in_slot: BTreeSet<ValueId>,
    /// Where each placed value is.
    placed: BTreeMap<ValueId, Location>,
    bindings: Vec<Binding>,
}

impl State {
    fn empty(registers: usize, float_registers: usize, register_count: usize) -> State {
        State {
            machine: vec![None; registers],
            floats: vec![None; float_registers],
            in_slot: BTreeSet::new(),
            placed: BTreeMap::new(),
            bindings: vec![Binding::FRAME_WORD; register_count],
        }
    }

    /// Whether every bytecode register bound to `value` holds it in its
    /// frame word, and one is.
    fn backed(&self, value: ValueId) -> bool {
        let mut bound = self
            .bindings
            .iter()
            .filter(|binding| binding.value == Some(value))
            .peekable();
        bound.peek().is_some() && bound.all(|binding| binding.clean)
    }

    /// A bytecode register whose frame word holds `value`.
    fn frame_word_of(&self, value: ValueId) -> u16 {
        let register = self
            .bindings
            .iter()
            .position(|binding| *binding == Binding::clean(value))
            .expect("internal: a value in its frame word is a register's");
        u16::try_from(register).expect("internal: a register number fits a u16")
    }
}

/// The linear scan's state. `FLOATS` says whether the graph holds a
/// `Float64`: instantiated without, the allocator never asks a value's
/// representation and runs no float register's, raw slot's or shadow's
/// bookkeeping.
struct Allocator<'graph, const FLOATS: bool> {
    graph: &'graph Graph,
    intervals: &'graph Intervals,
    allocatable: &'static [Register],
    survivors: usize,
    float_allocatable: &'static [FloatRegister],
    /// How many of `float_allocatable`'s last registers a leaf call keeps.
    float_survivors: usize,
    /// The positions over which each raw slot is taken, by the slot: the
    /// `interference` of every value given it, found once a value.
    slot_users: Vec<Vec<(u32, u32)>>,
    state: State,
    /// The state each way into a block not yet entered leaves with, by
    /// the way's block and the block entered.
    exits: BTreeMap<(BlockId, BlockId), State>,
    allocation: Allocation,
}

impl<const FLOATS: bool> Allocator<'_, FLOATS> {
    fn positions(&self) -> &Positions {
        &self.intervals.positions
    }

    /// Whether `value` is a `Float64`, answered without a look where the
    /// graph holds none.
    fn is_float(&self, value: ValueId) -> bool {
        FLOATS && self.graph.is_float(value)
    }

    fn record(&mut self, value: ValueId, position: u32, location: Location) {
        self.allocation.location_at[value.index()].push((position, location));
    }

    fn push_moves(&mut self, position: u32, moves: Vec<Move>) {
        if !moves.is_empty() {
            self.allocation
                .moves
                .entry(position)
                .or_default()
                .extend(moves);
        }
    }

    fn block(&mut self, block: BlockId) {
        self.enter(block);
        let node_count = self.graph.block(block).nodes.len();
        for index in 0..node_count {
            self.node(block, index);
        }
        self.end(block);
    }

    fn enter(&mut self, block: BlockId) {
        let entry = self.positions().entry(block);
        let predecessors = &self.graph.block(block).predecessors;
        if block.index() == 0 {
            assert!(
                predecessors.is_empty(),
                "internal: the entry block has no way in"
            );
            self.state = State::empty(
                self.allocatable.len(),
                self.float_allocatable.len(),
                self.intervals.register_count,
            );
        } else if predecessors.len() == 1 {
            let mut state = self
                .exits
                .remove(&(predecessors[0], block))
                .expect("internal: a block's one way in comes before it");
            let intervals = self.intervals;
            free_dead_slots(&mut state.machine, intervals, entry);
            free_dead_slots(&mut state.floats, intervals, entry);
            state
                .placed
                .retain(|value, _| intervals.live_at(*value, entry));
            if !state.in_slot.is_empty() {
                state
                    .in_slot
                    .retain(|value| intervals.live_at(*value, entry));
            }
            self.state = state;
        } else {
            self.merge(block);
        }
        let placed: Vec<(ValueId, Location)> = self
            .state
            .placed
            .iter()
            .map(|(value, location)| (*value, *location))
            .collect();
        for (value, location) in placed {
            self.record(value, entry, location);
        }
        self.allocation.entries[block.index()] = Some(self.entry_of_state());
    }

    /// Decides the state at the top of `merge`, reached first now, from
    /// the ways in already taken, and gives each of them its moves.
    fn merge(&mut self, merge: BlockId) {
        let graph = self.graph;
        let intervals = self.intervals;
        let entry = self.positions().entry(merge);
        let block = graph.block(merge);
        let taken: Vec<(usize, BlockId)> = block
            .predecessors
            .iter()
            .enumerate()
            .filter(|(_, predecessor)| self.exits.contains_key(&(**predecessor, merge)))
            .map(|(way, predecessor)| (way, *predecessor))
            .collect();
        let (first_way, first) = *taken
            .first()
            .expect("internal: a merge is reached after a way into it");
        let first_state = &self.exits[&(first, merge)];
        // A value live at the merge's top and the value a way brings it.
        type Brought = (ValueId, ValueId);
        // Each value live at the top, with the value the first way in
        // brings for it.
        let (floats, mut live): (Vec<Brought>, Vec<Brought>) = block
            .phis
            .iter()
            .map(|phi| (phi.value, phi.inputs[first_way]))
            .chain(
                intervals.live_in[merge.index()]
                    .iter()
                    .filter(|value| intervals.live_at(**value, entry))
                    .map(|value| (*value, *value)),
            )
            .partition(|(value, _)| self.is_float(*value));
        live.sort_by_key(|(value, _)| intervals.next_register_use(*value, entry));
        let capacity = self.allocatable.len();
        let mut machine: Vec<Option<ValueId>> = vec![None; capacity];
        let mut placed = BTreeMap::new();
        // The values used soonest take the registers, each where the first
        // way in has it if that one is free.
        let (registered, rest) = live.split_at(live.len().min(capacity));
        let mut unplaced = Vec::new();
        for (value, brought) in registered {
            let preferred = match first_state.placed.get(brought) {
                Some(Location::Register(register)) => self
                    .allocatable
                    .iter()
                    .position(|each| each == register)
                    .filter(|index| machine[*index].is_none()),
                _ => None,
            };
            match preferred {
                Some(index) => {
                    machine[index] = Some(*value);
                    placed.insert(*value, Location::Register(self.allocatable[index]));
                }
                None => unplaced.push(*value),
            }
        }
        for value in unplaced {
            let index = machine
                .iter()
                .position(Option::is_none)
                .expect("internal: as many registers as values to place");
            machine[index] = Some(value);
            placed.insert(value, Location::Register(self.allocatable[index]));
        }
        let mut bindings = intervals.entry_bindings[merge.index()]
            .clone()
            .expect("internal: a merge in the order has its bindings");
        let mut in_slot = BTreeSet::new();
        for (value, _) in rest {
            let mut bound = false;
            for binding in &mut bindings {
                if binding.value == Some(*value) {
                    binding.clean = true;
                    bound = true;
                }
            }
            if bound {
                placed.insert(*value, Location::FrameWord);
                continue;
            }
            // A value bound to no register -- a tagging made before the
            // merge and read past it -- has no frame word to enter in.
            assert!(
                FLOATS,
                "internal: a value live at a merge is a register's there"
            );
            let slot = self.slot_for(*value);
            placed.insert(*value, Location::RawSlot(slot));
            in_slot.insert(*value);
        }
        // Every `Float64` enters a merge in its raw slot, where each way in
        // leaves it.
        for (value, _) in floats {
            let slot = self.slot_for(value);
            placed.insert(value, Location::RawSlot(slot));
            in_slot.insert(value);
        }
        self.state = State {
            machine,
            floats: vec![None; self.float_allocatable.len()],
            in_slot,
            placed,
            bindings,
        };
        // Recorded now, so that the ways in see it.
        self.allocation.entries[merge.index()] = Some(self.entry_of_state());
        for (_, predecessor) in taken {
            assert!(
                graph.block(predecessor).successors().len() == 1,
                "internal: a way into a merge leaves a block with that way alone"
            );
            let exit = self
                .exits
                .remove(&(predecessor, merge))
                .expect("internal: a way taken");
            let moves = self.edge_moves(predecessor, merge, exit);
            let position = self.positions().end_definition(predecessor);
            self.push_moves(position, moves);
        }
    }

    /// The moves that bring `exit`, the state `predecessor` leaves with,
    /// to the state `merge` is entered with: each binding the merge
    /// assumes in its frame word stored or marked, each value into the
    /// register it enters in, and each value the merge holds in a raw slot
    /// into its slot -- all of them one parallel move (`parallel`), since
    /// a loop phi's old value, which its slot or register holds on the back
    /// edge, may be another phi's input there.
    fn edge_moves(&self, predecessor: BlockId, merge: BlockId, mut exit: State) -> Vec<Move> {
        let block = self.graph.block(merge);
        let way = block
            .predecessors
            .iter()
            .position(|each| *each == predecessor)
            .expect("internal: a way into the merge");
        let brought = |value: ValueId| {
            block
                .phis
                .iter()
                .find(|phi| phi.value == value)
                .map_or(value, |phi| phi.inputs[way])
        };
        let entry = self.allocation.entries[merge.index()]
            .as_ref()
            .expect("internal: the merge's state is decided");
        let mut moves = Vec::new();
        for (register, assumed) in entry.bindings.iter().enumerate() {
            let held = &mut exit.bindings[register];
            // A `Float64`'s binding: a way that brings nothing of its
            // shadow stores the mark where the merge takes the word for
            // the shadow or the mark (`liveness::join`).
            if let Some(merged) = assumed.value
                && self.is_float(merged)
            {
                let way_holds = brought_shadow(self.graph, *held, brought(merged));
                if assumed.clean {
                    assert!(
                        way_holds == Shadow::Holds,
                        "internal: a merge holds the shadow of a Float64 every way in holds it of"
                    );
                } else if assumed.shadow_or_mark && way_holds == Shadow::None {
                    // A back edge's marks are stored before its poll
                    // (`marks_before_poll`), where a frame switching in
                    // has not yet written its word: the edge brings each
                    // `Float64` the head takes the shadow or the mark of
                    // bound to the very value, never to another of its
                    // word, so none is left to store here, past the poll.
                    assert!(
                        poll_target(self.graph, predecessor) != Some(merge),
                        "internal: a back edge brings a Float64 its poll left unmarked"
                    );
                    moves.push(Move::Mark {
                        register: u16::try_from(register)
                            .expect("internal: a register number fits a u16"),
                    });
                }
                continue;
            }
            if assumed.clean && !held.clean {
                let value = held
                    .value
                    .expect("internal: a binding not in its frame word has a value");
                assert!(
                    !self.is_float(value),
                    "internal: a merge carries on every binding of a Float64 its way in brings"
                );
                let Some(Location::Register(from)) = exit.placed.get(&value) else {
                    panic!("internal: a value not in its frame word is in a register");
                };
                moves.push(Move::Store {
                    value,
                    from: *from,
                    register: u16::try_from(register)
                        .expect("internal: a register number fits a u16"),
                });
                held.clean = true;
            }
        }
        for (into, value) in &entry.machine {
            let value = brought(*value);
            match exit.placed.get(&value) {
                Some(Location::Register(from)) => {
                    if from != into {
                        moves.push(Move::Transfer {
                            value,
                            from: Spot::Machine(*from),
                            into: Spot::Machine(*into),
                        });
                    }
                }
                Some(Location::FrameWord) => moves.push(Move::Load {
                    value,
                    register: exit.frame_word_of(value),
                    into: *into,
                }),
                Some(Location::RawSlot(slot)) if !self.is_float(value) => {
                    moves.push(Move::LoadWordRaw {
                        value,
                        slot: *slot,
                        into: *into,
                    });
                }
                Some(
                    Location::EliminatedBlock(_)
                    | Location::FloatRegister(_)
                    | Location::RawSlot(_)
                    | Location::ShadowOrRawSlot(_)
                    | Location::ShadowOrFloatRegister(_),
                )
                | None => {
                    panic!("internal: a value live into a merge is placed on every way in")
                }
            }
        }
        // Every value the merge holds in a raw slot into it: every
        // `Float64`, and a value bound to no register no register was left
        // for. A graph allocated over no float register has neither.
        for value in &entry.in_slot {
            let into = self.allocation.raw_slot_of[value.index()]
                .expect("internal: a merge's raw slots are given");
            let source = brought(*value);
            let kept = source == *value && exit.in_slot.contains(&source);
            match exit.placed.get(&source) {
                Some(Location::FloatRegister(from)) => {
                    if !kept {
                        moves.push(Move::StoreRaw {
                            value: source,
                            from: *from,
                            slot: into,
                        });
                    }
                }
                Some(Location::Register(from)) if !self.is_float(source) => {
                    if !kept {
                        moves.push(Move::StoreWordRaw {
                            value: source,
                            from: *from,
                            slot: into,
                        });
                    }
                }
                Some(Location::RawSlot(from)) => {
                    if *from != into {
                        assert!(
                            self.is_float(source),
                            "internal: a value bound to no register keeps its one raw slot"
                        );
                        moves.push(Move::CopyRaw {
                            value: source,
                            from: RawSpot::Slot(*from),
                            into: RawSpot::Slot(into),
                        });
                    }
                }
                _ => panic!("internal: a value live into a merge is placed on every way in"),
            }
        }
        parallel(moves)
    }

    /// Frees every register whose value is dead at `position`.
    fn free_dead(&mut self, position: u32) {
        let intervals = self.intervals;
        free_dead_slots(&mut self.state.machine, intervals, position);
        free_dead_slots(&mut self.state.floats, intervals, position);
        self.state
            .placed
            .retain(|value, _| intervals.live_at(*value, position));
        if !self.state.in_slot.is_empty() {
            self.state
                .in_slot
                .retain(|value| intervals.live_at(*value, position));
        }
    }

    /// A register for a value at `free_at`: one empty or whose value is
    /// dead there, or else the one whose value is next used in a register
    /// farthest from `position`, that value spilled there -- to its frame
    /// word, or, bound to no register, to its raw slot. `protected` keeps
    /// its values where they are.
    fn take_register(
        &mut self,
        free_at: u32,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) -> usize {
        let intervals = self.intervals;
        if let Some(index) = self
            .state
            .machine
            .iter()
            .position(|slot| slot.is_none_or(|value| !intervals.live_at(value, free_at)))
        {
            return index;
        }
        let victim = (0..self.state.machine.len())
            .filter(|index| {
                let value = self.state.machine[*index].expect("internal: every register is taken");
                !protected.contains(&value)
                    && (FLOATS
                        || self
                            .state
                            .bindings
                            .iter()
                            .any(|binding| binding.value == Some(value)))
            })
            .max_by_key(|index| {
                let value = self.state.machine[*index].expect("internal: every register is taken");
                intervals.next_register_use(value, position)
            })
            .expect("internal: a register holds a value that may go to its frame word");
        self.spill(victim, position, moves);
        victim
    }

    /// Sends the value in the register at `index` to its frame word,
    /// storing it into every register bound to it that does not hold it --
    /// or, bound to none, to its raw slot.
    fn spill(&mut self, index: usize, position: u32, moves: &mut Vec<Move>) {
        let value = self.state.machine[index]
            .take()
            .expect("internal: a spilled register holds a value");
        let from = self.allocatable[index];
        let location = if self
            .state
            .bindings
            .iter()
            .any(|binding| binding.value == Some(value))
        {
            self.make_backed(value, from, moves);
            Location::FrameWord
        } else {
            Location::RawSlot(self.store_word_raw(value, from, moves))
        };
        self.state.placed.insert(value, location);
        self.record(value, position, location);
    }

    /// Stores `value`, bound to no register and held in `from`, into its
    /// raw slot, unless the slot holds it already, and answers the slot.
    fn store_word_raw(&mut self, value: ValueId, from: Register, moves: &mut Vec<Move>) -> u16 {
        debug_assert!(
            FLOATS,
            "internal: only a graph with a Float64 has a raw area"
        );
        let slot = self.slot_for(value);
        if self.state.in_slot.insert(value) {
            moves.push(Move::StoreWordRaw { value, from, slot });
        }
        slot
    }

    /// Stores `value`, held in `from`, into the frame word of every
    /// register bound to it that does not hold it.
    fn make_backed(&mut self, value: ValueId, from: Register, moves: &mut Vec<Move>) {
        for (register, binding) in self.state.bindings.iter_mut().enumerate() {
            if binding.value == Some(value) && !binding.clean {
                moves.push(Move::Store {
                    value,
                    from,
                    register: u16::try_from(register)
                        .expect("internal: a register number fits a u16"),
                });
                binding.clean = true;
            }
        }
    }

    /// Puts `value` in a register at `position`, reloading it from its
    /// frame word, or its raw slot, if it is there.
    fn ensure_register(
        &mut self,
        value: ValueId,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) {
        // The raw slot it is reloaded from, or none for its frame word.
        let raw_slot = match self.state.placed.get(&value) {
            Some(Location::Register(_)) => return,
            Some(Location::FrameWord) => None,
            Some(Location::RawSlot(slot)) if !self.is_float(value) => Some(*slot),
            Some(
                Location::EliminatedBlock(_)
                | Location::FloatRegister(_)
                | Location::RawSlot(_)
                | Location::ShadowOrRawSlot(_)
                | Location::ShadowOrFloatRegister(_),
            )
            | None => {
                panic!("internal: {value:?} is used where it is not placed")
            }
        };
        let index = self.take_register(position, position, protected, moves);
        if let Some(dead) = self.state.machine[index].take() {
            self.state.placed.remove(&dead);
        }
        let into = self.allocatable[index];
        moves.push(match raw_slot {
            Some(slot) => Move::LoadWordRaw { value, slot, into },
            None => Move::Load {
                value,
                register: self.state.frame_word_of(value),
                into,
            },
        });
        self.state.machine[index] = Some(value);
        self.state.placed.insert(value, Location::Register(into));
        self.record(value, position, Location::Register(into));
    }

    /// The write-back of every binding whose frame word does not hold its
    /// value, as the stores of an interrupt point.
    fn dirty_stores(&self) -> Vec<(u16, ValueId, Location)> {
        self.state
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, binding)| {
                !binding.clean && binding.value.is_some_and(|value| !self.is_float(value))
            })
            .map(|(register, binding)| {
                let value = binding
                    .value
                    .expect("internal: a binding not in its frame word has a value");
                let location = self.state.placed[&value];
                assert!(
                    matches!(location, Location::Register(_)),
                    "internal: a value not in its frame word is in a register"
                );
                (
                    u16::try_from(register).expect("internal: a register number fits a u16"),
                    value,
                    location,
                )
            })
            .collect()
    }

    /// Records the trap at `position` of `block`, at its node `node` or at
    /// its end: what no frame word holds there, and where it is.
    fn trap_point(&mut self, position: u32, block: BlockId, node: Option<usize>) {
        let stores = self.dirty_stores();
        let standing = StandingValues {
            #[cfg(debug_assertions)]
            unwritten: stores.iter().map(|(register, ..)| *register).collect(),
            ..self.standing_values(position)
        };
        self.allocation.standing_at.insert(position, standing);
        let raw_registers = self.raw_registers(true);
        self.allocation.dirty_at.push(DirtyPoint {
            position,
            block,
            kind: PointKind::Trap { node },
            stores,
            raw_stores: Vec::new(),
            raw_registers,
        });
    }

    /// Where the tagged words of the values live at `position`, here, lie
    /// (`StandingValues`).
    fn standing_values(&self, position: u32) -> StandingValues {
        let live = |value: ValueId| self.intervals.live_at(value, position);
        let registers = self
            .state
            .machine
            .iter()
            .zip(self.allocatable)
            .filter(|(value, _)| value.is_some_and(live))
            .fold(0, |mask, (_, register)| mask | 1 << register.0);
        let words = (0_u16..)
            .zip(&self.state.bindings)
            .filter(|(_, binding)| {
                binding.value.is_some_and(|value| {
                    (binding.clean || self.is_float(value) && binding.holds_shadow_or_mark())
                        && live(value)
                })
            })
            .map(|(register, _)| register)
            .collect();
        let raw_slots = self
            .state
            .in_slot
            .iter()
            .filter(|value| !self.is_float(**value) && live(**value))
            .filter_map(|value| self.allocation.raw_slot_of[value.index()])
            .collect();
        StandingValues {
            registers,
            words,
            raw_slots,
            #[cfg(debug_assertions)]
            unwritten: Vec::new(),
        }
    }

    /// Every value live at a poll, here, where it is and the registers
    /// bound to it (`PolledValue`).
    fn polled_values(&self, block: BlockId) -> Vec<PolledValue> {
        let number = |register: usize| {
            u16::try_from(register).expect("internal: a register number fits a u16")
        };
        let graph = self.graph;
        let positions = self.positions();
        let head = poll_target(graph, block).expect("internal: a poll's block jumps back");
        let way = graph
            .block(head)
            .predecessors
            .iter()
            .position(|predecessor| *predecessor == block);
        let read_on = |value: ValueId| {
            self.intervals.live_at(value, positions.entry(head))
                || way.is_some_and(|way| {
                    graph.block(head).phis.iter().any(|phi| {
                        phi.inputs[way] == value
                            && self
                                .intervals
                                .live_at(phi.value, positions.phi_definition(head) + 1)
                    })
                })
        };
        self.state
            .placed
            .iter()
            .map(|(value, location)| {
                let bound = || {
                    self.state
                        .bindings
                        .iter()
                        .enumerate()
                        .filter(|(_, binding)| binding.value == Some(*value))
                };
                PolledValue {
                    value: *value,
                    machine: match location {
                        Location::Register(register) => Some(*register),
                        Location::FrameWord
                        | Location::EliminatedBlock(_)
                        | Location::FloatRegister(_)
                        | Location::RawSlot(_)
                        | Location::ShadowOrRawSlot(_)
                        | Location::ShadowOrFloatRegister(_) => None,
                    },
                    float: match location {
                        Location::FloatRegister(register) => Some(*register),
                        _ => None,
                    },
                    // The code past the poll reads a `Float64` its slot
                    // holds from the slot, as well as from its register.
                    slot: match location {
                        Location::RawSlot(slot) => Some(*slot),
                        _ if self.state.in_slot.contains(value) => {
                            self.allocation.raw_slot_of[value.index()]
                        }
                        _ => None,
                    },
                    bound: bound().map(|(register, _)| number(register)).collect(),
                    clean: bound()
                        .filter(|(_, binding)| binding.clean)
                        .map(|(register, _)| number(register))
                        .collect(),
                    shadowed: bound()
                        .filter(|(_, binding)| {
                            self.is_float(*value) && binding.holds_shadow_or_mark()
                        })
                        .map(|(register, _)| number(register))
                        .collect(),
                    read_on: read_on(*value),
                }
            })
            .collect()
    }

    /// The raw slot of the `Float64` `value`, given one the first time it
    /// is asked for: the lowest slot no value it interferes with holds
    /// (`interference`).
    fn slot_for(&mut self, value: ValueId) -> u16 {
        if let Some(slot) = self.allocation.raw_slot_of[value.index()] {
            return slot;
        }
        let mine = interference(self.graph, self.intervals, value);
        let free = self.slot_users.iter().position(|taken| {
            !mine.iter().any(|(start, end)| {
                taken
                    .iter()
                    .any(|(other_start, other_end)| start < other_end && other_start < end)
            })
        });
        let slot = free.unwrap_or_else(|| {
            self.slot_users.push(Vec::new());
            self.slot_users.len() - 1
        });
        self.slot_users[slot].extend(mine);
        let slot = u16::try_from(slot).expect("internal: a raw slot's number fits a u16");
        self.allocation.raw_slot_of[value.index()] = Some(slot);
        slot
    }

    /// Stores the `Float64` `value`, held in `from`, into its raw slot,
    /// unless it is there already.
    fn store_raw(&mut self, value: ValueId, from: FloatRegister, moves: &mut Vec<Move>) {
        if self.state.in_slot.contains(&value) {
            return;
        }
        let slot = self.slot_for(value);
        moves.push(Move::StoreRaw { value, from, slot });
        self.state.in_slot.insert(value);
    }

    /// The raw stores an interrupt point owes its description: every
    /// `Float64` in a float register that a register is bound to, or that
    /// `lives_past` says lives past the point, and that its slot does not
    /// hold yet. `inline` stores precede the point -- a frame node's --
    /// and so leave the values in their slots; a poll's lie on its way out
    /// alone.
    fn raw_stores(
        &mut self,
        inline: bool,
        lives_past: impl Fn(ValueId) -> bool,
    ) -> Vec<(ValueId, FloatRegister, u16)> {
        if !FLOATS {
            return Vec::new();
        }
        let held: Vec<(ValueId, FloatRegister)> = self
            .state
            .floats
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.map(|value| (value, self.float_allocatable[index])))
            .collect();
        let mut stores = Vec::new();
        for (value, register) in held {
            let bound = self
                .state
                .bindings
                .iter()
                .any(|binding| binding.value == Some(value));
            if (!bound && !lives_past(value)) || self.state.in_slot.contains(&value) {
                continue;
            }
            let slot = self.slot_for(value);
            stores.push((value, register, slot));
            if inline {
                self.state.in_slot.insert(value);
            }
        }
        stores
    }

    /// The entry state the allocator's state now describes.
    fn entry_of_state(&self) -> Entry {
        Entry {
            machine: self
                .state
                .machine
                .iter()
                .enumerate()
                .filter_map(|(index, value)| value.map(|value| (self.allocatable[index], value)))
                .collect(),
            bindings: self.state.bindings.clone(),
            floats: self
                .state
                .floats
                .iter()
                .enumerate()
                .filter_map(|(index, value)| {
                    value.map(|value| (self.float_allocatable[index], value))
                })
                .collect(),
            in_slot: self.state.in_slot.iter().copied().collect(),
        }
    }

    /// Each register bound to a `Float64` whose frame word does not hold
    /// its shadow for certain, with the value, where its double is, and
    /// whether the word holds the shadow or the mark. The double is in its
    /// raw slot, which the point's raw stores have filled (`raw_stores`),
    /// but at a trap (`at_trap`) in its float register where no store has.
    ///
    /// A register that holds the shadow of a value another register
    /// holds nothing of, or the shadow or the mark, is described among
    /// them, as holding the shadow or the mark: the exit finds the shadow
    /// there and gives it to the others rather than box the value again
    /// (`materialize::rebuild`; `r[vm.machine.float-shadow]`).
    fn raw_registers(&mut self, at_trap: bool) -> Vec<(u16, ValueId, DoubleAt, bool)> {
        // Allocated over no float register: no binding is a `Float64`'s.
        if !FLOATS {
            return Vec::new();
        }
        let mut unshadowed: Vec<ValueId> = self
            .state
            .bindings
            .iter()
            .filter(|binding| !binding.clean)
            .filter_map(|binding| binding.value)
            .filter(|value| self.is_float(*value))
            .collect();
        // Where every `Float64`'s frame word holds its shadow, no register
        // is described: the common point is answered without a second walk.
        if unshadowed.is_empty() {
            return Vec::new();
        }
        unshadowed.sort_unstable();
        let bound: Vec<(u16, ValueId, bool)> = self
            .state
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, binding)| {
                !binding.clean
                    || binding
                        .value
                        .is_some_and(|value| unshadowed.binary_search(&value).is_ok())
            })
            .filter_map(|(register, binding)| {
                binding
                    .value
                    .filter(|value| self.is_float(*value))
                    .map(|value| {
                        (
                            u16::try_from(register)
                                .expect("internal: a register number fits a u16"),
                            value,
                            binding.holds_shadow_or_mark(),
                        )
                    })
            })
            .collect();
        bound
            .into_iter()
            .map(|(register, value, shadow_or_mark)| {
                let Some(location) = self.state.placed.get(&value).copied() else {
                    panic!("internal: a Float64 bound to a register is placed");
                };
                let double = match location {
                    Location::FloatRegister(register)
                        if at_trap && !self.state.in_slot.contains(&value) =>
                    {
                        DoubleAt::Register(register)
                    }
                    _ => DoubleAt::Slot(self.slot_for(value)),
                };
                (register, value, double, shadow_or_mark)
            })
            .collect()
    }

    /// The marks a back edge's way into `head` stores before its poll
    /// rather than past it: each register bound on the way to the value it
    /// brings to a `Float64` binding of the head that holds the shadow or
    /// the mark, its word holding nothing of it. Stored before the poll,
    /// the mark is what the poll's exit finds and boxes in its place, and
    /// a frame going back in, or switching in from the interpreter, at the
    /// poll's entry keeps the word its frame holds as the value's shadow
    /// (`liveness::join`), which a mark past the poll would overwrite
    /// (`r[vm.machine.float-shadow]`).
    fn marks_before_poll(&mut self, block: BlockId, head: BlockId) -> Vec<Move> {
        let graph = self.graph;
        let Some(entry) = self.allocation.entries[head.index()].as_ref() else {
            return Vec::new();
        };
        let head_block = graph.block(head);
        let way = head_block
            .predecessors
            .iter()
            .position(|each| *each == block)
            .expect("internal: a back edge is a way into its head");
        let mut marks = Vec::new();
        for (register, assumed) in entry.bindings.iter().enumerate() {
            let Some(merged) = assumed.value else {
                continue;
            };
            if !self.is_float(merged) || !assumed.shadow_or_mark {
                continue;
            }
            let brought = head_block
                .phis
                .iter()
                .find(|phi| phi.value == merged)
                .map_or(merged, |phi| phi.inputs[way]);
            let held = &mut self.state.bindings[register];
            if held.value == Some(brought) && brought_shadow(graph, *held, brought) == Shadow::None
            {
                held.shadow_or_mark = true;
                marks.push(Move::Mark {
                    register: u16::try_from(register)
                        .expect("internal: a register number fits a u16"),
                });
            }
        }
        marks
    }

    /// The values of `values` some register holds the shadow of, its
    /// binding clean -- bound to the value or to one of the same word.
    #[cfg(debug_assertions)]
    fn shadowed(&self, values: &[ValueId]) -> Vec<ValueId> {
        values
            .iter()
            .copied()
            .filter(|value| {
                self.state.bindings.iter().any(|binding| {
                    binding.clean
                        && binding.value.is_some_and(|bound| {
                            word_of(self.graph, bound) == word_of(self.graph, *value)
                        })
                })
            })
            .collect()
    }

    /// Where the tagging of `input` takes its word from and stores it
    /// into, under the bindings before it (`Tagging`).
    fn tagging(&self, input: ValueId) -> Tagging {
        let numbered = |(register, binding): (usize, &Binding)| {
            (
                u16::try_from(register).expect("internal: a register number fits a u16"),
                *binding,
            )
        };
        let bound = || {
            self.state
                .bindings
                .iter()
                .enumerate()
                .filter(move |(_, binding)| binding.value == Some(input))
                .map(numbered)
        };
        // A register bound to another value of the same word -- the tagged
        // word the input was decoded from, or another tagging of it --
        // holds the input's shadow as well.
        let word = word_of(self.graph, input);
        let alike = || {
            self.state
                .bindings
                .iter()
                .enumerate()
                .filter(move |(_, binding)| {
                    binding
                        .value
                        .is_some_and(|value| word_of(self.graph, value) == word)
                })
                .map(numbered)
        };
        let source = alike()
            .find(|(_, binding)| binding.clean)
            .or_else(|| alike().find(|(_, binding)| binding.shadow_or_mark))
            .map(|(register, binding)| TaggingSource {
                register,
                certain: binding.clean,
            });
        let tagging = Tagging {
            source,
            stores: bound()
                .filter(|(_, binding)| !binding.clean)
                .map(|(register, _)| register)
                .collect(),
        };
        // Every value a tagging reads is a register's: the graph reads a
        // value only through a register bound to it, and a tagging stands
        // right before its use (`represent`'s `FrameNodes`). A tagging
        // whose box went into no frame word would leave the next tagging
        // of the value to box it again.
        assert!(
            tagging.source.is_some() || !tagging.stores.is_empty(),
            "internal: a tagging keeps the word it answers in a frame word"
        );
        tagging
    }

    /// Where a `Node::FloatForBlocks` of `input` for the blocks of the scopes
    /// `noted`, standing before the instruction at `point`, takes its word
    /// from and stores it into, under the bindings before it (`ForBlocks`).
    fn for_blocks(
        &self,
        input: ValueId,
        noted: &[ScopeId],
        (scope, program_counter): (ScopeId, u32),
    ) -> ForBlocks {
        let numbered = |(register, binding): (usize, &Binding)| {
            (
                u16::try_from(register).expect("internal: a register number fits a u16"),
                *binding,
            )
        };
        let bindings = self.state.bindings.iter().enumerate().map(numbered);
        let word = word_of(self.graph, input);
        // A register the frame needs only for a block of another scope's
        // holds nothing the collector kept where that one made none.
        let unneeded: Vec<SortedRanges> = noted
            .iter()
            .map(|noted| {
                self.graph
                    .unneeded_at(scope, program_counter, Standing::Before, Some(*noted))
            })
            .collect();
        let mut sources: Vec<TaggingSource> = bindings
            .clone()
            .filter(|(register, binding)| {
                binding.holds_shadow_or_mark()
                    && binding
                        .value
                        .is_some_and(|value| word_of(self.graph, value) == word)
                    && unneeded.iter().all(|ranges| !ranges.contains(*register))
            })
            .map(|(register, binding)| TaggingSource {
                register,
                certain: binding.clean,
            })
            .collect();
        if let Some(certain) = sources.iter().copied().find(|source| source.certain) {
            sources = vec![certain];
        }
        let bound = bindings.filter(|(_, binding)| binding.value == Some(input) && !binding.clean);
        ForBlocks {
            sources,
            stores: bound.clone().map(|(register, _)| register).collect(),
            marks: bound
                .filter(|(_, binding)| !binding.shadow_or_mark)
                .map(|(register, _)| register)
                .collect(),
        }
    }

    /// A float register for a `Float64` defined at `free_at`: one empty or
    /// whose value is dead there, or else the one whose value is next used
    /// farthest from `position`, that value stored into its raw slot.
    fn take_float_register(
        &mut self,
        free_at: u32,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) -> usize {
        let intervals = self.intervals;
        if let Some(index) = self
            .state
            .floats
            .iter()
            .position(|slot| slot.is_none_or(|value| !intervals.live_at(value, free_at)))
        {
            return index;
        }
        let victim = (0..self.state.floats.len())
            .filter(|index| {
                let value = self.state.floats[*index].expect("internal: every register is taken");
                !protected.contains(&value)
            })
            .max_by_key(|index| {
                let value = self.state.floats[*index].expect("internal: every register is taken");
                intervals.next_register_use(value, position)
            })
            .expect("internal: a float register holds a value that may go to its raw slot");
        let value = self.state.floats[victim]
            .take()
            .expect("internal: a spilled float register holds a value");
        self.store_raw(value, self.float_allocatable[victim], moves);
        let slot = self.slot_for(value);
        self.state.placed.insert(value, Location::RawSlot(slot));
        self.record(value, position, Location::RawSlot(slot));
        victim
    }

    /// Puts the `Float64` `value` in a float register at `position`,
    /// loading it from its raw slot if it is there.
    fn ensure_float(
        &mut self,
        value: ValueId,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) {
        match self.state.placed.get(&value) {
            Some(Location::FloatRegister(_)) => {}
            Some(Location::RawSlot(slot)) => {
                let slot = *slot;
                let index = self.take_float_register(position, position, protected, moves);
                if let Some(dead) = self.state.floats[index].take() {
                    self.state.placed.remove(&dead);
                }
                let into = self.float_allocatable[index];
                moves.push(Move::LoadRaw { value, slot, into });
                self.state.floats[index] = Some(value);
                self.state
                    .placed
                    .insert(value, Location::FloatRegister(into));
                self.record(value, position, Location::FloatRegister(into));
            }
            _ => panic!("internal: the Float64 {value:?} is used where it is not placed"),
        }
    }

    fn node(&mut self, block: BlockId, index: usize) {
        let graph = self.graph;
        let intervals = self.intervals;
        let node = &graph.block(block).nodes[index];
        let use_position = self.positions().node_use(block, index);
        let definition = use_position + 1;
        self.free_dead(use_position);
        let mut moves = Vec::new();
        // A frame node's reads are its frame words, written back before it.
        let operands = match node {
            Node::Frame { .. } => Vec::new(),
            // A copy that stores its register's word as the shadow reads
            // it in a machine register (`stored_shadow`).
            Node::Copy {
                destination_register,
                source,
            } if FLOATS => {
                let mut operands = node.uses();
                operands.extend(stored_shadow(
                    graph,
                    &self.state.bindings,
                    *destination_register,
                    *source,
                ));
                operands
            }
            _ => node.uses(),
        };
        for operand in &operands {
            if self.is_float(*operand) {
                self.ensure_float(*operand, use_position, &operands, &mut moves);
            } else {
                self.ensure_register(*operand, use_position, &operands, &mut moves);
            }
        }
        if let Node::Frame { .. } = node {
            // Every kept register whose word holds nothing of its
            // `Float64` is marked before the node, so that the collector,
            // which may run under it, reads no word the interpreter's
            // frame no longer holds (`r[vm.machine.float-shadow]`).
            let marked = if FLOATS {
                marked_at_frame(graph, &self.state.bindings, node)
            } else {
                Vec::new()
            };
            for register in marked {
                moves.push(Move::Mark { register });
                let binding = &mut self.state.bindings[usize::from(register)];
                *binding = Binding {
                    shadow_or_mark: true,
                    ..*binding
                };
            }
            let stores = self.dirty_stores();
            // Every `Float64` the node's description names, and every one
            // that lives past it, into its raw slot before it: the
            // instruction may clobber every float register.
            let raw_stores = self.raw_stores(true, |value| intervals.live_at(value, definition));
            let raw_registers = self.raw_registers(false);
            self.allocation.dirty_at.push(DirtyPoint {
                position: use_position,
                block,
                kind: PointKind::Frame { node: index },
                stores,
                raw_stores,
                raw_registers,
            });
            self.push_moves(use_position, moves);
            debug_assert!(
                self.state
                    .placed
                    .keys()
                    .all(|value| self.is_float(*value) || !intervals.live_at(*value, definition)),
                "internal: no value but a Float64 lives across a frame node"
            );
            self.state.machine.fill(None);
            self.state.floats.fill(None);
            // Only a `Float64` lives across the node, and none where the
            // graph is allocated over no float register.
            let living: Vec<ValueId> = if !FLOATS {
                Vec::new()
            } else {
                self.state
                    .placed
                    .keys()
                    .copied()
                    .filter(|value| intervals.live_at(*value, definition))
                    .collect()
            };
            self.state.placed.clear();
            #[cfg(debug_assertions)]
            let shadowed_before = self.shadowed(&living);
            for value in living {
                let slot = self.slot_for(value);
                self.state.placed.insert(value, Location::RawSlot(slot));
                self.record(value, definition, Location::RawSlot(slot));
            }
            bind(graph, &mut self.state.bindings, node);
            // The shadow is lost only in registers nothing reads before it
            // writes them, and a value the code reads on is read through a
            // register bound to it: so the shadow a register drops at
            // the node is one another register keeps (`liveness::bind`).
            #[cfg(debug_assertions)]
            for value in shadowed_before {
                debug_assert!(
                    self.shadowed(&[value]).contains(&value),
                    "internal: a Float64 live past a frame node keeps its shadow"
                );
            }
            return;
        }
        let calls_leaf = intervals.leaf_calls.binary_search(&use_position).is_ok();
        if calls_leaf {
            self.keep_across_leaf_call(use_position, definition, &mut moves);
        }
        let defined = node.defined();
        let float_target = defined
            .filter(|value| self.is_float(*value))
            .map(|_| self.take_float_register(definition, use_position, &operands, &mut moves));
        // A frame read only a frame node reads, or no node, is never
        // loaded: the frame word it reads holds it.
        let target = defined
            .filter(|value| !self.is_float(*value))
            .and_then(|value| {
                let loaded = !matches!(node, Node::FrameRead { .. })
                    || !intervals.register_uses[value.index()].is_empty();
                loaded.then(|| self.take_register(definition, use_position, &operands, &mut moves))
            });
        if let Some(fallback) = node.fallback()
            && graph.block(block).exit_position(fallback) == Some(index)
        {
            // Taken before the fast path writes its result, with every
            // move before it made.
            self.exits.insert((block, fallback), self.state.clone());
        }
        // A trap is taken where a fallback would be.
        if node.trap().is_some() {
            self.trap_point(use_position, block, Some(index));
        }
        self.push_moves(use_position, moves);
        if calls_leaf {
            self.clobber_after_leaf_call(definition);
        }
        if let Some(value) = defined {
            let location = match (float_target, target) {
                (Some(index), _) => {
                    if let Some(dead) = self.state.floats[index].replace(value) {
                        self.state.placed.remove(&dead);
                    }
                    Location::FloatRegister(self.float_allocatable[index])
                }
                (None, Some(index)) => {
                    if let Some(dead) = self.state.machine[index].replace(value) {
                        self.state.placed.remove(&dead);
                    }
                    Location::Register(self.allocatable[index])
                }
                (None, None) => Location::FrameWord,
            };
            self.state.placed.insert(value, location);
            self.record(value, definition, location);
        }
        // A tagging takes its input's shadow and leaves it in every
        // register bound to the input; a `Copy` of a `Float64` with a
        // shadow copies the word (`r[vm.machine.float-shadow]`).
        match node {
            Node::FloatToTagged { input, .. } => {
                let tagging = self.tagging(*input);
                self.allocation.taggings.insert(use_position, tagging);
            }
            Node::FloatForBlocks {
                program_counter,
                input,
                noted,
                ..
            } => {
                let point = (graph.block(block).scope, *program_counter);
                let for_blocks = self.for_blocks(*input, noted, point);
                self.allocation.for_blocks.insert(use_position, for_blocks);
            }
            Node::Copy {
                destination_register,
                source,
            } => {
                if FLOATS
                    && let Some(from) =
                        copied_shadow(graph, &self.state.bindings, *destination_register, *source)
                {
                    self.push_moves(
                        definition,
                        vec![Move::CopyWord {
                            value: *source,
                            from,
                            into: *destination_register,
                        }],
                    );
                } else if FLOATS
                    && let Some(shadow) =
                        stored_shadow(graph, &self.state.bindings, *destination_register, *source)
                {
                    let Some(Location::Register(from)) = self.state.placed.get(&shadow).copied()
                    else {
                        panic!("internal: a copy's stored shadow {shadow:?} is in a register");
                    };
                    self.push_moves(
                        definition,
                        vec![Move::Store {
                            value: shadow,
                            from,
                            register: *destination_register,
                        }],
                    );
                }
            }
            _ => {}
        }
        bind(graph, &mut self.state.bindings, node);
    }

    /// Before a simple node that calls a leaf: moves each value that
    /// lives past it out of a register the call clobbers into a free one
    /// it keeps, or else stores it into its frame words -- or, bound to
    /// none, its raw slot -- where it is found after the call.
    fn keep_across_leaf_call(&mut self, use_position: u32, definition: u32, moves: &mut Vec<Move>) {
        let intervals = self.intervals;
        let clobbered = self.float_allocatable.len() - self.float_survivors;
        for index in 0..clobbered {
            let Some(value) = self.state.floats[index] else {
                continue;
            };
            if !intervals.live_at(value, definition) {
                continue;
            }
            let from = self.float_allocatable[index];
            match (clobbered..self.state.floats.len())
                .find(|kept| self.state.floats[*kept].is_none())
            {
                Some(kept) => {
                    let into = self.float_allocatable[kept];
                    moves.push(Move::TransferFloat { value, from, into });
                    self.state.floats[index] = None;
                    self.state.floats[kept] = Some(value);
                    self.state
                        .placed
                        .insert(value, Location::FloatRegister(into));
                    self.record(value, use_position, Location::FloatRegister(into));
                }
                None => self.store_raw(value, from, moves),
            }
        }
        for index in self.survivors..self.state.machine.len() {
            let Some(value) = self.state.machine[index] else {
                continue;
            };
            if !intervals.live_at(value, definition) {
                continue;
            }
            let from = self.allocatable[index];
            match (0..self.survivors).find(|kept| self.state.machine[*kept].is_none()) {
                Some(kept) => {
                    let into = self.allocatable[kept];
                    moves.push(Move::Transfer {
                        value,
                        from: Spot::Machine(from),
                        into: Spot::Machine(into),
                    });
                    self.state.machine[index] = None;
                    self.state.machine[kept] = Some(value);
                    self.state.placed.insert(value, Location::Register(into));
                    self.record(value, use_position, Location::Register(into));
                }
                None => {
                    if self
                        .state
                        .bindings
                        .iter()
                        .any(|binding| binding.value == Some(value))
                    {
                        self.make_backed(value, from, moves);
                    } else {
                        // The representations pass makes a tagging again
                        // past a leaf call; any other value bound to no
                        // register waits the call out in its raw slot.
                        assert!(
                            FLOATS,
                            "internal: a value live across a leaf call is a register's"
                        );
                        self.store_word_raw(value, from, moves);
                    }
                }
            }
        }
    }

    /// After a leaf call: the registers it clobbers hold nothing, and
    /// what lives on of theirs is in its frame word or its raw slot.
    fn clobber_after_leaf_call(&mut self, definition: u32) {
        let intervals = self.intervals;
        let clobbered = self.float_allocatable.len() - self.float_survivors;
        for index in 0..clobbered {
            if let Some(value) = self.state.floats[index].take() {
                if intervals.live_at(value, definition) {
                    assert!(
                        self.state.in_slot.contains(&value),
                        "internal: a Float64 live across a leaf call is in its raw slot"
                    );
                    let slot = self.slot_for(value);
                    self.state.placed.insert(value, Location::RawSlot(slot));
                    self.record(value, definition, Location::RawSlot(slot));
                } else {
                    self.state.placed.remove(&value);
                }
            }
        }
        for index in self.survivors..self.state.machine.len() {
            if let Some(value) = self.state.machine[index].take() {
                if intervals.live_at(value, definition) {
                    let location = if self.state.backed(value) {
                        Location::FrameWord
                    } else {
                        assert!(
                            self.state.in_slot.contains(&value),
                            "internal: a value live across a leaf call is in its frame word"
                        );
                        Location::RawSlot(self.slot_for(value))
                    };
                    self.state.placed.insert(value, location);
                    self.record(value, definition, location);
                } else {
                    self.state.placed.remove(&value);
                }
            }
        }
    }

    fn end(&mut self, block: BlockId) {
        let graph = self.graph;
        let use_position = self.positions().end_use(block);
        self.free_dead(use_position);
        let mut moves = Vec::new();
        if let Some(value) = graph.block(block).end.uses() {
            self.ensure_register(value, use_position, &[value], &mut moves);
        }
        self.push_moves(use_position, moves);
        if let Some(head) = poll_target(graph, block) {
            let marks = self.marks_before_poll(block, head);
            self.push_moves(use_position, marks);
            let stores = self.dirty_stores();
            let raw_stores = self.raw_stores(false, |_| false);
            let raw_registers = self.raw_registers(false);
            self.allocation.dirty_at.push(DirtyPoint {
                position: use_position,
                block,
                kind: PointKind::Poll,
                stores,
                raw_stores,
                raw_registers,
            });
            let standing = self.standing_values(use_position);
            self.allocation.standing_at.insert(use_position, standing);
            let values = self.polled_values(block);
            self.allocation.poll_values.insert(use_position, values);
        }
        if graph.end_trap(block).is_some() {
            self.trap_point(use_position, block, None);
        }
        for successor in graph.block(block).end.successors() {
            let merges = graph.block(successor).predecessors.len() > 1;
            if merges && self.allocation.entries[successor.index()].is_some() {
                assert!(
                    graph.block(block).successors().len() == 1,
                    "internal: a way into a merge leaves a block with that way alone"
                );
                let moves = self.edge_moves(block, successor, self.state.clone());
                let position = self.positions().end_definition(block);
                self.push_moves(position, moves);
            } else {
                self.exits.insert((block, successor), self.state.clone());
            }
        }
    }
}

/// The positions over which `value`'s raw slot is its own: its live
/// ranges and, for a phi, where each way into its block leaves, where the
/// moves into the merge's slots read every value live there -- but for
/// the phi itself, which a loop's back edge may read in that very slot
/// as another phi's input, an order the edge's parallel move keeps
/// (`parallel`).
fn interference(graph: &Graph, intervals: &Intervals, value: ValueId) -> Vec<(u32, u32)> {
    let mut ranges = intervals.ranges[value.index()].clone();
    let definition = graph.values[value.index()];
    if matches!(definition.place, super::graph::Place::Phi(_))
        && definition.block != BlockId::REMOVED
    {
        for predecessor in &graph.block(definition.block).predecessors {
            let positions = &intervals.positions;
            ranges.push((
                positions.end_use(*predecessor),
                positions.end_definition(*predecessor) + 1,
            ));
        }
    }
    ranges
}

/// A place a move reads or writes, of every kind: what `parallel` orders
/// the moves of an edge by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    Machine(Spot),
    /// A bytecode register's frame word.
    Word(u16),
    Float(FloatRegister),
    Raw(RawSpot),
}

/// The place `each` reads, if it reads one.
fn read_by(each: Move) -> Option<Place> {
    match each {
        Move::Store { from, .. } | Move::StoreWordRaw { from, .. } => {
            Some(Place::Machine(Spot::Machine(from)))
        }
        Move::Load { register, .. } | Move::CopyWord { from: register, .. } => {
            Some(Place::Word(register))
        }
        Move::Transfer { from, .. } => Some(Place::Machine(from)),
        Move::StoreRaw { from, .. } | Move::TransferFloat { from, .. } => Some(Place::Float(from)),
        Move::LoadRaw { slot, .. } | Move::LoadWordRaw { slot, .. } => {
            Some(Place::Raw(RawSpot::Slot(slot)))
        }
        Move::CopyRaw { from, .. } => Some(Place::Raw(from)),
        Move::Mark { .. } => None,
    }
}

/// The place `each` writes.
fn written_by(each: Move) -> Place {
    match each {
        Move::Store { register, .. }
        | Move::Mark { register }
        | Move::CopyWord { into: register, .. } => Place::Word(register),
        Move::Load { into, .. } | Move::LoadWordRaw { into, .. } => {
            Place::Machine(Spot::Machine(into))
        }
        Move::Transfer { into, .. } => Place::Machine(into),
        Move::StoreRaw { slot, .. } | Move::StoreWordRaw { slot, .. } => {
            Place::Raw(RawSpot::Slot(slot))
        }
        Move::LoadRaw { into, .. } | Move::TransferFloat { into, .. } => Place::Float(into),
        Move::CopyRaw { into, .. } => Place::Raw(into),
    }
}

/// `moves`, which no two write one place and which are made at once -- each
/// reads what its place held before any of them -- as a sequence that
/// does so: a move is made once no move left to make reads the place it
/// writes, and where only cycles are left, one place of a cycle is saved
/// into the scratch of its kind, the idioms' scratch register for a
/// machine register's, the raw copies' scratch for a raw slot's, and read
/// from there. Only transfers and raw copies form a cycle: every other
/// move reads a place no move of an edge writes -- a frame word a load
/// reads is one its binding holds clean, which no store writes -- or a
/// place of another kind than it writes, which only these two write.
fn parallel(mut moves: Vec<Move>) -> Vec<Move> {
    debug_assert!(
        moves
            .iter()
            .all(|each| read_by(*each) != Some(written_by(*each))),
        "internal: no move of an edge reads the place it writes"
    );
    // A single move reads no place another writes: it is its own sequence.
    if moves.len() <= 1 {
        return moves;
    }
    let mut sequenced = Vec::with_capacity(moves.len() + 1);
    // How many moves left to make read each place: a move whose place no
    // one reads is made, an edge holding as many moves as the merge holds
    // values.
    let mut readers: std::collections::HashMap<Place, usize> = std::collections::HashMap::new();
    for each in &moves {
        if let Some(read) = read_by(*each) {
            *readers.entry(read).or_default() += 1;
        }
    }
    while !moves.is_empty() {
        let ready = moves.iter().position(|each| {
            readers
                .get(&written_by(*each))
                .is_none_or(|count| *count == 0)
        });
        if let Some(index) = ready {
            let made = moves.remove(index);
            if let Some(read) = read_by(made) {
                *readers
                    .get_mut(&read)
                    .expect("internal: a move's place is counted") -= 1;
            }
            sequenced.push(made);
            continue;
        }
        // Every move left lies on a cycle: the first one's source is
        // saved, and every move that reads it reads the scratch.
        let (saved, scratch) = match moves[0] {
            Move::Transfer { value, from, .. } => (
                Move::Transfer {
                    value,
                    from,
                    into: Spot::Scratch,
                },
                Place::Machine(Spot::Scratch),
            ),
            Move::CopyRaw { value, from, .. } => (
                Move::CopyRaw {
                    value,
                    from,
                    into: RawSpot::Scratch,
                },
                Place::Raw(RawSpot::Scratch),
            ),
            other => {
                unreachable!("internal: only transfers and raw copies form a cycle: {other:?}")
            }
        };
        let source = read_by(saved).expect("internal: a saved move reads its place");
        sequenced.push(saved);
        for each in &mut moves {
            if read_by(*each) != Some(source) {
                continue;
            }
            match (each, scratch) {
                (Move::Transfer { from, .. }, Place::Machine(spot)) => *from = spot,
                (Move::CopyRaw { from, .. }, Place::Raw(spot)) => *from = spot,
                (other, _) => {
                    unreachable!(
                        "internal: only a move of a cycle's kind reads its place: {other:?}"
                    )
                }
            }
            *readers
                .get_mut(&source)
                .expect("internal: a move's place is counted") -= 1;
            *readers.entry(scratch).or_default() += 1;
        }
    }
    sequenced
}

#[cfg(test)]
mod tests;
