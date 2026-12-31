//! The interrupt points' metadata (`docs/design/execution.md`, "The
//! deoptimization contract", "Optimized frames"): for every point at
//! which an observer may read optimized code's frame -- every frame node,
//! every back edge's poll, every trap -- the chain of scopes it stops
//! in, innermost first, and for each its program counter, which of the
//! two ways it resumes there, and where the value of each register its
//! description names is: in its slot, in a word its caller left, as a
//! constant, or, where its instruction runs again, in a machine register,
//! which the exit reads (`allocate::PointPlaces`). A register blocks share
//! (`Graph::shared`) is its own frame word, and one that holds a block the
//! compile eliminated on the way the point lies on (`FrameAt::block_in`) is
//! that block, which the exit makes (`jit::materialize`).
//! `verify_allocation` holds the allocation to it by replaying every move.
//! Each point is also written as a description (`description`), the compact
//! form every copy keeps, which the replay reads back and holds to the same
//! frame.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::allocate::{Allocation, Location, Move, PointPlaces, SlotSpot, Spot, allocate};
use ns_assembler::{FloatRegister, Register};

use super::description::{
    DescribedPlace, DescriptionWriter, FrameSlot, NotedWord, Point, PointDescriptions, RawSlot,
    ResultKind, RetainedRegisters, ScopeDescription, VirtualObject, Way,
};
use super::evidence::BodyEvidence;
use super::graph::{
    BlockId, Graph, HeaderBinding, Node, OwnClass, Retention, ScopeId, Standing, StandingPlace,
    ValueId, ValueKind, WayId,
};
use super::liveness::{
    Intervals, PointKind, Positions, Resumes, block_order, intervals, point_of, poll_target,
};
use super::plan::EliminatedId;
use super::tries::ValueSet;
use super::verify::{FloatWords, VerifyError};
use crate::bytecode::leftovers::SortedRanges;
use crate::bytecode::{CodeKind, HEADER_REGISTERS};
use crate::heap::{ApplicationIndex, CodeId, Heap, Immediate};
use crate::jit::SharingState;
use crate::jit::macro_assembler::Roles;

/// One scope an interrupt point stops in: the activation the exit leaves
/// of it, lying at `offset` in the physical frame -- its body, the
/// instruction it stopped at and how it goes on there, and where each of
/// its registers the point names is, numbered from its register 0. An
/// inlined scope's registers end where the scope inlined into it begins, the
/// slots of the send it is inlined at, and the header words the exit writes
/// are not among them. A block scope's
/// activation's closure is no register: the exit writes it into the
/// header of the scope that runs the block (`jit::InlinedScope::block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeAtPoint {
    pub(crate) scope: ScopeId,
    pub(crate) code_id: CodeId,
    pub(crate) program_counter: u32,
    pub(crate) resumes: Resumes,
    pub(crate) offset: u16,
    pub(crate) locations: Vec<(u16, Location)>,
}

/// What an observer needs of a frame stopped at one interrupt point: the
/// chain of scopes it stops in, innermost first, the root last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InterruptPoint {
    /// Where the innermost of them stands (`liveness::point_of`).
    pub(crate) stands_at: StandingPlace,
    pub(crate) scopes: Vec<ScopeAtPoint>,
}

impl InterruptPoint {
    /// Whether the frame stands there for more than its body's activation: it
    /// stops in an inlined scope, or a block the compile eliminated is live,
    /// which an exit makes. Where each value lies says nothing of it, since
    /// every exit reads that off the description, and a frame that is popped
    /// needs none.
    pub(crate) fn stands_for_more_than_its_activation(&self) -> bool {
        self.scopes.len() > 1 || self.holds_eliminated_blocks()
    }

    /// Whether a register of a scope the point stops in holds a block the
    /// compile eliminated, which an exit there makes.
    pub(crate) fn holds_eliminated_blocks(&self) -> bool {
        self.scopes.iter().any(|scope| {
            scope
                .locations
                .iter()
                .any(|(_, location)| matches!(location, Location::EliminatedBlock(_)))
        })
    }
}

/// The metadata of a body's interrupt points, in the order of the
/// allocation's `points`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Metadata {
    pub(crate) points: Vec<InterruptPoint>,
    /// Each point's description, by the same number, and one past the last
    /// that of the code's entry, where the frame is the interpreter's.
    pub(crate) descriptions: PointDescriptions,
}

/// The allocation of `graph` under `roles` and its metadata, which the
/// replay verifies where `internal_failures::replays_allocation` says: in
/// a debug build, and in a build without debug assertions under the
/// release checks' switch.
///
/// `None` where the frame is too wide for a description to name its every
/// word (`Allocation::too_wide`).
pub(crate) fn allocate_and_describe(
    graph: &Graph,
    roles: &Roles,
) -> Option<(Allocation, Metadata)> {
    let order = block_order(graph);
    let intervals = intervals(graph, &order);
    let allocation = allocate(graph, &intervals, roles);
    if allocation.too_wide {
        return None;
    }
    let metadata = metadata(graph, &allocation);
    replayed(
        graph,
        (&allocation, &metadata),
        &intervals,
        super::internal_failures::replays_allocation(),
    );
    Some((allocation, metadata))
}

/// Replays `allocation` and `metadata` of `graph` where `replay` says,
/// panicking -- an internal failure -- where the replay refuses them.
pub(crate) fn replayed(
    graph: &Graph,
    (allocation, metadata): (&Allocation, &Metadata),
    intervals: &Intervals,
    replay: bool,
) {
    if replay && let Err(error) = verify_allocation(graph, allocation, metadata, intervals) {
        panic!("internal: the allocation is refused: {error:?}");
    }
}

/// Whether the physical `register` is described by its own frame word,
/// whatever value is bound to it: one of `shared`, those blocks share there,
/// and a word of the body's own header.
fn is_its_own_word(graph: &Graph, shared: &SortedRanges, register: u16) -> bool {
    let own = graph.scope(ScopeId::ROOT);
    let header = own.argument_count..own.argument_count + HEADER_REGISTERS;
    shared.contains(register) || header.contains(&register)
}

/// The point whose frame stands at `stands_at` and resumes as `resumes`, with
/// each scope of its chain (`ScopeAtPoint`), the registers of it the point names,
/// all but `unnamed`, and where they are: the block the compile eliminated that
/// one holds (`FrameAt::block_in`), its own frame word (`is_its_own_word`), or
/// what `places`, ascending, says of it.
fn point_at(
    graph: &Graph,
    (stands_at, resumes): (StandingPlace, Resumes),
    (unnamed, shared): (&SortedRanges, &SortedRanges),
    places: impl Fn(u16) -> Location,
) -> InterruptPoint {
    let frame = graph.frame_at(stands_at, standing_of(resumes));
    let mut resumes = resumes;
    let mut end = graph.scope(stands_at.scope()).top();
    let mut chain = Vec::new();
    for there in frame.outward() {
        let owner = there.owner;
        // Sized for all of them, which no size hint of the registers left
        // says: grown, a point's were half the time it took.
        let mut locations = Vec::with_capacity(usize::from(end.saturating_sub(owner.offset)));
        locations.extend(unnamed.outside(owner.offset..end).map(|register| {
            let own = register - owner.offset;
            let location = match there.block_in(own) {
                Some(block) => Location::EliminatedBlock(block),
                None if is_its_own_word(graph, shared, register) => {
                    Location::Slot(FrameSlot(register))
                }
                None => places(register),
            };
            (own, location)
        }));
        chain.push(ScopeAtPoint {
            scope: there.scope,
            code_id: owner.code_id,
            program_counter: there.program_counter,
            resumes,
            offset: owner.offset,
            locations,
        });
        end = owner.offset;
        resumes = Resumes::Deliver;
    }
    InterruptPoint {
        stands_at,
        scopes: chain,
    }
}

/// How a frame stands at a point it goes on from as `resumes`.
fn standing_of(resumes: Resumes) -> Standing {
    match resumes {
        Resumes::Reexecute => Standing::Before,
        Resumes::Deliver => Standing::InSend,
    }
}

/// Where the value of the call the point `kind` of `block` makes goes;
/// `None` for a point that makes none.
fn result_of(graph: &Graph, block: BlockId, kind: PointKind) -> Option<ResultKind> {
    let PointKind::Frame { node } = kind else {
        return None;
    };
    let Node::Frame { instruction, .. } = &graph.block(block).nodes[node] else {
        panic!("internal: a frame point is a frame node");
    };
    instruction.calls().then(|| {
        ResultKind::Tagged(
            instruction
                .register_written()
                .expect("internal: a call's value has a destination"),
        )
    })
}

/// The place of a register the metadata finds at `location`; `number_of`
/// numbers an eliminated block among the point's objects.
fn place_of(location: Location, number_of: &mut impl FnMut(EliminatedId) -> u16) -> DescribedPlace {
    match location {
        Location::Slot(slot) => DescribedPlace::Tagged(slot),
        Location::RawSlot(slot) => DescribedPlace::Raw(RawSlot(slot)),
        Location::Constant(word) => DescribedPlace::Constant(word),
        Location::EliminatedBlock(block) => DescribedPlace::Virtual(number_of(block)),
        Location::Register(held) => DescribedPlace::Register(held.0),
        Location::FloatRegister(held) => DescribedPlace::FloatRegister(held.0),
    }
}

/// The number of `block` among a point's `objects`, given it now if it has
/// none.
fn numbered(objects: &mut Vec<EliminatedId>, block: EliminatedId) -> u16 {
    let index = objects
        .iter()
        .position(|known| *known == block)
        .unwrap_or_else(|| {
            objects.push(block);
            objects.len() - 1
        });
    u16::try_from(index).expect("internal: a point holds fewer blocks than registers")
}

/// `point` as `Point` says it: what its frame is where its instruction
/// runs again, or, for `Some` of `delivered`, where the value of the call
/// it made is delivered as that says. Each scope lists the registers the
/// collector's pre-pass keeps in it there
/// (`r[vm.activation.dead-registers-nilled]`), which are fewer than the
/// metadata names: not the registers of an inlined block whose stretch has
/// ended, in a call, which has its arguments, not those either, and apart
/// from the others those only a block naming them by reference still
/// reads, where the run decides whether the frame made one; where the point's
/// way says that it did, they are among the others.
fn described_point(graph: &Graph, point: &InterruptPoint, delivered: Option<ResultKind>) -> Point {
    let standing = match delivered {
        Some(_) => Standing::InSend,
        None => Standing::Before,
    };
    let frame = graph.frame_at(point.stands_at, standing);
    let dead = frame.unneeded(None);
    // Outermost first, so that a caller's record numbers the blocks it
    // holds alike whatever its callee holds.
    let mut objects: Vec<EliminatedId> = Vec::new();
    let mut scopes: Vec<ScopeDescription> = point
        .scopes
        .iter()
        .enumerate()
        .rev()
        .map(|(depth, stopped)| {
            let scope = graph.scope(stopped.scope);
            let mut number_of = |block| numbered(&mut objects, block);
            let header = scope.argument_count..scope.argument_count + HEADER_REGISTERS;
            let receiver = Heap::receiver_register(scope.argument_count);
            let receiver = place_of(located(stopped, receiver), &mut number_of);
            let runs = match scope.block {
                Some(block) => Some(DescribedPlace::Virtual(number_of(block))),
                None => (scope.kind == CodeKind::Block).then(|| {
                    let closure = Heap::operand_register(scope.argument_count);
                    DescribedPlace::Tagged(FrameSlot(scope.offset + closure))
                }),
            };
            let retaining = noted_word(graph, point.stands_at, stopped.scope)
                .map(|noted| (noted, frame.unneeded(Some(stopped.scope))));
            let mut registers = Vec::with_capacity(stopped.locations.len());
            // Those only a block naming them by reference still reads, found
            // in the same walk: a scope has as many locations as registers.
            let mut only_for_blocks: Vec<(u16, Location)> = Vec::new();
            for (register, location) in &stopped.locations {
                if header.contains(register) {
                    continue;
                }
                let physical = scope.offset + *register;
                if !dead.contains(physical) {
                    let place = place_of(*location, &mut number_of);
                    registers.push((*register, place));
                } else if let Some((_, dead_retaining)) = &retaining
                    && !dead_retaining.contains(physical)
                {
                    only_for_blocks.push((physical, *location));
                }
            }
            let retained = retaining.map(|(noted, dead_retaining)| {
                // The arguments of the callee it waits for are its own
                // registers as well.
                let callee = depth.checked_sub(1).map(|within| &point.scopes[within]);
                let shared = callee.into_iter().flat_map(|callee| {
                    let argument_count = graph.scope(callee.scope).argument_count;
                    callee
                        .locations
                        .iter()
                        .filter(move |(register, _)| *register < argument_count)
                        .map(|(register, location)| (callee.offset + *register, *location))
                        .filter(|(physical, _)| {
                            dead.contains(*physical) && !dead_retaining.contains(*physical)
                        })
                });
                RetainedRegisters {
                    noted,
                    registers: only_for_blocks
                        .into_iter()
                        .chain(shared)
                        .map(|(physical, location)| {
                            let place = place_of(location, &mut number_of);
                            (physical - scope.offset, place)
                        })
                        .collect(),
                }
            });
            ScopeDescription {
                scope: scope_number(stopped.scope),
                program_counter: stopped.program_counter,
                resumes: if depth > 0 || delivered.is_some() {
                    Resumes::Deliver
                } else {
                    Resumes::Reexecute
                },
                runs,
                receiver,
                guard: (graph.words_of(stopped.scope).own_slots).map(|(guard, _)| FrameSlot(guard)),
                protected: Vec::new(),
                registers,
                retained,
                retains: matches!(
                    graph.retention(point.stands_at, stopped.scope),
                    Retention::Made(_)
                ),
            }
        })
        .collect();
    scopes.reverse();
    // A block may hold another among the values it copied, which is
    // numbered as it is found.
    let mut made = Vec::new();
    while let Some(block) = objects.get(made.len()).copied() {
        let (home, stopped, made_block) = point
            .scopes
            .iter()
            .find_map(|stopped| {
                let makes = &graph.scope(stopped.scope).makes;
                let made_block = makes.iter().find(|made| made.block == block)?;
                Some((stopped.scope, stopped, made_block))
            })
            .expect("internal: a live eliminated block's home stands at the point");
        made.push(VirtualObject::Block {
            code_id: made_block.code_id,
            home: scope_number(home),
            copied: made_block
                .copied
                .iter()
                .map(|register| {
                    let place = place_of(located(stopped, *register), &mut |block| {
                        numbered(&mut objects, block)
                    });
                    (*register, place)
                })
                .collect(),
        });
    }
    Point {
        result: delivered.unwrap_or(ResultKind::None),
        scopes,
        objects: made,
    }
}

