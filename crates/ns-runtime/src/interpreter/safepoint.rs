//! The run loop's safepoint (`Interpreter::safepoint`, which `vm::run` calls
//! between two stretches when the heap asks for it) and, in a debug build,
//! the stress modes: a move of everything at the safepoints its schedule picks
//! (`docs/design/memory.md`, "The stress mode `MOVE_OBJECTS`"), and a full
//! collection at the safepoints its own schedule picks
//! (`docs/design/memory.md`, "The gates the collector needs") -- the mode that
//! catches a root the marking does not know about, since the stress mode
//! `MOVE_OBJECTS` alone treats everything as live -- and a scavenge at the
//! safepoints a third schedule picks, each after a check of the remembered set,
//! the mode that catches a store that missed the write barrier -- and the
//! suspension of every activation of the run into its frame at the safepoints a
//! fourth schedule picks, the mode that runs every program on from frames as a
//! deoptimized one will (`docs/design/execution.md`, "Activations") -- and a
//! compaction of the code zone at the safepoints a sixth schedule picks, every
//! body no activation runs freed (`docs/design/execution.md`, "The code zone")
//! -- and a stop as for a debugger's pause at the safepoints a seventh schedule
//! picks, the whole stack and every value one level deep read before the run
//! goes on (`docs/design/debugger.md`, "The stress mode `PAUSE_DEBUGGER`") --
//! and, at every safepoint, every statement start of each running body not
//! patched yet patched with a breakpoint that never stops, the mode that runs
//! every program through the `Breakpoint` arm at every statement
//! (`docs/design/debugger.md`, "The stress mode `PATCH_STATEMENTS`") -- and a
//! stop at the safepoints an eighth schedule picks, from which a burst of steps
//! is taken, the stack read at every stop (`docs/design/debugger.md`, "The
//! stress mode `STEP_DEBUGGER`"). The step state's side of a move -- its own
//! roots, forwarded after the heap's -- is `World::move_everything`, in
//! `heap/world.rs`; a collection's is `World::collect`, in the same file.

use super::Interpreter;
use crate::heap::walk::StackPosition;
#[cfg(debug_assertions)]
use crate::stress::{DrawnFor, Draws, Timing};

/// What the run loop goes on with after its safepoint
/// (`Interpreter::safepoint`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SafepointOutcome {
    /// The frame the stretch left, as it left it.
    Unchanged,
    /// The debugger or the stress mode `SUSPEND_FRAMES` rebuilt the activation
    /// stack above the run's floor: the running activation is a different
    /// stack frame, whose state the loop reads again.
    Rebuilt,
    /// The debugger terminated the run, which the loop ends through the
    /// unwinder from the top activation (`debugger::termination`), or
    /// aborted an evaluation, whose base ends the same unwind
    /// (`debugger::Served::Abort`).
    Terminate,
    /// The debugger restarts a frame or forces it to return
    /// (`debugger::Served::Unwind`): the loop unwinds from the top
    /// activation with the signal the stop started
    /// (`Interpreter::take_started_unwind`), as for `Terminate`, and the
    /// unwind ends at that frame.
    Unwind,
    /// A checked evaluation runs and the safepoint would collect, which
    /// moves objects across the evaluation's marks: the loop ends the
    /// evaluation as a refused write does (`checked::refused_to_collect`),
    /// unwinding from the top activation as for `Terminate`, the
    /// collection left requested for the safepoint after its end.
    /// `rebuilt` as `Rebuilt` says: whether the top activation is another
    /// stack frame than the one the stretch left.
    Refused { rebuilt: bool },
}

/// The stress modes that act at the run loop's safepoint, each on or off.
/// The JIT's own modes are held by its state (`jit::JitState`), and
/// `VERIFY_CACHES` and `WIDEN_INSTRUCTIONS` act elsewhere.
///
/// Every question about all of them is asked of this type and answered by
/// taking it apart field by field, so that a mode added here has to be
/// answered for before anything compiles: one nobody asked about would act
/// up to the first safepoint served and never again, under a suite that
/// stays green. Debug builds only.
#[cfg(debug_assertions)]
pub(crate) struct StressModes {
    /// The modes that act on the heap, `MOVE_OBJECTS`, `COLLECT_HEAP` and
    /// `COLLECT_NURSERY`.
    pub(crate) heap: HeapStress,
    /// Whether the stress mode `CLEAR_CACHES` is on
    /// (`NS_NEXT_STRESS_CLEAR_CACHES`, or `set_stress_clear_caches`): every
    /// safepoint invalidates every inline cache.
    pub(crate) clear_caches: bool,
    /// `SUSPEND_FRAMES`'s schedule, when it is on
    /// (`NS_NEXT_STRESS_SUSPEND_FRAMES`, or `set_stress_suspend_frames`): every
    /// activation of the run suspended into its frame and the top one resumed
    /// at the safepoints its schedule picks, so that every program runs on from
    /// frames as a deoptimized one will. Paced like the stress mode
    /// `COLLECT_HEAP`, since suspending walks the whole run's stack.
    pub(crate) suspend_frames: Option<StressSchedule>,
    /// `COMPACT_CODE`'s schedule, when it is on (`NS_NEXT_STRESS_COMPACT_CODE`,
    /// or `set_stress_compact_code`): the code zone compacted at the safepoints
    /// its schedule picks, every body no activation runs freed, so that every
    /// program runs with its bodies freed, compiled again and moved
    /// (`jit::zone`). Paced like the stress mode `COLLECT_HEAP`, since a
    /// compaction walks the stack and every cell.
    pub(crate) compact_code: Option<StressSchedule>,
    /// `LEAVE_CALLERS`'s schedule, when it is on
    /// (`NS_NEXT_STRESS_LEAVE_CALLERS`, or `set_stress_leave_callers`): every
    /// frame of optimized code that stands through a safepoint its schedule
    /// picks leaves that code once its callee returns, though nothing freed it
    /// (`jit::leaving`). Paced like the stress mode `COLLECT_HEAP`, since each
    /// walks the stretch.
    pub(crate) leave_callers: Option<StressSchedule>,
    /// `PAUSE_DEBUGGER`'s schedule, when it is on
    /// (`NS_NEXT_STRESS_PAUSE_DEBUGGER`, or `set_stress_pause_debugger`): the
    /// run stopped as for a debugger's pause at the safepoints its schedule
    /// picks, its whole stack and every value one level deep read, and
    /// continued (`debugger::StressReader`). Paced like the stress mode
    /// `COLLECT_HEAP`, since a stop reads the whole run's stack.
    pub(crate) pause_debugger: Option<StressSchedule>,
    /// Whether the stress mode `PATCH_STATEMENTS` is on
    /// (`NS_NEXT_STRESS_PATCH_STATEMENTS`, or `set_stress_patch_statements`):
    /// at every safepoint, every statement start of each running body not
    /// patched yet is patched with a breakpoint that never stops
    /// (`debugger::breakpoints::patch_running_for_stress`). Not paced: a
    /// body is resolved once, and the walk stops at the first resolved
    /// before.
    pub(crate) patch_statements: bool,
    /// `STEP_DEBUGGER`'s state, when it is on (`NS_NEXT_STRESS_STEP_DEBUGGER`,
    /// or `set_stress_step_debugger`): at the safepoints its schedule picks,
    /// the run stopped and a burst of steps taken from there, the stack read at
    /// every stop (`debugger::StepDebuggerStress`).
    pub(crate) step_debugger: Option<crate::debugger::StepDebuggerStress>,
}

#[cfg(debug_assertions)]
impl StressModes {
    /// Whether a mode is on, each of which holds the safepoint request so
    /// that every safepoint is taken.
    fn hold_safepoints(&self) -> bool {
        let StressModes {
            heap,
            clear_caches,
            suspend_frames,
            compact_code,
            leave_callers,
            pause_debugger,
            patch_statements,
            step_debugger,
        } = self;
        heap.modes_on() > 0
            || *clear_caches
            || suspend_frames.is_some()
            || compact_code.is_some()
            || leave_callers.is_some()
            || pause_debugger.is_some()
            || *patch_statements
            || step_debugger.is_some()
    }

    /// Whether a mode is on that does more at a safepoint than collect,
    /// move objects or code, or free code, and so needs every frame to be
    /// the interpreter's there.
    #[cfg(ns_jit)]
    fn need_the_interpreters_frames(&self) -> bool {
        let StressModes {
            heap: _,
            clear_caches,
            suspend_frames,
            compact_code: _,
            leave_callers: _,
            pause_debugger,
            patch_statements,
            step_debugger,
        } = self;
        *clear_caches
            || suspend_frames.is_some()
            || pause_debugger.is_some()
            || *patch_statements
            || step_debugger.is_some()
    }
}

/// The stress modes that act on the heap: `MOVE_OBJECTS`, `COLLECT_HEAP` and
/// `COLLECT_NURSERY`. One that is on alone acts at the safepoints of its own
/// schedule. Two or three share one, each of whose firings has a single one of
/// them act, drawn by `HEAP_WEIGHTS`: with a schedule each, a collection would
/// empty the nursery right before the scavenge that looks for what a store
/// missed, and their work would add up (`docs/design/memory.md`, "The heap's
/// modes together"). Debug builds only.
#[cfg(debug_assertions)]
pub(crate) struct HeapStress {
    /// `MOVE_OBJECTS`'s schedule, when it is on (`NS_NEXT_STRESS_MOVE_OBJECTS`,
    /// or `set_stress_move_objects`).
    pub(crate) move_objects: Option<MoveObjectsStress>,
    /// `COLLECT_HEAP`'s schedule, when it is on (`NS_NEXT_STRESS_COLLECT_HEAP`,
    /// or `set_stress_collect_heap`): a full collection at the safepoints its
    /// schedule picks, paced like the stress mode `MOVE_OBJECTS` since a
    /// collection's cost is proportional to the traced size too
    /// (`docs/design/memory.md`, "The gates the collector needs").
    pub(crate) collect_heap: Option<StressSchedule>,
    /// `COLLECT_NURSERY`'s schedule, when it is on
    /// (`NS_NEXT_STRESS_COLLECT_NURSERY`, or `set_stress_collect_nursery`): a
    /// check of the remembered set and a scavenge at the safepoints its
    /// schedule picks, paced like the stress mode `COLLECT_HEAP` since the
    /// check walks the old space.
    pub(crate) collect_nursery: Option<CollectNurseryStress>,
    /// The schedule two or three of them share.
    pub(crate) together: StressSchedule,
}

/// What a mode that acts on the heap does at a safepoint.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeapAction {
    /// `MOVE_OBJECTS`'s: everything moves.
    Move,
    /// `COLLECT_HEAP`'s: a full collection.
    Collect,
    /// `COLLECT_NURSERY`'s: the remembered set verified, then a scavenge.
    Scavenge,
}

/// How often the shared schedule draws each action against the others that are
/// on: a scavenge twice as often as either other, since one that follows a
/// scavenge or a collection closely finds little in eden.
#[cfg(debug_assertions)]
const HEAP_WEIGHTS: [(HeapAction, u64); 3] = [
    (HeapAction::Move, 1),
    (HeapAction::Collect, 1),
    (HeapAction::Scavenge, 2),
];

