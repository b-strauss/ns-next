//! The `lean` group's check that the formal model's lexer and its
//! projection read long inputs (`docs/design/formal-model.md`, "The
//! project and its gate"): the compiled `lex-file` runs over a comment
//! nested 10,000 deep, an identifier of one mebibyte, a mebibyte of
//! signed numbers, `-1` again and again, a NewspeakNext multi-line
//! string of a mebibyte, 16,384 lines, a NewspeakNext string
//! interpolated 10,000 deep, and a NewspeakNext multi-line string of
//! 16,384 lines with an interpolation on each, each text written here into
//! `target/formal-model/`, and must answer exactly the pieces each text
//! is; then the differential run compares `ns-syntax`'s lexer with the
//! model's over the six, through the projection, which merges every
//! sign with its number. A lexer that recursed through the native stack
//! in proportion to its input -- a nested comment's depth as a
//! recursion, a scanner whose call is not in tail position, a string's
//! lines read or judged for their indentation line by line on the
//! stack, an interpolation's string read by a call within the
//! enclosing one's -- overflows
//! the stack on one of them, and every run is refused after
//! `TIME_LIMIT`, so that a lexer or a projection that takes time
//! quadratic in its input -- a character read by walking the text from
//! its start, as `signsNumber` does, or a multi-line string's lines
//! each judged against the text from the string's start, or the lines
//! read so far copied at each interpolation -- fails rather
//! than taking hours:
//! the proofs, which say nothing of the stack or of time, are not the
//! only thing that holds the property. The pieces stay out of the gate's
//! log; only a line a text is printed.
//!
//! The grammar's long inputs follow (`grammar_inputs`): a chain of
//! 100,000 messages in a module of each dialect, which `ns-syntax` walks
//! link by link and the model's compiled parser and `abstractOf` must read
//! without recursing along it, and each kind `r[syntax.nesting-limit]`
//! counts -- nested classes, parentheses, setter keywords, patterns, the
//! four type factors, inference expressions and NewspeakNext's
//! interpolated strings, and in NewspeakNext's brackets its nested
//! classes, closures, tuples, block types and tuple types -- once at the
//! deepest nesting the limit allows
//! and once a level deeper, then a NewspeakNext interpolation nested
//! 10,000 deep, which both parsers refuse at its 129th level, each text
//! written into
//! `target/formal-model/syntax/`, and a mebibyte each of four texts that
//! split a token again and again (`split_inputs`): statements closing two
//! patterns with one `>>`, methods whose annotation's `>` touches their
//! `=`, blocks whose `||` ends their parameters and opens their
//! temporaries, and subtractions of a negative number. `ns-syntax`,
//! through `dump-syntax`, must accept the chains, the first of each pair
//! and the split texts and refuse the second of each pair and the deep
//! interpolation naming
//! `syntax.nesting-limit`, and the grammar's differential run must find
//! the model's verdicts and abstract syntax identical, the dump and the
//! run each refused after `TIME_LIMIT`, so that a parser whose split
//! shifts every token after it, quadratic in the splits, fails. Last
//! come four number literals of a mebibyte each (`number_inputs`): a
//! decimal integer, a decimal float, a radix integer and a radix float,
//! each read by the runtime's reader into the dump and by the model, so
//! that a reading quadratic in a literal's digits -- a fold that
//! multiplies the whole value at each digit, a decimal conversion by
//! repeated division -- fails.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::{lexer_differential, syntax_differential};

/// Where the texts are written, relative to the repository's root.
pub const DIRECTORY: &str = "target/formal-model";

/// How deep the comment nests: the plan's figure.
const NESTING: usize = 10_000;

/// How long the identifier is: one mebibyte, the plan's long source.
const IDENTIFIER_BYTES: usize = 1 << 20;

/// The language id the multi-line string's text begins with, which
/// selects NewspeakNext, and the line break after it.
const NEXT_HEADER: &str = "NewspeakNext\n";

/// How many lines the multi-line string holds, each `MULTI_LINE_WIDTH`
/// bytes with its line break, so that the string is a mebibyte.
const MULTI_LINE_LINES: usize = 1 << 14;

/// How long each of the multi-line string's lines is with its line
/// break: two spaces of indentation, 61 letters and a line feed.
const MULTI_LINE_WIDTH: usize = 64;

/// The text one level of the interpolated string opens: a string's
/// quote and the `\(` that opens its interpolation.
const INTERPOLATION_HEAD: &str = "'\\(";

