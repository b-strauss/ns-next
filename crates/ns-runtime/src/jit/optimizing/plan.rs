//! The inlining plan (`docs/design/execution.md`, "Inlining",
//! "The snapshot tree and the plan"): which sends of a compile are inlined, as
//! what, and where each inlined scope lies, decided on the snapshot tree
//! before the graph is built.
//!
//! The plan is made greedily: every send of every scope taken so far is a
//! candidate, the most frequent first -- its scope's frequency times
//! `LOOP_WEIGHT` for each loop around it, times the callee's spent share
//! of its optimization budget -- and a candidate is taken when its callee
//! is under its own limit and the compile under its own. What is observed
//! (`on:do:`, `ensure:`, `ifCurtailed:`, every body with an unwind marker
//! or reading an activation through a leaf) is never inlined; what is
//! always inlined (`AlwaysInlined`) costs nothing. An inlined scope is
//! numbered from where the interpreter would push its activation, its
//! sender's argument slots: its register `r` is the physical frame's
//! register `offset + r`, where an exit writes it.
//!
//! Blocks are decided last, over every scope the plan inlines: a block is
//! eliminated -- never created -- only if every use of the register that
//! holds it, through moves and into inlined parameters and copied values,
//! is a `value`-family send the plan inlines as that block's scope, a
//! move, its copy into a block eliminated too, or an argument of a send
//! every path of which inlines its callee. What it copied is the block's own
//! from its making on, whatever is written into the registers it was copied
//! from (`graph::CapturedValue`). A value send of a block that is
//! created after all is sent: its inlined scope is dropped, with every
//! scope below it, and the decision made again until nothing changes.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};

use crate::Symbol;
use crate::builtins::primitive::{
    AnyIntegerPrimitive, BlockPrimitive, BytePrimitive, CollectionPrimitive, IntegerPrimitive,
    MIRROR, ObjectPrimitive, Primitive, StringPrimitive, ValuePrimitive, mirror_entry,
};
use crate::bytecode::{CodeKind, HEADER_REGISTERS, leftovers};
use crate::heap::{ApplicationIndex, CodeId};
use crate::jit::Refusal;
use crate::jit::float_operations::{FloatOperation, FloatReceiver};
use crate::jit::integer_operations::IntegerRowOperation;
use crate::mixin::{AccessorKind, DispatchId, MethodFastPath, QuickConstant};
use crate::trace_events::InlineDecline;
use crate::types::BuiltinClass;

use super::Speculation;
use super::build::{CompiledWay, REGISTER_STEPS_LIMIT, compiled_ways, way_at};
use super::snapshot::{BodyFacts, Snapshot, SnapshotInstruction, WayOn, first_sends};
use super::tree::{CalleeFacts, ReceiverFacts, SnapshotTree};
use super::ways::EliminatedBefore;

/// The weight of an instruction that is no send, closure or non-local
/// return (Strongtalk's `costModel.cpp`, the start the measurement of
/// the limits refines).
pub(crate) const COST_INSTRUCTION: u32 = 1;
/// The weight of a send, a mirror leaf's call included.
pub(crate) const COST_SEND: u32 = 5;
/// The weight of a closure's or an indirection vector's creation, and of
/// a non-local return.
pub(crate) const COST_CLOSURE: u32 = 3;
/// The weight of a send with a fast path inline: an `IntegerBinary`.
pub(crate) const COST_CHEAP_SEND: u32 = 2;
/// The heaviest method callee inlined: Strongtalk's 40. Halved and
/// doubled over the twenty-seven sources it moved the geometric mean
/// +0.8% and -0.6%, within the measurement's noise; 80 inlined more of
/// Json, 10% faster, and of DeltaBlue's, DeltaBlueTon80's and
/// RichardsTon80's callers, 4% to 8% slower (`docs/design/execution.md`,
/// "What inlining moved").
pub(crate) const METHOD_LIMIT: u32 = 40;
/// The heaviest block inlined at a `value`-family send: twice
/// Strongtalk's 70, which the measurement of the limits chose. Against
/// 70, three pinned builds each, two sittings, the geometric mean over
/// the twenty-seven sources moved -3.3% and -2.7%, against the sittings'
/// 0.5% between themselves: Queens, whose blocks lie between the two,
/// runs 61% faster in both. Towers measured 12% and 9% slower, its
/// builds apart in the first sitting, and Sieve 7% slower with its builds
/// apart in the second; their plans are the same at both limits, their
/// medians of eight short runs scatter by a third, and at 200 iterations
/// Towers runs level at both (`docs/design/execution.md`, "What inlining
/// moved").
pub(crate) const BLOCK_LIMIT: u32 = 140;
/// What a callee's limit grows by for each argument that is a block made
/// in the compile, which is then inlined into it.
pub(crate) const BLOCK_ARGUMENT_BONUS: u32 = 35;
/// The heaviest compile: the root and every scope inlined into it.
/// Strongtalk's 12,000 bounds the size of the machine code it emits;
/// this counts instructions of the bytecode's kind, each of which may
/// emit a template many machine instructions long, and every scope's
/// registers and values pass through liveness, allocation and, in a debug
/// build, the replay that verifies them. Halved, doubled and at
/// Strongtalk's 12,000 it moved the geometric mean over the twenty-seven
/// sources +0.2%, +0.7% and -0.3% alone, within the measurement's noise,
/// DeltaBlue 5% slower at 4,000 and 12,000 (`docs/design/execution.md`,
/// "What inlining moved").
pub(crate) const COMPILE_LIMIT: u32 = 2_000;
/// The most steps a compile lays out once more to keep its body's variables in
/// machine registers until a block shares them (`split`): the way past a
/// making is a copy of what follows it, and one more of the rest of each loop
/// around it. It bounds the graph, and with it the machine code and the
/// time and memory of every pass, to this many steps past what `COMPILE_LIMIT`
/// lays out, and how many of them are looked at to decide: a body that
/// would pass it keeps such a variable in its own word from its entry on. What
/// counts is what the layout adds, a step from its second copy on, so that a
/// body whose every way makes the block splits whatever the limit. A limit of 0
/// is no split at all, of such a body neither.
///
/// One loop around a making adds at most twice its turn, the rest of the turn
/// and the loop that shares, so that a body in one loop splits up to about
/// 2,000 steps laid out, and what loops in one another add stays bounded.
/// `COMPILE_LIMIT` bounds what the plan weighs, not the steps: 420 sends of
/// four slot accessors weigh 911 and lay out 2,157, which are over the limit.
pub(crate) const SPLIT_LIMIT: u32 = 2 * COMPILE_LIMIT;
/// How many registers holding a block a plan keeps, counted at every
/// instruction one holds it at, over every scope it takes: a body may have
/// 65,535 registers and as many blocks, so nothing else bounds the product. As
/// many as the registers times the steps a graph may have, which such a body's
/// would pass too. One takes 16 bytes, and eight more in the plan made.
pub(crate) const HOLDINGS_LIMIT: u64 = REGISTER_STEPS_LIMIT;
/// How many times a body may be inlined into a chain it already runs in.
pub(crate) const RECURSION_LIMIT: u32 = 1;
/// How much more often a send runs for each loop around it.
pub(crate) const LOOP_WEIGHT: u32 = 8;

/// The least share of its budget a callee's frequency counts, so that a
/// body whose budget says it barely ran still orders by its loops; and
/// the least a caller the recompilee walk goes to must have spent, so
/// that it never requests a body that barely ran (`jit::find_recompilee`).
pub(crate) const LEAST_BUDGET_SHARE: f64 = 1.0 / 64.0;

/// The limits a plan is made under: the constants above, and a test's own;
/// and whether blocks are inlined at all: a plan without them creates
/// every block and sends every `value` send of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) method: u32,
    pub(crate) block: u32,
    pub(crate) block_argument_bonus: u32,
    pub(crate) compile: u32,
    pub(crate) recursion: u32,
    pub(crate) split: u32,
    /// The most holdings the plan may keep (`HOLDINGS_LIMIT`).
    pub(crate) holdings: u64,
    pub(crate) inline_blocks: bool,
}

#[cfg(test)]
thread_local! {
    /// Has every compile of this thread inline the handler search, which
    /// `is_observed` keeps a frame of its own and which weighs more than
    /// `METHOD_LIMIT`: for a test of a copy that holds both a method and the
    /// default action of an exception it passes, which no program compiles.
    pub(crate) static INLINES_THE_HANDLER_SEARCH: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };

    /// What every plan this thread makes has for its `Limits::split`, if any.
    static SPLITS_UP_TO: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// While it lives, every compile of this thread keeps the ways of its body
/// apart up to the limit it was made with: none at 0, as one over `SPLIT_LIMIT`
/// has none.
#[cfg(test)]
pub(crate) struct SplitUpTo(Option<u32>);

#[cfg(test)]
impl SplitUpTo {
    pub(crate) fn new(limit: u32) -> SplitUpTo {
        SplitUpTo(SPLITS_UP_TO.replace(Some(limit)))
    }
}

#[cfg(test)]
impl Drop for SplitUpTo {
    fn drop(&mut self) {
        SPLITS_UP_TO.set(self.0);
    }
}

impl Limits {
    /// The limits every compile plans under: `STANDARD`, but for a test's
    /// `INLINES_THE_HANDLER_SEARCH`.
    pub(crate) fn of_a_compile() -> Limits {
        #[cfg(test)]
        if INLINES_THE_HANDLER_SEARCH.get() {
            return Limits {
                method: 10 * METHOD_LIMIT,
                ..Limits::STANDARD
            };
        }
        Limits::STANDARD
    }

    pub(crate) const STANDARD: Limits = Limits {
        method: METHOD_LIMIT,
        block: BLOCK_LIMIT,
        block_argument_bonus: BLOCK_ARGUMENT_BONUS,
        compile: COMPILE_LIMIT,
        recursion: RECURSION_LIMIT,
        split: SPLIT_LIMIT,
        holdings: HOLDINGS_LIMIT,
        inline_blocks: true,
    };

    /// `STANDARD` with blocks inlined and eliminated: what the plan's
    /// tests of blocks hold it to.
    #[cfg(test)]
    pub(crate) const WITH_BLOCKS: Limits = Limits::STANDARD;

    /// `STANDARD` with every block created and every `value` send of
    /// one sent.
    #[cfg(test)]
    pub(crate) const WITHOUT_BLOCKS: Limits = Limits {
        inline_blocks: false,
        ..Limits::STANDARD
    };
}

/// The weight of `snapshot`'s body: each instruction's cost by its kind.
/// A path that runs only when a fast path fails -- an `IntegerBinary`'s
/// fallback send, a conditional's not-Boolean way up to its send -- costs
/// an instruction each, so that an inlined conditional or an addition
/// weighs what it runs.
#[cfg(test)]
pub(crate) fn weight(snapshot: &Snapshot) -> u32 {
    weight_with(snapshot, |_| false)
}

/// `weight`, with a send whose site `cheap` says reached only slot
/// accessors and method fast paths weighing `COST_CHEAP_SEND`, the
/// accessor send of Strongtalk's cost model: `cheap` is asked the
/// site's number.
pub(crate) fn weight_with(snapshot: &Snapshot, cheap: impl Fn(u32) -> bool) -> u32 {
    let fallback = fallback_instructions(&snapshot.instructions);
    snapshot
        .instructions
        .iter()
        .zip(fallback)
        .zip(&snapshot.sites)
        .map(|((instruction, fallback), site)| {
            if fallback {
                COST_INSTRUCTION
            } else if is_call_site(instruction) && site.is_some_and(|facts| cheap(facts.site)) {
                COST_CHEAP_SEND
            } else {
                cost(instruction)
            }
        })
        .fold(0, u32::saturating_add)
}

/// The weight of `snapshot` with what `tree` recorded of its sites
/// (`weight_with`): a site whose every cached callee is a slot accessor
/// or a method fast path is cheap.
pub(crate) fn weight_in(tree: &SnapshotTree, snapshot: &Snapshot) -> u32 {
    weight_with(snapshot, |site| {
        tree.sites
            .get(&(snapshot.code_id, site))
            .is_some_and(|candidates| {
                !candidates.megamorphic
                    && !candidates.arms.is_empty()
                    && candidates.arms.iter().all(|(_, callee)| {
                        matches!(callee, CalleeFacts::Slot { .. } | CalleeFacts::FastPath(_))
                    })
            })
    })
}

/// What one instruction costs (`weight`).
fn cost(instruction: &SnapshotInstruction) -> u32 {
    match instruction {
        SnapshotInstruction::SendLexical { .. }
        | SnapshotInstruction::SendPublic { .. }
        | SnapshotInstruction::SendInlinable { .. }
        | SnapshotInstruction::SendSuper { .. }
        | SnapshotInstruction::SendMirror { .. }
        | SnapshotInstruction::InitializeSuperclass { .. }
        | SnapshotInstruction::InitializeAppliedLevel { .. }
        | SnapshotInstruction::InitializeInstance { .. }
        | SnapshotInstruction::ResolveFuture { .. } => COST_SEND,
        SnapshotInstruction::IntegerBinary { .. } => COST_CHEAP_SEND,
        SnapshotInstruction::MakeClosure { .. }
        | SnapshotInstruction::MakeVector { .. }
        | SnapshotInstruction::NonLocalReturn { .. } => COST_CLOSURE,
        _ => COST_INSTRUCTION,
    }
}

/// The site of the first instruction past `program_counter` of
/// `snapshot` that reads `register`, a block's, before anything writes it
/// again, if it is a send whose site the caches say neither ran nor
/// trapped.
pub(crate) fn never_run_consumer(
    snapshot: &Snapshot,
    program_counter: usize,
    register: u16,
) -> Option<u32> {
    for (index, instruction) in snapshot
        .instructions
        .iter()
        .enumerate()
        .skip(program_counter + 1)
    {
        if uses_of(instruction)
            .iter()
            .any(|(read, _)| *read == register)
        {
            if !is_call_site(instruction) {
                return None;
            }
            return snapshot
                .sites
                .get(index)
                .copied()
                .flatten()
                .filter(|facts| !facts.executed && !facts.trapped)
                .map(|facts| facts.site);
        }
        if instruction.register_written() == Some(register) {
            return None;
        }
    }
    None
}

/// For each instruction, whether it lies on a fast path's fallback: an
/// `IntegerBinary`'s send at its target, and a `JumpIfNotBoolean`'s way from
/// its target up to the first send, across the jumps on that it takes
/// (`snapshot::first_sends`). Two passes over the body, however many paths share
/// an end.
fn fallback_instructions(instructions: &[SnapshotInstruction]) -> Vec<bool> {
    let first_sends = first_sends(instructions, way_on);
    let mut fallback = vec![false; instructions.len()];
    // The instructions a conditional's not-Boolean way comes to.
    let mut on_the_way = vec![false; instructions.len()];
    for instruction in instructions {
        match instruction {
            SnapshotInstruction::IntegerBinary { target, .. } => {
                if let Some(send) = first_sends.get(*target as usize).copied().flatten() {
                    fallback[send as usize] = true;
                }
            }
            SnapshotInstruction::JumpIfNotBoolean { target, .. } => {
                if let Some(reached) = on_the_way.get_mut(*target as usize) {
                    *reached = true;
                }
            }
            _ => {}
        }
    }
    for index in 0..instructions.len() {
        if !on_the_way[index] {
            continue;
        }
        fallback[index] = true;
        let next = match way_on(&instructions[index]) {
            WayOn::Next => index + 1,
            WayOn::Jumps(target) => target as usize,
            WayOn::Sends | WayOn::Ends => continue,
        };
        if next > index
            && let Some(reached) = on_the_way.get_mut(next)
        {
            *reached = true;
        }
    }
    fallback
}

/// Where control goes on from `instruction` (`snapshot::first_sends`).
fn way_on(instruction: &SnapshotInstruction) -> WayOn {
    if is_call_site(instruction) {
        WayOn::Sends
    } else if let SnapshotInstruction::Jump { target } = instruction {
        WayOn::Jumps(*target)
    } else if instruction.jump_target().is_none() && instruction.falls_through() {
        WayOn::Next
    } else {
        WayOn::Ends
    }
}

/// Whether `instruction` is a send through a cache: one with a call site.
fn is_call_site(instruction: &SnapshotInstruction) -> bool {
    matches!(
        instruction,
        SnapshotInstruction::SendLexical { .. }
            | SnapshotInstruction::SendPublic { .. }
            | SnapshotInstruction::SendInlinable { .. }
            | SnapshotInstruction::SendSuper { .. }
    )
}

/// A scope of a plan: an index into `InliningPlan::scopes`, the root 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ScopeId(pub(crate) u32);

impl ScopeId {
    pub(crate) const ROOT: ScopeId = ScopeId(0);

    fn index(self) -> usize {
        self.0 as usize
    }

    fn of_index(index: usize) -> ScopeId {
        ScopeId(u32::try_from(index).expect("internal: a compile's scopes are numbered in 32 bits"))
    }
}

/// What one arm of a site's plan does for its receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArmPlan {
    /// The callee's body, inlined as the scope `callee`.
    Inline { callee: ScopeId },
    /// What the callee does, expressed inline, whatever its weight.
    Always(AlwaysInlined),
}

/// A callee inlined whatever its weight: a slot accessor, a method fast
/// path, a lazy slot's getter and the leaves the graph expresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AlwaysInlined {
    /// A getter: the receiver's field `field`.
    SlotLoad { field: u32 },
    /// A setter: the argument stored into the receiver's field `field`
    /// through the barrier.
    SlotStore { field: u32 },
    /// `^true`, `^false` or `^nil`.
    Constant(QuickConstant),
    /// `^self`.
    Receiver,
    /// `^` the argument at this position.
    Parameter(u8),
    /// A builtin class's accessor: the class, read from its machine word.
    BuiltinClass(BuiltinClass),
    /// `^<parameter> value`: a closure argument at this position
    /// activated, anything else the method sent (`MethodFastPath`).
    ValueOfParameter(u8),
    /// `^<parameter> cull: self`, as `ValueOfParameter` (`MethodFastPath`).
    CullParameter(u8),
    /// A lazy slot's getter: its field `field` when it holds anything but
    /// `nil`, the getter sent otherwise.
    LazyGetter { field: u32 },
    /// A leaf the graph expresses: `SmallInteger` arithmetic and
    /// comparison, `==`, `class`, `Array`'s and `ByteArray`'s `at:`
    /// and `at:put:`, `Array new:`, the float rows, and `Value>>=` for
    /// `nil`, `true` and `false` (`expressed`).
    Primitive(Primitive),
}

impl AlwaysInlined {
    /// What the arm runs, as an inlining listing names it: kebab case, a
    /// leaf by what the graph expresses it as.
    pub(crate) fn name(self) -> &'static str {
        match self {
            AlwaysInlined::SlotLoad { .. } => "getter",
            AlwaysInlined::SlotStore { .. } => "setter",
            AlwaysInlined::Constant(_) | AlwaysInlined::Receiver | AlwaysInlined::Parameter(_) => {
                "quick"
            }
            AlwaysInlined::BuiltinClass(_) => "builtin-class",
            AlwaysInlined::ValueOfParameter(_) => "value-of-parameter",
            AlwaysInlined::CullParameter(_) => "cull-parameter",
            AlwaysInlined::LazyGetter { .. } => "lazy-getter",
            AlwaysInlined::Primitive(primitive) => match primitive {
                Primitive::Object(ObjectPrimitive::Identical) => "identity",
                Primitive::Value(ValuePrimitive::SameAs) => "constant-identity",
                Primitive::Object(ObjectPrimitive::Class) => "class",
                Primitive::Collection(
                    CollectionPrimitive::ElementAt | CollectionPrimitive::ElementAtPut,
                )
                | Primitive::Bytes(BytePrimitive::ElementAt | BytePrimitive::ElementAtPut)
                | Primitive::String(StringPrimitive::ElementAt) => "indexed",
                Primitive::Collection(CollectionPrimitive::Size)
                | Primitive::String(StringPrimitive::Size) => "size",
                Primitive::Collection(CollectionPrimitive::Allocate) => "new-array",
                Primitive::Integer(_) | Primitive::AnyInteger(AnyIntegerPrimitive::ShiftRight) => {
                    "integer"
                }
                _ if FloatOperation::of_primitive(primitive).is_some() => "float",
                // No leaf the plan takes (`expressed`) is any other.
                _ => "primitive",
            },
        }
    }
}

/// What a site's send becomes.
///
/// For a public send, a type-case: `arms` in the cache's order, one for
/// each cached receiver whose callee is inlined, each named by its guard
/// and its application, and the way out for every other receiver,
/// `fall_through`. For a `super` send, a private lexical send at depth 0
/// and a `value`-family send of a block the compile eliminates, whose
/// target the receiver's known application or the block itself fixes,
/// one arm taken without a test, `FallThrough::Unguarded`: the guard and
/// application it names are those the cache recorded, the class the
/// lookup started at for a `super` or lexical send, `Closure`'s for a
/// block. A site with no arm is its send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SitePlan {
    pub(crate) arms: Vec<(DispatchId, ApplicationIndex, ArmPlan)>,
    pub(crate) fall_through: FallThrough,
}

/// What a type-case does for a receiver none of its arms names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FallThrough {
    /// Traps: the site never trapped, it is not megamorphic and every
    /// receiver its cache recorded has an arm. A copy that speculates
    /// nothing (`Speculation::None`) sends instead.
    Trap,
    /// The site's own send through its cell.
    Send,
    /// No receiver falls through: the one arm is taken without a test.
    Unguarded,
}

/// One scope of a compile: the root, or a body inlined at a send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopePlan {
    pub(crate) code_id: CodeId,
    /// The scope that sends it and the program counter of the send; `None`
    /// for the root.
    pub(crate) parent: Option<(ScopeId, u32)>,
    /// The physical register of its register 0: its sender's offset plus
    /// the send's argument base, where the interpreter pushes its
    /// activation.
    pub(crate) offset: u16,
    /// The receiver's application, where it is known: a customized root's,
    /// an arm's, and for a `super` or lexical send's callee and a block
    /// its sender's or home's.
    pub(crate) receiver: Option<ApplicationIndex>,
    /// The application the scope is entered at -- its current class's --
    /// where it is known.
    pub(crate) entered: Option<ApplicationIndex>,
    /// The own-slot base of `entered`, which fixes the absolute index of
    /// every own slot the body addresses.
    pub(crate) own_slot_base: Option<u32>,
    /// For a method inlined at a send, how many superclass steps its
    /// level lies from the chain's start: the receiver's class for a
    /// public send, the class a `super` or lexical send starts at; `None`
    /// for the root and a block, which run at their home's level.
    pub(crate) level: Option<u16>,
    /// A block scope's home: the scope whose `MakeClosure` made it.
    pub(crate) block_of: Option<ScopeId>,
    /// A block scope's block: only a block the compile eliminates is
    /// inlined at a `value` send.
    pub(crate) block: Option<EliminatedId>,
    /// Before each of the scope's instructions, the registers that hold an
    /// eliminated block on every way there, in the scope's numbering, and
    /// the block: what an exit that stops there materializes in them
    /// (`docs/design/execution.md`, "Closures, frames and non-local return
    /// in inlined scopes"). No register the leftover analysis leaves to the
    /// frame holds an eliminated block on one way and anything else on
    /// another: such a block is created (`Planner::uses`), so that where
    /// a block is is a fact of the instruction, not of the way taken.
    pub(crate) eliminated_before: EliminatedBefore,
}

/// The plan of one compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InliningPlan {
    /// Every scope, `ScopeId::ROOT` the root, each after its sender.
    pub(crate) scopes: Vec<ScopePlan>,
    /// The plan of every send that ran, keyed by its scope and its
    /// program counter. A send that never ran has none and is compiled as
    /// without inlining, a guard that traps where the copy speculates; and
    /// neither has one that only ways past a trap lead to, of its own body or
    /// of a callee inlined on every way of a send before it.
    pub(crate) sites: HashMap<(ScopeId, u32), SitePlan>,
    /// Every `MakeClosure` of every scope, by its scope and program
    /// counter: eliminated, or created.
    pub(crate) blocks: HashMap<(ScopeId, u32), BlockPlan>,
    /// The most scopes inlined into one another below the root.
    pub(crate) deepest_chain: u16,
    /// One past the highest physical register any scope's frame reaches.
    pub(crate) deepest_extent: u32,
    /// `Limits::split`.
    pub(crate) split_limit: u32,
    /// Every callee a live scope's send that ran could have inlined and
    /// the plan sent instead, with why, in the order the plan decided
    /// them: what the trace's `inlining` category reports.
    pub(crate) declined: Vec<Declined>,
}

