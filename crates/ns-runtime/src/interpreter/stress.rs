//! A host's switch of an interpreter's stress modes and its reading of what
//! they did (`crate::stress`): the hooks of the tests, which switch a mode for
//! one interpreter whatever the environment says.

use super::Interpreter;
use crate::jit;
#[cfg(debug_assertions)]
use crate::stress::Stress;
#[cfg(debug_assertions)]
use crate::stress::schedule::{
    CollectNurseryStress, MoveObjectsStress, PauseDebuggerStress, Scheduled, StressSchedule,
};
use crate::stress::{ImplyingMode, StressMode};

impl Interpreter {
    /// Turns the stress mode `mode` on or off for this interpreter, whatever
    /// its variable says. A schedule starts afresh, its count with it; a mode
    /// that has none -- it acts wherever its event lies -- counts afresh only
    /// where this changes it, and one that is on already goes on counting. A
    /// mode turned on here acts by its own pacing and constant, dense and
    /// without a seed, whatever `NS_NEXT_STRESS_PACING` and
    /// `NS_NEXT_STRESS_SEED` say, so that a test of what a mode does asserts
    /// the same under every seed. A test hook, set before the code it is meant
    /// for runs: machine code compiled before keeps what it was compiled with.
    ///
    /// `FORCE_DEOPTS`, `DISCARD_OPTIMIZED`, `REENTER_LOOPS`, `LEAVE_CALLERS`
    /// and `INTERPRET_CALLEES` turn `OPTIMIZE_EARLY` on with them and leave it
    /// on when they are turned off; `OPTIMIZE_EARLY` turned off turns the first
    /// three off.
    ///
    /// # Panics
    ///
    /// For `EXIT_LOOPS` and `WIDEN_INSTRUCTIONS`, which are decided per process
    /// (`StressMode`), and in a build without debug assertions for every mode
    /// but `COMPILE_EARLY`, `OPTIMIZE_EARLY`, `FORCE_DEOPTS`,
    /// `DISCARD_OPTIMIZED` and `REENTER_LOOPS`, the only ones it holds.
    #[doc(hidden)]
    pub fn set_stress(&mut self, mode: StressMode, enabled: bool) {
        match mode {
            StressMode::CompileEarly => {
                self.enter(|mutator| jit::set_compile_early(mutator, enabled));
            }
            StressMode::OptimizeEarly => {
                self.enter(|mutator| jit::set_optimize_early(mutator, enabled));
            }
            StressMode::ForceDeopts => self.set_implying(ImplyingMode::ForceDeopts, enabled),
            StressMode::DiscardOptimized => {
                self.set_implying(ImplyingMode::DiscardOptimized, enabled);
            }
            StressMode::ReenterLoops => self.set_implying(ImplyingMode::ReenterLoops, enabled),
            StressMode::ExitLoops | StressMode::WidenInstructions => panic!(
                "the stress mode {} is decided per process, by {}, and no interpreter switches it",
                mode.name(),
                mode.variable()
            ),
            StressMode::MoveObjects
            | StressMode::ClearCaches
            | StressMode::CollectHeap
            | StressMode::CollectNursery
            | StressMode::SuspendFrames
            | StressMode::CompactCode
            | StressMode::PauseDebugger
            | StressMode::PatchStatements
            | StressMode::StepDebugger
            | StressMode::VerifyCaches
            | StressMode::LeaveCallers
            | StressMode::InterpretCallees => {
                #[cfg(debug_assertions)]
                self.set_debug_stress(mode, enabled);
                #[cfg(not(debug_assertions))]
                panic!(
                    "the stress mode {} exists in a build with debug assertions only",
                    mode.name()
                );
            }
        }
    }

    fn set_implying(&mut self, mode: ImplyingMode, enabled: bool) {
        self.enter(|mutator| jit::set_implying(mutator, mode, enabled));
    }
}

