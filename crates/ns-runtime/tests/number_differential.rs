//! Generated arithmetic run optimized and interpreted, the printed results
//! compared line for line (`docs/design/execution.md`, "Numbers"): what
//! machine code computes on a number -- unboxed in a float register, kept
//! in the raw area across a send, boxed into an `Array` or a slot, checked
//! at a loop's entry -- is what the interpreter's leaves compute, at the
//! bounds of every representation a number has; and a number handed to a
//! `WeakArray` is refused as itself.
//!
//! The methods are drawn from a fixed seed, so a failure is reproducible:
//! the assertion names the method whose lines differ and prints its
//! source.
#![cfg(ns_jit)]

use indoc::{formatdoc, indoc};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;

use ns_runtime::{
    HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, StressMode, Symbol,
    ValueKind,
};

/// How many methods the program holds.
const METHOD_COUNT: usize = 200;

/// How many times each method is sent, over all its arguments.
const SENDS_PER_METHOD: usize = 3000;

/// The seed every method is drawn from.
const SEED: u64 = 0x5EED_F10A_7000_0009;

/// How many methods past `METHOD_COUNT` hand their numbers to a
/// `WeakArray`, drawn from a seed of their own so that the others stay as
/// they were.
const WEAK_METHOD_COUNT: usize = 40;

/// The seed the methods that hand numbers to a `WeakArray` are drawn from.
const WEAK_SEED: u64 = 0x5EED_F10A_7000_0010;

/// How many methods the program of loop-carried floats holds
/// (`carried_body`).
const CARRIED_METHOD_COUNT: usize = 60;

/// How many times each of those is sent, over all its arguments.
const CARRIED_SENDS_PER_METHOD: usize = 600;

