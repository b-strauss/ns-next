//! The graph builder (`docs/design/execution.md`, "One tier, an SSA
//! graph, the macro assembler"): one pass over a body's instructions in
//! order, abstractly interpreting its registers -- each register mapped to
//! the value that last defined it -- with a block at every jump target and
//! after every instruction that jumps or stops, and a phi where blocks
//! meet that disagree on a register.
//!
//! A register keeps its value until an instruction writes it, whatever
//! runs between: a send leaves every register but its destination as it
//! is, so the graph reads a value again nowhere (`allocate` says where it
//! lies meanwhile). The one exception is a register a block names by
//! reference (`Graph::shared`), which a send may write: each assignment
//! stores it into its own frame word at once (`Node::StoreShared`), so that
//! the word is current everywhere, and past a frame node or a merge the
//! register is read from there again (`Node::FrameRead`). No merge takes a
//! phi for one.
//!
//! Two facts about the body are found before the pass, both from the
//! instructions alone: which registers a description names at each block's
//! top (`FrameAt::unnamed`), which are all that anything past it reads, so
//! that a phi is made only for one of those, and which registers a loop
//! writes, so that its head takes a phi for each of those it needs before
//! its back edges are seen.
//!
//! **Inlined scopes.** A compile that inlines (`build_inlined`) lays its
//! scopes' instructions out as one body before the pass (`Flat`): at a
//! send the plan inlines, each arm's callee's instructions follow the
//! send's type-case, their registers numbered physically -- register `r`
//! of a scope at `offset` is the frame's `offset + r`, where the
//! interpreter would push its activation -- each preceded by the scope's
//! entry, which binds its parameters to the send's arguments, its receiver
//! and current class (`HeaderBinding`) and its named temporaries to `nil`,
//! and each `Return` a jump to the instruction after the send that binds
//! the send's destination, where the returns meet in a phi. The pass then
//! runs over that body as over any other, so every rule above holds of
//! the physical frame.
//!
//! **Blocks.** A block the plan eliminates (`plan::BlockPlan::Eliminated`)
//! is made by nothing: its `MakeClosure` binds its destination to a value
//! no machine code reads (`Node::EliminatedBlock`), `nil` in every frame
//! word bound to it, which the exit that finds the block live replaces with
//! the closure it makes. A `value` send of it is its block's scope, laid
//! out where the interpreter would push the closure's activation, entered
//! as the push enters it -- its parameters the send's arguments, its
//! receiver and current class its home's, its copied values what its
//! home's registers hold, which the plan keeps unwritten while it lives --
//! its outer locals its homes' registers, and its `^` a jump to the return
//! of its home that is no block's, all of them scopes of the compile.
//!
//! **Callees always inlined.** An arm whose callee the plan always
//! inlines (`AlwaysInlined`) -- an accessor, a quick method, a lazy slot's
//! getter, `==`, `class`, `SmallInteger` arithmetic and an `Array`'s or a
//! `ByteArray`'s `at:` and `at:put:` -- is no scope: its step lies in its
//! sender at the send (`Step::Always`), its simple nodes compute what the
//! callee answers, and it binds the send's argument slots and destination
//! as the interpreter's send leaves them. Every check such a callee makes
//! -- a lazy slot unfilled, an index out of bounds, an object of another
//! kind, an operand of no known answer -- is a trap that runs the send
//! again in the interpreter, which decides it and raises its own error;
//! so an arm with a check is expressed only in a copy that speculates,
//! at a site that never trapped (`Laying::expressed`).

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use crate::builtins::primitive::{
    BytePrimitive, CollectionPrimitive, IntegerPrimitive, ObjectPrimitive, Primitive,
    StringPrimitive, ValuePrimitive,
};
use crate::bytecode::leftovers::SortedRanges;
use crate::bytecode::{HEADER_REGISTERS, IntegerOperation};
use crate::heap::{ApplicationIndex, Heap, Immediate, Word};
use crate::jit::Refusal;
use crate::jit::arrivals::{Arrived, LoopArrivals};
use crate::jit::float_operations::{FloatOperation, FloatReceiver};
use crate::jit::integer_operations::{IntegerRowOperation, SmallIntegerOperation};
use crate::mixin::{DispatchId, QuickConstant};
use crate::types::BuiltinClass;

use super::Speculation;
use super::graph::{
    Block, BlockId, ByCounter, ClassRecipe, ClassStart, End, EnteredLevel, FRAME_BOUND, FrameAt,
    Graph, GraphScope, HeaderBinding, IndexedKind, LoadKind, MadeBlock, Node, Phi, ScopeId,
    SharingState, SharingWay, SizedKind, Split, Standing, StandingPlace, StepStarts, ValueId,
    ValueKind, WayId,
};
use super::plan::{AlwaysInlined, ArmPlan, BlockPlan, EliminatedId, FallThrough, InliningPlan};
use super::snapshot::{RangesLeft, Snapshot, SnapshotInstruction};
use super::split::{self, Holds, Runs};
use super::tree::SnapshotTree;
use super::verify::immediate_dominators;
use super::ways::EliminatedBefore;

/// The input of a loop head's phi whose back edge is not seen yet.
const UNFILLED: ValueId = ValueId(u32::MAX);

/// The first absolute field index a customized copy does not read as a
/// simple node: past it a field's displacement from its object might not
/// fit a load's, and the template, which computes the address, reads it.
const FIXED_FIELD_LIMIT: u32 = 1 << 24;

/// The most registers times steps a graph may have. The passes keep
/// something of every register at many of the steps -- an interrupt point
/// where the register is (`metadata::ScopeAtPoint`), a block's top what it
/// binds otherwise than others do (`liveness::EntryBindings`) -- and
/// nothing else bounds the product: a body may have 65,535 of either.
/// Counted with the graph's highest register at every step, whatever scope
/// it lies in: the most there can be, asked before any is kept.
///
/// A unit took at most 40 bytes in the bodies measured, float operations
/// among many live registers the most, so one compile holds at most about
/// 320 MiB of them.
pub(crate) const REGISTER_STEPS_LIMIT: u64 = 1 << 23;

/// The graph of `snapshot`'s body. Only the blocks reachable from the
/// body's first instruction are built: an unreachable block has no
/// register state to start from -- nothing defines its registers -- and
/// never runs, so keeping it would mean inventing one. A body whose first
/// instruction heads a loop is given an entry block of its own, with no
/// instruction, so that the head's phis have an input for the entry.
///
/// Under `Speculation::Traps` a site the feedback says never ran is a
/// guard (`Guard`): an integer fast path whose fallback never ran has no
/// fallback, a conditional whose non-Boolean way never ran no third way,
/// and a send never executed ends its block; each traps where the
/// speculation fails. A value's kind (`ValueKind`) is tracked, so that a
/// known `SmallInteger` operand tests no tag and a known Boolean
/// condition has no third way: `JumpIfNotBoolean`'s, a block of its own,
/// is dropped by building the graph again without it, until no known
/// Boolean condition is left with one. Under `Speculation::None` the graph
/// is stage 1's: every fallback, third way and send kept, and every value
/// of no known kind. The JIT builds every body as `build_inlined`'s root,
/// which lays one that inlines nothing out as this does.
#[cfg(test)]
pub(crate) fn build(snapshot: &Snapshot, speculation: Speculation) -> Graph {
    let mut flat = Flat::of_snapshot(snapshot);
    let name_registers = |flat: &mut Flat<'_>| {
        (flat.name_registers(&RangesLeft::of_a_compile(), speculation))
            .expect("a hand-made body has few registers");
    };
    name_registers(&mut flat);
    #[cfg_attr(
        not(ns_jit),
        expect(unused_mut, reason = "without a JIT no frame is laid out")
    )]
    let mut graph = build_flat(&flat, speculation);
    #[cfg(ns_jit)]
    graph.lay_out(snapshot.facts.window_end().into(), snapshot.own_class);
    let (reifying, retaining) = graph.makes_own_block();
    if !reifying {
        return graph;
    }
    let named = super::tree::named_of_snapshot(snapshot);
    flat.reifying = true;
    if retaining {
        flat.shared = named;
        flat.retaining = true;
        name_registers(&mut flat);
    }
    let mut graph = build_flat(&flat, speculation);
    #[cfg(ns_jit)]
    graph.lay_out(snapshot.facts.window_end().into(), snapshot.own_class);
    graph.takes_kept_blocks = takes_kept_blocks(&graph, &graph.shared);
    graph
}

/// The graph of `tree`'s root with the scopes `plan` inlines
/// (`docs/design/execution.md`, "Inlining"), laid out as one body
/// (`Flat::of_plan`) and built as `build` builds one. `speculation` is the
/// one the plan was made under: a type-case falls through to a trap only
/// where the plan says, which it says only for a copy that speculates.
/// A site whose arms the graph does not express yet -- an arm always
/// inlined, a lexical send's past depth 0, whose receiver the enclosing
/// object's walk finds -- is its send.
#[cfg(test)]
pub(crate) fn build_inlined(
    tree: &SnapshotTree,
    plan: &InliningPlan,
    speculation: Speculation,
) -> Graph {
    build_inlined_copy(tree, plan, speculation)
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
}

/// `build_inlined` with every value's representation chosen
/// (`represent::choose_representations`): a `Float` constant a
/// `Node::FloatConstant`, a float operation's result and the phis every
/// input of which is one -- a loop's checked at its entry -- `Float64`,
/// and a conversion before every use that needs a tagged word, as every
/// compile chooses them (`docs/design/execution.md`, "Numbers").
#[cfg(test)]
pub(crate) fn build_represented(
    tree: &SnapshotTree,
    plan: &InliningPlan,
    speculation: Speculation,
) -> Graph {
    let mut graph = build_inlined(tree, plan, speculation);
    super::represent::choose_representations(&mut graph, speculation);
    debug_assert!(
        super::verify::verify(&graph).is_ok(),
        "internal: the represented graph is refused: {:?}",
        super::verify::verify(&graph)
    );
    graph
}

/// The graph of `plan` over `tree`, whose code makes its own frame's object
/// where a `MakeClosure` of the body's own scope is one the plan creates and
/// the code reaches (`docs/design/execution.md`, "Optimized code makes its
/// own frame's object"; `Graph::reifying`). There the body's own returns --
/// `Return` and `ImplicitReturn` -- are frame nodes, whose template writes
/// the frame back first and divorces it if it has an object, as the
/// interpreter's pop does; a `^` of a block the copy eliminated whose home is
/// the body's own scope divorces it as the end that returns (`emit`'s
/// `return_divorced`), or, where blocks share registers with the code
/// (`Graph::shared`), as a frame node, so that what the code wrote into them
/// is in the frame's words when the divorce copies them; a
/// `ReturnSlotIfFilled` is a frame node too, whose template leaves a
/// filled slot's return from a reified frame to the interpreter
/// (`BodyAssembler::return_slot_if_filled`); and every instruction of the
/// body's own at which the interpreter stores its program counter
/// (`Instruction::stores_program_counter`) stores it first, whatever step
/// lowers it -- a template itself, any other step through
/// `Node::StoreProgramCounter`, as `Flat::stores_program_counter` decides
/// in one place: a send tested by a type-case, always inlined or entered
/// without a test, and a `MakeClosure` whose block the copy eliminated --
/// so that the frame object holds the one the interpreter's would. A graph
/// without such a node is built as if no block were ever made: its returns
/// and its cut-out frame gain nothing.
///
/// Whether the code reaches one is predicted from the ways the feedback
/// leaves (`own_blocks`), which answer no less than the graph builds; where
/// the graph turns out to reach fewer -- a conditional's third way falls to
/// a condition known to be a Boolean -- it is built once more without them,
/// so that a compile builds at most two. A fold made on the built graph may
/// cut a block off later (`represent::choose_representations`): the graph is
/// not built again for that, and goes on saying that it may make one.
///
/// Refused where the graph would have too many registers for its steps, or
/// the steps' dead registers are more than the snapshots left the compile
/// (`Flat::of_plan`).
pub(crate) fn build_inlined_copy(
    tree: &SnapshotTree,
    plan: &InliningPlan,
    speculation: Speculation,
) -> Result<Graph, Refusal> {
    debug_assert!(
        speculation == Speculation::Traps
            || plan
                .sites
                .values()
                .all(|site| site.fall_through != FallThrough::Trap),
        "internal: a copy that speculates nothing is planned with no trap"
    );
    let mut made = own_blocks(tree, plan, speculation);
    let mut flat = Flat::of_plan(tree, plan, speculation)?;
    flat.keep_ways_apart(plan.split_limit.into(), speculation);
    flat.retaining = made.1 || flat.arrives_over_the_limit();
    if flat.ways.len() > 1 && flat.name_registers(&tree.left, speculation).is_err() {
        // What each step more names was not left either.
        flat = Flat::of_plan(tree, plan, speculation)?;
        flat.keep_ways_apart(0, speculation);
        flat.retaining = made.1 || flat.arrives_over_the_limit();
    }
    if flat.ways.len() == 1 {
        flat.name_registers(&tree.left, speculation)?;
    }
    // A frame a block shares its registers with may arrive with an object.
    let root = &flat.graph_scopes[0];
    let over_limit = flat.arrives_over_the_limit();
    let arrives = over_limit
        || root.split == Split::Ways
            && (root.arrivals.iter()).any(|arrivals| arrivals.sharing == SharingState::Open);
    let retains = root.split == Split::Ways || root.eliminates_a_retaining_block();
    let mut graph = loop {
        flat.reifying = made.0 || arrives;
        flat.retaining = made.1 || over_limit;
        flat.shared = if flat.reifying && (flat.retaining || retains) {
            tree.root_named.clone()
        } else {
            SortedRanges::default()
        };
        let graph = build_flat(&flat, speculation);
        let reached = graph.makes_own_block();
        if reached == made {
            break graph;
        }
        assert!(
            (made.0 || !reached.0) && (made.1 || !reached.1),
            "internal: the graph makes a block no way the feedback leaves reaches"
        );
        if reached.1 != made.1 && !over_limit {
            flat.retaining = reached.1;
            flat.name_registers(&tree.left, speculation)?;
        }
        made = reached;
    };
    graph.float_guard = tree.float_guard();
    #[cfg(ns_jit)]
    graph.lay_out(
        (plan.deepest_extent).max(tree.root.facts.window_end().into()),
        tree.root.own_class,
    );
    graph.takes_kept_blocks = takes_kept_blocks(&graph, &tree.root_named);
    Ok(graph)
}

/// Whether the code of `tree`'s root under `plan` makes a block of the
/// body's own scope, and whether one that names registers by reference, by
/// the ways `compiled_ways` leaves it: one walk over the body.
fn own_blocks(tree: &SnapshotTree, plan: &InliningPlan, speculation: Speculation) -> (bool, bool) {
    let instructions = &tree.root.instructions;
    let makes = |instruction: &SnapshotInstruction| {
        matches!(instruction, SnapshotInstruction::MakeClosure { .. })
    };
    if !instructions.iter().any(makes) {
        return (false, false);
    }
    let ways = compiled_ways(&tree.root, false, speculation);
    let mut made = (false, false);
    for ((program_counter, instruction), way) in (0_u32..).zip(instructions).zip(ways) {
        let eliminated = matches!(
            plan.blocks.get(&(ScopeId::ROOT, program_counter)),
            Some(BlockPlan::Eliminated(_))
        );
        if makes(instruction) && way == CompiledWay::Runs && !eliminated {
            made = (true, made.1 || instruction.retains());
        }
    }
    made
}

/// Whether a frame that keeps its registers for a block made outside the
/// code of `graph` may go on where the code shares `named` with such a block,
/// every register it names. A block the compile eliminated must lie in none of
/// them, and copy the value of none: the plan held it to the blocks the code
/// makes alone, so that another could write the register the code takes for
/// the eliminated block's, or its value's, at any send: also where a way dropped
/// the block, and the code takes the register for a dropped variable's. One walk
/// over what the plan says the body's registers hold.
fn takes_kept_blocks(graph: &Graph, named: &SortedRanges) -> bool {
    let root = graph.scope(ScopeId::ROOT);
    let held = root.by_counter.ever_holding_a_block();
    let copied = root
        .makes
        .iter()
        .flat_map(|made| made.copied.iter().copied());
    held.chain(copied).all(|register| !named.contains(register))
}

/// The graph of `flat`, built as `build` says.
fn build_flat(flat: &Flat<'_>, speculation: Speculation) -> Graph {
    let count = flat.steps.len();
    // The conditionals built without their third way, their condition
    // being a known Boolean; and those a build refuted, which keep it.
    let mut known_boolean = vec![false; count];
    let mut refuted_boolean = vec![false; count];
    let graph = loop {
        let builder = Builder::new(flat, speculation, &known_boolean);
        let guards = builder.guards.clone();
        let last_steps: Vec<usize> = (builder.shapes.iter())
            .map(|shape| shape.instructions.end.saturating_sub(1))
            .collect();
        let mut graph = builder.build();
        if speculation == Speculation::None {
            graph.forget_kinds();
            break graph;
        }
        let (more, refuted) =
            drop_boolean_third_ways(&mut graph, &last_steps, &known_boolean, &guards);
        let more: Vec<usize> = more
            .into_iter()
            .filter(|index| !refuted_boolean[*index])
            .collect();
        if more.is_empty() && refuted.is_empty() {
            break graph;
        }
        for index in more {
            known_boolean[index] = true;
        }
        for index in refuted {
            known_boolean[index] = false;
            refuted_boolean[index] = true;
        }
    };
    debug_assert!(
        super::verify::verify(&graph).is_ok(),
        "internal: the built graph is refused: {:?}",
        super::verify::verify(&graph)
    );
    #[cfg(debug_assertions)]
    if let Some(reader) = eliminated_block_read(&graph) {
        panic!("internal: {reader} reads an eliminated block the plan let escape");
    }
    graph
}

/// What reads the value of a block the compile eliminated, other than a
/// move of it or a phi of it, if anything does: the plan lets such a
/// block be used only where the graph moves it, inlines its `value` or
/// traps (`plan::Planner::escapes`), so a node or an end that reads it --
/// a frame node, a return, an always-inlined callee's operand, a
/// type-case's receiver -- would read the `nil` it is emitted as.
#[cfg(debug_assertions)]
fn eliminated_block_read(graph: &Graph) -> Option<String> {
    let mut eliminated: std::collections::HashSet<ValueId> = graph
        .blocks
        .iter()
        .flat_map(|block| &block.nodes)
        .filter_map(|node| match node {
            Node::EliminatedBlock { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    // A phi of an eliminated block is the block on that way too.
    let mut changed = true;
    while changed {
        changed = false;
        for phi in graph.blocks.iter().flat_map(|block| &block.phis) {
            if !eliminated.contains(&phi.value)
                && phi.inputs.iter().any(|input| eliminated.contains(input))
            {
                eliminated.insert(phi.value);
                changed = true;
            }
        }
    }
    for (index, block) in graph.blocks.iter().enumerate() {
        for node in &block.nodes {
            if matches!(
                node,
                Node::Copy { .. } | Node::StoreShared { .. } | Node::EliminatedBlock { .. }
            ) {
                continue;
            }
            if node.uses().iter().any(|value| eliminated.contains(value)) {
                return Some(format!("{node:?} in block {index}"));
            }
        }
        let read = match &block.end {
            End::Branch { condition, .. } => Some(*condition),
            End::Return { value, .. } | End::ReturnUnlessNil { value, .. } => Some(*value),
            End::TypeCase { receiver, .. } => Some(*receiver),
            End::Jump(_)
            | End::Arrival { .. }
            | End::Frame
            | End::FrameJump { .. }
            | End::Trap { .. } => None,
        };
        if read.is_some_and(|value| eliminated.contains(&value)) {
            return Some(format!("{:?} of block {index}", block.end));
        }
    }
    None
}

/// Drops the third way of every branch of `graph` whose condition is a
/// known Boolean: in place where it is one of the other two ways, which
/// leaves the edges as they are. Answers the steps, a block's last each
/// (`last_steps`) -- the `JumpIfNotBoolean`s -- whose third way is a block of its own, which the
/// next build lays out without it, and of those `known_boolean` built
/// without one whose condition is no known Boolean after all and which no
/// guard of theirs (`guards`) traps for, which the next build gives it
/// back: a known Boolean seen in one build may not survive the blocks the
/// next lays out differently.
fn drop_boolean_third_ways(
    graph: &mut Graph,
    last_steps: &[usize],
    known_boolean: &[bool],
    guards: &[Guard],
) -> (Vec<usize>, Vec<usize>) {
    let kinds: Vec<ValueKind> = graph.values.iter().map(|value| value.kind).collect();
    let mut more = Vec::new();
    let mut refuted = Vec::new();
    for (block, index) in graph.blocks.iter_mut().zip(last_steps.iter().copied()) {
        let End::Branch {
            condition,
            if_true,
            if_false,
            not_boolean,
            ..
        } = &mut block.end
        else {
            continue;
        };
        let boolean = kinds[condition.index()] == ValueKind::Boolean;
        match *not_boolean {
            Some(third) if boolean => {
                if third == *if_true || third == *if_false {
                    *not_boolean = None;
                } else {
                    more.push(index);
                }
            }
            None if !boolean && known_boolean[index] && guards[index] != Guard::NotBoolean => {
                refuted.push(index);
            }
            _ => {}
        }
    }
    (more, refuted)
}

/// `build` under `Speculation::Traps`, as the JIT compiles: the passes'
/// tests' hand-written snapshots record no site, so that it builds no
/// guard in them.
#[cfg(test)]
pub(crate) fn build_speculating(snapshot: &Snapshot) -> Graph {
    build(snapshot, Speculation::Traps)
}

/// What the feedback lets the graph speculate at an instruction
/// (`docs/design/execution.md`, "Speculation", "Guards and traps"): only at a
/// site that neither ran nor trapped (`SiteFacts`), and only under
/// `Speculation::Traps`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Guard {
    /// The instruction keeps every way stage 1 gives it.
    #[default]
    None,
    /// An integer fast path whose fallback never ran: its failure traps.
    Fallback,
    /// A `JumpIfNotBoolean` whose non-Boolean way never ran: any other
    /// value traps.
    NotBoolean,
    /// A send never executed: the send itself traps.
    Send { site: u32 },
}

/// What a step becomes in the graph.
enum Kind {
    Constant {
        destination: u16,
        word: u64,
    },
    Receiver {
        destination: u16,
    },
    Copy {
        destination: u16,
        source: u16,
    },
    IntegerBinary {
        operation: IntegerOperation,
        destination: u16,
        left: u16,
        right: u16,
        /// Whether the fast path's failure traps (`Guard::Fallback`).
        trap: bool,
    },
    Return {
        register: u16,
    },
    /// A customized copy's own-slot read (`Node::OwnSlotLoad`).
    OwnSlotLoad {
        destination: u16,
        absolute_index: u32,
    },
    /// A customized copy's `ReturnSlotIfFilled` (`End::ReturnUnlessNil`).
    ReturnUnlessNil {
        absolute_index: u32,
    },
    Jump,
    /// A branch instruction, which goes to its target for one outcome and
    /// to the next instruction for the other two.
    Branch {
        register: u16,
        taken: Outcome,
        /// Whether the branch keeps its third way: not where its
        /// non-Boolean way never ran, nor where the condition is a known
        /// Boolean (`build`).
        third_way: bool,
    },
    /// A send never executed (`Guard::Send`).
    Trap {
        site: u32,
    },
    Frame,
    /// An inlined send's type-case (`Step::TypeCase`).
    TypeCase,
    /// An inlined scope's entry (`Step::Enter`).
    Enter,
    /// An inlined scope's return (`Step::Return`).
    InlinedReturn,
    /// A callee always inlined (`Step::Always`).
    Always,
    /// An eliminated block's `MakeClosure` (`Step::Eliminated`).
    EliminatedBlock {
        destination: u16,
        block: EliminatedId,
    },
    /// `Step::Fork`.
    Fork,
    /// `Step::Share`.
    Share,
}

/// The outcome of a Boolean test a branch instruction jumps for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    True,
    False,
    NotBoolean,
}

/// What `instruction`, the step before `next`, becomes. Every instruction
/// not named is a frame node, emitted by the baseline's template for it,
/// which is right for any instruction; a simple node is a choice made
/// here, one instruction at a time.
///
/// An `IntegerBinary` whose fallback is the way taken (`send_only`,
/// `Snapshot::fallback_taken`) is a jump to its fallback: the interpreter's
/// instruction, failing, writes nothing and goes there, so the frame at the
/// fallback send is the one the interpreter has there, and no fast path,
/// diamond or merge is built for a test the program's numbers fail.
///
/// In a customized copy, whose entered application's own slots start at
/// `own_slot_base`, an own-slot read is a load at a fixed field
/// (`own_slot_index`); `InitializeSlot` and `InitializeSlotProvisionally`
/// keep their templates, since an initializer runs once per instance.
///
/// A guard (`Choice::guard`) makes a send never executed a trap, an
/// integer fast path's failure a trap rather than a way to its fallback,
/// and a conditional's non-Boolean value a trap rather than its third way;
/// a conditional whose condition is a known Boolean has no third way at
/// all (`Choice::known_boolean`). A return from a frame the code may have
/// reified (`returns_reified`, `Flat::returns_by_template`) -- a `Return`, an
/// `ImplicitReturn` or a `ReturnSlotIfFilled` -- is a frame node, whose
/// template divorces the frame or leaves the return to the interpreter
/// (`build_inlined_copy`).
fn kind_of(
    instruction: &SnapshotInstruction,
    next: usize,
    choice: Choice,
    own_slot_base: Option<u32>,
    returns_reified: bool,
) -> Kind {
    if let Guard::Send { site } = choice.guard {
        return Kind::Trap { site };
    }
    match instruction {
        SnapshotInstruction::Return { .. }
        | SnapshotInstruction::ImplicitReturn { .. }
        | SnapshotInstruction::ReturnSlotIfFilled { .. }
            if returns_reified =>
        {
            Kind::Frame
        }
        SnapshotInstruction::IntegerBinary { .. } if choice.send_only => Kind::Jump,
        SnapshotInstruction::LoadOwnSlot {
            destination,
            own_index,
        } => match own_slot_index(own_slot_base, *own_index) {
            Some(absolute_index) => Kind::OwnSlotLoad {
                destination: *destination,
                absolute_index,
            },
            None => Kind::Frame,
        },
        SnapshotInstruction::ReturnSlotIfFilled { own_index } => {
            match own_slot_index(own_slot_base, *own_index) {
                Some(absolute_index) => Kind::ReturnUnlessNil { absolute_index },
                None => Kind::Frame,
            }
        }
        SnapshotInstruction::LoadLiteral {
            destination,
            literal,
        } => match crate::jit::immediate_literal(literal) {
            Some(immediate) => Kind::Constant {
                destination: *destination,
                word: immediate.bits(),
            },
            None => Kind::Frame,
        },
        SnapshotInstruction::LoadSelf { destination } => Kind::Receiver {
            destination: *destination,
        },
        SnapshotInstruction::Move {
            destination,
            source,
        }
        | SnapshotInstruction::StoreLocal {
            source,
            slot: destination,
        } => Kind::Copy {
            destination: *destination,
            source: *source,
        },
        // A fast path whose fallback is the next instruction would leave
        // both ways into one block with the destination bound on one and
        // not the other, which one phi input per predecessor cannot say;
        // no lowering makes one, and the template does it exactly.
        SnapshotInstruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } if usize::try_from(*target).ok() != Some(next) => Kind::IntegerBinary {
            operation: *operation,
            destination: *destination,
            left: *left,
            right: *right,
            trap: choice.guard == Guard::Fallback,
        },
        SnapshotInstruction::Return { register }
        | SnapshotInstruction::ImplicitReturn { register } => Kind::Return {
            register: *register,
        },
        SnapshotInstruction::Jump { .. } => Kind::Jump,
        SnapshotInstruction::JumpIfNotBoolean { register, .. } => Kind::Branch {
            register: *register,
            taken: Outcome::NotBoolean,
            third_way: choice.guard != Guard::NotBoolean && !choice.known_boolean,
        },
        SnapshotInstruction::BranchIfFalse { register, .. } => Kind::Branch {
            register: *register,
            taken: Outcome::False,
            third_way: true,
        },
        SnapshotInstruction::BranchIfTrue { register, .. } => Kind::Branch {
            register: *register,
            taken: Outcome::True,
            third_way: true,
        },
        _ => Kind::Frame,
    }
}

/// The absolute field index of own slot `own_index` in a copy whose
/// entered application's own slots start at `own_slot_base`, if the copy
/// reads it as a simple node: with no customization the template finds
/// the base and checks the guard.
fn own_slot_index(own_slot_base: Option<u32>, own_index: u32) -> Option<u32> {
    own_slot_base?
        .checked_add(own_index)
        .filter(|index| *index < FIXED_FIELD_LIMIT)
}

/// What decides an instruction's kind beside the instruction itself.
#[derive(Clone, Copy, Default)]
struct Choice {
    /// Whether its fast path is lowered to its fallback alone
    /// (`Snapshot::fallback_taken`).
    send_only: bool,
    guard: Guard,
    /// Whether it is a `JumpIfNotBoolean` whose condition an earlier
    /// build found to be a known Boolean.
    known_boolean: bool,
}

impl Choice {
    /// Whether the graph keeps the instruction's jump target: not an
    /// integer fast path's whose failure traps, nor a conditional's third
    /// way where it has none.
    fn keeps_target(self) -> bool {
        self.guard != Guard::Fallback && self.guard != Guard::NotBoolean && !self.known_boolean
    }

    /// Whether control may go on at the next instruction: not after a
    /// jump to the fallback alone, nor after a send that traps.
    fn may_fall_through(self) -> bool {
        !self.send_only && !matches!(self.guard, Guard::Send { .. })
    }
}

/// The guard the feedback lets the instruction at `index` of `snapshot`
/// be under `speculation` (`Guard`): only at a site that neither ran nor
/// trapped, since a site a speculation trapped at may have run unrecorded
/// -- a `super` send a slot handler answers fills no cache -- and
/// speculating on it again would trap again.
fn guard_of(
    snapshot: &Snapshot,
    (index, inlined): (usize, bool),
    send_only: bool,
    speculation: Speculation,
) -> Guard {
    if speculation == Speculation::None || send_only {
        return Guard::None;
    }
    // A block an inlined scope creates where its send never ran: a
    // `MakeClosure` there would leave the copy at every run of the way,
    // and traps on the send's site instead, as the way's send would: a
    // way that starts running traps there and marks the site trapped,
    // the trap that follows at the site retires the copy, as every
    // second trap at a site does, and the compile after it sends the
    // callee (`plan::Planner::creates_a_block`).
    if let SnapshotInstruction::MakeClosure { destination, .. } = &snapshot.instructions[index] {
        return match super::plan::never_run_consumer(snapshot, index, *destination) {
            Some(site) if inlined => Guard::Send { site },
            _ => Guard::None,
        };
    }
    let Some(facts) = snapshot.sites.get(index).copied().flatten() else {
        return Guard::None;
    };
    if facts.executed || facts.trapped {
        return Guard::None;
    }
    match &snapshot.instructions[index] {
        // Only a fast path has a failure to trap: one whose fallback is
        // the next instruction keeps its template (`kind_of`).
        SnapshotInstruction::IntegerBinary { target, .. }
            if usize::try_from(*target).ok() != index.checked_add(1) =>
        {
            Guard::Fallback
        }
        SnapshotInstruction::JumpIfNotBoolean { .. } => Guard::NotBoolean,
        SnapshotInstruction::SendLexical { .. }
        | SnapshotInstruction::SendPublic { .. }
        | SnapshotInstruction::SendInlinable { .. }
        | SnapshotInstruction::SendSuper { .. } => Guard::Send { site: facts.site },
        _ => Guard::None,
    }
}

/// What the graph of a scope running `snapshot` makes of one of its
/// instructions (`compiled_ways`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompiledWay {
    /// No way the graph builds reaches it: it lies past a trap only.
    Unreached,
    /// It traps before it does anything: a send that never ran, or a
    /// block made for one (`guard_of`), whose exit hands the instruction
    /// to the interpreter.
    Traps,
    /// The graph builds it.
    Runs,
}