/// Where the point finds `register` of the scope `stopped`, which its
/// frame needs there.
fn located(stopped: &ScopeAtPoint, register: u16) -> Location {
    let index = stopped
        .locations
        .binary_search_by_key(&register, |(listed, _)| *listed)
        .expect("internal: the metadata names every register the frame needs");
    stopped.locations[index].1
}

fn scope_number(scope: ScopeId) -> u16 {
    u16::try_from(scope.0).expect("internal: the plan's limits keep a copy's scopes few")
}

/// The word that says whether a frame of `scope` made a block naming its
/// registers by reference, where the run of this code decides it
/// (`Graph::run_decides_retention`): its flags word (`Graph::words_of`), whose
/// bit the scope's code clears before its first point and sets as it makes
/// one (`Node::NoteRetained`, `closures::make_closure`), or that the
/// body's own frame came in with.
fn noted_word(graph: &Graph, place: StandingPlace, scope: ScopeId) -> Option<NotedWord> {
    if graph.retention(place, scope) != Retention::ByRun {
        return None;
    }
    let flags = (graph.words_of(scope).flags)
        .expect("internal: a scope whose run decides what it retains has a word for it");
    let divorce = Heap::machine_divorce(graph.scope(scope).argument_count);
    Some(NotedWord {
        slot: FrameSlot(flags),
        bit: u8::try_from(divorce.retains_registers_bit.trailing_zeros())
            .expect("internal: a word has sixty-four bits"),
    })
}

/// The tagged words of the body's own header that its code reads and no place
/// of a point names: its current class where the frame holds it, and in code
/// that may reify its frame, whose prologue clears the word, the frame object,
/// which its returns divorce. In any other copy that word holds whatever the
/// stack did.
fn header_words(graph: &Graph) -> Vec<FrameSlot> {
    let root = graph.scope(ScopeId::ROOT);
    let mut words = Vec::with_capacity(2);
    if graph.own_class == OwnClass::Held {
        words.push(FrameSlot(root.header_register(HeaderBinding::CurrentClass)));
    }
    if graph.reifying {
        words.push(FrameSlot(
            Heap::machine_divorce(root.argument_count).reified_register,
        ));
    }
    words
}

/// For each point of `metadata`, the words of its frame, which ends at `end`,
/// that its description, as a call returns there, does not list: of those the
/// allocation gives values, but for the ones it gives doubles, and of the
/// frame's header those that hold a pointer.
#[cfg(test)]
pub(crate) fn unlisted_words(
    graph: &Graph,
    metadata: &Metadata,
    allocation: &Allocation,
    end: u32,
) -> Vec<Vec<u16>> {
    let count = graph.scope(ScopeId::ROOT).argument_count;
    let of_pointers = [
        Heap::receiver_register(count),
        Heap::current_class_register(count),
        Heap::operand_register(count),
        Heap::machine_divorce(count).reified_register,
    ];
    let places = allocation.location_at.iter().flatten();
    let raw: Vec<u32> = places
        .filter_map(|(_, location)| match location {
            Location::RawSlot(slot) => Some(allocation.area + u32::from(*slot)),
            _ => None,
        })
        .collect();
    let given = (allocation.area..end).filter(|word| !raw.contains(word));
    let words: Vec<u16> = given
        .map(|word| u16::try_from(word).expect("a frame is numbered in 16 bits"))
        .filter(|word| !graph.fixed.contains(*word) || of_pointers.contains(word))
        .collect();
    (0..metadata.points.len())
        .map(|number| {
            let Some(listed) = metadata.descriptions.tagged_slots(number, Way::Delivered) else {
                return Vec::new();
            };
            let listed: Vec<u16> = listed.always.slots().map(|slot| slot.0).collect();
            (words.iter().copied())
                .filter(|word| !listed.contains(word))
                .collect()
        })
        .collect()
}

/// The point the code's entry stands at: the body's own scope before its
/// first instruction, its arguments and its header's words where its caller
/// and its prologue put them, and no register past the header, which the exit
/// fills as a push does (`ResultKind::Entered`).
fn entry_point(graph: &Graph) -> InterruptPoint {
    let entry = graph.block(BlockId(0));
    let unnamed = (graph.frame_at(entry.stands_at, Standing::Before)).unnamed();
    let mut point = point_at(
        graph,
        (entry.stands_at, Resumes::Reexecute),
        (&unnamed, graph.shared_in(BlockId(0))),
        |register| Location::Slot(FrameSlot(register)),
    );
    let first_filled = graph.scope(ScopeId::ROOT).argument_count + HEADER_REGISTERS;
    for scope in &mut point.scopes {
        (scope.locations).retain(|(register, _)| *register < first_filled);
    }
    point
}

/// The descriptions of `points`, the interrupt points of `allocation`, and
/// of the code's entry.
fn descriptions(
    graph: &Graph,
    allocation: &Allocation,
    points: &[InterruptPoint],
) -> PointDescriptions {
    let mut writer = DescriptionWriter::default();
    let header = header_words(graph);
    for (places, point) in allocation.points.iter().zip(points) {
        let delivered = result_of(graph, places.block, places.kind)
            .map(|result| described_point(graph, point, Some(result)));
        let mut unplaced = header.clone();
        unplaced.extend(&places.word_slots);
        writer.add(
            &described_point(graph, point, None),
            delivered.as_ref(),
            &unplaced,
        );
    }
    writer.add(
        &Point {
            result: ResultKind::Entered,
            ..described_point(graph, &entry_point(graph), None)
        },
        None,
        &header,
    );
    writer.finish()
}

/// The metadata of `allocation`'s interrupt points (`point_at`).
pub(crate) fn metadata(graph: &Graph, allocation: &Allocation) -> Metadata {
    let points = points(graph, allocation);
    Metadata {
        descriptions: descriptions(graph, allocation, &points),
        points,
    }
}

fn points(graph: &Graph, allocation: &Allocation) -> Vec<InterruptPoint> {
    allocation
        .points
        .iter()
        .map(|point| {
            point_at(
                graph,
                point_of(graph, point.block, point.kind),
                (&point.unnamed.on_every_way(), graph.shared_in(point.block)),
                |register| {
                    let index = (point.registers)
                        .binary_search_by_key(&register, |(named, _, _)| *named)
                        .unwrap_or_else(|_| {
                            panic!(
                                "internal: register {register} has a value where a description \
                                 names it"
                            )
                        });
                    point.registers[index].2
                },
            )
        })
        .collect()
}

/// The replay's state: what each place optimized code writes holds, and for
/// each bytecode register the value the interpreter's would, `None` for one
/// blocks share whose own word says it, and for one nothing names.
#[derive(Debug, Clone)]
struct Replay<'graph> {
    graph: &'graph Graph,
    /// The registers blocks share in the block it replays.
    shared: &'graph SortedRanges,
    float_words: &'graph FloatWords<'graph>,
    machine: HashMap<Spot, ValueId>,
    /// The `Float64`s in float registers.
    floats: HashMap<FloatRegister, ValueId>,
    /// The tagged values in words of the frame.
    words: HashMap<FrameSlot, ValueId>,
    /// The `Float64`s in the frame's area.
    raw: HashMap<u16, ValueId>,
    /// The slot's word a cycle of an edge's copies saved
    /// (`SlotSpot::Scratch`).
    saved: Option<ValueId>,
    interpreter: Vec<Option<ValueId>>,
    /// The registers blocks share that the code assigned and has not stored
    /// into their words yet.
    unstored: HashSet<u16>,
    /// In a block where no block shares a register yet, those one may share
    /// later whose word does not hold what the interpreter's would.
    unshared: HashSet<u16>,
    /// Whether the replay stands at the code's entry, where every register is
    /// its own word.
    at_entry: bool,
}

/// The word `value` always is, where a constant defines it, and the `nil` the
/// register of an eliminated block holds.
fn constant_of(graph: &Graph, value: ValueId) -> Option<u64> {
    match graph.defining_node(value)? {
        Node::Constant { word, .. } => Some(*word),
        Node::EliminatedBlock { .. } => Some(Immediate::NIL.bits()),
        _ => None,
    }
}

impl Replay<'_> {
    /// Whether `location` holds `value`.
    fn holds(&self, location: Location, value: ValueId) -> bool {
        match location {
            Location::Register(register) => {
                self.machine.get(&Spot::Machine(register)) == Some(&value)
            }
            Location::FloatRegister(register) => self.floats.get(&register) == Some(&value),
            Location::Slot(slot) => self.words.get(&slot) == Some(&value),
            Location::RawSlot(slot) => self.raw.get(&slot) == Some(&value),
            Location::Constant(word) => constant_of(self.graph, value) == Some(word),
            Location::EliminatedBlock(_) => false,
        }
    }

    /// Whether `location` holds what the interpreter's `register` would.
    fn holds_register(&self, location: Location, register: u16) -> bool {
        if self.at_entry || is_its_own_word(self.graph, self.shared, register) {
            return location == Location::Slot(FrameSlot(register))
                && !self.unstored.contains(&register);
        }
        (self
            .interpreter
            .get(usize::from(register))
            .copied()
            .flatten())
        .is_some_and(|value| self.holds(location, value))
    }

    /// Notes that `value` lies at `location` from here on.
    fn place(&mut self, value: ValueId, location: Location) {
        match location {
            Location::Register(register) => {
                self.machine.insert(Spot::Machine(register), value);
            }
            Location::FloatRegister(register) => {
                self.floats.insert(register, value);
            }
            Location::Slot(slot) => {
                self.words.insert(slot, value);
            }
            Location::RawSlot(slot) => {
                self.raw.insert(slot, value);
            }
            Location::Constant(_) | Location::EliminatedBlock(_) => {}
        }
    }

    /// Whether `read`, what the code takes a register's value as, is `bound`,
    /// what the register is bound to, or the tagged word of that `Float64`.
    fn is_read_as(&self, bound: ValueId, read: ValueId) -> bool {
        read == bound || self.float_words.is_word_of(read, bound)
    }

    /// Notes that no machine register holds anything.
    fn keep_nothing(&mut self) {
        self.machine.clear();
        self.floats.clear();
        self.saved = None;
    }

    /// Whether the word of `register` is one a read of the frame finds its
    /// value in: a word blocks share, once the code has stored what it
    /// assigned, or one the frame's caller wrote. A graph made by hand knows
    /// no layout.
    fn reads_own_word(&self, register: u16) -> bool {
        self.graph.scopes.is_empty()
            || !self.unstored.contains(&register)
                && (self.shared.contains(register)
                    || self.graph.scope(ScopeId::ROOT).is_entered_with(register)
                    || is_its_own_word(self.graph, self.shared, register))
    }

    /// Notes what `node` binds a register to, a register blocks share being
    /// stored by a node of its own.
    fn bind(&mut self, node: &Node) {
        super::liveness::bind(&mut self.interpreter, node, self.shared);
        let assigned = match node {
            Node::Copy {
                destination_register,
                ..
            }
            | Node::IntegerBinary {
                destination_register,
                ..
            }
            | Node::FloatOperation {
                destination_register,
                ..
            }
            | Node::NewArray {
                destination_register,
                ..
            } => Some(*destination_register),
            Node::Frame { written, .. } => written.map(|(register, _)| register),
            _ => None,
        };
        if let Some(register) = assigned.filter(|register| self.shared.contains(*register)) {
            self.unstored.insert(register);
        }
        self.unshared.extend(assigned.filter(|register| {
            !self.shared.contains(*register) && self.graph.shared.contains(*register)
        }));
    }
}

