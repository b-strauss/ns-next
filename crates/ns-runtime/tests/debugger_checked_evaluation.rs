//! A checked evaluation at a stop (`docs/design/debugger.md`,
//! "Evaluation"): the editor's hover evaluates an expression that must
//! change nothing the program can see, and runs it in an interpreted run
//! loop of its own, which never enters machine code.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use indoc::indoc;
use ns_runtime::debugger::{Evaluation, LineBreakpoint, ModuleName};
use ns_runtime::{
    Command, DebugRemote, Event, HostResult, HostSignal, Interpreter, JitStatistics, Lowering,
    Root, StopReason, Symbol, ValueKind,
};

/// The allocator every integration test binary declares.
mod support;

/// How long the agent waits for an event before it fails the test: long
/// enough for a debug build under a loaded machine.
const EVENT_TIMEOUT: Duration = Duration::from_secs(10);

/// `twice:` is warmed into machine code by `warm`; `checked` and
/// `unchecked` each hold the statement a breakpoint stops at, and each is
/// run once, so that neither is compiled by its own entries; `summing`
/// calls the compiled `twice:` in a loop a breakpoint stops in.
const TWICE: &str = indoc! {"
    class Twice = Object new () (
      public twice: number = (
        ^number + number
      )
      public warm = (
        | sum ::= 0. |
        1 to: 1000 do: [:index | sum:: sum + (self twice: index)].
        ^sum
      )
      public checked = (
        ^0
      )
      public unchecked = (
        ^1
      )
      public summing = (
        | total ::= 0. |
        1 to: 1000 do: [:each |
          total:: total + (self twice: each)
        ].
        ^total
      )
    ) : ()
"};

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// An instance of `TWICE`'s module class under `lowering`, the JIT as the
/// environment leaves it.
fn instance(lowering: Lowering) -> (Interpreter, Root) {
    let module = ns_syntax::parse(TWICE).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        TWICE.into(),
        ns_runtime::SourceOrigin::File("test.ns".into()),
    )
    .expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    (interpreter, instance)
}

/// Whether the JIT's counters mean what the test asserts: machine code
/// exists in this build, the environment leaves it on, and no stress mode
/// changes when it compiles and exits.
fn counters_are_exact() -> bool {
    cfg!(ns_jit)
        && std::env::var_os("NS_NEXT_NO_JIT").is_none()
        && !std::env::vars_os().any(|(name, value)| {
            name.to_string_lossy().starts_with("NS_NEXT_STRESS_")
                && !value.is_empty()
                && value != "0"
        })
}

/// The entries into machine code the statistics count: a push's and a
/// call's.
fn entries(statistics: &JitStatistics) -> u64 {
    statistics.machine_entries + statistics.called_entries
}

/// The offset of the start of the line of `source` that holds `text`.
fn line_start(source: &str, text: &str) -> u32 {
    let found = source
        .find(text)
        .unwrap_or_else(|| panic!("the source holds {text}"));
    let start = source[..found].rfind('\n').map_or(0, |newline| newline + 1);
    u32::try_from(start).expect("a test's source is small")
}

/// The next event, which must come.
fn next(remote: &DebugRemote) -> Event {
    remote
        .next_event(EVENT_TIMEOUT)
        .expect("the program answers")
}

/// Runs `selector` on `instance` with a breakpoint at the line holding
/// `stop_at`, has `agent` serve the stop -- the remote's thread continues
/// it once `agent` returned -- and answers what `agent` answered, the
/// entries into machine code the run made and the run's answer.
fn at_a_stop<T: Send + 'static>(
    interpreter: &mut Interpreter,
    instance: &Root,
    selector: &str,
    stop_at: &str,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
) -> (T, u64, Root) {
    let (answer, entered, result) =
        served_at_a_stop(interpreter, instance, selector, stop_at, agent, true);
    (answer, entered, expect_ok(result, selector))
}

/// `at_a_stop`, the stop continued when `continued` is set and the run
/// terminated otherwise, answering the run's result as it is.
fn served_at_a_stop<T: Send + 'static>(
    interpreter: &mut Interpreter,
    instance: &Root,
    selector: &str,
    stop_at: &str,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
    continued: bool,
) -> (T, u64, HostResult) {
    let stop = Stop {
        module: "Twice",
        source: TWICE,
        selector,
        stop_at,
    };
    served_at_a_stop_in(interpreter, instance, &stop, agent, continued)
}

