//! The interrupt points' metadata (`docs/design/execution.md`, "The
//! deoptimization contract", "Optimized frames"): for every point at
//! which an observer may read optimized code's frame -- every frame node,
//! every back edge's poll, every trap -- the chain of scopes it stops
//! in, innermost first, and for each its program counter, which of the
//! two ways it resumes there, and where the value of each of its
//! registers the frame still needs is. That is its frame
//! word: the point's write-back (`allocate::DirtyPoint`) stores every
//! binding that is not there yet -- but at a trap, which stores nothing
//! and leaves such a value in its machine register, where the exit reads
//! it --, and `verify_allocation` holds the
//! allocation to it by replaying every move -- and but for a register that
//! holds a block the compile eliminated on every way there
//! (`plan::ScopePlan::eliminated_before`), whose word holds `nil` for it:
//! there it is that block, which the exit makes (`jit::materialize`). Each
//! point is also written as a description (`description`), the compact form
//! every copy keeps, which the replay reads back and holds to the same frame.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::allocate::{
    Allocation, DirtyPoint, DoubleAt, Location, Move, PointKind, RawSpot, Spot, allocate,
};
use ns_assembler::{FloatRegister, Register};

use super::description::{
    DescribedPlace, DescriptionWriter, FrameSlot, NotedWord, Point, PointDescriptions, RawSlot,
    ResultKind, RetainedRegisters, ScopeDescription, VirtualObject, Way,
};
use super::evidence::BodyEvidence;
use super::graph::{
    BlockId, Graph, GraphScope, HeaderBinding, Node, ScopeId, Standing, ValueId, ValueKind,
};
use super::liveness::{
    Binding, Intervals, Positions, block_order, intervals_knowing, poll_target,
    unshadowed_past_frame, word_of,
};
use super::plan::EliminatedId;
use super::verify::VerifyError;
use crate::bytecode::leftovers::SortedRanges;
use crate::bytecode::{CodeKind, HEADER_REGISTERS};
use crate::heap::{ApplicationIndex, CodeId, Heap};
use crate::jit::macro_assembler::Roles;

/// How a frame stopped at an interrupt point goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resumes {
    /// The value of the send at the point is delivered to its
    /// destination: the resumption of a frame below its callee. It is not
    /// the only one at a send: a template that exits before its call --
    /// a call refused, a stub that hands the send to the interpreter --
    /// leaves the frame to re-execute the instruction at the same program
    /// counter, with the same frame words, so the point's locations hold
    /// for either way. Every scope an interrupt point's scope is inlined
    /// into resumes so, at the send it is inlined at.
    Deliver,
    /// The instruction at the point runs again: a poll's loop head, a
    /// trap's instruction, and every other frame node, whose template
    /// hands its instruction to the interpreter when it exits.
    Reexecute,
}

/// One scope an interrupt point stops in: the activation the exit leaves
/// of it, lying at `offset` in the physical frame -- its body, the
/// instruction it stopped at and how it goes on there, and where each of
/// its registers the frame still needs is, numbered from
/// its register 0. An inlined scope's registers end where the scope
/// inlined into it begins, the slots of the send it is inlined at, and
/// the header words the exit writes are not among them. A block scope's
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
    pub(crate) scopes: Vec<ScopeAtPoint>,
}

impl InterruptPoint {
    /// Whether the exit there does more than leave the body's own frame:
    /// it lies in an inlined scope, a block the compile eliminated is
    /// live, or a raw slot holds a register's `Float64`.
    pub(crate) fn needs_a_walk(&self) -> bool {
        self.scopes.len() > 1 || self.holds_eliminated_blocks() || self.holds_raw_slots()
    }

