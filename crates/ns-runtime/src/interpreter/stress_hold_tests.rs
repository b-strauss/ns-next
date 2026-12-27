//! A stress mode that is on is on for the whole run: switched on as its
//! environment variable does, in a process of its own, it acts in every
//! stretch of a program that runs on, not only up to the first safepoint
//! served (`safepoint::StressModes`).

use std::rc::Rc;

use crate::types::SourceOrigin;
use crate::{HostSignal, Interpreter, Symbol};

#[path = "../../../ns-cli/src/target_runner.rs"]
mod target_runner;

/// Set in the process that counts, and unset in the one that starts it.
const COUNTING: &str = "NS_NEXT_TEST_COUNTS_A_STRESS_MODE";

/// What answers how often a mode has had its turn.
type Count = fn(&mut Interpreter) -> usize;

/// How often the program is run, one run after another.
const ROUNDS: usize = 5;

/// The modes only machine code has a turn of.
const OF_MACHINE_CODE: [&str; 4] = [
    "NS_NEXT_STRESS_LEAVE_CALLERS",
    "NS_NEXT_STRESS_EXIT_LOOPS",
    "NS_NEXT_STRESS_FORCE_DEOPTS",
    "NS_NEXT_STRESS_DISCARD_OPTIMIZED",
];

/// Each mode that has its turns while a program runs, by its environment
/// variable, with what counts them: those that hold the run loop's
/// safepoints and those the JIT's state holds. The others change how a body
/// is compiled, check what an install leaves or, the stress mode
/// `REENTER_LOOPS`, act on frames in baseline code alone, of which this program
/// has none once its calls enter optimized code.
const MODES: [(&str, Count); 13] = [
    ("NS_NEXT_STRESS_MOVE_OBJECTS", |interpreter| {
        interpreter.stress_safepoints()
    }),
    ("NS_NEXT_STRESS_CLEAR_CACHES", |interpreter| {
        interpreter.cache_invalidations()
    }),
    ("NS_NEXT_STRESS_COLLECT_HEAP", |interpreter| {
        interpreter.stress_collections()
    }),
    ("NS_NEXT_STRESS_COLLECT_NURSERY", |interpreter| {
        interpreter.stress_scavenges()
    }),
    ("NS_NEXT_STRESS_SUSPEND_FRAMES", |interpreter| {
        interpreter.stress_suspensions()
    }),
    ("NS_NEXT_STRESS_COMPACT_CODE", |interpreter| {
        interpreter.stress_zone_compactions()
    }),
    ("NS_NEXT_STRESS_LEAVE_CALLERS", |interpreter| {
        interpreter.stress_leaves()
    }),
    ("NS_NEXT_STRESS_PAUSE_DEBUGGER", |interpreter| {
        interpreter.stress_pauses()
    }),
    ("NS_NEXT_STRESS_PATCH_STATEMENTS", |interpreter| {
        interpreter.stress_breakpoint_hits()
    }),
    ("NS_NEXT_STRESS_STEP_DEBUGGER", |interpreter| {
        interpreter.stress_steps()
    }),
    ("NS_NEXT_STRESS_EXIT_LOOPS", |interpreter| {
        interpreter
            .jit_statistics()
            .exits
            .try_into()
            .expect("a count")
    }),
    ("NS_NEXT_STRESS_FORCE_DEOPTS", |interpreter| {
        interpreter
            .jit_statistics()
            .forced_exits
            .try_into()
            .expect("a count")
    }),
    ("NS_NEXT_STRESS_DISCARD_OPTIMIZED", |interpreter| {
        interpreter
            .jit_statistics()
            .invalidated_copies
            .try_into()
            .expect("a count")
    }),
];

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

/// Runs `PROGRAM` `ROUNDS` times and answers the mode's count after each.
fn count_rounds(count: Count) -> Vec<usize> {
    observe_rounds(PROGRAM, "10000", count)
}

