//! Programs made from a seed (`support/generated_programs.rs`) run in every
//! way there is and compared with the interpreter alone: what they answer,
//! under both lowerings, and what a debugger of another thread shows of them
//! and does to them. The gate `cargo xtask gates generated` runs many, from a
//! fresh seed; every other run the few seeds held here.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ns_runtime::debugger::{
    ClassName, Evaluation, FrameKind, LineBreakpoint, MethodBreakpoint, ModuleName,
};
use ns_runtime::{
    Command, DebugRemote, Event, FrameDescription, HostResult, HostSignal, Interpreter, Lowering,
    Root, StopReason, StressMode, Symbol, ValueKind,
};

#[path = "support/generated_programs.rs"]
mod generated_programs;
#[path = "support/generated_runs.rs"]
mod generated_runs;
mod support;

use generated_programs::{BLOCKS, CONSTRUCTS, Dice, KEPT, LeftOut, VALUES, program};
use generated_runs::{Passed, Seeds, check_each};

/// The seeds of the programs every run of the suite takes: which are run, and
/// nothing else, decides what is covered.
const SEEDS: std::ops::Range<u64> = 9..13;

/// How long an agent waits for an event before it fails: long enough for a
/// debug build whose every thread runs a program.
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);

/// How a program is run.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RunBy {
    Interpreter,
    Baseline,
    Optimized,
}

/// The modes a program is run under beside its own: those one interpreter
/// switches. `EXIT_LOOPS` and `WIDEN_INSTRUCTIONS` are a process's, and the
/// stress runs have the seeds held here under both.
const MODES: &[StressMode] = if cfg!(debug_assertions) {
    &[
        StressMode::MoveObjects,
        StressMode::CollectHeap,
        StressMode::CollectNursery,
        StressMode::LeaveCallers,
        StressMode::CompactCode,
        StressMode::SuspendFrames,
        StressMode::DiscardOptimized,
        StressMode::ForceDeopts,
        StressMode::InterpretCallees,
        StressMode::ReenterLoops,
        StressMode::ClearCaches,
        StressMode::VerifyCaches,
        StressMode::PatchStatements,
    ]
} else {
    // The others are a debug build's.
    &[
        StressMode::DiscardOptimized,
        StressMode::ForceDeopts,
        StressMode::ReenterLoops,
    ]
};

/// The modes that stop a program as a debugger does, which one that is
/// debugged already has no use for.
const STOPPING_MODES: &[StressMode] = if cfg!(debug_assertions) {
    &[StressMode::PauseDebugger, StressMode::StepDebugger]
} else {
    &[]
};

/// One to three of `modes`, as the dice of `seed` say.
fn drawn_modes(seed: u64, modes: &[StressMode]) -> Vec<StressMode> {
    let mut dice = Dice::new(seed ^ 0x5EED);
    let mut drawn = Vec::new();
    for _ in 0..=dice.roll(3) {
        let mode = modes[dice.roll(modes.len())];
        if !drawn.contains(&mode) {
            drawn.push(mode);
        }
    }
    drawn
}

/// The module class of `source`, loaded.
fn module_class(interpreter: &mut Interpreter, source: &str) -> Root {
    let module = ns_syntax::parse(source).expect("a generated program parses");
    let origin = ns_runtime::SourceOrigin::File("generated.ns".into());
    let resolved =
        ns_runtime::resolve(module, source.into(), origin).expect("a generated program resolves");
    interpreter.load_module(&resolved)
}

/// An interpreter for `source` run by `run_by`, and an instance of its class.
fn loaded(source: &str, lowering: Lowering, run_by: RunBy) -> (Interpreter, Root) {
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    let class = module_class(&mut interpreter, source);
    interpreter.set_optimization_budget(i64::MAX);
    interpreter.set_jit_enabled(run_by != RunBy::Interpreter);
    if run_by != RunBy::Interpreter {
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::OptimizeEarly, run_by == RunBy::Optimized);
    }
    let platform = interpreter.platform();
    let instance =
        answer_of(interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]));
    let values = module_class(&mut interpreter, VALUES);
    let values = answer_of(interpreter.instantiate(&values, &[]));
    answer_of(interpreter.send(&instance, Symbol::intern("values:"), &[values]));
    (interpreter, instance)
}

/// What a send that fails in no program answered.
fn answer_of(result: HostResult) -> Root {
    result.unwrap_or_else(|_| panic!("a generated program is made ready"))
}