/// Where a run stops: at the line of `source`, the text of the module
/// named `module`, that holds `stop_at`, in the run of `selector`.
struct Stop<'a> {
    module: &'static str,
    source: &'static str,
    selector: &'a str,
    stop_at: &'a str,
}

/// `served_at_a_stop` at `stop`.
fn served_at_a_stop_in<T: Send + 'static>(
    interpreter: &mut Interpreter,
    instance: &Root,
    stop: &Stop<'_>,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
    continued: bool,
) -> (T, u64, HostResult) {
    let selector = stop.selector;
    let remote = interpreter.attach_debugger();
    remote.send(Command::SetBreakpoints {
        module: ModuleName::named(stop.module),
        breakpoints: vec![LineBreakpoint::at_offset(line_start(
            stop.source,
            stop.stop_at,
        ))],
    });
    let (answers, answered) = mpsc::channel();
    let agent = thread::spawn(move || {
        assert!(matches!(next(&remote), Event::Breakpoints { .. }));
        assert!(matches!(
            next(&remote),
            Event::Stopped {
                reason: StopReason::Breakpoint { .. },
                ..
            }
        ));
        answers.send(agent(&remote)).expect("the test waits");
        if continued {
            remote.send(Command::Continue);
            assert!(matches!(next(&remote), Event::Continued));
        } else {
            remote.send(Command::Terminate);
        }
        // Held until the run ended, so that the run does not take the
        // remote's departure for a detach.
        remote
    });
    let before = entries(&interpreter.jit_statistics());
    let result = interpreter.send(instance, Symbol::intern(selector), &[]);
    let after = entries(&interpreter.jit_statistics());
    drop(agent.join().expect("the agent's thread"));
    let answer = answered.recv().expect("the agent answered");
    (answer, after - before, result)
}

/// What evaluating `expression` in the stopped frame answers, `checked`
/// as asked.
fn evaluate(remote: &DebugRemote, expression: &str, checked: bool) -> Evaluation {
    remote.send(Command::Evaluate {
        frame: 0,
        expression: String::from(expression),
        checked,
    });
    match next(remote) {
        Event::Evaluated(evaluation) => evaluation,
        other => panic!("the answer of {expression} was expected, not {other:?}"),
    }
}

/// The label of the value `evaluation` answered, which must be one.
fn label(evaluation: Evaluation) -> String {
    match evaluation {
        Evaluation::Value(value) => value.label,
        other => panic!("a value was expected, not {other:?}"),
    }
}

/// A checked evaluation answers what the expression answers, and runs
/// interpreted: the method it sends, compiled beforehand, is never entered
/// in machine code, where an unchecked evaluation of the same expression
/// calls it there. Under the optimized lowering only, the one the JIT
/// compiles.
// spec: vm.activation.evaluation-checked
#[test]
fn a_checked_evaluation_runs_interpreted_and_answers() {
    let (mut interpreter, instance) = instance(Lowering::Optimized);
    expect_ok(
        interpreter.send(&instance, Symbol::intern("warm"), &[]),
        "warm",
    );
    let (checked, checked_entries, _) =
        at_a_stop(&mut interpreter, &instance, "checked", "^0", |remote| {
            label(evaluate(remote, "self twice: 21", true))
        });
    let (unchecked, unchecked_entries, _) =
        at_a_stop(&mut interpreter, &instance, "unchecked", "^1", |remote| {
            label(evaluate(remote, "self twice: 21", false))
        });
    assert_eq!(checked, "42");
    assert_eq!(unchecked, "42");
    if counters_are_exact() {
        assert!(
            interpreter.jit_statistics().compiled_bodies > 0,
            "`warm` compiled `twice:`"
        );
        assert_eq!(
            checked_entries, 0,
            "a checked evaluation enters no machine code"
        );
        assert!(
            unchecked_entries > 0,
            "an unchecked evaluation calls the compiled `twice:`, which the test relies on"
        );
    }
}