#[cfg(debug_assertions)]
impl HeapStress {
    /// Whether the mode that does `action` is on.
    fn is_on(&self, action: HeapAction) -> bool {
        match action {
            HeapAction::Move => self.move_objects.is_some(),
            HeapAction::Collect => self.collect_heap.is_some(),
            HeapAction::Scavenge => self.collect_nursery.is_some(),
        }
    }

    /// How many of the modes are on.
    fn modes_on(&self) -> usize {
        let HeapStress {
            move_objects,
            collect_heap,
            collect_nursery,
            together: _,
        } = self;
        usize::from(move_objects.is_some())
            + usize::from(collect_heap.is_some())
            + usize::from(collect_nursery.is_some())
    }

    /// Counts one safepoint, whose traced size is `traced_size`, and answers
    /// what one of the modes does there: the one that is on alone by its own
    /// schedule, or the one drawn where the shared schedule fires, which is
    /// counted as a firing of its own.
    fn due(&mut self, traced_size: usize) -> Option<HeapAction> {
        if let Some(moves) = &mut self.move_objects {
            moves.safepoints += 1;
        }
        if self.modes_on() > 1 {
            if !self.together.due(traced_size) {
                return None;
            }
            let action = self.draw();
            self.schedule_of(action)
                .expect("internal: a mode that is off was drawn")
                .fired += 1;
            return Some(action);
        }
        HEAP_WEIGHTS
            .into_iter()
            .map(|(action, _)| action)
            .find(|action| {
                self.schedule_of(*action)
                    .is_some_and(|schedule| schedule.due(traced_size))
            })
    }

    /// The schedule of the mode that does `action`, when it is on.
    fn schedule_of(&mut self, action: HeapAction) -> Option<&mut StressSchedule> {
        match action {
            HeapAction::Move => self.move_objects.as_mut().map(|moves| &mut moves.schedule),
            HeapAction::Collect => self.collect_heap.as_mut(),
            HeapAction::Scavenge => self
                .collect_nursery
                .as_mut()
                .map(|scavenges| &mut scavenges.schedule),
        }
    }

    /// Draws one of the modes that are on, by `HEAP_WEIGHTS`.
    fn draw(&mut self) -> HeapAction {
        let weights = HEAP_WEIGHTS
            .map(|(action, weight)| (action, if self.is_on(action) { weight } else { 0 }));
        let mut ticket = self
            .together
            .draws
            .below(weights.iter().map(|(_, weight)| weight).sum());
        for (action, weight) in weights {
            if ticket < weight {
                return action;
            }
            ticket -= weight;
        }
        unreachable!("internal: a ticket lies below the weights' sum")
    }

    /// Starts every schedule afresh, each mode left on or off as it is.
    fn restart(&mut self) {
        let HeapStress {
            move_objects,
            collect_heap,
            collect_nursery,
            together,
        } = self;
        if let Some(moves) = move_objects {
            moves.restart();
        }
        if let Some(schedule) = collect_heap {
            schedule.restart();
        }
        if let Some(scavenges) = collect_nursery {
            scavenges.restart();
        }
        together.restart();
    }
}

/// What the stress modes do at one safepoint that compiled frames stand
/// through.
#[cfg(all(ns_jit, debug_assertions))]
struct StressTurns {
    /// What one of the modes that act on the heap does.
    heap: Option<HeapAction>,
    /// Whether the code zone is compacted, and then whether each body with
    /// optimized code is spared.
    compacts: Option<bool>,
    /// Whether every frame of optimized code leaves it at its callee's return.
    leaves: bool,
}

impl Interpreter {
    /// The run loop's safepoint, when the heap has asked for one. An
    /// attached debugger is served first (`serve_debugger`), before
    /// anything below can leave early with a collection still requested
    /// and a pause would wait for a later safepoint; a termination it
    /// receives ends the safepoint there. In a debug build, the stress mode
    /// `PAUSE_DEBUGGER` stops the run there too, as a pause does, when its
    /// schedule says one is due, reads the stack and continues; then the stress
    /// mode `MOVE_OBJECTS` moves everything when its schedule says one is due,
    /// the stress mode `CLEAR_CACHES` invalidates every inline cache on every
    /// safepoint (`docs/design/dispatch.md`, "Invalidation"), and the stress
    /// mode `COLLECT_HEAP` runs a full collection when its own schedule says
    /// one is due (`docs/design/memory.md`, "The gates the collector needs"),
    /// the stress mode `COLLECT_NURSERY` verifies the remembered set and
    /// scavenges when its schedule says one is due -- of these three one at
    /// most at a safepoint (`HeapStress`) -- and the stress mode
    /// `SUSPEND_FRAMES` suspends every activation of the run into its frame and
    /// resumes the top one when its own schedule says so, and the stress mode
    /// `COMPACT_CODE` compacts the code zone, freeing every body no activation
    /// runs, when its own schedule says so, and the stress mode
    /// `STEP_DEBUGGER`, right after the stress mode `PAUSE_DEBUGGER`, stops
    /// when its own schedule says a burst of steps is due, and the stress mode
    /// `PATCH_STATEMENTS`, right after those two, patches every statement start
    /// of each running body it has not patched yet; the stress mode
    /// `LEAVE_CALLERS` has its turn only where compiled frames stand through
    /// the safepoint (`serve_under_standing_frames`); any one of the ten keeps
    /// the request set, so that every safepoint comes here.
    ///
    /// A compaction of the code zone a compile that found it full asked
    /// for (`jit::after_compile_trigger`) is served next, before a pending
    /// collection: here no machine code runs and no compiled frame stands
    /// (`jit::zone`). The one exception: before a checked
    /// evaluation takes its marks, the debugger serves every pending
    /// collection and scavenge at once, ahead of a pending compaction,
    /// which moves no object and waits for the end of this safepoint
    /// (`serve_collections_before_checked_evaluation`).
    ///
    /// A pending collection is served after the stress modes have had their
    /// turn: `World::collect` is sound only where nothing outside the heap
    /// holds a handle, exactly the condition a safepoint of the run loop
    /// gives it, and an allocation only ever asks for one
    /// (`docs/design/memory.md`, "The trigger and the growth policy") --
    /// this is the one place that request is served. A pending scavenge is
    /// served here too, for the same reason, unless a collection is pending
    /// as well: the collection empties the nursery, which serves both.
    ///
    /// While a checked evaluation runs, nothing here moves an object: the
    /// evaluation tells its own objects from the program's by where they
    /// were allocated (`Heap::made_since`), which a move changes. A pending
    /// collection or scavenge ends the evaluation refused instead
    /// (`SafepointOutcome::Refused`), and is served at the safepoint after
    /// its end or before the next checked evaluation takes its marks
    /// (`serve_pending_collection`); and the stress modes that move
    /// objects -- `MOVE_OBJECTS`, `COLLECT_HEAP` and `COLLECT_NURSERY` -- leave
    /// the evaluation's safepoints out of their schedules, since no collection
    /// ever runs there, and come back at the first safepoint after it.
    ///
    /// The request is then cleared, in the same call, unless serving it
    /// raised another, and the safepoint that took no request clears it
    /// too. In a release
    /// build this is now real work rather than a debug-only convenience --
    /// the collector's allocation limits ask for one -- but the same
    /// argument still applies to what is left when no request is pending: an
    /// empty slow path would let the optimizer prove the call does nothing
    /// and delete it, and the flag's load and branch with it, and the
    /// release binary that is measured would carry no poll at all.
    ///
    /// Answers `SafepointOutcome::Rebuilt` when the running activation is
    /// a different stack frame and the loop must read its state again: the
    /// debugger undid an initializer's push to stop a step in its factory
    /// (`debugger::Served::Rebuilt`) or pushed an evaluation above every
    /// frame (`debugger::Served::Evaluate`), in every build, or the
    /// stress mode `SUSPEND_FRAMES` rebuilt the activation stack above `floor`,
    /// the floor of the run `vm::run` is in, every activation there suspended
    /// into its frame and the top one resumed -- never in a release build --
    /// and `SafepointOutcome::Terminate` when the debugger terminated the run
    /// or aborted an evaluation, and `SafepointOutcome::Unwind` when it
    /// restarts a frame or forces one to return.
    #[cold]
    #[inline(never)]
    pub(crate) fn safepoint(&mut self, floor: StackPosition) -> SafepointOutcome {
        // The trace's events are delivered first, before a debugger's
        // stop or a collection, so that the sink hears of them in the order
        // they happened; and again last, whichever way the safepoint ends,
        // so that what it recorded -- an optimization, a compaction, a
        // collection's frees and invalidations -- never outlives it. The
        // first also names the bodies the profile counted at since the
        // last flush, before the collection could let one die
        // (`trace_events::profile::at_flush`).
        self.flush_trace();
        // A debugger's stop reads and writes every frame as the interpreter's,
        // the stress modes' stops and patches too. A collection and a
        // compaction of the code zone find the compiled frames below standing.
        #[cfg(debug_assertions)]
        let stops_for_stress = self.stress.pause_debugger.is_some()
            || self.stress.step_debugger.is_some()
            || self.stress.patch_statements;
        #[cfg(not(debug_assertions))]
        let stops_for_stress = false;
        self.enter(|mutator| {
            let heap = &mutator.heap;
            if stops_for_stress || heap.debugger_bits() != 0 || heap.keeps_every_variable() {
                crate::jit::held::settle(mutator);
            }
        });
        let outcome = self.serve_safepoint(floor);
        self.flush_trace();
        outcome
    }

    /// Serves the pending collection, and attaches the debugger a test
    /// asked for after it (`attach_debugger_after_a_collection`).
    fn serve_pending_collection_and_attach(&mut self) {
        #[cfg(debug_assertions)]
        let asked = (
            self.world.collection_requested(),
            self.world.scavenge_requested(),
        );
        self.serve_pending_collection();
        #[cfg(debug_assertions)]
        if let Some((remotes, _)) = self
            .attach_after_collection
            .take_if(|(_, after_a_scavenge)| asked.0 || *after_a_scavenge && asked.1)
        {
            let remote = self.attach_debugger();
            remotes
                .send(remote)
                .expect("the test waits for the remote it asked for");
        }
    }

