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
//! step, a constant, the receiver on its way to its `Copy` -- has no frame
//! word to go to: in a graph that holds a `Float64` it goes to a raw slot of
//! its own, a word of the raw area (`r[vm.machine.raw-area]`), which no
//! description of an interrupt point names as a register's. A graph without
//! a `Float64` has no raw area (`allocate`), and none of those values but a
//! constant or the receiver, each used at the very next node: never chosen
//! while a bound value is.
//!
//! **A `Float64`'s cached word** (`Graph::float_words`,
//! `r[vm.machine.float-shadow]`) is a tagged value that may outlive
//! its registers and a frame node: where no machine register holds it, it is
//! in its raw slot, whatever frame words hold it too. It enters a merge there
//! where no register is bound to it or no machine register is free, each way
//! in bringing it from where it has it, its frame word included
//! (`Move::CopyWordRaw`), and a frame node it lives past finds it there.
//! While the frame stands, every such slot whose value the code goes
//! on with is named -- at a poll or a trap by `StandingValues`, at a frame
//! node by `DirtyPoint::word_slots` -- and the collector reads no other word
//! of the area.
//!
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
//! live where its merge's ways leave holds either, but the one the way brings
//! it, whose slot it may share, so that the way moves nothing. It is stored
//! where its register would not keep it -- before a frame node it lives
//! past, and for every register bound to it at an interrupt point, whose
//! description names it by the slot (`DirtyPoint::raw_stores`; a poll's
//! on its way out alone), but for a trap's, which names the float register
//! of one its slot does not hold -- before a leaf call that
//! clobbers its register with no survivor free, and on the way into a
//! merge, whose top finds every `Float64` in its slot; it is loaded back
//! where a node reads it. No frame word is ever stored from a float
//! register.
//!
//! Nothing here emits code, and no move takes a temporary but the idioms'
//! scratch register (`Spot::Scratch`) and the float scratch registers
//! (`Roles::float_scratch`), as `Roles::allocatable` requires.
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};

use ns_assembler::{FloatRegister, Register};

use super::graph::{Block, BlockId, Graph, Node, Phi, Representation, ValueId};
use super::liveness::{Binding, Intervals, Positions, bind, poll_target};
use super::plan::EliminatedId;
use crate::jit::macro_assembler::Roles;

