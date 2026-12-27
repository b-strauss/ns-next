//! Optimized code from the graph and its allocation
//! (`docs/design/execution.md`, "One tier, an SSA graph, the macro
//! assembler"): the baseline's prologue, then each block in the
//! allocation's order -- its moves, its simple nodes on the registers the
//! allocation chose, and each frame node, after the write-back of every
//! value its frame word does not hold yet, by the very template function
//! the baseline's arm for its instruction calls (`baseline::lower`). So at
//! every interrupt point the description says where each value of the
//! interpreter's frame is (`description`), and a frame that leaves
//! optimized code there, rebuilt from it, goes on in baseline code or the
//! interpreter at its program counter.
//!
//! An inlined scope lies in the physical frame where the interpreter would
//! push its activation (`docs/design/execution.md`, "Inlining"): around
//! its frame nodes the frame register moves to the scope's register 0
//! (`MacroAssembler::shift_frame`), and the template runs there with the
//! scope's facts (`BodyAssembler::enter_scope`), so that it is the
//! template the scope's own baseline code runs. Every simple node, move
//! and write-back addresses the physical frame wherever the frame register
//! stands; every block is entered with it at the physical register 0, and
//! every way out of optimized code -- an exit, a trap, a poll's -- moves it
//! back there from where the code before it left it, for the exit stub and
//! the exit's walk know a frame by its register 0. Every address
//! inside the code that a leaf or an exit is handed, and every return
//! address of its calls, is recorded with its interrupt point
//! (`MacroAssembler::set_site`), so that whoever is handed it finds what
//! the frame is there (`description`, `jit::OptimizedMetadata`); one no
//! point describes fails the compile (`macro_assembler::Site`).
//!
//! A guard that fails traps (`MacroAssembler::trap`), running its
//! instruction again in the interpreter: its way out, laid out after the
//! body (`emit_traps`), stores nothing, and neither does a guard that
//! holds, since the exit reads each value where the trap left it, in a
//! machine register or a frame word (`jit::materialize::rebuild`); a poll's
//! write-back lies on its way out alone. A send never executed traps
//! where it would be made. A value of a known kind (`ValueKind`) is tested
//! for nothing it is known to be.
//!
//! Between two frame nodes nothing is written into a register a value is
//! held in but that value's own: a simple node computes in the registers
//! no value is allocated to (`Roles::integer_temporaries`) and takes each
//! through `MacroAssembler::temporary`, which a debug build checks against
//! the registers `hold_values` names; a float operation computes in the
//! float scratch registers besides, which hold no value across a node.

use std::collections::HashMap;

use ns_assembler::{Condition, FloatRegister, Label, Memory, Register, Width};

use super::allocate::{Allocation, DirtyPoint, Location, Move, PointKind, RawSpot, Spot};
use super::description::Descriptions;
use super::graph::{
    BlockId, ClassStart, End, EnteredLevel, Graph, IndexedKind, LoadKind, Node, ScopeId, SizedKind,
    ValueId, ValueKind,
};
use super::liveness::poll_target;
use super::metadata::{Metadata, PollSource};
use super::snapshot::{Snapshot, SnapshotInstruction};
use crate::heap::{CodeId, Heap, Immediate};
use crate::interpreter::inline_cache::FeedbackBase;
use crate::jit::FrameLayout;
use crate::jit::baseline::{BodyAssembler, Lowering, ScopeFacts, lower};
use crate::jit::float_operations::FloatOperation;
use crate::jit::floats::{self, Declines, FloatAnswer, FloatInput, FloatRegisters};
use crate::jit::macro_assembler::{KnownSmallIntegers, Site};
use crate::jit::site_places::SitePlace;
use crate::jit::stubs::ExitKind;
use crate::jit::{Refusal, closures, sends};

/// A body's optimized code, as `optimizing::compile` answers it for the
/// JIT to install beside the body's baseline code.
pub(crate) struct OptimizedBody {
    pub(crate) code: ns_assembler::Assembled,
    /// Each send's call's return address, a label bound right after the
    /// call, and the send's program counter in its own scope, as
    /// `call_send` records them.
    pub(crate) returns: Vec<(Label, u32)>,
    /// The offsets in the code of its first data word and of the byte past
    /// its last, if it has any (`baseline::BaselineBody::words`).
    pub(crate) words: Option<std::ops::Range<u32>>,
    /// The places of the code that name its feedback sites, the body's own
    /// and those of the bodies it inlines
    /// (`macro_assembler::Finished::site_places`).
    pub(crate) site_places: Vec<SitePlace>,
    /// The offset past the code's last instruction
    /// (`macro_assembler::Finished::instructions_end`).
    pub(crate) instructions_end: u32,
    /// Whether the code may make its own frame's object
    /// (`graph::Graph::reifying`), and whether a frame that keeps its
    /// registers for a block made outside the code may go on in it
    /// (`graph::Graph::takes_kept_blocks`).
    pub(crate) reifies: bool,
    pub(crate) takes_kept_blocks: bool,
    /// The interrupt points: the install keeps them for code with one the
    /// exit's walk writes more than the frame's header at
    /// (`InterruptPoint::needs_a_walk`, `jit::materialize`).
    pub(crate) metadata: Metadata,
    /// What the code's frame is at every address of `sites`.
    pub(crate) descriptions: Descriptions,
    /// Every address inside the code that a leaf or an exit is handed for
    /// an interrupt point, and every return address of a call: its offset
    /// in the code and the index of its point in `metadata`, or one past
    /// the last for the exit at the code's entry
    /// (`MacroAssembler::count_down_at_entry`), where the frame is the
    /// interpreter's.
    pub(crate) sites: Vec<(u32, u32)>,
    /// Each scope's body and the feedback base its sends' cells are found
    /// from, by its `ScopeId`, the body's own first; `None` for a scope
    /// the plan made that the graph lays out no code for, which is no
    /// scope of the copy's (`optimizing::laid_out_scopes`).
    pub(crate) scopes: Vec<Option<LaidOutScope>>,
    /// Every block the compile eliminated, by its `EliminatedId`: what the
    /// exit that finds it live makes it from (`jit::materialize`).
    pub(crate) eliminated: Vec<EliminatedBlock>,
    /// The most scopes inlined into one another below the body's own
    /// (`plan::InliningPlan`).
    pub(crate) deepest_chain: u16,
    /// Where the frame's raw area lies and how far the frame reaches with it
    /// and every scope inlined into it (`r[vm.machine.raw-area]`).
    pub(crate) layout: FrameLayout,
    /// What the code relied on beyond its own body, which the install
    /// records as the copy's dependencies (`jit::CopyDependencies`).
    pub(crate) relied_on: ReliedOn,
    /// The offset in the code where the run loop's push enters, past the
    /// prologue a compiled call enters at: the body's first block.
    pub(crate) push_entry: u32,
    /// Each back edge's poll a frame goes back into the code at once the
    /// safepoint its exit stopped at is served.
    pub(crate) polls: Vec<PollEntry>,
    /// Each exit of the code a frame may stand at while a collection runs,
    /// in the order of their addresses: every poll's and every full eden's.
    pub(crate) stands: Vec<StandingExit>,
    /// The arms of every type-case the code tests, which `--jit-statistics`
    /// counts (`jit::JitStatistics::type_case_arms`).
    pub(crate) type_case_arms: u32,
    /// The sites the code lays out as their arms (`graph::Graph::inlined_sites`).
    pub(crate) inlined_sites: u32,
    /// What each call or jump out of the code reaches, by its offset
    /// (`MacroAssembler::annotate`); empty unless the code was assembled
    /// annotating, for a listing of it.
    pub(crate) annotations: Vec<(u32, crate::trace_events::Annotation)>,
    /// Where the code's scope or program counter changes, and where code
    /// out of the straight line starts, by offset, ascending from the
    /// code's first byte, each scope numbered as a listing numbers the
    /// scopes the copy laid out (`optimizing::PlannedScope`); empty unless
    /// the code was assembled annotating.
    pub(crate) positions: Vec<(u32, crate::trace_events::Position)>,
    /// The `SmallInteger` tag tests the code holds, which the tests count.
    #[cfg(test)]
    pub(crate) small_integer_tag_tests: usize,
}

/// A back edge's poll a frame of the code goes back in at once the
/// safepoint its exit stopped at is served (`jit::resumed_at_poll`,
/// `docs/design/execution.md`, "Between the tiers"): the offsets in the
/// code of the address its exit hands over, which names the poll, and of
/// its entry, and the index of its interrupt point. The entry restores
/// every value live there from the frame's words a collection at the
/// safepoint kept current (`metadata::poll_restores`), the frame register
/// at the physical frame's register 0, as the poll stood, and goes on
/// past the poll's test, so that a request standing still costs a turn
/// of the loop, never a turn without one. A frame that did not leave the
/// code there -- one in baseline code or the interpreter at the backward
/// jump to the poll's loop head -- enters at the same entry once it holds
/// `facts`, unless they refuse every such frame (`jit::switch_into_optimized`,
/// `metadata::entry_facts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PollEntry {
    pub(crate) exit: u32,
    pub(crate) entry: u32,
    pub(crate) point: u32,
    pub(crate) facts: std::rc::Rc<super::metadata::EntryFacts>,
    /// Whether the entry writes a value back into a frame word the
    /// collector's pre-pass may have dropped, which the tests read.
    #[cfg(test)]
    pub(crate) rewrites_lost_words: bool,
    /// The frame words the entry loads values into machine registers
    /// from, which the tests read before and after the safepoint.
    #[cfg(test)]
    pub(crate) machine_sources: Vec<u16>,
}

/// An exit a frame of the code may stand at while a collection runs
/// (`jit::standing`), by offsets in the code: the address the exit hands
/// over, and where the frame goes on in the code once every register holds
/// what it held -- past the poll's test, or at the node that found eden
/// full, which runs again, having written nothing. What it goes on reading
/// lies in the words its description lists and in these beside them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StandingExit {
    pub(crate) exit: u32,
    pub(crate) resume: u32,
    /// The machine registers that hold a tagged word, a bit a register's
    /// number.
    pub(crate) registers: u32,
    /// The tagged words no description lists: frame words, numbered as
    /// registers of the physical frame, the raw area's among them, which
    /// lie past every register.
    pub(crate) words: Box<[u32]>,
    /// The registers of the physical frame whose values the exit left in
    /// machine registers, ascending (`StandingValues::unwritten`).
    #[cfg(debug_assertions)]
    pub(crate) unwritten: Box<[u16]>,
}

/// A `StandingExit` as the emitter lays it out, before the code's offsets
/// are known.
pub(crate) struct EmittedStandingExit {
    pub(crate) exit: Label,
    pub(crate) resume: Label,
    /// Its interrupt point, and its position, at which the allocation
    /// recorded what the code goes on reading (`Allocation::standing_at`).
    pub(crate) point: usize,
    pub(crate) position: u32,
}

/// A `PollEntry` as the emitter lays it out, before the code's offsets are
/// known.
pub(crate) struct EmittedPoll {
    pub(crate) exit: Label,
    pub(crate) entry: Label,
    pub(crate) point: u32,
    /// Its position, at which the allocation recorded what is live there
    /// (`Allocation::poll_values`).
    pub(crate) position: u32,
    #[cfg(test)]
    pub(crate) rewrites_lost_words: bool,
    #[cfg(test)]
    pub(crate) machine_sources: Vec<u16>,
}

/// A scope the copy laid out code for: its body, the feedback base its
/// sends' cells are found from, and for a block's scope the block the
/// compile eliminated whose `value` it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LaidOutScope {
    pub(crate) code_id: CodeId,
    pub(crate) feedback_base: FeedbackBase,
    pub(crate) block: Option<super::plan::EliminatedId>,
    /// Where its register 0 lies in the physical frame.
    pub(crate) offset: u16,
    /// How its current class is found, which the exit's walk writes
    /// (`graph::GraphScope::class`); `None` for the root.
    pub(crate) class: Option<super::graph::ClassRecipe>,
}

/// A block the compile eliminated: its body, and the scope whose
/// `MakeClosure` it is -- the frame it captures. Where the values it
/// copied lie is each point's to say (`description::VirtualObject`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EliminatedBlock {
    pub(crate) code_id: CodeId,
    pub(crate) home: ScopeId,
}

/// What optimized code relied on beyond its own body and its key: what an
/// edit or a full collection can change under it
/// (`docs/design/execution.md`, "Invalidation").
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ReliedOn {
    /// The guards its type-cases test their arms by, each once.
    pub(crate) guards: Vec<crate::mixin::DispatchId>,
    /// The applications its inlined scopes were compiled for, each once:
    /// each scope's receiver's and the one it is entered at, whose lookup
    /// found the callee, whose layout its slot reads and whose outer
    /// structure its lexical sends walk; and the one each arm always
    /// inlined was decided for, whose layout an accessor's field is.
    pub(crate) applications: Vec<crate::heap::ApplicationIndex>,
    /// Each inlined body, a method's or a block's, in the order of its
    /// scopes, then each eliminated block's, whose closure an exit makes,
    /// each once.
    pub(crate) bodies: Vec<CodeId>,
}

/// One scope of the graph as the emitter lowers it: the snapshot of its
/// body, whose sites name its traps', the facts its templates read, and
/// the physical register its register 0 lies at.
pub(crate) struct EmittedScope<'tree> {
    pub(crate) snapshot: &'tree Snapshot,
    pub(crate) facts: ScopeFacts,
    pub(crate) offset: u16,
}