/// Runs `source` `ROUNDS` times, each of which answers `expected`, and answers
/// what `observe` says after each.
fn observe_rounds<Observed>(
    source: &str,
    expected: &str,
    observe: impl Fn(&mut Interpreter) -> Observed,
) -> Vec<Observed> {
    let mut interpreter = Interpreter::bootstrap();
    let module = ns_syntax::parse(source).expect("the program parses");
    let origin = SourceOrigin::File(std::path::PathBuf::from("runs_on.ns"));
    let Ok(resolved) = crate::resolve(module, Rc::from(source), origin) else {
        panic!("the program resolves");
    };
    let class = interpreter.load_module(&resolved);
    let expect_ok = |result| match result {
        Ok(answer) => answer,
        Err(HostSignal::Return) => panic!("a non-local return escaped"),
        Err(HostSignal::Error(error)) => panic!("unexpected error: {}", error.message),
    };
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

/// The command that runs this file's test `name` alone in a process of its
/// own, with `variables` set and no other stress variable: as this process was
/// started itself, through the target's runner where one is set.
fn child_of(name: &str, variables: &[(&str, &str)]) -> std::process::Command {
    let mut command = target_runner::target_command(std::env::current_exe().expect("this binary"));
    for (set, _) in std::env::vars_os() {
        let text = set.to_string_lossy();
        if text.starts_with("NS_NEXT_STRESS_") || text == "NS_NEXT_NO_JIT" {
            command.env_remove(&set);
        }
    }
    command
        .args([
            "--exact",
            &format!("interpreter::stress_hold_tests::{name}"),
            "--nocapture",
            "--test-threads=1",
        ])
        .envs(variables.iter().copied())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    command
}

// spec: vm.machine.safepoint-request-bits
#[test]
fn every_stress_mode_acts_as_long_as_the_program_runs() {
    if let Ok(counted) = std::env::var(COUNTING) {
        let (_, count) = MODES
            .into_iter()
            .find(|(variable, _)| *variable == counted)
            .expect("a mode's variable");
        let counts = count_rounds(count);
        println!("{counted}: {counts:?}");
        assert!(
            counts[0] > 0 && counts.windows(2).all(|pair| pair[0] < pair[1]),
            "{counted} acted {counts:?} times by the end of each round"
        );
        return;
    }
    let children = MODES
        .into_iter()
        .filter(|(variable, _)| crate::jit::available() || !OF_MACHINE_CODE.contains(variable))
        .map(|(variable, _)| {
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
    ("NS_NEXT_STRESS_MOVE_OBJECTS", "1"),
    ("NS_NEXT_STRESS_COLLECT_HEAP", "1"),
    ("NS_NEXT_STRESS_COLLECT_NURSERY", "1"),
];

/// Set in the process whose heap modes share a schedule.
const SHARING: &str = "NS_NEXT_TEST_SHARES_A_SCHEDULE";

/// With all three heap modes on, each acts, one of them at a firing, and most
/// of `COLLECT_NURSERY`'s scavenges find objects in eden, which a collection at
/// the same safepoint would have emptied: where compiled frames stand through
/// the safepoint and in the interpreter alike. The scavenges are counted from
/// the second round on, when the heap is past the schedule's floor: within it
/// every push is a firing, between two of which the program allocates nothing.
#[test]
fn heap_modes_together_draw_one_action_a_firing() {
    if std::env::var_os(SHARING).is_some() {
        let rounds = observe_rounds(ALLOCATING_PROGRAM, "12000", |interpreter| {
            HeapTurns::had_by(interpreter)
        });
        println!("{rounds:?}");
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
            moves: interpreter.stress_moves(),
            collections: interpreter.stress_collections(),
            scavenges: interpreter.stress_scavenges(),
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
    let mut subjects = vec![&HEAP_MODES[..]];
    if crate::jit::available() {
        subjects.push(&[("NS_NEXT_STRESS_FORCE_DEOPTS", "1")]);
    }
    for modes in subjects {
        let plain = observe(modes, &[]);
        assert_eq!(plain, observe(modes, &[(pacing, "dense")]));
        assert_eq!(plain, observe(modes, &[(pacing, "")]));
        let seeded = observe(modes, &[(seed, "7")]);
        assert_eq!(seeded, observe(modes, &[(seed, "7")]));
        assert_ne!(seeded, plain);
        assert_ne!(seeded, observe(modes, &[(seed, "8")]));
    }
    let thin = observe(&HEAP_MODES, &[(pacing, "thin")]);
    assert_ne!(thin, observe(&HEAP_MODES, &[]));
}