/// A checked evaluation that loops without end is aborted as any
/// evaluation is, its loop never switched into machine code however often
/// it jumps back, and the stop it was asked at serves on: a second checked
/// evaluation there answers, and the program runs to its end.
// spec: vm.activation.evaluation-checked
#[test]
fn an_aborted_checked_evaluation_leaves_its_stop_serving() {
    let (mut interpreter, instance) = instance(Lowering::Optimized);
    let ((taken, aborted, again), entered, _) =
        at_a_stop(&mut interpreter, &instance, "checked", "^0", |remote| {
            remote.send(Command::Evaluate {
                frame: 0,
                expression: String::from("[true] whileTrue: []"),
                checked: true,
            });
            thread::sleep(Duration::from_millis(50));
            remote.send(Command::AbortEvaluation);
            let taken = next(remote);
            let aborted = next(remote);
            let again = label(evaluate(remote, "self twice: 2", true));
            (taken, aborted, again)
        });
    assert!(
        matches!(taken, Event::AbortTaken),
        "the abort was taken, not {taken:?}"
    );
    assert!(
        matches!(aborted, Event::Evaluated(Evaluation::Aborted)),
        "the evaluation was aborted, not {aborted:?}"
    );
    assert_eq!(again, "4");
    if counters_are_exact() {
        assert_eq!(entered, 0, "a checked evaluation's loop stays interpreted");
    }
}

/// The small integer `root` holds.
fn small_integer(interpreter: &mut Interpreter, root: &Root) -> i64 {
    interpreter.enter(|mutator| match mutator.fetch(root).kind() {
        ValueKind::SmallInteger(value) => value,
        _ => panic!("a small integer was expected"),
    })
}

/// At the stop `summing` makes at the first turn of its loop, before any
/// call of `twice:`: a checked evaluation that nothing understands and one
/// that answers, then the breakpoint cleared, so that the loop runs to its
/// end once continued. Answers what the two answered.
fn two_checked_evaluations(remote: &DebugRemote) -> (Evaluation, String) {
    let failed = evaluate(remote, "self frobnicate", true);
    let answered = label(evaluate(remote, "self twice: each", true));
    remote.send(Command::SetBreakpoints {
        module: ModuleName::named("Twice"),
        breakpoints: Vec::new(),
    });
    assert!(matches!(next(remote), Event::Breakpoints { .. }));
    (failed, answered)
}

/// The stop a checked evaluation was asked at resumes as it would have
/// without it, whether the evaluation ended by an error or answered: a
/// stop in a loop that calls the compiled `twice:` takes the two checked
/// evaluations of `two_checked_evaluations`, and once continued the loop
/// calls `twice:`'s machine code again and the program answers what it
/// answers undebugged.
///
/// The statistics cannot be read while the run holds the interpreter, so
/// the moment just before the continue is measured by twins, each a
/// second interpreter warmed alike that runs to the same stop and is
/// terminated there: one after the same evaluations, one after none. The
/// program enters machine code before the stop -- the loop is
/// `to:do:`'s, compiled by `warm` -- so the twins' counts are not 0, but
/// they are equal, the evaluations entering nothing, and the continued
/// run's count past theirs is what it entered after its continue.
// spec: vm.activation.evaluation-checked
// spec: vm.activation.evaluation-returns-to-its-stop
#[test]
fn the_stop_resumes_after_checked_evaluations_as_it_was() {
    let stop_at = "total:: total + (self twice: each)";
    let warmed = || {
        let (mut interpreter, instance) = instance(Lowering::Optimized);
        expect_ok(
            interpreter.send(&instance, Symbol::intern("warm"), &[]),
            "warm",
        );
        (interpreter, instance)
    };
    let terminated_at_the_stop = |agent: fn(&DebugRemote) -> Option<(Evaluation, String)>| {
        let (mut twin, instance) = warmed();
        let (answers, entered, result) =
            served_at_a_stop(&mut twin, &instance, "summing", stop_at, agent, false);
        assert!(
            matches!(result, Err(HostSignal::Error(_))),
            "the twin's run was terminated"
        );
        (answers, entered)
    };
    let (twin_answers, until_the_continue) =
        terminated_at_the_stop(|remote| Some(two_checked_evaluations(remote)));
    let (_, without_evaluations) = terminated_at_the_stop(|_| None);
    let (mut interpreter, instance) = warmed();
    let (answers, through_the_end, total) = at_a_stop(
        &mut interpreter,
        &instance,
        "summing",
        stop_at,
        two_checked_evaluations,
    );
    let twin_answers = twin_answers.expect("the twin evaluated");
    for (failed, answered) in [answers, twin_answers] {
        match failed {
            Evaluation::Error { description, .. } => assert!(
                description.contains("frobnicate"),
                "the error names the send nothing understands, not {description}"
            ),
            other => panic!("an error was expected, not {other:?}"),
        }
        assert_eq!(answered, "2");
    }
    assert_eq!(small_integer(&mut interpreter, &total), 1_001_000);
    if counters_are_exact() {
        assert_eq!(
            until_the_continue, without_evaluations,
            "the checked evaluations entered no machine code before the continue"
        );
        assert!(
            through_the_end > until_the_continue,
            "the loop calls `twice:`'s machine code once the stop resumed"
        );
    }
}