/// What the graph of a scope running `snapshot` -- the root, or a scope
/// inlined (`inlined`) -- makes of each of its instructions under
/// `speculation`, by the guards `guard_of` gives them: a way the
/// feedback says never ran ends in a trap, and nothing past it is built.
/// The plan's escape analysis reads it, so that a block used only on such
/// a way -- an `Array`'s `do:` handing its block to `super do:` where the
/// mirror cannot read the receiver's size, a conditional's closure for a
/// receiver that is no Boolean -- is not let escape by it: the trap's exit
/// materializes the block, and the interpreter goes on with it
/// (`plan::Planner::escapes`). It answers each instruction a way the
/// graph may build reaches, a conditional's third way kept even where
/// an earlier build found its condition a known Boolean, so the plan
/// may look at more than the graph builds, never at less.
pub(crate) fn compiled_ways(
    snapshot: &Snapshot,
    inlined: bool,
    speculation: Speculation,
) -> Vec<CompiledWay> {
    let instructions = &snapshot.instructions;
    let mut ways = vec![CompiledWay::Unreached; instructions.len()];
    let mut work = vec![0_usize];
    while let Some(index) = work.pop() {
        let Some(instruction) = instructions.get(index) else {
            continue;
        };
        if ways[index] != CompiledWay::Unreached {
            continue;
        }
        let choice = choice_of(snapshot, (index, inlined), speculation);
        if matches!(choice.guard, Guard::Send { .. }) {
            ways[index] = CompiledWay::Traps;
            continue;
        }
        ways[index] = CompiledWay::Runs;
        work.extend(ways_of(choice, instruction, index));
    }
    ways
}

/// What the feedback makes of the instruction at `index` of `snapshot`, run by
/// a scope inlined or not (`inlined`), before any kind is known.
fn choice_of(
    snapshot: &Snapshot,
    (index, inlined): (usize, bool),
    speculation: Speculation,
) -> Choice {
    let send_only = matches!(
        snapshot.instructions[index],
        SnapshotInstruction::IntegerBinary { .. }
    ) && snapshot.fallback_taken.get(index).copied().unwrap_or(false);
    Choice {
        send_only,
        guard: guard_of(snapshot, (index, inlined), send_only, speculation),
        known_boolean: false,
    }
}

/// Where control goes on from `instruction`, at `index`, on the ways `choice`
/// keeps.
fn ways_of(
    choice: Choice,
    instruction: &SnapshotInstruction,
    index: usize,
) -> impl Iterator<Item = usize> {
    let next = (choice.may_fall_through() && instruction.falls_through()).then_some(index + 1);
    let jump = (choice.keeps_target())
        .then(|| instruction.jump_target())
        .flatten();
    next.into_iter().chain(jump.map(|target| target as usize))
}

/// Has the compile of `snapshot`, a copy's own body, take no site for one that
/// never ran on the way to a loop a refused frame stood in
/// (`LoopArrivals::reached`): a send that ran unrecorded, as one answered by a
/// slot named `doesNotUnderstand` does, would trap there, and nothing past it
/// would be built, the loop least of all. The sites such a trap or a dropped
/// way rests on read as trapped, until the graph reaches a jump back to every
/// such head; no site is touched that no such jump lies past, nor any where the
/// graph reaches them all. Two walks over the body, whatever the heads.
#[cfg(any(ns_jit, test))]
pub(crate) fn run_to_reached_loops(snapshot: &mut Snapshot, speculation: Speculation) {
    let instructions = &snapshot.instructions;
    let goes_to = |index: usize| {
        let next = instructions[index].falls_through().then_some(index + 1);
        let jump = (instructions[index].jump_target()).map(|target| target as usize);
        next.into_iter()
            .chain(jump)
            .filter(|target| *target < instructions.len())
    };
    // The jumps back to each head reached.
    let mut head_of = vec![None; instructions.len()];
    let mut unmet = 0_usize;
    // None of a head without a jump back is ever met: it counts as met.
    let mut met = vec![true; snapshot.arrivals.len()];
    let mut towards = Vec::new();
    let heads: HashMap<u32, usize> = (snapshot.arrivals.iter().enumerate())
        .filter(|(_, arrivals)| arrivals.reached)
        .map(|(position, arrivals)| (arrivals.head, position))
        .collect();
    if heads.is_empty() {
        return;
    }
    for (index, instruction) in instructions.iter().enumerate() {
        let back = instruction
            .jump_target()
            .filter(|target| *target as usize <= index);
        if let Some(position) = back.and_then(|target| heads.get(&target)) {
            unmet += usize::from(std::mem::replace(&mut met[*position], false));
            head_of[index] = Some(*position);
            towards.push(index);
        }
    }
    let mut comes_from = vec![Vec::new(); instructions.len()];
    for index in 0..instructions.len() {
        for target in goes_to(index) {
            comes_from[target].push(index);
        }
    }
    let mut leads_there = vec![false; instructions.len()];
    while let Some(index) = towards.pop() {
        if !std::mem::replace(&mut leads_there[index], true) {
            towards.extend(&comes_from[index]);
        }
    }
    let mut reached = vec![false; instructions.len()];
    let mut work = vec![0_usize];
    let mut trapping = Vec::new();
    let mut ran = Vec::new();
    loop {
        while let Some(index) = work.pop() {
            if index >= instructions.len() || std::mem::replace(&mut reached[index], true) {
                continue;
            }
            let choice = choice_of(snapshot, (index, false), speculation);
            if choice.guard != Guard::None {
                trapping.push(index);
            }
            if matches!(choice.guard, Guard::Send { .. }) {
                continue;
            }
            if let Some(position) = head_of[index]
                && !std::mem::replace(&mut met[position], true)
            {
                unmet -= 1;
            }
            work.extend(ways_of(choice, &instructions[index], index));
        }
        if unmet == 0 {
            break;
        }
        let run: Vec<usize> = (trapping.drain(..))
            .filter(|index| leads_there[*index])
            .collect();
        if run.is_empty() {
            break;
        }
        for index in run {
            ran.push(index);
            work.extend(goes_to(index).filter(|target| !reached[*target]));
        }
    }
    for index in ran {
        if let Some(facts) = &mut snapshot.sites[index] {
            facts.trapped = true;
        }
    }
}

/// Where an inlined send's receiver is: in a physical register, or, for
/// a send to `self`, the receiver of the scope that sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReceiverOf {
    Register(u16),
    SelfOf(ScopeId),
}

/// An inlined scope's entry (`Step::Enter`): what it binds before its
/// first instruction, every register physical.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    receiver: ReceiverOf,
    /// Each parameter's register and the sender's register its argument
    /// is in, the send's argument source.
    arguments: Vec<(u16, u16)>,
    /// Where its current class's steps start: at the class of the
    /// receiver, or at the sender's current class, in the register given.
    class_start: ClassStart,
    sender_class: Option<u16>,
    /// The scope whose current class `sender_class` holds.
    class_source: Option<ScopeId>,
    class_steps: u16,
    receiver_register: u16,
    class_register: u16,
    /// The named temporaries, which a push fills with `nil`.
    temporaries: Range<u16>,
}

/// One step of a flat body (`Flat`).
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// An instruction of the step's scope: `physical` numbers its
    /// registers physically and its jump targets as steps, `original` is
    /// as the scope's body holds it.
    Instruction {
        physical: SnapshotInstruction,
        original: SnapshotInstruction,
    },
    /// A send lowered as its arms' callees inlined (`End::TypeCase`): the
    /// step of each arm's entry, and of the send itself, `None` for a trap.
    TypeCase {
        receiver: ReceiverOf,
        arms: Vec<(DispatchId, usize)>,
        fall_through: Option<usize>,
        site: u32,
    },
    /// An inlined scope's entry; it goes on at its first instruction.
    Enter(Box<Entry>),
    /// An inlined scope's `Return`: `source`'s value bound to the send's
    /// `destination`, and on at the step of the instruction after the send.
    Return { source: u16, destination: u16 },
    /// A callee always inlined at its sender's send: an arm of the send's
    /// type-case, or the send itself where it is taken without a test.
    Always(Box<AlwaysStep>),
    /// A `MakeClosure` whose block the compile eliminates: `destination`
    /// bound to the block (`Node::EliminatedBlock`), nothing made.
    Eliminated {
        destination: u16,
        block: EliminatedId,
    },
    /// Before a loop's head at which a frame arrives on a way no block of this
    /// code leads to (`split::Holds::Fork`): on at the head, always, and as if
    /// at `arriving`, a `Step::Share`.
    Fork { arriving: usize },
    /// What a making leaves of the body's own registers in `state`, without one:
    /// on at the loop's head a frame arrives at.
    Share { state: SharingState },
}

/// A callee always inlined (`Step::Always`), every register physical: what
/// it computes from the send's receiver and its arguments, read from
/// their sources; the slots the send lays them on, bound to them as the
/// interpreter's send leaves them; and the send's destination. It goes on at
/// the step of the instruction after the send.
#[derive(Debug, Clone, PartialEq)]
struct AlwaysStep {
    expressed: Expressed,
    receiver: ReceiverOf,
    /// Each argument's slot and the sender's register it is in.
    arguments: Vec<(u16, u16)>,
    destination: u16,
}

/// What a callee always inlined computes, as the graph expresses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expressed {
    /// A getter's load of its receiver's field.
    FieldLoad { field: u32 },
    /// A setter's store into its receiver's field.
    FieldStore { field: u32 },
    /// A lazy slot's getter: its field, unless it is `nil`.
    LazyGetter { field: u32 },
    /// A quick method's constant word.
    Constant(u64),
    /// `^self`.
    Receiver,
    /// `^` the argument at this position.
    Parameter(usize),
    /// `==`.
    Identity,
    /// `Value>>=` of a receiver the type-case found to be of `nil`'s,
    /// `true`'s or `false`'s class (`plan::expressed`).
    ConstantIdentity,
    /// `class`.
    ClassOf,
    /// A builtin class's accessor: the class.
    BuiltinClass(BuiltinClass),
    /// `at:`.
    IndexedLoad(LoadKind),
    /// `size`.
    IndexedSize(SizedKind),
    /// `at:put:`.
    IndexedStore(IndexedKind),
    /// `Array new:`.
    NewArray,
    /// `SmallInteger` arithmetic or comparison.
    Integer(IntegerOperation),
    /// A `SmallInteger` row's bit operation, `\\` or `abs`.
    IntegerRow(IntegerRowOperation),
    /// A `Float` row's operation, or a `SmallInteger` receiver's mixed
    /// one that has no `SmallInteger` fast path: `Number`'s `/` and
    /// `Integer`'s `asFloat`.
    Float(FloatOperation),
    /// A `SmallInteger` receiver's arithmetic or comparison whose row also
    /// takes a `Float` argument: the fast path, and the mixed operation
    /// where it fails (`Node::IntegerBinary`'s `mixed`).
    IntegerOrMixedFloat {
        integer: IntegerOperation,
        float: FloatOperation,
    },
}

/// A step and where it comes from: its scope, and its program counter in
/// the scope's body -- an entry's is 0, a type-case's its send's.
#[derive(Debug, Clone, PartialEq)]
struct FlatStep {
    scope: ScopeId,
    program_counter: u32,
    step: Step,
    /// The step it goes on at if it falls through, or returns.
    next: usize,
    /// Its way (`Flat::ways`).
    way: WayId,
    /// Which step it is where each is laid out once; `usize::MAX` for one only
    /// a split lays out.
    original: usize,
}

/// One scope of a flat body: its snapshot and the own-slot base its
/// receiver's application fixes, if it is known.
#[derive(Clone)]
struct FlatScope<'snapshot> {
    snapshot: &'snapshot Snapshot,
    own_slot_base: Option<u32>,
    /// The application the scope is entered at, where the plan knows it
    /// (`plan::ScopePlan::entered`): read for an inlined scope alone, since a
    /// push or the prologue writes the root's level.
    entered: Option<ApplicationIndex>,
}

/// A compile's scopes laid out as one body of steps, every register
/// physical, which the builder builds as it builds one body: a body
/// alone is its instructions; a plan's scopes are laid out at their sends
/// (`of_plan`), and what follows a block's making again (`split`).
#[derive(Clone)]
struct Flat<'snapshot> {
    steps: Vec<FlatStep>,
    scopes: Vec<FlatScope<'snapshot>>,
    graph_scopes: Vec<GraphScope>,
    /// Each scope's step of each of its instructions where each is laid out once
    /// (`FlatStep::original`), `usize::MAX` for one not laid out.
    steps_of: Vec<Vec<usize>>,
    /// The physical registers no description names before each step
    /// (`FrameAt::unnamed`).
    unnamed: Vec<SortedRanges>,
    register_count: usize,
    /// The applications the arms always inlined were decided for
    /// (`Graph::arm_applications`).
    arm_applications: Vec<ApplicationIndex>,
    /// The sites laid out as their arms (`Graph::inlined_sites`).
    inlined_sites: u32,
    /// Whether the code may reify the body's own frame (`Graph::reifying`).
    reifying: bool,
    /// Whether it may make a block of the body's own scope that names registers
    /// by reference (`Graph::retaining`).
    retaining: bool,
    /// The steps' ways (`Graph::ways`).
    ways: Vec<SharingWay>,
    /// The registers blocks share with the code (`Graph::shared`).
    shared: SortedRanges,
}

impl Flat<'_> {
    /// Whether the steps of `scope` run on a frame the code may have
    /// reified: the body's own scope, whose inlined sends store their
    /// program counter then.
    fn reifies_frame_of(&self, scope: ScopeId) -> bool {
        self.reifying && scope == ScopeId::ROOT
    }

    /// Whether the step of an instruction of `scope`, if it returns, returns
    /// as a frame node: the body's own from a frame the code may have
    /// reified, and an inlined block's `^` from it -- the one return an
    /// inlined scope's instruction is laid out as (`Laying::instruction`) --
    /// where blocks share registers with the code.
    fn returns_by_template(&self, scope: ScopeId) -> bool {
        self.reifies_frame_of(scope) || !self.shared.is_empty()
    }

    fn way_of(&self, step: usize) -> &SharingWay {
        &self.ways[self.steps[step].way.0 as usize]
    }

    /// The frame that is to run the step at `index` (`stands_at`).
    fn frame_before(&self, index: usize) -> FrameAt<'_> {
        FrameAt::new(
            (&self.graph_scopes, self.retaining),
            &self.ways,
            self.stands_at(index),
            Standing::Before,
        )
    }

    /// The registers blocks share that lie in their own words at `step`.
    fn shared_at(&self, step: usize) -> &SortedRanges {
        self.way_of(step).shared_of(&self.shared)
    }

    /// The state the scope of the step at `index` is in past it, if the step
    /// makes a block naming the scope's registers by reference, or stands for
    /// one that does.
    fn raised_by(&self, index: usize, choice: Choice) -> Option<SharingState> {
        let step = &self.steps[index];
        match &step.step {
            Step::Share { state } => Some(*state),
            Step::Eliminated { block, .. } => self.graph_scopes[step.scope.0 as usize]
                .makes
                .iter()
                .any(|made| made.block == *block && made.retains)
                .then_some(SharingState::Noted),
            // Any other scope's leaves the copy.
            Step::Instruction { physical, .. } => {
                (step.scope == ScopeId::ROOT && choice.guard == Guard::None && physical.retains())
                    .then_some(SharingState::Open)
            }
            Step::TypeCase { .. }
            | Step::Enter(_)
            | Step::Return { .. }
            | Step::Always(_)
            | Step::Fork { .. } => None,
        }
    }

    /// The state the step at `index` leads its scope to, if the scope's ways are
    /// kept apart and the step raises the one it is in.
    fn raised_past(&self, index: usize, choice: Choice) -> Option<SharingState> {
        let before = self.way_of(index).state_of(self.steps[index].scope)?;
        self.raised_by(index, choice)
            .filter(|raised| *raised > before)
    }

    /// Whether a frame that shares its registers with a block arrives at a loop
    /// of a body whose ways are not kept apart: its flags word then says what
    /// it retains, as in a body whose code makes such a block.
    fn arrives_over_the_limit(&self) -> bool {
        let root = &self.graph_scopes[0];
        root.split == Split::OverLimit
            && (root.arrivals.iter()).any(|arrivals| arrivals.sharing != SharingState::Free)
    }

    /// Whether a scope makes a block that names its registers by reference, or
    /// a frame that retains its own arrives, so that its ways may be kept apart.
    fn may_split(&self) -> bool {
        let makes = |scope: &GraphScope| scope.eliminates_a_retaining_block();
        self.graph_scopes.iter().any(makes)
            || (self.graph_scopes[0].arrivals.iter())
                .any(|arrivals| arrivals.sharing != SharingState::Free)
            || self.steps.iter().any(|step| {
                step.scope == ScopeId::ROOT
                    && matches!(&step.step, Step::Instruction { physical, .. } if physical.retains())
            })
    }

    /// Lays the steps past a block's making out once more for the scope that
    /// made it, where that is at most `limit` steps (`split::Runs::split`), and
    /// for none at a limit of 0.
    /// The ways are those the feedback leaves: a conditional whose condition the
    /// graph turns out to know lays out some more than it takes.
    fn keep_ways_apart(&mut self, limit: u64, speculation: Speculation) {
        #[cfg(all(test, ns_jit, debug_assertions))]
        let mut drawn = split::random_ways::drawn().filter(|_| limit > 0);
        #[cfg(all(test, ns_jit, debug_assertions))]
        let is_drawn = drawn.is_some();
        #[cfg(not(all(test, ns_jit, debug_assertions)))]
        let is_drawn = false;
        if !self.may_split() && !is_drawn {
            return;
        }
        let choices = choices_of(self, speculation, &[]);
        let edges: Vec<Edges> = (0..self.steps.len())
            .map(|index| edges_of(self, index, choices[index]))
            .collect();
        let raised = |step: usize| self.raised_by(step, choices[step]);
        let ends = |step: usize| raised(step).is_some();
        #[cfg(all(test, ns_jit, debug_assertions))]
        let drawn_ends = drawn.as_mut().map(|drawn| drawn.ends(edges.len()));
        #[cfg(all(test, ns_jit, debug_assertions))]
        let ends = |step: usize| ends(step) || drawn_ends.as_ref().is_some_and(|ends| ends[step]);
        let (runs, run_of) = runs_of(&edges, &ends);
        let successors = |run: &Run| -> Vec<usize> {
            ([run.1, run.2].into_iter().flatten())
                .chain(run.3.iter().copied())
                .collect()
        };
        let arrivals = (self.graph_scopes[0].arrivals.iter())
            .filter(|arrivals| arrivals.sharing != SharingState::Free)
            .map(|arrivals| {
                let head = self.steps_of[0][arrivals.head as usize];
                (run_of[head], arrivals.sharing)
            })
            .collect();
        let register_count = (self.register_count as u64).max(1);
        let room = (REGISTER_STEPS_LIMIT / register_count).saturating_sub(self.steps.len() as u64);
        let to_split = Runs {
            runs: (runs.iter())
                .map(|run| split::Run {
                    scope: self.steps[run.0.start].scope,
                    steps: run.0.len(),
                    enters: matches!(self.steps[run.0.start].step, Step::Enter(_)),
                    raises: raised(run.0.end - 1),
                    cases: matches!(self.steps[run.0.end - 1].step, Step::TypeCase { .. }),
                    successors: successors(run),
                })
                .collect(),
            senders: (self.graph_scopes.iter())
                .map(|scope| scope.parent.map(|(sender, _)| sender))
                .collect(),
            arrivals,
        };
        #[cfg(all(test, ns_jit, debug_assertions))]
        let decided = match &mut drawn {
            Some(drawn) => drawn.split(to_split, (limit, room)),
            None => to_split.split(limit.min(room)),
        };
        #[cfg(not(all(test, ns_jit, debug_assertions)))]
        let decided = to_split.split(limit.min(room));
        for (scope, split) in decided.scopes {
            self.graph_scopes[scope.0 as usize].split = split;
        }
        let Some(layout) = decided.layout else {
            return;
        };
        let mut tops = Vec::with_capacity(layout.placed.len());
        let mut count = 0;
        for placed in &layout.placed {
            tops.push(count);
            count += match placed.holds {
                Holds::Run(run) => runs[run].0.len(),
                Holds::Fork { .. } | Holds::Share { .. } => 1,
            };
        }
        let mut steps = Vec::with_capacity(count);
        for placed in &layout.placed {
            let onward: Vec<usize> = (placed.successors.iter())
                .map(|place| tops[*place])
                .collect();
            let run = match placed.holds {
                Holds::Run(run) => run,
                Holds::Fork { head } | Holds::Share { head, .. } => {
                    let head = self.stands_at(runs[head].0.start);
                    assert_eq!(
                        head.scope(),
                        ScopeId::ROOT,
                        "internal: ways come together at a head of the body's own"
                    );
                    let step = match placed.holds {
                        Holds::Share { state, .. } => Step::Share { state },
                        _ => Step::Fork {
                            arriving: onward[1],
                        },
                    };
                    steps.push(FlatStep {
                        scope: head.scope(),
                        program_counter: head.program_counter(),
                        step,
                        next: onward[0],
                        way: placed.way,
                        original: usize::MAX,
                    });
                    continue;
                }
            };
            // Where the steps it goes on at lie; a jump the feedback takes away
            // leads nowhere.
            let tops_before: Vec<usize> = (successors(&runs[run]).into_iter())
                .map(|successor| runs[successor].0.start)
                .collect();
            let moved = |step: usize| {
                (tops_before.iter().zip(&onward))
                    .find(|(before, _)| **before == step)
                    .map_or(usize::MAX, |(_, now)| *now)
            };
            for index in runs[run].0.clone() {
                let mut step = self.steps[index].clone();
                step.way = placed.way;
                let is_last = index + 1 == runs[run].0.end;
                step.next = if is_last {
                    moved(step.next)
                } else {
                    steps.len() + 1
                };
                match &mut step.step {
                    Step::Instruction { physical, .. } => retarget(physical, |target| {
                        let target = if is_last {
                            moved(target as usize)
                        } else {
                            usize::MAX
                        };
                        u32::try_from(target).unwrap_or(u32::MAX)
                    }),
                    Step::TypeCase {
                        arms, fall_through, ..
                    } => {
                        for (_, arm) in arms {
                            *arm = moved(*arm);
                        }
                        *fall_through = fall_through.map(moved);
                    }
                    Step::Enter(_)
                    | Step::Return { .. }
                    | Step::Always(_)
                    | Step::Eliminated { .. }
                    | Step::Fork { .. }
                    | Step::Share { .. } => {}
                }
                steps.push(step);
            }
        }
        self.steps = steps;
        self.ways = layout.ways;
    }
}

impl<'snapshot> Flat<'snapshot> {
    /// `snapshot`'s body alone: each instruction a step, at its own index.
    #[cfg(test)]
    fn of_snapshot(snapshot: &'snapshot Snapshot) -> Flat<'snapshot> {
        let steps = snapshot
            .instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| FlatStep {
                scope: ScopeId::ROOT,
                program_counter: u32::try_from(index)
                    .expect("internal: an instruction index fits a u32"),
                step: Step::Instruction {
                    physical: instruction.clone(),
                    original: instruction.clone(),
                },
                next: index + 1,
                way: WayId::default(),
                original: index,
            })
            .collect();
        let register_count = snapshot.register_count();
        let graph_scopes = vec![graph_scope_of(snapshot, None, 0, None, Vec::new())];
        Flat {
            steps,
            scopes: vec![FlatScope {
                snapshot,
                own_slot_base: snapshot
                    .customization
                    .map(|customization| customization.own_slot_base),
                entered: None,
            }],
            steps_of: vec![(0..snapshot.instructions.len()).collect()],
            unnamed: Vec::new(),
            graph_scopes,
            register_count,
            arm_applications: Vec::new(),
            inlined_sites: 0,
            reifying: false,
            retaining: false,
            ways: vec![SharingWay::default()],
            shared: SortedRanges::default(),
        }
    }

    /// Finds the registers no description names at each step (`unnamed`), and
    /// with them those each way dropped an eliminated block in
    /// (`SharingWay::dropped`). Refused where the ranges are more than `left`,
    /// what the snapshots left the compile.
    ///
    /// Each decides the other: what is needed no more before a making is dropped
    /// by it, and what only a dropped block copied is needed no more. Both only
    /// grow, and only a block some block copied can take another round.
    fn name_registers(
        &mut self,
        left: &RangesLeft,
        speculation: Speculation,
    ) -> Result<(), Refusal> {
        let mut dropped = vec![BTreeSet::new(); self.steps.len()];
        self.number_ways(&dropped);
        loop {
            self.name_registers_of_each_way(left.clone())?;
            if !self.find_dropped(&mut dropped, speculation) {
                return Ok(());
            }
            self.number_ways(&dropped);
        }
    }

    /// Adds to `dropped`, a set each step, the registers that hold a dropped
    /// variable's word before it though the plan found an eliminated block in
    /// them; whether any was. A making drops each that nothing needs before it
    /// (`Builder::dropped_past`), and it stays dropped on every way on
    /// until something writes it. Where such a way meets another, on which the
    /// register still holds the block, nothing reads it any more either -- what
    /// one way needs no more at an instruction no way does, and a block that
    /// names the register would have let what lies there escape (`plan`) -- so
    /// that it is dropped from there on (`r[runtime.memory.variable-lifetime]`).
    fn find_dropped(&self, dropped: &mut [BTreeSet<u16>], speculation: Speculation) -> bool {
        if self.ways.len() == 1 {
            return false;
        }
        let holders: BTreeSet<u16> = (self.graph_scopes.iter())
            .flat_map(|scope| {
                let held = scope.by_counter.ever_holding_a_block();
                held.map(|register| physical(scope.offset, register))
            })
            .collect();
        if holders.is_empty() {
            return false;
        }
        let choices = choices_of(self, speculation, &[]);
        let mut found = false;
        let mut pending: BTreeSet<usize> = (0..self.steps.len())
            .filter(|step| {
                !dropped[*step].is_empty() || self.raised_past(*step, choices[*step]).is_some()
            })
            .collect();
        while let Some(step) = pending.pop_first() {
            let mut left = dropped[step].clone();
            if self.raised_past(step, choices[step]).is_some() {
                let unnamed = &self.unnamed[step];
                left.extend(holders.iter().filter(|holder| unnamed.contains(**holder)));
            }
            let mut wrote = left.clone();
            for register in step_writes(&self.steps[step], choices[step]) {
                wrote.remove(&register);
            }
            let edges = edges_of(self, step, choices[step]);
            let unwritten = edges.target.iter().chain(&edges.others);
            let onward = (edges.next.iter().map(|next| (*next, &wrote)))
                .chain(unwritten.map(|target| (*target, &left)));
            for (onward, left) in onward {
                let known = dropped[onward].len();
                dropped[onward].extend(left);
                if dropped[onward].len() > known {
                    found = true;
                    pending.insert(onward);
                }
            }
        }
        found
    }

    /// Numbers the ways afresh, each step's with the registers `dropped` says of
    /// it.
    fn number_ways(&mut self, dropped: &[BTreeSet<u16>]) {
        if self.ways.len() == 1 {
            return;
        }
        let mut numbers: HashMap<SharingWay, WayId> = HashMap::new();
        let mut ways = Vec::new();
        let mut number = |way: SharingWay| {
            *numbers.entry(way).or_insert_with_key(|way| {
                ways.push(way.clone());
                WayId(u32::try_from(ways.len() - 1).expect("internal: no more ways than steps"))
            })
        };
        // The one that keeps no scope apart is the first.
        number(SharingWay::default());
        for (step, dropped) in self.steps.iter_mut().zip(dropped) {
            let way = &self.ways[step.way.0 as usize];
            step.way = number(way.having_dropped(dropped.iter().copied().collect()));
        }
        self.ways = ways;
    }

    /// Finds `unnamed` for the ways as they are.
    fn name_registers_of_each_way(&mut self, mut left: RangesLeft) -> Result<(), Refusal> {
        let stretches = stretches_of_chains(&self.graph_scopes);
        self.unnamed = (0..self.steps.len())
            .map(|step| {
                let unnamed = self.frame_before(step).unnamed();
                // The step's own copy, which goes with the build, and past it
                // the four sets each of its interrupt points keeps, mostly one
                // (`liveness::UnnamedThere`), with the stretches that have
                // ended.
                let held =
                    (unnamed.len() as u64) * 4 + stretches[self.stands_at(step).scope().0 as usize];
                left.take(held)
                    .then_some(unnamed)
                    .ok_or(Refusal::TooManyDeadRegisters)
            })
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    /// The scopes of `plan` over `tree` laid out as one body: each scope's
    /// instructions in order, and at a send the plan inlines its type-case,
    /// then each arm's entry and callee, then the send itself if the
    /// type-case falls through to it, and then the instruction after the
    /// send, where every return of every arm goes on. A send taken
    /// without a test lays its one callee out right where it stands.
    ///
    /// Refused where its registers times its steps pass
    /// `REGISTER_STEPS_LIMIT`.
    fn of_plan(
        tree: &'snapshot SnapshotTree,
        plan: &InliningPlan,
        speculation: Speculation,
    ) -> Result<Flat<'snapshot>, Refusal> {
        let snapshots: Vec<&Snapshot> = plan
            .scopes
            .iter()
            .map(|scope| {
                tree.snapshot_of(scope.code_id)
                    .expect("internal: the tree holds every planned scope's snapshot")
            })
            .collect();
        let mut graph_scopes: Vec<GraphScope> = plan
            .scopes
            .iter()
            .zip(&snapshots)
            .map(|(scope, snapshot)| {
                graph_scope_of(
                    snapshot,
                    scope.parent,
                    scope.offset,
                    scope.block,
                    scope.eliminated_before.clone(),
                )
            })
            .collect();
        for ((home, program_counter), planned) in &plan.blocks {
            let BlockPlan::Eliminated(block) = planned else {
                continue;
            };
            let home = home.0 as usize;
            let SnapshotInstruction::MakeClosure {
                block: code_id,
                copied,
                retains,
                ..
            } = &snapshots[home].instructions[*program_counter as usize]
            else {
                unreachable!("internal: an eliminated block is a `MakeClosure`'s");
            };
            graph_scopes[home].makes.push(MadeBlock {
                block: *block,
                code_id: *code_id,
                copied: copied.clone().into(),
                retains: *retains,
            });
        }
        let mut laying = Laying {
            tree,
            plan,
            speculation,
            snapshots: &snapshots,
            graph_scopes: &graph_scopes,
            steps: Vec::new(),
            steps_of: snapshots
                .iter()
                .map(|snapshot| vec![usize::MAX; snapshot.instructions.len()])
                .collect(),
            entries: vec![usize::MAX; snapshots.len()],
            sends: HashMap::new(),
            arm_applications: Vec::new(),
            inlined_sites: 0,
        };
        laying.lay_out();
        let Laying {
            steps,
            steps_of,
            entries,
            sends,
            arm_applications,
            inlined_sites,
            ..
        } = laying;
        let register_count = graph_scopes
            .iter()
            .map(|scope| usize::from(scope.top()))
            .max()
            .unwrap_or(0);
        if (register_count as u64).saturating_mul(steps.len() as u64) > REGISTER_STEPS_LIMIT {
            return Err(Refusal::TooManyRegisters);
        }
        for (scope, _, pending) in &steps {
            if let Pending::Enter(entry) = pending {
                graph_scopes[scope.0 as usize].class = Some(ClassRecipe {
                    from: entry.class_source,
                    start: entry.class_start,
                    steps: entry.class_steps,
                });
            }
        }
        let steps: Vec<FlatStep> = steps
            .into_iter()
            .enumerate()
            .map(|(index, (scope, program_counter, pending))| {
                let mut next = index + 1;
                let step_of = |program_counter: u32| {
                    let step = steps_of[scope.0 as usize][program_counter as usize];
                    debug_assert_ne!(step, usize::MAX, "internal: a jump target is laid out");
                    u32::try_from(step).expect("internal: a compile's steps number fewer than 2^32")
                };
                let step = match pending {
                    Pending::Instruction {
                        mut physical,
                        original,
                    } => {
                        retarget(&mut physical, step_of);
                        Step::Instruction { physical, original }
                    }
                    Pending::TypeCase {
                        receiver,
                        arms,
                        sent,
                        site,
                    } => Step::TypeCase {
                        receiver,
                        arms: arms
                            .into_iter()
                            .map(|(guard, target)| match target {
                                ArmTarget::Scope(callee) => (guard, entries[callee.0 as usize]),
                                ArmTarget::Step(step) => (guard, step),
                            })
                            .collect(),
                        fall_through: sent.then(|| sends[&(scope, program_counter)]),
                        site,
                    },
                    Pending::Enter(entry) => Step::Enter(entry),
                    Pending::Return {
                        source,
                        destination,
                        sender,
                        call,
                    } => {
                        next = steps_of[sender.0 as usize][call as usize + 1];
                        Step::Return {
                            source,
                            destination,
                        }
                    }
                    Pending::Always(always) => {
                        next = steps_of[scope.0 as usize][program_counter as usize + 1];
                        Step::Always(always)
                    }
                    Pending::Eliminated { destination, block } => {
                        Step::Eliminated { destination, block }
                    }
                };
                FlatStep {
                    scope,
                    program_counter,
                    step,
                    next,
                    way: WayId::default(),
                    original: index,
                }
            })
            .collect();
        let flat = Flat {
            steps,
            scopes: plan
                .scopes
                .iter()
                .zip(&snapshots)
                .map(|(scope, snapshot)| FlatScope {
                    snapshot,
                    own_slot_base: scope.own_slot_base,
                    entered: scope.entered,
                })
                .collect(),
            graph_scopes,
            steps_of,
            unnamed: Vec::new(),
            register_count,
            arm_applications,
            inlined_sites,
            reifying: false,
            retaining: false,
            ways: vec![SharingWay::default()],
            shared: SortedRanges::default(),
        };
        // Every instruction laid out begins at the step laid out first for
        // it, so that the one decision of the program counter's store
        // (`stores_program_counter`) meets each of them, whatever step
        // lowers it.
        #[cfg(debug_assertions)]
        for (scope, steps) in flat.steps_of.iter().enumerate() {
            let scope = ScopeId(u32::try_from(scope).expect("internal: a plan's scopes fit a u32"));
            for (program_counter, &step) in steps.iter().enumerate() {
                let program_counter = u32::try_from(program_counter)
                    .expect("internal: an instruction index fits a u32");
                if step != usize::MAX {
                    debug_assert_eq!(
                        flat.begun_at(step),
                        Some((scope, program_counter)),
                        "internal: an instruction begins at the step laid out first for it"
                    );
                }
            }
        }
        Ok(flat)
    }

