//! The `lean` group's check that the formal model's lexer reads long
//! inputs (`docs/design/formal-model.md`, "The project and its gate"): the
//! compiled `lex-file` runs over a comment nested 10,000 deep and over an
//! identifier of one mebibyte, each text written here into
//! `target/formal-model/`, and must answer exactly the pieces each text is.
//! A lexer that recursed through the native stack in proportion to its
//! input -- a nested comment's depth as a recursion, a scanner whose call
//! is not in tail position -- overflows the stack on one of them, so the
//! proofs, which say nothing of the stack, are not the only thing that
//! holds the property. The pieces stay out of the gate's log; only a line
//! a text is printed.

use std::path::Path;
use std::process::Command;

/// Where the texts are written, relative to the repository's root.
pub const DIRECTORY: &str = "target/formal-model";

/// How deep the comment nests: the plan's figure.
const NESTING: usize = 10_000;

/// How long the identifier is: one mebibyte, the plan's long source.
const IDENTIFIER_BYTES: usize = 1 << 20;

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
    ]
}

/// Each text written and lexed by `lake exe lex-file` in the formal
/// model's directory, its output compared with the pieces it has; a line
/// a text says how long it took.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let directory = root.join(DIRECTORY);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    for input in inputs() {
        let path = directory.join(input.name);
        std::fs::write(&path, &input.text)
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        let started = std::time::Instant::now();
        let output = Command::new("lake")
            .args(["exe", "lex-file"])
            .arg(&path)
            .current_dir(formal_model)
            .output()
            .map_err(|error| format!("start lake exe lex-file: {error}"))?;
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
            return Err(format!(
                "lex-file read {} wrongly: expected\n{}got\n{shown}",
                input.name, input.expected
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
        assert_eq!(lengths, [4 * NESTING + " deep ".len(), IDENTIFIER_BYTES]);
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
