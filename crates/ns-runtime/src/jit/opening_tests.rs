//! Frames that stand in machine code, read and opened by a debugger in programs
//! made from a seed: what the program answers, what is shown of its frames and
//! what a block made over one of them reads and writes is what the interpreter
//! alone gives.

use super::leaving_tests::body;
use super::operations::searching_each_way;
use super::optimizing::split::random_ways::RandomWays;
use super::standing_tests::{Subject, a_stress_mode_is_on, expect_ok};
use super::unattended::attach_unattended;
use crate::debugger::{evaluation, stack::StackFrame};
use crate::heap::walk::{RunningScope, ScopeCursor};
use crate::interpreter::Mutator;
use crate::jit::optimizing::plan::{SPLIT_LIMIT, SplitUpTo};
use crate::trace_events::{
    Printing, TraceCategories, TraceCategory, TraceEvent, TraceFilter, TraceSettings, TraceSink,
};
use crate::{Lowering, Root, StressMode, Symbol, Value};
use indoc::indoc;
use std::fmt::Write;

#[path = "../../tests/support/generated_programs.rs"]
mod generated_programs;
#[path = "../../tests/support/generated_runs.rs"]
mod generated_runs;
use generated_programs::{BLOCKS, Dice, KEPT, LeftOut, MOST_METHODS, VALUES, depth, program};
use generated_runs::{Passed, Seeds, Splits, check_each};

/// The seeds of the programs every run of the suite opens.
const SEEDS: std::ops::Range<u64> = 19..25;

/// What a debugger does at each search for a handler.
struct Opening {
    dice: Dice,
    /// The array the program takes the blocks from.
    blocks: Root,
    /// Where each frame stood and what was shown of it.
    log: Vec<String>,
    returns: usize,
    /// How many more searches of this run it opens frames at.
    openings: usize,
    /// Whether every third search has the frames rebuilt that stand.
    rebuilds: bool,
    /// How many of the frames opened stood in optimized code.
    stood: usize,
}

/// How many searches of a run frames are opened at: a program may signal a
/// hundred times, and finding a block a scope has the variables of compiles some.
const OPENINGS: usize = 12;

thread_local! {
    static OPENING: std::cell::RefCell<Option<Opening>> = const { std::cell::RefCell::new(None) };
}

/// Every scope there is, innermost first, each read.
fn all_scopes<'gc>(mutator: &mut Mutator<'gc>) -> Vec<ScopeCursor<'gc>> {
    let innermost = super::held::innermost_running(mutator);
    let mut scopes = vec![innermost];
    let mut last = innermost;
    loop {
        super::held::make_sender_readable(mutator, last);
        let Some(next) = last.below(&mutator.heap) else {
            return scopes;
        };
        scopes.push(next);
        last = next;
    }
}

/// What is shown of the registers of the scope `name`.
fn shown(mutator: &mut Mutator<'_>, name: RunningScope) -> String {
    let code = ScopeCursor::running(&mutator.heap, name).code(&mutator.heap);
    let header = code.argument_count..code.argument_count + crate::bytecode::HEADER_REGISTERS;
    let mut line = String::from("shown");
    for register in (0..code.local_count).filter(|register| !header.contains(register)) {
        // Named afresh: a value shown may have been made an object for it.
        let scope = ScopeCursor::running(&mutator.heap, name);
        let value = super::held::shown(mutator, scope, register)
            .map_or_else(|| "-".to_owned(), |value| mutator.heap.describe(value));
        write!(line, " {register} {value}").expect("a string takes it");
    }
    line
}

