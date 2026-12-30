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

/// The seeds of the programs held here, each of which has a shape the others do
/// not: which are run, and nothing else, decides what is covered.
const SEEDS: std::ops::Range<u64> = 1..13;

/// How many blocks made over frames a program keeps at a time.
const KEPT: usize = 6;

/// Numbers from a seed, the same at every run.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Dice {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 77);
        for _ in 0..4 {
            dice.roll(2);
        }
        dice
    }

    fn roll(&mut self, sides: usize) -> usize {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).expect("31 bits") % sides
    }
}

/// How a method of a generated program calls the next, `NEXT`; `#` is the
/// method's number, which each of its variables ends in.
const CALLS: [&str; 9] = [
    "b#:: NEXT.",
    "b#:: self once: [:x# | | y# ::= x# + d. | y#:: y# + NEXT. a#:: a# + 1. y#].",
    "d >= 0
        ifTrue: [| z# ::= {d}. | b#:: NEXT. a#:: a# + (z# at: 1)]
        ifFalse: [b#:: 3].",
    "b#:: [NEXT] on: ZeroDivide do: [:e | 0].",
    "b#:: [NEXT] ensure: [self note: a#].",
    "b#:: 0. j#:: 0.
      [j# < 2] whileTrue: [
        | z# ::= j# * 5. |
        j#:: j# + 1.
        j# = 2 ifTrue: [b#:: b# + NEXT].
        b#:: b# + z#].",
    "b#:: self once: [:x# |
        | y# ::= x#. |
        y#:: y# + (self once: [:w# |
          | v# ::= w# + y#. |
          v#:: v# + NEXT. b#:: v#. v# + 1]).
        y# + a#].",
    "self once: [:x# | | y# ::= x#. | y#:: y# + NEXT. ^self note: y# + a#].",
    "k#:: [:x# | x# + a# + (o# at: 1)]. b#:: NEXT. b#:: b# + (k# value: 2).",
];

/// What a debugger evaluates in a frame, `#` one of the program's methods: a
/// block over its variables, which outlives the evaluation. It copies what an inlined
/// block's temporary, `z#`, holds, whose register is another's once that block ends
/// (issue 447).
const BLOCKS: [&str; 9] = [
    "[a#:: a# + 10. a#]",
    "[f#:: f# * 2.0. a#:: a# + 1. (f# * 1.0e120) > 0.9 ifTrue: [3] ifFalse: [4]]",
    "[o#:: {(o# at: 1) + 1. 5}. o# at: 1]",
    "[b#:: b# + 100. self note: b#]",
    "[y#:: y# + 1000. y#]",
    "[v#:: v# + 1. y#:: y# + 2. v# + a#]",
    "[self note: a# + (o# at: 1)]",
    "| was ::= z#. | z#:: was. [was. a#:: a# + 5. a#]",
    "[x# + y# + a#]",
];

/// The most methods a program has.
const MOST_METHODS: usize = 6;

/// A program of two to five methods, each calling the next in one of `CALLS`'
/// ways and holding a `Float` nobody made an object of, an array and numbers
/// across it, the last recursing into one of them, until `bottom:` signals.
/// After each signal the program runs the blocks the debugger made and handed it,
/// and keeps what each answers, a block over the frame's variables, which it runs
/// at once, again at the next signal and once more when every frame returned. What
/// it answers says what each variable held.
fn program(seed: u64) -> String {
    let mut dice = Dice::new(seed);
    let count = 2 + dice.roll(MOST_METHODS - 2);
    let mut methods = String::new();
    for method in 0..count {
        let next = if method + 1 < count {
            format!("(self m{}: d)", method + 1)
        } else {
            let again = dice.roll(count);
            format!("(d > 0 ifTrue: [self m{again}: d - 1] ifFalse: [self bottom: d])")
        };
        // Too heavy to inline, or not.
        let heavy = "self yourself. ".repeat(if dice.roll(3) == 0 { 40 } else { 0 });
        let call = CALLS[dice.roll(CALLS.len())].replace("NEXT", &next);
        let body = format!(
            "
    m#: d = (
      | a# ::= d * 3 + #. f# ::= 0.5. o# ::= {{d. #}}. b# ::= 0. j# ::= 0. k# ::= nil. |
      {heavy}
      f#:: f# * 1.0e-120.
      {call}
      (f# * 1.0e120) > 0.7 ifTrue: [self note: 19].
      (f# * 1.0e120) > 1.7 ifTrue: [self note: 23].
      ^self note: a# + b# + j# + ((o# at: 1) * 7)
    )
"
        );
        methods += &body.replace('#', &method.to_string());
    }
    GENERATED.replace("METHODS", &methods)
}

const GENERATED: &str = "
  class Subject usingPlatform: platform = Object new (
    | made ::= nil. kept = Array new: 6. log ::= 0. |
  ) (
    note: value = (log:: (log * 31 + value) \\\\ 1000003. ^value \\\\ 100003)
    once: block = (^(block value: 1) + 1)
    runMade = (
      | index ::= 1. block |
      [index <= 6] whileTrue: [
        block:: made at: index.
        block isNil ifFalse: [
          made at: index put: nil.
          (kept at: index) isNil ifFalse: [self note: (kept at: index) value].
          kept at: index put: block value.
          self note: (kept at: index) value].
        index:: index + 1].
      ^0
    )
    runKept = (
      | index ::= 1. |
      [index <= 6] whileTrue: [
        (kept at: index) isNil ifFalse: [self note: (kept at: index) value].
        kept at: index put: nil. made at: index put: nil.
        index:: index + 1].
      ^0
    )
    bottom: d = (
      | answer |
      answer:: Exception new signal.
      self runMade.
      answer:: answer + Exception new signal.
      self runMade.
      ^answer
    )
METHODS
    public take: handed = (made:: handed. ^0)
    public run: value = (
      | answer |
      log:: 0.
      answer:: [(self m0: value) + 0] on: Exception do: [:signalled | signalled resume: 7].
      self runKept.
      ^answer * 1000003 + log
    )
  ) : ()
";

/// What a debugger does at each search for a handler.
struct Opening {
    dice: Dice,
    /// The array the program takes the blocks from.
    blocks: Root,
    /// Where each frame stood and what was shown of it.
    log: Vec<String>,
    searches: usize,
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
    opening.searches += 1;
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
    if opening.rebuilds && opening.searches.is_multiple_of(3) {
        super::held::settle(mutator);
    }
    OPENING.set(Some(opening));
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
    let depth = 1 + i64::try_from(seed % 3).expect("it is small");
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
        searches: 0,
        rebuilds,
        stood: 0,
    }));
    (subject.interpreter).enter(|mutator| mutator.jit.before_search = Some(read_and_open));
    let mut answers = vec![plain];
    for _ in 0..4 {
        answers.push(subject.send("run:", depth).answer);
    }
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = None;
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
