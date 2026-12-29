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
use crate::heap::DEBUGGER_COMMANDS;
use crate::heap::walk::StackPosition;
#[cfg(debug_assertions)]
use crate::stress::schedule::{HeapAction, PAUSE_STACK_WEIGHT, code_zone_size, size_with_stack};
#[cfg(all(ns_jit, debug_assertions))]
use crate::stress::{StandingTurns, schedule::StressSchedule};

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
    /// collection: here no machine code runs, and the return addresses of the
    /// frames that stand below the interpreter's are rewritten with the
    /// bodies moved (`jit::zone`). The one exception: before a checked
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
        #[cfg(all(test, debug_assertions))]
        self.enter(|mutator| mutator.record_program());
        // The trace's events are delivered first, before a debugger's
        // stop or a collection, so that the sink hears of them in the order
        // they happened; and again last, whichever way the safepoint ends,
        // so that what it recorded -- an optimization, a compaction, a
        // collection's frees and invalidations -- never outlives it. The
        // first also names the bodies the profile counted at since the
        // last flush, before the collection could let one die
        // (`trace_events::profile::at_flush`).
        self.flush_trace();
        // A debugger's stop reads and writes every variable of every frame,
        // which it finds in the interpreter's layout, and has the frames go on
        // interpreted; the stress modes' stops and patches too. It is made
        // once however many commands it serves, and a frame is rebuilt at most
        // once each time it was compiled code's. A collection, a compile, a
        // compaction of the code zone and a command that stops nothing find
        // the compiled frames below standing.
        #[cfg(debug_assertions)]
        let stops_for_stress = self.world.stress().stop_or_patch();
        #[cfg(not(debug_assertions))]
        let stops_for_stress = false;
        self.enter(|mutator| {
            let heap = &mutator.heap;
            if stops_for_stress || heap.debugger_bits() & !DEBUGGER_COMMANDS != 0 {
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
            // Before the program goes on: a host attaches where no frame has
            // dropped a variable yet, and code compiled for the debugger would
            // take one that did for a frame holding every variable.
            remote.pause();
            remotes
                .send(remote)
                .expect("the test waits for the remote it asked for");
        }
    }

    /// Serves the safepoint compiled frames stand through
    /// (`jit::standing::stands`), if some do, and answers whether they do:
    /// what is asked for of it are a debugger's commands that stop nothing, an
    /// optimizing compile, a compaction of the code zone, a scavenge or a full
    /// collection, or in a debug build that the stress modes that make one of
    /// those, move every object or free optimized copies have their turn, in
    /// the order `serve_safepoint` gives them. The frames are read once, before
    /// the first of it that reads them, moves what they name or gives code up:
    /// a compile alone does none of it, unless it takes a copy's place, or finds
    /// the code zone full or a table past its limit. Last, those whose copy was given up are
    /// set to leave it once their callees return (`jit::standing::leave`),
    /// under the stress mode `LEAVE_CALLERS` every one of optimized code. What
    /// is asked for meanwhile stays asked for, as at any safepoint: the frames'
    /// next poll or push meets it, and where it needs the interpreter's frames
    /// they leave before they go on (`jit::standing::resumed`).
    #[cfg(ns_jit)]
    pub(crate) fn serve_under_standing_frames(&mut self) -> bool {
        #[cfg(all(test, debug_assertions))]
        self.enter(|mutator| mutator.record_program());
        if self.enter(|mutator| mutator.jit.standing.is_none()) {
            return false;
        }
        #[cfg(all(test, debug_assertions))]
        self.enter(crate::jit::leaving::look_for_a_test);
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
        let (commands, gives_copies_up) = self.enter(|mutator| {
            let gives_up = (mutator.jit).gives_copies_up_at_this_safepoint(&mutator.stress);
            // While an expression is evaluated a debugger's requests wait for
            // the safepoint the frames then take: only that one can abort it,
            // and one that comes after the frames were found to stand would be
            // refused here as moot.
            let commands = mutator.heap.debugger_bits() != 0 && !mutator.breakpoints.evaluating();
            (commands, gives_up)
        });
        let described = collects
            || reads_the_frames
            || commands
            || gives_copies_up
            || self.world.code_zone_compaction_requested();
        if described {
            let start = std::time::Instant::now();
            self.enter(crate::jit::standing::describe);
            if collects {
                self.world.note_description(start.elapsed());
            }
        }
        if commands {
            self.serve_commands_under_standing_frames();
        }
        #[cfg(all(test, debug_assertions))]
        self.enter(crate::jit::leaving::act_for_a_test);
        self.world.invalidate_optimized_for_stress();
        if self.world.optimization_requested() {
            self.enter(crate::jit::optimize_requested);
            // It found the zone full, or a table past its limit.
            let asks_for_more = self.world.code_zone_compaction_requested()
                || self.world.collection_requested()
                || self.world.scavenge_requested();
            if asks_for_more && !described {
                self.enter(crate::jit::standing::describe);
            }
        }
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
                crate::jit::held::leave_all(mutator);
            }
        });
        let more = self.world.collection_requested()
            || self.world.scavenge_requested()
            || self.world.code_zone_compaction_requested()
            || self.world.optimization_requested();
        if !more {
            self.world.clear_safepoint_request();
            #[cfg(debug_assertions)]
            self.hold_stress_request();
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
        let StandingTurns {
            heap,
            compact_code,
            leave_callers,
        } = self.world.stress_mut().turns_under_standing_frames();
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
                let filled = usize::from(self.world.eden_holds_an_object());
                if let Some(scavenges) = &mut self.world.stress_mut().heap.collect_nursery {
                    scavenges.filled += filled;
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
        let in_stress_evaluation = self.world.stress().kept_stop.is_some();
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
        let at_stress_evaluation = in_stress_evaluation || self.world.stress().kept_stop.is_some();
        // `PAUSE_DEBUGGER`'s stop, where a debugger's pause stops:
        // first, before anything else here changes the stack or the heap.
        #[cfg(debug_assertions)]
        {
            let traced_size = self.world.traced_size();
            if self.world.stress().pause_debugger.is_some() {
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
                    && let Some(stress) = &mut self.world.stress_mut().pause_debugger
                    && stress.schedule.due(paced_size)
                {
                    stress.ahead_of_a_collection += usize::from(collects);
                    stress_evaluates = self.stop_for_stress(floor, !collects);
                }
            }
            // `STEP_DEBUGGER`'s stop, which begins a burst of steps, where
            // `PAUSE_DEBUGGER`'s stops.
            if self.world.stress().step_debugger.is_some()
                && !at_stress_evaluation
                && !stress_evaluates
            {
                self.step_for_stress(floor, traced_size);
            }
            // `PATCH_STATEMENTS`'s patches, next, before an optimization or a
            // stress mode below compiles or moves code: what they find is the
            // patched bodies' machine code freed.
            if self.world.stress().patch_statements.is_on() {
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
        // installed first, here, where no machine code runs, whatever
        // frames stand in it (`jit::optimize_requested`), so that the
        // stress modes below run with it installed.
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
            if self.world.stress().clear_caches.is_on() {
                self.world
                    .invalidate_caches(crate::trace_events::VacateCause::Stress);
                self.world.stress_mut().clear_caches.act();
            }
            // At a checked evaluation's safepoint no mode acts on the heap, and
            // no schedule counts it. `COLLECT_NURSERY` does not verify the
            // remembered set and the cells either: a store of the evaluation's
            // that missed the barrier is found at the first unchecked safepoint
            // after it, which the evaluation's end comes back to.
            if !checked {
                let traced_size = self.world.traced_size();
                if let Some(action) = self.world.stress_mut().heap.due(traced_size) {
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
            if let Some(stress) = &mut self.world.stress_mut().compact_code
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
                if let Some(stress) = &mut self.world.stress_mut().leave_callers
                    && some_stand
                    && stress.due(traced_size)
                {
                    self.enter(crate::jit::held::leave_all);
                }
            }
            // After the others, which leave the stack as they find it:
            // whatever this rebuilds is what the loop reads back, so the
            // floor it suspends from is the run's and nothing below it.
            let traced_size = self.world.traced_size();
            if let Some(stress) = &mut self.world.stress_mut().suspend_frames
                && stress.due(traced_size)
            {
                // A suspension copies every register of every frame into its
                // object, from which a frame is resumed as the interpreter's.
                self.enter(crate::jit::held::settle);
                rebuilt |= self.enter(|mutator| {
                    let running = mutator.heap.top_activation();
                    // A step follows the frames it names to where
                    // they are resumed.
                    crate::debugger::stepping::suspending(mutator, floor);
                    match mutator.heap.suspend_activations(floor) {
                        Some(top) => {
                            #[cfg(all(test, ns_jit))]
                            crate::jit::inlining_tests::forget_the_poll_s_frame(mutator);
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
        // event check (`cointerp.c:17223-17226`). The addresses of the
        // frames an exit left standing below the interpreter's are rewritten
        // with the bodies; where the stretch that polled stands itself,
        // `serve_under_standing_frames` has served the request.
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
        self.hold_stress_request();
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
    pub(super) fn compiled_frames_stand_unless_refused(&mut self) {
        #[cfg(ns_jit)]
        {
            let refused = self.every_safepoint_exits;
            #[cfg(debug_assertions)]
            let refused = refused || self.world.stress().need_the_interpreters_frames();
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

    /// Attaches a debugger in the middle of a run, right after the next
    /// full collection the program asks for, pauses it and sends its remote to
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

    /// How many times a step went on as a step into from a suspended
    /// frame, the first one below the frame the program goes on in that
    /// the step filters do not filter. For tests.
    pub fn steps_from_suspended_frames(&mut self) -> usize {
        self.enter(|mutator| mutator.breakpoints.steps_from_suspended())
    }

    /// How many times this interpreter's heap has moved everything -- a
    /// move, or a collection's compaction, both of which relocate every
    /// survivor and so advance the same epoch: a handle into the
    /// arrangement before either is exactly as stale as one into the
    /// arrangement before the other. Does not tell the two apart, so a test
    /// pinning that the *collect* stress mode specifically did something
    /// uses `stress_count` instead.
    pub fn moves(&self) -> u32 {
        self.world.move_epoch()
    }

    /// Sets the collection floor and the next limit directly, in bytes of
    /// objects allocated, so a test can reach the trigger without
    /// allocating up to `COLLECTION_FLOOR` first.
    pub fn set_collection_floor(&mut self, floor: usize) {
        self.world.set_collection_floor(floor);
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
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

    /// The modes act at a safepoint, so one a test serves without a run is a
    /// program to the reach record (`Mutator::record_program`).
    #[cfg(debug_assertions)]
    #[test]
    fn a_safepoint_served_by_hand_reaches_the_program() {
        use crate::reach::{Reach, is_recorded};

        let mut interpreter = crate::Interpreter::bootstrap();
        for mode in crate::StressMode::ALL {
            // The two decided per process make no safepoint do more.
            if !matches!(
                mode,
                crate::StressMode::ExitLoops | crate::StressMode::WidenInstructions
            ) {
                interpreter.set_stress(mode, false);
            }
        }
        assert!(!is_recorded(Reach::Program));
        let _ = interpreter.safepoint(super::StackPosition::OUTERMOST);
        assert!(is_recorded(Reach::Program));
    }

    /// The safepoint compiled frames stand through is one too, whether or not
    /// any stands.
    #[cfg(all(ns_jit, debug_assertions))]
    #[test]
    fn a_safepoint_under_standing_frames_reaches_the_program() {
        use crate::reach::{Reach, is_recorded};

        let mut interpreter = crate::Interpreter::bootstrap();
        assert!(!is_recorded(Reach::Program));
        assert!(!interpreter.serve_under_standing_frames());
        assert!(is_recorded(Reach::Program));
    }
}