/// A callee the plan sent rather than inline: at the send at
/// `program_counter` of the scope `scope`, numbered as the plan's scopes
/// are, running `scope_code`, the body `callee`, `None` for one that is
/// no body, declined for `reason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Declined {
    pub(crate) scope: ScopeId,
    pub(crate) scope_code: CodeId,
    pub(crate) program_counter: u32,
    pub(crate) callee: Option<CodeId>,
    pub(crate) reason: InlineDecline,
}

/// An eliminated block of one compile, numbered in the order of its
/// scope and program counter; `BlockId` is the graph's basic block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct EliminatedId(pub(crate) u32);

/// What a `MakeClosure` becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockPlan {
    /// Never created in the compile, materialized at an exit that finds
    /// it live.
    Eliminated(EliminatedId),
    /// Created as the interpreter creates it.
    Created,
}

/// The plan of `tree` under the limits of a compile, for a copy that
/// speculates as `speculation` says (`plan_within`).
pub(crate) fn plan_of_a_compile(
    tree: &SnapshotTree,
    speculation: Speculation,
) -> Result<InliningPlan, Refusal> {
    plan_within(tree, &Limits::of_a_compile(), speculation)
}

/// `plan_of_a_compile` of a tree a test made, which no limit refuses.
#[cfg(test)]
pub(crate) fn plan(tree: &SnapshotTree, speculation: Speculation) -> InliningPlan {
    plan_with(tree, &Limits::of_a_compile(), speculation)
}

/// `plan_within` of a tree a test made, which no limit refuses.
#[cfg(test)]
pub(crate) fn plan_with(
    tree: &SnapshotTree,
    limits: &Limits,
    speculation: Speculation,
) -> InliningPlan {
    match plan_within(tree, limits, speculation) {
        Ok(plan) => plan,
        Err(_) => panic!("a test's tree is planned"),
    }
}

/// The plan of `tree` under `limits` (the module's comment). A copy that
/// speculates nothing (`Speculation::None`) has no type-case that traps:
/// every fall-through is its send, so that no block is eliminated on the
/// strength of a trap the copy never takes. Refused where the registers that
/// hold the compile's blocks are more, over the instructions they hold them
/// at, than a plan may keep (`Limits::holdings`).
pub(crate) fn plan_within(
    tree: &SnapshotTree,
    limits: &Limits,
    speculation: Speculation,
) -> Result<InliningPlan, Refusal> {
    let mut planner = Planner::new(tree, *limits, speculation);
    planner.take_candidates();
    if planner.holdings_left.is_none() {
        return Err(Refusal::TooManyRegisters);
    }
    let eliminated = planner.decide_blocks();
    Ok(planner.finish(&eliminated))
}

/// A block of the compile: its home scope and its `MakeClosure`'s
/// program counter.
type BlockKey = (ScopeId, u32);

/// What a register may hold before an instruction, of the compile's blocks.
/// Escape is a question of what a register may hold; a `value` send is taken
/// without a test only where its receiver must be one block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    /// This block, on every way there.
    Block(BlockKey),
    /// One thing on one way and another on another, a block among them: what
    /// `Planner::mixtures` lists at this place.
    Mixture(usize),
}

/// The registers that may hold a block before an instruction, ascending, and
/// what each holds; one absent holds no block of the compile on any way, only
/// something else: `nil`, a number, a closure made outside the compile,
/// anything a send answered.
type Holdings = Vec<(u16, Held)>;

/// The instructions of `root`, a copy's own body, on one way to a jump back to
/// each loop's head a refused frame stood at (`LoopArrivals::reached`), the one
/// past the fewest sends, so that it goes round a send on a way that fails.
/// Every way on leads forward, so one pass over the body finds them all. None
/// for a head no way leads to as the sites say (`build::run_to_reached_loops`).
fn way_to_reached_loops(root: &Snapshot, speculation: Speculation) -> HashSet<u32> {
    let heads: HashSet<u32> = (root.arrivals.iter())
        .filter(|arrivals| arrivals.reached)
        .map(|arrivals| arrivals.head)
        .collect();
    let mut found = HashSet::new();
    if heads.is_empty() {
        return found;
    }
    // How many sends the best way to each instruction passes, and where it
    // comes from.
    let mut best: Vec<Option<(u32, usize)>> = vec![None; root.instructions.len()];
    if let Some(first) = best.first_mut() {
        *first = Some((0, 0));
    }
    let mut jumps_back: HashMap<u32, usize> = HashMap::new();
    for (index, instruction) in root.instructions.iter().enumerate() {
        let Some((sends, _)) = best[index] else {
            continue;
        };
        let (way, next) = way_at(root, (index, false), speculation);
        if way != CompiledWay::Runs {
            continue;
        }
        let sends = sends + u32::from(send_of(instruction).is_some());
        for next in next {
            if next <= index {
                let head = program_counter_u32(next);
                if heads.contains(&head) {
                    jumps_back.entry(head).or_insert(index);
                }
            } else if let Some(known) = best.get_mut(next)
                && known.is_none_or(|(fewest, _)| sends < fewest)
            {
                *known = Some((sends, index));
            }
        }
    }
    for index in jumps_back.into_values() {
        let mut next = index;
        while found.insert(program_counter_u32(next)) {
            let (_, before) = best[next].expect("internal: a way leads to each it comes from");
            next = before;
        }
    }
    found
}

/// What `register` may hold as `held` says.
fn held_in(held: &Holdings, register: u16) -> Option<Held> {
    held.binary_search_by_key(&register, |(holder, _)| *holder)
        .ok()
        .map(|index| held[index].1)
}

/// Has `register` hold `value`, or no block for `None`.
fn hold(state: &mut Holdings, register: u16, value: Option<Held>) {
    let place = state.binary_search_by_key(&register, |(holder, _)| *holder);
    match (place, value) {
        (Ok(index), Some(value)) => state[index].1 = value,
        (Ok(index), None) => {
            state.remove(index);
        }
        (Err(index), Some(value)) => state.insert(index, (register, value)),
        (Err(_), None) => {}
    }
}

/// A scope as the planner keeps it.
struct Scope<'tree> {
    plan: ScopePlan,
    snapshot: &'tree Snapshot,
    /// The scope's estimated frequency, the root's 1.
    frequency: f64,
    /// The chain of `plan.entered`, its own application first.
    entered_chain: Option<Vec<ApplicationIndex>>,
    /// How many scopes lie above it.
    depth: u16,
    /// The scopes inlined into it.
    callees: Vec<ScopeId>,
    /// For a block scope, the block.
    block: Option<BlockKey>,
    /// The blocks each register may hold before each instruction.
    holdings: Vec<Holdings>,
    /// Each instruction's number of enclosing loops.
    loop_depths: Vec<u32>,
    /// What the graph makes of each instruction: a way the feedback says
    /// never ran ends in a trap, and nothing past it is built, nor past a send
    /// whose every way is a callee that never comes back
    /// (`Planner::never_left`).
    ways: Vec<CompiledWay>,
    /// For each instruction, how many ways from one before it reach it.
    reached_by: Vec<u32>,
    /// The sends the graph ends at, whose callees never come back.
    stops_at: HashSet<u32>,
    /// `fallback_instructions` of its body.
    fallback: Vec<bool>,
    /// How many of its returns the graph builds.
    returns_built: usize,
    /// Whether it may come back to its sender: whether the graph builds a
    /// return of it, or one of its blocks may return from it (`^`).
    comes_back: bool,
    alive: bool,
    /// Its weight, which the compile's total gives back when it is
    /// dropped.
    weight: u32,
}

/// What the plan decided at a send so far.
#[derive(Debug, Clone)]
enum SiteDecision {
    /// A public send's type-case: an arm per cached receiver, `None` for
    /// one not inlined; `complete` when the site is not megamorphic and
    /// its cache was read.
    TypeCase {
        arms: Vec<Option<(DispatchId, ApplicationIndex, ArmPlan)>>,
        complete: bool,
    },
    /// A send taken without a test, or sent.
    Unguarded(Option<(DispatchId, ApplicationIndex, ArmPlan)>),
}

/// A send whose callee the plan may inline.
struct Candidate {
    frequency: f64,
    order: u64,
    scope: ScopeId,
    program_counter: u32,
    kind: CandidateKind,
}

#[derive(Clone, Copy)]
enum CandidateKind {
    /// The cached arm at this index of a public send.
    Arm(usize),
    /// The cached arm at this index of a `super` or lexical send, the one
    /// the scope's known receiver fixes.
    Unguarded(usize),
    /// The block, at a `value`-family send of it, with the guard and
    /// application the site's cache recorded for `Closure`.
    Block(BlockKey, DispatchId, ApplicationIndex),
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Candidate) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Candidate) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    /// The more frequent first, and of two as frequent the one found
    /// first, so that the plan is deterministic.
    fn cmp(&self, other: &Candidate) -> Ordering {
        self.frequency
            .total_cmp(&other.frequency)
            .then_with(|| other.order.cmp(&self.order))
    }
}

/// The shape of a send: what its receiver is.
#[derive(Clone, Copy)]
enum SendShape {
    Public { receiver: u16 },
    Lexical { depth: u16 },
    Super,
}

/// A send's parts the plan reads.
struct Send<'instruction> {
    shape: SendShape,
    selector: Symbol,
    argument_base: u16,
    sources: &'instruction [u16],
}

fn send_of(instruction: &SnapshotInstruction) -> Option<Send<'_>> {
    let (shape, selector, argument_base, sources) = match instruction {
        SnapshotInstruction::SendPublic {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            ..
        }
        | SnapshotInstruction::SendInlinable {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            ..
        } => (
            SendShape::Public {
                receiver: *receiver_register,
            },
            *selector,
            *argument_base,
            argument_sources,
        ),
        SnapshotInstruction::SendLexical {
            depth,
            selector,
            argument_base,
            argument_sources,
            ..
        } => (
            SendShape::Lexical { depth: *depth },
            *selector,
            *argument_base,
            argument_sources,
        ),
        SnapshotInstruction::SendSuper {
            selector,
            argument_base,
            argument_sources,
            ..
        } => (
            SendShape::Super,
            *selector,
            *argument_base,
            argument_sources,
        ),
        _ => return None,
    };
    Some(Send {
        shape,
        selector,
        argument_base,
        sources: sources.as_slice(),
    })
}

/// How an instruction reads a register.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Copied into another register: a move or a local's store.
    Move,
    /// Copied into the block the instruction makes.
    Copied,
    /// A send's receiver.
    Receiver,
    /// A send's argument at this position.
    Argument(usize),
    /// Anything else.
    Other,
}

/// Every register `instruction` reads, with how.
fn uses_of(instruction: &SnapshotInstruction) -> Vec<(u16, Use)> {
    match instruction {
        SnapshotInstruction::Move { source, .. }
        | SnapshotInstruction::StoreLocal { source, .. } => {
            vec![(*source, Use::Move)]
        }
        SnapshotInstruction::MakeClosure { copied, .. } => copied
            .iter()
            .map(|register| (*register, Use::Copied))
            .collect(),
        _ => match send_of(instruction) {
            Some(send) => {
                let mut uses: Vec<(u16, Use)> = send
                    .sources
                    .iter()
                    .enumerate()
                    .map(|(position, register)| (*register, Use::Argument(position)))
                    .collect();
                if let SendShape::Public { receiver } = send.shape {
                    uses.push((receiver, Use::Receiver));
                }
                uses
            }
            None => instruction
                .registers_read()
                .into_iter()
                .map(|register| (register, Use::Other))
                .collect(),
        },
    }
}

/// Whether `instruction` returns from its activation.
fn returns(instruction: &SnapshotInstruction) -> bool {
    matches!(
        instruction,
        SnapshotInstruction::Return { .. }
            | SnapshotInstruction::ImplicitReturn { .. }
            | SnapshotInstruction::ReturnSlotIfFilled { .. }
    )
}

/// The instructions control may pass to after the one at
/// `program_counter`.
fn successors(instructions: &[SnapshotInstruction], program_counter: usize) -> Vec<usize> {
    let instruction = &instructions[program_counter];
    let mut next = Vec::with_capacity(2);
    if instruction.falls_through() && program_counter + 1 < instructions.len() {
        next.push(program_counter + 1);
    }
    if let Some(target) = instruction.jump_target() {
        let target = target as usize;
        if target < instructions.len() && !next.contains(&target) {
            next.push(target);
        }
    }
    next
}

/// For each instruction, how many loops enclose it: the backward jumps
/// whose range, from their target to themselves, holds it.
fn loop_depths(instructions: &[SnapshotInstruction]) -> Vec<u32> {
    let mut depths = vec![0_u32; instructions.len()];
    for (program_counter, instruction) in instructions.iter().enumerate() {
        if let Some(target) = instruction.jump_target() {
            let target = target as usize;
            if target <= program_counter {
                for depth in &mut depths[target..=program_counter] {
                    *depth += 1;
                }
            }
        }
    }
    depths
}

/// Where a register came to hold one thing on one way and another on another:
/// at the top of the instruction, which several ways reach, in the slot of its
/// send, or where it jumps to the instruction after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum MixedAt {
    Top(usize),
    Slot(usize),
    Next(usize),
}

/// What `Planner::holdings_of` works with: the blocks each register of one
/// body may hold before each instruction, a forward analysis to its fixpoint.
///
/// Where ways that disagree meet, a register is given a mixture of its own,
/// one a register and place, that lists what comes there. What comes later is
/// added to the list, and nothing past the place looks at it again: kept as
/// the set of its blocks at every instruction, a variable assigned one of *n*
/// blocks would take *n* times the instructions after them.
struct Holding<'planner> {
    snapshot: &'planner Snapshot,
    scope: ScopeId,
    mixtures: &'planner mut Vec<Vec<Held>>,
    mixed: HashMap<(MixedAt, u16), usize>,
    listed: HashSet<(usize, Held)>,
    /// How often what one register holds was passed on, and met another way's.
    #[cfg(test)]
    carried: u64,
}

impl Holding<'_> {
    /// What `register` holds where it holds each of `ways` on some way: that
    /// of its mixture there.
    fn mixture(&mut self, place: MixedAt, register: u16, ways: [Option<Held>; 2]) -> Held {
        let mixture = *self.mixed.entry((place, register)).or_insert_with(|| {
            self.mixtures.push(Vec::new());
            self.mixtures.len() - 1
        });
        for held in ways.into_iter().flatten() {
            if held != Held::Mixture(mixture) && self.listed.insert((mixture, held)) {
                self.mixtures[mixture].push(held);
            }
        }
        Held::Mixture(mixture)
    }

    /// What `register` holds at `place`, where it holds `here` on one way and
    /// `there` on another. `None` on one way is something else there, so that a
    /// register that holds a block on one way and nothing of the compile's on
    /// the other holds none for certain.
    fn merged(
        &mut self,
        place: MixedAt,
        register: u16,
        here: Option<Held>,
        there: Option<Held>,
    ) -> Option<Held> {
        match (here, there) {
            _ if here == there => here,
            // A mixture may hold something else already.
            (Some(held @ Held::Mixture(_)), None) | (None, Some(held @ Held::Mixture(_))) => {
                Some(held)
            }
            _ => Some(self.mixture(place, register, [here, there])),
        }
    }

    /// The holdings before each instruction, from `entry`, what the registers
    /// hold on entry; `None` where they would come to more than `left`.
    ///
    /// An instruction is given all its registers hold once, and after that the
    /// registers alone that came to hold something else. Each only climbs, from
    /// what came first over a mixture made elsewhere to the one of its place, so
    /// that the work is bounded by what is kept, however many loops lead the
    /// registers' values round through one another.
    fn before_each(&mut self, entry: Holdings, left: u64) -> Option<Vec<Holdings>> {
        let instructions = &self.snapshot.instructions;
        if instructions.is_empty() {
            return Some(Vec::new());
        }
        // How many ways lead to each: past one alone, what comes is all there
        // is.
        let mut ways = vec![0_u32; instructions.len()];
        ways[0] = 1;
        for index in 0..instructions.len() {
            for successor in successors(instructions, index) {
                ways[successor] += 1;
            }
        }
        let mut kept = entry.len() as u64;
        if kept > left {
            return None;
        }
        let mut states: Vec<Option<Before>> = Vec::new();
        states.resize_with(instructions.len(), || None);
        states[0] = Some(Before::holding(entry));
        // The least program counter first, so that a merge past a branch has
        // met both its ways before what follows it is looked at: taken in the
        // order found, one way would run to the body's end and the other send
        // all that differs round again, at every branch.
        let mut work = BinaryHeap::from([Reverse(0_usize)]);
        while let Some(Reverse(program_counter)) = work.pop() {
            let Some(before) = &mut states[program_counter] else {
                continue;
            };
            let is_first = !std::mem::replace(&mut before.passed_on, true);
            let changed = std::mem::take(&mut before.changed);
            let mut registers = if is_first {
                before.registers()
            } else {
                changed
            };
            registers.sort_unstable();
            registers.dedup();
            if registers.is_empty() && !is_first {
                continue;
            }
            let after = self.transfer(program_counter, &states, registers, is_first);
            let target = instructions[program_counter]
                .jump_target()
                .map(|target| target as usize);
            for successor in successors(instructions, program_counter) {
                let is_jump = target == Some(successor) && successor != program_counter + 1;
                let there = after.iter().map(|(register, after, jumped)| {
                    (*register, if is_jump { *jumped } else { *after })
                });
                let Some(state) = &mut states[successor] else {
                    let held: Holdings = there
                        .filter_map(|(register, held)| Some((register, held?)))
                        .collect();
                    kept += held.len() as u64;
                    if kept > left {
                        return None;
                    }
                    states[successor] = Some(Before::holding(held));
                    work.push(Reverse(successor));
                    continue;
                };
                let mut there: OneWay = there.collect();
                if is_first {
                    // What the state holds and this way does not.
                    let known = there.len();
                    for register in state.registers() {
                        let arrives =
                            there[..known].binary_search_by_key(&register, |(each, _)| *each);
                        if arrives.is_err() {
                            there.push((register, None));
                        }
                    }
                }
                #[cfg(test)]
                {
                    self.carried += there.len() as u64;
                }
                let is_waiting = !state.changed.is_empty() || !state.passed_on;
                for (register, there) in there {
                    let here = state.held_in(register);
                    let held = if ways[successor] > 1 {
                        self.merged(MixedAt::Top(successor), register, here, there)
                    } else {
                        there
                    };
                    if held == here {
                        continue;
                    }
                    let held = held.expect("internal: a register holds no less than it did");
                    kept += u64::from(here.is_none());
                    state.hold(register, held);
                }
                if kept > left {
                    return None;
                }
                if !is_waiting && !state.changed.is_empty() {
                    work.push(Reverse(successor));
                }
            }
        }
        Some(
            (states.into_iter())
                .map(|before| before.map_or_else(Holdings::new, Before::into_holdings))
                .collect(),
        )
    }

    /// What each register that the instruction at `program_counter` leaves with
    /// what one of `registers`, ascending, holds before it holds after it, and
    /// where it jumps, ascending. Those and the block it makes are all there is
    /// for an instruction that `is_first` looked at.
    fn transfer(
        &mut self,
        program_counter: usize,
        states: &[Option<Before>],
        registers: Vec<u16>,
        is_first: bool,
    ) -> Vec<(u16, Option<Held>, Option<Held>)> {
        let snapshot = self.snapshot;
        let instruction = &snapshot.instructions[program_counter];
        let before = (states[program_counter].as_ref())
            .expect("internal: an instruction is looked at once a way reaches it");
        let mut affected = registers;
        let known = affected.len();
        let has_changed =
            |affected: &[u16], source: u16| affected[..known].binary_search(&source).is_ok();
        match instruction {
            SnapshotInstruction::MakeClosure { destination, .. } if is_first => {
                affected.push(*destination);
            }
            SnapshotInstruction::Move {
                destination: slot,
                source,
            }
            | SnapshotInstruction::StoreLocal { source, slot }
                if has_changed(&affected, *source) =>
            {
                affected.push(*slot);
            }
            _ => {
                if let Some((base, sources)) = instruction.argument_slots() {
                    for (slot, source) in (base..).zip(sources) {
                        if has_changed(&affected, *source) {
                            affected.push(slot);
                        }
                    }
                }
            }
        }
        affected.sort_unstable();
        affected.dedup();
        #[cfg(test)]
        {
            self.carried += affected.len() as u64;
        }
        // What the callee's frame covers is not the sender's any more.
        let covered = callee_covers_from(&snapshot.facts, instruction);
        // A jump to the next instruction gets there both ways.
        let is_next = instruction
            .jump_target()
            .is_some_and(|target| target as usize == program_counter + 1);
        let mut left = Vec::with_capacity(affected.len());
        for register in affected {
            let (mut after, jumped) = self.left_in(program_counter, before, covered, register);
            if is_next {
                after = self.merged(MixedAt::Next(program_counter), register, after, jumped);
            }
            left.push((register, after, jumped));
        }
        left
    }

    /// What `register` holds after the instruction at `program_counter`, whose
    /// callee covers the registers from `covered` on, and what where it jumps: a
    /// fast path that leaves for its fallback, and a mirror send for its failure
    /// block, has not written its destination, whose block an exit there finds.
    fn left_in(
        &mut self,
        program_counter: usize,
        before: &Before,
        covered: Option<u16>,
        register: u16,
    ) -> (Option<Held>, Option<Held>) {
        let snapshot = self.snapshot;
        let instruction = &snapshot.instructions[program_counter];
        let held = before.held_in(register);
        match instruction {
            SnapshotInstruction::MakeClosure { destination, .. } => {
                let key = (self.scope, program_counter_u32(program_counter));
                let held = if *destination == register {
                    Some(Held::Block(key))
                } else {
                    held
                };
                (held, held)
            }
            SnapshotInstruction::Move {
                destination: slot,
                source,
            }
            | SnapshotInstruction::StoreLocal { source, slot } => {
                let held = if *slot == register {
                    before.held_in(*source)
                } else {
                    held
                };
                (held, held)
            }
            _ if covered.is_some_and(|covered| register >= covered) => (None, None),
            _ => {
                // A slot keeps what it held or takes its source's value: a
                // push copies the source into it, and a callee answered
                // without one leaves it. No callee writes it after that,
                // so that an assignment through a setter reads its value
                // back from the slot (`leftovers`, "A send writes none of
                // its slots for certain"). No source is another slot of the
                // same send (`place_arguments`), which the decoder holds a
                // body to as well (`r[bytecode.register.argument-window]`).
                //
                // A slot nothing reads past the send holds nothing: kept,
                // a slot many sends use would gather every block any of
                // them was passed, at each instruction after them.
                let source = instruction.argument_slots().and_then(|(base, sources)| {
                    sources.get(usize::from(register.checked_sub(base)?))
                });
                let held = match source.map(|source| before.held_in(*source)) {
                    None => held,
                    Some(_) if dead_at(snapshot, program_counter + 1, register) => None,
                    Some(passed) if passed == held => held,
                    Some(passed) => {
                        let place = MixedAt::Slot(program_counter);
                        Some(self.mixture(place, register, [held, passed]))
                    }
                };
                if instruction.register_written() == Some(register) {
                    (None, held)
                } else {
                    (held, held)
                }
            }
        }
    }
}

/// What each of some registers holds on one way, `None` for no block.
type OneWay = Vec<(u16, Option<Held>)>;

/// What the registers hold before an instruction, while `Holding` finds it.
struct Before {
    /// What came first.
    held: Holdings,
    /// What registers absent from `held` came to hold later, apart from it, so
    /// that none moves the rest along.
    late: BTreeMap<u16, Held>,
    /// The registers that came to hold something else since the instruction
    /// passed on what they held.
    changed: Vec<u16>,
    /// Whether it passed on all they hold.
    passed_on: bool,
}

