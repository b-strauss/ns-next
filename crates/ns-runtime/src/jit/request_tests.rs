//! What a debugger asks for while compiled frames run
//! (`docs/design/execution.md`, "Standing optimized frames"): a request that
//! stops nothing is served with the frames standing, and a stop finds the
//! interpreter's.

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use crate::debugger::{
    Command, DebugControl, Evaluation, Event, LineBreakpoint, ModuleName, StopReason,
};
use crate::interpreter::Mutator;
use crate::{JitStatistics, Lowering, Root, StressMode, Symbol};
use indoc::indoc;

use super::Tier;
use super::leaving::AtSafepoint;
use super::standing_tests::{Subject, a_stress_mode_is_on, expect_ok};
use super::unattended::leave_unattended;

/// `outer:` calls `inner:`, too heavy to inline, whose loop inlines `twice:`
/// and notes each turn it ends, and calls `twice:` itself afterwards.
const A_LOOP_BELOW_A_CALLER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | public turns = Array new: 1. |
    ) (
      twice: value = (
        | doubled |
        doubled:: value + value.
        ^doubled
      )

      weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      inner: count = (
        | index ::= 0. sum ::= 0. |
        self weigh: count.
        self weigh: count.
        self weigh: count.
        [index < count] whileTrue: [
          sum:: sum + (self twice: index).
          Array new: 300.
          index:: index + 1.
          turns at: 1 put: index.
        ].
        self weigh: ((count max: 1) max: (count max: 2)).
        self weigh: ((count max: 3) max: (count max: 4)).
        ^sum
      )

      outer: count = (
        | sum |
        sum:: self inner: count.
        ^sum + (self twice: count)
      )

      public run: count = (^self outer: count)
    ) : ()
"};

/// The same with a block the loop sends and no code makes, so that the copy has
/// no loop's head a frame may enter at: the frame would bring the block.
fn with_an_unmade_block() -> String {
    let mut source = A_LOOP_BELOW_A_CALLER.to_owned();
    for (plain, with_a_block) in [
        (
            "| index ::= 0. sum ::= 0. |",
            "| index ::= 0. sum ::= 0. step = 2. double | double:: [:value | value * step].",
        ),
        ("(self twice: index)", "(double value: index)"),
        ("    self weigh: count.\n", ""),
    ] {
        assert!(source.contains(plain));
        source = source.replace(plain, with_a_block);
    }
    source
}

fn answer_for(count: i64) -> i64 {
    count * (count - 1) + 2 * count
}

/// How long a body waits before it runs out, in the measured run.
const BUDGET: i64 = 20_000;

/// How long a test waits for an event.
const PATIENCE: Duration = Duration::from_secs(60);

thread_local! {
    /// The debugger's half a hook commands the interpreter through.
    static CONTROL: RefCell<Option<DebugControl>> = const { RefCell::new(None) };
    /// The program's `turns`.
    static TURNS: RefCell<Option<Root>> = const { RefCell::new(None) };
    /// How many turns had ended as the hook ran.
    static ENDED: Cell<i64> = const { Cell::new(0) };
}

fn ask(mutator: &mut Mutator<'_>, commands: impl IntoIterator<Item = Command>, pauses: bool) {
    let ended = TURNS.with_borrow(|turns| {
        let turns = mutator.fetch(turns.as_ref().expect("the program's turns"));
        let turns = turns.as_object().expect("an Array");
        let last = mutator.heap.array_element(turns, 0);
        last.expect("an element").as_small_integer()
    });
    ENDED.set(ended.expect("a count"));
    CONTROL.with_borrow(|control| {
        let control = control.as_ref().expect("a debugger is attached");
        for command in commands {
            control.send(command);
        }
        if pauses {
            control.pause();
        }
    });
}

fn breakpoint_in_twice() -> Command {
    let offset = A_LOOP_BELOW_A_CALLER
        .find("doubled:: value")
        .expect("the statement");
    Command::SetBreakpoints {
        module: ModuleName::named("Subject"),
        breakpoints: vec![LineBreakpoint::at_offset(
            u32::try_from(offset).expect("a small source"),
        )],
    }
}

/// A stop's reason, with the names of the frames there and the variables of
/// the innermost that is `inner:`'s.
type Stop = (StopReason, Vec<String>, Vec<(String, String)>);