/// The first of `BLOCKS`, tried from the `start`th on, whose variables the scope
/// `name` has, compiled there: every name the program declares with a digit. Not
/// the one that copies an inlined block's temporary as it is evaluated, since
/// it is the program that runs what is made here, once that block ended
/// (issue 447).
fn block_over(
    mutator: &mut Mutator<'_>,
    frame: &StackFrame,
    start: usize,
) -> Option<(String, std::rc::Rc<crate::bytecode::CompiledCode>)> {
    let every = BLOCKS.len() * MOST_METHODS;
    (0..every).find_map(|tried| {
        let tried = (start + tried) % every;
        let (method, block) = (tried / BLOCKS.len(), BLOCKS[tried % BLOCKS.len()]);
        if block.contains("z#") {
            return None;
        }
        let text = block.replace('#', &method.to_string());
        let compiled = evaluation::compile_with(mutator, frame, &text, &[], |entries, dialect| {
            let has_all = (text.split(|each: char| !each.is_ascii_alphanumeric()))
                .filter(|word| {
                    word.starts_with(|first: char| first.is_ascii_lowercase())
                        && word.ends_with(|last: char| last.is_ascii_digit())
                })
                .all(|word| entries.iter().any(|entry| entry.name.as_str() == word));
            if !has_all {
                return Err("not there".to_owned());
            }
            evaluation::parsed(&text, dialect)
        });
        compiled.ok().map(|compiled| (text, compiled.code))
    })
}

/// Reads or opens three scopes, each found anew after what was read was
/// forgotten, as a collection between two commands of a debugger has it.
fn read_and_open(mutator: &mut Mutator<'_>) {
    let mut opening = OPENING.take().expect("a run opens");
    // The first ones, and some further on.
    let opens =
        opening.openings > OPENINGS / 2 || (opening.openings > 0 && opening.dice.roll(4) == 0);
    let scopes = all_scopes(mutator);
    let mut line = String::from("stack");
    for scope in &scopes {
        let block = if scope.runs_a_block(&mutator.heap) {
            "block "
        } else {
            ""
        };
        let program_counter = scope.program_counter(&mutator.heap);
        write!(line, " {block}{program_counter}").expect("a string takes it");
    }
    opening.log.push(line);
    if !opens {
        OPENING.set(Some(opening));
        return;
    }
    opening.openings -= 1;
    for _ in 0..3 {
        let scopes = all_scopes(mutator);
        let picked = scopes[opening.dice.roll(scopes.len())];
        let name = picked.name().expect("none is suspended");
        let slot = opening.dice.roll(KEPT);
        let start = opening.dice.roll(BLOCKS.len() * MOST_METHODS);
        if opening.dice.roll(6) == 0 {
            let line = shown(mutator, name);
            opening.log.push(line);
            continue;
        }
        let blocks = mutator
            .fetch(&opening.blocks)
            .as_object()
            .expect("the array");
        let held = mutator
            .heap
            .array_element(blocks, slot)
            .expect("it has six");
        if held.as_object().is_some() {
            continue;
        }
        let stood = picked.compiled().is_some();
        let frame = StackFrame::of_scope(&mutator.heap, picked);
        super::held::forget_what_was_read(mutator);
        let Some((text, code)) = block_over(mutator, &frame, start) else {
            opening.log.push("none".to_owned());
            continue;
        };
        opening.log.push(text);
        opening.stood += usize::from(stood);
        super::held::forget_what_was_read(mutator);
        let captured_frame = evaluation::opened_for(mutator, &frame, &code);
        let closure = mutator.new_closure(crate::heap::NewClosure {
            code,
            captured_frame,
            copied: Vec::new(),
            feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
        });
        let blocks = mutator
            .fetch(&opening.blocks)
            .as_object()
            .expect("the array");
        assert!(
            mutator
                .heap
                .array_set_element(blocks, slot, Value::object(closure))
        );
    }
    OPENING.set(Some(opening));
}

/// Has every third frame control comes back to rebuilt.
fn rebuild_a_third(_: &mut Mutator<'_>, moment: super::held::AtReturn) -> bool {
    if moment == super::held::AtReturn::Rebuilt {
        return true;
    }
    OPENING.with_borrow_mut(|opening| {
        let opening = opening.as_mut().expect("a run opens");
        opening.returns += 1;
        opening.rebuilds && opening.returns.is_multiple_of(3)
    })
}

