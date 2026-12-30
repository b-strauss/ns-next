//! The optimizing compiler's input when it inlines: the snapshot of the body it
//! compiles and, below it, what the caches recorded at each of its sends -- the
//! receivers seen, in the cache's order, and the callee each reached,
//! snapshotted in turn -- and a snapshot of every block literal of a
//! snapshotted body (`docs/design/execution.md`, "Inlining", "The snapshot tree
//! and the plan"). Taken at the run loop's safepoint, as the snapshot is, right
//! before the compile, so that the inlining plan and the graph read nothing the
//! interpreter can change.
//!
//! The tree is taken down to whatever the inlining plan under `limits`
//! could take, and no further: a method callee heavier than the most its
//! limit can grow to at its site, or whose chain's accumulated weight
//! would pass the compile's limit, or whose frame would pass the
//! register ceiling where it lies, is recorded as `CalleeFacts::Other`
//! and not walked into. The bodies are walked lightest chain first, so
//! that a body reached by several chains is walked once, from its
//! lightest, and recursion ends.
//!
//! The snapshots together hold no more ranges of dead registers than one
//! body may (`RangesLeft`), so that an image crafted for it cannot make one
//! compile hold them for a hundred bodies. A body is asked for its own only
//! where a plan could inline it, a method by its weight and a block because
//! it stands in a body walked, and one that finds too few left is called, or
//! its closure made, as a patched one is. What a body finds left is decided
//! by the walk's order alone.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::builtins::primitive::Primitive;
use crate::bytecode::leftovers::SortedRanges;
use crate::bytecode::{CallSite, CompiledCode, HEADER_REGISTERS, Instruction};
use crate::heap::{ApplicationIndex, CodeId, Heap};
use crate::interpreter::inline_cache::{
    CacheEntry, FeedbackBase, InlineCaches, SiteEntries, Target,
};
use crate::interpreter::resolve::Chain;
use crate::mixin::{AccessorKind, DispatchId, MethodFastPath, MixinMethod};

use super::plan::{Limits, weight_with};
#[cfg(any(test, ns_jit))]
use super::snapshot::SnapshotInstruction;
use super::snapshot::{Customization, RangesLeft, Snapshot};

/// What a cache entry's guard says of the receivers it was filled for:
/// the guard and the application it names, with that application's
/// chain -- its own index first, then each superclass's -- and the
/// own-slot base of each level of it, so that an inlined method entered
/// at any level -- the entry's `level` steps up -- reads its receiver's
/// own slots at fixed offsets. For a public send the application is the
/// receiver's; for a `super` or a private lexical send, whose entries
/// are keyed by the class the send starts its lookup at, it is that
/// class's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReceiverFacts {
    pub(crate) dispatch_id: DispatchId,
    pub(crate) application: ApplicationIndex,
    pub(crate) applications: Vec<ApplicationIndex>,
    pub(crate) own_slot_bases: Vec<u32>,
    /// Whether the guard is a `SmallInteger`'s, whose mixed rows with a
    /// `Float` argument machine code computes (`plan::expressed`).
    pub(crate) small_integer: bool,
    /// Whether the guard is a `Float`'s, a boxed one's and an immediate
    /// one's alike: the arm a type-case on a `Float64` value goes to
    /// (`Graph::float_guard`).
    pub(crate) float: bool,
    /// Whether the guard is `UndefinedObject`'s, `True`'s or `False`'s:
    /// that of `nil`, `true` and `false` -- and of an instance of their
    /// own class -- whose `=` machine code decides by identity
    /// (`plan::expressed`).
    pub(crate) constant: bool,
}

/// What a cache entry's target says the send reached.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CalleeFacts {
    /// A method with an activation, found `level` superclass steps up
    /// from the chain's start, snapshotted against its family's range.
    Method { snapshot: Arc<Snapshot>, level: u16 },
    /// A slot accessor of the application `level`, `field` the absolute
    /// index of its slot.
    Slot {
        field: u32,
        kind: AccessorKind,
        level: ApplicationIndex,
    },
    /// A method a send answers without an activation, or activates only
    /// when its fast path declines.
    FastPath(MethodFastPath),
    /// A primitive.
    Primitive(Primitive),
    /// What no inlining plan takes: a method past what the plan's limits
    /// allow where it is sent, a nested class's accessor, a factory, and
    /// every target a `doesNotUnderstand:` lookup found, whose activation
    /// takes the message the send reifies rather than the send's
    /// arguments.
    Other,
}

/// What a site's cache recorded, as candidates for inlining: one arm per
/// cached receiver in the cache's order -- the order the receivers were
/// first seen -- and none for a megamorphic site, which records none, nor
/// for a vacant one. A site with an entry whose receiver no registered
/// application carries -- which a live entry never has, since a
/// collection vacates every entry naming an id it gives back -- is
/// recorded as megamorphic, so that no plan takes a type-case that would
/// leave out a receiver the site saw. `private` is a lexical site's §5.9
/// decision, which says whether its guard is N's application or the
/// receiver's; false for every other site.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SiteCandidates {
    pub(crate) site: u32,
    pub(crate) megamorphic: bool,
    pub(crate) private: bool,
    pub(crate) arms: Vec<(ReceiverFacts, CalleeFacts)>,
}

