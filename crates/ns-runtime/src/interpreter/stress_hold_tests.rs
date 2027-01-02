//! A stress mode that is on is on for the whole run: switched on as its
//! environment variable does, in a process of its own, it acts in every
//! stretch of a program that runs on, not only up to the first safepoint
//! served (`stress::Stress`). Each mode a host may switch goes on and off with
//! `Interpreter::set_stress`, and the environment's pacing and seed switch none
//! on.

use std::rc::Rc;

use crate::compiler::Lowering;
use crate::types::SourceOrigin;
use crate::{HostSignal, Interpreter, Root, StressMode, Symbol};

#[path = "../../../ns-cli/src/target_runner.rs"]
mod target_runner;

/// Set in the process that counts, and unset in the one that starts it.
const COUNTING: &str = "NS_NEXT_TEST_COUNTS_A_STRESS_MODE";

/// How often the program is run, one run after another.
const ROUNDS: usize = 5;

/// The modes only machine code has a turn of.
const OF_MACHINE_CODE: [StressMode; 5] = [
    StressMode::LeaveCallers,
    StressMode::InterpretCallees,
    StressMode::ExitLoops,
    StressMode::ForceDeopts,
    StressMode::DiscardOptimized,
];

/// Whether `mode` has its turns as long as `PROGRAM` runs: those that hold the
/// run loop's safepoints do, and those of machine code that go on once it is
/// compiled.
fn has_its_turns_while_the_program_runs(mode: StressMode) -> bool {
    match mode {
        StressMode::MoveObjects
        | StressMode::ClearCaches
        | StressMode::CollectHeap
        | StressMode::CollectNursery
        | StressMode::SuspendFrames
        | StressMode::CompactCode
        | StressMode::LeaveCallers
        | StressMode::InterpretCallees
        | StressMode::PauseDebugger
        | StressMode::PatchStatements
        | StressMode::StepDebugger
        | StressMode::ExitLoops
        | StressMode::ForceDeopts
        | StressMode::DiscardOptimized => true,
        // How a body is compiled, or when: over once each is.
        StressMode::WidenInstructions | StressMode::CompileEarly | StressMode::OptimizeEarly => {
            false
        }
        // It checks what an install leaves, and the program installs nothing.
        StressMode::VerifyCaches => false,
        // It acts on frames in baseline code alone, of which the program has
        // none once its calls enter optimized code.
        StressMode::ReenterLoops => false,
    }
}

