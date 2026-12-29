//! The stress modes, the switches of a debug build that force rare events
//! (`docs/design/README.md`, "Gates"): the one list of them (`StressMode`),
//! what the environment says of them, and the one construct that holds each
//! interpreter's (`Stress`) -- which are on, when each acts and how often it
//! has.
//!
//! Each mode acts where the event it forces lies -- the JIT, the run loop's
//! safepoint, the debugger, an install, the instructions' encoding -- and asks
//! this module whether it is on. Its variable, `NS_NEXT_STRESS_<NAME>`, is on
//! when set to anything but the empty text and `0`
//! (`StressMode::is_on_in_environment`); a test switches a mode for one
//! interpreter with `Interpreter::set_stress`.
//!
//! Two variables more switch no mode on and time those that are:
//! `NS_NEXT_STRESS_PACING`, `dense` as without it or `thin`, and
//! `NS_NEXT_STRESS_SEED`, from which every draw of a schedule and of
//! `FORCE_DEOPTS` is then made (`Timing`; `docs/design/memory.md`, "Thin pacing
//! and a seed").

mod machine_code;
#[cfg(debug_assertions)]
pub(crate) mod schedule;

#[cfg(debug_assertions)]
use schedule::{
    CollectNurseryStress, HeapStress, MoveObjectsStress, PauseDebuggerStress, Scheduled,
    StressSchedule,
};