/// The compiled body's snapshot and what lies below it: the candidates of
/// every send of every body walked, keyed by the body's code id and the
/// send's call-site number; the snapshot of every block literal of a
/// walked body and of every method callee, by its code id; the share of
/// its last arming each of them whose row is armed spent
/// (`jit::budget_share_of`), the estimate of how often it ran (`plan`'s
/// frequency); and, for a
/// customized root, what its key's receiver and entered application are.
#[derive(Debug, Clone)]
pub(crate) struct SnapshotTree {
    pub(crate) root: Snapshot,
    pub(crate) sites: HashMap<(CodeId, u32), SiteCandidates>,
    pub(crate) blocks: HashMap<CodeId, Snapshot>,
    pub(crate) callees: HashMap<CodeId, Arc<Snapshot>>,
    pub(crate) budgets: HashMap<CodeId, f64>,
    pub(crate) root_receiver: Option<ReceiverFacts>,
    pub(crate) root_entered: Option<ReceiverFacts>,
    /// The registers of the root's frame a block the root makes anywhere
    /// names by reference (`leftovers::named_by_any_block`), and every
    /// variable while a debugger keeps them (`Heap::keeps_every_variable`),
    /// since a block of an evaluation names those of a root that makes none
    /// too: memory such a block shares with the copy (`Graph::shared`).
    pub(crate) root_named: SortedRanges,
    /// What the snapshots left of the ranges the compile may hold.
    pub(crate) left: RangesLeft,
}

/// The registers a snapshot made without its body's code says a block may
/// name: every variable, where it makes a block that names any register.
#[cfg(test)]
pub(crate) fn named_of_snapshot(root: &Snapshot) -> SortedRanges {
    let end = if root.instructions.iter().any(SnapshotInstruction::retains) {
        root.facts.local_count
    } else {
        0
    };
    SortedRanges::from_ranges(std::iter::once(0..end).collect())
}

impl SnapshotTree {
    /// The tree of `root` alone, with no site recorded: what a compile of
    /// a body that inlines nothing plans on.
    #[cfg(test)]
    pub(crate) fn alone(root: Snapshot) -> SnapshotTree {
        SnapshotTree {
            root_named: named_of_snapshot(&root),
            root,
            sites: HashMap::new(),
            blocks: HashMap::new(),
            callees: HashMap::new(),
            budgets: HashMap::new(),
            root_receiver: None,
            root_entered: None,
            left: RangesLeft::of_a_compile(),
        }
    }

    /// The guard of a `Float`'s sends, if any site's arm or the root's
    /// receiver was recorded for one: every `Float` of a heap has the one
    /// guard (`Heap::float_dispatch_id`).
    pub(crate) fn float_guard(&self) -> Option<DispatchId> {
        self.sites
            .values()
            .flat_map(|site| site.arms.iter().map(|(receiver, _)| receiver))
            .chain(&self.root_receiver)
            .chain(&self.root_entered)
            .find(|receiver| receiver.float)
            .map(|receiver| receiver.dispatch_id)
    }

    /// The snapshot of the body `code_id` names: the root's, a method
    /// callee's or a block's.
    pub(crate) fn snapshot_of(&self, code_id: CodeId) -> Option<&Snapshot> {
        if code_id == self.root.code_id {
            return Some(&self.root);
        }
        self.callees
            .get(&code_id)
            .map(Arc::as_ref)
            .or_else(|| self.blocks.get(&code_id))
    }
}

/// A body still to walk: the weight of the lightest chain of bodies that
/// reaches it, itself included, and the register its frame would start
/// at in the physical frame. The queue orders it by the weight, and of
/// two as heavy by the order they were queued in, so that the walk is
/// deterministic.
struct Pending {
    chain_weight: u32,
    offset: u32,
    body: Rc<CompiledCode>,
    base: FeedbackBase,
}

/// The walk's state: the tree so far, the bodies still to walk, lightest
/// chain first, the code ids of the bodies walked or queued, the method
/// callees met so far (`Met`).
struct Walk<'caches> {
    caches: &'caches InlineCaches,
    limits: Limits,
    tree: SnapshotTree,
    work: BinaryHeap<Reverse<(u32, u64)>>,
    pending: HashMap<u64, Pending>,
    queued: u64,
    walked: HashSet<CodeId>,
    met: HashMap<CodeId, Met>,
}