/// Checks `allocation` of `graph` and `metadata` against a replay of
/// every move: every use finds its value where its definition or the last
/// move left it; every way into a block brings what the block assumes;
/// at every interrupt point the metadata places every register the point
/// names where the interpreter's value of it is, and nothing is stored on the
/// way out; past a frame node nothing is left but what lies in a word the
/// point names to the collector or in the slot of a `Float64`
/// (`r[vm.machine.raw-area]`), and no word is named that holds no value; a
/// register blocks share has its value in its own frame word at every point
/// and is read there again past a frame node, and has it there where a way on
/// which blocks share it begins; no move names a register no
/// value is allocated to; and no value is kept past a leaf call in a
/// register the call clobbers.
///
/// `lives` are the graph's intervals in the allocation's order
/// (`liveness::intervals`), the very ones a compile allocated over: the
/// replay checks the moves against the liveness, a function of the graph
/// alone, which finding again would only repeat.
pub(crate) fn verify_allocation(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    lives: &Intervals,
) -> Result<(), VerifyError> {
    replay(graph, allocation, metadata, lives, &lives.leaf_calls)
}

/// `verify_allocation` over `lives` with the leaf calls at `leaf_calls`.
fn replay(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    lives: &Intervals,
    leaf_calls: &[u32],
) -> Result<(), VerifyError> {
    let order = &allocation.positions.order;
    let positions = Positions::of_graph(graph, order);
    if positions != allocation.positions
        || lives.positions != allocation.positions
        || metadata.points.len() != allocation.points.len()
        || order.first() != Some(&BlockId(0))
    {
        return Err(VerifyError::Unaligned);
    }
    // A graph made by hand knows no scope and reifies nothing. One that says
    // it may make a block and makes none is right: a fold may have cut the
    // block off (`Graph::reifying`).
    let (reifies, retains) = graph.makes_own_block();
    if !graph.scopes.is_empty() && (reifies && !graph.reifying || retains && !graph.retaining) {
        return Err(VerifyError::OwnBlockUndeclared);
    }
    let survivors = &allocation.allocatable[..allocation.survive_leaf_calls];
    let float_survivors = &allocation.float_allocatable
        [allocation.float_allocatable.len() - allocation.float_survive_leaf_calls..];
    let mut entered: HashSet<BlockId> = HashSet::new();
    let mut points = allocation.points.iter().zip(&metadata.points).enumerate();
    let float_words = FloatWords::of_graph(graph);
    let mut replay = Replay {
        graph,
        shared: graph.shared_in(BlockId(0)),
        float_words: &float_words,
        machine: HashMap::new(),
        floats: HashMap::new(),
        words: HashMap::new(),
        raw: HashMap::new(),
        saved: None,
        interpreter: vec![None; lives.register_count],
        unstored: HashSet::new(),
        unshared: HashSet::new(),
        at_entry: true,
    };
    let noted_at_tops = noted_at_tops(graph, order);
    // The code's entry, where the frame is the interpreter's.
    if !graph.scopes.is_empty() {
        description(
            &replay,
            &entry_point(graph),
            None,
            (&metadata.descriptions, metadata.points.len()),
            (&noted_at_tops[0], &[]),
        )?;
    }
    replay.at_entry = false;
    for block in order {
        let Some(entry) = &allocation.entries[block.index()] else {
            return Err(VerifyError::Unaligned);
        };
        let bindings = (lives.entry_bindings.all_at(*block)).ok_or(VerifyError::Unaligned)?;
        if block.index() == 0
            && (!entry.machine.is_empty()
                || !entry.floats.is_empty()
                || entry.stored != ValueSet::default()
                || bindings.iter().any(Option::is_some))
        {
            return Err(VerifyError::EdgeDisagrees {
                predecessor: *block,
                successor: *block,
            });
        }
        replay.keep_nothing();
        replay.words.clear();
        replay.raw.clear();
        replay.interpreter = bindings;
        replay.shared = graph.shared_in(*block);
        replay.unshared.clear();
        if replay.shared.is_empty() {
            let count = u16::try_from(lives.register_count).unwrap_or(u16::MAX);
            for range in graph.shared.iter() {
                let registers = range.start..range.end.min(count);
                replay.unshared.extend(
                    registers.filter(|register| !is_its_own_word(graph, replay.shared, *register)),
                );
            }
        }
        for (register, value) in &entry.machine {
            replay.place(*value, Location::Register(*register));
        }
        for (register, value) in &entry.floats {
            replay.place(*value, Location::FloatRegister(*register));
        }
        for (value, location) in allocation.stored_at(entry) {
            replay.place(value, location);
        }
        let nodes = &graph.block(*block).nodes;
        let mut noted = noted_at_tops[block.index()].clone();
        for (index, node) in nodes.iter().enumerate() {
            let use_position = positions.node_use(*block, index);
            let definition = use_position + 1;
            note(&mut noted, node);
            apply(&mut replay, allocation, use_position)?;
            if let Node::Frame { reads, .. } = node {
                let (number, point, described) =
                    next_point(&mut points, use_position, PointKind::Frame { node: index })?;
                interrupt(&replay, point, described)?;
                description(
                    &replay,
                    described,
                    result_of(graph, *block, point.kind),
                    (&metadata.descriptions, number),
                    (&noted, &point.word_slots),
                )?;
                operands(&replay, allocation, reads, point)?;
                past_frame_node(&mut replay, lives, point, definition)?;
                if let Some(value) = node.defined() {
                    define(&mut replay, allocation, (node, value), definition)?;
                }
                replay.bind(node);
                apply(&mut replay, allocation, definition)?;
                continue;
            }
            // A `Copy` reads nothing: it says which value a register holds.
            if !matches!(node, Node::Copy { .. }) {
                for operand in node.uses() {
                    in_register(&replay, allocation, operand, use_position)?;
                }
            }
            if let Node::FrameRead { register, .. } = node
                && !replay.reads_own_word(*register)
            {
                return Err(VerifyError::StaleFrameWord {
                    register: *register,
                    position: use_position,
                });
            }
            if let Some(fallback) = node.fallback()
                && graph.block(*block).exit_position(fallback) == Some(index)
            {
                enters(&replay, allocation, lives, (*block, fallback))?;
            }
            if node.trap().is_some() {
                let kind = PointKind::Trap { node: Some(index) };
                let (number, point, described) = next_point(&mut points, use_position, kind)?;
                // The box of a `Float64` an instruction assigned to a register
                // blocks share runs that instruction again, before which the
                // register's word still is what it was.
                let mut boxed = None;
                if matches!(node, Node::FloatToTagged { .. }) && !replay.unstored.is_empty() {
                    let mut without = replay.clone();
                    for later in &nodes[index + 1..] {
                        if let Node::StoreShared { register, source } = later
                            && node.defined() == Some(*source)
                        {
                            without.unstored.remove(register);
                        }
                    }
                    boxed = Some(without);
                }
                let stopped = boxed.as_ref().unwrap_or(&replay);
                names_values(stopped, allocation, lives, use_position)?;
                interrupt(stopped, point, described)?;
                description(
                    stopped,
                    described,
                    None,
                    (&metadata.descriptions, number),
                    (&noted, &[]),
                )?;
            }
            if leaf_calls.binary_search(&use_position).is_ok() {
                let lost = replay.machine.iter().find(|(spot, value)| {
                    matches!(spot, Spot::Machine(register) if !survivors.contains(register)
                        && allocation.location_of(**value, definition)
                            == Location::Register(*register))
                        && lives.live_at(**value, definition)
                });
                let lost_float = replay.floats.iter().find(|(register, value)| {
                    !float_survivors.contains(register)
                        && allocation.location_of(**value, definition)
                            == Location::FloatRegister(**register)
                        && lives.live_at(**value, definition)
                });
                let lost = lost
                    .map(|(_, value)| *value)
                    .or(lost_float.map(|(_, value)| *value));
                if let Some(value) = lost {
                    return Err(VerifyError::LeafClobbered {
                        value,
                        position: use_position,
                    });
                }
                replay.machine.retain(
                    |spot, _| matches!(spot, Spot::Machine(register) if survivors.contains(register)),
                );
                (replay.floats).retain(|register, _| float_survivors.contains(register));
            }
            if let Some(value) = node.defined() {
                define(&mut replay, allocation, (node, value), definition)?;
            }
            if let Node::StoreShared { register, source } = node {
                let bound = replay.interpreter[usize::from(*register)];
                if !graph.shared.contains(*register)
                    || !bound.is_some_and(|bound| replay.is_read_as(bound, *source))
                {
                    return Err(VerifyError::StaleFrameWord {
                        register: *register,
                        position: use_position,
                    });
                }
                replay.unstored.remove(register);
                replay.unshared.remove(register);
            }
            replay.bind(node);
            apply(&mut replay, allocation, definition)?;
        }
        let end_use = positions.end_use(*block);
        apply(&mut replay, allocation, end_use)?;
        if let Some(value) = graph.block(*block).end.uses() {
            in_register(&replay, allocation, value, end_use)?;
        }
        if poll_target(graph, *block).is_some() {
            let (number, point, described) = next_point(&mut points, end_use, PointKind::Poll)?;
            names_values(&replay, allocation, lives, end_use)?;
            interrupt(&replay, point, described)?;
            description(
                &replay,
                described,
                None,
                (&metadata.descriptions, number),
                (&noted, &[]),
            )?;
            // The code goes on past the poll, where a collection may have left
            // a register it does not name as it was.
            let named = allocation.standing_at[&end_use].registers;
            replay.machine.retain(
                |spot, _| matches!(spot, Spot::Machine(register) if named & 1 << register.0 != 0),
            );
            // A frame that switches into the code at the loop's head, checked
            // once a head.
            let head = poll_target(graph, *block).filter(|head| entered.insert(*head));
            if let Some(head) = head
                && let Some(restores) = head_restores(graph, allocation, described, head)
            {
                replay_head_entry(graph, allocation, described, &restores, head)?;
            }
        }
        if graph.end_trap(*block).is_some() {
            let kind = PointKind::Trap { node: None };
            let (number, point, described) = next_point(&mut points, end_use, kind)?;
            names_values(&replay, allocation, lives, end_use)?;
            interrupt(&replay, point, described)?;
            description(
                &replay,
                described,
                None,
                (&metadata.descriptions, number),
                (&noted, &[]),
            )?;
        }
        apply(&mut replay, allocation, positions.end_definition(*block))?;
        for successor in graph.block(*block).end.successors() {
            if let Some(register) = replay.unshared.iter().min()
                && !graph.shared_in(successor).is_empty()
            {
                return Err(VerifyError::StaleFrameWord {
                    register: *register,
                    position: end_use,
                });
            }
            enters(&replay, allocation, lives, (*block, successor))?;
        }
    }
    if points.next().is_some() {
        return Err(VerifyError::Unaligned);
    }
    Ok(())
}

/// The next of `points`, which must be the one `kind` at `position`.
fn next_point<'all>(
    points: &mut impl Iterator<Item = (usize, (&'all PointPlaces, &'all InterruptPoint))>,
    position: u32,
    kind: PointKind,
) -> Result<(usize, &'all PointPlaces, &'all InterruptPoint), VerifyError> {
    let (number, (point, described)) = points.next().ok_or(VerifyError::Unaligned)?;
    if point.position != position || point.kind != kind {
        return Err(VerifyError::Unaligned);
    }
    Ok((number, point, described))
}