/// Declares `StressMode` from its one list, each mode with the name that ends
/// its variable's.
macro_rules! stress_modes {
    ($($(#[$documentation:meta])* $mode:ident = $name:literal,)*) => {
        /// A stress mode. In a build without debug assertions none is on unless
        /// a test switches one of those `Interpreter::set_stress` takes there.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum StressMode {
            $($(#[$documentation])* $mode,)*
        }

        impl StressMode {
            /// Every stress mode.
            pub const ALL: [StressMode; [$($name),*].len()] = [$(StressMode::$mode),*];

            /// The mode's name, which a refusal lists and a gate's label holds.
            pub const fn name(self) -> &'static str {
                match self {
                    $(StressMode::$mode => $name,)*
                }
            }

            /// The environment variable that switches the mode on.
            pub const fn variable(self) -> &'static str {
                match self {
                    $(StressMode::$mode => concat!("NS_NEXT_STRESS_", $name),)*
                }
            }
        }
    };
}

stress_modes! {
    /// Everything moves at the safepoints its schedule picks
    /// (`docs/design/memory.md`, "The stress mode `MOVE_OBJECTS`").
    MoveObjects = "MOVE_OBJECTS",
    /// Every inline cache is invalidated at every safepoint
    /// (`docs/design/dispatch.md`, "Invalidation").
    ClearCaches = "CLEAR_CACHES",
    /// A full collection at the safepoints its schedule picks
    /// (`docs/design/memory.md`, "The gates the collector needs"), every one
    /// sliding the site ranges and giving back what the reservations beside
    /// the heap hold beyond a page.
    CollectHeap = "COLLECT_HEAP",
    /// A check of the remembered set and a scavenge at the safepoints its
    /// schedule picks.
    CollectNursery = "COLLECT_NURSERY",
    /// Every instruction the compiler emits takes a wide form
    /// (`bytecode::compact::CodeBuilder`). Decided per process: compiled code
    /// belongs to no interpreter, and what is encoded stays so.
    WidenInstructions = "WIDEN_INSTRUCTIONS",
    /// Every activation of the run is suspended into its frame and the top one
    /// resumed at the safepoints its schedule picks, so that every program runs
    /// on from frames as a deoptimized one will.
    SuspendFrames = "SUSPEND_FRAMES",
    /// Every body is compiled at its first entry, and one whose machine code
    /// exits at once is installed, so that every program runs the entry stub,
    /// the exit and the resumption on every push. It forces the JIT on where it
    /// is available.
    CompileEarly = "COMPILE_EARLY",
    /// Every poll machine code passes takes its exit, as if a safepoint were
    /// requested. It forces the JIT on where it is available. Decided per
    /// process: the macro assembler that emits the polls knows no interpreter,
    /// and the code compiled before a switch would go on as it was.
    ExitLoops = "EXIT_LOOPS",
    /// The code zone is compacted at the safepoints its schedule picks, every
    /// body no activation runs freed (`jit::zone`). It forces the JIT on where
    /// it is available.
    CompactCode = "COMPACT_CODE",
    /// Every body is optimized as early as it can be: compiled to baseline code
    /// at its first entry or interpreted backward jump, its budget armed at 0,
    /// so that its first spend requests its optimization, which the next
    /// safepoint compiles -- V8's `stress_maglev` (`docs/design/execution.md`,
    /// "The optimizing tier's foundation", "Verification"). It forces the JIT
    /// on where it is available.
    OptimizeEarly = "OPTIMIZE_EARLY",
    /// Optimized code leaves at every n-th interrupt point it passes, n drawn
    /// afresh at every safepoint (`DEOPTIMIZATION_ROTATION`), so that every
    /// point is met -- V8's `deopt_every_n_times`, HotSpot's `DeoptimizeALot`.
    /// It implies `OPTIMIZE_EARLY`.
    ForceDeopts = "FORCE_DEOPTS",
    /// Optimized code counts its interrupt points and leaves at the
    /// `STRESS_INVALIDATION_POINTS`th since the last round for a safepoint,
    /// which frees the copies of every body but those backing off
    /// (`jit::invalidate_optimized_for_stress`), so that every copy freed has
    /// had a stretch to run, and its body is optimized afresh at its next
    /// run-out (`docs/design/execution.md`, "Speculation", "Verification"). It
    /// implies `OPTIMIZE_EARLY`.
    DiscardOptimized = "DISCARD_OPTIMIZED",
    /// The run is stopped as for a debugger's pause at the safepoints its
    /// schedule picks, its whole stack and every value one level deep read, and
    /// continued (`debugger::StressReader`).
    PauseDebugger = "PAUSE_DEBUGGER",
    /// At every safepoint every statement start of each running body not
    /// patched yet is patched with a breakpoint that never stops
    /// (`debugger::breakpoints::patch_running_for_stress`). Not paced: a body
    /// is resolved once, and the walk stops at the first resolved before.
    PatchStatements = "PATCH_STATEMENTS",
    /// The run is stopped at the safepoints its schedule picks and a burst of
    /// steps -- into, over and out in turn -- taken from there, the stack read
    /// at every stop (`debugger::StepDebuggerStress`).
    StepDebugger = "STEP_DEBUGGER",
    /// After every install's commit every cache entry is checked against a
    /// fresh lookup (`Mutator::verify_caches_against_lookups`), a difference a
    /// panic.
    VerifyCaches = "VERIFY_CACHES",
    /// The budget of every body with an optimized copy installed is kept armed
    /// at 0, so that every backward jump its baseline code makes leaves it for
    /// the interpreter, whose next backward jump switches the frame into the
    /// copy wherever the copy's facts allow (`docs/design/execution.md`,
    /// "On-stack replacement into optimized code"). It implies
    /// `OPTIMIZE_EARLY`.
    ReenterLoops = "REENTER_LOOPS",
    /// Every frame of optimized code that stands through a safepoint its
    /// schedule picks leaves the code once its callee returns, as one whose
    /// copy was given up does (`jit::leaving`; `docs/design/execution.md`,
    /// "Code is left at the return"). It implies `OPTIMIZE_EARLY`.
    LeaveCallers = "LEAVE_CALLERS",
    /// Every call optimized code makes of a body that runs in machine code goes
    /// to the interpreter instead, which runs the callee above the caller's
    /// standing frame (`jit::interpreted_calls`; `docs/design/execution.md`,
    /// "The interpreter runs above standing frames"): a callee machine code
    /// inlined or a leaf stands for is no such call. Not paced: every call is
    /// one. It implies `OPTIMIZE_EARLY`.
    InterpretCallees = "INTERPRET_CALLEES",
}

impl StressMode {
    /// Whether the environment switches the mode on (`is_switched_on_by`).
    /// Never in a build without debug assertions. The one reading of a mode's
    /// variable, made once per process.
    pub fn is_on_in_environment(self) -> bool {
        static REQUESTED: [std::sync::OnceLock<bool>; StressMode::ALL.len()] =
            [const { std::sync::OnceLock::new() }; StressMode::ALL.len()];
        cfg!(debug_assertions)
            && *REQUESTED[self as usize].get_or_init(|| {
                // Every compile reads whether the instructions are widened,
                // which needs no interpreter.
                crate::reach::record(match self {
                    StressMode::WidenInstructions => crate::reach::Reach::Compiler,
                    _ => crate::reach::Reach::Runtime,
                });
                StressMode::is_switched_on_by(std::env::var_os(self.variable()).as_deref())
            })
    }

    /// Whether `value`, that of a mode's variable, switches the mode on: any
    /// but none, the empty text and `0`. It records no reach, so that a
    /// harness that starts the programs may ask it of its own environment.
    pub fn is_switched_on_by(value: Option<&std::ffi::OsStr>) -> bool {
        value.is_some_and(|value| !value.is_empty() && value != "0")
    }

    /// Whether `OPTIMIZE_EARLY` is on wherever the mode is.
    pub const fn implies_optimize_early(self) -> bool {
        matches!(
            self,
            StressMode::ForceDeopts
                | StressMode::DiscardOptimized
                | StressMode::ReenterLoops
                | StressMode::LeaveCallers
                | StressMode::InterpretCallees
        )
    }

    /// Whether the mode acts on machine code alone, so that a build without a
    /// JIT never sees it act.
    pub const fn needs_machine_code(self) -> bool {
        self.implies_optimize_early()
            || matches!(
                self,
                StressMode::CompileEarly | StressMode::OptimizeEarly | StressMode::ExitLoops
            )
    }

    /// Whether the environment switches any mode on; the pacing and the seed
    /// switch none on.
    pub fn any_is_on_in_environment() -> bool {
        StressMode::ALL
            .into_iter()
            .any(StressMode::is_on_in_environment)
    }
}

/// A mode that acts wherever its event lies rather than by a schedule: whether
/// it is on, and in a debug build how often it has acted.
pub(crate) struct Switch {
    enabled: bool,
    #[cfg(debug_assertions)]
    acted: usize,
}

impl Switch {
    fn new(enabled: bool) -> Switch {
        Switch {
            enabled,
            #[cfg(debug_assertions)]
            acted: 0,
        }
    }

    #[inline(always)]
    pub(crate) fn is_on(&self) -> bool {
        self.enabled
    }

    /// Counts that the mode acted, where it is on. Nothing in a build without
    /// debug assertions.
    #[inline(always)]
    pub(crate) fn act(&mut self) {
        #[cfg(debug_assertions)]
        {
            self.acted += usize::from(self.enabled);
        }
    }

    /// Switches the mode, its count starting again where that changes it: a
    /// mode another one implies is switched on again with each that does, and
    /// what it did before stays counted.
    pub(crate) fn set(&mut self, enabled: bool) {
        if self.enabled != enabled {
            *self = Switch::new(enabled);
        }
    }

    /// Counts from 0 again, the mode left as it is.
    #[cfg(debug_assertions)]
    fn restart(&mut self) {
        self.acted = 0;
    }
}

/// An interpreter's stress modes: which are on, by what schedule and countdown
/// each acts, and how often each has. Held by the step state (`Mutator`), since
/// some act inside a step, and read by no machine code: the countdown optimized
/// code spends lies among the machine words
/// (`r[vm.machine.machine-words-outside-mutator]`).
///
/// Every question about all of them is answered by taking this apart field by
/// field or by a `match` over `StressMode`, so that a mode added has to be
/// answered for before anything compiles: one nobody asked about would act up
/// to the first safepoint served and never again, under a suite that stays
/// green.
///
/// A build without debug assertions holds the five modes the JIT's tests
/// switch there, uncounted, and none of them is ever on otherwise.
pub(crate) struct Stress {
    /// `COMPILE_EARLY`; it counts the bodies compiled while it is on, at an
    /// entry or at a backward jump, some of which would have been compiled
    /// later without it.
    pub(crate) compile_early: Switch,
    /// `OPTIMIZE_EARLY`; it counts the run-outs of a budget that leave to ask
    /// for an optimization while it is on, some of which would have come later
    /// without it. With `REENTER_LOOPS` on, the exit may switch the frame into
    /// a caller's copy instead.
    pub(crate) optimize_early: Switch,
    /// `FORCE_DEOPTS`; it counts the exits its countdown forced.
    pub(crate) force_deopts: Switch,
    /// `DISCARD_OPTIMIZED`; it counts the rounds that freed a copy.
    pub(crate) discard_optimized: Switch,
    /// `REENTER_LOOPS`; it counts the backward jumps whose run-out left for a
    /// switch while it is on, some of which a budget would have run out at
    /// without it.
    pub(crate) reenter_loops: Switch,
    /// The countdown of `FORCE_DEOPTS` and `DISCARD_OPTIMIZED`.
    countdown: machine_code::Countdown,
    /// `DISCARD_OPTIMIZED`'s back-offs.
    #[cfg(ns_jit)]
    back_offs: machine_code::BackOffs,
    /// `EXIT_LOOPS`, on as the environment says; it counts the polls that left
    /// machine code though no safepoint was requested.
    #[cfg(debug_assertions)]
    pub(crate) exit_loops: Switch,
    /// The instructions this thread had widened (`WIDENED`) when this
    /// interpreter's count began.
    #[cfg(debug_assertions)]
    widened_before: usize,
    /// `MOVE_OBJECTS`, `COLLECT_HEAP` and `COLLECT_NURSERY`.
    #[cfg(debug_assertions)]
    pub(crate) heap: HeapStress,
    /// `CLEAR_CACHES`; it counts the invalidations.
    #[cfg(debug_assertions)]
    pub(crate) clear_caches: Switch,
    /// `SUSPEND_FRAMES`'s schedule, when it is on. Paced like the stress mode
    /// `COLLECT_HEAP`, since suspending walks the whole run's stack.
    #[cfg(debug_assertions)]
    pub(crate) suspend_frames: Option<StressSchedule>,
    /// `COMPACT_CODE`'s schedule, when it is on. Paced like the stress mode
    /// `COLLECT_HEAP`, since a compaction walks the stack and every cell.
    #[cfg(debug_assertions)]
    pub(crate) compact_code: Option<StressSchedule>,
    /// `LEAVE_CALLERS`'s schedule, when it is on. Paced like the stress mode
    /// `COLLECT_HEAP`, since each walks the stretch.
    #[cfg(debug_assertions)]
    pub(crate) leave_callers: Option<StressSchedule>,
    /// `INTERPRET_CALLEES`; it counts the calls optimized code made of a body
    /// with machine code that the interpreter ran above it.
    #[cfg(debug_assertions)]
    pub(crate) interpret_callees: Switch,
    /// `PAUSE_DEBUGGER`'s schedule, when it is on. Paced like the stress mode
    /// `COLLECT_HEAP`, since a stop reads the whole run's stack.
    #[cfg(debug_assertions)]
    pub(crate) pause_debugger: Option<PauseDebuggerStress>,
    /// `PATCH_STATEMENTS`; it counts the times a `Breakpoint` arm went past a
    /// slot it patched. Which bodies it has patched is the breakpoints' to
    /// know (`debugger::breakpoints::Breakpoints`), whose table holds the
    /// patches.
    #[cfg(debug_assertions)]
    pub(crate) patch_statements: Switch,
    /// `STEP_DEBUGGER`'s state, when it is on.
    #[cfg(debug_assertions)]
    pub(crate) step_debugger: Option<crate::debugger::StepDebuggerStress>,
    /// `VERIFY_CACHES`; it counts the installs checked.
    #[cfg(debug_assertions)]
    pub(crate) verify_caches: Switch,
    /// `PAUSE_DEBUGGER`'s stop an evaluation its reader began left to run,
    /// kept, as the attached debugger keeps its own (`Debugger::stop`), until
    /// the safepoint the evaluation's end asks for re-enters it
    /// (`debugger::StressReader`). It names every value by a `Root`, so nothing
    /// traces it.
    #[cfg(debug_assertions)]
    pub(crate) kept_stop: Option<crate::debugger::Stop>,
    /// The evaluations `PAUSE_DEBUGGER`'s reader compiled, kept for its later
    /// stops in the same bodies (`debugger::evaluation::StressCompilations`).
    #[cfg(debug_assertions)]
    pub(crate) compilations: crate::debugger::evaluation::StressCompilations,
}

impl Stress {
    /// The modes the environment switches on, none having acted.
    pub(crate) fn from_environment() -> Stress {
        let force_deopts = StressMode::ForceDeopts.is_on_in_environment();
        let discard_optimized = StressMode::DiscardOptimized.is_on_in_environment();
        let reenter_loops = StressMode::ReenterLoops.is_on_in_environment();
        let optimize_early = StressMode::ALL
            .into_iter()
            .filter(|mode| *mode == StressMode::OptimizeEarly || mode.implies_optimize_early())
            .any(StressMode::is_on_in_environment);
        #[cfg(debug_assertions)]
        let scheduled = |mode: StressMode, scheduled| {
            mode.is_on_in_environment()
                .then(|| StressSchedule::new(scheduled))
        };
        Stress {
            compile_early: Switch::new(StressMode::CompileEarly.is_on_in_environment()),
            optimize_early: Switch::new(optimize_early),
            force_deopts: Switch::new(force_deopts),
            discard_optimized: Switch::new(discard_optimized),
            reenter_loops: Switch::new(reenter_loops),
            countdown: machine_code::Countdown::new(),
            #[cfg(ns_jit)]
            back_offs: machine_code::BackOffs::default(),
            #[cfg(debug_assertions)]
            exit_loops: Switch::new(StressMode::ExitLoops.is_on_in_environment()),
            #[cfg(debug_assertions)]
            widened_before: widened(),
            #[cfg(debug_assertions)]
            heap: HeapStress {
                move_objects: scheduled(StressMode::MoveObjects, Scheduled::MoveObjects)
                    .map(MoveObjectsStress::new),
                collect_heap: scheduled(StressMode::CollectHeap, Scheduled::CollectHeap),
                collect_nursery: scheduled(StressMode::CollectNursery, Scheduled::CollectNursery)
                    .map(CollectNurseryStress::new),
                together: StressSchedule::new(Scheduled::HeapTogether),
            },
            #[cfg(debug_assertions)]
            clear_caches: Switch::new(StressMode::ClearCaches.is_on_in_environment()),
            #[cfg(debug_assertions)]
            suspend_frames: scheduled(StressMode::SuspendFrames, Scheduled::SuspendFrames),
            #[cfg(debug_assertions)]
            compact_code: scheduled(StressMode::CompactCode, Scheduled::CompactCode),
            #[cfg(debug_assertions)]
            leave_callers: scheduled(StressMode::LeaveCallers, Scheduled::LeaveCallers),
            #[cfg(debug_assertions)]
            interpret_callees: Switch::new(StressMode::InterpretCallees.is_on_in_environment()),
            #[cfg(debug_assertions)]
            pause_debugger: scheduled(StressMode::PauseDebugger, Scheduled::PauseDebugger)
                .map(PauseDebuggerStress::new),
            #[cfg(debug_assertions)]
            patch_statements: Switch::new(StressMode::PatchStatements.is_on_in_environment()),
            #[cfg(debug_assertions)]
            step_debugger: StressMode::StepDebugger.is_on_in_environment().then(|| {
                crate::debugger::StepDebuggerStress::new(StressSchedule::new(
                    Scheduled::StepDebugger,
                ))
            }),
            #[cfg(debug_assertions)]
            verify_caches: Switch::new(StressMode::VerifyCaches.is_on_in_environment()),
            #[cfg(debug_assertions)]
            kept_stop: None,
            #[cfg(debug_assertions)]
            compilations: crate::debugger::evaluation::StressCompilations::default(),
        }
    }

    /// Whether a mode is on that only machine code meets, for which the JIT is
    /// on whatever `NS_NEXT_NO_JIT` says.
    pub(crate) fn wants_the_jit(&self) -> bool {
        let Stress {
            compile_early,
            optimize_early,
            // Each turns `OPTIMIZE_EARLY` on with it.
            force_deopts: _,
            discard_optimized: _,
            reenter_loops: _,
            #[cfg(debug_assertions)]
                leave_callers: _,
            #[cfg(debug_assertions)]
                interpret_callees: _,
            #[cfg(debug_assertions)]
            exit_loops,
            #[cfg(debug_assertions)]
            compact_code,
            // These act in the interpreter as well.
            #[cfg(debug_assertions)]
                heap: _,
            #[cfg(debug_assertions)]
                clear_caches: _,
            #[cfg(debug_assertions)]
                suspend_frames: _,
            #[cfg(debug_assertions)]
                pause_debugger: _,
            #[cfg(debug_assertions)]
                patch_statements: _,
            #[cfg(debug_assertions)]
                step_debugger: _,
            #[cfg(debug_assertions)]
                verify_caches: _,
            // Of no mode's being on: a countdown, a back-off, the count
            // `WIDEN_INSTRUCTIONS`, the compiler's mode, began at, and what
            // `PAUSE_DEBUGGER` keeps.
            countdown: _,
            #[cfg(ns_jit)]
                back_offs: _,
            #[cfg(debug_assertions)]
                widened_before: _,
            #[cfg(debug_assertions)]
                kept_stop: _,
            #[cfg(debug_assertions)]
                compilations: _,
        } = self;
        let wanted = compile_early.is_on() || optimize_early.is_on();
        #[cfg(debug_assertions)]
        let wanted = wanted || exit_loops.is_on() || compact_code.is_some();
        wanted
    }

    /// Switches `OPTIMIZE_EARLY`; off, the modes of machine code that imply it
    /// go off with it, and `LEAVE_CALLERS` and `INTERPRET_CALLEES`, which act on
    /// whatever optimized code there is, stay.
    pub(crate) fn switch_optimize_early(&mut self, enabled: bool) {
        self.optimize_early.set(enabled);
        if !enabled {
            self.force_deopts.set(false);
            self.discard_optimized.set(false);
            self.reenter_loops.set(false);
        }
    }

    /// Switches one of the modes of machine code that imply `OPTIMIZE_EARLY`,
    /// on with it, off with it left as it is.
    pub(crate) fn switch_implying(&mut self, mode: ImplyingMode, enabled: bool) {
        if enabled {
            self.switch_optimize_early(true);
        }
        match mode {
            ImplyingMode::ForceDeopts => &mut self.force_deopts,
            ImplyingMode::DiscardOptimized => &mut self.discard_optimized,
            ImplyingMode::ReenterLoops => &mut self.reenter_loops,
        }
        .set(enabled);
    }
}

/// The modes that have their turn at a safepoint compiled frames stand through
/// (`Stress::turns_under_standing_frames`).
#[cfg(all(ns_jit, debug_assertions))]
pub(crate) struct StandingTurns<'stress> {
    pub(crate) heap: &'stress mut HeapStress,
    pub(crate) compact_code: &'stress mut Option<StressSchedule>,
    pub(crate) leave_callers: &'stress mut Option<StressSchedule>,
}