#[cfg(debug_assertions)]
impl Interpreter {
    /// `set_stress` for the modes only a build with debug assertions holds.
    fn set_debug_stress(&mut self, mode: StressMode, enabled: bool) {
        let scheduled = |scheduled| enabled.then(|| StressSchedule::switched(scheduled));
        // What a mode takes with it when it goes, or needs first.
        match mode {
            StressMode::LeaveCallers | StressMode::InterpretCallees => {
                if enabled {
                    // Both act on optimized code alone.
                    self.set_stress(StressMode::OptimizeEarly, true);
                }
            }
            StressMode::PatchStatements => {
                if self.world.stress().patch_statements.is_on() && !enabled {
                    // Every slot only its patches held gets its original back.
                    self.enter(crate::debugger::breakpoints::end_stress);
                }
            }
            StressMode::StepDebugger => {
                if self.world.stress().step_debugger.is_some()
                    && !enabled
                    && self.debugger.is_none()
                {
                    // A step it left in progress ends.
                    self.enter(crate::debugger::stepping::end);
                }
            }
            StressMode::MoveObjects
            | StressMode::ClearCaches
            | StressMode::CollectHeap
            | StressMode::CollectNursery
            | StressMode::SuspendFrames
            | StressMode::CompactCode
            | StressMode::PauseDebugger
            | StressMode::VerifyCaches => {}
            // Not switched here, as the `match` below says.
            StressMode::CompileEarly
            | StressMode::OptimizeEarly
            | StressMode::ForceDeopts
            | StressMode::DiscardOptimized
            | StressMode::ReenterLoops
            | StressMode::ExitLoops
            | StressMode::WidenInstructions => {}
        }
        let stress = self.world.stress_mut();
        match mode {
            StressMode::MoveObjects => {
                stress.heap.move_objects =
                    scheduled(Scheduled::MoveObjects).map(MoveObjectsStress::new);
                stress.heap.restart_together();
            }
            StressMode::CollectHeap => {
                stress.heap.collect_heap = scheduled(Scheduled::CollectHeap);
                stress.heap.restart_together();
                self.world.set_eager_slides(enabled);
                self.shrink_pairs_for_stress();
            }
            StressMode::CollectNursery => {
                stress.heap.collect_nursery =
                    scheduled(Scheduled::CollectNursery).map(CollectNurseryStress::new);
                stress.heap.restart_together();
            }
            StressMode::ClearCaches => stress.clear_caches.set(enabled),
            StressMode::SuspendFrames => {
                stress.suspend_frames = scheduled(Scheduled::SuspendFrames);
            }
            StressMode::CompactCode => {
                stress.compact_code = scheduled(Scheduled::CompactCode);
                self.shrink_pairs_for_stress();
            }
            StressMode::LeaveCallers => {
                stress.leave_callers = scheduled(Scheduled::LeaveCallers);
            }
            StressMode::InterpretCallees => {
                stress.interpret_callees.set(enabled);
                self.enter(|mutator| jit::set_interpret_callees(mutator, enabled));
                (self.world).invalidate_caches(crate::trace_events::VacateCause::Stress);
            }
            StressMode::PauseDebugger => {
                stress.pause_debugger =
                    scheduled(Scheduled::PauseDebugger).map(PauseDebuggerStress::new);
            }
            StressMode::PatchStatements => stress.patch_statements.set(enabled),
            StressMode::StepDebugger => {
                stress.step_debugger = scheduled(Scheduled::StepDebugger)
                    .map(crate::debugger::StepDebuggerStress::new);
            }
            StressMode::VerifyCaches => stress.verify_caches.set(enabled),
            StressMode::CompileEarly
            | StressMode::OptimizeEarly
            | StressMode::ForceDeopts
            | StressMode::DiscardOptimized
            | StressMode::ReenterLoops
            | StressMode::ExitLoops
            | StressMode::WidenInstructions => {
                unreachable!("internal: `set_stress` switches {mode:?} itself")
            }
        }
        self.hold_safepoints_for_stress();
    }

    /// The stress modes, for the debugger's agents among them.
    pub(crate) fn stress(&self) -> &Stress {
        self.world.stress()
    }

    /// `stress`, to be changed.
    pub(crate) fn stress_mut(&mut self) -> &mut Stress {
        self.world.stress_mut()
    }

    /// Turns `COLLECT_HEAP` on with a full collection at every safepoint,
    /// whatever its pacing says and whichever of the heap's modes are on
    /// beside, until the mode is switched again: whatever a collection
    /// anywhere in a run may have changed, this one has changed as early as
    /// any. A test hook.
    #[doc(hidden)]
    #[cfg(debug_assertions)]
    pub fn collect_at_every_safepoint(&mut self) {
        self.set_debug_stress(StressMode::CollectHeap, true);
        let schedule = StressSchedule::at_every_safepoint(Scheduled::CollectHeap);
        self.world.stress_mut().heap.collect_heap = Some(schedule);
    }