/// Emits the optimized code of the graph `graph` over `scopes` -- the
/// body's own first -- allocated as `allocation` says and described by
/// `metadata`, into `body`, which `BodyAssembler::for_optimized` made;
/// answers the label the run loop's push enters at, past the prologue,
/// each poll a frame goes back in at and, when `body` annotates, the
/// code's positions.
pub(in crate::jit) fn emit(
    scopes: &[EmittedScope<'_>],
    graph: &Graph,
    allocation: &Allocation,
    metadata: &Metadata,
    body: &mut BodyAssembler,
) -> Result<Emitted, Refusal> {
    let root = scopes
        .first()
        .expect("internal: a compile has the body's own scope");
    let order = &allocation.positions.order;
    let first = *order.first().expect("internal: a graph has an entry block");
    let first_program_counter = graph.block(first).program_counter;
    #[cfg(test)]
    if body.macro_assembler.fills_unlisted_words() {
        let words = super::metadata::unlisted_header_words(graph, metadata, body.role);
        let count = crate::jit::inlining_tests::count_of_fills(body.role, graph.reifying);
        body.macro_assembler
            .set_unlisted_words(Some((words, Some(count))));
    }
    let mut positions = body.macro_assembler.is_annotating().then(|| Positions {
        recorded: Vec::new(),
    });
    // The prologue is the way into the body's first instruction.
    if let Some(positions) = positions.as_mut() {
        positions.record(body, Some((ScopeId::ROOT, first_program_counter)));
    }
    // A verified entry goes on past the body's run of `CheckAppliedClause`
    // where nothing the allocation moves lies between the entry block's
    // top and the run's end, so that the frame and the registers are
    // there what the run leaves them; elsewhere it runs the checks.
    let past_checks =
        clause_checks_end(graph, allocation, first, root.snapshot.facts.clause_checks)
            .map(|last| (last, body.macro_assembler.assembler().label()));
    sends::prologue(
        body,
        &root.snapshot.facts,
        past_checks.map(|(_, label)| label),
        root.snapshot
            .customization
            .map(|customization| customization.entered_level),
    );
    let mut emitter = Emitter {
        past_checks: past_checks.map(|(last, label)| (first, last, label)),
        positions,
        graph,
        allocation,
        metadata,
        scopes,
        labels: graph
            .blocks
            .iter()
            .map(|_| body.macro_assembler.assembler().label())
            .collect(),
        points: allocation
            .dirty_at
            .iter()
            .enumerate()
            .map(|(index, point)| (point.position, (index, point)))
            .collect(),
        polls: Vec::new(),
        poll_entries: Vec::new(),
        stands: Vec::new(),
        traps: Vec::new(),
        mixed_paths: Vec::new(),
        trampolines: Vec::new(),
        #[cfg(debug_assertions)]
        held: allocation.held_registers(),
    };
    // The push enters here, past the prologue, which falls through, and
    // before the first block, whose own label a back edge may jump to with
    // values in registers: the entry's countdown, if any, sees the frame
    // as the interpreter left it.
    let push_entry = body.macro_assembler.assembler().label();
    body.macro_assembler.assembler().bind(push_entry);
    // The prologue of a copy that reifies nothing writes no flags word in a
    // build without debug assertions; that of one that may reify its frame
    // writes it, retaining none, as the push does.
    if graph.scope(ScopeId::ROOT).notes_retained() && !body.reifies {
        emitter.note_retained(body, ScopeId::ROOT, false);
    }
    body.program_counter = first_program_counter;
    body.macro_assembler
        .set_program_counter(first_program_counter);
    body.macro_assembler
        .set_site(Emitter::site_of(metadata.points.len()));
    body.macro_assembler
        .count_down_at_entry(first_program_counter);
    body.macro_assembler.set_site(Site::Undescribed);
    for (index, block) in order.iter().enumerate() {
        emitter.block(body, *block, order.get(index + 1).copied());
    }
    emitter.emit_polls(body);
    emitter.emit_mixed_paths(body);
    emitter.emit_traps(body);
    emitter.emit_trampolines(body);
    body.macro_assembler.set_site(Site::Unrecorded);
    body.macro_assembler.hold_values(&[], &[]);
    Ok(Emitted {
        push_entry,
        polls: emitter.poll_entries,
        stands: emitter.stands,
        positions: emitter
            .positions
            .map_or_else(Vec::new, |positions| positions.recorded),
    })
}

/// The index of the last of the `count` nodes of the root's run of
/// `CheckAppliedClause` that the entry block `entry` opens with, where the
/// allocation makes no move and writes no value back into the frame from
/// the block's top to the run's end: a jump from the prologue there finds
/// the frame and the registers as the run leaves them, where a skipped
/// write-back would leave a frame word stale that every later frame node
/// takes as written. `None` for a body without the run, or one laid out
/// otherwise.
fn clause_checks_end(
    graph: &Graph,
    allocation: &Allocation,
    entry: BlockId,
    count: u32,
) -> Option<usize> {
    let count = usize::try_from(count).ok().filter(|count| *count > 0)?;
    let block = graph.block(entry);
    let positions = &allocation.positions;
    let opens_with_the_run = block.scope == ScopeId::ROOT
        && block.program_counter == 0
        && block.nodes.len() > count
        && block.nodes[..count]
            .iter()
            .enumerate()
            .all(|(index, node)| {
                matches!(
                    node,
                    Node::Frame {
                        scope: ScopeId::ROOT,
                        program_counter,
                        instruction: SnapshotInstruction::CheckAppliedClause { .. },
                        ..
                    } if usize::try_from(*program_counter).ok() == Some(index)
                )
            });
    let unmoved = positions.entry(entry)..=positions.node_use(entry, count - 1) + 1;
    let written_back = allocation.dirty_at.iter().any(|point| {
        unmoved.contains(&point.position)
            && !(point.stores.is_empty() && point.raw_stores.is_empty())
    });
    (opens_with_the_run
        && !written_back
        && unmoved
            .into_iter()
            .all(|position| allocation.moves_at(position).is_empty()))
    .then_some(count - 1)
}

/// The mark a frame word holds for a `Float64` that has no shadow yet
/// (`crate::heap::Word::NO_SHADOW_BITS`), as the immediate a store and a
/// compare take.
fn no_shadow_mark() -> i32 {
    i32::try_from(crate::heap::Word::NO_SHADOW_BITS)
        .expect("internal: the mark fits a sign-extended 32-bit immediate")
}

/// The instruction a node of a block of `scope` lowers, if it lowers one
/// of its own -- a fast path, an inlined callee's check, a frame node --
/// rather than a part of the instruction before it.
fn node_position(node: &Node, scope: ScopeId) -> Option<(ScopeId, u32)> {
    match node {
        Node::Frame {
            scope,
            program_counter,
            ..
        } => Some((*scope, *program_counter)),
        Node::IntegerBinary {
            program_counter, ..
        }
        | Node::FloatOperation {
            program_counter, ..
        }
        | Node::NewArray {
            program_counter, ..
        }
        | Node::IdentityCompare {
            program_counter, ..
        }
        | Node::IndexedLoad {
            program_counter, ..
        }
        | Node::IndexedSize {
            program_counter, ..
        }
        | Node::IndexedStore {
            program_counter, ..
        }
        | Node::TrapIfNil {
            program_counter, ..
        }
        | Node::FloatToTagged {
            program_counter, ..
        }
        | Node::FloatForBlocks {
            program_counter, ..
        }
        | Node::TaggedToFloat {
            program_counter, ..
        } => Some((scope, *program_counter)),
        Node::FrameRead { .. }
        | Node::Constant { .. }
        | Node::Receiver { .. }
        | Node::Copy { .. }
        | Node::OwnSlotLoad { .. }
        | Node::CurrentClass { .. }
        | Node::EnterOwnSlotLevel { .. }
        | Node::NoteRetained { .. }
        | Node::StoreProgramCounter { .. }
        | Node::Overlay { .. }
        | Node::FieldLoad { .. }
        | Node::FieldStore { .. }
        | Node::ClassOf { .. }
        | Node::BuiltinClass { .. }
        | Node::FloatConstant { .. }
        | Node::EliminatedBlock { .. } => None,
    }
}

/// The instruction a block of `scope`'s end lowers, if it lowers one of
/// its own: a conditional's test, a send's trap or type-case.
fn end_position(end: &End, scope: ScopeId) -> Option<(ScopeId, u32)> {
    match end {
        End::Branch {
            program_counter, ..
        }
        | End::Trap {
            program_counter, ..
        } => Some((scope, *program_counter)),
        End::TypeCase {
            program_counter,
            scope,
            ..
        } => Some((*scope, *program_counter)),
        End::Jump(_)
        | End::Return { .. }
        | End::ReturnUnlessNil { .. }
        | End::Frame
        | End::FrameJump { .. } => None,
    }
}

/// The positions an annotating emitter records: a label bound wherever
/// the code's position changes, so that a listing names the scope and
/// the instruction each stretch of code lowers. A label emits no byte.
struct Positions {
    recorded: Vec<(Label, EmittedPosition)>,
}

impl Positions {
    /// Records that the code emitted next lowers `position`, unless the
    /// code before it does too.
    fn record(&mut self, body: &mut BodyAssembler, position: EmittedPosition) {
        if self
            .recorded
            .last()
            .is_some_and(|(_, last)| *last == position)
        {
            return;
        }
        let label = body.macro_assembler.assembler().label();
        body.macro_assembler.assembler().bind(label);
        self.recorded.push((label, position));
    }
}

/// What `emit` answers beside the code: the label the run loop's push
/// enters at, past the prologue, each poll a frame goes back in at, and,
/// when annotating, the positions of the code (`EmittedPosition`).
pub(crate) struct Emitted {
    pub(crate) push_entry: Label,
    pub(crate) polls: Vec<EmittedPoll>,
    pub(crate) stands: Vec<EmittedStandingExit>,
    pub(crate) positions: Vec<(Label, EmittedPosition)>,
}

/// What the code from a label on lowers, for a listing: the instruction
/// at a program counter of a scope, numbered as the graph numbers it, or
/// `None` for code out of the straight line.
pub(crate) type EmittedPosition = Option<(ScopeId, u32)>;

/// A back edge's poll, out of line: the label its test jumps to, the
/// stores it owes the frame there, its interrupt point, whose innermost
/// scope it exits in, at the loop head's program counter, its position,
/// and the label past its test, where a frame that goes back in at the
/// poll goes on.
struct Poll {
    label: Label,
    stores: Vec<(u16, Register)>,
    raw_stores: Vec<(FloatRegister, u16)>,
    point: usize,
    position: u32,
    resume: Label,
}

/// A `SmallInteger` fast path's mixed operation, out of line
/// (`Node::IntegerBinary`'s `mixed`): the label the fast path's failure
/// jumps to, the frame register's shift and the position there, the
/// operation and its operands' registers, the register its answer is
/// defined in, if any, the labels its declines jump to -- the fallback's,
/// or the trap's and, for a full eden, the exit that is no trap -- and
/// the label past the fast path, where it goes on.
struct MixedPath {
    label: Label,
    shift: i32,
    position: u32,
    operation: FloatOperation,
    receiver: Register,
    argument: Register,
    target: Option<Register>,
    declines: Declines,
    done: Label,
}

/// A guard's trap, or an allocation's exit for a full eden, out of line:
/// the label its failed test jumps to, the shift of the frame register
/// there, its interrupt point and position, the instruction it runs again
/// and which exit it is.
struct Trap {
    label: Label,
    shift: i32,
    point: usize,
    position: u32,
    scope: ScopeId,
    program_counter: u32,
    exit: TrapExit,
}

/// Which exit a `Trap` takes.
#[derive(Clone, Copy)]
enum TrapExit {
    /// The trap of a speculation resting on the site
    /// (`MacroAssembler::trap`), which the run loop counts against the
    /// copy.
    Speculation { site: u32 },
    /// An allocation that found eden full (`ExitKind::EdenFull`): no
    /// speculation failed, and nothing is counted against the copy. `again`
    /// is where its node begins, which a frame that stood there runs again.
    EdenFull { again: Label },
}

struct Emitter<'graph> {
    /// The code's positions, when a listing is printed (`Positions`).
    positions: Option<Positions>,
    /// Where a verified entry goes on past the root's run of
    /// `CheckAppliedClause`: after the node at the index of the block
    /// (`clause_checks_end`), whose label the prologue jumps to.
    past_checks: Option<(BlockId, usize, Label)>,
    graph: &'graph Graph,
    allocation: &'graph Allocation,
    metadata: &'graph Metadata,
    scopes: &'graph [EmittedScope<'graph>],
    /// Each block's label, by its index.
    labels: Vec<Label>,
    /// Each interrupt point's index and write-back, by its position.
    points: HashMap<u32, (usize, &'graph DirtyPoint)>,
    polls: Vec<Poll>,
    /// Each poll's exit and entry, once laid out (`emit_polls`).
    poll_entries: Vec<EmittedPoll>,
    stands: Vec<EmittedStandingExit>,
    traps: Vec<Trap>,
    mixed_paths: Vec<MixedPath>,
    /// The ways into a block from a template's jump made with the frame
    /// register at an inlined scope's register 0: the label the template
    /// jumps to, the shift there, and the block, entered with none.
    trampolines: Vec<(Label, i32, Label)>,
    /// The registers held at each position, which a debug build holds
    /// against a temporary (`hold`).
    #[cfg(debug_assertions)]
    held: super::allocate::HeldRegisters,
}

