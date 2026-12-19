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

// spec: lex.next.string.escape
// spec: lex.next.string.escape.invalid
#[test]
fn the_boundary_code_points() {
    for source in [r"'\u{D7FF}'", r"'\u{E000}'", r"'\u{10FFFF}'", r"'\u{0}'"] {
        let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    }
    for source in [
        r"a '\u{D800}'",
        r"a '\u{DFFF}'",
        r"a '\u{110000}'",
        r"a '\u{}'",
        r"a '\u{1234567}'",
        r"a '\u41'",
        r"a '\u{41'",
        r"a '\u{G}'",
    ] {
        assert_refused_in_newspeak_next(source, "lex.next.string.escape.invalid", 3);
    }
}

// spec: lex.next.string.escape.invalid
#[test]
fn an_unknown_escape_is_refused() {
    assert_refused_in_newspeak_next(r"a '\q'", "lex.next.string.escape.invalid", 3);
    assert_refused_in_newspeak_next(r"a '\x41'", "lex.next.string.escape.invalid", 3);
    // A quoted symbol does not interpolate: its `\(` is an unknown escape.
    assert_refused_in_newspeak_next(r#"a #"b\(c)""#, "lex.next.string.escape.invalid", 5);
    assert_refused_in_newspeak_next(r"a #'b\q'", "lex.next.string.escape.invalid", 5);
    // A backslash the text ends after, or a line break follows, begins no
    // escape either; the string's own refusal comes after the escape's.
    for source in ["a '\\", "a '\\\nb"] {
        let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
        let refusals: Vec<_> = diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.rule, diagnostic.span.start))
            .collect();
        assert_eq!(
            refusals[0],
            ("lex.next.string.escape.invalid", 3),
            "{source:?}"
        );
    }
}

// spec: lex.next.string.one-line
#[test]
fn a_line_break_ends_an_ordinary_string_with_a_refusal() {
    // What follows the break is read anew: `c` is an identifier.
    assert_refused_in_newspeak_next("a 'b\nc", "lex.next.string.one-line", 4);
    assert_refused_in_newspeak_next("a 'b\r\nc", "lex.next.string.one-line", 4);
    assert_refused_in_newspeak_next("a \"b\rc", "lex.next.string.one-line", 4);
    assert_refused_in_newspeak_next("a #\"b\n", "lex.next.string.one-line", 5);
    assert_refused_in_newspeak_next("a '\n", "lex.next.string.one-line", 3);
}

// spec: lex.next.string
// spec: lex.next.symbol.quoted
#[test]
fn an_unterminated_newspeaknext_string_is_refused_at_its_quote() {
    assert_refused_in_newspeak_next("a 'b", "lex.next.string", 2);
    assert_refused_in_newspeak_next("a \"b", "lex.next.string", 2);
    assert_refused_in_newspeak_next(r"a 'it\'s", "lex.next.string", 2);
    assert_refused_in_newspeak_next("a #'b", "lex.next.string", 3);
    assert_refused_in_newspeak_next("a #\"", "lex.next.string", 3);
}

/// The refusals of a NewspeakNext `source`, each its rule and the byte
/// offset it stands at, in the order the lexer made them.
fn refusals_in_newspeak_next(source: &str) -> Vec<(&'static str, u32)> {
    let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
    diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.rule, diagnostic.span.start))
        .collect()
}

// spec: lex.next.string.indentation
#[test]
fn a_line_indented_less_is_refused() {
    // The closing line is indented by four spaces; the line `  b` by two,
    // refused at its start.
    assert_refused_in_newspeak_next(
        "a \"\"\"\n    a\n  b\n    \"\"\"",
        "lex.next.string.indentation",
        12,
    );
    // A tab is no space: the line must begin with the closing line's
    // indentation, character for character.
    assert_refused_in_newspeak_next("a \"\"\"\n\tb\n  \"\"\"", "lex.next.string.indentation", 6);
    // Only the first such line is refused.
    assert_refused_in_newspeak_next(
        "\"\"\"\n  a\n b\nc\n  \"\"\"",
        "lex.next.string.indentation",
        8,
    );
    // An escape refused anywhere comes first: the indentation is judged
    // once the closing line is read.
    assert_eq!(
        refusals_in_newspeak_next("\"\"\"\n b\n  \\q\n  \"\"\""),
        [
            ("lex.next.string.escape.invalid", 9),
            ("lex.next.string.indentation", 4),
        ]
    );
}