    /// Serves the safepoint compiled frames stand through
    /// (`jit::standing::stands`), if some do, and answers whether they do:
    /// what is asked for of it is a scavenge, a full collection or a
    /// compaction of the code zone, or in a debug build that the stress modes
    /// that make one of those, move every object or free optimized copies
    /// have their turn, in the order `serve_safepoint` gives them. The frames
    /// are read once, before any of it, and not where nothing is asked for and
    /// no stress mode has its turn. Last, those whose copy was given up are
    /// set to leave it once their callees return (`jit::standing::leave`),
    /// under the stress mode `LEAVE_CALLERS` every one of optimized code. What
    /// is asked for meanwhile stays asked for, as at any safepoint: the frames'
    /// next poll or push meets it, and where it needs the interpreter's frames
    /// they leave before they go on (`jit::standing::resumed`).
    #[cfg(ns_jit)]
    pub(crate) fn serve_under_standing_frames(&mut self) -> bool {
        if self.enter(|mutator| mutator.jit.standing.is_none()) {
            return false;
        }
        self.flush_trace();
        #[cfg(debug_assertions)]
        let turns = self.stress_turns_under_frames();
        #[cfg(debug_assertions)]
        let (moves_objects, reads_the_frames) = (
            turns.heap.is_some(),
            turns.compacts.is_some() || turns.leaves,
        );
        #[cfg(not(debug_assertions))]
        let (moves_objects, reads_the_frames) = (false, false);
        // A stress mode stops at every safepoint and has its turn at few: the
        // frames are walked where something reads them, or a deep recursion's
        // would be at every push.
        let collects =
            moves_objects || self.world.collection_requested() || self.world.scavenge_requested();
        if collects
            || reads_the_frames
            || self.world.code_zone_compaction_requested()
            || self.enter(|mutator| mutator.jit.gives_copies_up_at_this_safepoint())
        {
            let start = std::time::Instant::now();
            self.enter(crate::jit::standing::describe);
            if collects {
                self.world.note_description(start.elapsed());
            }
        }
        #[cfg(all(test, debug_assertions))]
        self.enter(crate::jit::leaving::act_for_a_test);
        self.world.invalidate_optimized_for_stress();
        self.world.rotate_deoptimization_countdown();
        #[cfg(debug_assertions)]
        {
            let StressTurns {
                heap,
                compacts,
                leaves: _,
            } = turns;
            if let Some(action) = heap {
                self.act_on_the_heap(action);
            }
            if let Some(spare_optimized) = compacts {
                self.enter(|mutator| mutator.compact_code_zone_for_stress(spare_optimized));
            }
        }
        if self.world.code_zone_compaction_requested() {
            self.enter(|mutator| mutator.compact_code_zone());
        }
        self.serve_pending_collection_and_attach();
        // Last, once whatever gives a copy up here has.
        #[cfg(debug_assertions)]
        let every_frame_leaves = turns.leaves;
        #[cfg(not(debug_assertions))]
        let every_frame_leaves = false;
        self.enter(|mutator| {
            crate::jit::standing::leave(mutator, every_frame_leaves);
            if every_frame_leaves {
                crate::jit::held::leave(mutator, true);
            }
        });
        let more = self.world.collection_requested()
            || self.world.scavenge_requested()
            || self.world.code_zone_compaction_requested();
        if !more {
            self.world.clear_safepoint_request();
            #[cfg(debug_assertions)]
            self.world
                .set_safepoint_requested(self.stress.hold_safepoints());
        }
        self.flush_trace();
        true
    }

    /// Which stress modes have their turn at the safepoint compiled frames
    /// stand through, each schedule told of it.
    #[cfg(all(ns_jit, debug_assertions))]
    fn stress_turns_under_frames(&mut self) -> StressTurns {
        // Each walks the stretch as well, whose words the traced size does not
        // count, since the stack's top lies below it: without them a mode
        // would take a deep recursion for a small program, and have its turn
        // at nearly every push of it.
        let words = self.enter(|mutator| crate::jit::standing::words(mutator));
        let traced_size = self.world.traced_size() + words;
        let zone_size = code_zone_size(
            self.world.code_zone_work(),
            self.enter(|mutator| mutator.heap.activation_stack_words()) + words,
        );
        let due = |stress: &mut Option<StressSchedule>, size| {
            stress.as_mut().is_some_and(|stress| stress.due(size))
        };
        // Under the others no compiled frame stands
        // (`StressModes::need_the_interpreters_frames`).
        let StressModes {
            heap,
            clear_caches: _,
            suspend_frames: _,
            compact_code,
            leave_callers,
            pause_debugger: _,
            patch_statements: _,
            step_debugger: _,
        } = &mut self.stress;
        StressTurns {
            heap: heap.due(traced_size),
            compacts: due(compact_code, zone_size).then(|| {
                compact_code
                    .as_ref()
                    .is_some_and(|stress| stress.fired.is_multiple_of(2))
            }),
            leaves: due(leave_callers, traced_size),
        }
    }

    /// Does what the mode the heap's schedule answered does.
    #[cfg(debug_assertions)]
    fn act_on_the_heap(&mut self, action: HeapAction) {
        match action {
            HeapAction::Move => self.world.move_everything(),
            HeapAction::Collect => self.world.collect(),
            HeapAction::Scavenge => {
                if let Some(scavenges) = &mut self.stress.heap.collect_nursery {
                    scavenges.filled += usize::from(self.world.eden_holds_an_object());
                }
                self.world.verify_remembered_set();
                self.world.verify_cells();
                self.world.scavenge(false);
            }
        }
    }

    /// Without a JIT no compiled frame stands.
    #[cfg(not(ns_jit))]
    pub(crate) fn serve_under_standing_frames(&mut self) -> bool {
        false
    }

    /// Delivers every trace event waiting for a flush.
    fn flush_trace(&mut self) {
        self.enter(|mutator| {
            if crate::trace_events::flush_due(mutator) {
                crate::trace_events::flush(mutator);
            }
        });
    }

    /// `safepoint`'s work, between its two flushes of the trace.
    fn serve_safepoint(&mut self, floor: StackPosition) -> SafepointOutcome {
        // Whether `PAUSE_DEBUGGER`'s stop is kept for an evaluation
        // its reader began, which this safepoint may serve.
        #[cfg(debug_assertions)]
        let in_stress_evaluation = self.stress_stop.is_some();
        let served = self.serve_debugger(floor);
        if matches!(
            served,
            crate::debugger::Served::Terminate | crate::debugger::Served::Abort
        ) {
            return SafepointOutcome::Terminate;
        }
        if served == crate::debugger::Served::Unwind {
            return SafepointOutcome::Unwind;
        }
        // Whether a checked evaluation runs once the debugger was served,
        // which may have pushed one: nothing below moves an object then.
        let checked = self.enter(|mutator| mutator.breakpoints.checked_marks().is_some());
        #[cfg(not(debug_assertions))]
        let _ = floor;
        // Whether `PAUSE_DEBUGGER`'s stop pushed an evaluation, whose
        // frame the loop reads as it reads a debugger's.
        #[cfg(debug_assertions)]
        let mut stress_evaluates = false;
        // Neither stress mode stops at a safepoint of `PAUSE_DEBUGGER`'s
        // evaluations -- one within an evaluation, or the one its
        // end asked for, which serves the kept stop: a stop there would
        // nest an evaluation's stop in another's, and, where the schedule
        // falls due at every safepoint, its evaluations' safepoints would
        // make the next stop's before the program ran on, for ever.
        #[cfg(debug_assertions)]
        let at_stress_evaluation = in_stress_evaluation || self.stress_stop.is_some();
        // `PAUSE_DEBUGGER`'s stop, where a debugger's pause stops:
        // first, before anything else here changes the stack or the heap.
        #[cfg(debug_assertions)]
        {
            let traced_size = self.world.traced_size();
            if self.stress.pause_debugger.is_some() {
                // A stop reads every frame of the stack: its schedule is fed
                // the stack's words beside the traced size.
                let stack_words = self.enter(|mutator| mutator.heap.activation_stack_words());
                let paced_size = size_with_stack(traced_size, stack_words, PAUSE_STACK_WEIGHT);
                // While an evaluation runs every variable is kept, so one
                // begun ahead of a collection already asked for would have
                // it keep what it would drop without the mode: such a stop
                // reads the stack and evaluates nothing.
                let collects = self.world.collection_requested() || self.world.scavenge_requested();
                if !at_stress_evaluation
                    && self
                        .stress
                        .pause_debugger
                        .as_mut()
                        .is_some_and(|stress| stress.due(paced_size))
                {
                    self.pauses_ahead_of_a_collection += usize::from(collects);
                    stress_evaluates = self.stop_for_stress(floor, !collects);
                }
            }
            // `STEP_DEBUGGER`'s stop, which begins a burst of steps, where
            // `PAUSE_DEBUGGER`'s stops.
            if self.stress.step_debugger.is_some() && !at_stress_evaluation && !stress_evaluates {
                self.step_for_stress(floor, traced_size);
            }
            // `PATCH_STATEMENTS`'s patches, next, before an optimization or a
            // stress mode below compiles or moves code: what they find is the
            // patched bodies' machine code freed.
            if self.stress.patch_statements {
                self.enter(crate::debugger::breakpoints::patch_running_for_stress);
            }
        }
        // The debugger rebuilds the stack when a step stops in a factory
        // by undoing its initializer's push and when it pushes an
        // evaluation, and so does the debug build's stress mode
        // `SUSPEND_FRAMES`.
        #[cfg_attr(
            not(debug_assertions),
            allow(
                unused_mut,
                reason = "after the debugger, only the debug build's stress mode SUSPEND_FRAMES rebuilds the stack"
            )
        )]
        let mut rebuilt = matches!(
            served,
            crate::debugger::Served::Rebuilt | crate::debugger::Served::Evaluate
        );
        #[cfg(debug_assertions)]
        {
            rebuilt |= stress_evaluates;
        }
        // Under the stress mode `DISCARD_OPTIMIZED`, once optimized code spent
        // its countdown, the copies installed at earlier safepoints are freed,
        // but a backing-off body's, before this one installs the next
        // (`jit::invalidate_optimized_for_stress`).
        self.world.invalidate_optimized_for_stress();
        // A body's budget ran out: its optimized code is compiled and
        // installed first, here, where every frame is the interpreter's
        // and none stands in the zone's code (`jit::optimize_requested`),
        // so that the stress modes below run with it installed.
        if self.world.optimization_requested() {
            self.enter(crate::jit::optimize_requested);
        }
        // Under the stress mode `FORCE_DEOPTS`, one of the points optimized
        // code passes from here on leaves: the first, second, third, fifth or
        // so on up to the 987th, drawn afresh at every safepoint, so that
        // every point of a short stretch is met and deep points of a long
        // one too (`jit::DEOPTIMIZATION_ROTATION`).
        self.world.rotate_deoptimization_countdown();
        #[cfg(debug_assertions)]
        {
            if self.stress.clear_caches {
                self.world
                    .invalidate_caches(crate::trace_events::VacateCause::Stress);
                self.cache_invalidations += 1;
            }
            // At a checked evaluation's safepoint no mode acts on the heap, and
            // no schedule counts it. `COLLECT_NURSERY` does not verify the
            // remembered set and the cells either: a store of the evaluation's
            // that missed the barrier is found at the first unchecked safepoint
            // after it, which the evaluation's end comes back to.
            if !checked {
                let traced_size = self.world.traced_size();
                if let Some(action) = self.stress.heap.due(traced_size) {
                    self.act_on_the_heap(action);
                }
            }
            // `COMPACT_CODE`'s compaction, which frees every body no
            // activation runs -- every other one sparing each body that has
            // optimized code, which it slides and remaps with the rest:
            // it reads the stack, which it leaves as it finds it. Its
            // schedule is fed what a compaction walks, never the traced
            // size: a program heavy in code and light in heap would
            // otherwise compact at nearly every safepoint, each compaction
            // costing its code (`code_zone_size`).
            let zone_size = code_zone_size(
                self.world.code_zone_work(),
                self.enter(|mutator| mutator.heap.activation_stack_words()),
            );
            if let Some(stress) = &mut self.stress.compact_code
                && stress.due(zone_size)
            {
                let spare_optimized = stress.fired.is_multiple_of(2);
                self.enter(|mutator| mutator.compact_code_zone_for_stress(spare_optimized));
            }
            // `LEAVE_CALLERS`'s turn, for the compiled frames that stand
            // below the interpreter's: with none there is nothing to leave.
            #[cfg(ns_jit)]
            {
                let some_stand = self.enter(|mutator| !mutator.jit.held.is_empty());
                let traced_size = self.world.traced_size();
                if let Some(stress) = &mut self.stress.leave_callers
                    && some_stand
                    && stress.due(traced_size)
                {
                    self.enter(|mutator| crate::jit::held::leave(mutator, true));
                }
            }
            // After the others, which leave the stack as they find it:
            // whatever this rebuilds is what the loop reads back, so the
            // floor it suspends from is the run's and nothing below it.
            let traced_size = self.world.traced_size();
            if let Some(stress) = &mut self.stress.suspend_frames
                && stress.due(traced_size)
            {
                // A frame a poll's light exit left goes on in
                // baseline code, its blocks made while every frame is
                // where the exit left it: no frame is after this.
                self.enter(crate::jit::deoptimize_stopped_at_poll);
                self.enter(crate::jit::held::settle);
                rebuilt |= self.enter(|mutator| {
                    let running = mutator.heap.top_activation();
                    // A step follows the frames it names to where
                    // they are resumed.
                    crate::debugger::stepping::suspending(mutator, floor);
                    match mutator.heap.suspend_activations(floor) {
                        Some(top) => {
                            mutator.resume_frame(top);
                            // A breakpoint's token, and a reach whose
                            // stop was not made, follow the frame they
                            // name to where it was resumed.
                            if let (Some(running), Some(resumed)) =
                                (running, mutator.heap.top_activation())
                            {
                                mutator.breakpoints.move_past_once(running, resumed);
                            }
                            true
                        }
                        None => false,
                    }
                });
            }
        }
        // A compile found the code zone full: compacted before a
        // collection is served, as Cog compacts its method zone at its next
        // event check (`cointerp.c:17223-17226`). Here no compiled frame
        // stands, so a body moves and no frame's address with it; where
        // some do, `serve_under_standing_frames` has served the request
        // and rewritten theirs.
        if self.world.code_zone_compaction_requested() {
            self.enter(|mutator| mutator.compact_code_zone());
        }
        if checked && (self.world.collection_requested() || self.world.scavenge_requested()) {
            return SafepointOutcome::Refused { rebuilt };
        }
        self.serve_pending_collection_and_attach();
        // What was served leaves the request standing only if serving it
        // raised another -- a collection that freed a quarter of the code
        // zone asks for its compaction, a scavenge that left the old space
        // past its limit for a collection -- which the next poll serves.
        // Otherwise the request is cleared in this same call: while a real
        // one stands the depth limit is 0 and every compiled push is
        // refused (`Heap::synchronize_depth_limit`), so a request left for
        // the next poll to clear would cost a body that goes back into
        // machine code at its loop's head a turn whose compiled sends all
        // exit, and a second round trip through this slow path.
        if self.world.collection_requested()
            || self.world.scavenge_requested()
            || self.world.code_zone_compaction_requested()
        {
            return rebuilt.into();
        }
        // The request served, every stress mode that is on holds it again,
        // as its own, asked here and never noted by the mode above.
        // The hold is a bit beside the VM's request, so the request is
        // cleared first: holding alone would leave it, and the depth limit
        // it lowers, standing.
        self.world.clear_safepoint_request();
        #[cfg(debug_assertions)]
        self.world
            .set_safepoint_requested(self.stress.hold_safepoints());
        rebuilt.into()
    }
}