/// What the debugger heard of a run.
struct Heard {
    /// How many turns of the loop had ended when it asked.
    ended: i64,
    stops: Vec<Stop>,
    /// How many times a request was answered to be served.
    set: usize,
    /// What the JIT had done before the run, and after it.
    before: JitStatistics,
    after: JitStatistics,
    /// The installations of the copies of `inner:` and `outer:` that something
    /// may still enter.
    entrant: Vec<u64>,
}

/// Runs the program with a debugger attached, every body it runs optimized,
/// `hook` at the first safepoint its frames stand through and nothing at any
/// after it.
fn heard(source: &str, lowering: Lowering, count: i64, hook: AtSafepoint) -> (Heard, Vec<u64>) {
    let mut subject = Subject::new(source, lowering, true);
    let (control, events) = subject.interpreter.attach_debugger().into_parts();
    // The agent serves only the run below: an error before it, or in it, is to
    // fail the test and not to stop where nobody answers.
    leave_unattended(|command| control.send(command));
    subject.warm("run:", 20, answer_for(20));
    let turns = expect_ok(
        subject
            .interpreter
            .send(&subject.instance, Symbol::intern("turns"), &[]),
        "turns",
    );
    TURNS.set(Some(turns));
    CONTROL.set(Some(control.clone()));
    let before_the_run = entrant(&mut subject);
    // From here on a body waits a budget, as in a plain run.
    subject
        .interpreter
        .set_stress(StressMode::OptimizeEarly, false);
    subject.interpreter.set_optimization_budget(BUDGET);
    subject.interpreter.set_scavenge_threshold(256 * 1024);
    subject
        .interpreter
        .enter(|mutator| mutator.jit.at_standing_safepoints = [hook].into_iter().collect());
    let agent = std::thread::spawn(move || {
        let mut stops = Vec::new();
        let mut set = 0;
        while let Some(event) = events.next_event(PATIENCE) {
            match event {
                Event::Breakpoints { .. } | Event::StepFiltersSet => set += 1,
                Event::Stopped { reason, .. } => {
                    stops.push((reason, Vec::new(), Vec::new()));
                    control.send(Command::WHOLE_STACK);
                }
                Event::StackTrace { frames: trace, .. } => {
                    let (_, names, _) = stops.last_mut().expect("a stop");
                    *names = trace.iter().map(|frame| frame.name.clone()).collect();
                    let inner = names.iter().position(|name| name.contains("inner:"));
                    control.send(Command::Variables {
                        frame: inner.unwrap_or(0),
                    });
                }
                Event::Variables(variables) => {
                    let (_, _, held) = stops.last_mut().expect("a stop");
                    *held = variables
                        .iter()
                        .filter_map(|variable| {
                            let shown = variable.value.shown()?;
                            Some((variable.name.clone(), shown.label.clone()))
                        })
                        .collect();
                    control.send(Command::Continue);
                }
                _ => {}
            }
        }
        (stops, set)
    });
    let ran = subject.send("run:", count);
    assert_eq!(ran.answer, answer_for(count));
    let after_the_run = entrant(&mut subject);
    CONTROL.set(None);
    TURNS.set(None);
    drop(subject);
    let (stops, set) = agent.join().expect("the agent ends");
    let heard = Heard {
        ended: ENDED.get(),
        stops,
        set,
        before: ran.before,
        after: ran.after,
        entrant: after_the_run,
    };
    (heard, before_the_run)
}

/// The installations of the entrant copies of `inner:` and `outer:`.
fn entrant(subject: &mut Subject) -> Vec<u64> {
    let codes = [subject.code("inner:"), subject.code("outer:")];
    subject.interpreter.enter(|mutator| {
        (mutator.jit.bodies.iter())
            .filter(|body| body.is_entrant() && body.tier == Tier::Optimized)
            .filter(|body| {
                let id = (body.code.upgrade()).and_then(|code| mutator.heap.minted_code_id(&code));
                id.is_some_and(|id| codes.contains(&id))
            })
            .map(|body| body.installation)
            .collect()
    })
}

fn set_a_breakpoint(mutator: &mut Mutator<'_>) {
    ask(mutator, [breakpoint_in_twice()], false);
}