// spec: lex.next.string.indentation
#[test]
fn a_blank_line_needs_no_indentation() {
    for source in [
        "\"\"\"\n    a\n\n    b\n    \"\"\"",
        "\"\"\"\n    a\n  \n    b\n    \"\"\"",
        "\"\"\"\n    a\n\t \t\n    b\n    \"\"\"",
        "\"\"\"\n\n    \"\"\"",
    ] {
        let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
        assert!(diagnostics.is_empty(), "{source:?}: {diagnostics:?}");
    }
}

// spec: lex.next.string.multi-line
#[test]
fn the_opening_needs_a_line_break() {
    assert_eq!(
        refusals_in_newspeak_next("\"\"\"abc\"\"\"")[0],
        ("lex.next.string.multi-line", 0)
    );
    assert_eq!(
        refusals_in_newspeak_next("a \"\"\" \n  \"\"\"")[0],
        ("lex.next.string.multi-line", 2)
    );
    assert_refused_in_newspeak_next("a \"\"\"", "lex.next.string.multi-line", 2);
}

// spec: lex.next.string.multi-line
#[test]
fn an_unterminated_multi_line_string_is_refused_at_its_opening() {
    assert_refused_in_newspeak_next("a \"\"\"\n  b", "lex.next.string.multi-line", 2);
    assert_refused_in_newspeak_next("a \"\"\"\n  b\n  \"\"", "lex.next.string.multi-line", 2);
    assert_refused_in_newspeak_next("a \"\"\"\r\n", "lex.next.string.multi-line", 2);
    // An escape refused before the end comes first, as in a one-line
    // string.
    assert_eq!(
        refusals_in_newspeak_next("a \"\"\"\n \\q")[0],
        ("lex.next.string.escape.invalid", 7)
    );
}

// spec: lex.next.string.multi-line
#[test]
fn closing_quotes_after_text_are_refused_where_they_stand() {
    assert_refused_in_newspeak_next("a \"\"\"\n  b \"\"\" c", "lex.next.string.multi-line", 10);
}

