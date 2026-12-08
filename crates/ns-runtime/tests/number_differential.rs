//! Generated arithmetic run optimized and interpreted, the printed results
//! compared line for line (`docs/design/execution.md`, "Numbers"): what
//! machine code computes on a number -- unboxed in a float register, kept
//! in the raw area across a send, boxed into an `Array` or a slot, checked
//! at a loop's entry -- is what the interpreter's leaves compute, at the
//! bounds of every representation a number has; and a number stored into
//! a `WeakArray` is the very object the frame goes on holding.
//!
//! The methods are drawn from a fixed seed, so a failure is reproducible:
//! the assertion names the method whose lines differ and prints its
//! source.
#![cfg(ns_jit)]

use indoc::{formatdoc, indoc};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;

use ns_runtime::{HostResult, HostSignal, Interpreter, Root, SourceOrigin, Symbol, ValueKind};

/// How many methods the program holds.
const METHOD_COUNT: usize = 200;

/// How many times each method is sent, over all its arguments.
const SENDS_PER_METHOD: usize = 3000;

/// The seed every method is drawn from.
const SEED: u64 = 0x5EED_F10A_7000_0009;

/// How many methods past `METHOD_COUNT` store into a `WeakArray`, drawn
/// from a seed of their own so that the others stay as they were.
const WEAK_METHOD_COUNT: usize = 40;

/// The seed the methods that store into a `WeakArray` are drawn from.
const WEAK_SEED: u64 = 0x5EED_F10A_7000_0010;

/// SplitMix64: a small generator whose sequence a seed fixes, so that the
/// program is the same in every run and on every platform.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// A number from 0 to `bound - 1`.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).expect("a bound fits")).expect("fits")
    }

    /// A number from `low` to `high`, both included.
    fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    /// True `percent` times in a hundred.
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// A double's literal: the shortest text that reads back as it, with a
/// fraction, so that it is no integer's literal.
fn float_literal(value: f64) -> String {
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').expect("`{:e}` writes an exponent");
    let mantissa = if mantissa.contains('.') {
        mantissa.to_owned()
    } else {
        format!("{mantissa}.0")
    };
    format!("({mantissa}e{exponent})")
}

/// The operands, each a Newspeak expression: `SmallInteger`s at 0, ±1 and
/// their bounds' neighbourhood, `LargeInteger`s just past them and at the
/// 64-bit boundaries, `SmallFloat64`s at the bounds of their exponent
/// range (897 and 1151) and the boxed `Float`s just outside it, both
/// zeros, the infinities and a NaN.
fn operands() -> Vec<String> {
    const SMALL_EXPONENT_LOW: u64 = 897;
    const SMALL_EXPONENT_HIGH: u64 = 1151;
    const MANTISSA: u64 = (1 << 52) - 1;
    const SIGN: u64 = 1 << 63;
    let mut operands: Vec<String> = [
        "0",
        "1",
        "-1",
        "576460752303423488",
        "-576460752303423488",
        "1152921504606846975",
        "-1152921504606846975",
        "1152921504606846976",
        "-1152921504606846976",
        "9223372036854775808",
        "-9223372036854775808",
        "18446744073709551616",
        "-18446744073709551616",
        "0.0",
        "-0.0",
        "Float infinity",
        "Float negativeInfinity",
        "Float nan",
        "1.5",
        "-2.25",
    ]
    .iter()
    .map(|text| (*text).to_owned())
    .collect();
    let bits = [
        // The SmallFloat64 range's ends.
        SMALL_EXPONENT_LOW << 52,
        (SMALL_EXPONENT_HIGH << 52) | MANTISSA,
        // Just outside it: boxed.
        (SMALL_EXPONENT_LOW - 1) << 52,
        (SMALL_EXPONENT_HIGH + 1) << 52,
        ((SMALL_EXPONENT_LOW - 2) << 52) | MANTISSA,
    ];
    for word in bits {
        operands.push(float_literal(f64::from_bits(word)));
        operands.push(float_literal(f64::from_bits(word | SIGN)));
    }
    operands
}

/// The literals a method writes inline, besides the operands.
const SMALL_LITERALS: &[&str] = &["2", "3", "0.5", "1.5", "-2.0", "1", "0.1"];

const BINARY: &[&str] = &["+", "-", "*", "/"];
const UNARY: &[&str] = &["sqrt", "negated", "abs", "floor", "asFloat"];
const COMPARISONS: &[&str] = &["<", "="];

