//! Frames that stand in machine code, read and opened by a debugger in programs
//! made from a seed: what the program answers, what is shown of its frames and
//! what a block made over one of them reads and writes is what the interpreter
//! alone gives.

use super::leaving_tests::body;
use super::standing_tests::{Subject, a_stress_mode_is_on, expect_ok};
use crate::debugger::{evaluation, stack::StackFrame};
use crate::heap::walk::{RunningScope, ScopeCursor};
use crate::interpreter::Mutator;
use crate::{Lowering, Root, StressMode, Symbol, Value};
use indoc::indoc;
use std::fmt::Write;

#[path = "../../tests/support/opened_programs.rs"]
mod programs;
use programs::{BLOCKS, Dice, KEPT, MOST_METHODS, SEEDS, depth, program};

/// What a debugger does at each search for a handler.
struct Opening {
    dice: Dice,
    /// The array the program takes the blocks from.
    blocks: Root,
    /// Where each frame stood and what was shown of it.
    log: Vec<String>,
    returns: usize,
    /// Whether every third search has the frames rebuilt that stand.
    rebuilds: bool,
    /// How many of the frames opened stood in optimized code.
    stood: usize,
}

thread_local! {
    static OPENING: std::cell::RefCell<Option<Opening>> = const { std::cell::RefCell::new(None) };
}

/// Every scope there is, innermost first, each read.
fn all_scopes<'gc>(mutator: &mut Mutator<'gc>) -> Vec<ScopeCursor<'gc>> {
    let innermost = ScopeCursor::innermost(&mutator.heap).expect("it runs");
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
/// `name` has, compiled there: every name the program declares with a digit.
fn block_over(
    mutator: &mut Mutator<'_>,
    frame: &StackFrame,
    start: usize,
) -> Option<(String, std::rc::Rc<crate::bytecode::CompiledCode>)> {
    let every = BLOCKS.len() * MOST_METHODS;
    (0..every).find_map(|tried| {
        let tried = (start + tried) % every;
        let (method, block) = (tried / BLOCKS.len(), BLOCKS[tried % BLOCKS.len()]);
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
}

fn run_opened(
    seed: u64,
    lowering: Lowering,
    (run_by, mode, rebuilds): (RunBy, Option<StressMode>, bool),
) -> Opened {
    let depth = i64::try_from(depth(seed)).expect("it is small");
    let mut subject = Subject::new(&program(seed), lowering, run_by == RunBy::Optimized);
    // The frames are looked for on the stack, which a suspension takes apart.
    subject
        .interpreter
        .set_stress(StressMode::SuspendFrames, false);
    // Under one, every variable is kept.
    let _debugger = subject.interpreter.attach_debugger();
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
    let plain = subject.send("run:", depth).answer;
    subject.warm("run:", depth, plain);
    if let Some(mode) = mode {
        subject.interpreter.set_stress(mode, true);
    }
    OPENING.set(Some(Opening {
        dice: Dice(seed ^ 991),
        blocks,
        log: Vec::new(),
        returns: 0,
        rebuilds,
        stood: 0,
    }));
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = Some(read_and_open);
        mutator.jit.rebuild_at_return = Some(rebuild_a_third);
    });
    let mut answers = vec![plain];
    for _ in 0..4 {
        answers.push(subject.send("run:", depth).answer);
    }
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = None;
        mutator.jit.rebuild_at_return = None;
        assert!(super::held::holds_nothing(mutator));
    });
    answers.push(subject.send("run:", depth).answer);
    let opening = OPENING.take().expect("it is there");
    Opened {
        answers,
        log: opening.log,
        stood: opening.stood,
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
        let (mut stood, mut written) = (0, 0);
        for seed in SEEDS {
            let expected = run_opened(seed, lowering, (RunBy::Interpreter, None, false));
            written += usize::from(expected.answers[0] != expected.answers[1]);
            let mode = MODES[usize::try_from(seed).expect("small") % MODES.len()];
            for ran in [
                (RunBy::Optimized, None, false),
                (RunBy::Optimized, None, true),
                (RunBy::Optimized, Some(mode), false),
                (RunBy::Optimized, Some(mode), true),
                (RunBy::Baseline, None, false),
            ] {
                let opened = run_opened(seed, lowering, ran);
                let context = format!("seed {seed}, {ran:?}");
                for (shown, expected) in opened.log.iter().zip(&expected.log) {
                    assert_eq!(shown, expected, "{context}");
                }
                assert_eq!(opened.answers, expected.answers, "{context}");
                stood += opened.stood;
            }
        }
        // A block that writes makes the program answer something else.
        assert!(written >= 8, "{written}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(stood > 0);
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
        for source in [RETURNS_FROM_AN_INLINED_BLOCK, INTERPRETED_BELOW_MACHINE_CODE] {
            let source = source.replace("HEAVY", &"self yourself. ".repeat(60));
            let mut interpreted = Subject::new(&source, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let expected = interpreted.send("run:", 5).answer;
            let mut subject = Subject::new(&source, lowering, true);
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            let _debugger = subject.interpreter.attach_debugger();
            subject.warm("run:", 5, expected);
            DOWN.set(Some(body(&mut subject, "down:")));
            (subject.interpreter).enter(|mutator| mutator.jit.before_search = Some(open_down));
            for _ in 0..3 {
                assert_eq!(subject.send("run:", 5).answer, expected, "{source}");
            }
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            DOWN.set(None);
        }
    }
}