    /// Whether a register of a scope the point stops in is a `Float64` in
    /// its raw slot, which an exit there boxes into its frame word.
    pub(crate) fn holds_raw_slots(&self) -> bool {
        self.scopes.iter().any(|scope| {
            scope.locations.iter().any(|(_, location)| {
                matches!(
                    location,
                    Location::RawSlot(_) | Location::ShadowOrRawSlot(_)
                )
            })
        })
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
/// allocation's `dirty_at`.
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
pub(crate) fn allocate_and_describe(graph: &Graph, roles: &Roles) -> (Allocation, Metadata) {
    let order = block_order(graph);
    let intervals = intervals_knowing(graph, &order);
    let allocation = allocate(graph, &intervals, roles);
    let metadata = metadata(graph, &allocation);
    replayed(
        graph,
        (&allocation, &metadata),
        &intervals,
        super::internal_failures::replays_allocation(),
    );
    (allocation, metadata)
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

/// The scope an interrupt point stops in, the program counter it stores
/// and how it resumes.
fn point_of(graph: &Graph, block: BlockId, kind: PointKind) -> (ScopeId, u32, Resumes) {
    let scope = graph.block(block).scope;
    match kind {
        PointKind::Frame { node } => {
            let Node::Frame {
                scope,
                program_counter,
                instruction,
                ..
            } = &graph.block(block).nodes[node]
            else {
                panic!("internal: a frame point is a frame node");
            };
            let resumes = if instruction.argument_slots().is_some() {
                Resumes::Deliver
            } else {
                Resumes::Reexecute
            };
            (*scope, *program_counter, resumes)
        }
        // The loop's head runs again: where its block begins an inlined
        // scope's entry, the send that scope is inlined at, whose frame
        // the poll's exit leaves before the callee's is laid.
        PointKind::Poll => {
            let head = graph
                .block(poll_target(graph, block).expect("internal: a poll's block jumps back"));
            let (scope, program_counter) = head.stands_at;
            (scope, program_counter, Resumes::Reexecute)
        }
        // A trap runs its instruction again in the interpreter.
        PointKind::Trap { node: Some(node) } => {
            let program_counter = graph.block(block).nodes[node]
                .trap()
                .expect("internal: a trap point's node traps");
            (scope, program_counter, Resumes::Reexecute)
        }
        PointKind::Trap { node: None } => {
            let program_counter = graph
                .end_trap(block)
                .expect("internal: a trap point's end traps");
            (scope, program_counter, Resumes::Reexecute)
        }
    }
}

/// Where the value of `register` of `scope`, stopped before its
/// instruction at `program_counter`, is: the block the compile eliminated
/// that it holds on every way there, which its frame word holds `nil` for
/// until the exit makes it, or else its frame word -- always for one at or
/// past `callee_from`, where the callee of the send the frame stopped at
/// lies from the call on, its arguments copied in.
fn location_of(
    scope: &GraphScope,
    program_counter: u32,
    register: u16,
    callee_from: Option<u16>,
) -> Location {
    if callee_from.is_some_and(|start| register >= start) {
        return Location::FrameWord;
    }
    scope
        .eliminated_before
        .get(program_counter as usize)
        .and_then(|held| held.iter().find(|(holder, _)| *holder == register))
        .map_or(Location::FrameWord, |(_, block)| {
            Location::EliminatedBlock(*block)
        })
}

/// Where the callee of the send a frame node of `graph` stops at lies, in
/// its scope's numbering, for the interrupt point `kind` of `block`: from
/// the send's argument base up, the callee's frame, which a frame below
/// it reads none of its own blocks in; `None` for any other point -- a
/// trap or a type-case's, whose frame runs the send again, the arguments
/// it copies from those registers among what it reads.
fn callee_from(graph: &Graph, block: BlockId, kind: PointKind) -> Option<u16> {
    match kind {
        PointKind::Frame { node } => match &graph.block(block).nodes[node] {
            Node::Frame { instruction, .. } => instruction.argument_slots().map(|(base, _)| base),
            _ => None,
        },
        PointKind::Poll | PointKind::Trap { .. } => None,
    }
}

/// The chain of scopes a point that stops in `scope` at `program_counter`
/// and resumes as `resumes` describes (`ScopeAtPoint`): each register of
/// each scope the leftover analysis leaves to the frame there is in its
/// frame word, the point's write-back having stored every one that was
/// not, or the block the compile eliminated that it holds
/// (`location_of`), the innermost's past `callee_from` its callee's; or,
/// as `elsewhere` says for the point, in a machine register it was left in
/// or in its double's place.
fn chain_at(
    graph: &Graph,
    (scope, program_counter, resumes): (ScopeId, u32, Resumes),
    callee_from: Option<u16>,
    elsewhere: &[(u16, Location)],
) -> Vec<ScopeAtPoint> {
    let dead_here = graph.dead_at(scope, program_counter);
    let mut chain = Vec::new();
    let mut stopped = (scope, program_counter, resumes);
    let mut end = graph.scope(scope).top();
    // Only the innermost scope's frame reaches past a send it stopped
    // at: every other ends where the one inlined into it begins.
    let mut callee_from = callee_from;
    loop {
        let (id, program_counter, resumes) = stopped;
        let owner = graph.scope(id);
        // Sized for all of them, which no size hint of the registers left
        // says: grown, a point's were half the time it took.
        let mut locations = Vec::with_capacity(usize::from(end.saturating_sub(owner.offset)));
        locations.extend(dead_here.outside(owner.offset..end).map(|register| {
            let own = register - owner.offset;
            // A block the exit makes is that whatever holds its
            // `nil`.
            let location = match location_of(owner, program_counter, own, callee_from) {
                Location::FrameWord => {
                    let other = elsewhere
                        .binary_search_by_key(&register, |(other, _)| *other)
                        .ok();
                    other.map_or(Location::FrameWord, |index| elsewhere[index].1)
                }
                block => block,
            };
            (own, location)
        }));
        chain.push(ScopeAtPoint {
            scope: id,
            code_id: owner.code_id,
            program_counter,
            resumes,
            offset: owner.offset,
            locations,
        });
        callee_from = None;
        let Some((sender, call)) = owner.parent else {
            return chain;
        };
        end = owner.offset;
        stopped = (sender, call, Resumes::Deliver);
    }
}

/// Each physical register whose value `point` finds in another place than
/// its frame word, ascending, and the place: the machine register a trap leaves it in
/// (`DirtyPoint::left_in_registers`), or the place of its double
/// (`DirtyPoint::raw_registers`).
fn elsewhere(point: &DirtyPoint) -> Vec<(u16, Location)> {
    let left = point.left_in_registers().iter();
    let doubles = point.raw_registers.iter();
    let places = left
        .map(|(register, _, location)| (*register, *location))
        .chain(doubles.map(|(register, _, double, shadow_or_mark)| {
            let location = match (*double, *shadow_or_mark) {
                (DoubleAt::Slot(slot), false) => Location::RawSlot(slot),
                (DoubleAt::Slot(slot), true) => Location::ShadowOrRawSlot(slot),
                (DoubleAt::Register(held), false) => Location::FloatRegister(held),
                (DoubleAt::Register(held), true) => Location::ShadowOrFloatRegister(held),
            };
            (*register, location)
        }));
    let mut places: Vec<(u16, Location)> = places.collect();
    places.sort_unstable_by_key(|(register, _)| *register);
    debug_assert!(
        places.is_sorted_by(|(last, _), (next, _)| last < next),
        "internal: a point names one place a register"
    );
    places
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

/// The place of a register the metadata finds at `location`, its frame
/// word the physical register `register`; `number_of` numbers an
/// eliminated block among the point's objects.
fn place_of(
    location: Location,
    register: u16,
    number_of: &mut impl FnMut(EliminatedId) -> u16,
) -> DescribedPlace {
    match location {
        Location::FrameWord => DescribedPlace::Tagged(FrameSlot(register)),
        Location::RawSlot(slot) => DescribedPlace::Raw(RawSlot(slot)),
        Location::ShadowOrRawSlot(slot) => DescribedPlace::ShadowOrRaw {
            tagged: FrameSlot(register),
            raw: RawSlot(slot),
        },
        Location::EliminatedBlock(block) => DescribedPlace::Virtual(number_of(block)),
        Location::Register(held) => DescribedPlace::Register(held.0),
        Location::FloatRegister(held) => DescribedPlace::FloatRegister(held.0),
        Location::ShadowOrFloatRegister(held) => DescribedPlace::ShadowOrFloatRegister {
            tagged: FrameSlot(register),
            register: held.0,
        },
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
/// reads, where the run decides whether the frame made one.
fn described_point(graph: &Graph, point: &InterruptPoint, delivered: Option<ResultKind>) -> Point {
    let innermost = &point.scopes[0];
    let standing = match delivered {
        Some(_) => Standing::InSend,
        None => Standing::Before,
    };
    let unneeded = |retaining| {
        let (scope, program_counter) = (innermost.scope, innermost.program_counter);
        graph.unneeded_at(scope, program_counter, standing, retaining)
    };
    let dead = unneeded(None);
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
            let receiver = place_of(
                located(stopped, receiver),
                scope.offset + receiver,
                &mut number_of,
            );
            let runs = match scope.block {
                Some(block) => Some(DescribedPlace::Virtual(number_of(block))),
                None => (scope.kind == CodeKind::Block).then(|| {
                    let closure = Heap::operand_register(scope.argument_count);
                    DescribedPlace::Tagged(FrameSlot(scope.offset + closure))
                }),
            };
            let retaining = noted_word(graph, stopped.scope)
                .map(|noted| (noted, unneeded(Some(stopped.scope))));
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
                    let place = place_of(*location, physical, &mut number_of);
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
                            let place = place_of(location, physical, &mut number_of);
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
                guard: scope.addresses_own_slots.then(|| {
                    let (guard, _) = Heap::own_slot_registers(scope.argument_count);
                    FrameSlot(scope.offset + guard)
                }),
                protected: Vec::new(),
                registers,
                retained,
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
        let offset = graph.scope(home).offset;
        made.push(VirtualObject::Block {
            code_id: made_block.code_id,
            home: scope_number(home),
            copied: made_block
                .copied
                .iter()
                .map(|register| {
                    let place = place_of(
                        located(stopped, *register),
                        offset + register,
                        &mut |block| numbered(&mut objects, block),
                    );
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
/// (`Graph::run_decides_retention`): the flags word of its header, whose
/// bit the scope's code clears before its first point and sets as it makes
/// one (`Node::NoteRetained`, `closures::make_closure`), or that the
/// body's own frame came in with.
fn noted_word(graph: &Graph, scope: ScopeId) -> Option<NotedWord> {
    graph.run_decides_retention(scope).then(|| {
        let owner = graph.scope(scope);
        let divorce = Heap::machine_divorce(owner.argument_count);
        NotedWord {
            slot: FrameSlot(owner.offset + divorce.flags_register),
            bit: u8::try_from(divorce.retains_registers_bit.trailing_zeros())
                .expect("internal: a word has sixty-four bits"),
        }
    })
}

/// The tagged words of the body's own header that its code reads and no
/// place of a point names: its current class, and in code that may reify its
/// frame, whose prologue clears the word, the frame object, which its
/// returns divorce. In any other copy that word holds whatever the stack
/// did.
fn header_words(graph: &Graph) -> Vec<FrameSlot> {
    let root = graph.scope(ScopeId::ROOT);
    let mut words = vec![FrameSlot(root.header_register(HeaderBinding::CurrentClass))];
    if graph.reifying {
        words.push(FrameSlot(
            Heap::machine_divorce(root.argument_count).reified_register,
        ));
    }
    words
}

/// For each point of `metadata`, the words of its scopes' headers that hold
/// a pointer and that its description, as a call returns there, does not
/// list. Two are left out because a frame the run loop pushed keeps them
/// as its push wrote them, and no collection changes them: a method's
/// operand, its selector's number, and the `nil` of the frame object of a
/// copy that reifies none.
#[cfg(test)]
pub(crate) fn unlisted_header_words(
    graph: &Graph,
    metadata: &Metadata,
    role: crate::jit::baseline::BodyRole,
) -> Vec<Vec<u16>> {
    use crate::jit::baseline::BodyRole;
    (0..metadata.points.len())
        .map(|number| {
            let Some(listed) = metadata.descriptions.tagged_slots(number, Way::Delivered) else {
                return Vec::new();
            };
            let listed: Vec<u16> = listed.always.slots().map(|slot| slot.0).collect();
            metadata.points[number]
                .scopes
                .iter()
                .flat_map(|stopped| {
                    let scope = graph.scope(stopped.scope);
                    let inlined = stopped.scope != ScopeId::ROOT;
                    let count = scope.argument_count;
                    let mut words = vec![
                        Heap::receiver_register(count),
                        Heap::current_class_register(count),
                    ];
                    if inlined || role != BodyRole::Method {
                        words.push(Heap::operand_register(count));
                    }
                    if inlined || graph.reifying {
                        words.push(Heap::machine_divorce(count).reified_register);
                    }
                    words.into_iter().map(move |word| scope.offset + word)
                })
                .filter(|word| !listed.contains(word))
                .collect()
        })
        .collect()
}

/// The point the code's entry stands at: the body's own scope before its
/// first instruction, every register in its frame word.
fn entry_point(graph: &Graph) -> InterruptPoint {
    let program_counter = graph.block(BlockId(0)).program_counter;
    InterruptPoint {
        scopes: chain_at(
            graph,
            (ScopeId::ROOT, program_counter, Resumes::Reexecute),
            None,
            &[],
        ),
    }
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
    for (dirty, point) in allocation.dirty_at.iter().zip(points) {
        let delivered = result_of(graph, dirty.block, dirty.kind)
            .map(|result| described_point(graph, point, Some(result)));
        writer.add(
            &described_point(graph, point, None),
            delivered.as_ref(),
            &header,
        );
    }
    writer.add(
        &described_point(graph, &entry_point(graph), None),
        None,
        &header,
    );
    writer.finish()
}

/// The metadata of `allocation`'s interrupt points (`chain_at`).
pub(crate) fn metadata(graph: &Graph, allocation: &Allocation) -> Metadata {
    let points = points(graph, allocation);
    Metadata {
        descriptions: descriptions(graph, allocation, &points),
        points,
    }
}

fn points(graph: &Graph, allocation: &Allocation) -> Vec<InterruptPoint> {
    allocation
        .dirty_at
        .iter()
        .map(|point| {
            let stopped = point_of(graph, point.block, point.kind);
            InterruptPoint {
                scopes: chain_at(
                    graph,
                    stopped,
                    callee_from(graph, point.block, point.kind),
                    &elsewhere(point),
                ),
            }
        })
        .collect()
}

/// What a frame word holds, as the replay knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    /// What it held when the stretch began: the interpreter's.
    Original,
    /// The value's word: for a `Float64`, its shadow -- as for any value
    /// whose word is the same value's (`liveness::word_of`).
    Value(ValueId),
    /// The `Float64`'s shadow or the mark, as a merge or a block's top
    /// takes it.
    ShadowOrMark(ValueId),
    /// The mark: no `Float64` bound there has a shadow yet.
    Mark,
    /// Something the replay does not know.
    Stale,
}

/// The replay's state: the machine registers, and for each bytecode
/// register the value the interpreter's frame would hold -- `None` for
/// the frame word's own -- and what optimized code's frame word holds.
#[derive(Debug, Clone)]
struct Replay<'graph> {
    graph: &'graph Graph,
    machine: HashMap<Spot, ValueId>,
    /// The `Float64`s in float registers.
    floats: HashMap<FloatRegister, ValueId>,
    /// The `Float64`s in raw slots, which a frame node keeps, and the
    /// values bound to no register put there.
    raw: HashMap<u16, ValueId>,
    /// The raw slot's word a cycle of an edge's raw copies saved
    /// (`RawSpot::Scratch`).
    raw_scratch: Option<ValueId>,
    interpreter: Vec<Option<ValueId>>,
    words: Vec<Word>,
    /// Whether the replay stands at a trap, whose exit reads the machine
    /// registers as the trap left them. At every other interrupt point
    /// something else has them before an exit reads the frame.
    at_trap: bool,
}

impl Replay<'_> {
    /// Whether `held` and `value` are one word wherever they are bound.
    fn same_word(&self, held: ValueId, value: ValueId) -> bool {
        held == value || word_of(self.graph, held) == word_of(self.graph, value)
    }

    /// Whether a register bound to `value`, or to a value of its word,
    /// holds that word in its frame word: `value`'s shadow.
    fn shadow_held(&self, value: ValueId) -> bool {
        (0..self.words.len()).any(|register| {
            self.interpreter[register].is_some_and(|held| self.same_word(held, value))
                && self.in_sync(register)
        })
    }

    /// Whether `register`'s frame word holds `value`'s word.
    fn holds_word_of(&self, register: usize, value: ValueId) -> bool {
        matches!(self.words[register], Word::Value(held) if self.same_word(held, value))
    }

    fn in_sync(&self, register: usize) -> bool {
        match (self.words[register], self.interpreter[register]) {
            (Word::Original, None) => true,
            (Word::Value(held), Some(value)) => self.same_word(held, value),
            _ => false,
        }
    }

    /// Whether `register`'s frame word holds the shadow of the `Float64`
    /// the register is bound to, or the shadow or the mark.
    fn holds_shadow_or_mark(&self, register: usize) -> bool {
        match (self.words[register], self.interpreter[register]) {
            (Word::Mark, Some(_)) => true,
            (Word::ShadowOrMark(held), Some(value)) => self.same_word(held, value),
            _ => self.in_sync(register),
        }
    }

    /// The replay as a trap leaves it: nothing stored on the way.
    fn trapped(&self) -> Self {
        let mut stopped = self.clone();
        stopped.at_trap = true;
        stopped
    }

    /// Whether the register bound to `value` finds it in the machine
    /// register `held` at an exit there.
    fn left_in(&self, held: Register, value: Option<ValueId>) -> bool {
        self.at_trap
            && value.is_some_and(|value| !self.graph.is_float(value))
            && self.machine.get(&Spot::Machine(held)) == value.as_ref()
    }

    /// Whether a machine register holds `value` at a trap's exit there.
    fn left_in_any(&self, value: Option<ValueId>) -> bool {
        self.at_trap && value.is_some_and(|value| self.machine.values().any(|held| *held == value))
    }

    /// Whether the register bound to `value` finds its double in the float
    /// register `held` at an exit there.
    fn double_left_in(&self, held: FloatRegister, value: Option<ValueId>) -> bool {
        self.at_trap
            && value.is_some_and(|value| self.graph.is_float(value))
            && self.floats.get(&held) == value.as_ref()
    }

    /// Forgets the registers and the frame, as a frame node does, but for
    /// the raw slots and the registers in `kept`, which the node's
    /// instruction leaves (`Node::Frame::kept`).
    fn reset_keeping(&mut self, kept: &[u16]) {
        let held: Vec<(usize, Option<ValueId>, Word)> = kept
            .iter()
            .map(|register| usize::from(*register))
            .map(|register| (register, self.interpreter[register], self.words[register]))
            .collect();
        self.machine.clear();
        self.floats.clear();
        self.interpreter.fill(None);
        self.words.fill(Word::Original);
        for (register, value, word) in held {
            self.interpreter[register] = value;
            self.words[register] = word;
        }
    }

    /// Replays the raw stores of a point.
    fn store_raw(
        &mut self,
        raw_stores: &[(ValueId, FloatRegister, u16)],
        position: u32,
    ) -> Result<(), VerifyError> {
        for (value, from, slot) in raw_stores {
            if self.floats.get(from) != Some(value) {
                return Err(VerifyError::Misplaced {
                    value: *value,
                    position,
                });
            }
            self.raw.insert(*slot, *value);
        }
        Ok(())
    }
}

/// Checks `allocation` of `graph` and `metadata` against a replay of
/// every move: every use finds its value where its definition or the last
/// move left it; every way into a block brings what the block assumes;
/// at every interrupt point, after its write-back, every physical register
/// the frame still needs (`Graph::dead_at`) -- an
/// inlined scope's receiver among them, and its current class at a frame
/// node of the scope, whose template reads it -- holds in its frame word
/// what the interpreter's frames would, and the metadata says
/// so of every scope the point stops in; no move names a register no
/// value is allocated to; and no value is kept past a leaf call in a
/// register the call clobbers.
///
/// `lives` are the graph's intervals knowing the leftover analysis in the
/// allocation's order (`intervals_knowing`), the very ones a compile
/// allocated over: the replay checks the moves against the liveness, a
/// function of the graph alone, which finding again would only repeat.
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
        || metadata.points.len() != allocation.dirty_at.len()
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
    let named_registers = graph
        .scopes
        .iter()
        .map(|scope| usize::from(scope.top()))
        .max()
        .unwrap_or(0);
    let register_count = named_registers.max(lives.register_count);
    let survivors = &allocation.allocatable[..allocation.survive_leaf_calls];
    let reads = ReadsOn::of_graph(graph);
    let mut entered: HashSet<BlockId> = HashSet::new();
    let mut points = allocation.dirty_at.iter().zip(&metadata.points).enumerate();
    let float_survivors = &allocation.float_allocatable
        [allocation.float_allocatable.len() - allocation.float_survive_leaf_calls..];
    let mut replay = Replay {
        graph,
        machine: HashMap::new(),
        floats: HashMap::new(),
        raw: HashMap::new(),
        raw_scratch: None,
        interpreter: vec![None; register_count],
        words: vec![Word::Original; register_count],
        at_trap: false,
    };
    let noted_at_tops = noted_at_tops(graph, order);
    // The code's entry, where the frame is the interpreter's.
    description(
        &replay,
        graph,
        &entry_point(graph),
        None,
        (&metadata.descriptions, metadata.points.len()),
        &noted_at_tops[0],
    )?;
    let stands = |stopped: &Replay<'_>,
                  block,
                  kind,
                  described: &InterruptPoint,
                  number,
                  noted: &NotedScopes| {
        interrupt(stopped, graph, block, kind, described)?;
        description(
            stopped,
            graph,
            described,
            result_of(graph, block, kind),
            (&metadata.descriptions, number),
            noted,
        )
    };
    for block in order {
        let Some(entry) = &allocation.entries[block.index()] else {
            return Err(VerifyError::Unaligned);
        };
        if block.index() == 0
            && (!entry.machine.is_empty()
                || !entry.floats.is_empty()
                || !entry.in_slot.is_empty()
                || entry
                    .bindings
                    .iter()
                    .any(|binding| *binding != super::liveness::Binding::FRAME_WORD))
        {
            return Err(VerifyError::EdgeDisagrees {
                predecessor: *block,
                successor: *block,
            });
        }
        replay.reset_keeping(&[]);
        replay.raw.clear();
        for (register, value) in &entry.machine {
            replay.machine.insert(Spot::Machine(*register), *value);
        }
        for (register, value) in &entry.floats {
            replay.floats.insert(*register, *value);
        }
        for value in &entry.in_slot {
            let Some(slot) = allocation.raw_slot_of[value.index()] else {
                return Err(VerifyError::Misplaced {
                    value: *value,
                    position: positions.entry(*block),
                });
            };
            replay.raw.insert(slot, *value);
        }
        // A register the frame needs no more at the block's top that
        // holds the interpreter's word holds what no one may read: a word
        // a callee or a popped frame left, which the collector's pre-pass
        // drops, so that a read of it before a write is refused.
        let dead_here = graph.dead_at_top(*block);
        for (register, binding) in entry.bindings.iter().enumerate() {
            replay.interpreter[register] = binding.value;
            let dead_word = u16::try_from(register).is_ok_and(|number| dead_here.contains(number));
            replay.words[register] = match (binding.clean, binding.value) {
                (true, None) if dead_word => Word::Stale,
                (true, None) => Word::Original,
                (true, Some(value)) => Word::Value(value),
                (false, Some(value)) if binding.shadow_or_mark => Word::ShadowOrMark(value),
                (false, _) => Word::Stale,
            };
        }
        let nodes = &graph.block(*block).nodes;
        let mut noted = noted_at_tops[block.index()].clone();
        for (index, node) in nodes.iter().enumerate() {
            let use_position = positions.node_use(*block, index);
            let definition = use_position + 1;
            note(&mut noted, node);
            apply(&mut replay, allocation, use_position)?;
            if let Node::Frame { reads, kept, .. } = node {
                let Some((number, (point, described))) = points.next() else {
                    return Err(VerifyError::Unaligned);
                };
                if point.position != use_position
                    || point.kind != (PointKind::Frame { node: index })
                {
                    return Err(VerifyError::Unaligned);
                }
                // A frame node's raw stores precede it, and last.
                replay.store_raw(&point.raw_stores, use_position)?;
                let mut stopped = replay.clone();
                write_back(&mut stopped, &point.stores, use_position)?;
                stands(&stopped, *block, point.kind, described, number, &noted)?;
                for (register, value) in reads {
                    let register = usize::from(*register);
                    if stopped.interpreter[register] != Some(*value) || !stopped.in_sync(register) {
                        return Err(VerifyError::StaleFrameWord {
                            register: u16::try_from(register)
                                .expect("internal: a register number fits a u16"),
                            position: use_position,
                        });
                    }
                }
                // A `Float64` the node does not keep was written back
                // tagged before it; one it keeps goes on in its raw slot,
                // and no other raw slot outlives the node.
                for (register, value) in stopped.interpreter.iter().enumerate() {
                    let number =
                        u16::try_from(register).expect("internal: a register number fits a u16");
                    if value.is_some_and(|value| graph.is_float(value))
                        && !kept.contains(&number)
                        && !stopped.in_sync(register)
                    {
                        return Err(VerifyError::FloatNotWrittenBack {
                            register: number,
                            position: use_position,
                        });
                    }
                }
                let kept_values: Vec<ValueId> = kept
                    .iter()
                    .filter_map(|register| {
                        super::verify::kept_float(
                            graph,
                            graph.block(*block),
                            index,
                            *register,
                            replay.interpreter[usize::from(*register)],
                        )
                    })
                    .collect();
                replay.raw.retain(|_, value| kept_values.contains(value));
                // A collection under the node may leave the word of a kept
                // register behind: it holds nothing past it. Every `Float64`
                // live past the node whose shadow a word held before it
                // keeps one that holds it (`r[vm.machine.float-shadow]`).
                let shadowed_before: Vec<ValueId> = kept_values
                    .iter()
                    .copied()
                    .filter(|value| replay.shadow_held(*value))
                    .collect();
                let unshadowed = unshadowed_past_frame(graph, node, kept, |register| {
                    replay.interpreter[usize::from(register)]
                });
                for register in unshadowed {
                    replay.words[usize::from(register)] = Word::Stale;
                }
                replay.reset_keeping(kept);
                for value in shadowed_before {
                    if lives.live_at(value, definition) && !replay.shadow_held(value) {
                        return Err(VerifyError::ShadowKeptNowhere {
                            value,
                            position: use_position,
                        });
                    }
                }
                apply(&mut replay, allocation, definition)?;
                continue;
            }
            for operand in node.uses() {
                in_register(&replay, allocation, operand, use_position)?;
            }
            // A tagging takes its input's shadow from where the
            // allocation says the frame word holds it.
            if let Node::FloatToTagged { input, .. } = node {
                let Some(tagging) = allocation.taggings.get(&use_position) else {
                    return Err(VerifyError::Misplaced {
                        value: *input,
                        position: use_position,
                    });
                };
                // A tagging leaves the word it answers in a frame word, or
                // takes it from one: a box kept nowhere would be made
                // again by the next tagging of the value.
                if tagging.source.is_none()
                    && !tagging
                        .stores
                        .iter()
                        .any(|register| replay.interpreter[usize::from(*register)] == Some(*input))
                {
                    return Err(VerifyError::ShadowKeptNowhere {
                        value: *input,
                        position: use_position,
                    });
                }
                if let Some(source) = tagging.source {
                    let register = usize::from(source.register);
                    let holds = if source.certain {
                        replay.in_sync(register)
                    } else {
                        replay.holds_shadow_or_mark(register)
                    };
                    if replay.interpreter[register]
                        .is_none_or(|held| !replay.same_word(held, *input))
                        || !holds
                    {
                        return Err(VerifyError::StaleFrameWord {
                            register: source.register,
                            position: use_position,
                        });
                    }
                }
            }
            if let Node::FloatForBlocks {
                program_counter,
                input,
                noted: scopes,
                ..
            } = node
            {
                let Some(for_blocks) = allocation.for_blocks.get(&use_position) else {
                    return Err(VerifyError::Misplaced {
                        value: *input,
                        position: use_position,
                    });
                };
                // The note is tested, so the code wrote it.
                if scopes.is_empty()
                    || !scopes
                        .iter()
                        .all(|scope| noted.contains(scope) && graph.run_decides_retention(*scope))
                {
                    return Err(VerifyError::Misplaced {
                        value: *input,
                        position: use_position,
                    });
                }
                let scope = graph.block(*block).scope;
                for source in &for_blocks.sources {
                    let register = usize::from(source.register);
                    let holds = if source.certain {
                        replay.in_sync(register)
                    } else {
                        replay.holds_shadow_or_mark(register)
                    };
                    let traced = scopes.iter().all(|noted| {
                        !graph
                            .unneeded_at(scope, *program_counter, Standing::Before, Some(*noted))
                            .contains(source.register)
                    });
                    if replay.interpreter[register]
                        .is_none_or(|held| !replay.same_word(held, *input))
                        || !holds
                        || !traced
                    {
                        return Err(VerifyError::StaleFrameWord {
                            register: source.register,
                            position: use_position,
                        });
                    }
                }
            }
            if let Node::FrameRead { register, .. } = node
                && !replay.in_sync(usize::from(*register))
            {
                return Err(VerifyError::StaleFrameWord {
                    register: *register,
                    position: use_position,
                });
            }
            if let Some(fallback) = node.fallback()
                && graph.block(*block).exit_position(fallback) == Some(index)
            {
                enters(&replay, graph, allocation, (*block, fallback))?;
            }
            // The trap stores nothing on its way out.
            if node.trap().is_some() {
                let Some((number, (point, described))) = points.next() else {
                    return Err(VerifyError::Unaligned);
                };
                if point.position != use_position
                    || point.kind != (PointKind::Trap { node: Some(index) })
                    || !point.raw_stores.is_empty()
                {
                    return Err(VerifyError::Unaligned);
                }
                stands(
                    &replay.trapped(),
                    *block,
                    point.kind,
                    described,
                    number,
                    &noted,
                )?;
            }
            if leaf_calls.binary_search(&use_position).is_ok() {
                let clobbered: Vec<(Spot, ValueId)> = replay
                    .machine
                    .iter()
                    .filter(|(spot, _)| match spot {
                        Spot::Machine(register) => !survivors.contains(register),
                        Spot::Scratch => true,
                    })
                    .map(|(spot, value)| (*spot, *value))
                    .collect();
                for (spot, value) in clobbered {
                    replay.machine.remove(&spot);
                    let kept = matches!(
                        allocation.location_of(value, definition),
                        Location::Register(register) if Spot::Machine(register) == spot
                    );
                    if lives.live_at(value, definition) && kept {
                        return Err(VerifyError::LeafClobbered {
                            value,
                            position: use_position,
                        });
                    }
                }
                let clobbered: Vec<(FloatRegister, ValueId)> = replay
                    .floats
                    .iter()
                    .filter(|(register, _)| !float_survivors.contains(register))
                    .map(|(register, value)| (*register, *value))
                    .collect();
                for (register, value) in clobbered {
                    replay.floats.remove(&register);
                    let kept = matches!(
                        allocation.location_of(value, definition),
                        Location::FloatRegister(held) if held == register
                    );
                    if lives.live_at(value, definition) && kept {
                        return Err(VerifyError::LeafClobbered {
                            value,
                            position: use_position,
                        });
                    }
                }
            }
            if let Some(value) = node.defined() {
                match allocation.location_of(value, definition) {
                    Location::Register(register) => {
                        if !allocation.allocatable.contains(&register) {
                            return Err(VerifyError::NotAllocatable {
                                position: definition,
                            });
                        }
                        replay.machine.insert(Spot::Machine(register), value);
                    }
                    Location::FloatRegister(register) => {
                        if !allocation.float_allocatable.contains(&register) {
                            return Err(VerifyError::NotAllocatable {
                                position: definition,
                            });
                        }
                        replay.floats.insert(register, value);
                    }
                    Location::FrameWord if matches!(node, Node::FrameRead { .. }) => {}
                    Location::FrameWord
                    | Location::EliminatedBlock(_)
                    | Location::RawSlot(_)
                    | Location::ShadowOrRawSlot(_)
                    | Location::ShadowOrFloatRegister(_) => {
                        return Err(VerifyError::Misplaced {
                            value,
                            position: definition,
                        });
                    }
                }
            }
            match node {
                Node::FrameRead { register, value } => {
                    let register = usize::from(*register);
                    replay.interpreter[register] = Some(*value);
                    replay.words[register] = Word::Value(*value);
                }
                // The word the tagging answers goes into every register
                // bound to its input that did not hold it for certain.
                Node::FloatToTagged { value, .. } => {
                    for register in allocation
                        .taggings
                        .get(&use_position)
                        .map(|tagging| tagging.stores.as_slice())
                        .unwrap_or_default()
                    {
                        replay.words[usize::from(*register)] = Word::Value(*value);
                    }
                }
                // The word, or the mark where the frame made no such block:
                // which, the code past the node does not know.
                Node::FloatForBlocks { input, .. } => {
                    let marks = allocation.for_blocks.get(&use_position);
                    for register in marks.iter().flat_map(|for_blocks| &for_blocks.marks) {
                        replay.words[usize::from(*register)] = Word::ShadowOrMark(*input);
                    }
                }
                Node::Copy {
                    destination_register,
                    source,
                } => replay.interpreter[usize::from(*destination_register)] = Some(*source),
                Node::IntegerBinary {
                    destination_register,
                    value,
                    ..
                }
                | Node::FloatOperation {
                    destination_register,
                    value,
                    ..
                }
                | Node::NewArray {
                    destination_register,
                    value,
                    ..
                } => replay.interpreter[usize::from(*destination_register)] = Some(*value),
                // An inlined callee's frame is laid over the registers, or
                // left there: neither frame's value is one the replay
                // knows, and the frame no longer needs any of them there.
                Node::Overlay { ranges } => {
                    for range in ranges {
                        let end = usize::from(range.end).min(replay.words.len());
                        for register in usize::from(range.start)..end {
                            replay.interpreter[register] = None;
                            replay.words[register] = Word::Stale;
                        }
                    }
                }
                Node::Constant { .. }
                | Node::Receiver { .. }
                | Node::OwnSlotLoad { .. }
                | Node::CurrentClass { .. }
                | Node::EnterOwnSlotLevel { .. }
                | Node::NoteRetained { .. }
                | Node::StoreProgramCounter { .. }
                | Node::Frame { .. }
                | Node::FieldLoad { .. }
                | Node::FieldStore { .. }
                | Node::IdentityCompare { .. }
                | Node::ClassOf { .. }
                | Node::BuiltinClass { .. }
                | Node::IndexedLoad { .. }
                | Node::IndexedSize { .. }
                | Node::IndexedStore { .. }
                | Node::TrapIfNil { .. }
                | Node::TaggedToFloat { .. }
                | Node::FloatConstant { .. }
                | Node::EliminatedBlock { .. } => {}
            }
            apply(&mut replay, allocation, definition)?;
        }
        let end_use = positions.end_use(*block);
        apply(&mut replay, allocation, end_use)?;
        if let Some(value) = graph.block(*block).end.uses() {
            in_register(&replay, allocation, value, end_use)?;
        }
        if poll_target(graph, *block).is_some() {
            let Some((number, (point, described))) = points.next() else {
                return Err(VerifyError::Unaligned);
            };
            if point.position != end_use || point.kind != PointKind::Poll {
                return Err(VerifyError::Unaligned);
            }
            let mut stopped = replay.clone();
            stopped.store_raw(&point.raw_stores, end_use)?;
            write_back(&mut stopped, &point.stores, end_use)?;
            stands(&stopped, *block, point.kind, described, number, &noted)?;
            // A frame that switches into the code at the loop's head, checked
            // once a head.
            let head = poll_target(graph, *block).filter(|head| entered.insert(*head));
            if let Some(head) = head
                && let Some(restores) = head_restores(graph, allocation, described, head, &reads)
            {
                replay_head_entry(&reads, allocation, described, &restores, head)?;
            }
        }
        if graph.end_trap(*block).is_some() {
            let Some((number, (point, described))) = points.next() else {
                return Err(VerifyError::Unaligned);
            };
            if point.position != end_use
                || point.kind != (PointKind::Trap { node: None })
                || !point.raw_stores.is_empty()
            {
                return Err(VerifyError::Unaligned);
            }
            stands(
                &replay.trapped(),
                *block,
                point.kind,
                described,
                number,
                &noted,
            )?;
        }
        apply(&mut replay, allocation, positions.end_definition(*block))?;
        for successor in graph.block(*block).end.successors() {
            enters(&replay, graph, allocation, (*block, successor))?;
        }
    }
    if points.next().is_some() {
        return Err(VerifyError::Unaligned);
    }
    Ok(())
}

/// Where a loop head's entry reads a value from (`head_restores`): a frame word
/// the frame keeps there, or a constant's word. For a `Float64` the word is a
/// `Float`'s, which the entry decodes (`HeadPlace::Raw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadSource {
    Frame(u16),
    Word(u64),
}

/// Where the code at a loop's head holds a value beside the frame words
/// bound to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadPlace {
    Machine(Register),
    /// The raw slot of a `Float64`, the double decoded from the source's word
    /// as `MacroAssembler::load_float` decodes a `Float`, which cannot fail:
    /// the frame was checked to hold a `Float` there before it entered
    /// (`Holds::Float`). The raw area the entry reserves holds nothing of the
    /// frame's.
    Raw(u16),
    /// In the frame words alone.
    Words,
}

/// One value a loop head's entry brings: which, from where, to where, and each
/// frame word the collector's pre-pass may have dropped that the code reads it
/// from, which the entry writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeadRestore {
    pub(crate) value: ValueId,
    pub(crate) source: HeadSource,
    pub(crate) place: HeadPlace,
    pub(crate) lost: Vec<u16>,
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
/// of its chain the collector's pre-pass may not drop (`Graph::nilled_at`),
/// which the collector traces and keeps current -- a `Float64`'s in its raw
/// slot among them, whose word the exit writes the value into, boxed. The
/// pre-pass drops more than the point owes no value: the allocation's dead
/// sets leave out the ended stretches, and count a frame as one that
/// retains its registers wherever it may be, so that a loop head's entry
/// reads none of those (`r[vm.compiler.inlined-temporaries-fresh]`).
fn kept_at(graph: &Graph, described: &InterruptPoint) -> Vec<u16> {
    let innermost = &described.scopes[0];
    let nilled = &graph.nilled_at(innermost.scope, innermost.program_counter, Standing::Before);
    described
        .scopes
        .iter()
        .flat_map(|scope| {
            scope
                .locations
                .iter()
                .filter(move |(own, location)| {
                    matches!(
                        location,
                        Location::FrameWord
                            | Location::EliminatedBlock(_)
                            | Location::RawSlot(_)
                            | Location::ShadowOrRawSlot(_)
                    ) && !nilled.contains(scope.offset + own)
                })
                .map(move |(own, _)| scope.offset + own)
        })
        .collect()
}

/// A frame word the pre-pass keeps at an interrupt point only where the
/// frame made a block naming its registers by reference, since nobody else
/// reads it any more: in an activation whose `retains_registers` is set
/// (`Heap::retain_registers`), and otherwise it may be `nil`, which nobody
/// reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetainedBy {
    /// The activation's scope, by its place in the point's chain, the
    /// innermost first.
    pub(crate) scope: u16,
    /// Whether the word is an argument of the scope, and so a slot of the
    /// next one out besides, whose flag keeps it too.
    pub(crate) shared: bool,
}

/// The registers the interrupt point `described` owes a value whose frame
/// words are kept only as `RetainedBy` says, in the physical numbering:
/// none of `kept_at`'s, and none whose stretch has ended.
fn retained_at(graph: &Graph, described: &InterruptPoint) -> Vec<(u16, RetainedBy)> {
    let innermost = &described.scopes[0];
    if described
        .scopes
        .iter()
        .all(|scope| graph.scope(scope.scope).nilled.is_none())
    {
        return Vec::new();
    }
    let (scope, program_counter) = (innermost.scope, innermost.program_counter);
    let nilled = graph.nilled_at(scope, program_counter, Standing::Before);
    let lost = graph.lost_at(scope, program_counter, Standing::Before);
    let mut retained = Vec::new();
    for (index, scope) in described.scopes.iter().enumerate() {
        let argument_count = graph.scope(scope.scope).argument_count;
        for (own, _) in &scope.locations {
            let register = scope.offset + own;
            if nilled.contains(register) && !lost.contains(register) {
                let retained_by = RetainedBy {
                    scope: u16::try_from(index).expect("internal: a chain is short"),
                    shared: *own < argument_count && index + 1 < described.scopes.len(),
                };
                retained.push((register, retained_by));
            }
        }
    }
    retained
}

/// The values the nodes and the blocks' ends of a graph name, found once a
/// graph and only where a loop's head asks whether one is read on.
pub(crate) struct ReadsOn<'graph> {
    graph: &'graph Graph,
    named: std::cell::OnceCell<std::collections::HashSet<ValueId>>,
}

impl<'graph> ReadsOn<'graph> {
    pub(crate) fn of_graph(graph: &'graph Graph) -> ReadsOn<'graph> {
        ReadsOn {
            graph,
            named: std::cell::OnceCell::new(),
        }
    }

    fn named(&self, value: ValueId) -> bool {
        self.named
            .get_or_init(|| {
                self.graph
                    .blocks
                    .iter()
                    .flat_map(|block| {
                        block
                            .nodes
                            .iter()
                            .flat_map(|node| node.uses().into_iter())
                            .chain(block.end.uses())
                    })
                    .collect()
            })
            .contains(&value)
    }
}

/// Whether code that goes on from `head`, its phis defined, may read `value`
/// before it is defined again: whether a way from there leads, without passing
/// its definition, to a node or a block's end that names it, or into a phi
/// whose value one of them names. What an exit writes of it is no read of
/// the code's.
fn read_from(reads: &ReadsOn<'_>, value: ValueId, head: BlockId) -> bool {
    let graph = reads.graph;
    // The phis `value` flows into, through others, and whether one is
    // named.
    let phi_is_read = |phi: ValueId| {
        let mut asked = vec![phi];
        let mut next = 0;
        while let Some(&value) = asked.get(next) {
            next += 1;
            if reads.named(value) {
                return true;
            }
            for phi in graph.blocks.iter().flat_map(|block| &block.phis) {
                if phi.inputs.contains(&value) && !asked.contains(&phi.value) {
                    asked.push(phi.value);
                }
            }
        }
        false
    };
    let mut seen = vec![false; graph.blocks.len()];
    let mut work = vec![head];
    let mut at_the_head = true;
    while let Some(id) = work.pop() {
        if std::mem::replace(&mut seen[id.index()], true) {
            continue;
        }
        let block = graph.block(id);
        if !std::mem::take(&mut at_the_head) && block.phis.iter().any(|phi| phi.value == value) {
            continue;
        }
        let mut defined = false;
        for node in &block.nodes {
            if node.uses().contains(&value) {
                return true;
            }
            if node.defined() == Some(value) {
                defined = true;
                break;
            }
        }
        if defined {
            continue;
        }
        if block.end.uses() == Some(value) {
            return true;
        }
        let mut successors = Vec::new();
        block.successors_into(&mut successors);
        for successor in successors {
            if graph
                .block(successor)
                .phis
                .iter()
                .any(|phi| phi.inputs.contains(&value) && phi_is_read(phi.value))
            {
                return true;
            }
            work.push(successor);
        }
    }
    false
}

/// A value the code at a loop's head goes on with: where it lies there, and
/// the registers bound to it, whose words the interpreter's frame holds it in
/// as it stands at the head.
struct HeadValue {
    value: ValueId,
    place: HeadPlace,
    bound: Vec<u16>,
    /// Those of them whose frame words the code takes to hold it, a
    /// `Float64`'s its shadow or the mark.
    taken: Vec<u16>,
}

/// Every value live at the top of `head`, its phis among them, in the order of
/// the values: what the state every way in brings (`allocate::Entry`) says of
/// it. `None` where a tagged one enters in a raw slot, which only one bound to no
/// register does: no word of the interpreter's frame gives it.
fn values_at_head(graph: &Graph, allocation: &Allocation, head: BlockId) -> Option<Vec<HeadValue>> {
    let entry = allocation.entries[head.index()].as_ref()?;
    debug_assert!(
        entry.floats.is_empty(),
        "internal: every Float64 enters a merge in its raw slot"
    );
    let positions = &allocation.positions;
    // A set, since every value of the entry is looked up in it.
    let phis: HashSet<ValueId> = (graph.block(head).phis.iter())
        .map(|phi| phi.value)
        .collect();
    let live = |value: ValueId| {
        // A phi is live from its definition on; one no code reads is not past
        // it.
        let position = if phis.contains(&value) {
            positions.phi_definition(head) + 1
        } else {
            positions.entry(head)
        };
        allocation.live_at(value, position)
    };
    let mut places: BTreeMap<ValueId, HeadPlace> = (entry.bindings.iter())
        .filter_map(|binding| Some((binding.value?, HeadPlace::Words)))
        .collect();
    let slots = (entry.in_slot.iter()).filter_map(|value| {
        let slot = allocation.raw_slot_of[value.index()]?;
        Some((*value, HeadPlace::Raw(slot)))
    });
    places.extend(slots);
    let registers = entry.machine.iter();
    places.extend(registers.map(|(register, value)| (*value, HeadPlace::Machine(*register))));
    let mut bound: HashMap<ValueId, (Vec<u16>, Vec<u16>)> = HashMap::new();
    for (number, binding) in (0..).zip(&entry.bindings) {
        if let Some(value) = binding.value {
            let (bound, taken) = bound.entry(value).or_default();
            bound.push(number);
            if binding.clean || binding.shadow_or_mark {
                taken.push(number);
            }
        }
    }
    places
        .into_iter()
        .filter(|(value, _)| live(*value))
        .map(|(value, place)| {
            let (bound, taken) = bound.remove(&value).unwrap_or_default();
            let brought = graph.is_float(value) || !matches!(place, HeadPlace::Raw(_));
            brought.then_some(HeadValue {
                value,
                place,
                bound,
                taken,
            })
        })
        .collect()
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

/// What a frame that switches into the code at the loop's head `head`, which
/// `described`, the point of a poll there, stands at, brings it: every value
/// live there, each phi's from its own register's word, to the place the head
/// takes it in, and into every frame word the head reads it from that the
/// collector's pre-pass may have dropped (`Heap::trace_stack`). Each is read
/// from a frame word the frame holds (`held_at`), or a constant from its word.
/// A `Float64` is decoded from its `Float`; one bound only to registers a
/// block reading the frame by reference may still read (`retained_at`), and
/// read by no code past the head (`read_from`), is not brought, since an exit
/// finds its shadow in those words or nobody reads them. `None` where a value
/// the code goes on with is in no such word and no constant: no frame enters
/// there.
pub(crate) fn head_restores(
    graph: &Graph,
    allocation: &Allocation,
    described: &InterruptPoint,
    head: BlockId,
    reads: &ReadsOn<'_>,
) -> Option<Vec<HeadRestore>> {
    let held = held_at(graph, described);
    let retained = retained_at(graph, described);
    let mut restores = Vec::new();
    for each in values_at_head(graph, allocation, head)? {
        let HeadValue {
            value,
            place,
            bound,
            taken,
        } = each;
        let lost: Vec<u16> = (taken.into_iter())
            .filter(|register| !held.contains(register))
            .collect();
        if place == HeadPlace::Words && lost.is_empty() {
            continue;
        }
        let constant = || {
            graph
                .constant_word(value)
                .or_else(|| float_constant_word(graph, value))
        };
        let source = match bound.iter().find(|register| held.contains(register)) {
            Some(register) => HeadSource::Frame(*register),
            None => match constant() {
                Some(word) => HeadSource::Word(word),
                None => {
                    // Where two activations keep its words, one may have
                    // dropped its own while the other holds it, and the next
                    // exit takes the first that is no mark for all of them.
                    let mut keepers = bound.iter().map(|register| {
                        let kept = retained.iter().find(|(each, _)| each == register);
                        kept.map(|(_, retained_by)| *retained_by)
                    });
                    let first = keepers.next().flatten();
                    let left_to_a_block = graph.is_float(value)
                        && first.is_some()
                        && keepers.all(|keeper| keeper == first)
                        && !read_from(reads, value, head);
                    if !left_to_a_block {
                        return None;
                    }
                    continue;
                }
            },
        };
        restores.push(HeadRestore {
            value,
            source,
            place,
            lost,
        });
    }
    Some(restores)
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
/// code's frame nodes compute again; and whether it may have made a block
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
    /// Whether the code decides as it runs whether the scope's frame
    /// retains its registers (`Graph::run_decides_retention`): only there
    /// do its descriptions list what a block reading them by reference
    /// still reads.
    pub(crate) decides_retention: bool,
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
    /// Where the word is one only a block that reads the frame by reference
    /// may still read: the activation that must have made one for the fact
    /// to be asked. A frame that made none enters whatever the word holds,
    /// a dropped one's `Word::DEAD_REGISTER` included, since neither the
    /// code nor anything after an exit reads it: refusing it would keep a
    /// frame out for good that a collection met.
    pub(crate) retained_by: Option<RetainedBy>,
}

/// What a frame word must hold for the value the code takes it for: a
/// `SmallInteger` or a Boolean where the value's kind says so, which the
/// code then tests no more; a `Float` -- a `SmallFloat64` or a boxed
/// `Float` -- where the value is a `Float64`, which the head's entry
/// decodes into its raw slot without a check
/// (`HeadPlace::Raw`), the word its shadow from then on: a loop's
/// head takes every `Float64` register its entry brings for the
/// shadow or the mark, the entry being a way in whose word holds it
/// (`liveness::join`; `r[vm.machine.float-shadow]`);
/// the very word of a constant, which the code may use for it, a `Float`
/// constant's its `SmallFloat64`'s; or the word of another register bound
/// to the same value, which the code reads either of for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    SmallInteger,
    Boolean,
    Float,
    Word(u64),
    SameAs(ScopeRegister),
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
/// its sameness with the first. So does every register only a block reading
/// the frame by reference may still read (`retained_at`), for a frame that
/// made one (`WordFact::retained_by`), the first of them standing for the
/// value where the frame keeps none: the code writes one word into all of them
/// at its exit. A value none of them holds is brought from a constant or is
/// read by nothing from the head on (`head_restores`), and one no longer live
/// there asks for nothing: its words stay the frame's own.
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
                decides_retention: graph.run_decides_retention(stopped.scope),
            }
        })
        .collect();
    let mut refused = described.holds_eliminated_blocks()
        || described
            .scopes
            .iter()
            .any(|stopped| graph.scope(stopped.scope).block.is_some());
    let held = held_at(graph, described);
    let retained = retained_at(graph, described);
    let mut words = Vec::new();
    for each in values_at_head(graph, allocation, head).unwrap_or_default() {
        if matches!(
            graph.defining_node(each.value),
            Some(Node::EliminatedBlock { .. })
        ) {
            refused = true;
        }
        let registers = each.bound.iter().copied();
        // Those the frame keeps, then those it may keep for a block: the
        // first stands for the value.
        let bound: Vec<(u16, Option<RetainedBy>)> = registers
            .filter(|register| held.contains(register))
            .map(|register| (register, None))
            .chain(
                retained
                    .iter()
                    .filter(|(register, _)| each.bound.contains(register))
                    .map(|(register, retained_by)| (*register, Some(*retained_by))),
            )
            .collect();
        let constant = graph
            .constant_word(each.value)
            .or_else(|| float_constant_word(graph, each.value));
        let kind = match constant {
            Some(word) => Some(Holds::Word(word)),
            None if graph.is_float(each.value) => Some(Holds::Float),
            None => match graph.kind(each.value) {
                ValueKind::SmallInteger => Some(Holds::SmallInteger),
                ValueKind::Boolean => Some(Holds::Boolean),
                ValueKind::Unknown => None,
            },
        };
        // The code from the head on takes the word for the value's shadow,
        // so any `Float` may be there: the head's join makes every register
        // the entry reads a `Float64` from hold the shadow or the mark. One
        // it took for nothing of the value would box a `Float` the program
        // has seen again, so such a head is entered by no frame.
        if kind == Some(Holds::Float) && !bound.is_empty() {
            let shadowed = each
                .taken
                .iter()
                .any(|register| bound.iter().any(|(each, _)| each == register));
            debug_assert!(
                shadowed,
                "internal: a loop's head takes the word it reads a Float64 from for its shadow"
            );
            refused |= !shadowed;
        }
        for (index, (register, retained_by)) in bound.iter().enumerate() {
            // The first register that holds the value whenever this one
            // must: one the frame keeps, or one kept for the same blocks.
            let reference = bound[..index]
                .iter()
                .find(|(_, other)| other.is_none() || other == retained_by);
            let holds = match reference {
                Some((first, _)) => {
                    Some(Holds::SameAs(ScopeRegister::of_physical(&scopes, *first)))
                }
                None => kind,
            };
            words.extend(holds.map(|holds| WordFact {
                register: ScopeRegister::of_physical(&scopes, *register),
                holds,
                retained_by: *retained_by,
            }));
        }
    }
    EntryFacts {
        scopes,
        words,
        refused,
    }
}

/// Checks the frame a switch brings into the code at the loop's head `head`,
/// where `described`, the point of a poll there, stands, as `restores` brings
/// it. Its words are the interpreter's: one the frame holds (`held_at`) holds
/// what the head binds the register to, which the facts checked, and one the
/// collector's pre-pass may have dropped holds nothing. With what the entry
/// writes, the head finds everything it assumes (`allocate::Entry`) of every
/// value live there: each machine register's, each raw slot's, and each
/// binding's in its frame word -- but a value only a block reading the frame
/// by reference may still read, whose words are as the frame has them. From
/// the head on the replay of every block holds the code to never reading a
/// word the analysis calls dead before it writes it.
fn replay_head_entry(
    reads: &ReadsOn<'_>,
    allocation: &Allocation,
    described: &InterruptPoint,
    restores: &[HeadRestore],
    head: BlockId,
) -> Result<(), VerifyError> {
    let graph = reads.graph;
    let position = allocation.positions.entry(head);
    let misplaced = |value: ValueId| VerifyError::Misplaced { value, position };
    let Some(entry) = &allocation.entries[head.index()] else {
        return Err(VerifyError::Unaligned);
    };
    let held = held_at(graph, described);
    let mut words: Vec<Option<ValueId>> = (0..)
        .zip(&entry.bindings)
        .map(|(register, binding)| binding.value.filter(|_| held.contains(&register)))
        .collect();
    let mut machine: HashMap<Register, ValueId> = HashMap::new();
    let mut raw: HashMap<u16, ValueId> = HashMap::new();
    for restore in restores {
        let brings_it = match restore.source {
            HeadSource::Frame(register) => {
                words[usize::from(register)] == Some(restore.value) && held.contains(&register)
            }
            HeadSource::Word(word) => {
                let constant = graph.constant_word(restore.value);
                constant.or_else(|| float_constant_word(graph, restore.value)) == Some(word)
            }
        };
        if !brings_it {
            return Err(misplaced(restore.value));
        }
        match restore.place {
            HeadPlace::Machine(register) => {
                machine.insert(register, restore.value);
            }
            HeadPlace::Raw(slot) => {
                raw.insert(slot, restore.value);
            }
            HeadPlace::Words => {}
        }
        for register in &restore.lost {
            // A word a later restore reads would be another value's.
            if held.contains(register) {
                return Err(misplaced(restore.value));
            }
            words[usize::from(*register)] = Some(restore.value);
        }
    }
    for each in values_at_head(graph, allocation, head).unwrap_or_default() {
        let value = each.value;
        let placed = match each.place {
            HeadPlace::Machine(register) => machine.get(&register) == Some(&value),
            HeadPlace::Raw(slot) => raw.get(&slot) == Some(&value),
            HeadPlace::Words => !each.taken.is_empty(),
        };
        let in_words =
            (each.taken.iter()).all(|register| words[usize::from(*register)] == Some(value));
        if !(placed && in_words) && (!graph.is_float(value) || read_from(reads, value, head)) {
            return Err(misplaced(value));
        }
    }
    // A register the head takes the interpreter's own word of is one the
    // frame holds, or one nobody reads again.
    let nilled = graph.nilled_at_top(head);
    for (register, binding) in (0..).zip(&entry.bindings) {
        if *binding == Binding::FRAME_WORD
            && !held.contains(&register)
            && !nilled.contains(register)
        {
            return Err(VerifyError::StaleFrameWord { register, position });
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
    match allocation.location_of(value, position) {
        Location::Register(register)
            if replay.machine.get(&Spot::Machine(register)) == Some(&value) =>
        {
            Ok(())
        }
        Location::FloatRegister(register) if replay.floats.get(&register) == Some(&value) => Ok(()),
        _ => Err(VerifyError::Misplaced { value, position }),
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

/// Replays the move `each` at `position`.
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
    match each {
        Move::Store {
            value,
            from,
            register,
        } => {
            if !allocatable(Spot::Machine(from)) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.machine.get(&Spot::Machine(from)) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.words[usize::from(register)] = Word::Value(value);
        }
        Move::Load {
            value,
            register,
            into,
        } => {
            if !allocatable(Spot::Machine(into)) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if !replay.holds_word_of(usize::from(register), value) {
                return Err(VerifyError::StaleFrameWord { register, position });
            }
            replay.machine.insert(Spot::Machine(into), value);
        }
        Move::Transfer { value, from, into } => {
            if !allocatable(from) || !allocatable(into) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.machine.get(&from) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.machine.insert(into, value);
        }
        Move::StoreRaw { value, from, slot } => {
            if replay.floats.get(&from) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.raw.insert(slot, value);
        }
        Move::LoadRaw { value, slot, into } => {
            if !allocation.float_allocatable.contains(&into) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.raw.get(&slot) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.floats.insert(into, value);
        }
        Move::CopyRaw { value, from, into } => {
            let held = match from {
                RawSpot::Slot(slot) => replay.raw.get(&slot).copied(),
                RawSpot::Scratch => replay.raw_scratch,
            };
            if held != Some(value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            match into {
                RawSpot::Slot(slot) => {
                    replay.raw.insert(slot, value);
                }
                RawSpot::Scratch => replay.raw_scratch = Some(value),
            }
        }
        Move::StoreWordRaw { value, from, slot } => {
            if !allocatable(Spot::Machine(from)) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.machine.get(&Spot::Machine(from)) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.raw.insert(slot, value);
        }
        Move::LoadWordRaw { value, slot, into } => {
            if !allocatable(Spot::Machine(into)) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.raw.get(&slot) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.machine.insert(Spot::Machine(into), value);
        }
        Move::TransferFloat { value, from, into } => {
            if !allocation.float_allocatable.contains(&into) {
                return Err(VerifyError::NotAllocatable { position });
            }
            if replay.floats.get(&from) != Some(&value) {
                return Err(VerifyError::Misplaced { value, position });
            }
            replay.floats.insert(into, value);
        }
        // A mark goes only where the word holds nothing of the value: over
        // its shadow it would lose the `Float` the frame holds. A frame that
        // enters at a loop's head comes in past the marks its way in stores.
        Move::Mark { register } => {
            let index = usize::from(register);
            if let Some(value) = replay.interpreter[index]
                && replay.graph.is_float(value)
                && replay.in_sync(index)
            {
                return Err(VerifyError::ShadowKeptNowhere { value, position });
            }
            replay.words[index] = Word::Mark;
        }
        Move::CopyWord { value, from, into } => {
            let from = usize::from(from);
            if replay.interpreter[from].is_none_or(|held| !replay.same_word(held, value))
                || !replay.holds_shadow_or_mark(from)
            {
                return Err(VerifyError::StaleFrameWord {
                    register: u16::try_from(from).expect("internal: a register number fits a u16"),
                    position,
                });
            }
            replay.words[usize::from(into)] = replay.words[from];
        }
    }
    Ok(())
}

/// Replays an interrupt point's write-back.
fn write_back(
    replay: &mut Replay<'_>,
    stores: &[(u16, ValueId, Location)],
    position: u32,
) -> Result<(), VerifyError> {
    for (register, value, location) in stores {
        match location {
            Location::Register(held)
                if replay.machine.get(&Spot::Machine(*held)) == Some(value) =>
            {
                replay.words[usize::from(*register)] = Word::Value(*value);
            }
            _ => {
                return Err(VerifyError::Misplaced {
                    value: *value,
                    position,
                });
            }
        }
    }
    Ok(())
}

/// Checks the frame at an interrupt point, after its write-back: every
/// physical register the frame still needs holds the
/// interpreter's value in its frame word -- or, at a trap, which writes
/// nothing back, in the machine register the metadata says --, and the
/// metadata names the point's chain of scopes, each with every one of its
/// registers among them there (`chain_at`).
fn interrupt(
    stopped: &Replay<'_>,
    graph: &Graph,
    block: BlockId,
    kind: PointKind,
    described: &InterruptPoint,
) -> Result<(), VerifyError> {
    let (scope, program_counter, resumes) = stopped_at(graph, block, kind)?;
    if usize::try_from(program_counter)
        .ok()
        .is_none_or(|index| index >= graph.scope(scope).dead.instruction_count())
    {
        return Err(VerifyError::Unaligned);
    }
    let dead_here = graph.dead_at(scope, program_counter);
    let elsewhere = described_chain(
        graph,
        described,
        (scope, program_counter, resumes),
        (&dead_here, callee_from(graph, block, kind)),
    )?;
    for register in 0..stopped.words.len() {
        let number = u16::try_from(register).expect("internal: a register number fits a u16");
        if dead_here.contains(number) {
            continue;
        }
        // A `Float64` the metadata places in its raw slot or a float
        // register is the interpreter's value there, and its frame word
        // holds nothing of it -- or, where the metadata says so, its shadow
        // or the mark; any other value it places in a machine register is
        // there.
        let value = stopped.interpreter[register];
        let in_slot = |slot: u16| {
            value.is_some_and(|value| graph.is_float(value))
                && stopped.raw.get(&slot) == value.as_ref()
        };
        let found = match elsewhere.get(&number) {
            None => stopped.in_sync(register),
            Some(Location::Register(held)) => stopped.left_in(*held, value),
            Some(Location::RawSlot(slot)) => in_slot(*slot),
            Some(Location::ShadowOrRawSlot(slot)) => {
                in_slot(*slot) && stopped.holds_shadow_or_mark(register)
            }
            Some(Location::FloatRegister(held)) => stopped.double_left_in(*held, value),
            Some(Location::ShadowOrFloatRegister(held)) => {
                stopped.double_left_in(*held, value) && stopped.holds_shadow_or_mark(register)
            }
            // A trap leaves the block's `nil` where it is, in the frame word
            // or in a machine register, which the exit writes over with the
            // block it makes.
            Some(Location::EliminatedBlock(_)) => {
                stopped.in_sync(register) || stopped.left_in_any(value)
            }
            Some(Location::FrameWord) => false,
        };
        if !found {
            return Err(VerifyError::NotWrittenBack {
                register: number,
                program_counter,
            });
        }
    }
    // A `Float64` the exit may box for a register -- one described by the
    // place of its double -- has no shadow in a register described by its
    // frame word or by the machine register that holds its `Float`: the
    // exit, which finds a shadow only among the registers the double's
    // place stands for, would make a second `Float` of a value the program
    // has seen one of (`r[vm.machine.float-shadow]`).
    let is_double = |register: u16| {
        matches!(
            elsewhere.get(&register),
            Some(
                Location::RawSlot(_)
                    | Location::ShadowOrRawSlot(_)
                    | Location::FloatRegister(_)
                    | Location::ShadowOrFloatRegister(_)
            )
        )
    };
    for register in elsewhere.keys().filter(|register| is_double(**register)) {
        let Some(value) = stopped.interpreter[usize::from(*register)] else {
            continue;
        };
        let shadowed = (0..stopped.words.len()).any(|other| {
            let number = u16::try_from(other).expect("internal: a register number fits a u16");
            !dead_here.contains(number)
                && !is_double(number)
                && stopped.interpreter[other].is_some_and(|held| stopped.same_word(held, value))
        });
        if shadowed {
            return Err(VerifyError::NotWrittenBack {
                register: *register,
                program_counter,
            });
        }
    }
    // An inlined scope's current class is the exit's to write, but at its
    // frame node the template reads it from the frame: there it is bound
    // to the class computed before the node and written back.
    if matches!(kind, PointKind::Frame { .. }) && scope != ScopeId::ROOT {
        let class = graph
            .scope(scope)
            .header_register(super::graph::HeaderBinding::CurrentClass);
        let index = usize::from(class);
        if stopped.interpreter.get(index).copied().flatten().is_none() || !stopped.in_sync(index) {
            return Err(VerifyError::NotWrittenBack {
                register: class,
                program_counter,
            });
        }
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
                // lay over it meanwhile may have written it too.
                let mut standing = NotedScopes::new();
                let mut next = Some(graph.block(successor).scope);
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
/// chain, or none.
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
                self.retaining == Some(depth),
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
/// the interrupt point `described` after its write-back, read back as an
/// exit and the collector will read it, by what the bodies' own code says
/// (`BodyEvidence`) and by nothing the description was written from: for
/// each `Way` the point has, the chain of scopes; every register the frame
/// needs that way whichever blocks it made and no other, each in a place
/// that holds the interpreter's value; apart from them those a scope needs
/// only where it made a block naming its registers by reference, with the
/// word that says so, which every way there must have written (`noted`);
/// each block's closure; the blocks the compile eliminated, each over
/// places that hold what it copied; and the maps, the tagged words among
/// all of them and those of the body's own header. A graph made by hand,
/// whose scopes come of no body, has nothing to be held to.
fn description(
    stopped: &Replay<'_>,
    graph: &Graph,
    described: &InterruptPoint,
    result: Option<ResultKind>,
    (descriptions, number): (&PointDescriptions, usize),
    noted: &NotedScopes,
) -> Result<(), VerifyError> {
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
    // Which instructions call is `SnapshotInstruction::callee`'s to say,
    // held to the calls the code makes (`Descriptions::of_code`).
    let result = result.map(|_| evidence[0].written(program_counter).map(ResultKind::Tagged));
    for (way, result) in [
        (Way::Again, Some(Some(ResultKind::None))),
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
            .header_words(graph.reifying)
            .into_iter()
            .map(|register| DescribedPlace::Tagged(FrameSlot(register)))
            .collect();
        let mut only_retained = Vec::new();
        let mut end = graph.scope(innermost.scope).top();
        let mut end_with_arguments = end;
        for (depth, (scope, here)) in point.scopes.iter().zip(&described.scopes).enumerate() {
            let owner = graph.scope(here.scope);
            let kept = base.kept(depth, end);
            let guard = owner
                .addresses_own_slots
                .then(|| owner.offset + Heap::own_slot_registers(owner.argument_count).0);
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
                || !runs_its_block(stopped, graph, point, scope.runs, (here, evidence[depth]))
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
                if !holds(stopped, graph, point, place, (physical, block)) {
                    return disagrees;
                }
                always.push(place);
            }
            always.extend(scope.runs);
            let made_as_written = owner
                .makes
                .iter()
                .all(|made| evidence[depth].makes(&made.copied, made.retains));
            let makes_own = graph.retaining && here.scope == ScopeId::ROOT;
            if makes_own && !evidence[depth].makes_retaining_block() {
                return disagrees;
            }
            let run_decides = owner.makes.iter().any(|made| made.retains) || makes_own;
            if !made_as_written || scope.retained.is_some() != run_decides {
                return disagrees;
            }
            if let Some(retained) = &scope.retained {
                let divorce = Heap::machine_divorce(owner.argument_count);
                let kept: Vec<u16> = needs(Some(depth))
                    .kept(depth, end_with_arguments)
                    .into_iter()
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
                    || retained.noted.slot.0 != owner.offset + divorce.flags_register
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
                    if !holds(stopped, graph, point, *place, (physical, block)) {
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
            if !describes_its_block(stopped, graph, point, object, described) {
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
    graph: &Graph,
    point: &Point,
    object: &VirtualObject,
    described: &InterruptPoint,
) -> bool {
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
                    named == register && holds(stopped, graph, point, *place, (physical, block))
                })
    })
}

/// Whether `runs` is the closure of the scope `here`, whose body says
/// `evidence`: the block the compile eliminated that it runs, among the
/// point's objects, or for another block's the word its call wrote it
/// into, which the frame still holds; nothing for a body that is no block.
fn runs_its_block(
    stopped: &Replay<'_>,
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
                && stopped.in_sync(usize::from(slot.0))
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
        DescribedPlace::Tagged(slot)
        | DescribedPlace::ShadowOrRaw { tagged: slot, .. }
        | DescribedPlace::ShadowOrFloatRegister { tagged: slot, .. } => Some(slot),
        _ => None,
    }
}

/// Whether `place` holds what the interpreter's frame would in the
/// physical register `register`, which holds the block `block` where the
/// compile eliminated one there. No place is a constant or in a machine
/// register: the point has written them back.
fn holds(
    stopped: &Replay<'_>,
    graph: &Graph,
    point: &Point,
    place: DescribedPlace,
    (register, block): (u16, Option<EliminatedId>),
) -> bool {
    let index = usize::from(register);
    let raw_holds = |raw: RawSlot| {
        stopped.interpreter[index]
            .is_some_and(|value| graph.is_float(value) && stopped.raw.get(&raw.0) == Some(&value))
    };
    // Where the replay knows the value the register is bound to, it says
    // itself whether that is a block no code makes, and which. It knows
    // neither a phi's, which may be any of its inputs, nor one read from
    // the frame, whose word is `nil` where such a block lies.
    let known = stopped.interpreter[index]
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
    // Said to be in the place of its double alone, a value whose shadow the
    // frame word may hold would be boxed a second time
    // (`r[vm.machine.float-shadow]`); but for a constant, whose tagged word
    // is an immediate and no object, so that tagging it again makes the
    // same word.
    let value = stopped.interpreter[index];
    let no_shadow = || {
        value.is_some_and(|value| {
            matches!(graph.defining_node(value), Some(Node::FloatConstant { .. }))
        }) || stopped.words[index] == Word::Mark
            || !stopped.holds_shadow_or_mark(index)
    };
    match (place, block) {
        (DescribedPlace::Virtual(number), Some(block)) => point
            .objects
            .get(usize::from(number))
            .is_some_and(|object| is_block(graph, object, block)),
        (_, Some(_)) => false,
        (DescribedPlace::Tagged(slot), None) => slot.0 == register && stopped.in_sync(index),
        (DescribedPlace::Raw(raw), None) => raw_holds(raw) && no_shadow(),
        (DescribedPlace::FloatRegister(held), None) => {
            stopped.double_left_in(FloatRegister(held), value) && no_shadow()
        }
        (DescribedPlace::ShadowOrRaw { tagged, raw }, None) => {
            tagged.0 == register && stopped.holds_shadow_or_mark(index) && raw_holds(raw)
        }
        (
            DescribedPlace::ShadowOrFloatRegister {
                tagged,
                register: held,
            },
            None,
        ) => {
            tagged.0 == register
                && stopped.holds_shadow_or_mark(index)
                && stopped.double_left_in(FloatRegister(held), value)
        }
        (DescribedPlace::Register(held), None) => stopped.left_in(Register(held), value),
        (DescribedPlace::Constant(_) | DescribedPlace::Virtual(_), None) => false,
    }
}

/// Where a frame stopped at an interrupt point stands, found from the
/// graph's blocks and nodes alone, apart from the metadata's own reading
/// (`point_of`): the scope of the point's block -- the frame laid there --
/// at the frame node's or the trap's instruction, or, for a poll, at the
/// loop head's, which is the send its scope is inlined at in that block's
/// scope where the head begins an inlined scope.
fn stopped_at(
    graph: &Graph,
    block: BlockId,
    kind: PointKind,
) -> Result<(ScopeId, u32, Resumes), VerifyError> {
    let here = graph.block(block);
    match kind {
        PointKind::Frame { node } => match &here.nodes[node] {
            Node::Frame {
                program_counter,
                instruction,
                ..
            } => Ok((
                here.scope,
                *program_counter,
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
            let (mut scope, mut program_counter) = (head.scope, head.program_counter);
            while scope != here.scope {
                let (sender, call) = graph.scope(scope).parent.ok_or(VerifyError::Unaligned)?;
                scope = sender;
                program_counter = call;
            }
            Ok((scope, program_counter, Resumes::Reexecute))
        }
        PointKind::Trap { node: Some(node) } => here.nodes[node]
            .trap()
            .map(|program_counter| (here.scope, program_counter, Resumes::Reexecute))
            .ok_or(VerifyError::Unaligned),
        PointKind::Trap { node: None } => graph
            .end_trap(block)
            .map(|program_counter| (here.scope, program_counter, Resumes::Reexecute))
            .ok_or(VerifyError::Unaligned),
    }
}

/// Checks that `described` names the chain of scopes a frame stopped at
/// `stopped` stands in, innermost first, each delivering at the send its
/// inner scope is inlined at, and among each scope's locations every
/// register of its own that `dead_here` leaves, and no other; and answers
/// where those are that it places elsewhere than in their frame words,
/// a block the exit makes among them, which `interrupt` holds to the
/// replay.
fn described_chain(
    graph: &Graph,
    described: &InterruptPoint,
    stopped: (ScopeId, u32, Resumes),
    (dead_here, mut callee_from): (&SortedRanges, Option<u16>),
) -> Result<HashMap<u16, Location>, VerifyError> {
    let (_, program_counter, _) = stopped;
    let mut elsewhere = HashMap::new();
    let disagrees = VerifyError::MetadataDisagrees { program_counter };
    let mut expected = Some(stopped);
    let mut end = graph.scope(stopped.0).top();
    for scope in &described.scopes {
        let Some((id, counter, resumes)) = expected else {
            return Err(disagrees);
        };
        let owner = graph.scope(id);
        if scope.scope != id
            || scope.code_id != owner.code_id
            || scope.program_counter != counter
            || scope.resumes != resumes
            || scope.offset != owner.offset
        {
            return Err(disagrees);
        }
        let mut listed = scope.locations.iter();
        for register in owner.offset..end {
            if dead_here.contains(register) {
                continue;
            }
            let own = register - owner.offset;
            let expected = location_of(owner, counter, own, callee_from);
            match listed.next() {
                Some((listed_own, location)) if *listed_own == own && *location == expected => {
                    if expected != Location::FrameWord {
                        elsewhere.insert(register, expected);
                    }
                }
                Some((listed_own, location))
                    if *listed_own == own
                        && expected == Location::FrameWord
                        && !matches!(location, Location::EliminatedBlock(_)) =>
                {
                    elsewhere.insert(register, *location);
                }
                _ => return Err(disagrees),
            }
        }
        if listed.next().is_some() {
            return Err(disagrees);
        }
        callee_from = None;
        end = owner.offset;
        expected = owner
            .parent
            .map(|(sender, call)| (sender, call, Resumes::Deliver));
    }
    if expected.is_some() {
        return Err(disagrees);
    }
    Ok(elsewhere)
}

/// Checks that control leaving `predecessor` in `replay`'s state brings
/// what `successor`'s entry assumes: each of its machine registers'
/// values -- a phi's input for the phi -- and each register's binding,
/// held in its frame word wherever the entry says so, or where it forgets
/// it, unless the frame no longer needs the register there.
fn enters(
    replay: &Replay<'_>,
    graph: &Graph,
    allocation: &Allocation,
    (predecessor, successor): (BlockId, BlockId),
) -> Result<(), VerifyError> {
    let disagrees = VerifyError::EdgeDisagrees {
        predecessor,
        successor,
    };
    let Some(entry) = &allocation.entries[successor.index()] else {
        return Err(disagrees);
    };
    let block = graph.block(successor);
    let Some(way) = block
        .predecessors
        .iter()
        .position(|each| *each == predecessor)
    else {
        return Err(disagrees);
    };
    let brought = |value: ValueId| {
        block
            .phis
            .iter()
            .find(|phi| phi.value == value)
            .map_or(value, |phi| phi.inputs[way])
    };
    for (register, value) in &entry.machine {
        if replay.machine.get(&Spot::Machine(*register)) != Some(&brought(*value)) {
            return Err(disagrees);
        }
    }
    for (register, value) in &entry.floats {
        if replay.floats.get(register) != Some(&brought(*value)) {
            return Err(disagrees);
        }
    }
    for value in &entry.in_slot {
        let Some(slot) = allocation.raw_slot_of[value.index()] else {
            return Err(disagrees);
        };
        if replay.raw.get(&slot) != Some(&brought(*value)) {
            return Err(disagrees);
        }
    }
    let dead_there = graph.dead_at_top(successor);
    for (register, assumed) in entry.bindings.iter().enumerate() {
        let phi = block
            .phis
            .iter()
            .find(|phi| usize::from(phi.register) == register);
        match (phi, assumed.value) {
            (Some(phi), Some(value)) if value == phi.value => {
                if replay.interpreter[register] != Some(brought(value)) {
                    return Err(disagrees);
                }
            }
            (Some(_), _) => return Err(disagrees),
            (None, Some(value)) => {
                if replay.interpreter[register] != Some(value) {
                    return Err(disagrees);
                }
            }
            (None, None) => {}
        }
        // The interpreter's word of a register dead there is what no
        // one reads, whatever it holds.
        let dead_word = u16::try_from(register).is_ok_and(|number| dead_there.contains(number));
        let unread = dead_word && assumed.value.is_none();
        if assumed.clean && !unread && !replay.in_sync(register) {
            return Err(disagrees);
        }
        if assumed.shadow_or_mark && !unread && !replay.holds_shadow_or_mark(register) {
            return Err(disagrees);
        }
        if !assumed.clean && assumed.value.is_none() && !dead_word {
            return Err(disagrees);
        }
    }
    Ok(())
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
    let (point, dirty) = metadata
        .points
        .iter()
        .zip(&allocation.dirty_at)
        .find(|(_, dirty)| dirty.kind == PointKind::Poll)
        .expect("the body loops");
    let head = poll_target(graph, dirty.block).expect("a poll's block jumps to a head");
    let reads = ReadsOn::of_graph(graph);
    let mut restores =
        head_restores(graph, allocation, point, head, &reads).expect("a frame enters");
    change(&mut restores);
    replay_head_entry(&reads, allocation, point, &restores, head)
}

#[cfg(test)]
pub(crate) fn replay_with_leaf_calls(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    leaf_calls: &[u32],
) -> Result<(), VerifyError> {
    let lives = intervals_knowing(graph, &allocation.positions.order);
    replay(graph, allocation, metadata, &lives, leaf_calls)
}

/// For each loop's head of `metadata`'s polls whose code goes on with a
/// `Float64` it never reads, bound to registers two activations of the chain
/// keep for a block alone and to none the frame needs, whether a frame may
/// enter there.
#[cfg(test)]
pub(crate) fn entries_where_two_scopes_retain_a_float(
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
) -> Vec<bool> {
    let reads = ReadsOn::of_graph(graph);
    let mut entries = Vec::new();
    for (point, dirty) in metadata.points.iter().zip(&allocation.dirty_at) {
        if dirty.kind != PointKind::Poll {
            continue;
        }
        let head = poll_target(graph, dirty.block).expect("a poll's block jumps to a head");
        let retained = retained_at(graph, point);
        let held = held_at(graph, point);
        let values = values_at_head(graph, allocation, head).unwrap_or_default();
        let held_by_two = values.iter().any(|each| {
            let keepers: Vec<_> = each
                .bound
                .iter()
                .map(|register| retained.iter().find(|(kept, _)| kept == register))
                .collect();
            graph.is_float(each.value)
                && !each.bound.iter().any(|register| held.contains(register))
                && keepers.iter().all(Option::is_some)
                && keepers.windows(2).any(|pair| {
                    pair[0].map(|(_, keeper)| keeper) != pair[1].map(|(_, keeper)| keeper)
                })
                && !read_from(&reads, each.value, head)
        });
        if held_by_two {
            entries.push(head_restores(graph, allocation, point, head, &reads).is_some());
        }
    }
    entries
}
