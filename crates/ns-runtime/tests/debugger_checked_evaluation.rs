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
    Root, StopReason, StressMode, Symbol, ValueKind,
};
use unattended::leave_unattended;

/// The allocator every integration test binary declares.
mod support;
#[path = "support/unattended.rs"]
mod unattended;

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
        && !StressMode::any_is_on_in_environment()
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
            leave_unattended(|command| remote.send(command));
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
/// evaluation is, and the stop it was asked at serves on: a checked
/// evaluation there answers, and the program runs to its end. A checked
/// loop is never switched into machine code however often it jumps back,
/// which one that ends tells after far more turns than a compile takes.
///
/// The abort needs no such count: the evaluation is pushed at the stop's
/// own safepoint, so that the first after it is its loop's head, wherever
/// in time the abort comes. A checked evaluation can write nothing that
/// outlives it, and could not tell its turns; the wait before the abort
/// only lets it take many of them on a fast machine.
// spec: vm.activation.evaluation-checked
#[test]
fn an_aborted_checked_evaluation_leaves_its_stop_serving() {
    let (mut interpreter, instance) = instance(Lowering::Optimized);
    let ((turns, taken, aborted, again), entered, _) =
        at_a_stop(&mut interpreter, &instance, "checked", "^0", |remote| {
            let turns = label(evaluate(
                remote,
                "| turns | turns:: 0. [turns < 10000] whileTrue: [turns:: turns + 1]. turns",
                true,
            ));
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
            (turns, taken, aborted, again)
        });
    assert_eq!(turns, "10000");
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

/// Under the stress mode `SUSPEND_FRAMES`, which suspends every activation of
/// the run into its frame at the safepoints its schedule picks and resumes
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
        interpreter.set_stress(StressMode::SuspendFrames, true);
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
        (answers, interpreter.stress_count(StressMode::SuspendFrames))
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
                "it makes the class `Inner`, which the program has not made yet",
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

/// A module whose stop holds a local, `x`, and whose instance holds what
/// the hovers of temporaries, identity hashes and collections reach: the
/// classes a getter builds a text with, taken before any hover so that
/// none of them is made by one; an `Array`; a lazy slot whose
/// initializer counts its runs in `runs`; an object whose identity hash
/// the program drew, `kept`, and one without, `fresh`, whose hash the run
/// draws after the stop and answers with `x`.
const HOVERS: &str = indoc! {"
    class Hovers usingPlatform: platform = Object new (
      |
        builder = platform kernel StringBuilder.
        listing = platform collections List.
        public array = Array new: 3.
        public runs ::= 0.
        public kept = Object new.
        public keptHash = kept hash.
        public fresh = Object new.
      |
    ) (
      public lazy counted = self countedRun.
      public countedRun = (
        runs:: runs + 1.
        ^Array new: 2
      )
      public greeting = (
        ^'hello'
      )
      public described = (
        | text = builder new. list = listing new. |
        list add: 1; add: 2; add: 3.
        list do: [:each | text add: each printString].
        ^text asString
      )
      public stopping = (
        | x ::= 1. |
        x:: x + 1.
        ^x + fresh hash
      )
    ) : ()
"};

/// Runs `stopping` on a fresh instance of `HOVERS` under `lowering`,
/// stopped before its assignment of `x`, has `agent` serve the stop and
/// answers what `agent` answered and what the run answered.
fn at_the_hovers_stop<T: Send + 'static>(
    lowering: Lowering,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
) -> (T, i64) {
    let (mut interpreter, instance) = hovers_instance(lowering);
    to_the_hovers_stop(&mut interpreter, &instance, agent)
}

/// An instance of `HOVERS`'s module class under `lowering`, handed the
/// platform.
fn hovers_instance(lowering: Lowering) -> (Interpreter, Root) {
    let module = ns_syntax::parse(HOVERS).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        HOVERS.into(),
        ns_runtime::SourceOrigin::File("hovers.ns".into()),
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

/// `at_the_hovers_stop` on `instance`, an instance of `HOVERS` that
/// `interpreter` holds.
fn to_the_hovers_stop<T: Send + 'static>(
    interpreter: &mut Interpreter,
    instance: &Root,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
) -> (T, i64) {
    let stop = Stop {
        module: "Hovers",
        source: HOVERS,
        selector: "stopping",
        stop_at: "x:: x + 1.",
    };
    let (answer, _, result) = served_at_a_stop_in(interpreter, instance, &stop, agent, true);
    let result = expect_ok(result, "stopping");
    (answer, small_integer(interpreter, &result))
}

/// What `stopping` answers when its stop evaluates nothing: 2 and the
/// identity hash `fresh` draws then.
fn undisturbed(lowering: Lowering) -> i64 {
    at_the_hovers_stop(lowering, |_| ()).1
}

/// A getter that builds a `StringBuilder` and a `List` of three elements
/// and answers their text writes only the objects it made: a hover
/// answers it.
// spec: vm.activation.evaluation-checked
#[test]
fn a_getter_filling_a_builder_answers_in_a_hover() {
    for lowering in LOWERINGS {
        let (text, answer) = at_the_hovers_stop(lowering, |remote| {
            label(evaluate(remote, "self described", true))
        });
        assert_eq!(text, "the String \"123\"", "{lowering:?}");
        assert_eq!(answer, undisturbed(lowering), "{lowering:?}");
    }
}

/// A hover over a literal no run evaluated before makes the literal's
/// object afresh and fills no row of the literal table, which is the
/// program's: the table holds as many filled rows after the hovers as
/// before them, and the program's own first evaluation of the literal,
/// after the run, fills its row.
// spec: vm.activation.evaluation-checked
#[test]
fn a_checked_evaluation_of_a_new_literal_writes_nothing_outside_its_marks() {
    for lowering in LOWERINGS {
        let (mut interpreter, instance) = hovers_instance(lowering);
        let before = interpreter.table_sizes().literal_rows_filled;
        let ((greeting, size), answer) =
            to_the_hovers_stop(&mut interpreter, &instance, |remote| {
                (
                    label(evaluate(remote, "self greeting", true)),
                    label(evaluate(remote, "'hover' size", true)),
                )
            });
        assert_eq!(greeting, "the String \"hello\"", "{lowering:?}");
        assert_eq!(size, "5", "{lowering:?}");
        assert_eq!(answer, undisturbed(lowering), "{lowering:?}");
        assert_eq!(
            interpreter.table_sizes().literal_rows_filled,
            before,
            "{lowering:?}: a hover filled a row"
        );
        expect_ok(
            interpreter.send(&instance, Symbol::intern("greeting"), &[]),
            "greeting",
        );
        assert!(
            interpreter.table_sizes().literal_rows_filled > before,
            "{lowering:?}: the program's evaluation fills the row"
        );
    }
}

/// A lazy slot's first read in a hover is refused before its initializer
/// wrote anything, and the slot stays empty: a later unchecked read runs
/// the initializer once, which a hover then reads filled.
// spec: vm.activation.evaluation-checked
#[test]
fn a_lazy_slot_first_read_in_a_hover_is_refused_and_stays_empty() {
    for lowering in LOWERINGS {
        let ((runs_after_the_hover, size, runs), _) = at_the_hovers_stop(lowering, |remote| {
            assert_eq!(
                refusal(evaluate(remote, "counted", true)),
                format!("{SIDE_EFFECT}`runs:` writes an object made before it")
            );
            let runs_after_the_hover = label(evaluate(remote, "runs", true));
            label(evaluate(remote, "counted", false));
            let size = label(evaluate(remote, "counted size", true));
            (
                runs_after_the_hover,
                size,
                label(evaluate(remote, "runs", true)),
            )
        });
        assert_eq!(runs_after_the_hover, "0", "{lowering:?}");
        assert_eq!(size, "2", "{lowering:?}");
        assert_eq!(runs, "1", "{lowering:?}: the initializer ran once");
    }
}

/// A hover that allocates far past what a collection is asked for is
/// refused at the safepoint that would collect, before the collection:
/// every collection moves objects across the evaluation's marks, and a
/// program object young before the hover -- `array` -- would be compacted
/// into the old space past the old mark, made since by the marks' test,
/// and written. So the write after the allocations never happens, the
/// `ensure:` block, which allocates as much, ends the same way, the stop
/// serves on -- a hover after it answers, the collection it was refused
/// for served before it began -- and the program runs to its end as it
/// would have without the hovers.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_needing_a_collection_is_refused_and_the_program_goes_on() {
    let allocating = "| arrays | arrays:: Array new: 100. \
        1 to: 100 do: [:each | arrays at: each put: (Array new: 131072)]. \
        array at: 1 put: 0. arrays size";
    let ensuring = "[1 to: 100 do: [:each | Array new: 131072]] \
        ensure: [1 to: 100 do: [:each | Array new: 131072]]. array at: 2 put: 0";
    for lowering in LOWERINGS {
        let ((first, second, elements, after), answer) =
            at_the_hovers_stop(lowering, move |remote| {
                let first = refusal(evaluate(remote, allocating, true));
                let second = refusal(evaluate(remote, ensuring, true));
                let elements = label(evaluate(
                    remote,
                    "(array at: 1) printString, (array at: 2) printString",
                    true,
                ));
                let after = label(evaluate(remote, "self described", true));
                (first, second, elements, after)
            });
        let too_much = format!("{SIDE_EFFECT}it allocates too much");
        assert_eq!(first, too_much, "{lowering:?}");
        assert_eq!(second, too_much, "{lowering:?}");
        assert_eq!(
            elements, "the String \"nilnil\"",
            "{lowering:?}: no program object was written"
        );
        assert_eq!(after, "the String \"123\"", "{lowering:?}");
        assert_eq!(answer, undisturbed(lowering), "{lowering:?}");
    }
}