/// Loops around a recursion that is no tail of it, so that compiled frames
/// stand at a poll and at a push.
const PROGRAM: &str = indoc::indoc! {"
    class RunsOn = Object new () (
      public run = (
        |
          sum ::= 0.
        |
        1 to: 2000 do: [:index | sum:: sum + (self depth: 5)].
        ^sum.
      )

      depth: count = (
        count = 0 ifTrue: [^0].
        ^(self depth: count - 1) + 1.
      )
    )
"};

fn expect_ok(result: Result<Root, HostSignal>) -> Root {
    match result {
        Ok(answer) => answer,
        Err(HostSignal::Return) => panic!("a non-local return escaped"),
        Err(HostSignal::Error(error)) => panic!("unexpected error: {}", error.message),
    }
}

/// The class of the module `source` declares, loaded afresh.
fn load(interpreter: &mut Interpreter, source: &str) -> Root {
    let module = ns_syntax::parse(source).expect("the program parses");
    let origin = SourceOrigin::File(std::path::PathBuf::from("runs_on.ns"));
    let Ok(resolved) = crate::resolve(module, Rc::from(source), origin) else {
        panic!("the program resolves");
    };
    interpreter.load_module(&resolved)
}

/// Runs `source` `ROUNDS` times, each of which answers `expected`, and answers
/// what `observe` says after each.
fn observe_rounds<Observed>(
    source: &str,
    expected: &str,
    observe: impl Fn(&mut Interpreter) -> Observed,
) -> Vec<Observed> {
    let mut interpreter = Interpreter::bootstrap();
    let class = load(&mut interpreter, source);
    let program = expect_ok(interpreter.instantiate(&class, &[]));
    (0..ROUNDS)
        .map(|_| {
            let answer = expect_ok(interpreter.send(&program, Symbol::intern("run"), &[]));
            let answer =
                interpreter.enter(|mutator| mutator.heap().describe(mutator.fetch(&answer)));
            assert_eq!(answer, expected);
            observe(&mut interpreter)
        })
        .collect()
}

/// The command that runs this file's test `name` alone in a process of its own,
/// with `variables` set and no other stress variable, no pacing and no seed: as
/// this process was started itself, through the target's runner where one is
/// set.
fn child_of(name: &str, variables: &[(&str, &str)]) -> std::process::Command {
    child_running(
        &format!("interpreter::stress_hold_tests::{name}"),
        variables,
    )
}

/// `child_of`, of the test at `path` in this crate.
pub(crate) fn child_running(path: &str, variables: &[(&str, &str)]) -> std::process::Command {
    let mut command = target_runner::target_command(std::env::current_exe().expect("this binary"));
    for (set, _) in std::env::vars_os() {
        let text = set.to_string_lossy();
        if text.starts_with("NS_NEXT_STRESS_") || text == "NS_NEXT_NO_JIT" {
            command.env_remove(&set);
        }
    }
    command
        .args(["--exact", path, "--nocapture", "--test-threads=1"])
        .envs(variables.iter().copied())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    command
}

// spec: vm.machine.safepoint-request-bits
#[test]
fn every_stress_mode_acts_as_long_as_the_program_runs() {
    if let Ok(counted) = std::env::var(COUNTING) {
        let mode = StressMode::ALL
            .into_iter()
            .find(|mode| mode.variable() == counted)
            .expect("a mode's variable");
        let counts = observe_rounds(PROGRAM, "10000", |interpreter| {
            interpreter.stress_count(mode)
        });
        println!("{counted}: {counts:?}");
        assert!(
            counts[0] > 0 && counts.windows(2).all(|pair| pair[0] < pair[1]),
            "{counted} acted {counts:?} times by the end of each round"
        );
        return;
    }
    let children = StressMode::ALL
        .into_iter()
        .filter(|mode| has_its_turns_while_the_program_runs(*mode))
        .filter(|mode| crate::jit::available() || !OF_MACHINE_CODE.contains(mode))
        .map(|mode| {
            let variable = mode.variable();
            let child = child_of(
                "every_stress_mode_acts_as_long_as_the_program_runs",
                &[(variable, "1"), (COUNTING, variable)],
            )
            .spawn()
            .expect("a child");
            (variable, child)
        })
        .collect::<Vec<_>>();
    let failed = children
        .into_iter()
        .filter_map(|(variable, child)| {
            let output = child.wait_with_output().expect("the child's output");
            let ran = String::from_utf8_lossy(&output.stdout).contains("1 passed");
            print!("{}", String::from_utf8_lossy(&output.stdout));
            (!output.status.success() || !ran)
                .then(|| format!("{variable}: {}", String::from_utf8_lossy(&output.stderr)))
        })
        .collect::<Vec<_>>();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// What every mode a host switches acts on: a loop hot enough for optimized
/// code, one frame of which stands while a copy of its body is made, compiled
/// frames deep in a recursion, a loop entered often, to go back into its copy
/// at, statements to patch and to step over, and an install.
const EVERYTHING: &str = indoc::indoc! {"
    class Everything usingPlatform: platform = Object new (
      | ClassMirror = platform mirrors ClassMirror. |
    ) (
      class Edited = Object new () (
        public value = ( ^0 )
      )

      public run = (
        | builder sum ::= 0. edited = Edited new. |
        1 to: 3000 do: [:index | sum:: sum + (self depth: 5) + edited value].
        builder:: (ClassMirror reflecting: Edited) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public value = ( ^1 )'.
        builder install.
        1 to: 3000 do: [:index | sum:: sum + edited value].
        1 to: 300 do: [:index | sum:: sum + (self turns: 40)].
        ^sum.
      )

      turns: count = (
        | index ::= 0. sum ::= 0. |
        [index < count] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum.
      )

      depth: count = (
        count = 0 ifTrue: [^0].
        ^(self depth: count - 1) + 1.
      )
    )
"};

/// Loads `EVERYTHING` afresh, so that its bodies have no machine code yet, and
/// runs it three times.
fn run_everything(interpreter: &mut Interpreter) {
    let class = load(interpreter, EVERYTHING);
    let platform = interpreter.platform();
    let program =
        expect_ok(interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]));
    for _ in 0..3 {
        expect_ok(interpreter.send(&program, Symbol::intern("run"), &[]));
    }
}

/// What a program's run makes happen, asked without the stress modes' own
/// counts: moves, collections, scavenges, compactions of the code zone, exits
/// forced, frames made to leave and patched slots met. `EVERYTHING` makes none
/// of them unless a mode does.
fn events(interpreter: &Interpreter) -> [u64; 7] {
    let collector = interpreter.collector_statistics();
    let machine_code = interpreter.jit_statistics();
    [
        interpreter.moves().into(),
        collector.collections as u64,
        collector.scavenges as u64,
        machine_code.zone_compactions,
        machine_code.forced_exits,
        machine_code.leaving_frames,
        machine_code.breakpoint_exits,
    ]
}

/// Set in the process that switches the modes itself.
const SWITCHING: &str = "NS_NEXT_TEST_SWITCHES_STRESS_MODES";

/// Every mode but the two decided per process acts once `set_stress` turned it
/// on for one interpreter, and once it is turned off neither counts nor makes
/// anything happen, nor holds a safepoint.
// spec: vm.machine.safepoint-request-bits
#[test]
fn every_stress_mode_a_host_switches_acts_until_it_is_switched_off() {
    if std::env::var_os(SWITCHING).is_none() {
        let output = child_of(
            "every_stress_mode_a_host_switches_acts_until_it_is_switched_off",
            &[(SWITCHING, "1")],
        )
        .output()
        .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        print!("{stdout}");
        return;
    }
    let mut switched = 0;
    for mode in StressMode::ALL {
        if matches!(mode, StressMode::ExitLoops | StressMode::WidenInstructions)
            || (mode.needs_machine_code() && !crate::jit::available())
        {
            continue;
        }
        let mut interpreter = Interpreter::bootstrap();
        assert_eq!(interpreter.stress_count(mode), 0, "{mode:?}, before");
        interpreter.set_stress(mode, true);
        run_everything(&mut interpreter);
        let acted = interpreter.stress_count(mode);
        println!("{mode:?}: {acted}, {:?}", events(&interpreter));
        assert!(acted > 0, "{mode:?} acts");

        interpreter.set_stress(mode, false);
        // An install has frames of optimized code leave it, and this mode left
        // copies of the shipped modules' methods.
        #[cfg(ns_jit)]
        interpreter.enter(|mutator| {
            let cause = crate::trace_events::InvalidationCause::Debugger;
            crate::jit::invalidate_all_optimized(mutator, cause);
        });
        let before = events(&interpreter);
        run_everything(&mut interpreter);
        assert_eq!(interpreter.stress_count(mode), 0, "{mode:?}, off");
        assert_eq!(events(&interpreter), before, "{mode:?}, off");
        assert!(
            !interpreter.world.stress().hold_safepoints(),
            "{mode:?} holds no safepoint once off"
        );
        switched += 1;
    }
    assert_eq!(switched, if crate::jit::available() { 17 } else { 10 });
}

/// A stress run: the modes one pass of the suite sets at once
/// (`docs/design/README.md`, "Gates").
struct Run {
    name: &'static str,
    /// Set under either lowering.
    modes: &'static [StressMode],
    /// Set in the optimized half alone.
    optimized_only: &'static [StressMode],
    /// The lowerings the run has a half under, each with its pacing at night. A
    /// pull request runs every half thin. moving-code's reference half is thin
    /// at night too: its dense compactions free nearly every body before it is
    /// entered often enough to be optimized, which starves `DISCARD_OPTIMIZED`
    /// and `FORCE_DEOPTS`; dense collections under the reference lowering are
    /// suspended-frames's.
    halves: &'static [(&'static str, &'static str)],
    /// Whether the run sets `NS_NEXT_NO_JIT`.
    interpreted: bool,
}

/// Both lowerings, dense at night.
const DENSE_AT_NIGHT: [(&str, &str); 2] = [("optimized", "dense"), ("reference", "dense")];

const RUNS: [Run; 7] = [
    Run {
        name: "moving-code",
        modes: &[
            StressMode::MoveObjects,
            StressMode::CollectHeap,
            StressMode::CollectNursery,
            StressMode::CompactCode,
            StressMode::DiscardOptimized,
            StressMode::ForceDeopts,
            StressMode::LeaveCallers,
            StressMode::WidenInstructions,
            StressMode::VerifyCaches,
        ],
        optimized_only: &[],
        halves: &[("optimized", "dense"), ("reference", "thin")],
        interpreted: false,
    },
    Run {
        name: "suspended-frames",
        modes: &[
            StressMode::MoveObjects,
            StressMode::CollectHeap,
            StressMode::CollectNursery,
            StressMode::SuspendFrames,
            StressMode::OptimizeEarly,
        ],
        optimized_only: &[StressMode::InterpretCallees, StressMode::LeaveCallers],
        halves: &DENSE_AT_NIGHT,
        interpreted: false,
    },
    Run {
        name: "debugger-pauses",
        modes: &[StressMode::PauseDebugger, StressMode::OptimizeEarly],
        optimized_only: &[],
        halves: &DENSE_AT_NIGHT,
        interpreted: false,
    },
    Run {
        name: "debugger-steps",
        modes: &[StressMode::StepDebugger],
        optimized_only: &[StressMode::ClearCaches],
        halves: &DENSE_AT_NIGHT,
        interpreted: false,
    },
    Run {
        name: "patched-code",
        modes: &[StressMode::PatchStatements, StressMode::WidenInstructions],
        optimized_only: &[],
        halves: &DENSE_AT_NIGHT,
        interpreted: false,
    },
    Run {
        name: "tier-changes",
        modes: &[
            StressMode::ReenterLoops,
            StressMode::ForceDeopts,
            StressMode::ExitLoops,
            StressMode::CompileEarly,
        ],
        optimized_only: &[],
        halves: &[("optimized", "dense")],
        interpreted: false,
    },
    Run {
        name: "interpreter-only",
        modes: &[StressMode::VerifyCaches],
        optimized_only: &[],
        halves: &DENSE_AT_NIGHT,
        interpreted: true,
    },
];

/// Set in the process of one half of a stress run, to the run's name and the
/// half's lowering.
const RUNNING: &str = "NS_NEXT_TEST_IS_A_STRESS_RUN";

/// Seeds a night may draw, one a run.
const SEEDS_OF_NIGHTS: [&str; 3] = ["1", "2", "3"];

/// In each half of each stress run every one of its modes acts beside the
/// others while `EVERYTHING` runs, which has a turn for each: a mode another
/// one starves would leave the run green and test nothing. Each half is a
/// process of its own, whose modes the environment sets as the run does --
/// two of them nothing else can set --, timed as a pull request times it and as
/// a night does, by several seeds.
#[test]
fn every_mode_of_a_stress_run_acts_beside_the_others() {
    if let Ok(running) = std::env::var(RUNNING) {
        let (name, lowering) = running.split_once(' ').expect("a run and its lowering");
        let run = RUNS.iter().find(|run| run.name == name).expect("a run");
        let (lowering, optimized_only) = match lowering {
            "optimized" => (Lowering::Optimized, run.optimized_only),
            "reference" => (Lowering::Reference, &[][..]),
            other => panic!("no lowering is named {other}"),
        };
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        run_everything(&mut interpreter);
        let counts: Vec<(StressMode, usize)> = [run.modes, optimized_only]
            .concat()
            .into_iter()
            .filter(|mode| crate::jit::available() || !mode.needs_machine_code())
            .map(|mode| (mode, interpreter.stress_count(mode)))
            .collect();
        println!("{running}: {counts:?}");
        assert!(
            counts.iter().all(|(_, acted)| *acted > 0),
            "{running}: a mode never acted: {counts:?}"
        );
        if run.interpreted {
            assert_eq!(interpreter.jit_statistics().compiled_bodies, 0);
        }
        return;
    }
    let mut halves = Vec::new();
    for run in &RUNS {
        for (lowering, at_night) in run.halves {
            let night = SEEDS_OF_NIGHTS.map(|seed| (*at_night, seed));
            for (pacing, seed) in std::iter::once(("thin", "7")).chain(night) {
                let half = format!("{} {lowering}", run.name);
                let mut variables = vec![
                    ("NS_NEXT_STRESS_PACING", pacing),
                    ("NS_NEXT_STRESS_SEED", seed),
                    (RUNNING, half.as_str()),
                ];
                variables.extend(run.modes.iter().map(|mode| (mode.variable(), "1")));
                if *lowering == "optimized" {
                    let alone = run.optimized_only.iter();
                    variables.extend(alone.map(|mode| (mode.variable(), "1")));
                }
                if run.interpreted {
                    variables.push(("NS_NEXT_NO_JIT", "1"));
                }
                let child = child_of(
                    "every_mode_of_a_stress_run_acts_beside_the_others",
                    &variables,
                );
                halves.push((format!("{half}, {pacing}, seed {seed}"), child));
            }
        }
    }
    let mut failed = Vec::new();
    // A few at a time, since nextest counts the test as one thread.
    for few in halves.chunks_mut(4) {
        let children: Vec<_> = few
            .iter_mut()
            .map(|(half, command)| (half, command.spawn().expect("a child")))
            .collect();
        for (half, child) in children {
            let output = child.wait_with_output().expect("the child's output");
            let stdout = String::from_utf8_lossy(&output.stdout);
            print!("{half}\n{stdout}");
            if !output.status.success() || !stdout.contains("1 passed") {
                let stderr = String::from_utf8_lossy(&output.stderr);
                failed.push(format!("{half}: {stderr}"));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Set in the process that switches modes on by the hook under a thin pacing
/// and a seed, and in the one that does under neither.
const HOOKED: &str = "NS_NEXT_TEST_SWITCHES_UNTIMED_MODES";

/// A mode a host switches on acts at the same places whatever the environment's
/// pacing and seed say, which time only the modes the environment switches on:
/// a test of a mode's own schedule asserts the same under every seed.
#[test]
fn a_mode_a_host_switches_is_timed_by_its_pacing_alone() {
    if std::env::var_os(HOOKED).is_some() {
        let mut together = vec![vec![StressMode::MoveObjects, StressMode::CollectNursery]];
        together.extend(
            StressMode::ALL
                .into_iter()
                .filter(|mode| has_its_turns_while_the_program_runs(*mode))
                // Decided per process, and no host switches it.
                .filter(|mode| *mode != StressMode::ExitLoops)
                .filter(|mode| crate::jit::available() || !mode.needs_machine_code())
                .map(|mode| vec![mode]),
        );
        for modes in together {
            let mut interpreter = Interpreter::bootstrap();
            for mode in &modes {
                interpreter.set_stress(*mode, true);
            }
            let class = load(&mut interpreter, PROGRAM);
            let program = expect_ok(interpreter.instantiate(&class, &[]));
            expect_ok(interpreter.send(&program, Symbol::intern("run"), &[]));
            let counts = StressMode::ALL.map(|mode| interpreter.stress_count(mode));
            println!("observed {modes:?} {counts:?} {:?}", events(&interpreter));
        }
        return;
    }
    let observe = |timing: &[(&str, &str)]| -> Vec<String> {
        let variables = [&[(HOOKED, "1")], timing].concat();
        let output = child_of(
            "a_mode_a_host_switches_is_timed_by_its_pacing_alone",
            &variables,
        )
        .output()
        .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        stdout
            .lines()
            .filter_map(|line| line.split_once("observed "))
            .map(|(_, observed)| observed.to_string())
            .collect()
    };
    let plain = observe(&[]);
    // The pair, and the modes that have a turn as long as `PROGRAM` runs.
    let alone = if crate::jit::available() { 13 } else { 9 };
    assert_eq!(plain.len(), 1 + alone);
    let timed = observe(&[
        ("NS_NEXT_STRESS_PACING", "thin"),
        ("NS_NEXT_STRESS_SEED", "7"),
    ]);
    for (plain, timed) in plain.iter().zip(&timed) {
        assert_eq!(plain, timed);
    }
    assert_eq!(plain.len(), timed.len());
}

/// Set in the process that widens every instruction.
const WIDENING: &str = "NS_NEXT_TEST_WIDENS_INSTRUCTIONS";

/// `WIDEN_INSTRUCTIONS` counts what the thread widened for a program loaded
/// after the boot, and nothing where it is off.
#[test]
fn the_instructions_widened_are_counted() {
    if let Some(widened) = std::env::var_os(WIDENING) {
        let counts = observe_rounds(PROGRAM, "10000", |interpreter| {
            interpreter.stress_count(StressMode::WidenInstructions)
        });
        assert_eq!(counts[0] > 0, widened == "1", "{counts:?}");
        return;
    }
    for value in ["1", "0"] {
        let output = child_of(
            "the_instructions_widened_are_counted",
            &[
                (WIDENING, value),
                (StressMode::WidenInstructions.variable(), value),
            ],
        )
        .output()
        .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// The two modes read where no interpreter is at hand, or once for all of
/// them, are refused, as a host's mistake.
#[test]
fn a_mode_decided_per_process_is_refused() {
    for mode in [StressMode::ExitLoops, StressMode::WidenInstructions] {
        let mut interpreter = Interpreter::bootstrap();
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            interpreter.set_stress(mode, true);
        }))
        .expect_err("refused");
        let message = refused.downcast_ref::<String>().expect("a message");
        assert!(
            message.contains("decided per process") && message.contains(mode.variable()),
            "{message}"
        );
    }
}

/// Set in the process that is timed and stressed by nothing.
const TIMED: &str = "NS_NEXT_TEST_IS_TIMED_ALONE";

/// The pacing and the seed, whose variables begin as a mode's does, switch no
/// mode on.
#[test]
fn the_pacing_and_the_seed_alone_switch_no_mode_on() {
    if std::env::var_os(TIMED).is_some() {
        assert!(!StressMode::any_is_on_in_environment());
        let interpreter = Interpreter::bootstrap();
        assert!(!interpreter.world.stress().hold_safepoints());
        let counts = observe_rounds(PROGRAM, "10000", |interpreter| {
            StressMode::ALL.map(|mode| interpreter.stress_count(mode))
        });
        assert!(
            counts.iter().flatten().all(|count| *count == 0),
            "{counts:?}"
        );
        return;
    }
    let output = child_of(
        "the_pacing_and_the_seed_alone_switch_no_mode_on",
        &[
            (TIMED, "1"),
            ("NS_NEXT_STRESS_PACING", "thin"),
            ("NS_NEXT_STRESS_SEED", "7"),
        ],
    )
    .output()
    .expect("a child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A stress variable no mode has.
const UNKNOWN: &str = "NS_NEXT_STRESS_UNKNOWN";

/// An interpreter a host embeds refuses a stress variable no mode has with
/// the message `ns-next` reports (`stress::stress_variables_refusal`).
#[test]
fn an_interpreter_refuses_a_stress_variable_no_mode_has() {
    if std::env::var_os(UNKNOWN).is_some() {
        Interpreter::bootstrap();
        return;
    }
    let output = target_runner::target_command(std::env::current_exe().expect("this binary"))
        .args([
            "--exact",
            "interpreter::stress_hold_tests::an_interpreter_refuses_a_stress_variable_no_mode_has",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(UNKNOWN, "0")
        .output()
        .expect("a child");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "no stress mode is switched by {UNKNOWN}; the modes are "
        )),
        "{stderr}"
    );
}

/// A loop that makes an `Array` at every turn and keeps the last 3,000, so that
/// eden soon holds something new after a few safepoints and the heap grows past
/// every schedule's floor.
const ALLOCATING_PROGRAM: &str = indoc::indoc! {"
    class Allocates = Object new (
      | kept = Array new: 3000. |
    ) (
      public run = (
        |
          sum ::= 0.
        |
        1 to: 6000 do: [:index |
          kept at: index \\\\ 3000 + 1 put: (Array new: 2).
          sum:: sum + (self depth: 2).
        ].
        ^sum.
      )

      depth: count = (
        count = 0 ifTrue: [^0].
        ^(self depth: count - 1) + 1.
      )
    )
"};

/// The three modes that act on the heap, switched on.
const HEAP_MODES: [(&str, &str); 3] = [
    (StressMode::MoveObjects.variable(), "1"),
    (StressMode::CollectHeap.variable(), "1"),
    (StressMode::CollectNursery.variable(), "1"),
];

/// Set in the process whose heap modes share a schedule.
const SHARING: &str = "NS_NEXT_TEST_SHARES_A_SCHEDULE";

/// With all three heap modes on, each acts, one of them at a firing, and most
/// of `COLLECT_NURSERY`'s scavenges find objects in eden, which a collection at
/// the same safepoint would have emptied: where compiled frames stand through a
/// safepoint, as they do in the run with a JIT, and in the interpreter alike.
/// The scavenges are counted from the second round on, when the heap is past
/// the schedule's floor: within it every push is a firing, between two of which
/// the program allocates nothing.
#[test]
fn heap_modes_together_draw_one_action_a_firing() {
    if std::env::var_os(SHARING).is_some() {
        let runs = observe_rounds(ALLOCATING_PROGRAM, "12000", |interpreter| {
            // Each firing of the shared schedule is one mode's turn.
            let firings = interpreter.world.stress().heap.together.fired;
            let turns = HeapTurns::had_by(interpreter);
            (turns, firings, interpreter.jit_statistics().stands)
        });
        println!("{runs:?}");
        let stood = runs[ROUNDS - 1].2 > 0;
        let interpreted = std::env::var_os("NS_NEXT_NO_JIT").is_some() || !crate::jit::available();
        assert_eq!(stood, !interpreted, "compiled frames stood");
        for (turns, firings, _) in &runs {
            assert_eq!(
                turns.moves + turns.collections + turns.scavenges,
                *firings,
                "one mode's turn a firing: {turns:?}"
            );
        }
        let rounds = runs.iter().map(|(turns, ..)| *turns).collect::<Vec<_>>();
        for turns in &rounds {
            let HeapTurns {
                safepoints,
                moves,
                collections,
                scavenges,
                filled_scavenges: _,
            } = *turns;
            assert!(moves > 0 && collections > 0 && scavenges > 0, "{turns:?}");
            assert!(moves + collections + scavenges <= safepoints, "{turns:?}");
        }
        let since_the_first =
            |count: fn(&HeapTurns) -> usize| count(&rounds[ROUNDS - 1]) - count(&rounds[0]);
        let scavenges = since_the_first(|turns| turns.scavenges);
        let filled = since_the_first(|turns| turns.filled_scavenges);
        assert!(filled * 2 > scavenges, "{filled} filled of {scavenges}");
        return;
    }
    for others in [&[][..], &[("NS_NEXT_NO_JIT", "1")]] {
        let variables = [&HEAP_MODES[..], &[(SHARING, "1")], others].concat();
        let output = child_of("heap_modes_together_draw_one_action_a_firing", &variables)
            .output()
            .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{others:?}: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        print!("{stdout}");
    }
}

/// How often the modes that act on the heap have had their turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeapTurns {
    safepoints: usize,
    moves: usize,
    collections: usize,
    scavenges: usize,
    filled_scavenges: usize,
}

impl HeapTurns {
    fn had_by(interpreter: &Interpreter) -> HeapTurns {
        HeapTurns {
            safepoints: interpreter.stress_safepoints(),
            moves: interpreter.stress_count(StressMode::MoveObjects),
            collections: interpreter.stress_count(StressMode::CollectHeap),
            scavenges: interpreter.stress_count(StressMode::CollectNursery),
            filled_scavenges: interpreter.stress_filled_scavenges(),
        }
    }
}

/// Set in the process whose modes the environment paces and seeds.
const PACED: &str = "NS_NEXT_TEST_IS_PACED_AND_SEEDED";

/// What `NS_NEXT_STRESS_PACING` and `NS_NEXT_STRESS_SEED` say reaches every
/// schedule of a program's run: `dense` is what is run without them, a seed's
/// run is its own and the same each time, `FORCE_DEOPTS`'s exits among it, and
/// thin pacing takes a part of the turns.
#[test]
fn the_environment_paces_and_seeds_every_draw() {
    if std::env::var_os(PACED).is_some() {
        let rounds = observe_rounds(ALLOCATING_PROGRAM, "12000", |interpreter| {
            (
                HeapTurns::had_by(interpreter),
                interpreter.jit_statistics().forced_exits,
            )
        });
        println!("observed {rounds:?}");
        return;
    }
    let observe = |modes: &[(&str, &str)], others: &[(&str, &str)]| {
        let variables = [modes, &[(PACED, "1")], others].concat();
        let output = child_of("the_environment_paces_and_seeds_every_draw", &variables)
            .output()
            .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{others:?}: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let line = stdout.lines().find_map(|line| line.split_once("observed "));
        line.expect("what it observed").1.to_string()
    };
    let seed = "NS_NEXT_STRESS_SEED";
    let pacing = "NS_NEXT_STRESS_PACING";
    let force_deopts = [(StressMode::ForceDeopts.variable(), "1")];
    let mut subjects = vec![&HEAP_MODES[..]];
    if crate::jit::available() {
        subjects.push(&force_deopts);
    }
    for modes in subjects {
        let plain = observe(modes, &[]);
        assert_eq!(plain, observe(modes, &[(pacing, "dense")]));
        assert_eq!(plain, observe(modes, &[(pacing, ""), (seed, "")]));
        let seeded = observe(modes, &[(seed, "7")]);
        assert_eq!(seeded, observe(modes, &[(seed, "7")]));
        assert_ne!(seeded, plain);
        assert_ne!(seeded, observe(modes, &[(seed, "8")]));
    }
    let thin = observe(&HEAP_MODES, &[(pacing, "thin")]);
    assert_ne!(thin, observe(&HEAP_MODES, &[]));
}