/// Checks the operands of a frame node, whose `reads` pair each register with
/// the value its template takes it to hold: each where `point` says, in a word
/// of the frame, as a constant, or in a register no template computes in.
fn operands(
    replay: &Replay<'_>,
    allocation: &Allocation,
    reads: &[(u16, ValueId)],
    point: &PointPlaces,
) -> Result<(), VerifyError> {
    if point.operands.len() != reads.len() {
        return Err(VerifyError::Unaligned);
    }
    let graph = replay.graph;
    let scope = graph.block(point.block).scope;
    let class_word = (!graph.scopes.is_empty()).then(|| {
        graph
            .scope(scope)
            .header_register(HeaderBinding::CurrentClass)
    });
    for ((register, value), (operand, location)) in reads.iter().zip(&point.operands) {
        // An inlined scope's current class is computed for it where something
        // reads it, and never bound to its word: what is bound there is what a
        // register of the sender's held before the scope lay over it.
        let is_read = if class_word == Some(*register)
            && matches!(graph.defining_node(*value), Some(Node::CurrentClass { .. }))
        {
            true
        } else {
            let bound = replay.interpreter[usize::from(*register)];
            bound.is_some_and(|bound| replay.is_read_as(bound, *value))
        };
        let left_alone = match location {
            Location::Register(held) => allocation.operand_registers.contains(held),
            Location::Slot(_) | Location::Constant(_) => true,
            Location::FloatRegister(_) | Location::RawSlot(_) | Location::EliminatedBlock(_) => {
                false
            }
        };
        if operand != register || !left_alone || !is_read || !replay.holds(*location, *value) {
            return Err(VerifyError::Misplaced {
                value: *value,
                position: point.position,
            });
        }
    }
    // What a refused call finds again, the template has left alone too.
    let computed_in = point
        .registers
        .iter()
        .find(|(_, _, location)| match location {
            Location::Register(held) => !allocation.operand_registers.contains(held),
            Location::FloatRegister(_) => true,
            _ => false,
        });
    match computed_in {
        Some((_, value, _)) => Err(VerifyError::Misplaced {
            value: *value,
            position: point.position,
        }),
        None => Ok(()),
    }
}

/// Takes the replay past the frame node at `point`, whose code goes on at
/// `definition`: no machine register holds anything, and no word of the frame
/// does but those the point names to the collector and those a value kept for
/// a block alone lies in, whose slot the description lists apart. Every
/// tagged value that lives on must lie in one of them, and every `Float64` in
/// its slot.
fn past_frame_node(
    replay: &mut Replay<'_>,
    lives: &Intervals,
    point: &PointPlaces,
    definition: u32,
) -> Result<(), VerifyError> {
    names_only_words(
        replay,
        &point.word_slots,
        (lives, definition),
        point.position,
    )?;
    replay.words.retain(|slot, value| {
        point.word_slots.contains(slot)
            || lives.live_at(*value, definition) && !lives.needed_at(*value, definition)
    });
    let misplaced = |value: &ValueId| VerifyError::Misplaced {
        value: *value,
        position: point.position,
    };
    let kept: HashSet<ValueId> = (replay.words.values().chain(replay.raw.values()))
        .copied()
        .collect();
    let lost = |value: &&ValueId| {
        lives.live_at(**value, definition)
            && constant_of(replay.graph, **value).is_none()
            && !kept.contains(value)
    };
    if let Some(value) = (replay.machine.values().chain(replay.floats.values())).find(lost) {
        return Err(misplaced(value));
    }
    replay.keep_nothing();
    Ok(())
}

/// Notes the value a node defines, `value`, where the allocation places it: in
/// a register of its kind; for a frame node, whose template writes it there,
/// in its slot too; and nowhere for one that lies without a slot of its own
/// -- a constant, and a word of the frame's caller, which nothing writes.
fn define(
    replay: &mut Replay<'_>,
    allocation: &Allocation,
    (node, value): (&Node, ValueId),
    position: u32,
) -> Result<(), VerifyError> {
    let graph = replay.graph;
    let own_word = match node {
        Node::FrameRead { register, .. } if !graph.shared.contains(*register) => Some(*register),
        Node::Receiver { .. } if !graph.scopes.is_empty() => Some(
            graph
                .scope(ScopeId::ROOT)
                .header_register(HeaderBinding::Receiver),
        ),
        _ => None,
    }
    .map(|register| Location::Slot(FrameSlot(register)));
    if let Some(word) = own_word {
        replay.place(value, word);
    }
    let location = allocation.location_of(value, position);
    let placed = match location {
        Location::Register(register) => {
            if !allocation.allocatable.contains(&register) {
                return Err(VerifyError::NotAllocatable { position });
            }
            true
        }
        Location::FloatRegister(register) => {
            if !allocation.float_allocatable.contains(&register) {
                return Err(VerifyError::NotAllocatable { position });
            }
            true
        }
        Location::Slot(_) => own_word == Some(location) || matches!(node, Node::Frame { .. }),
        Location::Constant(word) => constant_of(graph, value) == Some(word),
        Location::RawSlot(_) | Location::EliminatedBlock(_) => false,
    };
    if !placed {
        return Err(VerifyError::Misplaced { value, position });
    }
    replay.place(value, location);
    Ok(())
}

/// Checks what a frame that stands at the poll or the trap at `position` names
/// to the collector (`allocate::StandingValues`): every word of the frame that
/// holds a tagged value the code or the frame goes on with, and a machine
/// register for one no word holds, since a collection leaves any other as it
/// was, and no register nothing goes on with. A value kept for a block alone
/// lies in its slot, which the description lists apart.
fn names_values(
    replay: &Replay<'_>,
    allocation: &Allocation,
    lives: &Intervals,
    position: u32,
) -> Result<(), VerifyError> {
    let named = &allocation.standing_at[&position];
    let misplaced = |value: &ValueId| VerifyError::Misplaced {
        value: *value,
        position,
    };
    let is_tagged = |value: &ValueId| !replay.graph.is_float(*value);
    for (slot, value) in &replay.words {
        if is_tagged(value) && lives.needed_at(*value, position) && !named.words.contains(slot) {
            return Err(misplaced(value));
        }
    }
    for (spot, value) in &replay.machine {
        let Spot::Machine(register) = spot else {
            continue;
        };
        let names = |register: Register| named.registers & 1 << register.0 != 0;
        let is_named = names(*register);
        if !lives.live_at(*value, position) {
            continue;
        }
        let needed = lives.needed_at(*value, position);
        let lies_in_a_word = replay.words.values().any(|held| held == value)
            || constant_of(replay.graph, *value).is_some();
        // A register given up at the point still holds what now lies in the
        // value's slot, or in a register its leaf call keeps, and is read no
        // more.
        let lies_in_another = needed
            && replay.machine.iter().any(|(spot, held)| {
                held == value && matches!(spot, Spot::Machine(other) if names(*other))
            });
        if is_named && !needed || !is_named && !lies_in_a_word && !lies_in_another {
            return Err(misplaced(value));
        }
    }
    names_only_words(replay, &named.words, (lives, position), position)
}

/// Checks that each word of the frame `named`, which the interrupt point at
/// `position` names to the collector, holds a tagged value needed at `past`,
/// where the code goes on: the collector traces the word it finds there,
/// whatever it is.
fn names_only_words(
    replay: &Replay<'_>,
    named: &[FrameSlot],
    (lives, past): (&Intervals, u32),
    position: u32,
) -> Result<(), VerifyError> {
    let holds_word = |slot: &FrameSlot| {
        (replay.words.get(slot)).is_some_and(|value| lives.needed_at(*value, past))
    };
    match named.iter().find(|slot| !holds_word(slot)) {
        Some(slot) => Err(VerifyError::NamedWithoutWord {
            slot: slot.0,
            position,
        }),
        None => Ok(()),
    }
}

/// Where a loop head's entry reads a value from (`head_restores`): a word of
/// the interpreter's frame it came from, or a constant's. For a `Float64` the
/// word is a `Float`'s, which the entry decodes (`HeadSlot::Raw`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeadSource {
    Frame(u16),
    /// The word of a register only a block reading the frame by reference may
    /// still read (`retained_at`), a value of its own at the head: the
    /// variable's, or what a collection or an exit left in its place,
    /// `Word::DEAD_REGISTER`, which the code carries on as it is.
    MayBeDropped(u16),
    Word(u64),
}

/// The slot a value lies in at a loop's head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadSlot {
    /// A tagged value's word of the frame.
    Word(FrameSlot),
    /// A `Float64`'s, the double decoded from the source's word as
    /// `MacroAssembler::load_float` decodes a `Float`, which cannot fail: the
    /// frame was checked to hold a `Float` there before it entered
    /// (`Holds::Float`).
    Raw(u16),
}

/// One value a loop head's entry brings: which, from where, and into which
/// machine register, which slot, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeadRestore {
    pub(crate) value: ValueId,
    pub(crate) source: HeadSource,
    pub(crate) register: Option<Register>,
    pub(crate) slot: Option<HeadSlot>,
}

/// The tagged word of `value` where a `Float` constant defines it: the
/// `SmallFloat64` it is.
fn float_constant_word(graph: &Graph, value: ValueId) -> Option<u64> {
    match graph.defining_node(value)? {
        Node::FloatConstant { bits, .. } => Some(
            crate::heap::Immediate::small_float(f64::from_bits(*bits))
                .expect("internal: a Float constant is a SmallFloat64's")
                .bits(),
        ),
        _ => None,
    }
}

/// The registers of the frame words the frame keeps at the interrupt
/// point `described`, in the physical frame's numbering: every register
/// of its chain the collector's pre-pass may not drop (`FrameAt::nilled`),
/// which the collector traces and keeps current. The
/// pre-pass drops more than the point leaves unnamed: a point names what a
/// block may still read wherever the frame may have made one, so that a loop
/// head's entry reads none of those otherwise
/// (`r[vm.compiler.inlined-temporaries-fresh]`).
fn kept_at(graph: &Graph, described: &InterruptPoint) -> Vec<u16> {
    let nilled = &(graph.frame_at(described.stands_at, Standing::Before)).nilled();
    described
        .scopes
        .iter()
        .flat_map(|scope| {
            scope
                .locations
                .iter()
                .filter(move |(own, _)| !nilled.contains(scope.offset + own))
                .map(move |(own, _)| scope.offset + own)
        })
        .collect()
}

/// The registers the interrupt point `described` names whose frame words the
/// pre-pass keeps only where the frame made a block naming its registers by
/// reference (`Heap::retain_registers`), since nobody else reads them any more,
/// in the physical numbering: none of `kept_at`'s, and none whose stretch has
/// ended. That a frame made a block does not say that it holds the word: what
/// no block it can still make names is dropped before it makes the next.
fn retained_at(graph: &Graph, described: &InterruptPoint) -> HashSet<u16> {
    if (described.scopes.iter())
        .all(|scope| !(graph.scope(scope.scope).by_counter).keeps_more_for_blocks())
    {
        return HashSet::new();
    }
    let frame = graph.frame_at(described.stands_at, Standing::Before);
    let (nilled, lost) = (frame.nilled(), frame.lost());
    (described.scopes.iter())
        .flat_map(|scope| (scope.locations.iter()).map(|(own, _)| scope.offset + own))
        .filter(|register| nilled.contains(*register) && !lost.contains(*register))
        .collect()
}

/// A value the code at a loop's head goes on with: where it lies there, and
/// the registers bound to it, whose words the interpreter's frame holds it in
/// as it stands at the head.
struct HeadValue {
    value: ValueId,
    /// The machine register it enters in, if it does.
    register: Option<Register>,
    /// Where it lies besides, or instead.
    stable: Option<Location>,
    bound: Vec<u16>,
}

/// Every value live at the top of `head`, its phis among them, in the order of
/// the values: what the state every way in brings (`allocate::Entry`) says of
/// it. The frame holds a cached word no register is bound to where it holds the
/// `Float64` it is the word of.
fn values_at_head(graph: &Graph, allocation: &Allocation, head: BlockId) -> Option<Vec<HeadValue>> {
    let entry = allocation.entries[head.index()].as_ref()?;
    debug_assert!(
        entry.floats.is_empty(),
        "internal: every Float64 enters a merge in its raw slot"
    );
    let defined = allocation.positions.phi_definition(head);
    let mut places: BTreeMap<ValueId, (Option<Register>, Option<Location>)> = BTreeMap::new();
    for (value, location) in allocation.stored_at(entry) {
        places.entry(value).or_default().1 = Some(location);
    }
    for (register, value) in &entry.machine {
        places.entry(*value).or_default().0 = Some(*register);
    }
    let mut bound: HashMap<ValueId, Vec<u16>> = HashMap::new();
    for (register, value) in (0..).zip(allocation.bindings_at.all_at(head)?) {
        if let Some(value) = value {
            bound.entry(value).or_default().push(register);
        }
    }
    let values = places
        .into_iter()
        .filter(|(value, _)| allocation.live_at(*value, defined))
        .map(|(value, (register, stable))| {
            let mut each = bound.get(&value).cloned().unwrap_or_default();
            if let Some(word) = graph.float_words.get(&value)
                && each.is_empty()
            {
                each = bound.get(&word.float).cloned().unwrap_or_default();
            }
            HeadValue {
                value,
                register,
                stable,
                bound: each,
            }
        })
        .collect();
    Some(values)
}