/// Drawing the identity hash of an object the program made, which has
/// none yet, is refused: the draw takes the next number of the program's
/// counter. An object the hover made draws one, from a counter of the
/// evaluations' own. Either way the program draws, once the stop goes
/// on, the hash it draws without the hovers.
// spec: vm.activation.evaluation-checked
#[test]
fn an_identity_hash_drawn_in_a_hover_is_refused() {
    for lowering in LOWERINGS {
        let ((refused, own), answer) = at_the_hovers_stop(lowering, |remote| {
            let refused = refusal(evaluate(remote, "fresh hash", true));
            let own = evaluate(remote, "Object new hash + Object new identityHash", true);
            (refused, own)
        });
        assert_eq!(
            refused,
            format!("{SIDE_EFFECT}`hash` draws an identity hash for an object made before it"),
            "{lowering:?}"
        );
        assert!(
            matches!(own, Evaluation::Value(_)),
            "{lowering:?}: the hover's own objects draw, not {own:?}"
        );
        assert_eq!(answer, undisturbed(lowering), "{lowering:?}");
    }
}

/// An object whose identity hash the program drew already answers it in
/// a hover: reading it draws nothing.
// spec: vm.activation.evaluation-checked
#[test]
fn an_identity_hash_already_drawn_answers_in_a_hover() {
    for lowering in LOWERINGS {
        let ((hash, drawn), answer) = at_the_hovers_stop(lowering, |remote| {
            (
                label(evaluate(remote, "kept hash", true)),
                label(evaluate(remote, "keptHash", true)),
            )
        });
        assert_eq!(hash, drawn, "{lowering:?}");
        assert_eq!(answer, undisturbed(lowering), "{lowering:?}");
    }
}