/// How a program is run: by the interpreter alone, in baseline code or in
/// optimized.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RunBy {
    Interpreter,
    Baseline,
    Optimized,
}

/// What the program of `seed` answers without a debugger that opens frames,
/// with one four times, and then without one again, with what was shown.
struct Opened {
    answers: Vec<i64>,
    log: Vec<String>,
    stood: usize,
    splits: Splits,
}

impl TraceSink for Splits {
    fn event(&mut self, event: &TraceEvent) {
        self.hear(event);
    }
}

/// The split's limits a program is run under, one by its seed: none, so few steps
/// that most bodies pass it, the compiler's own and none at all.
const SPLIT_LIMITS: [u32; 4] = [0, 12, SPLIT_LIMIT, u32::MAX];

fn run_opened(
    (seed, left_out): (u64, &LeftOut),
    lowering: Lowering,
    (run_by, mode, rebuilds): (RunBy, Option<StressMode>, bool),
) -> Opened {
    let depth = i64::try_from(depth(seed)).expect("it is small");
    let mut subject = Subject::new(
        &program(seed, left_out).source,
        lowering,
        run_by == RunBy::Optimized,
    );
    let values = (subject.interpreter).load_module(
        &crate::resolve(
            ns_syntax::parse(VALUES).expect("it parses"),
            VALUES.into(),
            crate::SourceOrigin::File("values.ns".into()),
        )
        .unwrap_or_else(|_| panic!("the module resolves")),
    );
    let values = expect_ok(subject.interpreter.instantiate(&values, &[]), "Values");
    let handed =
        (subject.interpreter).send(&subject.instance, Symbol::intern("values:"), &[values]);
    expect_ok(handed, "values:");
    // The frames are looked for on the stack, which a suspension takes apart.
    subject
        .interpreter
        .set_stress(StressMode::SuspendFrames, false);
    // Under one, every variable is kept.
    let _debugger = attach_unattended(&mut subject.interpreter);
    subject
        .interpreter
        .set_jit_enabled(run_by != RunBy::Interpreter);
    let blocks = subject.interpreter.enter(|mutator| {
        let class = mutator.builtin_class(crate::BuiltinClass::Array);
        let blocks = mutator.heap.allocate_array(class, &[Value::nil(); KEPT]);
        mutator.stash(Value::object(blocks))
    });
    let handed = std::slice::from_ref(&blocks);
    let taken = (subject.interpreter).send(&subject.instance, Symbol::intern("take:"), handed);
    expect_ok(taken, "take:");
    let splits = Splits::default();
    subject.interpreter.set_trace(
        TraceSettings {
            categories: TraceCategories::default().with(TraceCategory::Inlining),
            filter: TraceFilter::everything(),
            printing: Printing::default(),
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(splits.clone()),
    );
    let plain = subject.send("runAfresh:", depth).answer;
    subject.warm("runAfresh:", depth, plain);
    if let Some(mode) = mode {
        subject.interpreter.set_stress(mode, true);
    }
    OPENING.set(Some(Opening {
        dice: Dice(seed ^ 991),
        blocks,
        log: Vec::new(),
        returns: 0,
        openings: 0,
        rebuilds,
        stood: 0,
    }));
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = Some(read_and_open);
        mutator.jit.searches_stand = seed.is_multiple_of(2);
        mutator.jit.rebuild_at_return = Some(rebuild_a_third);
    });
    let mut answers = vec![plain];
    for _ in 0..4 {
        OPENING.with_borrow_mut(|opening| {
            opening.as_mut().expect("it is there").openings = OPENINGS;
        });
        answers.push(subject.send("runAfresh:", depth).answer);
    }
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = None;
        mutator.jit.rebuild_at_return = None;
        assert!(super::held::holds_nothing(mutator));
    });
    answers.push(subject.send("runAfresh:", depth).answer);
    let opening = OPENING.take().expect("it is there");
    Opened {
        answers,
        log: opening.log,
        stood: opening.stood,
        splits,
    }
}