/// What a method is made of.
#[derive(Clone, Copy)]
enum Shape {
    /// One expression.
    Straight,
    /// A loop whose accumulator, a phi, starts as an integer, a float or
    /// an argument, a send of a factory -- a frame node -- in some.
    Loop,
    /// Values computed before a send of a factory and read after it.
    AcrossSend,
    /// A loop storing its accumulator into an `Array` or a slot.
    Store,
}

struct Generator {
    random: Random,
    operands: Vec<String>,
}

impl Generator {
    /// An expression of exactly `operations` operations over `names`.
    fn expression(&mut self, operations: usize, names: &[&str]) -> String {
        if operations == 0 {
            return self.leaf(names);
        }
        match self.random.below(10) {
            0..=2 => {
                let operand = self.expression(operations - 1, names);
                let unary = self.random.pick(UNARY);
                format!("({operand} {unary})")
            }
            3..=7 => {
                let left_count = self.random.below(operations);
                let left = self.expression(left_count, names);
                let right = self.expression(operations - 1 - left_count, names);
                let binary = self.random.pick(BINARY);
                format!("({left} {binary} {right})")
            }
            _ => {
                let mut counts = [0_usize; 4];
                for _ in 0..operations - 1 {
                    counts[self.random.below(4)] += 1;
                }
                let left = self.expression(counts[0], names);
                let right = self.expression(counts[1], names);
                let chosen = self.expression(counts[2], names);
                let other = self.expression(counts[3], names);
                let comparison = self.random.pick(COMPARISONS);
                format!("(({left} {comparison} {right}) ifTrue: [{chosen}] ifFalse: [{other}])")
            }
        }
    }

    fn leaf(&mut self, names: &[&str]) -> String {
        match self.random.below(10) {
            0..=6 => (*self.random.pick(names)).to_owned(),
            7 | 8 => (*self.random.pick(SMALL_LITERALS)).to_owned(),
            _ => {
                let operand = self.random.pick(&self.operands).clone();
                format!("({operand})")
            }
        }
    }

    /// The accumulator's first value.
    fn start(&mut self) -> String {
        (*self.random.pick(&["0", "0.0", "a", "1.5", "b"])).to_owned()
    }

    /// The body of a method that stores its loop's accumulator into the
    /// module's `WeakArray` each turn and, past a send of a factory -- a
    /// frame node, at which a collection may run -- answers whether the
    /// array holds the very object the accumulator does, and the
    /// accumulator: a number the code holds unboxed stands for one object,
    /// which the array keeps while the frame does.
    fn weak_body(&mut self) -> String {
        let names = &["a", "b", "c", "accumulator"];
        let start = self.start();
        let turns = self.random.between(1, 4);
        let binary = self.random.pick(BINARY);
        let operations = self.random.between(2, 6);
        let operand = self.expression(operations - 1, names);
        format!(
            "    | accumulator ::= {start}. turn ::= 0. |\n    \
             [turn < {turns}] whileTrue: [\n      \
             accumulator:: accumulator {binary} {operand}.\n      \
             weak at: 1 put: accumulator.\n      \
             turn:: turn + 1.\n    \
             ].\n    \
             Opaque new.\n    \
             ^((weak at: 1) == accumulator) printString , ' ' , accumulator printString\n"
        )
    }