/// Where a value is at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Location {
    Register(Register),
    /// A `Float64` in one of `Roles::float_allocatable`.
    FloatRegister(FloatRegister),
    /// A `Float64` in its raw slot, the word of the frame's raw area this
    /// many words above the stack pointer -- or, in the allocation only,
    /// the word of a tagged value bound to no register, or of a cached word
    /// (`Graph::float_words`), put there where no register is free for it.
    RawSlot(u16),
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
    /// Copies `value` -- a `Float64`, or a tagged value -- from
    /// one raw slot, or the raw copies' scratch, to another, through a float
    /// scratch register.
    CopyRaw {
        value: ValueId,
        from: RawSpot,
        into: RawSpot,
    },
    /// Stores the tagged value `value`, held in `from`, into its raw slot
    /// `slot`.
    StoreWordRaw {
        value: ValueId,
        from: Spot,
        slot: u16,
    },
    /// Copies `value`, a tagged value, from `register`'s frame word into the
    /// raw slot `slot`, through a float scratch register: a way into a merge
    /// brings in a frame word alone what the merge holds in a raw slot.
    CopyWordRaw {
        value: ValueId,
        register: u16,
        slot: u16,
    },
    /// Loads the tagged value `value` from its raw slot `slot` into `into`.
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
    /// The values their raw slots hold: `Float64`s, and tagged values.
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
    /// Each register bound to a `Float64`, its value and where the double
    /// is: what the metadata describes as that place. One value is in one
    /// place, however many registers it is bound to.
    pub(crate) raw_registers: Vec<(u16, ValueId, DoubleAt)>,
    /// The raw slots of the tagged words the code past a frame node goes on
    /// with (`Graph::float_words`): what the collector reads of the raw area
    /// while the frame stands there. None at a poll and a trap, whose are
    /// `StandingValues`'.
    pub(crate) word_slots: Vec<u16>,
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
    /// Each raw slot of a `Float64` and of a tagged value
    /// (`Location::RawSlot`), by the value's id, `None` for a value never
    /// stored.
    pub(crate) raw_slot_of: Vec<Option<u16>>,
    /// The raw area's size in words: one past the highest slot.
    pub(crate) raw_slots: u16,
    /// What the code past each trap and each poll reads, by its position:
    /// where a frame that stands there keeps it (`StandingValues`).
    pub(crate) standing_at: BTreeMap<u32, StandingValues>,
    ranges: Vec<Vec<(u32, u32)>>,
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
    /// live value, ascending.
    pub(crate) words: Vec<u16>,
    /// The raw slots of the tagged values in one.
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

    /// Whether code past `position` reads `value`, a write-back included.
    pub(crate) fn live_at(&self, value: ValueId, position: u32) -> bool {
        self.ranges[value.index()]
            .iter()
            .any(|(start, end)| *start <= position && position < *end)
    }

    /// The machine register that holds `value` at `position`, if one does:
    /// none past the value's last range, where another value may be in the
    /// register it was in, so that a frame node's read of a value its frame
    /// word holds asks here before it reads the register instead.
    pub(crate) fn register_holding(&self, value: ValueId, position: u32) -> Option<Register> {
        match self
            .live_at(value, position)
            .then(|| self.location_of(value, position))
        {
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
                    | Location::RawSlot(_) => {}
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
                            | Location::RawSlot(_),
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
/// a raw slot or a cached word: a copy computing no `Float` pays nothing for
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
        slots: SlotPool::default(),
        flows_into: if FLOATS {
            flows_into(graph)
        } else {
            Vec::new()
        },
        expiring: BinaryHeap::new(),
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
    allocator.allocation.raw_slots = allocator.slots.count();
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
    /// The values whose raw slots hold them: `Float64`s and tagged ones.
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

/// The bytecode registers bound to each value at one place, found in one
/// look at each binding: what a merge asks of every value live there, whose
/// bindings are as many as the values and more.
struct BoundRegisters {
    /// By the value, then the register.
    pairs: Vec<(ValueId, usize)>,
}

impl BoundRegisters {
    fn of_bindings(bindings: &[Binding]) -> BoundRegisters {
        #[cfg(test)]
        tests::count_steps(bindings.len());
        let mut pairs: Vec<(ValueId, usize)> = bindings
            .iter()
            .enumerate()
            .filter_map(|(register, binding)| Some((binding.value?, register)))
            .collect();
        pairs.sort_unstable();
        BoundRegisters { pairs }
    }

    /// Whether a register is bound to `value`.
    fn holds(&self, value: ValueId) -> bool {
        #[cfg(test)]
        tests::count_steps(1);
        self.pairs
            .binary_search_by_key(&value, |(bound, _)| *bound)
            .is_ok()
    }

    /// The registers bound to `value`, each with it, ascending.
    fn of_value(&self, value: ValueId) -> &[(ValueId, usize)] {
        let from = &self.pairs[self.pairs.partition_point(|(bound, _)| *bound < value)..];
        let registers = &from[..from.iter().take_while(|(bound, _)| *bound == value).count()];
        #[cfg(test)]
        tests::count_steps(1 + registers.len());
        registers
    }
}

/// The linear scan's state. `FLOATS` says whether the graph holds a
/// `Float64`: instantiated without, the allocator never asks a value's
/// representation and runs no float register's or raw slot's bookkeeping.
struct Allocator<'graph, const FLOATS: bool> {
    graph: &'graph Graph,
    intervals: &'graph Intervals,
    allocatable: &'static [Register],
    survivors: usize,
    float_allocatable: &'static [FloatRegister],
    /// How many of `float_allocatable`'s last registers a leaf call keeps.
    float_survivors: usize,
    slots: SlotPool,
    /// For each value, the phi it is brought to (`flows_into`); empty where
    /// the graph holds no `Float64`.
    flows_into: Vec<Option<ValueId>>,
    /// Where the range each placed value lives in ends, the next to end
    /// first, so that a node looks at the values that die there and at no
    /// other. Made afresh at each block's top: within a block a value's range
    /// has no hole.
    expiring: BinaryHeap<Reverse<(u32, ValueId)>>,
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

    /// Whether `value` is a cached word, which is in its raw slot wherever no
    /// machine register holds it.
    fn is_float_word(&self, value: ValueId) -> bool {
        FLOATS && self.graph.float_words.contains_key(&value)
    }

    /// Notes where the range `value`, placed at `position`, lives in there
    /// ends.
    fn expires(&mut self, value: ValueId, position: u32) {
        let end = self
            .intervals
            .range_end(value, position)
            .unwrap_or(position);
        self.expiring.push(Reverse((end, value)));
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
        self.expiring.clear();
        // A phi lives from its definition on, past the block's entry.
        let defined = self.positions().phi_definition(block);
        for (value, location) in placed {
            self.expires(value, defined);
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
        let mut bindings = intervals.entry_bindings[merge.index()]
            .clone()
            .expect("internal: a merge in the order has its bindings");
        // Every `Float64`, and every value bound to no register, enters in
        // its raw slot, where each way in leaves it: a loop that reads
        // neither on a turn moves nothing for it. A cached word no machine
        // register is free for does so too (below), whatever is bound to it.
        let entering: Vec<Brought> = block
            .phis
            .iter()
            .map(|phi| (phi.value, phi.inputs[first_way]))
            .chain(
                intervals.live_in[merge.index()]
                    .iter()
                    .filter(|value| intervals.live_at(**value, entry))
                    .map(|value| (*value, *value)),
            )
            .collect();
        let capacity = self.allocatable.len();
        // Found once a value is asked for that is no `Float64` and may be
        // bound to no register, or that enters in its frame words: most
        // merges have neither.
        let bound: OnceCell<BoundRegisters> = OnceCell::new();
        let entry_bindings = &bindings;
        let find = || BoundRegisters::of_bindings(entry_bindings);
        let (slotted, mut live): (Vec<Brought>, Vec<Brought>) =
            entering.into_iter().partition(|(value, _)| {
                FLOATS && (self.is_float(*value) || !bound.get_or_init(find).holds(*value))
            });
        live.sort_by_key(|(value, _)| intervals.next_register_use(*value, entry));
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
        let mut in_slot = BTreeSet::new();
        if !rest.is_empty() {
            bound.get_or_init(find);
        }
        let bound = bound.into_inner();
        for (value, _) in rest {
            let registers = bound
                .as_ref()
                .expect("internal: found for the values without a register")
                .of_value(*value);
            assert!(
                !registers.is_empty(),
                "internal: a value a merge holds in a frame word is a register's there"
            );
            for (_, register) in registers {
                bindings[*register].clean = true;
            }
            if self.is_float_word(*value) {
                let slot = self.slot_for(*value, entry);
                placed.insert(*value, Location::RawSlot(slot));
                in_slot.insert(*value);
            } else {
                placed.insert(*value, Location::FrameWord);
            }
        }
        for (value, _) in slotted {
            let slot = self.slot_for(value, entry);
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
    /// assumes in its frame word stored, each value into the
    /// register it enters in, and each value the merge holds in a raw slot
    /// into its slot -- all of them one parallel move (`parallel`), since
    /// a loop phi's old value, which its slot or register holds on the back
    /// edge, may be another phi's input there.
    ///
    /// Every place a way may bring a value in has a move into every place the
    /// merge may ask it in. A phi's inputs are of its representation, so that a
    /// `Float64` is brought in a float register or its raw slot, and asked in a
    /// raw slot alone. A tagged value is brought in a machine register, in the
    /// frame words bound to it or in its raw slot, and asked in any of the
    /// three; the merge asks a cached word that is a register's too for its
    /// raw slot where no register is free, while its input there, no cached
    /// word itself, may lie in the frame word alone. A frame word is asked of a
    /// value in a machine register or in that very word: one in neither would
    /// be bound to a register whose word does not hold it, and whatever takes a
    /// value out of its machine register writes those words first (`store_away`,
    /// a frame node's write-back).
    fn edge_moves(&self, predecessor: BlockId, merge: BlockId, mut exit: State) -> Vec<Move> {
        let block = self.graph.block(merge);
        let way = block
            .predecessors
            .iter()
            .position(|each| *each == predecessor)
            .expect("internal: a way into the merge");
        // Every value the merge holds is looked up in it.
        let inputs: HashMap<ValueId, ValueId> = (block.phis.iter())
            .map(|phi| (phi.value, phi.inputs[way]))
            .collect();
        let brought = |value: ValueId| inputs.get(&value).copied().unwrap_or(value);
        let entry = self.allocation.entries[merge.index()]
            .as_ref()
            .expect("internal: the merge's state is decided");
        let mut moves = Vec::new();
        for (register, assumed) in entry.bindings.iter().enumerate() {
            let held = &mut exit.bindings[register];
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
                    | Location::RawSlot(_),
                )
                | None => {
                    panic!("internal: a value live into a merge is placed on every way in")
                }
            }
        }
        // Every value the merge holds in a raw slot into it. A graph
        // allocated over no float register has none.
        for value in &entry.in_slot {
            let into = self.allocation.raw_slot_of[value.index()]
                .expect("internal: a merge's raw slots are given");
            let source = brought(*value);
            let kept = exit.in_slot.contains(&source)
                && self.allocation.raw_slot_of[source.index()] == Some(into);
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
                            from: Spot::Machine(*from),
                            slot: into,
                        });
                    }
                }
                Some(Location::RawSlot(from)) => {
                    if *from != into {
                        moves.push(Move::CopyRaw {
                            value: source,
                            from: RawSpot::Slot(*from),
                            into: RawSpot::Slot(into),
                        });
                    }
                }
                Some(Location::FrameWord) => {
                    if !kept {
                        moves.push(Move::CopyWordRaw {
                            value: source,
                            register: exit.frame_word_of(source),
                            slot: into,
                        });
                    }
                }
                Some(Location::EliminatedBlock(_) | Location::Register(_)) | None => {
                    panic!("internal: a value live into a merge is placed on every way in")
                }
            }
        }
        parallel(moves)
    }

    /// Frees every register whose value is dead at `position`.
    fn free_dead(&mut self, position: u32) {
        let intervals = self.intervals;
        free_dead_slots(&mut self.state.machine, intervals, position);
        free_dead_slots(&mut self.state.floats, intervals, position);
        while let Some(Reverse((end, value))) = self.expiring.peek().copied()
            && end <= position
        {
            #[cfg(test)]
            tests::count_steps(1);
            self.expiring.pop();
            self.state.placed.remove(&value);
            self.state.in_slot.remove(&value);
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

    /// Sends the value in the register at `index` where it is found without
    /// one (`store_away`).
    fn spill(&mut self, index: usize, position: u32, moves: &mut Vec<Move>) {
        let value = self.state.machine[index]
            .take()
            .expect("internal: a spilled register holds a value");
        let from = self.allocatable[index];
        let location = self.store_away(value, from, position, moves);
        self.state.placed.insert(value, location);
        self.record(value, position, location);
    }

    /// Stores `value`, held in `from`, into every register bound to it whose
    /// frame word does not hold it, and, where none is or it is a cached
    /// word, whose registers may be bound anew while it lives on, into its
    /// raw slot; answers where it is found then.
    fn store_away(
        &mut self,
        value: ValueId,
        from: Register,
        position: u32,
        moves: &mut Vec<Move>,
    ) -> Location {
        self.make_backed(value, from, moves);
        if self.state.backed(value) && !self.is_float_word(value) {
            return Location::FrameWord;
        }
        Location::RawSlot(self.store_word_raw(value, from, position, moves))
    }

    /// Stores `value`, held in `from`, into its raw slot at `position`, unless
    /// the slot holds it already, and answers the slot.
    fn store_word_raw(
        &mut self,
        value: ValueId,
        from: Register,
        position: u32,
        moves: &mut Vec<Move>,
    ) -> u16 {
        debug_assert!(
            FLOATS,
            "internal: only a graph with a Float64 has a raw area"
        );
        let slot = self.slot_for(value, position);
        if self.state.in_slot.insert(value) {
            moves.push(Move::StoreWordRaw {
                value,
                from: Spot::Machine(from),
                slot,
            });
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
                Location::EliminatedBlock(_) | Location::FloatRegister(_) | Location::RawSlot(_),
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
        let raw_registers = self.raw_registers(true, position);
        self.allocation.dirty_at.push(DirtyPoint {
            position,
            block,
            kind: PointKind::Trap { node },
            stores,
            raw_stores: Vec::new(),
            raw_registers,
            word_slots: Vec::new(),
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
            .filter(|(_, binding)| binding.clean && binding.value.is_some_and(live))
            .map(|(register, _)| register)
            .collect();
        StandingValues {
            registers,
            words,
            raw_slots: self.word_slots(position),
            #[cfg(debug_assertions)]
            unwritten: Vec::new(),
        }
    }

    /// The raw slots that hold the tagged words live at `position`, here.
    fn word_slots(&self, position: u32) -> Vec<u16> {
        self.state
            .in_slot
            .iter()
            .filter(|value| !self.is_float(**value) && self.intervals.live_at(**value, position))
            .filter_map(|value| self.allocation.raw_slot_of[value.index()])
            .collect()
    }

    /// The raw slot of `value`, given one at `position` the first time it is
    /// asked for: the one a phi and what a way brings it share, where that is
    /// free, so that the way moves nothing, and otherwise the lowest free one
    /// (`SlotPool`).
    fn slot_for(&mut self, value: ValueId, position: u32) -> u16 {
        if let Some(slot) = self.allocation.raw_slot_of[value.index()] {
            return slot;
        }
        let given = |other: &ValueId| {
            let index = usize::try_from(other.0).expect("internal: a value id fits a usize");
            self.allocation.raw_slot_of.get(index).copied().flatten()
        };
        let brought = phi_of(self.graph, value).map(|(_, phi)| phi.inputs.as_slice());
        let shared: Vec<u16> = (brought.unwrap_or_default().iter())
            .chain(&self.flows_into[value.index()])
            .filter_map(given)
            .collect();
        let ranges = &self.intervals.ranges[value.index()];
        let slot = self.slots.take(position, ranges, &shared);
        self.allocation.raw_slot_of[value.index()] = Some(slot);
        slot
    }

    /// Stores the `Float64` `value`, held in `from`, into its raw slot at
    /// `position`, unless it is there already.
    fn store_raw(
        &mut self,
        value: ValueId,
        from: FloatRegister,
        position: u32,
        moves: &mut Vec<Move>,
    ) {
        if self.state.in_slot.contains(&value) {
            return;
        }
        let slot = self.slot_for(value, position);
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
        position: u32,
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
            let slot = self.slot_for(value, position);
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

    /// Each register bound to a `Float64`, with the value and where its
    /// double is: in its raw slot, which the point's raw stores have filled
    /// (`raw_stores`), but at a trap (`at_trap`) in its float register where
    /// no store has.
    fn raw_registers(&mut self, at_trap: bool, position: u32) -> Vec<(u16, ValueId, DoubleAt)> {
        // Allocated over no float register: no binding is a `Float64`'s.
        if !FLOATS {
            return Vec::new();
        }
        let bound: Vec<(u16, ValueId)> = (0_u16..)
            .zip(&self.state.bindings)
            .filter_map(|(register, binding)| {
                let value = binding.value.filter(|value| self.is_float(*value))?;
                debug_assert!(!binding.clean, "internal: no frame word holds a Float64");
                Some((register, value))
            })
            .collect();
        bound
            .into_iter()
            .map(|(register, value)| {
                let Some(location) = self.state.placed.get(&value).copied() else {
                    panic!("internal: a Float64 bound to a register is placed");
                };
                let double = match location {
                    Location::FloatRegister(register)
                        if at_trap && !self.state.in_slot.contains(&value) =>
                    {
                        DoubleAt::Register(register)
                    }
                    _ => DoubleAt::Slot(self.slot_for(value, position)),
                };
                (register, value, double)
            })
            .collect()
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
        self.store_raw(value, self.float_allocatable[victim], position, moves);
        let slot = self.slot_for(value, position);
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
            // Every cached word the code past the node goes on with into its
            // raw slot: no machine register outlives the node.
            let words: Vec<(ValueId, Register)> = if FLOATS {
                (self.state.machine.iter().zip(self.allocatable))
                    .filter_map(|(value, register)| Some(((*value)?, *register)))
                    .filter(|(value, _)| intervals.live_at(*value, definition))
                    .collect()
            } else {
                Vec::new()
            };
            for (value, from) in words {
                self.store_word_raw(value, from, use_position, &mut moves);
            }
            let stores = self.dirty_stores();
            // Every `Float64` the node's description names, and every one
            // that lives past it, into its raw slot before it: the
            // instruction may clobber every float register.
            let raw_stores = self.raw_stores(true, use_position, |value| {
                intervals.live_at(value, definition)
            });
            let raw_registers = self.raw_registers(false, use_position);
            self.allocation.dirty_at.push(DirtyPoint {
                position: use_position,
                block,
                kind: PointKind::Frame { node: index },
                stores,
                raw_stores,
                raw_registers,
                word_slots: self.word_slots(definition),
            });
            self.push_moves(use_position, moves);
            debug_assert!(
                self.state.placed.keys().all(|value| self.is_float(*value)
                    || self.is_float_word(*value)
                    || !intervals.live_at(*value, definition)),
                "internal: no value but a Float64 and a cached word lives across a frame node"
            );
            self.state.machine.fill(None);
            self.state.floats.fill(None);
            // None where the graph is allocated over no float register.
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
            for value in living {
                let slot = self.slot_for(value, definition);
                self.state.placed.insert(value, Location::RawSlot(slot));
                self.record(value, definition, Location::RawSlot(slot));
            }
            bind(&mut self.state.bindings, node);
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
            self.expires(value, definition);
            self.record(value, definition, location);
        }
        bind(&mut self.state.bindings, node);
    }

    /// Before a simple node that calls a leaf: moves each value that
    /// lives past it out of a register the call clobbers into a free one
    /// it keeps, or else stores it where it is found after the call
    /// (`store_away`).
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
                None => self.store_raw(value, from, use_position, moves),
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
                    self.store_away(value, from, use_position, moves);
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
                    let slot = self.slot_for(value, definition);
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
                    let location = if self.state.backed(value) && !self.is_float_word(value) {
                        Location::FrameWord
                    } else {
                        assert!(
                            self.state.in_slot.contains(&value),
                            "internal: a value live across a leaf call is in its frame word"
                        );
                        Location::RawSlot(self.slot_for(value, definition))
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
        if poll_target(graph, block).is_some() {
            let stores = self.dirty_stores();
            let raw_stores = self.raw_stores(false, use_position, |_| false);
            let raw_registers = self.raw_registers(false, use_position);
            self.allocation.dirty_at.push(DirtyPoint {
                position: use_position,
                block,
                kind: PointKind::Poll,
                stores,
                raw_stores,
                raw_registers,
                word_slots: Vec::new(),
            });
            let standing = self.standing_values(use_position);
            self.allocation.standing_at.insert(use_position, standing);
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

/// How many slots free where a value is stored are looked at for one that is
/// free over all of the value's ranges still to come, before it is given a new
/// one: a constant, so that a value costs no look at every slot.
const SLOTS_TRIED: usize = 16;

/// The raw slots, in the order of the scan. A value takes a slot from where it
/// is first stored on, over its ranges and not over the holes between them,
/// which another value's ranges may fill: values of the arms of a conditional
/// share slots so. A value stored late may share the slot of one that died
/// before, though the two lived side by side: the slot was not yet its own.
///
/// Where a phi's slot is written -- by each way in, before the merge -- a
/// value the way still holds may lie in it: one that ends there, whose word
/// the way's moves read before any of them writes it (`parallel`), since
/// every value live in the merge holds a slot of its own where the phi's is
/// taken.
#[derive(Debug, Default)]
struct SlotPool {
    /// The ranges each slot is taken over, none overlapping another, each its
    /// end by its start.
    ranges: Vec<BTreeMap<u32, u32>>,
    /// The slots free at the position asked for last.
    free: BTreeSet<u16>,
    /// Where a slot is free or taken next, the first first, and at one
    /// position the slots that come free before those taken there.
    changes: BinaryHeap<Reverse<(u32, bool, u16)>>,
}

impl SlotPool {
    /// How many slots there are, the free ones included.
    fn count(&self) -> u16 {
        u16::try_from(self.ranges.len())
            .expect("internal: a raw area's slots are counted in 16 bits")
    }

    /// A slot free from `position` on over `ranges`, taken over them: the
    /// first of `wanted` that is, or else the lowest one, or else a new one.
    fn take(&mut self, position: u32, ranges: &[(u32, u32)], wanted: &[u16]) -> u16 {
        while let Some(Reverse((changed, taken, slot))) = self.changes.peek().copied()
            && changed <= position
        {
            #[cfg(test)]
            tests::count_steps(1);
            self.changes.pop();
            if taken {
                self.free.remove(&slot);
            } else {
                self.free.insert(slot);
            }
        }
        let mut own: Vec<(u32, u32)> = (ranges.iter().copied())
            .filter(|(_, end)| *end > position)
            .collect();
        match own.first_mut() {
            // Taken at once, so that the next value stored here finds another.
            Some((start, _)) => *start = position,
            None => own.push((position, position + 1)),
        }
        let slot = (wanted.iter().copied())
            .filter(|slot| self.free.contains(slot))
            .chain(self.free.iter().copied().take(SLOTS_TRIED))
            .find(|slot| self.is_free_over(*slot, &own))
            .unwrap_or_else(|| {
                let slot = self.count();
                self.ranges.push(BTreeMap::new());
                slot
            });
        self.free.remove(&slot);
        for (start, end) in own {
            if start > position {
                self.changes.push(Reverse((start, true, slot)));
            }
            self.changes.push(Reverse((end, false, slot)));
            self.ranges[usize::from(slot)].insert(start, end);
        }
        slot
    }

    /// Whether `slot` is taken at no position of `ranges`.
    fn is_free_over(&self, slot: u16, ranges: &[(u32, u32)]) -> bool {
        let taken = &self.ranges[usize::from(slot)];
        ranges.iter().all(|(start, end)| {
            #[cfg(test)]
            tests::count_steps(1);
            // The last taken range that begins before the end is the one that
            // ends last of those.
            (taken.range(..*end).next_back()).is_none_or(|(_, until)| until <= start)
        })
    }
}

/// For each value, the last phi a way brings it to, whose raw slot it takes
/// where that is free (`Allocator::slot_for`).
fn flows_into(graph: &Graph) -> Vec<Option<ValueId>> {
    let mut into = vec![None; graph.values.len()];
    for phi in graph.blocks.iter().flat_map(|block| &block.phis) {
        for input in &phi.inputs {
            if *input != phi.value {
                into[input.index()] = Some(phi.value);
            }
        }
    }
    into
}

/// The phi that defines `value` and its block, if one does.
fn phi_of(graph: &Graph, value: ValueId) -> Option<(&Block, &Phi)> {
    let definition = graph.values[value.index()];
    let super::graph::Place::Phi(index) = definition.place else {
        return None;
    };
    if definition.block == BlockId::REMOVED {
        return None;
    }
    let block = graph.block(definition.block);
    let phi = &block.phis[index];
    debug_assert_eq!(
        phi.value, value,
        "internal: a phi stands where it is defined"
    );
    Some((block, phi))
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
        Move::Store { from, .. } => Some(Place::Machine(Spot::Machine(from))),
        Move::Load { register, .. } | Move::CopyWordRaw { register, .. } => {
            Some(Place::Word(register))
        }
        Move::Transfer { from, .. } | Move::StoreWordRaw { from, .. } => Some(Place::Machine(from)),
        Move::StoreRaw { from, .. } | Move::TransferFloat { from, .. } => Some(Place::Float(from)),
        Move::LoadRaw { slot, .. } | Move::LoadWordRaw { slot, .. } => {
            Some(Place::Raw(RawSpot::Slot(slot)))
        }
        Move::CopyRaw { from, .. } => Some(Place::Raw(from)),
    }
}

/// The place `each` writes.
fn written_by(each: Move) -> Place {
    match each {
        Move::Store { register, .. } => Place::Word(register),
        Move::Load { into, .. } | Move::LoadWordRaw { into, .. } => {
            Place::Machine(Spot::Machine(into))
        }
        Move::Transfer { into, .. } => Place::Machine(into),
        Move::StoreRaw { slot, .. }
        | Move::StoreWordRaw { slot, .. }
        | Move::CopyWordRaw { slot, .. } => Place::Raw(RawSpot::Slot(slot)),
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
/// from there. Transfers, raw copies, and the stores and loads of a value
/// bound to no register between a machine register and its raw slot form
/// the cycles, every one of which has a move besides the loads: every other
/// move reads a place no move of an edge writes -- a frame word a load or a
/// copy into a raw slot reads is one its binding holds clean, which no store
/// writes -- or a place of a kind only these write. Neither scratch is ever
/// short: one place is saved at a time, the next cycle broken only once
/// every reader of the last is made, and a copy into a raw slot goes through a
/// float scratch register of its own, which holds nothing between two moves.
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
    // The moves left to make that read each place, and the one that writes
    // it: an edge holds as many moves as the merge holds values, so that a
    // move is looked at where the last reader of its place is made, and not
    // again at every other.
    let mut readers: HashMap<Place, Vec<usize>> = HashMap::new();
    let mut writer: HashMap<Place, usize> = HashMap::new();
    for (index, each) in moves.iter().enumerate() {
        if let Some(read) = read_by(*each) {
            readers.entry(read).or_default().push(index);
        }
        writer.insert(written_by(*each), index);
    }
    let mut left: HashMap<Place, usize> = (readers.iter())
        .map(|(place, reading)| (*place, reading.len()))
        .collect();
    // The moves whose place nobody reads any more, the first first.
    let mut ready: BinaryHeap<Reverse<usize>> = (moves.iter().enumerate())
        .filter(|(_, each)| !left.contains_key(&written_by(**each)))
        .map(|(index, _)| Reverse(index))
        .collect();
    let mut made = vec![false; moves.len()];
    let mut unmade = moves.len();
    // Where the search for a move of a cycle goes on: what it passed is made,
    // or a load, which is on none.
    let mut searched = 0;
    while unmade > 0 {
        #[cfg(test)]
        tests::count_steps(1);
        if let Some(Reverse(index)) = ready.pop() {
            let each = moves[index];
            made[index] = true;
            unmade -= 1;
            sequenced.push(each);
            if let Some(read) = read_by(each) {
                let count = left
                    .get_mut(&read)
                    .expect("internal: a move's place is counted");
                *count -= 1;
                if *count == 0
                    && let Some(writes) = writer.get(&read)
                {
                    ready.push(Reverse(*writes));
                }
            }
            continue;
        }
        // Every move left lies on a cycle: the first one's source is
        // saved, and every move that reads it reads the scratch.
        while made[searched] || matches!(moves[searched], Move::LoadWordRaw { .. }) {
            searched += 1;
            assert!(
                searched < moves.len(),
                "internal: a cycle leaves the raw slots it reads by a store or a copy"
            );
        }
        let (saved, scratch) = match moves[searched] {
            Move::Transfer { value, from, .. } | Move::StoreWordRaw { value, from, .. } => (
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
                unreachable!("internal: {other:?} is on a cycle of an edge's moves")
            }
        };
        let source = read_by(saved).expect("internal: a saved move reads its place");
        sequenced.push(saved);
        let reading: Vec<usize> = (readers.remove(&source).unwrap_or_default())
            .into_iter()
            .filter(|index| !made[*index])
            .collect();
        for index in &reading {
            match (&mut moves[*index], scratch) {
                (
                    Move::Transfer { from, .. } | Move::StoreWordRaw { from, .. },
                    Place::Machine(spot),
                ) => *from = spot,
                (Move::CopyRaw { from, .. }, Place::Raw(spot)) => *from = spot,
                (other, _) => {
                    unreachable!(
                        "internal: only a move of a cycle's kind reads its place: {other:?}"
                    )
                }
            }
        }
        left.insert(source, 0);
        left.insert(scratch, reading.len());
        let writes = writer
            .get(&source)
            .expect("internal: a cycle writes the place it reads");
        ready.push(Reverse(*writes));
    }
    sequenced
}

#[cfg(test)]
mod tests;