    /// Where a frame stands before the step at `index`: at the step's instruction,
    /// but at an inlined scope's entry, whose frame is not laid yet, at its sender's
    /// send; on the step's way. Every place of the graph comes from here.
    fn stands_at(&self, index: usize) -> StandingPlace {
        let step = &self.steps[index];
        let instruction = match (&step.step, self.graph_scopes[step.scope.0 as usize].parent) {
            (Step::Enter(_), Some(sent_at)) => sent_at,
            _ => (step.scope, step.program_counter),
        };
        StandingPlace::before_a_step(instruction, step.way)
    }

    /// The instruction of a scope's body whose lowering begins at the step
    /// at `index`: the instruction itself for a step laid out first for
    /// it -- its own step, its type-case, its callee always inlined or its
    /// eliminated block -- and, for an inlined scope's entry, the send that
    /// enters it without a test; `None` for a step laid out after another
    /// for the same instruction -- a type-case's arm, its scope's entry, or
    /// the send it falls through to -- and for an inlined scope's return.
    fn begun_at(&self, index: usize) -> Option<(ScopeId, u32)> {
        let step = &self.steps[index];
        let (scope, program_counter) = match &step.step {
            Step::Enter(_) => self.graph_scopes[step.scope.0 as usize].parent?,
            Step::Instruction { .. }
            | Step::TypeCase { .. }
            | Step::Return { .. }
            | Step::Always(_)
            | Step::Eliminated { .. } => (step.scope, step.program_counter),
            Step::Fork { .. } | Step::Share { .. } => return None,
        };
        (self.steps_of[scope.0 as usize][program_counter as usize] == step.original)
            .then_some((scope, program_counter))
    }

    /// Whether the step at `index`, lowered as `kind`, stores the program
    /// counter of the instruction it begins (`Node::StoreProgramCounter`):
    /// where that instruction is the reified frame's own and one at which
    /// the interpreter stores it on every path
    /// (`SnapshotInstruction::stores_program_counter`), and the step is not
    /// lowered by the instruction's template, which stores it itself
    /// (`sends::store_program_counter`), nor by a trap, whose exit hands the
    /// instruction to the interpreter. The one place that decides it, for
    /// every kind of step alike (`build_inlined_copy`).
    fn stores_program_counter(&self, index: usize, kind: &Kind) -> Option<u32> {
        if !self.reifying || matches!(kind, Kind::Frame | Kind::Trap { .. }) {
            return None;
        }
        let (scope, program_counter) = self.begun_at(index)?;
        let instruction = &self.scope(scope).snapshot.instructions[program_counter as usize];
        (self.reifies_frame_of(scope) && instruction.stores_program_counter())
            .then_some(program_counter)
    }

    /// The scope `scope` names.
    fn scope(&self, scope: ScopeId) -> &FlatScope<'snapshot> {
        &self.scopes[scope.0 as usize]
    }
}

/// The physical register `register` of a scope at `offset`.
fn physical(offset: u16, register: u16) -> u16 {
    offset.checked_add(register).expect(FRAME_BOUND)
}

/// How many stretches of inlined blocks each of `scopes` and the scopes it
/// is inlined into have together.
fn stretches_of_chains(scopes: &[GraphScope]) -> Vec<u64> {
    scopes
        .iter()
        .map(|scope| {
            let mut stretches = 0;
            let mut next = Some(scope);
            while let Some(scope) = next {
                stretches += scope.by_counter.stretch_count();
                next = scope.parent.map(|(sender, _)| &scopes[sender.0 as usize]);
            }
            stretches
        })
        .collect()
}

/// The graph's scope of `snapshot`'s body at `offset`, sent from `parent`,
/// running the eliminated block `block` if it is a block's, the blocks
/// `eliminated_before` says held before each of its instructions.
fn graph_scope_of(
    snapshot: &Snapshot,
    parent: Option<(ScopeId, u32)>,
    offset: u16,
    block: Option<EliminatedId>,
    eliminated_before: EliminatedBefore,
) -> GraphScope {
    GraphScope {
        code_id: snapshot.code_id,
        kind: snapshot.facts.kind,
        parent,
        offset,
        argument_count: snapshot.facts.argument_count,
        copied_count: snapshot.facts.copied_count,
        register_count: u16::try_from(snapshot.register_count())
            .expect("internal: a body names at most u16::MAX registers"),
        addresses_own_slots: snapshot.facts.addresses_own_slots,
        by_counter: ByCounter::of_body(snapshot, eliminated_before),
        entries_trapped: snapshot.entries_trapped.clone(),
        arrivals: snapshot.arrivals.clone(),
        block,
        makes: Vec::new(),
        #[cfg(ns_jit)]
        evidence: snapshot.evidence.clone(),
        split: Split::Never,
        class: None,
    }
}

/// A step laid out whose targets are not numbered yet: they name a
/// scope's instruction, entry or send.
enum Pending {
    Instruction {
        physical: SnapshotInstruction,
        original: SnapshotInstruction,
    },
    TypeCase {
        receiver: ReceiverOf,
        arms: Vec<(DispatchId, ArmTarget)>,
        sent: bool,
        site: u32,
    },
    Enter(Box<Entry>),
    Return {
        source: u16,
        destination: u16,
        sender: ScopeId,
        call: u32,
    },
    Always(Box<AlwaysStep>),
    Eliminated {
        destination: u16,
        block: EliminatedId,
    },
}

/// Where a type-case's arm goes: the entry of its callee's scope, or the
/// step of its callee always inlined.
enum ArmTarget {
    Scope(ScopeId),
    Step(usize),
}

/// An arm as it is laid out: its callee inlined as a scope, or always
/// inlined at the send.
enum LaidArm {
    Scope(ScopeId),
    Always(Box<AlwaysStep>),
}

/// What is left to lay out: a scope's instructions from one on, or the
/// send a type-case falls through to.
enum Work {
    Scope {
        scope: ScopeId,
        program_counter: u32,
    },
    Send {
        scope: ScopeId,
        program_counter: u32,
    },
}

/// How a send the plan inlines is laid out.
enum Lowered {
    /// Its one callee, taken without a test.
    Unguarded(LaidArm),
    /// A type-case over its arms' callees, falling through to the send
    /// itself if `sent`, to a trap otherwise.
    TypeCase {
        receiver: ReceiverOf,
        arms: Vec<(DispatchId, LaidArm)>,
        sent: bool,
    },
}

/// `Flat::of_plan`'s work.
struct Laying<'plan, 'snapshot> {
    tree: &'plan SnapshotTree,
    plan: &'plan InliningPlan,
    speculation: Speculation,
    snapshots: &'plan [&'snapshot Snapshot],
    graph_scopes: &'plan [GraphScope],
    steps: Vec<(ScopeId, u32, Pending)>,
    steps_of: Vec<Vec<usize>>,
    /// Each inlined scope's entry step.
    entries: Vec<usize>,
    /// The step of each send a type-case falls through to.
    sends: HashMap<(ScopeId, u32), usize>,
    /// The applications of the arms always inlined laid out, each once.
    arm_applications: Vec<ApplicationIndex>,
    /// The sites laid out as their arms.
    inlined_sites: u32,
}

impl Laying<'_, '_> {
    /// Lays every scope out, from the root's first instruction, by a
    /// stack of what is left rather than a recursion, which the chain of
    /// inlined scopes could take deeper than the native stack allows.
    fn lay_out(&mut self) {
        let mut work = vec![Work::Scope {
            scope: ScopeId::ROOT,
            program_counter: 0,
        }];
        while let Some(item) = work.pop() {
            match item {
                Work::Send {
                    scope,
                    program_counter,
                } => {
                    self.sends
                        .insert((scope, program_counter), self.steps.len());
                    let pending = self.instruction(scope, program_counter);
                    self.steps.push((scope, program_counter, pending));
                }
                Work::Scope {
                    scope,
                    program_counter,
                } => {
                    let snapshot = self.snapshots[scope.0 as usize];
                    if program_counter == 0 && scope != ScopeId::ROOT {
                        self.entries[scope.0 as usize] = self.steps.len();
                        let entry = self.entry(scope);
                        self.steps.push((scope, 0, Pending::Enter(Box::new(entry))));
                    }
                    let index = program_counter as usize;
                    if index == snapshot.instructions.len() {
                        assert!(
                            index == 0 || !snapshot.instructions[index - 1].falls_through(),
                            "internal: a body does not run off its end"
                        );
                        continue;
                    }
                    self.steps_of[scope.0 as usize][index] = self.steps.len();
                    work.push(Work::Scope {
                        scope,
                        program_counter: program_counter + 1,
                    });
                    let lowered = self.lowered(scope, program_counter);
                    if lowered.is_some() {
                        self.inlined_sites += 1;
                    }
                    match lowered {
                        None => {
                            // The plan's escape analysis counts a site with
                            // an inlined scope as a use of a block that only
                            // inlined code reads (`plan::Planner::escapes`):
                            // sent, it would read a block eliminated on that
                            // count.
                            debug_assert!(
                                !self.plan.sites.get(&(scope, program_counter)).is_some_and(
                                    |site| site
                                        .arms
                                        .iter()
                                        .any(|(_, _, arm)| matches!(arm, ArmPlan::Inline { .. }))
                                ),
                                "internal: the graph sends a site the plan inlines a scope at: {:?}",
                                snapshot.instructions[index]
                            );
                            let pending = self.instruction(scope, program_counter);
                            self.steps.push((scope, program_counter, pending));
                        }
                        Some(Lowered::Unguarded(LaidArm::Scope(callee))) => {
                            work.push(Work::Scope {
                                scope: callee,
                                program_counter: 0,
                            });
                        }
                        Some(Lowered::Unguarded(LaidArm::Always(always))) => {
                            self.steps
                                .push((scope, program_counter, Pending::Always(always)));
                        }
                        Some(Lowered::TypeCase {
                            receiver,
                            arms,
                            sent,
                        }) => {
                            let site = snapshot.sites[index]
                                .expect("internal: a planned send names its site")
                                .site;
                            if sent {
                                work.push(Work::Send {
                                    scope,
                                    program_counter,
                                });
                            }
                            // The arms always inlined lie right after the
                            // type-case, in its arms' order; the scopes'
                            // entries follow them.
                            let mut next_step = self.steps.len() + 1;
                            let mut targets = Vec::with_capacity(arms.len());
                            let mut always_steps = Vec::new();
                            let mut callees = Vec::new();
                            for (guard, arm) in arms {
                                match arm {
                                    LaidArm::Scope(callee) => {
                                        targets.push((guard, ArmTarget::Scope(callee)));
                                        callees.push(callee);
                                    }
                                    LaidArm::Always(always) => {
                                        targets.push((guard, ArmTarget::Step(next_step)));
                                        next_step += 1;
                                        always_steps.push(always);
                                    }
                                }
                            }
                            for callee in callees.into_iter().rev() {
                                work.push(Work::Scope {
                                    scope: callee,
                                    program_counter: 0,
                                });
                            }
                            self.steps.push((
                                scope,
                                program_counter,
                                Pending::TypeCase {
                                    receiver,
                                    arms: targets,
                                    sent,
                                    site,
                                },
                            ));
                            for always in always_steps {
                                self.steps
                                    .push((scope, program_counter, Pending::Always(always)));
                            }
                        }
                    }
                }
            }
        }
    }

    /// How the send at `program_counter` of `scope` is laid out, if the
    /// plan inlines it and the graph expresses its arms: an arm always
    /// inlined the graph does not express (`expressed`) is not taken, so a
    /// site with one falls through to its send; a lexical send past depth
    /// 0, whose receiver the walk out to its enclosing object finds, a
    /// frame node's, is sent, and the plan inlines nothing there
    /// (`plan::Planner::gather`).
    fn lowered(&mut self, scope: ScopeId, program_counter: u32) -> Option<Lowered> {
        let site = self.plan.sites.get(&(scope, program_counter))?;
        let offset = self.graph_scopes[scope.0 as usize].offset;
        let instruction = &self.snapshots[scope.0 as usize].instructions[program_counter as usize];
        let receiver = match instruction {
            SnapshotInstruction::SendPublic {
                receiver_register, ..
            }
            | SnapshotInstruction::SendInlinable {
                receiver_register, ..
            } => Some(ReceiverOf::Register(physical(offset, *receiver_register))),
            // A lexical send at depth 0 and a `super` send are the sender's
            // own receiver's.
            SnapshotInstruction::SendLexical { depth: 0, .. }
            | SnapshotInstruction::SendSuper { .. } => Some(ReceiverOf::SelfOf(scope)),
            _ => None,
        };
        let mut arms = Vec::with_capacity(site.arms.len());
        let mut applications = Vec::new();
        for (guard, application, arm) in &site.arms {
            match arm {
                ArmPlan::Inline { callee } => arms.push((*guard, LaidArm::Scope(*callee))),
                ArmPlan::Always(always) => {
                    let Some(receiver) = receiver else {
                        continue;
                    };
                    if let Some(step) = self.always_step(scope, program_counter, *always, receiver)
                    {
                        arms.push((*guard, LaidArm::Always(Box::new(step))));
                        applications.push(*application);
                    }
                }
            }
        }
        if arms.is_empty() {
            return None;
        }
        let every_arm = arms.len() == site.arms.len();
        let lowered = if site.fall_through == FallThrough::Unguarded {
            if !every_arm {
                return None;
            }
            Lowered::Unguarded(arms.pop().map(|(_, arm)| arm)?)
        } else {
            // Only a public send, or a lexical one at depth 0, tests its
            // receiver.
            let receiver = receiver
                .filter(|_| !matches!(instruction, SnapshotInstruction::SendSuper { .. }))?;
            Lowered::TypeCase {
                receiver,
                arms,
                sent: !(site.fall_through == FallThrough::Trap
                    && every_arm
                    && self.speculation == Speculation::Traps),
            }
        };
        for application in applications {
            if !self.arm_applications.contains(&application) {
                self.arm_applications.push(application);
            }
        }
        Some(lowered)
    }

    /// The step of `always`, the callee of the send at `program_counter`
    /// of `scope` whose receiver is `receiver`, if the graph expresses it.
    fn always_step(
        &self,
        scope: ScopeId,
        program_counter: u32,
        always: AlwaysInlined,
        receiver: ReceiverOf,
    ) -> Option<AlwaysStep> {
        let offset = self.graph_scopes[scope.0 as usize].offset;
        let snapshot = self.snapshots[scope.0 as usize];
        let sent = &snapshot.instructions[program_counter as usize];
        let (base, sources) = sent.argument_slots()?;
        let expressed = self.expressed(snapshot, program_counter, always, sources.len())?;
        Some(AlwaysStep {
            expressed,
            receiver,
            arguments: (0_u16..)
                .zip(sources)
                .map(|(position, source)| {
                    (
                        physical(offset, base.checked_add(position).expect(FRAME_BOUND)),
                        physical(offset, *source),
                    )
                })
                .collect(),
            destination: physical(offset, sent.register_written()?),
        })
    }

    /// What the graph expresses of `always`, sent at `program_counter` of
    /// `snapshot` with `argument_count` arguments; `None` where the graph
    /// sends it. A callee with a check -- one whose answer the operands may
    /// leave to the interpreter -- is expressed only in a copy that
    /// speculates, at a site that never trapped: a copy that speculates
    /// nothing never traps, and a check that failed at the site once would
    /// fail again. `^<parameter> value` and `cull:` activate a block, a
    /// scope of its own, and are sent; a builtin class's accessor is its
    /// class's machine word, which a simple node reads.
    /// `SmallInteger` arithmetic is not expressed at a fast path's
    /// fallback send, where the same test already failed: there a row
    /// that also takes a `Float` argument is its mixed operation alone.
    fn expressed(
        &self,
        snapshot: &Snapshot,
        program_counter: u32,
        always: AlwaysInlined,
        argument_count: usize,
    ) -> Option<Expressed> {
        let index = program_counter as usize;
        let checks = self.speculation == Speculation::Traps
            && snapshot
                .sites
                .get(index)
                .copied()
                .flatten()
                .is_some_and(|facts| !facts.trapped);
        let fixed = |field: u32| field < FIXED_FIELD_LIMIT;
        let expressed = match always {
            AlwaysInlined::SlotLoad { field } if fixed(field) && argument_count == 0 => {
                Expressed::FieldLoad { field }
            }
            AlwaysInlined::SlotStore { field } if fixed(field) && argument_count == 1 => {
                Expressed::FieldStore { field }
            }
            AlwaysInlined::LazyGetter { field }
                if checks && fixed(field) && argument_count == 0 =>
            {
                Expressed::LazyGetter { field }
            }
            AlwaysInlined::Constant(constant) => Expressed::Constant(match constant {
                QuickConstant::True => Immediate::boolean(true).bits(),
                QuickConstant::False => Immediate::boolean(false).bits(),
                QuickConstant::Nil => Immediate::NIL.bits(),
            }),
            AlwaysInlined::Receiver => Expressed::Receiver,
            AlwaysInlined::BuiltinClass(class) => Expressed::BuiltinClass(class),
            AlwaysInlined::Parameter(position) if usize::from(position) < argument_count => {
                Expressed::Parameter(usize::from(position))
            }
            AlwaysInlined::Primitive(primitive) => {
                let expressed = expressed_primitive(primitive, argument_count, checks)?;
                if !is_fallback_send(snapshot, program_counter) {
                    return Some(expressed);
                }
                return match expressed {
                    Expressed::Integer(_) => None,
                    Expressed::IntegerOrMixedFloat { float, .. } => Some(Expressed::Float(float)),
                    other => Some(other),
                };
            }
            AlwaysInlined::SlotLoad { .. }
            | AlwaysInlined::SlotStore { .. }
            | AlwaysInlined::LazyGetter { .. }
            | AlwaysInlined::Parameter(_)
            | AlwaysInlined::ValueOfParameter(_)
            | AlwaysInlined::CullParameter(_) => return None,
        };
        Some(expressed)
    }

    /// The return of the inlined scope `scope` with the value in its
    /// register `register`: the value bound to its send's destination in
    /// its sender, where it goes on.
    fn return_of(&self, scope: ScopeId, register: u16) -> Pending {
        let owner = &self.graph_scopes[scope.0 as usize];
        let (sender, call) = owner
            .parent
            .expect("internal: an inlined scope has a sender");
        let sent = &self.snapshots[sender.0 as usize].instructions[call as usize];
        let destination = sent
            .register_written()
            .expect("internal: an inlined send writes its destination");
        Pending::Return {
            source: physical(owner.offset, register),
            destination: physical(self.graph_scopes[sender.0 as usize].offset, destination),
            sender,
            call,
        }
    }

    /// The scope `depth` steps out from the block scope `scope`, as an
    /// outer local counts them (`Heap::frame_outward`): its home, then each
    /// home's own while it is a block's, no scope of a fallback closure's
    /// body counted; `scope` itself for 0. The plan inlines
    /// no block whose body reaches past the compile
    /// (`Planner::reaches_past_the_compile`).
    fn reached(&self, scope: ScopeId, depth: u16) -> ScopeId {
        let mut reached = scope;
        let home_of = |scope: ScopeId| {
            self.plan.scopes[scope.0 as usize]
                .block_of
                .expect("internal: an inlined block reaches no frame past the compile")
        };
        for _ in 0..depth {
            reached = home_of(reached);
            while self.snapshots[reached.0 as usize].facts.stands_in {
                reached = home_of(reached);
            }
        }
        reached
    }

    /// The instruction at `program_counter` of `scope` as a step: its
    /// registers physical, a `Return` of an inlined scope the scope's
    /// return to its sender, and its `LoadSelf` a read of the receiver its
    /// header binds. In an inlined block's scope an outer local is its
    /// home's register, and a `^` its home's return, both in the compile;
    /// a `MakeClosure` the plan eliminates makes nothing.
    fn instruction(&self, scope: ScopeId, program_counter: u32) -> Pending {
        let owner = &self.graph_scopes[scope.0 as usize];
        let original =
            self.snapshots[scope.0 as usize].instructions[program_counter as usize].clone();
        if let SnapshotInstruction::MakeClosure { destination, .. } = original
            && let Some(BlockPlan::Eliminated(block)) =
                self.plan.blocks.get(&(scope, program_counter))
        {
            return Pending::Eliminated {
                destination: physical(owner.offset, destination),
                block: *block,
            };
        }
        if owner.parent.is_some() {
            let block_scope = self.plan.scopes[scope.0 as usize].block_of.is_some();
            match original {
                SnapshotInstruction::Return { register }
                | SnapshotInstruction::ImplicitReturn { register } => {
                    return self.return_of(scope, register);
                }
                // A block's `^` returns from its first home that is no
                // block's: the root's own return, or an inlined method's.
                SnapshotInstruction::NonLocalReturn { register } if block_scope => {
                    let mut home = scope;
                    while let Some(outer) = self.plan.scopes[home.0 as usize].block_of {
                        home = outer;
                    }
                    if home != ScopeId::ROOT {
                        let returned = self.return_of(home, 0);
                        let Pending::Return {
                            destination,
                            sender,
                            call,
                            ..
                        } = returned
                        else {
                            unreachable!("internal: a return is a return");
                        };
                        return Pending::Return {
                            source: physical(owner.offset, register),
                            destination,
                            sender,
                            call,
                        };
                    }
                    let returned = SnapshotInstruction::Return {
                        register: physical(owner.offset, register),
                    };
                    return Pending::Instruction {
                        physical: returned,
                        original,
                    };
                }
                SnapshotInstruction::LoadOuterLocal {
                    destination,
                    depth,
                    index,
                } if block_scope => {
                    let reached = &self.graph_scopes[self.reached(scope, depth).0 as usize];
                    return Pending::Instruction {
                        physical: SnapshotInstruction::Move {
                            destination: physical(owner.offset, destination),
                            source: physical(reached.offset, index),
                        },
                        original,
                    };
                }
                SnapshotInstruction::StoreOuterLocal {
                    source,
                    depth,
                    index,
                } if block_scope => {
                    let reached = &self.graph_scopes[self.reached(scope, depth).0 as usize];
                    return Pending::Instruction {
                        physical: SnapshotInstruction::StoreLocal {
                            source: physical(owner.offset, source),
                            slot: physical(reached.offset, index),
                        },
                        original,
                    };
                }
                SnapshotInstruction::ReturnSlotIfFilled { .. }
                | SnapshotInstruction::NonLocalReturn { .. } => {
                    panic!("internal: an inlined method returns only by a `Return`")
                }
                _ => {}
            }
        }
        let receiver = owner
            .parent
            .map(|_| owner.header_register(HeaderBinding::Receiver));
        Pending::Instruction {
            physical: relocate(&original, owner.offset, receiver),
            original,
        }
    }

    /// The entry of the inlined scope `scope`: its parameters bound to the
    /// send's arguments, its receiver to the send's, its current class to
    /// the one the send's lookup found its method at -- `level` steps up
    /// from the receiver's class for a public or lexical send, from the
    /// sender's current class for a private one, and one step more for a
    /// `super` send, which starts at the superclass -- and its named
    /// temporaries to `nil`, as the interpreter's push does.
    fn entry(&self, scope: ScopeId) -> Entry {
        let callee = &self.graph_scopes[scope.0 as usize];
        let planned = &self.plan.scopes[scope.0 as usize];
        if let Some(home) = planned.block_of {
            return self.block_entry(scope, home);
        }
        let (sender, call) = planned
            .parent
            .expect("internal: an inlined scope has a sender");
        let sender_scope = &self.graph_scopes[sender.0 as usize];
        let sender_snapshot = self.snapshots[sender.0 as usize];
        let sent = &sender_snapshot.instructions[call as usize];
        let (_, sources) = sent
            .argument_slots()
            .expect("internal: an inlined send lays its arguments on slots");
        let level = planned.level.unwrap_or(0);
        let private = sender_snapshot
            .sites
            .get(call as usize)
            .copied()
            .flatten()
            .and_then(|facts| self.tree.sites.get(&(sender_snapshot.code_id, facts.site)))
            .is_some_and(|candidates| candidates.private);
        let sender_class = sender_scope.header_register(HeaderBinding::CurrentClass);
        let (receiver, class_start, sender_class, class_steps) = match sent {
            SnapshotInstruction::SendPublic {
                receiver_register, ..
            }
            | SnapshotInstruction::SendInlinable {
                receiver_register, ..
            } => (
                ReceiverOf::Register(physical(sender_scope.offset, *receiver_register)),
                ClassStart::ClassOf,
                None,
                level,
            ),
            SnapshotInstruction::SendLexical { .. } if private => (
                ReceiverOf::SelfOf(sender),
                ClassStart::Class,
                Some(sender_class),
                level,
            ),
            SnapshotInstruction::SendLexical { .. } => {
                (ReceiverOf::SelfOf(sender), ClassStart::ClassOf, None, level)
            }
            SnapshotInstruction::SendSuper { .. } => (
                ReceiverOf::SelfOf(sender),
                ClassStart::Class,
                Some(sender_class),
                level
                    .checked_add(1)
                    .expect("internal: a level fits a u16 with a step to spare"),
            ),
            _ => panic!("internal: only a send is inlined"),
        };
        let class_source = sender_class.map(|_| sender);
        let facts = &self.snapshots[scope.0 as usize].facts;
        let named_start = physical(callee.argument_count, crate::bytecode::HEADER_REGISTERS);
        let named_end = facts.local_count.max(named_start);
        Entry {
            receiver,
            arguments: (0_u16..)
                .zip(sources)
                .map(|(index, source)| {
                    (
                        physical(callee.offset, index),
                        physical(sender_scope.offset, *source),
                    )
                })
                .collect(),
            class_start,
            sender_class,
            class_source,
            class_steps,
            receiver_register: callee.header_register(HeaderBinding::Receiver),
            class_register: callee.header_register(HeaderBinding::CurrentClass),
            temporaries: physical(callee.offset, named_start)..physical(callee.offset, named_end),
        }
    }

    /// The entry of the block scope `scope`, whose block `home` made: as
    /// the interpreter's push of a closure lays it -- its parameters bound
    /// to the `value` send's arguments, its receiver and current class to
    /// its home's, its copied values to what the registers they were
    /// copied from hold, which the plan keeps unwritten while the block
    /// lives (`Planner::copied_source_written`), and its other named
    /// temporaries to `nil`.
    fn block_entry(&self, scope: ScopeId, home: ScopeId) -> Entry {
        let callee = &self.graph_scopes[scope.0 as usize];
        let planned = &self.plan.scopes[scope.0 as usize];
        let (sender, call) = planned
            .parent
            .expect("internal: an inlined scope has a sender");
        let sender_scope = &self.graph_scopes[sender.0 as usize];
        let home_scope = &self.graph_scopes[home.0 as usize];
        let sent = &self.snapshots[sender.0 as usize].instructions[call as usize];
        let (_, sources) = sent
            .argument_slots()
            .expect("internal: an inlined send lays its arguments on slots");
        let block = planned
            .block
            .expect("internal: a block's scope runs an eliminated block");
        let made_at = self
            .plan
            .blocks
            .iter()
            .find(|(_, planned)| **planned == BlockPlan::Eliminated(block))
            .map(|((_, program_counter), _)| *program_counter)
            .expect("internal: an eliminated block is made in its home");
        let SnapshotInstruction::MakeClosure { copied, .. } =
            &self.snapshots[home.0 as usize].instructions[made_at as usize]
        else {
            panic!("internal: a block is made by a `MakeClosure`");
        };
        let copied_start = physical(callee.argument_count, crate::bytecode::HEADER_REGISTERS);
        let mut arguments: Vec<(u16, u16)> = (0_u16..)
            .zip(sources)
            .map(|(index, source)| {
                (
                    physical(callee.offset, index),
                    physical(sender_scope.offset, *source),
                )
            })
            .collect();
        arguments.extend((0_u16..).zip(copied).map(|(position, source)| {
            (
                physical(callee.offset, physical(copied_start, position)),
                physical(home_scope.offset, *source),
            )
        }));
        let facts = &self.snapshots[scope.0 as usize].facts;
        let named_start = physical(copied_start, facts.copied_count);
        let named_end = facts.local_count.max(named_start);
        Entry {
            receiver: ReceiverOf::SelfOf(home),
            arguments,
            // Its home's current class, no step from it.
            class_start: ClassStart::Class,
            sender_class: Some(home_scope.header_register(HeaderBinding::CurrentClass)),
            class_source: Some(home),
            class_steps: 0,
            receiver_register: callee.header_register(HeaderBinding::Receiver),
            class_register: callee.header_register(HeaderBinding::CurrentClass),
            temporaries: physical(callee.offset, named_start)..physical(callee.offset, named_end),
        }
    }
}

/// What the graph expresses of the leaf `primitive` sent with
/// `argument_count` arguments, `checks` saying whether a callee with a
/// check is expressed (`Laying::expressed`): only `class` has none. A
/// `SmallInteger` row that also takes a `Float` argument is both its
/// fast path and its mixed operation; every other row machine code
/// computes a float operation of is that operation (`FloatOperation::of_primitive`),
/// whose arm the plan takes only for the receivers its row's operation
/// is for (`plan::expressed`).
fn expressed_primitive(
    primitive: Primitive,
    argument_count: usize,
    checks: bool,
) -> Option<Expressed> {
    let float = FloatOperation::of_primitive(primitive)
        .filter(|operation| operation.argument_count() == argument_count);
    let row = IntegerRowOperation::of_primitive(primitive)
        .filter(|operation| operation.argument_count() == argument_count);
    let expressed = match (primitive, argument_count) {
        (Primitive::Object(ObjectPrimitive::Class), 0) => return Some(Expressed::ClassOf),
        (Primitive::Object(ObjectPrimitive::Identical), 1) => Expressed::Identity,
        (Primitive::Value(ValuePrimitive::SameAs), 1) => Expressed::ConstantIdentity,
        (Primitive::Collection(CollectionPrimitive::ElementAt), 1) => {
            Expressed::IndexedLoad(LoadKind::Element(IndexedKind::Array))
        }
        (Primitive::Collection(CollectionPrimitive::ElementAtPut), 2) => {
            Expressed::IndexedStore(IndexedKind::Array)
        }
        (Primitive::Bytes(BytePrimitive::ElementAt), 1) => {
            Expressed::IndexedLoad(LoadKind::Element(IndexedKind::ByteArray))
        }
        (Primitive::Bytes(BytePrimitive::ElementAtPut), 2) => {
            Expressed::IndexedStore(IndexedKind::ByteArray)
        }
        (Primitive::Collection(CollectionPrimitive::Size), 0) => {
            Expressed::IndexedSize(SizedKind::Array)
        }
        (Primitive::String(StringPrimitive::Size), 0) => Expressed::IndexedSize(SizedKind::String),
        // A String is read, never stored into: its `at:put:` is no row.
        (Primitive::String(StringPrimitive::ElementAt), 1) => {
            Expressed::IndexedLoad(LoadKind::CodePoint)
        }
        (Primitive::Collection(CollectionPrimitive::Allocate), 1) => Expressed::NewArray,
        _ if let Some(operation) = row => Expressed::IntegerRow(operation),
        (Primitive::Integer(integer), 1) => Expressed::Integer(match integer {
            IntegerPrimitive::Add => IntegerOperation::Add,
            IntegerPrimitive::Subtract => IntegerOperation::Subtract,
            IntegerPrimitive::Multiply => IntegerOperation::Multiply,
            IntegerPrimitive::FloorDivide => IntegerOperation::FloorDivide,
            IntegerPrimitive::Less => IntegerOperation::Less,
            IntegerPrimitive::Greater => IntegerOperation::Greater,
            IntegerPrimitive::LessOrEqual => IntegerOperation::LessOrEqual,
            IntegerPrimitive::GreaterOrEqual => IntegerOperation::GreaterOrEqual,
            IntegerPrimitive::Equal => IntegerOperation::Equal,
            _ => return None,
        })
        .mixed_with(float),
        _ => Expressed::Float(float?),
    };
    checks.then_some(expressed)
}