fn set_step_filters(mutator: &mut Mutator<'_>) {
    let filters = Command::SetStepFilters {
        shipped: true,
        classes: Vec::new(),
    };
    ask(mutator, [filters], false);
}

fn pause(mutator: &mut Mutator<'_>) {
    ask(mutator, [], true);
}

fn set_a_breakpoint_and_pause(mutator: &mut Mutator<'_>) {
    ask(mutator, [breakpoint_in_twice()], true);
}

crate::for_each_lowering! {
    /// A request that changes nothing any frame runs costs none its code: the
    /// run leaves machine code nowhere, and the copies are the ones there were.
    // spec: vm.machine.standing-frames
    fn a_request_that_stops_nothing_leaves_every_frame_in_its_code(lowering) {
        for hook in [AtSafepoint::Look(set_step_filters), AtSafepoint::Ask(set_step_filters)] {
            let (heard, before) = heard(A_LOOP_BELOW_A_CALLER, lowering, 600, hook);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert_eq!((heard.set, heard.stops.len()), (1, 0));
            assert!(heard.after.stands > heard.before.stands + 1);
            assert_eq!(heard.after.exits, heard.before.exits);
            assert_eq!(heard.entrant, before);
        }
    }
}

crate::for_each_lowering! {
    /// A breakpoint set while the frames run is set with them standing, for
    /// no other reason than that one was asked for: the copy of the loop and
    /// that of its caller, which both inlined the body, are given up, so that
    /// the loop's very next pass stops at the patched statement and every one
    /// after it, and so does the caller once it is returned to.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    // spec: vm.compiler.patched-slot-runs-original-once
    fn a_breakpoint_set_under_standing_frames_stops_the_next_pass(lowering) {
        // Asked for once the safepoint is served, it waits for the next poll,
        // a pass later.
        for (hook, passes) in [
            (AtSafepoint::Look(set_a_breakpoint), 0),
            (AtSafepoint::Ask(set_a_breakpoint), 1),
        ] {
            let (heard, before) = heard(A_LOOP_BELOW_A_CALLER, lowering, 600, hook);
            // Under the reference lowering no frame stands to have the hook run.
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert_eq!(before.len(), 2, "both were optimized");
            assert_eq!(heard.set, 1);
            let ended = heard.ended + passes;
            assert!(ended > 0 && ended < 600, "{ended}");
            // One for each turn left and one in the caller.
            assert_eq!(heard.stops.len() as i64, 600 - ended + 1);
            let (reason, names, variables) = &heard.stops[0];
            assert!(matches!(reason, StopReason::Breakpoint { .. }), "{reason:?}");
            assert!(names[0].ends_with("twice:"), "{names:?}");
            let index = variables.iter().find(|(name, _)| name == "index");
            assert_eq!(index.map(|(_, label)| label.clone()), Some(ended.to_string()));
            assert!(before.iter().all(|copy| !heard.entrant.contains(copy)), "{before:?}");
        }
    }
}

crate::for_each_lowering! {
    /// A pause asked for with a breakpoint, whether both are there at a poll
    /// or come while the safepoint is served, stops at that loop's head with
    /// every frame the interpreter's: the trace names them and each variable
    /// has its value.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.observers-after-exit
    fn a_stop_asked_for_with_a_breakpoint_finds_the_interpreters_frames(lowering) {
        for hook in [
            AtSafepoint::Ask(set_a_breakpoint_and_pause),
            AtSafepoint::Look(set_a_breakpoint_and_pause),
        ] {
            let (heard, _) = heard(A_LOOP_BELOW_A_CALLER, lowering, 600, hook);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert_eq!(heard.set, 1);
            let (reason, names, variables) = &heard.stops[0];
            assert_eq!(*reason, StopReason::Pause);
            assert!(names[0].ends_with("inner:"), "{names:?}");
            assert!(names[1].ends_with("outer:"), "{names:?}");
            assert!(names[2].ends_with("run:"), "{names:?}");
            let held = |name: &str| {
                let found = variables.iter().find(|(each, _)| each == name);
                found.map(|(_, label)| label.parse::<i64>().expect("a number"))
            };
            assert_eq!(held("index"), Some(heard.ended));
            assert_eq!(held("sum"), Some(heard.ended * (heard.ended - 1)));
            assert_eq!(heard.stops.len() as i64, 1 + 600 - heard.ended + 1);
        }
    }
}

