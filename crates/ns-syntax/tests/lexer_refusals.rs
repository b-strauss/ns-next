//! Every lexer diagnostic names the specification's rule that refuses its
//! text, the identifier the formal model's lexer refuses under, so that the
//! two can be compared refusal by refusal. The rules are read from the book
//! itself, so that renaming one there fails here.

use std::collections::BTreeSet;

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
    let (_, diagnostics) = Lexer::new(source).run();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{source:?}: one diagnostic, not {diagnostics:?}");
    };
    assert_eq!(diagnostic.rule, Some(rule), "{source:?}");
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
    assert_eq!(diagnostic.rule, Some("lex.source"));
    assert_eq!(diagnostic.span.start, 0);
    assert!(ns_syntax::source_too_long(u32::MAX as usize).is_none());
}

/// The parser's rules are named in a later step; until then none of its
/// diagnostics claims one, so that no refusal names a rule by accident --
/// here a class header without its instance side, which the book refuses
/// under `syntax.class-body`.
// spec: syntax.class-body
#[test]
fn a_parser_diagnostic_names_no_rule_yet() {
    let Err(diagnostics) = ns_syntax::parse("class A = ( foo") else {
        panic!("an unclosed class is refused");
    };
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .starts_with("expected the instance side's `( ... )`")),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.rule.is_none()),
        "{diagnostics:?}"
    );
}