/// A mode of machine code that implies `OPTIMIZE_EARLY`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImplyingMode {
    ForceDeopts,
    DiscardOptimized,
    ReenterLoops,
}

#[cfg(debug_assertions)]
impl Stress {
    /// Whether a mode is on that acts at the run loop's safepoint, each of
    /// which holds the safepoint request so that every safepoint is taken.
    pub(crate) fn hold_safepoints(&self) -> bool {
        let Stress {
            // These act in machine code, in the compiler, in an install, and
            // hold no safepoint of their own accord.
            compile_early: _,
            optimize_early: _,
            force_deopts: _,
            discard_optimized: _,
            reenter_loops: _,
            interpret_callees: _,
            countdown: _,
            #[cfg(ns_jit)]
                back_offs: _,
            exit_loops: _,
            widened_before: _,
            verify_caches: _,
            kept_stop: _,
            compilations: _,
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
            || clear_caches.is_on()
            || suspend_frames.is_some()
            || compact_code.is_some()
            || leave_callers.is_some()
            || pause_debugger.is_some()
            || patch_statements.is_on()
            || step_debugger.is_some()
    }

    /// Whether a mode is on that does more at a safepoint than collect, move
    /// objects or code, or free code, and so needs every frame to be the
    /// interpreter's there.
    #[cfg(ns_jit)]
    pub(crate) fn need_the_interpreters_frames(&self) -> bool {
        let Stress {
            compile_early: _,
            optimize_early: _,
            // Where it forced the exit, `jit::standing` asks it.
            force_deopts: _,
            discard_optimized: _,
            reenter_loops: _,
            interpret_callees: _,
            countdown: _,
            back_offs: _,
            exit_loops: _,
            widened_before: _,
            verify_caches: _,
            kept_stop: _,
            compilations: _,
            heap: _,
            clear_caches,
            suspend_frames,
            compact_code: _,
            leave_callers: _,
            pause_debugger,
            patch_statements,
            step_debugger,
        } = self;
        clear_caches.is_on()
            || suspend_frames.is_some()
            || pause_debugger.is_some()
            || patch_statements.is_on()
            || step_debugger.is_some()
    }

    /// The modes that have their turn at a safepoint compiled frames stand
    /// through.
    #[cfg(ns_jit)]
    pub(crate) fn turns_under_standing_frames(&mut self) -> StandingTurns<'_> {
        let Stress {
            // These act elsewhere than at the run loop's safepoint, but for
            // `DISCARD_OPTIMIZED`'s round, which the JIT runs there itself
            // (`JitState::gives_copies_up_at_this_safepoint`).
            compile_early: _,
            optimize_early: _,
            force_deopts: _,
            discard_optimized: _,
            reenter_loops: _,
            interpret_callees: _,
            countdown: _,
            back_offs: _,
            exit_loops: _,
            widened_before: _,
            verify_caches: _,
            kept_stop: _,
            compilations: _,
            // Under these no compiled frame stands
            // (`need_the_interpreters_frames`).
            clear_caches: _,
            suspend_frames: _,
            pause_debugger: _,
            patch_statements: _,
            step_debugger: _,
            heap,
            compact_code,
            leave_callers,
        } = self;
        StandingTurns {
            heap,
            compact_code,
            leave_callers,
        }
    }