impl Emitter<'_> {
    /// Records, when annotating, that the code emitted next lowers
    /// `position` (`Positions::record`).
    fn record_position(&mut self, body: &mut BodyAssembler, position: EmittedPosition) {
        if let Some(positions) = self.positions.as_mut() {
            positions.record(body, position);
        }
    }

    /// The machine register `value` is in at `position`, which the
    /// allocation placed it in because the code there reads it there.
    fn register_of(&self, value: ValueId, position: u32) -> Register {
        match self.allocation.location_of(value, position) {
            Location::Register(register) => register,
            Location::FrameWord
            | Location::EliminatedBlock(_)
            | Location::FloatRegister(_)
            | Location::RawSlot(_)
            | Location::ShadowOrRawSlot(_)
            | Location::ShadowOrFloatRegister(_) => {
                panic!("internal: {value:?} is read in a register at {position}")
            }
        }
    }

    /// The physical registers of `reads`, a frame node's at `position`, whose
    /// values machine registers an operand may lie in hold there.
    fn operands_in_registers(
        &self,
        roles: crate::jit::macro_assembler::Roles,
        reads: &[(u16, ValueId)],
        position: u32,
    ) -> Vec<(u16, Register)> {
        reads
            .iter()
            .filter_map(|(register, value)| {
                let machine = self.allocation.register_holding(*value, position)?;
                #[cfg(debug_assertions)]
                debug_assert!(
                    self.held.held_at(position).contains(&machine),
                    "internal: a value a frame node reads is in the register it is said to be in"
                );
                roles.takes_operand(machine).then_some((*register, machine))
            })
            .collect()
    }

    /// The float register the `Float64` `value` is in at `position`, which
    /// the allocation placed it in because the code there reads it there.
    fn float_register_of(&self, value: ValueId, position: u32) -> FloatRegister {
        match self.allocation.location_of(value, position) {
            Location::FloatRegister(register) => register,
            _ => panic!("internal: {value:?} is read in a float register at {position}"),
        }
    }

    /// A float operation's operand at `position`: a `Float64`'s double in
    /// its float register, any other value's word in its register.
    fn float_input(&self, value: ValueId, position: u32) -> FloatInput {
        if self.graph.is_float(value) {
            FloatInput::Raw(self.float_register_of(value, position))
        } else {
            FloatInput::Tagged(self.register_of(value, position))
        }
    }

    /// Tells a debug build which registers hold values where the code
    /// emitted next runs, at `position`.
    fn hold(&self, body: &mut BodyAssembler, position: u32) {
        #[cfg(debug_assertions)]
        body.macro_assembler.hold_values(
            self.held.held_at(position),
            self.held.floats_held_at(position),
        );
        #[cfg(not(debug_assertions))]
        let _ = (body, position);
    }

    /// Tells a debug build, before a store's barrier, whose remembering
    /// leaf keeps only the survivors, that only the values living past the
    /// node at `use_position` are held: the allocation moved those into
    /// the survivors, and the node's operands dying there are read no more.
    fn hold_past_leaf_call(&self, body: &mut BodyAssembler, use_position: u32) {
        self.hold(body, use_position + 1);
    }

    /// The address of the element the one-based index in `index` names of
    /// the `Array` or `ByteArray` `object` names, as the row's stub finds
    /// it (`MacroAssembler::load_element_address`, `load_byte_address`),
    /// in the idioms' temporaries: a jump to `failed` for every receiver,
    /// index and bound the row's leaf decides otherwise. `object` and
    /// `index` are kept.
    fn indexed_address(
        body: &mut BodyAssembler,
        kind: IndexedKind,
        object: Register,
        index: Register,
        failed: Label,
    ) -> Register {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let (index_copy, address) = (
            macro_assembler.temporary(temporaries.right),
            macro_assembler.temporary(temporaries.remainder),
        );
        macro_assembler.move_register(index_copy, index);
        match kind {
            IndexedKind::Array => {
                macro_assembler.load_element_address(object, index_copy, address, failed);
            }
            IndexedKind::ByteArray => {
                let size = macro_assembler.temporary(temporaries.left);
                macro_assembler.load_byte_address(object, index_copy, address, size, failed);
            }
        }
        address
    }

    /// The `SmallInteger` code point the one-based `index` names of the
    /// String `object` names, in a temporary: jumps to `failed` where the
    /// row's leaf would not answer it, as `IndexedLoad` checks (`index` is
    /// copied first, and kept).
    fn code_point(
        body: &mut BodyAssembler,
        object: Register,
        index: Register,
        failed: Label,
    ) -> Register {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let (index_copy, address, code_point) = (
            macro_assembler.temporary(temporaries.right),
            macro_assembler.temporary(temporaries.remainder),
            macro_assembler.temporary(temporaries.left),
        );
        macro_assembler.move_register(index_copy, index);
        macro_assembler.load_code_point(object, index_copy, (address, code_point), failed);
        code_point
    }

    /// The scope `scope` names.
    fn scope(&self, scope: ScopeId) -> &EmittedScope<'_> {
        &self.scopes[scope.0 as usize]
    }

    /// The site the code of the interrupt point `point` records its
    /// addresses with: its index.
    fn site_of(point: usize) -> Site {
        Site::Point(
            u32::try_from(point).expect("internal: a body's points are numbered in 32 bits"),
        )
    }

    /// Moves the frame register to the physical register `offset`.
    fn shift_to(body: &mut BodyAssembler, offset: u16) {
        let shift = i32::from(offset) - body.macro_assembler.frame_shift();
        body.macro_assembler.shift_frame(shift);
    }

    fn block(&mut self, body: &mut BodyAssembler, block_id: BlockId, next: Option<BlockId>) {
        let graph = self.graph;
        let positions = &self.allocation.positions;
        let block = graph.block(block_id);
        body.macro_assembler
            .assembler()
            .bind(self.labels[block_id.index()]);
        // Every way into a block brings the frame register at the physical
        // register 0.
        body.macro_assembler.assume_frame_shift(0);
        self.record_position(body, Some((block.scope, block.program_counter)));
        // A debug build's refusal of a dead register names the instruction
        // being run: the block's first, then each frame node's.
        body.program_counter = block.program_counter;
        body.macro_assembler
            .set_program_counter(block.program_counter);
        self.moves(body, positions.entry(block_id));
        self.moves(body, positions.phi_definition(block_id));
        for (index, node) in block.nodes.iter().enumerate() {
            let use_position = positions.node_use(block_id, index);
            // The moves into a node's operands are its instruction's.
            if let Some(position) = node_position(node, block.scope) {
                self.record_position(body, Some(position));
            }
            self.hold(body, use_position);
            self.moves(body, use_position);
            self.node(body, block_id, index, node, use_position);
            self.moves(body, use_position + 1);
            if let Some((_, _, label)) = self
                .past_checks
                .filter(|(block, last, _)| *block == block_id && *last == index)
            {
                body.macro_assembler.assembler().bind(label);
            }
        }
        let end_use = positions.end_use(block_id);
        if let Some(position) = end_position(&block.end, block.scope) {
            self.record_position(body, Some(position));
        }
        self.hold(body, end_use);
        self.moves(body, end_use);
        self.end(body, block_id, next, end_use);
    }

    /// The moves the allocation makes at `position`, in order.
    fn moves(&self, body: &mut BodyAssembler, position: u32) {
        let macro_assembler = &mut body.macro_assembler;
        let scratch = macro_assembler.roles().idiom_scratch;
        for each in self.allocation.moves_at(position) {
            match *each {
                Move::Store { from, register, .. } => {
                    macro_assembler.store_physical_register(register, from);
                }
                // The frame word was written by this code, or is one the
                // interpreter reads there: never a dead register's, which
                // a debug build's check would refuse.
                Move::Load { register, into, .. } => {
                    macro_assembler.load_physical_register(into, register);
                }
                Move::Transfer { from, into, .. } => {
                    let spot = |spot: Spot| match spot {
                        Spot::Machine(register) => register,
                        Spot::Scratch => scratch,
                    };
                    let target = match into {
                        Spot::Machine(register) => register,
                        Spot::Scratch => macro_assembler.temporary(scratch),
                    };
                    macro_assembler.move_register(target, spot(from));
                }
                Move::StoreRaw { from, slot, .. } => macro_assembler.store_float(slot, from),
                Move::LoadRaw { slot, into, .. } => macro_assembler.load_float_raw(into, slot),
                // A slot's word goes through the first float scratch
                // register; the second holds a cycle's saved slot
                // (`RawSpot::Scratch`) while the cycle's copies are made.
                Move::CopyRaw { from, into, .. } => {
                    let [copied, saved, _] = macro_assembler.roles().float_scratch;
                    match (from, into) {
                        (RawSpot::Slot(from), RawSpot::Slot(into)) => {
                            macro_assembler.load_float_raw(copied, from);
                            macro_assembler.store_float(into, copied);
                        }
                        (RawSpot::Slot(from), RawSpot::Scratch) => {
                            macro_assembler.load_float_raw(saved, from);
                        }
                        (RawSpot::Scratch, RawSpot::Slot(into)) => {
                            macro_assembler.store_float(into, saved);
                        }
                        (RawSpot::Scratch, RawSpot::Scratch) => {
                            unreachable!("internal: a raw copy reads another place than it writes")
                        }
                    }
                }
                Move::StoreWordRaw { from, slot, .. } => macro_assembler.store_raw_word(slot, from),
                Move::LoadWordRaw { slot, into, .. } => macro_assembler.load_raw_word(into, slot),
                Move::TransferFloat { from, into, .. } => {
                    macro_assembler.move_float(into, from);
                }
                Move::Mark { register } => {
                    macro_assembler.store_physical_immediate(register, no_shadow_mark());
                }
                Move::CopyWord { from, into, .. } => {
                    let word = macro_assembler.temporary(scratch);
                    macro_assembler.load_physical_written_word(word, from);
                    macro_assembler.store_physical_register(into, word);
                }
            }
        }
    }

    fn node(
        &mut self,
        body: &mut BodyAssembler,
        block_id: BlockId,
        index: usize,
        node: &Node,
        use_position: u32,
    ) {
        let definition = use_position + 1;
        let defined_in = |value: ValueId| match self.allocation.location_of(value, definition) {
            Location::Register(register) => Some(register),
            Location::FrameWord
            | Location::EliminatedBlock(_)
            | Location::FloatRegister(_)
            | Location::RawSlot(_)
            | Location::ShadowOrRawSlot(_)
            | Location::ShadowOrFloatRegister(_) => None,
        };
        match node {
            // A read only a frame node takes is not loaded: the frame
            // word holds it.
            Node::FrameRead { register, value } => {
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler
                        .load_physical_register(target, *register);
                }
            }
            Node::Constant { value, word } => {
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler.load_immediate_word(target, *word);
                }
            }
            // The block is made by the exit that finds it live; until then
            // every frame word bound to it holds `nil`, a word the
            // collector may trace.
            Node::EliminatedBlock { value, .. } => {
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler
                        .load_immediate_word(target, Immediate::NIL.bits());
                }
            }
            // The body's own receiver: an inlined scope's is its header
            // binding's.
            Node::Receiver { value } => {
                if let Some(target) = defined_in(*value) {
                    let receiver = Heap::receiver_register(self.scopes[0].facts.argument_count);
                    body.macro_assembler.load_physical_header(target, receiver);
                }
            }
            // A binding, which the write-backs store.
            Node::Copy { .. } => {}
            Node::OwnSlotLoad {
                value,
                receiver,
                absolute_index,
            } => {
                let receiver = self.register_of(*receiver, use_position);
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler
                        .load_field(target, receiver, *absolute_index);
                }
            }
            Node::IntegerBinary {
                operation,
                program_counter,
                value,
                left,
                right,
                fallback,
                mixed,
                ..
            } => {
                // A known `SmallInteger` operand is not tested again, nor
                // the argument a unary row's operation, `abs`, has not.
                let known = KnownSmallIntegers {
                    left: self.graph.kind(*left) == ValueKind::SmallInteger,
                    right: right
                        .is_none_or(|right| self.graph.kind(right) == ValueKind::SmallInteger),
                };
                let (left, right) = (
                    self.register_of(*left, use_position),
                    right.map(|right| self.register_of(right, use_position)),
                );
                // The fast path's failure goes to its fallback, entered
                // with the frame register at the physical register 0, or
                // else to its trap; a mixed operation's box with eden
                // full to the fallback, or else to the exit that is no
                // trap, which shares the trap's interrupt point.
                let (fallback, eden_full) = match fallback {
                    Some(fallback) => {
                        Self::shift_to(body, 0);
                        let fallback = self.labels[fallback.index()];
                        (fallback, fallback)
                    }
                    None => {
                        let scope = self.graph.block(block_id).scope;
                        let trap = self.trap_out_of_line(
                            body,
                            use_position,
                            *program_counter,
                            scope,
                            None,
                        );
                        let eden_full = match mixed {
                            Some(mixed) if mixed.answers_float() => self.eden_full_out_of_line(
                                body,
                                use_position,
                                *program_counter,
                                scope,
                            ),
                            _ => trap,
                        };
                        (trap, eden_full)
                    }
                };
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                for register in [
                    temporaries.left,
                    temporaries.right,
                    temporaries.remainder,
                    temporaries.first_spare,
                    temporaries.second_spare,
                ] {
                    macro_assembler.temporary(register);
                }
                // The operands stay where they are, which the fallback's
                // block is entered with.
                macro_assembler.move_register(temporaries.left, left);
                if let Some(right) = right {
                    macro_assembler.move_register(temporaries.right, right);
                }
                // A mixed operation is tried out of line, so that two
                // `SmallInteger`s run what they run without one.
                let failed = match mixed {
                    Some(_) => macro_assembler.assembler().label(),
                    None => fallback,
                };
                let result = macro_assembler.small_integer_operation(
                    *operation,
                    temporaries,
                    known,
                    &mut |macro_assembler, condition| {
                        macro_assembler.assembler().jump_if(condition, failed);
                    },
                );
                let target = defined_in(*value);
                if let Some(target) = target {
                    macro_assembler.move_register(target, result);
                }
                if let Some(operation) = mixed {
                    let done = macro_assembler.assembler().label();
                    macro_assembler.assembler().bind(done);
                    self.mixed_paths.push(MixedPath {
                        label: failed,
                        shift: macro_assembler.frame_shift(),
                        position: use_position,
                        operation: *operation,
                        receiver: left,
                        argument: right.expect("internal: a mixed operation is a binary one's"),
                        target,
                        declines: Declines {
                            operand: fallback,
                            eden_full,
                        },
                        done,
                    });
                }
            }
            Node::FloatOperation {
                operation,
                program_counter,
                value,
                receiver,
                argument,
                ..
            } => {
                let receiver = self.float_input(*receiver, use_position);
                // A unary operation reads no argument: its operand is the
                // receiver's, which `floats::emit_with` never reads twice.
                let argument = argument.map_or(receiver, |argument| {
                    self.float_input(argument, use_position)
                });
                // A `Float` answer is a `Float64`, left raw in its float
                // register (`represent::choose_representations`).
                let answer = if self.graph.is_float(*value) {
                    match self.allocation.location_of(*value, definition) {
                        Location::FloatRegister(register) => Some(FloatAnswer::Raw(register)),
                        _ => None,
                    }
                } else {
                    defined_in(*value).map(FloatAnswer::Tagged)
                };
                // An operand's decline goes to the trap, a box with eden
                // full to the exit that is no trap. A raw answer is boxed
                // nowhere, so no exit for a full eden is laid out for it.
                let scope = self.graph.block(block_id).scope;
                let trap = self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let boxes =
                    operation.answers_float() && !matches!(answer, Some(FloatAnswer::Raw(_)));
                let eden_full = if boxes {
                    self.eden_full_out_of_line(body, use_position, *program_counter, scope)
                } else {
                    trap
                };
                let declines = Declines {
                    operand: trap,
                    eden_full,
                };
                Self::float_operation_with(
                    body,
                    *operation,
                    (receiver, argument),
                    answer,
                    declines,
                );
            }
            Node::NewArray {
                program_counter,
                value,
                class,
                size,
                ..
            } => {
                let (class, size) = (
                    self.register_of(*class, use_position),
                    self.register_of(*size, use_position),
                );
                let scope = self.graph.block(block_id).scope;
                let declined =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                if class == size {
                    // One value as both, `a new: a`: a class object is no
                    // `SmallInteger`, so the leaf decides, and the idiom,
                    // which reads its operands from distinct registers, is
                    // never laid out.
                    body.macro_assembler.assembler().jump(declined);
                } else {
                    // A full eden is no failed speculation: its exit is
                    // not the trap's, so that the copy stays entered.
                    let eden_full =
                        self.eden_full_out_of_line(body, use_position, *program_counter, scope);
                    Self::new_array(body, class, size, defined_in(*value), (declined, eden_full));
                }
            }
            // Its registers are the callee's: what the sender held there
            // is never stored.
            Node::Overlay { .. } => {}
            Node::EnterOwnSlotLevel { level } => {
                self.enter_own_slot_level(body, block_id, *level, use_position);
            }
            Node::NoteRetained { scope, retained } => {
                self.note_retained(body, *scope, *retained);
            }
            Node::StoreProgramCounter { program_counter } => {
                Self::store_program_counter(body, *program_counter);
            }
            Node::CurrentClass {
                value,
                from,
                start,
                steps,
            } => {
                let from = self.register_of(*from, use_position);
                self.current_class(body, defined_in(*value), from, *start, *steps);
            }
            Node::FieldLoad {
                value,
                object,
                field,
            } => {
                let object = self.register_of(*object, use_position);
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler.load_field(target, object, *field);
                }
            }
            Node::FieldStore {
                object,
                field,
                source,
            } => {
                let (object, source) = (
                    self.register_of(*object, use_position),
                    self.register_of(*source, use_position),
                );
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                let (holder, scratch) = (
                    macro_assembler.temporary(temporaries.left),
                    macro_assembler.temporary(temporaries.right),
                );
                macro_assembler.move_register(holder, object);
                self.hold_past_leaf_call(body, use_position);
                body.macro_assembler
                    .store_field_with_barrier(holder, *field, source, scratch);
            }
            Node::IdentityCompare {
                value,
                left,
                right,
                constant_receiver,
                program_counter,
            } => {
                let (left, right) = (
                    self.register_of(*left, use_position),
                    self.register_of(*right, use_position),
                );
                let scope = self.graph.block(block_id).scope;
                let undecided =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                let scratch = (
                    macro_assembler.temporary(temporaries.left),
                    macro_assembler.temporary(temporaries.right),
                );
                if *constant_receiver {
                    // The row stub's decision, every check run whether or not
                    // the answer is read, as `==`'s are. The answer is
                    // computed into a temporary: the value's register may be
                    // an operand's, which the checks read after the answer
                    // is first written.
                    let answer = macro_assembler.temporary(temporaries.remainder);
                    if left == right {
                        // One value on both sides is the same word: `true`
                        // for a constant, the leaf's to walk otherwise.
                        macro_assembler.jump_unless_constant(left, undecided);
                        macro_assembler
                            .load_immediate_word(answer, Immediate::boolean(true).bits());
                    } else {
                        macro_assembler.constant_identity(
                            (left, right, answer),
                            scratch,
                            undecided,
                        );
                    }
                    if let Some(target) = defined_in(*value) {
                        macro_assembler.move_register(target, answer);
                    }
                    return;
                }
                let (identical, done) = (
                    macro_assembler.assembler().label(),
                    macro_assembler.assembler().label(),
                );
                // One value on both sides -- `x == x` -- is identical, and
                // its one register is no pair the checks can take.
                if left == right {
                    macro_assembler.assembler().jump(identical);
                } else {
                    macro_assembler.assembler().compare(left, right);
                    macro_assembler
                        .assembler()
                        .jump_if(Condition::Equal, identical);
                    // Every check runs whether or not the answer is read: a
                    // future the leaf declines for is forced by the method.
                    macro_assembler.jump_if_identity_undecided((left, right), scratch, undecided);
                }
                match defined_in(*value) {
                    Some(target) => {
                        macro_assembler
                            .load_immediate_word(target, Immediate::boolean(false).bits());
                        macro_assembler.assembler().jump(done);
                        macro_assembler.assembler().bind(identical);
                        macro_assembler
                            .load_immediate_word(target, Immediate::boolean(true).bits());
                    }
                    None => macro_assembler.assembler().bind(identical),
                }
                macro_assembler.assembler().bind(done);
            }
            Node::ClassOf { value, object } => {
                let object = self.register_of(*object, use_position);
                if let Some(target) = defined_in(*value) {
                    let macro_assembler = &mut body.macro_assembler;
                    let class = macro_assembler
                        .temporary(macro_assembler.roles().integer_temporaries().left);
                    macro_assembler.load_class(class, object);
                    macro_assembler.move_register(target, class);
                }
            }
            Node::BuiltinClass { value, class } => {
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler.load_builtin_class(target, *class);
                }
            }
            Node::IndexedLoad {
                kind,
                value,
                object,
                index,
                program_counter,
            } => {
                let (object, index) = (
                    self.register_of(*object, use_position),
                    self.register_of(*index, use_position),
                );
                let scope = self.graph.block(block_id).scope;
                let failed =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let layout = Heap::machine_layout();
                let loaded = match kind {
                    LoadKind::Element(kind @ IndexedKind::Array) => {
                        let element = Self::indexed_address(body, *kind, object, index, failed);
                        let macro_assembler = &mut body.macro_assembler;
                        let loaded = macro_assembler
                            .temporary(macro_assembler.roles().integer_temporaries().left);
                        let assembler = macro_assembler.assembler();
                        assembler.load(Width::Word64, loaded, word_at(element));
                        loaded
                    }
                    LoadKind::Element(kind @ IndexedKind::ByteArray) => {
                        let element = Self::indexed_address(body, *kind, object, index, failed);
                        let macro_assembler = &mut body.macro_assembler;
                        let loaded = macro_assembler
                            .temporary(macro_assembler.roles().integer_temporaries().left);
                        let assembler = macro_assembler.assembler();
                        assembler.load(Width::Byte, loaded, word_at(element));
                        assembler.shift_left(loaded, layout.tag_bits);
                        assembler.or_immediate(loaded, layout.small_integer_tag);
                        loaded
                    }
                    LoadKind::CodePoint => Self::code_point(body, object, index, failed),
                };
                if let Some(target) = defined_in(*value) {
                    body.macro_assembler.move_register(target, loaded);
                }
            }
            Node::IndexedSize {
                kind,
                value,
                object,
                program_counter,
            } => {
                let object = self.register_of(*object, use_position);
                let scope = self.graph.block(block_id).scope;
                let failed =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let macro_assembler = &mut body.macro_assembler;
                let size =
                    macro_assembler.temporary(macro_assembler.roles().integer_temporaries().left);
                match kind {
                    SizedKind::Array => macro_assembler.load_array_size(object, size, failed),
                    SizedKind::String => macro_assembler.load_string_size(object, size, failed),
                }
                if let Some(target) = defined_in(*value) {
                    macro_assembler.move_register(target, size);
                }
            }
            Node::IndexedStore {
                kind,
                object,
                index,
                source,
                program_counter,
            } => {
                let (object, index, source) = (
                    self.register_of(*object, use_position),
                    self.register_of(*index, use_position),
                    self.register_of(*source, use_position),
                );
                let scope = self.graph.block(block_id).scope;
                let failed =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let element = Self::indexed_address(body, *kind, object, index, failed);
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                let layout = Heap::machine_layout();
                match kind {
                    IndexedKind::Array => {
                        let (holder, scratch) = (
                            macro_assembler.temporary(temporaries.left),
                            macro_assembler.temporary(temporaries.right),
                        );
                        macro_assembler.move_register(holder, object);
                        self.hold_past_leaf_call(body, use_position);
                        body.macro_assembler.store_with_barrier_at(
                            holder,
                            word_at(element),
                            source,
                            scratch,
                        );
                    }
                    IndexedKind::ByteArray => {
                        // A `SmallInteger` from 0 to 255: tagged, and its
                        // word below 256's, unsigned, which a negative
                        // one's is not.
                        let byte = macro_assembler.temporary(temporaries.left);
                        let assembler = macro_assembler.assembler();
                        assembler.test_immediate(source, layout.small_integer_tag);
                        assembler.jump_if(Condition::Equal, failed);
                        assembler.compare_immediate(source, BYTE_LIMIT << layout.tag_bits);
                        assembler.jump_if(Condition::AboveOrEqual, failed);
                        assembler.move_register(byte, source);
                        assembler.shift_right_logical(byte, layout.tag_bits);
                        assembler.store(Width::Byte, word_at(element), byte);
                    }
                }
            }
            Node::TrapIfNil {
                value,
                program_counter,
            } => {
                let value = self.register_of(*value, use_position);
                let scope = self.graph.block(block_id).scope;
                let unfilled =
                    self.trap_out_of_line(body, use_position, *program_counter, scope, None);
                let assembler = body.macro_assembler.assembler();
                assembler.compare_immediate(value, Heap::machine_layout().nil_word);
                assembler.jump_if(Condition::Equal, unfilled);
            }
            Node::FloatConstant { value, bits } => {
                if let Location::FloatRegister(target) =
                    self.allocation.location_of(*value, definition)
                {
                    let macro_assembler = &mut body.macro_assembler;
                    let word = macro_assembler
                        .temporary(macro_assembler.roles().integer_temporaries().left);
                    macro_assembler.assembler().move_immediate(word, *bits);
                    macro_assembler.assembler().move_to_float(target, word);
                }
            }
            // A `Float` alone: anything else traps, running the instruction
            // the conversion was placed for again.
            Node::TaggedToFloat {
                program_counter,
                value,
                input,
            } => {
                let input = self.register_of(*input, use_position);
                let scope = self.graph.block(block_id).scope;
                // A loop's entry rests on no site: the speculation is the
                // phi's representation, which no cache records.
                let declined = self.trap_out_of_line(
                    body,
                    use_position,
                    *program_counter,
                    scope,
                    Some(super::super::NO_SITE),
                );
                let target = match self.allocation.location_of(*value, definition) {
                    Location::FloatRegister(register) => register,
                    // Never read: checked all the same, as a guard.
                    _ => body.macro_assembler.roles().float_scratch[0],
                };
                let macro_assembler = &mut body.macro_assembler;
                let scratch =
                    macro_assembler.temporary(macro_assembler.roles().integer_temporaries().left);
                macro_assembler.load_float(
                    input,
                    target,
                    scratch,
                    crate::jit::macro_assembler::FloatOperand::Float,
                    declined,
                );
            }
            // Tagged, or boxed in eden; a full eden exits, running the
            // instruction the conversion was placed for again, nothing
            // counted against the copy.
            // The input's shadow where a frame word holds it -- one that
            // holds the shadow or the mark tested for the mark -- and a box
            // made otherwise, then stored into every register bound to the
            // input whose word did not hold the shadow for certain, so that
            // it is the input's shadow from then on
            // (`r[vm.machine.float-shadow]`).
            Node::FloatToTagged {
                program_counter,
                value,
                input,
            } => {
                let tagging = self
                    .allocation
                    .taggings
                    .get(&use_position)
                    .expect("internal: every tagging is allocated its source and stores");
                let float = self.float_register_of(*input, use_position);
                let scope = self.graph.block(block_id).scope;
                let eden_full = match tagging.source {
                    Some(source) if source.certain => None,
                    _ => Some(self.eden_full_out_of_line(
                        body,
                        use_position,
                        *program_counter,
                        scope,
                    )),
                };
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                let (result, scratch) = (
                    macro_assembler.temporary(temporaries.left),
                    macro_assembler.temporary(temporaries.right),
                );
                let taken = macro_assembler.assembler().label();
                if let Some(source) = tagging.source {
                    macro_assembler.load_physical_register(result, source.register);
                    if !source.certain {
                        let assembler = macro_assembler.assembler();
                        assembler.compare_immediate(result, no_shadow_mark());
                        assembler.jump_if(Condition::NotEqual, taken);
                    }
                }
                if let Some(eden_full) = eden_full {
                    macro_assembler.float_result(float, result, scratch, eden_full);
                }
                macro_assembler.assembler().bind(taken);
                for register in &tagging.stores {
                    macro_assembler.store_physical_register(*register, result);
                }
                if let Some(target) = defined_in(*value) {
                    macro_assembler.move_register(target, result);
                }
            }
            Node::FloatForBlocks {
                program_counter,
                value,
                input,
                noted,
            } => {
                let scope = self.graph.block(block_id).scope;
                let target = defined_in(*value);
                self.float_for_blocks(
                    body,
                    (scope, *program_counter),
                    (*input, noted),
                    target,
                    use_position,
                );
            }
            Node::Frame {
                scope,
                program_counter,
                instruction,
                reads,
                ..
            } => self.frame_node(
                body,
                block_id,
                index,
                *scope,
                *program_counter,
                instruction,
                reads,
                use_position,
            ),
        }
    }

    /// `Node::FloatForBlocks` of `input` for the blocks of the scopes
    /// `noted`: the flags of each scope's frame tested first, so that no
    /// frame word is read where the frame made no such block, whose word the
    /// collector may have left behind (`allocate::ForBlocks`). A full eden
    /// exits as a tagging's does.
    fn float_for_blocks(
        &mut self,
        body: &mut BodyAssembler,
        (scope, program_counter): (ScopeId, u32),
        (input, noted): (ValueId, &[ScopeId]),
        target: Option<Register>,
        use_position: u32,
    ) {
        let for_blocks = self
            .allocation
            .for_blocks
            .get(&use_position)
            .expect("internal: every word for a block is allocated its sources and stores");
        #[cfg(all(test, debug_assertions))]
        crate::jit::leaving_tests::record_float_for_blocks(noted);
        let float = self.float_register_of(input, use_position);
        let certain = for_blocks.sources.iter().any(|source| source.certain);
        let eden_full = (!certain)
            .then(|| self.eden_full_out_of_line(body, use_position, program_counter, scope));
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let (result, scratch) = (
            macro_assembler.temporary(temporaries.left),
            macro_assembler.temporary(temporaries.right),
        );
        let (made, taken, done) = {
            let assembler = macro_assembler.assembler();
            (assembler.label(), assembler.label(), assembler.label())
        };
        for scope in noted {
            let scope = self.scope(*scope);
            let divorce = Heap::machine_divorce(scope.facts.argument_count);
            macro_assembler.load_physical_header(result, scope.offset + divorce.flags_register);
            let assembler = macro_assembler.assembler();
            assembler.test_immediate(result, divorce.retains_registers_bit);
            assembler.jump_if(Condition::NotEqual, made);
        }
        for register in &for_blocks.marks {
            macro_assembler.store_physical_immediate(*register, no_shadow_mark());
        }
        let assembler = macro_assembler.assembler();
        assembler.move_immediate(result, crate::heap::Immediate::NIL.bits());
        assembler.jump(done);
        assembler.bind(made);
        for source in &for_blocks.sources {
            macro_assembler.load_physical_register(result, source.register);
            if !source.certain {
                let assembler = macro_assembler.assembler();
                assembler.compare_immediate(result, no_shadow_mark());
                assembler.jump_if(Condition::NotEqual, taken);
            }
        }
        if let Some(eden_full) = eden_full {
            macro_assembler.float_result(float, result, scratch, eden_full);
        }
        macro_assembler.assembler().bind(taken);
        for register in &for_blocks.stores {
            macro_assembler.store_physical_register(*register, result);
        }
        macro_assembler.assembler().bind(done);
        if let Some(target) = target {
            macro_assembler.move_register(target, result);
        }
    }

    /// `operation` of the operands in `receiver` and `argument`, which it
    /// keeps, its answer into `target`, if any, or a jump to one of
    /// `declines` having written nothing a value is held in: it computes
    /// in the integer temporaries no value is allocated to -- the operands
    /// are read where they are, since `floats::emit` writes neither -- and
    /// the float scratch registers (`Roles::float_scratch`).
    fn float_operation(
        body: &mut BodyAssembler,
        operation: FloatOperation,
        receiver: Register,
        argument: Register,
        target: Option<Register>,
        declines: Declines,
    ) {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let registers = FloatRegisters {
            receiver,
            argument,
            result: macro_assembler.temporary(temporaries.left),
            spare: macro_assembler.temporary(temporaries.right),
        };
        // Every check runs whether or not the answer is read: a decline
        // is the leaf's to decide.
        floats::emit(macro_assembler, operation, registers, declines);
        if let Some(target) = target {
            macro_assembler.move_register(target, registers.result);
        }
    }

    /// `operation` of `operands`, each a `Float64`'s double or a word, its
    /// answer into `answer`, if any -- a `Float` raw -- or a jump to one
    /// of `declines` having written nothing a value is held in
    /// (`floats::emit_with`). An answer read by nothing is computed into
    /// a temporary all the same, since a decline is the leaf's to decide.
    fn float_operation_with(
        body: &mut BodyAssembler,
        operation: FloatOperation,
        (receiver, argument): (FloatInput, FloatInput),
        answer: Option<FloatAnswer>,
        declines: Declines,
    ) {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let spare = macro_assembler.temporary(temporaries.right);
        // A word answer is computed into a temporary and moved, since its
        // register may be an operand's, which a decline must find intact.
        let result = macro_assembler.temporary(temporaries.left);
        let computed = match answer {
            Some(FloatAnswer::Raw(register)) => FloatAnswer::Raw(register),
            Some(FloatAnswer::Tagged(_)) | None => FloatAnswer::Tagged(result),
        };
        floats::emit_with(
            macro_assembler,
            operation,
            receiver,
            argument,
            computed,
            spare,
            declines,
        );
        if let Some(FloatAnswer::Tagged(target)) = answer {
            macro_assembler.move_register(target, result);
        }
    }

    /// A new Array of as many `nil`s as `size` says, if `class` is the
    /// kernel's `Array` (`Node::NewArray`), into `target`, if any, or a
    /// jump to `declined` -- to `eden_full` when eden has no room under
    /// its limit -- having written nothing a value is held in: it
    /// allocates in the integer temporaries no value is allocated to, the
    /// operands read where they are, since `allocate_nil_array` keeps
    /// both. The Array is made whether or not its value is read, since a
    /// decline is the leaf's to decide.
    fn new_array(
        body: &mut BodyAssembler,
        class: Register,
        size: Register,
        target: Option<Register>,
        declines: (Label, Label),
    ) {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let result = macro_assembler.temporary(temporaries.left);
        let scratch = [
            macro_assembler.temporary(temporaries.right),
            macro_assembler.temporary(temporaries.remainder),
        ];
        macro_assembler.allocate_nil_array(class, size, result, scratch, declines);
        if let Some(target) = target {
            macro_assembler.move_register(target, result);
        }
    }

    /// Each `SmallInteger` fast path's mixed operation, out of line: the
    /// operation on the fast path's operands, its answer into the node's
    /// register, then back past the fast path; its declines go on to the
    /// fast path's own fallback, or to its trap and the exit for a full
    /// eden.
    fn emit_mixed_paths(&mut self, body: &mut BodyAssembler) {
        for path in std::mem::take(&mut self.mixed_paths) {
            body.macro_assembler.assembler().bind(path.label);
            self.record_position(body, None);
            body.macro_assembler.assume_frame_shift(path.shift);
            self.hold(body, path.position);
            Self::float_operation(
                body,
                path.operation,
                path.receiver,
                path.argument,
                path.target,
                path.declines,
            );
            body.macro_assembler.assembler().jump(path.done);
        }
    }

    /// An inlined scope's current class into `target`, as a compiled call
    /// computes its callee's (`sends::send_public`): `steps` superclass
    /// steps up from the class of the value in `from`, or from the class
    /// `from` holds.
    fn current_class(
        &self,
        body: &mut BodyAssembler,
        target: Option<Register>,
        from: Register,
        start: ClassStart,
        steps: u16,
    ) {
        let Some(target) = target else {
            return;
        };
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let (class, level) = (
            macro_assembler.temporary(temporaries.left),
            macro_assembler.temporary(temporaries.right),
        );
        match start {
            ClassStart::ClassOf => macro_assembler.load_class(class, from),
            ClassStart::Class => macro_assembler.move_register(class, from),
        }
        if steps > 0 {
            // The receiver's guard, or the start the plan knows, says the
            // chain has the level: a walk that fails is a defect.
            let assembler = macro_assembler.assembler();
            let (failed, walked) = (assembler.label(), assembler.label());
            assembler.move_immediate(level, u64::from(steps));
            macro_assembler.walk_superclasses(class, level, failed);
            let assembler = macro_assembler.assembler();
            assembler.jump(walked);
            assembler.bind(failed);
            assembler.trap();
            assembler.bind(walked);
        }
        macro_assembler.move_register(target, class);
    }

    /// `Node::EnterOwnSlotLevel`: the guard word of `block_id`'s scope
    /// `none`, so that the first own-slot access its templates make takes
    /// the cold check, which records it as the push would, and its entered
    /// level `level`, which that check and every access read.
    fn enter_own_slot_level(
        &self,
        body: &mut BodyAssembler,
        block_id: BlockId,
        level: EnteredLevel,
        use_position: u32,
    ) {
        let scope = self.scope(self.graph.block(block_id).scope);
        let (guard, entered_level) = Heap::own_slot_registers(scope.facts.argument_count);
        let (guard, entered_level) = (scope.offset + guard, scope.offset + entered_level);
        let (none_word, _) = Heap::machine_own_slot_words();
        let small = |word: u64| {
            i32::try_from(word).expect("internal: a dispatch or application id is a small word")
        };
        let macro_assembler = &mut body.macro_assembler;
        macro_assembler.store_physical_immediate(guard, small(none_word));
        match level {
            EnteredLevel::Known(application) => macro_assembler.store_physical_immediate(
                entered_level,
                small(Heap::machine_level_word(application)),
            ),
            EnteredLevel::OfClass(class) => {
                let class = self.register_of(class, use_position);
                let word = macro_assembler.roles().integer_temporaries().left;
                let word = macro_assembler.temporary(word);
                macro_assembler.load_level_word(word, class);
                macro_assembler.store_physical_register(entered_level, word);
            }
        }
    }

    /// `Node::NoteRetained`: the flag set or cleared in `scope`'s flags
    /// word. The other bits of the body's own word stay, since its return
    /// reads how far its call shifted it there; an inlined scope's, which
    /// no prologue wrote and which may hold any word a popped frame left,
    /// is written whole where the flag is cleared, at its entry.
    fn note_retained(&self, body: &mut BodyAssembler, scope: ScopeId, retained: bool) {
        let inlined = scope != ScopeId::ROOT;
        let scope = self.scope(scope);
        let divorce = Heap::machine_divorce(scope.facts.argument_count);
        let flags = scope.offset + divorce.flags_register;
        let macro_assembler = &mut body.macro_assembler;
        let word = macro_assembler.roles().idiom_scratch;
        if inlined && !retained {
            macro_assembler
                .assembler()
                .move_immediate(word, divorce.no_flags);
        } else {
            macro_assembler.load_physical_header(word, flags);
            let assembler = macro_assembler.assembler();
            if retained {
                assembler.or_immediate(word, divorce.retains_registers_bit);
            } else {
                assembler.and_immediate(word, !divorce.retains_registers_bit);
            }
        }
        macro_assembler.store_physical_register(flags, word);
    }

    /// `Node::StoreProgramCounter`: the program counter of the body's own
    /// instruction at `program_counter` -- a send or a `MakeClosure` the
    /// copy lowered without its template -- stored where the instruction's
    /// template would store it (`sends::store_program_counter`), into the
    /// root's header
    /// wherever the frame register stands: an inlined scope's frame node
    /// may have left it at that scope's register 0 before the entry of a
    /// callee the root sends without a test.
    fn store_program_counter(body: &mut BodyAssembler, program_counter: u32) {
        debug_assert!(
            body.reifies,
            "internal: only code that may reify its frame stores its program counter"
        );
        let register = Heap::machine_divorce(body.argument_count).program_counter_register;
        let word = Heap::machine_program_counter_word(program_counter);
        body.macro_assembler
            .store_physical_immediate(register, word);
    }

    /// `value` into the value register for the `End::Return` of code that may
    /// reify its frame, a reified one divorced first as the interpreter's
    /// pop divorces it (`sends::divorce_at_return`). The body's own
    /// `Return`s are frame nodes there, whose template divorces
    /// (`build::build_inlined_copy`), so an `End::Return` is the `^` of a
    /// block the compile eliminated whose home is the body's own scope: it
    /// returns from the frame as surely as the frame's own return. Where
    /// blocks share registers with the code it is a frame node too
    /// (`return_from_block`), so that the frame retains none here that a
    /// block names and the code still holds elsewhere. The divorce may
    /// call a leaf, which keeps no allocatable register, so the value
    /// waits in the frame word it was read from, `register`, the block's
    /// own, which the interpreter's frame of the block, pushed where the
    /// compile laid its scope, holds it in when the home's frame is
    /// divorced -- the baseline's `Return` reads its value from its frame
    /// word after the divorce too (`sends::return_from`). The frame register stands at the physical
    /// register 0, as at every end that goes on nowhere.
    fn return_divorced(body: &mut BodyAssembler, value: Register, register: u16) {
        body.macro_assembler
            .store_physical_register(register, value);
        body.macro_assembler.hold_values(&[], &[]);
        // The leaf ends the frame: nothing goes on in it or reads its
        // registers through the address.
        body.macro_assembler.set_site(Site::Unrecorded);
        sends::divorce_at_return(body);
        body.macro_assembler.set_site(Site::Undescribed);
        let leaf_result = body.macro_assembler.roles().leaf_result;
        body.macro_assembler
            .load_physical_register(leaf_result, register);
    }

    /// The `^` at `register` of an inlined block whose home is the body's own
    /// scope, as the frame node it is where blocks share registers with the
    /// code (`build::build_inlined_copy`): with every register such a block
    /// names in its frame word, the frame is divorced and the value taken
    /// from the word the node's write-back left it in, which the divorce
    /// reads at most. The frame register stands at the inlined scope's
    /// register 0, from where it moves back.
    fn return_from_block(body: &mut BodyAssembler, own: &ScopeFacts, register: u16) -> Lowering {
        Self::shift_to(body, 0);
        body.enter_scope(own);
        // The leaf ends the frame: nothing goes on in it or reads its
        // registers through the address.
        body.macro_assembler.set_site(Site::Unrecorded);
        sends::divorce_at_return(body);
        body.macro_assembler.set_site(Site::Undescribed);
        let leaf_result = body.macro_assembler.roles().leaf_result;
        body.macro_assembler
            .load_physical_register(leaf_result, register);
        sends::return_loaded(body);
        Lowering::Transfer
    }

    /// A frame node: the write-back the allocation owes the frame there,
    /// then the instruction by the template the baseline's arm for it
    /// emits, with nothing held, the frame register at the register 0 of
    /// the node's scope and the scope's facts. What the instruction reads
    /// from its frame lies in the frame's words then, and a value a machine
    /// register holds as well is handed over there, where an operand may
    /// lie in it (`BodyAssembler::operands_in_registers`).
    #[expect(
        clippy::too_many_arguments,
        reason = "the node's fields, as the block's walk hands them over"
    )]
    fn frame_node(
        &mut self,
        body: &mut BodyAssembler,
        block_id: BlockId,
        index: usize,
        scope: ScopeId,
        program_counter: u32,
        instruction: &SnapshotInstruction,
        reads: &[(u16, ValueId)],
        use_position: u32,
    ) {
        let (point_index, point) = self.points[&use_position];
        debug_assert_eq!(
            (point.block, point.kind),
            (block_id, PointKind::Frame { node: index }),
            "internal: a frame node's write-back is its own"
        );
        // The write-back belongs to the instruction: it is what the frame
        // owes the template.
        self.record_position(body, Some((scope, program_counter)));
        for (_, from, slot) in &point.raw_stores {
            body.macro_assembler.store_float(*slot, *from);
        }
        for (register, _, location) in &point.stores {
            let Location::Register(from) = location else {
                panic!("internal: a value not in its frame word is in a register");
            };
            body.macro_assembler
                .store_physical_register(*register, *from);
        }
        body.macro_assembler.hold_values(&[], &[]);
        let emitted = self.scope(scope);
        let (offset, facts, inlined) = (emitted.offset, emitted.facts, scope != ScopeId::ROOT);
        Self::shift_to(body, offset);
        body.macro_assembler.set_site(Self::site_of(point_index));
        let own = body.enter_scope(&facts);
        body.program_counter = program_counter;
        body.operands_in_registers =
            self.operands_in_registers(body.macro_assembler.roles(), reads, use_position);
        body.literal_row = emitted
            .snapshot
            .literal_rows
            .get(program_counter as usize)
            .copied()
            .flatten();
        body.macro_assembler.set_program_counter(program_counter);
        // Under the stress mode `FORCE_DEOPTS` the point may hand its
        // instruction to the interpreter here, after the write-back and before
        // the template, exactly where the template's own exits leave.
        body.macro_assembler
            .count_down_to_deoptimize(program_counter);
        // A template's own jump goes where the graph says: a mirror send's
        // failure to the block its edge enters, and a jump to the next
        // instruction -- a fast path declining into the send that follows
        // it -- to the code right after the template, where its block goes
        // on either way.
        let block = self.graph.block(block_id);
        let after = body.macro_assembler.assembler().label();
        if let Some(target) = instruction.jump_target() {
            let label = match block.end {
                End::FrameJump {
                    target: entered, ..
                } if index + 1 == block.nodes.len() => {
                    let entered = self.labels[entered.index()];
                    // A block is entered with the frame register at the
                    // physical register 0.
                    if offset == 0 {
                        entered
                    } else {
                        let trampoline = body.macro_assembler.assembler().label();
                        self.trampolines
                            .push((trampoline, i32::from(offset), entered));
                        trampoline
                    }
                }
                // Only the frame node a `FrameJump` ends on jumps elsewhere:
                // a mirror send's failure that some later change left
                // before another node would go on after the template
                // instead, a wrong way taken at exit status 0.
                _ => {
                    debug_assert_eq!(
                        target,
                        program_counter + 1,
                        "internal: a template's jump the block does not end on goes to the next instruction"
                    );
                    after
                }
            };
            body.set_start(target, label);
        }
        // The one instruction whose snapshot form lacks what its arm reads,
        // the block's code. In the body's own scope the block is made over
        // the frame, whose object it names, which its first block makes and
        // every later one shares (`closures::make_closure`): every register
        // it copies or names is in its frame word, since the plan lets no
        // block it eliminates lie in one of them. In an inlined scope,
        // which has no frame of its own to reify, the interpreter makes it,
        // once the exit has materialized the scopes.
        let lowering = match instruction {
            SnapshotInstruction::MakeClosure { .. } if inlined => Lowering::Exit,
            SnapshotInstruction::MakeClosure {
                destination,
                copied,
                retains,
                stands_in,
                ..
            } => {
                debug_assert!(
                    body.reifies,
                    "internal: code that makes a block over its frame tests for its object"
                );
                closures::make_closure(
                    body,
                    *destination,
                    closures::MadeClosure {
                        retains: *retains,
                        copied,
                        stands_in: *stands_in,
                    },
                )
            }
            // An inlined block's `^` from the body's own frame.
            SnapshotInstruction::NonLocalReturn { register } if inlined => {
                Self::return_from_block(body, &own, offset + register)
            }
            other => lower(
                &other
                    .unsnapshot()
                    .expect("internal: only a closure lacks its instruction"),
                body,
            ),
        };
        body.finish_lowering(lowering);
        body.operands_in_registers.clear();
        body.macro_assembler.assembler().bind(after);
        body.enter_scope(&own);
        body.macro_assembler.set_site(Site::Undescribed);
    }

    fn end(
        &mut self,
        body: &mut BodyAssembler,
        block_id: BlockId,
        next: Option<BlockId>,
        end_use: u32,
    ) {
        let graph = self.graph;
        let end_definition = self.allocation.positions.end_definition(block_id);
        let jump_unless_next = |body: &mut BodyAssembler, labels: &[Label], target: BlockId| {
            if next != Some(target) {
                body.macro_assembler
                    .assembler()
                    .jump(labels[target.index()]);
            }
        };
        let block = graph.block(block_id);
        // Every block is entered with the frame register at the physical
        // register 0; a trap and an end that never goes on leave it where
        // the last frame node did, from where the exit moves it back.
        if !matches!(block.end, End::Trap { .. } | End::Frame) {
            Self::shift_to(body, 0);
        }
        match &block.end {
            End::Jump(target) => {
                if let Some(head) = poll_target(graph, block_id) {
                    self.back_edge(body, block_id, head, end_use);
                }
                self.moves(body, end_definition);
                jump_unless_next(body, &self.labels, *target);
            }
            End::Branch {
                program_counter,
                condition,
                if_true,
                if_false,
                not_boolean,
            } => {
                debug_assert!(
                    self.allocation.moves_at(end_definition).is_empty(),
                    "internal: a branch's ways need no moves"
                );
                let known_boolean = graph.kind(*condition) == ValueKind::Boolean;
                let condition = self.register_of(*condition, end_use);
                // Where control goes when no test holds: the third way, the
                // way a known Boolean's one test leaves, or the trap.
                let (tests, otherwise, otherwise_block): (Vec<(bool, BlockId)>, Label, _) =
                    match not_boolean {
                        Some(not_boolean) => (
                            [(true, *if_true), (false, *if_false)]
                                .into_iter()
                                .filter(|(_, target)| target != not_boolean)
                                .collect(),
                            self.labels[not_boolean.index()],
                            Some(*not_boolean),
                        ),
                        None if known_boolean => (
                            if if_true == if_false {
                                Vec::new()
                            } else {
                                vec![(true, *if_true)]
                            },
                            self.labels[if_false.index()],
                            Some(*if_false),
                        ),
                        None => (
                            vec![(true, *if_true), (false, *if_false)],
                            self.trap_out_of_line(
                                body,
                                end_use,
                                *program_counter,
                                block.scope,
                                None,
                            ),
                            None,
                        ),
                    };
                let assembler = body.macro_assembler.assembler();
                for (position, (boolean, target)) in tests.iter().enumerate() {
                    let word = i32::try_from(Immediate::boolean(*boolean).bits())
                        .expect("internal: a Boolean's word is a small constant");
                    assembler.compare_immediate(condition, word);
                    // The last test falls into the next block on whichever
                    // way leads there.
                    if position + 1 == tests.len() && next == Some(*target) {
                        assembler.jump_if(Condition::NotEqual, otherwise);
                        return;
                    }
                    assembler.jump_if(Condition::Equal, self.labels[target.index()]);
                }
                if otherwise_block.is_none() || otherwise_block != next {
                    assembler.jump(otherwise);
                }
            }
            End::Trap {
                program_counter,
                site,
            } => {
                let (point, _) = self.points[&end_use];
                body.macro_assembler.set_site(Self::site_of(point));
                body.macro_assembler.trap(*program_counter, *site);
                body.macro_assembler.set_site(Site::Undescribed);
            }
            End::Return { value, register } => {
                let value = self.register_of(*value, end_use);
                if body.reifies {
                    Self::return_divorced(body, value, *register);
                } else {
                    let macro_assembler = &mut body.macro_assembler;
                    let leaf_result =
                        macro_assembler.temporary(macro_assembler.roles().leaf_result);
                    macro_assembler.move_register(leaf_result, value);
                }
                sends::return_loaded(body);
            }
            // The return is laid out before the way on, so that the moves
            // owed `next` are made on that way alone.
            End::ReturnUnlessNil {
                value,
                next: initializer,
            } => {
                let value = self.register_of(*value, end_use);
                let nil = crate::heap::Heap::machine_layout().nil_word;
                let macro_assembler = &mut body.macro_assembler;
                let unfilled = macro_assembler.assembler().label();
                macro_assembler.assembler().compare_immediate(value, nil);
                macro_assembler
                    .assembler()
                    .jump_if(Condition::Equal, unfilled);
                // No value lives on the way that returns.
                macro_assembler.hold_values(&[], &[]);
                let leaf_result = macro_assembler.temporary(macro_assembler.roles().leaf_result);
                macro_assembler.move_register(leaf_result, value);
                sends::return_loaded(body);
                body.macro_assembler.assembler().bind(unfilled);
                self.hold(body, end_use);
                self.moves(body, end_definition);
                jump_unless_next(body, &self.labels, *initializer);
            }
            End::Frame => {}
            End::FrameJump {
                next: fall_through, ..
            } => {
                // The frame node it ends with holds no value past it, so no
                // way out owes a move: one set of moves here would serve
                // the template's jump and the fall-through alike.
                debug_assert!(
                    self.allocation.moves_at(end_definition).is_empty(),
                    "internal: a frame jump's ways out move nothing"
                );
                self.moves(body, end_definition);
                jump_unless_next(body, &self.labels, *fall_through);
            }
            End::TypeCase {
                program_counter,
                scope,
                receiver,
                arms,
                fall_through,
                site,
            } => {
                debug_assert!(
                    self.allocation.moves_at(end_definition).is_empty(),
                    "internal: a type-case's ways need no moves"
                );
                // The receiver's guard, as a cell's compare loads it,
                // tested against each arm's in the cache's order.
                let receiver = self.register_of(*receiver, end_use);
                let otherwise = match fall_through {
                    Some(send) => self.labels[send.index()],
                    None => {
                        self.trap_out_of_line(body, end_use, *program_counter, *scope, Some(*site))
                    }
                };
                let macro_assembler = &mut body.macro_assembler;
                let temporaries = macro_assembler.roles().integer_temporaries();
                let guard = macro_assembler.temporary(temporaries.left);
                let expected = macro_assembler.temporary(temporaries.right);
                macro_assembler.load_guard(guard, receiver);
                let assembler = macro_assembler.assembler();
                for (dispatch_id, arm) in arms {
                    match i32::try_from(dispatch_id.bits()) {
                        Ok(bits) => assembler.compare_immediate(guard, bits),
                        Err(_) => {
                            assembler.move_immediate(expected, u64::from(dispatch_id.bits()));
                            assembler.compare(guard, expected);
                        }
                    }
                    assembler.jump_if(Condition::Equal, self.labels[arm.index()]);
                }
                if fall_through.is_none() || *fall_through != next {
                    assembler.jump(otherwise);
                }
            }
        }
    }

    /// A back edge's count and poll, whose write-back lies on the way to
    /// its exit alone: a loop that finds no safepoint requested stores
    /// nothing.
    fn back_edge(
        &mut self,
        body: &mut BodyAssembler,
        block_id: BlockId,
        head: BlockId,
        end_use: u32,
    ) {
        let (point_index, point) = self.points[&end_use];
        debug_assert_eq!(
            (point.block, point.kind),
            (block_id, PointKind::Poll),
            "internal: a back edge's write-back is its poll's"
        );
        debug_assert!(
            self.metadata.points[point_index].scopes[0].program_counter
                == self.graph.block(head).stands_at.1,
            "internal: a poll exits at its loop head"
        );
        let stores = point
            .stores
            .iter()
            .map(|(register, _, location)| match location {
                Location::Register(from) => (*register, *from),
                Location::FrameWord
                | Location::EliminatedBlock(_)
                | Location::FloatRegister(_)
                | Location::RawSlot(_)
                | Location::ShadowOrRawSlot(_)
                | Location::ShadowOrFloatRegister(_) => {
                    panic!("internal: a value not in its frame word is in a register")
                }
            })
            .collect();
        let raw_stores = point
            .raw_stores
            .iter()
            .map(|(_, from, slot)| (*from, *slot))
            .collect();
        let label = body.macro_assembler.assembler().label();
        body.macro_assembler.count_back_edge();
        // `FORCE_DEOPTS`'s exit at a back edge is the poll's own,
        // whose write-back lies on its way alone.
        body.macro_assembler.count_down_to(label);
        body.macro_assembler.poll_to(label);
        let resume = body.macro_assembler.assembler().label();
        body.macro_assembler.assembler().bind(resume);
        self.polls.push(Poll {
            label,
            stores,
            raw_stores,
            point: point_index,
            position: end_use,
            resume,
        });
    }

    /// The label of the trap at `position`, which runs the instruction at
    /// `program_counter` of `scope` again, its exit laid out after the body
    /// (`emit_traps`). Its site is `site`, or the one the scope's own
    /// snapshot records at the instruction.
    fn trap_out_of_line(
        &mut self,
        body: &mut BodyAssembler,
        position: u32,
        program_counter: u32,
        scope: ScopeId,
        site: Option<u32>,
    ) -> Label {
        let site = site.unwrap_or_else(|| {
            let index = usize::try_from(program_counter).expect("internal: a program counter fits");
            self.scope(scope).snapshot.sites[index]
                .expect("internal: a trap rests on a site")
                .site
        });
        self.push_trap(
            body,
            position,
            program_counter,
            scope,
            TrapExit::Speculation { site },
        )
    }

    /// The label of the exit at `position` for an allocation that found
    /// eden full, which runs the instruction at `program_counter` of
    /// `scope` again as a trap does, laid out after the body
    /// (`emit_traps`); but no speculation failed, so the
    /// run loop counts nothing against the copy (`ExitKind::EdenFull`).
    fn eden_full_out_of_line(
        &mut self,
        body: &mut BodyAssembler,
        position: u32,
        program_counter: u32,
        scope: ScopeId,
    ) -> Label {
        // Every caller asks for the label before it emits any of the node,
        // whose operands stay where they are until its result is written.
        let again = body.macro_assembler.assembler().label();
        body.macro_assembler.assembler().bind(again);
        self.push_trap(
            body,
            position,
            program_counter,
            scope,
            TrapExit::EdenFull { again },
        )
    }

    /// Lays out, after the body, `exit` at the trap point at `position`,
    /// answering the label that reaches it.
    fn push_trap(
        &mut self,
        body: &mut BodyAssembler,
        position: u32,
        program_counter: u32,
        scope: ScopeId,
        exit: TrapExit,
    ) -> Label {
        let label = body.macro_assembler.assembler().label();
        let (point, dirty) = self.points[&position];
        debug_assert!(
            matches!(dirty.kind, PointKind::Trap { .. }),
            "internal: a trap exits at a point of its own"
        );
        self.traps.push(Trap {
            label,
            shift: body.macro_assembler.frame_shift(),
            point,
            position,
            scope,
            program_counter,
            exit,
        });
        label
    }

    /// Each guard's way to its trap, and each allocation's to its exit for
    /// a full eden, which runs the instruction again in the interpreter.
    /// Nothing is stored on the way: the point's description says where
    /// each value is, in a machine register as well, and the exit reads it
    /// there (`materialize::rebuild`).
    fn emit_traps(&mut self, body: &mut BodyAssembler) {
        for trap in std::mem::take(&mut self.traps) {
            body.macro_assembler.assembler().bind(trap.label);
            let innermost = &self.metadata.points[trap.point].scopes[0];
            debug_assert_eq!(
                (trap.scope, trap.program_counter),
                (innermost.scope, innermost.program_counter),
                "internal: a trap runs again the instruction its point stops at"
            );
            self.record_position(body, Some((trap.scope, trap.program_counter)));
            body.macro_assembler.assume_frame_shift(trap.shift);
            body.macro_assembler.set_site(Self::site_of(trap.point));
            match trap.exit {
                TrapExit::Speculation { site } => {
                    body.macro_assembler.trap(trap.program_counter, site);
                }
                TrapExit::EdenFull { again } => {
                    let exit = body
                        .macro_assembler
                        .exit_naming_its_address(ExitKind::EdenFull, trap.program_counter);
                    // The frame register stands at the frame's own register
                    // 0 at every exit.
                    let resume = body.macro_assembler.assembler().label();
                    body.macro_assembler.assembler().bind(resume);
                    body.macro_assembler.assume_frame_shift(0);
                    body.macro_assembler.shift_frame(trap.shift);
                    body.macro_assembler.assembler().jump(again);
                    self.stands.push(EmittedStandingExit {
                        exit,
                        resume,
                        point: trap.point,
                        position: trap.position,
                    });
                }
            }
            body.macro_assembler.set_site(Site::Undescribed);
        }
    }

    /// Each back edge's way to its exit: the write-back, then the exit at
    /// the loop's head, where the interpreter takes the safepoint; and
    /// the poll's entry, where the frame goes back into the code once the
    /// safepoint is served (`PollEntry`), for a poll whose every live
    /// value it can restore (`metadata::poll_restores`).
    fn emit_polls(&mut self, body: &mut BodyAssembler) {
        let reads = super::metadata::ReadsOn::of_graph(self.graph);
        for poll in std::mem::take(&mut self.polls) {
            body.macro_assembler.assembler().bind(poll.label);
            // The poll exits in its point's innermost scope, at the loop's
            // head, and its entry goes back in there.
            let innermost = &self.metadata.points[poll.point].scopes[0];
            let position = Some((innermost.scope, innermost.program_counter));
            self.record_position(body, position);
            body.macro_assembler.assume_frame_shift(0);
            for (from, slot) in poll.raw_stores {
                body.macro_assembler.store_float(slot, from);
            }
            for (register, from) in poll.stores {
                body.macro_assembler.store_physical_register(register, from);
            }
            body.macro_assembler.set_site(Self::site_of(poll.point));
            let program_counter = self.metadata.points[poll.point].scopes[0].program_counter;
            let exit = body
                .macro_assembler
                .exit_naming_its_address(ExitKind::Safepoint, program_counter);
            body.macro_assembler.set_site(Site::Undescribed);
            self.stands.push(EmittedStandingExit {
                exit,
                resume: poll.resume,
                point: poll.point,
                position: poll.position,
            });
            // A test's way to the exit of a poll without an entry, which
            // only a value no restore rebuilds makes otherwise.
            #[cfg(test)]
            if body.macro_assembler.refuses_poll_entries() {
                continue;
            }
            let Some(restores) = super::metadata::poll_restores(
                self.graph,
                self.allocation,
                &self.metadata.points[poll.point],
                poll.position,
                &reads,
            ) else {
                continue;
            };
            let entry = body.macro_assembler.assembler().label();
            body.macro_assembler.assembler().bind(entry);
            // The run loop enters the physical frame at its register 0,
            // where the frame register stood at the poll.
            body.macro_assembler.assume_frame_shift(0);
            self.hold(body, poll.position);
            #[cfg(test)]
            let rewrites_lost_words = restores.iter().any(|restore| !restore.lost.is_empty());
            #[cfg(test)]
            let machine_sources = restores
                .iter()
                .filter(|restore| restore.machine.is_some())
                .filter_map(|restore| match restore.source {
                    PollSource::Frame(register) | PollSource::Retained(register) => Some(register),
                    PollSource::Word(_) | PollSource::Nil => None,
                })
                .collect();
            for restore in restores {
                Self::restore(body, restore);
            }
            body.macro_assembler.assembler().jump(poll.resume);
            self.poll_entries.push(EmittedPoll {
                exit,
                entry,
                point: u32::try_from(poll.point)
                    .expect("internal: a body's points are numbered in 32 bits"),
                position: poll.position,
                #[cfg(test)]
                rewrites_lost_words,
                #[cfg(test)]
                machine_sources,
            });
        }
    }

    /// Emits `restore`: its value into its machine register, if it has
    /// one, then into each frame word lost; a `Float64`'s decoded into its
    /// float register and its raw slot (`decode_float`).
    fn restore(body: &mut BodyAssembler, restore: super::metadata::PollRestore) {
        if restore.decode {
            Self::decode_float(body, &restore);
            return;
        }
        let macro_assembler = &mut body.macro_assembler;
        let held = match restore.machine {
            Some(register) => register,
            None => macro_assembler.temporary(macro_assembler.roles().integer_temporaries().left),
        };
        match restore.source {
            PollSource::Frame(register) => macro_assembler.load_physical_register(held, register),
            PollSource::Retained(register) => {
                macro_assembler.load_physical_written_word(held, register);
            }
            PollSource::Word(word) => macro_assembler.assembler().move_immediate(held, word),
            PollSource::Nil => macro_assembler
                .assembler()
                .move_immediate(held, Immediate::NIL.bits()),
        }
        for register in restore.lost {
            macro_assembler.store_physical_register(register, held);
        }
    }

    /// Emits the restore of a `Float64`: its `Float`'s word, from the
    /// frame or the constant, decoded as a float operation decodes an
    /// operand, into its float register -- or a float scratch register
    /// where it has none -- and stored into its raw slot where the code
    /// holds it there. The decode cannot decline (`PollRestore::decode`):
    /// a decline is a defect, which stops the program.
    fn decode_float(body: &mut BodyAssembler, restore: &super::metadata::PollRestore) {
        let macro_assembler = &mut body.macro_assembler;
        let temporaries = macro_assembler.roles().integer_temporaries();
        let (word, scratch) = (
            macro_assembler.temporary(temporaries.left),
            macro_assembler.temporary(temporaries.right),
        );
        match restore.source {
            PollSource::Frame(register) => macro_assembler.load_physical_register(word, register),
            PollSource::Word(bits) => macro_assembler.assembler().move_immediate(word, bits),
            // No code reads the value, whose register and slot may hold
            // anything.
            PollSource::Retained(_) | PollSource::Nil => return,
        }
        for register in &restore.lost {
            macro_assembler.store_physical_register(*register, word);
        }
        let target = restore
            .float
            .unwrap_or(macro_assembler.roles().float_scratch[0]);
        let (declined, decoded) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        macro_assembler.load_float(
            word,
            target,
            scratch,
            crate::jit::macro_assembler::FloatOperand::Float,
            declined,
        );
        let assembler = macro_assembler.assembler();
        assembler.jump(decoded);
        assembler.bind(declined);
        assembler.trap();
        assembler.bind(decoded);
        if let Some(slot) = restore.slot {
            macro_assembler.store_float(slot, target);
        }
    }

    /// Each template's jump into a block made with the frame register at
    /// an inlined scope's register 0: the frame register moved back, then
    /// the block.
    fn emit_trampolines(&mut self, body: &mut BodyAssembler) {
        for (label, shift, block) in std::mem::take(&mut self.trampolines) {
            body.macro_assembler.assembler().bind(label);
            self.record_position(body, None);
            body.macro_assembler.assume_frame_shift(shift);
            body.macro_assembler.shift_frame(-shift);
            body.macro_assembler.assembler().jump(block);
        }
    }
}