/// The word `value` always is: a constant's, and a `Float` constant's the
/// `SmallFloat64`'s.
fn word_of_constant(graph: &Graph, value: ValueId) -> Option<u64> {
    constant_of(graph, value).or_else(|| float_constant_word(graph, value))
}

/// The registers of the frame words a frame of the interpreter's that stands
/// where `described` does holds its values in: those the collector's pre-pass
/// keeps (`kept_at`), and the receiver and the current class of each scope,
/// words of the header, which it never drops.
/// A set, since every register bound at a head is looked up in it.
fn held_at(graph: &Graph, described: &InterruptPoint) -> HashSet<u16> {
    let mut held: HashSet<u16> = kept_at(graph, described).into_iter().collect();
    for stopped in &described.scopes {
        let scope = graph.scope(stopped.scope);
        held.insert(scope.header_register(HeaderBinding::Receiver));
        held.insert(scope.header_register(HeaderBinding::CurrentClass));
    }
    held
}

/// Whether the code takes `value` for no more than a word, so that it may be
/// what a dropped variable left (`Word::DEAD_REGISTER`).
fn is_any_word(graph: &Graph, value: ValueId) -> bool {
    word_of_constant(graph, value).is_none()
        && !graph.is_float(value)
        && graph.kind(value) == ValueKind::Unknown
}

/// What a frame that switches into the code at the loop's head `head`, which
/// `described`, the point of a poll there, stands at, brings it: every value
/// live there, each phi's from its own register's word, into the register and
/// the slot the head takes it in. Each is read from a frame word the frame
/// holds (`held_at`), as the run loop copied it before the frame was the
/// code's, so that no place it goes to is a word another is read from, or a
/// constant from its word. What lies in the word its caller left it in is
/// brought only where a collection may have dropped that word
/// (`Heap::trace_stack`), and a constant only into a register. A `Float64` is
/// decoded from its `Float`, and its cached word is that `Float`, or `nil`
/// where the code makes another. A register only a block may still read
/// (`retained_at`) has a value of its own there, brought as the frame holds it,
/// dropped or not. `None` where a value the code goes on with is in no such word
/// and no constant: no frame enters there.
pub(crate) fn head_restores(
    graph: &Graph,
    allocation: &Allocation,
    described: &InterruptPoint,
    head: BlockId,
) -> Option<Vec<HeadRestore>> {
    let held = held_at(graph, described);
    let retained = retained_at(graph, described);
    let mut restores = Vec::new();
    for each in values_at_head(graph, allocation, head)? {
        let value = each.value;
        let stands = |slot: FrameSlot| graph.keeps_its_place(slot.0) && held.contains(&slot.0);
        let slot = match each.stable {
            Some(Location::Slot(slot)) if stands(slot) => None,
            Some(Location::Slot(slot)) => Some(HeadSlot::Word(slot)),
            Some(Location::RawSlot(slot)) => Some(HeadSlot::Raw(slot)),
            _ => None,
        };
        if each.register.is_none() && slot.is_none() {
            continue;
        }
        let own_word = match each.stable {
            Some(Location::Slot(word)) if stands(word) => Some(word.0),
            _ => None,
        };
        let in_the_frame = || (each.bound.iter().copied()).find(|register| held.contains(register));
        let source = if let Some(word) = word_of_constant(graph, value) {
            HeadSource::Word(word)
        } else if let Some(register) = own_word.or_else(in_the_frame) {
            HeadSource::Frame(register)
        } else if (graph.float_words.get(&value)).is_some_and(|word| !word.certain) {
            HeadSource::Word(Immediate::NIL.bits())
        } else {
            let [register] = each.bound[..] else {
                return None;
            };
            if !retained.contains(&register) || !is_any_word(graph, value) {
                return None;
            }
            HeadSource::MayBeDropped(register)
        };
        restores.push(HeadRestore {
            value,
            source,
            register: each.register,
            slot,
        });
    }
    Some(restores)
}

/// The words of the headers of `described`'s inlined scopes that the code from
/// a loop's head on reads (`Graph::words_of`), each where the interpreter's
/// frame has it and where the copy's does.
pub(crate) fn head_scope_words(graph: &Graph, described: &InterruptPoint) -> Vec<(u16, u16)> {
    let inlined = (described.scopes.iter()).filter(|stopped| stopped.scope != ScopeId::ROOT);
    inlined
        .flat_map(|stopped| {
            let count = graph.scope(stopped.scope).argument_count;
            let words = graph.words_of(stopped.scope);
            let flags =
                (words.flags).map(|word| (Heap::machine_divorce(count).flags_register, word));
            let (guard, level) = Heap::own_slot_registers(count);
            let own_slots = (words.own_slots).map(|own| [(guard, own.0), (level, own.1)]);
            (flags.into_iter())
                .chain(own_slots.into_iter().flatten())
                .map(|(register, word)| (stopped.offset + register, word))
        })
        .collect()
}

/// What a frame running the body's baseline code or the interpreter, at the
/// backward jump to a loop's head, must hold for the code from the head on to
/// compute what the interpreter would (`docs/design/execution.md`, "On-stack
/// replacement into optimized code"): read off the graph and the state the
/// allocation enters the head with, never listed by hand (`entry_facts`). The
/// frame is checked against it before it enters (`jit::switch_into_optimized`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryFacts {
    /// The chain of scopes the head stands in, innermost first, the body's
    /// own last: the activations that must stand above and at the
    /// physical frame, as the exit at a poll there would have written them.
    pub(crate) scopes: Vec<ScopeFact>,
    /// What the frame words the entry reads, or the code from the head on
    /// takes for a value's, must hold.
    pub(crate) words: Vec<WordFact>,
    /// Whether no frame may enter there: the chain holds a block the compile
    /// eliminated, or runs one.
    pub(crate) refused: bool,
}

/// One scope of a head's chain as the activation running it must be: its
/// body, an inlined one by the code id the interpreter's activation of it
/// names, which every full collection keeps for the copy
/// (`jit::inlined_code_ids`), and the copy's own by none, since a full
/// collection frees that id where nothing runs the body and the body's next
/// push mints another (`r[vm.machine.zone-keeps-no-body-alive]`); the
/// instruction it stands at -- the loop's head for the innermost, the send
/// it is inlined at for every other; where its register 0 lies in the
/// physical frame; the receiver's and the entered application, where the
/// plan knew them and so the code relies on them; and for an inlined scope
/// how its current class is found, which the exit's walk computes and the
/// code's frame nodes compute again; and whether it has made a block
/// that reads its registers by reference. The feedback base its sends'
/// cells are found from, which a slide of the sites moves, is asked of the
/// installed copy, by the scope (`jit::switch_refusal`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeFact {
    pub(crate) scope: ScopeId,
    /// `None` for the copy's own body, the last scope of every chain and no
    /// other's.
    pub(crate) inlined: Option<CodeId>,
    pub(crate) program_counter: u32,
    pub(crate) offset: u16,
    pub(crate) receiver: Option<ApplicationIndex>,
    pub(crate) entered: Option<ApplicationIndex>,
    pub(crate) class: Option<super::graph::ClassRecipe>,
    /// Whether the scope's frame retains its registers from the head on, as
    /// the code knows it (`Graph::retention`): where it knows that it does
    /// not, its descriptions leave out what only a block reading them by
    /// reference still reads.
    pub(crate) retention: Retention,
}

impl ScopeFact {
    /// Whether the scope's body is the one `code_id` names now, asked of the
    /// activation at the scope's place in a chain as long as the head's: its
    /// last is a frame whose own copy this is, found by its body
    /// (`jit::copy_of_activation`), so that nothing is left to compare.
    pub(crate) fn runs(&self, code_id: CodeId) -> bool {
        self.inlined.is_none_or(|inlined| inlined == code_id)
    }
}

/// A register of an activation of a head's chain: which, by its index in
/// `EntryFacts::scopes`, and the register in that activation's own
/// numbering. An interpreter's frames stand where they stand, so that a
/// fact names no word of the frame the copy would lay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScopeRegister {
    pub(crate) scope: u16,
    pub(crate) register: u16,
}

impl ScopeRegister {
    /// The register `physical` of the copy's frame is, `scopes` a chain
    /// innermost first: of the innermost whose frame reaches it, since an
    /// inlined scope's arguments are registers of its sender's too.
    fn of_physical(scopes: &[ScopeFact], physical: u16) -> ScopeRegister {
        (0_u16..)
            .zip(scopes)
            .find_map(|(index, scope)| {
                let register = physical.checked_sub(scope.offset)?;
                Some(ScopeRegister {
                    scope: index,
                    register,
                })
            })
            .expect("internal: the body's own scope begins at register 0")
    }
}

/// What one frame word must hold (`EntryFacts::words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WordFact {
    pub(crate) register: ScopeRegister,
    pub(crate) holds: Holds,
}

/// What a frame word must hold for the value the code takes it for: a
/// `SmallInteger` or a Boolean where the value's kind says so, which the
/// code then tests no more; a `Float` -- a `SmallFloat64` or a boxed
/// `Float` -- where the value is a `Float64`, which the head's entry
/// decodes into its raw slot without a check (`HeadSlot::Raw`);
/// the very word of a constant, which the code may use for it, a `Float`
/// constant's its `SmallFloat64`'s; or, of every register but a value's first,
/// the value of those before it, which the code reads any of for it: the same
/// word, or a `Float` of the same bits, since an exit may have boxed one twice
/// (`jit::failed_facts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    /// Nothing the code relies on, but that the registers after it hold the
    /// same.
    Any,
    SmallInteger,
    Boolean,
    Float,
    Word(u64),
    SameValue,
}

/// What the scope `scope` of a compile is known to be beside its graph,
/// where the plan knew them: its receiver's and its entered application.
pub(crate) type KnownOfScope<'plan> =
    &'plan dyn Fn(ScopeId) -> (Option<ApplicationIndex>, Option<ApplicationIndex>);