/// Whether the graph expresses the leaf `primitive` sent with
/// `argument_count` arguments in a copy that speculates
/// (`expressed_primitive`), which the plan's own table is held to.
#[cfg(test)]
pub(super) fn expresses_primitive(primitive: Primitive, argument_count: usize) -> bool {
    expressed_primitive(primitive, argument_count, true).is_some()
}

impl Expressed {
    /// An integer fast path whose row also takes a `Float` argument: the
    /// fast path, then the mixed operation (`IntegerOrMixedFloat`).
    fn mixed_with(self, float: Option<FloatOperation>) -> Expressed {
        match (self, float) {
            (
                Expressed::Integer(integer),
                Some(
                    float @ (FloatOperation::Arithmetic {
                        receiver: FloatReceiver::SmallInteger,
                        ..
                    }
                    | FloatOperation::Compare {
                        receiver: FloatReceiver::SmallInteger,
                        ..
                    }),
                ),
            ) => Expressed::IntegerOrMixedFloat { integer, float },
            (expressed, _) => expressed,
        }
    }
}

/// Whether the send at `program_counter` of `snapshot` is an integer fast
/// path's fallback.
fn is_fallback_send(snapshot: &Snapshot, program_counter: u32) -> bool {
    snapshot.instructions.iter().any(|instruction| {
        matches!(instruction, SnapshotInstruction::IntegerBinary { target, .. } if *target == program_counter)
    })
}