crate::for_each_lowering! {
    /// Programs whose frames stand in every kind of call are read and opened at
    /// each signal, at random depths, with a block over a frame's variables run
    /// while the frame stands and after it returned: each answers what it does
    /// interpreted, and shows the same of its frames, in either tier, whether or
    /// not the frames are rebuilt in between, and under collections, moves and
    /// callers that leave their code.
    // spec: vm.activation.registers-apart
    // spec: vm.machine.standing-frames
    // spec: vm.machine.written-frame-goes-on-interpreted
    fn a_generated_program_opened_at_every_depth_answers_as_interpreted(lowering) {
        const MODES: [StressMode; 5] = [
            StressMode::MoveObjects,
            StressMode::CollectHeap,
            StressMode::CollectNursery,
            StressMode::LeaveCallers,
            StressMode::CompactCode,
        ];
        let test: &'static str = match lowering {
            Lowering::Optimized => {
                "a_generated_program_opened_at_every_depth_answers_as_interpreted::optimized"
            }
            Lowering::Reference => {
                "a_generated_program_opened_at_every_depth_answers_as_interpreted::reference"
            }
        };
        let written = std::sync::atomic::AtomicUsize::new(0);
        let seeds = Seeds::chosen_or(SEEDS);
        let stood = check_each(test, &seeds, |seed, left_out| {
            let program = (seed, left_out);
            let limit = SPLIT_LIMITS[Dice::new(seed ^ 0x5911).roll(SPLIT_LIMITS.len())];
            let _limit = SplitUpTo::new(limit);
            let expected = run_opened(program, lowering, (RunBy::Interpreter, None, false));
            if expected.answers[0] != expected.answers[1] {
                written.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            // The modes are a debug build's.
            let mode = MODES[usize::try_from(seed % 5).expect("small")];
            let mode = cfg!(debug_assertions).then_some(mode);
            let mut reached = 0;
            let mut happened = Vec::new();
            for ran in [
                (RunBy::Optimized, None, false),
                (RunBy::Optimized, None, true),
                (RunBy::Optimized, mode, false),
                (RunBy::Optimized, mode, true),
                (RunBy::Baseline, None, false),
            ] {
                let opened = run_opened(program, lowering, ran);
                let mut logs = opened.log.iter().zip(&expected.log);
                if let Some(line) = logs.position(|(shown, expected)| shown != expected) {
                    return Err(format!(
                        "{ran:?}: line {line} shown {}, expected {}, after\n{}",
                        opened.log[line],
                        expected.log[line],
                        opened.log[line.saturating_sub(6)..line].join("\n")
                    ));
                }
                if opened.answers != expected.answers {
                    return Err(format!(
                        "{ran:?}: answered {:?}, expected {:?}",
                        opened.answers, expected.answers
                    ));
                }
                if ran == (RunBy::Optimized, None, false) {
                    happened.push(opened.splits.over_limit());
                    happened.push(opened.splits.split());
                }
                reached += u64::try_from(opened.stood).expect("few");
            }
            Ok(Passed { reached, happened, ..Passed::default() })
        });
        let written = written.into_inner();
        println!(
            "{stood} frames stood in optimized code as they were opened, \
             {written} programs answered otherwise for a block that wrote"
        );
        if !seeds.have_to_reach() {
            return;
        }
        // A block that writes makes the program answer something else.
        assert!(written >= 3, "{written}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(stood > 0);
        }
    }
}

/// The seeds of the programs whose ways every run of the suite parts, chosen for
/// nothing: what is known is pinned by a test of its own, and what is not is
/// found by the many fresh seeds of the nights in time.
const PARTED_SEEDS: std::ops::Range<u64> = 5100..5106;