    /// The body of method `index`, which takes `a`, `b` and `c`.
    fn body(&mut self, index: usize) -> String {
        const PARAMETERS: &[&str] = &["a", "b", "c"];
        let shape = *self.random.pick(&[
            Shape::Straight,
            Shape::Loop,
            Shape::Loop,
            Shape::AcrossSend,
            Shape::Store,
            Shape::Store,
        ]);
        let operations = self.random.between(2, 6);
        match shape {
            Shape::Straight => {
                let expression = self.expression(operations, PARAMETERS);
                format!("    ^{expression}\n")
            }
            Shape::Loop => {
                let names = &["a", "b", "c", "accumulator"];
                let start = self.start();
                let turns = self.random.between(1, 4);
                let binary = self.random.pick(BINARY);
                let operand = self.expression(operations - 1, names);
                let send = if self.random.chance(50) {
                    "      Opaque new.\n"
                } else {
                    ""
                };
                format!(
                    "    | accumulator ::= {start}. turn ::= 0. |\n    \
                     [turn < {turns}] whileTrue: [\n      \
                     accumulator:: accumulator {binary} {operand}.\n\
                     {send}      \
                     turn:: turn + 1.\n    \
                     ].\n    \
                     ^accumulator\n"
                )
            }
            Shape::AcrossSend => {
                let first_count = self.random.below(operations);
                let first = self.expression(first_count, PARAMETERS);
                let second = self.expression(operations - first_count, PARAMETERS);
                let last = self.expression(1, &["first", "second", "first", "second", "a"]);
                format!(
                    "    | first second |\n    \
                     first:: {first}.\n    \
                     second:: {second}.\n    \
                     Opaque new.\n    \
                     ^{last}\n"
                )
            }
            Shape::Store => {
                let names = &["a", "b", "c", "accumulator"];
                let start = self.start();
                let turns = self.random.between(1, 5);
                let binary = self.random.pick(BINARY);
                let operand = self.expression(operations - 1, names);
                if self.random.chance(50) {
                    format!(
                        "    | store = Array new: 3. accumulator ::= {start}. turn ::= 0. |\n    \
                         [turn < {turns}] whileTrue: [\n      \
                         accumulator:: accumulator {binary} {operand}.\n      \
                         store at: turn \\\\ 3 + 1 put: accumulator.\n      \
                         turn:: turn + 1.\n    \
                         ].\n    \
                         ^(store at: 1) printString , ' ' , (store at: 2) printString , ' ' , \
                         (store at: 3) printString\n"
                    )
                } else {
                    format!(
                        "    | accumulator ::= {start}. turn ::= 0. |\n    \
                         cell{index}:: nil.\n    \
                         [turn < {turns}] whileTrue: [\n      \
                         accumulator:: accumulator {binary} {operand}.\n      \
                         cell{index}:: accumulator.\n      \
                         turn:: turn + 1.\n    \
                         ].\n    \
                         ^cell{index}\n"
                    )
                }
            }
        }
    }
}

/// The generated module, and each method's source by its index, the last
/// `WEAK_METHOD_COUNT` of them storing into a `WeakArray`. Method
/// `m<n>:with:with:` is sent by `r<n>:with:with:times:`, which appends a
/// line whenever the printed result differs from the one before, and by
/// `d<n>`, which runs it on a few arguments in turn: its first ones most
/// of the sends, so that the optimized copy speculates on them, then each
/// other, then the first again, an error ending the turn with a line of
/// its own.
fn program() -> (String, Vec<String>) {
    let mut main = Generator {
        random: Random(SEED),
        operands: operands(),
    };
    let mut weak = Generator {
        random: Random(WEAK_SEED),
        operands: operands(),
    };
    let operand_count = main.operands.len();
    let mut methods = String::new();
    let mut sources = Vec::with_capacity(METHOD_COUNT + WEAK_METHOD_COUNT);
    let mut slots = String::new();
    let mut run = String::new();
    for index in 0..METHOD_COUNT + WEAK_METHOD_COUNT {
        let (generator, body) = if index < METHOD_COUNT {
            let body = main.body(index);
            (&mut main, body)
        } else {
            let body = weak.weak_body();
            (&mut weak, body)
        };
        let method = format!("  m{index}: a with: b with: c = (\n{body}  )\n");
        sources.push(method.clone());
        let variant_count = generator.random.between(2, 4);
        let variants: Vec<String> = (0..variant_count)
            .map(|_| {
                let [first, second, third] =
                    [(); 3].map(|()| generator.random.below(operand_count) + 1);
                format!("(pool at: {first}) with: (pool at: {second}) with: (pool at: {third})")
            })
            .collect();
        let first_turn = SENDS_PER_METHOD / 2;
        let last_turn = SENDS_PER_METHOD / 6;
        let others = SENDS_PER_METHOD - first_turn - last_turn;
        let other_turn = others / (variant_count - 1);
        let mut turns = vec![(0, first_turn)];
        for variant in 1..variant_count {
            let count = if variant == variant_count - 1 {
                others - other_turn * (variant_count - 2)
            } else {
                other_turn
            };
            turns.push((variant, count));
        }
        turns.push((0, last_turn));
        assert_eq!(
            turns.iter().map(|(_, count)| count).sum::<usize>(),
            SENDS_PER_METHOD
        );
        let mut driver = String::new();
        for (turn, (variant, count)) in turns.iter().enumerate() {
            let arguments = &variants[*variant];
            writeln!(
                driver,
                "    builder writeln: 'd{index} {turn}'.\n    \
                 [self r{index}: {arguments} times: {count}]\n      \
                 on: Error\n      \
                 do: [:error | builder writeln: 'error ' , error description]."
            )
            .expect("a String takes the text");
        }
        writeln!(slots, "    cell{index} ::= nil.").expect("a String takes the text");
        write!(
            methods,
            "{method}\n  \
             r{index}: a with: b with: c times: count = (\n    \
             | turn ::= 0. last ::= nil. text |\n    \
             [turn < count] whileTrue: [\n      \
             text:: (self m{index}: a with: b with: c) printString.\n      \
             text = last ifFalse: [\n        \
             builder writeln: 'm{index} ' , turn printString , ' ' , text.\n        \
             last:: text.\n      \
             ].\n      \
             turn:: turn + 1.\n    \
             ].\n  \
             )\n\n  \
             d{index} = (\n{driver}  )\n\n"
        )
        .expect("a String takes the text");
        writeln!(run, "    self d{index}.").expect("a String takes the text");
    }
    let pool = main.operands.join(".\n      ");
    let source = format!(
        "class NumberDifferential usingPlatform: platform = (\n  \
         |\n    \
         builder = platform kernel StringBuilder new.\n    \
         weak = platform kernel WeakArray new: 1.\n    \
         pool = {{\n      {pool}.\n    }}.\n\
         {slots}  \
         |\n\
         ) (\n  \
         class Opaque = () ()\n\n\
         {methods}  \
         public run = (\n{run}    ^builder asString\n  )\n\
         )\n"
    );
    (source, sources)
}

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// What the JIT did in a run that a test holds it to.
struct Done {
    optimized_bodies: u64,
    eden_full_exits: u64,
}