/// A program whose slot an evaluation at its one stop counts up in.
const COUNTED_BY_AN_EVALUATION: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | public count ::= 0. |
    ) (
      public run: value = (^value + 1)
    ) : ()
"};

/// How many turns the evaluation makes that nothing aborts.
const EVALUATED_TURNS: i64 = 200_000;

thread_local! {
    /// Has the agent's thread drop both halves of the debugger, and waits
    /// until it did.
    static DEPARTURE: RefCell<Option<(Sender<()>, Receiver<()>)>> =
        const { RefCell::new(None) };
}

thread_local! {
    /// Whether compiled frames of the evaluation stood through a safepoint.
    static STOOD: Cell<bool> = const { Cell::new(false) };
}

fn note_that_frames_stood(mutator: &mut Mutator<'_>) {
    assert!(mutator.breakpoints.evaluating(), "the evaluation's frames");
    STOOD.set(true);
}

fn abort_the_evaluation(mutator: &mut Mutator<'_>) {
    assert!(mutator.breakpoints.evaluating(), "the evaluation's frames");
    CONTROL.with_borrow(|control| {
        let control = control.as_ref().expect("a debugger is attached");
        control.send(Command::AbortEvaluation);
    });
}

fn have_the_debugger_leave(mutator: &mut Mutator<'_>) {
    assert!(mutator.breakpoints.evaluating(), "the evaluation's frames");
    CONTROL.set(None);
    let (leave, left) = DEPARTURE.take().expect("asked once");
    leave.send(()).expect("the agent waits");
    left.recv_timeout(PATIENCE).expect("the agent left");
}

/// Evaluates a loop at the first statement of a run, `hook` at the first
/// safepoint compiled frames of the evaluation stand through, and answers what
/// the debugger heard of it and how many turns the loop made.
fn evaluated(lowering: Lowering, hook: fn(&mut Mutator<'_>)) -> (Vec<Event>, i64) {
    let mut subject = Subject::new(COUNTED_BY_AN_EVALUATION, lowering, false);
    subject.interpreter.set_scavenge_threshold(256 * 1024);
    let (control, events) = subject.interpreter.attach_debugger().into_parts();
    control.pause();
    CONTROL.set(Some(control.clone()));
    let (leave, asked_to_leave) = channel();
    let (gone, left) = channel();
    DEPARTURE.set(Some((leave, left)));
    subject.interpreter.enter(|mutator| {
        mutator.jit.at_standing_safepoints = [AtSafepoint::Look(hook)].into_iter().collect();
    });
    let agent = std::thread::spawn(move || {
        let stopped = events.next_event(PATIENCE);
        assert!(
            matches!(stopped, Some(Event::Stopped { .. })),
            "{stopped:?}"
        );
        control.send(Command::Evaluate {
            frame: 0,
            expression: format!(
                "[count < {EVALUATED_TURNS}] whileTrue: [count:: count + 1. Array new: 300]"
            ),
            checked: false,
        });
        let mut heard = Vec::new();
        loop {
            // Sent to, or its sender dropped with the run's end.
            if asked_to_leave.try_recv().is_ok() {
                drop((control, events));
                gone.send(()).expect("the hook waits");
                return heard;
            }
            if let Some(event) = events.next_event(Duration::from_millis(1)) {
                let answered = matches!(event, Event::Evaluated(_));
                heard.push(event);
                if answered {
                    control.send(Command::Continue);
                    while !matches!(events.next_event(PATIENCE), Some(Event::Continued) | None) {}
                    leave_unattended(|command| control.send(command));
                    return heard;
                }
            }
        }
    });
    assert_eq!(subject.send("run:", 1).answer, 2);
    let heard = agent.join().expect("the agent ends");
    CONTROL.set(None);
    DEPARTURE.set(None);
    let count = expect_ok(
        (subject.interpreter).send(&subject.instance, Symbol::intern("count"), &[]),
        "count",
    );
    let count = (subject.interpreter).enter(|mutator| mutator.fetch(&count).as_small_integer());
    (heard, count.expect("a count"))
}

crate::for_each_lowering! {
    /// The abort of an evaluation that comes once its compiled frames stand at a
    /// safepoint another request asked for, before the debugger's requests are
    /// read there, ends the evaluation: it is left to the safepoint the frames
    /// then take, which knows of the evaluation, and is not refused as moot.
    // spec: vm.machine.standing-frames
    fn an_abort_that_comes_while_the_evaluation_s_frames_stand_ends_it(lowering) {
        if a_stress_mode_is_on() {
            return;
        }
        let (heard, turns) = evaluated(lowering, abort_the_evaluation);
        if lowering == Lowering::Reference {
            return;
        }
        assert!(
            matches!(heard[..], [Event::AbortTaken, Event::Evaluated(Evaluation::Aborted)]),
            "{heard:?}"
        );
        assert!((1..EVALUATED_TURNS).contains(&turns), "{turns}");
    }
}

crate::for_each_lowering! {
    /// An evaluation whose compiled frames stood through a safepoint and then
    /// return ends at the stop it was asked at: the stop its end asks for is
    /// made before the stopped frame, which has no poll left, runs on.
    // spec: vm.machine.switch-is-safepoint
    fn an_evaluation_whose_frames_stood_answers_at_its_stop(lowering) {
        STOOD.set(false);
        let (heard, turns) = evaluated(lowering, note_that_frames_stood);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(STOOD.get(), "no frame of the evaluation stood");
        }
        assert!(
            matches!(heard[..], [Event::Evaluated(Evaluation::Value(_))]),
            "{heard:?}"
        );
        assert_eq!(turns, EVALUATED_TURNS);
    }
}