/// A module whose stop holds a local, `x`, and whose instance holds
/// objects made before any hover: an `Array`, a mutable slot, a lazy slot
/// no one has read, a nested class no one has asked for and one the
/// initializer made; and the transcript and the kernel, through which a
/// hover prints and builds a `Message`.
const WRITES: &str = indoc! {"
    class Writes usingPlatform: platform = Object new (
      |
        transcript = platform transcript.
        kernel = platform kernel.
        public array = Array new: 3.
        public count ::= 0.
        made = Made new.
      |
    ) (
      class Inner = Object new () ()
      class Made = Object new () ()
      public lazy table = Array new: 2.
      public stopping = (
        | x ::= 1. |
        x:: x + 1.
        ^x
      )
    ) : ()
"};

/// The text that precedes what a refused write would change in the error
/// a checked evaluation answers.
const SIDE_EFFECT: &str = "the evaluation would change the program: ";

/// The lowerings each behaviour is held under.
const LOWERINGS: [Lowering; 2] = [Lowering::Optimized, Lowering::Reference];

/// An instance of `WRITES`'s module class under `lowering`, handed the
/// platform.
fn writes_instance(lowering: Lowering) -> (Interpreter, Root) {
    let module = ns_syntax::parse(WRITES).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        WRITES.into(),
        ns_runtime::SourceOrigin::File("writes.ns".into()),
    )
    .expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let instance = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    (interpreter, instance)
}

/// Runs `stopping` on a fresh instance of `WRITES` under `lowering`,
/// stopped before its assignment of `x`, has `agent` serve the stop and
/// answers what `agent` answered, asserting that the run answered the `x`
/// the program computed undisturbed.
fn at_the_writes_stop<T: Send + 'static>(
    lowering: Lowering,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
) -> T {
    let (mut interpreter, instance) = writes_instance(lowering);
    let stop = Stop {
        module: "Writes",
        source: WRITES,
        selector: "stopping",
        stop_at: "x:: x + 1.",
    };
    let (answer, _, result) = served_at_a_stop_in(&mut interpreter, &instance, &stop, agent, true);
    let result = expect_ok(result, "stopping");
    let local = small_integer(&mut interpreter, &result);
    assert_eq!(
        local, 2,
        "{lowering:?}: the run's `x` is as the program left it"
    );
    answer
}

/// The description of the error `evaluation` answered, which must be one.
fn refusal(evaluation: Evaluation) -> String {
    match evaluation {
        Evaluation::Error { description, .. } => description,
        other => panic!("an error was expected, not {other:?}"),
    }
}

/// Asserts that the checked evaluation of `expression` at `remote`'s stop
/// was refused for changing `what`.
fn assert_refused(remote: &DebugRemote, expression: &str, what: &str) {
    assert_eq!(
        refusal(evaluate(remote, expression, true)),
        format!("{SIDE_EFFECT}{what}"),
        "the refusal of {expression}"
    );
}

/// An assignment the hover makes to the stopped frame's own local is
/// refused, and the local keeps its value: a later hover reads it as it
/// was, and the run goes on with it.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_assigning_the_stopped_frames_local_is_refused() {
    for lowering in LOWERINGS {
        let read = at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "x:: 3",
                "an assignment writes a variable of a frame made before it",
            );
            label(evaluate(remote, "x", true))
        });
        assert_eq!(read, "1", "{lowering:?}");
    }
}

