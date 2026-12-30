//! Register allocation over the optimizing compiler's graph
//! (`docs/design/execution.md`, "One tier, an SSA graph, the macro
//! assembler"): a linear scan in the order values are defined, over the
//! positions `liveness` numbers, the kind of Maglev's straight-forward
//! allocator -- each block entered with the state its way in leaves, a
//! merge's state decided where it is first reached and every way into it
//! given the moves that bring its own state there.
//!
//! **Where a value is.** A value is in one of `Roles::allocatable`, in its
//! slot, or in both. The slot is one word of the frame for the value's whole
//! life, whatever runs meanwhile and whichever registers are bound to it: a
//! frame node runs code that keeps no machine register, so that what lives
//! past one is stored there before the first it meets, once, and every later
//! node finds it. Within a stretch without one, when no register is free,
//! the value whose next use in a register is farthest is stored so too, and
//! a later use loads it. Two kinds of values need no slot given: the body's
//! own arguments, receiver and current class lie in the words their caller
//! put them in, which nothing writes while the frame lives, and a constant
//! is made again where it is read (`Location::Constant`). A register that
//! blocks name by reference is the one exception (`Graph::shared`): its word
//! may change under the code, so that a value read from it is one like any
//! other, and an interrupt point describes the register by that word.
//!
//! The slots lie in the frame's area past its registers
//! (`r[vm.machine.raw-area]`), given out by one pool for tagged words and
//! one for doubles (`SlotPool`), so that no slot ever holds both.
//!
//! **At a merge** every way brings a value to the same places. It enters in
//! its slot where every way has it there already, or one has and it lives
//! past a frame node the merge leads to; a value that lives through a loop
//! past a frame node enters the head there, so that it is stored once,
//! before the loop, and one a loop changes is stored where its phi's inputs
//! are. It enters in a register where it is read in one before the next
//! frame node, or lies nowhere else. A phi takes the slot of what a way
//! brings it where that is free (`Allocator::slot_for`), so that the way
//! moves nothing.
//!
//! **Interrupt points.** A point finds each value its description names, or its
//! template reads, where it is, and stores nothing for it: in its slot, as a
//! constant, or in a machine register (`PointPlaces`). The exit saves every
//! machine register, so that a poll and a trap leave them as they are; a frame
//! node leaves one only where its instruction runs again, and only a register
//! that neither a template nor what its call reaches writes
//! (`Roles::takes_operand`). A value named where its callee delivers lives into
//! the call and so is in its slot. Every tagged word the code past a frame node
//! goes on with is named to the collector, a register's or not
//! (`PointPlaces::word_slots`, `StandingValues`), and no other word of the area
//! is.
//!
//! **A `Float64`** (`r[vm.machine.raw-area]`) is in one of
//! `Roles::float_allocatable` or in its slot, which the collector never
//! reads. It is in its slot at every frame node that names it and at every
//! merge, whose ways leave it there.
//!
//! Nothing here emits code, and no move takes a temporary but the idioms'
//! scratch register (`Spot::Scratch`) and the float scratch registers
//! (`Roles::float_scratch`), as `Roles::allocatable` requires.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::rc::Rc;

use ns_assembler::{FloatRegister, Register};

use super::description::FrameSlot;
use super::graph::HeaderBinding;
use super::graph::{Block, BlockId, Graph, Node, Phi, Representation, ScopeId, ValueId};
use super::liveness::{
    BoundRegisters, EntryBindings, Intervals, PointKind, Positions, UnnamedThere, poll_target,
};
use super::plan::EliminatedId;
use super::tries::{ValueSet, ValueSets};
use crate::heap::Immediate;
use crate::jit::macro_assembler::Roles;

/// Where a value is at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Location {
    Register(Register),
    /// A `Float64` in one of `Roles::float_allocatable`.
    FloatRegister(FloatRegister),
    /// A tagged value in this word of the frame: the slot it was given, or
    /// the word its caller left it in.
    Slot(FrameSlot),
    /// A `Float64` in the word of the frame's area this many words above the
    /// stack pointer.
    RawSlot(u16),
    /// Nowhere: the word the value is, made where it is read.
    Constant(u64),
    /// A block the compile never creates, which an exit that finds it
    /// live materializes (`docs/design/execution.md`, "Inlining"): a
    /// register's location in an interrupt point's metadata, never a
    /// value's in the allocation, which holds the block's `nil` like any
    /// other constant.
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

/// A place a copy from slot to slot reads or writes, `Slot` numbering a
/// tagged value's as a word of the frame and a `Float64`'s as one of its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SlotSpot<Slot> {
    Slot(Slot),
    /// The float scratch register that holds a slot's word while a cycle of
    /// copies is broken (`Roles::float_scratch`'s second; the copy itself
    /// goes through the first).
    Scratch,
}

/// One move the code at a position makes, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    /// Copies `value` from one machine register to another.
    Transfer {
        value: ValueId,
        from: Spot,
        into: Spot,
    },
    /// Stores the tagged `value`, held in `from`, into its slot.
    StoreWord {
        value: ValueId,
        from: Spot,
        slot: FrameSlot,
    },
    /// Loads the tagged `value` from the word it lies in.
    LoadWord {
        value: ValueId,
        slot: FrameSlot,
        into: Register,
    },
    /// Copies the tagged `value` from one word to another, through a float
    /// scratch register.
    CopyWord {
        value: ValueId,
        from: SlotSpot<FrameSlot>,
        into: SlotSpot<FrameSlot>,
    },
    /// Makes the constant `value`, whose word is `word`, in `into`.
    LoadConstant {
        value: ValueId,
        word: u64,
        into: Register,
    },
    /// Stores the constant `value`, whose word is `word`, into `slot`: what
    /// a way brings a phi.
    StoreConstant {
        value: ValueId,
        word: u64,
        slot: FrameSlot,
    },
    /// Stores the `Float64` `value`, held in `from`, into its slot.
    StoreRaw {
        value: ValueId,
        from: FloatRegister,
        slot: u16,
    },
    /// Loads the `Float64` `value` from its slot into `into`.
    LoadRaw {
        value: ValueId,
        slot: u16,
        into: FloatRegister,
    },
    /// Copies the `Float64` `value` from one slot to another, through a
    /// float scratch register.
    CopyRaw {
        value: ValueId,
        from: SlotSpot<u16>,
        into: SlotSpot<u16>,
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
    /// The `Float64`s in float registers.
    pub(crate) floats: Vec<(FloatRegister, ValueId)>,
    /// The values that lie elsewhere, in a register besides or not: in a slot,
    /// in a caller's word, or as a constant (`Allocation::stored_at`).
    pub(crate) stored: ValueSet,
}

/// Where an interrupt point finds what its description names and its template
/// reads. It stores nothing itself: what it needs in a slot, a move before it
/// has stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointPlaces {
    pub(crate) position: u32,
    pub(crate) block: BlockId,
    pub(crate) kind: PointKind,
    /// Each register whose value the point names (`liveness::unnamed_there`),
    /// ascending, with the value and where it is. One value is in one place,
    /// however many registers are bound to it.
    pub(crate) registers: Vec<(u16, ValueId, Location)>,
    /// A frame node's operands, in the order of its reads: each register and
    /// where its value is, in its slot or in a machine register no template
    /// computes in.
    pub(crate) operands: Vec<(u16, Location)>,
    /// The words the tagged values lie in that the code past a frame node, or
    /// a description after it, goes on with whatever blocks the frame made:
    /// what the collector reads of the frame beside what the description
    /// names. None at a poll and a trap, whose are `StandingValues`'.
    pub(crate) word_slots: Vec<FrameSlot>,
    /// What the point leaves unnamed.
    pub(crate) unnamed: Rc<UnnamedThere>,
}