/// The lines `source`'s `run` writes, and what the optimizing tier did
/// meanwhile: optimized under the optimize stress mode where `optimized`
/// says -- each body optimized at its first spend -- and otherwise
/// interpreted. In a debug build eden asks for a scavenge past a few
/// kilobytes, so that optimized code finds it full often and leaves by
/// its exit for a full eden, a `Float`'s box (`Node::FloatToTagged`)
/// among the allocations that do.
fn run(source: &str, optimized: bool) -> (Vec<String>, Done) {
    let module = ns_syntax::parse(source).expect("the program parses");
    let resolved = ns_runtime::resolve(
        module,
        Rc::from(source),
        SourceOrigin::File(PathBuf::from("number_differential.ns")),
    )
    .expect("the program resolves");
    let mut interpreter = Interpreter::bootstrap();
    // Whatever the environment says: the stress gate runs the suite once
    // with `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(optimized);
    if optimized {
        interpreter.set_optimize_stress(true);
        // A body the breakpoint or the step stress mode patched is
        // neither optimized nor inlined.
        #[cfg(debug_assertions)]
        interpreter.set_stress_breakpoints(false);
        #[cfg(debug_assertions)]
        interpreter.set_stress_step(false);
    }
    #[cfg(debug_assertions)]
    interpreter.set_scavenge_threshold(SMALL_EDEN);
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let instance = expect_ok(
        interpreter.instantiate(&class, std::slice::from_ref(&platform)),
        "instantiate",
    );
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let text = interpreter.enter(|mutator| {
        let value = mutator.fetch(&answer);
        match value.kind() {
            ValueKind::Object(object) => mutator
                .heap()
                .str_value(object)
                .expect("run answers a String"),
            _ => panic!("run answers a String"),
        }
    });
    let lines = text.lines().map(str::to_owned).collect();
    let statistics = interpreter.jit_statistics();
    let done = Done {
        optimized_bodies: statistics.optimized_bodies,
        eden_full_exits: statistics.eden_full_exits,
    };
    (lines, done)
}

/// The bytes eden holds before an allocation asks for a scavenge, in a
/// debug build's runs.
#[cfg(debug_assertions)]
const SMALL_EDEN: usize = 4096;

/// Whether the environment turns a stress mode on: several empty eden at
/// every safepoint, or keep code from running long enough to fill it.
fn a_stress_mode_is_on() -> bool {
    std::env::vars_os().any(|(name, value)| {
        name.to_string_lossy().starts_with("NS_NEXT_STRESS_") && !value.is_empty() && value != "0"
    })
}

/// The source of the method a line of `lines` before `position` names,
/// for the failure's message.
fn method_at(lines: &[String], position: usize, sources: &[String]) -> String {
    lines[..=position.min(lines.len().saturating_sub(1))]
        .iter()
        .rev()
        .find_map(|line| {
            let name = line.strip_prefix('d')?.split(' ').next()?;
            sources.get(name.parse::<usize>().ok()?).cloned()
        })
        .unwrap_or_default()
}