/// A block the hover makes writes its own local, and the hover's own
/// temporary from a block within it: the frames the evaluation pushed are
/// its own.
// spec: vm.activation.evaluation-checked
#[test]
fn a_block_in_the_hover_assigning_its_own_local_passes() {
    for lowering in LOWERINGS {
        let (own, temporary) = at_the_writes_stop(lowering, |remote| {
            (
                label(evaluate(remote, "[:y | | z | z:: y. z] value: 4", true)),
                label(evaluate(
                    remote,
                    "| t | t:: 0. 1 to: 3 do: [:each | t:: t + each]. t",
                    true,
                )),
            )
        });
        assert_eq!(own, "4", "{lowering:?}");
        assert_eq!(temporary, "6", "{lowering:?}");
    }
}

/// A block the hover made writes the hover's own temporary, which no
/// other block shares, through its frame's registers by reference -- a
/// `StoreOuterLocal` into the hover's frame under the reference lowering,
/// an indirection vector the hover made under the optimized one, which
/// puts every variable a block writes into one (`compiler::evaluation`'s
/// `a_block_in_an_evaluation_writes_its_temporary_by_reference_or_through_a_vector`
/// pins both) -- and the hover answers the written value: the frame lies
/// above the evaluation's base.
// spec: vm.activation.evaluation-checked
#[test]
fn a_block_in_the_hover_writing_the_hovers_temporary_by_reference_passes() {
    for lowering in LOWERINGS {
        let written = at_the_writes_stop(lowering, |remote| {
            label(evaluate(remote, "| t | [:u | t:: u. t] value: 5", true))
        });
        assert_eq!(written, "5", "{lowering:?}");
    }
}

/// Under the suspend stress mode, which suspends every activation of the
/// run into its frame at the safepoints its schedule picks and resumes
/// only the top one, the hover's own frame is suspended while a block it
/// made writes the hover's temporary by reference -- a `StoreOuterLocal`
/// under the reference lowering, as
/// `a_block_in_the_hover_writing_the_hovers_temporary_by_reference_passes`
/// pins -- and the write passes, the suspended frame lying above the
/// evaluation's base; an assignment to the stopped frame's local, whose
/// activation is suspended below the base, stays refused. The suspensions
/// the run made past those of a twin run whose stop evaluates nothing are
/// the hover's.
#[cfg(debug_assertions)]
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_writing_its_suspended_frames_temporary_passes() {
    let suspended_run = |hover: bool| {
        let (mut interpreter, instance) = writes_instance(Lowering::Reference);
        interpreter.set_stress_suspend(true);
        let stop = Stop {
            module: "Writes",
            source: WRITES,
            selector: "stopping",
            stop_at: "x:: x + 1.",
        };
        let (answers, _, result) = served_at_a_stop_in(
            &mut interpreter,
            &instance,
            &stop,
            move |remote| {
                hover.then(|| {
                    let written = label(evaluate(
                        remote,
                        "| t | 1 to: 2000 do: [:each | t:: each]. t",
                        true,
                    ));
                    let refused = refusal(evaluate(
                        remote,
                        "1 to: 2000 do: [:each | x:: each]. x",
                        true,
                    ));
                    (written, refused)
                })
            },
            true,
        );
        let result = expect_ok(result, "stopping");
        assert_eq!(small_integer(&mut interpreter, &result), 2);
        (answers, interpreter.stress_suspensions())
    };
    let (answers, with_the_hover) = suspended_run(true);
    let (_, without) = suspended_run(false);
    let (written, refused) = answers.expect("the hover evaluated");
    assert_eq!(written, "2000");
    assert_eq!(
        refused,
        format!("{SIDE_EFFECT}an assignment writes a variable of a frame made before it")
    );
    assert!(
        with_the_hover > without,
        "the hover's frames were suspended: {with_the_hover} against {without}"
    );
}

/// `at:put:` into an `Array` the program made is refused, the element
/// unchanged; into one the hover made, it passes.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_writing_an_old_array_is_refused() {
    for lowering in LOWERINGS {
        let (element, fresh) = at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "array at: 1 put: 0",
                "`at:put:` writes an object made before it",
            );
            (
                label(evaluate(remote, "array at: 1", true)),
                label(evaluate(
                    remote,
                    "| fresh | fresh:: Array new: 2. fresh at: 1 put: 5. fresh at: 1",
                    true,
                )),
            )
        });
        assert_eq!(element, "nil", "{lowering:?}");
        assert_eq!(fresh, "5", "{lowering:?}");
    }
}

