//! The pretty printer: a module lowered to a [`Document`], then laid out.

mod comments;
mod declarations;
mod document;
mod expressions;
mod patterns;
mod types;

use std::cell::Cell;

use crate::ast::{Brackets, Dialect, Module};
use crate::diagnostic::Diagnostic;
use document::layout;

thread_local! {
    /// The dialect of the module being printed, which decides the
    /// brackets every group is written in and how a joined pair of tokens
    /// lexes back; `print_module` sets it for its walk.
    static PRINTED_DIALECT: Cell<Dialect> = const { Cell::new(Dialect::Newspeak3) };
}

/// The dialect of the module being printed.
fn dialect() -> Dialect {
    PRINTED_DIALECT.with(Cell::get)
}

/// The brackets the module being printed writes its groups in.
fn brackets() -> Brackets {
    dialect().brackets()
}

/// Sets the printed dialect for as long as it lives, and puts back the one
/// before it however the walk ends.
struct PrintingIn(Dialect);

impl PrintingIn {
    fn new(dialect: Dialect) -> PrintingIn {
        PrintingIn(PRINTED_DIALECT.with(|printed| printed.replace(dialect)))
    }
}

impl Drop for PrintingIn {
    fn drop(&mut self) {
        PRINTED_DIALECT.with(|printed| printed.set(self.0));
    }
}

/// The width every printed line is held to, in `char`s.
const WIDTH: u32 = 100;

/// How the printer ends its lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    LineFeed,
    CarriageReturnLineFeed,
    CarriageReturn,
}

impl LineEnding {
    /// The first line ending of `source`, `LineFeed` when it has none.
    pub fn first_in(source: &str) -> LineEnding {
        let bytes = source.as_bytes();
        match bytes.iter().position(|byte| matches!(byte, b'\n' | b'\r')) {
            Some(index) if bytes[index] == b'\n' => LineEnding::LineFeed,
            Some(index) if bytes.get(index + 1) == Some(&b'\n') => {
                LineEnding::CarriageReturnLineFeed
            }
            Some(_) => LineEnding::CarriageReturn,
            None => LineEnding::LineFeed,
        }
    }

    /// The characters that end a line.
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::LineFeed => "\n",
            LineEnding::CarriageReturnLineFeed => "\r\n",
            LineEnding::CarriageReturn => "\r",
        }
    }
}

/// `module` printed in the one layout this printer has
/// (`docs/design/formatting.md`), ending with one line ending.
///
/// It needs no source, but it writes each comment where its `anchor` and
/// `placement` say, so a tree the parser did not make reads back the same
/// only when they are what the attachment would answer for the printed
/// text (`attach.rs`). An `After` comment keeps its owner only as
/// `EndOfLine` or `Inline`: as `OwnLine` (every placement on a
/// `Module::without_positions` tree) it is printed on a line of its own
/// and read back `Before` the next node. Two `OwnLine` `///` comments on
/// consecutive nodes with no token between them are read back as one
/// block. A tree `parse` answered reads back with every comment where it
/// was.
pub fn print_module(module: &Module, line_ending: LineEnding) -> String {
    let _printing = PrintingIn::new(module.dialect);
    let document = declarations::module(module);
    let mut printed = layout(&document, WIDTH, line_ending.as_str());
    // The document ends at the root class's last token, never at a line
    // break, so the one final line ending is added here.
    printed.push_str(line_ending.as_str());
    printed
}

/// `source` reprinted, or the diagnostics refusing it: a source with any
/// error is never printed.
pub fn format(source: &str) -> Result<String, Vec<Diagnostic>> {
    let module = crate::parse(source)?;
    Ok(print_module(&module, LineEnding::first_in(source)))
}