/// The seed the methods of loop-carried floats are drawn from.
const CARRIED_SEED: u64 = 0x5EED_F10A_7000_0011;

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

    /// The body of a method that hands its loop's accumulator to the
    /// module's `WeakArray` each turn, which refuses every number, and,
    /// past a send of a factory -- a frame node, at which a collection may
    /// run -- answers the last refusal's text, which ends in the number
    /// the array was handed, and the accumulator.
    fn weak_body(&mut self) -> String {
        let names = &["a", "b", "c", "accumulator"];
        let start = self.start();
        let turns = self.random.between(1, 4);
        let binary = self.random.pick(BINARY);
        let operations = self.random.between(2, 6);
        let operand = self.expression(operations - 1, names);
        format!(
            "    | accumulator ::= {start}. refusal ::= nil. turn ::= 0. |\n    \
             [turn < {turns}] whileTrue: [\n      \
             accumulator:: accumulator {binary} {operand}.\n      \
             refusal:: self storeWeakly: accumulator.\n      \
             turn:: turn + 1.\n    \
             ].\n    \
             Opaque new.\n    \
             ^refusal , ' ' , accumulator printString\n"
        )
    }

    /// A `Float` a loop-carried local starts with: mostly a float, at
    /// times an argument, which may be anything.
    fn carried_start(&mut self) -> String {
        (*self
            .random
            .pick(&["1.5", "-2.25", "0.5", "0.0", "3.0e300", "b", "1.0e-300"]))
        .to_owned()
    }

    /// The body of a method whose loop carries `Float`s from one turn to
    /// the next, a send of a factory -- a frame node, across which they
    /// live in their raw slots -- in the loop or not: a rotation of two to
    /// six locals, the swap among them, each turn taking the one after it
    /// and the last the first's old value; a previous and a current value;
    /// or more accumulators than registers of either class, tagged
    /// together for the `Array` the method answers and compared with `==`
    /// before it, each tagging read again after all are made.
    fn carried_body(&mut self) -> String {
        let send = if self.random.chance(50) {
            "      Opaque new.\n"
        } else {
            ""
        };
        let turns = self.random.between(2, 6);
        let mut body = String::new();
        match self.random.below(3) {
            0 => {
                let count = self.random.between(2, 6);
                let names: Vec<String> = (1..=count).map(|number| format!("v{number}")).collect();
                let declared: Vec<String> = names
                    .iter()
                    .map(|name| format!("{name} ::= {}.", self.carried_start()))
                    .collect();
                let changed = self.random.pick(&names).clone();
                let all: Vec<&str> = names.iter().map(String::as_str).collect();
                let operations = self.random.between(0, 2);
                let operand = self.expression(operations, &all);
                let binary = self.random.pick(BINARY);
                let (first, last) = (&names[0], &names[count - 1]);
                // One local copied into another before the loop, which
                // changes one of them: the loop's entry converts the word
                // both hold, which the frame keeps as the one `Float`.
                let copied = self.random.chance(50).then(|| {
                    (
                        self.random.pick(&names).clone(),
                        self.random.pick(&names).clone(),
                    )
                });
                // `==` on a `Float` the loop holds raw, inlined with its
                // megamorphic `self = other`, a frame node that reads the
                // inlined scope's receiver from its frame's header.
                let compared = self.random.chance(50);
                writeln!(
                    body,
                    "    | {} held sum ::= 0.0. turn ::= 0. |",
                    declared.join(" ")
                )
                .expect("a String takes the text");
                if let Some((into, from)) = copied {
                    writeln!(body, "    {into}:: {from}.").expect("a String takes the text");
                }
                writeln!(body, "    [turn < {turns}] whileTrue: [")
                    .expect("a String takes the text");
                writeln!(body, "      held:: {first}.").expect("a String takes the text");
                if compared {
                    writeln!(body, "      ({first} == {last}) ifTrue: [sum:: sum + 1.0].")
                        .expect("a String takes the text");
                }
                for pair in names.windows(2) {
                    writeln!(body, "      {}:: {}.", pair[0], pair[1])
                        .expect("a String takes the text");
                }
                writeln!(body, "      {last}:: held.").expect("a String takes the text");
                writeln!(body, "      {changed}:: {changed} {binary} {operand}.")
                    .expect("a String takes the text");
                writeln!(body, "      sum:: sum + {first} + {first} + {last}.")
                    .expect("a String takes the text");
                body.push_str(send);
                writeln!(body, "      turn:: turn + 1.\n    ].").expect("a String takes the text");
                writeln!(
                    body,
                    "    ^{}",
                    printed(std::iter::once("sum").chain(names.iter().map(String::as_str)))
                )
                .expect("a String takes the text");
            }
            1 => {
                let start = self.carried_start();
                let other = self.carried_start();
                let operations = self.random.between(1, 3);
                let next = self.expression(
                    operations,
                    &["previous", "current", "previous", "current", "a"],
                );
                writeln!(
                    body,
                    "    | previous ::= {start}. current ::= {other}. turn ::= 0. |"
                )
                .expect("a String takes the text");
                writeln!(body, "    [turn < {turns}] whileTrue: [")
                    .expect("a String takes the text");
                writeln!(body, "      previous:: current.").expect("a String takes the text");
                writeln!(body, "      current:: {next}.").expect("a String takes the text");
                body.push_str(send);
                writeln!(body, "      turn:: turn + 1.\n    ].").expect("a String takes the text");
                writeln!(body, "    ^{}", printed(["previous", "current"]))
                    .expect("a String takes the text");
            }
            _ => {
                let count = self.random.between(9, 18);
                let names: Vec<String> = (1..=count).map(|number| format!("v{number}")).collect();
                let declared: Vec<String> = names
                    .iter()
                    .map(|name| format!("{name} ::= {}.", self.carried_start()))
                    .collect();
                writeln!(body, "    | {} turn ::= 0. |", declared.join(" "))
                    .expect("a String takes the text");
                writeln!(body, "    [turn < {turns}] whileTrue: [")
                    .expect("a String takes the text");
                for name in &names {
                    let binary = self.random.pick(BINARY);
                    let literal = self.random.pick(SMALL_LITERALS);
                    writeln!(body, "      {name}:: {name} {binary} {literal}.")
                        .expect("a String takes the text");
                }
                body.push_str(send);
                writeln!(body, "      turn:: turn + 1.\n    ].").expect("a String takes the text");
                // Each tagging made for the first comparisons is read again
                // by the second, so that all of them live at once.
                let mut compared: Vec<String> = names
                    .iter()
                    .map(|name| format!("{name} == {name}"))
                    .collect();
                compared.extend(
                    names
                        .iter()
                        .zip(names.iter().rev())
                        .map(|(left, right)| format!("{left} == {right}")),
                );
                writeln!(
                    body,
                    "    ^{}",
                    printed(
                        compared
                            .iter()
                            .map(|comparison| format!("({comparison})"))
                            .chain(names.iter().cloned())
                    )
                )
                .expect("a String takes the text");
            }
        }
        body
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
/// `WEAK_METHOD_COUNT` of them handing numbers to a `WeakArray`. Method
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
    assemble(
        METHOD_COUNT + WEAK_METHOD_COUNT,
        SENDS_PER_METHOD,
        |index| {
            if index < METHOD_COUNT {
                let body = main.body(index);
                (body, main.variants())
            } else {
                let body = weak.weak_body();
                (body, weak.variants())
            }
        },
    )
}