/// Where every value is at every position, and the moves and stores the
/// code makes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Allocation {
    pub(crate) positions: Positions,
    /// For each value, where it is from each of these positions on, in
    /// ascending order: its definition, each block it enters, each move.
    pub(crate) location_at: Vec<Vec<(u32, Location)>>,
    /// What each interrupt point finds where, in the order of the positions.
    pub(crate) points: Vec<PointPlaces>,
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
    /// Each value's slot in the frame's area, counted from its first word, by
    /// the value's id, `None` for a value never stored.
    pub(crate) slot_of: Vec<Option<u16>>,
    /// The area's size in words: one past the highest slot, or past the last
    /// word in it that no value is given (`Graph::fixed`).
    pub(crate) slots: u16,
    /// Where the area begins in the frame (`Graph::raw_start`).
    pub(crate) area: u32,
    /// Whether a slot lies past the last word a description can name: the
    /// allocation holds nothing to emit, and the compile is refused.
    pub(crate) too_wide: bool,
    /// What the code past each trap and each poll reads, by its position:
    /// where a frame that stands there keeps it (`StandingValues`).
    pub(crate) standing_at: BTreeMap<u32, StandingValues>,
    /// The allocatable registers a frame node's template and the call it makes
    /// leave alone until neither can refuse (`Roles::takes_operand`).
    pub(crate) operand_registers: Vec<Register>,
    /// Where each value lies without a machine register, by its id: in its
    /// slot, in its caller's word, or as a constant. A property of the value,
    /// so that a block's top need only say which values lie there
    /// (`Entry::stored`). `None` for one never stored.
    lies: Vec<Option<Location>>,
    /// What keeps `Entry::stored`, and what two of them share once.
    sets: ValueSets,
    /// Which value each register is bound to at each block's top
    /// (`liveness::entry_bindings`).
    pub(crate) bindings_at: Rc<EntryBindings>,
    ranges: Vec<Vec<(u32, u32)>>,
    /// `Intervals::needed_at`'s.
    needed: Option<Vec<Vec<(u32, u32)>>>,
}

