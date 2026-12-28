//! The interpreter's step state at rest: a `Mutator` no step is running in.
//! `enter` lends it out for one step and takes it back
//! (`docs/design/memory.md`, "The brand"). What a step can do is
//! `Mutator`'s; what happens between steps -- the safepoint's move, the
//! host roots of immediates -- is here and in `Interpreter`, which no step
//! can reach.
//!
//! A child of `heap`, so that the heap module keeps building and moving a
//! heap to itself: `World` builds the only one an interpreter has, and moves
//! it only while no `Mutator` is lent out.

use crate::compiler::Lowering;
use crate::hash::IdentityMap;
use crate::heap::{ForwardRefusal, Heap, Root};
use crate::interpreter::Mutator;
use crate::types::{ClassReference, FrameReference, ObjectReference, Value};

/// What the step state holds beside the heap that names objects: the
/// bootstrap's builtin classes, the `platform` singleton, the VM mirror,
/// the kernel, the shipped modules' instances and the depth limit's
/// reserve. Marking, forwarding and
/// scavenging all trace it through this one `Trace` impl, so that a root
/// added later is named once and reached by all three.
pub(crate) struct StepRoots<'state, 'gc> {
    builtin_classes: &'state mut Vec<ClassReference<'gc>>,
    platform_singleton: &'state mut Option<Value<'gc>>,
    vm_mirror: &'state mut Option<Value<'gc>>,
    kernel: &'state mut Option<Value<'gc>>,
    shipped_world: &'state mut crate::interpreter::shipped_world::ShippedWorld<'gc>,
    depth_reserve: &'state mut Option<FrameReference<'gc>>,
}

impl crate::trace::Trace for StepRoots<'_, '_> {
    fn trace<T: crate::trace::Tracer>(&mut self, tracer: &mut T) {
        let StepRoots {
            builtin_classes,
            platform_singleton,
            vm_mirror,
            kernel,
            shipped_world,
            depth_reserve,
        } = self;
        for class in builtin_classes.iter_mut() {
            tracer.object(class);
        }
        if let Some(platform) = platform_singleton.as_mut() {
            tracer.value(platform);
        }
        if let Some(mirror) = vm_mirror.as_mut() {
            tracer.value(mirror);
        }
        if let Some(kernel) = kernel.as_mut() {
            tracer.value(kernel);
        }
        shipped_world.trace(tracer);
        if let Some(frame) = depth_reserve.as_mut() {
            tracer.frame(frame);
        }
    }
}

/// The heap and the step roots, borrowed side by side out of one mutator,
/// so that a tracer the heap lends out can reach the roots it does not own.
fn split<'state, 'gc>(
    mutator: &'state mut Mutator<'gc>,
) -> (&'state mut Heap<'gc>, StepRoots<'state, 'gc>) {
    let Mutator {
        heap,
        builtin_classes,
        platform_singleton,
        vm_mirror,
        kernel,
        shipped_world,
        depth_reserve,
        ..
    } = mutator;
    (
        heap,
        StepRoots {
            builtin_classes,
            platform_singleton,
            vm_mirror,
            kernel,
            shipped_world,
            depth_reserve,
        },
    )
}

/// What a bulk forward vacates of the inline caches once it has
/// forwarded (`forward_identity`).
pub(crate) enum Invalidation<'a> {
    /// Every entry, traced for the cause: a bulk forward of any objects
    /// may forward the receivers of any entry.
    Everything(crate::trace_events::VacateCause),
    /// The entries naming these ids, traced for an edit
    /// (`inline_cache::vacate_stale`): an install forwards only instances
    /// of the classes it re-applied, which are what every other entry it
    /// changes names too.
    Stale(&'a super::reclaim::StaleIds),
}