fn sent(interpreter: &mut Interpreter, instance: &Root, selector: &str) -> HostResult {
    interpreter.send(instance, Symbol::intern(selector), &[])
}

/// What a run came to, an error among them.
fn came_of(interpreter: &mut Interpreter, result: HostResult) -> String {
    match result {
        Ok(root) => interpreter.enter(|mutator| {
            let value = mutator.fetch(&root);
            match value.kind() {
                ValueKind::SmallInteger(number) => number.to_string(),
                _ => mutator.heap().describe(value),
            }
        }),
        Err(HostSignal::Error(error)) => format!("error: {}", error.message),
        Err(HostSignal::Return) => "a return escaped".to_owned(),
    }
}

/// What a variable that holds a future shows until a full collection puts the
/// value it resolved to in its place, which one stress mode does where the
/// interpreter's own run does not (`r[vm.heap.resolved-future-replaced-in-fields]`).
const A_FUTURE: &str = r#""an instance of FutureImplementation""#;

/// Whether the two lines say the same, a future in `expected` standing for the
/// one value that `got` may show there.
fn alike(got: &str, expected: &str) -> bool {
    let mut pieces = expected.split(A_FUTURE);
    let Some(mut got) = pieces.next().and_then(|first| got.strip_prefix(first)) else {
        return false;
    };
    for piece in pieces {
        let shown = (got.strip_prefix('"')).and_then(|shown| shown.split_once('"'));
        match shown.and_then(|(_, after)| after.strip_prefix(piece)) {
            Some(after) => got = after,
            None => return false,
        }
    }
    got.is_empty()
}

/// Where `got` first says something else than `expected`.
fn compared(context: &str, got: &[String], expected: &[String]) -> Result<(), String> {
    let differs = (got.iter().zip(expected)).position(|(got, expected)| !alike(got, expected));
    if differs.is_none() && got.len() == expected.len() {
        return Ok(());
    }
    let place = differs.unwrap_or(got.len().min(expected.len()));
    // What led there, the last of it: a stop, its frames and the command given.
    let before = expected[place.saturating_sub(6)..place].join("\n           ");
    Err(format!(
        "{context}, line {place}\n  after    {before}\n  got      {:?}\n  expected {:?}",
        got.get(place),
        expected.get(place)
    ))
}