/// Where the tagged words lie that the code at a poll or a trap goes on
/// reading, for a frame that stands there while a collection runs. A
/// `Float64`'s bits, in a float register or a slot, are none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StandingValues {
    /// The machine registers that hold one, a bit a register's number.
    pub(crate) registers: u32,
    /// The words of the frame that hold one.
    pub(crate) words: Vec<FrameSlot>,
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

    /// Whether code past `position` reads `value` or a description names it.
    pub(crate) fn live_at(&self, value: ValueId, position: u32) -> bool {
        self.ranges[value.index()]
            .iter()
            .any(|(start, end)| *start <= position && position < *end)
    }

    /// Whether `value`, live at `position`, is so for more than a block the
    /// frame may never have made (`Intervals::needed_at`).
    pub(crate) fn needed_at(&self, value: ValueId, position: u32) -> bool {
        let ranges = self.needed.as_ref().unwrap_or(&self.ranges);
        super::liveness::range_end(&ranges[value.index()], position).is_some()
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
                    Location::Slot(_)
                    | Location::Constant(_)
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
                            Location::Slot(_)
                            | Location::Constant(_)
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

    /// The values `entry` holds without a machine register, ascending, and
    /// where each lies.
    pub(crate) fn stored_at(&self, entry: &Entry) -> impl Iterator<Item = (ValueId, Location)> {
        (self.sets.values(entry.stored).into_iter()).map(|value| (value, self.lies_at(value)))
    }

    /// Where `value`, stored before, lies without a machine register.
    fn lies_at(&self, value: ValueId) -> Location {
        self.lies[value.index()].expect("internal: a value stored lies somewhere")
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
/// (`Allocator`'s `FLOATS`), so that no position asks after a `Float64`: a
/// copy computing no `Float` pays nothing for them
/// (`docs/design/execution.md`, "What unboxed floats moved").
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
    // A graph made by hand has no layout: its area begins past its registers.
    let area = if graph.scopes.is_empty() {
        u32::try_from(intervals.register_count).expect("internal: registers are few")
    } else {
        graph.raw_start
    };
    let without_slot = without_slot(graph);
    let mut allocator = Allocator::<FLOATS> {
        graph,
        intervals,
        allocatable: roles.allocatable,
        survivors: roles.survive_leaf_calls,
        takes_operand: roles
            .allocatable
            .iter()
            .map(|register| roles.takes_operand(*register))
            .collect(),
        float_allocatable,
        float_survivors,
        words: SlotPool::default(),
        doubles: SlotPool::default(),
        slots: SlotNumbers::of_area(area, graph.fixed.words()),
        flows_into: flows_into(graph),
        way_of: ways_into_merges(graph),
        without_slot: without_slot.clone(),
        ending: Ending::of_ranges(&intervals.ranges),
        next_uses: NextUses::of_intervals(intervals, |value| FLOATS && graph.is_float(value)),
        recorded_in_registers: ValueSet::default(),
        state: State::empty(roles.allocatable.len(), float_allocatable.len()),
        bindings: BoundRegisters::new(intervals.register_count),
        exits: BTreeMap::new(),
        allocation: Allocation {
            positions: intervals.positions.clone(),
            location_at: vec![Vec::new(); graph.values.len()],
            points: Vec::new(),
            moves: BTreeMap::new(),
            entries: vec![None; graph.blocks.len()],
            allocatable: roles.allocatable,
            survive_leaf_calls: roles.survive_leaf_calls,
            float_allocatable,
            float_survive_leaf_calls: float_survivors,
            slot_of: vec![None; graph.values.len()],
            slots: 0,
            area,
            too_wide: false,
            standing_at: BTreeMap::new(),
            operand_registers: (roles.allocatable.iter().copied())
                .filter(|register| roles.takes_operand(*register))
                .collect(),
            lies: without_slot,
            sets: intervals.sets.clone(),
            bindings_at: Rc::clone(&intervals.entry_bindings),
            ranges: intervals.ranges.clone(),
            needed: intervals.needed.clone(),
        },
    };
    for block in &intervals.positions.order {
        allocator.block(*block);
    }
    debug_assert!(
        allocator.exits.is_empty(),
        "internal: every way into a block was taken"
    );
    allocator.allocation.slots = allocator.slots.end();
    allocator.allocation
}

/// For each block, which way into its successor it is, where that is a merge
/// (`Allocator::way_of`), found with one look at each way.
fn ways_into_merges(graph: &Graph) -> Vec<usize> {
    let mut way_of = vec![usize::MAX; graph.blocks.len()];
    for block in graph.blocks.iter().filter(|block| merges(block)) {
        for (way, predecessor) in block.predecessors.iter().enumerate() {
            #[cfg(test)]
            tests::count_steps(1);
            way_of[predecessor.index()] = way;
        }
    }
    way_of
}

/// Whether the state at the top of `block` is decided there and brought about
/// on each way in (`Allocator::merge`), rather than being that of its one way
/// in: where several ways meet, and where phis take what one brings. The
/// builder makes a loop's head of a block only a jump back reaches, whose phis
/// have one input.
fn merges(block: &Block) -> bool {
    block.predecessors.len() > 1 || !block.phis.is_empty()
}

/// For each value, where it lies from its definition on without a slot of its
/// own: a constant nowhere, the nil an eliminated block's register holds too,
/// and what the caller left in the body's own frame in that word, but for a
/// register blocks share, whose word they may write.
fn without_slot(graph: &Graph) -> Vec<Option<Location>> {
    let mut found = vec![None; graph.values.len()];
    for node in graph.blocks.iter().flat_map(|block| &block.nodes) {
        match node {
            Node::Constant { value, word } => {
                found[value.index()] = Some(Location::Constant(*word));
            }
            Node::EliminatedBlock { value, .. } => {
                found[value.index()] = Some(Location::Constant(Immediate::NIL.bits()));
            }
            Node::Receiver { value } if !graph.scopes.is_empty() => {
                let own = graph.scope(ScopeId::ROOT);
                let word = own.header_register(HeaderBinding::Receiver);
                found[value.index()] = Some(Location::Slot(FrameSlot(word)));
            }
            Node::FrameRead { register, value } if !graph.shared.contains(*register) => {
                found[value.index()] = Some(Location::Slot(FrameSlot(*register)));
            }
            _ => {}
        }
    }
    found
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
    /// The values found without a machine register, where `Allocation::lies`
    /// says. A value in a register may be here besides.
    stored: ValueSet,
}

impl State {
    fn empty(registers: usize, float_registers: usize) -> State {
        State {
            machine: vec![None; registers],
            floats: vec![None; float_registers],
            stored: ValueSet::default(),
        }
    }

    /// The index of the machine register that holds `value`.
    fn register_of(&self, value: ValueId) -> Option<usize> {
        self.machine.iter().position(|held| *held == Some(value))
    }

    /// The index of the float register that holds `value`.
    fn float_register_of(&self, value: ValueId) -> Option<usize> {
        self.floats.iter().position(|held| *held == Some(value))
    }
}

/// The linear scan's state. `FLOATS` says whether the graph holds a
/// `Float64`: instantiated without, the allocator never asks a value's
/// representation and runs no float register's bookkeeping.
struct Allocator<'graph, const FLOATS: bool> {
    graph: &'graph Graph,
    intervals: &'graph Intervals,
    allocatable: &'static [Register],
    survivors: usize,
    /// Whether a frame node's operand may lie in each of `allocatable`
    /// (`Roles::takes_operand`), and with it what its description names where
    /// its instruction runs again.
    takes_operand: Vec<bool>,
    float_allocatable: &'static [FloatRegister],
    /// How many of `float_allocatable`'s last registers a leaf call keeps.
    float_survivors: usize,
    /// The slots of tagged values and those of `Float64`s, numbered together.
    words: SlotPool,
    doubles: SlotPool,
    slots: SlotNumbers<'graph>,
    /// For each value, the phi it is brought to (`flows_into`).
    flows_into: Vec<Option<ValueId>>,
    /// For each block, which way into the merge it leads to it is: a way into
    /// a merge leaves a block with that way alone, so that it is one of one.
    way_of: Vec<usize>,
    /// Where each value lies that needs no slot (`without_slot`).
    without_slot: Vec<Option<Location>>,
    /// Where the values' ranges end, so that a node looks at the values that
    /// die there and at no other.
    ending: Ending,
    /// Which values are read next in a register, for the heads of loops.
    next_uses: NextUses,
    /// The values whose last record (`Allocation::location_at`) places them
    /// in a machine register: of those a block is entered with elsewhere, the
    /// ones recorded there.
    recorded_in_registers: ValueSet,
    state: State,
    /// Which value each bytecode register is bound to here.
    bindings: BoundRegisters,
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

    /// Where `value` lies without a machine register in `state`, if it does.
    fn stored_in(&self, state: &State, value: ValueId) -> Option<Location> {
        (self.allocation.sets)
            .contains(state.stored, value)
            .then(|| self.allocation.lies_at(value))
    }

    /// Where `value` lies here without a machine register, if it does.
    fn stored(&self, value: ValueId) -> Option<Location> {
        self.stored_in(&self.state, value)
    }

    /// Notes that `value` lies from here on where `Allocation::lies` says.
    fn note_stored(&mut self, value: ValueId) {
        (self.allocation.sets).insert(&mut self.state.stored, value);
    }

    /// Records that `value` is at `location` from `position` on, unless the
    /// last record says so already: a value that stays where it is costs
    /// nothing at a block's top or at a frame node.
    fn record(&mut self, value: ValueId, position: u32, location: Location) {
        let records = &mut self.allocation.location_at[value.index()];
        if records.last().is_none_or(|(_, last)| *last != location) {
            #[cfg(test)]
            tests::count_steps(1);
            records.push((position, location));
            let sets = &mut self.allocation.sets;
            match location {
                Location::Register(_) | Location::FloatRegister(_) => {
                    sets.insert(&mut self.recorded_in_registers, value);
                }
                Location::Slot(_)
                | Location::RawSlot(_)
                | Location::Constant(_)
                | Location::EliminatedBlock(_) => {
                    sets.remove(&mut self.recorded_in_registers, value);
                }
            }
        }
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

    /// The first frame node at or after `position`, in the blocks' order.
    fn next_frame(&self, position: u32) -> u32 {
        let frames = &self.intervals.frames;
        frames
            .get(frames.partition_point(|frame| *frame < position))
            .copied()
            .unwrap_or(u32::MAX)
    }

    /// Whether `value`, live at `position`, is read in a machine register
    /// before the next frame node, which keeps none.
    fn is_read_soon(&self, value: ValueId, position: u32) -> bool {
        self.intervals.next_register_use(value, position) < self.next_frame(position)
    }

    /// Whether `value`, live at `position`, lives past the next frame node.
    fn crosses_a_frame(&self, value: ValueId, position: u32) -> bool {
        let next = self.next_frame(position);
        next != u32::MAX
            && self
                .intervals
                .range_end(value, position)
                .is_some_and(|end| end > next + 1)
    }

    fn block(&mut self, block: BlockId) {
        self.enter(block);
        self.bindings.enter(&self.intervals.entry_bindings, block);
        let node_count = self.graph.block(block).nodes.len();
        for index in 0..node_count {
            self.node(block, index);
        }
        self.end(block);
    }

    fn enter(&mut self, block: BlockId) {
        let entry = self.positions().entry(block);
        let data = self.graph.block(block);
        if block.index() == 0 {
            assert!(
                data.predecessors.is_empty(),
                "internal: the entry block has no way in"
            );
            self.state = State::empty(self.allocatable.len(), self.float_allocatable.len());
        } else if merges(data) {
            self.merge(block);
        } else {
            let mut state = self
                .exits
                .remove(&(data.predecessors[0], block))
                .expect("internal: a block's one way in comes before it");
            free_dead_slots(&mut state.machine, self.intervals, entry);
            free_dead_slots(&mut state.floats, self.intervals, entry);
            let live = self.intervals.live_in[block.index()];
            state.stored = self.allocation.sets.intersection(state.stored, live);
            self.state = state;
        }
        let found = self.entry_of_state();
        // What is in a register is there; the rest where it lies without. A
        // value stays recorded where it was, and a phi is recorded first here.
        let moved = (self.allocation.sets).common(found.stored, self.recorded_in_registers);
        let phis = (self.graph.block(block).phis.iter()).map(|phi| phi.value);
        for value in phis.chain(moved) {
            if self.state.register_of(value).is_none()
                && let Some(location) = self.stored(value)
            {
                self.record(value, entry, location);
            }
        }
        for (register, value) in &found.machine {
            self.record(*value, entry, Location::Register(*register));
        }
        for (register, value) in &found.floats {
            self.record(*value, entry, Location::FloatRegister(*register));
        }
        self.allocation.entries[block.index()] = Some(found);
    }

    /// Decides the state at the top of `merge`, reached first now, from
    /// the ways in already taken, and gives each of them its moves.
    ///
    /// It looks at the phis, at the values some way has in a register alone,
    /// and at those the code past the merge reads in one soonest. Every other
    /// value lies where it lay on every way, and goes on there.
    fn merge(&mut self, merge: BlockId) {
        let graph = self.graph;
        let intervals = self.intervals;
        let entry = self.positions().entry(merge);
        let defined = self.positions().phi_definition(merge);
        let block = graph.block(merge);
        // The ways that come later in the order lead back here.
        let (taken, back): (Vec<_>, Vec<_>) = (block.predecessors.iter().copied().enumerate())
            .partition(|(_, predecessor)| {
                #[cfg(test)]
                tests::count_steps(1);
                self.exits.contains_key(&(*predecessor, merge))
            });
        assert!(
            !taken.is_empty(),
            "internal: a merge is reached after a way into it"
        );
        let heads_a_loop = !back.is_empty();
        // What lies without a register on every way goes on so, and a value
        // live here that does not lies in one on the way that lacks it.
        let mut stored = intervals.live_in[merge.index()];
        for (_, predecessor) in &taken {
            #[cfg(test)]
            tests::count_steps(1);
            let exit = self.exits[&(*predecessor, merge)].stored;
            stored = self.allocation.sets.intersection(stored, exit);
        }
        // Whether each way taken has what it brings of a value in its slot:
        // on all of them, and on any.
        let in_slot = |brought: &dyn Fn(usize) -> ValueId| {
            let mut ways = taken.iter().map(|(way, predecessor)| {
                #[cfg(test)]
                tests::count_steps(1);
                let exit = &self.exits[&(*predecessor, merge)];
                matches!(
                    self.stored_in(exit, brought(*way)),
                    Some(Location::Slot(_) | Location::RawSlot(_))
                )
            });
            let first = ways.next().unwrap_or(false);
            ways.fold((first, first), |(all, any), way| (all && way, any || way))
        };
        let sets = &self.allocation.sets;
        let in_registers = |predecessor: &BlockId| {
            let exit = &self.exits[&(*predecessor, merge)];
            (exit.machine.iter().chain(&exit.floats)).filter_map(|value| *value)
        };
        let mut unstored: Vec<ValueId> = (taken.iter())
            .flat_map(|(_, predecessor)| in_registers(predecessor))
            .filter(|value| {
                sets.contains(intervals.live_in[merge.index()], *value)
                    && !sets.contains(stored, *value)
            })
            .collect();
        unstored.sort_unstable();
        unstored.dedup();
        // Each value live at the top that must be in a slot, and each that
        // may enter in a register: where it is read next in one, its place
        // among those read there, and whether it lies nowhere else.
        let mut slotted: Vec<ValueId> = Vec::new();
        let mut registered: Vec<(u32, (bool, u32), ValueId, bool)> = Vec::new();
        let entering = (block.phis.iter())
            .map(|phi| (phi.value, Some(phi)))
            .chain(unstored.into_iter().map(|value| (value, None)));
        for (place, (value, phi)) in (0..).zip(entering) {
            #[cfg(test)]
            tests::count_steps(1);
            if self.is_float(value) {
                slotted.push(value);
                continue;
            }
            let crosses = self.crosses_a_frame(value, defined);
            // One a block alone may keep lies in its slot, whose word is no
            // value where the frame made no such block: no register takes it
            // (`store_retained`).
            let for_a_block = !intervals.needed_at(value, defined);
            let lies = match phi {
                Some(_) if for_a_block => true,
                Some(phi) => {
                    let (all, any) = in_slot(&|way| phi.inputs[way]);
                    if heads_a_loop {
                        // What a way back brings lies in its slot where the
                        // loop made it before a frame node, and in a register
                        // where it made it after the last.
                        all && back.iter().all(|(way, _)| {
                            #[cfg(test)]
                            tests::count_steps(1);
                            let input = phi.inputs[*way];
                            input == value || self.is_stored_when_made(input)
                        })
                    } else {
                        all || any && crosses
                    }
                }
                // Some way lacks it.
                None => {
                    let (_, any) = in_slot(&|_| value);
                    for_a_block || crosses && (any || heads_a_loop)
                }
            };
            if lies {
                slotted.push(value);
            }
            let brought_in_a_register = || {
                taken.iter().any(|(way, predecessor)| {
                    #[cfg(test)]
                    tests::count_steps(1);
                    let brought = phi.map_or(value, |phi| phi.inputs[*way]);
                    let exit = &self.exits[&(*predecessor, merge)];
                    exit.register_of(brought).is_some()
                })
            };
            if !lies
                || !for_a_block
                    && self.is_read_soon(value, defined)
                    && (heads_a_loop || brought_in_a_register())
            {
                let next = intervals.next_register_use(value, defined);
                // The phis come first, and then the others by their ids.
                let place = (phi.is_none(), phi.map_or(value.0, |_| place));
                registered.push((next, place, value, lies));
            }
        }
        // Of the values stored on every way, those read in a register before
        // the next frame node, which some way has in one or, at a loop's head,
        // the turns would load again: no more than there are registers.
        let capacity = self.allocatable.len();
        let loaded: Vec<ValueId> = if heads_a_loop {
            let before = self.next_frame(defined);
            let (sets, next_uses) = (&self.allocation.sets, &mut self.next_uses);
            next_uses.soonest(defined, before, capacity, |value| {
                sets.contains(stored, value)
            })
        } else {
            let mut held: Vec<ValueId> = (taken.iter())
                .flat_map(|(_, predecessor)| in_registers(predecessor))
                .filter(|value| {
                    sets.contains(stored, *value)
                        && !self.is_float(*value)
                        && intervals.needed_at(*value, defined)
                        && self.is_read_soon(*value, defined)
                })
                .collect();
            held.sort_unstable();
            held.dedup();
            held
        };
        for value in loaded {
            let next = intervals.next_register_use(value, defined);
            registered.push((next, (true, value.0), value, true));
        }
        registered.sort_unstable();
        // The values used soonest take the registers, each where the first
        // way in has it if that one is free.
        let mut machine: Vec<Option<ValueId>> = vec![None; capacity];
        let inputs: HashMap<ValueId, &Phi> =
            (block.phis.iter()).map(|phi| (phi.value, phi)).collect();
        let (first_way, first) = taken[0];
        let mut unplaced = Vec::new();
        for (place, (_, _, value, lies)) in registered.into_iter().enumerate() {
            if place >= capacity {
                if !lies {
                    slotted.push(value);
                }
                continue;
            }
            let brought = (inputs.get(&value)).map_or(value, |phi| phi.inputs[first_way]);
            let preferred = self.exits[&(first, merge)]
                .register_of(brought)
                .filter(|index| machine[*index].is_none());
            match preferred {
                Some(index) => machine[index] = Some(value),
                None => unplaced.push(value),
            }
        }
        for value in unplaced {
            let index = machine
                .iter()
                .position(Option::is_none)
                .expect("internal: as many registers as values to place");
            machine[index] = Some(value);
        }
        for value in slotted {
            self.slot_for(value, entry);
            self.allocation.sets.insert(&mut stored, value);
        }
        self.state = State {
            machine,
            floats: vec![None; self.float_allocatable.len()],
            stored,
        };
        // Recorded now, so that the ways in see it.
        self.allocation.entries[merge.index()] = Some(self.entry_of_state());
        for (way, predecessor) in taken {
            assert!(
                graph.block(predecessor).successors().len() == 1,
                "internal: a way into a merge leaves a block with that way alone"
            );
            let exit = self
                .exits
                .remove(&(predecessor, merge))
                .expect("internal: a way taken");
            let moves = self.edge_moves(way, merge, &exit);
            let position = self.positions().end_definition(predecessor);
            self.push_moves(position, moves);
        }
    }

    /// Whether `value` lives past a frame node behind its definition, so that
    /// it lies in its slot from there on.
    fn is_stored_when_made(&self, value: ValueId) -> bool {
        let ranges = &self.intervals.ranges[value.index()];
        self.without_slot[value.index()].is_none()
            && ranges
                .first()
                .is_some_and(|(start, _)| self.crosses_a_frame(value, *start))
    }

    /// The moves that bring `exit`, the state the block of the way in `way`
    /// leaves with, to the state `merge` is entered with: each value into the
    /// register it enters in and into the slot it enters in, all of them one
    /// parallel move (`parallel`), since a loop phi's old value, which its slot
    /// or register holds on the back edge, may be another phi's input there. A
    /// value that lies where the merge has it, and is no phi's, is not looked
    /// at.
    ///
    /// Every place a way may bring a value in has a move into every place the
    /// merge may ask it in. A phi's inputs are of its representation, so that
    /// a `Float64` is brought in a float register or its slot, and asked in a
    /// slot alone. A tagged value is brought in a machine register, in a word
    /// of the frame or as a constant, and asked in a register or its slot.
    fn edge_moves(&self, way: usize, merge: BlockId, exit: &State) -> Vec<Move> {
        let block = self.graph.block(merge);
        let inputs: HashMap<ValueId, ValueId> = (block.phis.iter())
            .map(|phi| (phi.value, phi.inputs[way]))
            .collect();
        let brought = |value: ValueId| inputs.get(&value).copied().unwrap_or(value);
        let entry = self.allocation.entries[merge.index()]
            .as_ref()
            .expect("internal: the merge's state is decided");
        let unplaced = |value: ValueId| -> ! {
            panic!("internal: {value:?}, live into {merge:?}, is placed on every way in")
        };
        let mut moves = Vec::new();
        for (into, value) in &entry.machine {
            let value = brought(*value);
            if let Some(index) = exit.register_of(value) {
                let from = self.allocatable[index];
                if from != *into {
                    moves.push(Move::Transfer {
                        value,
                        from: Spot::Machine(from),
                        into: Spot::Machine(*into),
                    });
                }
                continue;
            }
            match self.stored_in(exit, value) {
                Some(location) => moves.push(load(value, location, *into)),
                None => unplaced(value),
            }
        }
        let sets = &self.allocation.sets;
        let phis = (block.phis.iter())
            .map(|phi| phi.value)
            .filter(|value| sets.contains(entry.stored, *value));
        let mut placed: Vec<ValueId> = sets.beyond(entry.stored, exit.stored);
        placed.extend(phis);
        placed.sort_unstable();
        placed.dedup();
        for value in placed {
            #[cfg(test)]
            tests::count_steps(1);
            let location = self.allocation.lies_at(value);
            let source = brought(value);
            let held = self.stored_in(exit, source);
            if held == Some(location) {
                continue;
            }
            let register = (exit.register_of(source)).map(|index| self.allocatable[index]);
            let double =
                (exit.float_register_of(source)).map(|index| self.float_allocatable[index]);
            moves.push(match (location, held, register, double) {
                (Location::RawSlot(slot), _, _, Some(from)) => Move::StoreRaw {
                    value: source,
                    from,
                    slot,
                },
                (Location::RawSlot(slot), Some(Location::RawSlot(from)), _, _) => Move::CopyRaw {
                    value: source,
                    from: SlotSpot::Slot(from),
                    into: SlotSpot::Slot(slot),
                },
                (Location::Slot(slot), Some(Location::Constant(word)), _, _) => {
                    Move::StoreConstant {
                        value: source,
                        word,
                        slot,
                    }
                }
                (Location::Slot(slot), _, Some(from), _) => Move::StoreWord {
                    value: source,
                    from: Spot::Machine(from),
                    slot,
                },
                (Location::Slot(slot), Some(Location::Slot(from)), _, _) => Move::CopyWord {
                    value: source,
                    from: SlotSpot::Slot(from),
                    into: SlotSpot::Slot(slot),
                },
                _ => unplaced(source),
            });
        }
        parallel(moves)
    }

    /// Frees every register whose value is dead at `position`.
    fn free_dead(&mut self, position: u32) {
        let intervals = self.intervals;
        free_dead_slots(&mut self.state.machine, intervals, position);
        free_dead_slots(&mut self.state.floats, intervals, position);
        while let Some(value) = self.ending.next_until(position) {
            #[cfg(test)]
            tests::count_steps(1);
            // It may have come to live again at a block's top since.
            if !intervals.live_at(value, position) {
                self.allocation.sets.remove(&mut self.state.stored, value);
            }
            let ranges = &intervals.ranges[value.index()];
            if ranges.last().is_some_and(|(_, end)| *end <= position) {
                let recorded = &mut self.recorded_in_registers;
                self.allocation.sets.remove(recorded, value);
            }
        }
    }

    /// A register for a value at `free_at`: one empty or whose value is
    /// dead there, or else the one whose value is next used in a register
    /// farthest from `position`, that value stored into its slot there.
    /// `protected` keeps its values where they are.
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
            })
            .max_by_key(|index| {
                let value = self.state.machine[*index].expect("internal: every register is taken");
                intervals.next_register_use(value, position)
            })
            .expect("internal: a register holds a value that may go to its slot");
        self.store_away(victim, position, moves);
        victim
    }

    /// Empties the register at `index`, whose value is found without it from
    /// `position` on.
    fn store_away(&mut self, index: usize, position: u32, moves: &mut Vec<Move>) {
        let location = self.store_word(index, position, moves);
        let value = self.state.machine[index]
            .take()
            .expect("internal: a register emptied holds a value");
        self.record(value, position, location);
    }

    /// Where the value in the register at `index` lies without it, stored into
    /// its slot at `position` unless it lies somewhere already.
    fn store_word(&mut self, index: usize, position: u32, moves: &mut Vec<Move>) -> Location {
        let value = self.state.machine[index].expect("internal: a register stored holds a value");
        if let Some(location) = self.stored(value) {
            return location;
        }
        let location = self.slot_for(value, position);
        let Location::Slot(slot) = location else {
            unreachable!("internal: a tagged value's slot is a word");
        };
        moves.push(Move::StoreWord {
            value,
            from: Spot::Machine(self.allocatable[index]),
            slot,
        });
        self.note_stored(value);
        location
    }

    /// Puts `value` in a register at `position`, loading it from where it lies
    /// if none holds it.
    fn ensure_register(
        &mut self,
        value: ValueId,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) {
        if self.state.register_of(value).is_some() {
            return;
        }
        let location = (self.stored(value))
            .unwrap_or_else(|| panic!("internal: {value:?} is used where it is not placed"));
        let index = self.take_register(position, position, protected, moves);
        let into = self.allocatable[index];
        moves.push(load(value, location, into));
        self.state.machine[index] = Some(value);
        self.record(value, position, Location::Register(into));
    }

    /// The slot of `value`, given one at `position` the first time it is
    /// asked for: the one a phi and what a way brings it share, where that is
    /// free, so that the way moves nothing, and otherwise the lowest free one
    /// (`SlotPool`).
    ///
    /// The phis `value` goes to are followed through one another, up to
    /// `PHIS_FOLLOWED`: two values a loop hands on through several phis,
    /// each taking the slot of the next phi alone, would take each other's
    /// and be exchanged on the way back.
    fn slot_for(&mut self, value: ValueId, position: u32) -> Location {
        if let Some(location) = self.allocation.lies[value.index()] {
            return location;
        }
        let double = self.is_float(value);
        let brought = phi_of(self.graph, value).map(|(_, phi)| phi.inputs.as_slice());
        let onward = std::iter::successors(self.flows_into[value.index()], |phi| {
            self.flows_into[phi.index()]
        });
        let shared: Vec<u16> = (brought.unwrap_or_default().iter().copied())
            .chain(onward.take(PHIS_FOLLOWED))
            .filter_map(|other| {
                self.allocation
                    .slot_of
                    .get(other.index())
                    .copied()
                    .flatten()
            })
            .collect();
        let ranges = &self.intervals.ranges[value.index()];
        let pool = if double {
            &mut self.doubles
        } else {
            &mut self.words
        };
        let slot = pool.take(position, ranges, &shared, &mut self.slots);
        self.allocation.slot_of[value.index()] = Some(slot);
        if self.allocation.area + u32::from(self.slots.next) > u32::from(u16::MAX)
            || self.slots.next == u16::MAX
        {
            self.allocation.too_wide = true;
        }
        let location = if double {
            Location::RawSlot(slot)
        } else {
            // Past the last word a description names, the compile is refused
            // (`Allocation::too_wide`).
            let word = self.allocation.area + u32::from(slot);
            Location::Slot(FrameSlot(u16::try_from(word).unwrap_or(u16::MAX)))
        };
        self.allocation.lies[value.index()] = Some(location);
        location
    }

    /// Where the `Float64` in the float register at `index` lies without it,
    /// stored into its slot at `position` unless it is there already.
    fn store_double(&mut self, index: usize, position: u32, moves: &mut Vec<Move>) -> Location {
        let value =
            self.state.floats[index].expect("internal: a float register stored holds a value");
        if let Some(location) = self.stored(value) {
            return location;
        }
        let location = self.slot_for(value, position);
        let Location::RawSlot(slot) = location else {
            unreachable!("internal: a Float64's slot holds a double");
        };
        moves.push(Move::StoreRaw {
            value,
            from: self.float_allocatable[index],
            slot,
        });
        self.note_stored(value);
        location
    }

    /// The entry state the allocator's state now describes.
    fn entry_of_state(&self) -> Entry {
        let machine = (self.state.machine.iter().zip(self.allocatable))
            .filter_map(|(value, register)| Some((*register, (*value)?)));
        let floats = (self.state.floats.iter().zip(self.float_allocatable))
            .filter_map(|(value, register)| Some((*register, (*value)?)));
        Entry {
            machine: machine.collect(),
            floats: floats.collect(),
            stored: self.state.stored,
        }
    }

    /// Where `value` is here: where it lies without a register, or else the
    /// register that holds it.
    fn place_of(&self, value: ValueId) -> Location {
        if let Some(location) = self.stored(value) {
            return location;
        }
        if let Some(index) = self.state.register_of(value) {
            return Location::Register(self.allocatable[index]);
        }
        let index = (self.state.float_register_of(value))
            .unwrap_or_else(|| panic!("internal: {value:?} is named where it is not placed"));
        Location::FloatRegister(self.float_allocatable[index])
    }

    /// Records the interrupt point `kind` of `block` at `position`: what its
    /// description names there and where that is.
    fn point(&mut self, position: u32, block: BlockId, kind: PointKind) {
        let unnamed = Rc::clone(&self.intervals.unnamed[self.allocation.points.len()]);
        let shared = &self.graph.shared;
        let end = u16::try_from(self.intervals.register_count).unwrap_or(u16::MAX);
        let registers = (unnamed.on_every_way().outside(0..end))
            .filter(|register| !shared.contains(*register))
            .filter_map(|register| Some((register, self.bindings.get(register)?)))
            .map(|(register, value)| (register, value, self.place_of(value)))
            .collect();
        self.allocation.points.push(PointPlaces {
            position,
            block,
            kind,
            registers,
            operands: Vec::new(),
            word_slots: Vec::new(),
            unnamed,
        });
    }

    /// Records the poll or the trap `kind` of `block` at `position`, and what
    /// a frame that stands there goes on reading.
    fn standing_point(&mut self, position: u32, block: BlockId, kind: PointKind) {
        let live = |value: &ValueId| self.intervals.needed_at(*value, position);
        let registers = (self.state.machine.iter().zip(self.allocatable))
            .filter(|(value, _)| value.as_ref().is_some_and(live))
            .fold(0, |mask, (_, register)| mask | 1 << register.0);
        let words = self.words_live_at(position);
        (self.allocation.standing_at).insert(position, StandingValues { registers, words });
        self.point(position, block, kind);
    }

    /// Before a poll or a trap at `position`, where a frame may stand: every
    /// value a machine register holds for a block alone, which the frame may
    /// never have made, into its slot and out of the register. The collector
    /// learns of a slot only where the frame made one
    /// (`description::RetainedRegisters`), and of a register always, so that a
    /// register such a value stayed in would hold a stale word past the point.
    fn store_retained(&mut self, position: u32, moves: &mut Vec<Move>) {
        if !self.intervals.holds_retained() {
            return;
        }
        for index in 0..self.state.machine.len() {
            if self.state.machine[index].is_some_and(|value| {
                self.intervals.live_at(value, position)
                    && !self.intervals.needed_at(value, position)
            }) {
                self.store_away(index, position, moves);
            }
        }
    }

    /// The words of the frame the tagged values lie in that are needed at
    /// `position` (`Intervals::needed_at`).
    fn words_live_at(&self, position: u32) -> Vec<FrameSlot> {
        (self.allocation.sets.values(self.state.stored).into_iter())
            .filter_map(|value| match self.allocation.lies_at(value) {
                Location::Slot(slot) if self.intervals.needed_at(value, position) => Some(slot),
                _ => None,
            })
            .collect()
    }

    /// A float register for a `Float64` defined at `free_at`: one empty or
    /// whose value is dead there, or else the one whose value is next used
    /// farthest from `position`, that value stored into its slot.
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
            .expect("internal: a float register holds a value that may go to its slot");
        let location = self.store_double(victim, position, moves);
        let value = self.state.floats[victim]
            .take()
            .expect("internal: a float register emptied holds a value");
        self.record(value, position, location);
        victim
    }

    /// Puts the `Float64` `value` in a float register at `position`,
    /// loading it from its slot if it is there.
    fn ensure_float(
        &mut self,
        value: ValueId,
        position: u32,
        protected: &[ValueId],
        moves: &mut Vec<Move>,
    ) {
        if self.state.float_register_of(value).is_some() {
            return;
        }
        let Some(Location::RawSlot(slot)) = self.stored(value) else {
            panic!("internal: the Float64 {value:?} is used where it is not placed");
        };
        let index = self.take_float_register(position, position, protected, moves);
        let into = self.float_allocatable[index];
        moves.push(Move::LoadRaw { value, slot, into });
        self.state.floats[index] = Some(value);
        self.record(value, position, Location::FloatRegister(into));
    }

    fn node(&mut self, block: BlockId, index: usize) {
        let graph = self.graph;
        let node = &graph.block(block).nodes[index];
        // A `Copy` says which value a register is bound to and does nothing.
        if let Node::Copy { .. } = node {
            self.bindings.bind(node, &graph.shared);
            return;
        }
        let use_position = self.positions().node_use(block, index);
        let definition = use_position + 1;
        self.free_dead(use_position);
        if let Node::Frame { .. } = node {
            self.frame_node(block, index, use_position);
            self.bindings.bind(node, &graph.shared);
            return;
        }
        let mut moves = Vec::new();
        let operands = node.uses();
        for operand in &operands {
            if self.is_float(*operand) {
                self.ensure_float(*operand, use_position, &operands, &mut moves);
            } else {
                self.ensure_register(*operand, use_position, &operands, &mut moves);
            }
        }
        if node.trap().is_some() {
            self.store_retained(use_position, &mut moves);
        }
        let calls_leaf = (self.intervals.leaf_calls)
            .binary_search(&use_position)
            .is_ok();
        if calls_leaf {
            self.keep_across_leaf_call(use_position, definition, &mut moves);
        }
        let defined = node.defined();
        let float_target = defined
            .filter(|value| self.is_float(*value))
            .map(|_| self.take_float_register(definition, use_position, &operands, &mut moves));
        // What lies somewhere without a register is loaded there only where a
        // node reads it before the next frame node.
        let target = defined
            .filter(|value| {
                !self.is_float(*value)
                    && (self.without_slot[value.index()].is_none()
                        || self.is_read_soon(*value, definition))
            })
            .map(|_| self.take_register(definition, use_position, &operands, &mut moves));
        if let Some(fallback) = node.fallback()
            && graph.block(block).exit_position(fallback) == Some(index)
        {
            // Taken before the fast path writes its result, with every
            // move before it made.
            self.exits.insert((block, fallback), self.state.clone());
        }
        // A trap is taken where a fallback would be.
        if node.trap().is_some() {
            self.standing_point(use_position, block, PointKind::Trap { node: Some(index) });
        }
        self.push_moves(use_position, moves);
        if calls_leaf {
            self.clobber_after_leaf_call(definition);
        }
        if let Some(value) = defined {
            if self.without_slot[value.index()].is_some() {
                self.note_stored(value);
            }
            let location = match (float_target, target) {
                (Some(index), _) => {
                    self.state.floats[index] = Some(value);
                    Location::FloatRegister(self.float_allocatable[index])
                }
                (None, Some(index)) => {
                    self.state.machine[index] = Some(value);
                    Location::Register(self.allocatable[index])
                }
                (None, None) => self.allocation.lies_at(value),
            };
            self.record(value, definition, location);
        }
        self.bindings.bind(node, &graph.shared);
    }

    /// The frame node at `index` of `block`: every value that lives past it
    /// into its slot, since no machine register outlives it, and every other
    /// its description names or its template reads where the template leaves
    /// it -- a machine register it may take an operand in, or the slot.
    fn frame_node(&mut self, block: BlockId, index: usize, use_position: u32) {
        let intervals = self.intervals;
        let graph = self.graph;
        let Node::Frame { reads, written, .. } = &graph.block(block).nodes[index] else {
            unreachable!("internal: a frame node is asked for");
        };
        let definition = use_position + 1;
        let mut moves = Vec::new();
        for register in 0..self.state.floats.len() {
            if self.state.floats[register].is_some() {
                self.store_double(register, use_position, &mut moves);
            }
        }
        for register in 0..self.state.machine.len() {
            let Some(value) = self.state.machine[register] else {
                continue;
            };
            if intervals.live_at(value, definition) {
                self.store_word(register, use_position, &mut moves);
            } else if !self.takes_operand[register] && self.stored(value).is_none() {
                let free = (0..self.state.machine.len())
                    .find(|free| self.takes_operand[*free] && self.state.machine[*free].is_none());
                let Some(free) = free else {
                    self.store_word(register, use_position, &mut moves);
                    continue;
                };
                moves.push(Move::Transfer {
                    value,
                    from: Spot::Machine(self.allocatable[register]),
                    into: Spot::Machine(self.allocatable[free]),
                });
                self.state.machine[free] = self.state.machine[register].take();
                self.record(
                    value,
                    use_position,
                    Location::Register(self.allocatable[free]),
                );
            }
        }
        // An operand is read in a register where one the template leaves
        // alone holds it, whether or not it lies elsewhere too.
        let operands: Vec<(u16, Location)> = reads
            .iter()
            .map(|(register, value)| {
                let held = (self.state.register_of(*value))
                    .filter(|index| self.takes_operand[*index])
                    .map(|index| Location::Register(self.allocatable[index]));
                (*register, held.unwrap_or_else(|| self.place_of(*value)))
            })
            .collect();
        self.point(use_position, block, PointKind::Frame { node: index });
        let word_slots = self.words_live_at(definition);
        let point = (self.allocation.points.last_mut()).expect("internal: the point just recorded");
        point.word_slots = word_slots;
        // The registers the result may not take: an operand is read, and a
        // value named again, until the template has nothing left to refuse.
        let read = |register: &Register| {
            let held = Location::Register(*register);
            operands.iter().any(|(_, place)| *place == held)
                || point.registers.iter().any(|(_, _, place)| *place == held)
        };
        let free = (0..self.allocatable.len())
            .find(|index| self.takes_operand[*index] && !read(&self.allocatable[*index]));
        point.operands.clone_from(&operands);
        self.push_moves(use_position, moves);
        for register in 0..self.state.machine.len() {
            if let Some(value) = self.state.machine[register].take()
                && intervals.live_at(value, definition)
            {
                let location = self.allocation.lies_at(value);
                self.record(value, definition, location);
            }
        }
        for register in 0..self.state.floats.len() {
            if let Some(value) = self.state.floats[register].take()
                && intervals.live_at(value, definition)
            {
                let location = self.allocation.lies_at(value);
                self.record(value, definition, location);
            }
        }
        if let Some((_, value)) = written {
            // Into its slot at once where nothing reads it in a register
            // before the next frame node, which it lives past.
            let stored =
                !self.is_read_soon(*value, definition) && self.crosses_a_frame(*value, definition);
            let location = match free {
                Some(index) if !stored => {
                    self.state.machine[index] = Some(*value);
                    Location::Register(self.allocatable[index])
                }
                _ => {
                    let slot = self.slot_for(*value, definition);
                    self.note_stored(*value);
                    slot
                }
            };
            self.record(*value, definition, location);
        }
    }

    /// Before a simple node that calls a leaf: moves each value that
    /// lives past it out of a register the call clobbers into a free one
    /// it keeps, or else stores it into its slot, where it lies then.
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
            match (clobbered..self.state.floats.len())
                .find(|kept| self.state.floats[*kept].is_none())
            {
                Some(kept) => {
                    let into = self.float_allocatable[kept];
                    moves.push(Move::TransferFloat {
                        value,
                        from: self.float_allocatable[index],
                        into,
                    });
                    self.state.floats[index] = None;
                    self.state.floats[kept] = Some(value);
                    self.record(value, use_position, Location::FloatRegister(into));
                }
                None => {
                    self.store_double(index, use_position, moves);
                }
            }
        }
        for index in self.survivors..self.state.machine.len() {
            let Some(value) = self.state.machine[index] else {
                continue;
            };
            if !intervals.live_at(value, definition) {
                continue;
            }
            match (0..self.survivors).find(|kept| self.state.machine[*kept].is_none()) {
                Some(kept) => {
                    let into = self.allocatable[kept];
                    moves.push(Move::Transfer {
                        value,
                        from: Spot::Machine(self.allocatable[index]),
                        into: Spot::Machine(into),
                    });
                    self.state.machine[index] = None;
                    self.state.machine[kept] = Some(value);
                    self.record(value, use_position, Location::Register(into));
                }
                None => {
                    self.store_word(index, use_position, moves);
                }
            }
        }
    }

    /// After a leaf call: the registers it clobbers hold nothing, and
    /// what lives on of theirs is where it lies without one.
    fn clobber_after_leaf_call(&mut self, definition: u32) {
        let clobbered = self.float_allocatable.len() - self.float_survivors;
        let doubles = self.state.floats[..clobbered].iter_mut();
        let words = self.state.machine[self.survivors..].iter_mut();
        let lost: Vec<ValueId> = doubles.chain(words).filter_map(Option::take).collect();
        for value in lost {
            if self.intervals.live_at(value, definition) {
                let location = self.allocation.lies_at(value);
                self.record(value, definition, location);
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
        if poll_target(graph, block).is_some() || graph.end_trap(block).is_some() {
            self.store_retained(use_position, &mut moves);
        }
        self.push_moves(use_position, moves);
        if poll_target(graph, block).is_some() {
            self.standing_point(use_position, block, PointKind::Poll);
        }
        if graph.end_trap(block).is_some() {
            self.standing_point(use_position, block, PointKind::Trap { node: None });
        }
        for successor in graph.block(block).end.successors() {
            if self.allocation.entries[successor.index()].is_some() {
                assert!(
                    graph.block(block).successors().len() == 1,
                    "internal: a way into a merge leaves a block with that way alone"
                );
                let moves = self.edge_moves(self.way_of[block.index()], successor, &self.state);
                let position = self.positions().end_definition(block);
                self.push_moves(position, moves);
            } else {
                self.exits.insert((block, successor), self.state.clone());
            }
        }
    }
}

/// The move that puts the tagged `value`, which lies at `location`, in `into`.
fn load(value: ValueId, location: Location, into: Register) -> Move {
    match location {
        Location::Slot(slot) => Move::LoadWord { value, slot, into },
        Location::Constant(word) => Move::LoadConstant { value, word, into },
        Location::Register(_)
        | Location::FloatRegister(_)
        | Location::RawSlot(_)
        | Location::EliminatedBlock(_) => {
            panic!("internal: {value:?} is a tagged value, which lies in a word")
        }
    }
}

/// How many phis a value is followed through to a slot it may share
/// (`Allocator::slot_for`): a bound, since a value may go through as many as
/// the body has merges.
const PHIS_FOLLOWED: usize = 8;

/// How many slots free where a value is stored are looked at for one that is
/// free over all of the value's ranges still to come, before it is given a new
/// one: a constant, so that a value costs no look at every slot.
const SLOTS_TRIED: usize = 16;

/// The slots of one class of values, tagged words or doubles, in the order of
/// the scan. A value takes a slot from where it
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
    ranges: BTreeMap<u16, BTreeMap<u32, u32>>,
    /// The slots free at the position asked for last.
    free: BTreeSet<u16>,
    /// Where a slot is free or taken next, the first first, and at one
    /// position the slots that come free before those taken there.
    changes: BinaryHeap<Reverse<(u32, bool, u16)>>,
}

