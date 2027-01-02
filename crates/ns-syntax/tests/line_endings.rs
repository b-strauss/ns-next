//! A source written with carriage returns and line feeds, as a checkout on
//! Windows may have it, reads as the same source written with line feeds: it
//! has the same tokens and comments, the same refusals at the same places, and
//! the formatter prints it alike up to the line ends. The syntax tree itself,
//! its spans, the values of its literals and the editor's recovery are not
//! compared.

mod common;

use std::path::Path;

use common::domain::modules_under;
use ns_syntax::lexer::{Lexer, dialect_of};
use ns_syntax::{Diagnostic, Span};

/// The offset in the text with line feeds that `offset` has in the text
/// written with both: less one for each carriage return before it. Between
/// the two of a line end it is the line feed's.
fn with_line_feeds(carriage_returns: &[usize], offset: u32) -> u32 {
    let before = carriage_returns.partition_point(|index| *index < offset as usize);
    offset - u32::try_from(before).expect("an offset's count fits it")
}

/// Each refusal by its rule and its place in the text with line feeds.
fn refusals(diagnostics: &[Diagnostic], carriage_returns: &[usize]) -> Vec<(&'static str, Span)> {
    diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.rule, moved(diagnostic.span, carriage_returns)))
        .collect()
}

fn moved(span: Span, carriage_returns: &[usize]) -> Span {
    Span::new(
        with_line_feeds(carriage_returns, span.start),
        with_line_feeds(carriage_returns, span.end),
    )
}

/// How the readings of `line_feeds` and of the same text with a carriage
/// return before every line feed differ, or `None` where they are alike.
fn difference(line_feeds: &str) -> Option<String> {
    let both = line_feeds.replace('\n', "\r\n");
    let carriage_returns: Vec<usize> = both.match_indices("\r\n").map(|(index, _)| index).collect();

    let expected = Lexer::new(line_feeds, dialect_of(line_feeds)).run_keeping_comments();
    let lexed = Lexer::new(&both, dialect_of(&both)).run_keeping_comments();
    // A token's or a comment's kind, its place and its text, whose line ends
    // are the source's own.
    let pieces = |lexed: &ns_syntax::lexer::Lexed, text: &str, returns: &[usize]| {
        let tokens = lexed
            .tokens
            .iter()
            .map(|token| (format!("{:?}", token.kind), token.span));
        let comments = lexed
            .comments
            .iter()
            .map(|comment| (format!("{:?} comment", comment.kind), comment.span));
        tokens
            .chain(comments)
            .map(|(kind, span)| {
                let written = span.text(text).replace("\r\n", "\n");
                (kind, moved(span, returns), written)
            })
            .collect::<Vec<_>>()
    };
    let expected_pieces = pieces(&expected, line_feeds, &[]);
    let read = pieces(&lexed, &both, &carriage_returns);
    if let Some((one, other)) = expected_pieces
        .iter()
        .zip(&read)
        .find(|(one, other)| one != other)
    {
        return Some(format!("a token: {one:?} and {other:?}"));
    }
    if expected_pieces.len() != read.len() {
        return Some(format!(
            "{} and {} tokens",
            expected_pieces.len(),
            read.len()
        ));
    }

    let expected = refusals(&expected.diagnostics, &[]);
    let refused = refusals(&lexed.diagnostics, &carriage_returns);
    if expected != refused {
        return Some(format!("the lexer: {expected:?} and {refused:?}"));
    }
    // What `format` answers: the refusals of `parse`, or the module printed.
    let expected = ns_syntax::format(line_feeds).map_err(|diagnostics| refusals(&diagnostics, &[]));
    let printed = ns_syntax::format(&both)
        .map(|printed| printed.replace("\r\n", "\n"))
        .map_err(|diagnostics| refusals(&diagnostics, &carriage_returns));
    match (expected, printed) {
        (Ok(expected), Ok(printed)) => expected
            .lines()
            .zip(printed.lines())
            .find(|(one, other)| one != other)
            .map(|(one, other)| format!("the formatter: {one:?} and {other:?}"))
            .or_else(|| (expected != printed).then(|| "the formatter: a text's end".to_string())),
        (expected, printed) if expected == printed => None,
        (expected, printed) => Some(format!(
            "`parse`: {:?} and {:?}",
            expected.err(),
            printed.err()
        )),
    }
}

/// The repository's sources, each once with line feeds and once with
/// carriage returns before them, whatever the checkout has.
// spec: lex.whitespace
// spec: lex.comment.line
// spec: lex.next.string.line-ending
#[test]
fn a_source_reads_alike_with_either_line_end() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut differences = Vec::new();
    for (directory, least) in [
        ("goldens", 500),
        ("corpus/modules", 200),
        ("crates/ns-runtime/core-library", 8),
        ("benchmarks", 15),
    ] {
        let files = modules_under(&root.join(directory));
        assert!(files.len() >= least, "{directory}: {} files", files.len());
        for file in files {
            let text = std::fs::read_to_string(&file).expect("a source reads");
            if let Some(difference) = difference(&text.replace("\r\n", "\n")) {
                differences.push(format!("{}: {difference}", file.display()));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} sources read otherwise with carriage returns:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// The comparison sees a difference. A one-line string is refused at its line
/// break (`r[lex.next.string.one-line]`), under the same rule at the same place
/// with either line end, and the token the lexer goes on with for the editor
/// ends after the break's first character: a refused text's, which is no token
/// of the book's.
#[test]
fn a_difference_is_seen() {
    assert_eq!(difference("class A = () ( m = ( ^'a\nb' ) )\n"), None);
    let found = difference("NewspeakNext class A {} { method m { return 'a\nb' } }");
    assert!(
        found.is_some_and(|difference| difference.starts_with("a token: ")),
        "the refused string's token"
    );
    // The first of `\r\n` and the second are one place, and so is what follows.
    let places: Vec<u32> = (0..6)
        .map(|offset| with_line_feeds(&[1, 3], offset))
        .collect();
    assert_eq!(places, [0, 1, 1, 2, 2, 3]);
}