// spec: vm.machine.float-rows-as-leaf
// spec: semantics.number.exact
// spec: vm.machine.float-shadow
// spec: runtime.memory.weak
#[test]
fn generated_arithmetic_prints_alike_optimized_and_interpreted() {
    let (source, sources) = program();
    let (interpreted, _) = run(&source, false);
    let (optimized, done) = run(&source, true);
    if let Some(position) = (0..interpreted.len().max(optimized.len()))
        .find(|position| interpreted.get(*position) != optimized.get(*position))
    {
        panic!(
            "line {position} differs: interpreted {:?}, optimized {:?}\nin\n{}",
            interpreted.get(position),
            optimized.get(position),
            method_at(&interpreted, position, &sources)
        );
    }
    // The comparison means something only where the methods answered,
    // and were optimized.
    let answered = interpreted
        .iter()
        .filter(|line| line.starts_with('m'))
        .count();
    assert!(answered >= METHOD_COUNT, "{answered} answers");
    assert!(
        done.optimized_bodies >= u64::try_from(METHOD_COUNT).expect("fits"),
        "{} bodies optimized",
        done.optimized_bodies
    );
    // The exit for a full eden ran, the boxes of the stored floats among
    // the allocations that take it (`jit.rs`'s
    // `an_optimized_float_box_with_eden_full_exits_without_a_trap` pins the
    // box's alone).
    if cfg!(debug_assertions) && !a_stress_mode_is_on() {
        assert!(done.eden_full_exits >= 1, "no exit for a full eden");
    }
}

/// `body`, the body of `m: a with: b with: c`, sent twenty times with
/// `arguments`, the lines it prints optimized and interpreted compared:
/// the programs the generated test found wrong once, each kept here.
fn prints_alike(body: &str, arguments: &str) {
    let source = formatdoc! {"
        class Regression usingPlatform: platform = (
          |
            builder = platform kernel StringBuilder new.
          |
        ) (
          class Opaque = () ()

          m: a with: b with: c = (
        {body}
          )

          public run = (
            | turn ::= 0. |
            [turn < 20] whileTrue: [
              builder
                  writeln: ([(self m: {arguments}) printString] on: Error do: [:error | error description]).
              turn:: turn + 1.
            ].
            ^builder asString
          )
        )
    "};
    let (interpreted, _) = run(&source, false);
    let (optimized, _) = run(&source, true);
    assert_eq!(optimized, interpreted, "{source}");
}

// spec: vm.machine.registers-held-between-frame-nodes
// spec: vm.machine.float-rows-as-leaf
#[test]
fn a_loop_whose_back_edge_a_fold_removes_keeps_its_float_accumulator() {
    // The accumulator's type-case folds to its trap, which removes the
    // back edge: the loop's `Float64` phi, whose value reads past the
    // literal's load had taken, stays, converted at the former head.
    prints_alike(
        indoc! {"
            | accumulator ::= b. turn ::= 0. |
            [turn < 1] whileTrue: [
              accumulator:: accumulator / (c ifTrue: [b] ifFalse: [18446744073709551616]).
              turn:: turn + 1.
            ].
            ^accumulator
        "},
        "1 with: 1 with: false",
    );
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_read_past_a_merge_a_fold_left_one_way_in_takes_its_binding() {
    // The `sqrt` folds to a trap, which removes the back edge: the read of
    // the accumulator past the loop, which its frame word held while the
    // head joined two ways, takes the value the one way left brings.
    prints_alike(
        indoc! {"
            | accumulator ::= b. turn ::= 0. |
            [turn < 1] whileTrue: [
              accumulator:: accumulator / ((a / ((-2.0 = accumulator) ifTrue: [c] ifFalse: [1])) sqrt).
              Opaque new.
              turn:: turn + 1.
            ].
            ^accumulator
        "},
        "-1 with: Float nan with: -1152921504606846975",
    );
}

// spec: vm.machine.leaf-call-survivors
// spec: vm.machine.float-rows-as-leaf
// spec: vm.machine.float-shadow
#[test]
fn a_float_stored_into_an_array_is_tagged_again_past_the_store() {
    // The accumulator, a `Float64` a mixed phi takes tagged, is stored
    // into the array, whose barrier calls a leaf: its tagging, bound to
    // no register, is made again for the back edge past the call, where
    // it takes the shadow the first stored into the accumulator's
    // register.
    prints_alike(
        indoc! {"
            | store = Array new: 3. accumulator ::= 0. turn ::= 0. |
            [turn < 4] whileTrue: [
              accumulator:: accumulator / b.
              store at: 1 put: accumulator.
              turn:: turn + 1.
            ].
            ^store at: 1
        "},
        "1 with: 0.0 with: false",
    );
}

mod support;