/// The word at `address`.
fn word_at(address: Register) -> Memory {
    Memory {
        base: address,
        displacement: 0,
    }
}

/// One past the largest byte, which `at:put:` stores into a `ByteArray`.
const BYTE_LIMIT: i32 = 256;

#[cfg(test)]
mod tests {
    use crate::bytecode::{Instruction, IntegerOperation, Literal};
    use crate::heap::{Immediate, SMALL_INTEGER_MAX, SMALL_INTEGER_MIN};
    use crate::interpreter::inline_cache::FeedbackBase;
    use crate::jit::baseline::BodyRole;
    use crate::jit::macro_assembler::{Abi, MacroAssembler};
    use crate::jit::optimizing::snapshot::{Customization, Snapshot, SnapshotInstruction};
    use crate::jit::optimizing::{
        Speculation, compile, corpus_of_bodies, shipped_bodies, test_send,
        test_snapshot_with_arguments, unrun_every_site, unrun_site,
    };
    use crate::jit::stubs::testing::Machine;
    use crate::jit::stubs::{BlockWord, MachineExit};

    fn small_integer(value: i64) -> u64 {
        Immediate::small_integer(value)
            .expect("a SmallInteger")
            .bits()
    }

    fn boolean(value: bool) -> u64 {
        Immediate::boolean(value).bits()
    }