/// The text that closes one level of the interpolated string: the `)`
/// that closes its interpolation and the string's closing quote.
const INTERPOLATION_TAIL: &str = ")'";

/// One line of the multi-line string with an interpolation on each: two
/// spaces of indentation, text, an interpolation of `x` and more text.
const INTERPOLATED_LINE: &str = "  a \\(x) b\n";

/// Where `x` stands in `INTERPOLATED_LINE`, just past its `\(`.
const INTERPOLATED_EXPRESSION: usize = 6;

/// How many signed numbers, `-1` each, the text of signed numbers holds:
/// a mebibyte of them.
const SIGNED_NUMBERS: usize = 1 << 19;

/// How long a run over the long inputs may take: about fifty times what
/// the development machine takes for the longest, `lex-file` over the
/// signed numbers in about a second, and far below the hours a run
/// quadratic in a mebibyte takes -- the projection that walked the text
/// from its start for every sign took 23 seconds for a sixteenth of it.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// The dump of the long inputs' differential run, relative to the
/// repository's root.
const DUMP: &str = "target/formal-model/long-inputs-dump.jsonl";

/// Where the grammar's long inputs are written, relative to the
/// repository's root.
const GRAMMAR_DIRECTORY: &str = "target/formal-model/syntax";

/// The dump of the grammar's long inputs, relative to the repository's
/// root.
const GRAMMAR_DUMP: &str = "target/formal-model/long-inputs-syntax.jsonl";

/// How many messages the long chain sends: Review Focus 1's figure, the
/// length of the chain `ns-syntax`'s own tests read on a small stack.
const CHAIN_SENDS: usize = 100_000;

/// The deepest nesting `r[syntax.nesting-limit]` allows.
const NESTING_LIMIT: usize = 128;

/// How long each text of splits is: a mebibyte, the long source of the
/// lexer's inputs. A parser that shifted every later token at each split
/// took 4.7 s over 80,000 statements of `<x: <y: 1>>.`, a release build,
/// and 23 s over 80,000 methods of `foo: x <Integer>= ( )`.
const SPLIT_BYTES: usize = 1 << 20;

/// How many kinds the nesting limit counts the grammar's inputs nest:
/// ten in Newspeak3's brackets, the interpolations among them, and five
/// in NewspeakNext's.
const NESTING_KINDS: usize = 15;

/// A kind the nesting limit counts: its name, how many of its levels the
/// module around it adds, and its text nested a number of times.
type NestingKind<'a> = (&'a str, usize, &'a dyn Fn(usize) -> String);

/// One text of the grammar's and whether `ns-syntax` and the model must
/// accept it or refuse it naming `syntax.nesting-limit`.
pub struct GrammarInput {
    pub name: String,
    pub text: String,
    pub accepted: bool,
}

/// `body` as the body of a method of a module's class.
fn in_method(body: &str) -> String {
    format!("class A = () ( m = ( {body} ) )\n")
}

/// `body` as the body of a method of a NewspeakNext module's class.
fn in_next_method(body: &str) -> String {
    format!("{NEXT_HEADER}class A {{}} {{ method m {{ {body} }} }}\n")
}

/// A method of a NewspeakNext module whose parameter's type is
/// `type_text`.
fn next_typed_parameter(type_text: &str) -> String {
    format!("{NEXT_HEADER}class A {{}} {{ method m: p <{type_text}> {{ return p }} }}\n")
}

/// How deep the deepest interpolation of the grammar's inputs nests: the
/// lexer's figure, refused by the parser at its 129th level and read
/// without recursing by both lexers before.
const DEEP_INTERPOLATIONS: usize = NESTING;