    /// Whether a mode is on that stops the run at a safepoint as a debugger
    /// does, or patches its bodies.
    pub(crate) fn stop_or_patch(&self) -> bool {
        let Stress {
            // These stop no run and patch no body.
            compile_early: _,
            optimize_early: _,
            force_deopts: _,
            discard_optimized: _,
            reenter_loops: _,
            interpret_callees: _,
            countdown: _,
            #[cfg(ns_jit)]
                back_offs: _,
            exit_loops: _,
            widened_before: _,
            heap: _,
            clear_caches: _,
            suspend_frames: _,
            compact_code: _,
            leave_callers: _,
            verify_caches: _,
            // A stop `PAUSE_DEBUGGER` made, and what it compiled there.
            kept_stop: _,
            compilations: _,
            pause_debugger,
            patch_statements,
            step_debugger,
        } = self;
        pause_debugger.is_some() || step_debugger.is_some() || patch_statements.is_on()
    }

    /// How many times `mode` has acted since it was switched on or the boot
    /// ended, whichever came last; 0 while it is off. What acting is, each
    /// field says.
    pub(crate) fn count(&self, mode: StressMode) -> usize {
        let fired = |schedule: &Option<StressSchedule>| {
            schedule.as_ref().map_or(0, |schedule| schedule.fired)
        };
        match mode {
            StressMode::MoveObjects => self
                .heap
                .move_objects
                .as_ref()
                .map_or(0, |stress| stress.schedule.fired),
            StressMode::ClearCaches => self.clear_caches.acted,
            StressMode::CollectHeap => fired(&self.heap.collect_heap),
            StressMode::CollectNursery => self
                .heap
                .collect_nursery
                .as_ref()
                .map_or(0, |stress| stress.schedule.fired),
            StressMode::WidenInstructions => widened() - self.widened_before,
            StressMode::SuspendFrames => fired(&self.suspend_frames),
            StressMode::CompileEarly => self.compile_early.acted,
            StressMode::ExitLoops => self.exit_loops.acted,
            StressMode::CompactCode => fired(&self.compact_code),
            StressMode::OptimizeEarly => self.optimize_early.acted,
            StressMode::ForceDeopts => self.force_deopts.acted,
            StressMode::DiscardOptimized => self.discard_optimized.acted,
            StressMode::PauseDebugger => self
                .pause_debugger
                .as_ref()
                .map_or(0, |stress| stress.schedule.fired),
            StressMode::PatchStatements => self.patch_statements.acted,
            StressMode::StepDebugger => self
                .step_debugger
                .as_ref()
                .map_or(0, |stress| stress.stopped),
            StressMode::VerifyCaches => self.verify_caches.acted,
            StressMode::ReenterLoops => self.reenter_loops.acted,
            StressMode::LeaveCallers => fired(&self.leave_callers),
            StressMode::InterpretCallees => self.interpret_callees.acted,
        }
    }