impl Before {
    fn holding(held: Holdings) -> Before {
        Before {
            held,
            late: BTreeMap::new(),
            changed: Vec::new(),
            passed_on: false,
        }
    }

    fn held_in(&self, register: u16) -> Option<Held> {
        held_in(&self.held, register).or_else(|| self.late.get(&register).copied())
    }

    fn hold(&mut self, register: u16, held: Held) {
        let place = (self.held).binary_search_by_key(&register, |(holder, _)| *holder);
        match place {
            Ok(index) => self.held[index].1 = held,
            Err(_) => {
                self.late.insert(register, held);
            }
        }
        self.changed.push(register);
    }

    /// The registers that hold a block, in no order.
    fn registers(&self) -> Vec<u16> {
        (self.held.iter().map(|(register, _)| register))
            .chain(self.late.keys())
            .copied()
            .collect()
    }

    fn into_holdings(self) -> Holdings {
        let mut held = self.held;
        if !self.late.is_empty() {
            held.extend(self.late);
            held.sort_unstable_by_key(|(register, _)| *register);
        }
        held
    }
}

/// The first register of the body `facts` describes that holds nothing of it
/// any more once the callee of `instruction` has run: past the argument
/// slots, where the callee's header and registers lay, from the slots
/// themselves for an initializer's invocation, whose callee may take none
/// of them and lie on them (`leftovers::taint_start`), or past the window
/// for a callee pushed above it. `None` for an instruction whose callee covers
/// none: a mirror send's whose row lays nothing on the slots, which a body may
/// go on reading past (`leftovers::check`).
pub(super) fn callee_covers_from(
    facts: &BodyFacts,
    instruction: &SnapshotInstruction,
) -> Option<u16> {
    match instruction {
        SnapshotInstruction::SendMirror { primitive, .. }
            if !mirror_entry(*primitive).machine_call.lies_on_the_slots() =>
        {
            None
        }
        SnapshotInstruction::InitializeInstance { .. }
        | SnapshotInstruction::ResolveFuture { .. } => Some(facts.window_end()),
        SnapshotInstruction::InitializeSuperclass { argument_base, .. }
        | SnapshotInstruction::InitializeAppliedLevel { argument_base, .. } => Some(*argument_base),
        _ => instruction.argument_slots().map(|(base, sources)| {
            let slots = u16::try_from(sources.len()).unwrap_or(u16::MAX);
            base.saturating_add(slots)
        }),
    }
}

/// Whether nothing needs `register` of `snapshot`'s body before its
/// instruction at `program_counter`, whose word an exit leaves to the
/// collector's pre-pass (`Snapshot::dead`).
fn dead_at(snapshot: &Snapshot, program_counter: usize, register: u16) -> bool {
    let dead = snapshot.dead.before(program_counter_u32(program_counter));
    leftovers::holds(dead, register)
}

fn program_counter_u32(program_counter: usize) -> u32 {
    u32::try_from(program_counter)
        .expect("internal: a body holds at most INSTRUCTION_LIMIT instructions")
}

/// Whether `snapshot`'s body is observed (`docs/design/execution.md`,
/// "Observers"): it carries an unwind marker -- `on:do:`, `ensure:`,
/// `ifCurtailed:` -- or reads or marks an activation through a leaf, as
/// `signal` and the handler search do; the exception machinery stops at
/// such an activation, so it stays a frame of its own.
fn is_observed(snapshot: &Snapshot) -> bool {
    #[cfg(test)]
    if INLINES_THE_HANDLER_SEARCH.get() {
        return snapshot.facts.unwind_marker;
    }
    snapshot.facts.unwind_marker
        || snapshot.instructions.iter().any(|instruction| {
            matches!(
                instruction,
                SnapshotInstruction::SendMirror { primitive, .. }
                    if matches!(
                        MIRROR.get(primitive.index()).map(|row| row.primitive),
                        Some(Primitive::Activation(_))
                    )
            )
        })
}

/// Whether `snapshot`'s method body leaves its activation other than by
/// a `Return`: a lazy slot's getter past its first instruction or a
/// non-local return, which no lowering puts in a method body but an
/// image could. An inlined scope's return is a jump to its sender's next
/// instruction, which neither is.
fn returns_otherwise(snapshot: &Snapshot) -> bool {
    snapshot.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            SnapshotInstruction::ReturnSlotIfFilled { .. }
                | SnapshotInstruction::NonLocalReturn { .. }
        )
    })
}

/// Whether the graph expresses the leaf `primitive` inline for a
/// receiver of `receiver`: a `SmallInteger` fast path, `==`, `class`, an
/// indexed access, `Array new:` -- whose row only the kernel's `Array`
/// reaches, a class side being inherited by no subclass -- or a row
/// machine code computes a float operation of
/// (`FloatOperation::of_primitive`) -- a `SmallInteger` receiver's mixed one only
/// for a `SmallInteger`, since `Number`'s `/` is every number's whose
/// class does not override it, whose operation would always decline --
/// and `Value>>=` only for `nil`, `true` and `false`, the receivers whose
/// `=` is decided by identity without the leaf's walk; and a
/// `SmallInteger` row's bit operation, `\\` or `abs`
/// (`IntegerRowOperation::of_primitive`) only for a `SmallInteger`, since
/// `>>`'s row is a `LargeInteger`'s too, whose operation would always
/// trap.
fn expressed(primitive: Primitive, receiver: &ReceiverFacts) -> bool {
    if primitive == Primitive::Value(ValuePrimitive::SameAs) {
        return receiver.constant;
    }
    if IntegerRowOperation::of_primitive(primitive).is_some() {
        return receiver.small_integer;
    }
    let integer_or_other = matches!(
        primitive,
        Primitive::Integer(
            IntegerPrimitive::Add
                | IntegerPrimitive::Subtract
                | IntegerPrimitive::Multiply
                | IntegerPrimitive::FloorDivide
                | IntegerPrimitive::Less
                | IntegerPrimitive::Greater
                | IntegerPrimitive::LessOrEqual
                | IntegerPrimitive::GreaterOrEqual
                | IntegerPrimitive::Equal
        ) | Primitive::Object(ObjectPrimitive::Identical | ObjectPrimitive::Class)
            | Primitive::Collection(
                CollectionPrimitive::ElementAt | CollectionPrimitive::ElementAtPut
            )
            | Primitive::Bytes(BytePrimitive::ElementAt | BytePrimitive::ElementAtPut)
            | Primitive::String(StringPrimitive::Size | StringPrimitive::ElementAt)
            | Primitive::Collection(CollectionPrimitive::Size | CollectionPrimitive::Allocate)
    );
    integer_or_other
        || match FloatOperation::of_primitive(primitive) {
            Some(
                FloatOperation::Arithmetic {
                    receiver: FloatReceiver::SmallInteger,
                    ..
                }
                | FloatOperation::Compare {
                    receiver: FloatReceiver::SmallInteger,
                    ..
                }
                | FloatOperation::IntegerAsFloat,
            ) => receiver.small_integer,
            Some(_) => true,
            None => false,
        }
}

/// Whether `callee` is a closure's `value`-family leaf.
fn is_block_value(callee: &CalleeFacts) -> bool {
    let primitive = match callee {
        CalleeFacts::FastPath(MethodFastPath::Mirror(row)) => {
            MIRROR.get(row.index()).map(|row| row.primitive)
        }
        CalleeFacts::Primitive(primitive) => Some(*primitive),
        _ => None,
    };
    primitive == Some(Primitive::Block(BlockPrimitive::Value))
}

/// The number of arguments a `value`-family selector takes: `value`,
/// `value:`, `value:value:` and `value:value:value:`.
fn value_arity(selector: Symbol) -> Option<u16> {
    match selector.as_str() {
        "value" => Some(0),
        "value:" => Some(1),
        "value:value:" => Some(2),
        "value:value:value:" => Some(3),
        _ => None,
    }
}

/// What a callee is to the plan: never inlined, for its reason.
enum Callee<'tree> {
    Always(AlwaysInlined),
    Method {
        snapshot: &'tree Snapshot,
        level: u16,
    },
    Not(InlineDecline),
}

/// The body `callee` runs, when it is a method's the tree snapshotted.
fn callee_code(callee: &CalleeFacts) -> Option<CodeId> {
    match callee {
        CalleeFacts::Method { snapshot, .. } => Some(snapshot.code_id),
        _ => None,
    }
}

/// `callee`, reached for a receiver of `receiver`.
fn classify<'tree>(receiver: &ReceiverFacts, callee: &'tree CalleeFacts) -> Callee<'tree> {
    match callee {
        CalleeFacts::Method { snapshot, level } => {
            if let Some(SnapshotInstruction::ReturnSlotIfFilled { own_index }) =
                snapshot.instructions.first()
            {
                return receiver
                    .own_slot_bases
                    .get(usize::from(*level))
                    .and_then(|base| base.checked_add(*own_index))
                    .map_or(Callee::Not(InlineDecline::UnknownLazyField), |field| {
                        Callee::Always(AlwaysInlined::LazyGetter { field })
                    });
            }
            if is_observed(snapshot) {
                Callee::Not(InlineDecline::Observed)
            } else if returns_otherwise(snapshot) {
                Callee::Not(InlineDecline::ReturnsOtherwise)
            } else {
                Callee::Method {
                    snapshot,
                    level: *level,
                }
            }
        }
        CalleeFacts::Slot { field, kind, .. } => Callee::Always(match kind {
            AccessorKind::Getter => AlwaysInlined::SlotLoad { field: *field },
            AccessorKind::Setter => AlwaysInlined::SlotStore { field: *field },
        }),
        CalleeFacts::FastPath(fast_path) => match fast_path {
            MethodFastPath::Constant(constant) => {
                Callee::Always(AlwaysInlined::Constant(*constant))
            }
            MethodFastPath::Receiver => Callee::Always(AlwaysInlined::Receiver),
            MethodFastPath::Parameter(position) => {
                Callee::Always(AlwaysInlined::Parameter(*position))
            }
            MethodFastPath::BuiltinClass(class) => {
                Callee::Always(AlwaysInlined::BuiltinClass(*class))
            }
            MethodFastPath::ValueOfParameter(position) => {
                Callee::Always(AlwaysInlined::ValueOfParameter(*position))
            }
            MethodFastPath::CullParameter(position) => {
                Callee::Always(AlwaysInlined::CullParameter(*position))
            }
            MethodFastPath::Mirror(row) => match MIRROR.get(row.index()) {
                Some(row) if expressed(row.primitive, receiver) => {
                    Callee::Always(AlwaysInlined::Primitive(row.primitive))
                }
                _ => Callee::Not(InlineDecline::NotExpressed),
            },
        },
        CalleeFacts::Primitive(primitive) if expressed(*primitive, receiver) => {
            Callee::Always(AlwaysInlined::Primitive(*primitive))
        }
        CalleeFacts::Primitive(_) => Callee::Not(InlineDecline::NotExpressed),
        CalleeFacts::Other => Callee::Not(InlineDecline::NotSnapshotted),
    }
}

/// What a block that does not escape by itself hangs on
/// (`Planner::decide_blocks`): it escapes once one of these is dropped, where
/// the scope the use stands in is not. An entry a use, so as many as the
/// instructions name registers holding a block.
#[derive(Default)]
struct Uses {
    /// The blocks copied into each block.
    copied_into: HashMap<BlockKey, Vec<BlockKey>>,
    /// The blocks each send hands to the callees inlined there, its receiver
    /// among them.
    handed_at: HashMap<(ScopeId, u32), Vec<BlockKey>>,
    /// The blocks each scope makes.
    made_in: HashMap<ScopeId, Vec<BlockKey>>,
    /// What the blocks nested in each scope reach of its frame.
    reached: HashMap<ScopeId, Reached>,
    /// The mixtures that escaped, and so every block listed in them: each is
    /// followed once.
    followed: HashSet<usize>,
}

/// The registers of one scope's frame that the blocks nested in it read or write
/// by reference, by the instructions looked at so far, and what the other
/// registers may hold at those.
///
/// What lies past a callee sent after all may make a block that reaches a
/// register the instructions before it hold a block in, which a loop leads back
/// to. So a register is asked about once more when it enters `registers`, over
/// what was found in it before.
#[derive(Default)]
struct Reached {
    registers: HashSet<u16>,
    /// Whether a nested block was not snapshotted, which may reach any.
    any: bool,
    /// Each nested block read, by the number of steps it lies out.
    read: HashSet<(CodeId, u16)>,
    /// What each register not reached may hold at an instruction looked at, what
    /// it holds at several in a row once.
    holders: HashMap<u16, Vec<Held>>,
}

impl Reached {
    /// Notes that `register` may hold `held` at an instruction; whether a nested
    /// block reaches it.
    fn holds(&mut self, register: u16, held: Held) -> bool {
        if self.any || self.registers.contains(&register) {
            return true;
        }
        let holders = self.holders.entry(register).or_default();
        if holders.last() != Some(&held) {
            holders.push(held);
        }
        false
    }

    /// Has a nested block reach `register`; what was found in it before.
    fn reach(&mut self, register: u16) -> Vec<Held> {
        self.registers.insert(register);
        self.holders.remove(&register).unwrap_or_default()
    }

    /// Has nested blocks reach every register; what was found in them before.
    fn reach_any(&mut self) -> Vec<Held> {
        self.any = true;
        std::mem::take(&mut self.holders)
            .into_values()
            .flatten()
            .collect()
    }
}

struct Planner<'tree> {
    tree: &'tree SnapshotTree,
    limits: Limits,
    /// Whether the copy speculates: whether a type-case may trap.
    speculates: bool,
    speculation: Speculation,
    scopes: Vec<Scope<'tree>>,
    total: u32,
    queue: BinaryHeap<Candidate>,
    found: u64,
    decisions: HashMap<(ScopeId, u32), SiteDecision>,
    /// Every callee declined, by the scope whose send declined it: only
    /// those of scopes still live at the end are the plan's.
    declined: Vec<(ScopeId, Declined)>,
    /// What the registers that hold one thing or another may hold
    /// (`Held::Mixture`), by number.
    mixtures: Vec<Vec<Held>>,
    /// How many more holdings the plan may keep (`Limits::holdings`); `None`
    /// once a body's passed it.
    holdings_left: Option<u64>,
    /// The scopes inlined for the `value` sends of each block.
    running: HashMap<BlockKey, Vec<ScopeId>>,
    /// What `may_be_returned_from` found of each body it was asked about.
    returned_from: HashMap<CodeId, bool>,
    /// The copy's own instructions on one way to each loop a refused frame
    /// stood in (`way_to_reached_loops`), where the plan does not stop.
    to_reached_loops: HashSet<u32>,
    /// How many instructions, holdings, uses and scopes `decide_blocks` looked
    /// at.
    #[cfg(test)]
    looked_at: u64,
    /// The instructions of nested blocks read to find what those reach of a
    /// scope's frame and whether one returns from it.
    #[cfg(test)]
    walked: u64,
    /// `Holding::carried` of every scope.
    #[cfg(test)]
    carried: u64,
}