/// A method callee the walk has met.
struct Met {
    /// Its weight (`cached_weight`) and how many registers it names.
    weight: u32,
    registers: u32,
    /// Its snapshot, until a site is light enough to inline it: its dead
    /// registers are taken then and it goes into the tree, or it is refused
    /// for having too many.
    waiting: Option<Box<Snapshot>>,
}

impl SnapshotTree {
    /// The tree of `code`, its sends' cells found from `feedback_base`,
    /// for the copy `customization` names: the root's snapshot is
    /// `Snapshot::take`'s, every callee is snapshotted against the range
    /// its entry names and every block against its home's, and the walk
    /// is bounded by what a plan under `limits` could inline (the
    /// module's comment). Every body and block is registered with `heap`
    /// if it was not yet. `None` where the root has no snapshot
    /// (`Snapshot::take`); a callee without one is `CalleeFacts::Other` and
    /// a block without one left out, called and made as a patched one is.
    pub(crate) fn take(
        code: &Rc<CompiledCode>,
        heap: &mut Heap,
        caches: &InlineCaches,
        feedback_base: FeedbackBase,
        customization: Option<Customization>,
        limits: &Limits,
    ) -> Option<SnapshotTree> {
        let left = RangesLeft::of_a_compile();
        SnapshotTree::take_within(
            left,
            code,
            heap,
            caches,
            feedback_base,
            customization,
            limits,
        )
    }

    /// `take` with `left` for its ranges of dead registers.
    fn take_within(
        mut left: RangesLeft,
        code: &Rc<CompiledCode>,
        heap: &mut Heap,
        caches: &InlineCaches,
        feedback_base: FeedbackBase,
        customization: Option<Customization>,
        limits: &Limits,
    ) -> Option<SnapshotTree> {
        let root = Snapshot::take(code, heap, caches, feedback_base, customization, &mut left)?;
        let root_weight = cached_weight(caches, &root);
        #[cfg(ns_jit)]
        let root_named = {
            let named = if root.instructions.iter().any(SnapshotInstruction::retains) {
                crate::bytecode::leftovers::named_by_any_block(code)
            } else {
                SortedRanges::default()
            };
            if heap.keeps_every_variable() {
                // A block of an evaluation names any of them, whatever blocks
                // the body makes, and has the frame keep its registers
                // (`evaluation::opened_for`); the frame's return keeps them all
                // (`Heap::keep_registers`).
                let first = code.argument_count.saturating_add(HEADER_REGISTERS);
                let variables = first..code.local_count.max(first);
                let named = named.iter().cloned();
                SortedRanges::from_ranges(named.chain([variables]).collect())
            } else {
                named
            }
        };
        #[cfg(not(ns_jit))]
        let root_named = SortedRanges::default();
        let root_receiver = customization
            .and_then(|customization| receiver_facts(heap, customization.key.receiver));
        let root_entered =
            customization.and_then(|customization| receiver_facts(heap, customization.key.entered));
        let mut walk = Walk {
            caches,
            limits: *limits,
            walked: HashSet::from([root.code_id]),
            met: HashMap::new(),
            tree: SnapshotTree {
                root,
                sites: HashMap::new(),
                blocks: HashMap::new(),
                callees: HashMap::new(),
                budgets: HashMap::new(),
                root_receiver,
                root_entered,
                root_named,
                left,
            },
            work: BinaryHeap::new(),
            pending: HashMap::new(),
            queued: 0,
        };
        walk.queue(Rc::clone(code), feedback_base, root_weight, 0);
        while let Some(Reverse((_, order))) = walk.work.pop() {
            let pending = walk
                .pending
                .remove(&order)
                .expect("internal: every queued body is pending");
            walk.body(&pending, heap);
        }
        Some(walk.tree)
    }
}