/// `instruction` of a scope at `offset`, its registers numbered
/// physically; a `LoadSelf` of an inlined scope, whose receiver is the
/// binding of its header word `receiver`, a read of that word. Jump
/// targets stay the scope's (`retarget`), and so does an outer local's
/// index, a register of another frame.
fn relocate(
    instruction: &SnapshotInstruction,
    offset: u16,
    receiver: Option<u16>,
) -> SnapshotInstruction {
    let moved = |register: u16| {
        register
            .checked_add(offset)
            .expect("internal: a scope's registers fit the physical frame")
    };
    let all = |registers: &[u16]| registers.iter().map(|register| moved(*register)).collect();
    match instruction.clone() {
        SnapshotInstruction::LoadSelf { destination } => match receiver {
            Some(receiver) => SnapshotInstruction::Move {
                destination: moved(destination),
                source: receiver,
            },
            None => SnapshotInstruction::LoadSelf {
                destination: moved(destination),
            },
        },
        SnapshotInstruction::LoadLiteral {
            destination,
            literal,
        } => SnapshotInstruction::LoadLiteral {
            destination: moved(destination),
            literal,
        },
        SnapshotInstruction::LoadEnclosingObject { destination, depth } => {
            SnapshotInstruction::LoadEnclosingObject {
                destination: moved(destination),
                depth,
            }
        }
        SnapshotInstruction::Move {
            destination,
            source,
        } => SnapshotInstruction::Move {
            destination: moved(destination),
            source: moved(source),
        },
        SnapshotInstruction::StoreLocal { source, slot } => SnapshotInstruction::StoreLocal {
            source: moved(source),
            slot: moved(slot),
        },
        SnapshotInstruction::LoadOuterLocal {
            destination,
            depth,
            index,
        } => SnapshotInstruction::LoadOuterLocal {
            destination: moved(destination),
            depth,
            index,
        },
        SnapshotInstruction::StoreOuterLocal {
            source,
            depth,
            index,
        } => SnapshotInstruction::StoreOuterLocal {
            source: moved(source),
            depth,
            index,
        },
        SnapshotInstruction::SendLexical {
            depth,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendLexical {
            depth,
            selector,
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::SendPublic {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendPublic {
            selector,
            receiver_register: moved(receiver_register),
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::SendInlinable {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendInlinable {
            selector,
            receiver_register: moved(receiver_register),
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::SendSuper {
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendSuper {
            selector,
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure,
        } => SnapshotInstruction::SendMirror {
            primitive,
            mirror_register: moved(mirror_register),
            subject_register: moved(subject_register),
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            failure,
        },
        SnapshotInstruction::MakeArray {
            destination,
            element_registers,
        } => SnapshotInstruction::MakeArray {
            destination: moved(destination),
            element_registers: all(&element_registers),
        },
        SnapshotInstruction::MakeVector { destination, size } => SnapshotInstruction::MakeVector {
            destination: moved(destination),
            size,
        },
        SnapshotInstruction::LoadVector {
            destination,
            vector,
            index,
        } => SnapshotInstruction::LoadVector {
            destination: moved(destination),
            vector: moved(vector),
            index,
        },
        SnapshotInstruction::StoreVector {
            vector,
            index,
            source,
        } => SnapshotInstruction::StoreVector {
            vector: moved(vector),
            index,
            source: moved(source),
        },
        SnapshotInstruction::InitializeSlot { source, own_index } => {
            SnapshotInstruction::InitializeSlot {
                source: moved(source),
                own_index,
            }
        }
        SnapshotInstruction::ReturnSlotIfFilled { own_index } => {
            SnapshotInstruction::ReturnSlotIfFilled { own_index }
        }
        SnapshotInstruction::MakeFuture {
            destination,
            closure,
        } => SnapshotInstruction::MakeFuture {
            destination: moved(destination),
            closure: moved(closure),
        },
        SnapshotInstruction::ResolveFuture {
            destination,
            source,
        } => SnapshotInstruction::ResolveFuture {
            destination: moved(destination),
            source: moved(source),
        },
        SnapshotInstruction::LoadOwnSlot {
            destination,
            own_index,
        } => SnapshotInstruction::LoadOwnSlot {
            destination: moved(destination),
            own_index,
        },
        SnapshotInstruction::InitializeSlotProvisionally { source, own_index } => {
            SnapshotInstruction::InitializeSlotProvisionally {
                source: moved(source),
                own_index,
            }
        }
        SnapshotInstruction::Return { register } => SnapshotInstruction::Return {
            register: moved(register),
        },
        SnapshotInstruction::ImplicitReturn { register } => SnapshotInstruction::ImplicitReturn {
            register: moved(register),
        },
        SnapshotInstruction::NonLocalReturn { register } => SnapshotInstruction::NonLocalReturn {
            register: moved(register),
        },
        SnapshotInstruction::SignalNonBoolean { register } => {
            SnapshotInstruction::SignalNonBoolean {
                register: moved(register),
            }
        }
        SnapshotInstruction::Jump { target } => SnapshotInstruction::Jump { target },
        SnapshotInstruction::JumpIfNotBoolean { register, target } => {
            SnapshotInstruction::JumpIfNotBoolean {
                register: moved(register),
                target,
            }
        }
        SnapshotInstruction::BranchIfFalse { register, target } => {
            SnapshotInstruction::BranchIfFalse {
                register: moved(register),
                target,
            }
        }
        SnapshotInstruction::BranchIfTrue { register, target } => {
            SnapshotInstruction::BranchIfTrue {
                register: moved(register),
                target,
            }
        }
        SnapshotInstruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } => SnapshotInstruction::IntegerBinary {
            operation,
            destination: moved(destination),
            left: moved(left),
            right: moved(right),
            target,
        },
        SnapshotInstruction::AllocateInstance { destination } => {
            SnapshotInstruction::AllocateInstance {
                destination: moved(destination),
            }
        }
        SnapshotInstruction::InitializeInstance {
            instance,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeInstance {
            instance: moved(instance),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::CompleteInstance { instance } => {
            SnapshotInstruction::CompleteInstance {
                instance: moved(instance),
            }
        }
        SnapshotInstruction::CheckAppliedClause { steps, selector } => {
            SnapshotInstruction::CheckAppliedClause { steps, selector }
        }
        SnapshotInstruction::InitializeSuperclass {
            steps,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeSuperclass {
            steps,
            selector,
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::InitializeAppliedLevel {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeAppliedLevel {
            steps,
            argument_base: moved(argument_base),
            argument_sources: all(&argument_sources),
            destination: moved(destination),
            call_site,
        },
        SnapshotInstruction::MakeClosure {
            destination,
            block,
            parameter_count,
            copied,
            retains,
            reads_by_reference,
            stands_in,
        } => SnapshotInstruction::MakeClosure {
            destination: moved(destination),
            block,
            parameter_count,
            copied: all(&copied),
            retains,
            reads_by_reference,
            stands_in,
        },
    }
}

/// Renumbers `instruction`'s jump target, if it has one, by `step_of`.
fn retarget(instruction: &mut SnapshotInstruction, step_of: impl Fn(u32) -> u32) {
    match instruction {
        SnapshotInstruction::Jump { target }
        | SnapshotInstruction::JumpIfNotBoolean { target, .. }
        | SnapshotInstruction::BranchIfFalse { target, .. }
        | SnapshotInstruction::BranchIfTrue { target, .. }
        | SnapshotInstruction::IntegerBinary { target, .. }
        | SnapshotInstruction::SendMirror {
            failure: target, ..
        } => *target = step_of(*target),
        _ => {}
    }
}

/// A set of registers, one bit each.
#[derive(Clone, PartialEq, Eq)]
struct RegisterSet {
    words: Vec<u64>,
}

impl RegisterSet {
    fn empty(register_count: usize) -> RegisterSet {
        RegisterSet {
            words: vec![0; register_count.div_ceil(64)],
        }
    }

    fn full(register_count: usize) -> RegisterSet {
        let mut set = RegisterSet::empty(register_count);
        for register in 0..register_count {
            set.insert(register);
        }
        set
    }

    fn contains(&self, register: usize) -> bool {
        self.words[register / 64] & (1 << (register % 64)) != 0
    }

    fn insert(&mut self, register: usize) {
        self.words[register / 64] |= 1 << (register % 64);
    }

    fn intersect_with(&mut self, other: &RegisterSet) {
        for (word, other) in self.words.iter_mut().zip(&other.words) {
            *word &= other;
        }
    }

    fn registers(&self) -> impl Iterator<Item = usize> {
        (0..self.words.len() * 64).filter(|register| self.contains(*register))
    }
}

/// What a pass around the loops through one head may do to the
/// registers a description names at the head.
struct LoopFacts {
    /// The registers named at the head that an instruction in a loop writes,
    /// or that one of its blocks drops.
    written: RegisterSet,
    /// What a frame may bring at the head that no way of the graph does, by its
    /// register: what refused frames brought (`Snapshot::arrivals`) -- nothing
    /// at the head of an inlined scope's loop, whose body's own copies take the
    /// frames --, and anything in a register only a block may still read, which
    /// the frame may have dropped (`Builder::only_for_blocks`). Nothing in a
    /// register that holds an eliminated block there, which no frame can bring.
    arrives: HashMap<usize, Arrived>,
    /// The registers something so arrives in at the head or at one of a loop
    /// inside this one: what a pass around it leaves there is that head's phi.
    arrives_within: RegisterSet,
}

/// Where control goes from a step: on, after the step's writes, at
/// `next` -- the following step, or a return's continuation; without them
/// at `target`, its jump target; and at each of `others`, a type-case's
/// arms and fall-through. `ends_block` says whether the step's kind ends
/// its block whatever follows it, and `starts_block` whether it begins
/// one: an inlined scope's entry, so that a block holds one scope's steps.
/// `branches` says whether the block ends in a branch, whatever its ways lead
/// to: a conditional without its third way, or one that jumps to the step it
/// falls through to, has one place to go to and still no room past its test.
struct Edges {
    next: Option<usize>,
    target: Option<usize>,
    others: Vec<usize>,
    ends_block: bool,
    starts_block: bool,
    branches: bool,
}

/// A block before its nodes are built: the steps it holds, empty for an
/// entry block or an edge block, and where control goes after it.
struct Shape {
    scope: ScopeId,
    instructions: Range<usize>,
    /// The step whose leftover analysis holds at the block's top: its
    /// first, or, for a block with none, that of the block it leads to.
    top: usize,
    /// The block the last step falls through to; for a block with no
    /// step, the block it leads to.
    next: Option<usize>,
    /// The block the last step's jump target is.
    target: Option<usize>,
    /// The blocks a type-case the block ends in leads to.
    others: Vec<usize>,
}

impl Shape {
    fn successors(&self) -> Vec<usize> {
        let mut successors = Vec::with_capacity(2 + self.others.len());
        for block in [self.next, self.target]
            .into_iter()
            .flatten()
            .chain(self.others.iter().copied())
        {
            if !successors.contains(&block) {
                successors.push(block);
            }
        }
        successors
    }
}

/// The register state at a point of a path: the value each register holds,
/// `None` for one no description names and nothing reads, and for a register
/// blocks share whose word may have been written since
/// (`Flat::shared`), which its next read reads again. An inlined scope's
/// current class is bound once something needed it (`Builder::scope_class`),
/// though no description names it.
#[derive(Clone, Default)]
struct State {
    bindings: Vec<Option<ValueId>>,
    /// The step the path stands before, or in.
    step: usize,
}

impl State {
    /// No register bound, before the step at `step`.
    fn unbound(register_count: usize, step: usize) -> State {
        State {
            bindings: vec![None; register_count],
            step,
        }
    }
}

impl std::ops::Index<usize> for State {
    type Output = Option<ValueId>;

    fn index(&self, register: usize) -> &Option<ValueId> {
        &self.bindings[register]
    }
}

impl std::ops::IndexMut<usize> for State {
    fn index_mut(&mut self, register: usize) -> &mut Option<ValueId> {
        &mut self.bindings[register]
    }
}

/// The registers a block drops beside those of a making in it: each holds the
/// word of a dropped variable from there on (`SharingWay::dropped`).
#[derive(Default)]
struct Drops {
    /// Before its first step: those some way in dropped and another did not.
    top: Vec<u16>,
    /// Past its last, where a loop's head comes next: those the head's way
    /// dropped, so that every way into the loop brings them dropped.
    end: Vec<u16>,
}

struct Builder<'flat> {
    flat: &'flat Flat<'flat>,
    /// What decides each step's kind beside it (`kind_of`).
    choices: Vec<Choice>,
    /// Each step's guard, as `choices` holds it.
    guards: Vec<Guard>,
    reads: Vec<Vec<u16>>,
    written: Vec<Vec<u16>>,
    register_count: usize,
    shapes: Vec<Shape>,
    /// The block each run of steps begins, by its first step.
    block_at: HashMap<usize, usize>,
    blocks: Vec<Block>,
    /// Each step's first node in the blocks, by its block, its position
    /// and its flat step's index: the graph's `built_step_starts`, which
    /// only a graph with a float candidate is given, its program counters
    /// read off the flat steps then.
    step_starts: Vec<(usize, usize, usize)>,
    /// Whether a node made so far may define a `Float64`
    /// (`Graph::float_candidates`).
    float_candidates: bool,
    /// For each block, the registers a description names at its top, those
    /// blocks share and the root's own header apart, whose words are always
    /// current.
    named: Vec<RegisterSet>,
    /// What each block drops, decided before any is built, since what a loop
    /// drops is what a pass around it changes (`LoopFacts::written`).
    drops: Vec<Drops>,
    /// For each loop head, what a pass around a loop through it may do
    /// to its registers.
    loops: Vec<Option<LoopFacts>>,
    /// The word of a dropped variable, in a graph that keeps ways apart: one
    /// value for all of them, so that ways that dropped a register agree on it.
    dropped_value: Option<ValueId>,
    /// Each built block's state where its end leaves it, and, for a block
    /// ending in an integer fast path or a mirror send, the state its
    /// fallback or its failure is taken with: the destination as before.
    exits: Vec<State>,
    fallback_exits: Vec<Option<State>>,
    /// How many values were made so far.
    value_count: u32,
    /// The root's receiver, which the entry block defines.
    receiver: Option<ValueId>,
}

impl<'flat> Builder<'flat> {
    fn new(
        flat: &'flat Flat<'flat>,
        speculation: Speculation,
        known_boolean: &[bool],
    ) -> Builder<'flat> {
        let steps = &flat.steps;
        assert!(
            !steps.is_empty(),
            "internal: a body holds at least one instruction"
        );
        let choices = choices_of(flat, speculation, known_boolean);
        // A jump to the fallback reads nothing and writes nothing: the
        // fallback send reads the operands. A send that traps writes
        // nothing either; it reads what the interpreter's send, run again,
        // reads.
        let reads: Vec<Vec<u16>> = steps
            .iter()
            .zip(&choices)
            .map(|(step, choice)| step_reads(flat, step, *choice))
            .collect();
        let written: Vec<Vec<u16>> = steps
            .iter()
            .zip(&choices)
            .map(|(step, choice)| step_writes(step, *choice))
            .collect();
        let register_count = flat.register_count;
        let edges: Vec<Edges> = (0..steps.len())
            .map(|index| edges_of(flat, index, choices[index]))
            .collect();
        let raises = |step: usize| flat.raised_past(step, choices[step]).is_some();
        let (shapes, block_at) = shapes_of(flat, &edges, &raises);
        let block_count = shapes.len();
        let mut builder = Builder {
            flat,
            guards: choices.iter().map(|choice| choice.guard).collect(),
            choices,
            reads,
            written,
            register_count,
            shapes,
            block_at,
            blocks: Vec::with_capacity(block_count),
            step_starts: Vec::with_capacity(flat.steps.len()),
            float_candidates: false,
            named: Vec::new(),
            drops: Vec::new(),
            loops: Vec::new(),
            dropped_value: None,
            exits: vec![State::default(); block_count],
            fallback_exits: vec![None; block_count],
            value_count: 0,
            receiver: None,
        };
        builder.lay_out_blocks();
        builder.named = builder.named_at_tops();
        builder.drops = builder.drops();
        builder.loops = builder.loops();
        builder
    }

    /// What the step at `index` becomes.
    fn kind(&self, index: usize) -> Kind {
        let step = &self.flat.steps[index];
        match &step.step {
            Step::Instruction { physical, .. } => kind_of(
                physical,
                step.next,
                self.choices[index],
                self.flat.scope(step.scope).own_slot_base,
                self.flat.returns_by_template(step.scope),
            ),
            Step::TypeCase { .. } => Kind::TypeCase,
            Step::Enter(_) => Kind::Enter,
            Step::Return { .. } => Kind::InlinedReturn,
            Step::Always(_) => Kind::Always,
            Step::Eliminated { destination, block } => Kind::EliminatedBlock {
                destination: *destination,
                block: *block,
            },
            Step::Fork { .. } => Kind::Fork,
            Step::Share { .. } => Kind::Share,
        }
    }

    /// The registers blocks share in `block`.
    fn shared_in(&self, block: usize) -> &'flat SortedRanges {
        self.flat.shared_at(self.shapes[block].top)
    }

    fn build(mut self) -> Graph {
        for block in 0..self.blocks.len() {
            self.build_block(block);
        }
        debug_assert!(
            self.blocks
                .iter()
                .all(|block| block.phis.iter().all(|phi| !phi.inputs.contains(&UNFILLED))),
            "internal: every back edge filled its head's phis"
        );
        let mut graph = Graph::with_scopes(self.blocks, self.flat.graph_scopes.clone());
        graph
            .arm_applications
            .clone_from(&self.flat.arm_applications);
        graph.inlined_sites = self.flat.inlined_sites;
        graph.reifying = self.flat.reifying;
        graph.retaining = self.flat.retaining;
        graph.shared = self.flat.shared.clone();
        graph.ways = self.flat.ways.clone();
        if self.float_candidates {
            graph.built_step_starts = self
                .step_starts
                .iter()
                .map(|&(block, start, index)| (block, start, self.flat.stands_at(index)))
                .collect();
        }
        graph.float_candidates = self.float_candidates;
        graph
    }

    /// The blocks, each with its predecessors and whether it heads a
    /// loop, their phis, nodes and ends still to build.
    fn lay_out_blocks(&mut self) {
        let mut predecessors: Vec<Vec<BlockId>> = vec![Vec::new(); self.shapes.len()];
        for (block, shape) in self.shapes.iter().enumerate() {
            for successor in shape.successors() {
                predecessors[successor].push(BlockId::of_index(block));
            }
        }
        for (block, (shape, predecessors)) in self.shapes.iter().zip(predecessors).enumerate() {
            let loop_head = predecessors
                .iter()
                .any(|predecessor| predecessor.index() >= block);
            self.blocks.push(Block {
                scope: shape.scope,
                stands_at: self.flat.stands_at(shape.top),
                phis: Vec::new(),
                nodes: Vec::new(),
                end: End::Frame,
                predecessors,
                loop_head,
                step_starts: StepStarts::default(),
                end_is_step: false,
            });
        }
    }

    /// The registers `named` says of each block.
    fn named_at_tops(&self) -> Vec<RegisterSet> {
        let own = &self.flat.graph_scopes[0];
        let header = own.argument_count..physical(own.argument_count, HEADER_REGISTERS);
        let end = u16::try_from(self.register_count).unwrap_or(u16::MAX);
        self.shapes
            .iter()
            .map(|shape| {
                let shared = self.flat.shared_at(shape.top);
                let mut named = RegisterSet::empty(self.register_count);
                for register in self.flat.unnamed[shape.top].outside(0..end) {
                    if !header.contains(&register) && !shared.contains(register) {
                        named.insert(usize::from(register));
                    }
                }
                named
            })
            .collect()
    }

    /// Every register `block` binds to another value, by an instruction or by
    /// dropping what it held.
    fn changed_in(&self, block: usize) -> Vec<u16> {
        let drops = &self.drops[block];
        let mut changed: Vec<u16> = drops.top.iter().chain(&drops.end).copied().collect();
        for index in self.shapes[block].instructions.clone() {
            changed.extend(&self.written[index]);
            changed.extend(self.dropped_before(index));
            changed.extend(self.dropped_past(block, index));
        }
        changed
    }

    /// What each block drops because of its way (`Drops`): one walk over the
    /// blocks, which carries which registers are known to hold a dropped
    /// variable's word.
    fn drops(&self) -> Vec<Drops> {
        let flat = self.flat;
        if flat.ways.len() == 1 {
            return self.shapes.iter().map(|_| Drops::default()).collect();
        }
        let mut all = Vec::with_capacity(self.shapes.len());
        // Those known past each block's end, and, on the way of its last step's
        // jump, before what the step writes.
        let mut left: Vec<[BTreeSet<u16>; 2]> = Vec::with_capacity(self.shapes.len());
        for (block, shape) in self.shapes.iter().enumerate() {
            let shared = self.shared_in(block);
            let unknown = |known: &BTreeSet<u16>, step: usize| -> Vec<u16> {
                (flat.way_of(step).dropped().iter().copied())
                    .filter(|register| !known.contains(register))
                    .filter(|register| {
                        shared.contains(*register)
                            || self.is_named_before(step, usize::from(*register))
                    })
                    .collect()
            };
            let ways_in: Vec<&BTreeSet<u16>> = (self.blocks[block].predecessors.iter())
                .filter(|predecessor| predecessor.index() < block)
                .map(|predecessor| {
                    let jumps = self.shapes[predecessor.index()].target == Some(block);
                    &left[predecessor.index()][usize::from(jumps)]
                })
                .collect();
            let mut known: BTreeSet<u16> = (flat.way_of(shape.top).dropped().iter().copied())
                .filter(|_| !ways_in.is_empty())
                .filter(|register| ways_in.iter().all(|left| left.contains(register)))
                .collect();
            let top = unknown(&known, shape.top);
            debug_assert!(
                top.is_empty() || !self.blocks[block].loop_head,
                "internal: every way into a loop drops what the way at its head dropped"
            );
            known.extend(&top);
            let mut jumping = None;
            for index in shape.instructions.clone() {
                known.extend(self.dropped_before(index));
                if index + 1 == shape.instructions.end {
                    jumping = Some(known.clone());
                }
                for register in &self.written[index] {
                    known.remove(register);
                }
                known.extend(self.dropped_past(block, index));
            }
            let mut jumping = jumping.unwrap_or_else(|| known.clone());
            let mut end = Vec::new();
            if let [successor] = shape.successors()[..]
                && self.blocks[successor].loop_head
            {
                end = unknown(&known, self.shapes[successor].top);
                known.extend(&end);
                jumping.extend(&end);
            }
            left.push([known, jumping]);
            all.push(Drops { top, end });
        }
        all
    }

    /// For each loop head, what a pass around a loop through it may do to
    /// its registers. A head that does not dominate every block a back
    /// edge leaves is entered elsewhere too, and what those other ways
    /// bring is not known before they are built, so every register
    /// named there counts as written, there and in every loop around it, whose
    /// back edge brings the phis it takes. A head's loop is walked by its own
    /// blocks alone.
    fn loops(&self) -> Vec<Option<LoopFacts>> {
        let successors: Vec<Vec<usize>> = self.shapes.iter().map(Shape::successors).collect();
        let dominators = immediate_dominators(&successors);
        let dominates = |dominator: usize, block: usize| {
            let mut block = block;
            loop {
                if block == dominator {
                    return true;
                }
                match dominators[block] {
                    Some(parent) if parent != block => block = parent,
                    _ => return false,
                }
            }
        };
        let arrivals = self.arrivals();
        let back_edges = |head: usize| {
            (self.blocks[head].predecessors.iter())
                .map(|predecessor| predecessor.index())
                .filter(move |predecessor| *predecessor >= head)
        };
        // Whether each block is a head some of whose back edges it does not
        // dominate.
        let entered_elsewhere: Vec<bool> = (0..self.blocks.len())
            .map(|head| !back_edges(head).all(|predecessor| dominates(head, predecessor)))
            .collect();
        // The last head whose loop each block was found in.
        let mut found_in = vec![None; self.blocks.len()];
        let mut loops = Vec::with_capacity(self.blocks.len());
        for (head, block) in self.blocks.iter().enumerate() {
            if !block.loop_head {
                loops.push(None);
                continue;
            }
            let mut facts = LoopFacts {
                written: RegisterSet::empty(self.register_count),
                arrives: arrivals[head].clone(),
                arrives_within: RegisterSet::empty(self.register_count),
            };
            // The loop's body: the head, every block a back edge leaves from,
            // and every block that reaches one without passing the head.
            let mut members = vec![head];
            found_in[head] = Some(head);
            let mut pending: Vec<usize> = back_edges(head).collect();
            while let Some(member) = pending.pop().filter(|_| !entered_elsewhere[head]) {
                if found_in[member].replace(head) == Some(head) {
                    continue;
                }
                members.push(member);
                let predecessors = &self.blocks[member].predecessors;
                pending.extend(predecessors.iter().map(|predecessor| predecessor.index()));
            }
            if !members.iter().any(|member| entered_elsewhere[*member]) {
                for member in members {
                    for register in arrivals[member].keys() {
                        facts.arrives_within.insert(*register);
                    }
                    for register in self.changed_in(member) {
                        facts.written.insert(usize::from(register));
                    }
                }
            } else {
                facts.written = RegisterSet::full(self.register_count);
                facts.arrives_within = RegisterSet::full(self.register_count);
            }
            facts.written.intersect_with(&self.named[head]);
            loops.push(Some(facts));
        }
        loops
    }

    /// The registers named at the top of the loop's head `block` that only a
    /// block naming them by reference may still read, those that hold a block
    /// the compile eliminated apart. A frame that comes in there may have
    /// dropped the variable, whether or not it made a block since
    /// (`r[runtime.memory.variable-lifetime]`), so no constant, no raw double
    /// and no other register's value stands for one from the head on: each is a
    /// value of its own there, a tagged word, which can be a dropped one's.
    fn only_for_blocks(&self, block: usize) -> Vec<usize> {
        let frame = self.flat.frame_before(self.shapes[block].top);
        let nilled = frame.nilled();
        (self.named[block].registers())
            .filter(|register| {
                let register = register_number(*register);
                nilled.contains(register) && frame.block_in(register).is_none()
            })
            .collect()
    }

    /// What frames bring at each block beside the graph's ways, as
    /// `LoopFacts::arrives` says. One look at each block and at each register
    /// recorded, and at each register named at a loop's head.
    fn arrivals(&self) -> Vec<HashMap<usize, Arrived>> {
        let root = &self.flat.graph_scopes[0];
        let at_head: HashMap<u32, &LoopArrivals> = (root.arrivals.iter())
            .map(|arrivals| (arrivals.head, arrivals))
            .collect();
        (self.blocks.iter().zip(&self.shapes).enumerate())
            .map(|(index, (block, shape))| {
                // Where the head is an inlined callee's entry, the frame stands
                // at the send of the body's own that enters it.
                let arrivals = (at_head.get(&block.stands_at.program_counter()))
                    .filter(|_| block.loop_head && block.stands_at.scope() == ScopeId::ROOT);
                let frame = self.flat.frame_before(shape.top);
                let mut brought: HashMap<usize, Arrived> = (arrivals.into_iter())
                    .flat_map(|arrivals| &arrivals.registers)
                    .filter(|(register, _)| frame.block_in(*register).is_none())
                    .map(|(register, arrived)| (usize::from(*register), *arrived))
                    .collect();
                if block.loop_head {
                    let dropped = self.only_for_blocks(index).into_iter();
                    brought.extend(dropped.map(|register| (register, Arrived::Any)));
                }
                brought
            })
            .collect()
    }

    fn new_value(&mut self) -> ValueId {
        let value = ValueId(self.value_count);
        self.value_count = (self.value_count.checked_add(1))
            .expect("internal: a body defines fewer than 2^32 values");
        value
    }

    /// Binds `destination` to `value`, which a node just laid wrote, and
    /// stores it into the word of a register blocks share.
    fn bind(&mut self, block: usize, state: &mut State, destination: u16, value: ValueId) {
        state[usize::from(destination)] = Some(value);
        if self.shared_in(block).contains(destination) {
            self.blocks[block].nodes.push(Node::StoreShared {
                register: destination,
                source: value,
            });
        }
    }

    /// The state control leaves `predecessor` for `block` with.
    fn edge_state(&self, predecessor: usize, block: usize) -> &State {
        match &self.fallback_exits[predecessor] {
            Some(fallback) if self.shapes[predecessor].target == Some(block) => fallback,
            _ => &self.exits[predecessor],
        }
    }

    /// The value `register`, one named at the top of `block`, holds where
    /// control leaves `predecessor` for it.
    fn edge_value(&self, predecessor: usize, block: usize, register: usize) -> ValueId {
        self.edge_state(predecessor, block)[register].unwrap_or_else(|| {
            panic!(
                "internal: register {register}, which a description at {:?} names, is written on \
                 the way from {predecessor}, at {:?}",
                self.blocks[block].stands_at, self.blocks[predecessor].stands_at
            )
        })
    }

    /// The state the body is entered with: each argument its caller's word,
    /// each value a block copied the closure's field, which nothing writes
    /// once the closure is made -- but in a register blocks share the word its
    /// call wrote it into past the header --, and each other register named
    /// there the `nil` a push fills it with.
    fn entry(&mut self) -> State {
        let mut state = State::unbound(self.register_count, self.shapes[0].top);
        let receiver = self.new_value();
        self.receiver = Some(receiver);
        self.blocks[0]
            .nodes
            .push(Node::Receiver { value: receiver });
        if self.flat.ways.len() > 1 {
            let dropped = self.new_value();
            self.dropped_value = Some(dropped);
            self.blocks[0].nodes.push(Node::Constant {
                value: dropped,
                word: Word::DEAD_REGISTER_BITS,
            });
        }
        let flat = self.flat;
        let own = &flat.graph_scopes[0];
        let named: Vec<usize> = self.named[0].registers().collect();
        let (written, others): (Vec<usize>, Vec<usize>) = named
            .into_iter()
            .partition(|register| own.is_entered_with(register_number(*register)));
        let shared = self.shared_in(0);
        let shared = |register: usize| shared.contains(register_number(register));
        let (copied, written): (Vec<usize>, Vec<usize>) = (written.into_iter())
            .partition(|register| own.copied_field(*register).is_some() && !shared(*register));
        if !copied.is_empty() {
            let closure = self.new_value();
            self.blocks[0].nodes.push(Node::FrameRead {
                register: Heap::operand_register(own.argument_count),
                value: closure,
            });
            for register in copied {
                let field = own.copied_field(register);
                let value = self.new_value();
                self.blocks[0].nodes.push(Node::FieldLoad {
                    value,
                    object: closure,
                    field: field.expect("internal: a copied value's register"),
                });
                self.blocks[0].nodes.push(Node::Copy {
                    destination_register: register_number(register),
                    source: value,
                });
                state[register] = Some(value);
            }
        }
        for register in written {
            let value = self.new_value();
            self.blocks[0].nodes.push(Node::FrameRead {
                register: register_number(register),
                value,
            });
            state[register] = Some(value);
        }
        if !others.is_empty() {
            let nil = self.new_value();
            self.blocks[0].nodes.push(Node::Constant {
                value: nil,
                word: Immediate::NIL.bits(),
            });
            for register in others {
                self.blocks[0].nodes.push(Node::Copy {
                    destination_register: register_number(register),
                    source: nil,
                });
                state[register] = Some(nil);
            }
        }
        state
    }

    /// The state at `block`'s top, from its predecessors already built,
    /// with a phi for each register named there that they disagree on and
    /// for each a loop through the block may change.
    fn merge(&mut self, block: usize) -> State {
        let mut state = State::unbound(self.register_count, self.shapes[block].top);
        let predecessors: Vec<usize> = self.blocks[block]
            .predecessors
            .iter()
            .map(|predecessor| predecessor.index())
            .collect();
        let forward: Vec<usize> = predecessors
            .iter()
            .copied()
            .filter(|predecessor| *predecessor < block)
            .collect();
        // A class once computed, the root's among them, is that of the
        // scope's one activation here, which no loop inside the scope
        // changes.
        let mut next = Some(self.blocks[block].stands_at.scope());
        while let Some(scope) = next {
            let scope = &self.flat.graph_scopes[scope.0 as usize];
            let class = usize::from(scope.header_register(HeaderBinding::CurrentClass));
            let mut classes = forward
                .iter()
                .map(|predecessor| self.edge_state(*predecessor, block)[class]);
            let first = classes.next().flatten();
            state[class] = first.filter(|_| classes.all(|class| class == first));
            next = scope.parent.map(|(sender, _)| sender);
        }
        // A register some way in dropped an eliminated block in and another did
        // not holds a dropped variable's word from here on, whichever way came:
        // it is bound to that next (`Drops::top`).
        let dropped = &self.drops[block].top;
        let named: Vec<usize> = (self.named[block].registers())
            .filter(|register| !dropped.contains(&register_number(*register)))
            .collect();
        for register in named {
            // What frames bring there besides is one more way in, which
            // agrees with no other: the register takes its phi, and so it
            // does at the head of every loop around that one, whose back edge
            // brings it.
            let facts = self.loops[block].as_ref();
            let arrives = facts.and_then(|facts| facts.arrives.get(&register).copied());
            let changes = facts.is_some_and(|facts| {
                facts.written.contains(register) || facts.arrives_within.contains(register)
            });
            let mut values = forward
                .iter()
                .map(|predecessor| self.edge_value(*predecessor, block, register));
            let first = values.next();
            if !changes
                && let Some(first) = first
                && values.all(|value| value == first)
            {
                state[register] = Some(first);
                continue;
            }
            let inputs = predecessors
                .iter()
                .map(|predecessor| {
                    if *predecessor < block {
                        self.edge_value(*predecessor, block, register)
                    } else {
                        UNFILLED
                    }
                })
                .collect();
            let value = self.new_value();
            self.blocks[block].phis.push(Phi {
                register: Some(register_number(register)),
                value,
                inputs,
                arrives,
            });
            state[register] = Some(value);
        }
        state
    }

    /// Fills the inputs `predecessor`, just built, gives the phis of
    /// `head`, a block at or before it.
    fn fill_back_edge(&mut self, predecessor: usize, head: usize) {
        let position = self.blocks[head]
            .predecessors
            .iter()
            .position(|block| block.index() == predecessor)
            .expect("internal: a back edge's block is its head's predecessor");
        for phi in 0..self.blocks[head].phis.len() {
            let register = self.blocks[head].phis[phi]
                .register
                .expect("internal: every phi made here is a register's");
            let value = self.edge_value(predecessor, head, usize::from(register));
            self.blocks[head].phis[phi].inputs[position] = value;
        }
    }

    /// The value `register` holds at this point of the block: what it is
    /// bound to, or, for a register blocks share whose word may have been
    /// written since, what that word holds, or the eliminated block the plan
    /// says lies there on this way (`FrameAt::block_in`).
    fn read(&mut self, block: usize, state: &mut State, register: u16) -> ValueId {
        let index = usize::from(register);
        if let Some(value) = state[index] {
            return value;
        }
        assert!(
            self.shared_in(block).contains(register),
            "internal: register {register} is read before anything wrote it"
        );
        let value = self.new_value();
        // The word of one that holds an eliminated block says nothing of it: a
        // description names the block, and the collector drops the word.
        let node = match self.flat.frame_before(state.step).block_in(register) {
            Some(block) => Node::EliminatedBlock { value, block },
            None => Node::FrameRead { register, value },
        };
        self.blocks[block].nodes.push(node);
        state[index] = Some(value);
        value
    }

    /// The receiver of `scope` at this point of the block: the root's, or an
    /// inlined scope's header binding.
    fn receiver_of(&mut self, block: usize, state: &mut State, scope: ScopeId) -> ValueId {
        if scope == ScopeId::ROOT {
            return self
                .receiver
                .expect("internal: the entry block reads the receiver");
        }
        let register =
            self.flat.graph_scopes[scope.0 as usize].header_register(HeaderBinding::Receiver);
        self.read(block, state, register)
    }

    /// The value of an inlined send's receiver at this point of the block.
    fn receiver_value(&mut self, block: usize, state: &mut State, receiver: ReceiverOf) -> ValueId {
        match receiver {
            ReceiverOf::Register(register) => self.read(block, state, register),
            ReceiverOf::SelfOf(scope) => self.receiver_of(block, state, scope),
        }
    }

    /// The receiver's field at `absolute_index`, read by a new
    /// `Node::OwnSlotLoad` at the end of `block`, the receiver `scope`'s.
    fn own_slot_load(
        &mut self,
        block: usize,
        state: &mut State,
        scope: ScopeId,
        absolute_index: u32,
    ) -> ValueId {
        let receiver = self.receiver_of(block, state, scope);
        let value = self.new_value();
        self.blocks[block].nodes.push(Node::OwnSlotLoad {
            value,
            receiver,
            absolute_index,
        });
        value
    }

    fn build_block(&mut self, block: usize) {
        let mut state = if block == 0 {
            self.entry()
        } else {
            self.merge(block)
        };
        let shape = &self.shapes[block];
        let next = shape.next.map(BlockId::of_index);
        let target = shape.target.map(BlockId::of_index);
        let instructions = shape.instructions.clone();
        let mut end = None;
        let Drops { top, end: at_end } = std::mem::take(&mut self.drops[block]);
        self.drop_registers(block, &top, &mut state);
        for index in instructions {
            state.step = index;
            let start = self.blocks[block].nodes.len();
            self.step_starts.push((block, start, index));
            let raised = self.flat.raised_past(index, self.choices[index]);
            if self.stores_shared(index) {
                self.store_shared(block, index, &mut state);
            }
            end = self.lower(block, index, &mut state, next, target);
            if raised == Some(SharingState::Open) {
                for register in self.written[index].clone() {
                    if self.flat.shared.contains(register) {
                        let source = state[usize::from(register)]
                            .expect("internal: a register a step wrote is bound");
                        self.blocks[block]
                            .nodes
                            .push(Node::StoreShared { register, source });
                    }
                }
            }
            let dropped = self.dropped_past(block, index);
            self.bind_dropped(block, &dropped, &mut state);
        }
        self.drop_registers(block, &at_end, &mut state);
        self.blocks[block].end_is_step = end.is_some();
        self.blocks[block].end = end.unwrap_or_else(|| {
            End::Jump(next.expect("internal: a block that does not stop goes on"))
        });
        self.exits[block] = state;
        for successor in self.shapes[block].successors() {
            if successor <= block {
                self.fill_back_edge(block, successor);
            }
        }
    }

    /// Whether the step at `index` may end the body's own frame where the code
    /// alone noted a block that names its registers, though the frame may have
    /// an object: its divorce keeps what lies in their words.
    fn ends_a_noted_frame(&self, index: usize) -> bool {
        let flat = self.flat;
        let Step::Instruction { physical, .. } = &flat.steps[index].step else {
            return false;
        };
        flat.reifying
            && flat.way_of(index).state_of(ScopeId::ROOT) == Some(SharingState::Noted)
            && matches!(
                physical,
                SnapshotInstruction::Return { .. }
                    | SnapshotInstruction::ImplicitReturn { .. }
                    | SnapshotInstruction::ReturnSlotIfFilled { .. }
            )
            && matches!(self.kind(index), Kind::Frame)
    }

    /// Whether something may still read `register` before the step at `index`.
    fn is_named_before(&self, index: usize, register: usize) -> bool {
        !self.flat.unnamed[index].contains(register_number(register))
    }

    /// Whether every register blocks share goes into its own word before the step
    /// at `index`: one that makes the first block that is really made, and one
    /// that may end a frame whose divorce keeps what lies there.
    fn stores_shared(&self, index: usize) -> bool {
        self.flat.raised_past(index, self.choices[index]) == Some(SharingState::Open)
            || self.ends_a_noted_frame(index)
    }

    /// The registers blocks share, but for the header's, which the frame holds.
    fn shared_of_values(&self) -> Vec<u16> {
        let end = u16::try_from(self.register_count).unwrap_or(u16::MAX);
        let argument_count = self.flat.graph_scopes[0].argument_count;
        let header = argument_count..physical(argument_count, HEADER_REGISTERS);
        (self.flat.shared.iter())
            .flat_map(|range| range.start..range.end.min(end))
            .filter(|register| !header.contains(register))
            .collect()
    }

    /// Those a store of what blocks share before the step at `index` drops:
    /// each that nothing reads any more (`store_shared`).
    fn dropped_before(&self, index: usize) -> Vec<u16> {
        if !self.stores_shared(index) {
            return Vec::new();
        }
        (self.shared_of_values().into_iter())
            .filter(|register| !self.is_named_before(index, usize::from(*register)))
            .collect()
    }

    /// Those dropped past the step at `index` of `block`, where that leads to a
    /// state in which a description names what a block may still read: a register
    /// nothing read before it is a dropped one, since no block made later names
    /// it.
    fn dropped_past(&self, block: usize, index: usize) -> Vec<u16> {
        if self.flat.raised_past(index, self.choices[index]).is_none() {
            return Vec::new();
        }
        let next = self.shapes[block]
            .next
            .expect("internal: a making falls through");
        (self.named[next].registers())
            .filter(|register| !self.is_named_before(index, *register))
            .map(register_number)
            .filter(|register| !self.written[index].contains(register))
            .collect()
    }

    /// Binds each of `registers` to the word of a dropped variable.
    fn bind_dropped(&mut self, block: usize, registers: &[u16], state: &mut State) {
        for register in registers {
            let value = (self.dropped_value).expect("internal: only a graph with ways drops one");
            self.blocks[block].nodes.push(Node::Copy {
                destination_register: *register,
                source: value,
            });
            state[usize::from(*register)] = Some(value);
        }
    }

    /// Drops `registers` (`Drops`): what each is bound to, and in its own word
    /// each blocks share.
    fn drop_registers(&mut self, block: usize, registers: &[u16], state: &mut State) {
        self.bind_dropped(block, registers, state);
        for register in registers {
            if self.shared_in(block).contains(*register) {
                let source = self.dropped_value.expect("internal: it was just bound");
                self.blocks[block].nodes.push(Node::StoreShared {
                    register: *register,
                    source,
                });
            }
        }
    }

    /// Stores every register blocks share into its own word before the step at
    /// `index`: its value, or the word of a dropped one where nothing reads it
    /// any more.
    fn store_shared(&mut self, block: usize, index: usize, state: &mut State) {
        let dropped = self.dropped_before(index);
        self.bind_dropped(block, &dropped, state);
        for register in self.shared_of_values() {
            let source =
                state[usize::from(register)].expect("internal: a register read later is bound");
            self.blocks[block]
                .nodes
                .push(Node::StoreShared { register, source });
        }
    }

    /// Lowers the step at `index`, the last of its block only if it
    /// answers an end other than a fall into `next`.
    fn lower(
        &mut self,
        block: usize,
        index: usize,
        state: &mut State,
        next: Option<BlockId>,
        target: Option<BlockId>,
    ) -> Option<End> {
        let flat = self.flat;
        let step = &flat.steps[index];
        let scope = step.scope;
        let program_counter = step.program_counter;
        let kind = self.kind(index);
        // Before anything the step lowers, as the interpreter stores it
        // before the instruction hands control anywhere.
        if let Some(stored) = flat.stores_program_counter(index, &kind) {
            self.blocks[block].nodes.push(Node::StoreProgramCounter {
                program_counter: stored,
            });
        }
        match kind {
            Kind::Constant { destination, word } => {
                self.float_candidates |= Immediate::small_float_bits(word).is_some();
                let value = self.new_value();
                let nodes = &mut self.blocks[block].nodes;
                nodes.push(Node::Constant { value, word });
                nodes.push(Node::Copy {
                    destination_register: destination,
                    source: value,
                });
                self.bind(block, state, destination, value);
                None
            }
            Kind::Receiver { destination } => {
                let value = self.receiver_of(block, state, scope);
                self.blocks[block].nodes.push(Node::Copy {
                    destination_register: destination,
                    source: value,
                });
                self.bind(block, state, destination, value);
                None
            }
            Kind::Copy {
                destination,
                source,
            } => {
                let value = self.read(block, state, source);
                self.blocks[block].nodes.push(Node::Copy {
                    destination_register: destination,
                    source: value,
                });
                self.bind(block, state, destination, value);
                None
            }
            Kind::IntegerBinary {
                operation,
                destination,
                left,
                right,
                trap,
            } => {
                let left = self.read(block, state, left);
                let right = self.read(block, state, right);
                // A fast path whose failure traps has no way to a fallback,
                // and its block need not end at it.
                let fallback = if trap {
                    None
                } else {
                    self.fallback_exits[block] = Some(state.clone());
                    Some(target.expect("internal: a fast path has its fallback"))
                };
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IntegerBinary {
                    operation: operation.into(),
                    program_counter,
                    destination_register: destination,
                    value,
                    left,
                    right: Some(right),
                    fallback,
                    mixed: None,
                });
                self.bind(block, state, destination, value);
                None
            }
            Kind::Return { register } => {
                let value = self.read(block, state, register);
                Some(End::Return { value, register })
            }
            Kind::OwnSlotLoad {
                destination,
                absolute_index,
            } => {
                let value = self.own_slot_load(block, state, scope, absolute_index);
                self.blocks[block].nodes.push(Node::Copy {
                    destination_register: destination,
                    source: value,
                });
                self.bind(block, state, destination, value);
                None
            }
            Kind::ReturnUnlessNil { absolute_index } => {
                let value = self.own_slot_load(block, state, scope, absolute_index);
                Some(End::ReturnUnlessNil {
                    value,
                    next: next.expect("internal: a lazy slot's getter goes on to its initializer"),
                })
            }
            Kind::Jump => Some(End::Jump(target.expect("internal: a jump has its target"))),
            Kind::Branch {
                register,
                taken,
                third_way,
            } => {
                let condition = self.read(block, state, register);
                let other = next.expect("internal: a branch falls through");
                // A branch to the next instruction goes there either way.
                let taken_block = target.unwrap_or(other);
                let pick = |outcome: Outcome| {
                    if outcome == taken { taken_block } else { other }
                };
                Some(End::Branch {
                    program_counter,
                    condition,
                    if_true: pick(Outcome::True),
                    if_false: pick(Outcome::False),
                    not_boolean: third_way.then(|| pick(Outcome::NotBoolean)),
                })
            }
            Kind::Trap { site } => Some(End::Trap {
                program_counter,
                site,
            }),
            Kind::Frame => {
                let Step::Instruction { physical, original } = &step.step else {
                    unreachable!("internal: only an instruction is a frame node");
                };
                // What the class's computation reads is no read of the
                // instruction's, which its frame node names.
                let own = physical.registers_read();
                let registers: Vec<u16> = self.reads[index]
                    .iter()
                    .copied()
                    .filter(|register| own.contains(register))
                    .collect();
                let mut reads: Vec<(u16, ValueId)> = registers
                    .into_iter()
                    .map(|register| (register, self.read(block, state, register)))
                    .collect();
                // The header words an inlined scope's template reads hold
                // nothing: it is handed their values like its registers'.
                if scope != ScopeId::ROOT {
                    let header = physical.header_read();
                    let owner = &self.flat.graph_scopes[scope.0 as usize];
                    let receiver = owner.header_register(HeaderBinding::Receiver);
                    let class = owner.header_register(HeaderBinding::CurrentClass);
                    if header.receiver {
                        reads.push((receiver, self.read(block, state, receiver)));
                    }
                    if header.current_class {
                        reads.push((class, self.scope_class(block, state, scope)));
                    }
                }
                let falls_through = physical.falls_through();
                let written = self.written[index].first().copied();
                let written = written.map(|register| (register, self.new_value()));
                self.blocks[block].nodes.push(Node::Frame {
                    scope,
                    program_counter,
                    instruction: original.clone(),
                    reads: reads.into(),
                    written,
                });
                // What the instruction ran may have written any register a
                // block shares.
                for range in self.shared_in(block).iter() {
                    let end = usize::from(range.end).min(self.register_count);
                    for register in usize::from(range.start)..end {
                        state[register] = None;
                    }
                }
                // A mirror send's failure leaves with the destination as
                // before.
                if falls_through && physical.jump_target().is_some() && next != target {
                    self.fallback_exits[block] = Some(state.clone());
                }
                if let Some((register, value)) = written {
                    self.bind(block, state, register, value);
                }
                match (falls_through, next, target) {
                    (false, _, _) => Some(End::Frame),
                    (true, Some(next), Some(target)) if next != target => {
                        Some(End::FrameJump { next, target })
                    }
                    _ => None,
                }
            }
            Kind::TypeCase => {
                let Step::TypeCase {
                    receiver,
                    arms,
                    fall_through,
                    site,
                } = &step.step
                else {
                    unreachable!("internal: a type-case's kind is its step's");
                };
                let receiver = self.receiver_value(block, state, *receiver);
                let block_of = |step: usize| BlockId::of_index(self.block_at[&step]);
                Some(End::TypeCase {
                    program_counter,
                    scope,
                    receiver,
                    arms: arms
                        .iter()
                        .map(|(guard, step)| (*guard, block_of(*step)))
                        .collect(),
                    fall_through: fall_through.map(block_of),
                    site: *site,
                })
            }
            Kind::Enter => {
                let Step::Enter(entry) = &step.step else {
                    unreachable!("internal: an entry's kind is its step's");
                };
                self.enter(block, state, entry);
                None
            }
            Kind::InlinedReturn => {
                let Step::Return {
                    source,
                    destination,
                    ..
                } = &step.step
                else {
                    unreachable!("internal: a return's kind is its step's");
                };
                let value = self.read(block, state, *source);
                self.blocks[block].nodes.push(Node::Copy {
                    destination_register: *destination,
                    source: value,
                });
                self.bind(block, state, *destination, value);
                None
            }
            Kind::Always => {
                let Step::Always(always) = &step.step else {
                    unreachable!("internal: an always-inlined callee's kind is its step's");
                };
                self.always(block, state, always, program_counter);
                None
            }
            Kind::EliminatedBlock {
                destination,
                block: eliminated,
            } => {
                let value = self.new_value();
                let nodes = &mut self.blocks[block].nodes;
                nodes.push(Node::EliminatedBlock {
                    value,
                    block: eliminated,
                });
                nodes.push(Node::Copy {
                    destination_register: destination,
                    source: value,
                });
                self.bind(block, state, destination, value);
                let scope = step.scope;
                let retains = self.flat.graph_scopes[scope.0 as usize]
                    .makes
                    .iter()
                    .any(|made| made.block == eliminated && made.retains);
                // Where the way says it, only the divorce of the body's own
                // frame asks the word.
                let own = &self.flat.graph_scopes[scope.0 as usize];
                if retains && (own.notes_retained() || self.flat.reifies_frame_of(scope)) {
                    self.blocks[block].nodes.push(Node::NoteRetained {
                        scope,
                        retained: true,
                    });
                }
                None
            }
            Kind::Fork => Some(End::Arrival {
                next: next.expect("internal: a fork goes on at the loop's head"),
                arriving: target.expect("internal: a fork has the way of a frame that arrives"),
            }),
            Kind::Share => None,
        }
    }

    /// A callee always inlined (`AlwaysStep`) at the send at
    /// `program_counter`: its receiver and arguments read, its nodes --
    /// every check among them before anything is bound, so that a trap
    /// leaves the frame as it was before the send -- then the send's
    /// argument slots bound to the arguments and its destination to the
    /// answer, as the interpreter's send leaves them.
    fn always(
        &mut self,
        block: usize,
        state: &mut State,
        always: &AlwaysStep,
        program_counter: u32,
    ) {
        let receiver = self.receiver_value(block, state, always.receiver);
        let arguments: Vec<ValueId> = always
            .arguments
            .iter()
            .map(|(_, source)| self.read(block, state, *source))
            .collect();
        let argument = |position: usize| arguments[position];
        // A setter's store, which checks nothing, laid after the bindings.
        let mut store = None;
        let answer = match always.expressed {
            Expressed::FieldLoad { field } => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::FieldLoad {
                    value,
                    object: receiver,
                    field,
                });
                value
            }
            Expressed::LazyGetter { field } => {
                let value = self.new_value();
                let nodes = &mut self.blocks[block].nodes;
                nodes.push(Node::FieldLoad {
                    value,
                    object: receiver,
                    field,
                });
                nodes.push(Node::TrapIfNil {
                    value,
                    program_counter,
                });
                value
            }
            Expressed::FieldStore { field } => {
                store = Some(Node::FieldStore {
                    object: receiver,
                    field,
                    source: argument(0),
                });
                receiver
            }
            Expressed::Constant(word) => {
                self.float_candidates |= Immediate::small_float_bits(word).is_some();
                let value = self.new_value();
                self.blocks[block]
                    .nodes
                    .push(Node::Constant { value, word });
                value
            }
            Expressed::Receiver => receiver,
            Expressed::Parameter(position) => argument(position),
            Expressed::Identity | Expressed::ConstantIdentity => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IdentityCompare {
                    value,
                    left: receiver,
                    right: argument(0),
                    constant_receiver: always.expressed == Expressed::ConstantIdentity,
                    program_counter,
                });
                value
            }
            Expressed::ClassOf => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::ClassOf {
                    value,
                    object: receiver,
                });
                value
            }
            Expressed::BuiltinClass(class) => {
                // No program names the mirror's class or `Top`, so no
                // accessor of theirs is recognized, nor its node laid.
                debug_assert!(
                    !matches!(class, BuiltinClass::VmMirror | BuiltinClass::Top),
                    "internal: no accessor answers the mirror's class or Top"
                );
                let value = self.new_value();
                self.blocks[block]
                    .nodes
                    .push(Node::BuiltinClass { value, class });
                value
            }
            Expressed::IndexedLoad(kind) => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IndexedLoad {
                    kind,
                    value,
                    object: receiver,
                    index: argument(0),
                    program_counter,
                });
                value
            }
            Expressed::IndexedSize(kind) => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IndexedSize {
                    kind,
                    value,
                    object: receiver,
                    program_counter,
                });
                value
            }
            Expressed::IndexedStore(kind) => {
                self.blocks[block].nodes.push(Node::IndexedStore {
                    kind,
                    object: receiver,
                    index: argument(0),
                    source: argument(1),
                    program_counter,
                });
                argument(1)
            }
            Expressed::NewArray => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::NewArray {
                    program_counter,
                    destination_register: always.destination,
                    value,
                    class: receiver,
                    size: argument(0),
                });
                value
            }
            Expressed::Integer(operation) => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IntegerBinary {
                    operation: operation.into(),
                    program_counter,
                    destination_register: always.destination,
                    value,
                    left: receiver,
                    right: Some(argument(0)),
                    fallback: None,
                    mixed: None,
                });
                value
            }
            Expressed::IntegerRow(operation) => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IntegerBinary {
                    operation: SmallIntegerOperation::Row(operation),
                    program_counter,
                    destination_register: always.destination,
                    value,
                    left: receiver,
                    right: (operation.argument_count() == 1).then(|| argument(0)),
                    fallback: None,
                    mixed: None,
                });
                value
            }
            Expressed::IntegerOrMixedFloat { integer, float } => {
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::IntegerBinary {
                    operation: integer.into(),
                    program_counter,
                    destination_register: always.destination,
                    value,
                    left: receiver,
                    right: Some(argument(0)),
                    fallback: None,
                    mixed: Some(float),
                });
                value
            }
            Expressed::Float(operation) => {
                self.float_candidates |= operation.answers_float();
                let value = self.new_value();
                self.blocks[block].nodes.push(Node::FloatOperation {
                    operation,
                    program_counter,
                    destination_register: always.destination,
                    value,
                    receiver,
                    argument: (operation.argument_count() == 1).then(|| argument(0)),
                });
                value
            }
        };
        let bindings = always
            .arguments
            .iter()
            .map(|(slot, _)| *slot)
            .zip(arguments.iter().copied())
            .chain([(always.destination, answer)]);
        for (register, value) in bindings.collect::<Vec<_>>() {
            self.blocks[block].nodes.push(Node::Copy {
                destination_register: register,
                source: value,
            });
            self.bind(block, state, register, value);
        }
        if let Some(store) = store {
            self.blocks[block].nodes.push(store);
        }
    }

    /// An inlined scope's entry (`Entry`): the values its sender hands it
    /// read first, then bound to its parameters, its header's receiver and
    /// its named temporaries. Its current class is computed where something
    /// reads it (`Builder::scope_class`), an earlier activation's bound no
    /// more.
    fn enter(&mut self, block: usize, state: &mut State, entry: &Entry) {
        let receiver = self.receiver_value(block, state, entry.receiver);
        let arguments: Vec<(u16, ValueId)> = entry
            .arguments
            .iter()
            .map(|(parameter, source)| (*parameter, self.read(block, state, *source)))
            .collect();
        let scope = self.blocks[block].scope;
        if self.flat.graph_scopes[scope.0 as usize].notes_retained() {
            self.blocks[block].nodes.push(Node::NoteRetained {
                scope,
                retained: false,
            });
        }
        state[usize::from(entry.class_register)] = None;
        let mut bindings = arguments;
        bindings.push((entry.receiver_register, receiver));
        if !entry.temporaries.is_empty() {
            let nil = self.new_value();
            self.blocks[block].nodes.push(Node::Constant {
                value: nil,
                word: Immediate::NIL.bits(),
            });
            bindings.extend(entry.temporaries.clone().map(|register| (register, nil)));
        }
        for (register, value) in bindings {
            self.blocks[block].nodes.push(Node::Copy {
                destination_register: register,
                source: value,
            });
            self.bind(block, state, register, value);
        }
        if self.flat.graph_scopes[scope.0 as usize].addresses_own_slots {
            let level = match self.flat.scope(scope).entered {
                Some(application) => EnteredLevel::Known(application),
                None => EnteredLevel::OfClass(self.scope_class(block, state, scope)),
            };
            self.blocks[block]
                .nodes
                .push(Node::EnterOwnSlotLevel { level });
        }
    }

    /// The current class of the body's own scope, read from its frame's header
    /// at its first use on a path.
    fn own_class(&mut self, block: usize, state: &mut State) -> ValueId {
        let register = self.flat.graph_scopes[0].header_register(HeaderBinding::CurrentClass);
        if let Some(class) = state[usize::from(register)] {
            return class;
        }
        let value = self.new_value();
        self.blocks[block]
            .nodes
            .push(Node::FrameRead { register, value });
        state[usize::from(register)] = Some(value);
        value
    }

    /// `scope`'s current class, an inlined scope's, computed at its first
    /// use on a path as a compiled call computes its callee's: from the
    /// scope's receiver, or from the current class of the scope its recipe
    /// names, that one's computed in turn unless it is the root's, which its
    /// frame's header holds.
    fn scope_class(&mut self, block: usize, state: &mut State, scope: ScopeId) -> ValueId {
        let graph_scope = &self.flat.graph_scopes[scope.0 as usize];
        let register = usize::from(graph_scope.header_register(HeaderBinding::CurrentClass));
        if let Some(class) = state[register] {
            return class;
        }
        let recipe = graph_scope
            .class
            .expect("internal: an inlined scope has its class's recipe");
        let receiver_register = graph_scope.header_register(HeaderBinding::Receiver);
        let from = match recipe.from {
            None => self.read(block, state, receiver_register),
            Some(ScopeId::ROOT) => self.own_class(block, state),
            Some(source) => self.scope_class(block, state, source),
        };
        let value = self.new_value();
        self.blocks[block].nodes.push(Node::CurrentClass {
            value,
            from,
            start: recipe.start,
            steps: recipe.steps,
        });
        state[register] = Some(value);
        value
    }
}

fn register_number(register: usize) -> u16 {
    u16::try_from(register).expect("internal: a register number fits a u16")
}

/// The physical registers the step reads, as the builder's liveness
/// counts them.
fn step_reads(flat: &Flat<'_>, step: &FlatStep, choice: Choice) -> Vec<u16> {
    match &step.step {
        Step::Instruction { .. } if choice.send_only => Vec::new(),
        Step::Instruction { physical, .. } => {
            let mut reads = physical.registers_read();
            // An inlined scope's frame node is preceded by its current
            // class's computation (`Builder::scope_class`).
            if step.scope != ScopeId::ROOT
                && matches!(
                    kind_of(
                        physical,
                        step.next,
                        choice,
                        flat.scope(step.scope).own_slot_base,
                        flat.returns_by_template(step.scope),
                    ),
                    Kind::Frame
                )
            {
                reads.extend(class_reads(flat, step.scope));
            }
            reads
        }
        Step::TypeCase { receiver, .. } => receiver_reads(flat, *receiver),
        Step::Enter(entry) => {
            let mut reads = receiver_reads(flat, entry.receiver);
            reads.extend(entry.arguments.iter().map(|(_, source)| *source));
            // The level of a scope the plan knows none of is its current
            // class's (`Builder::enter`), computed once the entry has bound
            // the scope's own receiver.
            if flat.graph_scopes[step.scope.0 as usize].addresses_own_slots
                && flat.scope(step.scope).entered.is_none()
            {
                reads.extend(
                    class_reads(flat, step.scope)
                        .into_iter()
                        .filter(|register| *register != entry.receiver_register),
                );
            }
            reads
        }
        Step::Return { source, .. } => vec![*source],
        Step::Always(always) => {
            let mut reads = receiver_reads(flat, always.receiver);
            reads.extend(always.arguments.iter().map(|(_, source)| *source));
            reads
        }
        // Its copied values are read where its scope is entered.
        Step::Eliminated { .. } | Step::Fork { .. } | Step::Share { .. } => Vec::new(),
    }
}

/// The registers the computation of the inlined scope `scope`'s current
/// class reads (`Builder::scope_class`): its receiver's, or what the scope
/// its recipe names reads, none for the root, whose class is no register's.
fn class_reads(flat: &Flat<'_>, scope: ScopeId) -> Vec<u16> {
    let graph_scope = &flat.graph_scopes[scope.0 as usize];
    let recipe = graph_scope
        .class
        .expect("internal: an inlined scope has its class's recipe");
    match recipe.from {
        None => vec![graph_scope.header_register(HeaderBinding::Receiver)],
        Some(ScopeId::ROOT) => Vec::new(),
        Some(source) => class_reads(flat, source),
    }
}