/// The facts a frame must hold to enter the code at the loop's head `head`,
/// where `described`, the point of a poll there, stands (`EntryFacts`), marked
/// `refused` where none may: one whose chain holds a block the compile
/// eliminated, or runs one, which such a frame holds as a closure the code
/// would not read.
///
/// Every fact is the head's: a value the code goes on with there -- a phi, or
/// one defined before the loop -- lies in the frame words of the registers
/// bound to it, and what the code assumes of it is what its definition gives
/// it -- its kind, a phi's the one every way in brings, and for a constant its
/// word -- since the graph refines no value along a way, numbers no two nodes
/// as one and moves no node across the loop's head. So every register bound to
/// a value live at the head whose frame word the frame holds (`held_at`)
/// names a fact: the first of a value's the value's kind or word, every other
/// its sameness with those before it. The facts of a value lie together. A
/// register only a block reading the frame by reference may still read
/// (`retained_at`) names none: it has a value of its own at the head, which the
/// code takes for no more than a word (`Builder::only_for_blocks`), so that the
/// frame enters with what it holds there, a dropped one's word too. A value no
/// longer live there asks for nothing: its words stay the frame's own.
pub(crate) fn entry_facts(
    graph: &Graph,
    allocation: &Allocation,
    described: &InterruptPoint,
    head: BlockId,
    known: KnownOfScope<'_>,
) -> EntryFacts {
    let scopes: Vec<ScopeFact> = described
        .scopes
        .iter()
        .map(|stopped| {
            let (receiver, entered) = known(stopped.scope);
            ScopeFact {
                scope: stopped.scope,
                inlined: (stopped.scope != ScopeId::ROOT).then_some(stopped.code_id),
                program_counter: stopped.program_counter,
                offset: stopped.offset,
                receiver,
                entered,
                class: graph.scope(stopped.scope).class,
                retention: graph.retention(described.stands_at, stopped.scope),
            }
        })
        .collect();
    let mut refused = described.holds_eliminated_blocks()
        || described
            .scopes
            .iter()
            .any(|stopped| graph.scope(stopped.scope).block.is_some());
    let held = held_at(graph, described);
    debug_assert!(
        blocks_values_are_their_own(graph, allocation, described, head),
        "internal: a register only a block may still read is a value of its own at a head"
    );
    let mut words = Vec::new();
    let values = values_at_head(graph, allocation, head).unwrap_or_default();
    let listed: HashSet<ValueId> = values.iter().map(|each| each.value).collect();
    for each in values {
        // A cached word no register is bound to is the frame's word of its
        // `Float64`, whose facts are asked for that value where it lives. One
        // that is a register's own value besides is held to what any is.
        let own = (each.bound.first()).is_some_and(|register| {
            allocation.bindings_at.value_at(head, *register) == Some(each.value)
        });
        let word_of = graph.float_words.get(&each.value).filter(|_| !own);
        if word_of.is_some_and(|word| listed.contains(&word.float)) {
            continue;
        }
        if matches!(
            graph.defining_node(each.value),
            Some(Node::EliminatedBlock { .. })
        ) {
            refused = true;
        }
        let registers = each.bound.iter().copied();
        let mut bound = registers
            .filter(|register| held.contains(register))
            .peekable();
        let constant = word_of_constant(graph, each.value);
        let kind = match constant {
            Some(word) => Holds::Word(word),
            None if graph.is_float(each.value) || word_of.is_some() => Holds::Float,
            None => match graph.kind(each.value) {
                ValueKind::SmallInteger => Holds::SmallInteger,
                ValueKind::Boolean => Holds::Boolean,
                ValueKind::Unknown => Holds::Any,
            },
        };
        let Some(register) = bound.next() else {
            continue;
        };
        // A register alone that may hold anything is held to nothing.
        if kind == Holds::Any && bound.peek().is_none() {
            continue;
        }
        let others = bound.map(|register| (register, Holds::SameValue));
        words.extend(
            std::iter::once((register, kind))
                .chain(others)
                .map(|(register, holds)| WordFact {
                    register: ScopeRegister::of_physical(&scopes, register),
                    holds,
                }),
        );
    }
    EntryFacts {
        scopes,
        words,
        refused,
    }
}

/// Whether each register only a block may still read where `described` stands
/// at the loop's head `head` is bound to a value no other register is, which the
/// code takes for no more than a word. One the compile's block lies in is no
/// frame's to bring (`EntryFacts::refused`).
fn blocks_values_are_their_own(
    graph: &Graph,
    allocation: &Allocation,
    described: &InterruptPoint,
    head: BlockId,
) -> bool {
    let retained = retained_at(graph, described);
    let values = values_at_head(graph, allocation, head).unwrap_or_default();
    values.iter().all(|each| {
        let eliminated = matches!(
            graph.defining_node(each.value),
            Some(Node::EliminatedBlock { .. })
        );
        let for_blocks = each
            .bound
            .iter()
            .any(|register| retained.contains(register));
        !for_blocks || eliminated || each.bound.len() == 1 && is_any_word(graph, each.value)
    })
}

/// Checks the frame a switch brings into the code at the loop's head `head`,
/// where `described`, the point of a poll there, stands, as `restores` brings
/// it. Its words are the interpreter's: one the frame holds (`held_at`) holds
/// what the head binds the register to, which the facts checked, and one it may
/// have dropped is brought only to a value that is no more than a word. With what the entry
/// writes, the head finds everything it assumes (`allocate::Entry`) of every
/// value live there, in its register and in its slot.
fn replay_head_entry(
    graph: &Graph,
    allocation: &Allocation,
    described: &InterruptPoint,
    restores: &[HeadRestore],
    head: BlockId,
) -> Result<(), VerifyError> {
    let position = allocation.positions.entry(head);
    let misplaced = |value: ValueId| VerifyError::Misplaced { value, position };
    let held = held_at(graph, described);
    let retained = retained_at(graph, described);
    let values = values_at_head(graph, allocation, head).ok_or(VerifyError::Unaligned)?;
    let root = graph.scope(ScopeId::ROOT);
    // What a word of the frame is known to hold, the body's own receiver being
    // bound to no register.
    let in_word = |register: u16| -> Option<ValueId> {
        let receiver = root.header_register(HeaderBinding::Receiver);
        if register == receiver {
            return (graph.blocks[0].nodes.iter()).find_map(|node| match node {
                Node::Receiver { value } => Some(*value),
                _ => None,
            });
        }
        allocation.bindings_at.value_at(head, register)
    };
    // What a register bound to the value, or to the `Float64` it is the
    // cached word of, holds.
    let word = |value: ValueId| graph.float_words.get(&value);
    let is_of = |bound: Option<ValueId>, value: ValueId| {
        bound == Some(value) || bound.is_some() && bound == word(value).map(|word| word.float)
    };
    let mut machine: HashMap<Register, ValueId> = HashMap::new();
    let mut slots: HashMap<Location, ValueId> = HashMap::new();
    for restore in restores {
        let value = restore.value;
        let brings_it = match &restore.source {
            HeadSource::Frame(register) => {
                held.contains(register) && is_of(in_word(*register), value)
            }
            HeadSource::MayBeDropped(register) => {
                retained.contains(register)
                    && in_word(*register) == Some(value)
                    && is_any_word(graph, value)
            }
            HeadSource::Word(bits) => {
                let absent = word(value)
                    .filter(|word| !word.certain)
                    .map(|_| Immediate::NIL.bits());
                word_of_constant(graph, value).or(absent) == Some(*bits)
            }
        };
        if !brings_it {
            return Err(misplaced(value));
        }
        if let Some(register) = restore.register {
            machine.insert(register, value);
        }
        match restore.slot {
            // It is another's.
            Some(HeadSlot::Word(slot))
                if graph.fixed.contains(slot.0)
                    || (graph.keeps_its_place(slot.0) && held.contains(&slot.0)) =>
            {
                return Err(misplaced(value));
            }
            Some(HeadSlot::Word(slot)) => {
                slots.insert(Location::Slot(slot), value);
            }
            Some(HeadSlot::Raw(slot)) => {
                slots.insert(Location::RawSlot(slot), value);
            }
            None => {}
        }
    }
    for each in values {
        let value = each.value;
        let in_register = each
            .register
            .is_none_or(|register| machine.get(&register) == Some(&value));
        let in_slot = match each.stable {
            None => each.register.is_some(),
            Some(Location::Constant(word)) => word_of_constant(graph, value) == Some(word),
            Some(location) => {
                slots.get(&location) == Some(&value)
                    || matches!(location, Location::Slot(word)
                        if graph.keeps_its_place(word.0)
                            && held.contains(&word.0)
                            && is_of(in_word(word.0), value))
            }
        };
        if !(in_register && in_slot) {
            return Err(misplaced(value));
        }
    }
    Ok(())
}

/// Checks that `value`, read in a machine register at `position`, is
/// where the allocation says.
fn in_register(
    replay: &Replay<'_>,
    allocation: &Allocation,
    value: ValueId,
    position: u32,
) -> Result<(), VerifyError> {
    let location = allocation.location_of(value, position);
    let in_a_register = matches!(location, Location::Register(_) | Location::FloatRegister(_));
    if in_a_register && replay.holds(location, value) {
        Ok(())
    } else {
        Err(VerifyError::Misplaced { value, position })
    }
}

/// Replays the moves at `position`.
fn apply(
    replay: &mut Replay<'_>,
    allocation: &Allocation,
    position: u32,
) -> Result<(), VerifyError> {
    for each in allocation.moves_at(position) {
        apply_move(replay, allocation, *each, position)?;
    }
    Ok(())
}

/// Replays the move `each` at `position`: what it reads must hold its value.
fn apply_move(
    replay: &mut Replay<'_>,
    allocation: &Allocation,
    each: Move,
    position: u32,
) -> Result<(), VerifyError> {
    let allocatable = |spot: Spot| match spot {
        Spot::Machine(register) => allocation.allocatable.contains(&register),
        Spot::Scratch => true,
    };
    let holds_double = |register: FloatRegister| allocation.float_allocatable.contains(&register);
    let in_a_register = |replay: &Replay<'_>, from: Spot| replay.machine.get(&from).copied();
    let (value, registers_allocatable, held) = match each {
        Move::Transfer { value, from, into } => (
            value,
            allocatable(from) && allocatable(into),
            in_a_register(replay, from),
        ),
        Move::StoreWord { value, from, .. } => {
            (value, allocatable(from), in_a_register(replay, from))
        }
        Move::LoadWord { value, slot, into } => (
            value,
            allocatable(Spot::Machine(into)),
            replay.words.get(&slot).copied(),
        ),
        Move::CopyWord { value, from, .. } => {
            let held = match from {
                SlotSpot::Slot(slot) => replay.words.get(&slot).copied(),
                SlotSpot::Scratch => replay.saved,
            };
            (value, true, held)
        }
        Move::LoadConstant { value, word, into } => (
            value,
            allocatable(Spot::Machine(into)),
            Some(value).filter(|value| constant_of(replay.graph, *value) == Some(word)),
        ),
        Move::StoreConstant { value, word, .. } => (
            value,
            true,
            Some(value).filter(|value| constant_of(replay.graph, *value) == Some(word)),
        ),
        Move::StoreRaw { value, from, .. } => (value, true, replay.floats.get(&from).copied()),
        Move::LoadRaw { value, slot, into } => {
            (value, holds_double(into), replay.raw.get(&slot).copied())
        }
        Move::CopyRaw { value, from, .. } => {
            let held = match from {
                SlotSpot::Slot(slot) => replay.raw.get(&slot).copied(),
                SlotSpot::Scratch => replay.saved,
            };
            (value, true, held)
        }
        Move::TransferFloat { value, from, into } => {
            (value, holds_double(into), replay.floats.get(&from).copied())
        }
    };
    if !registers_allocatable {
        return Err(VerifyError::NotAllocatable { position });
    }
    if held != Some(value) {
        return Err(VerifyError::Misplaced { value, position });
    }
    // What keeps its place in the frame is no value's.
    let given = |slot: FrameSlot| {
        u32::from(slot.0) >= allocation.area && !replay.graph.fixed.contains(slot.0)
    };
    match each {
        Move::Transfer { into, .. } => {
            replay.machine.insert(into, value);
        }
        Move::LoadWord { into, .. } | Move::LoadConstant { into, .. } => {
            replay.place(value, Location::Register(into));
        }
        Move::StoreWord { slot, .. }
        | Move::StoreConstant { slot, .. }
        | Move::CopyWord {
            into: SlotSpot::Slot(slot),
            ..
        } => {
            if !given(slot) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.place(value, Location::Slot(slot));
        }
        Move::CopyWord {
            into: SlotSpot::Scratch,
            ..
        }
        | Move::CopyRaw {
            into: SlotSpot::Scratch,
            ..
        } => replay.saved = Some(value),
        Move::StoreRaw { slot, .. }
        | Move::CopyRaw {
            into: SlotSpot::Slot(slot),
            ..
        } => replay.place(value, Location::RawSlot(slot)),
        Move::LoadRaw { into, .. } | Move::TransferFloat { into, .. } => {
            replay.place(value, Location::FloatRegister(into));
        }
    }
    Ok(())
}

/// Checks the frame at an interrupt point: the metadata `described` names the
/// point's chain of scopes, innermost first, each delivering at the send its
/// inner scope is inlined at, and among each scope's locations every register
/// of its own the point names (`liveness::unnamed_there`) and no other, each
/// where the interpreter's value of it is.
fn interrupt(
    stopped: &Replay<'_>,
    point: &PointPlaces,
    described: &InterruptPoint,
) -> Result<(), VerifyError> {
    let graph = stopped.graph;
    if graph.scopes.is_empty() {
        return Ok(());
    }
    let (stopped_at, mut resumes) = stopped_at(graph, point.block, point.kind)?;
    let (scope, program_counter, _) = stopped_at;
    let disagrees = VerifyError::MetadataDisagrees { program_counter };
    let place = described.stands_at;
    if (place.scope(), place.program_counter(), place.way()) != stopped_at {
        return Err(disagrees);
    }
    let frame = graph.frame_at(place, standing_of(resumes));
    let mut end = graph.scope(scope).top();
    let unnamed = point.unnamed.on_every_way();
    if frame.outward().count() != described.scopes.len() {
        return Err(disagrees);
    }
    for (scope, there) in described.scopes.iter().zip(frame.outward()) {
        let owner = there.owner;
        if scope.scope != there.scope
            || scope.code_id != owner.code_id
            || scope.program_counter != there.program_counter
            || scope.resumes != resumes
            || scope.offset != owner.offset
        {
            return Err(disagrees);
        }
        let named = unnamed.outside(owner.offset..end);
        if !(scope.locations.iter())
            .map(|(own, _)| owner.offset + own)
            .eq(named)
        {
            return Err(disagrees);
        }
        for (own, location) in &scope.locations {
            let register = owner.offset + own;
            let held = there.block_in(*own);
            let found = match location {
                // Every register an eliminated block is bound to holds its
                // `nil`, which the exit writes over with the block it makes.
                Location::EliminatedBlock(block) => held == Some(*block),
                location => held.is_none() && stopped.holds_register(*location, register),
            };
            if !found {
                return Err(VerifyError::Unplaced {
                    register,
                    program_counter,
                });
            }
        }
        end = owner.offset;
        resumes = Resumes::Deliver;
    }
    Ok(())
}