impl Walk<'_> {
    fn queue(
        &mut self,
        body: Rc<CompiledCode>,
        base: FeedbackBase,
        chain_weight: u32,
        offset: u32,
    ) {
        let order = self.queued;
        self.queued += 1;
        self.work.push(Reverse((chain_weight, order)));
        self.pending.insert(
            order,
            Pending {
                chain_weight,
                offset,
                body,
                base,
            },
        );
    }

    /// Records the candidates of each send of the pending body and
    /// snapshots each of its block literals, queueing every body below it
    /// not walked yet that a plan could still inline.
    fn body(&mut self, pending: &Pending, heap: &mut Heap) {
        let body = &pending.body;
        let base = pending.base;
        let body_id = heap.code_id(body);
        let instructions = body.instructions();
        let block_registers = block_registers(body, &instructions);
        for instruction in &instructions {
            if let Instruction::MakeClosure { code: block, .. } = instruction {
                // A block a breakpoint patched is neither inlined nor
                // eliminated: its closure is made and runs the block's
                // own code, which exits at the patch for the interpreter
                // to stop there.
                if block.has_patches() {
                    continue;
                }
                let block_id = heap.code_id(block);
                if self.walked.insert(block_id) {
                    // A block's sends are sites of its home's family.
                    let Some(snapshot) =
                        Snapshot::take(block, heap, self.caches, base, None, &mut self.tree.left)
                    else {
                        continue;
                    };
                    let block_weight = pending
                        .chain_weight
                        .saturating_add(cached_weight(self.caches, &snapshot));
                    self.record_budget(block, block_id, heap);
                    self.tree.blocks.insert(block_id, snapshot);
                    if block_weight <= self.limits.compile {
                        self.queue(Rc::clone(block), base, block_weight, pending.offset);
                    }
                }
            } else if let Some(site) = instruction.call_site() {
                let (argument_base, sources) = instruction
                    .argument_slots()
                    .expect("internal: a send names its argument slots");
                let block_arguments = sources
                    .iter()
                    .filter(|source| block_registers.contains(source))
                    .count();
                let send_site = Site {
                    chain_weight: pending.chain_weight,
                    offset: pending.offset + u32::from(argument_base),
                    block_arguments: u32::try_from(block_arguments)
                        .expect("internal: a send takes at most 255 arguments"),
                };
                let entries = self.caches.entries_of(base, body.family_size, site);
                let private = match &entries {
                    SiteEntries::Monomorphic(entry) => target_is_private(&entry.target),
                    SiteEntries::Polymorphic(slots) => {
                        slots.iter().any(|slot| target_is_private(&slot.target))
                    }
                    SiteEntries::Megamorphic | SiteEntries::Vacant => false,
                };
                let arms = match entries {
                    SiteEntries::Vacant => Some(Vec::new()),
                    SiteEntries::Megamorphic => None,
                    SiteEntries::Monomorphic(entry) => {
                        self.arm(entry, &send_site, heap).map(|arm| vec![arm])
                    }
                    SiteEntries::Polymorphic(slots) => slots
                        .iter()
                        .filter(|slot| !matches!(slot.target, Target::Vacant))
                        .map(|slot| self.arm(slot, &send_site, heap))
                        .collect(),
                };
                let candidates = SiteCandidates {
                    site: site.number,
                    megamorphic: arms.is_none(),
                    private,
                    arms: arms.unwrap_or_default(),
                };
                self.tree.sites.insert((body_id, site.number), candidates);
            }
        }
    }

    /// The arm of `entry` at `send_site`: its receiver and its callee;
    /// `None` when no registered application carries its guard.
    fn arm(
        &mut self,
        entry: &CacheEntry,
        send_site: &Site,
        heap: &mut Heap,
    ) -> Option<(ReceiverFacts, CalleeFacts)> {
        let receiver = receiver_facts(heap, entry.guard)?;
        let callee = match &entry.target {
            Target::Method { chain, .. }
            | Target::Slot { chain, .. }
            | Target::Primitive { chain, .. }
                if does_not_understand(*chain) =>
            {
                CalleeFacts::Other
            }
            Target::Method {
                method,
                feedback_base,
                level,
                ..
            } => match method.fast_path() {
                Some(fast_path) => CalleeFacts::FastPath(fast_path),
                None => self.method(method, *feedback_base, *level, send_site, heap),
            },
            Target::Slot {
                field, kind, level, ..
            } => CalleeFacts::Slot {
                field: *field,
                kind: *kind,
                level: *level,
            },
            Target::Primitive { primitive, .. } => CalleeFacts::Primitive(*primitive),
            Target::NestedClass { .. }
            | Target::Factory { .. }
            | Target::Initializer { .. }
            | Target::Vacant
            | Target::Polymorphic { .. }
            | Target::Megamorphic { .. } => CalleeFacts::Other,
        };
        Some((receiver, callee))
    }

    /// The method callee `method`, whose family's range is at `base`, sent
    /// at `send_site`: its snapshot, taken once whatever number of sites reach
    /// it and only where its weight lets a plan inline it, and the body
    /// queued for the walk -- or `Other` when no plan
    /// could inline it there (the module's comment). Its body is
    /// registered with the method, so that an exit inside its inlined
    /// scope names the frame it materializes there by its method
    /// (`jit::materialize`).
    fn method(
        &mut self,
        method: &Rc<MixinMethod>,
        base: FeedbackBase,
        level: u16,
        send_site: &Site,
        heap: &mut Heap,
    ) -> CalleeFacts {
        let code = &method.code;
        // A callee a breakpoint patched is called, never inlined: its own
        // code exits at the patch for the interpreter to stop there.
        if code.has_patches() {
            return CalleeFacts::Other;
        }
        let code_id = heap.code_id_of_method(method);
        if !self.met.contains_key(&code_id) {
            let snapshot = Snapshot::without_dead_sets(code, heap, self.caches, base, None);
            self.record_budget(code, code_id, heap);
            self.met.insert(
                code_id,
                Met {
                    weight: cached_weight(self.caches, &snapshot),
                    registers: u32::try_from(snapshot.register_count()).unwrap_or(u32::MAX),
                    waiting: Some(Box::new(snapshot)),
                },
            );
        }
        let Some(met) = self.met.get_mut(&code_id) else {
            unreachable!("internal: the callee was just met")
        };
        let callee_weight = met.weight;
        let limit = self.limits.method.saturating_add(
            self.limits
                .block_argument_bonus
                .saturating_mul(send_site.block_arguments),
        );
        let chain_weight = send_site.chain_weight.saturating_add(callee_weight);
        let extent = send_site.offset.saturating_add(met.registers);
        if callee_weight > limit
            || chain_weight > self.limits.compile
            || extent > u32::from(u16::MAX)
        {
            return CalleeFacts::Other;
        }
        if let Some(mut snapshot) = met.waiting.take()
            && snapshot.take_dead_sets(code, heap, &mut self.tree.left)
        {
            self.tree.callees.insert(code_id, Arc::from(snapshot));
        }
        let Some(snapshot) = self.tree.callees.get(&code_id).cloned() else {
            return CalleeFacts::Other;
        };
        if self.walked.insert(code_id) {
            self.queue(Rc::clone(code), base, chain_weight, send_site.offset);
        }
        CalleeFacts::Method { snapshot, level }
    }

    /// Records what is left of `code`'s optimization budget, if its row
    /// is armed: how often its baseline code ran.
    #[cfg_attr(
        not(ns_jit),
        expect(unused_variables, reason = "no budget without a JIT")
    )]
    fn record_budget(&mut self, code: &Rc<CompiledCode>, code_id: CodeId, heap: &Heap) {
        #[cfg(ns_jit)]
        if let Some(share) = crate::jit::budget_share_of(heap, code) {
            self.tree.budgets.insert(code_id, share);
        }
    }
}