    /// Starts every schedule, countdown and count afresh, each mode left on or
    /// off as it is (`Interpreter::restart_stress`). `words` are those the
    /// countdown lies in.
    pub(crate) fn restart(&mut self, words: &crate::heap::machine_words::MachineWords) {
        let Stress {
            compile_early,
            optimize_early,
            force_deopts,
            discard_optimized,
            reenter_loops,
            interpret_callees,
            // Below, once the modes were restarted.
            countdown: _,
            // A body's back-off is no schedule of the program's: it is kept.
            #[cfg(ns_jit)]
                back_offs: _,
            exit_loops,
            widened_before,
            heap,
            clear_caches,
            suspend_frames,
            compact_code,
            leave_callers,
            pause_debugger,
            patch_statements,
            step_debugger,
            verify_caches,
            // No evaluation runs at the boot's end, and what was compiled for
            // one is found again by the body it was compiled for.
            kept_stop: _,
            compilations: _,
        } = self;
        for switch in [
            compile_early,
            optimize_early,
            force_deopts,
            discard_optimized,
            reenter_loops,
            interpret_callees,
            exit_loops,
            clear_caches,
            patch_statements,
            verify_caches,
        ] {
            switch.restart();
        }
        *widened_before = widened();
        heap.restart();
        for schedule in [suspend_frames, compact_code, leave_callers]
            .into_iter()
            .flatten()
        {
            schedule.restart();
        }
        if let Some(stress) = pause_debugger {
            stress.restart();
        }
        if let Some(stress) = step_debugger {
            stress.restart();
        }
        self.start_countdown_afresh(words);
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// How many instructions this thread encoded in a wide form though an
    /// eight-byte one took them, since `WIDEN_INSTRUCTIONS` asked for it. Of
    /// the thread and no interpreter's: a body is compiled where none is at
    /// hand, but always on the thread of the one it is compiled for, so that
    /// what another thread compiles is never counted here.
    static WIDENED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(debug_assertions)]
fn widened() -> usize {
    WIDENED.get()
}

/// Counts an instruction `WIDEN_INSTRUCTIONS` widened.
#[cfg(debug_assertions)]
pub(crate) fn count_widened_instruction() {
    WIDENED.set(WIDENED.get() + 1);
}

/// What every stress mode's variable begins with.
#[cfg(debug_assertions)]
const VARIABLE_PREFIX: &str = "NS_NEXT_STRESS_";

/// The variable that says how densely the modes' schedules fire, without its
/// prefix.
#[cfg(debug_assertions)]
const PACING: &str = "PACING";

/// The variable every draw is made from, without its prefix.
#[cfg(debug_assertions)]
const SEED: &str = "SEED";

/// Why this process's environment is refused: a stress variable that names no
/// mode, whatever its value, since a misspelt or an old name would switch
/// nothing on and leave a run green that tested nothing, or a pacing or a seed
/// that is none, since the run would be another than the one asked for. `None`
/// where there is neither, and in a build without debug assertions, which reads
/// no stress variable.
pub fn stress_variables_refusal() -> Option<String> {
    #[cfg(debug_assertions)]
    return refusal_of(std::env::vars_os().map(|(name, value)| {
        (
            name.to_string_lossy().into_owned(),
            value.to_string_lossy().into_owned(),
        )
    }));
    #[cfg(not(debug_assertions))]
    None
}

/// The refusal of those of `variables`, names and values, that begin as a
/// stress mode's does and name none, or whose value means nothing.
#[cfg(debug_assertions)]
fn refusal_of(variables: impl Iterator<Item = (String, String)>) -> Option<String> {
    let mut unknown = Vec::new();
    let mut refusals = Vec::new();
    for (name, value) in variables {
        // Windows reads a variable whatever the case of its letters.
        let read_as = if cfg!(windows) {
            name.to_ascii_uppercase()
        } else {
            name.clone()
        };
        match read_as.strip_prefix(VARIABLE_PREFIX) {
            Some(PACING) if thin_of(&value).is_none() => refusals.push(format!(
                "{name} is `{value}`, which is neither `thin` nor `dense`"
            )),
            Some(SEED) if seed_of(&value).is_err() => refusals.push(format!(
                "{name} is `{value}`, which is no whole number from 0 to {}",
                u64::MAX
            )),
            Some(PACING | SEED) | None => {}
            Some(_)
                if StressMode::ALL
                    .iter()
                    .any(|mode| mode.variable() == read_as) => {}
            Some(_) => unknown.push(name),
        }
    }
    if !unknown.is_empty() {
        unknown.sort();
        refusals.insert(
            0,
            format!(
                "no stress mode is switched by {}; the modes are {}, each switched by \
                 {VARIABLE_PREFIX}<NAME>, and {VARIABLE_PREFIX}{PACING} and \
                 {VARIABLE_PREFIX}{SEED} time them",
                unknown.join(", "),
                StressMode::ALL.map(StressMode::name).join(", ")
            ),
        );
    }
    (!refusals.is_empty()).then(|| refusals.join("; "))
}

/// Whether the pacing `value` names is the thin one; `None` where it names none.
#[cfg(debug_assertions)]
fn thin_of(value: &str) -> Option<bool> {
    match value {
        "thin" => Some(true),
        "dense" | "" => Some(false),
        _ => None,
    }
}

/// The seed `value` names, `None` for the empty text, which names none, as an
/// unset variable does; refused where it is no whole number that fits.
#[cfg(debug_assertions)]
fn seed_of(value: &str) -> Result<Option<u64>, std::num::ParseIntError> {
    if value.is_empty() {
        return Ok(None);
    }
    value.parse().map(Some)
}

/// How the stress modes' schedules are timed beside their own pacing. Debug
/// builds only.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timing {
    /// Whether a schedule that has fired often draws longer waits.
    pub(crate) thin: bool,
    /// What every draw is made from; without one a constant, and a dense wait
    /// is not drawn at all.
    pub(crate) seed: Option<u64>,
}