/// The grammar's long inputs: the chain in each dialect, then for each
/// kind the limit counts the text nesting it `NESTING_LIMIT` levels deep,
/// accepted, and the one nesting it a level deeper, refused, then an
/// interpolation nested `DEEP_INTERPOLATIONS` deep, refused. Each kind's text is
/// written with a number of repetitions of its level, which the module
/// around it may add to: a statement's expression opens a primary's
/// level and the setter keyword before the inference expressions one of
/// its own, so that parentheses, setter keywords and patterns, nested in
/// a statement, and the inference expressions repeat once fewer than
/// their levels; the module's own class opens
/// none, since a class declaration's level is entered only at a nested
/// one, and the type a parameter's `<…>` holds none either.
pub fn grammar_inputs() -> Vec<GrammarInput> {
    let half = CHAIN_SENDS / 2;
    // Unary messages, then binary ones: one chain of 100,000 links.
    let chain = format!(
        "^self{}{}",
        " foo".repeat(half),
        " + 1".repeat(CHAIN_SENDS - half)
    );
    let mut inputs = vec![
        GrammarInput {
            name: "chain.ns".to_string(),
            text: in_method(&chain),
            accepted: true,
        },
        GrammarInput {
            name: "chain-newspeaknext.ns".to_string(),
            text: in_next_method(&chain.replacen('^', "return ", 1)),
            accepted: true,
        },
    ];
    let kinds: [NestingKind; NESTING_KINDS] = [
        ("classes", 0, &|count| {
            let opens: String = (1..=count)
                .map(|index| format!(" class C{index} = () ("))
                .collect();
            format!("class C0 = () ({opens} m = ( ){} )\n", " )".repeat(count))
        }),
        ("parentheses", 1, &|count| {
            in_method(&format!("^{}1{}", "(".repeat(count), ")".repeat(count)))
        }),
        ("setter-keywords", 1, &|count| {
            in_method(&format!("{}1", "x:: ".repeat(count)))
        }),
        ("patterns", 1, &|count| {
            in_method(&format!("^{}1{}", "<x: ".repeat(count), ">".repeat(count)))
        }),
        ("parenthesized-types", 0, &|count| {
            typed_parameter(&format!("{}A{}", "(".repeat(count), ")".repeat(count)))
        }),
        ("type-arguments", 0, &|count| {
            typed_parameter(&format!("{}A{}", "A[".repeat(count), "]".repeat(count)))
        }),
        ("tuple-types", 0, &|count| {
            typed_parameter(&format!("{}A{}", "{".repeat(count), "}".repeat(count)))
        }),
        ("block-types", 0, &|count| {
            typed_parameter(&format!("{}A{}", "[: ".repeat(count), "]".repeat(count)))
        }),
        ("inference-expressions", 1, &|count| {
            format!(
                "class A = () ( m: p <A> ^<A> where {{ X <: x:: {}receiverType{} }} = ( ^p ) )\n",
                "returnType of ( ".repeat(count),
                " )".repeat(count)
            )
        }),
        ("interpolations-newspeaknext", 1, &|count| {
            in_next_method(&format!(
                "return {}x{}",
                INTERPOLATION_HEAD.repeat(count),
                INTERPOLATION_TAIL.repeat(count)
            ))
        }),
        // NewspeakNext's own brackets: its class bodies, closures and
        // tuples, and its block types and tuple types.
        ("classes-newspeaknext", 0, &|count| {
            let opens: String = (1..=count)
                .map(|index| format!(" class C{index} {{}} {{"))
                .collect();
            format!(
                "{NEXT_HEADER}class C0 {{}} {{{opens} method m {{ }}{} }}\n",
                " }".repeat(count)
            )
        }),
        ("closures-newspeaknext", 1, &|count| {
            in_next_method(&format!(
                "return {}1{}",
                "{".repeat(count),
                "}".repeat(count)
            ))
        }),
        ("tuples-newspeaknext", 1, &|count| {
            in_next_method(&format!(
                "return {}1{}",
                "[".repeat(count),
                "]".repeat(count)
            ))
        }),
        ("block-types-newspeaknext", 0, &|count| {
            next_typed_parameter(&format!("{}A{}", "{".repeat(count), "}".repeat(count)))
        }),
        ("tuple-types-newspeaknext", 0, &|count| {
            next_typed_parameter(&format!("{}A{}", "[".repeat(count), "]".repeat(count)))
        }),
    ];
    for (kind, outside, text) in kinds {
        let deepest = NESTING_LIMIT - outside;
        inputs.push(GrammarInput {
            name: format!("{kind}-{NESTING_LIMIT}.ns"),
            text: text(deepest),
            accepted: true,
        });
        inputs.push(GrammarInput {
            name: format!("{kind}-{}.ns", NESTING_LIMIT + 1),
            text: text(deepest + 1),
            accepted: false,
        });
    }
    inputs.push(GrammarInput {
        name: format!("interpolations-newspeaknext-{DEEP_INTERPOLATIONS}.ns"),
        text: in_next_method(&format!(
            "return {}x{}",
            INTERPOLATION_HEAD.repeat(DEEP_INTERPOLATIONS),
            INTERPOLATION_TAIL.repeat(DEEP_INTERPOLATIONS)
        )),
        accepted: false,
    });
    inputs.extend(split_inputs());
    inputs.extend(number_inputs());
    inputs
}