impl SlotPool {
    /// A slot free from `position` on over `ranges`, taken over them: the
    /// first of `wanted` that is, or else the lowest one, or else a new one of
    /// `numbers`, which the frame's slots of every class have in common.
    fn take(
        &mut self,
        position: u32,
        ranges: &[(u32, u32)],
        wanted: &[u16],
        numbers: &mut SlotNumbers<'_>,
    ) -> u16 {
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
            .unwrap_or_else(|| numbers.take());
        self.free.remove(&slot);
        let taken = self.ranges.entry(slot).or_default();
        for (start, end) in own {
            if start > position {
                self.changes.push(Reverse((start, true, slot)));
            }
            self.changes.push(Reverse((end, false, slot)));
            taken.insert(start, end);
        }
        slot
    }

    /// Whether `slot` is taken at no position of `ranges`.
    fn is_free_over(&self, slot: u16, ranges: &[(u32, u32)]) -> bool {
        let taken = &self.ranges[&slot];
        ranges.iter().all(|(start, end)| {
            #[cfg(test)]
            tests::count_steps(1);
            // The last taken range that begins before the end is the one that
            // ends last of those.
            (taken.range(..*end).next_back()).is_none_or(|(_, until)| until <= start)
        })
    }
}

/// The numbers slots are given, those of the words that are no value's left
/// out.
struct SlotNumbers<'graph> {
    next: u16,
    area: u32,
    /// The words of the frame no slot lies in from the next number on,
    /// ascending.
    fixed: &'graph [u16],
}