/// The scopes whose retention word the code has written: cleared at the
/// scope's entry (`Node::NoteRetained`), since no push wrote an inlined
/// scope's.
type NotedScopes = std::collections::BTreeSet<ScopeId>;

fn note(noted: &mut NotedScopes, node: &Node) {
    if let Node::NoteRetained {
        scope,
        retained: false,
    } = node
    {
        noted.insert(*scope);
    }
}

/// For each block of the graph, the scopes among those it stands in whose
/// retention word every way into it has written. The body's own is written
/// from the entry on: by the entry's code, or by the frame the code was
/// entered with.
fn noted_at_tops(graph: &Graph, order: &[BlockId]) -> Vec<NotedScopes> {
    let mut tops: Vec<Option<NotedScopes>> = vec![None; graph.blocks.len()];
    tops[0] = Some(NotedScopes::from([ScopeId::ROOT]));
    let mut changed = true;
    while changed {
        changed = false;
        for block in order {
            let Some(mut noted) = tops[block.index()].clone() else {
                continue;
            };
            let laid_out = graph.block(*block);
            let mut successors = laid_out.end.successors();
            for node in &laid_out.nodes {
                note(&mut noted, node);
                successors.extend(node.fallback());
            }
            for successor in successors {
                // A scope left and entered again writes its word again: what
                // lay over it meanwhile may have written it too. At its entry
                // it does not stand yet.
                let mut standing = NotedScopes::new();
                let mut next = Some(graph.block(successor).stands_at.scope());
                while let Some(scope) = next.filter(|_| !graph.scopes.is_empty()) {
                    if noted.contains(&scope) {
                        standing.insert(scope);
                    }
                    next = graph.scope(scope).parent.map(|(sender, _)| sender);
                }
                let top = &mut tops[successor.index()];
                let met = match &*top {
                    Some(known) => known.intersection(&standing).copied().collect(),
                    None => standing,
                };
                if top.as_ref() != Some(&met) {
                    *top = Some(met);
                    changed = true;
                }
            }
        }
    }
    tops.into_iter().map(Option::unwrap_or_default).collect()
}

/// What a frame stopped at a point needs of its registers, found from what
/// each body's own code says of its frames (`BodyEvidence`) and the blocks
/// the frame holds, for one answer to which of its scopes made a block
/// naming its registers by reference: `retaining`, by its depth in the
/// chain, or none, beside those of which the point's way says it.
struct Needs<'point> {
    graph: &'point Graph,
    described: &'point InterruptPoint,
    evidence: &'point [&'point BodyEvidence],
    in_send: bool,
    retaining: Option<usize>,
    /// The eliminated blocks the frame needs, whose homes keep what they
    /// copied.
    live: Vec<EliminatedId>,
}

impl<'point> Needs<'point> {
    fn of_point(
        graph: &'point Graph,
        described: &'point InterruptPoint,
        evidence: &'point [&'point BodyEvidence],
        in_send: bool,
        retaining: Option<usize>,
    ) -> Needs<'point> {
        let mut needs = Needs {
            graph,
            described,
            evidence,
            in_send,
            retaining,
            live: described
                .scopes
                .iter()
                .filter_map(|here| graph.scope(here.scope).block)
                .collect(),
        };
        // A block may be kept only by what another copied.
        loop {
            let found: Vec<EliminatedId> = described
                .scopes
                .iter()
                .enumerate()
                .flat_map(|(depth, here)| {
                    here.locations
                        .iter()
                        .map(move |(register, _)| (depth, here, *register))
                })
                .filter(|(depth, _, register)| needs.keeps(*depth, *register))
                .filter_map(|(_, here, register)| eliminated_in(here, register))
                .filter(|block| !needs.live.contains(block))
                .collect();
            if found.is_empty() {
                return needs;
            }
            needs.live.extend(found);
        }
    }

    /// Whether the scope at `depth`, or one it is inlined into whose slot
    /// it is, needs its `register`.
    fn keeps(&self, depth: usize, register: u16) -> bool {
        let here = &self.described.scopes[depth];
        let owner = self.graph.scope(here.scope);
        let copied = owner
            .makes
            .iter()
            .any(|made| self.live.contains(&made.block) && made.copied.contains(&register));
        copied
            || self.evidence[depth].keeps(
                here.program_counter,
                depth > 0 || self.in_send,
                self.retaining == Some(depth)
                    || matches!(
                        self.graph.retention(self.described.stands_at, here.scope),
                        Retention::Made(_)
                    ),
                register,
            )
            || (register < owner.argument_count
                && self.described.scopes.get(depth + 1).is_some_and(|sender| {
                    self.keeps(depth + 1, owner.offset + register - sender.offset)
                }))
    }

    /// The registers from `scope`'s first to before `end`, physical, that
    /// it keeps, without its header's.
    fn kept(&self, depth: usize, end: u16) -> Vec<u16> {
        let owner = self.graph.scope(self.described.scopes[depth].scope);
        let header = owner.argument_count..owner.argument_count + HEADER_REGISTERS;
        (0..end - owner.offset)
            .filter(|register| !header.contains(register) && self.keeps(depth, *register))
            .collect()
    }
}

/// Checks the description `number` of `descriptions` against the frame at
/// the interrupt point `described`, read back as an
/// exit and the collector will read it, by what the bodies' own code says
/// (`BodyEvidence`) and by nothing the description was written from: for
/// each `Way` the point has, the chain of scopes; every register the frame
/// needs that way whichever blocks it made and no other, each in a place
/// that holds the interpreter's value; apart from them those a scope needs
/// only where it made a block naming its registers by reference, with the
/// word that says so, which every way there must have written (`noted`);
/// each block's closure; the blocks the compile eliminated, each over
/// places that hold what it copied; and the maps, the tagged words among
/// all of them, those of the body's own header and the cached words'. A graph made by hand,
/// whose scopes come of no body, has nothing to be held to.
fn description(
    stopped: &Replay<'_>,
    described: &InterruptPoint,
    result: Option<ResultKind>,
    (descriptions, number): (&PointDescriptions, usize),
    (noted, words): (&NotedScopes, &[FrameSlot]),
) -> Result<(), VerifyError> {
    let graph = stopped.graph;
    let innermost = &described.scopes[0];
    let program_counter = innermost.program_counter;
    let disagrees = Err(VerifyError::DescriptionDisagrees { program_counter });
    let evidence: Option<Vec<&BodyEvidence>> = described
        .scopes
        .iter()
        .map(|here| graph.scope(here.scope).evidence.as_deref())
        .collect();
    let Some(evidence) = evidence else {
        return Ok(());
    };
    let entered_or_none = if stopped.at_entry {
        ResultKind::Entered
    } else {
        ResultKind::None
    };
    // At the entry an exit fills the registers past the header.
    let is_named = |register: &u16| {
        !stopped.at_entry
            || *register < graph.scope(ScopeId::ROOT).argument_count + HEADER_REGISTERS
    };
    // Which instructions call is `SnapshotInstruction::callee`'s to say,
    // held to the calls the code makes (`Descriptions::of_code`).
    let result = result.map(|_| evidence[0].written(program_counter).map(ResultKind::Tagged));
    for (way, result) in [
        (Way::Again, Some(Some(entered_or_none))),
        (Way::Delivered, result),
    ] {
        let point = descriptions.point(number, way);
        let (Some(point), Some(Some(result))) = (&point, result) else {
            if point.is_none() && result.is_none() {
                continue;
            }
            return disagrees;
        };
        if point.result != result || point.scopes.len() != described.scopes.len() {
            return disagrees;
        }
        let in_send = way == Way::Delivered;
        let needs = |retaining| Needs::of_point(graph, described, &evidence, in_send, retaining);
        let base = needs(None);
        let mut always: Vec<DescribedPlace> = evidence[evidence.len() - 1]
            .header_words(graph.own_class == OwnClass::Held, graph.reifying)
            .into_iter()
            .map(|register| DescribedPlace::Tagged(FrameSlot(register)))
            .collect();
        always.extend(words.iter().map(|slot| DescribedPlace::Tagged(*slot)));
        let mut only_retained = Vec::new();
        let mut end = graph.scope(innermost.scope).top();
        let mut end_with_arguments = end;
        for (depth, (scope, here)) in point.scopes.iter().zip(&described.scopes).enumerate() {
            let owner = graph.scope(here.scope);
            let mut kept = base.kept(depth, end);
            kept.retain(is_named);
            let words = graph.words_of(here.scope);
            let guard = words.own_slots.map(|(guard, _)| guard);
            let resumes = if depth > 0 || in_send {
                Resumes::Deliver
            } else {
                Resumes::Reexecute
            };
            if u32::from(scope.scope) != here.scope.0
                || scope.program_counter != here.program_counter
                || scope.resumes != resumes
                || scope.guard.map(|slot| slot.0) != guard
                || !scope.protected.is_empty()
                || !runs_its_block(graph, point, scope.runs, (here, evidence[depth]))
                || !lists(&scope.registers, &kept)
            {
                return disagrees;
            }
            let receiver = (
                Heap::receiver_register(owner.argument_count),
                scope.receiver,
            );
            for (register, place) in scope.registers.iter().copied().chain([receiver]) {
                let block = eliminated_in(here, register);
                let physical = owner.offset + register;
                if !holds(stopped, point, (place, way), (physical, block)) {
                    return disagrees;
                }
                always.push(place);
            }
            always.extend(scope.runs);
            let made_as_written = owner
                .makes
                .iter()
                .all(|made| evidence[depth].makes(&made.copied, made.retains));
            let retention = graph.retention(described.stands_at, here.scope);
            let run_decides = retention == Retention::ByRun;
            let makes_own = graph.retaining && here.scope == ScopeId::ROOT;
            // A block made outside the code may name its registers too: one of
            // an evaluation, whose frame arrives at a loop.
            let arrives =
                (owner.arrivals.iter()).any(|arrivals| arrivals.sharing != SharingState::Free);
            if makes_own && !arrives && !evidence[depth].makes_retaining_block() {
                return disagrees;
            }
            if !made_as_written
                || scope.retained.is_some() != run_decides
                || scope.retains != matches!(retention, Retention::Made(_))
            {
                return disagrees;
            }
            if let Some(retained) = &scope.retained {
                let divorce = Heap::machine_divorce(owner.argument_count);
                let kept: Vec<u16> = needs(Some(depth))
                    .kept(depth, end_with_arguments)
                    .into_iter()
                    .filter(is_named)
                    .filter(|register| {
                        let callee = depth
                            .checked_sub(1)
                            .filter(|_| owner.offset + register >= end);
                        !callee.map_or_else(
                            || base.keeps(depth, *register),
                            |callee| base.keeps(callee, owner.offset + register - end),
                        )
                    })
                    .collect();
                if !noted.contains(&here.scope)
                    || Some(retained.noted.slot.0) != words.flags
                    || 1 << retained.noted.bit != divorce.retains_registers_bit
                    || !lists(&retained.registers, &kept)
                {
                    return disagrees;
                }
                let mut places = Vec::new();
                for (register, place) in &retained.registers {
                    let physical = owner.offset + register;
                    let holder =
                        &described.scopes[depth - usize::from(physical >= end && depth > 0)];
                    let block = eliminated_in(holder, physical - holder.offset);
                    if !holds(stopped, point, (*place, way), (physical, block)) {
                        return disagrees;
                    }
                    places.push(*place);
                }
                only_retained.push((retained.noted, places));
            }
            end = owner.offset;
            end_with_arguments = owner.offset + owner.argument_count;
        }
        for object in &point.objects {
            if !describes_its_block(stopped, (point, way), object, described) {
                return disagrees;
            }
        }
        let always = tagged_reached(point, &always);
        let only_retained: Vec<(NotedWord, Vec<FrameSlot>)> = only_retained
            .into_iter()
            .map(|(noted, places)| {
                let mut words = tagged_reached(point, &places);
                words.retain(|slot| !always.contains(slot));
                (noted, words)
            })
            .filter(|(_, words)| !words.is_empty())
            .collect();
        let Some(maps) = descriptions.tagged_slots(number, way) else {
            return disagrees;
        };
        let written: Vec<(NotedWord, Vec<FrameSlot>)> = maps
            .retained()
            .map(|(noted, words)| (noted, words.slots().collect()))
            .collect();
        if !maps.always.slots().eq(always) || written != only_retained {
            return disagrees;
        }
    }
    Ok(())
}