#[cfg(debug_assertions)]
impl Timing {
    /// The timing of an environment that says nothing, by which a mode a host
    /// switches runs (`Interpreter::set_stress`); one the environment switches
    /// on runs by `from_env`'s.
    pub(crate) const DENSE: Timing = Timing {
        thin: false,
        seed: None,
    };

    /// What the environment says, whose values `stress_variables_refusal` has
    /// checked. Read once per process.
    pub(crate) fn from_env() -> Timing {
        static THIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let thin = *THIN.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Runtime);
            std::env::var("NS_NEXT_STRESS_PACING")
                .ok()
                .and_then(|value| thin_of(&value))
                .unwrap_or(false)
        });
        Timing {
            thin,
            seed: seed_from_env(),
        }
    }

    /// The draws of `drawn_for`, from the seed or from the constant that stands
    /// for one.
    pub(crate) fn draws(self, drawn_for: DrawnFor) -> Draws {
        Draws::from_seed(self.seed.unwrap_or(0), drawn_for)
    }
}

/// The seed `NS_NEXT_STRESS_SEED` names, if it is set: never in a build without
/// debug assertions, which has no stress mode. Read once per process.
pub(crate) fn seed_from_env() -> Option<u64> {
    #[cfg(debug_assertions)]
    {
        static SEED: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        *SEED.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Runtime);
            std::env::var("NS_NEXT_STRESS_SEED")
                .ok()
                .and_then(|value| seed_of(&value).ok().flatten())
        })
    }
    #[cfg(not(debug_assertions))]
    None
}