/// Forwards every object of `old` to the object of `new` at the same index
/// (`Heap::forward_identity`), then what the step state holds beside the
/// heap (`StepRoots`), then vacates the inline cache entries `invalidation`
/// names, decided for receivers that are now forwarders.
/// Inside a step: nothing
/// moves, so no handle a caller holds goes stale but one naming an object
/// of `old`, and the VM mirror's leaf holds none. The optimized code the
/// forward makes stale is the caller's to invalidate: the mirror leaf
/// frees all of it (`jit::invalidate_all_optimized`), an install only the
/// copies of the classes it rebuilt (`jit::invalidate_applications`).
pub(crate) fn forward_identity<'gc>(
    mutator: &mut Mutator<'gc>,
    old: &[ObjectReference<'gc>],
    new: &[ObjectReference<'gc>],
    invalidation: Invalidation<'_>,
) -> Result<(), ForwardRefusal> {
    use crate::trace::Trace;
    // The frames that stand hold objects to forward as every other does.
    #[cfg(ns_jit)]
    crate::jit::standing::describe_held(mutator);
    let (heap, mut roots) = split(mutator);
    let forwarded =
        (heap.forward_identity(old, new)).map(|mut forwarder| roots.trace(&mut forwarder));
    #[cfg(ns_jit)]
    crate::jit::standing::forget_held(mutator);
    forwarded?;
    mutator.rewrite_machine_classes();
    match invalidation {
        Invalidation::Everything(cause) => {
            crate::interpreter::inline_cache::vacate_every_cache(mutator, cause);
        }
        Invalidation::Stale(stale) => {
            crate::interpreter::inline_cache::vacate_stale(mutator, stale);
        }
    }
    Ok(())
}

pub(crate) struct World {
    mutator: Mutator<'static>,
}

impl World {
    /// A bootstrapped world: every builtin class built, nothing else.
    pub(crate) fn new(
        lowering: Lowering,
        shipped_code_path: crate::shipped_code::ShippedCodePath,
    ) -> World {
        let layout = crate::heap::layout::Layout::new();
        let stress = crate::stress::Stress::from_environment();
        let mut world = World {
            mutator: Mutator {
                heap: Heap::new_in(&layout),
                builtin_classes: Vec::new(),
                platform_singleton: None,
                vm_mirror: None,
                kernel: None,
                shipped_world: crate::interpreter::shipped_world::ShippedWorld::default(),
                value_equality_method: None,
                value_hash_method: None,
                value_mixin: None,
                behavior_mixin: None,
                metaclasses_ready: false,
                host_factory_bodies: std::collections::HashMap::new(),
                applications: IdentityMap::default(),
                metaclass_mixins: crate::interpreter::MetaclassMixins::default(),
                #[cfg(debug_assertions)]
                creations_in_progress: 0,
                lowering,
                shipped_code_path,
                dispatch_ids: crate::heap::DispatchIdAllocator::new(),
                next_creation_serial: 1,
                caches: crate::interpreter::inline_cache::InlineCaches::new_in(&layout),
                jit: crate::jit::JitState::new_in(&layout, &stress),
                unhandled_exceptions_to_resume: 0,
                last_unhandled_stack: Vec::new(),
                last_unhandled_compiled: Vec::new(),
                depth_reserve: None,
                taking_depth_reserve: false,
                futures_made: false,
                debug_metadata: crate::debugger::metadata::Cache::default(),
                breakpoints: crate::debugger::breakpoints::Breakpoints::default(),
                stepping: None,
                mixin_reclaim: crate::interpreter::MixinReclaimMemo::default(),
                reclaim_buffers: crate::interpreter::ReclaimBuffers::default(),
                install_epoch: 0,
                prepared_install: None,
                stress,
                #[cfg(debug_assertions)]
                booting: true,
            },
        };
        let machine_words = world.mutator.heap.machine_words_handle();
        world.mutator.jit.share_machine_words(machine_words);
        world.rotate_deoptimization_countdown();
        let Mutator { jit, stress, .. } = &mut world.mutator;
        stress.arm_invalidation_count(jit.machine_words());
        world.enter(|mutator| mutator.bootstrap_builtin_classes());
        world
    }

    /// Lends the step state out for `body` as a `Mutator<'gc>`, where `'gc` is
    /// a lifetime only `body` can name -- gc-arena's `Arena::mutate`, without
    /// its cast. The state rests as `Mutator<'static>` and is handed over as
    /// it is: the compiler checks `body` once for every `'gc`, so `body` can
    /// never assume the brand is `'static`, and so can neither let a branded
    /// value out (`R` is chosen outside the `for<'gc>`) nor keep one in a
    /// host's field. That is the whole guarantee, and no conversion of the
    /// state is needed for it. The run loop makes one entry per stretch
    /// between two safepoints and a host one per read, so this must inline
    /// away.
    #[inline(always)]
    pub(crate) fn enter<R>(&mut self, body: impl for<'gc> FnOnce(&mut Mutator<'gc>) -> R) -> R {
        body(&mut self.mutator)
    }

    /// How many activations are live; `Interpreter::run_from_host` checks a
    /// run leaves it where it found it.
    pub(crate) fn activation_depth(&self) -> usize {
        self.mutator.heap.activation_depth()
    }

    /// How many activations are suspended into their frames;
    /// `Interpreter::run_from_host` checks none outlives its run.
    pub(crate) fn suspension_count(&self) -> usize {
        self.mutator.heap.suspension_count()
    }

    /// How many running activations hold a continuation other than
    /// `Continuation::Deliver`; `Interpreter::run_from_host` checks none
    /// outlives its run.
    pub(crate) fn continuation_count(&self) -> usize {
        self.mutator.heap.continuation_count()
    }

    pub(crate) fn clear_safepoint_request(&mut self) {
        self.mutator.heap.clear_safepoint_request();
    }

    /// Whether the space has reached its limit since the last collection
    /// (`Interpreter::safepoint`). Separate from `safepoint_requested`,
    /// which a stress mode also holds set for its own reasons.
    #[inline(always)]
    pub(crate) fn collection_requested(&self) -> bool {
        self.mutator.heap.collection_requested()
    }

    /// Whether a compile found the code zone full since its last
    /// compaction (`Interpreter::safepoint`).
    pub(crate) fn code_zone_compaction_requested(&self) -> bool {
        self.mutator.jit.compaction_requested()
    }

    /// Sets `FORCE_DEOPTS`'s countdown to the next it draws, at the run loop's
    /// safepoint (`Stress::rotate_deoptimization_countdown`); nothing outside
    /// the mode.
    pub(crate) fn rotate_deoptimization_countdown(&mut self) {
        let Mutator { jit, stress, .. } = &mut self.mutator;
        stress.rotate_deoptimization_countdown(jit.machine_words());
    }

    /// The stress modes, for the run loop's safepoint.
    #[cfg(debug_assertions)]
    pub(crate) fn stress(&self) -> &crate::stress::Stress {
        &self.mutator.stress
    }

    /// `stress`, to be switched and told of a safepoint.
    #[cfg(debug_assertions)]
    pub(crate) fn stress_mut(&mut self) -> &mut crate::stress::Stress {
        &mut self.mutator.stress
    }

    /// `DISCARD_OPTIMIZED`'s round, when the countdown its optimized code
    /// spends says one is due (`jit::invalidate_optimized_for_stress`). Nothing
    /// outside the mode.
    pub(crate) fn invalidate_optimized_for_stress(&mut self) {
        crate::jit::invalidate_optimized_for_stress(&mut self.mutator);
    }

    /// Whether a body's optimization budget ran out since the last
    /// safepoint, whose optimizing compile is pending, or whose budget
    /// waits for one to be armed afresh (`Interpreter::safepoint`).
    pub(crate) fn optimization_requested(&self) -> bool {
        !self.mutator.jit.optimization_requests.is_empty()
            || !self.mutator.jit.parked_for_recompilees.is_empty()
    }

    /// Sets the collection floor and the next limit to `floor` bytes of
    /// objects (`Interpreter::set_collection_floor`).
    #[cfg(debug_assertions)]
    pub(crate) fn set_collection_floor(&mut self, floor: usize) {
        self.mutator.heap.set_collection_floor(floor);
    }

    /// Roots an immediate a host built itself (`Interpreter::stash`).
    pub(crate) fn stash(&self, value: Value<'static>) -> Root {
        self.mutator.heap.stash(value)
    }

    #[cfg(debug_assertions)]
    pub(crate) fn set_safepoint_requested(&mut self, requested: bool) {
        self.mutator.heap.set_safepoint_requested(requested);
    }

    #[cfg(debug_assertions)]
    pub(crate) fn traced_size(&self) -> usize {
        self.mutator.heap.traced_size()
    }

    /// Whether eden holds an object (`Heap::eden_holds_an_object`).
    #[cfg(debug_assertions)]
    pub(crate) fn eden_holds_an_object(&self) -> bool {
        self.mutator.heap.eden_holds_an_object()
    }

    /// What a compaction of the code zone walks, unweighted: every cell,
    /// which it remaps and a debug build's check verifies after it, and
    /// every body the zone records, which it marks, plans and slides or
    /// reclaims (`InlineCaches::cell_count`, `JitState::body_count`).
    #[cfg(debug_assertions)]
    pub(crate) fn code_zone_work(&self) -> usize {
        self.mutator.caches.cell_count() + self.mutator.jit.body_count()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn move_epoch(&self) -> u32 {
        self.mutator.heap.move_epoch()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn creations_in_progress(&self) -> usize {
        self.mutator.creations_in_progress
    }

    /// Vacates every inline cache for `cause` (`Interpreter::invalidate_caches`,
    /// and `CLEAR_CACHES`'s safepoint).
    pub(crate) fn invalidate_caches(&mut self, cause: crate::trace_events::VacateCause) {
        crate::interpreter::inline_cache::vacate_every_cache(&mut self.mutator, cause);
    }

    /// What the JIT has done (`Interpreter::jit_statistics`).
    pub(crate) fn jit_statistics(&self) -> crate::jit::JitStatistics {
        self.mutator.jit.statistics()
    }

    /// Why the JIT is off though it was wanted (`Interpreter::jit_unavailable`).
    pub(crate) fn jit_unavailable(&self) -> Option<String> {
        self.mutator.jit.unavailable().map(str::to_owned)
    }

    /// The inline caches' sizes (`Interpreter::cache_statistics`).
    pub(crate) fn cache_statistics(&self) -> crate::interpreter::inline_cache::CacheStatistics {
        self.mutator.caches.statistics()
    }

    /// Moves every object, every reified frame among them
    /// (`Heap::move_everything`), and forwards what the step state holds
    /// beside the heap (`StepRoots`).
    #[cfg(debug_assertions)]
    pub(crate) fn move_everything(&mut self) {
        #[cfg(ns_jit)]
        crate::jit::standing::describe_held(&mut self.mutator);
        let mut forwarder: crate::heap::Forwarder<crate::heap::compaction::Shift> =
            self.mutator.heap.move_everything();
        self.forward_step_state(&mut forwarder);
        #[cfg(ns_jit)]
        crate::jit::standing::forget_held(&mut self.mutator);
    }

    /// Marks everything reachable: the heap's own roots, then the step
    /// state's (`StepRoots`), then the traversal, then the ephemerons and
    /// weak objects it found (`Heap::finish_marking`). Answers the ids the
    /// marked objects name, for the reclamation.
    pub(crate) fn mark_everything_reachable(&mut self) -> crate::heap::reclaim::GatheredIds {
        use crate::trace::Trace;
        let (heap, mut roots) = split(&mut self.mutator);
        let mut marker = heap.begin_marking();
        roots.trace(&mut marker);
        heap.drain_marking(&mut marker);
        heap.finish_marking(&mut marker);
        marker.gathered
    }

    /// One scavenge (`Heap::scavenge`), with the step state's roots traced
    /// beside the heap's, timed like a collection.
    pub(crate) fn scavenge(&mut self, tenure_all: bool) {
        let start = std::time::Instant::now();
        #[cfg(ns_jit)]
        crate::jit::standing::describe_held(&mut self.mutator);
        let futures = crate::interpreter::future::resolved_futures(&self.mutator);
        let (heap, mut roots) = split(&mut self.mutator);
        heap.scavenge(tenure_all, futures, |scavenger| {
            use crate::trace::Trace;
            roots.trace(scavenger);
        });
        #[cfg(ns_jit)]
        crate::jit::standing::forget_held(&mut self.mutator);
        self.mutator.rewrite_machine_classes();
        self.decay_exits();
        self.mutator.heap.record_scavenge(start.elapsed());
    }

    /// Counts the time the frames that stand were read in towards the pause
    /// of the collection they were read for, the next one timed.
    #[cfg(ns_jit)]
    pub(crate) fn note_description(&mut self, time: std::time::Duration) {
        self.mutator.heap.note_description(time);
    }

    /// Halves the JIT's exit counts (`JitState::decay_exits`) after a
    /// scavenge or a full collection, the run's periodic events, and
    /// writes the cells that name the refusing stub afresh from their
    /// entries when that revived a body,
    /// so that the cells that refused the calls of an abandoned body call
    /// it again.
    fn decay_exits(&mut self) {
        if self.mutator.jit.decay_exits() {
            self.mutator.caches.refresh_all_cells(&self.mutator.jit);
        }
    }

    /// Whether an allocation or the remembered set has asked for a
    /// scavenge since the last one (`Interpreter::safepoint`).
    pub(crate) fn scavenge_requested(&self) -> bool {
        self.mutator.heap.scavenge_requested()
    }

    /// Whether the requested scavenge must tenure every survivor.
    pub(crate) fn tenure_all_requested(&self) -> bool {
        self.mutator.heap.tenure_all_requested()
    }

    /// Asserts the remembered-set invariant (`Heap::verify_remembered_set`):
    /// `COLLECT_NURSERY`'s check before each of its scavenges.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_remembered_set(&self) {
        self.mutator.heap.verify_remembered_set();
    }

    /// Asserts that every inline-cache entry's cell agrees with it
    /// (`InlineCaches::verify_cells`): `COLLECT_NURSERY`'s check beside the
    /// remembered set's.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_cells(&self) {
        if let Err(problem) = self
            .mutator
            .caches
            .verify_cells(&self.mutator.heap, &self.mutator.jit)
        {
            panic!("internal: an inline-cache cell disagrees with its entry: {problem}");
        }
    }

    /// Sets eden's occupied bytes at which an allocation asks for a
    /// scavenge (`Interpreter::set_scavenge_threshold`).
    #[cfg(debug_assertions)]
    pub(crate) fn set_scavenge_threshold(&mut self, bytes: usize) {
        self.mutator.heap.set_scavenge_threshold(bytes);
    }

    /// One collection: mark everything reachable, give back the ids
    /// nothing names any more (`Mutator::reclaim_ids`), compact the space,
    /// and forward what the step state holds beside the heap (`StepRoots`)
    /// exactly as a move does.
    ///
    /// Timed end to end with one `Instant::now()`/`elapsed()`, folded into
    /// `Heap`'s counters by `record_collection`. That timing call costs
    /// nothing worth measuring against a mark-and-compact, and this is the
    /// only site that pays it: an allocation and the safepoint poll pay
    /// nothing towards it.
    pub(crate) fn collect(&mut self) {
        let start = std::time::Instant::now();
        #[cfg(debug_assertions)]
        self.mutator.jit.verify_unlinked_asked();
        // Before anything is marked: machine code whose last frame has left
        // since it was unlinked keeps nothing alive for this collection.
        self.mutator.reclaim_unlinked();
        #[cfg(ns_jit)]
        crate::jit::standing::describe_held(&mut self.mutator);
        // Asked before the compaction lowers the space's occupancy.
        let for_a_table = self.mutator.heap.collecting_for_a_table();
        // Before marking, so that a resolved future nothing but object
        // fields reached is garbage by the time the marker looks; a program
        // that never made a future pays nothing for it. `move_everything`
        // does not replace: moving is not collecting.
        if let Some(futures) = crate::interpreter::future::resolved_futures(&self.mutator) {
            self.mutator.heap.replace_resolved_futures(futures);
        }
        let gathered = self.mark_everything_reachable();
        // Between marking and compacting: compaction clears the mark bits,
        // and before marking finishes an
        // entry cleared here could resurrect nothing but would be read
        // before it is complete (`docs/design/memory.md`, "Weak references").
        self.mutator.heap.prune_canonical_symbols();
        self.mutator.heap.prune_mixin_objects();
        // After the prune, whose survivors keep their mixins, and before
        // the compaction, while the mark bits still say what lives.
        // Before `reclaim_ids` clears the rows of the ids it frees.
        let mut budgets = crate::jit::budgets_before_collection(&self.mutator);
        let freed_ranges = self.mutator.reclaim_ids(gathered, &mut budgets);
        // After `reclaim_ids`, which may have freed the code ids budget
        // rows are indexed by, and before `shrink_committed_memory` gives
        // the rows past the code table back: every body's machine code
        // spends from the row its id names after the collection.
        crate::jit::point_budget_words_after_collection(&mut self.mutator, &budgets);
        // After `forget_families`, which freed the ranges of the families
        // nothing runs any more: once enough of the table is free, the
        // live ranges slide down, and every holder of a base is rewritten
        // within this collection -- the caches' now, the heap's by the
        // compaction's walk, and the machine code compiled against a moved
        // base after both, so that no body is ever entered at a stale base
        // (`docs/design/dispatch.md`, "Code families").
        let slide = self.mutator.caches.plan_slide();
        if let Some(slide) = &slide {
            self.mutator.caches.apply_slide(slide);
        }
        // After `reclaim_ids`, which let the bodies of freed code rows die:
        // their machine code is freed now, not when the zone fills. And
        // before the slide's rewriting, which holds every base left to a
        // live range.
        self.mutator.jit.unlink_dead_bodies();
        self.mutator.free_code_of_freed_ranges(&freed_ranges);
        self.mutator.reclaim_unlinked();
        // After `reclaim_ids`, which let the bodies of freed code rows and
        // dead families die, and before the compaction, which then
        // forwards only the live bodies' rows.
        self.mutator.heap.free_dead_literal_rows();
        let mut forwarder = self.mutator.heap.compact_with(slide.as_ref());
        self.forward_step_state(&mut forwarder);
        self.mutator.heap.recycle_forwarding(forwarder);
        #[cfg(ns_jit)]
        crate::jit::standing::forget_held(&mut self.mutator);
        if let Some(slide) = &slide {
            self.mutator.rewrite_code_of_moved_bases(slide);
        }
        self.mutator.heap.reset_collection_limits();
        // A code zone full of active code is tried again: what the
        // collection's run left active may be no longer. And a quarter of
        // the zone freed asks for a compaction, which the run loop's next
        // safepoint serves.
        if self.mutator.jit.note_full_collection() {
            self.mutator.heap.request_safepoint();
        }
        // After `reclaim_ids`, from what it left of each table.
        self.mutator.heap.reset_table_limits();
        self.mutator.caches.reset_site_limit();
        self.decay_exits();
        if for_a_table {
            self.mutator.heap.count_table_collection();
        }
        self.shrink_committed_memory();
        #[cfg(debug_assertions)]
        self.mutator.verify_unlinked_stand();
        self.mutator.heap.record_collection(start.elapsed());
    }

    /// Gives committed memory back above each reservation's high mark and
    /// headroom, where more than its threshold lies unused
    /// (`heap::limits::Shrink`): the code zone's, the activation stack's,
    /// the machine entry table's, the application id table's and the
    /// cells'. Only here, at the end of a full collection, after every
    /// table was truncated and the site ranges slid, and after a
    /// compaction of the code zone (`Mutator::compact_code_zone`), so that
    /// a high mark that rises and falls within one collection's cycle
    /// never decommits (`docs/design/memory.md`, "Giving committed memory
    /// back").
    fn shrink_committed_memory(&mut self) {
        let pairs = self.mutator.heap.shrink_pairs();
        // First: it asserts that no entry into machine code is in progress.
        // The frames of one that left them standing lie above the stack's
        // top, which then gives nothing back (`Heap::shrink_reservations`),
        // and in bodies the zone keeps.
        let bytes = self.mutator.jit.shrink_zone(pairs.code_zone, pairs.damped);
        self.mutator.heap.count_decommit(bytes);
        self.mutator.heap.shrink_reservations();
        // After `point_budget_words_after_collection`, which pointed every
        // body's dispatching word at a block below the code table's ids.
        let code_ids = self.mutator.heap.table_sizes().code_ids;
        let bytes = self.mutator.jit.shrink_optimized_copies(
            code_ids,
            pairs.optimized_copies,
            pairs.damped,
        );
        self.mutator.heap.count_decommit(bytes);
        let bytes = self.mutator.caches.shrink_cells(pairs.cells, pairs.damped);
        self.mutator.heap.count_decommit(bytes);
    }

    /// Sets each reservation's shrink pair (`Interpreter::set_shrink_pairs`).
    pub(crate) fn set_shrink_pairs(&mut self, pairs: crate::ShrinkPairs) {
        self.mutator.heap.set_shrink_pairs(pairs);
    }

    pub(crate) fn heap_statistics(&self) -> crate::HeapStatistics {
        self.mutator.heap.heap_statistics()
    }

    /// The sizes of the tables beside the space (`Interpreter::table_sizes`).
    pub(crate) fn table_sizes(&self) -> crate::TableSizes {
        let mutator = &self.mutator;
        let (zone_used_bytes, zone_bodies, zone_returns) = mutator.jit.zone_sizes();
        crate::TableSizes {
            sites: mutator.caches.table_len(),
            interned_symbols: crate::Symbol::interned_count(),
            zone_used_bytes,
            zone_bodies,
            zone_returns,
            zone_committed_bytes: mutator.jit.zone_committed_bytes(),
            cells_committed_bytes: mutator.caches.cells_committed_bytes(),
            optimized_copies_committed_bytes: mutator.jit.optimized_copies_committed_bytes(),
            ..mutator.heap.table_sizes()
        }
    }

    /// Whether every full collection slides the site ranges once any is
    /// free (`InlineCaches::set_eager_slides`): `COLLECT_HEAP`'s.
    #[cfg(debug_assertions)]
    pub(crate) fn set_eager_slides(&mut self, eager: bool) {
        self.mutator.caches.set_eager_slides(eager);
    }

    /// Sets every table's growth floor and next limit
    /// (`Interpreter::set_table_floors`).
    pub(crate) fn set_table_floors(&mut self, floors: crate::TableFloors) {
        self.mutator.heap.set_table_floors(floors);
        self.mutator.caches.set_site_floor(floors.sites);
    }

    /// Whether every variable is kept to its method's end
    /// (`Interpreter::keeps_every_variable`).
    pub(crate) fn keeps_every_variable(&self) -> bool {
        self.mutator.heap.keeps_every_variable()
    }

    /// The collector's counts and pauses (`Interpreter::collector_statistics`).
    pub(crate) fn collector_statistics(&self) -> crate::CollectorStatistics {
        self.mutator.heap.collector_statistics()
    }

    /// Forwards what the step state holds beside the heap (`StepRoots`).
    /// Shared by `move_everything` and `collect`, which forward the same
    /// roots after the heap has forwarded its own.
    fn forward_step_state<M: crate::heap::Relocation>(
        &mut self,
        forwarder: &mut crate::heap::Forwarder<M>,
    ) {
        use crate::trace::Trace;
        let (_, mut roots) = split(&mut self.mutator);
        roots.trace(forwarder);
        self.mutator.rewrite_machine_classes();
    }
}