/// The module of `CARRIED_METHOD_COUNT` methods of loop-carried floats
/// (`Generator::carried_body`), made as `program` makes its own.
fn carried_program() -> (String, Vec<String>) {
    let mut carried = Generator {
        random: Random(CARRIED_SEED),
        operands: operands(),
    };
    assemble(CARRIED_METHOD_COUNT, CARRIED_SENDS_PER_METHOD, |_| {
        let body = carried.carried_body();
        (body, carried.variants())
    })
}

/// The expression that prints each of `expressions` and joins them with a
/// space, which an `Array`'s `printString` would not: it answers the
/// class's article only.
fn printed<Text: AsRef<str>>(expressions: impl IntoIterator<Item = Text>) -> String {
    expressions
        .into_iter()
        .map(|expression| format!("{} printString", expression.as_ref()))
        .collect::<Vec<_>>()
        .join(" , ' ' , ")
}

impl Generator {
    /// The arguments a method is run on: two to four lists of three
    /// operands of the module's pool.
    fn variants(&mut self) -> Vec<String> {
        let operand_count = self.operands.len();
        let variant_count = self.random.between(2, 4);
        (0..variant_count)
            .map(|_| {
                let [first, second, third] = [(); 3].map(|()| self.random.below(operand_count) + 1);
                format!("(pool at: {first}) with: (pool at: {second}) with: (pool at: {third})")
            })
            .collect()
    }
}