    /// How many times the stress mode `mode` has acted since it was turned on
    /// or the boot ended; 0 while it is off. An event another cause made too is
    /// never counted -- a collection the program asked for, a compaction of a
    /// full code zone -- so that a test shows that the mode did something,
    /// where one that never fired would leave every other assertion green.
    ///
    /// What acting is: a move, an invalidation, a collection, a scavenge, a
    /// suspension, a compaction, a stop, a step that stopped, a patch gone
    /// past, an install checked, an exit forced, a round that freed a copy, a
    /// poll that left with no safepoint requested, a safepoint whose frames
    /// were made to leave, a call the interpreter ran for optimized code; for
    /// `WIDEN_INSTRUCTIONS` an instruction widened by the thread, by whichever
    /// interpreter's compile; and for `COMPILE_EARLY`, `OPTIMIZE_EARLY` and
    /// `REENTER_LOOPS`, whose events come without them too, only later, a body
    /// compiled, a run-out that left to ask for an optimization, which may end
    /// in a switch with `REENTER_LOOPS` on, and one that left for a switch,
    /// while the mode decided when.
    #[doc(hidden)]
    pub fn stress_count(&self, mode: StressMode) -> usize {
        self.world.stress().count(mode)
    }

    /// How many safepoints `MOVE_OBJECTS` has been asked at since it was turned
    /// on or the boot ended, whether or not each moved; 0 while it is off. For
    /// tests: with `moves`, and where neither `COLLECT_HEAP` nor
    /// `COLLECT_NURSERY` shares the schedule, it pins that a heap within the
    /// floor moves at every safepoint.
    pub fn stress_safepoints(&self) -> usize {
        self.world
            .stress()
            .heap
            .move_objects
            .as_ref()
            .map_or(0, |stress| stress.safepoints)
    }

    /// How many of `COLLECT_NURSERY`'s scavenges found an object in eden.
    pub fn stress_filled_scavenges(&self) -> usize {
        self.world
            .stress()
            .heap
            .collect_nursery
            .as_ref()
            .map_or(0, |stress| stress.filled)
    }

    /// How many of `PAUSE_DEBUGGER`'s stops came where a collection was asked
    /// for, which read the stack and evaluated nothing. For tests.
    pub fn stress_pauses_ahead_of_a_collection(&self) -> usize {
        self.world
            .stress()
            .pause_debugger
            .as_ref()
            .map_or(0, |stress| stress.ahead_of_a_collection)
    }

    /// The steps of each of `STEP_DEBUGGER`'s bursts
    /// (`debugger::STEP_DEBUGGER_BURST`), for a test's bounds.
    #[doc(hidden)]
    pub fn stress_step_burst() -> usize {
        crate::debugger::STEP_DEBUGGER_BURST
    }

    /// How many of `STEP_DEBUGGER`'s steps it ended itself, still in progress
    /// several periods of its schedule after a burst fell due, since it was
    /// switched on or the boot ended; 0 while it is off.
    pub fn stress_steps_ended(&self) -> usize {
        self.world
            .stress()
            .step_debugger
            .as_ref()
            .map_or(0, |stress| stress.ended)
    }

    /// Holds the stress modes' bit of the safepoint request
    /// (`heap::STRESS_HOLD`) exactly while a stress mode is on, since any
    /// one alone must keep every safepoint coming back to `safepoint`:
    /// what `set_stress` does after switching a mode.
    ///
    /// Turning the last mode off this way drops only the hold. A
    /// collection, a scavenge or a compaction of the code zone still
    /// pending keeps its own bit (`heap::REAL_REQUEST`), and the
    /// debugger's pause and commands keep theirs, so the next poll still
    /// serves each of them, and the depth limit stays lowered while any
    /// of them stands (`Heap::synchronize_depth_limit`).
    pub(super) fn hold_safepoints_for_stress(&mut self) {
        self.hold_stress_request();
        self.compiled_frames_stand_unless_refused();
    }

    /// Sets the stress modes' bit of the safepoint request as the modes that
    /// are on need it.
    pub(super) fn hold_stress_request(&mut self) {
        let held = self.world.stress().hold_safepoints();
        self.world.set_safepoint_requested(held);
    }

    /// Starts every stress mode's schedule and count afresh at the boot's end
    /// (`bootstrap_on`), each mode left on or off as it is, a step
    /// `STEP_DEBUGGER` left in progress ended, `PATCH_STATEMENTS`'s patches
    /// kept. The modes act during the boot, which
    /// runs the shipped modules' code like any other; but where a mode acts in
    /// a program's run is counted from the program's first safepoint, never
    /// from the boot's, so that a program runs the same whether the boot
    /// decoded the embedded shipped code or compiled the source
    /// (`docs/design/core-library.md`, "The embedded shipped code").
    pub(super) fn restart_stress(&mut self) {
        if self.world.stress().step_debugger.is_some() && self.debugger.is_none() {
            self.enter(crate::debugger::stepping::end);
        }
        self.enter(|mutator| mutator.stress.restart(mutator.jit.machine_words()));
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
        let stress = self.world.stress();
        let pairs = if stress.heap.collect_heap.is_some() || stress.compact_code.is_some() {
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
}
