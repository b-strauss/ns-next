//! `ns-next-analyzer dump-syntax`.

use std::process::ExitCode;

use ns_analyzer::syntax_dump::{self, Reading};

/// Prints each file's abstract syntax, or the rule that refuses it, as one
/// JSON line per file, naming the file as it was given; with a dialect,
/// each file is read as a code body standing alone in it. Fails if a file
/// cannot be read or the dialect is unknown; a refused file is a line, not
/// a failure.
pub(crate) fn execute(code_body: Option<&str>, files: &[String]) -> ExitCode {
    let reading = match code_body {
        None => Reading::Module,
        Some(name) => match syntax_dump::dialect_named(name) {
            Some(dialect) => Reading::CodeBody(dialect),
            None => {
                eprintln!("error: no dialect is named {name}: Newspeak3 or NewspeakNext");
                return ExitCode::from(2);
            }
        },
    };
    let mut status = ExitCode::SUCCESS;
    for file in files {
        match std::fs::read_to_string(file) {
            Ok(text) => println!("{}", syntax_dump::dump(&text, file, reading)),
            Err(error) => {
                eprintln!("error: reading {file}: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}