impl<'graph> SlotNumbers<'graph> {
    fn of_area(area: u32, fixed: &'graph [u16]) -> SlotNumbers<'graph> {
        SlotNumbers {
            next: 0,
            area,
            fixed,
        }
    }

    fn take(&mut self) -> u16 {
        while let Some((word, further)) = self.fixed.split_first()
            && u32::from(*word) <= self.area + u32::from(self.next)
        {
            #[cfg(test)]
            tests::count_steps(1);
            if u32::from(*word) == self.area + u32::from(self.next) {
                self.next = self.next.saturating_add(1);
            }
            self.fixed = further;
        }
        let slot = self.next;
        // As many as are counted at all: the compile is refused.
        self.next = self.next.saturating_add(1);
        slot
    }

    /// One past the last word of the area that is a slot or no value's.
    fn end(&self) -> u16 {
        let fixed = self
            .fixed
            .last()
            .map_or(0, |last| (u32::from(*last) + 1).saturating_sub(self.area));
        u16::try_from(fixed)
            .expect("internal: a word of the frame is numbered in 16 bits")
            .max(self.next)
    }
}

/// Where the values' ranges end, in the order of the positions.
struct Ending {
    /// Each range's end and its value, the last first.
    ranges: Vec<(u32, ValueId)>,
}

impl Ending {
    fn of_ranges(ranges: &[Vec<(u32, u32)>]) -> Ending {
        let mut ending: Vec<(u32, ValueId)> = ((0..).map(ValueId).zip(ranges))
            .flat_map(|(value, ranges)| ranges.iter().map(move |(_, end)| (*end, value)))
            .collect();
        ending.sort_unstable_by(|one, other| other.cmp(one));
        Ending { ranges: ending }
    }