/// The stress modes that move objects -- `MOVE_OBJECTS`, `COLLECT_HEAP` and
/// `COLLECT_NURSERY`, each turned on here whatever the environment says --
/// leave a checked evaluation's safepoints out, since no collection runs there:
/// the hovers answer as they do without the modes, and `MOVE_OBJECTS`'s
/// schedule counts as many safepoints as in a twin run whose stop evaluates
/// nothing, at least one.
#[cfg(debug_assertions)]
// spec: vm.activation.evaluation-checked
#[test]
fn the_moving_stress_modes_leave_a_checked_evaluation_alone() {
    for lowering in LOWERINGS {
        let stressed_run = |hover: bool| {
            let (mut interpreter, instance) = hovers_instance(lowering);
            interpreter.set_stress(StressMode::MoveObjects, true);
            interpreter.set_stress(StressMode::CollectHeap, true);
            interpreter.set_stress(StressMode::CollectNursery, true);
            let (answers, answer) =
                to_the_hovers_stop(&mut interpreter, &instance, move |remote| {
                    hover.then(|| {
                        (
                            label(evaluate(remote, "self described", true)),
                            label(evaluate(
                                remote,
                                "| t | t:: 0. 1 to: 3 do: [:each | t:: t + each]. t",
                                true,
                            )),
                        )
                    })
                });
            (answers, answer, interpreter.stress_safepoints())
        };
        let (answers, answer, safepoints) = stressed_run(true);
        let (_, twin_answer, twin_safepoints) = stressed_run(false);
        let (text, own) = answers.expect("the hovers evaluated");
        assert_eq!(text, "the String \"123\"", "{lowering:?}");
        assert_eq!(own, "6", "{lowering:?}");
        assert_eq!(answer, twin_answer, "{lowering:?}");
        assert_eq!(
            safepoints, twin_safepoints,
            "{lowering:?}: the hovers' safepoints are left out"
        );
        assert!(safepoints > 0, "{lowering:?}: the modes ran");
    }
}