impl Interpreter {
    /// Serves a pending collection, or a pending scavenge without one: a
    /// full collection empties the nursery as well, and clears a pending
    /// scavenge's flags with it. Only where the run loop's safepoint is
    /// taken (`safepoint`), and before a checked evaluation takes its
    /// marks there (`serve_collections_before_checked_evaluation`).
    pub(crate) fn serve_pending_collection(&mut self) {
        if self.world.collection_requested() {
            self.world.collect();
        } else if self.world.scavenge_requested() {
            let tenure_all = self.world.tenure_all_requested();
            self.world.scavenge(tenure_all);
        }
    }

    /// Serves every pending collection and scavenge before a checked
    /// evaluation takes its marks (`debugger`'s `begin_evaluation`), so
    /// that the collection an earlier one was refused for, or one the
    /// stopped stretch asked for, which nothing served while the stop was
    /// kept, does not refuse the next one before it ran. One round is not
    /// enough: a scavenge that leaves the old space past its limit, or the
    /// remembered set past its own, asks for a collection or another
    /// scavenge. Bounded by `PENDING_COLLECTION_ROUNDS`: a scavenge's
    /// request is served by a collection at the latest in the round after
    /// it, and a collection empties the nursery and the remembered set and
    /// sets the next limit past what survived, so nothing is left after
    /// the third; were anything left, the evaluation would be refused for
    /// it, never run with its marks moved.
    pub(crate) fn serve_collections_before_checked_evaluation(&mut self) {
        for _ in 0..PENDING_COLLECTION_ROUNDS {
            if !self.world.collection_requested() && !self.world.scavenge_requested() {
                return;
            }
            self.serve_pending_collection();
        }
        debug_assert!(
            !self.world.collection_requested() && !self.world.scavenge_requested(),
            "internal: a collection or scavenge is still requested after {PENDING_COLLECTION_ROUNDS} rounds before a checked evaluation"
        );
    }
}

/// The rounds `serve_collections_before_checked_evaluation` serves at most:
/// a scavenge, the collection it asks for, and one more for good measure
/// (its documentation says why none is left by then).
const PENDING_COLLECTION_ROUNDS: usize = 3;

impl From<bool> for SafepointOutcome {
    /// Whether the stack was rebuilt -- by the debugger's undoing of an
    /// initializer's push to stop in its factory, or by the stress mode
    /// `SUSPEND_FRAMES`.
    fn from(rebuilt: bool) -> SafepointOutcome {
        if rebuilt {
            SafepointOutcome::Rebuilt
        } else {
            SafepointOutcome::Unchanged
        }
    }
}

/// Whether `NS_NEXT_STRESS_CLEAR_CACHES` asks for the stress mode
/// `CLEAR_CACHES`: set, and neither empty nor `0`. Debug builds only. It
/// vacates every inline cache at every safepoint, so that filling, transitions
/// and invalidation run under the whole suite long before edit-and-continue
/// needs them (`docs/design/dispatch.md`, "Invalidation"). Not combined with
/// the stress mode `MOVE_OBJECTS` as a gate: an entry holds no handle for a
/// move to break, and emptied caches would leave the moves hardly a hit to run
/// under.
#[cfg(debug_assertions)]
pub(crate) fn stress_clear_caches_from_env() -> bool {
    std::env::var_os("NS_NEXT_STRESS_CLEAR_CACHES")
        .is_some_and(|value| !value.is_empty() && value != "0")
}

/// Whether `NS_NEXT_STRESS_PATCH_STATEMENTS` asks for the stress mode
/// `PATCH_STATEMENTS`: set, and neither empty nor `0`. Debug builds only.
#[cfg(debug_assertions)]
pub(crate) fn stress_patch_statements_from_env() -> bool {
    std::env::var_os("NS_NEXT_STRESS_PATCH_STATEMENTS")
        .is_some_and(|value| !value.is_empty() && value != "0")
}

/// Whether `NS_NEXT_STRESS_VERIFY_CACHES` asks for the stress mode
/// `VERIFY_CACHES`: set, and neither empty nor `0`. Debug builds only. After
/// every install's commit it checks every cache entry the scoped vacate kept
/// against a fresh lookup and panics on a difference, so that an entry
/// the install should have vacated is found where it was kept, not at
/// the hit that would run it (`docs/design/dispatch.md`, "Invalidation").
/// It holds no safepoint: the check runs inside the install's leaf.
#[cfg(debug_assertions)]
pub(crate) fn stress_verify_caches_from_env() -> bool {
    std::env::var_os("NS_NEXT_STRESS_VERIFY_CACHES")
        .is_some_and(|value| !value.is_empty() && value != "0")
}

/// Whether `NS_NEXT_STRESS_WIDEN_INSTRUCTIONS` asks for every instruction in a
/// wide form: set, and neither empty nor `0`. Debug builds only, like the other
/// stress modes; read once per process, since every body asks.
pub(crate) fn stress_widen_instructions_from_env() -> bool {
    static REQUESTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions)
        && *REQUESTED.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Compiler);
            std::env::var_os("NS_NEXT_STRESS_WIDEN_INSTRUCTIONS")
                .is_some_and(|value| !value.is_empty() && value != "0")
        })
}

/// A global-cache size the environment asks for, for the fixture run with
/// a cache small enough that every insert contends for the same group
/// (`run_goldens.rs`). Debug builds only.
#[cfg(debug_assertions)]
pub(crate) fn global_cache_entries_from_env() -> Option<usize> {
    std::env::var("NS_NEXT_GLOBAL_CACHE_ENTRIES")
        .ok()?
        .parse::<usize>()
        .ok()
        .filter(|entries| entries.is_multiple_of(2) && (entries / 2).is_power_of_two())
}

/// How a stress schedule spreads its work over the safepoints: at every
/// safepoint while the size it is fed is at most `floor`, and above it once
/// the safepoints since the schedule last fired reach the size over
/// `budget`, rounded up -- about `budget` units of work per safepoint on
/// average. A mode's work at a firing is proportional to the traced size
/// (a move, a collection's compaction, the remembered set's verification),
/// to the stack (a stop's reading) or to the program's code (a compaction
/// of the code zone), and each schedule is fed the size its firing costs,
/// in the traced size's unit: firing at literally every safepoint is
/// quadratic in a deep recursion or a long program; pacing by size is what a
/// real collector's allocation-driven trigger does. Fixed-frequency
/// stress modes (HotSpot's `ScavengeALotInterval`, SpiderMonkey's
/// `JS_GC_ZEAL` frequency) would take coverage from small programs to spare
/// large ones (`docs/design/memory.md`, "The stress mode `MOVE_OBJECTS`").
#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
pub(crate) struct Pacing {
    /// The size up to which every safepoint fires.
    pub(crate) floor: usize,
    /// The work spent per safepoint, on average, above the floor.
    pub(crate) budget: usize,
}