/// How long each number literal of `number_inputs` is: a mebibyte, the
/// long source of the lexer's inputs. The runtime's reader took 9.6 s
/// over a decimal integer this long and 23 s over a radix-36 one,
/// writing the dump's decimal by repeated division, a release build.
const NUMBER_DIGITS: usize = 1 << 20;

/// Four literals of `NUMBER_DIGITS` digits each, accepted, as a method's
/// answer: a decimal integer, a decimal float with every digit but the
/// first in its fraction, a radix-36 integer and a radix-7 float with
/// an exponent, their digits drawn by a fixed generator so that no
/// reading takes a shortcut a repeated digit would allow.
pub fn number_inputs() -> Vec<GrammarInput> {
    let digits = |radix: u64, seed: u64| -> String {
        let mut state = seed;
        (0..NUMBER_DIGITS)
            .map(|index| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                // The first digit is never zero, so that every digit
                // counts in the value.
                let value = if index == 0 {
                    1 + state % (radix - 1)
                } else {
                    state % radix
                };
                char::from_digit(u32::try_from(value).unwrap_or(0), 36)
                    .unwrap_or('0')
                    .to_ascii_uppercase()
            })
            .collect()
    };
    let decimal = digits(10, 0x9E37_79B9_7F4A_7C15);
    let fraction = format!("{}.{}", &decimal[..1], &decimal[1..]);
    let radix_digits = digits(36, 0x2545_F491_4F6C_DD1D);
    let septenary = digits(7, 0xD1B5_4A32_D192_ED03);
    [
        ("number-decimal-integer.ns", decimal.clone()),
        ("number-decimal-float.ns", fraction),
        ("number-radix-integer.ns", format!("36r{radix_digits}")),
        (
            "number-radix-float.ns",
            format!("7r{}.{}e-5", &septenary[..1], &septenary[1..]),
        ),
    ]
    .into_iter()
    .map(|(name, literal)| GrammarInput {
        name: name.to_string(),
        text: in_method(&format!("^{literal}")),
        accepted: true,
    })
    .collect()
}

/// The texts of splits, each about `SPLIT_BYTES` long and accepted: a
/// statement, a member or a block repeated in a module, each splitting a
/// token -- a closing `>>` into two `>` (`r[syntax.closing-angle]`), a
/// `>=` into the `>` that closes a type and the method's `=`, a `||` into
/// the two bars a block's parameters and temporaries need
/// (`r[syntax.vertical-bar]`), a negative number into `-` and the number
/// (`r[lex.number.sign]`).
pub fn split_inputs() -> Vec<GrammarInput> {
    let repeated = |piece: &str| piece.repeat(SPLIT_BYTES / piece.len());
    [
        ("split-patterns.ns", in_method(&repeated("<x: <y: 1>>. "))),
        (
            "split-annotations.ns",
            format!("class A = () ( {})\n", repeated("foo: x <Integer>= ( ) ")),
        ),
        ("split-bars.ns", in_method(&repeated("[:a || t | t]. "))),
        ("split-negative-numbers.ns", in_method(&repeated("x -1. "))),
    ]
    .into_iter()
    .map(|(name, text)| GrammarInput {
        name: name.to_string(),
        text,
        accepted: true,
    })
    .collect()
}

/// A method whose parameter's type is `type_text`.
fn typed_parameter(type_text: &str) -> String {
    format!("class A = () ( m: p <{type_text}> = ( ^p ) )\n")
}

/// One text and the pieces `lex-file` must print for it.
pub struct LongInput {
    pub name: &'static str,
    pub text: Vec<u8>,
    pub expected: String,
}

