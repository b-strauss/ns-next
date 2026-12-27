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

/// Runs the program `ROUNDS` times and answers the mode's count after each.
fn count_rounds(count: Count) -> Vec<usize> {
    let mut interpreter = Interpreter::bootstrap();
    let module = ns_syntax::parse(PROGRAM).expect("the program parses");
    let origin = SourceOrigin::File(std::path::PathBuf::from("runs_on.ns"));
    let Ok(resolved) = crate::resolve(module, Rc::from(PROGRAM), origin) else {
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
            assert_eq!(answer, "10000");
            count(&mut interpreter)
        })
        .collect()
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
        .filter(|(variable, _)| {
            crate::jit::available() || !OF_MACHINE_CODE.contains(variable)
        })
        .map(|(variable, _)| {
            // As this process was started itself: through the target's runner
            // where one is set.
            let mut command =
                target_runner::target_command(std::env::current_exe().expect("this binary"));
            for (name, _) in std::env::vars_os() {
                let name_text = name.to_string_lossy();
                if name_text.starts_with("NS_NEXT_STRESS_") || name_text == "NS_NEXT_NO_JIT" {
                    command.env_remove(&name);
                }
            }
            let child = command
                .args([
                    "--exact",
                    "interpreter::stress_hold_tests::every_stress_mode_acts_as_long_as_the_program_runs",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(variable, "1")
                .env(COUNTING, variable)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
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
/// the message `ns-next` reports (`stress::unknown_stress_variable_refusal`).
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