/// A future matches the one value it resolved to, and nothing else differs.
#[test]
fn a_line_is_alike_but_for_a_resolved_future() {
    let expected = format!("[(\"a\", {A_FUTURE}), (\"b\", \"2\")]");
    for (got, is_alike) in [
        (expected.as_str(), true),
        (r#"[("a", "11"), ("b", "2")]"#, true),
        (r#"[("a", "11"), ("b", "3")]"#, false),
        (r#"[("a", "11"), ("b", "2")"#, false),
        (r#"[("a", 11), ("b", "2")]"#, false),
    ] {
        assert_eq!(alike(got, &expected), is_alike, "{got}");
    }
    assert!(!alike(&expected, r#"[("a", "11"), ("b", "2")]"#));
}

/// What the program answers before it is warm, when it is, twice, and how
/// often each construct was run.
fn answers(
    source: &str,
    lowering: Lowering,
    run_by: RunBy,
    modes: &[StressMode],
) -> (Vec<String>, Vec<u64>) {
    let (mut interpreter, instance) = loaded(source, lowering, run_by);
    for mode in modes {
        interpreter.set_stress(*mode, true);
    }
    let mut lines = Vec::new();
    for selector in ["run", "warm", "run", "run"] {
        let result = sent(&mut interpreter, &instance, selector);
        lines.push(came_of(&mut interpreter, result));
    }
    let mut counts = Vec::new();
    for index in 1..=CONSTRUCTS.len() {
        let index = i64::try_from(index).expect("small");
        let index = interpreter.stash(ns_runtime::Value::small_integer(index));
        let result = interpreter.send(&instance, Symbol::intern("count:"), &[index]);
        let count = came_of(&mut interpreter, result);
        counts.push(count.parse().unwrap_or(0));
        lines.push(count);
    }
    (lines, counts)
}

/// Each program answers the same, and runs each construct as often, by the
/// interpreter, in baseline and in optimized code, and under one to three
/// stress modes, whichever lowering compiled it.
#[test]
fn a_generated_program_answers_alike_however_it_runs() {
    let every_mode = [MODES, STOPPING_MODES].concat();
    check_each(
        "a_generated_program_answers_alike_however_it_runs",
        &Seeds::chosen_or(SEEDS),
        |seed, left_out| {
            let source = program(seed, left_out).source;
            let modes = drawn_modes(seed, &every_mode);
            let (expected, constructs) =
                answers(&source, Lowering::Optimized, RunBy::Interpreter, &[]);
            for (lowering, run_by, modes) in [
                (Lowering::Optimized, RunBy::Baseline, &[][..]),
                (Lowering::Optimized, RunBy::Optimized, &[]),
                (Lowering::Optimized, RunBy::Optimized, &modes),
                (Lowering::Optimized, RunBy::Interpreter, &modes),
                (Lowering::Reference, RunBy::Interpreter, &[]),
                (Lowering::Reference, RunBy::Baseline, &[]),
                (Lowering::Reference, RunBy::Optimized, &[]),
                (Lowering::Reference, RunBy::Optimized, &modes),
            ] {
                let context = format!("{lowering:?}, {run_by:?}, {modes:?}");
                let ran = AssertUnwindSafe(|| answers(&source, lowering, run_by, modes));
                let (got, _) = panicking_in(&context, ran);
                compared(&context, &got, &expected)?;
            }
            Ok(Passed {
                constructs,
                ..Passed::default()
            })
        },
    );
}

/// What `run` answers; a panic of its goes on with `context` in its message.
fn panicking_in<T>(context: &str, run: impl FnOnce() -> T + panic::UnwindSafe) -> T {
    panic::catch_unwind(run).unwrap_or_else(|panicked| {
        let text = (panicked.downcast_ref::<String>().cloned())
            .or_else(|| panicked.downcast_ref::<&str>().map(ToString::to_string))
            .unwrap_or_default();
        panic::resume_unwind(Box::new(format!("{context}: panicked: {text}")))
    })
}

thread_local! {
    /// On the agent's thread of `debugged_by`, set once the run it serves
    /// ended: no event says so.
    static RUN_FINISHED: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

fn run_finished() -> bool {
    RUN_FINISHED.with_borrow(|flag| {
        let flag = flag.as_ref().expect("only an agent asks");
        flag.load(Ordering::SeqCst)
    })
}

/// Runs what `run` runs while `agent` serves `remote` from another thread. The
/// agent's thread goes on continuing every stop once `agent` returned, and
/// terminates the run if it panicked.
fn debugged_by<T: Send + 'static>(
    remote: DebugRemote,
    agent: impl FnOnce(&DebugRemote) -> T + Send + 'static,
    run: impl FnOnce() -> HostResult,
) -> (T, HostResult) {
    let finished = Arc::new(AtomicBool::new(false));
    let thread = {
        let finished = Arc::clone(&finished);
        thread::spawn(move || {
            RUN_FINISHED.set(Some(Arc::clone(&finished)));
            let answer = panic::catch_unwind(AssertUnwindSafe(|| agent(&remote)));
            if answer.is_err() {
                remote.send(Command::Terminate);
            }
            while !finished.load(Ordering::SeqCst) {
                if let Some(Event::Stopped { .. }) = remote.next_event(Duration::from_millis(10)) {
                    remote.send(Command::Continue);
                }
            }
            // Held until the run ended, which would take its end for a detach.
            (answer, remote)
        })
    };
    let result = panic::catch_unwind(AssertUnwindSafe(run));
    finished.store(true, Ordering::SeqCst);
    let (answer, _remote) = thread.join().expect("the agent's panic is caught");
    // The run's own panic is what the agent's timeout only follows from.
    let result = result.unwrap_or_else(|failure| panic::resume_unwind(failure));
    (
        answer.unwrap_or_else(|failure| panic::resume_unwind(failure)),
        result,
    )
}

/// What a debugger does beside making a program one of `BLOCKS`, `#` the
/// frame's method: a write, an error, one the evaluation handles, a program's
/// method run above the stop, a name that is not there, a block's non-local
/// return, a write of a `Float`.
const EXPRESSIONS: [&str; 7] = [
    "a# unheardOf",
    "[self once: [:q | Error new signal. q]] on: Error do: [:e | e return: a#]",
    "[self m0: 0] on: Exception do: [:e | e resume: a#]",
    "nowhere:: a#",
    "[:q | ^q + a#] value: 3",
    "a#:: a# + 10. a# + b#",
    "f#:: f# + 0.5. f#",
];

/// How many of `EXPRESSIONS`, the first, write no variable of the frame's:
/// whether a block may hold a copy, so that the write is refused, a lowering
/// decides.
const READING: usize = 5;

/// What a debugger does at a stop, each as likely as its weight.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    MakeBlock,
    Evaluate,
    EvaluateChecked,
    WriteChecked,
    Variables,
    SetVariable,
    Bytecode,
    Abort,
    Install,
    MethodBreakpoints,
    ExceptionBreakpoints,
    NoBreakpoints,
    Step,
    RunToPosition,
    Continue,
    Restart,
    ForceNil,
    ForceValue,
}

const KINDS: [(Kind, usize); 18] = [
    (Kind::MakeBlock, 10),
    (Kind::Evaluate, 6),
    (Kind::EvaluateChecked, 2),
    (Kind::WriteChecked, 1),
    (Kind::Variables, 5),
    (Kind::SetVariable, 2),
    (Kind::Bytecode, 1),
    (Kind::Abort, 1),
    (Kind::Install, 1),
    (Kind::MethodBreakpoints, 1),
    (Kind::ExceptionBreakpoints, 1),
    (Kind::NoBreakpoints, 1),
    (Kind::Step, 18),
    (Kind::RunToPosition, 1),
    (Kind::Continue, 3),
    (Kind::Restart, 2),
    (Kind::ForceNil, 1),
    (Kind::ForceValue, 2),
];

/// The kinds that mean the same whether or not a conditional's block has a
/// frame of its own, as under the reference lowering it has. A restart is none:
/// a block made before it keeps the variables it copied, where the reference
/// lowering's reads them reset (`docs/design/debugger.md`, "Restart frame and
/// force return").
const KINDS_OF_EITHER_LOWERING: [(Kind, usize); 6] = [
    (Kind::MakeBlock, 8),
    (Kind::Evaluate, 6),
    (Kind::Variables, 4),
    (Kind::Continue, 6),
    (Kind::ForceNil, 1),
    (Kind::ForceValue, 2),
];

/// Whether an `ensure:` block of `source` leaves its method by a `^`, and so
/// overtakes a forced return that unwinds past it: the program goes on in the
/// frame the block's method was sent from, which is that of a conditional's
/// block or of its method by whether the block has one, and the debugger's step
/// ends elsewhere. With no frame above it, none is unwound past.
fn overtakes(source: &str) -> bool {
    source.split("ensure: [").skip(1).any(|after| {
        let mut depth = 1;
        let mut block = after.chars().take_while(|letter| {
            match letter {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            depth > 0
        });
        block.any(|letter| letter == '^')
    })
}

/// A debugger that serves a program's stops by the dice, and what it was shown.
struct Agent {
    dice: Dice,
    log: Vec<String>,
    /// The commands not to be given, by number, and the next one's.
    left_out: std::collections::BTreeSet<usize>,
    commands: usize,
    /// Whether it does and logs only what is alike under either lowering.
    is_of_either_lowering: bool,
    /// How likely it steps in, over and out, one of a few ways each program.
    steps: [usize; 3],
    source: Arc<str>,
}

/// The most commands of one round.
const COMMANDS: usize = 40;

fn module() -> ModuleName {
    ModuleName::named("Subject")
}

fn request(remote: &DebugRemote, command: Command) -> Event {
    remote.send(command);
    next_answer(remote)
}

/// The next event but for a report of breakpoints that an install moved.
fn next_answer(remote: &DebugRemote) -> Event {
    loop {
        match remote.next_event(EVENT_TIMEOUT) {
            Some(Event::Breakpoints { .. } | Event::MethodBreakpoints(_)) => {}
            Some(event) => return event,
            None => panic!("the stopped program answers"),
        }
    }
}

fn set_breakpoints(remote: &DebugRemote, offsets: &[u32]) {
    remote.send(Command::SetBreakpoints {
        module: module(),
        breakpoints: (offsets.iter().copied())
            .map(LineBreakpoint::at_offset)
            .collect(),
    });
}

/// The number of the generated method that the frame named `name` runs or was
/// made in.
fn method_of(name: &str) -> Option<&str> {
    let selector = name.rsplit(">>").next()?.strip_prefix('m')?;
    let number = selector.split_once(':')?.0;
    (number.len() == 1 && number.bytes().all(|byte| byte.is_ascii_digit())).then_some(number)
}

/// `text`, which answers a block, with one that answers it put into the
/// program's `slot`th place.
fn stored(text: &str, slot: usize) -> String {
    let start = text.find('[').expect("it answers a block");
    format!(
        "{}made at: {} put: [{}]. 0",
        &text[..start],
        slot + 1,
        &text[start..]
    )
}

/// The variables of the program's that `text` names: a letter and the method's
/// number.
fn names_in<'text>(text: &'text str, method: &str) -> impl Iterator<Item = &'text str> {
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(move |word| {
            let letter = word.strip_suffix(method);
            letter.is_some_and(|letter| {
                letter.len() == 1 && letter.bytes().all(|letter| letter.is_ascii_lowercase())
            })
        })
}

impl Agent {
    /// The variables the frame at index `frame` shows, each with its value.
    fn shown(&self, remote: &DebugRemote, frame: usize) -> Vec<(String, String)> {
        let variables = match request(remote, Command::Variables { frame }) {
            Event::Variables(variables) => variables,
            other => panic!("variables were expected, not {other:?}"),
        };
        (variables.into_iter())
            // A block's own stand in its home's frame where it is inlined.
            .filter(|variable| {
                !self.is_of_either_lowering
                    || variable.name.starts_with(['a', 'b', 'f', 'j', 'o', 'd'])
            })
            .map(|variable| {
                let value = variable.value.shown();
                let label = value
                    .map_or("not available", |value| &value.label)
                    .to_owned();
                (variable.name, label)
            })
            .collect()
    }

    fn evaluated(remote: &DebugRemote, frame: usize, expression: &str, checked: bool) -> String {
        let expression = expression.to_owned();
        match request(
            remote,
            Command::Evaluate {
                frame,
                expression,
                checked,
            },
        ) {
            Event::Evaluated(Evaluation::Value(value)) => value.label,
            Event::Evaluated(Evaluation::Error { description, .. }) => description,
            Event::Refused { reason, .. } => reason,
            other => panic!("an evaluation was expected, not {other:?}"),
        }
    }

    /// Runs a loop without end in the frame at index `frame` and aborts it.
    fn aborted(remote: &DebugRemote, frame: usize) -> String {
        remote.send(Command::Evaluate {
            frame,
            expression: "[true] whileTrue: [self yourself]".to_owned(),
            checked: false,
        });
        thread::sleep(Duration::from_millis(1));
        remote.send(Command::AbortEvaluation);
        let answers = [next_answer(remote), next_answer(remote)];
        format!("{answers:?}")
    }

    /// Waits for a stop and logs it, or answers that the run ended.
    fn stops(&mut self, remote: &DebugRemote) -> bool {
        loop {
            match remote.next_event(Duration::from_millis(5)) {
                Some(Event::Stopped {
                    reason,
                    returned,
                    elsewhere,
                }) => {
                    let reason = match &reason {
                        StopReason::Exception {
                            class_name, caught, ..
                        } => format!("exception {class_name} {caught}"),
                        // The ids of breakpoints an install made anew differ
                        // from nothing that matters.
                        other => (format!("{other:?}").chars())
                            .take_while(char::is_ascii_alphanumeric)
                            .collect(),
                    };
                    let returned = returned.map(|returned| (returned.call, returned.value.label));
                    self.log
                        .push(format!("stopped {reason} {returned:?} {elsewhere}"));
                    return true;
                }
                Some(Event::Refused { reason, .. }) => {
                    self.log.push(format!("refused: {reason}"));
                    return true;
                }
                Some(_) => {}
                None if run_finished() => return false,
                None => {}
            }
        }
    }

    /// The frames of the stop, which it logs, and the indices of those of the
    /// program's generated methods.
    fn frames(&mut self, remote: &DebugRemote) -> (Vec<FrameDescription>, Vec<usize>) {
        let command = Command::StackTrace {
            start: 0,
            count: usize::MAX,
        };
        let (frames, total, shown) = match request(remote, command) {
            Event::StackTrace {
                frames,
                total,
                shown,
                ..
            } => (frames, total, shown),
            other => panic!("a stack trace was expected, not {other:?}"),
        };
        assert_eq!(frames.len(), total);
        let generated: Vec<usize> = (0..total)
            .filter(|index| {
                let frame = &frames[*index];
                method_of(&frame.name).is_some()
                    && (!self.is_of_either_lowering
                        || matches!(frame.kind, FrameKind::Method { .. }))
            })
            .collect();
        let line: Vec<String> = if self.is_of_either_lowering {
            (generated.iter())
                .map(|index| frames[*index].name.clone())
                .collect()
        } else {
            (frames.iter())
                .map(|frame| {
                    let statement = (frame.location.as_ref()).map(|location| location.statement);
                    let hidden = if frame.hidden { "~" } else { "" };
                    let receiver = &frame.receiver.label;
                    format!("{hidden}{} {statement:?} {receiver}", frame.name)
                })
                .collect()
        };
        if self.is_of_either_lowering {
            self.log.push(line.join(" | "));
        } else {
            self.log
                .push(format!("{total} {shown} {}", line.join(" | ")));
        }
        (frames, generated)
    }

    /// The command that sends the program on, if `kind` is one.
    fn moving(&mut self, remote: &DebugRemote, kind: Kind, frame: usize) -> Option<Command> {
        Some(match kind {
            Kind::Step => match self.dice.weighed(self.steps.iter().copied()) {
                0 => Command::StepInto,
                1 => Command::StepOver,
                _ => Command::StepOut,
            },
            Kind::RunToPosition => {
                let places = ["^self note: a1", "answer:: answer", "j0:: j0 + 1"];
                let place = places[self.dice.roll(places.len())];
                let offset = self.source.find(place).unwrap_or(0);
                Command::RunToPosition {
                    module: module(),
                    offset: u32::try_from(offset).expect("small"),
                }
            }
            Kind::Continue => Command::Continue,
            Kind::Restart => Command::RestartFrame { frame },
            Kind::ForceNil => Command::ForceReturn { frame, value: None },
            Kind::ForceValue => {
                let expression = "3".to_owned();
                match request(
                    remote,
                    Command::Evaluate {
                        frame,
                        expression,
                        checked: false,
                    },
                ) {
                    Event::Evaluated(Evaluation::Value(value)) => Command::ForceReturn {
                        frame,
                        value: Some(value.id),
                    },
                    other => {
                        self.log.push(format!("{other:?}"));
                        return None;
                    }
                }
            }
            _ => return None,
        })
    }

    /// Does what `kind` says in the frame at index `frame`, of the generated
    /// method `method`, and answers what was shown for it.
    fn does(&mut self, remote: &DebugRemote, kind: Kind, frame: usize, method: &str) -> String {
        match kind {
            Kind::MakeBlock => {
                let block = if self.is_of_either_lowering {
                    "[self note: a# + (o# at: 1)]"
                } else {
                    BLOCKS[self.dice.roll(BLOCKS.len())]
                };
                let block = block.replace('#', method);
                let slot = self.dice.roll(KEPT);
                let shown = self.shown(remote, frame);
                if names_in(&block, method).all(|name| shown.iter().any(|(shown, _)| shown == name))
                {
                    Agent::evaluated(remote, frame, &stored(&block, slot), false)
                } else {
                    "not made".to_owned()
                }
            }
            Kind::Evaluate => {
                let choices = if self.is_of_either_lowering {
                    READING
                } else {
                    EXPRESSIONS.len()
                };
                let expression = EXPRESSIONS[self.dice.roll(choices)];
                Agent::evaluated(remote, frame, &expression.replace('#', method), false)
            }
            Kind::EvaluateChecked => {
                Agent::evaluated(remote, frame, &format!("a{method} + b{method}"), true)
            }
            Kind::WriteChecked => Agent::evaluated(remote, frame, "made at: 1 put: nil", true),
            Kind::Variables => format!("{:?}", self.shown(remote, frame)),
            Kind::SetVariable => {
                let (letter, expression) =
                    [("a", "11"), ("b", "a# + 1"), ("f", "0.25"), ("k", "nil")][self.dice.roll(4)];
                let command = Command::SetVariable {
                    frame,
                    name: format!("{letter}{method}"),
                    expression: expression.replace('#', method),
                };
                match request(remote, command) {
                    Event::VariableSet(variable) => {
                        format!("{:?}", variable.value.shown().map(|value| &value.label))
                    }
                    Event::Evaluated(Evaluation::Error { description, .. }) => description,
                    Event::Refused { reason, .. } => reason,
                    other => panic!("a variable set was expected, not {other:?}"),
                }
            }
            Kind::Bytecode => match request(remote, Command::FrameCode { frame }) {
                Event::FrameCode { body, bytecode, .. } => format!("{body} {bytecode}"),
                Event::Refused { reason, .. } => reason,
                other => panic!("a frame's code was expected, not {other:?}"),
            },
            Kind::Abort => Agent::aborted(remote, frame),
            Kind::Install => {
                let change = ["self replace", "self relayout"][self.dice.roll(2)];
                Agent::evaluated(remote, frame, change, false)
            }
            Kind::MethodBreakpoints => {
                let condition = (self.dice.roll(3) == 0).then(|| "log >= 0".to_owned());
                let is_set = self.dice.roll(3) > 0;
                let breakpoint = MethodBreakpoint {
                    class: ClassName {
                        module: module(),
                        path: Vec::new(),
                    },
                    class_side: false,
                    selector: "m0:".to_owned(),
                    hit_condition: None,
                    condition,
                    log: None,
                };
                let breakpoints = if is_set { vec![breakpoint] } else { Vec::new() };
                remote.send(Command::SetMethodBreakpoints(breakpoints));
                String::new()
            }
            Kind::ExceptionBreakpoints => {
                let command = Command::SetExceptionBreakpoints {
                    uncaught: true,
                    caught: self.dice.roll(2) == 0,
                    halt: true,
                    classes: Vec::new(),
                };
                format!("{:?}", request(remote, command))
            }
            Kind::NoBreakpoints => {
                set_breakpoints(remote, &[]);
                String::new()
            }
            other => unreachable!("{other:?} moves the program"),
        }
    }

    /// Serves a run's stops with `COMMANDS` commands, each in a frame of its
    /// choice, and then lets it end or ends it.
    fn serve(&mut self, remote: &DebugRemote) {
        if !self.stops(remote) {
            return;
        }
        for _ in 0..COMMANDS {
            let number = self.commands;
            self.commands += 1;
            let kinds: &[(Kind, usize)] = if self.is_of_either_lowering {
                &KINDS_OF_EITHER_LOWERING
            } else {
                &KINDS
            };
            let (kind, _) = kinds[self.dice.weighed(kinds.iter().map(|(_, weight)| *weight))];
            let picked = self.dice.roll(1 << 20);
            if self.left_out.contains(&number) {
                continue;
            }
            let (frames, generated) = self.frames(remote);
            if generated.is_empty() {
                break;
            }
            // A stop is served near its top more often than at its foot.
            let near = if picked.is_multiple_of(2) {
                7
            } else {
                usize::MAX
            };
            let unwinds = matches!(kind, Kind::ForceNil | Kind::ForceValue);
            let position = if unwinds && self.is_of_either_lowering && overtakes(&self.source) {
                0
            } else {
                (picked / 2) % generated.len().min(near)
            };
            let frame = generated[position];
            let method = method_of(&frames[frame].name)
                .expect("it is one")
                .to_owned();
            self.log
                .push(format!("c{number} {kind:?} at {position} in m{method}:"));
            if let Some(command) = self.moving(remote, kind, frame) {
                if kind == Kind::Step {
                    self.log.push(format!("{command:?}"));
                }
                remote.send(command);
                if !self.stops(remote) {
                    return;
                }
            } else if kind != Kind::ForceValue {
                let line = self.does(remote, kind, frame, &method);
                self.log.push(line);
            }
        }
        if self.dice.roll(6) == 0 {
            remote.send(Command::Terminate);
            return;
        }
        set_breakpoints(remote, &[]);
        remote.send(Command::SetMethodBreakpoints(Vec::new()));
        remote.send(Command::SetExceptionBreakpoints {
            uncaught: false,
            caught: false,
            halt: false,
            classes: Vec::new(),
        });
        remote.send(Command::Continue);
    }
}

/// What a debugger was shown of two runs of the program of `seed` and did to
/// them, what each answered, and a third without one; and how often a frame
/// was set apart from its machine code.
fn debugged(
    (seed, left_out): (u64, &LeftOut),
    is_of_either_lowering: bool,
    (lowering, run_by, modes): (Lowering, RunBy, &[StressMode]),
) -> (Vec<String>, u64) {
    let source: Arc<str> = program(seed, left_out).source.into();
    let (mut interpreter, instance) = loaded(&source, lowering, run_by);
    let mut dice = Dice::new(seed ^ 991);
    let steps = [[14, 1, 5], [3, 4, 12], [3, 16, 1], [1, 1, 1]][dice.roll(4)];
    let mut agent = Agent {
        dice,
        log: Vec::new(),
        left_out: left_out.commands.clone(),
        commands: 0,
        is_of_either_lowering,
        steps,
        source: Arc::clone(&source),
    };
    for _ in 0..2 {
        let remote = interpreter.attach_debugger();
        // Nobody serves a stop while the program gets warm, and one of the
        // round before may have left it an object that fails.
        remote.send(Command::SetExceptionBreakpoints {
            uncaught: false,
            caught: false,
            halt: false,
            classes: Vec::new(),
        });
        let result = sent(&mut interpreter, &instance, "warm");
        agent.log.push(came_of(&mut interpreter, result));
        let places = [
            " ^1)",
            " ^1)",
            " ^1)",
            "fuel:: fuel - 1. fuel < 0 ifTrue: [^d]",
            "^self note: a1",
        ];
        let place = places[agent.dice.roll(if is_of_either_lowering {
            3
        } else {
            places.len()
        })];
        // The space before `^1`, or `^` once an install took a line's end from
        // the header.
        let offset = source.find(place).expect("every program has it");
        set_breakpoints(&remote, &[u32::try_from(offset).expect("small")]);
        for mode in modes {
            interpreter.set_stress(*mode, true);
        }
        let serving = move |remote: &DebugRemote| {
            agent.serve(remote);
            agent
        };
        let (served, result) =
            debugged_by(remote, serving, || sent(&mut interpreter, &instance, "run"));
        agent = served;
        agent.log.push(came_of(&mut interpreter, result));
        for mode in modes {
            interpreter.set_stress(*mode, false);
        }
    }
    let result = sent(&mut interpreter, &instance, "run");
    agent.log.push(came_of(&mut interpreter, result));
    (agent.log, interpreter.jit_statistics().frames_set_apart)
}

ns_runtime::for_each_lowering! {
    /// Programs whose frames stand in every kind of call are stopped, and a
    /// debugger reads their frames, evaluates in them -- what writes, fails,
    /// is refused, is checked, is aborted or changes the program's own class
    /// and layout --, steps, restarts a frame, has one return and ends the
    /// run, at random depths: each shows and answers what it does
    /// interpreted, in either tier and under one to three stress modes.
    // spec: vm.activation.registers-apart
    // spec: vm.machine.standing-frames
    // spec: vm.machine.written-frame-goes-on-interpreted
    fn a_generated_program_debugged_is_as_interpreted(lowering) {
        let half = if lowering == Lowering::Optimized { "optimized" } else { "reference" };
        let test: &'static str = [
            "a_generated_program_debugged_is_as_interpreted::optimized",
            "a_generated_program_debugged_is_as_interpreted::reference",
        ][usize::from(half == "reference")];
        let seeds = Seeds::chosen_or(SEEDS);
        let apart = check_each(test, &seeds, |seed, left_out| {
            let modes = drawn_modes(seed, MODES);
            let program = (seed, left_out);
            let (expected, _) = debugged(program, false, (lowering, RunBy::Interpreter, &[]));
            let mut reached = 0;
            for (run_by, modes) in [
                (RunBy::Optimized, &[][..]),
                (RunBy::Optimized, &modes),
                (RunBy::Baseline, &[]),
            ] {
                let context = format!("{run_by:?}, {modes:?}");
                let ran = AssertUnwindSafe(|| debugged(program, false, (lowering, run_by, modes)));
                let (got, apart) = panicking_in(&context, ran);
                compared(&context, &got, &expected)?;
                reached += apart;
            }
            Ok(Passed { reached, ..Passed::default() })
        });
        // Under a stress mode of the environment's the frames may be gone by then.
        if lowering == Lowering::Optimized
            && !seeds.is_asked_for
            && cfg!(ns_jit)
            && !StressMode::any_is_on_in_environment()
        {
            assert!(apart > 0);
        }
    }
}

/// What a debugger that does only what means the same under either lowering is
/// shown of a program compiled by one is what it is shown compiled by the
/// other, interpreted and in optimized code.
#[test]
fn a_generated_program_debugged_is_alike_under_both_lowerings() {
    check_each(
        "a_generated_program_debugged_is_alike_under_both_lowerings",
        &Seeds::chosen_or(SEEDS),
        |seed, left_out| {
            let program = (seed, left_out);
            let interpreted = (Lowering::Optimized, RunBy::Interpreter, &[][..]);
            let (expected, _) = debugged(program, true, interpreted);
            for (lowering, run_by) in [
                (Lowering::Reference, RunBy::Interpreter),
                (Lowering::Reference, RunBy::Optimized),
                (Lowering::Optimized, RunBy::Optimized),
            ] {
                let context = format!("{lowering:?}, {run_by:?}");
                let ran = AssertUnwindSafe(|| debugged(program, true, (lowering, run_by, &[])));
                let (got, _) = panicking_in(&context, ran);
                compared(&context, &got, &expected)?;
            }
            Ok(Passed::default())
        },
    );
}