/// A hover whose small allocations reach eden's threshold is refused at
/// the safepoint that would scavenge, before the scavenge: a scavenge
/// copies the hover's own objects into a survivor space, below its marks,
/// and promotes a program object old enough into the old space, above
/// them, where `made_since` would take it for the hover's. With a small
/// threshold, the program's own allocations before the stop scavenge
/// often enough that `array` has aged in the survivor spaces; the hover
/// then writes it after allocating past the threshold, and is refused for
/// the scavenge, not let through and not refused for the write, `array`
/// unchanged. A later hover at the stop answers: the scavenge was served
/// before it took its marks.
#[cfg(debug_assertions)]
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_needing_a_scavenge_is_refused() {
    let hover = "| own | own:: Array new: 1.         1 to: 400 do: [:each | Array new: 1000].         array at: 1 put: 0. own at: 1 put: 0. 7";
    for lowering in LOWERINGS {
        let (mut interpreter, instance) = {
            let module = ns_syntax::parse(HOVERS).expect("parse");
            let resolved = ns_runtime::resolve(
                module,
                HOVERS.into(),
                ns_runtime::SourceOrigin::File("hovers.ns".into()),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(lowering);
            interpreter.set_scavenge_threshold(64 * 1024);
            let class = interpreter.load_module(&resolved);
            let platform = interpreter.platform();
            let instance = expect_ok(
                interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
                "usingPlatform:",
            );
            (interpreter, instance)
        };
        let ((refused, element), _) =
            to_the_hovers_stop(&mut interpreter, &instance, move |remote| {
                (
                    refusal(evaluate(remote, hover, true)),
                    label(evaluate(remote, "array at: 1", true)),
                )
            });
        assert_eq!(
            refused,
            format!("{SIDE_EFFECT}it allocates too much"),
            "{lowering:?}"
        );
        assert_eq!(
            element, "nil",
            "{lowering:?}: no program object was written"
        );
    }
}

/// An instance of `source`'s module class, named `name`, under
/// `lowering`, handed the platform, its interpreter's scavenge threshold
/// set to `threshold` when one is given.
fn module_instance(
    source: &'static str,
    name: &str,
    lowering: Lowering,
    threshold: Option<usize>,
) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        source.into(),
        ns_runtime::SourceOrigin::File(format!("{name}.ns").into()),
    )
    .expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    #[cfg(debug_assertions)]
    if let Some(bytes) = threshold {
        interpreter.set_scavenge_threshold(bytes);
    }
    #[cfg(not(debug_assertions))]
    let _ = threshold;
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let instance = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    (interpreter, instance)
}