// spec: lex.next.string.continuation
// spec: lex.next.string.escape.invalid
#[test]
fn a_backslash_before_a_line_break_joins_only_in_a_multi_line_string() {
    for source in [
        "\"\"\"\n  a\\\n  b\n  \"\"\"",
        "\"\"\"\r\n  a\\\r\n  b\r\n  \"\"\"",
        "\"\"\"\r  a\\\r  b\r  \"\"\"",
        // Spaces and tabs may stand between the `\\` and the line break.
        "\"\"\"\n  a\\ \n  b\n  \"\"\"",
        "\"\"\"\r\n  a\\ \t\r\n  b\r\n  \"\"\"",
        // A continuation before a blank line joins that line.
        "\"\"\"\n  a\\\n\n  \"\"\"",
    ] {
        let (_, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
        assert!(diagnostics.is_empty(), "{source:?}: {diagnostics:?}");
    }
    assert_eq!(
        refusals_in_newspeak_next("a '\\\nb'")[0],
        ("lex.next.string.escape.invalid", 3)
    );
    assert_eq!(
        refusals_in_newspeak_next("a '\\ \nb'")[0],
        ("lex.next.string.escape.invalid", 3)
    );
}

// spec: lex.next.string.continuation
#[test]
fn a_continuation_before_the_closing_line_is_refused() {
    // The last line's line break is never the string's own, so that a
    // continuation there would join nothing: it is refused at its `\\`.
    assert_refused_in_newspeak_next(
        "a \"\"\"\n  b\\\n  \"\"\"",
        "lex.next.string.continuation",
        9,
    );
    assert_refused_in_newspeak_next(
        "a \"\"\"\n  b\\  \n  \"\"\"",
        "lex.next.string.continuation",
        9,
    );
}

// spec: lex.next.string.raw
// spec: lex.next.string.raw.multi-line
#[test]
fn an_unterminated_raw_string_is_refused_at_its_opening() {
    assert_refused_in_newspeak_next("a r'b", "lex.next.string.raw", 2);
    assert_refused_in_newspeak_next("a r\"b", "lex.next.string.raw", 2);
    assert_refused_in_newspeak_next("a r#\"b\"", "lex.next.string.raw", 2);
    assert_refused_in_newspeak_next("a r##\"b\"#", "lex.next.string.raw", 2);
    assert_refused_in_newspeak_next("a r'\\", "lex.next.string.raw", 2);
    assert_refused_in_newspeak_next("a r\"\"\"\n  b", "lex.next.string.raw.multi-line", 2);
    assert_refused_in_newspeak_next(
        "a r#\"\"\"\n  b\n  \"\"\"",
        "lex.next.string.raw.multi-line",
        2,
    );
}

// spec: lex.next.string.one-line
// spec: lex.next.string.raw
#[test]
fn a_line_break_ends_a_one_line_raw_string_with_a_refusal() {
    assert_refused_in_newspeak_next("a r'b\nc", "lex.next.string.one-line", 5);
    // What follows the line break is read anew.
    assert_eq!(
        refusals_in_newspeak_next("a r#\"b\r\n\"#")[0],
        ("lex.next.string.one-line", 6)
    );
}

// spec: lex.next.string.raw.multi-line
#[test]
fn a_raw_multi_line_string_opens_and_closes_on_lines_of_their_own() {
    assert_eq!(
        refusals_in_newspeak_next("a r\"\"\"b\"\"\"")[0],
        ("lex.next.string.raw.multi-line", 2)
    );
    assert_refused_in_newspeak_next("a r#\"\"\"#x", "lex.next.string.raw.multi-line", 2);
    assert_refused_in_newspeak_next(
        "a r\"\"\"\n  b \"\"\" c",
        "lex.next.string.raw.multi-line",
        11,
    );
    assert_refused_in_newspeak_next(
        "a r#\"\"\"\n  b \"\"\"# c",
        "lex.next.string.raw.multi-line",
        12,
    );
    // A `\\` before a line break is no continuation: the closing line
    // follows the line it ends.
    for source in ["r\"\"\"\n  a\\\n  \"\"\"", "r\"\"\"\n  \\q\n  \"\"\""] {
        assert!(refusals_in_newspeak_next(source).is_empty(), "{source:?}");
    }
}

// spec: lex.next.string.indentation
// spec: lex.next.string.raw.multi-line
#[test]
fn a_raw_line_indented_less_is_refused() {
    assert_refused_in_newspeak_next(
        "a r#\"\"\"\n    a\n  b\n    \"\"\"#",
        "lex.next.string.indentation",
        14,
    );
}

/// NewspeakNext returns with the word `return` and writes a return type
/// after `->`, so `^` begins none of its tokens: one refusal at the `^`,
/// naming both forms, and the tokens of the text without it. A `^` inside
/// a string, a raw string, a comment or an interpolation's text is text,
/// and Newspeak3's `^` is the token it was.
// spec: lex.next.caret-refused
#[test]
fn a_caret_is_refused_in_newspeaknext() {
    let source = "NewspeakNext class A {} { method m { ^1 } }";
    let (tokens, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{source:?}: one diagnostic, not {diagnostics:?}");
    };
    assert_eq!(diagnostic.rule, "lex.next.caret-refused");
    assert_eq!(diagnostic.span.text(source), "^");
    assert!(diagnostic.message.contains("`return expression`"));
    assert!(diagnostic.message.contains("`-> <Type>`"));
    assert!(lexical_rules().contains("lex.next.caret-refused"));
    let without = source.replace('^', "");
    let (expected, _) = Lexer::new(&without, Dialect::NewspeakNext).run();
    let spelled =
        |tokens: &[ns_syntax::Token], text: &str| -> Vec<(ns_syntax::TokenKind, String)> {
            tokens
                .iter()
                .map(|token| (token.kind, token.span.text(text).to_string()))
                .collect()
        };
    assert_eq!(spelled(&tokens, source), spelled(&expected, &without));
    for text in [
        "NewspeakNext 'a^b'",
        "NewspeakNext \"a^b\"",
        "NewspeakNext r'a^b'",
        "NewspeakNext /// a ^ b\nx",
        "NewspeakNext 'a\\(x)^b'",
    ] {
        let (_, diagnostics) = Lexer::new(text, Dialect::NewspeakNext).run();
        assert!(diagnostics.is_empty(), "{text:?}: {diagnostics:?}");
    }
    let (tokens, diagnostics) = Lexer::new("^1", Dialect::Newspeak3).run();
    assert!(diagnostics.is_empty());
    assert_eq!(tokens[0].kind, ns_syntax::TokenKind::Caret);
}