/// The program of a seed whose callee that never leaves its caller reads the
/// block it is given before it makes one of its own, where the condition is no
/// Boolean, and not after: what the block copied is dropped there.
fn reading_a_block_before_a_making(seed: u64, left_out: &LeftOut) -> String {
    let replaced = |source: String, written: &str, instead: &str| {
        assert_eq!(source.matches(written).count(), 1, "{written}");
        source.replace(written, instead)
    };
    let source = program(seed, left_out).source;
    let source = replaced(
        source,
        "with: first with: second = (^second)",
        "with: first with: second = (
          | own ::= 1. |
          condition = 7 ifTrue: [^action value: 0].
          condition ifTrue: [own:: own + 1].
          ^second + own)",
    );
    replaced(
        source,
        "with: condition with: 7 with: sum]",
        "with: (self mostly: i of: turn or: passer) with: 7 with: sum]",
    )
}

/// What `source`'s program answers without a debugger, under which every variable
/// is kept: once, and then in the code that made optimized.
fn answers_of(source: &str, depth: u64, lowering: Lowering, run_by: RunBy) -> Vec<i64> {
    let depth = i64::try_from(depth).expect("it is small");
    let mut subject = Subject::new(source, lowering, run_by == RunBy::Optimized);
    (subject.interpreter).set_jit_enabled(run_by != RunBy::Interpreter);
    let plain = subject.send("runAfresh:", depth).answer;
    subject.warm("runAfresh:", depth, plain);
    let again = (0..3).map(|_| subject.send("runAfresh:", depth).answer);
    std::iter::once(plain)
        .chain(again.collect::<Vec<_>>())
        .collect()
}

crate::for_each_lowering! {
    /// Programs whose compiles part ways and bring them together at random
    /// (`split::random_ways`) answer what they do
    /// interpreted, and every fourth shows the same of its frames where a debugger
    /// opens them; a debug build verifies each graph and each allocation besides.
    // spec: vm.machine.shared-variable-in-its-slot
    // spec: vm.activation.registers-apart
    // spec: runtime.memory.variable-lifetime
    fn a_generated_program_with_ways_parted_at_random_answers_as_interpreted(lowering) {
        let test: &'static str = match lowering {
            Lowering::Optimized => {
                "a_generated_program_with_ways_parted_at_random_answers_as_interpreted::optimized"
            }
            Lowering::Reference => {
                "a_generated_program_with_ways_parted_at_random_answers_as_interpreted::reference"
            }
        };
        let seeds = Seeds::chosen_or(PARTED_SEEDS);
        let altered = check_each(test, &seeds, |seed, left_out| {
            let source = reading_a_block_before_a_making(seed, left_out);
            let depth = depth(seed);
            let expected = answers_of(&source, depth, lowering, RunBy::Interpreter);
            let ways = RandomWays::new(seed);
            let answers = answers_of(&source, depth, lowering, RunBy::Optimized);
            if answers != expected {
                return Err(format!("answered {answers:?}, expected {expected:?}"));
            }
            if seed % 4 == 0 {
                let program = (seed, left_out);
                let expected = run_opened(program, lowering, (RunBy::Interpreter, None, false));
                let opened = run_opened(program, lowering, (RunBy::Optimized, None, seed % 8 == 0));
                if (&opened.answers, &opened.log) != (&expected.answers, &expected.log) {
                    return Err(format!(
                        "opened: answered {:?}, expected {:?}, shown the same: {}",
                        opened.answers,
                        expected.answers,
                        opened.log == expected.log
                    ));
                }
            }
            Ok(Passed {
                reached: u64::try_from(ways.altered()).expect("few"),
                ..Passed::default()
            })
        });
        println!("{altered} compiles altered");
        // In the reference lowering a conditional is a send of blocks, and ways
        // meet almost nowhere but at a loop's head, where none are parted.
        let is_optimized = lowering == Lowering::Optimized;
        if is_optimized && seeds.have_to_reach() && !a_stress_mode_is_on() {
            assert!(altered > 0);
        }
    }
}