/// A hover that prints is refused at the print, before the expression's
/// next statement answers.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_printing_is_refused() {
    for lowering in LOWERINGS {
        at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "transcript show: 'hovered'. 7",
                "`show:` writes output",
            );
        });
    }
}

/// A setter send to an object the program made is refused, the slot
/// unchanged.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_setting_a_slot_of_an_old_object_is_refused() {
    for lowering in LOWERINGS {
        let count = at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "self count: 5",
                "`count:` writes an object made before it",
            );
            label(evaluate(remote, "count", true))
        });
        assert_eq!(count, "0", "{lowering:?}");
    }
}

/// A message a hover sends with `sendTo:` reads as any send does, and its
/// writes are refused as any send's are: `sendTo:` decides its send in
/// the checked evaluation's own copy of the send path.
// spec: vm.activation.evaluation-checked
#[test]
fn a_message_a_hover_sends_with_send_to_is_checked() {
    for lowering in LOWERINGS {
        let (size, count) = at_the_writes_stop(lowering, |remote| {
            let size = label(evaluate(
                remote,
                "(kernel Message selector: #size arguments: {}) sendTo: array",
                true,
            ));
            assert_refused(
                remote,
                "(kernel Message selector: #at:put: arguments: {1. 0}) sendTo: array",
                "`at:put:` writes an object made before it",
            );
            assert_refused(
                remote,
                "(kernel Message selector: #count: arguments: {5}) sendTo: self",
                "`count:` writes an object made before it",
            );
            (size, label(evaluate(remote, "count", true)))
        });
        assert_eq!(size, "3", "{lowering:?}");
        assert_eq!(count, "0", "{lowering:?}");
    }
}

/// A lazy slot no one has read is filled by its first read, which writes
/// the object that holds it: refused in a hover, though the value it
/// would store was made by the hover. Read by an unchecked evaluation
/// first, a hover reads it.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_filling_a_lazy_slot_of_an_old_object_is_refused() {
    for lowering in LOWERINGS {
        let size = at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "table",
                "a slot's initialization writes an object made before it",
            );
            label(evaluate(remote, "table", false));
            label(evaluate(remote, "table size", true))
        });
        assert_eq!(size, "2", "{lowering:?}");
    }
}

/// A nested class no one has asked for is made by its accessor's first
/// send and kept in the enclosing object: refused in a hover, though the
/// class object would be the hover's. One the program made already, a
/// hover reads.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_making_a_nested_class_the_program_keeps_is_refused() {
    for lowering in LOWERINGS {
        let made = at_the_writes_stop(lowering, |remote| {
            assert_refused(
                remote,
                "Inner new",
                "`Inner` writes an object made before it",
            );
            evaluate(remote, "Made new", true)
        });
        assert!(
            matches!(made, Evaluation::Value(_)),
            "{lowering:?}: a class the program made is read, not {made:?}"
        );
    }
}

/// The same writes, evaluated unchecked, change the program as they
/// always did: a later hover reads what they wrote, and the run goes on
/// with the local they assigned.
// spec: vm.activation.evaluation-checked
#[test]
fn an_unchecked_evaluation_still_writes() {
    for lowering in LOWERINGS {
        let (mut interpreter, instance) = writes_instance(lowering);
        let stop = Stop {
            module: "Writes",
            source: WRITES,
            selector: "stopping",
            stop_at: "x:: x + 1.",
        };
        let (read, _, result) = served_at_a_stop_in(
            &mut interpreter,
            &instance,
            &stop,
            |remote| {
                for expression in ["x:: 3", "array at: 1 put: 0", "self count: 5"] {
                    let written = evaluate(remote, expression, false);
                    assert!(
                        matches!(written, Evaluation::Value(_)),
                        "{expression} answered {written:?}"
                    );
                }
                ["x", "array at: 1", "count"]
                    .map(|expression| label(evaluate(remote, expression, true)))
            },
            true,
        );
        assert_eq!(read, ["3", "0", "5"], "{lowering:?}");
        let result = expect_ok(result, "stopping");
        assert_eq!(small_integer(&mut interpreter, &result), 4, "{lowering:?}");
    }
}