/// Where a send lies in the walk: the accumulated weight of its body's
/// lightest chain, the register its callee's frame would start at, and
/// how many of its arguments may be a block made in the compile.
struct Site {
    chain_weight: u32,
    offset: u32,
    block_arguments: u32,
}

/// The registers of `body` that may hold a block the compile makes: each
/// a `MakeClosure` writes, and every parameter and copied value, which
/// an inlining sender may have filled with one -- an over-estimate, so
/// that the walk never leaves out a callee the bonus for a block
/// argument would let the plan take.
fn block_registers(body: &CompiledCode, instructions: &[Instruction]) -> HashSet<u16> {
    let mut registers: HashSet<u16> = instructions
        .iter()
        .filter_map(|instruction| match instruction {
            Instruction::MakeClosure { destination, .. } => Some(*destination),
            _ => None,
        })
        .collect();
    registers.extend(0..body.argument_count);
    let copied_start = body.argument_count.saturating_add(HEADER_REGISTERS);
    registers.extend(copied_start..copied_start.saturating_add(body.copied_count));
    registers
}

/// `snapshot`'s weight as the plan weighs it (`plan::weight_in`): a send
/// whose site's cache reached only slot accessors and method fast paths
/// is cheap.
fn cached_weight(caches: &InlineCaches, snapshot: &Snapshot) -> u32 {
    let cheap = |entry: &CacheEntry| match &entry.target {
        Target::Method { method, chain, .. } => {
            method.fast_path().is_some() && !does_not_understand(*chain)
        }
        Target::Slot { chain, .. } => !does_not_understand(*chain),
        _ => false,
    };
    weight_with(snapshot, |site| {
        match caches.entries_of(
            snapshot.feedback_base,
            snapshot.facts.family_size,
            CallSite { number: site },
        ) {
            SiteEntries::Monomorphic(entry) => cheap(entry),
            SiteEntries::Polymorphic(slots) => {
                let live: Vec<&CacheEntry> = slots
                    .iter()
                    .filter(|slot| !matches!(slot.target, Target::Vacant))
                    .collect();
                !live.is_empty() && live.into_iter().all(cheap)
            }
            SiteEntries::Megamorphic | SiteEntries::Vacant => false,
        }
    })
}

/// Whether `chain` is a `doesNotUnderstand:` lookup's, whose target the
/// plan never takes.
fn does_not_understand(chain: Chain) -> bool {
    matches!(
        chain,
        Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand
    )
}

/// Whether `target` stands at a private lexical site (§5.9), whose guard
/// is N's application.
fn target_is_private(target: &Target) -> bool {
    match target {
        Target::Polymorphic { private, .. } | Target::Megamorphic { private } => *private,
        Target::Method { chain, .. }
        | Target::Slot { chain, .. }
        | Target::NestedClass { chain, .. }
        | Target::Primitive { chain, .. }
        | Target::Factory { chain, .. } => *chain == Chain::Private,
        Target::Vacant | Target::Initializer { .. } => false,
    }
}