/// An inlined block that signals and then returns from its home.
const RETURNS_FROM_AN_INLINED_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      once: block = (^(block value: 1) + 1)

      down: count = (
        | first ::= count. second ::= 2. third ::= 3. |
        HEAVY
        self once: [:each |
          | own ::= each. fourth ::= 1. fifth ::= 2. |
          own:: own + Exception new signal.
          ^own + first + second + third + fourth + fifth].
        ^0
      )

      public run: count = (
        ^[(self down: count) + 0] on: Exception do: [:signalled | signalled resume: 7]
      )
    ) : ()
"};

/// `down:` goes on interpreted after its first signal, where a debugger opens it,
/// and its sends of `on:do:` run machine code, whose frames lie on its slots at the
/// signals after that.
const INTERPRETED_BELOW_MACHINE_CODE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      of: first of: second of: third = (self yourself. ^first + second + third)

      deep: count = (Exception new signal. ZeroDivide new signal. ^count)

      down: count = (
        | first ::= count. second ::= 2. third ::= 3. unused ::= 0. |
        HEAVY
        first:: Exception new signal.
        first:: self of: second of: third of: (
          self of: second of: third of: (self of: second of: third of: first)).
        second:: [self deep: count] on: ZeroDivide do: [:divided | divided return: 40].
        third:: [self deep: count] on: ZeroDivide do: [:divided | divided return: 41].
        ^first + second + third
      )

      public run: count = (
        ^[(self down: count) + 0] on: Exception do: [:signalled | signalled resume: 7]
      )
    ) : ()
"};

thread_local! {
    /// The body of `down:`, which the frames opened run or were made in.
    static DOWN: std::cell::RefCell<Option<std::rc::Rc<crate::bytecode::CompiledCode>>> =
        const { std::cell::RefCell::new(None) };
}

/// Opens each frame of `down:` there is and each of a block it makes.
fn open_down(mutator: &mut Mutator<'_>) {
    let down = DOWN.with_borrow(Clone::clone).expect("it is there");
    for scope in all_scopes(mutator) {
        let code = scope.code(&mutator.heap);
        let of_down = std::rc::Rc::ptr_eq(&code, &down)
            || (down.body().created_blocks()).any(|block| std::rc::Rc::ptr_eq(block.code, &code));
        if of_down {
            super::held::opened(mutator, scope);
        }
    }
}

crate::for_each_lowering! {
    /// A block the code inlined still returns from its home after its frame was set
    /// apart and rebuilt, and a frame opened below one of machine code keeps every
    /// word that frame lies on.
    // spec: vm.activation.registers-apart
    // spec: vm.machine.standing-frames
    fn a_frame_opened_goes_on_as_it_was(lowering) {
        searching_each_way(|| {
            for source in [RETURNS_FROM_AN_INLINED_BLOCK, INTERPRETED_BELOW_MACHINE_CODE] {
                let source = source.replace("HEAVY", &"self yourself. ".repeat(60));
                let mut interpreted = Subject::new(&source, lowering, false);
                interpreted.interpreter.set_jit_enabled(false);
                let expected = interpreted.send("run:", 5).answer;
                let mut subject = Subject::new(&source, lowering, true);
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                let _debugger = attach_unattended(&mut subject.interpreter);
                subject.warm("run:", 5, expected);
                DOWN.set(Some(body(&mut subject, "down:")));
                (subject.interpreter).enter(|mutator| mutator.jit.before_search = Some(open_down));
                for _ in 0..3 {
                    assert_eq!(subject.send("run:", 5).answer, expected, "{source}");
                }
                subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                DOWN.set(None);
            }
        });
    }
}