crate::for_each_lowering! {
    /// So does the debugger's departure there: the program goes on at once,
    /// and not after an evaluation nobody hears of.
    // spec: vm.machine.standing-frames
    fn a_debugger_that_leaves_while_the_evaluation_s_frames_stand_ends_it(lowering) {
        if a_stress_mode_is_on() {
            return;
        }
        let (heard, turns) = evaluated(lowering, have_the_debugger_leave);
        if lowering == Lowering::Reference {
            return;
        }
        assert!(heard.is_empty(), "{heard:?}");
        assert!((1..EVALUATED_TURNS).contains(&turns), "{turns}");
    }
}

crate::for_each_lowering! {
    /// A loop a debugger pauses once leaves its code for that stop alone: its
    /// next backward jump has it back in its copy, which it leaves no more,
    /// however many turns and scavenges are left. A loop in whose midst its copy
    /// keeps a block unmade has the stop make it, is refused once and goes on in
    /// baseline code, which it leaves no more often than its budget runs out.
    // spec: vm.machine.back-into-optimized-code
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.standing-frames
    fn a_loop_paused_once_leaves_its_code_for_that_stop_alone(lowering) {
        for count in [600, 6_000] {
            let pause = || AtSafepoint::Look(pause);
            let (plain, _) = heard(A_LOOP_BELOW_A_CALLER, lowering, count, pause());
            let (with_a_block, _) = heard(&with_an_unmade_block(), lowering, count, pause());
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert_eq!((plain.stops.len(), with_a_block.stops.len()), (1, 1));
            let since = |heard: &Heard, count: fn(&JitStatistics) -> u64| {
                count(&heard.after) - count(&heard.before)
            };

            assert_eq!(since(&plain, |now| now.exits), 1, "{:?}", plain.after);
            assert_eq!(since(&plain, |now| now.optimized_switches), 1);
            assert_eq!(since(&plain, |now| now.optimization_requests), 0);
            assert!(since(&plain, |now| now.stands) >= count.unsigned_abs() / 120);

            assert_eq!(since(&with_a_block, |now| now.materialized_blocks), 1);
            assert_eq!(since(&with_a_block, |now| now.optimized_switches), 0);
            let tries = since(&with_a_block, |now| now.budget_exits);
            assert_eq!(since(&with_a_block, |now| now.exits), 1 + tries);
            // A turn spends less than two hundred of the budget's instructions.
            assert!(tries <= 1 + count.unsigned_abs() * 200 / BUDGET.unsigned_abs(), "{tries}");
            assert_eq!(since(&with_a_block, |now| now.optimized_switch_refusals), 1 + tries);
        }
    }
}