/// Runs `stopping` on `instance`, an instance of the module `module`
/// whose text is `source`, stopped at the line holding `stop_at`; has
/// `agent` serve the stop and answers what it answered and the small
/// integer the run answered.
fn at_a_module_stop<T: Send + 'static>(
    interpreter: &mut Interpreter,
    instance: &Root,
    stop: &Stop<'_>,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
) -> (T, i64) {
    let (answer, _, result) = served_at_a_stop_in(interpreter, instance, stop, agent, true);
    let result = expect_ok(result, stop.selector);
    (answer, small_integer(interpreter, &result))
}

/// A module whose stop is followed by the program's first request for
/// the reified mixin of `Inner`, through a class mirror it holds, and of
/// the identity hashes of that mixin and of `fresh`: the run answers the
/// mixin's hash less `fresh`'s. The mixin of `Other` it reified before,
/// so that the mirrors' module made its classes.
const MIRRORED: &str = indoc! {"
    class Mirrored usingPlatform: platform = Object new (
      |
        mirrors = platform mirrors.
        public classMirror = mirrors ClassMirror reflecting: Inner.
        other = (mirrors ClassMirror reflecting: Other) mixin.
        public fresh = Object new.
      |
    ) (
      class Inner = Object new () ()
      class Other = Object new () ()
      public stopping = (
        | x ::= 1. |
        x:: x + 1.
        ^classMirror mixin hash - fresh hash
      )
    ) : ()
"};

/// The stop in `MIRRORED`'s `stopping`.
const MIRRORED_STOP: Stop<'static> = Stop {
    module: "Mirrored",
    source: MIRRORED,
    selector: "stopping",
    stop_at: "x:: x + 1.",
};

/// A mixin reified first by a hover is made by the hover, yet the heap's
/// table of reified mixins keeps it and hands the program that same object
/// when it asks for the mixin later: drawing its identity hash in the
/// hover that reified it is refused, as for an object the program made, and the program
/// draws, once the stop goes on, the hashes it draws without the hover.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_drawing_the_hash_of_a_mixin_it_reified_is_refused() {
    for lowering in LOWERINGS {
        let undisturbed = {
            let (mut interpreter, instance) = module_instance(MIRRORED, "mirrored", lowering, None);
            at_a_module_stop(&mut interpreter, &instance, &MIRRORED_STOP, |_| ()).1
        };
        let (mut interpreter, instance) = module_instance(MIRRORED, "mirrored", lowering, None);
        let (refused, answer) =
            at_a_module_stop(&mut interpreter, &instance, &MIRRORED_STOP, |remote| {
                refusal(evaluate(remote, "classMirror mixin hash", true))
            });
        assert_eq!(
            refused,
            format!(
                "{SIDE_EFFECT}`hash` draws an identity hash for an object the program gets again"
            ),
            "{lowering:?}"
        );
        assert_eq!(answer, undisturbed, "{lowering:?}");
        assert_eq!(undisturbed, -1, "{lowering:?}: the mixin draws first");
    }
}

/// A module whose stop stands inside a simultaneous slot clause of its
/// method, after `first`'s future was made and before the clause's end
/// resolves it; `first`'s computation counts its runs in `runs`. Its
/// nested `Pair`, which the program made already, initializes two slots
/// simultaneously.
const FUTURES: &str = indoc! {"
    class Futures usingPlatform: platform = Object new (
      |
        public runs ::= 0.
        made = Pair new.
      |
    ) (
      class Pair = Object new (
        ||
          public first = second + 1.
          public second = 41.
        ||
      ) ()
      public counting = (
        runs:: runs + 1.
        ^41
      )
      public stopping = (
        ||
          first = self counting.
          second = 1.
        ||
        ^first + (runs * 100)
      )
    ) : ()
"};

/// The stop in `FUTURES`'s `stopping`, inside its simultaneous clause.
const FUTURES_STOP: Stop<'static> = Stop {
    module: "Futures",
    source: FUTURES,
    selector: "stopping",
    stop_at: "second = 1.",
};