/// The texts, each with the output of the one segmentation it has.
pub fn inputs() -> Vec<LongInput> {
    let nested = [
        "(*".repeat(NESTING),
        " deep ".to_string(),
        "*)".repeat(NESTING),
    ]
    .concat();
    let nested_length = nested.len();
    let signed_length = 2 * SIGNED_NUMBERS;
    let mut signed_pieces = String::new();
    for number in 0..SIGNED_NUMBERS {
        let sign = 2 * number;
        let joined = if number == 0 { "alone" } else { "joined" };
        signed_pieces.push_str(&format!(
            "token binarySelector {sign} {} {joined}\ntoken decimalNumber {} {} joined\n",
            sign + 1,
            sign + 1,
            sign + 2
        ));
    }
    signed_pieces.push_str(&format!(
        "token endOfInput {signed_length} {signed_length} joined\n"
    ));
    let line = format!("  {}\n", "a".repeat(MULTI_LINE_WIDTH - 3));
    let multi_line = [
        NEXT_HEADER,
        "\"\"\"\n",
        &line.repeat(MULTI_LINE_LINES),
        "  \"\"\"",
    ]
    .concat();
    let multi_line_length = multi_line.len();
    let string_start = NEXT_HEADER.len();
    let header_end = string_start - 1;
    let interpolated = [
        NEXT_HEADER,
        &INTERPOLATION_HEAD.repeat(NESTING),
        "x",
        &INTERPOLATION_TAIL.repeat(NESTING),
    ]
    .concat();
    let interpolated_length = interpolated.len();
    let mut interpolated_pieces =
        format!("token identifier 0 {header_end} alone\nwhitespace {header_end} {string_start}\n");
    for level in 0..NESTING {
        let start = string_start + level * INTERPOLATION_HEAD.len();
        let joined = if level == 0 { "alone" } else { "joined" };
        interpolated_pieces.push_str(&format!(
            "token stringHead {start} {} {joined}\n",
            start + INTERPOLATION_HEAD.len()
        ));
    }
    let middle = string_start + NESTING * INTERPOLATION_HEAD.len();
    interpolated_pieces.push_str(&format!(
        "token identifier {middle} {} joined\n",
        middle + 1
    ));
    for level in 0..NESTING {
        let start = middle + 1 + level * INTERPOLATION_TAIL.len();
        interpolated_pieces.push_str(&format!(
            "token stringTail {start} {} joined\n",
            start + INTERPOLATION_TAIL.len()
        ));
    }
    interpolated_pieces.push_str(&format!(
        "token endOfInput {interpolated_length} {interpolated_length} joined\n"
    ));
    let interpolated_lines = interpolated_lines();
    vec![
        LongInput {
            name: "nested-comment.ns",
            text: nested.into_bytes(),
            expected: format!(
                "comment 0 {nested_length} plain\ntoken endOfInput {nested_length} {nested_length} alone\n"
            ),
        },
        LongInput {
            name: "long-identifier.ns",
            text: "a".repeat(IDENTIFIER_BYTES).into_bytes(),
            expected: format!(
                "token identifier 0 {IDENTIFIER_BYTES} alone\n\
                 token endOfInput {IDENTIFIER_BYTES} {IDENTIFIER_BYTES} joined\n"
            ),
        },
        LongInput {
            name: "signed-numbers.ns",
            text: "-1".repeat(SIGNED_NUMBERS).into_bytes(),
            expected: signed_pieces,
        },
        LongInput {
            name: "multi-line-string.ns",
            text: multi_line.into_bytes(),
            expected: format!(
                "token identifier 0 {header_end} alone\n\
                 whitespace {header_end} {string_start}\n\
                 token doubleQuotedString {string_start} {multi_line_length} alone\n\
                 token endOfInput {multi_line_length} {multi_line_length} joined\n"
            ),
        },
        LongInput {
            name: "interpolated-string.ns",
            text: interpolated.into_bytes(),
            expected: interpolated_pieces,
        },
        interpolated_lines,
    ]
}

/// A multi-line string of `MULTI_LINE_LINES` lines, each with one
/// interpolation: the head through the first line's `\(`, then on each
/// line `x` and a middle from its `)` to the next line's `\(`, the last
/// a tail through the closing `"""`. A lexer that copied the lines read
/// so far at every interpolation took time quadratic in the lines.
fn interpolated_lines() -> LongInput {
    let text = [
        NEXT_HEADER,
        "\"\"\"\n",
        &INTERPOLATED_LINE.repeat(MULTI_LINE_LINES),
        "  \"\"\"",
    ]
    .concat();
    let length = text.len();
    let string_start = NEXT_HEADER.len();
    let header_end = string_start - 1;
    let first_line = string_start + "\"\"\"\n".len();
    let line_start = |line: usize| first_line + line * INTERPOLATED_LINE.len();
    let mut expected = format!(
        "token identifier 0 {header_end} alone\nwhitespace {header_end} {string_start}\n\
         token stringHead {string_start} {} alone\n",
        line_start(0) + INTERPOLATED_EXPRESSION
    );
    for line in 0..MULTI_LINE_LINES {
        let expression = line_start(line) + INTERPOLATED_EXPRESSION;
        expected.push_str(&format!(
            "token identifier {expression} {} joined\n",
            expression + 1
        ));
        let segment_end = if line + 1 < MULTI_LINE_LINES {
            line_start(line + 1) + INTERPOLATED_EXPRESSION
        } else {
            length
        };
        let kind = if line + 1 < MULTI_LINE_LINES {
            "stringMiddle"
        } else {
            "stringTail"
        };
        expected.push_str(&format!(
            "token {kind} {} {segment_end} joined\n",
            expression + 1
        ));
    }
    expected.push_str(&format!("token endOfInput {length} {length} joined\n"));
    LongInput {
        name: "interpolated-lines.ns",
        text: text.into_bytes(),
        expected,
    }
}