/// What a sequence of draws is made for: each has one of its own of the same
/// seed, or what they decide would go in step.
#[derive(Clone, Copy)]
pub(crate) enum DrawnFor {
    /// `FORCE_DEOPTS`'s countdowns.
    ForcedDeoptimizations,
    /// The waits and actions of a schedule, by its number.
    #[cfg(debug_assertions)]
    Schedule(u8),
}

/// A sequence of draws, Marsaglia's xorshift on 64 bits, which passes through
/// every state but 0 before it repeats.
pub(crate) struct Draws(u64);

impl Draws {
    /// The sequence after `state`, which is not 0.
    pub(crate) const fn starting_at(state: u64) -> Draws {
        assert!(state != 0, "internal: xorshift never leaves 0");
        Draws(state)
    }

    /// The sequence of `seed` for `drawn_for`. The seed is mixed by
    /// SplitMix64's finalizer, so that two seeds that differ in one bit, 0
    /// among them, begin far apart.
    pub(crate) fn from_seed(seed: u64, drawn_for: DrawnFor) -> Draws {
        let sequence: u64 = match drawn_for {
            DrawnFor::ForcedDeoptimizations => 1,
            #[cfg(debug_assertions)]
            DrawnFor::Schedule(number) => 2 + u64::from(number),
        };
        let mut state = seed.wrapping_add(sequence.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        state ^= state >> 31;
        Draws::starting_at(if state == 0 { 1 } else { state })
    }

    /// The next draw, from 0 up to `bound`, which it stays below.
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    fn refusal(names: &[&str]) -> Option<String> {
        refusal_of(
            names
                .iter()
                .map(|name| (name.to_string(), String::from("1"))),
        )
    }

    fn refusal_of_value(name: &str, value: &str) -> Option<String> {
        refusal_of([(format!("{VARIABLE_PREFIX}{name}"), value.to_string())].into_iter())
    }

    /// The list, a mode's name and its variable are one: no two modes share a
    /// name, and each finds itself where it stands in the list.
    #[test]
    fn every_mode_has_a_name_and_a_variable() {
        let mut names = StressMode::ALL.map(StressMode::name);
        assert_eq!(names[0], "MOVE_OBJECTS");
        assert_eq!(names[18], "INTERPRET_CALLEES");
        for (index, mode) in StressMode::ALL.into_iter().enumerate() {
            assert_eq!(mode as usize, index);
            assert_eq!(mode.variable(), format!("{VARIABLE_PREFIX}{}", mode.name()));
            assert_eq!(
                format!("{mode:?}").to_uppercase(),
                mode.name().replace('_', "")
            );
        }
        names.sort_unstable();
        assert!(names.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn a_pacing_and_a_seed_that_are_none_are_refused_with_their_value() {
        for (name, values) in [
            (PACING, &["thin", "dense", ""][..]),
            (SEED, &["0", "7", "18446744073709551615", ""]),
        ] {
            for value in values {
                assert_eq!(refusal_of_value(name, value), None, "{name}={value}");
            }
        }
        for (name, values) in [
            (PACING, &["thinn", "1", "0", "Thin"][..]),
            (SEED, &["-1", "0x7", "seven", "18446744073709551616"]),
        ] {
            for value in values {
                let refused = refusal_of_value(name, value).expect("a refusal");
                assert!(
                    refused.starts_with(&format!("NS_NEXT_STRESS_{name} is `{value}`, which is ")),
                    "{refused}"
                );
            }
        }
    }

    /// What `FORCE_DEOPTS` draws from its own constant, without a seed, is
    /// pinned, so that a mode set alone goes on as it did.
    #[test]
    fn the_constant_s_draws_are_the_shifts_of_its_state() {
        let mut draws = Draws::starting_at(0x9E37_79B9_7F4A_7C15);
        let drawn: Vec<u64> = (0..8).map(|_| draws.below(15)).collect();
        assert_eq!(drawn, [9, 9, 0, 0, 8, 0, 7, 0]);
    }

    /// Every seed and every use of one has another sequence.
    #[test]
    fn every_seed_and_every_use_draws_a_sequence_of_its_own() {
        let drawn =
            |mut draws: Draws| -> Vec<u64> { (0..20).map(|_| draws.below(1_000)).collect() };
        let mut sequences = vec![drawn(Draws::starting_at(0x9E37_79B9_7F4A_7C15))];
        for seed in [0, 1, 2, u64::MAX] {
            sequences.push(drawn(Draws::from_seed(
                seed,
                DrawnFor::ForcedDeoptimizations,
            )));
            sequences.push(drawn(Draws::from_seed(seed, DrawnFor::Schedule(0))));
            sequences.push(drawn(Draws::from_seed(seed, DrawnFor::Schedule(1))));
        }
        for (index, sequence) in sequences.iter().enumerate() {
            assert!(!sequences[..index].contains(sequence), "sequence {index}");
        }
    }

    #[test]
    fn every_modes_variable_is_known_and_a_variable_of_another_kind_is_ignored() {
        for mode in StressMode::ALL {
            assert_eq!(refusal(&[mode.variable()]), None);
        }
        assert_eq!(refusal(&["NS_NEXT_NO_JIT", "PATH", "UNKNOWN"]), None);
    }

    #[test]
    fn every_variable_no_mode_has_is_named_in_one_refusal() {
        let refused = refusal(&[
            "NS_NEXT_STRESS_UNKNOWN",
            "NS_NEXT_STRESS_COMPACT_CODE",
            "NS_NEXT_STRESS_",
            "NS_NEXT_STRESS_COLLECT_HEEP",
        ])
        .expect("a refusal");
        assert!(
            refused.starts_with(
                "no stress mode is switched by NS_NEXT_STRESS_, NS_NEXT_STRESS_COLLECT_HEEP, \
                 NS_NEXT_STRESS_UNKNOWN; the modes are MOVE_OBJECTS, "
            ),
            "{refused}"
        );
    }

    /// The case of a variable's letters decides where the operating system
    /// says it does.
    #[test]
    fn a_variable_in_other_letters_is_refused_where_it_would_be_read() {
        assert_eq!(
            refusal(&["ns_next_stress_unknown"]).is_some(),
            cfg!(windows)
        );
        assert_eq!(refusal(&["ns_next_stress_move_objects"]), None);
    }
}