#[cfg(test)]
mod tests {
    #[cfg(debug_assertions)]
    use crate::heap::machine_words::MachineWord;
    use crate::types::Value;

    /// The immediates' class words name the classes `class_of` answers
    /// after each mover: a scavenge that tenures everything, a full
    /// collection and `MOVE_OBJECTS`'s move.
    // `collect_now` and `scavenge_now` are a debug build's.
    #[cfg(debug_assertions)]
    #[test]
    fn an_immediate_class_word_survives_a_compaction() {
        let mut interpreter = crate::Interpreter::bootstrap();
        let check = |interpreter: &mut crate::Interpreter| {
            interpreter.enter(|mutator| {
                let immediates = [
                    Value::nil(),
                    Value::boolean(false),
                    Value::boolean(true),
                    Value::small_integer(1),
                    Value::small_float(1.5),
                ];
                for (index, immediate) in immediates.into_iter().enumerate() {
                    let class = mutator.class_of(immediate);
                    let expected = mutator.heap().store(Value::object(class)).bits();
                    assert_eq!(
                        mutator
                            .heap()
                            .machine_word(MachineWord::ImmediateClass(index)),
                        expected,
                        "immediate {index}"
                    );
                }
            });
        };
        check(&mut interpreter);
        interpreter.collect_now();
        check(&mut interpreter);
        interpreter.scavenge_now();
        check(&mut interpreter);
        interpreter.enter(|mutator| {
            let guard = mutator.heap().machine_word(MachineWord::ImmediateGuard(3));
            let expected = mutator.heap().dispatch_id(Value::small_integer(1)).bits();
            assert_eq!(guard, u64::from(expected));
        });
    }

    /// What the step state holds beside the heap is forwarded with it: the
    /// `platform` singleton, here, as every `StepRoots` field is.
    // spec: vm.heap.roots-complete
    // spec: vm.heap.bulk-forward-atomic
    #[test]
    fn the_forward_rewrites_what_the_step_state_holds() {
        let mut interpreter = crate::Interpreter::bootstrap();
        interpreter.enter(|mutator| {
            let Some(platform) = mutator.platform_singleton.and_then(Value::as_object) else {
                panic!("the bootstrap records the platform singleton")
            };
            let class = mutator.heap().object_class(platform);
            let replacement = mutator.heap_mut().allocate_instance(class, 0);
            let root = mutator.heap().stash(Value::object(platform));
            assert!(
                super::forward_identity(
                    mutator,
                    &[platform],
                    &[replacement],
                    super::Invalidation::Everything(crate::trace_events::VacateCause::BulkForward),
                )
                .is_ok()
            );
            assert!(
                mutator
                    .platform_singleton
                    .and_then(Value::as_object)
                    .is_some_and(|object| object.same(replacement))
            );
            assert!(
                mutator
                    .heap()
                    .fetch(&root)
                    .as_object()
                    .is_some_and(|object| object.same(replacement))
            );
        });
    }
}