/// Each text written and lexed by the compiled `lex-file` in the formal
/// model's directory, its output compared with the pieces it has, then
/// the six compared with `ns-syntax`'s reading by the differential
/// run; every run refused after `TIME_LIMIT`, and a line a text and one
/// for the comparison saying how long each took.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let directory = root.join(DIRECTORY);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    let lake = Command::new("lake")
        .args(["build", "lex-file"])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake build: {error}"))?;
    if !lake.status.success() {
        return Err(format!(
            "lake build lex-file failed ({}): {}",
            lake.status,
            String::from_utf8_lossy(&lake.stderr).trim()
        ));
    }
    // Run directly rather than through `lake exe`, so that a run refused
    // for its time is the lexer's own process, killed, and not a `lake`
    // whose child would run on.
    let lex_file = formal_model
        .join(".lake")
        .join("build")
        .join("bin")
        .join(format!("lex-file{}", std::env::consts::EXE_SUFFIX));
    let inputs = inputs();
    for input in &inputs {
        let path = directory.join(input.name);
        std::fs::write(&path, &input.text)
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        let started = std::time::Instant::now();
        let output = lexer_differential::output_within(
            Command::new(&lex_file).arg(&path),
            TIME_LIMIT,
            &format!("lex-file over {}", input.name),
        )?;
        let elapsed = started.elapsed();
        if !output.status.success() {
            return Err(format!(
                "lex-file failed on {} ({}): {}",
                input.name,
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let printed = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        if printed != input.expected {
            let shown: String = printed.chars().take(400).collect();
            let expected: String = input.expected.chars().take(400).collect();
            return Err(format!(
                "lex-file read {} wrongly: expected\n{expected}got\n{shown}",
                input.name
            ));
        }
        println!(
            "{}: {} bytes, {} pieces, in {:.2} s",
            input.name,
            input.text.len(),
            printed.lines().count(),
            elapsed.as_secs_f64()
        );
    }
    let names: Vec<String> = inputs
        .iter()
        .map(|input| format!("{DIRECTORY}/{}", input.name))
        .collect();
    let started = std::time::Instant::now();
    lexer_differential::compare(root, formal_model, &names, DUMP, Some(TIME_LIMIT))?;
    println!(
        "the long inputs compared with ns-syntax's in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    check_grammar(root, formal_model)
}

/// The grammar's long inputs written, dumped by `dump-syntax`, each line
/// held to the verdict its text must have, and compared with the model's
/// by the grammar's differential run, refused after `TIME_LIMIT`.
fn check_grammar(root: &Path, formal_model: &Path) -> Result<(), String> {
    let directory = root.join(GRAMMAR_DIRECTORY);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    let inputs = grammar_inputs();
    let mut names = Vec::new();
    for input in &inputs {
        let path = directory.join(&input.name);
        std::fs::write(&path, &input.text)
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        names.push(format!("{GRAMMAR_DIRECTORY}/{}", input.name));
    }
    let sources = syntax_differential::Sources {
        modules: names.clone(),
        code_bodies: Vec::new(),
    };
    let started = std::time::Instant::now();
    syntax_differential::compare(root, formal_model, &sources, GRAMMAR_DUMP, Some(TIME_LIMIT))?;
    let elapsed = started.elapsed();
    let dump = std::fs::read_to_string(root.join(GRAMMAR_DUMP))
        .map_err(|error| format!("read {GRAMMAR_DUMP}: {error}"))?;
    let lines: Vec<&str> = dump.lines().collect();
    if lines.len() != inputs.len() {
        return Err(format!(
            "dump-syntax wrote {} lines for {} long inputs",
            lines.len(),
            inputs.len()
        ));
    }
    for ((input, name), line) in inputs.iter().zip(&names).zip(&lines) {
        let file = format!(r#""file":"{name}""#);
        let verdict = if input.accepted {
            r#""editor":"same""#
        } else {
            r#""refusal":{"rule":"syntax.nesting-limit"}"#
        };
        if !line.contains(&file) || !line.contains(verdict) {
            let shown: String = line.chars().take(300).collect();
            return Err(format!(
                "{name}: ns-syntax must {}, and dumped {shown}",
                if input.accepted {
                    "accept it"
                } else {
                    "refuse it under syntax.nesting-limit"
                }
            ));
        }
    }
    println!(
        "the grammar's {} long inputs, a chain of {CHAIN_SENDS} sends in each dialect, every \
         nesting at {NESTING_LIMIT} and {} deep, an interpolation {DEEP_INTERPOLATIONS} deep, \
         four mebibytes of splits and four number literals of a mebibyte, compared with \
         ns-syntax's in {:.2} s",
        inputs.len(),
        NESTING_LIMIT + 1,
        elapsed.as_secs_f64()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each dialect's chain sends as many messages as the gate means it
    /// to, each kind the limit counts has its pair, the first accepted and
    /// the second a level deeper and refused, a NewspeakNext kind's in a
    /// NewspeakNext module, the deepest interpolation is refused, and each
    /// text of splits and
    /// each number literal is accepted and a mebibyte long, so that a pair
    /// lost, a depth mistyped or a text too short to time cannot pass
    /// unseen.
    #[test]
    fn the_grammar_s_inputs_are_a_long_chain_a_pair_a_kind_and_the_splits() {
        let inputs = grammar_inputs();
        for chain in &inputs[..2] {
            assert!(chain.accepted, "{}", chain.name);
            assert_eq!(
                chain.text.matches(" foo").count() + chain.text.matches(" + 1").count(),
                CHAIN_SENDS
            );
        }
        assert!(inputs[1].text.starts_with(NEXT_HEADER));
        let pairs_end = 2 + 2 * NESTING_KINDS;
        assert_eq!(inputs.len(), pairs_end + 1 + 4 + 4);
        for pair in inputs[2..pairs_end].chunks(2) {
            assert!(pair[0].accepted && !pair[1].accepted);
            assert!(pair[0].name.ends_with("-128.ns") && pair[1].name.ends_with("-129.ns"));
            assert!(pair[1].text.len() > pair[0].text.len());
            assert_eq!(
                pair[0].name.contains("newspeaknext"),
                pair[0].text.starts_with(NEXT_HEADER),
                "{}",
                pair[0].name
            );
        }
        let deep = &inputs[pairs_end];
        assert!(!deep.accepted);
        assert_eq!(deep.text.matches("\\(").count(), DEEP_INTERPOLATIONS);
        for split in &inputs[pairs_end + 1..] {
            assert!(split.accepted, "{}", split.name);
            assert!(
                split.text.len() >= SPLIT_BYTES - 32,
                "{}: {} bytes",
                split.name,
                split.text.len()
            );
        }
    }

    /// The texts are as long as the gate means them to be, and each
    /// expected output ends with the end of input at the text's end, so
    /// that a lexer stopping early cannot pass.
    #[test]
    fn the_texts_are_long_and_their_pieces_end_at_their_end() {
        let inputs = inputs();
        let lengths: Vec<usize> = inputs.iter().map(|input| input.text.len()).collect();
        assert_eq!(
            lengths,
            [
                4 * NESTING + " deep ".len(),
                IDENTIFIER_BYTES,
                2 * SIGNED_NUMBERS,
                NEXT_HEADER.len() + 4 + MULTI_LINE_LINES * MULTI_LINE_WIDTH + 5,
                NEXT_HEADER.len() + 5 * NESTING + 1,
                NEXT_HEADER.len() + 4 + MULTI_LINE_LINES * INTERPOLATED_LINE.len() + 5
            ]
        );
        for input in &inputs {
            let length = input.text.len();
            let last = input.expected.lines().last().expect("a line");
            assert!(
                last.starts_with(&format!("token endOfInput {length} {length} ")),
                "{}: {last}",
                input.name
            );
        }
    }
}