/// The register an inlined send's receiver is read from, if it is one:
/// an inlined sender's `self` is its header's binding.
fn receiver_reads(flat: &Flat<'_>, receiver: ReceiverOf) -> Vec<u16> {
    match receiver {
        ReceiverOf::Register(register) => vec![register],
        ReceiverOf::SelfOf(scope) if scope != ScopeId::ROOT => {
            vec![flat.graph_scopes[scope.0 as usize].header_register(HeaderBinding::Receiver)]
        }
        ReceiverOf::SelfOf(_) => Vec::new(),
    }
}

/// The physical registers the step writes on its way to the next.
fn step_writes(step: &FlatStep, choice: Choice) -> Vec<u16> {
    match &step.step {
        Step::Instruction { physical, .. } if choice.may_fall_through() => {
            physical.register_written().into_iter().collect()
        }
        Step::Instruction { .. }
        | Step::TypeCase { .. }
        | Step::Fork { .. }
        | Step::Share { .. } => Vec::new(),
        Step::Enter(entry) => {
            let mut written: Vec<u16> = entry.arguments.iter().map(|(slot, _)| *slot).collect();
            written.push(entry.receiver_register);
            written.push(entry.class_register);
            written.extend(entry.temporaries.clone());
            written
        }
        Step::Return { destination, .. } | Step::Eliminated { destination, .. } => {
            vec![*destination]
        }
        Step::Always(always) => always
            .arguments
            .iter()
            .map(|(slot, _)| *slot)
            .chain([always.destination])
            .collect(),
    }
}

/// What decides the kind of each step of `flat` beside it, those of
/// `known_boolean` taken for conditionals whose condition is a Boolean.
fn choices_of(flat: &Flat<'_>, speculation: Speculation, known_boolean: &[bool]) -> Vec<Choice> {
    (flat.steps.iter().enumerate())
        .map(|(index, step)| {
            let Step::Instruction { physical, .. } = &step.step else {
                return Choice::default();
            };
            let snapshot = flat.scope(step.scope).snapshot;
            let program_counter = step.program_counter as usize;
            let send_only = matches!(physical, SnapshotInstruction::IntegerBinary { .. })
                && snapshot
                    .fallback_taken
                    .get(program_counter)
                    .copied()
                    .unwrap_or(false);
            Choice {
                send_only,
                guard: guard_of(
                    snapshot,
                    (program_counter, step.scope != ScopeId::ROOT),
                    send_only,
                    speculation,
                ),
                // Only a `JumpIfNotBoolean`'s third way is a jump target.
                known_boolean: matches!(physical, SnapshotInstruction::JumpIfNotBoolean { .. })
                    && known_boolean.get(index).copied().unwrap_or(false),
            }
        })
        .collect()
}

/// Where control goes from the step at `index` of `flat` (`Edges`).
fn edges_of(flat: &Flat<'_>, index: usize, choice: Choice) -> Edges {
    let step = &flat.steps[index];
    match &step.step {
        Step::Instruction { physical, .. } => {
            // A jump to the fallback does not fall through, nor a send
            // that traps; and a fast path whose failure traps, or a
            // conditional with no third way, has no jump target
            // (`kind_of`).
            let falls_through = choice.may_fall_through() && physical.falls_through();
            let kind = kind_of(
                physical,
                step.next,
                choice,
                flat.scope(step.scope).own_slot_base,
                flat.returns_by_template(step.scope),
            );
            Edges {
                next: falls_through.then_some(step.next),
                target: physical
                    .jump_target()
                    .filter(|_| choice.keeps_target())
                    .map(|target| usize::try_from(target).expect("internal: a step fits a usize")),
                others: Vec::new(),
                // A customized copy's `ReturnSlotIfFilled` ends its block
                // in the slot's return, and every branch in its test --
                // what decides for a `JumpIfNotBoolean` built without its
                // third way, which keeps no jump target.
                ends_block: matches!(kind, Kind::ReturnUnlessNil { .. } | Kind::Branch { .. }),
                starts_block: false,
                branches: matches!(kind, Kind::Branch { .. }),
            }
        }
        Step::TypeCase {
            arms, fall_through, ..
        } => Edges {
            next: None,
            target: None,
            others: arms
                .iter()
                .map(|(_, step)| *step)
                .chain(*fall_through)
                .collect(),
            ends_block: true,
            starts_block: false,
            branches: false,
        },
        Step::Enter(_) => Edges {
            next: Some(step.next),
            target: None,
            others: Vec::new(),
            ends_block: false,
            starts_block: true,
            branches: false,
        },
        Step::Return { .. } | Step::Share { .. } => Edges {
            next: Some(step.next),
            target: None,
            others: Vec::new(),
            ends_block: true,
            starts_block: false,
            branches: false,
        },
        // An arm goes on after its send, where the type-case's ways meet;
        // a callee taken without a test lies where the send stands.
        Step::Always(_) | Step::Eliminated { .. } => Edges {
            next: Some(step.next),
            target: None,
            others: Vec::new(),
            ends_block: false,
            starts_block: false,
            branches: false,
        },
        Step::Fork { arriving } => Edges {
            next: Some(step.next),
            target: Some(*arriving),
            others: Vec::new(),
            ends_block: true,
            starts_block: false,
            branches: false,
        },
    }
}

/// A run of steps, the run its last step falls through to, the run its
/// jump target begins, and the runs a type-case leads to.
type Run = (Range<usize>, Option<usize>, Option<usize>, Vec<usize>);

/// `edges`' steps in runs (`Run`), each entered at its first step only and
/// left at its last only, and the run each step is in. A step that `ends` says
/// ends its run too.
fn runs_of(edges: &[Edges], ends: &dyn Fn(usize) -> bool) -> (Vec<Run>, Vec<usize>) {
    let count = edges.len();
    let checked = |step: usize| {
        assert!(step < count, "internal: a jump target lies in its body");
        step
    };
    let mut starts = vec![false; count];
    starts[0] = true;
    for (index, edge) in edges.iter().enumerate() {
        if edge.starts_block {
            starts[index] = true;
        }
        for target in edge.target.iter().chain(&edge.others) {
            starts[checked(*target)] = true;
        }
        let falls_on = edge.next == Some(index + 1);
        if let Some(next) = edge.next.filter(|_| !falls_on) {
            starts[checked(next)] = true;
        }
        let jumps = edge.target.is_some() || !edge.others.is_empty() || !falls_on;
        if (jumps || edge.ends_block || ends(index)) && index + 1 < count {
            starts[index + 1] = true;
        }
    }
    // The runs, each with the runs it may go to.
    let mut run_of = vec![usize::MAX; count];
    let mut runs: Vec<Run> = Vec::new();
    for index in 0..count {
        if starts[index] {
            runs.push((index..index + 1, None, None, Vec::new()));
        } else {
            runs.last_mut()
                .expect("internal: the first step starts a run")
                .0
                .end = index + 1;
        }
        run_of[index] = runs.len() - 1;
    }
    for run in &mut runs {
        let last = run.0.end - 1;
        let edge = &edges[last];
        let target = edge.target.map(|target| run_of[target]);
        let next = edge.next.map(|next| {
            assert!(next < count, "internal: a body does not run off its end");
            run_of[next]
        });
        // A step whose target is the next goes on there either way.
        run.1 = next;
        run.2 = if target == next { None } else { target };
        run.3 = edge.others.iter().map(|other| run_of[*other]).collect();
    }
    (runs, run_of)
}

/// The blocks of `flat`'s steps: one for every run that starts at the
/// first step, a jump target, an inlined scope's entry or after a step
/// that jumps or stops and is reachable from the first, in order; an
/// entry block of its own before them when the first step heads a loop;
/// and an edge block, with no step, for each way out of a block that ends in
/// a branch or has two ways out -- an integer fast path, a mirror send --
/// into a block other ways enter too, or back to a block at or before it. A
/// branch counts though both its ways lead to one block, since it leaves no
/// room past its test: a conditional without its third way goes on at the
/// next step either way, which other ways enter where ways of the split come
/// together there. `verify` holds every graph to it
/// (`Block::may_enter_a_merge`). Only
/// such a block's top can take a phi, and a phi's input may need a read
/// of a frame word placed on its way alone: on the other way the register
/// may be dead, its word one a callee left, and a mirror send's template
/// jumps for its failure itself, leaving no room after it on one way only.
/// A type-case's ways out each enter a block only it enters: an arm's
/// entry, or the send it falls through to. A customized copy's
/// `ReturnSlotIfFilled` ends its run too (`Edges::ends_block`), its block
/// ending in the slot's return. An edge block follows a step that changes a
/// scope's state too (`raises`), where other ways enter the next block, so that
/// whatever a pass puts on that way stands on the way the step leads to. Answers
/// the shapes and, for each run, the block it begins by its first step.
fn shapes_of(
    flat: &Flat<'_>,
    edges: &[Edges],
    raises: &dyn Fn(usize) -> bool,
) -> (Vec<Shape>, HashMap<usize, usize>) {
    // A block belongs to one way.
    let (runs, _) = runs_of(edges, &|step| {
        (flat.steps.get(step + 1)).is_some_and(|next| next.way != flat.steps[step].way)
    });

    // The runs reachable from the first.
    let mut reachable = vec![false; runs.len()];
    let mut pending = vec![0usize];
    while let Some(run) = pending.pop() {
        if std::mem::replace(&mut reachable[run], true) {
            continue;
        }
        pending.extend([runs[run].1, runs[run].2].into_iter().flatten());
        pending.extend(runs[run].3.iter().copied());
    }
    let mut entered = vec![0usize; runs.len()];
    for (run, (_, next, target, others)) in runs.iter().enumerate() {
        if reachable[run] {
            for successor in [*next, *target]
                .into_iter()
                .flatten()
                .chain(others.iter().copied())
            {
                entered[successor] += 1;
            }
        }
    }
    let entry_block = entered[0] > 0;
    if entry_block {
        // The body's entry is a way into the first run too.
        entered[0] += 1;
    }
    // Each reachable run's block, and the edge blocks its ways out need.
    let mut block_of_run = vec![usize::MAX; runs.len()];
    let mut block_count = usize::from(entry_block);
    let mut edge_blocks: Vec<(usize, [bool; 2])> = Vec::new();
    for (run, (_, next, target, others)) in runs.iter().enumerate() {
        if !reachable[run] {
            continue;
        }
        debug_assert!(
            others
                .iter()
                .all(|other| entered[*other] == 1 && *other > run),
            "internal: a type-case's every way enters a block only it enters"
        );
        block_of_run[run] = block_count;
        block_count += 1;
        let forks = target.is_some() && next.is_some() || edges[runs[run].0.end - 1].branches;
        let raises = raises(runs[run].0.end - 1);
        let needs_edge = |successor: Option<usize>| {
            (forks || raises)
                && successor.is_some_and(|successor| entered[successor] > 1 || successor <= run)
        };
        let split = [needs_edge(*next), needs_edge(*target)];
        if split.iter().any(|split| *split) {
            edge_blocks.push((run, split));
            block_count += split.iter().filter(|split| **split).count();
        }
    }
    let mut shapes = Vec::with_capacity(block_count);
    if entry_block {
        shapes.push(Shape {
            scope: ScopeId::ROOT,
            instructions: 0..0,
            top: 0,
            next: Some(block_of_run[0]),
            target: None,
            others: Vec::new(),
        });
    }
    let mut block_at = HashMap::new();
    let mut edge_blocks = edge_blocks.into_iter().peekable();
    for (run, (range, next, target, others)) in runs.iter().enumerate() {
        if !reachable[run] {
            continue;
        }
        block_at.insert(range.start, shapes.len());
        let mut shape = Shape {
            scope: flat.steps[range.start].scope,
            instructions: range.clone(),
            top: range.start,
            next: next.map(|next| block_of_run[next]),
            target: target.map(|target| block_of_run[target]),
            others: others.iter().map(|other| block_of_run[*other]).collect(),
        };
        let mut edges = Vec::new();
        if edge_blocks
            .peek()
            .is_some_and(|(edge_run, _)| *edge_run == run)
        {
            let (_, split) = edge_blocks.next().expect("internal: peeked");
            let mut following = shapes.len() + 1;
            for (way, to_run, successor) in [
                (split[0], *next, &mut shape.next),
                (split[1], *target, &mut shape.target),
            ] {
                if way {
                    let to_run = to_run.expect("internal: a split way exists");
                    // An edge block holds nothing of the block it leads
                    // to: on the way into an inlined scope's entry it is
                    // still its sender's, at the send.
                    let scope = flat.stands_at(runs[to_run].0.start).scope();
                    edges.push(Shape {
                        scope,
                        instructions: range.end..range.end,
                        top: runs[to_run].0.start,
                        next: Some(block_of_run[to_run]),
                        target: None,
                        others: Vec::new(),
                    });
                    *successor = Some(following);
                    following += 1;
                }
            }
        }
        shapes.push(shape);
        shapes.extend(edges);
    }
    (shapes, block_at)
}

#[cfg(test)]
mod tests {
    use ns_syntax::Span;

    use super::build_speculating as build;
    use crate::Symbol;
    use crate::bytecode::leftovers::KeptSets;
    use crate::bytecode::{
        CallSite, CodeKind, CompiledCode, Instruction, IntegerOperation, Literal,
    };
    use crate::heap::CodeId;
    use crate::interpreter::inline_cache::FeedbackBase;
    use crate::jit::CustomizationKey;
    use crate::jit::optimizing::graph::{BlockId, Definition, End, Graph, Node, ValueKind};
    use crate::jit::optimizing::snapshot::{
        BodyFacts, Customization, RangesLeft, SiteFacts, Snapshot, SnapshotInstruction,
        dead_sets_of,
    };
    use crate::jit::optimizing::verify::verify;
    use crate::jit::optimizing::{
        Speculation, corpus_of_bodies, shipped_bodies, unrun_every_site, unrun_site,
    };
    use crate::mixin::DispatchId;

    /// The snapshot of a method of `instructions`, none of which makes a
    /// closure, with registers to spare: the numbers up to 13 are its
    /// arguments, which its caller wrote, and those from 28 on its own.
    fn snapshot_of(instructions: Vec<Instruction>) -> Snapshot {
        let code = CompiledCode::new(
            CodeKind::Method,
            instructions,
            14,
            32,
            0,
            Vec::new(),
            Span::new(0, 0),
        );
        let (dead, nilled) = dead_sets_of(
            &code,
            false,
            &KeptSets::default(),
            &mut RangesLeft::of_a_compile(),
        )
        .expect("a compiled body is snapshotted");
        Snapshot {
            code_id: CodeId::from_raw(0),
            facts: BodyFacts::of_code(&code),
            feedback_base: FeedbackBase::NOT_ASSIGNED,
            instructions: code
                .instructions()
                .iter()
                .map(|instruction| {
                    SnapshotInstruction::of_unclosed(instruction).expect("no closure")
                })
                .collect(),
            dead,
            nilled,
            #[cfg(ns_jit)]
            evidence: crate::jit::optimizing::snapshot::evidence_of(&code, false),
            inlined_lifetimes: code.inlined_lifetimes.clone(),
            entries_trapped: Vec::new(),
            arrivals: Vec::new(),
            fallback_taken: vec![false; code.instructions().len()],
            sites: vec![None; code.instructions().len()],
            customization: None,
            #[cfg(ns_jit)]
            own_class: crate::jit::optimizing::graph::OwnClass::Held,
            literal_rows: Vec::new(),
        }
    }

    /// Where a send of these bodies places its arguments: past every register
    /// one names, which a callee's frame leaves as they were.
    const PLACED: u16 = 30;

    fn send(receiver: u16, argument: u16, destination: u16) -> Instruction {
        Instruction::SendPublic {
            selector: Symbol::NEW,
            receiver_register: receiver,
            argument_base: PLACED,
            argument_sources: vec![argument],
            destination,
            call_site: CallSite { number: 0 },
        }
    }

    #[test]
    fn a_move_binds_a_register_to_its_source_s_value() {
        let snapshot = snapshot_of(vec![
            Instruction::LoadSelf { destination: 3 },
            Instruction::Move {
                destination: 4,
                source: 3,
            },
            Instruction::Return { register: 4 },
        ]);
        let graph = build(&snapshot);
        let End::Return { value, .. } = graph.blocks[0].end else {
            panic!("the body returns");
        };
        assert!(matches!(
            graph.definition(value),
            Definition::Node(Node::Receiver { .. })
        ));
    }