/// What the guard `guard` says of its receivers (`ReceiverFacts`); `None`
/// when no registered application carries it, or a level's own-slot base
/// passes `u32`, which no field index reaches.
fn receiver_facts(heap: &Heap, guard: DispatchId) -> Option<ReceiverFacts> {
    let index = heap.application_of_dispatch_id(guard)?;
    let mut own_slot_bases = Vec::new();
    let mut applications = Vec::new();
    let mut level = heap.application(index);
    while let Some(application) = level {
        own_slot_bases.push(u32::try_from(application.own_slot_base).ok()?);
        applications.push(application.index);
        level = application.superclass.clone();
    }
    Some(ReceiverFacts {
        dispatch_id: guard,
        application: index,
        applications,
        own_slot_bases,
        small_integer: heap.dispatch_id(crate::heap::Value::small_integer(0)) == guard,
        float: heap.float_dispatch_id() == guard,
        constant: [
            crate::heap::Value::nil(),
            crate::heap::Value::boolean(true),
            crate::heap::Value::boolean(false),
        ]
        .into_iter()
        .any(|constant| heap.dispatch_id(constant) == guard),
    })
}

#[cfg(test)]
mod tests {
    #[cfg(debug_assertions)]
    use crate::StressMode;
    use indoc::indoc;