    /// The next value one of whose ranges ends at `position` or before it.
    fn next_until(&mut self, position: u32) -> Option<ValueId> {
        self.ranges
            .pop_if(|(end, _)| *end <= position)
            .map(|(_, value)| value)
    }
}

/// Which values the code goes on to read in a machine register, the one read
/// soonest first, at positions asked for one after another in the scan's
/// order: a loop's head asks for as many as there are registers, and not at
/// every value live there.
struct NextUses {
    /// The stretches over which a value is needed and one position is the
    /// next that reads it in a register: where the stretch begins, where it
    /// ended, that position and the value. The last to begin first.
    stretches: Vec<(u32, u32, u32, ValueId)>,
    /// Those begun at the position asked for last, by the position that reads
    /// the value, with where they end; some of them ended.
    begun: BTreeSet<(u32, ValueId, u32)>,
}

impl NextUses {
    /// Of every tagged value but those only a block may need: no register
    /// takes one (`Allocator::store_retained`). None where no way leads back.
    fn of_intervals(intervals: &Intervals, is_float: impl Fn(ValueId) -> bool) -> NextUses {
        let mut stretches = Vec::new();
        let needed = intervals.needed.as_ref().unwrap_or(&intervals.ranges);
        let values = (0..).map(ValueId).zip(&intervals.register_uses).zip(needed);
        for ((value, uses), ranges) in values {
            if intervals.polls.is_empty() || uses.is_empty() || is_float(value) {
                continue;
            }
            let mut uses = uses.iter().copied().peekable();
            for (start, end) in ranges {
                let mut from = *start;
                while from < *end {
                    while uses.next_if(|used| *used < from).is_some() {}
                    let Some(used) = uses.peek().copied() else {
                        break;
                    };
                    let until = (*end).min(used + 1);
                    stretches.push((from, until, used, value));
                    from = until;
                }
            }
        }
        stretches.sort_unstable_by(|one, other| other.cmp(one));
        NextUses {
            stretches,
            begun: BTreeSet::new(),
        }
    }