#[cfg(debug_assertions)]
impl Pacing {
    /// `MOVE_OBJECTS`'s, `COLLECT_NURSERY`'s and that of the schedule the heap's
    /// modes share: every safepoint up to a traced size of 2,000, which a
    /// program that allocated little stays within -- the shipped world alone
    /// traces about 1,000 -- and above it a budget of 250.
    /// Measured over the goldens, 427 of 529 are then stressed at nine
    /// safepoints in ten or more, where a floor and budget of 1,000 stressed 21
    /// so, at 0.44 of that schedule's work: the floor decoupled from the budget
    /// keeps every small program's coverage whole and takes a quarter of a
    /// large program's.
    pub(crate) const HEAP_WALK: Pacing = Pacing {
        floor: 2_000,
        budget: 250,
    };

    /// The pacing of every other paced mode -- `COLLECT_HEAP`,
    /// `SUSPEND_FRAMES`, `COMPACT_CODE`, `PAUSE_DEBUGGER` and `STEP_DEBUGGER`:
    /// floor and budget alike, 1,000. The stress mode `COMPACT_CODE` is fed
    /// what a compaction walks (`code_zone_size`), which the global cache's
    /// 1,024 rows alone put at 4,096, so that no program lies within its floor:
    /// a compaction at every safepoint would free every baseline body before it
    /// spent its optimization budget, and the mode would never meet the
    /// optimized code it is there to move.
    pub(crate) const STANDARD: Pacing = Pacing {
        floor: 1_000,
        budget: 1_000,
    };

    /// Whether a schedule `safepoints_since_fired` safepoints after its last
    /// firing, this one counted, fires for a size of `size`, its wait being
    /// `wait`.
    fn due(self, safepoints_since_fired: usize, size: usize, wait: Wait) -> bool {
        let safepoints = safepoints_since_fired as u128;
        let times = u128::from(wait.times);
        if size <= self.floor {
            return safepoints >= times;
        }
        // No product of these passes 2^127.
        safepoints * self.budget as u128 * u128::from(WHOLE_WAIT)
            >= size as u128 * u128::from(wait.share) * times
    }
}

/// How long a schedule waits for its next firing, against the wait its
/// `Pacing` gives.
#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
struct Wait {
    /// How many times as long: 1, or under thin pacing what was drawn.
    times: u64,
    /// The share of the wait above the floor that is waited, in
    /// `WHOLE_WAIT`ths: all of it, or with a seed what was drawn.
    share: u64,
}

/// A whole wait's share (`Wait::share`).
#[cfg(debug_assertions)]
const WHOLE_WAIT: u64 = 1_024;

/// How many times a schedule fires at its dense pacing before thin pacing
/// draws longer waits (`NS_NEXT_STRESS_PACING=thin`): enough that a short
/// program meets every one of its safepoints as it does under dense pacing, so
/// that what thin pacing leaves out are a long program's repetitions.
#[cfg(debug_assertions)]
const DENSE_FIRINGS: usize = 2_000;

/// The longest wait thin pacing draws, in dense waits; 16 on average.
#[cfg(debug_assertions)]
const LONGEST_THIN_WAIT: u64 = 31;

/// What a stress schedule decides the turns of: a mode, or the three that act
/// on the heap together.
#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
pub(crate) enum Scheduled {
    HeapTogether,
    MoveObjects,
    CollectHeap,
    CollectNursery,
    SuspendFrames,
    CompactCode,
    LeaveCallers,
    PauseDebugger,
    StepDebugger,
}

#[cfg(debug_assertions)]
impl Scheduled {
    fn pacing(self) -> Pacing {
        match self {
            Scheduled::HeapTogether | Scheduled::MoveObjects | Scheduled::CollectNursery => {
                Pacing::HEAP_WALK
            }
            Scheduled::CollectHeap
            | Scheduled::SuspendFrames
            | Scheduled::CompactCode
            | Scheduled::LeaveCallers
            | Scheduled::PauseDebugger
            | Scheduled::StepDebugger => Pacing::STANDARD,
        }
    }

    /// Which of a seed's sequences the schedule draws from: one of its own, or
    /// two modes on together would wait alike.
    fn sequence(self) -> DrawnFor {
        DrawnFor::Schedule(self as u8)
    }
}

/// How many times `PAUSE_DEBUGGER`'s schedule counts each word of the
/// stack beside the traced size (`size_with_stack`): a stop reads every
/// frame's variables and their values' first children, measured at 70 to
/// 180 ns per stack word in a debug build, several times a move's cost per
/// traced unit, while the traced size counts a stack word once.
#[cfg(debug_assertions)]
pub(crate) const PAUSE_STACK_WEIGHT: usize = 8;

/// How many traced units `COMPACT_CODE`'s schedule counts each cell
/// and each body a compaction walks (`World::code_zone_work`,
/// `code_zone_size`). Measured in a debug build on the generated number
/// differentials, the programs heavy in code and light in heap this pacing
/// is for: a firing costs 16 to 29 ns per cell and body -- the compaction
/// itself 11 to 15, the rest the recompiles of the bodies it freed and the
/// safepoints they ask for -- where a move of the same program costs 8 to 9
/// ns per traced unit, 13 counting what follows it: 1.2 to 3.3 times. The
/// budget bounds each safepoint's work, so the weight takes the costliest
/// program's ratio, rounded up.
#[cfg(debug_assertions)]
pub(crate) const CODE_ZONE_WEIGHT: usize = 4;

/// The size a schedule of stops is fed: the traced size, with the stack's
/// `stack_words` counted `weight` times more, since every stop reads the
/// whole stack -- `PAUSE_DEBUGGER`'s (`PAUSE_STACK_WEIGHT`) and
/// `STEP_DEBUGGER`'s, whose burst reads it at each of its steps
/// (`debugger::STEP_DEBUGGER_BURST`). A deep stack's stops come as much
/// rarer as they cost more; a shallow program's are paced by its heap.
#[cfg(debug_assertions)]
pub(crate) fn size_with_stack(traced_size: usize, stack_words: usize, weight: usize) -> usize {
    traced_size.saturating_add(weight.saturating_mul(stack_words))
}

/// The size `COMPACT_CODE`'s schedule is fed: the cells and bodies a
/// compaction walks (`World::code_zone_work`), each `CODE_ZONE_WEIGHT`
/// traced units, and the stack's `stack_words` once each, as the traced
/// size counts them, since the compaction walks every activation to keep
/// the bodies they run -- measured at 1.6 ns per stack word in a debug
/// build, below a move's cost per traced unit. Without the stack a deep
/// recursion would compact at every safepoint, each compaction walking
/// all of it.
#[cfg(debug_assertions)]
pub(crate) fn code_zone_size(code_zone_work: usize, stack_words: usize) -> usize {
    code_zone_work
        .saturating_mul(CODE_ZONE_WEIGHT)
        .saturating_add(stack_words)
}

/// `MOVE_OBJECTS`'s schedule, and the safepoints it was asked at.
#[cfg(debug_assertions)]
pub(crate) struct MoveObjectsStress {
    schedule: StressSchedule,
    /// Every safepoint taken since the mode was turned on, moved at or
    /// not. For tests (`Interpreter::stress_safepoints`).
    safepoints: usize,
}

#[cfg(debug_assertions)]
impl MoveObjectsStress {
    pub(crate) fn new(schedule: StressSchedule) -> MoveObjectsStress {
        MoveObjectsStress {
            schedule,
            safepoints: 0,
        }
    }

    fn restart(&mut self) {
        self.schedule.restart();
        self.safepoints = 0;
    }
}

/// `COLLECT_NURSERY`'s schedule, and what its scavenges found.
#[cfg(debug_assertions)]
pub(crate) struct CollectNurseryStress {
    schedule: StressSchedule,
    /// Its scavenges that found an object in eden. For tests
    /// (`Interpreter::stress_filled_scavenges`): only such a one can lose an
    /// object a store hid from it.
    filled: usize,
}

#[cfg(debug_assertions)]
impl CollectNurseryStress {
    pub(crate) fn new(schedule: StressSchedule) -> CollectNurseryStress {
        CollectNurseryStress {
            schedule,
            filled: 0,
        }
    }

    fn restart(&mut self) {
        self.schedule.restart();
        self.filled = 0;
    }
}

/// The schedule of a paced stress mode, or of the heap's modes together, by its
/// `Pacing` (`Scheduled::pacing`): `Pacing::HEAP_WALK` for `COLLECT_NURSERY` as
/// for `MOVE_OBJECTS`, since the walk of the old space that verifies the
/// remembered set before each scavenge is proportional to the traced size as a
/// move is, and `Pacing::STANDARD` for the other modes -- `COMPACT_CODE`'s fed
/// what a compaction walks rather than the traced size (`code_zone_size`).
///
/// Its waits are the pacing's own unless the environment says otherwise
/// (`stress::Timing`): with a seed each wait above the floor is drawn between
/// half and one and a half times as long, so that another seed meets other
/// safepoints at the same density, and under thin pacing, past
/// `DENSE_FIRINGS`, each wait is drawn 1 to `LONGEST_THIN_WAIT` times as long.
/// Drawn at a firing, so that a safepoint's decision is constant work.
#[cfg(debug_assertions)]
pub(crate) struct StressSchedule {
    scheduled: Scheduled,
    timing: Timing,
    /// What its waits, and a shared schedule's actions, are drawn from.
    draws: Draws,
    /// The wait under way.
    wait: Wait,
    safepoints_since_fired: usize,
    /// How many times this schedule has actually fired since the mode was
    /// turned on -- incremented only when `due` answers `true`, never
    /// merely on a safepoint taken, and in a mode that acts on the heap also
    /// when the shared schedule draws it. `Interpreter::moves` cannot stand in
    /// for this: an ordinary collection or scavenge advances it too, so it
    /// cannot tell "the stress mode worked" from "something else did". For
    /// tests (`Interpreter::stress_collections`,
    /// `Interpreter::stress_scavenges`): without this, a schedule whose
    /// `due` always answered `false` would still pass every existing
    /// assertion -- the gate would be a no-op that stays green.
    fired: usize,
}

#[cfg(debug_assertions)]
impl StressSchedule {
    /// A schedule that has not fired yet, timed as the environment says.
    pub(crate) fn new(scheduled: Scheduled) -> StressSchedule {
        StressSchedule::timed(scheduled, Timing::from_env())
    }

    /// `new`, timed by `timing`.
    fn timed(scheduled: Scheduled, timing: Timing) -> StressSchedule {
        let mut schedule = StressSchedule {
            scheduled,
            timing,
            draws: timing.draws(scheduled.sequence()),
            wait: Wait {
                times: 1,
                share: WHOLE_WAIT,
            },
            safepoints_since_fired: 0,
            fired: 0,
        };
        schedule.wait = schedule.draw_wait();
        schedule
    }

    /// Starts afresh, as if it had not fired yet.
    fn restart(&mut self) {
        *self = StressSchedule::timed(self.scheduled, self.timing);
    }

