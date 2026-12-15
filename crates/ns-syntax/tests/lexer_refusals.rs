//! Every lexer diagnostic names the specification's rule that refuses its
//! text, the identifier the formal model's lexer refuses under, so that the
//! two can be compared refusal by refusal. The rules are read from the book
//! itself, so that renaming one there fails here.

use std::collections::BTreeSet;

use ns_syntax::ast::Dialect;
use ns_syntax::lexer::Lexer;

/// The identifiers of the rules of the book's lexical structure, read as
/// `cargo xtask spec` reads them: a line `r[<identifier>]` alone.
fn lexical_rules() -> BTreeSet<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec/language/lexical-structure.md"
    );
    let chapter = std::fs::read_to_string(path).expect("the book's lexical structure");
    chapter
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix("r[")?.strip_suffix(']'))
        .map(str::to_string)
        .collect()
}

/// `source` lexes with one diagnostic, refused under `rule` at the byte
/// offset `start`, and the book declares `rule`.
fn assert_refused(source: &str, rule: &str, start: u32) {
    let (_, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{source:?}: one diagnostic, not {diagnostics:?}");
    };
    assert_eq!(diagnostic.rule, rule, "{source:?}");
    assert_eq!(diagnostic.span.start, start, "{source:?}");
    assert!(
        lexical_rules().contains(rule),
        "{rule} is no rule of the book's lexical structure"
    );
}

// spec: lex.source
#[test]
fn an_unexpected_character_is_refused_under_the_source_rule() {
    assert_refused("a é b", "lex.source", 2);
    assert_refused("a $ b", "lex.source", 2);
}

// spec: lex.comment.block
#[test]
fn an_unterminated_comment_is_refused_under_the_block_comment_rule() {
    assert_refused("a (* (* *) b", "lex.comment.block", 2);
}

// spec: lex.string.single-quoted
#[test]
fn an_unterminated_single_quoted_string_is_refused_under_its_rule() {
    assert_refused("a 'it''s", "lex.string.single-quoted", 2);
}

// spec: lex.string.single-quoted
// spec: lex.symbol
#[test]
fn an_unterminated_quoted_symbol_is_refused_as_its_string_at_the_quote() {
    assert_refused("a #'open", "lex.string.single-quoted", 3);
}

// spec: lex.string.double-quoted
#[test]
fn an_unterminated_double_quoted_string_is_refused_under_its_rule() {
    assert_refused("a \"open", "lex.string.double-quoted", 2);
}

// spec: lex.assignment-refused
#[test]
fn an_assignment_is_refused_under_its_rule() {
    assert_refused("a:= 1", "lex.assignment-refused", 1);
}

// spec: lex.literal-array-refused
#[test]
fn a_literal_array_is_refused_under_its_rule() {
    assert_refused("a #(1)", "lex.literal-array-refused", 2);
}

// spec: lex.symbol
#[test]
fn a_hash_that_no_symbol_follows_is_refused_under_the_symbol_rule() {
    assert_refused("a # b", "lex.symbol", 2);
    assert_refused("#/// x", "lex.symbol", 0);
}

// spec: lex.source
#[test]
fn a_source_past_four_gibibytes_is_refused_under_the_source_rule() {
    let diagnostic =
        ns_syntax::source_too_long(u32::MAX as usize + 1).expect("one byte too many is refused");
    assert_eq!(diagnostic.rule, "lex.source");
    assert_eq!(diagnostic.span.start, 0);
    assert!(ns_syntax::source_too_long(u32::MAX as usize).is_none());
}

/// `source` read in NewspeakNext lexes with one diagnostic, refused under
/// `rule` at the byte offset `start`, and the book declares `rule`.
fn assert_refused_in_newspeak_next(source: &str, rule: &str, start: u32) {
    let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{source:?}: one diagnostic, not {diagnostics:?}");
    };
    assert_eq!(diagnostic.rule, rule, "{source:?}");
    assert_eq!(diagnostic.span.start, start, "{source:?}");
    assert!(
        lexical_rules().contains(rule),
        "{rule} is no rule of the book's lexical structure"
    );
}

// spec: lex.next.number.separator
#[test]
fn a_misplaced_separator_is_refused_under_its_rule_at_the_numbers_start() {
    assert_refused_in_newspeak_next("a 1__0", "lex.next.number.separator", 2);
    assert_refused_in_newspeak_next("a 0x_FF", "lex.next.number.separator", 2);
    assert_refused_in_newspeak_next("a 1_.5", "lex.next.number.separator", 2);
    assert_refused_in_newspeak_next("a 1.5e1__0", "lex.next.number.separator", 2);
    assert_refused_in_newspeak_next("a-1__0", "lex.next.number.separator", 2);
    assert_refused_in_newspeak_next("a -0b_1", "lex.next.number.separator", 3);
}