    /// The first `count` values that `wanted` holds of, needed at `position`
    /// and read next in a register before the position `before`, by where that
    /// is and then by their ids.
    fn soonest(
        &mut self,
        position: u32,
        before: u32,
        count: usize,
        wanted: impl Fn(ValueId) -> bool,
    ) -> Vec<ValueId> {
        while let Some((_, until, used, value)) =
            (self.stretches).pop_if(|(from, _, _, _)| *from <= position)
        {
            #[cfg(test)]
            tests::count_steps(1);
            if until > position {
                self.begun.insert((used, value, until));
            }
        }
        let mut found = Vec::new();
        let mut ended = Vec::new();
        for (used, value, until) in &self.begun {
            if *used >= before || found.len() == count {
                break;
            }
            #[cfg(test)]
            tests::count_steps(1);
            if *until <= position {
                ended.push((*used, *value, *until));
            } else if wanted(*value) {
                found.push(*value);
            }
        }
        for each in ended {
            self.begun.remove(&each);
        }
        found
    }
}

/// For each value, the last phi a way brings it to, whose slot it takes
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
    Float(FloatRegister),
    Word(SlotSpot<FrameSlot>),
    Raw(SlotSpot<u16>),
}

/// The place `each` reads, if it reads one.
fn read_by(each: Move) -> Option<Place> {
    match each {
        Move::Transfer { from, .. } | Move::StoreWord { from, .. } => Some(Place::Machine(from)),
        Move::LoadWord { slot, .. } => Some(Place::Word(SlotSpot::Slot(slot))),
        Move::CopyWord { from, .. } => Some(Place::Word(from)),
        Move::LoadConstant { .. } | Move::StoreConstant { .. } => None,
        Move::StoreRaw { from, .. } | Move::TransferFloat { from, .. } => Some(Place::Float(from)),
        Move::LoadRaw { slot, .. } => Some(Place::Raw(SlotSpot::Slot(slot))),
        Move::CopyRaw { from, .. } => Some(Place::Raw(from)),
    }
}