/// Whether `registers` are those of `kept`, in order.
fn lists(registers: &[(u16, DescribedPlace)], kept: &[u16]) -> bool {
    registers
        .iter()
        .map(|(register, _)| *register)
        .eq(kept.iter().copied())
}

/// The tagged words `places` name, ascending, with those of every block
/// they reach among `point`'s objects.
fn tagged_reached(point: &Point, places: &[DescribedPlace]) -> Vec<FrameSlot> {
    let mut reached = places.to_vec();
    let mut next = 0;
    while let Some(place) = reached.get(next).copied() {
        next += 1;
        if let DescribedPlace::Virtual(number) = place {
            let VirtualObject::Block { copied, .. } = &point.objects[usize::from(number)];
            for (_, place) in copied {
                if !reached.contains(place) {
                    reached.push(*place);
                }
            }
        }
    }
    let mut slots: Vec<FrameSlot> = reached.into_iter().filter_map(tagged_word).collect();
    slots.sort_unstable();
    slots.dedup();
    slots
}

/// Whether `object` is a block a scope of the point `described` makes,
/// over places that hold what it copied.
fn describes_its_block(
    stopped: &Replay<'_>,
    (point, way): (&Point, Way),
    object: &VirtualObject,
    described: &InterruptPoint,
) -> bool {
    let graph = stopped.graph;
    let VirtualObject::Block { home, copied, .. } = object;
    let found = described
        .scopes
        .iter()
        .filter(|here| here.scope.0 == u32::from(*home))
        .find_map(|here| {
            let makes = &graph.scope(here.scope).makes;
            let made = makes
                .iter()
                .find(|made| is_block(graph, object, made.block))?;
            Some((here, made))
        });
    found.is_some_and(|(here, made)| {
        copied.len() == made.copied.len()
            && made
                .copied
                .iter()
                .zip(copied)
                .all(|(register, (named, place))| {
                    let block = eliminated_in(here, *register);
                    let physical = here.offset + register;
                    named == register && holds(stopped, point, (*place, way), (physical, block))
                })
    })
}

/// Whether `runs` is the closure of the scope `here`, whose body says
/// `evidence`: the block the compile eliminated that it runs, among the
/// point's objects, or for another block's the word its call wrote it
/// into, which nothing writes while the frame lives; nothing for a body that
/// is no block.
fn runs_its_block(
    graph: &Graph,
    point: &Point,
    runs: Option<DescribedPlace>,
    (here, evidence): (&ScopeAtPoint, &BodyEvidence),
) -> bool {
    let owner = graph.scope(here.scope);
    match (runs, owner.block) {
        (Some(DescribedPlace::Virtual(number)), Some(block)) => {
            evidence.runs_a_block()
                && point
                    .objects
                    .get(usize::from(number))
                    .is_some_and(|object| is_block(graph, object, block))
        }
        (Some(DescribedPlace::Tagged(slot)), None) => {
            evidence.runs_a_block()
                && slot.0 == here.offset + Heap::operand_register(owner.argument_count)
        }
        (None, None) => !evidence.runs_a_block(),
        _ => false,
    }
}

/// The block the compile eliminated that `register` of the scope `here`
/// holds there, as the point's own chain names it.
fn eliminated_in(here: &ScopeAtPoint, register: u16) -> Option<EliminatedId> {
    here.locations
        .iter()
        .find(|(listed, _)| *listed == register)
        .and_then(|(_, location)| match location {
            Location::EliminatedBlock(block) => Some(*block),
            _ => None,
        })
}

/// Whether `object` is the block `block` of the compile's.
fn is_block(graph: &Graph, object: &VirtualObject, block: EliminatedId) -> bool {
    let VirtualObject::Block { code_id, home, .. } = object;
    graph
        .scope(ScopeId(u32::from(*home)))
        .makes
        .iter()
        .any(|made| made.block == block && made.code_id == *code_id)
}

/// The frame word a place reads as a tagged one.
fn tagged_word(place: DescribedPlace) -> Option<FrameSlot> {
    match place {
        DescribedPlace::Tagged(slot) => Some(slot),
        _ => None,
    }
}

/// Whether `place` holds what the interpreter's frame would in the
/// physical register `register`, which holds the block `block` where the
/// compile eliminated one there. A callee keeps no machine register, so that
/// none is a place where its value is delivered.
fn holds(
    stopped: &Replay<'_>,
    point: &Point,
    (place, way): (DescribedPlace, Way),
    (register, block): (u16, Option<EliminatedId>),
) -> bool {
    let graph = stopped.graph;
    // Where the replay knows the value the register is bound to, it says
    // itself whether that is a block no code makes, and which. It knows
    // neither a phi's, which may be any of its inputs, nor one read from
    // the frame, whose word is `nil` where such a block lies.
    let known = (stopped.interpreter.get(usize::from(register)).copied())
        .flatten()
        .and_then(|value| graph.defining_node(value))
        .filter(|node| !matches!(node, Node::FrameRead { .. }));
    if let Some(node) = known {
        let bound = match node {
            Node::EliminatedBlock { block, .. } => Some(*block),
            _ => None,
        };
        if bound != block {
            return false;
        }
    }
    let location = match (place, block) {
        (DescribedPlace::Virtual(number), Some(block)) => {
            return point
                .objects
                .get(usize::from(number))
                .is_some_and(|object| is_block(graph, object, block));
        }
        (_, Some(_)) | (DescribedPlace::Virtual(_), None) => return false,
        (DescribedPlace::Tagged(slot), None) => Location::Slot(slot),
        (DescribedPlace::Raw(raw), None) => Location::RawSlot(raw.0),
        (DescribedPlace::Constant(word), None) => Location::Constant(word),
        (DescribedPlace::FloatRegister(held), None) => Location::FloatRegister(FloatRegister(held)),
        (DescribedPlace::Register(held), None) => Location::Register(Register(held)),
    };
    let in_a_register = matches!(location, Location::Register(_) | Location::FloatRegister(_));
    !(in_a_register && way == Way::Delivered) && stopped.holds_register(location, register)
}

/// Where a frame stopped at an interrupt point stands -- its scope, the program
/// counter there and the way --, found from the graph's blocks and nodes alone,
/// apart from the metadata's own reading (`point_of`): the scope and the way of
/// the point's block -- the frame laid there -- at the frame node's or the trap's
/// instruction, or, for a poll, at the loop head's, on the head's way, which is
/// the send its scope is inlined at in that block's scope where the head begins
/// an inlined scope. A conversion before the first step of a block that begins
/// one stands at that send too.
fn stopped_at(
    graph: &Graph,
    block: BlockId,
    kind: PointKind,
) -> Result<((ScopeId, u32, WayId), Resumes), VerifyError> {
    let here = graph.block(block);
    let way = here.stands_at.way();
    match kind {
        PointKind::Frame { node } => match &here.nodes[node] {
            Node::Frame {
                program_counter,
                instruction,
                ..
            } => Ok((
                (here.scope, *program_counter, way),
                if instruction.argument_slots().is_some() {
                    Resumes::Deliver
                } else {
                    Resumes::Reexecute
                },
            )),
            _ => Err(VerifyError::Unaligned),
        },
        PointKind::Poll => {
            let head = graph.block(poll_target(graph, block).ok_or(VerifyError::Unaligned)?);
            let mut scope = head.stands_at.scope();
            let mut program_counter = head.stands_at.program_counter();
            while scope != here.scope {
                let (sender, call) = graph.scope(scope).parent.ok_or(VerifyError::Unaligned)?;
                scope = sender;
                program_counter = call;
            }
            let stands = (scope, program_counter, head.stands_at.way());
            Ok((stands, Resumes::Reexecute))
        }
        PointKind::Trap { node: Some(node) } => {
            let node = &here.nodes[node];
            let program_counter = node.trap().ok_or(VerifyError::Unaligned)?;
            let scope = match node {
                Node::FloatToTagged { stands_at, .. } | Node::TaggedToFloat { stands_at, .. }
                    if *stands_at == here.stands_at =>
                {
                    here.stands_at.scope()
                }
                _ => here.scope,
            };
            Ok(((scope, program_counter, way), Resumes::Reexecute))
        }
        PointKind::Trap { node: None } => graph
            .end_trap(block)
            .map(|place| {
                let stands = (here.scope, place.program_counter(), way);
                (stands, Resumes::Reexecute)
            })
            .ok_or(VerifyError::Unaligned),
    }
}

/// Checks that control leaving `predecessor` in `replay`'s state brings
/// what `successor`'s entry assumes: each value -- a phi's input for the phi
/// -- where the entry has it, each register's binding, and every register
/// blocks share in its own frame word.
fn enters(
    replay: &Replay<'_>,
    allocation: &Allocation,
    lives: &Intervals,
    (predecessor, successor): (BlockId, BlockId),
) -> Result<(), VerifyError> {
    let disagrees = VerifyError::EdgeDisagrees {
        predecessor,
        successor,
    };
    let (Some(entry), Some(bindings)) = (
        &allocation.entries[successor.index()],
        lives.entry_bindings.all_at(successor),
    ) else {
        return Err(disagrees);
    };
    let block = replay.graph.block(successor);
    let Some(way) = block
        .predecessors
        .iter()
        .position(|each| *each == predecessor)
    else {
        return Err(disagrees);
    };
    let inputs: HashMap<ValueId, ValueId> = (block.phis.iter())
        .map(|phi| (phi.value, phi.inputs[way]))
        .collect();
    let brought = |value: ValueId| inputs.get(&value).copied().unwrap_or(value);
    let machine = (entry.machine.iter()).map(|(held, value)| (*value, Location::Register(*held)));
    let floats =
        (entry.floats.iter()).map(|(held, value)| (*value, Location::FloatRegister(*held)));
    let all_there = machine
        .chain(floats)
        .chain(allocation.stored_at(entry))
        .all(|(value, location)| replay.holds(location, brought(value)));
    let all_bound = (bindings.iter().zip(&replay.interpreter)).all(|(assumed, bound)| {
        assumed
            .is_none_or(|value| bound.is_some_and(|bound| replay.is_read_as(bound, brought(value))))
    });
    if all_there && all_bound && replay.unstored.is_empty() {
        Ok(())
    } else {
        Err(disagrees)
    }
}

/// Checks the entry of the one loop's head of `graph` as `change` leaves what
/// it brings.
#[cfg(test)]
pub(crate) fn verify_head_entry_with(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    change: impl FnOnce(&mut Vec<HeadRestore>),
) -> Result<(), VerifyError> {
    let (point, places) = metadata
        .points
        .iter()
        .zip(&allocation.points)
        .find(|(_, places)| places.kind == PointKind::Poll)
        .expect("the body loops");
    let head = poll_target(graph, places.block).expect("a poll's block jumps to a head");
    let mut restores = head_restores(graph, allocation, point, head).expect("a frame enters");
    change(&mut restores);
    replay_head_entry(graph, allocation, point, &restores, head)
}

#[cfg(test)]
pub(crate) fn replay_with_leaf_calls(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    leaf_calls: &[u32],
) -> Result<(), VerifyError> {
    let lives = intervals(graph, &allocation.positions.order);
    replay(graph, allocation, metadata, &lives, leaf_calls)
}

/// For each loop's head of `metadata`'s polls where a frame keeps two registers
/// or more for blocks alone, whether a frame may enter there.
#[cfg(test)]
pub(crate) fn entries_where_two_registers_are_kept_for_blocks(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
) -> Vec<bool> {
    let mut entries = Vec::new();
    for (point, places) in metadata.points.iter().zip(&allocation.points) {
        if places.kind != PointKind::Poll {
            continue;
        }
        let head = poll_target(graph, places.block).expect("a poll's block jumps to a head");
        let retained = retained_at(graph, point);
        if retained.len() > 1 {
            entries.push(head_restores(graph, allocation, point, head).is_some());
        }
    }
    entries
}