/// A hover that makes an instance of `Pair` forces the instance's own
/// futures, which it made: it answers. A hover that forces the program's
/// `first`, a future not resolved yet, is refused at the first write of
/// the future's `resolve`, its state, before the computation ran, and the future stays unresolved:
/// `runs` stays 0, and the program forces it once itself.
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_forces_its_own_futures_and_never_the_programs() {
    for lowering in LOWERINGS {
        let (mut interpreter, instance) = module_instance(FUTURES, "futures", lowering, None);
        let ((own, refused, runs), answer) =
            at_a_module_stop(&mut interpreter, &instance, &FUTURES_STOP, |remote| {
                let answers = (
                    label(evaluate(remote, "Pair new first", true)),
                    refusal(evaluate(remote, "first + 1", true)),
                    label(evaluate(remote, "runs", true)),
                );
                // The clause's end, which resolves `second` again, stands
                // on the same line: cleared, so that the run stops once.
                remote.send(Command::SetBreakpoints {
                    module: ModuleName::named("Futures"),
                    breakpoints: Vec::new(),
                });
                assert!(matches!(next(remote), Event::Breakpoints { .. }));
                answers
            });
        assert_eq!(own, "42", "{lowering:?}");
        assert_eq!(
            refused,
            format!("{SIDE_EFFECT}`state:` writes an object made before it"),
            "{lowering:?}"
        );
        assert_eq!(runs, "0", "{lowering:?}: the computation never ran");
        assert_eq!(
            answer, 141,
            "{lowering:?}: the program resolved its future once"
        );
    }
}

/// An unhandled error ends a hover, and an `ensure:` block the end runs
/// writes an object the program made: the hover answers the refusal of
/// that write alone, as a refused write ends any evaluation, never the
/// error mixed with it.
// spec: vm.activation.evaluation-checked
#[test]
fn a_refusal_in_an_ensure_block_after_an_unhandled_error_answers_alone() {
    for lowering in LOWERINGS {
        let (refused, element) = at_the_writes_stop(lowering, |remote| {
            (
                refusal(evaluate(
                    remote,
                    "[kernel Error new signal: 'boom'] ensure: [array at: 1 put: 0]",
                    true,
                )),
                label(evaluate(remote, "array at: 1", true)),
            )
        });
        assert_eq!(
            refused,
            format!("{SIDE_EFFECT}`at:put:` writes an object made before it"),
            "{lowering:?}"
        );
        assert_eq!(element, "nil", "{lowering:?}");
    }
}

/// A hover whose `Array`s fill a little more than half of eden's
/// threshold, made small here: begun where the program's or an earlier
/// hover's allocations fill the rest, it reaches the threshold, and the
/// scavenge it asks for refuses it -- the run changed nothing -- so it is
/// run again once that scavenge was served, from an empty eden, and
/// answers. The second of two such hovers in a row always begins so, the
/// first's allocations in eden. The rest of the threshold is the room the
/// hover's other allocations take: under the stress mode `SUSPEND_FRAMES`, the
/// `Array` with the registers of every activation it suspends at the
/// safepoints its schedule picks, made anew at each suspension, and the
/// frame objects. They follow how often the loop turns, not how large its
/// `Array`s are, so that few turns with large ones leave them the room: a
/// quarter of the `Array`s' bytes under the reference lowering.
#[cfg(debug_assertions)]
// spec: vm.activation.evaluation-checked
#[test]
fn a_hover_refused_for_a_scavenge_is_run_again_once() {
    let hover = "| sum | sum:: 0. 1 to: 36 do: [:each | sum:: sum + (Array new: 500) size]. sum";
    for lowering in LOWERINGS {
        let (mut interpreter, instance) =
            module_instance(HOVERS, "hovers", lowering, Some(256 * 1024));
        let ((first, second), _) = to_the_hovers_stop(&mut interpreter, &instance, move |remote| {
            (evaluate(remote, hover, true), evaluate(remote, hover, true))
        });
        for answered in [first, second] {
            assert!(
                matches!(&answered, Evaluation::Value(value) if value.label == "18000"),
                "{lowering:?}: the hover answers, not {answered:?}"
            );
        }
    }
}