    use super::{CalleeFacts, SiteCandidates, SnapshotTree};
    use crate::interpreter::inline_cache::MethodSide;
    use crate::jit::optimizing::plan::Limits;
    use crate::{HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol};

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
        let resolved = crate::resolve(module, source.into(), SourceOrigin::File("tree.ns".into()))
            .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        // The run's feedback is what the tree reads: the stress mode
        // `CLEAR_CACHES` would vacate it at the run's safepoints.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::ClearCaches, false);
        // A body the stress mode `PATCH_STATEMENTS` patched is neither
        // optimized nor inlined, and its baseline code exits at every
        // statement.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::PatchStatements, false);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        (interpreter, class)
    }

    /// The tree of `selector`'s body on `class`'s instance side, against
    /// its family's range, every method callee up to the method limit
    /// `weight_limit` snapshotted.
    fn tree_of(
        interpreter: &mut Interpreter,
        class: &Root,
        selector: &str,
        weight_limit: u32,
    ) -> SnapshotTree {
        let left = super::RangesLeft::of_a_compile();
        tree_within(left, interpreter, class, selector, weight_limit)
            .expect("a compiled body is snapshotted")
    }

    /// `tree_of` with `left` for its ranges of dead registers.
    fn tree_within(
        left: super::RangesLeft,
        interpreter: &mut Interpreter,
        class: &Root,
        selector: &str,
        weight_limit: u32,
    ) -> Option<SnapshotTree> {
        interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            SnapshotTree::take_within(
                left,
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &Limits {
                    method: weight_limit,
                    ..Limits::STANDARD
                },
            )
        })
    }

    /// The candidates of the root's sites that cached something, in the
    /// order of their site numbers.
    fn root_sites_with_arms(tree: &SnapshotTree) -> Vec<&SiteCandidates> {
        let mut sites: Vec<&SiteCandidates> = tree
            .sites
            .iter()
            .filter(|((code_id, _), candidates)| {
                *code_id == tree.root.code_id && !candidates.arms.is_empty()
            })
            .map(|(_, candidates)| candidates)
            .collect();
        sites.sort_by_key(|candidates| candidates.site);
        sites
    }

    /// The name of the mixin of the application `index` names.
    fn mixin_name(interpreter: &mut Interpreter, index: crate::heap::ApplicationIndex) -> Symbol {
        interpreter.enter(|mutator| {
            mutator
                .heap
                .application(index)
                .expect("a live application")
                .mixin
                .name
        })
    }

    /// How many ranges of dead registers the snapshots of `tree` hold.
    fn ranges_held(tree: &SnapshotTree) -> u64 {
        std::iter::once(&tree.root)
            .chain(tree.blocks.values())
            .chain(tree.callees.values().map(std::sync::Arc::as_ref))
            .flat_map(|snapshot| std::iter::once(&snapshot.dead).chain(&snapshot.nilled))
            .map(|sets| sets.range_count())
            .sum()
    }

    /// One compile holds no more ranges of dead registers than one body may,
    /// however many blocks a crafted root makes: neither where each block's
    /// answers are few and joined from thousands, nor where they are many,
    /// so that the blocks past the limit are left out.
    // spec: image.untrusted
    #[test]
    fn a_compile_s_dead_registers_are_bounded_over_all_its_bodies() {
        use std::rc::Rc;

        use crate::bytecode::leftovers::ANSWER_LIMIT;
        use crate::bytecode::leftovers::tests::{
            a_block_tainted_in_stripes, a_method_making, dead_in_stripes,
        };
        use crate::bytecode::{CodeKind, CompiledCode};
        use crate::interpreter::inline_cache::FeedbackBase;

        let taken = |blocks: Vec<CompiledCode>| {
            let root = Rc::new(a_method_making(blocks.into_iter().map(Rc::new).collect()));
            Interpreter::bootstrap_with(Lowering::Optimized).enter(|mutator| {
                let tree = SnapshotTree::take(
                    &root,
                    &mut mutator.heap,
                    &mutator.caches,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    &Limits::STANDARD,
                )
                .expect("the root's own registers are few");
                (tree.blocks.len(), ranges_held(&tree))
            })
        };
        let (blocks, held) = taken((0..8).map(|_| a_block_tainted_in_stripes(59)).collect());
        assert_eq!(blocks, 8, "their answers are few");
        assert!(held < 100_000, "eight blocks hold {held} ranges");

        let wide = || dead_in_stripes(CodeKind::Block, 1_400);
        let (blocks, one) = taken(vec![wide()]);
        assert_eq!(blocks, 1);
        assert!(one > 1_000_000, "one block holds {one} ranges");
        let (blocks, held) = taken((0..6).map(|_| wide()).collect());
        assert!(held <= ANSWER_LIMIT, "{blocks} blocks hold {held}");
        assert_eq!(blocks as u64, ANSWER_LIMIT / one, "as many as fit");
    }

    /// What a compile's bodies hold counts both forms of a body that makes a
    /// block reading its registers by reference, and the limit holds over
    /// them.
    // spec: image.untrusted
    #[test]
    fn both_forms_of_a_body_s_dead_registers_count_against_the_compile() {
        use std::rc::Rc;

        use crate::bytecode::leftovers::ANSWER_LIMIT;
        use crate::bytecode::leftovers::tests::{a_method_making, retaining_in_stripes};
        use crate::interpreter::inline_cache::FeedbackBase;

        let root = Rc::new(a_method_making(
            (0..6)
                .map(|_| Rc::new(retaining_in_stripes(1_400)))
                .collect(),
        ));
        Interpreter::bootstrap_with(Lowering::Optimized).enter(|mutator| {
            let tree = SnapshotTree::take(
                &root,
                &mut mutator.heap,
                &mutator.caches,
                FeedbackBase::NOT_ASSIGNED,
                None,
                &Limits::STANDARD,
            )
            .expect("the root's own registers are few");
            let (mut wide, mut nilled) = (0, 0);
            for block in tree.blocks.values() {
                if let Some(form) = &block.nilled {
                    wide += 1;
                    nilled += form.range_count();
                }
            }
            assert!(wide > 0, "a wide block fits");
            assert!(nilled > 500_000, "the second form holds {nilled} ranges");
            let held = ranges_held(&tree);
            assert!(held <= ANSWER_LIMIT, "{wide} blocks hold {held}");
        });
    }

    /// A cached callee whose dead registers are more than the bodies before
    /// it left the compile is no callee of the tree: its site sends to it.
    // spec: image.untrusted
    #[test]
    fn a_callee_past_what_is_left_of_the_compile_is_called() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let whole = tree_of(&mut interpreter, &class, "run", 1_000);
        let ranges = |snapshot: &super::Snapshot| -> u64 {
            snapshot.dead.range_count()
                + snapshot
                    .nilled
                    .as_ref()
                    .map_or(0, |nilled| nilled.range_count())
        };
        let root = ranges(&whole.root);
        let callee: u64 = whole.callees.values().map(|callee| ranges(callee)).sum();
        assert!(callee > 0, "the callee has dead registers");
        for (left, fits) in [(root + callee, true), (root + callee - 1, false)] {
            let left = super::RangesLeft::with(left);
            let tree =
                tree_within(left, &mut interpreter, &class, "run", 1_000).expect("the root fits");
            assert_eq!(tree.callees.len(), usize::from(fits));
            let sites = root_sites_with_arms(&tree);
            let [candidates] = sites.as_slice() else {
                panic!("one site of the root cached its callee");
            };
            let (_, facts) = &candidates.arms[0];
            assert_eq!(
                matches!(facts, CalleeFacts::Method { .. }),
                fits,
                "{facts:?}"
            );
            assert_eq!(matches!(facts, CalleeFacts::Other), !fits, "{facts:?}");
        }
    }

    /// A method no plan could inline for its weight is asked for no dead
    /// registers, and is no callee of the tree.
    // spec: image.untrusted
    #[test]
    fn a_callee_too_heavy_to_inline_is_not_snapshotted() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        for (limit, callees) in [(0, 0), (1_000, 1)] {
            let tree = tree_of(&mut interpreter, &class, "run", limit);
            assert_eq!(tree.callees.len(), callees, "within {limit}");
        }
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
    fn a_monomorphic_site_s_callee_is_snapshotted_with_its_receiver() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "run", 1_000);
        let sites = root_sites_with_arms(&tree);
        let [candidates] = sites.as_slice() else {
            panic!("one site of the root cached its callee");
        };
        assert!(!candidates.megamorphic);
        assert_eq!(candidates.arms.len(), 1);
        let (receiver, callee) = &candidates.arms[0];
        let CalleeFacts::Method { snapshot, level } = callee else {
            panic!("the callee is a method");
        };
        assert_eq!(*level, 0, "the receiver's own class defines it");
        let helper = interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern("helper:"),
            )
            .expect("the method");
            mutator.heap.code_id(&code)
        });
        assert_eq!(snapshot.code_id, helper);
        assert_eq!(
            mixin_name(&mut interpreter, receiver.application),
            Symbol::intern("Monomorphic")
        );
        assert!(
            !receiver.own_slot_bases.is_empty(),
            "a base per level of the receiver's chain"
        );
        // The callee's own sites are in the tree, keyed by its code id.
        assert!(tree.sites.keys().any(|(code_id, _)| *code_id == helper));
    }

    /// Five classes answering `answer`, sent at one site of `probe:`: the
    /// first two of them make it polymorphic, all five megamorphic.
    fn receivers(count: usize) -> String {
        let names = ["A", "B", "C", "D", "E"];
        let classes: String = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                format!(
                    "  class {name} = () (\n    public answer = (\n      ^{index}\n    )\n  )\n"
                )
            })
            .collect();
        let probes: String = names[..count]
            .iter()
            .map(|name| format!("    probe: {name} new.\n"))
            .collect();
        format!(
            "class Receivers = () (\n{classes}  public probe: object = (\n    ^object answer\n  )\n  public run = (\n{probes}    ^0\n  )\n)\n"
        )
    }

    /// The arms of `probe:`'s one send.
    fn probe_candidates(tree: &SnapshotTree) -> &SiteCandidates {
        let sites: Vec<&SiteCandidates> = tree
            .sites
            .iter()
            .filter(|((code_id, _), _)| *code_id == tree.root.code_id)
            .map(|(_, candidates)| candidates)
            .collect();
        let [candidates] = sites.as_slice() else {
            panic!("probe: has one send");
        };
        candidates
    }

    #[test]
    fn a_polymorphic_site_keeps_its_cache_order() {
        let (mut interpreter, class) = run(&receivers(2));
        let tree = tree_of(&mut interpreter, &class, "probe:", 1_000);
        let candidates = probe_candidates(&tree);
        assert!(!candidates.megamorphic);
        let names: Vec<Symbol> = candidates
            .arms
            .iter()
            .map(|(receiver, _)| mixin_name(&mut interpreter, receiver.application))
            .collect();
        assert_eq!(names, vec![Symbol::intern("A"), Symbol::intern("B")]);
        for (receiver, callee) in &candidates.arms {
            assert_eq!(
                interpreter.application_of_dispatch_id(receiver.dispatch_id),
                Some(receiver.application)
            );
            assert!(matches!(callee, CalleeFacts::Method { .. }));
        }
    }

    #[test]
    fn a_megamorphic_site_has_no_arms() {
        let (mut interpreter, class) = run(&receivers(5));
        let tree = tree_of(&mut interpreter, &class, "probe:", 1_000);
        let candidates = probe_candidates(&tree);
        assert!(candidates.megamorphic);
        assert!(candidates.arms.is_empty());
    }

    /// `twice:`'s body holds a block literal, and `run` sends it at two
    /// sites: the block is snapshotted once, under its own code id.
    const ONE_BLOCK: &str = indoc! {"
        class OneBlock = () (
          public twice: number = (
            ^[:each | each + number] value: number
          )
          public run = (
            ^(self twice: 1) + (self twice: 2)
          )
        )
    "};

    #[test]
    fn a_block_literal_is_snapshotted_once() {
        let (mut interpreter, class) = run(ONE_BLOCK);
        let tree = tree_of(&mut interpreter, &class, "run", 1_000);
        let callees: Vec<_> = root_sites_with_arms(&tree)
            .into_iter()
            .filter_map(|candidates| match &candidates.arms[..] {
                [(_, CalleeFacts::Method { snapshot, .. })] => Some(snapshot.code_id),
                _ => None,
            })
            .collect();
        assert_eq!(callees.len(), 2, "both sends snapshotted `twice:`");
        assert_eq!(callees[0], callees[1]);
        assert_eq!(tree.blocks.len(), 1, "one block literal, snapshotted once");
        let (block_id, block) = tree.blocks.iter().next().expect("the block");
        assert_eq!(block.code_id, *block_id);
        assert_eq!(block.facts.kind, crate::bytecode::CodeKind::Block);
    }

    #[test]
    fn a_callee_past_the_limit_is_other() {
        let (mut interpreter, class) = run(MONOMORPHIC);
        let tree = tree_of(&mut interpreter, &class, "run", 1);
        let sites = root_sites_with_arms(&tree);
        let [candidates] = sites.as_slice() else {
            panic!("one site of the root cached its callee");
        };
        assert!(matches!(candidates.arms[..], [(_, CalleeFacts::Other)]));
    }
}