/// The module of `count` methods, each one's body and arguments drawn by
/// `draw` in turn, each sent `sends` times (`program`).
fn assemble(
    count: usize,
    sends: usize,
    mut draw: impl FnMut(usize) -> (String, Vec<String>),
) -> (String, Vec<String>) {
    let operands = operands();
    let mut methods = String::new();
    let mut sources = Vec::with_capacity(count);
    let mut slots = String::new();
    let mut run = String::new();
    for index in 0..count {
        let (body, variants) = draw(index);
        let variant_count = variants.len();
        let method = format!("  m{index}: a with: b with: c = (\n{body}  )\n");
        sources.push(method.clone());
        let first_turn = sends / 2;
        let last_turn = sends / 6;
        let others = sends - first_turn - last_turn;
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
        assert_eq!(turns.iter().map(|(_, count)| count).sum::<usize>(), sends);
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
    let pool = operands.join(".\n      ");
    // `warm`, which the run sends first, sends `==` to values of nine
    // classes, so that `Value`'s `==`, which sends `self = other`, finds
    // that send megamorphic: a `Float`'s `==` inlined keeps it a send, a
    // frame node of the inlined scope.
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
         storeWeakly: number = (\n    \
         ^[weak at: 1 put: number. 'accepted'] on: Error do: [:error | error messageText]\n  \
         )\n\n  \
         warm = (\n    \
         | values = {{'text'. #text. 7. 18446744073709551616. 2.5. 1 / 2. true. false. nil}}. |\n    \
         1 to: 50 do: [:round | values do: [:each | each == each]].\n  \
         )\n\n  \
         public run = (\n    self warm.\n{run}    ^builder asString\n  )\n\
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
    stands: u64,
}

/// The lines `source`'s `run` writes, and what the optimizing tier did
/// meanwhile: optimized under the stress mode `OPTIMIZE_EARLY` where
/// `optimized` says -- each body optimized at its first spend -- and otherwise
/// interpreted. In a debug build eden asks for a scavenge past a few
/// kilobytes, so that optimized code finds it full often and leaves by
/// its exit for a full eden, a `Float`'s box (`Node::FloatToTagged`)
/// among the allocations that do.
fn run(source: &str, optimized: bool) -> (Vec<String>, Done) {
    run_under(source, optimized, Lowering::Optimized)
}

/// `run` with the program's bodies compiled by `lowering`.
fn run_under(source: &str, optimized: bool, lowering: Lowering) -> (Vec<String>, Done) {
    let tier = if optimized {
        Tier::Forced
    } else {
        Tier::Interpreted
    };
    run_in(source, tier, lowering)
}

/// How a run compiles the program.
#[derive(Clone, Copy, PartialEq)]
enum Tier {
    /// Interpreted only.
    Interpreted,
    /// Each body optimized at its first spend, under the stress mode
    /// `OPTIMIZE_EARLY`.
    Forced,
    /// The same, every safepoint taking the exit, as one that does more than
    /// collect does.
    ForcedExiting,
    /// The JIT as a program meets it: a body optimized once its budget
    /// runs out, with the feedback its baseline code gathered by then --
    /// or as the environment's stress modes say.
    Natural,
}

/// `run_under` in `tier`.
fn run_in(source: &str, tier: Tier, lowering: Lowering) -> (Vec<String>, Done) {
    let optimized = tier != Tier::Interpreted;
    let module = ns_syntax::parse(source).expect("the program parses");
    let resolved = ns_runtime::resolve(
        module,
        Rc::from(source),
        SourceOrigin::File(PathBuf::from("number_differential.ns")),
    )
    .expect("the program resolves");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    // Whatever the environment says: the stress gate runs the suite once
    // with `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(optimized);
    if matches!(tier, Tier::Forced | Tier::ForcedExiting) {
        interpreter.set_stress(StressMode::OptimizeEarly, true);
    }
    interpreter.set_every_safepoint_exits(tier == Tier::ForcedExiting);
    if !optimized {
        // The interpreted run is the oracle: what it prints does not
        // depend on a stress mode, so that it runs plain and the stress
        // run's time goes to the optimized half, the one a stress mode
        // tests here.
        #[cfg(debug_assertions)]
        run_plain(&mut interpreter);
    }
    if optimized {
        // A body the stress mode `PATCH_STATEMENTS` or `STEP_DEBUGGER` patched
        // is neither optimized nor inlined.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::PatchStatements, false);
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::StepDebugger, false);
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
        stands: statistics.stands,
    };
    (lines, done)
}

/// Turns every stress mode of `interpreter` off, whatever the environment
/// says.
#[cfg(debug_assertions)]
fn run_plain(interpreter: &mut Interpreter) {
    interpreter.set_stress(StressMode::MoveObjects, false);
    interpreter.set_stress(StressMode::CollectHeap, false);
    interpreter.set_stress(StressMode::CollectNursery, false);
    interpreter.set_stress(StressMode::SuspendFrames, false);
    interpreter.set_stress(StressMode::CompactCode, false);
    interpreter.set_stress(StressMode::PauseDebugger, false);
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_stress(StressMode::ClearCaches, false);
    interpreter.set_stress(StressMode::VerifyCaches, false);
}

/// The bytes eden holds before an allocation asks for a scavenge, in a
/// debug build's runs.
#[cfg(debug_assertions)]
const SMALL_EDEN: usize = 4096;

/// Whether the environment turns a stress mode on: several empty eden at
/// every safepoint, or keep code from running long enough to fill it.
fn a_stress_mode_is_on() -> bool {
    StressMode::any_is_on_in_environment()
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
    let mut runs = vec![optimized];
    if !a_stress_mode_is_on() {
        runs.push(run_in(&source, Tier::ForcedExiting, Lowering::Optimized).0);
    }
    for optimized in runs {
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
    // Collections found frames standing, the boxes of the stored floats
    // among the allocations that find eden full (`jit.rs`'s
    // `an_optimized_float_box_with_eden_full_takes_no_trap` pins the box's
    // alone).
    if cfg!(debug_assertions) && !a_stress_mode_is_on() {
        assert!(done.stands >= 1, "no frame stood through a collection");
    }
}

/// Generated loops that carry `Float`s from one turn to the next --
/// rotations and swaps of two to six locals, a previous and a current
/// value, more accumulators than registers of either class -- with and
/// without a send in the loop, run optimized and interpreted under both
/// lowerings, the printed lines compared: a loop phi's old value, which its
/// raw slot holds on the back edge, is read before the edge's moves write
/// another phi's there, and any number of taggings and floats live at once
/// is held.
// spec: vm.machine.raw-area
// spec: vm.machine.float-shadow
// spec: semantics.number.exact
#[test]
fn generated_loop_carried_floats_print_alike_optimized_and_interpreted() {
    let (source, sources) = carried_program();
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let (interpreted, _) = run_under(&source, false, lowering);
        let (optimized, done) = run_under(&source, true, lowering);
        if let Some(position) = (0..interpreted.len().max(optimized.len()))
            .find(|position| interpreted.get(*position) != optimized.get(*position))
        {
            panic!(
                "under {lowering:?}, line {position} differs: interpreted {:?}, optimized {:?}\nin\n{}",
                interpreted.get(position),
                optimized.get(position),
                method_at(&interpreted, position, &sources)
            );
        }
        let answered = interpreted
            .iter()
            .filter(|line| line.starts_with('m'))
            .count();
        assert!(answered >= CARRIED_METHOD_COUNT, "{answered} answers");
        // The reference lowering runs every send uncached, so that its
        // copies have little feedback to be compiled from: its half holds
        // the baseline code and the interpreter to the same lines.
        assert!(
            lowering == Lowering::Reference
                || done.optimized_bodies >= u64::try_from(CARRIED_METHOD_COUNT).expect("fits"),
            "{} bodies optimized",
            done.optimized_bodies
        );
    }
}

/// How many methods a probe module holds (`probe_program`).
const PROBE_METHOD_COUNT: usize = 40;

/// How many turns a probe method's long runs take: enough for its budget
/// to run out with the feedback of a long run, so that its loop switches
/// into a copy compiled as a program's is, and for the copy to run its
/// loop long after.
const PROBE_LONG_TURNS: usize = 20011;

/// The seed of the first probe module; the module `n` of a sweep is drawn
/// from `PROBE_SEED + n`.
const PROBE_SEED: u64 = 0x5EED_F10A_7000_0012;

/// The probe modules the default suite runs, by their number: the module
/// 95 holds an instance of each shape the reviews found wrong results or
/// refused allocations in -- an inlined scope's `Float` receiver kept raw
/// across a frame node, a copy of a boxed `Float` into a register before
/// a loop that converts both, more taggings live in one step than the
/// general registers hold, and a constant tagged after an earlier block
/// was laid again -- each failing the run with its fix taken out.
const PROBE_MODULES: &[u64] = &[0, 95];

/// The variable that sets how many probe modules a run of
/// `generated_probes_print_alike_optimized_and_interpreted` draws,
/// `PROBE_MODULES` without it, the modules 0 to the number less one with
/// it: a sweep of thousands of methods is a run
/// with it set, under a stress mode or in a release build.
const PROBE_SWEEP: &str = "NS_NEXT_DIFFERENTIAL_SWEEP";

/// The expressions on a `Float` receiver `{receiver}` whose callees the
/// optimizer inlines, the receiver in the inlined scope's header, with
/// `{other}` a second operand.
const FLOAT_RECEIVER_EXPRESSIONS: &[&str] = &[
    "{receiver} abs",
    "{receiver} negated abs",
    "({receiver} max: {other})",
    "({receiver} min: {other})",
    "({receiver} between: 0.5 and: {other})",
    "{receiver} sqrt",
    "({receiver} raisedTo: 2)",
    "{receiver} floor",
    "{receiver} isNaN",
    "({receiver} == {other})",
    "({receiver} = {other})",
    "{receiver} printString size",
    "{receiver} yourself",
    "({receiver} max: {other}) abs",
    "({receiver} // 0.5)",
    "({receiver} rem: 0.75)",
    "{receiver} ceiling",
    "({receiver} < {other})",
    "{receiver} rounded",
    "{receiver} isNil",
    "({receiver} + {other}) truncated",
];

impl Generator {
    /// A `Float` expression over the probe's floats and constants:
    /// mostly one operation, at times a name alone.
    fn probe_float(&mut self, floats: &[String]) -> String {
        let first = self.random.pick(floats).clone();
        if self.random.chance(25) {
            return first;
        }
        let operator = self.random.pick(&["+", "-", "*"]);
        let second = if self.random.chance(30) {
            (*self.random.pick(&["0.5", "2.0", "1.0e300"])).to_owned()
        } else {
            self.random.pick(floats).clone()
        };
        format!("{first} {operator} {second}")
    }

    /// A statement of a probe method, `nested` inside a conditional's arm
    /// or not.
    fn probe_statement(
        &mut self,
        nested: bool,
        floats: &[String],
        mutable_floats: &[String],
        integers: &[String],
    ) -> String {
        let integer = self.random.pick(integers).clone();
        match self.random.below(100) {
            0..=24 => {
                let target = self.random.pick(mutable_floats).clone();
                let value = self.probe_float(floats);
                format!("{target}:: {value}.")
            }
            25..=39 => {
                let other = self.random.pick(integers).clone();
                let step = self.random.pick(&["1", "index", "3"]);
                format!("{integer}:: {other} + {step}.")
            }
            40..=46 => {
                let float = self.random.pick(floats).clone();
                let other = self.random.pick(&[integer.as_str(), "index"]).to_string();
                format!("mixed:: {other} + {float}.")
            }
            47..=52 => {
                let left = self.random.pick(floats).clone();
                let right = self.random.pick(floats).clone();
                format!("({left} == {right}) ifTrue: [same:: same + 1].")
            }
            53..=57 => {
                let float = self.random.pick(floats).clone();
                format!("array at: 1 put: {float}.")
            }
            58..=62 => "self guarded: index.".to_owned(),
            // A send that stays a send: its site sees seven classes.
            63..=69 => "(pokers at: (index rem: 7) + 1) poke: index.".to_owned(),
            70..=79 => {
                let receiver = self.random.pick(floats).clone();
                let other = self.random.pick(floats).clone();
                let expression = self
                    .random
                    .pick(FLOAT_RECEIVER_EXPRESSIONS)
                    .replace("{receiver}", &receiver)
                    .replace("{other}", &other);
                format!("last:: {expression}.")
            }
            80..=85 => {
                // A rotation through `held`, which starts as `nil`.
                let first = self.random.pick(mutable_floats).clone();
                let second = self.random.pick(mutable_floats).clone();
                format!("held:: {first}. {first}:: {second}. {second}:: held.")
            }
            86..=88 => {
                // Every float as a word in one step: more taggings live at
                // once than the general registers hold.
                format!("last:: {{{}}} size.", floats.join(". "))
            }
            _ if !nested => {
                let divisor = self.random.pick(&[2, 3, 7]);
                let true_count = self.random.between(1, 3);
                let false_count = self.random.between(0, 2);
                let taken: Vec<String> = (0..true_count)
                    .map(|_| self.probe_statement(true, floats, mutable_floats, integers))
                    .collect();
                let other: Vec<String> = (0..false_count)
                    .map(|_| self.probe_statement(true, floats, mutable_floats, integers))
                    .collect();
                format!(
                    "(index rem: {divisor}) = 0 ifTrue: [{}] ifFalse: [{}].",
                    taken.join(" "),
                    other.join(" ")
                )
            }
            _ => {
                let target = self.random.pick(mutable_floats).clone();
                let source = self.random.pick(floats).clone();
                format!("{target}:: {source}.")
            }
        }
    }

    /// The body of probe method `p<n>: limit`: mutable `Float` locals and
    /// immutable `Float` constants declared side by side with integer
    /// locals, a few statements before a loop of `limit` turns, and in it
    /// stores, copies, rotations, comparisons, mixed arithmetic, sends
    /// that stay sends, expressions on a `Float` receiver whose callees
    /// the optimizer inlines and arrays of every float; the method
    /// answers every local printed.
    fn probe_body(&mut self) -> String {
        const FLOAT_STARTS: &[&str] = &["0.5", "1.5", "2.25", "1.0e300", "3.0e-310"];
        const CONSTANTS: &[&str] = &["1.5", "0.25", "7.0"];
        let float_count = self.random.between(2, 11);
        let constant_count = self.random.between(1, 3);
        let integer_count = self.random.between(2, 12);
        let mutable_floats: Vec<String> = (0..float_count)
            .map(|number| format!("float{number}"))
            .collect();
        let constants: Vec<String> = (0..constant_count)
            .map(|number| format!("constant{number}"))
            .collect();
        let integers: Vec<String> = (0..integer_count)
            .map(|number| format!("integer{number}"))
            .collect();
        let floats: Vec<String> = mutable_floats.iter().chain(&constants).cloned().collect();
        let mut declared = Vec::new();
        for name in &mutable_floats {
            declared.push(format!("{name} ::= {}.", self.random.pick(FLOAT_STARTS)));
        }
        for name in &constants {
            declared.push(format!("{name} = {}.", self.random.pick(CONSTANTS)));
        }
        for (number, name) in integers.iter().enumerate() {
            declared.push(format!("{name} ::= {number}."));
        }
        let mut body = String::new();
        writeln!(
            body,
            "    | {} mixed ::= 0. same ::= 0. last ::= nil. held ::= nil. \
             array = Array new: 2. index ::= 0. |",
            declared.join(" ")
        )
        .expect("a String takes the text");
        for _ in 0..self.random.between(0, 3) {
            let statement = self.probe_statement(true, &floats, &mutable_floats, &integers);
            writeln!(body, "    {statement}").expect("a String takes the text");
        }
        writeln!(body, "    [index < limit] whileTrue: [").expect("a String takes the text");
        for _ in 0..self.random.between(3, 9) {
            let statement = self.probe_statement(false, &floats, &mutable_floats, &integers);
            writeln!(body, "      {statement}").expect("a String takes the text");
        }
        writeln!(body, "      index:: index + 1.\n    ].").expect("a String takes the text");
        let answered = mutable_floats
            .iter()
            .chain(&integers)
            .map(String::as_str)
            .chain(["mixed", "same", "last", "held", "(array at: 1)"]);
        writeln!(body, "    ^{}", printed(answered)).expect("a String takes the text");
        body
    }
}

/// The probe module drawn from `seed`: `PROBE_METHOD_COUNT` methods
/// `p<n>: limit` (`Generator::probe_body`), each run twice for
/// `PROBE_LONG_TURNS` turns, then 400 times for 37 and once more, every
/// answer and error a line `d<n> …`.
fn probe_program(seed: u64) -> (String, Vec<String>) {
    let mut generator = Generator {
        random: Random(seed),
        operands: operands(),
    };
    let mut methods = String::new();
    let mut sources = Vec::with_capacity(PROBE_METHOD_COUNT);
    let mut run = String::new();
    for index in 0..PROBE_METHOD_COUNT {
        let method = format!("  p{index}: limit = (\n{}  )\n", generator.probe_body());
        sources.push(method.clone());
        writeln!(methods, "{method}").expect("a String takes the text");
        let answer = |limit: usize| {
            format!(
                "    builder writeln: 'd{index} ' , \
                 ([(self p{index}: {limit})] on: Error do: [:error | 'error ' , error description]).\n"
            )
        };
        run.push_str(&answer(PROBE_LONG_TURNS));
        run.push_str(&answer(PROBE_LONG_TURNS));
        writeln!(
            run,
            "    1 to: 400 do: [:round | [self p{index}: 37] on: Error do: [:error | nil]]."
        )
        .expect("a String takes the text");
        run.push_str(&answer(37));
    }
    let pokers: String = (1..=7)
        .map(|number| {
            format!(
                "  class Poker{number} = () (\n    \
                 public poke: value = (\n      ^value + {number}.\n    )\n  )\n\n"
            )
        })
        .collect();
    let source = format!(
        "class NumberProbes usingPlatform: platform = (\n  \
         |\n    \
         builder = platform kernel StringBuilder new.\n    \
         pokers = {{Poker1 new. Poker2 new. Poker3 new. Poker4 new. Poker5 new. Poker6 new. Poker7 new}}.\n  \
         |\n\
         ) (\n\
         {pokers}  \
         guarded: value = (\n    \
         ^[value + 1] on: Error do: [:error | 0].\n  \
         )\n\n\
         {methods}  \
         warm = (\n    \
         | values = {{'text'. #text. 7. 18446744073709551616. 2.5. 1 / 2. true. false. nil}}. |\n    \
         1 to: 50 do: [:round | values do: [:each | each == each]].\n  \
         )\n\n  \
         public run = (\n    self warm.\n{run}    ^builder asString\n  )\n\
         )\n"
    );
    (source, sources)
}

/// Generated probes -- the shapes three reviews' probes found silent
/// wrong results in: immutable `Float` locals side by side with mutable
/// ones and with integers, statements before the loop, sends that stay
/// sends, `Float` receivers of inlined callees, copies and rotations,
/// every float as a word in one step -- run optimized and interpreted,
/// the printed lines compared, over the `PROBE_MODULES` modules of
/// `PROBE_METHOD_COUNT` methods or as many as
/// `NS_NEXT_DIFFERENTIAL_SWEEP` says: the first module, or the sweep.
// spec: semantics.number.exact
// spec: vm.machine.float-shadow
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn generated_probes_print_alike_optimized_and_interpreted() {
    match std::env::var(PROBE_SWEEP) {
        Ok(count) => {
            probes_print_alike(0..count.parse().expect("the sweep's module count is a number"))
        }
        Err(_) => probes_print_alike(PROBE_MODULES[..1].iter().copied()),
    }
}

/// `generated_probes_print_alike_optimized_and_interpreted` over the other
/// `PROBE_MODULES` modules, a test of its own so that the two run side by
/// side -- each runs for minutes under the stress mode `COMPACT_CODE` -- and
/// nothing under a sweep, which the first covers.
// spec: semantics.number.exact
// spec: vm.machine.float-shadow
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn generated_probes_of_the_other_modules_print_alike_optimized_and_interpreted() {
    if std::env::var(PROBE_SWEEP).is_err() {
        probes_print_alike(PROBE_MODULES[1..].iter().copied());
    }
}

/// The probe modules of `modules`' seeds run optimized and interpreted,
/// the printed lines compared, every difference named in one failure.
fn probes_print_alike(modules: impl IntoIterator<Item = u64>) {
    let mut failures = Vec::new();
    for module in modules {
        let seed = PROBE_SEED + module;
        let (source, sources) = probe_program(seed);
        let (interpreted, _) = run_in(&source, Tier::Interpreted, Lowering::Optimized);
        let (optimized, done) = run_in(&source, Tier::Natural, Lowering::Optimized);
        // The comparison means something only where the methods answered
        // rather than failed, and were optimized.
        assert!(
            interpreted.len() >= PROBE_METHOD_COUNT * 3,
            "seed {seed}: {} lines",
            interpreted.len()
        );
        let errors = interpreted
            .iter()
            .filter(|line| line.contains(" error "))
            .count();
        assert!(
            errors * 10 < interpreted.len(),
            "seed {seed}: {errors} errors"
        );
        assert!(done.optimized_bodies >= 1, "seed {seed}: nothing optimized");
        if let Some(position) = (0..interpreted.len().max(optimized.len()))
            .find(|position| interpreted.get(*position) != optimized.get(*position))
        {
            failures.push(format!(
                "seed {seed}, line {position} differs: interpreted {:?}, optimized {:?}\nin\n{}",
                interpreted.get(position),
                optimized.get(position),
                method_at(&interpreted, position, &sources)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `body`, the body of `m: a with: b with: c`, sent twenty times with
/// `arguments`, the lines it prints optimized and interpreted compared:
/// the programs the generated tests found wrong once, each kept here.
fn prints_alike(body: &str, arguments: &str) {
    prints_alike_in_turn(body, &[(arguments, 20)]);
}

/// `prints_alike` with each of `turns`' arguments sent its number of
/// times in turn, so that a copy compiled for the first meets the others.
fn prints_alike_in_turn(body: &str, turns: &[(&str, usize)]) {
    let sends: String = turns
        .iter()
        .map(|(arguments, count)| {
            formatdoc! {"
                    turn:: 0.
                    [turn < {count}] whileTrue: [
                      builder
                          writeln: ([(self m: {arguments}) printString] on: Error do: [:error | error description]).
                      turn:: turn + 1.
                    ].
                "}
        })
        .collect();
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
        {sends}    ^builder asString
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

// spec: vm.machine.float-shadow
// spec: vm.machine.exit-writes-every-scope
#[test]
fn an_inlined_scope_whose_receiver_is_a_float_in_a_raw_slot_is_a_float_s_at_an_exit() {
    // The caller's copy inlines `==` on the accumulator, a `Float64`; an
    // exit inside the inlined scope computes the scope's class from its
    // receiver while the receiver's word holds no value yet, its box
    // written only once every frame is the stack's.
    prints_alike_in_turn(
        indoc! {"
            | accumulator ::= b. turn ::= 0. |
            [turn < 6] whileTrue: [
              accumulator:: accumulator + 0.5.
              turn:: turn + 1.
            ].
            ^(accumulator == accumulator) printString
        "},
        &[
            ("1 with: 1.5 with: 1", 300),
            ("1 with: Float nan with: 1", 66),
        ],
    );
}

// spec: vm.machine.float-rows-as-leaf
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_loop_entry_s_conversion_the_repair_gives_a_float_is_removed() {
    // The tagged accumulator's type-case folds to its trap, which removes
    // the back edge; the former head converts the `Float64` phi's start,
    // which the repair across the literal's load then replaces by the
    // `Float` constant itself: the conversion of a `Float64` is removed,
    // its uses given the constant.
    prints_alike_in_turn(
        indoc! {"
            | tagged ::= b. halved ::= 0.5. large ::= 3.0e300. answered ::= b. turn ::= 0. |
            [turn < 5] whileTrue: [
              tagged:: tagged / 0.5.
              halved:: halved / 2.
              turn:: turn + 1.
            ].
            ^answered printString
        "},
        &[
            ("-1 with: -1152921504606846975 with: 1", 300),
            ("-1 with: Float nan with: 1", 200),
            ("-1 with: -1152921504606846975 with: 1", 100),
        ],
    );
}