impl<'tree> Planner<'tree> {
    fn new(tree: &'tree SnapshotTree, limits: Limits, speculation: Speculation) -> Planner<'tree> {
        let root = &tree.root;
        let mut planner = Planner {
            tree,
            limits,
            speculates: speculation == Speculation::Traps,
            speculation,
            scopes: Vec::new(),
            total: weight_in(tree, root),
            queue: BinaryHeap::new(),
            found: 0,
            decisions: HashMap::new(),
            declined: Vec::new(),
            mixtures: Vec::new(),
            holdings_left: Some(limits.holdings),
            running: HashMap::new(),
            returned_from: HashMap::new(),
            to_reached_loops: way_to_reached_loops(root, speculation),
            #[cfg(test)]
            looked_at: 0,
            #[cfg(test)]
            walked: 0,
            #[cfg(test)]
            carried: 0,
        };
        planner.add_scope(
            ScopePlan {
                code_id: root.code_id,
                parent: None,
                offset: 0,
                receiver: tree.root_receiver.as_ref().map(|facts| facts.application),
                entered: tree.root_entered.as_ref().map(|facts| facts.application),
                own_slot_base: root
                    .customization
                    .map(|customization| customization.own_slot_base),
                level: None,
                block_of: None,
                block: None,
                eliminated_before: Vec::new(),
            },
            root,
            1.0,
            tree.root_entered
                .as_ref()
                .map(|facts| facts.applications.clone()),
            None,
            Holdings::new(),
        );
        planner
    }

    /// Takes every candidate it may, the most frequent first, until none is
    /// left or the holdings pass their limit.
    fn take_candidates(&mut self) {
        while self.holdings_left.is_some()
            && let Some(candidate) = self.queue.pop()
        {
            self.take(&candidate);
        }
    }

    /// What the registers of `snapshot`'s body, run by `scope`, may hold before
    /// each instruction, `entry` what they hold on entry (`Holding`). Nothing
    /// where that is more than is left to the plan, which is refused then.
    fn holdings_of(
        &mut self,
        snapshot: &Snapshot,
        scope: ScopeId,
        entry: Holdings,
    ) -> Vec<Holdings> {
        let mut holding = Holding {
            snapshot,
            scope,
            mixtures: &mut self.mixtures,
            mixed: HashMap::new(),
            listed: HashSet::new(),
            #[cfg(test)]
            carried: 0,
        };
        let found = self
            .holdings_left
            .and_then(|left| holding.before_each(entry, left));
        #[cfg(test)]
        {
            self.carried += holding.carried;
        }
        let kept: u64 = found.iter().flatten().map(|held| held.len() as u64).sum();
        self.holdings_left = self
            .holdings_left
            .filter(|_| found.is_some())
            .and_then(|left| left.checked_sub(kept));
        found.unwrap_or_else(|| vec![Holdings::new(); snapshot.instructions.len()])
    }

    /// The share of its budget the body `code_id` spent, at least
    /// `LEAST_BUDGET_SHARE`; a parked row ran its whole budget.
    fn budget_share(&self, code_id: CodeId) -> f64 {
        self.tree
            .budgets
            .get(&code_id)
            .map_or(LEAST_BUDGET_SHARE, |share| share.max(LEAST_BUDGET_SHARE))
    }

    /// Adds the scope `plan` and queues its sends as candidates.
    fn add_scope(
        &mut self,
        plan: ScopePlan,
        snapshot: &'tree Snapshot,
        frequency: f64,
        entered_chain: Option<Vec<ApplicationIndex>>,
        block: Option<BlockKey>,
        entry: Holdings,
    ) -> ScopeId {
        let id = ScopeId::of_index(self.scopes.len());
        let depth = plan
            .parent
            .map_or(0, |(parent, _)| self.scopes[parent.index()].depth + 1);
        let holdings = self.holdings_of(snapshot, id, entry);
        if let Some((parent, _)) = plan.parent {
            self.scopes[parent.index()].callees.push(id);
        }
        if let Some(block) = block {
            self.running.entry(block).or_default().push(id);
        }
        // Nothing is inlined in it yet, so that every send comes back.
        let ways = compiled_ways(snapshot, id != ScopeId::ROOT, self.speculation);
        let mut reached_by = vec![0_u32; ways.len()];
        let mut returns_built = 0;
        for (index, way) in ways.iter().enumerate() {
            if *way == CompiledWay::Runs {
                returns_built += usize::from(returns(&snapshot.instructions[index]));
                for next in self.ways_on(snapshot, id, index) {
                    reached_by[next] += 1;
                }
            }
        }
        let comes_back = returns_built > 0 || self.may_be_returned_from(snapshot);
        self.scopes.push(Scope {
            plan,
            snapshot,
            frequency,
            entered_chain,
            depth,
            callees: Vec::new(),
            block,
            holdings,
            loop_depths: loop_depths(&snapshot.instructions),
            ways,
            reached_by,
            stops_at: HashSet::new(),
            fallback: fallback_instructions(&snapshot.instructions),
            returns_built,
            comes_back,
            alive: true,
            weight: weight_in(self.tree, snapshot),
        });
        self.gather(id);
        id
    }

    /// Records that `scope`'s send at `program_counter` sends `callee`
    /// rather than inline it, for `reason`.
    fn decline(
        &mut self,
        scope: ScopeId,
        program_counter: u32,
        callee: Option<CodeId>,
        reason: InlineDecline,
    ) {
        let scope_code = self.scopes[scope.index()].plan.code_id;
        self.declined.push((
            scope,
            Declined {
                // Renumbered with the live scopes by `finish`.
                scope,
                scope_code,
                program_counter,
                callee,
                reason,
            },
        ));
    }

    fn push(&mut self, scope: ScopeId, program_counter: u32, callee: CodeId, kind: CandidateKind) {
        let owner = &self.scopes[scope.index()];
        let loops = owner.loop_depths[program_counter as usize];
        let frequency = owner.frequency
            * f64::from(LOOP_WEIGHT).powi(i32::try_from(loops).unwrap_or(i32::MAX))
            * self.budget_share(callee);
        let order = self.found;
        self.found += 1;
        self.queue.push(Candidate {
            frequency,
            order,
            scope,
            program_counter,
            kind,
        });
    }

    /// Whether a block `snapshot`'s body makes, at whatever depth, holds a `^`,
    /// which returns from its activation. Each block below is read once, and
    /// only for a body no return of which is built, once in a plan, however many
    /// of its sends the plan stops at and however often it is inlined.
    fn may_be_returned_from(&mut self, snapshot: &Snapshot) -> bool {
        if let Some(known) = self.returned_from.get(&snapshot.code_id) {
            return *known;
        }
        let found = self.holds_a_return(snapshot);
        self.returned_from.insert(snapshot.code_id, found);
        found
    }

    fn holds_a_return(&mut self, snapshot: &Snapshot) -> bool {
        let mut seen: HashSet<CodeId> = HashSet::new();
        let mut work = vec![snapshot];
        while let Some(body) = work.pop() {
            #[cfg(test)]
            {
                self.walked += body.instructions.len() as u64;
            }
            for instruction in &body.instructions {
                let SnapshotInstruction::MakeClosure { block, .. } = instruction else {
                    continue;
                };
                // One the tree does not hold may hold anything.
                let Some(block_body) = self.tree.blocks.get(block) else {
                    return true;
                };
                if (block_body.instructions.iter())
                    .any(|each| matches!(each, SnapshotInstruction::NonLocalReturn { .. }))
                {
                    return true;
                }
                if seen.insert(*block) {
                    work.push(block_body);
                }
            }
        }
        false
    }

    /// Whether every way of the send `key` is a callee inlined that never comes
    /// back, so that the graph builds nothing past it.
    fn never_left(&self, key: (ScopeId, u32)) -> bool {
        let comes_back = |arm: &Option<(DispatchId, ApplicationIndex, ArmPlan)>| {
            !matches!(arm, Some((_, _, ArmPlan::Inline { callee }))
                if !self.scopes[callee.index()].comes_back)
        };
        self.inlines_every_way(key)
            && match self.decisions.get(&key) {
                Some(SiteDecision::Unguarded(arm)) => !comes_back(arm),
                Some(SiteDecision::TypeCase { arms, .. }) => !arms.iter().any(comes_back),
                None => false,
            }
    }

    /// Where the graph goes on from the instruction at `index` of `snapshot`,
    /// run by `scope`, but for a jump back: a loop is entered at its head from
    /// before it, so that what no way from before it reaches is not reached. A
    /// body that enters one elsewhere has its head taken for reached for good,
    /// so that the plan looks at more than the graph builds, never at less.
    fn ways_on(
        &self,
        snapshot: &Snapshot,
        scope: ScopeId,
        index: usize,
    ) -> impl Iterator<Item = usize> + use<> {
        let end = snapshot.instructions.len();
        let (_, next) = way_at(snapshot, (index, scope != ScopeId::ROOT), self.speculation);
        next.into_iter()
            .filter(move |next| *next > index && *next < end)
    }

    /// Has the graph build nothing past the send at `site`, whose every way is
    /// a callee that never comes back: what no other way reaches is reached no
    /// more, and is answered.
    ///
    /// A way is taken from an instruction once in a plan, so that all of a
    /// scope's stops together look at each instruction once.
    fn leave_out(&mut self, (scope, site): (ScopeId, u32)) -> Vec<u32> {
        let snapshot = self.scopes[scope.index()].snapshot;
        let mut left_out = Vec::new();
        let mut work = vec![site as usize];
        while let Some(index) = work.pop() {
            for next in self.ways_on(snapshot, scope, index) {
                let owner = &mut self.scopes[scope.index()];
                owner.reached_by[next] -= 1;
                if owner.reached_by[next] > 0 {
                    continue;
                }
                #[cfg(test)]
                {
                    self.looked_at += 1;
                }
                left_out.push(program_counter_u32(next));
                let way = std::mem::replace(&mut owner.ways[next], CompiledWay::Unreached);
                // One that traps, or that does not come back itself, has no
                // way on.
                if way == CompiledWay::Runs {
                    owner.returns_built -= usize::from(returns(&snapshot.instructions[next]));
                    if !owner.stops_at.contains(&program_counter_u32(next)) {
                        work.push(next);
                    }
                }
            }
        }
        self.find_whether_it_comes_back(scope);
        left_out
    }

    /// Has the graph build again what lies past the send at `site`, which comes
    /// back now that its callee is not inlined: what is reached again is
    /// answered. The reverse of `leave_out`, and after every one of them.
    fn take_in(&mut self, (scope, site): (ScopeId, u32)) -> Vec<u32> {
        let snapshot = self.scopes[scope.index()].snapshot;
        let mut taken_in = Vec::new();
        let mut work = vec![site as usize];
        while let Some(index) = work.pop() {
            for next in self.ways_on(snapshot, scope, index) {
                let (way, _) = way_at(snapshot, (next, scope != ScopeId::ROOT), self.speculation);
                let owner = &mut self.scopes[scope.index()];
                owner.reached_by[next] += 1;
                if owner.reached_by[next] > 1 {
                    continue;
                }
                #[cfg(test)]
                {
                    self.looked_at += 1;
                }
                taken_in.push(program_counter_u32(next));
                owner.ways[next] = way;
                if way == CompiledWay::Runs {
                    owner.returns_built += usize::from(returns(&snapshot.instructions[next]));
                    work.push(next);
                }
            }
        }
        self.find_whether_it_comes_back(scope);
        taken_in
    }

    fn find_whether_it_comes_back(&mut self, scope: ScopeId) {
        let owner = &self.scopes[scope.index()];
        let (built, snapshot) = (owner.returns_built, owner.snapshot);
        let comes_back = built > 0 || self.may_be_returned_from(snapshot);
        self.scopes[scope.index()].comes_back = comes_back;
    }

    /// Stops the plan past the send `site`, whose callee it has inlined, where
    /// that never comes back on any way, and past the send of the scope it
    /// stands in, where that never does now, and so on outward: what was decided
    /// there is no decision, and what was inlined there is dropped, its room
    /// given back.
    ///
    /// Where that would leave out a loop a refused frame stood in, the callee
    /// is sent instead: the frame came past it, so that it came back.
    fn stop_past(&mut self, site: (ScopeId, u32)) {
        let mut next = Some(site);
        while let Some(site) = next.filter(|site| self.never_left(*site)) {
            let (scope, stop) = site;
            if scope == ScopeId::ROOT && self.to_reached_loops.contains(&stop) {
                let arms: &[_] = match self.decisions.get(&site) {
                    Some(SiteDecision::Unguarded(arm)) => std::slice::from_ref(arm),
                    Some(SiteDecision::TypeCase { arms, .. }) => arms,
                    None => &[],
                };
                let callees: Vec<ScopeId> = (arms.iter().flatten())
                    .filter_map(|(_, _, arm)| match arm {
                        ArmPlan::Inline { callee } => Some(*callee),
                        ArmPlan::Always(_) => None,
                    })
                    .collect();
                for callee in callees {
                    self.drop_scope(callee, InlineDecline::BeforeAReachedLoop, &mut Vec::new());
                }
                break;
            }
            // Stopped at already, before another candidate of the site or of
            // the callee was taken.
            if !self.scopes[scope.index()].stops_at.insert(stop) {
                break;
            }
            for program_counter in self.leave_out(site) {
                let arms = match self.decisions.remove(&(scope, program_counter)) {
                    Some(SiteDecision::Unguarded(arm)) => vec![arm],
                    Some(SiteDecision::TypeCase { arms, .. }) => arms,
                    None => continue,
                };
                for (_, _, arm) in arms.into_iter().flatten() {
                    if let ArmPlan::Inline { callee } = arm {
                        // Said only if the send is taken in again (`finish`).
                        let reason = InlineDecline::PastACalleeSentAfterAll;
                        let code = self.scopes[callee.index()].plan.code_id;
                        self.decline(scope, program_counter, Some(code), reason);
                        self.drop_with_callees(callee, &mut Vec::new());
                    }
                }
            }
            let owner = &self.scopes[scope.index()];
            next = owner.plan.parent.filter(|_| !owner.comes_back);
        }
    }

    /// Decides what it can of each send of `scope` that ran -- an arm
    /// always inlined, a callee never inlined -- and queues the rest. A
    /// send that ran may lie past one of the same body the feedback says
    /// never did, which ran unrecorded (`SiteFacts`): no way leads there, so a
    /// callee taken there would spend the compile's room on nothing, and a
    /// block's body be inlined whose `MakeClosure` the graph never makes.
    fn gather(&mut self, scope: ScopeId) {
        let tree = self.tree;
        let snapshot = self.scopes[scope.index()].snapshot;
        for (index, instruction) in snapshot.instructions.iter().enumerate() {
            let Some(send) = send_of(instruction) else {
                continue;
            };
            let Some(facts) = snapshot.sites.get(index).copied().flatten() else {
                continue;
            };
            if !facts.executed || self.scopes[scope.index()].ways[index] != CompiledWay::Runs {
                continue;
            }
            let program_counter = program_counter_u32(index);
            let candidates = tree.sites.get(&(snapshot.code_id, facts.site));
            let decision = match send.shape {
                SendShape::Public { receiver } => {
                    // The reference lowering's control flow is a
                    // `SendInlinable`, whose block's activation the
                    // interpreter does not count against the depth limit
                    // while every inlined scope is counted: its block is
                    // created and sent, as the oracle it is.
                    let inlinable =
                        matches!(instruction, SnapshotInstruction::SendInlinable { .. });
                    let block_value = if self.limits.inline_blocks && !inlinable {
                        self.block_value(scope, index, &send, receiver, candidates)
                    } else {
                        None
                    };
                    if let Some(decision) = block_value {
                        decision
                    } else {
                        self.type_case(scope, program_counter, candidates)
                    }
                }
                SendShape::Lexical { depth } => {
                    let private = candidates.is_some_and(|candidates| candidates.private);
                    let known = self.scopes[scope.index()].plan.receiver.is_some();
                    if private {
                        // The guard is N's: fixed by the scope's entered
                        // application only for N itself, at depth 0.
                        let fixed = depth == 0 && !snapshot.facts.declaration_code;
                        self.unguarded(scope, program_counter, candidates, |owner, arm| {
                            fixed && owner.plan.entered == Some(arm.application)
                        })
                    } else if depth == 0 && known {
                        // The guard is the receiver's, `self`'s, known.
                        self.unguarded(scope, program_counter, candidates, |owner, arm| {
                            owner.plan.receiver == Some(arm.application)
                        })
                    } else if depth == 0 {
                        // The guard is the receiver's, `self`'s: a
                        // type-case on it.
                        self.type_case(scope, program_counter, candidates)
                    } else {
                        // The receiver is the enclosing object at the
                        // send's depth, which only the send's own walk
                        // out finds: the graph tests no such receiver and
                        // sends the site (`build::Laying::lowered`), so
                        // the plan sends it too. Taken as a type-case, a
                        // block handed to it would count as reaching only
                        // inlined scopes and be eliminated, and the send
                        // the graph makes would read its register.
                        SiteDecision::Unguarded(None)
                    }
                }
                SendShape::Super => {
                    self.unguarded(scope, program_counter, candidates, |owner, arm| {
                        owner.entered_chain.as_ref().and_then(|chain| chain.get(1))
                            == Some(&arm.application)
                    })
                }
            };
            self.decisions.insert((scope, program_counter), decision);
        }
    }

    /// A `value`-family send whose receiver can only be one block of the
    /// compile: the block a candidate, the send taken without a test.
    fn block_value(
        &mut self,
        scope: ScopeId,
        index: usize,
        send: &Send<'_>,
        receiver: u16,
        candidates: Option<&super::tree::SiteCandidates>,
    ) -> Option<SiteDecision> {
        let arity = value_arity(send.selector)?;
        let owner = &self.scopes[scope.index()];
        // A register that holds nothing of the compile's on any way is
        // absent; one that may hold something else besides is no known
        // receiver.
        let Held::Block(block) = held_in(owner.holdings.get(index)?, receiver)? else {
            return None;
        };
        let (block_code, parameter_count) = self.made_block(block)?;
        let snapshot = self.tree.blocks.get(&block_code)?;
        if parameter_count != arity || usize::from(arity) != send.sources.len() {
            return None;
        }
        let (facts, _) = candidates?
            .arms
            .iter()
            .find(|(_, callee)| is_block_value(callee))?;
        self.push(
            scope,
            program_counter_u32(index),
            snapshot.code_id,
            CandidateKind::Block(block, facts.dispatch_id, facts.application),
        );
        Some(SiteDecision::Unguarded(None))
    }

    /// The code id and parameter count of the block `block` makes.
    fn made_block(&self, block: BlockKey) -> Option<(CodeId, u16)> {
        let (home, program_counter) = block;
        match self.scopes[home.index()]
            .snapshot
            .instructions
            .get(program_counter as usize)?
        {
            SnapshotInstruction::MakeClosure {
                block,
                parameter_count,
                ..
            } => Some((*block, *parameter_count)),
            _ => None,
        }
    }

    /// A public send's type-case, its arms always inlined decided and
    /// its method arms queued.
    fn type_case(
        &mut self,
        scope: ScopeId,
        program_counter: u32,
        candidates: Option<&'tree super::tree::SiteCandidates>,
    ) -> SiteDecision {
        let Some(candidates) = candidates.filter(|candidates| !candidates.megamorphic) else {
            return SiteDecision::TypeCase {
                arms: Vec::new(),
                complete: false,
            };
        };
        let mut arms = Vec::with_capacity(candidates.arms.len());
        for (position, (receiver, callee)) in candidates.arms.iter().enumerate() {
            arms.push(
                match self.classify_at((scope, program_counter), receiver, callee) {
                    Callee::Always(always) => Some((
                        receiver.dispatch_id,
                        receiver.application,
                        ArmPlan::Always(always),
                    )),
                    Callee::Method { snapshot, .. } => {
                        self.push(
                            scope,
                            program_counter,
                            snapshot.code_id,
                            CandidateKind::Arm(position),
                        );
                        None
                    }
                    Callee::Not(reason) => {
                        self.decline(scope, program_counter, callee_code(callee), reason);
                        None
                    }
                },
            );
        }
        SiteDecision::TypeCase {
            arms,
            complete: !candidates.arms.is_empty(),
        }
    }

    /// A `super` or lexical send whose guard the scope's known receiver
    /// fixes: the cached arm `fixed` picks -- the one whose guard is the
    /// class the lookup starts at there -- taken without a test, and the
    /// send sent where there is none.
    fn unguarded(
        &mut self,
        scope: ScopeId,
        program_counter: u32,
        candidates: Option<&'tree super::tree::SiteCandidates>,
        fixed: impl Fn(&Scope<'tree>, &ReceiverFacts) -> bool,
    ) -> SiteDecision {
        let owner = &self.scopes[scope.index()];
        let Some(candidates) = candidates.filter(|candidates| !candidates.megamorphic) else {
            return SiteDecision::Unguarded(None);
        };
        if owner.plan.receiver.is_none() {
            return SiteDecision::Unguarded(None);
        }
        let Some((position, (receiver, callee))) = candidates
            .arms
            .iter()
            .enumerate()
            .find(|(_, (receiver, _))| fixed(owner, receiver))
        else {
            return SiteDecision::Unguarded(None);
        };
        match self.classify_at((scope, program_counter), receiver, callee) {
            Callee::Always(always) => SiteDecision::Unguarded(Some((
                receiver.dispatch_id,
                receiver.application,
                ArmPlan::Always(always),
            ))),
            Callee::Method { snapshot, .. } => {
                self.push(
                    scope,
                    program_counter,
                    snapshot.code_id,
                    CandidateKind::Unguarded(position),
                );
                SiteDecision::Unguarded(None)
            }
            Callee::Not(reason) => {
                self.decline(scope, program_counter, callee_code(callee), reason);
                SiteDecision::Unguarded(None)
            }
        }
    }

    /// Takes `candidate` if its callee is under its limit, the compile
    /// under its own, its recursion under the limit and its frame under
    /// the register ceiling, and records why it does not otherwise
    /// (`decline`); a candidate whose arm or block the tree does not hold
    /// decides nothing.
    fn take(&mut self, candidate: &Candidate) {
        let tree = self.tree;
        let sender = &self.scopes[candidate.scope.index()];
        if !sender.alive {
            return;
        }
        let sender_snapshot: &'tree Snapshot = sender.snapshot;
        let sender_offset = sender.plan.offset;
        let index = candidate.program_counter as usize;
        let instruction = &sender_snapshot.instructions[index];
        let send = send_of(instruction).expect("internal: a candidate is a send");
        let block_arguments = send
            .sources
            .iter()
            .filter(|source| held_in(&sender.holdings[index], **source).is_some())
            .count();
        let bonus = self
            .limits
            .block_argument_bonus
            .saturating_mul(u32::try_from(block_arguments).unwrap_or(u32::MAX));
        let site = sender_snapshot.sites[index]
            .expect("internal: a candidate's send names its site")
            .site;
        let candidates = tree.sites.get(&(sender_snapshot.code_id, site));
        let (snapshot, limit, arm, scope_facts) = match candidate.kind {
            CandidateKind::Arm(position) | CandidateKind::Unguarded(position) => {
                let Some((receiver, callee)) =
                    candidates.and_then(|candidates| candidates.arms.get(position))
                else {
                    return;
                };
                let Callee::Method { snapshot, level } = classify(receiver, callee) else {
                    return;
                };
                let public = matches!(candidate.kind, CandidateKind::Arm(_));
                let facts = ScopeFacts {
                    receiver: if public {
                        Some(receiver.application)
                    } else {
                        sender.plan.receiver
                    },
                    entered_chain: receiver
                        .applications
                        .get(usize::from(level)..)
                        .map(<[_]>::to_vec),
                    own_slot_base: receiver.own_slot_bases.get(usize::from(level)).copied(),
                    level: Some(level),
                    block: None,
                };
                (
                    snapshot,
                    self.limits.method.saturating_add(bonus),
                    (receiver.dispatch_id, receiver.application),
                    facts,
                )
            }
            CandidateKind::Block(block, dispatch_id, application) => {
                let Some((block_code, _)) = self.made_block(block) else {
                    return;
                };
                let Some(snapshot) = tree.blocks.get(&block_code) else {
                    return;
                };
                let reason = if is_observed(snapshot) {
                    Some(InlineDecline::Observed)
                } else if self.reaches_past_the_compile(block, snapshot) {
                    Some(InlineDecline::ReachesPastTheCompile)
                } else {
                    None
                };
                if let Some(reason) = reason {
                    self.decline(
                        candidate.scope,
                        candidate.program_counter,
                        Some(block_code),
                        reason,
                    );
                    return;
                }
                let home = &self.scopes[block.0.index()];
                let facts = ScopeFacts {
                    receiver: home.plan.receiver,
                    entered_chain: home.entered_chain.clone(),
                    own_slot_base: home.plan.own_slot_base,
                    level: None,
                    block: Some(block),
                };
                (
                    snapshot,
                    self.limits.block.saturating_add(bonus),
                    (dispatch_id, application),
                    facts,
                )
            }
        };
        // The plan stops before it (`stop_past`).
        if self.scopes[candidate.scope.index()].ways[index] != CompiledWay::Runs {
            self.decline(
                candidate.scope,
                candidate.program_counter,
                Some(snapshot.code_id),
                InlineDecline::PastACalleeSentAfterAll,
            );
            return;
        }
        let callee_weight = weight_in(tree, snapshot);
        let offset = sender_offset
            .checked_add(send.argument_base)
            .filter(|offset| {
                usize::from(*offset) + snapshot.register_count() <= usize::from(u16::MAX)
            });
        let declined = if callee_weight > limit {
            Some(InlineDecline::OverWeight)
        } else if self.total.saturating_add(callee_weight) > self.limits.compile {
            Some(InlineDecline::OverCompileLimit)
        } else if self.recursion(candidate.scope, snapshot.code_id) > self.limits.recursion {
            Some(InlineDecline::OverRecursionLimit)
        } else if offset.is_none() {
            Some(InlineDecline::OutOfRegisters)
        } else {
            None
        };
        let offset = match (offset, declined) {
            (Some(offset), None) => offset,
            (_, Some(reason)) => {
                self.decline(
                    candidate.scope,
                    candidate.program_counter,
                    Some(snapshot.code_id),
                    reason,
                );
                return;
            }
            (None, None) => unreachable!("internal: a frame past the ceiling is declined"),
        };
        let entry = self.entry_of(candidate.scope, index, &send, snapshot, scope_facts.block);
        let frequency = candidate.frequency;
        self.total += callee_weight;
        let callee = self.add_scope(
            ScopePlan {
                code_id: snapshot.code_id,
                parent: Some((candidate.scope, candidate.program_counter)),
                offset,
                receiver: scope_facts.receiver,
                entered: scope_facts
                    .entered_chain
                    .as_ref()
                    .and_then(|chain| chain.first().copied()),
                own_slot_base: scope_facts.own_slot_base,
                level: scope_facts.level,
                block_of: scope_facts.block.map(|(home, _)| home),
                block: None,
                eliminated_before: Vec::new(),
            },
            snapshot,
            frequency,
            scope_facts.entered_chain,
            scope_facts.block,
            entry,
        );
        let arm = (arm.0, arm.1, ArmPlan::Inline { callee });
        let key = (candidate.scope, candidate.program_counter);
        match (self.decisions.get_mut(&key), candidate.kind) {
            (Some(SiteDecision::TypeCase { arms, .. }), CandidateKind::Arm(position)) => {
                arms[position] = Some(arm);
            }
            (
                Some(SiteDecision::Unguarded(slot)),
                CandidateKind::Unguarded(_) | CandidateKind::Block(..),
            ) => {
                *slot = Some(arm);
            }
            _ => unreachable!("internal: a candidate's site was decided as its kind"),
        }
        self.stop_past(key);
    }

    /// Whether the body of `block`, inlined at a `value` send, reaches a
    /// frame the compile does not lay out: an outer local past the
    /// outermost block scope of its chain of homes, or the home of a `^`
    /// -- its first home that is no block -- when that is the root and the
    /// root is a block's body, whose own home lies below the compile. An
    /// inlined block reaches its homes' registers as physical ones and
    /// returns from its home as a jump, which neither can be past the
    /// compile. Nothing else of a block keeps it out.
    fn reaches_past_the_compile(&self, block: BlockKey, snapshot: &Snapshot) -> bool {
        // The scope that is `depth` steps out from the block's own, as
        // `Heap::frame_outward` counts them: its home, then each home's
        // home while each is a block scope, no scope of a fallback
        // closure's body counted. At most as many as blocks nest.
        let past_stand_ins = |mut scope: ScopeId| {
            while self.scopes[scope.index()].snapshot.facts.stands_in {
                scope = self.scopes[scope.index()].block?.0;
            }
            Some(scope)
        };
        let home_at = |depth: u16| {
            let mut scope = past_stand_ins(block.0)?;
            for _ in 1..depth {
                scope = past_stand_ins(self.scopes[scope.index()].block?.0)?;
            }
            Some(scope)
        };
        snapshot
            .instructions
            .iter()
            .any(|instruction| match instruction {
                SnapshotInstruction::LoadOuterLocal { depth, .. }
                | SnapshotInstruction::StoreOuterLocal { depth, .. } => {
                    *depth > 0 && home_at(*depth).is_none()
                }
                SnapshotInstruction::NonLocalReturn { .. } => {
                    let mut home = block.0;
                    while let Some((outer, _)) = self.scopes[home.index()].block {
                        home = outer;
                    }
                    home == ScopeId::ROOT && self.tree.root.facts.kind == CodeKind::Block
                }
                _ => false,
            })
    }

    /// How many scopes from `scope` up to the root run the body `code_id`.
    fn recursion(&self, scope: ScopeId, code_id: CodeId) -> u32 {
        let mut count = 0;
        let mut next = Some(scope);
        while let Some(scope) = next {
            let owner = &self.scopes[scope.index()];
            if owner.plan.code_id == code_id {
                count += 1;
            }
            next = owner.plan.parent.map(|(parent, _)| parent);
        }
        count
    }

    /// What the callee's registers hold on entry: each parameter what
    /// its argument held at the send, and a block's copied values what
    /// their sources held where it was made.
    fn entry_of(
        &self,
        scope: ScopeId,
        index: usize,
        send: &Send<'_>,
        callee: &Snapshot,
        block: Option<BlockKey>,
    ) -> Holdings {
        let held = &self.scopes[scope.index()].holdings[index];
        let mut entry = Holdings::new();
        for (parameter, source) in (0_u16..).zip(send.sources) {
            if let Some(value) = held_in(held, *source) {
                hold(&mut entry, parameter, Some(value));
            }
        }
        if let Some((home, program_counter)) = block {
            let home = &self.scopes[home.index()];
            if let Some(SnapshotInstruction::MakeClosure { copied, .. }) =
                home.snapshot.instructions.get(program_counter as usize)
            {
                let made = &home.holdings[program_counter as usize];
                let start = callee.facts.argument_count + HEADER_REGISTERS;
                for (position, source) in (0_u16..).zip(copied) {
                    if let Some(value) = held_in(made, *source) {
                        hold(&mut entry, start + position, Some(value));
                    }
                }
            }
        }
        entry
    }

    /// The blocks the compile eliminates (the module's comment): every
    /// block of a live scope at first, then each that escapes taken out,
    /// with the scopes inlined for its `value` sends, until none does.
    /// A `MakeClosure` the graph does not build, or lowers as a trap
    /// (`build::compiled_ways`), makes no block of the compile, and one
    /// whose body the tree holds no snapshot of -- which an exit could not
    /// materialize -- is created.
    ///
    /// One pass over the instructions finds which escape whatever becomes of
    /// the others, and what each of the rest hangs on (`Uses`): the blocks it
    /// is copied into, and the sends whose callees it is handed to. What is
    /// dropped then asks about those alone, so that each instruction and each
    /// use is looked at once, however many blocks there are.
    ///
    /// An inlined scope that creates a block would leave optimized code at its
    /// `MakeClosure` every time it runs it, until optimized code creates blocks
    /// itself: once no more blocks escape, its send is sent instead, which runs
    /// the callee's own code, and the blocks it was handed may escape now. Not
    /// for a block made on a fast path's fallback -- a conditional's closure
    /// for a receiver that is no Boolean runs as rarely as such a receiver
    /// comes -- nor, where the copy speculates, for one made on a way whose
    /// send of it never ran, whose `MakeClosure` the graph lowers as a trap on
    /// that send's site (`build::guard_of`), nor past such a trap.
    fn decide_blocks(&mut self) -> BTreeSet<BlockKey> {
        let mut eliminated: BTreeSet<BlockKey> = BTreeSet::new();
        // Those a scope would create on a way that ran.
        let mut made_on_a_way_that_ran: HashSet<BlockKey> = HashSet::new();
        // The scopes that create one there.
        let mut creating: BTreeSet<ScopeId> = BTreeSet::new();
        for (index, scope) in self.scopes.iter().enumerate() {
            if !scope.alive {
                continue;
            }
            let id = ScopeId::of_index(index);
            let fallback = &scope.fallback;
            for (program_counter, instruction) in scope.snapshot.instructions.iter().enumerate() {
                let SnapshotInstruction::MakeClosure { block, .. } = instruction else {
                    continue;
                };
                if scope.ways[program_counter] != CompiledWay::Runs {
                    continue;
                }
                let key = (id, program_counter_u32(program_counter));
                if !fallback[program_counter] {
                    made_on_a_way_that_ran.insert(key);
                }
                if self.limits.inline_blocks && self.tree.blocks.contains_key(block) {
                    eliminated.insert(key);
                } else if !fallback[program_counter] {
                    creating.insert(id);
                }
            }
        }
        let mut uses = Uses::default();
        for block in &eliminated {
            uses.made_in.entry(block.0).or_default().push(*block);
        }
        let mut escaping = self.uses(&self.every_reached(), &eliminated, &mut uses);
        loop {
            let mut dropped = Vec::new();
            if escaping.is_empty() {
                creating.remove(&ScopeId::ROOT);
                for scope in std::mem::take(&mut creating) {
                    self.drop_scope(scope, InlineDecline::CreatesABlock, &mut dropped);
                }
                if dropped.is_empty() {
                    #[cfg(debug_assertions)]
                    self.check_that_none_escapes(&eliminated);
                    return eliminated;
                }
            }
            for block in &escaping {
                eliminated.remove(block);
                if made_on_a_way_that_ran.contains(block) {
                    creating.insert(block.0);
                }
                for scope in self.running.remove(block).unwrap_or_default() {
                    self.drop_scope(scope, InlineDecline::BlockEscapes, &mut dropped);
                }
            }
            escaping = self.escaping_with(&escaping, &dropped, &uses);
            let taken_in = self.senders_gone_on(&dropped);
            for (scope, taken_in) in &taken_in {
                if self.makes_a_block_at(*scope, taken_in) {
                    creating.insert(*scope);
                }
            }
            escaping.extend(self.uses(&taken_in, &eliminated, &mut uses));
            escaping.retain(|block| eliminated.contains(block));
        }
    }

    /// The instructions of each live scope the graph builds.
    fn every_reached(&self) -> BTreeMap<ScopeId, Vec<u32>> {
        (self.scopes.iter().enumerate())
            .filter(|(_, scope)| scope.alive)
            .map(|(index, scope)| {
                let reached = (0..)
                    .zip(&scope.ways)
                    .filter(|(_, way)| **way != CompiledWay::Unreached)
                    .map(|(program_counter, _)| program_counter);
                (ScopeId::of_index(index), reached.collect())
            })
            .collect()
    }

    /// Checks that nothing the graph builds lets one of `eliminated` escape,
    /// asked afresh of all of it once: `decide_blocks` looks at each instruction
    /// when the plan reaches it, and what it found there must hold for what the
    /// plan took in since.
    #[cfg(debug_assertions)]
    fn check_that_none_escapes(&mut self, eliminated: &BTreeSet<BlockKey>) {
        #[cfg(test)]
        let counted = (self.looked_at, self.walked);
        let escaping = self.uses(&self.every_reached(), eliminated, &mut Uses::default());
        #[cfg(test)]
        {
            (self.looked_at, self.walked) = counted;
        }
        assert!(
            escaping.is_empty(),
            "internal: the plan of {:?} eliminates blocks that escape: {escaping:?}",
            self.tree.root.code_id
        );
    }

    /// What the graph builds again of the live senders of the scopes `dropped`,
    /// where it ended at a send whose callee is sent now and comes back
    /// (`take_in`), and of those the senders themselves are inlined into, since
    /// they may come back now. Nothing is planned there, so that every send
    /// there is sent.
    fn senders_gone_on(&mut self, dropped: &[ScopeId]) -> BTreeMap<ScopeId, Vec<u32>> {
        let mut gone_on: BTreeMap<ScopeId, Vec<u32>> = BTreeMap::new();
        for scope in dropped {
            let callee = &self.scopes[scope.index()];
            let mut ended = callee.plan.parent.filter(|_| !callee.comes_back);
            while let Some(site) = ended {
                let (sender, program_counter) = site;
                if !self.scopes[sender.index()].alive
                    || !self.scopes[sender.index()]
                        .stops_at
                        .remove(&program_counter)
                {
                    break;
                }
                let came_back = self.scopes[sender.index()].comes_back;
                let taken_in = self.take_in(site);
                gone_on.entry(sender).or_default().extend(taken_in);
                let owner = &self.scopes[sender.index()];
                ended = owner.plan.parent.filter(|_| !came_back && owner.comes_back);
            }
        }
        gone_on
    }

    /// Whether `scope` makes a block at one of `program_counters`, which the
    /// plan had left out and so eliminates none of, on a way that ran.
    fn makes_a_block_at(&self, scope: ScopeId, program_counters: &[u32]) -> bool {
        let owner = &self.scopes[scope.index()];
        program_counters.iter().any(|program_counter| {
            let index = *program_counter as usize;
            matches!(
                owner.snapshot.instructions[index],
                SnapshotInstruction::MakeClosure { .. }
            ) && owner.ways[index] == CompiledWay::Runs
                && !owner.fallback[index]
        })
    }

    /// The blocks that escape, or were made in a scope dropped, now that the
    /// blocks `escaped` are created and the scopes `dropped` are sent, by what
    /// they hang on (`uses`).
    fn escaping_with(
        &mut self,
        escaped: &BTreeSet<BlockKey>,
        dropped: &[ScopeId],
        uses: &Uses,
    ) -> BTreeSet<BlockKey> {
        let mut found: Vec<&Vec<BlockKey>> = Vec::new();
        for block in escaped {
            if self.scopes[block.0.index()].alive {
                found.extend(uses.copied_into.get(block));
            }
        }
        for scope in dropped {
            found.extend(uses.made_in.get(scope));
            let site = self.scopes[scope.index()]
                .plan
                .parent
                .expect("internal: only an inlined scope is dropped");
            if self.scopes[site.0.index()].alive {
                found.extend(uses.handed_at.get(&site));
            }
        }
        #[cfg(test)]
        {
            let looked_at: usize = found.iter().map(|blocks| blocks.len()).sum();
            self.looked_at += (escaped.len() + dropped.len() + looked_at) as u64;
        }
        found.into_iter().flatten().copied().collect()
    }

    /// Drops `scope`, declined at its send for `reason`, so that the trace says
    /// why a callee taken is sent after all, and every scope below it, which
    /// lies in no scope of the copy; each such send is sent instead. Nothing
    /// for one dropped already. `dropped` is given each.
    fn drop_scope(&mut self, scope: ScopeId, reason: InlineDecline, dropped: &mut Vec<ScopeId>) {
        let owner = &self.scopes[scope.index()];
        if !owner.alive {
            return;
        }
        let callee = owner.plan.code_id;
        if let Some((sender, program_counter)) = owner.plan.parent {
            self.decline(sender, program_counter, Some(callee), reason);
        }
        self.drop_with_callees(scope, dropped);
    }

    /// Drops `scope` and every scope below it (`drop_scope`).
    fn drop_with_callees(&mut self, scope: ScopeId, dropped: &mut Vec<ScopeId>) {
        let mut work = vec![scope];
        while let Some(scope) = work.pop() {
            let owner = &mut self.scopes[scope.index()];
            if !std::mem::replace(&mut owner.alive, false) {
                continue;
            }
            self.total = self.total.saturating_sub(owner.weight);
            work.extend(&owner.callees);
            if let Some(site) = owner.plan.parent
                && let Some(SiteDecision::Unguarded(slot)) = self.decisions.get_mut(&site)
            {
                *slot = None;
            }
            dropped.push(scope);
        }
    }

    /// Adds to `reached` the registers of a frame running `scope`'s body that
    /// the blocks it makes at `program_counters`, and those nested in them, read
    /// or write by reference (`LoadOuterLocal`, `StoreOuterLocal`), and answers
    /// what was found in those registers before. A block the scope makes
    /// only on a way that ends in a trap, or at the trap -- a conditional's
    /// closure for a receiver that is no Boolean, where none ever came --
    /// is made by no code of the compile: the trap's exit hands the frame
    /// to the interpreter, the blocks it holds materialized, before it.
    ///
    /// No block reaches a register of a fallback closure's body, and none
    /// counts such a body on its way out (`Heap::frame_outward`). Each
    /// block is read once for each number of steps it lies out from
    /// `scope`, however many bodies make it, so all walks of a scope together
    /// are bounded by the blocks below it times how deep they nest.
    fn reach_further(
        &self,
        scope: &Scope<'tree>,
        program_counters: &[u32],
        reached: &mut Reached,
        #[cfg(test)] walked: &mut u64,
    ) -> Vec<Held> {
        if scope.snapshot.facts.stands_in || reached.any {
            return Vec::new();
        }
        let mut work: Vec<(CodeId, u16)> = (program_counters.iter())
            .filter(|program_counter| scope.ways[**program_counter as usize] == CompiledWay::Runs)
            .filter_map(|program_counter| {
                match &scope.snapshot.instructions[*program_counter as usize] {
                    SnapshotInstruction::MakeClosure { block, .. } => Some((*block, 1)),
                    _ => None,
                }
            })
            .collect();
        let mut found = Vec::new();
        while let Some((block, depth)) = work.pop() {
            if !reached.read.insert((block, depth)) {
                continue;
            }
            let Some(body) = self.tree.blocks.get(&block) else {
                found.extend(reached.reach_any());
                return found;
            };
            #[cfg(test)]
            {
                *walked += body.instructions.len() as u64;
            }
            for instruction in &body.instructions {
                match instruction {
                    SnapshotInstruction::LoadOuterLocal {
                        depth: reach,
                        index,
                        ..
                    }
                    | SnapshotInstruction::StoreOuterLocal {
                        depth: reach,
                        index,
                        ..
                    } if *reach == depth => found.extend(reached.reach(*index)),
                    SnapshotInstruction::MakeClosure { block, .. } => {
                        work.push((*block, depth + u16::from(!body.facts.stands_in)));
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// Which of `eliminated` escape by what the instructions `looked` at do
    /// though every other is eliminated and every live scope is inlined, and,
    /// added to `uses`, what the rest hang on. A way that ends in a
    /// trap lets nothing escape (`build::compiled_ways`): at the trap the block
    /// is where an exit finds it on every way there, so the exit materializes
    /// it and the interpreter runs the instruction with it -- C2 reallocates an
    /// object that escapes only through an uncommon trap the same way -- and
    /// nothing past the trap is built.
    ///
    /// One look at each instruction and at each register that holds a block
    /// before it. What those looked at before hold is asked again only for a
    /// register the blocks nested in the scope reach now (`Reached`).
    fn uses(
        &mut self,
        looked: &BTreeMap<ScopeId, Vec<u32>>,
        eliminated: &BTreeSet<BlockKey>,
        uses: &mut Uses,
    ) -> BTreeSet<BlockKey> {
        let mut escaping: Vec<Held> = Vec::new();
        #[cfg(test)]
        let (mut looked_at, mut walked) = (0_u64, 0_u64);
        for (id, program_counters) in looked {
            let id = *id;
            let scope = &self.scopes[id.index()];
            let reached = uses.reached.entry(id).or_default();
            escaping.extend(self.reach_further(
                scope,
                program_counters,
                reached,
                #[cfg(test)]
                &mut walked,
            ));
            for program_counter in program_counters {
                let program_counter = *program_counter as usize;
                let instruction = &scope.snapshot.instructions[program_counter];
                let way = scope.ways[program_counter];
                let held = &scope.holdings[program_counter];
                #[cfg(test)]
                {
                    looked_at += 1 + held.len() as u64;
                }
                for (register, value) in held {
                    // Held on one way and not on another, the block would be
                    // where an exit finds it only on some ways there: its
                    // register's word, which the exit leaves to the frame, is
                    // the interpreter's on every one.
                    let is_mixed = matches!(value, Held::Mixture(_))
                        && !dead_at(scope.snapshot, program_counter, *register);
                    let is_reached = reached.holds(*register, *value);
                    if is_mixed || is_reached {
                        escaping.push(*value);
                    }
                }
                if way == CompiledWay::Traps {
                    continue;
                }
                let key = (id, program_counter_u32(program_counter));
                for (register, used) in uses_of(instruction) {
                    // A mixture an instruction reads is needed there, and
                    // escapes above.
                    let Some(Held::Block(block)) = held_in(held, register) else {
                        continue;
                    };
                    match used {
                        Use::Move => {}
                        Use::Copied if eliminated.contains(&key) => {
                            uses.copied_into.entry(key).or_default().push(block);
                        }
                        Use::Receiver
                            if matches!(
                                self.decisions.get(&key),
                                Some(SiteDecision::Unguarded(Some((_, _, ArmPlan::Inline { callee }))))
                                    if self.scopes[callee.index()].block == Some(block)
                            ) =>
                        {
                            uses.handed_at.entry(key).or_default().push(block);
                        }
                        Use::Argument(_) if self.inlines_every_way(key) => {
                            uses.handed_at.entry(key).or_default().push(block);
                        }
                        Use::Copied | Use::Receiver | Use::Argument(_) | Use::Other => {
                            escaping.push(Held::Block(block));
                        }
                    }
                }
            }
        }
        #[cfg(test)]
        {
            self.looked_at += looked_at;
            self.walked += walked;
        }
        // Whatever may be in a mixture that escapes does.
        let mut found = BTreeSet::new();
        while let Some(held) = escaping.pop() {
            match held {
                Held::Block(block) => {
                    if eliminated.contains(&block) {
                        found.insert(block);
                    }
                }
                Held::Mixture(mixture) => {
                    if uses.followed.insert(mixture) {
                        escaping.extend(&self.mixtures[mixture]);
                    }
                }
            }
        }
        found
    }

    /// Whether every way through the site `key` inlines its callee: all
    /// its arms inlined scopes, and nothing falling through to a send.
    fn inlines_every_way(&self, key: (ScopeId, u32)) -> bool {
        let inline = |arm: &Option<(DispatchId, ApplicationIndex, ArmPlan)>| matches!(arm, Some((_, _, ArmPlan::Inline { callee })) if self.scopes[callee.index()].alive);
        match self.decisions.get(&key) {
            Some(SiteDecision::Unguarded(arm)) => inline(arm),
            Some(SiteDecision::TypeCase { arms, complete }) => {
                *complete && !arms.is_empty() && arms.iter().all(inline) && !self.trapped(key)
            }
            None => false,
        }
    }

    /// `classify` at the site `key`: `Array new:`'s row is not expressed
    /// at a site whose declined bit is set, where a cold path saw the send
    /// take a case the inlined allocation does not take (`SiteFacts`) --
    /// the node would trap on what the program already did there -- so
    /// that the site is sent, and the plan says so.
    fn classify_at(
        &self,
        (scope, program_counter): (ScopeId, u32),
        receiver: &ReceiverFacts,
        callee: &'tree CalleeFacts,
    ) -> Callee<'tree> {
        match classify(receiver, callee) {
            Callee::Always(AlwaysInlined::Primitive(Primitive::Collection(
                CollectionPrimitive::Allocate,
            ))) if self.scopes[scope.index()]
                .snapshot
                .sites
                .get(program_counter as usize)
                .copied()
                .flatten()
                .is_none_or(|facts| facts.declined) =>
            {
                Callee::Not(InlineDecline::NotExpressed)
            }
            classified => classified,
        }
    }

    /// Whether the site `key` may not trap: the copy speculates nothing,
    /// or the site's speculation trapped before.
    fn trapped(&self, (scope, program_counter): (ScopeId, u32)) -> bool {
        !self.speculates
            || self.scopes[scope.index()]
                .snapshot
                .sites
                .get(program_counter as usize)
                .copied()
                .flatten()
                .is_none_or(|facts| facts.trapped)
    }

    /// The plan: the live scopes renumbered in order, their sites and
    /// blocks.
    fn finish(self, eliminated: &BTreeSet<BlockKey>) -> InliningPlan {
        let mut renumbered: Vec<Option<ScopeId>> = vec![None; self.scopes.len()];
        let mut next = 0_usize;
        for (index, scope) in self.scopes.iter().enumerate() {
            if scope.alive {
                renumbered[index] = Some(ScopeId::of_index(next));
                next += 1;
            }
        }
        let map = |scope: ScopeId| {
            renumbered[scope.index()].expect("internal: a live scope's relatives live")
        };
        let declined = self
            .declined
            .iter()
            .filter(|(scope, declined)| {
                let owner = &self.scopes[scope.index()];
                owner.alive && owner.ways[declined.program_counter as usize] == CompiledWay::Runs
            })
            .map(|(scope, declined)| Declined {
                scope: map(*scope),
                ..*declined
            })
            .collect();
        let mut scopes = Vec::with_capacity(next);
        let mut blocks = HashMap::new();
        let mut ids: HashMap<BlockKey, EliminatedId> = HashMap::new();
        let mut eliminated_count = 0_u32;
        let (mut deepest_chain, mut deepest_extent) = (0_u16, 0_u32);
        for (index, scope) in self.scopes.iter().enumerate() {
            if !scope.alive {
                continue;
            }
            let id = ScopeId::of_index(index);
            let mut plan = scope.plan.clone();
            plan.parent = plan
                .parent
                .map(|(parent, program_counter)| (map(parent), program_counter));
            plan.block_of = plan.block_of.map(map);
            deepest_chain = deepest_chain.max(scope.depth);
            deepest_extent = deepest_extent.max(
                u32::from(plan.offset)
                    + u32::try_from(scope.snapshot.register_count()).unwrap_or(u32::MAX),
            );
            for (program_counter, instruction) in scope.snapshot.instructions.iter().enumerate() {
                if matches!(instruction, SnapshotInstruction::MakeClosure { .. }) {
                    let program_counter = program_counter_u32(program_counter);
                    let decision = if eliminated.contains(&(id, program_counter)) {
                        let eliminated_id = EliminatedId(eliminated_count);
                        eliminated_count += 1;
                        ids.insert((id, program_counter), eliminated_id);
                        BlockPlan::Eliminated(eliminated_id)
                    } else {
                        BlockPlan::Created
                    };
                    blocks.insert((map(id), program_counter), decision);
                }
            }
            scopes.push(plan);
        }
        // Where each eliminated block is held, once every block has its
        // id: a scope holds those of its senders and homes besides its own.
        for (plan, scope) in scopes
            .iter_mut()
            .zip(self.scopes.iter().filter(|scope| scope.alive))
        {
            plan.block = scope.block.and_then(|block| ids.get(&block).copied());
            plan.eliminated_before = scope
                .holdings
                .iter()
                .map(|held| {
                    let blocks: Vec<(u16, EliminatedId)> = (held.iter())
                        .filter_map(|(register, value)| match value {
                            Held::Block(block) => ids.get(block).map(|id| (*register, *id)),
                            Held::Mixture(_) => None,
                        })
                        .collect();
                    debug_assert!(
                        blocks.is_sorted_by(|(one, _), (next, _)| one < next),
                        "internal: the registers that hold a block ascend, each once"
                    );
                    blocks
                })
                .collect();
        }
        let mut sites = HashMap::new();
        for ((scope, program_counter), decision) in &self.decisions {
            let Some(renumbered_scope) = renumbered[scope.index()] else {
                continue;
            };
            let live = |arm: &Option<(DispatchId, ApplicationIndex, ArmPlan)>| match arm {
                Some((dispatch_id, application, ArmPlan::Inline { callee })) => renumbered
                    [callee.index()]
                .map(|callee| (*dispatch_id, *application, ArmPlan::Inline { callee })),
                Some((dispatch_id, application, ArmPlan::Always(always))) => {
                    Some((*dispatch_id, *application, ArmPlan::Always(*always)))
                }
                None => None,
            };
            let site = match decision {
                SiteDecision::Unguarded(arm) => match live(arm) {
                    Some(arm) => SitePlan {
                        arms: vec![arm],
                        fall_through: FallThrough::Unguarded,
                    },
                    None => SitePlan {
                        arms: Vec::new(),
                        fall_through: FallThrough::Send,
                    },
                },
                SiteDecision::TypeCase { arms, complete } => {
                    let taken: Vec<_> = arms.iter().filter_map(live).collect();
                    let every_type = *complete && !taken.is_empty() && taken.len() == arms.len();
                    SitePlan {
                        fall_through: if every_type && !self.trapped((*scope, *program_counter)) {
                            FallThrough::Trap
                        } else {
                            FallThrough::Send
                        },
                        arms: taken,
                    }
                }
            };
            sites.insert((renumbered_scope, *program_counter), site);
        }
        InliningPlan {
            scopes,
            sites,
            blocks,
            deepest_chain,
            deepest_extent,
            #[cfg(test)]
            split_limit: SPLITS_UP_TO.get().unwrap_or(self.limits.split),
            #[cfg(not(test))]
            split_limit: self.limits.split,
            declined,
        }
    }
}

/// The share of the plain budget, `plain` -- `OPTIMIZATION_BUDGET`, or a
/// test's own -- that a row holding `remaining` spent since it was armed
/// with `armed`, at most 1: the instructions the body ran, in the same
/// units for every body, whether its row waits the plain budget or a
/// retired copy's longer wait (decision 7). A parked row, `i64::MAX`, ran
/// its whole budget and waits for its compile, and under a plain budget
/// of 0 -- `OPTIMIZE_EARLY`'s -- every spend runs it out.
#[expect(
    clippy::cast_precision_loss,
    reason = "a budget's waits need far fewer than 53 bits"
)]
pub(crate) fn budget_share(remaining: i64, armed: i64, plain: i64) -> f64 {
    if remaining == i64::MAX || plain <= 0 {
        return 1.0;
    }
    let spent = armed.saturating_sub(remaining).max(0);
    (spent as f64 / plain as f64).min(1.0)
}

/// What a scope about to be added knows of its receiver and level.
struct ScopeFacts {
    receiver: Option<ApplicationIndex>,
    entered_chain: Option<Vec<ApplicationIndex>>,
    own_slot_base: Option<u32>,
    level: Option<u16>,
    block: Option<BlockKey>,
}

#[cfg(test)]
mod tests {
    use crate::StressMode;
    use indoc::{formatdoc, indoc};

    use super::{
        ArmPlan, BLOCK_ARGUMENT_BONUS, BlockPlan, Declined, EliminatedId, FallThrough,
        InlineDecline, InliningPlan, Limits, METHOD_LIMIT, ScopeId, weight, weight_in,
    };
    use crate::heap::CodeId;
    use crate::interpreter::inline_cache::MethodSide;
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::snapshot::{Snapshot, SnapshotInstruction};
    use crate::jit::optimizing::tree::{CalleeFacts, SnapshotTree};
    use crate::{HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol};

    /// Every leaf the plan inlines for a receiver is one the graph
    /// expresses as a node: two tables, `expressed` and
    /// `build::expressed_primitive`, which a row added to one alone would
    /// set apart -- the plan inlining a leaf the graph then sends, its
    /// scope counted and traced as inlined though the copy sends it.
    #[test]
    fn every_leaf_the_plan_inlines_the_graph_expresses() {
        for row in crate::builtins::primitive::MIRROR {
            for (small_integer, constant) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                let receiver = crate::jit::optimizing::tree::ReceiverFacts {
                    small_integer,
                    constant,
                    ..crate::jit::optimizing::test_receiver(0, 0, 0)
                };
                if super::expressed(row.primitive, &receiver) {
                    assert!(
                        crate::jit::optimizing::build::expresses_primitive(
                            row.primitive,
                            row.leaf_arity()
                        ),
                        "`{}` is inlined by the plan but sent by the graph",
                        row.selector
                    );
                }
            }
        }
    }

    /// The plan of `tree` with blocks inlined, which most of these tests
    /// are about.
    fn plan(tree: &SnapshotTree, speculation: Speculation) -> InliningPlan {
        super::plan_with(tree, &Limits::WITH_BLOCKS, speculation)
    }

    /// `super::plan_with` with blocks inlined.
    fn plan_with(tree: &SnapshotTree, limits: &Limits, speculation: Speculation) -> InliningPlan {
        super::plan_with(
            tree,
            &Limits {
                inline_blocks: true,
                ..*limits
            },
            speculation,
        )
    }

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    /// `source` loaded and its `run` sent once, so that the caches hold
    /// the feedback of one run.
    fn run(source: &str) -> (Interpreter, Root) {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(module, source.into(), SourceOrigin::File("plan.ns".into()))
            .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        // The run's feedback is what the plan reads: the stress mode
        // `CLEAR_CACHES` would vacate it at the run's safepoints.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::ClearCaches, false);
        // A body the stress mode `PATCH_STATEMENTS` patched is neither
        // optimized nor inlined, and its baseline code exits at every
        // statement.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::PatchStatements, false);
        // The stress modes that optimize a body at its first spend compile it
        // before its sites ran: a site such a copy trapped at is sent from then
        // on, though the program never got past it.
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        (interpreter, class)
    }

    /// The tree of `selector`'s body on `class`'s instance side, taken
    /// under `limits`.
    fn tree_of(
        interpreter: &mut Interpreter,
        class: &Root,
        selector: &str,
        limits: &Limits,
    ) -> SnapshotTree {
        interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            SnapshotTree::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                limits,
            )
            .expect("a compiled body is snapshotted")
        })
    }