    /// Counts one safepoint and answers whether the schedule fires there,
    /// fed `size`.
    pub(crate) fn due(&mut self, size: usize) -> bool {
        self.safepoints_since_fired += 1;
        let pacing = self.scheduled.pacing();
        if !pacing.due(self.safepoints_since_fired, size, self.wait) {
            return false;
        }
        self.safepoints_since_fired = 0;
        self.fired += 1;
        self.wait = self.draw_wait();
        true
    }

    /// The wait for the next firing, which draws nothing where neither a seed
    /// nor thin pacing asks for a draw.
    fn draw_wait(&mut self) -> Wait {
        let thin = self.timing.thin && self.fired >= DENSE_FIRINGS;
        Wait {
            times: if thin {
                1 + self.draws.below(LONGEST_THIN_WAIT)
            } else {
                1
            },
            share: if self.timing.seed.is_some() {
                WHOLE_WAIT / 2 + self.draws.below(WHOLE_WAIT + 1)
            } else {
                WHOLE_WAIT
            },
        }
    }

    /// The schedule of `scheduled` where the environment variable `variable`
    /// asks for its mode: set, and neither empty nor `0`.
    pub(crate) fn from_env(variable: &str, scheduled: Scheduled) -> Option<StressSchedule> {
        let requested =
            std::env::var_os(variable).is_some_and(|value| !value.is_empty() && value != "0");
        requested.then(|| StressSchedule::new(scheduled))
    }
}

impl Interpreter {
    /// Tenures everything now, between entries, where only roots hold
    /// values: `image::load` makes the shipped world
    /// old before the graph pass allocates old.
    pub(crate) fn tenure_now(&mut self) {
        assert!(!self.running, "tenure_now is for between runs");
        self.world.scavenge(true);
    }

    /// Says whether compiled frames may stand through a safepoint
    /// (`jit::standing::stands`): not while a stress mode does more there
    /// than collect, move objects or code, or free code, which needs the
    /// interpreter's frames, nor where a test asked for every safepoint to
    /// take the full exit.
    fn compiled_frames_stand_unless_refused(&mut self) {
        #[cfg(ns_jit)]
        {
            let refused = self.every_safepoint_exits;
            #[cfg(debug_assertions)]
            let refused = refused || self.stress.need_the_interpreters_frames();
            self.enter(|mutator| mutator.jit.every_safepoint_exits = refused);
        }
    }

    /// Has every safepoint find the interpreter's frames alone, or no
    /// longer: compiled frames that would stand through a collection leave
    /// their code instead, as they do for every other safepoint. For tests
    /// of what such an exit does.
    #[doc(hidden)]
    pub fn set_every_safepoint_exits(&mut self, exits: bool) {
        self.every_safepoint_exits = exits;
        self.compiled_frames_stand_unless_refused();
    }
}

#[cfg(debug_assertions)]
impl Interpreter {
    /// Moves everything now, between runs, where only roots hold values. For
    /// tests; the stress mode moves at safepoints of the run loop instead.
    pub fn move_now(&mut self) {
        assert!(!self.running, "move_now is for between runs");
        self.world.move_everything();
    }

    /// Collects now, between runs, where only roots hold values. For tests;
    /// the run loop collects at a safepoint instead.
    pub fn collect_now(&mut self) {
        assert!(!self.running, "collect_now is for between runs");
        self.world.collect();
    }

    /// Scavenges now, between runs, where only roots hold values. For
    /// tests; the run loop scavenges at a safepoint instead.
    pub fn scavenge_now(&mut self) {
        assert!(!self.running, "scavenge_now is for between runs");
        self.world.scavenge(false);
    }

    /// Sets eden's occupied bytes at which an allocation asks for a
    /// scavenge, so a test can reach the trigger without filling eden
    /// first.
    pub fn set_scavenge_threshold(&mut self, bytes: usize) {
        self.world.set_scavenge_threshold(bytes);
    }

    /// Holds the stress modes' bit of the safepoint request
    /// (`heap::STRESS_HOLD`) exactly while a stress mode is on, since any
    /// one alone must keep every safepoint coming back to `safepoint`:
    /// what every `set_stress_*` does after switching its own mode.
    ///
    /// Turning the last mode off this way drops only the hold. A
    /// collection, a scavenge or a compaction of the code zone still
    /// pending keeps its own bit (`heap::REAL_REQUEST`), and the
    /// debugger's pause and commands keep theirs, so the next poll still
    /// serves each of them, and the depth limit stays lowered while any
    /// of them stands (`Heap::synchronize_depth_limit`).
    pub(super) fn hold_safepoints_for_stress(&mut self) {
        self.world
            .set_safepoint_requested(self.stress.hold_safepoints());
        self.compiled_frames_stand_unless_refused();
    }

    /// Starts every stress mode's schedule afresh at the boot's end
    /// (`bootstrap_on`), each mode left on or off as it is: the safepoints
    /// since `MOVE_OBJECTS`, `COLLECT_HEAP`, `COLLECT_NURSERY`,
    /// `SUSPEND_FRAMES`, `COMPACT_CODE`, `LEAVE_CALLERS` and `PAUSE_DEBUGGER`
    /// last fired, their counts and their draws, `STEP_DEBUGGER`'s burst and
    /// rotation, a step it left in progress ended, `CLEAR_CACHES`'s and
    /// `PATCH_STATEMENTS`'s counts, the patches kept, and `FORCE_DEOPTS`'s and
    /// `DISCARD_OPTIMIZED`'s countdowns. The modes act during the boot, which
    /// runs the shipped modules' code like any other; but where a mode acts in
    /// a program's run is counted from the program's first safepoint, never
    /// from the boot's, so that a program runs the same whether the boot
    /// decoded the embedded shipped code or compiled the source
    /// (`docs/design/core-library.md`, "The embedded shipped code").
    pub(super) fn restart_stress_schedules(&mut self) {
        // The stress modes `CLEAR_CACHES` and `PATCH_STATEMENTS` have no
        // schedule; their counts are below.
        let StressModes {
            heap,
            clear_caches: _,
            suspend_frames,
            compact_code,
            leave_callers,
            pause_debugger,
            patch_statements: _,
            step_debugger,
        } = &mut self.stress;
        heap.restart();
        for schedule in [suspend_frames, compact_code, leave_callers, pause_debugger]
            .into_iter()
            .flatten()
        {
            schedule.restart();
        }
        if step_debugger.is_some() {
            if self.debugger.is_none() {
                self.enter(crate::debugger::stepping::end);
            }
            self.stress.step_debugger = Some(crate::debugger::StepDebuggerStress::default());
        }
        self.cache_invalidations = 0;
        self.enter(|mutator| {
            mutator.breakpoints.restart_stress_hits();
            mutator.jit.restart_stress_countdowns();
        });
    }