    fn literal(destination: u16, value: i64) -> Instruction {
        Instruction::LoadLiteral {
            destination,
            literal: Literal::SmallInteger(value),
        }
    }

    /// `snapshot` compiled for the host, its polls exiting at every one
    /// when `exit_at_every_poll`, installed and run from the push's entry
    /// on `frame`.
    fn run(snapshot: &Snapshot, frame: &mut [u64], exit_at_every_poll: bool) -> MachineExit {
        let mut macro_assembler = MacroAssembler::new(Abi::host());
        macro_assembler.set_exit_at_every_poll(exit_at_every_poll);
        let optimized = match compile(
            snapshot,
            macro_assembler,
            BodyRole::Method,
            false,
            Speculation::Traps,
        ) {
            Ok(optimized) => optimized,
            Err(refusal) => panic!("refused: {refusal:?}"),
        };
        let mut machine = Machine::new();
        let start = machine.install(&optimized.code);
        let entry = ns_memory::CodeOffset(start.0 + optimized.push_entry);
        machine.lay_frames(snapshot.facts.argument_count, optimized.layout.extent);
        machine.run(entry, frame, 0, false, &mut (), &[]).0
    }

    /// `run` of `snapshot`, which traps, and what the description of the
    /// trap says each register of its frame holds, each place read as the
    /// exit reads it: a frame word, a constant or a machine register the
    /// exit stub saved.
    fn run_to_a_trap(snapshot: &Snapshot, frame: &mut [u64]) -> (MachineExit, Vec<(u16, u64)>) {
        use crate::jit::optimizing::description::DescribedPlace;
        use crate::jit::stubs::{BlockWord, SavedRegisters};

        let optimized = compile(
            snapshot,
            MacroAssembler::new(Abi::host()),
            BodyRole::Method,
            false,
            Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        let mut machine = Machine::new();
        let start = machine.install(&optimized.code);
        let entry = ns_memory::CodeOffset(start.0 + optimized.push_entry);
        machine.lay_frames(snapshot.facts.argument_count, optimized.layout.extent);
        let (exit, block) = machine.run(entry, frame, 0, false, &mut (), &[]);
        let offset = block[BlockWord::ExitCodeAddress.index()] - machine.executable_address(start);
        let point = optimized
            .descriptions
            .point(u32::try_from(offset).expect("inside the body"))
            .expect("a trap is described");
        let held = point.scopes[0]
            .registers
            .iter()
            .map(|(register, place)| {
                let bits = match place {
                    DescribedPlace::Tagged(slot) => frame[usize::from(slot.0)],
                    DescribedPlace::Constant(bits) => *bits,
                    DescribedPlace::Register(number) => block[SavedRegisters::word_of(*number)],
                    other => panic!("no float is here: {other:?}"),
                };
                (*register, bits)
            })
            .collect();
        (exit, held)
    }

    /// `r14 := 0; loop: r14 := r14 + 1; r15 := r14 < 1000; BranchIfTrue
    /// r15 loop; Return r14`, each fast path's fallback an uncached send.
    /// Registers 14 on are a method's locals past its header.
    fn counting_loop() -> Snapshot {
        test_snapshot_with_arguments(
            vec![
                literal(14, 0),
                literal(16, 1),
                literal(17, 1000),
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 14,
                    left: 14,
                    right: 16,
                    target: 7,
                },
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Less,
                    destination: 15,
                    left: 14,
                    right: 17,
                    target: 9,
                },
                Instruction::BranchIfTrue {
                    register: 15,
                    target: 3,
                },
                Instruction::Return { register: 14 },
                test_send(14, 16, 14),
                Instruction::Jump { target: 4 },
                test_send(14, 17, 15),
                Instruction::Jump { target: 5 },
            ],
            0,
        )
    }

    #[test]
    fn an_optimized_counting_loop_answers_the_count() {
        let mut frame = [0u64; 64];
        assert_eq!(
            run(&counting_loop(), &mut frame, false),
            MachineExit::Returned {
                value: small_integer(1000)
            }
        );
    }

    #[test]
    fn an_optimized_loop_writes_its_counter_back_before_its_poll_exits() {
        let mut frame = [0u64; 64];
        assert_eq!(
            run(&counting_loop(), &mut frame, true),
            MachineExit::Safepoint { program_counter: 3 }
        );
        assert_eq!(frame[14], small_integer(1), "written back");
        assert_eq!(frame[15], boolean(true), "written back");
    }

    #[test]
    fn an_overflow_takes_the_fallback_send_with_the_operands_in_their_frame_words() {
        let snapshot = test_snapshot_with_arguments(
            vec![
                literal(14, SMALL_INTEGER_MAX),
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 15,
                    left: 14,
                    right: 14,
                    target: 3,
                },
                Instruction::Return { register: 15 },
                test_send(14, 14, 15),
                Instruction::Return { register: 15 },
            ],
            0,
        );
        let mut frame = [0u64; 64];
        frame[15] = 0x5A5A;
        assert_eq!(
            run(&snapshot, &mut frame, false),
            MachineExit::Reexecute { program_counter: 3 }
        );
        assert_eq!(frame[14], small_integer(SMALL_INTEGER_MAX));
        assert_eq!(frame[15], 0x5A5A, "the fast path wrote nothing");
    }

    /// An operation whose fallback is the way the program takes is its
    /// send alone: on operands its fast path would answer, the code goes
    /// to the send at the fallback's own program counter, the operand
    /// written back and the destination untouched, as the interpreter's
    /// failing instruction leaves the frame there.
    #[test]
    fn a_taken_fallback_is_sent_at_its_own_program_counter_without_the_fast_path() {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                literal(14, 1),
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 15,
                    left: 14,
                    right: 14,
                    target: 3,
                },
                Instruction::Return { register: 15 },
                test_send(14, 14, 15),
                Instruction::Return { register: 15 },
            ],
            0,
        );
        snapshot.fallback_taken[1] = true;
        let mut frame = [0u64; 64];
        frame[15] = 0x5A5A;
        assert_eq!(
            run(&snapshot, &mut frame, false),
            MachineExit::Reexecute { program_counter: 3 }
        );
        assert_eq!(frame[14], small_integer(1), "written back for the send");
        assert_eq!(frame[15], 0x5A5A, "no fast path wrote it");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn an_optimized_body_refuses_a_dead_register() {
        let snapshot = test_snapshot_with_arguments(vec![Instruction::Return { register: 0 }], 1);
        let mut poisoned_frame = [0u64; 64];
        poisoned_frame[0] = crate::heap::Word::DEAD_REGISTER_BITS;
        assert!(matches!(
            run(&snapshot, &mut poisoned_frame, false),
            MachineExit::DeadRegister { register: 0, .. }
        ));
    }

    /// The words the baseline's fast path is held to (`baseline`'s
    /// `operands`): the edges of every operation, and words that are no
    /// `SmallInteger`.
    fn operands() -> Vec<u64> {
        let integers = [
            0,
            1,
            -1,
            2,
            -2,
            3,
            -3,
            7,
            -7,
            8,
            1 << 40,
            -(1 << 40) - 3,
            SMALL_INTEGER_MAX,
            SMALL_INTEGER_MIN,
            SMALL_INTEGER_MAX - 1,
            SMALL_INTEGER_MIN + 1,
        ];
        let mut words: Vec<u64> = integers.into_iter().map(small_integer).collect();
        words.extend([Immediate::NIL.bits(), boolean(true), 0x40]);
        words
    }

    /// Every operation on registers the allocation chose answers what the
    /// baseline's template answers on the same words, and declines into
    /// the fallback where it does.
    #[test]
    fn an_optimized_fast_path_answers_what_the_baseline_answers() {
        let operations = [
            IntegerOperation::Add,
            IntegerOperation::Subtract,
            IntegerOperation::Multiply,
            IntegerOperation::FloorDivide,
            IntegerOperation::Less,
            IntegerOperation::Greater,
            IntegerOperation::LessOrEqual,
            IntegerOperation::GreaterOrEqual,
            IntegerOperation::Equal,
        ];
        for operation in operations {
            let instructions = vec![
                Instruction::IntegerBinary {
                    operation,
                    destination: 16,
                    left: 0,
                    right: 1,
                    target: 2,
                },
                Instruction::Return { register: 16 },
                test_send(0, 1, 16),
                Instruction::Return { register: 16 },
            ];
            let optimized = test_snapshot_with_arguments(instructions.clone(), 2);
            let baseline = crate::bytecode::CompiledCode::new(
                crate::bytecode::CodeKind::Method,
                instructions,
                2,
                30,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            );
            let baseline_body = crate::jit::baseline::compile(
                &baseline,
                MacroAssembler::new(Abi::host()),
                FeedbackBase::NOT_ASSIGNED,
                None,
                BodyRole::Method,
                false,
                crate::jit::baseline::BodyCopy::Lean,
            )
            .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
            let mut machine = Machine::new();
            let baseline_start = machine.install(&baseline_body.code);
            machine.lay_frames(baseline.argument_count, baseline.register_count.into());
            let baseline_entry = ns_memory::CodeOffset(
                baseline_start.0 + baseline_body.map.machine_offset(0).expect("mapped"),
            );
            for &left in &operands() {
                for &right in &operands() {
                    let what = format!("{operation:?} {left:#x} {right:#x}");
                    let mut frame = [0u64; 64];
                    frame[0] = left;
                    frame[1] = right;
                    let optimized_exit = run(&optimized, &mut frame, false);
                    let mut baseline_frame = [0u64; 64];
                    baseline_frame[0] = left;
                    baseline_frame[1] = right;
                    let (baseline_exit, _) =
                        machine.run(baseline_entry, &mut baseline_frame, 0, false, &mut (), &[]);
                    assert_eq!(optimized_exit, baseline_exit, "{what}");
                    assert_eq!((frame[0], frame[1]), (left, right), "{what}: operands kept");
                }
            }
        }
    }

    /// A lazy slot's getter of own slot 1, its initializer a send, as a
    /// copy customized at an application whose own slots start at field
    /// 3: its slot is field 4.
    fn customized_lazy_getter() -> Snapshot {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                Instruction::ReturnSlotIfFilled { own_index: 1 },
                Instruction::LoadSelf { destination: 14 },
                test_send(14, 14, 15),
                Instruction::InitializeSlot {
                    source: 15,
                    own_index: 1,
                },
                Instruction::Return { register: 15 },
            ],
            0,
        );
        let id = crate::mixin::DispatchId::from_bits(7);
        snapshot.customization = Some(Customization {
            key: crate::jit::CustomizationKey {
                receiver: id,
                entered: id,
            },
            own_slot_base: 3,
            entered_level: crate::jit::optimizing::snapshot::KnownLevel {
                word: 0x39,
                length: 3,
            },
        });
        snapshot
    }

    /// `customized_lazy_getter` run on a receiver whose field 4 holds
    /// `slot`, in an object space of its own.
    fn run_lazy_getter(slot: u64) -> (MachineExit, [u64; 64]) {
        let optimized = compile(
            &customized_lazy_getter(),
            MacroAssembler::new(Abi::host()),
            BodyRole::Method,
            false,
            Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        let fields = crate::heap::Heap::machine_layout().fields_displacement;
        let receiver: usize = 64;
        let mut object_space = vec![Immediate::NIL.bits(); 64];
        let field = (receiver + usize::try_from(fields).expect("positive")) / 8 + 4;
        object_space[field] = slot;
        let mut machine = Machine::new();
        machine.set_block_word(
            BlockWord::ObjectSpaceBase,
            object_space.as_mut_ptr().expose_provenance() as u64,
        );
        let start = machine.install(&optimized.code);
        let entry = ns_memory::CodeOffset(start.0 + optimized.push_entry);
        machine.lay_frames(0, optimized.layout.extent);
        let mut frame = [0u64; 64];
        frame[usize::from(crate::heap::Heap::receiver_register(0))] =
            u64::try_from(receiver).expect("small");
        let exit = machine.run(entry, &mut frame, 0, false, &mut (), &[]).0;
        (exit, frame)
    }

    /// A copy's lazy getter reads its slot at the fixed field its key's
    /// entered level gives, with no guard: a filled slot is returned, and
    /// an empty one goes on to the initializer, whose send exits here.
    #[test]
    fn a_copy_s_lazy_getter_returns_its_filled_slot_and_computes_an_empty_one() {
        assert_eq!(
            run_lazy_getter(small_integer(42)).0,
            MachineExit::Returned {
                value: small_integer(42)
            }
        );
        let (exit, frame) = run_lazy_getter(Immediate::NIL.bits());
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 2 });
        assert_eq!(frame[14], 64, "the receiver, written back for the send");
    }

    /// Every body of the corpus and of the shipped library that reads an
    /// own slot compiles as a customized copy under every ABI.
    #[test]
    fn a_customized_copy_assembles_under_every_abi() {
        let customization = customized_lazy_getter().customization;
        let mut compiled = 0;
        for mut snapshot in corpus_of_bodies()
            .into_iter()
            .chain(shipped_bodies())
            .chain([customized_lazy_getter()])
        {
            let reads_a_slot = snapshot.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    SnapshotInstruction::LoadOwnSlot { .. }
                        | SnapshotInstruction::ReturnSlotIfFilled { .. }
                )
            });
            if !reads_a_slot {
                continue;
            }
            snapshot.feedback_base = FeedbackBase::from_raw(0);
            snapshot.customization = customization;
            for abi in [Abi::Aapcs64, Abi::Windows64, Abi::SystemV] {
                compile(
                    &snapshot,
                    MacroAssembler::new(abi),
                    role_of(&snapshot),
                    false,
                    Speculation::Traps,
                )
                .unwrap_or_else(|refusal| panic!("refused under {abi:?}: {refusal:?}"));
            }
            compiled += 1;
        }
        assert!(compiled > 1, "the library's lazy getters among them");
    }

    /// The role a body of `snapshot`'s kind is compiled as.
    fn role_of(snapshot: &Snapshot) -> BodyRole {
        match snapshot.facts.kind {
            crate::bytecode::CodeKind::Method => BodyRole::Method,
            crate::bytecode::CodeKind::Block => BodyRole::Block,
            crate::bytecode::CodeKind::Initializer => BodyRole::Initializer,
            crate::bytecode::CodeKind::SuperclassClause => BodyRole::EnteredOnly,
        }
    }

    /// Every body of the corpus and of the shipped library, its sends
    /// cached, compiles under every ABI: AArch64's, which no test here
    /// runs, included.
    #[test]
    fn an_optimized_body_assembles_for_aapcs64() {
        for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
            snapshot.feedback_base = FeedbackBase::from_raw(0);
            let closures = snapshot
                .instructions
                .iter()
                .filter(|instruction| {
                    matches!(instruction, SnapshotInstruction::MakeClosure { .. })
                })
                .count();
            for abi in [Abi::Aapcs64, Abi::Windows64, Abi::SystemV] {
                let role = role_of(&snapshot);
                let optimized = compile(
                    &snapshot,
                    MacroAssembler::new(abi),
                    role,
                    false,
                    Speculation::Traps,
                )
                .unwrap_or_else(|refusal| panic!("refused under {abi:?}: {refusal:?}"));
                let length = u32::try_from(optimized.code.bytes.len()).expect("small");
                for (label, program_counter) in &optimized.returns {
                    let offset = optimized.code.label_offsets[label.index()].expect("bound");
                    assert!(offset <= length);
                    assert!(
                        snapshot.instructions[*program_counter as usize]
                            .argument_slots()
                            .is_some()
                            || matches!(
                                snapshot.instructions[*program_counter as usize],
                                SnapshotInstruction::InitializeInstance { .. }
                                    | SnapshotInstruction::ResolveFuture { .. }
                            ),
                        "a return address is a call's"
                    );
                }
                if let Some(words) = &optimized.words {
                    assert!(words.start < words.end && words.end <= length);
                }
                assert!(optimized.push_entry < length);
                assert!(
                    !optimized.reifies || closures > 0,
                    "only a copy that makes a closure may reify its frame"
                );
                assert!(optimized.metadata.points.iter().all(|point| {
                    (point.scopes[0].program_counter as usize) < snapshot.instructions.len()
                }));
            }
        }
    }

    /// Every tree of the inlining corpus compiles with its inlined scopes
    /// -- their type-cases, entries, returns and frame nodes at their
    /// scopes' offsets -- under AArch64's convention, which no test here
    /// runs, and every address recorded with an interrupt point lies in
    /// the code and names a point inside an inlined scope or one where a
    /// block the copy eliminated is live; and so does a tree whose plan
    /// eliminates both of its blocks, each passed to an inlined callee
    /// that only sends it `value:` (`TWO_ELIMINATED_BLOCKS`), which
    /// compiles with both eliminated. The corpus's synthetic feedback is
    /// drawn from the content of the JIT's goldens' bodies
    /// (`inlining_corpus`), so how many blocks it eliminates is no
    /// property of the compiler: the dedicated tree is.
    #[test]
    fn an_inlined_body_assembles_for_aapcs64() {
        let assembles = |tree: &crate::jit::optimizing::tree::SnapshotTree| {
            let optimized = crate::jit::optimizing::compile_tree(
                tree,
                MacroAssembler::new(Abi::Aapcs64),
                role_of(&tree.root),
                false,
                Speculation::Traps,
            )
            .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
            let length = u32::try_from(optimized.code.bytes.len()).expect("small");
            for (offset, point) in &optimized.sites {
                assert!(*offset <= length);
                assert!((*point as usize) < optimized.metadata.points.len());
            }
            optimized
        };
        let mut inlined = 0;
        for tree in crate::jit::optimizing::inlining_corpus() {
            if assembles(&tree).deepest_chain > 0 {
                inlined += 1;
            }
        }
        assert!(inlined > 10, "{inlined} trees inline");
        let tree = crate::jit::optimizing::tree_of_run(TWO_ELIMINATED_BLOCKS, "run");
        let optimized = assembles(&tree);
        assert_eq!(optimized.eliminated.len(), 2);
        assert!(
            optimized
                .metadata
                .points
                .iter()
                .any(|point| point.holds_eliminated_blocks())
        );
    }

    /// Two blocks, each passed to `apply:`, which only sends it `value:`:
    /// the plan inlines `apply:` at both sends and eliminates both blocks.
    const TWO_ELIMINATED_BLOCKS: &str = indoc::indoc! {"
        class TwoBlocks = () (
          public apply: aBlock = (
            ^aBlock value: 3
          )
          public run = (
            ^(self apply: [:each | each + 1]) + (self apply: [:each | each * 2])
          )
        )
    "};

    /// Annotating changes no byte of optimized code, over two bodies: one of
    /// inlined scopes and eliminated blocks, and a loop of inlined sends that
    /// multiply and add floats. `positions_ascend_and_cover_the_code` says it of the whole
    /// corpus, which the commit gate leaves to GitHub.
    #[test]
    fn annotating_changes_no_byte_of_optimized_code() {
        const LOOP_OF_FLOATS: &str = indoc::indoc! {"
            class LoopOfFloats = () (
              public half: value = (
                ^value * 0.5
              )
              public run = (
                | sum ::= 0.0. |
                1 to: 20 do: [:index | sum:: sum + (self half: index)].
                ^sum
              )
            )
        "};
        for source in [TWO_ELIMINATED_BLOCKS, LOOP_OF_FLOATS] {
            let tree = crate::jit::optimizing::tree_of_run(source, "run");
            let compiled = |annotating: bool| {
                let mut macro_assembler = MacroAssembler::new(Abi::host());
                macro_assembler.set_annotating(annotating);
                crate::jit::optimizing::compile_tree(
                    &tree,
                    macro_assembler,
                    role_of(&tree.root),
                    false,
                    Speculation::Traps,
                )
                .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
            };
            let (plain, listed) = (compiled(false), compiled(true));
            assert!(plain.deepest_chain > 0, "a send is inlined");
            assert_eq!(plain.code.bytes, listed.code.bytes);
            assert!(plain.annotations.is_empty() && !listed.annotations.is_empty());
        }
    }

    /// A listing's positions cover the code: annotated, every tree of the
    /// inlining corpus lists a position at its first byte, then one at
    /// each offset where the scope or program counter changes, ascending
    /// and below the code's end, each naming a scope the copy laid out
    /// and an instruction of its body -- inlined scopes' among them -- and
    /// the annotations change no byte of the code.
    #[test]
    fn positions_ascend_and_cover_the_code() {
        use crate::trace_events::Position;

        let mut inlined_positions = 0usize;
        for tree in crate::jit::optimizing::inlining_corpus() {
            let compiled = |annotating: bool| {
                let mut macro_assembler = MacroAssembler::new(Abi::host());
                macro_assembler.set_annotating(annotating);
                crate::jit::optimizing::compile_tree(
                    &tree,
                    macro_assembler,
                    role_of(&tree.root),
                    false,
                    Speculation::Traps,
                )
                .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
            };
            let (plain, listed) = (compiled(false), compiled(true));
            assert_eq!(plain.code.bytes, listed.code.bytes);
            assert!(plain.positions.is_empty() && plain.annotations.is_empty());
            let code_end = listed.words.as_ref().map_or_else(
                || u32::try_from(listed.code.bytes.len()).expect("small"),
                |words| words.start,
            );
            let laid_out: Vec<&super::LaidOutScope> = listed.scopes.iter().flatten().collect();
            assert_eq!(listed.positions.first().map(|(offset, _)| *offset), Some(0));
            assert!(
                listed
                    .positions
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 != pair[1].1),
                "{:?}",
                listed.positions
            );
            for (offset, position) in &listed.positions {
                assert!(*offset < code_end, "{offset} past the code");
                if let Position::Instruction {
                    scope,
                    program_counter,
                } = position
                {
                    let body = laid_out
                        .get(*scope as usize)
                        .unwrap_or_else(|| panic!("s{scope} is no scope laid out"));
                    let snapshot = if *scope == 0 {
                        &tree.root
                    } else {
                        tree.snapshot_of(body.code_id)
                            .expect("every scope's body is snapshotted")
                    };
                    assert!((*program_counter as usize) < snapshot.instructions.len());
                    if *scope > 0 {
                        inlined_positions += 1;
                    }
                }
            }
        }
        assert!(inlined_positions > 0, "the corpus inlines");
    }

    /// `r17 := r0 + r1. r18 := r17 < r2. ^r18`, each operation's fallback
    /// an uncached send, whose site `unrun` records as never run.
    fn add_then_compare(unrun: bool) -> Snapshot {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 17,
                    left: 0,
                    right: 1,
                    target: 3,
                },
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Less,
                    destination: 18,
                    left: 17,
                    right: 2,
                    target: 5,
                },
                Instruction::Return { register: 18 },
                test_send(0, 1, 17),
                Instruction::Jump { target: 1 },
                test_send(17, 2, 18),
                Instruction::Return { register: 18 },
            ],
            3,
        );
        if unrun {
            unrun_site(&mut snapshot, 0, 0);
            unrun_site(&mut snapshot, 1, 1);
        }
        snapshot
    }

    /// The tag tests `snapshot`'s optimized code holds under `speculation`.
    fn tag_tests(snapshot: &Snapshot, speculation: Speculation) -> usize {
        compile(
            snapshot,
            MacroAssembler::new(Abi::host()),
            BodyRole::Method,
            false,
            speculation,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
        .small_integer_tag_tests
    }

    /// The sum's fast path, whose failure traps, answers a
    /// `SmallInteger` wherever control goes on past it, so the comparison
    /// tests only `r2`'s tag; with a fallback, or with no speculation, the
    /// sum merges with its send's answer and is tested again.
    #[test]
    fn a_result_known_to_be_a_small_integer_is_not_tested_again() {
        assert_eq!(tag_tests(&add_then_compare(true), Speculation::Traps), 3);
        assert_eq!(tag_tests(&add_then_compare(false), Speculation::Traps), 4);
        assert_eq!(tag_tests(&add_then_compare(true), Speculation::None), 4);
    }

    /// A trap goes where the fallback would: every register the frame needs
    /// where the description says, the destination untouched, and the exit
    /// naming the instruction to run again and the site the speculation
    /// rested on. Nothing is stored on the way.
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn an_overflow_whose_fallback_never_ran_traps_with_the_frame_described() {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                literal(14, SMALL_INTEGER_MAX),
                Instruction::LoadSelf { destination: 15 },
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 16,
                    left: 14,
                    right: 14,
                    target: 4,
                },
                Instruction::Return { register: 16 },
                test_send(14, 14, 16),
                Instruction::Return { register: 16 },
            ],
            0,
        );
        unrun_site(&mut snapshot, 2, 5);
        let mut frame = [0u64; 64];
        let receiver = usize::from(crate::heap::Heap::receiver_register(0));
        frame[receiver] = 0x40;
        frame[16] = 0x5A5A;
        frame[14] = 0x5A5A;
        let (exit, held) = run_to_a_trap(&snapshot, &mut frame);
        assert_eq!(
            exit,
            MachineExit::Trap {
                program_counter: 2,
                site: 5
            }
        );
        assert!(
            held.contains(&(14, small_integer(SMALL_INTEGER_MAX))),
            "{held:x?}"
        );
        assert_eq!(frame[14], 0x5A5A, "the way out stores nothing");
        assert_eq!(frame[16], 0x5A5A, "the fast path wrote nothing");
        // On operands it answers, it answers.
        snapshot.instructions[0] =
            SnapshotInstruction::of_unclosed(&literal(14, 20)).expect("a literal");
        let mut frame = [0u64; 64];
        assert_eq!(
            run(&snapshot, &mut frame, false),
            MachineExit::Returned {
                value: small_integer(40)
            }
        );
    }

    /// `^r0 ifTrue: [1] ifFalse: [2]`, whose non-Boolean way never ran,
    /// answers on a Boolean and traps at the conditional on anything else.
    #[test]
    fn a_non_boolean_whose_way_never_ran_traps_at_the_conditional() {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                Instruction::JumpIfNotBoolean {
                    register: 0,
                    target: 6,
                },
                Instruction::BranchIfFalse {
                    register: 0,
                    target: 4,
                },
                literal(16, 1),
                Instruction::Return { register: 16 },
                literal(16, 2),
                Instruction::Return { register: 16 },
                test_send(0, 0, 16),
                Instruction::Return { register: 16 },
            ],
            1,
        );
        unrun_site(&mut snapshot, 0, 3);
        for (condition, answer) in [(true, 1), (false, 2)] {
            let mut frame = [0u64; 64];
            frame[0] = boolean(condition);
            assert_eq!(
                run(&snapshot, &mut frame, false),
                MachineExit::Returned {
                    value: small_integer(answer)
                }
            );
        }
        let mut frame = [0u64; 64];
        frame[0] = Immediate::NIL.bits();
        assert_eq!(
            run(&snapshot, &mut frame, false),
            MachineExit::Trap {
                program_counter: 0,
                site: 3
            }
        );
    }

    /// A send never executed is not made: its block traps at it, its
    /// arguments where the description says.
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn a_send_never_executed_traps_with_its_arguments_described() {
        let mut snapshot = test_snapshot_with_arguments(
            vec![
                literal(14, 7),
                test_send(14, 14, 15),
                Instruction::Return { register: 15 },
            ],
            0,
        );
        unrun_site(&mut snapshot, 1, 2);
        let mut frame = [0u64; 64];
        let (exit, held) = run_to_a_trap(&snapshot, &mut frame);
        assert_eq!(
            exit,
            MachineExit::Trap {
                program_counter: 1,
                site: 2
            }
        );
        assert!(held.contains(&(14, small_integer(7))), "{held:x?}");
    }

    /// Every body of the corpus and of the shipped library, every site
    /// recorded as never run, compiles with its traps under every ABI.
    #[test]
    fn a_speculating_body_assembles_under_every_abi() {
        for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
            snapshot.feedback_base = FeedbackBase::from_raw(0);
            unrun_every_site(&mut snapshot);
            for abi in [Abi::Aapcs64, Abi::Windows64, Abi::SystemV] {
                compile(
                    &snapshot,
                    MacroAssembler::new(abi),
                    role_of(&snapshot),
                    false,
                    Speculation::Traps,
                )
                .unwrap_or_else(|refusal| panic!("refused under {abi:?}: {refusal:?}"));
            }
        }
    }

    /// A tree whose root, taking two arguments, sends `selector` to its
    /// argument 0 with `arguments` of its own, its site 0 cached for each
    /// of `cached`: a guard number of `test_receiver` and the callee it
    /// reached, an arm always inlined.
    fn always_inlined_tree(
        selector: &str,
        arguments: Vec<u16>,
        cached: Vec<(u32, crate::jit::optimizing::tree::CalleeFacts)>,
    ) -> crate::jit::optimizing::tree::SnapshotTree {
        let mut root = test_snapshot_with_arguments(
            vec![
                Instruction::SendPublic {
                    selector: crate::Symbol::intern(selector),
                    receiver_register: 0,
                    argument_base: 21,
                    argument_sources: arguments,
                    destination: 16,
                    call_site: crate::bytecode::CallSite { number: 0 },
                },
                Instruction::Return { register: 16 },
            ],
            2,
        );
        crate::jit::optimizing::ran_site(&mut root, 0, 0);
        let code_id = root.code_id;
        crate::jit::optimizing::test_tree(
            root,
            vec![(
                code_id,
                0,
                cached
                    .into_iter()
                    .map(|(guard, callee)| {
                        (crate::jit::optimizing::test_receiver(guard, 1, 0), callee)
                    })
                    .collect(),
            )],
            Vec::new(),
        )
    }

    /// The dispatch id `test_receiver(guard, ..)` names, as a guard word.
    fn guard_word(guard: u32) -> u64 {
        u64::from(guard + crate::mixin::DispatchId::FIRST_MINTED)
    }

    /// `tree` compiled for the host and run from the push's entry on a
    /// frame whose arguments are `first` and `second`, every immediate of
    /// `immediates` -- its index and the guard and class words the machine
    /// words hold for it -- set.
    fn run_tree(
        tree: &crate::jit::optimizing::tree::SnapshotTree,
        (first, second): (u64, u64),
        immediates: &[(u64, u64, u64)],
    ) -> MachineExit {
        use crate::heap::machine_words::MachineWord;
        let optimized = crate::jit::optimizing::compile_tree(
            tree,
            MacroAssembler::new(Abi::host()),
            BodyRole::Method,
            false,
            Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        let mut machine = Machine::new();
        for (index, guard, class) in immediates {
            let index = usize::try_from(*index).expect("small");
            machine.set_machine_word(MachineWord::ImmediateGuard(index), *guard);
            machine.set_machine_word(MachineWord::ImmediateClass(index), *class);
        }
        let start = machine.install(&optimized.code);
        let entry = ns_memory::CodeOffset(start.0 + optimized.push_entry);
        machine.lay_frames(tree.root.facts.argument_count, optimized.layout.extent);
        let mut frame = [0u64; 64];
        frame[0] = first;
        frame[1] = second;
        machine
            .run(entry, &mut frame, 0, false, &mut (), &walking_leaves())
            .0
    }

    /// A table of leaves for a body the run loop entered that calls none
    /// but the exit's walk, which finds nothing to materialize: the frame
    /// is the run loop's.
    fn walking_leaves() -> Vec<ns_memory::Leaf<()>> {
        fn unexpected(_context: &mut (), _arguments: [u64; 3]) -> u64 {
            panic!("no leaf but the exit's walk is called");
        }
        fn nothing_to_materialize(_context: &mut (), _arguments: [u64; 3]) -> u64 {
            0
        }
        let walk = crate::jit::leaves::Leaf::WalkExit.index().0 as usize;
        (0..=walk)
            .map(|index| {
                if index == walk {
                    nothing_to_materialize as ns_memory::Leaf<()>
                } else {
                    unexpected
                }
            })
            .collect()
    }

    /// A `SmallInteger`'s `+` always inlined at a send that is no fast
    /// path's fallback -- which no lowering of this compiler emits, only an
    /// image's code can hold -- answers the sum, and traps at the send,
    /// running it again in the interpreter, on an overflow and on an
    /// argument that is no `SmallInteger`.
    #[test]
    fn an_inlined_integer_arm_answers_and_traps_at_its_send() {
        use crate::builtins::primitive::{IntegerPrimitive, Primitive};
        let tree = always_inlined_tree(
            "+",
            vec![1],
            vec![(
                1,
                crate::jit::optimizing::tree::CalleeFacts::Primitive(Primitive::Integer(
                    IntegerPrimitive::Add,
                )),
            )],
        );
        let index = crate::heap::Heap::machine_layout().small_integer_index;
        let integers = [(index, guard_word(1), 0)];
        assert_eq!(
            run_tree(&tree, (small_integer(37), small_integer(5)), &integers),
            MachineExit::Returned {
                value: small_integer(42)
            }
        );
        let trap = MachineExit::Trap {
            program_counter: 0,
            site: 0,
        };
        assert_eq!(
            run_tree(
                &tree,
                (small_integer(SMALL_INTEGER_MAX), small_integer(1)),
                &integers
            ),
            trap
        );
        assert_eq!(
            run_tree(&tree, (small_integer(1), Immediate::NIL.bits()), &integers),
            trap
        );
    }

    fn small_float(value: f64) -> u64 {
        Immediate::small_float(value).expect("a SmallFloat").bits()
    }

    /// `Float>>+` always inlined answers the sum of two `Float`s and of a
    /// `Float` and a `SmallInteger` in machine code, and traps at its send,
    /// running it again in the interpreter, on an argument it does not
    /// take.
    #[test]
    fn an_inlined_float_arm_answers_and_traps_at_its_send() {
        use crate::builtins::primitive::{FloatPrimitive, Primitive};
        let tree = always_inlined_tree(
            "+",
            vec![1],
            vec![(
                2,
                crate::jit::optimizing::tree::CalleeFacts::Primitive(Primitive::Float(
                    FloatPrimitive::Add,
                )),
            )],
        );
        let index = crate::heap::Heap::machine_layout().small_float_index;
        let floats = [(index, guard_word(2), 0)];
        assert_eq!(
            run_tree(&tree, (small_float(1.5), small_float(2.25)), &floats),
            MachineExit::Returned {
                value: small_float(3.75)
            }
        );
        assert_eq!(
            run_tree(&tree, (small_float(1.5), small_integer(2)), &floats),
            MachineExit::Returned {
                value: small_float(3.5)
            }
        );
        assert_eq!(
            run_tree(&tree, (small_float(1.5), Immediate::NIL.bits()), &floats),
            MachineExit::Trap {
                program_counter: 0,
                site: 0,
            }
        );
    }

    /// A `SmallInteger`'s `+` always inlined takes a `Float` argument in
    /// its mixed operation, out of line, where its fast path fails, and
    /// traps only where that declines too: on an overflow, whose argument
    /// is no `Float`.
    #[test]
    fn an_inlined_integer_arm_takes_a_float_argument() {
        use crate::builtins::primitive::{IntegerPrimitive, Primitive};
        let tree = always_inlined_tree(
            "+",
            vec![1],
            vec![(
                1,
                crate::jit::optimizing::tree::CalleeFacts::Primitive(Primitive::Integer(
                    IntegerPrimitive::Add,
                )),
            )],
        );
        let index = crate::heap::Heap::machine_layout().small_integer_index;
        let integers = [(index, guard_word(1), 0)];
        assert_eq!(
            run_tree(&tree, (small_integer(3), small_float(0.5)), &integers),
            MachineExit::Returned {
                value: small_float(3.5)
            }
        );
        assert_eq!(
            run_tree(&tree, (small_integer(37), small_integer(5)), &integers),
            MachineExit::Returned {
                value: small_integer(42)
            }
        );
        assert_eq!(
            run_tree(
                &tree,
                (small_integer(SMALL_INTEGER_MAX), small_integer(1)),
                &integers
            ),
            MachineExit::Trap {
                program_counter: 0,
                site: 0,
            }
        );
    }

    /// `class` always inlined answers an immediate's class from the machine
    /// words, a `SmallInteger`'s and a `SmallFloat`'s each its own -- the
    /// immediates this VM has besides the constants -- with no leaf.
    #[test]
    fn an_inlined_class_of_an_immediate_reads_the_machine_words() {
        use crate::builtins::primitive::{ObjectPrimitive, Primitive};
        let class = || {
            crate::jit::optimizing::tree::CalleeFacts::Primitive(Primitive::Object(
                ObjectPrimitive::Class,
            ))
        };
        let tree = always_inlined_tree("class", Vec::new(), vec![(1, class()), (2, class())]);
        let layout = crate::heap::Heap::machine_layout();
        let immediates = [
            (layout.small_integer_index, guard_word(1), 0x1110),
            (layout.small_float_index, guard_word(2), 0x2220),
        ];
        assert_eq!(
            run_tree(&tree, (small_integer(3), 0), &immediates),
            MachineExit::Returned { value: 0x1110 }
        );
        let float = Immediate::small_float(1.5).expect("a SmallFloat").bits();
        assert_eq!(
            run_tree(&tree, (float, 0), &immediates),
            MachineExit::Returned { value: 0x2220 }
        );
    }
}