    /// The code id of `selector`'s body on `class`'s instance side.
    fn code_id_of(interpreter: &mut Interpreter, class: &Root, selector: &str) -> CodeId {
        interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            mutator.heap.code_id(&code)
        })
    }

    /// The selector of the send `instruction` is, if it is one.
    fn selector_of(instruction: &SnapshotInstruction) -> Option<Symbol> {
        match instruction {
            SnapshotInstruction::SendPublic { selector, .. }
            | SnapshotInstruction::SendLexical { selector, .. }
            | SnapshotInstruction::SendSuper { selector, .. }
            | SnapshotInstruction::SendInlinable { selector, .. } => Some(*selector),
            _ => None,
        }
    }

    /// The program counters of `snapshot`'s sends of `selector`, in order.
    fn sends_of(snapshot: &Snapshot, selector: &str) -> Vec<u32> {
        snapshot
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| selector_of(instruction) == Some(Symbol::intern(selector)))
            .map(|(index, _)| u32::try_from(index).expect("a small body"))
            .collect()
    }

    /// The one send of `selector` in `snapshot`.
    fn send_of(snapshot: &Snapshot, selector: &str) -> u32 {
        let [program_counter] = sends_of(snapshot, selector)[..] else {
            panic!("one send of {selector}: {:#?}", snapshot.instructions);
        };
        program_counter
    }

    /// The program counters of `snapshot`'s `MakeClosure`s, in order.
    fn closures_of(snapshot: &Snapshot) -> Vec<u32> {
        snapshot
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| {
                matches!(instruction, SnapshotInstruction::MakeClosure { .. })
            })
            .map(|(index, _)| u32::try_from(index).expect("a small body"))
            .collect()
    }

    /// The program counter of `snapshot`'s one `MakeClosure`.
    fn closure_of(snapshot: &Snapshot) -> u32 {
        let [closure] = closures_of(snapshot)[..] else {
            panic!("one closure: {:#?}", snapshot.instructions);
        };
        closure
    }

    /// The scope inlined at `scope`'s send at `program_counter`, from a
    /// site whose one arm inlines it.
    fn inlined_at(plan: &InliningPlan, scope: ScopeId, program_counter: u32) -> ScopeId {
        let site = &plan.sites[&(scope, program_counter)];
        let [(_, _, ArmPlan::Inline { callee })] = site.arms[..] else {
            panic!("one inlined arm at {scope:?}, {program_counter}: {site:?}");
        };
        callee
    }

    /// The argument base of `snapshot`'s send at `program_counter`.
    fn argument_base_of(snapshot: &Snapshot, program_counter: u32) -> u16 {
        snapshot.instructions[program_counter as usize]
            .argument_slots()
            .expect("a send")
            .0
    }

    /// The scope `id` names.
    fn scope(plan: &InliningPlan, id: ScopeId) -> &super::ScopePlan {
        &plan.scopes[id.0 as usize]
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
    fn a_small_monomorphic_callee_is_inlined() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "helper:");
        assert_eq!(plan.scopes.len(), 2);
        assert_eq!(inlined_at(&plan, ScopeId::ROOT, send), ScopeId(1));
        let site = &plan.sites[&(ScopeId::ROOT, send)];
        assert_eq!(
            site.fall_through,
            FallThrough::Trap,
            "a site that never trapped, its one type inlined, traps for any other"
        );
        let callee = scope(&plan, ScopeId(1));
        assert_eq!(
            callee.code_id,
            code_id_of(&mut interpreter, &class, "helper:")
        );
        assert_eq!(callee.parent, Some((ScopeId::ROOT, send)));
        assert_eq!(callee.receiver, Some(site.arms[0].1));
        assert_eq!(
            callee.entered, callee.receiver,
            "the receiver's own class defines it"
        );
        assert_eq!(callee.level, Some(0));
        assert_eq!(callee.block_of, None);
        assert_eq!(plan.deepest_chain, 1);
    }

    #[test]
    fn an_inlined_scope_lies_on_its_sender_s_argument_slots() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "helper:");
        let root_send_argument_base = argument_base_of(&tree.root, send);
        assert_eq!(plan.scopes[1].offset, root_send_argument_base);
        // Machine code's send lays the callee's frame on the same slots:
        // its register 0 at the argument base.
        #[cfg(ns_jit)]
        {
            let slots = crate::jit::sends::call_slots_of(
                &tree.root.facts,
                &tree.root.instructions[send as usize],
            )
            .expect("a send lays its callee on slots");
            assert_eq!(plan.scopes[1].offset, slots.argument_base);
        }
        let callee = tree
            .snapshot_of(plan.scopes[1].code_id)
            .expect("its snapshot");
        assert!(
            plan.deepest_extent
                >= u32::from(root_send_argument_base)
                    + u32::try_from(callee.register_count()).expect("a small frame")
        );
    }

    const HEAVY: &str = indoc! {"
        class Heavy = () (
          public tick = (
            ^0
          )
          public heavy: number = (
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            ^number
          )
          public run = (
            ^self heavy: 3
          )
        )
    "};

    #[test]
    fn a_callee_over_its_limit_is_sent() {
        let (mut interpreter, class) = run(HEAVY);
        let callee = tree_of(&mut interpreter, &class, "heavy:", &Limits::STANDARD);
        assert!(weight_in(&callee, &callee.root) > METHOD_LIMIT);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let site = &plan.sites[&(ScopeId::ROOT, send_of(&tree.root, "heavy:"))];
        assert!(site.arms.is_empty(), "{site:?}");
        assert_eq!(site.fall_through, FallThrough::Send);
        assert_eq!(plan.scopes.len(), 1);
    }

    /// The plan says why it sent a callee it could have inlined: under a
    /// method limit `helper:` is over, its one send is declined for its
    /// weight, the callee named.
    #[test]
    fn an_overweight_callee_is_declined_with_its_reason() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let light = Limits {
            method: 1,
            ..Limits::STANDARD
        };
        let plan = plan_with(&tree, &light, Speculation::Traps);
        let send = send_of(&tree.root, "helper:");
        assert_eq!(plan.scopes.len(), 1);
        assert_eq!(
            plan.declined,
            [Declined {
                scope: ScopeId::ROOT,
                scope_code: tree.root.code_id,
                program_counter: send,
                callee: Some(code_id_of(&mut interpreter, &class, "helper:")),
                reason: InlineDecline::OverWeight,
            }]
        );
    }

    /// The send `count:` makes of itself is inlined once, and declined in
    /// the scope inlined there for the recursion limit.
    #[test]
    fn a_recursion_past_the_limit_is_declined() {
        let (mut interpreter, class) = run(RECURSION);
        let tree = tree_of(&mut interpreter, &class, "count:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "count:");
        let inlined = plan
            .scopes
            .iter()
            .position(|scope| scope.parent == Some((ScopeId::ROOT, send)))
            .map(ScopeId::of_index)
            .expect("the send inlined once");
        assert!(
            plan.declined.contains(&Declined {
                scope: inlined,
                scope_code: tree.root.code_id,
                program_counter: send,
                callee: Some(tree.root.code_id),
                reason: InlineDecline::OverRecursionLimit,
            }),
            "{:?}",
            plan.declined
        );
    }

    /// `remember:` hands a block to `keep:`, which stores it: the block
    /// escapes, and `remember:` would create it; `twice:` makes none.
    const CREATING: &str = indoc! {"
        class Creating = (
          | stored |
        ) (
          public keep: action = (
            stored:: action.
            ^0
          )
          public remember: number = (
            self keep: [number].
            ^number
          )
          public twice: number = (
            ^number + number
          )
          public run = (
            ^(self remember: 3) + (self twice: 4)
          )
        )
    "};

    /// A callee whose scope would create a block -- which leaves optimized
    /// code at its `MakeClosure` every time it runs it -- is sent, while a
    /// callee beside it that makes none is inlined.
    #[test]
    fn a_callee_that_would_create_a_block_is_sent() {
        let (mut interpreter, class) = run(CREATING);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let remember = &plan.sites[&(ScopeId::ROOT, send_of(&tree.root, "remember:"))];
        assert!(remember.arms.is_empty(), "{remember:?}");
        assert_eq!(remember.fall_through, FallThrough::Send);
        let twice = &plan.sites[&(ScopeId::ROOT, send_of(&tree.root, "twice:"))];
        assert_eq!(twice.arms.len(), 1, "{twice:?}");
        assert_eq!(plan.scopes.len(), 2, "the root and `twice:`");
        assert!(
            plan.blocks
                .values()
                .all(|block| *block != BlockPlan::Created)
        );
    }

    /// `remember:` makes a block only for a number past 100, which `run`
    /// never hands it: the send of the block never ran.
    const CREATING_ON_A_WAY_NOT_RUN: &str = indoc! {"
        class Creating = (
          | stored |
        ) (
          public keep: action = (
            stored:: action.
            ^0
          )
          public remember: number = (
            number > 100 ifTrue: [self keep: [number]].
            ^number
          )
          public run = (
            ^self remember: 3
          )
        )
    "};

    /// A callee that would create a block only on a way that never ran is
    /// inlined where the copy speculates, since that way traps there as
    /// every way that never ran does; a copy that speculates nothing sends
    /// it.
    #[test]
    fn a_callee_creating_a_block_on_a_way_not_run_is_inlined_where_the_copy_speculates() {
        let (mut interpreter, class) = run(CREATING_ON_A_WAY_NOT_RUN);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let site = (ScopeId::ROOT, send_of(&tree.root, "remember:"));
        let speculating = plan(&tree, Speculation::Traps);
        assert_eq!(speculating.sites[&site].arms.len(), 1, "{speculating:?}");
        let cautious = plan(&tree, Speculation::None);
        assert!(cautious.sites[&site].arms.is_empty(), "{cautious:?}");
    }

    const BONUS: &str = indoc! {"
        class Bonus = () (
          public tick = (
            ^3 + 4
          )
          public apply: aBlock = (
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            ^aBlock value
          )
          public run = (
            ^self apply: [3]
          )
        )
    "};

    #[test]
    fn a_block_argument_raises_the_callee_s_limit() {
        let (mut interpreter, class) = run(BONUS);
        let callee = tree_of(&mut interpreter, &class, "apply:", &Limits::STANDARD);
        let callee_weight = weight_in(&callee, &callee.root);
        assert!(
            callee_weight > METHOD_LIMIT && callee_weight <= METHOD_LIMIT + BLOCK_ARGUMENT_BONUS,
            "the callee weighs {callee_weight}"
        );
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let send = send_of(&tree.root, "apply:");
        let with_bonus = plan(&tree, Speculation::Traps);
        let inlined = inlined_at(&with_bonus, ScopeId::ROOT, send);
        assert_eq!(scope(&with_bonus, inlined).code_id, callee.root.code_id);
        let without = plan_with(
            &tree,
            &Limits {
                block_argument_bonus: 0,
                ..Limits::STANDARD
            },
            Speculation::Traps,
        );
        assert!(without.sites[&(ScopeId::ROOT, send)].arms.is_empty());
    }

    #[test]
    fn a_send_reaching_only_a_fast_path_weighs_as_an_accessor_send() {
        let (mut interpreter, class) = run(BONUS);
        let callee = tree_of(&mut interpreter, &class, "apply:", &Limits::STANDARD);
        // `aBlock value` reached `Closure`'s fast path: the one send of
        // the body that weighs `COST_CHEAP_SEND` where its cache is read.
        assert_eq!(
            weight(&callee.root) - weight_in(&callee, &callee.root),
            super::COST_SEND - super::COST_CHEAP_SEND
        );
    }

    const RECURSION: &str = indoc! {"
        class Recursion = () (
          public count: number = (
            number = 0 ifTrue: [^0].
            ^self count: number - 1
          )
          public run = (
            ^self count: 3
          )
        )
    "};

    #[test]
    fn recursion_is_unrolled_once() {
        let (mut interpreter, class) = run(RECURSION);
        let tree = tree_of(&mut interpreter, &class, "count:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "count:");
        let once = inlined_at(&plan, ScopeId::ROOT, send);
        assert_eq!(scope(&plan, once).code_id, tree.root.code_id);
        assert_eq!(plan.scopes.len(), 2, "{:#?}", plan.scopes);
        let again = &plan.sites[&(once, send)];
        assert!(again.arms.is_empty(), "{again:?}");
        assert_eq!(again.fall_through, FallThrough::Send);
    }

    const OBSERVED: &str = indoc! {"
        class Observed = () (
          public run = (
            ^[3] ensure: [4]
          )
        )
    "};

    #[test]
    fn an_observed_method_is_never_inlined() {
        // An `ensure:` callee: snapshotted under limits that would take
        // it, and never inlined.
        let (mut interpreter, class) = run(OBSERVED);
        let generous = Limits {
            method: 10_000,
            block: 10_000,
            ..Limits::STANDARD
        };
        let tree = tree_of(&mut interpreter, &class, "run", &generous);
        let send = send_of(&tree.root, "ensure:");
        let site = tree.root.sites[send as usize].expect("a site").site;
        let candidates = &tree.sites[&(tree.root.code_id, site)];
        assert!(
            matches!(
                &candidates.arms[..],
                [(_, CalleeFacts::Method { snapshot, .. })] if snapshot.facts.unwind_marker
            ),
            "{candidates:?}"
        );
        let plan = plan_with(&tree, &generous, Speculation::Traps);
        assert!(plan.sites[&(ScopeId::ROOT, send)].arms.is_empty());
        assert_eq!(plan.scopes.len(), 1);

        // A body with an unwind marker, however light.
        let (mut interpreter, class) = run(MONOMORPHIC);
        let mut tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        for candidates in tree.sites.values_mut() {
            for (_, callee) in &mut candidates.arms {
                if let CalleeFacts::Method { snapshot, .. } = callee {
                    std::sync::Arc::make_mut(snapshot).facts.unwind_marker = true;
                }
            }
        }
        let plan = super::plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "helper:");
        assert!(plan.sites[&(ScopeId::ROOT, send)].arms.is_empty());
        assert_eq!(plan.scopes.len(), 1);
    }

    const FREQUENCY: &str = indoc! {"
        class Frequency = () (
          public helper: number = (
            ^number + 1
          )
          public run = (
            | index |
            self helper: 0.
            index:: 0.
            [index < 3] whileTrue: [
              self helper: index.
              index:: index + 1
            ].
            ^index
          )
        )
    "};

    #[test]
    fn the_compile_limit_takes_the_most_frequent_first() {
        let (mut interpreter, class) = run(FREQUENCY);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let [outside, inside] = sends_of(&tree.root, "helper:")[..] else {
            panic!("two sends of helper:");
        };
        let helper = tree
            .snapshot_of(code_id_of(&mut interpreter, &class, "helper:"))
            .expect("helper:'s snapshot");
        let room_for_one = Limits {
            compile: weight_in(&tree, &tree.root) + weight_in(&tree, helper),
            ..Limits::STANDARD
        };
        let plan = plan_with(&tree, &room_for_one, Speculation::Traps);
        assert_eq!(plan.scopes.len(), 2);
        assert_eq!(plan.scopes[1].parent, Some((ScopeId::ROOT, inside)));
        assert!(plan.sites[&(ScopeId::ROOT, outside)].arms.is_empty());
        // With room for both, both are taken, the loop's first.
        let both = super::plan(&tree, Speculation::Traps);
        assert_eq!(both.scopes.len(), 3);
        assert_eq!(both.scopes[1].parent, Some((ScopeId::ROOT, inside)));
        assert_eq!(both.scopes[2].parent, Some((ScopeId::ROOT, outside)));
    }

    #[test]
    fn a_site_that_trapped_falls_through_to_its_send() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let mut tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let send = send_of(&tree.root, "helper:");
        tree.root.sites[send as usize]
            .as_mut()
            .expect("a site")
            .trapped = true;
        let plan = plan(&tree, Speculation::Traps);
        assert_eq!(inlined_at(&plan, ScopeId::ROOT, send), ScopeId(1));
        assert_eq!(
            plan.sites[&(ScopeId::ROOT, send)].fall_through,
            FallThrough::Send
        );
    }

    const MIXED: &str = indoc! {"
        class Mixed = () (
          class Light = () (
            public answer = (
              ^3 + 4
            )
          )
          class Weighty = () (
            public tick = (
              ^0
            )
            public answer = (
              self tick.
              self tick.
              self tick.
              self tick.
              self tick.
              self tick.
              self tick.
              self tick.
              self tick.
              ^0
            )
          )
          public probe: object = (
            ^object answer
          )
          public run = (
            self probe: Light new.
            self probe: Weighty new.
            ^0
          )
        )
    "};

    #[test]
    fn a_type_not_inlined_has_no_arm_and_its_site_falls_through_to_its_send() {
        let (mut interpreter, class) = run(MIXED);
        let tree = tree_of(&mut interpreter, &class, "probe:", &Limits::STANDARD);
        let send = send_of(&tree.root, "answer");
        let site_number = tree.root.sites[send as usize].expect("a site").site;
        let candidates = &tree.sites[&(tree.root.code_id, site_number)];
        assert_eq!(candidates.arms.len(), 2, "both receivers cached");
        let plan = plan(&tree, Speculation::Traps);
        let site = &plan.sites[&(ScopeId::ROOT, send)];
        let [(guard, application, ArmPlan::Inline { callee })] = site.arms[..] else {
            panic!("only the light receiver's arm: {site:?}");
        };
        assert_eq!(guard, candidates.arms[0].0.dispatch_id);
        assert_eq!(application, candidates.arms[0].0.application);
        assert_eq!(scope(&plan, callee).receiver, Some(application));
        assert_eq!(site.fall_through, FallThrough::Send);
    }

    const MEGAMORPHIC: &str = indoc! {"
        class Receivers = () (
          class A = () (
            public answer = (
              ^3 + 4
            )
          )
          class B = () (
            public answer = (
              ^3 + 4
            )
          )
          class C = () (
            public answer = (
              ^3 + 4
            )
          )
          class D = () (
            public answer = (
              ^3 + 4
            )
          )
          class E = () (
            public answer = (
              ^3 + 4
            )
          )
          public probe: object = (
            ^object answer
          )
          public run = (
            self probe: A new.
            self probe: B new.
            self probe: C new.
            self probe: D new.
            self probe: E new.
            ^0
          )
        )
    "};

    #[test]
    fn a_megamorphic_site_gets_no_type_case() {
        let (mut interpreter, class) = run(MEGAMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "probe:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let site = &plan.sites[&(ScopeId::ROOT, send_of(&tree.root, "answer"))];
        assert!(site.arms.is_empty());
        assert_eq!(site.fall_through, FallThrough::Send);
    }

    const LEXICAL_PAST_DEPTH_ZERO: &str = indoc! {"
        class Outer = () (
          public class Holder = () (
            public chosen = (
              ^(evaluate: [^7]) + 100
            )
          )
          evaluate: block = (
            block value.
            ^0
          )
          public run = (
            ^Holder new chosen
          )
        )
    "};

    /// A lexical send past depth 0 is sent, its receiver one the graph
    /// does not test (`build::Laying::lowered`): the plan inlines nothing
    /// there, though its one cached callee would fit, and the block handed
    /// to it escapes through it and is created.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn a_lexical_send_past_depth_zero_is_sent_and_its_block_created() {
        let (mut interpreter, class) = run(LEXICAL_PAST_DEPTH_ZERO);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let holder = expect_ok(
            interpreter.send(&instance, Symbol::intern("Holder"), &[]),
            "Holder",
        );
        let tree = tree_of(&mut interpreter, &holder, "chosen", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let evaluate = send_of(&tree.root, "evaluate:");
        assert!(matches!(
            tree.root.instructions[evaluate as usize],
            SnapshotInstruction::SendLexical { depth: 1, .. }
        ));
        let site = &plan.sites[&(ScopeId::ROOT, evaluate)];
        assert!(site.arms.is_empty(), "{site:?}");
        assert_eq!(site.fall_through, FallThrough::Send);
        assert_eq!(plan.scopes.len(), 1);
        assert_eq!(
            plan.blocks[&(ScopeId::ROOT, closure_of(&tree.root))],
            BlockPlan::Created
        );
    }

    const VALUES: &str = indoc! {"
        class Values = () (
          public apply: aBlock = (
            ^aBlock value: 3
          )
          public run = (
            ^self apply: [:each | each + 1]
          )
        )
    "};

    #[test]
    fn a_block_passed_to_an_inlined_callee_that_only_values_it_is_eliminated() {
        let (mut interpreter, class) = run(VALUES);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let closure = closure_of(&tree.root);
        assert_eq!(
            plan.blocks[&(ScopeId::ROOT, closure)],
            BlockPlan::Eliminated(EliminatedId(0))
        );
        let apply = inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        let apply_snapshot = tree
            .snapshot_of(scope(&plan, apply).code_id)
            .expect("apply:'s snapshot");
        let value = send_of(apply_snapshot, "value:");
        assert_eq!(
            plan.sites[&(apply, value)].fall_through,
            FallThrough::Unguarded
        );
        let block = scope(&plan, inlined_at(&plan, apply, value));
        assert_eq!(block.block_of, Some(ScopeId::ROOT));
        assert_eq!(block.parent, Some((apply, value)));
        let SnapshotInstruction::MakeClosure {
            block: block_code, ..
        } = &tree.root.instructions[closure as usize]
        else {
            panic!("a closure");
        };
        assert_eq!(block.code_id, *block_code);
        // Each scope lies on its own sender's slots.
        assert_eq!(
            block.offset,
            scope(&plan, apply).offset + argument_base_of(apply_snapshot, value)
        );
        assert_eq!(plan.deepest_chain, 2);
    }

    const ASSIGNED: &str = indoc! {"
        class Assigned = (|
            kept
          |) (
          public keep: aBlock = (
            kept:: aBlock value
          )
          public returned = (
            ^keep:: [1]
          )
          public valued = (
            ^(keep:: [2]) value
          )
          public one = (
            ^1
          )
          public named = (
            | block = [3]. |
            self one.
            keep:: block.
            ^block value
          )
          public run = (
            self returned.
            self named.
            ^self valued
          )
        )
    "};

    /// The value of an assignment through a setter stays in the send's
    /// argument slot past the setter inlined there: a block a `^` reads
    /// there escapes, and one sent `value` there is known to be the
    /// block, inlined and eliminated.
    // spec: vm.machine.eliminated-block-made-once
    // spec: vm.compiler.argument-slots-top-live-registers
    #[test]
    fn a_block_an_assignment_answers_is_held_past_its_setter() {
        let (mut interpreter, class) = run(ASSIGNED);
        for (selector, eliminated) in [("returned", false), ("valued", true)] {
            let tree = tree_of(&mut interpreter, &class, selector, &Limits::STANDARD);
            let plan = plan(&tree, Speculation::Traps);
            let block = plan.blocks[&(ScopeId::ROOT, closure_of(&tree.root))];
            assert_eq!(
                block,
                if eliminated {
                    BlockPlan::Eliminated(EliminatedId(0))
                } else {
                    BlockPlan::Created
                },
                "{selector}"
            );
            let setter = send_of(&tree.root, "keep:") as usize;
            let slot = argument_base_of(&tree.root, send_of(&tree.root, "keep:"));
            if eliminated {
                assert_eq!(
                    scope(&plan, ScopeId::ROOT).eliminated_before[setter + 1],
                    [(slot, EliminatedId(0))]
                );
                inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "value"));
            }
        }
    }

    /// A send whose argument is a local passes the block without its slot
    /// holding it for certain: a callee with a frame has it copied there,
    /// and one answered without a frame leaves what the slot held, here the
    /// answer of the send before. So the plan knows the block in the local
    /// past the send, and in the slot no block for certain.
    // spec: vm.machine.eliminated-block-made-once
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn a_slot_a_send_may_leave_unwritten_holds_no_block_for_certain() {
        let (mut interpreter, class) = run(ASSIGNED);
        let tree = tree_of(&mut interpreter, &class, "named", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let setter = send_of(&tree.root, "keep:") as usize;
        let (base, sources) = tree.root.instructions[setter]
            .argument_slots()
            .expect("a send's slots");
        let [local] = *sources else {
            panic!("one argument");
        };
        assert_ne!(base, local, "the argument is the local, not its slot");
        assert_eq!(
            scope(&plan, ScopeId::ROOT).eliminated_before[setter + 1],
            [(local, EliminatedId(0))]
        );
    }

    /// Blocks handed to one send after another pass through the same
    /// argument slot, which nothing reads after them. It holds each at its
    /// own send alone: gathered there, all of them would be asked about at
    /// every instruction after them, and a body that hands on 800 blocks
    /// was planned for minutes.
    #[test]
    fn a_slot_nothing_reads_past_its_send_gathers_no_blocks() {
        let mut body = String::new();
        for number in 0..12 {
            body.push_str(&format!(
                "    value > {number} ifTrue: [self apply: [:each | each + {number}] to: value].\n"
            ));
        }
        let source = formatdoc! {"
            class Handed = () (
              public apply: aBlock to: value = (
                ^aBlock value: value
              )
              public hand: value = (
            {body}    ^value
              )
              public run = (
                ^self hand: 7
              )
            )
        "};
        let (mut interpreter, class) = run(&source);
        let tree = tree_of(&mut interpreter, &class, "hand:", &Limits::STANDARD);
        let planner = super::Planner::new(&tree, Limits::STANDARD, Speculation::Traps);
        let root = &planner.scopes[ScopeId::ROOT.index()];
        assert!(closures_of(root.snapshot).len() >= 12, "a block a send");
        for (program_counter, held) in root.holdings.iter().enumerate() {
            for (register, value) in held {
                assert!(
                    matches!(value, super::Held::Block(_)),
                    "register {register} before instruction {program_counter} gathers {value:?}"
                );
            }
        }
    }

    /// Has `look` see the planner of `look:`'s body in `source`, its blocks
    /// decided, and how many of them it eliminates.
    fn decided(source: &str, look: impl FnOnce(&super::Planner<'_>, usize)) {
        let (mut interpreter, class) = run(source);
        let tree = tree_of(&mut interpreter, &class, "look:", &Limits::STANDARD);
        let mut planner = super::Planner::new(&tree, Limits::STANDARD, Speculation::Traps);
        planner.take_candidates();
        let eliminated = planner.decide_blocks().len();
        look(&planner, eliminated);
    }

    /// A class whose `look:` is `body`, run once.
    fn looking(body: &str) -> String {
        formatdoc! {"
            class Looking = (|
              kept
            |) (
              public apply: aBlock to: value = (
                ^aBlock value: value
              )
              public keep: aBlock = (
                kept: aBlock.
                ^nil
              )
              public tick = (
                ^7
              )
              public look: value = (
            {body}    ^value
              )
              public run = (
                ^self look: 7
              )
            )
        "}
    }

    /// Which blocks escape is found in one pass over the instructions, not
    /// one a block: twice the conditionals that each hand on a block look at
    /// no more than twice as much.
    #[test]
    fn which_blocks_escape_is_decided_in_one_pass() {
        let looked_at = |count: usize| {
            let body: String = (0..count)
                .map(|number| {
                    format!(
                        "    value > {number} ifTrue: [self apply: [:each | each + {number}] to: value].\n"
                    )
                })
                .collect();
            let mut looked_at = 0;
            decided(&looking(&body), |planner, _| looked_at = planner.looked_at);
            looked_at
        };
        let (once, twice) = (looked_at(40), looked_at(80));
        assert!(twice <= 2 * once, "{once}, {twice}");
    }

    /// A block copied into one that is created is created too, so that a
    /// chain of them falls one after another. Each asks about the block copied
    /// into it alone, and nothing is walked again.
    #[test]
    fn blocks_that_escape_one_after_another_are_asked_about_once_each() {
        let looked_at = |count: usize| {
            let mut body = String::from("    | block0 = [1]. ");
            for number in 1..count {
                body.push_str(&format!("block{number} = [block{}]. ", number - 1));
            }
            body.push_str(&format!("|\n    self keep: block{}.\n", count - 1));
            let mut found = None;
            decided(&looking(&body), |planner, eliminated| {
                assert_eq!(eliminated, 0, "every block escapes");
                let root = &planner.scopes[ScopeId::ROOT.index()];
                let held: usize = root.holdings.iter().map(Vec::len).sum();
                found = Some((
                    planner.looked_at,
                    (root.snapshot.instructions.len() + held) as u64,
                ));
            });
            found.expect("a plan")
        };
        for count in [40, 80] {
            let (looked_at, body) = looked_at(count);
            // The walk, `keep:`'s few instructions, and for each block itself
            // and the one copied into it.
            assert!(
                looked_at <= body + 2 * count as u64 + 40,
                "{looked_at}, {body}"
            );
        }
    }

    /// A callee that never comes back has what lies past it left out, and one
    /// sent after all has it taken in again, each once: twice the sends of one
    /// look at no more than twice as much.
    #[test]
    fn what_lies_past_a_callee_that_never_comes_back_is_looked_at_once_each_way() {
        let looked_at = |count: usize, refusing: &str| {
            let ways: String = (0..count)
                .map(|number| format!("    count = {number} ifTrue: [self refused. ^count + 1].\n"))
                .collect();
            let source = PAST_A_CALLEE_THAT_TRAPS
                .replace(
                    "    public more:",
                    &format!(
                        "    public pass: aBlock = (\n      ^aBlock\n    )\n    \
                     public many: count = (\n{ways}    ^count\n    )\n    public more:"
                    ),
                )
                .replace("    super zork.", refusing)
                .replace(
                    "counter go: 3.",
                    &(0..=count)
                        .map(|number| format!("counter many: {number}. "))
                        .collect::<String>(),
                );
            let (mut interpreter, class) = run(&source);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let counter = expect_ok(
                interpreter.send(&instance, Symbol::intern("Counter"), &[]),
                "Counter",
            );
            let tree = tree_of(&mut interpreter, &counter, "many:", &Limits::STANDARD);
            let mut planner = super::Planner::new(&tree, Limits::STANDARD, Speculation::Traps);
            planner.take_candidates();
            let stops = planner.scopes[ScopeId::ROOT.index()].stops_at.len();
            assert_eq!(stops, count, "every callee is inlined and stops the plan");
            planner.decide_blocks();
            (planner.looked_at, planner.walked)
        };
        for refusing in ["super zork.", "self pass: [2]. super zork."] {
            let (once, twice) = (looked_at(20, refusing), looked_at(40, refusing));
            assert!(
                once.0 > 20 && twice.0 <= 2 * once.0,
                "{refusing} {once:?}, {twice:?}"
            );
            // The body is read for blocks that return, and each block it makes
            // once for what it reaches and once for a `^`.
            assert!(twice.1 <= 2 * once.1, "{refusing} {once:?}, {twice:?}");
        }
    }

    /// A body no return of which is built, which each stop asks for a block that
    /// returns from it, has its blocks read for one once: twice the sends and
    /// blocks read no more than twice as much.
    #[test]
    fn the_blocks_of_a_body_are_read_once_for_a_return_however_many_stops_ask() {
        let walked = |count: usize| {
            let ways: String = (0..count)
                .map(|number| {
                    format!(
                        "        count = {number} ifTrue: [self pass: [{number}]. self refused].\n"
                    )
                })
                .collect();
            let source = PAST_A_CALLEE_THAT_TRAPS
                .replace(
                    "    public more:",
                    &format!(
                        "    public pass: aBlock = (\n      ^aBlock\n    )\n    \
                         public many: count leaving: leave = (\n      [true] whileTrue: [\n\
                         {ways}        leave value\n      ].\n      self pass: 1\n    )\n    \
                         public leaves: count = (\n      self many: count leaving: [^1]\n    )\n    \
                         public more:"
                    ),
                )
                .replace(
                    "counter go: 3.",
                    &(0..=count)
                        .map(|number| format!("counter leaves: {number}. "))
                        .collect::<String>(),
                );
            let (mut interpreter, class) = run(&source);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let counter = expect_ok(
                interpreter.send(&instance, Symbol::intern("Counter"), &[]),
                "Counter",
            );
            let tree = tree_of(
                &mut interpreter,
                &counter,
                "many:leaving:",
                &Limits::STANDARD,
            );
            let mut planner = super::Planner::new(&tree, Limits::STANDARD, Speculation::Traps);
            planner.take_candidates();
            let root = &planner.scopes[ScopeId::ROOT.index()];
            assert_eq!(root.stops_at.len(), count, "every callee stops the plan");
            assert_eq!(root.returns_built, 0, "no return is built");
            planner.walked
        };
        let (once, twice) = (walked(10), walked(20));
        assert!(once > 10 && twice <= 2 * once, "{once}, {twice}");
    }

    /// The plan stops on no way to a loop a refused frame stood in: each callee
    /// there that never comes back is sent, and one on a way the kept one goes
    /// round stops it as ever. Twice the sends cost no more than twice as much.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_way_to_a_reached_loop_is_kept() {
        let planned = |count: usize| {
            let source = PAST_A_CALLEE_THAT_TRAPS
                .replace(
                    "    public more:",
                    &format!(
                        "    public round: count = (\n      | index ::= 0. |\n{}      \
                         count = 7 ifTrue: [self through].\n      \
                         [index < count] whileTrue: [index:: index + 1].\n      \
                         ^index\n    )\n    public more:",
                        "      self refused.\n".repeat(count)
                    ),
                )
                .replace("counter go: 3.", "counter round: 3. counter round: 7.");
            let (mut interpreter, class) = run(&source);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let counter = expect_ok(
                interpreter.send(&instance, Symbol::intern("Counter"), &[]),
                "Counter",
            );
            let mut tree = tree_of(&mut interpreter, &counter, "round:", &Limits::STANDARD);
            let head = (tree.root.instructions.iter().enumerate())
                .find_map(|(index, each)| each.jump_target().filter(|head| *head as usize <= index))
                .expect("the loop's head");
            let stops = |tree: &SnapshotTree| {
                let mut planner = super::Planner::new(tree, Limits::STANDARD, Speculation::Traps);
                planner.take_candidates();
                planner.decide_blocks();
                let sent = (planner.declined.iter())
                    .filter(|(_, decline)| decline.reason == InlineDecline::BeforeAReachedLoop)
                    .count();
                let root = &planner.scopes[ScopeId::ROOT.index()];
                let in_the_loop = root.ways[head as usize] == super::CompiledWay::Runs;
                (root.stops_at.len(), sent, in_the_loop, planner.looked_at)
            };
            let (stopped, sent, in_the_loop, _) = stops(&tree);
            assert!(stopped > 0 && sent == 0 && !in_the_loop);
            tree.root.arrivals = vec![crate::jit::arrivals::LoopArrivals {
                head,
                reached: true,
                registers: Vec::new(),
                sharing: crate::jit::optimizing::graph::SharingState::Free,
            }];
            let (stopped, sent, in_the_loop, looked_at) = stops(&tree);
            assert_eq!((stopped, sent, in_the_loop), (1, count, true));
            looked_at
        };
        let (once, twice) = (planned(10), planned(20));
        assert!(twice <= 2 * once, "{once}, {twice}");
    }

    /// A body whose locals each hold a block over as many sends: the registers
    /// that hold one, at every instruction, are what the plan keeps, each
    /// looked at once. A plan that would keep more than its limit is refused
    /// before it is made.
    #[test]
    fn what_the_registers_hold_is_looked_at_once_and_bounded() {
        const COUNT: usize = 500;
        let mut body = String::from("    | ");
        for number in 0..COUNT {
            body.push_str(&format!("block{number} = [{number}]. "));
        }
        body.push_str("|\n");
        body.push_str(&"    self tick.\n".repeat(COUNT));
        let (mut interpreter, class) = run(&looking(&body));
        let tree = tree_of(&mut interpreter, &class, "look:", &Limits::STANDARD);
        let mut planner = super::Planner::new(&tree, Limits::STANDARD, Speculation::Traps);
        planner.take_candidates();
        assert_eq!(planner.decide_blocks().len(), COUNT);
        let kept: u64 = (planner.scopes.iter().flat_map(|scope| &scope.holdings))
            .map(|held| held.len() as u64)
            .sum();
        let instructions: usize = (planner.scopes.iter())
            .map(|scope| scope.snapshot.instructions.len())
            .sum();
        assert!(kept > (COUNT * COUNT) as u64, "{kept}");
        assert_eq!(planner.looked_at, kept + instructions as u64);

        for (holdings, refused) in [(kept, false), (kept - 1, true), (0, true)] {
            let limits = Limits {
                holdings,
                ..Limits::STANDARD
            };
            let plan = super::plan_within(&tree, &limits, Speculation::Traps);
            assert_eq!(
                matches!(plan, Err(crate::jit::Refusal::TooManyRegisters)),
                refused,
                "{holdings} of {kept}"
            );
        }
    }

    /// A loop that hands what each variable holds on to the next takes as many
    /// turns as there are variables until nothing changes, one variable a turn.
    /// Only what changed is passed on, so that the work stays within a small
    /// multiple of what is kept.
    #[test]
    fn a_loop_that_hands_its_blocks_round_passes_on_what_changed_alone() {
        for (first, count) in [("[1]", 60), ("[1]", 120), ("nil", 60), ("nil", 120)] {
            let mut body = format!("    | index ::= 0. block0 ::= {first}. ");
            for number in 1..count {
                let first = if first == "nil" { "nil" } else { "block0" };
                body.push_str(&format!("block{number} ::= {first}. "));
            }
            body.push_str("|\n    [index < 3] whileTrue: [");
            for number in (1..count).rev() {
                body.push_str(&format!("block{number}:: block{}. ", number - 1));
            }
            let next = if first == "nil" { "[2]" } else { "index" };
            body.push_str(&format!("block0:: {next}. index:: index + 1].\n"));
            decided(&looking(&body), |planner, _| {
                let root = &planner.scopes[ScopeId::ROOT.index()];
                let kept: usize = root.holdings.iter().map(Vec::len).sum();
                assert!(kept > count * count, "{kept}");
                let bound = 6 * (kept + root.snapshot.instructions.len()) as u64;
                assert!(
                    planner.carried <= bound,
                    "{first} {count}: {} of {bound}",
                    planner.carried
                );
            });
        }
    }

    /// Blocks that captured the same variables take them from one register each,
    /// whether each is done with before the next is made, all are kept at once or
    /// each is made in a loop's turn: a compile has no more registers for them
    /// than they have variables, and a body of many is not refused for it.
    #[test]
    fn blocks_that_capture_the_same_variables_share_their_registers() {
        const VARIABLES: usize = 250;
        const BLOCKS: usize = 40;
        let variables: String = (0..VARIABLES)
            .map(|number| format!("captured{number} = value + {number}. "))
            .collect();
        let sum = (0..VARIABLES)
            .map(|number| format!("captured{number}"))
            .collect::<Vec<_>>()
            .join(" + ");
        let in_turn = |count| format!("    self pick: value else: [{sum}].\n").repeat(count);
        let all_at_once: String = (0..BLOCKS)
            .map(|number| format!("block{number} = [{sum}]. "))
            .collect();
        let handed_on: String = (0..BLOCKS)
            .map(|number| format!("    self pick: value else: block{number}.\n"))
            .collect();
        let in_a_loop = |count| {
            let in_turn = in_turn(count);
            format!("    [index < 2] whileTrue: [index:: index + 1.\n{in_turn}    ].\n")
        };
        for body in [
            format!("    | {variables}|\n{}", in_turn(BLOCKS)),
            format!("    | {variables}{all_at_once}|\n{handed_on}"),
            format!("    | {variables}index ::= 0. |\n{}", in_a_loop(BLOCKS)),
            format!(
                "    | {variables}{all_at_once}index ::= 0. |\n{}{handed_on}",
                in_a_loop(5)
            ),
        ] {
            let source = looking(&body).replace(
                "  public tick = (",
                "  public pick: value else: aBlock = (\n    ^value\n  )\n  public tick = (",
            );
            let (mut interpreter, class) = run(&source);
            let tree = tree_of(&mut interpreter, &class, "look:", &Limits::STANDARD);
            let plan = plan(&tree, Speculation::Traps);
            let eliminated = (plan.blocks.values())
                .filter(|block| matches!(block, BlockPlan::Eliminated(_)))
                .count();
            let (made, declined) = (plan.blocks.len(), plan.declined.last());
            assert!(
                eliminated >= BLOCKS && eliminated == made,
                "{eliminated} of {made}, {declined:?}"
            );
            let speculation = Speculation::Traps;
            let graph =
                crate::jit::optimizing::build::build_inlined_copy(&tree, &plan, speculation);
            let graph = graph.expect("no more registers than the blocks captured variables");
            assert_eq!(graph.captured_registers().len(), VARIABLES);
            assert_eq!(crate::jit::optimizing::verify::verify(&graph), Ok(()));
        }
    }

    /// The graph of a body whose `count` eliminated blocks live over as many steps.
    fn graph_of_blocks_over_steps(count: usize) -> crate::jit::optimizing::graph::Graph {
        let made: String = (0..count)
            .map(|number| format!("block{number} = [value + {number}]. "))
            .collect();
        let steps = "    sum:: sum + 1.\n".repeat(count);
        let evaluated: String = (0..count)
            .map(|number| format!(" sum:: sum + block{number} value."))
            .collect();
        let body =
            format!("    | sum ::= 0. {made}|\n{steps}    value > 1000 ifTrue: [{evaluated}].\n");
        let (mut interpreter, class) = run(&looking(&body));
        let tree = tree_of(&mut interpreter, &class, "look:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let eliminated = (plan.blocks.values())
            .filter(|block| matches!(block, BlockPlan::Eliminated(_)))
            .count();
        assert_eq!(eliminated, count, "every block is eliminated");
        crate::jit::optimizing::build::build_inlined_copy(&tree, &plan, Speculation::Traps)
            .expect("a small body")
    }

    /// What a frame needs no more is asked at every step of a compile. Twice the
    /// blocks live over twice the steps are four times the blocks live at the
    /// steps, each looked at a fixed number of times and not once for each other.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn the_blocks_live_at_each_step_are_looked_at_once_each() {
        let looked_at = |count: usize| {
            let graph = graph_of_blocks_over_steps(count);
            let mut live = crate::jit::optimizing::ways::LiveBlocks::default();
            for block in &graph.blocks {
                for index in 0..block.nodes.len() {
                    let (_, place) = block.step_at(index);
                    let standing = crate::jit::optimizing::graph::Standing::Before;
                    graph.frame_at(place, standing).unneeded(&mut live);
                }
            }
            live.looked_at
        };
        let (once, twice) = (looked_at(40), looked_at(80));
        assert!(once > 40 * 40, "{once}");
        assert!(twice <= 4 * once, "{once}, {twice}");
    }

    /// Which block a register holds is asked of each register at each point. Twice
    /// the registers at twice the points are four times the questions, each
    /// answered by a search that one halving more serves for twice the blocks.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn the_block_a_register_holds_is_searched_for_and_not_looked_for_among_all() {
        let compared = |count: usize| {
            let graph = graph_of_blocks_over_steps(count);
            let registers = graph.scopes[0].top();
            let before = crate::jit::optimizing::ways::REGISTERS_COMPARED.get();
            let mut held = 0;
            for block in &graph.blocks {
                for index in 0..block.nodes.len() {
                    let (_, place) = block.step_at(index);
                    let standing = crate::jit::optimizing::graph::Standing::Before;
                    let frame = graph.frame_at(place, standing);
                    held += (0..registers)
                        .filter(|register| frame.block_in(*register).is_some())
                        .count();
                }
            }
            assert!(held > count * count, "{held}");
            crate::jit::optimizing::ways::REGISTERS_COMPARED.get() - before
        };
        let (once, twice) = (compared(40), compared(80));
        assert!(once > 40 * 40, "{once}");
        assert!(twice <= 5 * once, "{once}, {twice}");
    }

    /// A variable assigned one of many blocks holds a mixture of them, listed
    /// once where the ways meet and not at every instruction after it.
    #[test]
    fn a_variable_that_holds_one_of_many_blocks_lists_them_once() {
        const COUNT: usize = 40;
        let mut body = String::from("    | either |\n    either:: [0].\n");
        for number in 1..COUNT {
            body.push_str(&format!(
                "    value > {number} ifTrue: [either:: [{number}]].\n"
            ));
        }
        body.push_str("    self keep: either.\n");
        decided(&looking(&body), |planner, eliminated| {
            assert_eq!(eliminated, 0, "every block may be the one kept");
            let listed: usize = planner.mixtures.iter().map(Vec::len).sum();
            let ways = planner.scopes[0].snapshot.instructions.len();
            assert!(listed <= 2 * ways, "{listed} of {ways} instructions");
        });
    }

    /// Limits that inline no block: the block is created, the callee it
    /// is passed to still inlined, and its `value:` sent.
    #[test]
    fn without_block_inlining_every_block_is_created_and_its_value_sent() {
        let (mut interpreter, class) = run(VALUES);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = super::plan_with(&tree, &Limits::WITHOUT_BLOCKS, Speculation::Traps);
        let closure = closure_of(&tree.root);
        assert_eq!(plan.blocks[&(ScopeId::ROOT, closure)], BlockPlan::Created);
        let apply = inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        let apply_snapshot = tree
            .snapshot_of(scope(&plan, apply).code_id)
            .expect("apply:'s snapshot");
        let value = &plan.sites[&(apply, send_of(apply_snapshot, "value:"))];
        assert!(value.arms.is_empty());
        assert_eq!(value.fall_through, FallThrough::Send);
        assert!(plan.scopes.iter().all(|scope| scope.block_of.is_none()));
        assert_eq!(plan.scopes.len(), 2);
    }

    const ESCAPES: &str = indoc! {"
        class Escapes = (|
          public stored
        |) (
          public tick = (
            ^0
          )
          public keep: aBlock = (
            stored: aBlock.
            ^0
          )
          public sink: aBlock = (
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            self tick.
            ^aBlock
          )
          public pass: aBlock = (
            ^self sink: aBlock
          )
          public run = (
            self keep: [3].
            ^self pass: [4]
          )
        )
    "};

    #[test]
    fn a_block_stored_or_passed_on_is_created() {
        let (mut interpreter, class) = run(ESCAPES);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        // Both callees are inlined, so that each block reaches its use.
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "keep:"));
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "pass:"));
        let closures = closures_of(&tree.root);
        assert_eq!(closures.len(), 2);
        for closure in closures {
            assert_eq!(plan.blocks[&(ScopeId::ROOT, closure)], BlockPlan::Created);
        }
    }

    const COPIES: &str = indoc! {"
        class Copies = () (
          public apply: aBlock with: other = (
            ^aBlock value
          )
          public go: captured = (
            | block written |
            block:: [captured].
            written:: 99.
            ^self apply: block with: 7
          )
          public run = (
            ^self go: 5
          )
        )
    "};

    #[test]
    fn a_block_whose_copied_source_is_written_while_it_lives_is_eliminated() {
        let (mut interpreter, class) = run(COPIES);
        let mut tree = tree_of(&mut interpreter, &class, "go:", &Limits::STANDARD);
        let closure = closure_of(&tree.root);
        assert_eq!(
            plan(&tree, Speculation::Traps).blocks[&(ScopeId::ROOT, closure)],
            BlockPlan::Eliminated(EliminatedId(0)),
            "a block whose copied source stays unwritten"
        );
        let SnapshotInstruction::MakeClosure { copied, .. } =
            &tree.root.instructions[closure as usize]
        else {
            panic!("a closure");
        };
        let [source] = copied[..] else {
            panic!("the block copies the parameter: {copied:?}");
        };
        // `written:: 99` writes the copied source instead: the block has the
        // value it captured of its own, for `value` and for an exit in
        // `apply:with:` alike.
        let send = send_of(&tree.root, "apply:with:");
        let literal = (closure as usize + 1..send as usize)
            .find(|index| {
                matches!(
                    tree.root.instructions[*index],
                    SnapshotInstruction::LoadLiteral { .. }
                )
            })
            .expect("the assignment lies between the block and the send");
        if let SnapshotInstruction::LoadLiteral { destination, .. } =
            &mut tree.root.instructions[literal]
        {
            *destination = source;
        }
        let plan = plan(&tree, Speculation::Traps);
        inlined_at(&plan, ScopeId::ROOT, send);
        let made = (ScopeId::ROOT, closure);
        assert_eq!(plan.blocks[&made], BlockPlan::Eliminated(EliminatedId(0)));
        let graph = crate::jit::optimizing::build::build_inlined(&tree, &plan, Speculation::Traps);
        let captured = graph.captured_registers();
        assert_eq!(captured.len(), 1);
        assert_eq!(graph.captured_from(captured.start), Some(source));
    }

    const SUPERS: &str = indoc! {"
        class Supers = () (
          class Base = () (
            public step: number = (
              ^number + 1
            )
          )
          class Derived = Base () (
            public step: number = (
              ^(super step: number) + 1
            )
          )
          public run = (
            ^Derived new step: 3
          )
        )
    "};

    #[test]
    fn a_super_send_is_inlined_unguarded_where_its_receiver_is_known() {
        let (mut interpreter, class) = run(SUPERS);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let derived = inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "step:"));
        let derived_snapshot = tree
            .snapshot_of(scope(&plan, derived).code_id)
            .expect("Derived's step:");
        let super_send = send_of(derived_snapshot, "step:");
        let site = &plan.sites[&(derived, super_send)];
        assert_eq!(site.fall_through, FallThrough::Unguarded);
        let base = scope(&plan, inlined_at(&plan, derived, super_send));
        assert_eq!(base.receiver, scope(&plan, derived).receiver);
        assert_ne!(base.entered, scope(&plan, derived).entered);
        assert_eq!(base.entered, Some(site.arms[0].1), "S, the superclass");
    }

    /// Whether `plan` inlines a block's body at the send at
    /// `program_counter` of `scope_id`.
    fn values_a_block_at(plan: &InliningPlan, scope_id: ScopeId, program_counter: u32) -> bool {
        plan.sites[&(scope_id, program_counter)]
            .arms
            .iter()
            .any(|(_, _, arm)| {
                matches!(arm, ArmPlan::Inline { callee } if scope(plan, *callee).block_of.is_some())
            })
    }

    const ONE_WAY: &str = indoc! {"
        class OneWay = () (
          public pick: flag = (
            | b |
            flag ifTrue: [b:: [1]].
            ^b value
          )
          public run = (
            ^self pick: true
          )
        )
    "};

    #[test]
    fn a_block_held_on_one_way_only_is_no_known_receiver() {
        let (mut interpreter, class) = run(ONE_WAY);
        let tree = tree_of(&mut interpreter, &class, "pick:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        // On the way that skips the assignment `b` is nil, whose `value`
        // is a send of its own: the block's body is no arm taken untested.
        let value = send_of(&tree.root, "value");
        let site = &plan.sites[&(ScopeId::ROOT, value)];
        assert_ne!(site.fall_through, FallThrough::Unguarded, "{site:?}");
        assert!(!values_a_block_at(&plan, ScopeId::ROOT, value));
        let block = closures_of(&tree.root)[0];
        assert_eq!(plan.blocks[&(ScopeId::ROOT, block)], BlockPlan::Created);
    }

    const PARAMETER_WAY: &str = indoc! {"
        class ParameterWay = () (
          public apply: aBlock = (
            ^aBlock value
          )
          public choose: flag = (
            ^self apply: (flag ifTrue: [[1]] ifFalse: [nil])
          )
          public run = (
            ^self choose: true
          )
        )
    "};

    #[test]
    fn a_parameter_that_may_hold_something_else_is_no_known_receiver() {
        let (mut interpreter, class) = run(PARAMETER_WAY);
        let tree = tree_of(&mut interpreter, &class, "choose:", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let apply = inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        let apply_snapshot = tree
            .snapshot_of(scope(&plan, apply).code_id)
            .expect("apply:'s snapshot");
        let value = send_of(apply_snapshot, "value");
        let site = &plan.sites[&(apply, value)];
        assert_ne!(site.fall_through, FallThrough::Unguarded, "{site:?}");
        assert!(!values_a_block_at(&plan, apply, value));
        let block = closures_of(&tree.root)[0];
        assert_eq!(plan.blocks[&(ScopeId::ROOT, block)], BlockPlan::Created);
    }

    #[test]
    fn a_trapping_type_case_lets_its_argument_block_be_eliminated_only_in_a_speculating_copy() {
        let (mut interpreter, class) = run(VALUES);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let closure = closure_of(&tree.root);
        let apply = send_of(&tree.root, "apply:");
        let speculating = plan(&tree, Speculation::Traps);
        assert_eq!(
            speculating.sites[&(ScopeId::ROOT, apply)].fall_through,
            FallThrough::Trap
        );
        assert_eq!(
            speculating.blocks[&(ScopeId::ROOT, closure)],
            BlockPlan::Eliminated(EliminatedId(0))
        );
        let cautious = plan(&tree, Speculation::None);
        assert_eq!(
            cautious.sites[&(ScopeId::ROOT, apply)].fall_through,
            FallThrough::Send
        );
        assert_eq!(inlined_at(&cautious, ScopeId::ROOT, apply), ScopeId(1));
        assert_eq!(
            cautious.blocks[&(ScopeId::ROOT, closure)],
            BlockPlan::Created
        );
        assert_eq!(
            cautious.scopes.len(),
            2,
            "the created block's value scope is dropped"
        );
        assert!(
            cautious
                .sites
                .values()
                .all(|site| site.fall_through != FallThrough::Trap)
        );
    }

    const REFERENCE: &str = indoc! {"
        class Reference = () (
          public apply: aBlock = (
            ^aBlock value
          )
          public go: flag = (
            | b |
            b:: [1].
            flag ifTrue: [b value].
            ^self apply: b
          )
          public run = (
            ^self go: true
          )
        )
    "};

    #[test]
    fn a_block_a_nested_block_reaches_by_reference_escapes() {
        let (mut interpreter, class) = run(REFERENCE);
        let tree = tree_of(&mut interpreter, &class, "go:", &Limits::STANDARD);
        let held = closures_of(&tree.root)[0];
        // The not-Boolean way of `ifTrue:` makes a block that reads `b`
        // in its home's register, by reference.
        let readers: Vec<&Snapshot> = closures_of(&tree.root)[1..]
            .iter()
            .filter_map(|closure| match &tree.root.instructions[*closure as usize] {
                SnapshotInstruction::MakeClosure { block, .. } => tree.blocks.get(block),
                _ => None,
            })
            .filter(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        SnapshotInstruction::LoadOuterLocal { depth: 1, .. }
                    )
                })
            })
            .collect();
        assert!(!readers.is_empty(), "{:#?}", tree.root.instructions);
        // A copy that speculates nothing builds that way.
        let plan = plan(&tree, Speculation::None);
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        assert_eq!(plan.blocks[&(ScopeId::ROOT, held)], BlockPlan::Created);
    }

    /// Where the copy speculates, the not-Boolean way of `ifTrue:`, which
    /// never ran, is a trap, and the block made on it is made by no code
    /// of the compile: what it reaches by reference lets nothing escape.
    #[test]
    fn a_block_a_nested_block_reaches_only_past_a_trap_is_eliminated() {
        let (mut interpreter, class) = run(REFERENCE);
        let tree = tree_of(&mut interpreter, &class, "go:", &Limits::STANDARD);
        let held = closures_of(&tree.root)[0];
        let plan = plan(&tree, Speculation::Traps);
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        assert!(
            matches!(
                plan.blocks[&(ScopeId::ROOT, held)],
                BlockPlan::Eliminated(_)
            ),
            "{:#?}",
            plan.blocks
        );
    }

    /// `go:` hands `apply:` a block that the closure of its `ifTrue:` for
    /// a receiver that is no Boolean reads by reference in its home's
    /// register, on a way that ran: `run` sends `go:` a `Flag` too, which
    /// answers `ifTrue:` itself.
    const REACHED_ON_A_WAY_THAT_RUNS: &str = indoc! {"
        class ReachedOnAWayThatRuns = () (
          class Flag = () (
            public ifTrue: aBlock = (
              ^nil
            )
          )
          public apply: aBlock = (
            ^aBlock value
          )
          public go: flag = (
            | b |
            b:: [1].
            flag ifTrue: [b value].
            ^self apply: b
          )
          public run = (
            self go: Flag new.
            ^self go: true
          )
        )
    "};

    /// Where the copy speculates, a block that a nested block made on a
    /// way that ran reaches by reference still escapes: only a way that
    /// ends in a trap is left out of the escape analysis.
    #[test]
    fn a_block_a_nested_block_reaches_on_a_way_that_ran_escapes_where_the_copy_speculates() {
        let (mut interpreter, class) = run(REACHED_ON_A_WAY_THAT_RUNS);
        let tree = tree_of(&mut interpreter, &class, "go:", &Limits::STANDARD);
        let held = closures_of(&tree.root)[0];
        let plan = plan(&tree, Speculation::Traps);
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "apply:"));
        assert_eq!(plan.blocks[&(ScopeId::ROOT, held)], BlockPlan::Created);
    }

    /// A block handed to a callee that passes it on only on a way that
    /// never ran -- `Array`'s `do:` hands it to `super do:` where the
    /// mirror cannot read the receiver's size -- is eliminated where the
    /// copy speculates: that way is a trap on the send's site.
    const PASSED_ON_A_WAY_NOT_RUN: &str = indoc! {"
        class PassedOnAWayNotRun = () (
          public walk: aBlock over: count = (
            count > 100 ifTrue: [^self keep: aBlock].
            ^aBlock value: count
          )
          public keep: aBlock = (
            ^aBlock
          )
          public go: count = (
            | total ::= 0. |
            self walk: [:each | total:: total + each] over: count.
            ^total
          )
          public run = (
            ^self go: 3
          )
        )
    "};

    #[test]
    fn a_block_passed_on_only_on_a_way_not_run_is_eliminated_where_the_copy_speculates() {
        let (mut interpreter, class) = run(PASSED_ON_A_WAY_NOT_RUN);
        let tree = tree_of(&mut interpreter, &class, "go:", &Limits::STANDARD);
        let held = closure_of(&tree.root);
        let speculating = plan(&tree, Speculation::Traps);
        inlined_at(
            &speculating,
            ScopeId::ROOT,
            send_of(&tree.root, "walk:over:"),
        );
        assert!(
            matches!(
                speculating.blocks[&(ScopeId::ROOT, held)],
                BlockPlan::Eliminated(_)
            ),
            "{:#?}",
            speculating.blocks
        );
        // Without speculation the way is built, and the block escapes
        // into `keep:`.
        let plain = plan(&tree, Speculation::None);
        assert_eq!(plain.blocks[&(ScopeId::ROOT, held)], BlockPlan::Created);
    }

    /// `super zork` runs `Base`'s slot handler, which no cache records, so
    /// its site reads as never run, while the `value:` past it, on the same
    /// way, is recorded.
    const PAST_A_SEND_NO_CACHE_RECORDS: &str = indoc! {"
        class PastASendNoCacheRecords = () (
          class Base = (
            | doesNotUnderstand ::= nil. |
          ) ()
          public class Counter = Base () (
            public go: count = (
              count > 2 ifTrue: [
                super zork.
                ^[:each | each + 1] value: count
              ].
              ^count
            )
          )
          public run = (
            ^Counter new go: 3
          )
        )
    "};

    /// A send past a trap is on no way the graph builds, though its cache
    /// is filled: the plan inlines nothing there, and the graph is laid out
    /// without a block whose `MakeClosure` it never makes.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn nothing_is_inlined_past_a_send_that_traps() {
        let (mut interpreter, class) = run(PAST_A_SEND_NO_CACHE_RECORDS);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let counter = expect_ok(
            interpreter.send(&instance, Symbol::intern("Counter"), &[]),
            "Counter",
        );
        let tree = tree_of(&mut interpreter, &counter, "go:", &Limits::STANDARD);
        let zork = send_of(&tree.root, "zork");
        let valued = send_of(&tree.root, "value:");
        let site = |program_counter: u32| {
            tree.root.sites[program_counter as usize].expect("a send's site")
        };
        assert!(!site(zork).executed && !site(zork).trapped);
        assert!(site(valued).executed);
        let speculating = plan(&tree, Speculation::Traps);
        assert_eq!(speculating.scopes.len(), 1, "{speculating:#?}");
        crate::jit::optimizing::build::build_inlined(&tree, &speculating, Speculation::Traps);
        // Without the trap the way is built and the block inlined.
        let plain = plan(&tree, Speculation::None);
        inlined_at(&plain, ScopeId::ROOT, valued);
    }

    /// `refused` traps before it returns, though its send ran: `super zork`
    /// runs `Base`'s slot handler, which no cache records. `through` calls it
    /// on its every way, and so does not come back either. Past the send of
    /// one, `go:` values a block, sends `more:` and answers.
    const PAST_A_CALLEE_THAT_TRAPS: &str = indoc! {"
        class PastACalleeThatTraps = () (
          class Base = (
            | doesNotUnderstand ::= nil. |
          ) ()
          public class Counter = Base () (
            public refused = (
              super zork.
              ^1
            )
            public through = (
              ^self refused
            )
            public more: count = (
              ^count + 1
            )
            public go: count = (
              self refused.
              ^[:each | each + 1] value: (self more: count)
            )
            public deep: count = (
              [:each | each + 1] value: count.
              self through.
              ^[:each | each + 1] value: (self more: count)
            )
            public around: count = (
              | total ::= 0. |
              count > 100 ifTrue: [self through] ifFalse: [total:: total + count].
              ^[:each | each + total] value: (self more: count)
            )
          )
          public run = (
            | counter = Counter new. |
            counter go: 3.
            counter deep: 3.
            counter around: 101.
            ^counter around: 3
          )
        )
    "};

    /// The planner stops where a callee it inlines traps on every way of its
    /// own: nothing is planned past such a send, whose sites are none of the
    /// plan's, and every scope planned is laid out. A way beside it goes on.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn nothing_is_planned_past_a_callee_that_traps_on_every_way() {
        let (mut interpreter, class) = run(PAST_A_CALLEE_THAT_TRAPS);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let counter = expect_ok(
            interpreter.send(&instance, Symbol::intern("Counter"), &[]),
            "Counter",
        );
        for (selector, scopes, more) in
            [("go:", 2, false), ("deep:", 4, false), ("around:", 5, true)]
        {
            let tree = tree_of(&mut interpreter, &counter, selector, &Limits::STANDARD);
            let planned = plan(&tree, Speculation::Traps);
            assert_eq!(planned.scopes.len(), scopes, "{selector} {planned:#?}");
            let after = (ScopeId::ROOT, send_of(&tree.root, "more:"));
            assert_eq!(planned.sites.contains_key(&after), more, "{selector}");
            assert!((planned.declined.iter()).all(|each| each.program_counter < after.1 || more));
            let graph =
                crate::jit::optimizing::build::build_inlined(&tree, &planned, Speculation::Traps);
            let laid_out = crate::jit::optimizing::laid_out_scopes(&graph);
            assert!(laid_out.iter().all(|each| *each), "{selector} {laid_out:?}");
            // Without the trap every callee returns.
            let plain = plan(&tree, Speculation::None);
            assert!(plain.sites.contains_key(&after), "{selector}");
        }
    }

    /// `keeping` keeps a block it makes, then traps on every way: the plan
    /// inlines it, stops past its send, and sends it after all, since its scope
    /// would create the block. So it comes back as any send does, and what lies
    /// past it is built with nothing planned: the block `go:` hands on there
    /// escapes.
    // spec: vm.machine.eliminated-block-made-once
    #[test]
    fn what_lies_past_a_callee_sent_after_all_lets_a_block_escape() {
        const SENT_AFTER_ALL: &str = indoc! {"
            class SentAfterAll = () (
              class Base = (
                | doesNotUnderstand ::= nil. |
              ) ()
              public class Counter = Base () (
                public pass: aBlock = (
                  ^aBlock
                )
                public keeping = (
                  self pass: [2].
                  super zork.
                  ^1
                )
                public go: count = (
                  | passed = [count]. |
                  self keeping.
                  ^(self pass: passed) value
                )
              )
              public run = (
                ^Counter new go: 3
              )
            )
        "};
        let (mut interpreter, class) = run(SENT_AFTER_ALL);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let counter = expect_ok(
            interpreter.send(&instance, Symbol::intern("Counter"), &[]),
            "Counter",
        );
        let tree = tree_of(&mut interpreter, &counter, "go:", &Limits::STANDARD);
        let planned = plan(&tree, Speculation::Traps);
        assert_eq!(planned.scopes.len(), 1, "{planned:#?}");
        let passed = (ScopeId::ROOT, closure_of(&tree.root));
        assert_eq!(planned.blocks[&passed], BlockPlan::Created);
        let keeping = code_id_of(&mut interpreter, &counter, "keeping");
        assert!(declines(
            &planned,
            (tree.root.code_id, send_of(&tree.root, "keeping")),
            keeping,
            InlineDecline::CreatesABlock
        ));
        // Nothing was planned past it, which the trace says of each send there.
        let pass = code_id_of(&mut interpreter, &counter, "pass:");
        let past = (tree.root.code_id, send_of(&tree.root, "pass:"));
        let reason = InlineDecline::PastACalleeSentAfterAll;
        assert!(declines(&planned, past, pass, reason), "{planned:#?}");
        crate::jit::optimizing::build::build_inlined(&tree, &planned, Speculation::Traps);
    }

    const COPIED_INTO: &str = indoc! {"
        class CopiedInto = () (
          public apply: aBlock = (
            ^aBlock value
          )
          public twice: inner = (
            ^self apply: [inner value]
          )
          public run = (
            ^self twice: [1]
          )
        )
    "};

    #[test]
    fn a_block_copied_into_an_eliminated_block_is_eliminated() {
        let (mut interpreter, class) = run(COPIED_INTO);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let outer = closure_of(&tree.root);
        assert!(matches!(
            plan.blocks[&(ScopeId::ROOT, outer)],
            BlockPlan::Eliminated(_)
        ));
        let twice = inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "twice:"));
        let twice_snapshot = tree
            .snapshot_of(scope(&plan, twice).code_id)
            .expect("twice:'s snapshot");
        let copying = closure_of(twice_snapshot);
        let SnapshotInstruction::MakeClosure { copied, .. } =
            &twice_snapshot.instructions[copying as usize]
        else {
            panic!("a closure");
        };
        assert_eq!(copied[..], [0], "the block copies twice:'s parameter");
        assert!(matches!(
            plan.blocks[&(twice, copying)],
            BlockPlan::Eliminated(_)
        ));
        // The outer block's body is inlined inside the copying block's.
        let copying_scope = plan
            .scopes
            .iter()
            .position(|plan_scope| plan_scope.block_of == Some(twice))
            .expect("the copying block's scope");
        assert!(plan.scopes.iter().any(|plan_scope| {
            plan_scope.block_of == Some(ScopeId::ROOT)
                && plan_scope.parent.map(|(parent, _)| parent.0 as usize) == Some(copying_scope)
        }));
    }

    /// Whether `plan` declined, at `scope_code`'s send at
    /// `program_counter`, the callee `callee` for `reason`.
    fn declines(
        plan: &InliningPlan,
        (scope_code, program_counter): (CodeId, u32),
        callee: CodeId,
        reason: InlineDecline,
    ) -> bool {
        plan.declined.iter().any(|declined| {
            (
                declined.scope_code,
                declined.program_counter,
                declined.callee,
                declined.reason,
            ) == (scope_code, program_counter, Some(callee), reason)
        })
    }

    /// An observed callee is declined as such, however light.
    #[test]
    fn an_observed_callee_is_declined_as_observed() {
        let (mut interpreter, class) = run(OBSERVED);
        let generous = Limits {
            method: 10_000,
            block: 10_000,
            ..Limits::STANDARD
        };
        let tree = tree_of(&mut interpreter, &class, "run", &generous);
        let send = send_of(&tree.root, "ensure:");
        let site = tree.root.sites[send as usize].expect("a site").site;
        let [(_, CalleeFacts::Method { snapshot, .. })] =
            &tree.sites[&(tree.root.code_id, site)].arms[..]
        else {
            panic!("`ensure:` is a method");
        };
        let plan = plan_with(&tree, &generous, Speculation::Traps);
        assert!(
            declines(
                &plan,
                (tree.root.code_id, send),
                snapshot.code_id,
                InlineDecline::Observed
            ),
            "{:?}",
            plan.declined
        );
    }

    /// A callee the compile has no room left for is declined for the
    /// compile limit, not its own weight.
    #[test]
    fn a_callee_past_the_compile_limit_is_declined_for_it() {
        let (mut interpreter, class) = run(FREQUENCY);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let [outside, _] = sends_of(&tree.root, "helper:")[..] else {
            panic!("two sends of helper:");
        };
        let helper_code = code_id_of(&mut interpreter, &class, "helper:");
        let helper = tree.snapshot_of(helper_code).expect("helper:'s snapshot");
        let room_for_one = Limits {
            compile: weight_in(&tree, &tree.root) + weight_in(&tree, helper),
            ..Limits::STANDARD
        };
        let plan = plan_with(&tree, &room_for_one, Speculation::Traps);
        assert!(
            declines(
                &plan,
                (tree.root.code_id, outside),
                helper_code,
                InlineDecline::OverCompileLimit
            ),
            "{:?}",
            plan.declined
        );
    }

    /// `remember:` is taken, then dropped since its scope would create
    /// the block it hands `keep:`: the plan says so at its send.
    #[test]
    fn a_callee_dropped_for_creating_a_block_is_declined_for_it() {
        let (mut interpreter, class) = run(CREATING);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        let send = send_of(&tree.root, "remember:");
        assert!(
            declines(
                &plan,
                (tree.root.code_id, send),
                code_id_of(&mut interpreter, &class, "remember:"),
                InlineDecline::CreatesABlock
            ),
            "{:?}",
            plan.declined
        );
        // `keep:`, inlined into `remember:` and dropped with it, lies in
        // no scope of the copy: nothing is said of it.
        let keep = code_id_of(&mut interpreter, &class, "keep:");
        assert!(
            plan.declined
                .iter()
                .all(|declined| declined.callee != Some(keep)),
            "{:?}",
            plan.declined
        );
    }

    /// `twice:` values its block and stores it: the block's `value`
    /// sends, taken, are sent once the block escapes, and declined as
    /// such.
    const ESCAPING_VALUE: &str = indoc! {"
        class EscapingValue = (
          | stored |
        ) (
          public twice: aBlock = (
            stored:: aBlock.
            ^aBlock value + aBlock value
          )
          public run = (
            ^self twice: [3]
          )
        )
    "};

    #[test]
    fn a_block_taken_and_then_escaping_is_declined_as_escaping() {
        let (mut interpreter, class) = run(ESCAPING_VALUE);
        let tree = tree_of(&mut interpreter, &class, "run", &Limits::STANDARD);
        let plan = plan(&tree, Speculation::Traps);
        inlined_at(&plan, ScopeId::ROOT, send_of(&tree.root, "twice:"));
        let twice_code = code_id_of(&mut interpreter, &class, "twice:");
        let twice = tree.snapshot_of(twice_code).expect("twice:'s snapshot");
        let SnapshotInstruction::MakeClosure { block, .. } =
            tree.root.instructions[closure_of(&tree.root) as usize]
        else {
            panic!("a closure");
        };
        for send in sends_of(twice, "value") {
            assert!(
                declines(
                    &plan,
                    (twice_code, send),
                    block,
                    InlineDecline::BlockEscapes
                ),
                "{:?}",
                plan.declined
            );
        }
        assert_eq!(sends_of(twice, "value").len(), 2);
    }
}