    /// `r3 := 0. [r3 := r3 + 1. r3 < 10] whileTrue`, each operation's
    /// fast path beside its fallback send.
    fn counting_loop() -> Vec<Instruction> {
        vec![
            Instruction::LoadLiteral {
                destination: 3,
                literal: Literal::SmallInteger(0),
            },
            // 1: the loop's head.
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination: 6,
                left: 3,
                right: 5,
                target: 4,
            },
            Instruction::Jump { target: 5 },
            send(3, 5, 6),
            Instruction::Move {
                destination: 3,
                source: 6,
            },
            Instruction::LoadLiteral {
                destination: 7,
                literal: Literal::SmallInteger(10),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Less,
                destination: 4,
                left: 3,
                right: 7,
                target: 9,
            },
            Instruction::Jump { target: 10 },
            send(3, 7, 4),
            Instruction::BranchIfTrue {
                register: 4,
                target: 1,
            },
            Instruction::Return { register: 3 },
        ]
    }

    #[test]
    fn a_loop_head_takes_a_phi_for_the_register_its_body_writes() {
        let graph = build(&snapshot_of(counting_loop()));
        let head = graph.loop_heads().next().expect("the body loops");
        assert_eq!(graph.block(head).first_instruction(), 1);
        assert_eq!(graph.block(head).phis.len(), 1);
        assert_eq!(graph.block(head).phis[0].register, Some(3));
    }

    /// `counting_loop` with each fast path's fallback the way the program
    /// takes: each operation is its fallback send alone, entered by a jump
    /// from where the operation stood, and the fast paths' jumps over their
    /// sends are never built.
    #[test]
    fn a_fast_path_whose_fallback_is_taken_is_its_fallback_send_alone() {
        let mut snapshot = snapshot_of(counting_loop());
        snapshot.fallback_taken[2] = true;
        snapshot.fallback_taken[7] = true;
        let graph = build(&snapshot);
        assert_eq!(verify(&graph), Ok(()));
        let nodes = || graph.blocks.iter().flat_map(|block| &block.nodes);
        assert!(nodes().all(|node| !matches!(node, Node::IntegerBinary { .. })));
        let frames: Vec<u32> = nodes()
            .filter_map(|node| match node {
                Node::Frame {
                    program_counter, ..
                } => Some(*program_counter),
                _ => None,
            })
            .collect();
        assert_eq!(
            frames,
            vec![4, 9],
            "the two fallback sends, at their own counters"
        );
        assert!(
            graph
                .blocks
                .iter()
                .all(|block| block.first_instruction() != 3 && block.first_instruction() != 8),
            "no fast path's jump over its send"
        );
        // Nothing merges after a send: every block has one way in but the
        // loop's head.
        assert!(
            graph
                .blocks
                .iter()
                .filter(|block| !block.loop_head)
                .all(|block| block.predecessors.len() <= 1)
        );
    }

    /// `r5 := 1. r6 := r3 new: r5. [r3 := r3 new: r5. r3 < r5] whileTrue.
    /// ^r3`.
    fn a_loop_that_writes_a_register_only_by_a_send() -> Vec<Instruction> {
        vec![
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            send(3, 5, 6),
            // 2: the loop's head.
            send(3, 5, 3),
            Instruction::IntegerBinary {
                operation: IntegerOperation::Less,
                destination: 4,
                left: 3,
                right: 5,
                target: 5,
            },
            Instruction::Jump { target: 6 },
            send(3, 5, 4),
            Instruction::BranchIfTrue {
                register: 4,
                target: 2,
            },
            Instruction::Return { register: 3 },
        ]
    }

    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn a_loop_head_takes_a_phi_for_what_its_body_writes_and_a_description_names() {
        let graph = build(&snapshot_of(a_loop_that_writes_a_register_only_by_a_send()));
        assert_eq!(verify(&graph), Ok(()));
        let head = graph.loop_heads().next().expect("the body loops");
        assert_eq!(graph.block(head).first_instruction(), 2);
        // The loop's send writes r3. It writes r4 too, which nothing reads
        // before the next pass writes it again, and r5 is what it was.
        let taken: Vec<_> = (graph.block(head).phis.iter())
            .map(|phi| phi.register)
            .collect();
        assert_eq!(taken, [Some(3)]);
        // Where the fast path and its fallback meet, only the destination
        // the branch reads takes a phi: both ways bring one r3 and one r5.
        let merge = graph
            .blocks
            .iter()
            .find(|block| block.first_instruction() == 6 && block.predecessors.len() == 2)
            .expect("the merge");
        let registers: Vec<u16> = merge.phis.iter().filter_map(|phi| phi.register).collect();
        assert_eq!(registers, vec![4]);
    }

    /// `r5 := 1. r4 := r3 + r5. ^r3`, the addition's fallback send laid
    /// out after the return and jumping back to it: the return's block is
    /// a loop head that does not dominate its back edge, so that what comes
    /// in from behind is not known where the head is built, and every register
    /// named there takes a phi, r3 among them.
    #[test]
    fn a_head_a_fallback_rejoins_from_behind_takes_every_phi() {
        let graph = build(&snapshot_of(vec![
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination: 4,
                left: 3,
                right: 5,
                target: 3,
            },
            // 2: entered by the fast path and, from behind, the fallback.
            Instruction::Return { register: 3 },
            send(3, 5, 4),
            Instruction::Jump { target: 2 },
        ]));
        assert_eq!(verify(&graph), Ok(()));
        let head = graph
            .blocks
            .iter()
            .position(|block| block.first_instruction() == 2 && block.loop_head)
            .map(BlockId::of_index)
            .expect("the return's block heads a loop");
        let registers: Vec<u16> = graph
            .block(head)
            .phis
            .iter()
            .filter_map(|phi| phi.register)
            .collect();
        assert!(registers.contains(&3), "{registers:?}");
    }

    /// `t := r1. r1 := 0. r1 := t. r2 ifTrue: [...]. ^r1`: r1 is bound
    /// again to what it held before the `0` was written, so that where the ways
    /// meet it is that value, and takes no phi.
    #[test]
    fn a_register_bound_again_to_what_it_held_before_is_that_value() {
        let graph = build(&snapshot_of(vec![
            Instruction::Move {
                destination: 28,
                source: 1,
            },
            Instruction::LoadLiteral {
                destination: 1,
                literal: Literal::SmallInteger(0),
            },
            Instruction::Move {
                destination: 1,
                source: 28,
            },
            Instruction::BranchIfTrue {
                register: 2,
                target: 5,
            },
            Instruction::Move {
                destination: 6,
                source: 2,
            },
            Instruction::Return { register: 1 },
        ]));
        assert_eq!(verify(&graph), Ok(()));
        let merge = graph
            .blocks
            .iter()
            .find(|block| matches!(block.end, End::Return { .. }))
            .expect("the merge returns");
        assert_eq!(merge.predecessors.len(), 2, "the ways meet at the return");
        let End::Return { value, .. } = merge.end else {
            unreachable!("the merge returns");
        };
        assert!(
            matches!(
                graph.definition(value),
                Definition::Node(Node::FrameRead { register: 1, .. })
            ),
            "the read made at the start"
        );
        assert!(merge.nodes.is_empty(), "r1 is not read again");
    }

    /// `r6 := r3 new. [r1 ifTrue: [r1 := 0. ^r1]. r2 := r1. r2] whileTrue.
    /// ^r2`: the loop reads r1, and only the exit arm, laid out before the back
    /// edge, writes it. The arm's write is on no path around the loop, so the
    /// head takes no phi for it.
    #[test]
    fn a_write_in_a_loop_s_exit_arm_takes_no_phi_at_its_head() {
        let graph = build(&snapshot_of(vec![
            unary_send(3, 6),
            // 1: the loop's head.
            Instruction::BranchIfFalse {
                register: 1,
                target: 4,
            },
            Instruction::LoadLiteral {
                destination: 1,
                literal: Literal::SmallInteger(0),
            },
            Instruction::Return { register: 1 },
            Instruction::Move {
                destination: 2,
                source: 1,
            },
            Instruction::BranchIfTrue {
                register: 2,
                target: 1,
            },
            Instruction::Return { register: 2 },
        ]));
        assert_eq!(verify(&graph), Ok(()));
        let head = graph.loop_heads().next().expect("the body loops");
        assert_eq!(graph.block(head).first_instruction(), 1);
        assert!(graph.block(head).phis.is_empty());
    }

    /// `r6 := r3 new. [r5 := 1. r4 := r3 + r5. r7 := r3. r7] whileTrue.
    /// ^r3`, the addition's fallback send laid out after the return and
    /// jumping back into the loop: the block it rejoins does not dominate
    /// its back edge, so it takes r3's phi, which the loop's back edge
    /// brings: the loop's head takes one for r3 too, though nothing writes it.
    #[test]
    fn a_head_around_one_entered_from_behind_takes_the_phis_it_brings() {
        let graph = build(&snapshot_of(vec![
            unary_send(3, 6),
            // 1: the loop's head.
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination: 4,
                left: 3,
                right: 5,
                target: 6,
            },
            // 3: entered by the fast path and, from behind, the fallback.
            Instruction::Move {
                destination: 7,
                source: 3,
            },
            Instruction::BranchIfTrue {
                register: 7,
                target: 1,
            },
            Instruction::Return { register: 3 },
            send(3, 5, 4),
            Instruction::Jump { target: 3 },
        ]));
        assert_eq!(verify(&graph), Ok(()));
        let head = graph
            .blocks
            .iter()
            .position(|block| block.first_instruction() == 1 && block.loop_head)
            .map(BlockId::of_index)
            .expect("the loop's head");
        let registers: Vec<u16> = graph
            .block(head)
            .phis
            .iter()
            .filter_map(|phi| phi.register)
            .collect();
        assert!(registers.contains(&3), "{registers:?}");
    }

    #[test]
    fn a_send_is_a_frame_node_reading_its_argument_sources() {
        let graph = build(&snapshot_of(vec![
            send(3, 5, 6),
            Instruction::Return { register: 6 },
        ]));
        let Some(Node::Frame { reads, written, .. }) = graph.blocks[0].nodes.last() else {
            panic!("the block ends with the send");
        };
        assert_eq!(
            reads
                .iter()
                .map(|(register, _)| *register)
                .collect::<Vec<_>>(),
            vec![3, 5]
        );
        assert!(matches!(written, Some((6, _))));
    }

    #[test]
    fn the_fast_path_and_its_fallback_meet_in_a_phi() {
        let graph = build(&snapshot_of(counting_loop()));
        // The `Move` at 5 reads the sum the fast path or the send made.
        let rejoin = graph
            .blocks
            .iter()
            .find(|block| block.first_instruction() == 5)
            .expect("a block starts where the two ways meet");
        assert_eq!(rejoin.phis.len(), 1);
        assert_eq!(rejoin.phis[0].register, Some(6));
        let mut kinds: Vec<_> = rejoin.phis[0]
            .inputs
            .iter()
            .map(|input| match graph.definition(*input) {
                Definition::Node(Node::IntegerBinary { .. }) => "fast path",
                Definition::Node(Node::Frame { .. }) => "result of the send",
                _ => "other",
            })
            .collect();
        kinds.sort_unstable();
        assert_eq!(kinds, ["fast path", "result of the send"]);
    }

    #[test]
    fn a_branch_goes_on_at_the_next_instruction_for_its_other_two_outcomes() {
        let graph = build(&snapshot_of(vec![
            Instruction::BranchIfFalse {
                register: 3,
                target: 2,
            },
            Instruction::Return { register: 3 },
            Instruction::Return { register: 4 },
        ]));
        let End::Branch {
            if_true,
            if_false,
            not_boolean,
            ..
        } = graph.blocks[0].end
        else {
            panic!("the body branches");
        };
        assert_eq!(graph.block(if_false).first_instruction(), 2);
        assert_eq!(graph.block(if_true).first_instruction(), 1);
        assert_eq!(not_boolean, Some(if_true));
    }

    #[test]
    fn unreachable_code_is_not_built() {
        let graph = build(&snapshot_of(vec![
            Instruction::Return { register: 3 },
            Instruction::LoadSelf { destination: 4 },
            Instruction::Return { register: 4 },
        ]));
        assert_eq!(graph.blocks.len(), 1);
    }

    #[test]
    fn a_body_whose_first_instruction_heads_a_loop_gets_an_entry_block() {
        let graph = build(&snapshot_of(vec![
            send(3, 5, 4),
            Instruction::BranchIfTrue {
                register: 4,
                target: 0,
            },
            Instruction::Return { register: 4 },
        ]));
        // What the body is entered with, and no instruction.
        let entered_with = |node: &Node| {
            matches!(
                node,
                Node::Receiver { .. }
                    | Node::FrameRead { .. }
                    | Node::Constant { .. }
                    | Node::Copy { .. }
            )
        };
        assert!(graph.blocks[0].nodes.iter().all(entered_with));
        assert!(!graph.blocks[0].loop_head);
        assert_eq!(graph.blocks[0].end, End::Jump(BlockId(1)));
        assert!(graph.blocks[1].loop_head);
        assert_eq!(graph.blocks[1].first_instruction(), 0);
        // The branch's way back has a block of its own, right after it.
        assert_eq!(graph.blocks[1].predecessors, vec![BlockId(0), BlockId(2)]);
        assert!(graph.blocks[2].nodes.is_empty());
        assert_eq!(graph.blocks[2].end, End::Jump(BlockId(1)));
    }

    /// A value lives on across a frame node: what is read after it is what
    /// was bound before, read from nowhere.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn a_value_lives_on_across_a_frame_node() {
        let graph = build(&snapshot_of(vec![
            Instruction::LoadSelf { destination: 3 },
            send(3, 5, 6),
            Instruction::Return { register: 3 },
        ]));
        let End::Return { value, .. } = graph.blocks[0].end else {
            panic!("the body returns");
        };
        assert!(matches!(
            graph.definition(value),
            Definition::Node(Node::Receiver { .. })
        ));
    }

    #[test]
    fn a_mirror_send_s_way_into_a_merge_gets_a_block_of_its_own() {
        use crate::builtins::primitive::MirrorPrimitive;
        let snapshot = snapshot_of(vec![
            Instruction::SendMirror {
                primitive: MirrorPrimitive::from_index(0),
                mirror_register: 3,
                subject_register: 4,
                argument_base: 5,
                argument_sources: vec![],
                destination: 6,
                failure: 2,
            },
            Instruction::LoadLiteral {
                destination: 6,
                literal: Literal::SmallInteger(1),
            },
            Instruction::Return { register: 3 },
        ]);
        let graph = build(&snapshot);
        verify(&graph).expect("the graph verifies");
        let End::FrameJump { next, target } = graph.blocks[0].end else {
            panic!("the mirror send ends its block");
        };
        assert_eq!(graph.block(next).first_instruction(), 1);
        // The failure's way: a block of its own, bringing the phi at the
        // merge what the register held before the send.
        let edge = graph.block(target);
        assert_eq!(edge.first_instruction(), 2);
        assert!(edge.nodes.is_empty());
        assert!(matches!(edge.end, End::Jump(merge) if graph.block(merge).phis.is_empty()));
    }

    /// A branch both of whose ways lead to one block leaves no room past its
    /// test, so that a block of its own stands before one that other ways enter
    /// too: a conditional whose third way never ran goes on at the next step
    /// either way, and so does one that jumps there.
    // spec: vm.machine.way-into-merge-has-room
    #[test]
    fn a_branch_with_one_place_to_go_to_enters_a_merge_through_a_block_of_its_own() {
        let entering = |second: Instruction| {
            vec![
                Instruction::BranchIfTrue {
                    register: 3,
                    target: 3,
                },
                Instruction::LoadLiteral {
                    destination: 6,
                    literal: Literal::SmallInteger(1),
                },
                Instruction::Jump { target: 4 },
                second,
                // 4: where the ways meet.
                Instruction::Return { register: 6 },
                Instruction::Return { register: 3 },
            ]
        };
        let without_a_third_way = Instruction::JumpIfNotBoolean {
            register: 3,
            target: 5,
        };
        let to_the_next = Instruction::BranchIfTrue {
            register: 3,
            target: 4,
        };
        for second in [without_a_third_way, to_the_next] {
            let shown = format!("{second:?}");
            let graph = build(&snapshot_of(entering(second)));
            assert_eq!(verify(&graph), Ok(()), "{shown}");
            let branch = (graph.blocks.iter())
                .find(|block| block.first_instruction() == 3)
                .expect("the second conditional's block");
            let End::Branch {
                if_true, if_false, ..
            } = branch.end
            else {
                panic!("{shown} ends its block in a branch");
            };
            assert_eq!(if_true, if_false, "{shown}");
            let edge = graph.block(if_true);
            assert!(edge.nodes.is_empty(), "{shown}");
            let End::Jump(merge) = edge.end else {
                panic!("{shown}: a block that only jumps");
            };
            assert_eq!(graph.block(merge).predecessors.len(), 2, "{shown}");
        }
    }

    /// A send with no argument.
    fn unary_send(receiver: u16, destination: u16) -> Instruction {
        Instruction::SendPublic {
            selector: Symbol::NEW,
            receiver_register: receiver,
            argument_base: PLACED,
            argument_sources: vec![],
            destination,
            call_site: CallSite { number: 0 },
        }
    }

    #[test]
    fn a_value_made_before_a_loop_is_read_after_the_loop_s_sends() {
        let graph = build(&snapshot_of(vec![
            unary_send(2, 3),
            Instruction::Move {
                destination: 4,
                source: 3,
            },
            // 2: the loop's head, whose send runs on every pass.
            unary_send(3, 5),
            Instruction::BranchIfTrue {
                register: 5,
                target: 2,
            },
            Instruction::Return { register: 4 },
        ]));
        verify(&graph).expect("the graph verifies");
        let head = graph.loop_heads().next().expect("the body loops");
        let Some(Node::Frame { reads, .. }) = graph
            .block(head)
            .nodes
            .iter()
            .find(|node| matches!(node, Node::Frame { .. }))
        else {
            panic!("the head sends");
        };
        // The receiver is the first send's answer on each pass, whatever the
        // previous pass sent.
        let (register, receiver) = reads[0];
        assert_eq!(register, 3);
        let definition = graph.values[receiver.index()];
        assert_ne!(definition.block, head);
        assert!(matches!(
            graph.definition(receiver),
            Definition::Node(Node::Frame { .. })
        ));
    }

    #[test]
    fn a_mirror_send_s_way_back_to_a_block_only_it_enters_gets_a_block_of_its_own() {
        use crate::builtins::primitive::MirrorPrimitive;
        let snapshot = snapshot_of(vec![
            Instruction::Jump { target: 2 },
            // 1: entered only by the failure of the send at 2.
            Instruction::Return { register: 4 },
            Instruction::SendMirror {
                primitive: MirrorPrimitive::from_index(0),
                mirror_register: 3,
                subject_register: 5,
                argument_base: 6,
                argument_sources: vec![],
                destination: 28,
                failure: 1,
            },
            Instruction::Return { register: 4 },
        ]);
        let graph = build(&snapshot);
        verify(&graph).expect("the graph verifies");
        let mirror_send = graph
            .blocks
            .iter()
            .find(|block| matches!(block.end, End::FrameJump { .. }))
            .expect("the mirror send ends its block");
        let End::FrameJump { target, .. } = mirror_send.end else {
            unreachable!("matched above");
        };
        let edge = graph.block(target);
        assert!(edge.nodes.is_empty());
        assert!(
            matches!(edge.end, End::Jump(failure) if graph.block(failure).first_instruction() == 1)
        );
    }

    #[test]
    fn every_built_graph_verifies() {
        let bodies = corpus_of_bodies();
        assert!(bodies.len() > 50, "only {} bodies", bodies.len());
        let mut loop_heads = 0;
        let mut phis = 0;
        for snapshot in bodies {
            let graph = build(&snapshot);
            if let Err(error) = verify(&graph) {
                panic!("{error:?} in {:?}\n{graph:#?}", snapshot.instructions);
            }
            loop_heads += graph.loop_heads().count();
            phis += graph
                .blocks
                .iter()
                .map(|block| block.phis.len())
                .sum::<usize>();
        }
        // The corpus holds loops and merges, so the check saw phis.
        assert!(
            loop_heads > 0 && phis > 0,
            "{loop_heads} loops, {phis} phis"
        );
    }

    #[test]
    fn every_shipped_body_s_graph_verifies() {
        let mut mirror_sends = 0;
        for snapshot in shipped_bodies() {
            let graph = build(&snapshot);
            if let Err(error) = verify(&graph) {
                panic!("{error:?} in {:?}\n{graph:#?}", snapshot.instructions);
            }
            mirror_sends += graph
                .blocks
                .iter()
                .filter(|block| matches!(block.end, End::FrameJump { .. }))
                .count();
        }
        assert!(mirror_sends > 0, "the core library sends to the mirror");
    }

    /// The customization of a copy entered at an application whose own
    /// slots start at field 3.
    fn customized_at_three() -> Customization {
        Customization {
            key: CustomizationKey {
                receiver: DispatchId::from_bits(7),
                entered: DispatchId::from_bits(7),
            },
            own_slot_base: 3,
            levels_above: 0,
            entered_level: crate::jit::optimizing::snapshot::KnownLevel {
                word: 0x39,
                length: 3,
            },
        }
    }

    fn nodes(graph: &Graph) -> Vec<&Node> {
        graph.blocks.iter().flat_map(|block| &block.nodes).collect()
    }

    fn own_slot_read() -> Vec<Instruction> {
        vec![
            Instruction::LoadOwnSlot {
                destination: 1,
                own_index: 0,
            },
            Instruction::Return { register: 1 },
        ]
    }

    #[test]
    fn a_copy_reads_an_own_slot_as_a_simple_node() {
        let mut snapshot = snapshot_of(own_slot_read());
        snapshot.customization = Some(customized_at_three());
        let graph = build(&snapshot);
        let graph_nodes = nodes(&graph);
        assert!(graph_nodes.iter().any(|node| matches!(
            node,
            Node::OwnSlotLoad {
                absolute_index: 3,
                ..
            }
        )));
        assert!(
            !graph_nodes
                .iter()
                .any(|node| matches!(node, Node::Frame { .. }))
        );
    }

    #[test]
    fn a_shared_body_keeps_its_own_slot_template() {
        let graph = build(&snapshot_of(own_slot_read()));
        let graph_nodes = nodes(&graph);
        assert!(
            graph_nodes
                .iter()
                .any(|node| matches!(node, Node::Frame { .. }))
        );
        assert!(
            !graph_nodes
                .iter()
                .any(|node| matches!(node, Node::OwnSlotLoad { .. }))
        );
    }

    /// A lazy slot's getter: its slot returned once filled, its
    /// initializer -- here a send -- run and stored otherwise.
    fn lazy_getter() -> Vec<Instruction> {
        vec![
            Instruction::ReturnSlotIfFilled { own_index: 1 },
            Instruction::LoadSelf { destination: 4 },
            send(4, 4, 5),
            Instruction::InitializeSlot {
                source: 5,
                own_index: 1,
            },
            Instruction::Return { register: 5 },
        ]
    }

    #[test]
    fn a_copy_s_lazy_getter_returns_its_slot_unless_it_is_nil() {
        let mut snapshot = snapshot_of(lazy_getter());
        snapshot.customization = Some(customized_at_three());
        let graph = build(&snapshot);
        let End::ReturnUnlessNil { value, next } = graph.blocks[0].end else {
            panic!("the getter's first block returns its slot: {graph:#?}");
        };
        assert!(matches!(
            graph.definition(value),
            Definition::Node(Node::OwnSlotLoad {
                absolute_index: 4,
                ..
            })
        ));
        assert_eq!(graph.block(next).first_instruction(), 1, "the initializer");
        // The initializer's store keeps its template.
        assert!(nodes(&graph).iter().any(|node| matches!(
            node,
            Node::Frame {
                instruction: SnapshotInstruction::InitializeSlot { .. },
                ..
            }
        )));
        verify(&graph).expect("the graph verifies");
    }

    #[test]
    fn a_shared_lazy_getter_keeps_its_template() {
        let graph = build(&snapshot_of(lazy_getter()));
        assert!(matches!(
            (graph.blocks[0].nodes.iter()).find(|node| matches!(node, Node::Frame { .. })),
            Some(Node::Frame {
                instruction: SnapshotInstruction::ReturnSlotIfFilled { .. },
                ..
            })
        ));
    }

    /// Every body of the corpus and of the shipped library, built as a
    /// copy customized at a slot base, verifies: its lazy getters among
    /// them, whose first block ends in the slot's return.
    #[test]
    fn every_body_s_customized_graph_verifies() {
        let mut returns = 0;
        for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
            snapshot.customization = Some(customized_at_three());
            let graph = build(&snapshot);
            if let Err(error) = verify(&graph) {
                panic!("{error:?} in {:?}\n{graph:#?}", snapshot.instructions);
            }
            returns += graph
                .blocks
                .iter()
                .filter(|block| matches!(block.end, End::ReturnUnlessNil { .. }))
                .count();
        }
        assert!(returns > 0, "the shipped library has lazy slots");
    }

    /// The nodes of `graph` that are integer fast paths.
    fn integer_paths(graph: &Graph) -> Vec<&Node> {
        nodes(graph)
            .into_iter()
            .filter(|node| matches!(node, Node::IntegerBinary { .. }))
            .collect()
    }

    /// `counting_loop`, each operation's fallback never run: each fast
    /// path's failure traps, so that neither fallback send is built and
    /// the loop's counter is the fast path's own result, never a merge
    /// with the send's.
    #[test]
    fn an_integer_operation_whose_fallback_never_ran_has_no_fallback_block() {
        let mut snapshot = snapshot_of(counting_loop());
        unrun_site(&mut snapshot, 2, 0);
        unrun_site(&mut snapshot, 7, 1);
        let graph = build(&snapshot);
        assert_eq!(verify(&graph), Ok(()));
        let paths = integer_paths(&graph);
        assert_eq!(paths.len(), 2);
        for integer_node in paths {
            assert!(matches!(
                integer_node,
                Node::IntegerBinary { fallback: None, .. }
            ));
        }
        assert!(
            nodes(&graph)
                .iter()
                .all(|node| !matches!(node, Node::Frame { .. })),
            "no fallback send is built"
        );
    }

    /// A site that ran, or that a speculation trapped at -- it may have
    /// run unrecorded, as a `super` send a slot handler answers does --
    /// keeps its fallback.
    #[test]
    fn a_fallback_that_ran_or_trapped_is_kept() {
        for (executed, trapped) in [(true, false), (false, true)] {
            let mut snapshot = snapshot_of(counting_loop());
            for index in [2, 7] {
                snapshot.sites[index] = Some(SiteFacts {
                    site: 0,
                    executed,
                    trapped,
                    declined: false,
                });
            }
            let graph = build(&snapshot);
            for integer_node in integer_paths(&graph) {
                assert!(matches!(
                    integer_node,
                    Node::IntegerBinary {
                        fallback: Some(_),
                        ..
                    }
                ));
            }
        }
    }

    /// `r4 := r1 < r2`, then `r4 ifTrue: [1] ifFalse: [2]`.
    fn a_comparison_and_its_conditional() -> Vec<Instruction> {
        vec![
            Instruction::IntegerBinary {
                operation: IntegerOperation::Less,
                destination: 4,
                left: 1,
                right: 2,
                target: 9,
            },
            // 1: the conditional.
            Instruction::JumpIfNotBoolean {
                register: 4,
                target: 7,
            },
            Instruction::BranchIfFalse {
                register: 4,
                target: 5,
            },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::Return { register: 5 },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(2),
            },
            Instruction::Return { register: 5 },
            // 7: the non-Boolean way.
            send(4, 4, 5),
            Instruction::Return { register: 5 },
            // 9: the comparison's fallback.
            send(1, 2, 4),
            Instruction::Jump { target: 1 },
        ]
    }

    /// `a_comparison_and_its_conditional`, the comparison's fallback never
    /// run and the conditional's non-Boolean way run: the condition is the
    /// fast path's Boolean, so neither branch has a third way, though the
    /// feedback alone would keep it, and the non-Boolean way is not built.
    #[test]
    fn a_comparison_s_branch_has_no_third_way() {
        let mut snapshot = snapshot_of(a_comparison_and_its_conditional());
        unrun_site(&mut snapshot, 0, 1);
        snapshot.sites[1] = Some(SiteFacts {
            site: 0,
            executed: true,
            trapped: false,
            declined: false,
        });
        let graph = build(&snapshot);
        assert_eq!(verify(&graph), Ok(()));
        let branches: Vec<&End> = graph
            .blocks
            .iter()
            .map(|block| &block.end)
            .filter(|end| matches!(end, End::Branch { .. }))
            .collect();
        assert_eq!(branches.len(), 2, "`JumpIfNotBoolean` and `BranchIfFalse`");
        for branch_end in branches {
            assert!(matches!(
                branch_end,
                End::Branch {
                    not_boolean: None,
                    ..
                }
            ));
            let End::Branch { condition, .. } = branch_end else {
                unreachable!("filtered");
            };
            assert_eq!(graph.kind(*condition), ValueKind::Boolean);
        }
        assert!(
            graph
                .blocks
                .iter()
                .all(|block| block.first_instruction() != 7),
            "the non-Boolean way is not built"
        );
        assert!(
            (0..graph.blocks.len()).all(|block| graph.end_trap(BlockId::of_index(block)).is_none())
        );
    }

    /// The same conditional on a comparison whose fallback ran: its
    /// condition merges the fast path's Boolean with the send's answer,
    /// which may be anything, so the conditional keeps its third way.
    #[test]
    fn a_condition_of_no_known_kind_keeps_its_third_way() {
        let graph = build(&snapshot_of(a_comparison_and_its_conditional()));
        assert!(graph.blocks.iter().any(|block| matches!(
            block.end,
            End::Branch {
                not_boolean: Some(_),
                ..
            }
        )));
    }

    /// `r1 ifTrue: [1] ifFalse: [2]`, whose non-Boolean way never ran:
    /// any other value traps, at the conditional, and that way is not
    /// built.
    #[test]
    fn a_non_boolean_way_that_never_ran_traps() {
        let mut instructions = a_comparison_and_its_conditional();
        instructions[0] = Instruction::Move {
            destination: 4,
            source: 1,
        };
        let mut snapshot = snapshot_of(instructions);
        unrun_site(&mut snapshot, 1, 0);
        let graph = build(&snapshot);
        assert_eq!(verify(&graph), Ok(()));
        let traps: Vec<u32> = (0..graph.blocks.len())
            .filter_map(|block| graph.end_trap(BlockId::of_index(block)))
            .map(super::StandingPlace::program_counter)
            .collect();
        assert_eq!(traps, vec![1]);
        assert!(
            graph
                .blocks
                .iter()
                .all(|block| block.first_instruction() != 7)
        );
    }

    /// `r3 := self. r4 := r3 new: r3. ^r4`, the send never executed: it
    /// ends its block in a trap, and nothing after it is built.
    #[test]
    fn a_send_never_executed_ends_its_block_in_a_trap() {
        let mut snapshot = snapshot_of(vec![
            Instruction::LoadSelf { destination: 3 },
            send(3, 3, 4),
            Instruction::Return { register: 4 },
        ]);
        unrun_site(&mut snapshot, 1, 6);
        let graph = build(&snapshot);
        assert_eq!(verify(&graph), Ok(()));
        assert_eq!(graph.blocks.len(), 1);
        assert_eq!(
            graph.blocks[0].end,
            End::Trap {
                program_counter: 1,
                site: 6
            }
        );
        assert!(
            nodes(&graph)
                .iter()
                .all(|node| !matches!(node, Node::Frame { .. }))
        );
    }

    /// `Speculation::None` builds stage 1's graph whatever the feedback
    /// says: every body of the corpus and of the shipped library, every
    /// site recorded as never run, is built as with no site recorded at
    /// all, with every fallback, third way and send, and no value of a
    /// known kind, so that its code tests every operand and condition.
    #[test]
    fn no_speculation_builds_stage_one_s_graph() {
        let mut built = 0;
        for snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
            let mut unrun = snapshot.clone();
            unrun_every_site(&mut unrun);
            let mut unrecorded = snapshot;
            unrecorded.sites.fill(None);
            let graph = super::build(&unrun, Speculation::None);
            assert_eq!(graph, super::build(&unrecorded, Speculation::None));
            assert!(
                graph
                    .values
                    .iter()
                    .all(|value| value.kind == ValueKind::Unknown)
            );
            for block in &graph.blocks {
                assert!(!matches!(block.end, End::Trap { .. }));
                assert!(!matches!(
                    block.end,
                    End::Branch {
                        not_boolean: None,
                        ..
                    }
                ));
                assert!(
                    block
                        .nodes
                        .iter()
                        .all(|node| !matches!(node, Node::IntegerBinary { fallback: None, .. }))
                );
            }
            built += 1;
        }
        assert!(built > 0);
    }

    /// Every body of the corpus and of the shipped library, every site
    /// recorded as never run, verifies with its guards: the graph, and the
    /// kinds it gives its values.
    #[test]
    fn every_speculating_graph_verifies() {
        let mut traps = 0;
        for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
            unrun_every_site(&mut snapshot);
            let graph = build(&snapshot);
            if let Err(error) = verify(&graph) {
                panic!("{error:?} in {:?}\n{graph:#?}", snapshot.instructions);
            }
            traps += (0..graph.blocks.len())
                .filter(|block| graph.end_trap(BlockId::of_index(*block)).is_some())
                .count();
            traps += nodes(&graph)
                .iter()
                .filter(|node| node.trap().is_some())
                .count();
        }
        assert!(traps > 0);
    }
}

/// The builder's inlined scopes, built from trees of real runs and from
/// trees made by hand.
#[cfg(test)]
pub(crate) mod inlining_tests {
    use indoc::indoc;

    use super::{StandingPlace, build_inlined};
    use crate::Symbol;
    use crate::bytecode::{CallSite, Instruction, Literal};
    use crate::heap::{CodeId, Immediate};
    use crate::jit::optimizing::graph::{
        BlockId, Definition, End, Graph, HeaderBinding, IndexedKind, Node, ScopeId, ValueId,
        ValueKind,
    };
    use crate::jit::optimizing::plan::{ArmPlan, FallThrough, InliningPlan, plan, plan_with};
    use crate::jit::optimizing::snapshot::{Snapshot, SnapshotInstruction};
    use crate::jit::optimizing::tree::{CalleeFacts, SnapshotTree};
    use crate::jit::optimizing::verify::verify;
    use crate::jit::optimizing::{
        SWEEP_LIMITS, Speculation, inlining_corpus, ran_site, test_receiver,
        test_snapshot_with_arguments, test_snapshot_within, test_tree, tree_of_run,
    };