/// `turning:` makes no block and turns a loop, in which it reads what a block of
/// an evaluation wrote into its variable.
const LOOPS_WITHOUT_A_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (| kept ::= nil. |) (
      class Asked = Exception new () ()

      public take: blocks = (
        kept:: blocks. kept at: 1 put: [[0]]. ^0)

      turning: count = (
        | turn ::= 0. seen ::= 1. sum ::= 0. |
        Asked new signal.
        [turn < count] whileTrue: [
          turn:: turn + 1.
          (kept at: 1) value value.
          sum:: sum + seen].
        ^sum
      )

      public run: count = (
        ^[(self turning: count) + 0] on: Asked do: [:signalled | signalled resume: 7]
      )
    ) : ()
"};

/// Has the array hold an evaluation that answers a block, which writes `seen`,
/// over the frame of `turning:` there is, where
/// its first signal is, as a debugger's evaluation makes one.
fn write_seen(mutator: &mut Mutator<'_>) {
    let turning = DOWN.with_borrow(Clone::clone).expect("it is there");
    let opening = OPENING.take().expect("a run opens");
    let scope = all_scopes(mutator)
        .into_iter()
        .find(|scope| std::rc::Rc::ptr_eq(&scope.code(&mutator.heap), &turning));
    if let Some(scope) = scope {
        let frame = StackFrame::of_scope(&mutator.heap, scope);
        super::held::forget_what_was_read(mutator);
        let text = "[seen:: turn]";
        let compiled = evaluation::compile_with(mutator, &frame, text, &[], |_, dialect| {
            evaluation::parsed(text, dialect)
        });
        let code = compiled.unwrap_or_else(|_| panic!("it compiles")).code;
        super::held::forget_what_was_read(mutator);
        let captured_frame = evaluation::opened_for(mutator, &frame, &code);
        let closure = mutator.new_closure(crate::heap::NewClosure {
            code,
            captured_frame,
            copied: Vec::new(),
            feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
        });
        let blocks = mutator.fetch(&opening.blocks).as_object();
        let blocks = blocks.expect("the array");
        assert!((mutator.heap).array_set_element(blocks, 0, Value::object(closure)));
    }
    OPENING.set(Some(opening));
}

crate::for_each_lowering! {
    /// A block of an evaluation shares the variables of a frame whose body makes
    /// no block: optimized code the frame enters at a loop reads what the block
    /// wrote, whether the ways of its scope are kept apart or not.
    // spec: vm.machine.shared-variable-in-its-slot
    // spec: vm.activation.evaluation-retains-reached-frames
    fn a_loop_reads_what_an_evaluations_block_writes(lowering) {
        searching_each_way(|| {
            for limit in [None, Some(0)] {
                let _limit = limit.map(crate::jit::optimizing::plan::SplitUpTo::new);
                let mut subject = Subject::new(LOOPS_WITHOUT_A_BLOCK, lowering, true);
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                let _debugger = attach_unattended(&mut subject.interpreter);
                let blocks = subject.interpreter.enter(|mutator| {
                    let class = mutator.builtin_class(crate::BuiltinClass::Array);
                    let blocks = mutator.heap.allocate_array(class, &[Value::nil()]);
                    mutator.stash(Value::object(blocks))
                });
                let handed = std::slice::from_ref(&blocks);
                let taken =
                    (subject.interpreter).send(&subject.instance, Symbol::intern("take:"), handed);
                expect_ok(taken, "take:");
                // The block handed to it at first writes nothing.
                subject.warm("run:", 2_000, 2_000);
                DOWN.set(Some(body(&mut subject, "turning:")));
                OPENING.set(Some(Opening {
                    dice: Dice(1),
                    blocks,
                    log: Vec::new(),
                    returns: 0,
                    openings: 0,
                    rebuilds: false,
                    stood: 0,
                }));
                (subject.interpreter).enter(|mutator| mutator.jit.before_search = Some(write_seen));
                for _ in 0..8 {
                    assert_eq!(subject.send("run:", 2_000).answer, 2_001_000, "{limit:?}");
                }
                subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                DOWN.set(None);
                OPENING.set(None);
            }
        });
    }
}