/// The place `each` writes.
fn written_by(each: Move) -> Place {
    match each {
        Move::Transfer { into, .. } => Place::Machine(into),
        Move::LoadWord { into, .. } | Move::LoadConstant { into, .. } => {
            Place::Machine(Spot::Machine(into))
        }
        Move::StoreWord { slot, .. } | Move::StoreConstant { slot, .. } => {
            Place::Word(SlotSpot::Slot(slot))
        }
        Move::CopyWord { into, .. } => Place::Word(into),
        Move::StoreRaw { slot, .. } => Place::Raw(SlotSpot::Slot(slot)),
        Move::LoadRaw { into, .. } | Move::TransferFloat { into, .. } => Place::Float(into),
        Move::CopyRaw { into, .. } => Place::Raw(into),
    }
}

/// `moves`, which no two write one place and which are made at once -- each
/// reads what its place held before any of them -- as a sequence that
/// does so: a move is made once no move left to make reads the place it
/// writes, and where only cycles are left, one place of a cycle is saved
/// into the scratch of its kind, the idioms' scratch register for a
/// machine register's, a float scratch register for a slot's, and read
/// from there. Every cycle holds a transfer, a copy between slots or the
/// store of a tagged value: a load alone writes a register, which only a
/// store or a transfer reads. Neither scratch is ever short: one place is
/// saved at a time, the next cycle broken only once every reader of the last
/// is made, and a copy between slots goes through a float scratch register
/// of its own, which holds nothing between two moves. The constants come
/// last: they read no place, and nothing left reads the ones they write.
fn parallel(moves: Vec<Move>) -> Vec<Move> {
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
    let (constants, mut moves): (Vec<Move>, Vec<Move>) =
        moves.into_iter().partition(|each| read_by(*each).is_none());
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
    // or one no cycle can be broken at.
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
        while made[searched]
            || !matches!(
                moves[searched],
                Move::Transfer { .. }
                    | Move::StoreWord { .. }
                    | Move::CopyWord { .. }
                    | Move::CopyRaw { .. }
            )
        {
            searched += 1;
            assert!(
                searched < moves.len(),
                "internal: a cycle leaves the slots it reads by a store or a copy"
            );
        }
        let (saved, scratch) = match moves[searched] {
            Move::Transfer { value, from, .. } | Move::StoreWord { value, from, .. } => (
                Move::Transfer {
                    value,
                    from,
                    into: Spot::Scratch,
                },
                Place::Machine(Spot::Scratch),
            ),
            Move::CopyWord { value, from, .. } => (
                Move::CopyWord {
                    value,
                    from,
                    into: SlotSpot::Scratch,
                },
                Place::Word(SlotSpot::Scratch),
            ),
            Move::CopyRaw { value, from, .. } => (
                Move::CopyRaw {
                    value,
                    from,
                    into: SlotSpot::Scratch,
                },
                Place::Raw(SlotSpot::Scratch),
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
                    Move::Transfer { from, .. } | Move::StoreWord { from, .. },
                    Place::Machine(spot),
                ) => *from = spot,
                (Move::CopyWord { from, .. }, Place::Word(spot)) => *from = spot,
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
    sequenced.extend(constants);
    sequenced
}

#[cfg(test)]
mod tests;