    /// The plan of `tree` and its graph, speculating.
    fn built(tree: &SnapshotTree) -> (InliningPlan, Graph) {
        let plan = plan(tree, Speculation::Traps);
        let graph = build_inlined(tree, &plan, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()));
        (plan, graph)
    }

    /// The one send of `selector` in `snapshot`.
    fn send_of(snapshot: &Snapshot, selector: &str) -> u32 {
        let sends: Vec<u32> = snapshot
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| match instruction {
                SnapshotInstruction::SendPublic { selector: sent, .. }
                | SnapshotInstruction::SendLexical { selector: sent, .. }
                | SnapshotInstruction::SendSuper { selector: sent, .. } => {
                    *sent == Symbol::intern(selector)
                }
                _ => false,
            })
            .map(|(index, _)| u32::try_from(index).expect("a small body"))
            .collect();
        let [send] = sends[..] else {
            panic!("one send of {selector}: {:#?}", snapshot.instructions);
        };
        send
    }

    /// The block ending in the type-case of `scope`'s send at
    /// `program_counter`.
    fn type_case(graph: &Graph, scope: ScopeId, program_counter: u32) -> &End {
        graph
            .blocks
            .iter()
            .map(|block| &block.end)
            .find(|end| {
                matches!(end, End::TypeCase { scope: sender, program_counter: counter, .. }
                    if *sender == scope && *counter == program_counter)
            })
            .expect("the send's type-case")
    }

    /// The root's one return's value.
    fn returned(graph: &Graph) -> ValueId {
        let returns: Vec<ValueId> = graph
            .blocks
            .iter()
            .filter_map(|block| match block.end {
                End::Return { value, .. } => Some(value),
                _ => None,
            })
            .collect();
        let [value] = returns[..] else {
            panic!("one return: {graph:#?}");
        };
        value
    }

    const MONOMORPHIC: &str = indoc! {"
        class Monomorphic = () (
          public run = (
            ^self helper: 3
          )
          public helper: number = (
            ^number + 1
          )
        )
    "};

    #[test]
    fn an_inlined_method_s_return_binds_the_send_s_destination() {
        let tree = tree_of_run(MONOMORPHIC, "run");
        let (plan, graph) = built(&tree);
        assert_eq!(plan.scopes.len(), 2);
        let send = send_of(&tree.root, "helper:");
        let destination = tree.root.instructions[send as usize]
            .register_written()
            .expect("the send's destination");
        // The root returns what the callee's `number + 1` answered, with no
        // send between: the callee's return bound the send's destination.
        let value = returned(&graph);
        let defining = graph.values[value.index()].block;
        assert_eq!(graph.block(defining).scope, ScopeId(1));
        assert!(matches!(
            graph.definition(value),
            Definition::Node(Node::IntegerBinary { .. })
        ));
        assert!(
            graph
                .blocks
                .iter()
                .filter(|block| block.scope == ScopeId(1))
                .flat_map(|block| &block.nodes)
                .any(|node| matches!(
                    node,
                    Node::Copy { destination_register, source }
                        if *destination_register == destination && *source == value
                ))
        );
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .all(|node| !matches!(node, Node::Frame { .. }))
        );
    }

    const TWO_RETURNS: &str = indoc! {"
        class TwoReturns = () (
          public run = (
            ^self pick: true
          )
          public pick: flag = (
            flag ifTrue: [^1].
            ^2
          )
        )
    "};

    #[test]
    fn two_returns_of_an_inlined_method_meet_in_a_phi() {
        let tree = tree_of_run(TWO_RETURNS, "run");
        let (_, graph) = built(&tree);
        let send = send_of(&tree.root, "pick:");
        let destination = tree.root.instructions[send as usize]
            .register_written()
            .expect("the send's destination");
        let value = returned(&graph);
        let Definition::Phi(phi) = graph.definition(value) else {
            panic!("the returns meet in a phi: {graph:#?}");
        };
        assert_eq!(phi.register, Some(destination));
        let merge = graph.block(graph.values[value.index()].block);
        assert_eq!(
            (merge.scope, merge.first_instruction()),
            (ScopeId::ROOT, send + 1)
        );
        let mut words: Vec<u64> = phi
            .inputs
            .iter()
            .map(|input| match graph.definition(*input) {
                Definition::Node(Node::Constant { word, .. }) => *word,
                other => panic!("a returned constant: {other:?}"),
            })
            .collect();
        words.sort_unstable();
        let small = |integer: i64| {
            Immediate::small_integer(integer)
                .expect("a SmallInteger")
                .bits()
        };
        let mut expected = vec![small(1), small(2)];
        expected.sort_unstable();
        assert_eq!(words, expected);
        for predecessor in &merge.predecessors {
            assert_eq!(graph.block(*predecessor).scope, ScopeId(1));
        }
    }

    /// A method of `instructions` taking `argument_count` arguments, its
    /// code id `code_id`.
    fn method(code_id: u32, argument_count: u16, instructions: Vec<Instruction>) -> Snapshot {
        let mut snapshot = test_snapshot_with_arguments(instructions, argument_count);
        snapshot.code_id = CodeId::from_raw(code_id);
        snapshot
    }

    /// `receiver selector` with `sources` as its arguments, laid from
    /// `argument_base`, its site 0.
    fn send(
        selector: &str,
        receiver: u16,
        argument_base: u16,
        sources: Vec<u16>,
        destination: u16,
    ) -> Instruction {
        Instruction::SendPublic {
            selector: Symbol::intern(selector),
            receiver_register: receiver,
            argument_base,
            argument_sources: sources,
            destination,
            call_site: CallSite { number: 0 },
        }
    }

    /// A root whose send at `program_counter`, its site 0, is
    /// monomorphic over `callee`, its receiver's own slots from
    /// `own_slot_base`.
    fn monomorphic(
        mut root: Snapshot,
        program_counter: usize,
        callee: Snapshot,
        own_slot_base: u32,
    ) -> SnapshotTree {
        ran_site(&mut root, program_counter, 0);
        let code_id = root.code_id;
        test_tree(
            root,
            vec![(
                code_id,
                0,
                vec![(
                    test_receiver(1, 1, own_slot_base),
                    CalleeFacts::Method {
                        snapshot: std::sync::Arc::new(callee.clone()),
                        level: 0,
                    },
                )],
            )],
            vec![callee],
        )
    }

    fn literal(destination: u16, value: i64) -> Instruction {
        Instruction::LoadLiteral {
            destination,
            literal: Literal::SmallInteger(value),
        }
    }

    /// A class whose `run` has `locals` locals, one in two of which it reads
    /// last after `sends` sends of `sent`, and every other one before them --
    /// itself, or, where `in_a_block` says so, in a block it runs last through
    /// a method that is inlined, as the block then is. So one register in two
    /// is dead at every send, and the bytecode is the compiler's: with
    /// thousands of locals it is what a program could hold, if none does.
    fn striped(locals: usize, sends: usize, sent: &str, in_a_block: bool) -> String {
        const ARGUMENTS: usize = 250;
        assert!(locals.is_multiple_of(2 * ARGUMENTS));
        let names: Vec<String> = (0..locals).map(|index| format!("local{index}")).collect();
        let reads = |names: Vec<&str>| -> String {
            names
                .chunks(ARGUMENTS)
                .map(|names| format!("self take: {}.\n", names.join(" with: ")))
                .collect()
        };
        let every_other = |first: usize| {
            reads(
                names
                    .iter()
                    .skip(first)
                    .step_by(2)
                    .map(String::as_str)
                    .collect(),
            )
        };
        let (before, after) = if in_a_block {
            (
                format!("held:: [{} 1].\n", every_other(0)),
                "^self evaluate: held",
            )
        } else {
            (every_other(0), "^1")
        };
        let parameters: Vec<String> = (0..ARGUMENTS)
            .map(|index| format!("value{index}"))
            .collect();
        let declared: String = names.iter().map(|name| format!("{name} = 1.\n")).collect();
        let heavy = vec!["1"; 60].join(" + ");
        format!(
            "class Striped = Object new () (
              public take: {} = (^{heavy})
              public heavy = (^{heavy})
              public light = (^1 + 2)
              public evaluate: block = (^block value)
              public run = (
                | {declared} held |
                {before}{}{}{after}
              )
            )",
            parameters.join(" with: "),
            format!("self {sent}.\n").repeat(sends),
            every_other(1),
        )
    }

    /// `plan` over `tree` laid out once each, with the registers no description
    /// names.
    fn named_flat<'tree>(
        tree: &'tree SnapshotTree,
        plan: &InliningPlan,
    ) -> Result<super::Flat<'tree>, crate::jit::Refusal> {
        let mut flat = super::Flat::of_plan(tree, plan, Speculation::Traps)?;
        flat.name_registers(&tree.left, Speculation::Traps)?;
        Ok(flat)
    }

    /// The most ranges no description names before a step of `flat`.
    fn most_unnamed(flat: &super::Flat<'_>) -> usize {
        (flat.unnamed.iter())
            .map(|unnamed| unnamed.len())
            .max()
            .unwrap_or(0)
    }

    /// What a compile of `tree` compares to find registers among ranges of
    /// dead ones, from its graph to the description of its interrupt points,
    /// and how many it could ask after: its registers at each of its steps.
    #[cfg(ns_jit)]
    fn compared(tree: &SnapshotTree) -> (u64, u64, InliningPlan) {
        use crate::bytecode::leftovers::tests::COMPARED;
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::allocate::allocate;
        use crate::jit::optimizing::liveness::{block_order, intervals};
        use crate::jit::optimizing::metadata::metadata;

        let plan = plan(tree, Speculation::Traps);
        let flat = named_flat(tree, &plan).expect("it fits");
        assert!(most_unnamed(&flat) >= 250, "{} ranges", most_unnamed(&flat));
        let asked = (flat.steps.len() * flat.register_count) as u64;
        let before = COMPARED.get();
        let graph = build_inlined(tree, &plan, Speculation::Traps);
        let allocation = allocate(
            &graph,
            &intervals(&graph, &block_order(&graph)),
            &Roles::of_abi(Abi::Windows64),
        );
        assert!(!metadata(&graph, &allocation).points.is_empty());
        (COMPARED.get() - before, asked, plan)
    }

    /// A compile looks a register up among the dead ones in the steps of a
    /// binary search, however many ranges they lie in: at each of the sends
    /// of a body with five hundred ranges, every register is asked after, and
    /// going over the ranges for each took a compile of a body of this shape
    /// seconds.
    #[cfg(ns_jit)]
    // spec: image.untrusted
    #[test]
    fn a_register_is_found_among_the_dead_ones_by_a_binary_search() {
        let tree = tree_of_run(&striped(1_000, 60, "heavy", false), "run");
        let (compared, asked, _) = compared(&tree);
        assert!(
            compared <= asked,
            "{compared} comparisons for {asked} registers"
        );
    }

    /// What an eliminated block copied is taken out of the dead ranges in
    /// one pass over both, not each range against every register copied.
    #[cfg(ns_jit)]
    // spec: image.untrusted
    #[test]
    fn what_an_eliminated_block_copied_is_kept_in_one_pass_over_the_ranges() {
        use crate::jit::optimizing::plan::BlockPlan;

        let tree = tree_of_run(&striped(500, 40, "heavy", true), "run");
        let (compared, asked, plan) = compared(&tree);
        assert!(
            plan.blocks
                .values()
                .any(|block| matches!(block, BlockPlan::Eliminated(_))),
            "the block is eliminated"
        );
        assert!(
            compared <= asked,
            "{compared} comparisons for {asked} registers"
        );
    }

    /// The graph's copies of dead registers count against what the snapshots
    /// left the compile: a root with one register in two dead that inlines a
    /// callee at each of its sends has them copied for each of the callee's
    /// steps, and is refused where they come to one range more than is left.
    // spec: image.untrusted
    #[test]
    fn a_graph_past_what_the_snapshots_left_of_the_dead_registers_is_refused() {
        use super::stretches_of_chains;
        use crate::jit::Refusal;
        use crate::jit::optimizing::snapshot::RangesLeft;

        let mut tree = tree_of_run(&striped(500, 40, "light", false), "run");
        let plan = plan(&tree, Speculation::Traps);
        assert!(plan.scopes.len() > 40, "each send's callee is inlined");
        let held: u64 = {
            let flat = named_flat(&tree, &plan).expect("it fits");
            assert!(most_unnamed(&flat) >= 250, "{} ranges", most_unnamed(&flat));
            let stretches: u64 = stretches_of_chains(&flat.graph_scopes).iter().sum();
            assert_eq!(stretches, 0, "no block is inlined as control flow");
            flat.unnamed
                .iter()
                .map(|unnamed| 4 * unnamed.len() as u64)
                .sum()
        };
        for (left, fits) in [(held, true), (held - 1, false)] {
            tree.left = RangesLeft::with(left);
            let refusal = named_flat(&tree, &plan).err();
            assert_eq!(
                refusal,
                (!fits).then_some(Refusal::TooManyDeadRegisters),
                "{left} ranges left, {held} held"
            );
        }
    }

    /// A graph is refused where its registers times its steps pass the
    /// limit, before a pass keeps something of each register at each step:
    /// a body of many registers with one step too many, and a small body
    /// whose inlined callee alone has many registers, since a block's top
    /// has room for the callee's wherever it lies.
    // spec: image.untrusted
    #[test]
    fn a_graph_of_too_many_registers_for_its_steps_is_refused() {
        use super::{Flat, REGISTER_STEPS_LIMIT};
        use crate::jit::Refusal;

        const REGISTERS: u16 = 1 << 12;
        let laid_out = |tree: &SnapshotTree| {
            let plan = plan(tree, Speculation::Traps);
            Flat::of_plan(tree, &plan, Speculation::Traps)
                .map(|flat| (flat.register_count, flat.steps.len()))
        };
        let most =
            usize::try_from(REGISTER_STEPS_LIMIT).expect("a small limit") / usize::from(REGISTERS);
        for (steps, fits) in [(most, true), (most + 1, false)] {
            let mut instructions: Vec<Instruction> =
                (1..steps).map(|_| literal(REGISTERS - 1, 1)).collect();
            instructions.push(Instruction::Return {
                register: REGISTERS - 1,
            });
            let root = test_snapshot_within(REGISTERS - 14, instructions, 0);
            let expected = if fits {
                Ok((usize::from(REGISTERS), steps))
            } else {
                Err(Refusal::TooManyRegisters)
            };
            assert_eq!(laid_out(&SnapshotTree::alone(root)), expected);
        }

        const CALLEE_REGISTERS: u16 = 60_000;
        for (steps, fits) in [(100, true), (200, false)] {
            let mut instructions = vec![Instruction::LoadSelf { destination: 14 }];
            instructions.extend((0..steps).map(|_| literal(15, 1)));
            instructions.push(send("foo", 14, 16, Vec::new(), 16));
            instructions.push(Instruction::Return { register: 16 });
            let send_at = instructions.len() - 2;
            let callee = test_snapshot_within(
                CALLEE_REGISTERS,
                vec![
                    literal(CALLEE_REGISTERS - 1, 1),
                    Instruction::Return {
                        register: CALLEE_REGISTERS - 1,
                    },
                ],
                0,
            );
            let callee = Snapshot {
                code_id: CodeId::from_raw(1),
                ..callee
            };
            let tree = monomorphic(method(0, 0, instructions), send_at, callee, 0);
            let refusal = laid_out(&tree).err();
            assert_eq!(refusal, (!fits).then_some(Refusal::TooManyRegisters));
        }
    }

    /// `r15 := 2. r22 := r14 foo: 5`, the argument laid at r21,
    /// `r16 := r15. ^r22`: the callee answers its argument, and the sender's
    /// value is the same past its send.
    #[test]
    fn a_value_of_the_sender_lives_on_past_an_inlined_send() {
        let root = method(
            0,
            0,
            vec![
                Instruction::LoadSelf { destination: 14 },
                literal(15, 2),
                literal(21, 5),
                send("foo:", 14, 21, vec![21], 22),
                Instruction::Move {
                    destination: 16,
                    source: 15,
                },
                Instruction::Return { register: 22 },
            ],
        );
        let callee = method(1, 1, vec![Instruction::Return { register: 0 }]);
        let tree = monomorphic(root, 3, callee, 0);
        let (plan, graph) = built(&tree);
        assert_eq!(plan.scopes[1].offset, 21);
        let copied = graph
            .blocks
            .iter()
            .filter(|block| block.scope == ScopeId::ROOT)
            .flat_map(|block| &block.nodes)
            .find_map(|node| match node {
                Node::Copy {
                    destination_register: 16,
                    source,
                } => Some(*source),
                _ => None,
            })
            .expect("the copy");
        assert!(matches!(
            graph.definition(copied),
            Definition::Node(Node::Constant { word, .. })
                if *word == Immediate::small_integer(2).expect("small").bits()
        ));
        // The callee's argument, which it answers, is the sender's 5.
        assert!(matches!(
            graph.definition(returned(&graph)),
            Definition::Node(Node::Constant { word, .. })
                if *word == Immediate::small_integer(5).expect("small").bits()
        ));
    }

    const POLYMORPHIC: &str = indoc! {"
        class Polymorphic = () (
          class First = () (
            public answer = (
              ^1 + 1
            )
          )
          class Second = () (
            public answer = (
              ^2 + 2
            )
          )
          public ask: thing = (
            ^thing answer
          )
          public run = (
            ^(self ask: First new) + (self ask: Second new)
          )
        )
    "};

    #[test]
    fn a_type_case_tests_its_arms_in_the_cache_s_order() {
        let tree = tree_of_run(POLYMORPHIC, "ask:");
        let (plan, graph) = built(&tree);
        let send = send_of(&tree.root, "answer");
        let site = tree.root.sites[send as usize].expect("a site").site;
        let cached: Vec<_> = tree.sites[&(tree.root.code_id, site)]
            .arms
            .iter()
            .map(|(receiver, _)| receiver.dispatch_id)
            .collect();
        assert_eq!(cached.len(), 2, "First, then Second");
        let End::TypeCase {
            receiver,
            arms,
            fall_through,
            ..
        } = type_case(&graph, ScopeId::ROOT, send)
        else {
            unreachable!();
        };
        let tested: Vec<_> = arms.iter().map(|(guard, _)| *guard).collect();
        assert_eq!(tested, cached);
        assert_eq!(*fall_through, None);
        // Each arm enters its own callee's scope.
        let planned = &plan.sites[&(ScopeId::ROOT, send)];
        for ((_, block), (_, _, arm)) in arms.iter().zip(&planned.arms) {
            let ArmPlan::Inline { callee } = arm else {
                panic!("an inlined arm");
            };
            assert_eq!(graph.block(*block).scope, *callee);
            assert_eq!(graph.block(*block).first_instruction(), 0);
        }
        // The receiver tested is `thing`, the root's argument.
        assert!(matches!(
            graph.definition(*receiver),
            Definition::Node(Node::FrameRead { register: 0, .. })
        ));
    }

    #[test]
    fn a_type_case_whose_site_never_trapped_traps_past_its_arms() {
        let tree = tree_of_run(MONOMORPHIC, "run");
        let (plan, graph) = built(&tree);
        let send = send_of(&tree.root, "helper:");
        assert_eq!(
            plan.sites[&(ScopeId::ROOT, send)].fall_through,
            FallThrough::Trap
        );
        let block = graph
            .blocks
            .iter()
            .position(|block| matches!(block.end, End::TypeCase { .. }))
            .expect("the type-case");
        let End::TypeCase {
            arms, fall_through, ..
        } = &graph.blocks[block].end
        else {
            unreachable!();
        };
        assert_eq!(arms.len(), 1);
        assert_eq!(*fall_through, None);
        assert_eq!(
            graph
                .end_trap(BlockId::of_index(block))
                .map(StandingPlace::program_counter),
            Some(send)
        );
    }

    #[test]
    fn a_type_case_after_a_trap_falls_through_to_the_send() {
        let mut tree = tree_of_run(MONOMORPHIC, "run");
        let send = send_of(&tree.root, "helper:");
        tree.root.sites[send as usize]
            .as_mut()
            .expect("a site")
            .trapped = true;
        let (_, graph) = built(&tree);
        let End::TypeCase {
            arms, fall_through, ..
        } = type_case(&graph, ScopeId::ROOT, send)
        else {
            unreachable!();
        };
        assert_eq!(arms.len(), 1);
        let sent = graph.block(fall_through.expect("the send"));
        assert_eq!(
            (sent.scope, sent.first_instruction()),
            (ScopeId::ROOT, send)
        );
        assert!(sent.nodes.iter().any(|node| matches!(
            node,
            Node::Frame {
                scope: ScopeId::ROOT,
                instruction: SnapshotInstruction::SendLexical { .. },
                program_counter,
                ..
            } if *program_counter == send
        )));
        // The send and the arm's return meet after it.
        let End::Jump(after) = sent.end else {
            panic!("the send goes on");
        };
        assert_eq!(graph.block(after).predecessors.len(), 2);
    }

    /// `r14 := self. r21 := 5. r15 := r14 foo: r21. ^r15`, its `foo:` a
    /// callee that makes an array of its argument.
    pub(crate) fn a_callee_with_a_frame_node() -> SnapshotTree {
        a_callee_with_a_frame_node_answering(15)
    }

    /// `a_callee_with_a_frame_node`, whose root answers `answered`.
    pub(crate) fn a_callee_with_a_frame_node_answering(answered: u16) -> SnapshotTree {
        let root = method(
            0,
            0,
            vec![
                Instruction::LoadSelf { destination: 14 },
                literal(21, 5),
                send("foo:", 14, 21, vec![21], 15),
                Instruction::Return { register: answered },
            ],
        );
        let callee = method(
            1,
            1,
            vec![
                Instruction::MakeArray {
                    destination: 15,
                    element_registers: vec![0],
                },
                Instruction::Return { register: 15 },
            ],
        );
        monomorphic(root, 2, callee, 0)
    }

    #[test]
    fn an_inlined_scope_s_frame_node_names_its_scope() {
        let tree = a_callee_with_a_frame_node();
        let (_, graph) = built(&tree);
        let (block, scope, program_counter, instruction, reads, written) = graph
            .blocks
            .iter()
            .flat_map(|block| block.nodes.iter().map(move |node| (block, node)))
            .find_map(|(block, node)| match node {
                Node::Frame {
                    scope,
                    program_counter,
                    instruction,
                    reads,
                    written,
                    ..
                } => Some((block, scope, program_counter, instruction, reads, written)),
                _ => None,
            })
            .expect("the callee's frame node");
        assert_eq!(*scope, ScopeId(1));
        assert_eq!(block.scope, ScopeId(1));
        assert_eq!(*program_counter, 0);
        // The template's instruction as the callee holds it; the graph's
        // reads and write in the physical frame, 21 registers up.
        assert_eq!(
            *instruction,
            SnapshotInstruction::MakeArray {
                destination: 15,
                element_registers: vec![0],
            }
        );
        assert_eq!(reads.len(), 1);
        assert_eq!(reads[0].0, 21);
        assert!(matches!(written, Some((36, _))));
        assert!(matches!(
            graph.definition(reads[0].1),
            Definition::Node(Node::Constant { .. })
        ));
    }

    /// `r14 := self. r15 := r14 slot. ^r15`, its `slot` a method that
    /// reads its receiver's own slot 1.
    #[test]
    fn an_inlined_arm_reads_its_receiver_s_own_slot_at_a_fixed_offset() {
        let root = method(
            0,
            0,
            vec![
                Instruction::LoadSelf { destination: 14 },
                send("slot", 14, 21, Vec::new(), 15),
                Instruction::Return { register: 15 },
            ],
        );
        let callee = method(
            1,
            0,
            vec![
                Instruction::LoadOwnSlot {
                    destination: 14,
                    own_index: 1,
                },
                Instruction::Return { register: 14 },
            ],
        );
        let tree = monomorphic(root, 1, callee, 5);
        let (plan, graph) = built(&tree);
        assert_eq!(plan.scopes[1].own_slot_base, Some(5));
        let End::TypeCase { receiver, .. } = type_case(&graph, ScopeId::ROOT, 1) else {
            unreachable!();
        };
        let Definition::Node(Node::OwnSlotLoad {
            receiver: read_from,
            absolute_index,
            ..
        }) = graph.definition(returned(&graph))
        else {
            panic!("the callee's slot read: {graph:#?}");
        };
        assert_eq!(*absolute_index, 6);
        assert_eq!(read_from, receiver, "the type-case's receiver");
        // The callee's receiver is its header's binding.
        let header = graph
            .scope(ScopeId(1))
            .header_register(HeaderBinding::Receiver);
        assert_eq!(header, 22);
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .any(|node| matches!(
                    node,
                    Node::Copy { destination_register, source }
                        if *destination_register == header && source == receiver
                ))
        );
    }

    /// `root` whose lexical send at `program_counter`, its site 0, is
    /// taken without a test: the root's receiver is known, of the one
    /// application the site cached, whose method is `callee`.
    fn unguarded(root: Snapshot, program_counter: usize, callee: Snapshot) -> SnapshotTree {
        let mut tree = monomorphic(root, program_counter, callee, 0);
        tree.root_receiver = Some(test_receiver(1, 1, 0));
        tree.root_entered = Some(test_receiver(1, 1, 0));
        tree
    }

    /// `self foo` into r15, its argument base r21.
    fn send_to_self(destination: u16) -> Instruction {
        Instruction::SendLexical {
            depth: 0,
            selector: Symbol::intern("foo"),
            argument_base: 21,
            argument_sources: Vec::new(),
            destination,
            call_site: CallSite { number: 0 },
        }
    }

    /// A method answering `true`.
    fn answers_true() -> Snapshot {
        method(
            1,
            0,
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: Literal::Boolean(true),
                },
                Instruction::Return { register: 14 },
            ],
        )
    }

    /// `r16 := 0. [r15 := self foo. r15] whileFalse. ^r15`, its `foo`
    /// inlined without a test at the loop's head.
    pub(crate) fn a_loop_headed_by_an_unguarded_send() -> SnapshotTree {
        let root = method(
            0,
            0,
            vec![
                literal(16, 0),
                send_to_self(15),
                Instruction::BranchIfFalse {
                    register: 15,
                    target: 1,
                },
                Instruction::Return { register: 15 },
            ],
        );
        unguarded(root, 1, answers_true())
    }

    /// `flag ifFalse: [r16 := 1]. r15 := self foo. ^r15`, its `foo`
    /// inlined without a test where the two ways meet, which the branch
    /// enters through a block of its own.
    pub(crate) fn an_unguarded_send_where_two_ways_meet() -> SnapshotTree {
        let root = method(
            0,
            1,
            vec![
                Instruction::BranchIfFalse {
                    register: 0,
                    target: 2,
                },
                literal(16, 1),
                send_to_self(15),
                Instruction::Return { register: 15 },
            ],
        );
        unguarded(root, 2, answers_true())
    }

    /// The block the inlined scope's entry begins.
    fn entry_block(graph: &Graph) -> BlockId {
        let entries: Vec<BlockId> = (0..graph.blocks.len())
            .map(BlockId::of_index)
            .filter(|block| {
                let block = graph.block(*block);
                block.scope == ScopeId(1) && block.stands_at.scope() == ScopeId::ROOT
            })
            .collect();
        let [entry] = entries[..] else {
            panic!("one entry: {graph:#?}");
        };
        entry
    }

    /// The back edge to a loop's head that is an inlined scope's entry is
    /// its sender's: the poll there leaves the frame before the send, the
    /// scope's frame not laid on that pass.
    #[test]
    fn a_loop_headed_by_an_unguarded_inlined_send_polls_in_its_sender() {
        let tree = a_loop_headed_by_an_unguarded_send();
        let (plan, graph) = built(&tree);
        assert_eq!(
            plan.sites[&(ScopeId::ROOT, 1)].fall_through,
            FallThrough::Unguarded
        );
        let entry = entry_block(&graph);
        assert_eq!(graph.block(entry).stands_at, StandingPlace::by_hand(1));
        let polls: Vec<BlockId> = (0..graph.blocks.len())
            .map(BlockId::of_index)
            .filter(|block| {
                crate::jit::optimizing::liveness::poll_target(&graph, *block) == Some(entry)
            })
            .collect();
        let [poll] = polls[..] else {
            panic!("one back edge to the entry: {graph:#?}");
        };
        assert_eq!(graph.block(poll).scope, ScopeId::ROOT);
    }

    /// The block on the way into an inlined scope's entry where two ways
    /// meet is its sender's, and it, like the entry's, reads its sender's
    /// leftover analysis at the send.
    #[test]
    fn an_edge_into_an_unguarded_entry_is_its_sender_s() {
        let tree = an_unguarded_send_where_two_ways_meet();
        let (_, graph) = built(&tree);
        let entry = entry_block(&graph);
        assert_eq!(graph.block(entry).stands_at, StandingPlace::by_hand(2));
        let edges: Vec<&crate::jit::optimizing::graph::Block> = graph
            .block(entry)
            .predecessors
            .iter()
            .map(|predecessor| graph.block(*predecessor))
            .filter(|block| block.stands_at == StandingPlace::by_hand(2))
            .collect();
        assert!(!edges.is_empty(), "{graph:#?}");
        for edge in edges {
            assert_eq!(edge.scope, ScopeId::ROOT);
            assert!(
                edge.nodes
                    .iter()
                    .all(|node| matches!(node, Node::FrameRead { .. }))
            );
        }
    }

    /// A body for each kind of callee always inlined, each run once on the
    /// receivers it is inlined for: a slot's getter and setter and a lazy
    /// slot's getter, a quick method, `==`, `class` and an `Array`'s
    /// `at:put:`.
    const ALWAYS_INLINED: &str = indoc! {"
        class AlwaysInlined = () (
          class Point = (|
            public x ::= 3.
          |) (
            lazy public cached = 4.
          )
          public read: point = (
            ^point x
          )
          public write: point = (
            ^point x: 5
          )
          public cache: point = (
            ^point cached
          )
          public negate: flag = (
            ^flag not
          )
          public same: thing = (
            ^thing == nil
          )
          public classOfSelf = (
            ^self class
          )
          public put: elements = (
            ^elements at: 2 put: 7
          )
          public run = (
            | point = Point new. |
            self read: point.
            self write: point.
            self cache: point.
            self negate: true.
            self same: point.
            self classOfSelf.
            self put: (Array new: 3).
            ^0
          )
        )
    "};

    /// The graph of `selector`'s body after one run of `ALWAYS_INLINED`,
    /// the one send of `sent` in it, and the block its type-case's one arm
    /// enters.
    fn always_inlined(selector: &str, sent: &str) -> (SnapshotTree, Graph, u32, BlockId) {
        let tree = tree_of_run(ALWAYS_INLINED, selector);
        let (plan, graph) = built(&tree);
        let send = send_of(&tree.root, sent);
        let planned = &plan.sites[&(ScopeId::ROOT, send)];
        assert!(
            matches!(planned.arms[..], [(_, _, ArmPlan::Always(_))]),
            "{planned:?}"
        );
        let End::TypeCase { arms, .. } = type_case(&graph, ScopeId::ROOT, send) else {
            unreachable!();
        };
        let [(_, arm)] = arms[..] else {
            panic!("one arm: {graph:#?}");
        };
        (tree, graph, send, arm)
    }

    /// The type-case's receiver at the root's send at `program_counter`.
    fn tested(graph: &Graph, program_counter: u32) -> ValueId {
        let End::TypeCase { receiver, .. } = type_case(graph, ScopeId::ROOT, program_counter)
        else {
            unreachable!();
        };
        *receiver
    }

    /// Whether `value` is the type-case's receiver `tested`: the very
    /// value, or a read of the frame word it was read from, which a block
    /// of its own reads again.
    fn is_receiver(graph: &Graph, value: ValueId, tested: ValueId) -> bool {
        value == tested
            || matches!(
                (graph.definition(value), graph.definition(tested)),
                (
                    Definition::Node(Node::FrameRead { register, .. }),
                    Definition::Node(Node::FrameRead { register: other, .. }),
                ) if register == other
            )
    }

    /// The field the site of the root's send at `program_counter` cached
    /// its accessor at.
    fn cached_field(tree: &SnapshotTree, program_counter: u32) -> u32 {
        let site = tree.root.sites[program_counter as usize]
            .expect("a site")
            .site;
        match &tree.sites[&(tree.root.code_id, site)].arms[..] {
            [(_, CalleeFacts::Slot { field, .. })] => *field,
            other => panic!("one accessor: {other:?}"),
        }
    }

    #[test]
    fn an_accessor_arm_is_a_field_load() {
        let (tree, graph, send, arm) = always_inlined("read:", "x");
        let Definition::Node(Node::FieldLoad { object, field, .. }) =
            graph.definition(returned(&graph))
        else {
            panic!("the getter's load: {graph:#?}");
        };
        assert!(is_receiver(&graph, *object, tested(&graph, send)));
        assert_eq!(*field, cached_field(&tree, send));
        // The field is the arm's application's layout's, which the copy
        // relies on.
        let site = tree.root.sites[send as usize].expect("a site").site;
        let [(receiver, _)] = &tree.sites[&(tree.root.code_id, site)].arms[..] else {
            panic!("one arm");
        };
        assert_eq!(graph.arm_applications, vec![receiver.application]);
        // The arm is its sender's, at the send: no scope, no frame node.
        assert_eq!(graph.block(arm).scope, ScopeId::ROOT);
        assert_eq!(graph.scopes.len(), 1);
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .all(|node| !matches!(node, Node::Frame { .. }))
        );
    }

    #[test]
    fn a_setter_arm_is_a_field_store_answering_its_receiver() {
        let (tree, graph, send, _) = always_inlined("write:", "x:");
        let stores: Vec<(ValueId, u32, ValueId)> = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter_map(|node| match node {
                Node::FieldStore {
                    object,
                    field,
                    source,
                } => Some((*object, *field, *source)),
                _ => None,
            })
            .collect();
        let [(object, field, source)] = stores[..] else {
            panic!("one store: {graph:#?}");
        };
        assert!(is_receiver(&graph, object, tested(&graph, send)));
        assert_eq!(field, cached_field(&tree, send));
        assert!(matches!(
            graph.definition(source),
            Definition::Node(Node::Constant { word, .. })
                if *word == Immediate::small_integer(5).expect("small").bits()
        ));
        assert_eq!(returned(&graph), object, "a setter answers its receiver");
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .any(|node| node.calls_leaf())
        );
    }

    #[test]
    fn a_quick_method_arm_answers_its_constant() {
        let (_, graph, _, _) = always_inlined("negate:", "not");
        assert!(matches!(
            graph.definition(returned(&graph)),
            Definition::Node(Node::Constant { word, .. })
                if *word == Immediate::boolean(false).bits()
        ));
    }

    #[test]
    fn a_lazy_getter_arm_tests_and_loads() {
        let (_, graph, send, arm) = always_inlined("cache:", "cached");
        let value = returned(&graph);
        let Definition::Node(Node::FieldLoad { object, .. }) = graph.definition(value) else {
            panic!("the lazy slot's load: {graph:#?}");
        };
        assert!(is_receiver(&graph, *object, tested(&graph, send)));
        // An unfilled slot runs the getter again in the interpreter.
        assert!(graph.block(arm).nodes.iter().any(|node| matches!(
            node,
            Node::TrapIfNil { value: tested_value, program_counter }
                if *tested_value == value && *program_counter == send
        )));
    }

    #[test]
    fn identity_compare_answers_a_boolean_of_known_kind() {
        let (_, graph, send, _) = always_inlined("same:", "==");
        let value = returned(&graph);
        let Definition::Node(Node::IdentityCompare {
            left,
            program_counter,
            ..
        }) = graph.definition(value)
        else {
            panic!("the identity: {graph:#?}");
        };
        assert!(is_receiver(&graph, *left, tested(&graph, send)));
        assert_eq!(*program_counter, send);
        assert_eq!(graph.kind(value), ValueKind::Boolean);
    }

    #[test]
    fn a_class_arm_is_a_class_of_its_receiver() {
        let (_, graph, send, _) = always_inlined("classOfSelf", "class");
        let Definition::Node(Node::ClassOf { object, .. }) = graph.definition(returned(&graph))
        else {
            panic!("the class: {graph:#?}");
        };
        // `class` is protected, so its send is a lexical one to `self`, the
        // root's receiver, which the type-case reads from the header and
        // the arm reads again.
        for read in [*object, tested(&graph, send)] {
            assert!(
                matches!(
                    graph.definition(read),
                    Definition::Node(Node::Receiver { .. })
                ),
                "{graph:#?}"
            );
        }
    }

    #[test]
    fn an_array_at_put_arm_stores_once_its_checks_pass_and_traps_at_the_send() {
        let (_, graph, send, _) = always_inlined("put:", "at:put:");
        let stores: Vec<&Node> = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter(|node| matches!(node, Node::IndexedStore { .. }))
            .collect();
        let [
            Node::IndexedStore {
                kind,
                object,
                source,
                program_counter,
                ..
            },
        ] = stores[..]
        else {
            panic!("one store: {graph:#?}");
        };
        assert_eq!(*kind, IndexedKind::Array);
        assert!(is_receiver(&graph, *object, tested(&graph, send)));
        assert_eq!(*program_counter, send);
        assert_eq!(returned(&graph), *source, "`at:put:` answers the element");
    }

    /// A lexical send to `self`, whose receiver the copy knows, takes its
    /// accessor without a test, right where the send stands, at the field
    /// of the application the site cached.
    #[test]
    fn an_accessor_taken_without_a_test_is_a_field_load_where_the_send_stands() {
        let mut root = method(
            0,
            0,
            vec![send_to_self(15), Instruction::Return { register: 15 }],
        );
        ran_site(&mut root, 0, 0);
        let code_id = root.code_id;
        let mut tree = test_tree(
            root,
            vec![(
                code_id,
                0,
                vec![(
                    test_receiver(1, 1, 0),
                    CalleeFacts::Slot {
                        field: 3,
                        kind: crate::mixin::AccessorKind::Getter,
                        level: crate::heap::ApplicationIndex::from_raw(1),
                    },
                )],
            )],
            Vec::new(),
        );
        tree.root_receiver = Some(test_receiver(1, 1, 0));
        tree.root_entered = Some(test_receiver(1, 1, 0));
        let (plan, graph) = built(&tree);
        assert_eq!(
            plan.sites[&(ScopeId::ROOT, 0)].fall_through,
            FallThrough::Unguarded
        );
        assert!(
            graph
                .blocks
                .iter()
                .all(|block| !matches!(block.end, End::TypeCase { .. }))
        );
        let Definition::Node(Node::FieldLoad { object, field, .. }) =
            graph.definition(returned(&graph))
        else {
            panic!("the getter's load: {graph:#?}");
        };
        assert_eq!(*field, 3);
        assert!(matches!(
            graph.definition(*object),
            Definition::Node(Node::Receiver { .. })
        ));
        assert_eq!(
            graph.arm_applications,
            vec![crate::heap::ApplicationIndex::from_raw(1)]
        );
    }

    /// A copy that speculates nothing never traps: no arm with a check is
    /// expressed, and its site is the send.
    #[test]
    fn without_speculation_an_arm_with_a_check_is_its_send() {
        let tree = tree_of_run(ALWAYS_INLINED, "put:");
        let plan = plan(&tree, Speculation::None);
        let graph = build_inlined(&tree, &plan, Speculation::None);
        assert_eq!(verify(&graph), Ok(()));
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .all(|node| node.trap().is_none())
        );
    }

    /// A site that trapped sends its arms with a check: the check failed
    /// there once, and would again.
    #[test]
    fn after_a_trap_an_arm_with_a_check_is_its_send() {
        let mut tree = tree_of_run(ALWAYS_INLINED, "cache:");
        let send = send_of(&tree.root, "cached");
        tree.root.sites[send as usize]
            .as_mut()
            .expect("a site")
            .trapped = true;
        let (_, graph) = built(&tree);
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .all(|node| !matches!(node, Node::TrapIfNil { .. } | Node::FieldLoad { .. }))
        );
    }

    /// Every graph the inlining corpus's trees plan, speculating and not,
    /// verifies, every frame node's registers its own scope's.
    #[test]
    fn every_inlined_graph_verifies() {
        let mut inlined = 0;
        let mut type_cases = 0;
        // Each kind of node an arm always inlined becomes.
        let mut always = [0; 8];
        for tree in inlining_corpus() {
            for speculation in [Speculation::Traps, Speculation::None] {
                let plan = plan_with(&tree, &SWEEP_LIMITS, speculation);
                let graph = build_inlined(&tree, &plan, speculation);
                if let Err(error) = verify(&graph) {
                    panic!("{error:?} in {plan:#?}\n{graph:#?}");
                }
                inlined += graph
                    .blocks
                    .iter()
                    .filter(|block| block.scope != ScopeId::ROOT)
                    .count();
                type_cases += graph
                    .blocks
                    .iter()
                    .filter(|block| matches!(block.end, End::TypeCase { .. }))
                    .count();
                for block in &graph.blocks {
                    let snapshot = tree
                        .snapshot_of(graph.scope(block.scope).code_id)
                        .expect("every scope's body is snapshotted");
                    for node in &block.nodes {
                        let kind = match node {
                            Node::FieldLoad { .. } => 0,
                            Node::FieldStore { .. } => 1,
                            Node::ClassOf { .. } => 2,
                            Node::IdentityCompare { .. } => 3,
                            Node::IndexedStore { .. } => 4,
                            Node::IndexedLoad { .. } => 5,
                            Node::TrapIfNil { .. } => 6,
                            // An arm's arithmetic, at a send rather than at
                            // an `IntegerBinary` of the body's own.
                            Node::IntegerBinary {
                                program_counter, ..
                            } if snapshot.instructions[*program_counter as usize]
                                .argument_slots()
                                .is_some() =>
                            {
                                7
                            }
                            _ => continue,
                        };
                        always[kind] += 1;
                    }
                }
            }
        }
        assert!(inlined > 0 && type_cases > 0);
        assert!(always.iter().all(|count| *count > 0), "{always:?}");
    }

    /// `add:` sends `+` to a `Float` with a `Float` argument: its fast
    /// path fails, and its fallback send's one cached arm is `Float>>+`.
    const FLOATS: &str = indoc! {"
        class Floats = () (
          public add: number = (
            ^number + 1.5
          )
          public run = (
            ^self add: 2.5
          )
        )
    "};

    /// The float operations of `graph`.
    fn float_operations(graph: &Graph) -> Vec<&Node> {
        graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter(|node| matches!(node, Node::FloatOperation { .. }))
            .collect()
    }

    /// A type-case arm of a `Float` receiver whose callee is `Float>>+`
    /// is the float operation, at its send, of the receiver and the
    /// argument: no send, and no interrupt point on its way.
    #[test]
    fn a_float_arm_is_a_float_operation_node() {
        use crate::jit::float_operations::{FloatOperation, FloatReceiver};
        use ns_assembler::FloatArithmetic;
        let tree = tree_of_run(FLOATS, "add:");
        let (_, graph) = built(&tree);
        let send = send_of(&tree.root, "+");
        let [
            Node::FloatOperation {
                operation,
                program_counter,
                argument,
                ..
            },
        ] = float_operations(&graph)[..]
        else {
            panic!("one float operation: {graph:#?}");
        };
        assert_eq!(
            *operation,
            FloatOperation::Arithmetic {
                operation: FloatArithmetic::Add,
                receiver: FloatReceiver::Float,
            }
        );
        assert_eq!(*program_counter, send);
        assert!(argument.is_some());
        assert!(
            graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .all(|node| !matches!(node, Node::Frame { .. })),
            "nothing is sent: {graph:#?}"
        );
    }

    /// A float operation at a site that never trapped has no fallback
    /// block: its decline traps, running the send again; at a site that
    /// trapped the arm is its send, whose cell's stub decides.
    #[test]
    fn a_never_trapped_float_site_traps() {
        let mut tree = tree_of_run(FLOATS, "add:");
        let send = send_of(&tree.root, "+");
        let (_, graph) = built(&tree);
        let [node] = float_operations(&graph)[..] else {
            panic!("one float operation: {graph:#?}");
        };
        assert!(matches!(node, Node::FloatOperation { .. }));
        assert_eq!(node.fallback(), None);
        assert_eq!(node.trap(), Some(send));
        tree.root.sites[send as usize]
            .as_mut()
            .expect("a site")
            .trapped = true;
        let (_, graph) = built(&tree);
        assert!(float_operations(&graph).is_empty(), "{graph:#?}");
    }

    /// A `SmallInteger` row that also takes a `Float` argument is its fast
    /// path and its mixed operation; `//`, which has no mixed row, is the
    /// fast path alone; `asFloat` and `Number`'s `/` are float operations.
    #[test]
    fn a_small_integer_row_with_a_mixed_counterpart_is_both() {
        use super::{Expressed, expressed_primitive};
        use crate::builtins::primitive::{IntegerPrimitive, NumberPrimitive, Primitive};
        use crate::bytecode::IntegerOperation;
        use crate::jit::float_operations::{FloatComparison, FloatOperation, FloatReceiver};
        use ns_assembler::FloatArithmetic;
        assert_eq!(
            expressed_primitive(Primitive::Integer(IntegerPrimitive::Less), 1, true),
            Some(Expressed::IntegerOrMixedFloat {
                integer: IntegerOperation::Less,
                float: FloatOperation::Compare {
                    comparison: FloatComparison::Less,
                    receiver: FloatReceiver::SmallInteger,
                },
            })
        );
        assert_eq!(
            expressed_primitive(Primitive::Integer(IntegerPrimitive::FloorDivide), 1, true),
            Some(Expressed::Integer(IntegerOperation::FloorDivide))
        );
        assert_eq!(
            expressed_primitive(Primitive::Integer(IntegerPrimitive::AsFloat), 0, true),
            Some(Expressed::Float(FloatOperation::IntegerAsFloat))
        );
        assert_eq!(
            expressed_primitive(Primitive::Number(NumberPrimitive::Divide), 1, true),
            Some(Expressed::Float(FloatOperation::Arithmetic {
                operation: FloatArithmetic::Divide,
                receiver: FloatReceiver::SmallInteger,
            }))
        );
        assert_eq!(
            expressed_primitive(Primitive::Number(NumberPrimitive::Divide), 1, false),
            None,
            "a copy that speculates nothing sends it"
        );
    }
}
