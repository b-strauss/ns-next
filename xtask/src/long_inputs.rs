//! The `lean` group's check that the formal model's lexer and its
//! projection read long inputs (`docs/design/formal-model.md`, "The
//! project and its gate"): the compiled `lex-file` runs over a comment
//! nested 10,000 deep, an identifier of one mebibyte and a mebibyte of
//! signed numbers, `-1` again and again, each text written here into
//! `target/formal-model/`, and must answer exactly the pieces each text
//! is; then the differential run compares `ns-syntax`'s lexer with the
//! model's over the three, through the projection, which merges every
//! sign with its number. A lexer that recursed through the native stack
//! in proportion to its input -- a nested comment's depth as a
//! recursion, a scanner whose call is not in tail position -- overflows
//! the stack on one of them, and every run is refused after
//! `TIME_LIMIT`, so that a lexer or a projection that takes time
//! quadratic in its input -- a character read by walking the text from
//! its start, as `signsNumber` does -- fails rather than taking hours:
//! the proofs, which say nothing of the stack or of time, are not the
//! only thing that holds the property. The pieces stay out of the gate's
//! log; only a line a text is printed.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::lexer_differential;

/// Where the texts are written, relative to the repository's root.
pub const DIRECTORY: &str = "target/formal-model";

/// How deep the comment nests: the plan's figure.
const NESTING: usize = 10_000;

/// How long the identifier is: one mebibyte, the plan's long source.
const IDENTIFIER_BYTES: usize = 1 << 20;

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
    ]
}

/// Each text written and lexed by the compiled `lex-file` in the formal
/// model's directory, its output compared with the pieces it has, then
/// the three compared with `ns-syntax`'s reading by the differential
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
                2 * SIGNED_NUMBERS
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
