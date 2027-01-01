//! Programs made from a seed (`support/generated_programs.rs`) run in every
//! way there is and compared with the interpreter alone: what they answer,
//! under both lowerings, and what a debugger of another thread shows of them
//! and does to them. The gate `cargo xtask gates generated` runs many, from a
//! fresh seed; every other run the few seeds held here.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ns_runtime::debugger::{
    ClassName, Evaluation, FrameKind, HitCondition, LineBreakpoint, LogPart, MethodBreakpoint,
    ModuleName, ValueDescription,
};
use ns_runtime::trace_events::{
    Printing, TraceCategories, TraceCategory, TraceEvent, TraceEventKind, TraceFilter,
    TraceSettings, TraceSink,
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
use generated_runs::{Passed, Seeds, Splits, check_each, longest};

/// The seeds of the programs every run of the suite takes: which are run, and
/// nothing else, decides what is covered.
const SEEDS: std::ops::Range<u64> = 33..37;

/// How long an agent waits for an event before it fails: long enough for a
/// debug build whose every thread runs a program.
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);

/// The most events an answer is waited for past, each a report of what one
/// command before it changed.
const MOST_REPORTS: usize = 1_000;

/// How a program is run.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RunBy {
    Interpreter,
    /// The interpreter, a full collection made at every safepoint while a
    /// debugger is served: every resolved future a field holds has its value
    /// in its place by the next push.
    #[cfg(debug_assertions)]
    Collecting,
    Baseline,
    Optimized,
    /// Baseline code first, each body optimized once it ran this many of its
    /// instructions, as in any program of a user's: whoever stands in a body's
    /// baseline code when its copy comes is there to switch, which none is
    /// where every body is optimized at its first entry.
    OnceRun(i64),
}

impl RunBy {
    fn is_interpreted(self) -> bool {
        match self {
            RunBy::Interpreter => true,
            #[cfg(debug_assertions)]
            RunBy::Collecting => true,
            RunBy::Baseline | RunBy::Optimized | RunBy::OnceRun(_) => false,
        }
    }
}