    /// Turns the stress mode on or off for this interpreter, whatever
    /// `NS_NEXT_STRESS_MOVE_OBJECTS` says. For tests. Keeps the safepoint
    /// request set while any other stress mode is on
    /// (`hold_safepoints_for_stress`).
    pub fn set_stress_move_objects(&mut self, enabled: bool) {
        self.stress.heap.move_objects =
            enabled.then(|| MoveObjectsStress::new(StressSchedule::new(Scheduled::MoveObjects)));
        self.stress.heap.together.restart();
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `COLLECT_HEAP` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_COLLECT_HEAP` says. For tests. Keeps the
    /// safepoint request set while any other stress mode is on
    /// (`hold_safepoints_for_stress`).
    pub fn set_stress_collect_heap(&mut self, enabled: bool) {
        self.stress.heap.collect_heap =
            enabled.then(|| StressSchedule::new(Scheduled::CollectHeap));
        self.stress.heap.together.restart();
        self.world.set_eager_slides(enabled);
        self.shrink_pairs_for_stress();
        self.hold_safepoints_for_stress();
    }

    /// Under the stress mode `COLLECT_HEAP` or `COMPACT_CODE`, every
    /// reservation's shrink pair is one page of threshold and one of headroom,
    /// undamped, so that each of the modes' collections and compactions in the
    /// band gives back nearly everything above a high mark at once, and every
    /// later push, row and install takes the growth again: the stress runs then
    /// check that every bound machine code reads is lowered before its pages go
    /// (`heap::limits::Shrink`). Otherwise the default pairs. Turning
    /// either mode on or off sets the pairs afresh, over any a test set.
    pub(super) fn shrink_pairs_for_stress(&mut self) {
        let pairs = if self.stress.heap.collect_heap.is_some() || self.stress.compact_code.is_some()
        {
            let page = ns_memory::Reservation::page_size();
            let one_page = crate::Shrink {
                threshold: page,
                headroom: page,
            };
            crate::ShrinkPairs {
                stack: one_page,
                cells: one_page,
                machine_entries: one_page,
                optimized_copies: one_page,
                application_ids: one_page,
                code_zone: one_page,
                damped: false,
            }
        } else {
            crate::ShrinkPairs::default()
        };
        self.world.set_shrink_pairs(pairs);
    }

    /// Turns the stress mode `COLLECT_NURSERY` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_COLLECT_NURSERY` says. For tests. Keeps the
    /// safepoint request set while any other stress mode is on
    /// (`hold_safepoints_for_stress`).
    pub fn set_stress_collect_nursery(&mut self, enabled: bool) {
        self.stress.heap.collect_nursery = enabled
            .then(|| CollectNurseryStress::new(StressSchedule::new(Scheduled::CollectNursery)));
        self.stress.heap.together.restart();
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `SUSPEND_FRAMES` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_SUSPEND_FRAMES` says. For tests. Keeps the
    /// safepoint request set while any other stress mode is on
    /// (`hold_safepoints_for_stress`).
    pub fn set_stress_suspend_frames(&mut self, enabled: bool) {
        self.stress.suspend_frames = enabled.then(|| StressSchedule::new(Scheduled::SuspendFrames));
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `COMPACT_CODE` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_COMPACT_CODE` says: the code zone compacted at
    /// the safepoints its schedule picks, every body no activation runs freed.
    /// For tests. Keeps the safepoint request set while any other stress
    /// mode is on (`hold_safepoints_for_stress`).
    pub fn set_stress_compact_code(&mut self, enabled: bool) {
        self.stress.compact_code = enabled.then(|| StressSchedule::new(Scheduled::CompactCode));
        self.shrink_pairs_for_stress();
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `LEAVE_CALLERS` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_LEAVE_CALLERS` says: on, with the stress mode
    /// `OPTIMIZE_EARLY`, since only a frame of optimized code leaves, each such
    /// frame that stands through a safepoint its schedule picks leaves its code
    /// once its callee returns; off, the stress mode `OPTIMIZE_EARLY` left on.
    /// For tests. Keeps the safepoint request set while any other stress mode
    /// is on (`hold_safepoints_for_stress`).
    pub fn set_stress_leave_callers(&mut self, enabled: bool) {
        if enabled {
            self.set_stress_optimize_early(true);
        }
        self.stress.leave_callers = enabled.then(|| StressSchedule::new(Scheduled::LeaveCallers));
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `PAUSE_DEBUGGER` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_PAUSE_DEBUGGER` says: the run stopped as for a
    /// debugger's pause at the safepoints its schedule picks, its stack
    /// read, and continued. For tests. Keeps the safepoint request set
    /// while any other stress mode is on (`hold_safepoints_for_stress`).
    pub fn set_stress_pause_debugger(&mut self, enabled: bool) {
        self.stress.pause_debugger = enabled.then(|| StressSchedule::new(Scheduled::PauseDebugger));
        self.hold_safepoints_for_stress();
    }

    /// Attaches a debugger in the middle of a run, right after the next
    /// full collection the program asks for, and sends its remote to
    /// `remotes`. For tests: a host attaches between two runs, where no
    /// frame has dropped a variable yet, and what attaching finds in a
    /// frame that did is decided whichever way it comes to be attached.
    #[doc(hidden)]
    pub fn attach_debugger_after_a_collection(
        &mut self,
        remotes: std::sync::mpsc::Sender<crate::debugger::DebugRemote>,
    ) {
        self.attach_after_collection = Some((remotes, false));
    }

    /// `attach_debugger_after_a_collection`, at a scavenge too, after which
    /// no pre-pass has dropped what a frame no longer needs but where the
    /// scavenge did.
    #[doc(hidden)]
    pub fn attach_debugger_after_a_scavenge(
        &mut self,
        remotes: std::sync::mpsc::Sender<crate::debugger::DebugRemote>,
    ) {
        self.attach_after_collection = Some((remotes, true));
    }

    /// Turns the stress mode `PATCH_STATEMENTS` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_PATCH_STATEMENTS` says: at every safepoint,
    /// every statement start of each running body not patched yet patched
    /// with a breakpoint that never stops, each hit counted and gone past.
    /// Turned off, every slot only its patches held gets its original
    /// back. For tests. Keeps the safepoint request set while any other
    /// stress mode is on (`hold_safepoints_for_stress`).
    pub fn set_stress_patch_statements(&mut self, enabled: bool) {
        if self.stress.patch_statements && !enabled {
            self.enter(crate::debugger::breakpoints::end_stress);
        }
        self.stress.patch_statements = enabled;
        self.hold_safepoints_for_stress();
    }

    /// Turns the stress mode `STEP_DEBUGGER` on or off for this interpreter,
    /// whatever `NS_NEXT_STRESS_STEP_DEBUGGER` says: at the safepoints its
    /// schedule picks, the run stopped as for a debugger's pause, and from
    /// there a burst of steps taken, into, over and out in turn, the stack read
    /// at every stop. Turned off, a step it left in progress ends. For tests.
    /// Keeps the safepoint request set while any other stress mode is on
    /// (`hold_safepoints_for_stress`).
    pub fn set_stress_step_debugger(&mut self, enabled: bool) {
        if self.stress.step_debugger.is_some() && !enabled && self.debugger.is_none() {
            self.enter(crate::debugger::stepping::end);
        }
        self.stress.step_debugger = enabled.then(crate::debugger::StepDebuggerStress::default);
        self.hold_safepoints_for_stress();
    }

    /// How many of `STEP_DEBUGGER`'s steps have stopped since it was
    /// switched on or the boot ended; 0 while it is off.
    pub fn stress_steps(&self) -> usize {
        self.stress
            .step_debugger
            .as_ref()
            .map_or(0, |stress| stress.stopped)
    }

    /// The steps of each of `STEP_DEBUGGER`'s bursts
    /// (`debugger::STEP_DEBUGGER_BURST`), for a test's bounds.
    #[doc(hidden)]
    pub fn stress_step_burst() -> usize {
        crate::debugger::STEP_DEBUGGER_BURST
    }

    /// How many of `STEP_DEBUGGER`'s steps it ended itself, still in
    /// progress several periods of its schedule after a burst fell due,
    /// since it was switched on or the boot ended; 0 while it is off.
    pub fn stress_steps_ended(&self) -> usize {
        self.stress
            .step_debugger
            .as_ref()
            .map_or(0, |stress| stress.ended)
    }

    /// How many times a `Breakpoint` arm went past a slot the stress mode
    /// `PATCH_STATEMENTS` patched since the mode was switched on or the boot
    /// ended; 0 while it is off.
    pub fn stress_breakpoint_hits(&mut self) -> usize {
        self.enter(|mutator| mutator.breakpoints.stress_hits())
    }

    /// How many times a step went on as a step into from a suspended
    /// frame, the first one below the frame the program goes on in that
    /// the step filters do not filter. For tests.
    pub fn steps_from_suspended_frames(&mut self) -> usize {
        self.enter(|mutator| mutator.breakpoints.steps_from_suspended())
    }

    /// How many times the stress mode `PAUSE_DEBUGGER` has stopped the run
    /// since it was turned on or the boot ended; 0 while it is off.
    pub fn stress_pauses(&self) -> usize {
        self.stress
            .pause_debugger
            .as_ref()
            .map_or(0, |stress| stress.fired)
    }

    /// How many of `PAUSE_DEBUGGER`'s stops came where a collection
    /// was asked for, which read the stack and evaluated nothing. For tests.
    pub fn stress_pauses_ahead_of_a_collection(&self) -> usize {
        self.pauses_ahead_of_a_collection
    }

    /// How many compactions the stress mode `COMPACT_CODE` has made since it
    /// was turned on or the boot ended; 0 while it is off. A compaction a full
    /// zone asked for never advances this.
    pub fn stress_zone_compactions(&self) -> usize {
        self.stress
            .compact_code
            .as_ref()
            .map_or(0, |stress| stress.fired)
    }

    /// How many safepoints the stress mode `LEAVE_CALLERS` has had the frames
    /// that stood through leave at since it was turned on or the boot ended; 0
    /// while it is off.
    pub fn stress_leaves(&self) -> usize {
        self.stress
            .leave_callers
            .as_ref()
            .map_or(0, |stress| stress.fired)
    }

    /// How many times this interpreter's heap has moved everything -- a
    /// move, or a collection's compaction, both of which relocate every
    /// survivor and so advance the same epoch: a handle into the
    /// arrangement before either is exactly as stale as one into the
    /// arrangement before the other. Does not tell the two apart, so a test
    /// pinning that the *collect* stress mode specifically did something
    /// uses `stress_collections` instead.
    pub fn moves(&self) -> u32 {
        self.world.move_epoch()
    }

    /// Sets the collection floor and the next limit directly, in bytes of
    /// objects allocated, so a test can reach the trigger without
    /// allocating up to `COLLECTION_FLOOR` first.
    pub fn set_collection_floor(&mut self, floor: usize) {
        self.world.set_collection_floor(floor);
    }

    /// How many safepoints the stress mode has taken since it was turned
    /// on or the boot ended, whether or not each moved; 0 while it is off.
    /// For tests: with `moves`, it pins that a heap within the budget moves
    /// at every safepoint.
    pub fn stress_safepoints(&self) -> usize {
        self.stress
            .heap
            .move_objects
            .as_ref()
            .map_or(0, |stress| stress.safepoints)
    }

    /// How many times the stress mode `MOVE_OBJECTS` has moved everything since
    /// it was turned on or the boot ended; 0 while it is off.
    pub fn stress_moves(&self) -> usize {
        self.stress
            .heap
            .move_objects
            .as_ref()
            .map_or(0, |stress| stress.schedule.fired)
    }

    /// How many collections the stress mode `COLLECT_HEAP` has actually caused
    /// since it was turned on or the boot ended; 0 while it is off. Unlike
    /// `moves`, an ordinary collection never advances this, so it is what a
    /// test pins against to show the mode did something, rather than
    /// merely being a schedule that never fires.
    pub fn stress_collections(&self) -> usize {
        self.stress
            .heap
            .collect_heap
            .as_ref()
            .map_or(0, |stress| stress.fired)
    }

    /// How many scavenges the stress mode `COLLECT_NURSERY` has actually caused
    /// since it was turned on or the boot ended, each after verifying the
    /// remembered set; 0 while it is off. An ordinary scavenge never
    /// advances this.
    pub fn stress_scavenges(&self) -> usize {
        self.stress
            .heap
            .collect_nursery
            .as_ref()
            .map_or(0, |stress| stress.schedule.fired)
    }

    /// How many of those scavenges found an object in eden.
    pub fn stress_filled_scavenges(&self) -> usize {
        self.stress
            .heap
            .collect_nursery
            .as_ref()
            .map_or(0, |stress| stress.filled)
    }

    /// How many times the stress mode `SUSPEND_FRAMES` has suspended every
    /// activation of the run and resumed the top one since it was turned
    /// on or the boot ended; 0 while it is off.
    pub fn stress_suspensions(&self) -> usize {
        self.stress
            .suspend_frames
            .as_ref()
            .map_or(0, |stress| stress.fired)
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    /// A scavenge that leaves the old space past its limit asks for a
    /// collection, which one round of `serve_pending_collection` leaves
    /// pending; before a checked evaluation takes its marks, every round
    /// is served, so that nothing pending refuses it before it ran.
    // spec: vm.activation.evaluation-checked
    #[test]
    fn a_checked_evaluation_begins_with_nothing_pending() {
        let mut interpreter = crate::Interpreter::bootstrap();
        // The shipped world old, so that the old space is past any limit.
        interpreter.tenure_now();
        interpreter.set_scavenge_threshold(4096);
        for _ in 0..4096 {
            if interpreter.world.scavenge_requested() {
                break;
            }
            interpreter.enter(|mutator| {
                mutator.new_string(String::from("past the threshold"));
            });
        }
        assert!(interpreter.world.scavenge_requested());
        assert!(!interpreter.world.collection_requested());
        // Past the limit only now, so that the scavenge, not the
        // allocation, asks for the collection.
        interpreter.set_collection_floor(1);
        interpreter.serve_collections_before_checked_evaluation();
        assert!(!interpreter.world.scavenge_requested());
        assert!(
            !interpreter.world.collection_requested(),
            "the collection the scavenge asked for was served too"
        );
    }

    /// The schedule of `scheduled` without what the environment says.
    fn dense(scheduled: Scheduled) -> StressSchedule {
        StressSchedule::timed(scheduled, Timing::DENSE)
    }

    #[test]
    fn a_heap_within_the_floor_moves_at_every_safepoint() {
        let mut stress = dense(Scheduled::MoveObjects);
        for _ in 0..10 {
            assert!(stress.due(Pacing::HEAP_WALK.floor));
        }
    }

    /// Past the floor, a move comes once the safepoints since the last one
    /// reach the traced size over the budget, rounded up -- 9 for a size of
    /// the floor and one, 11 for ten budgets and one past the floor -- so
    /// a move's cost, proportional to the size, is spread over as many
    /// safepoints.
    #[test]
    fn a_heap_past_the_floor_moves_once_per_its_size_over_the_budget() {
        let mut stress = dense(Scheduled::MoveObjects);
        let size = Pacing::HEAP_WALK.floor + 1;
        let due: Vec<bool> = (0..18).map(|_| stress.due(size)).collect();
        assert_eq!(due.iter().filter(|due| **due).count(), 2);
        assert!(due[8] && due[17]);
        let mut stress = dense(Scheduled::MoveObjects);
        let size = 10 * Pacing::HEAP_WALK.budget + 1;
        let due: Vec<bool> = (0..22).map(|_| stress.due(size)).collect();
        assert_eq!(due.iter().filter(|due| **due).count(), 2);
        assert!(due[10] && due[21]);
    }

    /// The floor and the budget are two numbers: below the floor every
    /// safepoint fires whatever the budget, and the standard pacing keeps
    /// both at 1,000, so that a size between them fires at every
    /// safepoint under the heap walk's pacing and at every second under
    /// the standard one.
    #[test]
    fn the_floor_and_the_budget_pace_apart() {
        let mut heap_walk = dense(Scheduled::CollectNursery);
        let mut standard = dense(Scheduled::CollectHeap);
        let size = 1_500;
        let heap_walk_fired = (0..10).filter(|_| heap_walk.due(size)).count();
        let standard_fired = (0..10).filter(|_| standard.due(size)).count();
        assert_eq!((heap_walk_fired, standard_fired), (10, 5));
        assert_eq!((heap_walk.fired, standard.fired), (10, 5));
        let mut standard = dense(Scheduled::CollectHeap);
        assert!((0..10).all(|_| standard.due(Pacing::STANDARD.floor)));
    }

    /// `COMPACT_CODE`'s schedule is fed its cells and bodies, weighted, and its
    /// stack: even the global cache's 1,024 rows alone lie above the floor, so
    /// that a small program compacts at about every fifth safepoint, and a
    /// program of 10,000, heavy in code however little it allocates, or one as
    /// deep in recursion, once per its size over the budget.
    #[test]
    fn the_zone_schedule_is_paced_by_what_a_compaction_walks() {
        let small = code_zone_size(1_024, 0);
        assert_eq!(small, 1_024 * CODE_ZONE_WEIGHT);
        assert!(small > Pacing::STANDARD.floor);
        let mut schedule = dense(Scheduled::CollectHeap);
        let fired = (0..10).filter(|_| schedule.due(small)).count();
        assert_eq!(fired, 2);
        for size in [code_zone_size(10_000, 0), code_zone_size(1_000, 100_000)] {
            let mut schedule = dense(Scheduled::CollectHeap);
            let safepoints = size.div_ceil(Pacing::STANDARD.budget);
            let fired = (0..2 * safepoints).filter(|_| schedule.due(size)).count();
            assert_eq!(fired, 2);
        }
        assert_eq!(code_zone_size(usize::MAX, 1), usize::MAX);
    }

    /// A stop's schedule is fed the stack's words, weighted, beside the
    /// traced size: a deep stack's stops come rarer than its heap alone
    /// would pace them.
    #[test]
    fn a_deep_stack_spaces_the_stops_out() {
        assert_eq!(size_with_stack(1_000, 0, PAUSE_STACK_WEIGHT), 1_000);
        let size = size_with_stack(1_000, 1_000, PAUSE_STACK_WEIGHT);
        assert_eq!(size, 9_000);
        let mut schedule = dense(Scheduled::CollectHeap);
        let fired = (0..18).filter(|_| schedule.due(size)).count();
        assert_eq!(fired, 2);
        assert_eq!(
            size_with_stack(usize::MAX, 1, PAUSE_STACK_WEIGHT),
            usize::MAX
        );
    }

    /// Sizes below, between and above every floor, a different one at each
    /// safepoint.
    fn sizes() -> impl Iterator<Item = usize> {
        (0..).map(|safepoint: usize| 500 + safepoint * 37 % 9_000)
    }

    /// The heap's modes, those of `modes` switched on, timed by `timing`.
    fn heap_stress(modes: &[HeapAction], timing: Timing) -> HeapStress {
        let schedule = |action, scheduled| {
            modes
                .contains(&action)
                .then(|| StressSchedule::timed(scheduled, timing))
        };
        HeapStress {
            move_objects: schedule(HeapAction::Move, Scheduled::MoveObjects)
                .map(MoveObjectsStress::new),
            collect_heap: schedule(HeapAction::Collect, Scheduled::CollectHeap),
            collect_nursery: schedule(HeapAction::Scavenge, Scheduled::CollectNursery)
                .map(CollectNurseryStress::new),
            together: StressSchedule::timed(Scheduled::HeapTogether, timing),
        }
    }

    const EVERY_ACTION: [HeapAction; 3] =
        [HeapAction::Move, HeapAction::Collect, HeapAction::Scavenge];

    /// What the heap's modes, all on, do at each of 20,000 safepoints.
    fn actions(timing: Timing) -> Vec<Option<HeapAction>> {
        let mut stress = heap_stress(&EVERY_ACTION, timing);
        sizes().take(20_000).map(|size| stress.due(size)).collect()
    }

    /// Without a seed and with dense pacing, a heap mode on alone acts where
    /// its floor and its budget say and nowhere else.
    #[test]
    fn a_heap_mode_alone_keeps_its_schedule() {
        for (action, floor, budget) in [
            (HeapAction::Move, 2_000, 250),
            (HeapAction::Collect, 1_000, 1_000),
            (HeapAction::Scavenge, 2_000, 250),
        ] {
            let mut stress = heap_stress(&[action], Timing::DENSE);
            let mut since = 0;
            for size in sizes().take(20_000) {
                since += 1;
                let expected = size <= floor || since * budget >= size;
                if expected {
                    since = 0;
                }
                assert_eq!(stress.due(size), expected.then_some(action));
            }
        }
    }

    /// Any two or all three of the heap's modes act by one schedule, paced as
    /// `MOVE_OBJECTS`'s, each about as often as its weight says and counted as
    /// its own firing.
    #[test]
    fn the_heap_s_modes_share_the_firings_by_their_weights() {
        for modes in [
            &EVERY_ACTION[..],
            &EVERY_ACTION[..2],
            &EVERY_ACTION[1..],
            &[HeapAction::Move, HeapAction::Scavenge],
        ] {
            let mut stress = heap_stress(modes, Timing::DENSE);
            let mut alone = dense(Scheduled::MoveObjects);
            let mut counts = [0_usize; 3];
            for size in sizes().take(20_000) {
                let action = stress.due(size);
                assert_eq!(action.is_some(), alone.due(size));
                if let Some(action) = action {
                    counts[action as usize] += 1;
                }
            }
            let weight_of = |action| {
                HEAP_WEIGHTS
                    .iter()
                    .find(|(weighted, _)| *weighted == action)
                    .map_or(0, |(_, weight)| *weight)
            };
            let weights: u64 = modes.iter().copied().map(weight_of).sum();
            for action in EVERY_ACTION {
                let count = counts[action as usize];
                let fired = stress.schedule_of(action).map(|schedule| schedule.fired);
                assert_eq!(fired, modes.contains(&action).then_some(count));
                if modes.contains(&action) {
                    let expected = alone.fired as u64 * weight_of(action) / weights;
                    assert!(
                        (count as u64).abs_diff(expected) * 10 < expected,
                        "{action:?} acted {count} times of {expected}, of {modes:?}"
                    );
                }
            }
        }
    }

    /// How many safepoints each of `firings` firings of `schedule` came after
    /// the one before, at `size`.
    fn waits(schedule: &mut StressSchedule, size: usize, firings: usize) -> Vec<usize> {
        (0..firings)
            .map(|_| 1 + (0..).take_while(|_| !schedule.due(size)).count())
            .collect()
    }

    #[test]
    fn thin_pacing_is_dense_for_the_first_2_000_firings() {
        let thin = Timing {
            thin: true,
            ..Timing::DENSE
        };
        for (size, dense_wait) in [(500, 1), (10_000, 10)] {
            let mut schedule = StressSchedule::timed(Scheduled::CompactCode, thin);
            let waited = waits(&mut schedule, size, 4_000);
            let (first, drawn) = waited.split_at(2_000);
            assert!(first.iter().all(|wait| *wait == dense_wait));
            assert!(
                drawn
                    .iter()
                    .all(|wait| (dense_wait..=31 * dense_wait).contains(wait))
            );
            for times in [1, 16, 31] {
                assert!(drawn.contains(&(times * dense_wait)), "{times} times");
            }
        }
    }

    #[test]
    fn a_seed_repeats_every_draw() {
        for thin in [false, true] {
            let seeded = |seed| Timing {
                thin,
                seed: Some(seed),
            };
            for seed in [0, 1, u64::MAX] {
                assert_eq!(actions(seeded(seed)), actions(seeded(seed)));
                assert_ne!(actions(seeded(seed)), actions(seeded(2)));
            }
        }
    }

    #[test]
    fn without_a_seed_the_draws_are_the_constant_s() {
        for thin in [false, true] {
            let unseeded = Timing { thin, seed: None };
            assert_eq!(actions(unseeded), actions(unseeded));
        }
        // The first actions of the constant's sequence, which every run without
        // a seed repeats.
        let first: Vec<HeapAction> = actions(Timing::DENSE)
            .into_iter()
            .flatten()
            .take(8)
            .collect();
        use HeapAction::{Collect, Move, Scavenge};
        assert_eq!(
            first,
            [
                Scavenge, Scavenge, Scavenge, Scavenge, Move, Scavenge, Collect, Scavenge
            ]
        );
    }

    /// A seed draws a wait above the floor evenly between half and one and a
    /// half times the dense one, so that the density stays; within the floor
    /// every safepoint still fires.
    #[test]
    fn a_seed_spreads_the_waits_and_keeps_their_density() {
        let seeded = Timing {
            thin: false,
            seed: Some(5),
        };
        let mut schedule = StressSchedule::timed(Scheduled::SuspendFrames, seeded);
        assert!(
            waits(&mut schedule, 1_000, 100)
                .iter()
                .all(|wait| *wait == 1)
        );
        // One wait was drawn before the size changed; all are as wide.
        let waited = waits(&mut schedule, 100_000, 4_000);
        assert!(waited.iter().all(|wait| (50..=150).contains(wait)));
        let mean = waited.iter().sum::<usize>() / waited.len();
        assert!((97..=103).contains(&mean), "a mean wait of {mean}");
        assert!(waited.iter().any(|wait| *wait < 55) && waited.iter().any(|wait| *wait > 145));
    }

    /// Two modes on together draw their waits apart.
    #[test]
    fn two_schedules_of_a_seed_wait_apart() {
        let seeded = Timing {
            thin: true,
            seed: Some(5),
        };
        let drawn = |scheduled| waits(&mut StressSchedule::timed(scheduled, seeded), 100_000, 50);
        assert_ne!(
            drawn(Scheduled::SuspendFrames),
            drawn(Scheduled::CompactCode)
        );
    }

    /// Started afresh a schedule repeats its draws, so that a program's turns
    /// do not depend on what the boot drew.
    #[test]
    fn a_restarted_schedule_repeats_its_draws() {
        let timing = Timing {
            thin: true,
            seed: Some(9),
        };
        let mut stress = heap_stress(&EVERY_ACTION, timing);
        let mut run = || {
            let acted: Vec<_> = sizes().take(20_000).map(|size| stress.due(size)).collect();
            stress.restart();
            acted
        };
        assert_eq!(run(), run());
    }
}