/// The budgets of `RunBy::OnceRun`, one a seed: from one that runs out within a
/// loop to one the warm runs spend.
const BUDGETS: [i64; 4] = [60, 300, 1_200, 5_000];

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
    interpreter.set_optimization_budget(match run_by {
        RunBy::OnceRun(budget) => budget,
        _ => i64::MAX,
    });
    interpreter.set_jit_enabled(!run_by.is_interpreted());
    if !run_by.is_interpreted() {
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

/// What a future shows until a full collection puts the value it resolved to in
/// its place (`r[vm.heap.resolved-future-replaced-in-fields]`), which one stress
/// mode does where the interpreter's own run does not.
const A_FUTURE: &str = "an instance of FutureImplementation";

/// How the frame begins by which a future sends its value what it was sent
/// itself (`Kernel.ns`): there is none where the value took its place first.
#[cfg(debug_assertions)]
const A_FUTURE_S_SEND: &str = "newspeak.core.Kernel/FutureImplementation>>doesNotUnderstand: ";

/// Which frames of `expected` are not in `line`, both as `stack_line` writes
/// a stack; `None` where the lines differ in anything but frames of
/// `A_FUTURE_S_SEND` that `line` lacks.
#[cfg(debug_assertions)]
fn futures_sends_lacking(line: &str, expected: &str) -> Option<Vec<usize>> {
    let parted = |line: &str| -> Option<(usize, usize, Vec<String>)> {
        let mut parts = line.splitn(3, ' ');
        let total = parts.next()?.parse().ok()?;
        let shown = parts.next()?.parse().ok()?;
        let frames = parts.next()?.split(" | ").map(str::to_owned).collect();
        Some((total, shown, frames))
    };
    let (total, shown, frames) = parted(line)?;
    let (expected_total, expected_shown, expected_frames) = parted(expected)?;
    let mut lacking = Vec::new();
    let mut rest = frames.iter().peekable();
    for (index, frame) in expected_frames.iter().enumerate() {
        if rest.next_if_eq(&frame).is_none() {
            let name = frame.strip_prefix('~').unwrap_or(frame);
            if !name.starts_with(A_FUTURE_S_SEND) {
                return None;
            }
            lacking.push(index);
        }
    }
    let above = (lacking.iter())
        .filter(|index| **index < expected_shown)
        .count();
    let agrees = rest.next().is_none()
        && total + lacking.len() == expected_total
        && shown + above == expected_shown;
    agrees.then_some(lacking)
}

/// A stack as the log has it.
fn stack_line(frames: &[FrameDescription], total: usize, shown: usize) -> String {
    let frames: Vec<String> = (frames.iter())
        .map(|frame| {
            let statement = (frame.location.as_ref()).map(|location| location.statement);
            let hidden = if frame.hidden { "~" } else { "" };
            let (name, receiver) = (&frame.name, &frame.receiver.label);
            let program_counter = frame.program_counter;
            format!("{hidden}{name} {program_counter} {statement:?} {receiver}")
        })
        .collect();
    format!("{total} {shown} {}", frames.join(" | "))
}

/// Whether `got` shows the stack `expected` shows but for sends no future makes
/// once a collection put its value in its place, each of which `collected`, the
/// stack of the run that collects at every safepoint, lacks too. A frame that
/// was lost is one `collected` has.
#[cfg(debug_assertions)]
fn lacks_only_replaced_futures(got: &str, expected: &str, collected: &str) -> bool {
    match (
        futures_sends_lacking(got, expected),
        futures_sends_lacking(collected, expected),
    ) {
        (Some(lacking), Some(replaced)) => lacking.iter().all(|index| replaced.contains(index)),
        _ => false,
    }
}

/// `compared` for a run that made a full collection, if `collected_once` says
/// so, where the one that `expected` is of made none; `collecting` makes the
/// log of one that collects at every safepoint, once a stack differs. A run
/// that made none lacks no frame.
#[cfg(debug_assertions)]
fn compared_past_collections(
    context: &str,
    (got, collected_once): (&[String], bool),
    expected: &[String],
    collecting: impl FnOnce() -> Vec<String>,
) -> Result<(), String> {
    let plain = compared(context, got, expected);
    if plain.is_ok() || !collected_once {
        return plain;
    }
    let collected = collecting();
    let allowed: Vec<String> = (got.iter().enumerate())
        .map(|(place, line)| {
            let expected = expected.get(place).filter(|expected| {
                (collected.get(place))
                    .is_some_and(|collected| lacks_only_replaced_futures(line, expected, collected))
            });
            expected.unwrap_or(line).clone()
        })
        .collect();
    compared(context, &allowed, expected)
}

/// Where `got` first says something else than `expected`.
fn compared(context: &str, got: &[String], expected: &[String]) -> Result<(), String> {
    let differs = (got.iter().zip(expected)).position(|(got, expected)| got != expected);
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

/// The numbers of the generated methods that optimized code was compiled of, a
/// body of their own or inlined into another.
#[derive(Clone, Default)]
struct Optimized {
    methods: Rc<RefCell<BTreeSet<String>>>,
    splits: Splits,
}

impl TraceSink for Optimized {
    fn event(&mut self, event: &TraceEvent) {
        self.splits.hear(event);
        let body = match &event.kind {
            TraceEventKind::Optimized { .. } => event.body.as_ref(),
            TraceEventKind::Inlined { callee, .. } => Some(callee),
            _ => None,
        };
        if let Some(method) = body.and_then(|body| method_of(&body.name)) {
            self.methods.borrow_mut().insert(method.to_owned());
        }
    }
}

impl Optimized {
    /// Has `interpreter` tell which methods it optimizes from now on.
    fn told_by(interpreter: &mut Interpreter) -> Optimized {
        let optimized = Optimized::default();
        let categories = TraceCategories::default()
            .with(TraceCategory::Optimize)
            .with(TraceCategory::Inlining);
        interpreter.set_trace(
            TraceSettings {
                categories,
                filter: TraceFilter::everything(),
                printing: Printing::default(),
                print_filter: TraceFilter::everything(),
                describe_bodies: false,
            },
            Box::new(optimized.clone()),
        );
        optimized
    }

    /// How many of these methods of `source` hold each construct.
    fn constructs(&self, source: &str) -> Vec<u64> {
        let mut counts = vec![0; CONSTRUCTS.len()];
        for method in self.methods.borrow().iter() {
            let text = (source.split_once(&format!("\n    m{method}:")))
                .and_then(|(_, rest)| rest.split("\n    )").next())
                .expect("the program has the method");
            let held: BTreeSet<usize> = (text.split("self ran: ").skip(1))
                .filter_map(|after| after.split(|end: char| !end.is_ascii_digit()).next())
                .map(|number| number.parse().expect("a number"))
                .collect();
            for number in held {
                counts[number - 1] += 1;
            }
        }
        counts
    }
}

/// What the program answers before it is warm, when it is, twice, and how
/// often each construct was run.
fn answers(source: &str, lowering: Lowering, run_by: RunBy, modes: &[StressMode]) -> Answers {
    let (mut interpreter, instance) = loaded(source, lowering, run_by);
    let optimized = Optimized::told_by(&mut interpreter);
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
    Answers {
        lines,
        constructs: counts,
        optimized: optimized.constructs(source),
        splits: optimized.splits,
    }
}

/// What `answers` says of a program.
struct Answers {
    lines: Vec<String>,
    /// How often each construct was run.
    constructs: Vec<u64>,
    /// How many methods with each had optimized code.
    optimized: Vec<u64>,
    splits: Splits,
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
            let once_run = RunBy::OnceRun(BUDGETS[Dice::new(seed).roll(BUDGETS.len())]);
            let expected = answers(&source, Lowering::Optimized, RunBy::Interpreter, &[]);
            let mut optimized = Vec::new();
            let mut happened = Vec::new();
            for (lowering, run_by, modes) in [
                (Lowering::Optimized, RunBy::Baseline, &[][..]),
                (Lowering::Optimized, RunBy::Optimized, &[]),
                (Lowering::Optimized, RunBy::Optimized, &modes),
                (Lowering::Optimized, once_run, &[]),
                (Lowering::Optimized, RunBy::Interpreter, &modes),
                (Lowering::Reference, RunBy::Interpreter, &[]),
                (Lowering::Reference, RunBy::Baseline, &[]),
                (Lowering::Reference, RunBy::Optimized, &[]),
                (Lowering::Reference, RunBy::Optimized, &modes),
                (Lowering::Reference, once_run, &[]),
            ] {
                let context = format!("{lowering:?}, {run_by:?}, {modes:?}");
                let ran = AssertUnwindSafe(|| answers(&source, lowering, run_by, modes));
                let got = panicking_in(&context, ran);
                compared(&context, &got.lines, &expected.lines)?;
                if (lowering, run_by) == (Lowering::Optimized, RunBy::Optimized) && modes.is_empty()
                {
                    optimized = got.optimized;
                    happened.push(got.splits.split());
                }
            }
            Ok(Passed {
                constructs: expected.constructs,
                optimized,
                happened,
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
/// agent's thread goes on continuing every stop once `agent` returned, unless
/// that says that it leaves the program, and terminates the run if it panicked.
fn debugged_by<T: Send + 'static>(
    remote: DebugRemote,
    agent: impl FnOnce(&DebugRemote) -> (T, bool) + Send + 'static,
    run: impl FnOnce() -> HostResult,
) -> (T, HostResult) {
    let finished = Arc::new(AtomicBool::new(false));
    let thread = {
        let finished = Arc::clone(&finished);
        thread::spawn(move || {
            RUN_FINISHED.set(Some(Arc::clone(&finished)));
            let answer = panic::catch_unwind(AssertUnwindSafe(|| agent(&remote)));
            let answer = answer.map(|(answer, stays)| (answer, stays.then_some(())));
            match &answer {
                Ok((_, None)) => {
                    drop(remote);
                    return (answer.map(|(answer, _)| answer), None);
                }
                Ok((_, Some(()))) => {}
                Err(_) => remote.send(Command::Terminate),
            }
            let answer = answer.map(|(answer, _)| answer);
            while !finished.load(Ordering::SeqCst) {
                if let Some(Event::Stopped { .. }) = remote.next_event(Duration::from_millis(10)) {
                    remote.send(Command::Continue);
                }
            }
            // Held until the run ended, which would take its end for a detach.
            (answer, Some(remote))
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
    LineBreakpoints,
    MethodBreakpoints,
    ExceptionBreakpoints,
    NoBreakpoints,
    StepFilters,
    Step,
    SmartStep,
    RunToPosition,
    Continue,
    Restart,
    ForceNil,
    ForceValue,
}

const KINDS: [(Kind, usize); 21] = [
    (Kind::MakeBlock, 10),
    (Kind::Evaluate, 6),
    (Kind::EvaluateChecked, 2),
    (Kind::WriteChecked, 1),
    (Kind::Variables, 5),
    (Kind::SetVariable, 2),
    (Kind::Bytecode, 1),
    (Kind::Abort, 1),
    (Kind::Install, 1),
    (Kind::LineBreakpoints, 2),
    (Kind::MethodBreakpoints, 2),
    (Kind::ExceptionBreakpoints, 1),
    (Kind::NoBreakpoints, 1),
    (Kind::StepFilters, 1),
    (Kind::Step, 18),
    (Kind::SmartStep, 3),
    (Kind::RunToPosition, 1),
    (Kind::Continue, 3),
    (Kind::Restart, 2),
    (Kind::ForceNil, 2),
    (Kind::ForceValue, 3),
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

/// Whether `kind` is left out at a stop the frame `top` is on top at: one in
/// the kernel, which a step reaches with the shipped modules unfiltered, may
/// stand between the search that found an exception's handler and that handler.
/// An evaluation there drops the stop a caught exception asked for, and an
/// unwind from there leaves it for a place the exception never reached.
fn is_left_out_in(top: &str, kind: Kind) -> bool {
    use Kind::*;
    top.contains("newspeak.core.Kernel/")
        && matches!(
            kind,
            MakeBlock
                | Evaluate
                | EvaluateChecked
                | WriteChecked
                | SetVariable
                | Abort
                | Install
                | Restart
                | ForceNil
                | ForceValue
        )
}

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
    /// Whether it left the program in the middle of its last run.
    detached: bool,
    /// Whether it does and logs only what is alike under either lowering.
    is_of_either_lowering: bool,
    /// How likely it steps in, over and out, one of a few ways each program.
    steps: [usize; 3],
    /// Whether it lets the program run on far more often than it steps: only
    /// with no step in progress does machine code return past frames, or go on
    /// in one, that a block of the debugger's reaches.
    runs_on: bool,
    /// Whether it has frames return far more often than anything else, and mostly
    /// those of blocks: a loop of machine code below, in a frame that stands, then
    /// goes on in a value it did not compute.
    forces_returns: bool,
    source: Arc<str>,
}

/// Whether the debugger of the program of `seed` has frames return far more
/// often than it does anything else, in one of three.
fn forces_returns(seed: u64) -> bool {
    Dice::new(seed ^ 0xF0CE).roll(3) == 0
}

/// The most commands of one round.
const COMMANDS: usize = 40;

fn module() -> ModuleName {
    ModuleName::named("Subject")
}

/// The class whose frames a run lacks that collected before a send: no step
/// ever stops in one, or what the debugger does next would part the runs.
fn future_class() -> ClassName {
    ClassName {
        module: ModuleName::named("newspeak.core.Kernel"),
        path: vec!["FutureImplementation".to_owned()],
    }
}

fn request(remote: &DebugRemote, command: Command) -> Event {
    remote.send(command);
    next_answer(remote)
}

/// The next event but for a report of breakpoints that an install moved.
fn next_answer(remote: &DebugRemote) -> Event {
    for _ in 0..MOST_REPORTS {
        match remote.next_event(EVENT_TIMEOUT) {
            Some(Event::Breakpoints { .. } | Event::MethodBreakpoints(_)) => {}
            Some(event) => return event,
            None => panic!("the stopped program answers"),
        }
    }
    panic!("the stopped program answers, and does not report without end")
}

fn set_breakpoints(remote: &DebugRemote, offsets: &[u32]) {
    remote.send(Command::SetBreakpoints {
        module: module(),
        breakpoints: (offsets.iter().copied())
            .map(LineBreakpoint::at_offset)
            .collect(),
    });
}

/// The selectors of the program's generated methods and of some of those that
/// run their blocks.
fn selectors_of(source: &str) -> Vec<String> {
    let generated = (source.split("\n    m").skip(1)).filter_map(|text| {
        let (pattern, _) = text.split_once(" = (")?;
        let keywords = pattern.split(' ').filter(|word| word.ends_with(':'));
        let selector: String = keywords.collect();
        selector
            .starts_with(|first: char| first.is_ascii_digit())
            .then(|| format!("m{selector}"))
    });
    let others = ["bottom:", "once:", "each:", "down:do:"].map(str::to_owned);
    generated.chain(others).collect()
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
                let label = value.map_or_else(
                    || "not available".to_owned(),
                    |value| Agent::resolved(remote, value),
                );
                (variable.name, label)
            })
            .collect()
    }

    /// What `value` shows, a future that is resolved what it resolved to: that
    /// is what a run shows in which a collection took the future's place.
    fn resolved(remote: &DebugRemote, value: &ValueDescription) -> String {
        if value.label != A_FUTURE {
            return value.label.clone();
        }
        let children = Command::Children {
            value: value.id,
            start: 0,
            count: value.child_count,
        };
        let fields = match request(remote, children) {
            Event::Variables(fields) => fields,
            other => panic!("a future's fields were expected, not {other:?}"),
        };
        let field = |name: &str| {
            let field = fields.iter().find(|field| field.name == name);
            (field.and_then(|field| field.value.shown()))
                .map(|value| value.label.clone())
                .expect("a future has it")
        };
        // The state of one resolved (`Kernel.ns`, `FutureImplementation`).
        if field("state") == "2" {
            field("computation")
        } else {
            value.label.clone()
        }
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
            Event::Evaluated(Evaluation::Value(value)) => Agent::resolved(remote, &value),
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

    /// Waits for a stop and logs it, or answers that the run ended. A program
    /// that does neither runs without end: `debugged_by` terminates it, and it
    /// fails as any other does, well before the whole process would be ended for
    /// it (`generated_runs::longest`).
    fn stops(&mut self, remote: &DebugRemote) -> bool {
        let sent_on = Instant::now();
        while sent_on.elapsed() < longest() / 4 {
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
                Some(Event::Logged { text, .. }) => self.log.push(format!("logged {text}")),
                Some(_) => {}
                None if run_finished() => return false,
                None => {}
            }
        }
        panic!(
            "the program neither stopped nor ended in {:?}",
            longest() / 4
        )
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
        self.log.push(if self.is_of_either_lowering {
            let names: Vec<&str> = (generated.iter())
                .map(|index| &*frames[*index].name)
                .collect();
            names.join(" | ")
        } else {
            stack_line(&frames, total, shown)
        });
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
            Kind::SmartStep => {
                let targets = match request(remote, Command::StepInTargets) {
                    Event::StepInTargets(targets) => targets,
                    other => panic!("a step's targets were expected, not {other:?}"),
                };
                let labels: Vec<String> = (targets.iter())
                    .map(|target| format!("{:?} {}", target.kind, target.label))
                    .collect();
                self.log.push(labels.join(", "));
                if targets.is_empty() {
                    return None;
                }
                let target = targets[self.dice.roll(targets.len())].id;
                Command::StepIntoTarget { target }
            }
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

    /// Which hits of a breakpoint stop, under what condition, and what it logs
    /// in place of a stop: often every one, unconditionally.
    fn when_it_stops(&mut self) -> (Option<HitCondition>, Option<String>, Option<Vec<LogPart>>) {
        let count = 1 + u32::try_from(self.dice.roll(3)).expect("small");
        let hits = match self.dice.roll(8) {
            0 => Some(HitCondition::Equal(count)),
            1 => Some(HitCondition::Greater(count)),
            2 => Some(HitCondition::GreaterOrEqual(count)),
            3 => Some(HitCondition::Multiple(count)),
            _ => None,
        };
        let condition = match self.dice.roll(6) {
            0 => Some("log >= 0"),
            1 => Some("(self tick: log) > 2"),
            2 => Some("log unheardOf"),
            _ => None,
        };
        let log = (self.dice.roll(4) == 0).then(|| {
            vec![
                LogPart::Text("at ".to_owned()),
                LogPart::Expression("self note: fuel".to_owned()),
            ]
        });
        (hits, condition.map(str::to_owned), log)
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
            Kind::LineBreakpoints => {
                let source = Arc::clone(&self.source);
                let places: Vec<usize> = (source.match_indices("self ran: "))
                    .map(|(place, _)| place)
                    .collect();
                let breakpoints: Vec<LineBreakpoint> = (0..=self.dice.roll(3))
                    .map(|_| {
                        let place = places[self.dice.roll(places.len())];
                        let (hit_condition, condition, log) = self.when_it_stops();
                        LineBreakpoint {
                            offset: u32::try_from(place).expect("small"),
                            hit_condition,
                            condition,
                            log,
                        }
                    })
                    .collect();
                remote.send(Command::SetBreakpoints {
                    module: module(),
                    breakpoints,
                });
                String::new()
            }
            Kind::MethodBreakpoints => {
                let selectors = selectors_of(&self.source);
                let breakpoints: Vec<MethodBreakpoint> = (0..self.dice.roll(3))
                    .map(|_| {
                        let selector = selectors[self.dice.roll(selectors.len())].clone();
                        let (hit_condition, condition, log) = self.when_it_stops();
                        MethodBreakpoint {
                            class: ClassName {
                                module: module(),
                                path: Vec::new(),
                            },
                            class_side: false,
                            selector,
                            hit_condition,
                            condition,
                            log,
                        }
                    })
                    .collect();
                remote.send(Command::SetMethodBreakpoints(breakpoints));
                String::new()
            }
            Kind::StepFilters => {
                let classes = ["Chooser", "Node", "Lazy", "Weighing"];
                let classes = (self.dice.roll(2) == 0).then(|| ClassName {
                    module: module(),
                    path: vec![classes[self.dice.roll(classes.len())].to_owned()],
                });
                let command = Command::SetStepFilters {
                    shipped: self.dice.roll(2) == 0,
                    classes: classes.into_iter().chain([future_class()]).collect(),
                };
                format!("{:?}", request(remote, command))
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
            let weight = |(kind, weight): &(Kind, usize)| match kind {
                Kind::Step if self.runs_on => 3,
                Kind::Continue if self.runs_on => 18,
                Kind::ForceNil | Kind::ForceValue if self.forces_returns => 18,
                _ => *weight,
            };
            let (kind, _) = kinds[self.dice.weighed(kinds.iter().map(weight))];
            let picked = self.dice.roll(1 << 20);
            if self.left_out.contains(&number) {
                continue;
            }
            let (frames, generated) = self.frames(remote);
            if generated.is_empty() {
                break;
            }
            if is_left_out_in(&frames[0].name, kind) {
                continue;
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
            let mut frame = generated[position];
            if self.forces_returns && unwinds {
                let is_a_block =
                    |index: &&usize| !matches!(frames[**index].kind, FrameKind::Method { .. });
                frame = *generated.iter().find(is_a_block).unwrap_or(&frame);
            }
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
            } else if !matches!(kind, Kind::ForceValue | Kind::SmartStep) {
                let line = self.does(remote, kind, frame, &method);
                self.log.push(line);
            }
        }
        match self.dice.roll(6) {
            0 => {
                remote.send(Command::Terminate);
                return;
            }
            // It leaves with whatever it set and asked for still there.
            1 | 2 if !self.is_of_either_lowering => {
                self.detached = true;
                return;
            }
            _ => {}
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
/// them, what each answered, and a third without one.
struct Debugged {
    log: Vec<String>,
    /// How often a frame was set apart from its machine code.
    apart: u64,
    /// Whether a full collection was made since the program was loaded.
    #[cfg(debug_assertions)]
    collected: bool,
}

/// Runs the program of `seed` thrice, the first two under a debugger.
fn debugged(
    (seed, left_out): (u64, &LeftOut),
    is_of_either_lowering: bool,
    run: (Lowering, RunBy, &[StressMode]),
) -> Debugged {
    let source = program(seed, left_out).source;
    debugged_in(&source, (seed, left_out), is_of_either_lowering, run)
}

/// `debugged` for the program `source`.
fn debugged_in(
    source: &str,
    (seed, left_out): (u64, &LeftOut),
    is_of_either_lowering: bool,
    (lowering, run_by, modes): (Lowering, RunBy, &[StressMode]),
) -> Debugged {
    let source: Arc<str> = source.into();
    let (mut interpreter, instance) = loaded(&source, lowering, run_by);
    // The run the others are held to collects nothing, whatever the environment
    // says: `RunBy::Collecting` says what a collection may change.
    #[cfg(debug_assertions)]
    if run_by == RunBy::Interpreter && modes.is_empty() {
        interpreter.set_stress(StressMode::CollectHeap, false);
    }
    #[cfg(debug_assertions)]
    let collections = interpreter.collector_statistics().collections;
    let mut dice = Dice::new(seed ^ 991);
    let steps = [[14, 1, 5], [3, 4, 12], [3, 16, 1], [1, 1, 1]][dice.roll(4)];
    let runs_on = dice.roll(3) == 0;
    let forces_returns = !is_of_either_lowering && forces_returns(seed);
    let mut agent = Agent {
        dice,
        runs_on,
        forces_returns,
        log: Vec::new(),
        left_out: left_out.commands.clone(),
        commands: 0,
        detached: false,
        is_of_either_lowering,
        steps,
        source: Arc::clone(&source),
    };
    for _ in 0..2 {
        let remote = interpreter.attach_debugger();
        // Nobody serves a stop while the program gets warm, and one of the
        // round before may have left it an object that fails.
        let exceptions = |uncaught, caught| Command::SetExceptionBreakpoints {
            uncaught,
            caught,
            halt: uncaught,
            classes: Vec::new(),
        };
        remote.send(exceptions(false, false));
        remote.send(Command::SetStepFilters {
            shipped: true,
            classes: vec![future_class()],
        });
        let result = sent(&mut interpreter, &instance, "warm");
        agent.log.push(came_of(&mut interpreter, result));
        if !is_of_either_lowering && agent.dice.roll(3) == 0 {
            remote.send(exceptions(true, true));
        }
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
        #[cfg(debug_assertions)]
        if run_by == RunBy::Collecting {
            interpreter.collect_at_every_safepoint();
        }
        let serving = move |remote: &DebugRemote| {
            agent.detached = false;
            agent.serve(remote);
            let stays = !agent.detached;
            (agent, stays)
        };
        let (served, result) =
            debugged_by(remote, serving, || sent(&mut interpreter, &instance, "run"));
        agent = served;
        agent.log.push(came_of(&mut interpreter, result));
        for mode in modes {
            interpreter.set_stress(*mode, false);
        }
        #[cfg(debug_assertions)]
        if run_by == RunBy::Collecting {
            interpreter.set_stress(StressMode::CollectHeap, false);
        }
    }
    let result = sent(&mut interpreter, &instance, "run");
    agent.log.push(came_of(&mut interpreter, result));
    Debugged {
        log: agent.log,
        apart: interpreter.jit_statistics().frames_set_apart,
        #[cfg(debug_assertions)]
        collected: interpreter.collector_statistics().collections > collections,
    }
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
            let mut modes = drawn_modes(seed, MODES);
            // What a return into a frame that stands reads wrong is seen most
            // where a collection follows.
            let collects = StressMode::CollectHeap;
            if forces_returns(seed) && MODES.contains(&collects) && !modes.contains(&collects) {
                modes.push(collects);
            }
            let program = (seed, left_out);
            let interpreted = (lowering, RunBy::Interpreter, &[][..]);
            let expected = debugged(program, false, interpreted).log;
            let mut reached = 0;
            for (run_by, modes) in [
                (RunBy::Optimized, &[][..]),
                (RunBy::Optimized, &modes),
                (RunBy::Baseline, &[]),
            ] {
                let context = format!("{run_by:?}, {modes:?}");
                let ran = AssertUnwindSafe(|| debugged(program, false, (lowering, run_by, modes)));
                let got = panicking_in(&context, ran);
                #[cfg(debug_assertions)]
                compared_past_collections(&context, (&got.log, got.collected), &expected, || {
                    debugged(program, false, (lowering, RunBy::Collecting, &[])).log
                })?;
                #[cfg(not(debug_assertions))]
                compared(&context, &got.log, &expected)?;
                reached += got.apart;
            }
            Ok(Passed { reached, ..Passed::default() })
        });
        // Under a stress mode of the environment's the frames may be gone by then.
        println!("{apart} frames of optimized code were set apart for the debugger");
        if lowering == Lowering::Optimized
            && seeds.have_to_reach()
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
            let expected = debugged(program, true, interpreted).log;
            for (lowering, run_by) in [
                (Lowering::Reference, RunBy::Interpreter),
                (Lowering::Reference, RunBy::Optimized),
                (Lowering::Optimized, RunBy::Optimized),
            ] {
                let context = format!("{lowering:?}, {run_by:?}");
                let ran = AssertUnwindSafe(|| debugged(program, true, (lowering, run_by, &[])));
                let got = panicking_in(&context, ran);
                compared(&context, &got.log, &expected)?;
            }
            Ok(Passed::default())
        },
    );
}

/// Stops in what a future is sent, thrice: one a field holds and that is
/// resolved, one a field holds and that the send itself resolves, and one that
/// is resolved and that a variable holds alone.
#[cfg(debug_assertions)]
const SENDING_TO_FUTURES: &str = "Newspeak3
class Subject usingPlatform: p = Object new (
  | future = p kernel Future. public values ::= nil. held ::= nil. |
) (
  public warm = (^0)
  public run = (
    | other = future computing: [self]. |
    held:: future computing: [self].
    held stopping: false.
    self passed: 3.
    held stopping: true.
    held:: future computing: [self].
    self passed: 3.
    held stopping: true.
    other stopping: false.
    self passed: 3.
    other stopping: true.
    ^0
  )
  passed: count = (| sum ::= 0. | 1 to: count do: [:each | sum:: sum + each]. ^sum)
  public stopping: stops = (stops ifTrue: [^self passed: 1]. ^0)
)
";

/// The stacks at the stops of `SENDING_TO_FUTURES`, run by `run_by`, and
/// whether a full collection was made.
#[cfg(debug_assertions)]
fn stacks_sending_to_futures(lowering: Lowering, run_by: RunBy) -> (Vec<String>, bool) {
    let (mut interpreter, instance) = loaded(SENDING_TO_FUTURES, lowering, run_by);
    interpreter.set_stress(StressMode::CollectHeap, false);
    if run_by == RunBy::Collecting {
        interpreter.collect_at_every_safepoint();
    }
    let collections = interpreter.collector_statistics().collections;
    let remote = interpreter.attach_debugger();
    let offset = SENDING_TO_FUTURES
        .find("^self passed: 1")
        .expect("it stops");
    set_breakpoints(&remote, &[u32::try_from(offset).expect("small")]);
    let agent = |remote: &DebugRemote| {
        let mut stacks = Vec::new();
        while stacks.len() < 3 {
            match remote.next_event(EVENT_TIMEOUT) {
                Some(Event::Stopped { .. }) => {}
                Some(_) => continue,
                None => panic!("the program stops thrice"),
            }
            let command = Command::StackTrace {
                start: 0,
                count: usize::MAX,
            };
            match request(remote, command) {
                Event::StackTrace {
                    frames,
                    total,
                    shown,
                    ..
                } => stacks.push(stack_line(&frames, total, shown)),
                other => panic!("a stack trace was expected, not {other:?}"),
            }
            remote.send(Command::Continue);
        }
        (stacks, true)
    };
    let (stacks, result) = debugged_by(remote, agent, || sent(&mut interpreter, &instance, "run"));
    assert_eq!(came_of(&mut interpreter, result), "0");
    let collected = interpreter.collector_statistics().collections > collections;
    (stacks, collected)
}

/// `line` without its frame at `index`, as a stack that lost it is.
#[cfg(debug_assertions)]
fn without_frame(line: &str, index: usize) -> String {
    let mut parts = line.splitn(3, ' ');
    let mut number = || -> usize { parts.next().unwrap().parse().expect("a number") };
    let (total, shown) = (number(), number());
    let mut frames: Vec<&str> = parts.next().expect("frames").split(" | ").collect();
    frames.remove(index);
    let shown = shown - usize::from(index < shown);
    format!("{} {shown} {}", total - 1, frames.join(" | "))
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// The comparison lets a run that collects go without the frame of a future
    /// whose value a collection put in its place before the send, and without no
    /// other: not without that of a future the send itself resolves or one only
    /// a variable holds, which every run has, nor without any other frame. A run
    /// that made no collection may lack none.
    // spec: vm.heap.resolved-future-replaced-in-fields
    fn a_stack_lacks_only_the_sends_of_replaced_futures(lowering) {
        let (expected, never) = stacks_sending_to_futures(lowering, RunBy::Interpreter);
        let (collected, once) = stacks_sending_to_futures(lowering, RunBy::Collecting);
        assert_eq!((never, once), (false, true));
        let compared = |got: &[String]| {
            compared_past_collections("held", (got, once), &expected, || collected.clone())
        };
        let without_one = compared_past_collections("held", (&collected, never), &expected, || {
            unreachable!("no third run is asked for")
        });
        assert!(without_one.is_err());
        // A block the reference lowering keeps stands above it.
        let replaced = (expected[0].split(" | "))
            .position(|frame| frame.starts_with(A_FUTURE_S_SEND))
            .expect("the first is sent to a future too");
        assert_eq!(collected[0], without_frame(&expected[0], replaced), "{expected:#?}");
        assert_eq!(collected[1..], expected[1..]);
        assert_eq!(compared(&expected), Ok(()));
        assert_eq!(compared(&collected), Ok(()));
        for (stop, stack) in expected.iter().enumerate() {
            for index in 0..stack.split(" | ").count() {
                let mut got = expected.clone();
                got[stop] = without_frame(stack, index);
                let is_replaced = (stop, index) == (0, replaced);
                assert_eq!(compared(&got).is_ok(), is_replaced, "{stop} {index}: {got:#?}");
            }
        }
    }
}

/// The program of `seed` whose method `selector` never ends.
fn endless(seed: u64, selector: &str) -> String {
    let own = format!("public {selector} = (");
    let source = program(seed, &LeftOut::default()).source;
    assert!(source.contains(&own));
    source.replace(&own, &format!("{own}[true] whileTrue: [self yourself]. "))
}

/// Never ends: `a_program_without_end_is_ended_and_named` runs it.
#[test]
#[ignore = "never ends by itself"]
fn an_endless_program_interpreted() {
    let seeds = Seeds::chosen_or(SEEDS);
    check_each("an_endless_program_interpreted", &seeds, |seed, _| {
        let source = endless(seed, "run");
        let (mut interpreter, instance) = loaded(&source, Lowering::Optimized, RunBy::Interpreter);
        drop(sent(&mut interpreter, &instance, "run"));
        Ok(Passed::default())
    });
}

/// Never ends, in machine code, a debugger attached that nobody serves yet.
#[test]
#[ignore = "never ends by itself"]
fn an_endless_program_under_a_debugger() {
    let seeds = Seeds::chosen_or(SEEDS);
    check_each(
        "an_endless_program_under_a_debugger",
        &seeds,
        |seed, left_out| {
            let run = (Lowering::Optimized, RunBy::Optimized, &[][..]);
            debugged_in(&endless(seed, "warm"), (seed, left_out), false, run);
            Ok(Passed::default())
        },
    );
}

/// Never ends by itself, in machine code, while a debugger's agent waits for a
/// stop.
#[test]
#[ignore = "never ends by itself"]
fn an_endless_program_an_agent_waits_for() {
    let seeds = Seeds::chosen_or(SEEDS);
    check_each(
        "an_endless_program_an_agent_waits_for",
        &seeds,
        |seed, left_out| {
            let run = (Lowering::Optimized, RunBy::Optimized, &[][..]);
            let source = endless(seed, "run");
            // The third run has no debugger that could end it.
            debugged_in(&source, (seed, left_out), false, run);
            Ok(Passed::default())
        },
    );
}

/// Runs the ignored `test` over one program in a process of its own, with
/// `variables`, and answers what it said and the names and texts of the files it
/// left. It ends: the test waits for it.
fn endless_run(test: &str, variables: &[(&str, &str)]) -> (String, Vec<(String, String)>) {
    let root = std::env::temp_dir().join(format!("ns-next-{test}-{}", std::process::id()));
    let own = std::env::current_exe().expect("a test has an executable");
    let ran = std::process::Command::new(own)
        .args([test, "--exact", "--ignored", "--nocapture"])
        .env("CARGO_MANIFEST_DIR", root.join("crates/ns-runtime"))
        .env("NS_NEXT_GENERATED_PROGRAMS", "1")
        .env("NS_NEXT_GENERATED_SEED", "9")
        // Something, so that the failure is not made smaller.
        .env("NS_NEXT_GENERATED_LEFT_OUT", "c199")
        .env_remove("NS_NEXT_GENERATED_GATE")
        .env("NS_NEXT_GENERATED_LONGEST", "4")
        .envs(variables.iter().copied())
        .output()
        .expect("the test starts itself");
    assert!(!ran.status.success());
    let said = [ran.stdout, ran.stderr].map(|text| String::from_utf8_lossy(&text).into_owned());
    let mut files: Vec<_> = std::fs::read_dir(root.join("target/generated-programs"))
        .expect("it wrote there")
        .map(|entry| {
            let entry = entry.expect("it is read");
            let text = std::fs::read_to_string(entry.path()).expect("it is read");
            (entry.file_name().to_string_lossy().into_owned(), text)
        })
        .collect();
    files.sort();
    std::fs::remove_dir_all(&root).expect("removed");
    (said.concat(), files)
}

/// A program that never ends ends its process, whatever runs it, and stands in
/// a file with the line that repeats it, from which the gate names it; the mark
/// that it ran stays, after which the gate goes on. One an agent waits for is
/// ended alone, and fails as any other does.
#[test]
fn a_program_without_end_is_ended_and_named() {
    for test in [
        "an_endless_program_interpreted",
        "an_endless_program_under_a_debugger",
    ] {
        let (said, files) = endless_run(test, &[]);
        assert!(said.contains("seed 9 runs for more than 4s"), "{said}");
        let [(file, text), (mark, _)] = &files[..] else {
            panic!("a failure and a mark were expected, not {files:?}");
        };
        assert_eq!(*file, format!("{test}-9.txt"));
        assert!(mark.starts_with(&format!("running-{test}-9-")), "{mark}");
        let repeated = "NS_NEXT_GENERATED_PROGRAMS=1 NS_NEXT_GENERATED_SEED=9";
        assert!(text.contains(repeated), "{text}");
    }
    let test = "an_endless_program_an_agent_waits_for";
    // The agent waits a quarter of the limit, and the program is to start in the
    // rest of it on a machine that runs a stress run beside.
    let (said, files) = endless_run(test, &[("NS_NEXT_GENERATED_LONGEST", "16")]);
    assert!(said.contains("neither stopped nor ended in 4s"), "{said}");
    assert!(said.contains("the seeds [9] failed"), "{said}");
    assert_eq!(files.len(), 1, "{files:?}");
}

/// A process whose gate has ended ends too, long before its program is due.
#[test]
fn a_run_ends_with_the_gate_that_started_it() {
    let name = format!("ns-next-gate-{}", std::process::id());
    let gate = std::env::temp_dir().join(name);
    // One whose lock nobody holds is a gate's that is gone.
    std::fs::write(&gate, "").expect("written");
    let path = gate.to_str().expect("a plain path");
    let variables = [
        ("NS_NEXT_GENERATED_GATE", path),
        ("NS_NEXT_GENERATED_LONGEST", "600"),
    ];
    let (said, files) = endless_run("an_endless_program_interpreted", &variables);
    std::fs::remove_file(&gate).expect("removed");
    assert!(
        said.contains("the gate that started this process has ended"),
        "{said}"
    );
    assert_eq!(files.len(), 1, "{files:?}");
}
