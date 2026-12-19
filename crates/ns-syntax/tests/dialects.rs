//! The language id selects the dialect a module is written in
//! (`docs/spec/language/grammar.md`, "Modules"): Newspeak3 or NewspeakNext,
//! which derive the same trees but where a production of NewspeakNext's
//! own says otherwise -- so far its brackets and its class header
//! (`syntax.next.*`). The lexer decides the dialect before the first
//! token (`lex.next.dialect`, `docs/spec/language/lexical-structure.md`,
//! "NewspeakNext"), as the parser does from the language id.

use std::path::{Path, PathBuf};

use indoc::{formatdoc, indoc};
use ns_syntax::Span;
use ns_syntax::TokenKind;
use ns_syntax::ast::{
    Dialect, Expression, ExpressionKind, InterpolationPart, Literal, Module, StatementKind,
};
use ns_syntax::lexer::{Lexer, dialect_of};

fn parsed(source: &str) -> Module {
    match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

const BODY: &str = indoc! {"
    class Root usingPlatform: platform = (
      | count ::= 0. |
    ) (
      public run = (
        | total ::= 0. |
        1 to: 3 do: [:index | total:: total + index].
        ^ total + count
      )
    )
"};

/// `BODY` after `header`, the module's language id and category.
fn headed(header: &str) -> String {
    formatdoc! {"
        {header}
        {BODY}"}
}

// spec: syntax.language-id
#[test]
fn no_id_and_newspeak3_select_newspeak3() {
    assert_eq!(parsed(BODY).dialect, Dialect::Newspeak3);
    assert_eq!(parsed(&headed("Newspeak3")).dialect, Dialect::Newspeak3);
    assert_eq!(
        parsed(&headed("Newspeak3 'Category'")).dialect,
        Dialect::Newspeak3
    );
}

/// `BODY` as NewspeakNext writes it, its bodies and closures in braces.
const BODY_NEXT: &str = indoc! {"
    class Root usingPlatform: platform {
      | count ::= 0. |
    } {
      public method run {
        | total ::= 0. |
        1 to: 3 do: {:index | total:: total + index}.
        return total + count
      }
    }
"};

// spec: syntax.language-id
// spec: syntax.dialect
#[test]
fn newspeak_next_selects_its_dialect_and_derives_what_newspeak3_derives() {
    let next = parsed(&formatdoc! {"
        NewspeakNext
        {BODY_NEXT}"});
    let three = parsed(&headed("Newspeak3"));
    assert_eq!(next.dialect, Dialect::NewspeakNext);
    assert_eq!(
        next.language_id.as_ref().map(|id| id.name.as_str()),
        Some("NewspeakNext")
    );
    // The two ids differ in length, so the trees are compared without
    // their positions.
    assert_eq!(
        next.without_positions().root_class,
        three.without_positions().root_class
    );
}

// spec: syntax.language-id
#[test]
fn the_printer_writes_the_language_id_as_written() {
    for (id, body) in [("Newspeak3", BODY), ("NewspeakNext", BODY_NEXT)] {
        let source = format!("{id}\n{body}");
        let formatted = ns_syntax::format(&source).expect("formats");
        assert!(formatted.starts_with(&format!("{id}\n")), "{formatted}");
    }
}

// spec: syntax.language-id.unknown
#[test]
fn an_unknown_language_id_is_refused() {
    for (source, id) in [
        (
            indoc! {"
                Newspeak2 class Root = () ()
            "},
            "Newspeak2",
        ),
        (
            indoc! {"
                NewspeakNxt class Root = () ()
            "},
            "NewspeakNxt",
        ),
        (
            indoc! {"
                class class Root = () ()
            "},
            "class",
        ),
        (
            indoc! {"
                class
                'T'
                class Root = () ()
            "},
            "class",
        ),
    ] {
        let diagnostics = ns_syntax::parse(source).expect_err(source);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.rule)
                .collect::<Vec<_>>(),
            ["syntax.language-id.unknown"],
            "{source}"
        );
        assert!(diagnostics[0].message.contains(id), "{source}");
    }
}

// spec: syntax.language-id.unknown
#[test]
fn an_editor_reads_a_module_with_an_unknown_id_as_newspeak3() {
    let parse = ns_syntax::parse_for_editor(indoc! {"
        Newspeak2 class Root = () ()
    "});
    assert_eq!(parse.module.dialect, Dialect::Newspeak3);
    assert_eq!(parse.module.root_class.name.name, "Root");
    assert_eq!(
        parse
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.rule)
            .collect::<Vec<_>>(),
        ["syntax.language-id.unknown"]
    );
}

// spec: syntax.dialect
#[test]
fn a_code_body_standing_alone_parses_in_either_dialect() {
    let source = "| total ::= 0. | total:: total + 1. total";
    let three = ns_syntax::parse_code_body(source, Dialect::Newspeak3).expect("parses");
    let next = ns_syntax::parse_code_body(source, Dialect::NewspeakNext).expect("parses");
    assert_eq!(three, next);
}

/// `source`'s tokens lexed in `dialect`, each its kind and its text, the
/// end of input left out.
fn kinds_in(dialect: Dialect, source: &str) -> Vec<(TokenKind, &str)> {
    let (tokens, diagnostics) = Lexer::new(source, dialect).run();
    assert!(diagnostics.is_empty(), "{source:?}: {diagnostics:?}");
    tokens
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .map(|token| (token.kind, token.span.text(source)))
        .collect()
}

/// The sources whose dialect the tests below decide, each with the dialect
/// its first token selects.
const DECIDED: [(&str, Dialect); 7] = [
    ("NewspeakNext class A = ()()", Dialect::NewspeakNext),
    ("Newspeak3 class A = ()()", Dialect::Newspeak3),
    ("class A = ()()", Dialect::Newspeak3),
    ("'Cat' class A = ()()", Dialect::Newspeak3),
    (
        "(* c *) /// d\nNewspeakNext class A = ()()",
        Dialect::NewspeakNext,
    ),
    (
        "  \r\n\tNewspeakNext\nclass A = ()()",
        Dialect::NewspeakNext,
    ),
    ("NewspeakNextX class A = ()()", Dialect::Newspeak3),
];

// spec: lex.next.dialect
// spec: syntax.language-id
#[test]
fn the_dialect_is_read_from_the_first_token() {
    for (source, dialect) in DECIDED {
        assert_eq!(dialect_of(source), dialect, "{source:?}");
    }
    // Only an identifier spelled `NewspeakNext` selects it: a keyword, a
    // longer word or a word inside a comment does not.
    for source in [
        "NewspeakNext: class A = ()()",
        "(* NewspeakNext *) class A = ()()",
        "/// NewspeakNext\nclass A = ()()",
        "newspeakNext class A = ()()",
        "",
    ] {
        assert_eq!(dialect_of(source), Dialect::Newspeak3, "{source:?}");
    }
}

/// Every `.ns` file under `directory`, recursively (`ns-syntax` cannot
/// depend on `ns-tooling`, which has the same walk).
fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("a readable directory") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "ns") {
            files.push(path);
        }
    }
}

// spec: lex.next.dialect
// spec: syntax.language-id
#[test]
fn the_lexer_and_the_parser_decide_the_same_dialect() {
    let mut files = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../goldens"),
        &mut files,
    );
    assert!(files.len() > 400, "found only {} goldens", files.len());
    let goldens: Vec<String> = files
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("a readable golden"))
        .collect();
    let sources = DECIDED
        .iter()
        .map(|(source, _)| *source)
        .chain(goldens.iter().map(String::as_str));
    for source in sources {
        assert_eq!(
            dialect_of(source),
            ns_syntax::parse_for_editor(source).module.dialect,
            "{source}"
        );
    }
}

/// On a text the lexer refuses, a refused character before the language
/// id leaves no token, so the id the parser reads need not be the first
/// token after whitespace and comments; the module's dialect is still the
/// lexer's decision.
// spec: lex.next.dialect
// spec: syntax.language-id
#[test]
fn a_refused_text_takes_the_lexers_dialect() {
    for (source, dialect) in [
        ("é NewspeakNext class A = () ()", Dialect::Newspeak3),
        ("$NewspeakNext class A = () ()", Dialect::Newspeak3),
        (":= NewspeakNext class A = () ()", Dialect::Newspeak3),
        ("#(NewspeakNext class A = () ()", Dialect::Newspeak3),
        ("(* (* *) NewspeakNext class A = () ()", Dialect::Newspeak3),
        ("NewspeakNext é class A = () ()", Dialect::NewspeakNext),
        (
            "NewspeakNext class A = () () (* unclosed",
            Dialect::NewspeakNext,
        ),
    ] {
        assert_eq!(dialect_of(source), dialect, "{source:?}");
        let parse = ns_syntax::parse_for_editor(source);
        assert!(
            parse
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.rule.starts_with("lex.")),
            "{source:?} is refused by the lexer"
        );
        assert_eq!(parse.module.dialect, dialect, "{source:?}");
    }
}

// spec: lex.next.dialect
#[test]
fn a_text_of_newspeak3_lexemes_lexes_alike_in_both_dialects() {
    let source = "x: 1 + 2.5e3. #at:put: , 'its' , \"a\" | y ::= 16rFF |";
    assert_eq!(
        kinds_in(Dialect::Newspeak3, source),
        kinds_in(Dialect::NewspeakNext, source)
    );
}

/// `source` lexed in `dialect`, its diagnostics' rules and starts.
fn refusals_in(dialect: Dialect, source: &str) -> Vec<(&'static str, u32)> {
    let (_, diagnostics) = Lexer::new(source, dialect).run();
    diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.rule, diagnostic.span.start))
        .collect()
}

// spec: lex.next.number.separator
#[test]
fn a_digit_separator_is_part_of_a_newspeaknext_number() {
    for source in [
        "1_000",
        "16rFF_FF",
        "0xFF_FF",
        "1_000.000_1",
        "1e1_0",
        "1_6rF_F",
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(TokenKind::Number, source)],
            "{source}"
        );
    }
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "1_foo"),
        [(TokenKind::Number, "1"), (TokenKind::Identifier, "_foo")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "1_ 1._5"),
        [
            (TokenKind::Number, "1"),
            (TokenKind::Identifier, "_"),
            (TokenKind::Number, "1"),
            (TokenKind::Dot, "."),
            (TokenKind::Identifier, "_5"),
        ]
    );
    for (source, start) in [("1__0", 0), ("0x_FF", 0), ("1_.5", 0), ("a 16rF__F", 2)] {
        assert_eq!(
            refusals_in(Dialect::NewspeakNext, source),
            [("lex.next.number.separator", start)],
            "{source}"
        );
    }
}

/// A refused number's sign is the binary selector it is before any number
/// (`r[lex.number.sign]`), so that the refusal stands at the number's
/// first digit; a radix number never follows a sign, so `-16rF__F` is the
/// number `-16` and a name.
// spec: lex.next.number.separator
// spec: lex.number.sign
#[test]
fn a_refused_number_leaves_its_sign_a_binary_selector() {
    let source = "-1__0";
    let (tokens, diagnostics) = Lexer::new(source, Dialect::NewspeakNext).run();
    assert_eq!(
        (tokens[0].kind, tokens[0].span.text(source)),
        (TokenKind::BinarySelector, "-")
    );
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].rule, "lex.next.number.separator");
    assert_eq!(diagnostics[0].span.start, 1);
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "-16rF__F"),
        [(TokenKind::Number, "-16"), (TokenKind::Identifier, "rF__F")]
    );
}

// spec: lex.next.number.prefix
#[test]
fn a_base_prefix_takes_an_integer() {
    for source in ["0x1F", "0o17", "0b1010", "-0x1F"] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(TokenKind::Number, source)],
            "{source}"
        );
    }
    for (source, expected) in [
        (
            "0x",
            [(TokenKind::Number, "0"), (TokenKind::Identifier, "x")],
        ),
        (
            "0b2",
            [(TokenKind::Number, "0"), (TokenKind::Identifier, "b2")],
        ),
        (
            "0xff",
            [(TokenKind::Number, "0"), (TokenKind::Identifier, "xff")],
        ),
        (
            "00x1",
            [(TokenKind::Number, "00"), (TokenKind::Identifier, "x1")],
        ),
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            expected,
            "{source}"
        );
    }
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "0x1F.5 0o78 0x1e2"),
        [
            (TokenKind::Number, "0x1F"),
            (TokenKind::Dot, "."),
            (TokenKind::Number, "5"),
            (TokenKind::Number, "0o7"),
            (TokenKind::Number, "8"),
            (TokenKind::Number, "0x1"),
            (TokenKind::Identifier, "e2"),
        ]
    );
}

// spec: lex.next.number.separator
// spec: lex.next.number.prefix
// spec: lex.next.dialect
#[test]
fn numbers_read_by_each_dialect() {
    assert_eq!(
        kinds_in(Dialect::Newspeak3, "1_000 0x1F"),
        [
            (TokenKind::Number, "1"),
            (TokenKind::Identifier, "_000"),
            (TokenKind::Number, "0"),
            (TokenKind::Identifier, "x1F"),
        ]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "1_000 0x1F"),
        [(TokenKind::Number, "1_000"), (TokenKind::Number, "0x1F")]
    );
    assert!(refusals_in(Dialect::Newspeak3, "1__0 0x_FF 1_.5").is_empty());
}

/// A NewspeakNext module whose numbers hold separators and base prefixes
/// parses, its radix read without its separators
/// (`r[syntax.literal.number]`).
// spec: lex.next.number.separator
// spec: lex.next.number.prefix
// spec: syntax.literal.number
#[test]
fn a_newspeaknext_module_parses_its_numbers() {
    let source = indoc! {"
        NewspeakNext
        class Root {} {
          public method run {
            return [1_000. 1_6rF_F. 0xFF_FF. 3 -0x1F. -0b1_0. 2.5e1_0]
          }
        }
    "};
    parsed(source);
    let refused = ns_syntax::parse(indoc! {"
        NewspeakNext
        class Root {} {
          public method run {
            return 4_0r1
          }
        }
    "})
    .expect_err("a radix past 36");
    assert_eq!(refused[0].rule, "syntax.literal.number");
}

/// NewspeakNext reads a run of special characters as one token, `|`
/// included: exactly `|` is the bar, exactly `||` the double bar, and any
/// longer run a binary selector; `<:` is no token, but `<` and `:`.
/// Newspeak3 reads the same texts as ever.
// spec: lex.next.binary-selector
// spec: lex.binary-selector
// spec: lex.punctuation
#[test]
fn the_bar_is_read_by_maximal_munch_in_newspeaknext() {
    use TokenKind::{
        Bar, BinarySelector, Colon, DoubleBar, Equals, Identifier, LeftBrace, LessThan,
        MixinOperator, Number, RightBrace,
    };
    for source in ["|||", "||=", "|>", "||>", "|||>", ">||"] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(BinarySelector, source)],
            "{source}"
        );
    }
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "| |"),
        [(Bar, "|"), (Bar, "|")]
    );
    assert_eq!(kinds_in(Dialect::NewspeakNext, "||"), [(DoubleBar, "||")]);
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "||/// x"),
        [(DoubleBar, "||")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "{:x |-1}"),
        [
            (LeftBrace, "{"),
            (Colon, ":"),
            (Identifier, "x"),
            (Bar, "|"),
            (Number, "-1"),
            (RightBrace, "}"),
        ]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "A <: B"),
        [
            (Identifier, "A"),
            (LessThan, "<"),
            (Colon, ":"),
            (Identifier, "B"),
        ]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "<:="),
        [("lex.assignment-refused", 1)]
    );
    // Newspeak3 reads them as ever.
    assert_eq!(
        kinds_in(Dialect::Newspeak3, "||| ||= |> | | ||"),
        [
            (DoubleBar, "||"),
            (Bar, "|"),
            (DoubleBar, "||"),
            (Equals, "="),
            (BinarySelector, "|>"),
            (Bar, "|"),
            (Bar, "|"),
            (DoubleBar, "||"),
        ]
    );
    assert_eq!(
        kinds_in(Dialect::Newspeak3, "{:x |-1} A <: B >||"),
        [
            (LeftBrace, "{"),
            (Colon, ":"),
            (Identifier, "x"),
            (Bar, "|"),
            (Number, "-1"),
            (RightBrace, "}"),
            (Identifier, "A"),
            (MixinOperator, "<:"),
            (Identifier, "B"),
            (BinarySelector, ">||"),
        ]
    );
}

/// NewspeakNext's strings, of either quote, hold their escapes and end
/// at their own quote; the other quote stands in them freely.
// spec: lex.next.string
// spec: lex.next.string.escape
#[test]
fn newspeaknext_strings_hold_their_escapes() {
    use TokenKind::String;
    for source in [
        r"'\n'",
        r#""\t""#,
        r"'\0'",
        r"'\\'",
        r"'it\'s'",
        r#""say \"hi\"""#,
        r"'\u{41}'",
        r"'\u{1F600}'",
        r"'\u{1f600}'",
        r#"'"'"#,
        r#""'""#,
        r"'é𝔸'",
        "''",
        "\"\"",
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(String, source)],
            "{source}"
        );
    }
}

/// No quote is doubled in NewspeakNext: `'it''s'` is two strings, and
/// `""` is the empty string wherever no third `"` follows it.
// spec: lex.next.string
// spec: lex.next.string.multi-line
#[test]
fn a_doubled_quote_is_two_strings_in_newspeaknext() {
    use TokenKind::String;
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "'it''s'"),
        [(String, "'it'"), (String, "'s'")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "\"a\"\"b\""),
        [(String, "\"a\""), (String, "\"b\"")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "\"\"x '' \"\""),
        [
            (String, "\"\""),
            (TokenKind::Identifier, "x"),
            (String, "''"),
            (String, "\"\""),
        ]
    );
    // Newspeak3 reads them as ever.
    assert_eq!(
        kinds_in(Dialect::Newspeak3, "'it''s' \"\"\" \"a\"\"b\""),
        [
            (String, "'it''s'"),
            (String, "\"\"\""),
            (String, "\"a\""),
            (String, "\"b\""),
        ]
    );
}

/// A quoted symbol is `#` and a one-line string of either quote, its
/// escapes applying; Newspeak3 has no `#"`.
// spec: lex.next.symbol.quoted
// spec: lex.symbol
#[test]
fn a_quoted_symbol_takes_either_quote_in_newspeaknext() {
    use TokenKind::Symbol;
    for source in ["#'a b'", "#\"a b\"", r"#'it\'s'", r#"#"\u{41}""#] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(Symbol, source)],
            "{source}"
        );
    }
    assert_eq!(
        refusals_in(Dialect::Newspeak3, "#\"a b\""),
        [("lex.symbol", 0)]
    );
}

/// A NewspeakNext code body gives its literals the values their escapes
/// spell.
// spec: lex.next.string.escape
// spec: lex.next.symbol.quoted
#[test]
fn a_newspeaknext_module_values_its_escapes() {
    assert_eq!(
        literal_of(r#"'it\'s'"#),
        Literal::String {
            value: "it's".to_string(),
            text: r#"'it\'s'"#.to_string(),
            span: Span::new(0, 7),
        }
    );
    assert_eq!(
        literal_of(r#""\u{41}\t""#),
        Literal::String {
            value: "A\t".to_string(),
            text: r#""\u{41}\t""#.to_string(),
            span: Span::new(0, 10),
        }
    );
    assert_eq!(
        literal_of(r#"#"a b""#),
        Literal::Symbol {
            value: "a b".to_string(),
            text: r#"#"a b""#.to_string(),
            span: Span::new(0, 6),
        }
    );
}

/// The literal a NewspeakNext code body of that literal alone holds.
fn literal_of(source: &str) -> Literal {
    let body = ns_syntax::parse_code_body(source, Dialect::NewspeakNext).expect("parses");
    let [statement] = body.statements.as_slice() else {
        panic!("one statement expected in {source}");
    };
    match &statement.kind {
        StatementKind::Expression(Expression {
            kind: ExpressionKind::Literal(literal),
            ..
        }) => literal.clone(),
        _ => panic!("a literal expected in {source}"),
    }
}

/// A multi-line string is one token from its opening `"""` to its
/// closing one, whatever the lines between hold.
// spec: lex.next.string.multi-line
#[test]
fn a_multi_line_string_is_one_token() {
    use TokenKind::String;
    for source in [
        "\"\"\"\n  a\n  \"\"\"",
        "\"\"\"\r\n  a\r\n  \"\"\"",
        "\"\"\"\r  a\r  \"\"\"",
        "\"\"\"\n\"\"\"",
        "\"\"\"\n  'a' \"b\" \"\"c\"\" \\\"\"\"\n  \"\"\"",
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(String, source)],
            "{source:?}"
        );
    }
    let source = "x: \"\"\"\n  a\n  \"\"\". y";
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, source),
        [
            (TokenKind::Keyword, "x:"),
            (String, "\"\"\"\n  a\n  \"\"\""),
            (TokenKind::Dot, "."),
            (TokenKind::Identifier, "y"),
        ]
    );
}

/// `"`, `""` and an escaped quote before two more stand in a multi-line
/// string freely; only three quotes together end it.
// spec: lex.next.string.multi-line
#[test]
fn quotes_stand_freely_inside() {
    let source = indoc! {r#"
        """
          say "hi", "" and \"""
          """"#};
    assert_eq!(
        literal_of(source),
        Literal::String {
            value: "say \"hi\", \"\" and \"\"\"".to_string(),
            text: source.to_string(),
            span: Span::from_offsets(0, source.len()),
        }
    );
}

/// The closing `"""` stands on a line of its own; three quotes after
/// other text on their line are refused where they stand.
// spec: lex.next.string.multi-line
#[test]
fn the_closing_quotes_stand_on_a_line_of_their_own() {
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "a \"\"\"\n  b\"\"\""),
        [("lex.next.string.multi-line", 9)]
    );
}

/// `#` before `"""` names no symbol: a quoted symbol's string is a
/// one-line string.
// spec: lex.next.symbol.quoted
// spec: lex.symbol
#[test]
fn a_quoted_symbol_is_never_multi_line() {
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "a #\"\"\"\n  b\n  \"\"\""),
        [("lex.symbol", 2)]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "#\"\" x"),
        [(TokenKind::Symbol, "#\"\""), (TokenKind::Identifier, "x")]
    );
}

/// The string literal of a NewspeakNext code body that is `source` alone,
/// its value `value`.
fn string_literal(source: &str, value: &str) -> Literal {
    Literal::String {
        value: value.to_string(),
        text: source.to_string(),
        span: Span::from_offsets(0, source.len()),
    }
}

/// A raw string keeps every `\`: none begins an escape, an interpolation
/// or a continuation, and its value is what stands between its quotes.
// spec: lex.next.string.raw
#[test]
fn a_raw_string_keeps_its_backslashes() {
    for (source, value) in [
        (r"r'C:\temp'", r"C:\temp"),
        (r#"r"\d+\.\d+""#, r"\d+\.\d+"),
        (r"r'\(x)'", r"\(x)"),
        (r"r'\'", "\\"),
        (r#"r'say "hi"'"#, r#"say "hi""#),
        ("r''", ""),
        ("r\"\"", ""),
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(TokenKind::String, source)],
            "{source}"
        );
        assert_eq!(literal_of(source), string_literal(source, value));
    }
}

/// `#`s around a raw string's double quotes let it hold a `"` with fewer
/// `#` after it: the string ends at the first `"` that as many `#` follow
/// as precede its opening quote.
// spec: lex.next.string.raw
#[test]
fn hashes_let_a_raw_string_hold_its_quote() {
    for (source, value) in [
        (r##"r#"say "hi""#"##, r#"say "hi""#),
        (r###"r##"a"#b"##"###, r##"a"#b"##),
        (r##"r#""#"##, ""),
        (r##"r#"\"#"##, "\\"),
    ] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(TokenKind::String, source)],
            "{source}"
        );
        assert_eq!(literal_of(source), string_literal(source, value));
    }
    // More `#` than the opening has are read after the string.
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r###"r#"a"##b"###),
        [
            (TokenKind::String, r##"r#"a"#"##),
            (TokenKind::Symbol, "#b"),
        ]
    );
}

/// The multi-line raw strings take the indentation of their closing line
/// as a `"""` string does, and nothing but their closing delimiter ends
/// them: no escape, no continuation.
// spec: lex.next.string.raw.multi-line
// spec: lex.next.string.indentation
// spec: lex.next.string.line-ending
#[test]
fn a_raw_multi_line_string_takes_the_indentation_rule() {
    let source = indoc! {r#"
        r"""
          C:\temp\
            \n "quoted"

          """"#};
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, source),
        [(TokenKind::String, source)]
    );
    assert_eq!(
        literal_of(source),
        string_literal(source, "C:\\temp\\\n  \\n \"quoted\"\n")
    );
    let source = "r#\"\"\"\r\n  a \"\"\" b\r\n  \"\"\"#";
    assert_eq!(literal_of(source), string_literal(source, "a \"\"\" b"));
    let source = "r\"\"\"\n\"\"\"";
    assert_eq!(literal_of(source), string_literal(source, ""));
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "r\"\"\"\n    a\n  b\n    \"\"\""),
        [("lex.next.string.indentation", 11)]
    );
}

/// An `r` is a raw string's prefix only where a token begins with it and
/// a quote, or `#`s and a `"`, follow it directly, and only in
/// NewspeakNext.
// spec: lex.next.string.raw
// spec: lex.identifier
#[test]
fn r_alone_stays_an_identifier() {
    use TokenKind::{Identifier, Number, String, Symbol};
    assert_eq!(kinds_in(Dialect::NewspeakNext, "r"), [(Identifier, "r")]);
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "r foo"),
        [(Identifier, "r"), (Identifier, "foo")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "rx'a'"),
        [(Identifier, "rx"), (String, "'a'")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "r#foo"),
        [(Identifier, "r"), (Symbol, "#foo")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "r#'a'"),
        [(Identifier, "r"), (Symbol, "#'a'")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "#r'a'"),
        [(Symbol, "#r"), (String, "'a'")]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, "16r'a'"),
        [(Number, "16"), (String, "r'a'")]
    );
    assert_eq!(
        kinds_in(Dialect::Newspeak3, "r'a'"),
        [(Identifier, "r"), (String, "'a'")]
    );
}

/// An interpolation is a string's head through its `\(`, the
/// expression's own tokens, and the string's tail from the `)` that
/// closes it through the closing quote.
// spec: lex.next.string.interpolation
#[test]
fn an_interpolation_is_a_head_its_tokens_and_a_tail() {
    use TokenKind::{BinarySelector, Identifier, Number, StringHead, StringTail};
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r#""x = \(x)!""#),
        [
            (StringHead, r#""x = \("#),
            (Identifier, "x"),
            (StringTail, r#")!""#),
        ]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\( 1 + 2 )'"),
        [
            (StringHead, r"'\("),
            (Number, "1"),
            (BinarySelector, "+"),
            (Number, "2"),
            (StringTail, ")'"),
        ]
    );
    // The expression's tokens are read as anywhere else, whitespace and
    // comments among them.
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'a\( x (* note *) )b'"),
        [
            (StringHead, r"'a\("),
            (Identifier, "x"),
            (StringTail, ")b'"),
        ]
    );
    // An escape before or after an interpolation is the escape it is.
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\\\(x)\n'"),
        [
            (StringHead, r"'\\\("),
            (Identifier, "x"),
            (StringTail, r")\n'"),
        ]
    );
    // `\\(` is an escaped backslash and a `(`: no interpolation.
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\\(x)'"),
        [(TokenKind::String, r"'\\(x)'")]
    );
    // Newspeak3 has none: `\` is a character of its string.
    assert_eq!(
        kinds_in(Dialect::Newspeak3, r"'\(x)'"),
        [(TokenKind::String, r"'\(x)'")]
    );
}

/// A `(` inside an interpolation is counted, so that only the `)` that
/// matches none of them closes it.
// spec: lex.next.string.interpolation
#[test]
fn parentheses_inside_an_interpolation_are_counted() {
    use TokenKind::{
        BinarySelector, Identifier, LeftParenthesis, RightParenthesis, StringHead, StringTail,
    };
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r#""\((a + b) * c)""#),
        [
            (StringHead, r#""\("#),
            (LeftParenthesis, "("),
            (Identifier, "a"),
            (BinarySelector, "+"),
            (Identifier, "b"),
            (RightParenthesis, ")"),
            (BinarySelector, "*"),
            (Identifier, "c"),
            (StringTail, r#")""#),
        ]
    );
    // A comment's parentheses are no parentheses.
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\(x (* ( *))'"),
        [(StringHead, r"'\("), (Identifier, "x"), (StringTail, ")'"),]
    );
}

/// A string inside an interpolation interpolates in its turn, a one-line
/// string inside a one-line or a multi-line string's: each `)` closes the
/// innermost interpolation open.
// spec: lex.next.string.interpolation
#[test]
fn interpolations_nest() {
    use TokenKind::{Identifier, StringHead, StringTail};
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r#""a\("b\(c)d")e""#),
        [
            (StringHead, r#""a\("#),
            (StringHead, r#""b\("#),
            (Identifier, "c"),
            (StringTail, r#")d""#),
            (StringTail, r#")e""#),
        ]
    );
    // The other quote inside a multi-line string's interpolation.
    let source = "\"\"\"\n  a\\('b\\(c)d')\n  \"\"\"";
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, source),
        [
            (StringHead, "\"\"\"\n  a\\("),
            (StringHead, "'b\\("),
            (Identifier, "c"),
            (StringTail, ")d'"),
            (StringTail, ")\n  \"\"\""),
        ]
    );
}

/// A one-line string stands on one line, its interpolations included:
/// inside one, a line break is refused where it stands -- in whitespace,
/// in a block comment, after a line comment, which always ends in one or
/// the text's end, and in a multi-line string, raw or not, whose opening
/// needs one; inside a multi-line string's
/// own interpolation a one-line string's holds none either.
// spec: lex.next.string.one-line
// spec: lex.next.string.interpolation
#[test]
fn a_one_line_strings_interpolation_stands_on_its_line() {
    for (source, line_break) in [
        ("'a\\(\n x)b'", 4),
        ("'a\\(x\r\n)b'", 5),
        ("'a\\(x /// c\n)b'", 11),
        ("'a\\(x (* \n *))b'", 9),
        ("'a\\(\"\"\"\n  b\n  \"\"\")'", 7),
        ("'a\\(r\"\"\"\n  b\n  \"\"\")'", 8),
        ("\"\"\"\n  \\('\\(\nx)')\n  \"\"\"", 11),
    ] {
        assert_eq!(
            refusals_in(Dialect::NewspeakNext, source),
            [("lex.next.string.one-line", line_break)],
            "{source:?}"
        );
    }
}

/// The text between two interpolations is the string's middle.
// spec: lex.next.string.interpolation
#[test]
fn two_interpolations_have_a_middle() {
    use TokenKind::{Identifier, StringHead, StringMiddle, StringTail};
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\(a) and \(b)'"),
        [
            (StringHead, r"'\("),
            (Identifier, "a"),
            (StringMiddle, r") and \("),
            (Identifier, "b"),
            (StringTail, ")'"),
        ]
    );
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, r"'\(a)\(b)'"),
        [
            (StringHead, r"'\("),
            (Identifier, "a"),
            (StringMiddle, r")\("),
            (Identifier, "b"),
            (StringTail, ")'"),
        ]
    );
}

/// A multi-line string interpolates: its text parts take the
/// indentation rule, and a line that begins inside an interpolation is
/// no line of its text.
// spec: lex.next.string.interpolation
// spec: lex.next.string.indentation
#[test]
fn a_multi_line_string_interpolates() {
    use TokenKind::{Identifier, StringHead, StringMiddle, StringTail};
    let source = "\"\"\"\n  a \\(x) b\n  c \\(\ny) d\n  \"\"\"";
    assert_eq!(
        kinds_in(Dialect::NewspeakNext, source),
        [
            (StringHead, "\"\"\"\n  a \\("),
            (Identifier, "x"),
            (StringMiddle, ") b\n  c \\("),
            (Identifier, "y"),
            (StringTail, ") d\n  \"\"\""),
        ]
    );
    // A line of the text indented less is refused where it begins, once
    // the closing line is read; the line `y) d` begins inside the
    // interpolation and needs no indentation.
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "\"\"\"\n  a \\(x)\n b\n  \"\"\""),
        [("lex.next.string.indentation", 13)]
    );
    // The closing `"""` stands on a line of its own.
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "\"\"\"\n  \\(x)\"\"\""),
        [("lex.next.string.multi-line", 10)]
    );
}

/// A raw string and a quoted symbol do not interpolate: in a raw string
/// `\(` is its text, in a quoted symbol an escape no rule takes.
// spec: lex.next.string.interpolation
// spec: lex.next.string.raw
// spec: lex.next.symbol.quoted
#[test]
fn raw_strings_and_symbols_do_not_interpolate() {
    for source in [r"r'\(x)'", r##"r#"\(x)"#"##, "r\"\"\"\n  \\(x)\n  \"\"\""] {
        assert_eq!(
            kinds_in(Dialect::NewspeakNext, source),
            [(TokenKind::String, source)],
            "{source}"
        );
    }
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r"#'a\(b)'"),
        [("lex.next.string.escape.invalid", 3)]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r#"#"\(b)""#),
        [("lex.next.string.escape.invalid", 2)]
    );
}

/// An interpolation the text ends in is refused once, at the head of the
/// innermost string still open; a string's text the text ends in after an
/// interpolation is refused at its opening quote, as an unterminated
/// string is.
// spec: lex.next.string.interpolation
// spec: lex.next.string
// spec: lex.next.string.multi-line
#[test]
fn an_unterminated_interpolation_is_refused_at_its_head() {
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r"a '\(b"),
        [("lex.next.string.interpolation", 2)]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r"a '\(b (c)"),
        [("lex.next.string.interpolation", 2)]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r#"'\("\(x"#),
        [("lex.next.string.interpolation", 3)]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, r"a '\(b)c"),
        [("lex.next.string", 2)]
    );
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "\"\"\"\n\\(b)c"),
        [("lex.next.string.multi-line", 0)]
    );
    // A line break in the text after an interpolation ends a one-line
    // string as before.
    assert_eq!(
        refusals_in(Dialect::NewspeakNext, "'\\(b)\nc'"),
        [("lex.next.string.one-line", 5), ("lex.next.string", 7)]
    );
}

/// `next`'s members, in a NewspeakNext module's root class, derive the
/// tree `newspeak3`'s derive in a Newspeak3 module's, but for the
/// dialect and the positions: the two dialects write one tree in
/// brackets of their own.
fn same_tree(next: &str, newspeak3: &str) {
    let next_module = parsed(&format!("NewspeakNext\nclass Root {{}} {{\n{next}\n}}\n"));
    let three_module = parsed(&format!("Newspeak3\nclass Root = () (\n{newspeak3}\n)\n"));
    assert_eq!(next_module.dialect, Dialect::NewspeakNext);
    assert_eq!(
        next_module.without_positions().root_class,
        three_module.without_positions().root_class,
        "{next:?} and {newspeak3:?}"
    );
}

/// `statements` as the body of a method `m`, in `dialect`'s brackets.
fn in_a_method(dialect: Dialect, statements: &str) -> String {
    match dialect {
        Dialect::Newspeak3 => format!("m = ( {statements} )"),
        Dialect::NewspeakNext => format!("method m {{ {statements} }}"),
    }
}

/// `next` and `newspeak3`, each the statements of a method, derive the
/// same tree.
fn same_statements(next: &str, newspeak3: &str) {
    same_tree(
        &in_a_method(Dialect::NewspeakNext, next),
        &in_a_method(Dialect::Newspeak3, newspeak3),
    );
}

/// A class's header, its instance side and its class side are three
/// groups in braces, as Newspeak3's are in parentheses.
// spec: syntax.next.class-body
#[test]
fn a_class_body_is_three_groups_in_braces() {
    same_tree(
        "class Inner { | a = 1. | a } { method m { return a } } : { method make { return self new } }",
        "class Inner = ( | a = 1. | a ) ( m = ( ^a ) ) : ( make = ( ^self new ) )",
    );
    same_tree(
        "class Inner extends Object new { } { }",
        "class Inner = Object new ( ) ( )",
    );
    let module = parsed(indoc! {"
        NewspeakNext
        class Root {
          | count ::= 0. |
        } {
          public method count { return count }
        } : {
          public method make { return self new }
        }
    "});
    assert_eq!(module.root_class.instance_side.members.len(), 1);
}

/// A method's body stands in braces right after its pattern, no `=`
/// before it.
// spec: syntax.next.method
#[test]
fn a_method_body_stands_in_braces_after_its_pattern() {
    same_tree("method foo { return 1 }", "foo = ( ^1 )");
    same_tree("method at: i put: v { }", "at: i put: v = ( )");
    same_tree(
        "public method + other -> <Integer> { | t | t:: other. return t }",
        "public + other ^<Integer> = ( | t | t:: other. ^t )",
    );
}

/// A closure is written in braces, `{}` the empty one.
// spec: syntax.next.block
#[test]
fn a_closure_is_written_in_braces() {
    same_statements("return {:x | x}", "^[:x | x]");
    same_statements("return {}", "^[]");
    same_statements(
        "return {:x :y | | t | t:: x. y}",
        "^[:x :y | | t | t:: x. y]",
    );
    same_statements("1 to: 3 do: {:each | each}", "1 to: 3 do: [:each | each]");
}

/// A tuple is written in brackets, `[]` the empty one.
// spec: syntax.next.tuple
#[test]
fn a_tuple_is_written_in_brackets() {
    same_statements("return [1. 2]", "^{1. 2}");
    same_statements("return []", "^{}");
    same_statements("return [[1]. {2}]", "^{{1}. [2]}");
}

/// `{1. 2}` is a closure of two statements in NewspeakNext, never a tuple.
// spec: syntax.next.block
// spec: syntax.next.tuple
#[test]
fn braces_holding_elements_are_a_closure() {
    same_statements("return {1. 2}", "^[1. 2]");
}

/// `[` after a name or a selector opens type arguments as it does in
/// Newspeak3; elsewhere it opens a tuple.
// spec: syntax.next.type-arguments
// spec: syntax.next.tuple
#[test]
fn a_bracket_after_a_name_opens_type_arguments() {
    same_statements("return List[E] new", "^List[E] new");
    same_statements("return List [E]", "^List [E]");
    same_statements("return 3 + [E]", "^3 + {E}");
    same_statements("return x at: [1. 2]", "^x at: {1. 2}");
    same_statements("[1. 2]", "{1. 2}");
}

/// Parentheses group an expression and nothing else.
// spec: syntax.next.class-body
// spec: syntax.next.method
#[test]
fn parentheses_group_an_expression() {
    same_statements("return (1 + 2) * 3", "^(1 + 2) * 3");
}

/// A NewspeakNext code body standing alone reads its closures and tuples
/// in NewspeakNext's brackets.
// spec: syntax.next.block
// spec: syntax.next.tuple
#[test]
fn a_code_body_reads_the_dialects_brackets() {
    // `return` and the space after it stand where `^` and six spaces do,
    // so that the two bodies' positions agree.
    let next =
        ns_syntax::parse_code_body("return {:x | [x]}", Dialect::NewspeakNext).expect("parses");
    let three =
        ns_syntax::parse_code_body("^      [:x | {x}]", Dialect::Newspeak3).expect("parses");
    assert_eq!(next, three);
}

/// `next`, a NewspeakNext module's class, derives the tree `newspeak3`,
/// a Newspeak3 module's, derives, but for the dialect and the positions.
fn same_class(next: &str, newspeak3: &str) {
    let next_module = parsed(&format!("NewspeakNext\n{next}\n"));
    let three_module = parsed(&format!("Newspeak3\n{newspeak3}\n"));
    assert_eq!(
        next_module.without_positions().root_class,
        three_module.without_positions().root_class,
        "{next:?} and {newspeak3:?}"
    );
}

/// A class header writes no `=`: the factory's pattern follows the name,
/// `extends` stands before the superclass clause and `with` before each
/// mixin application, each level with its own message.
// spec: syntax.next.class-declaration
// spec: syntax.next.inheritance-clause
// spec: syntax.next.mixin-application
#[test]
fn a_class_header_extends_its_superclass_with_its_mixins() {
    same_tree(
        "class A x: a extends S new: a with M1 m: a with M2 n: a { } { }",
        "class A x: a = S new: a <: M1 m: a <: M2 n: a ( ) ( )",
    );
    same_class(
        "class A x: a extends S new: a with M1 m: a with M2 n: a { } { }",
        "class A x: a = S new: a <: M1 m: a <: M2 n: a ( ) ( )",
    );
    same_tree(
        "class A extends outer B Base new with self M { } { }",
        "class A = outer B Base new <: self M ( ) ( )",
    );
}

/// A mixin application without a body ends at its `.`.
// spec: syntax.next.mixin-application
#[test]
fn a_mixin_application_ends_at_its_dot() {
    same_tree("class B extends S with M.", "class B = S <: M.");
    same_class("class B extends S with M.", "class B = S <: M.");
}

/// A header without `extends` names no superclass clause, its class
/// inheriting from `Object`, as Newspeak3's `class A = ( ) ( )`.
// spec: syntax.next.class-declaration
#[test]
fn a_class_without_extends_has_no_superclass_clause() {
    same_tree("class A { } { }", "class A = ( ) ( )");
    same_tree("class A new: x { } { }", "class A new: x = ( ) ( )");
    same_class("class A { } { }", "class A = ( ) ( )");
    let module = parsed("NewspeakNext\nclass A { } { }\n");
    assert!(module.root_class.superclass.is_none());
    assert!(module.root_class.factory.is_none());
}

/// In a superclass clause's message `with` begins the next mixin
/// application wherever a unary message would stand, the arguments'
/// messages included; inside an argument's parentheses it is a selector.
// spec: syntax.next.mixin-application
// spec: syntax.next.inheritance-clause
#[test]
fn with_ends_a_superclass_clauses_message() {
    same_tree(
        "class A extends S new: a + b with M { } { }",
        "class A = S new: a + b <: M ( ) ( )",
    );
    same_tree(
        "class A extends S new: (a with) with M { } { }",
        "class A = S new: (a with) <: M ( ) ( )",
    );
    same_tree(
        "class A extends S foo with M bar { } { }",
        "class A = S foo <: M bar ( ) ( )",
    );
    same_tree(
        "class A extends S + a with M { } { }",
        "class A = S + a <: M ( ) ( )",
    );
}

/// A NewspeakNext class header written halfway -- after `extends`, inside
/// the factory pattern, after a `with` -- still answers the editor a
/// module whose class keeps its name, so that the outline names it while
/// the header is typed.
// spec: syntax.next.class-declaration
// spec: syntax.next.inheritance-clause
// spec: syntax.next.mixin-application
#[test]
fn an_editor_keeps_the_name_of_a_half_written_newspeaknext_header() {
    for source in [
        "NewspeakNext class A extends",
        "NewspeakNext class A x:",
        "NewspeakNext class A extends S with",
    ] {
        let parse = ns_syntax::parse_for_editor(source);
        assert_eq!(parse.module.dialect, Dialect::NewspeakNext, "{source}");
        assert_eq!(parse.module.root_class.name.name, "A", "{source}");
        assert!(!parse.diagnostics.is_empty(), "{source}");
    }
}

/// At a member's start `class` before a name begins a nested class and
/// before anything else names a method, an access modifier before it or
/// not; `lazy` before a `{` names a method too.
// spec: syntax.next.unreserved-word
// spec: syntax.unreserved-word
#[test]
fn class_before_a_brace_names_a_method_and_before_a_name_a_class() {
    same_tree(
        "method class { return 1 } class Inner { } { }",
        "class = ( ^1 ) class Inner = ( ) ( )",
    );
    same_tree("public method class { return 2 }", "public class = ( ^2 )");
    same_tree("method lazy { return 3 }", "lazy = ( ^3 )");
    same_tree("method class: x { return x }", "class: x = ( ^x )");
}

/// In the class header `extends` before a `{` is the factory's unary
/// pattern `extends`, and before anything else begins the superclass
/// clause, whose name may be `extends` itself.
// spec: syntax.next.unreserved-word
// spec: syntax.next.class-declaration
#[test]
fn extends_before_a_brace_is_the_factory_message_extends() {
    same_class("class A extends { } { }", "class A extends = ( ) ( )");
    same_class(
        "class A extends extends S { } { }",
        "class A = extends S ( ) ( )",
    );
    same_class(
        "class A extends extends { } { }",
        "class A = extends ( ) ( )",
    );
    let module = parsed("NewspeakNext\nclass A extends { } { }\n");
    assert!(module.root_class.superclass.is_none());
}

/// In a superclass or mixin clause `with` before a `{` is a unary message
/// `with`, after which the class body follows, and before anything else
/// begins the next mixin application.
// spec: syntax.next.unreserved-word
// spec: syntax.next.mixin-application
#[test]
fn with_before_a_brace_is_the_unary_message_with() {
    same_class("class A extends S with { } { }", "class A = S with ( ) ( )");
    same_class(
        "class A extends S new: a with { } { }",
        "class A = S new: a with ( ) ( )",
    );
    same_class(
        "class A extends S with M with { } { }",
        "class A = S <: M with ( ) ( )",
    );
    same_class(
        "class A extends S with with M { } { }",
        "class A = S <: with M ( ) ( )",
    );
}

/// After `outer` the `with` is the enclosing class's name, which an outer
/// send requires, never the next mixin application.
// spec: syntax.next.unreserved-word
// spec: syntax.outer.send
#[test]
fn with_after_outer_names_the_enclosing_class() {
    same_class(
        "class A { } { class B extends S with M at: outer with arg. }",
        "class A = ( ) ( class B = S <: M at: outer with arg. )",
    );
}

/// `object` is a name wherever it begins no object literal: before a
/// message, as an argument, as a slot, a parameter, a method and a
/// superclass.
// spec: syntax.next.unreserved-word
#[test]
fn object_is_a_name_where_it_begins_no_object_literal() {
    same_statements("object foo", "object foo");
    same_statements("return x at: object", "^x at: object");
    same_statements(
        "object foo: object. return object",
        "object foo: object. ^object",
    );
    same_tree("method object { return object }", "object = ( ^object )");
    same_class(
        "class A { | object = 1. | } { }",
        "class A = ( | object = 1. | ) ( )",
    );
    same_class("class A extends object { } { }", "class A = object ( ) ( )");
}

/// A type parameter's bound follows `satisfies`, a word of its own after
/// the parameter's name, as `<:` follows it in Newspeak3; `satisfies` is a
/// name wherever else a name stands.
// spec: syntax.next.type-parameters
// spec: syntax.next.unreserved-word
#[test]
fn a_type_parameters_bound_follows_satisfies() {
    same_tree(
        "class Inner[K satisfies Comparable, V] { } { }",
        "class Inner[K <: Comparable, V] = ( ) ( )",
    );
    same_tree(
        "class Inner[satisfies satisfies satisfies] { } { }",
        "class Inner[satisfies <: satisfies] = ( ) ( )",
    );
    same_tree(
        "class Inner <[K, V]> { } { }",
        "class Inner <[K, V]> = ( ) ( )",
    );
}

/// A where clause's bound follows `satisfies` too, before two colons or
/// ending in a setter keyword.
// spec: syntax.next.where-clause
#[test]
fn a_where_clauses_bound_follows_satisfies() {
    same_tree(
        "method m -> <E> where { E satisfies B:: arg 1 } { return nil }",
        "m ^<E> where { E <: B:: arg 1 } = ( ^nil )",
    );
    same_tree(
        "method m -> <E> where { E satisfies A | B :: arg 1, R:: receiverType } { return nil }",
        "m ^<E> where { E <: A | B :: arg 1, R:: receiverType } = ( ^nil )",
    );
}

/// A tuple type is written in brackets and a block type in braces, as the
/// values they type are.
// spec: syntax.next.type
#[test]
fn a_tuple_type_is_bracketed_and_a_block_type_braced() {
    same_tree(
        "method m -> <[A. B]> { return nil }",
        "m ^<{A. B}> = ( ^nil )",
    );
    same_tree("method m -> <[]> { return nil }", "m ^<{}> = ( ^nil )");
    same_tree(
        "method m -> <{:A | R}> { return nil }",
        "m ^<[:A | R]> = ( ^nil )",
    );
    same_tree(
        "method m -> <{:Class:Symbol}> { return nil }",
        "m ^<[:Class:Symbol]> = ( ^nil )",
    );
    same_tree("method m -> <{R}> { return nil }", "m ^<[R]> = ( ^nil )");
    same_tree("method m -> <{}> { return nil }", "m ^<[]> = ( ^nil )");
    same_tree(
        "method m: x <List[{:[A. B] | R}]> { | t <[{}. JS Array[E]]> | return x }",
        "m: x <List[[:{A. B} | R]]> = ( | t <{[]. JS Array[E]}> | ^x )",
    );
}

/// A closing `>` is the token `>`: written apart from what follows it, it
/// closes a type and a pattern as Newspeak3's split `>` does.
// spec: syntax.next.closing-angle
#[test]
fn a_closing_angle_stands_apart() {
    same_tree(
        "class Inner { | count <Integer> = 1. | } { }",
        "class Inner = ( | count <Integer>= 1. | ) ( )",
    );
    same_tree("method m { | t <T> | return t }", "m = ( | t <T>| ^t )");
    same_statements("return <x: <y: 1> >", "^<x: <y: 1>>");
    same_statements("return <x: <y: <z: 1> > >", "^<x: <y: <z: 1>>>");
}

/// A delimiter `|` is the token `|` alone: a closure's parameters end at a
/// `|` written apart from the temporaries' bars, and an empty sequential
/// section is two bars apart, as Newspeak3 may write them.
// spec: syntax.next.vertical-bar
// spec: syntax.next.block
#[test]
fn a_newspeaknext_delimiter_bar_is_the_token_bar() {
    same_statements("return {:x | | t | t}", "^[:x | | t | t]");
    same_statements("return {:x | | t | t}", "^[:x || t | t]");
    same_statements("return {:x :y | | | x}", "^[:x :y | | | x]");
    same_statements("| | return 1", "| | ^1");
}

/// A simultaneous slot section is delimited by the token `||`, in a
/// class's header, a method's temporaries and a closure's.
// spec: syntax.next.slot-section
// spec: syntax.next.vertical-bar
#[test]
fn a_newspeaknext_simultaneous_section_is_delimited_by_the_token_double_bar() {
    same_tree(
        "class Inner { || a = 1. b = 2. || } { }",
        "class Inner = ( || a = 1. b = 2. || ) ( )",
    );
    same_tree(
        "class Inner { || a = 1. b = 2. || } { }",
        "class Inner = ( | | a = 1. b = 2. | | ) ( )",
    );
    same_statements(
        "|| a = 1. b ::= a. c || return a",
        "|| a = 1. b ::= a. c || ^a",
    );
    same_statements("return {:x | || a = x. || a}", "^[:x | || a = x. || a]");
    same_statements("|| || return 1", "|| || ^1");
    same_statements("| a = 1. b | return a", "| a = 1. b | ^a");
}

/// A binary method may be named `|`, `||` or `|||`, declared among the
/// members, where no slot section stands.
// spec: syntax.next.vertical-bar
// spec: syntax.next.method
#[test]
fn a_newspeaknext_binary_method_may_be_named_by_bars() {
    same_tree("method | other { return other }", "| other = ( ^other )");
    same_tree("method || other { return other }", "|| other = ( ^other )");
    same_tree(
        "method ||| other { return other }",
        "||| other = ( ^other )",
    );
    same_statements("return a || b ||| c | d", "^a || b ||| c | d");
}

/// What the one statement of a NewspeakNext code body, an interpolated
/// string, is made of: each text as `text:` its value, and each
/// expression as its description -- a name, or `string:` and a string's
/// value, or `(...)` around a nested interpolation's parts.
fn interpolation_parts(source: &str) -> Vec<String> {
    let body = ns_syntax::parse_code_body(source, Dialect::NewspeakNext)
        .unwrap_or_else(|diagnostics| panic!("{source}: {diagnostics:?}"));
    let [statement] = body.statements.as_slice() else {
        panic!("one statement expected in {source}");
    };
    let (StatementKind::Expression(expression) | StatementKind::Return(expression)) =
        &statement.kind;
    describe_parts(expression)
}

fn describe_parts(expression: &Expression) -> Vec<String> {
    let ExpressionKind::Interpolation(interpolation) = &expression.kind else {
        panic!("an interpolation expected, found {expression:?}");
    };
    interpolation
        .parts
        .iter()
        .map(|part| match part {
            InterpolationPart::Text { value, .. } => format!("text:{value}"),
            InterpolationPart::Expression(inner) => match &inner.kind {
                ExpressionKind::Identifier(name) => name.name.clone(),
                ExpressionKind::Interpolation(_) => {
                    format!("({})", describe_parts(inner).join(" "))
                }
                ExpressionKind::Send(_) => "send".to_string(),
                other => panic!("unexpected {other:?}"),
            },
        })
        .collect()
}

/// An interpolated string is its texts and the expressions between them:
/// a text, then an expression and a text for each `\( … )`, the texts
/// valued as a string's, an empty one where nothing stands between.
// spec: syntax.next.interpolation
// spec: lex.next.string.interpolation
#[test]
fn an_interpolation_is_its_texts_and_its_expressions() {
    assert_eq!(
        interpolation_parts(r#""x = \(x)!""#),
        ["text:x = ", "x", "text:!"]
    );
    assert_eq!(
        interpolation_parts(r#""\(a)\(b)""#),
        ["text:", "a", "text:", "b", "text:"]
    );
    assert_eq!(
        interpolation_parts(r"'a\t\(x foo)\n'"),
        ["text:a\t", "send", "text:\n"]
    );
    assert_eq!(
        interpolation_parts(r#""a\("b\(c)d")e""#),
        ["text:a", "(text:b c text:d)", "text:e"]
    );
}

/// A multi-line string's interpolation takes the indentation of its
/// closing line from each line that begins in a text, never from the text
/// after an interpolation on its line, and its line breaks are `\n`.
// spec: syntax.next.interpolation
// spec: lex.next.string.indentation
// spec: lex.next.string.line-ending
#[test]
fn a_multi_line_interpolation_strips_the_indentation_of_its_lines() {
    assert_eq!(
        interpolation_parts("\"\"\"\n    a \\(x) b\n    c \\(y)\n    \"\"\""),
        ["text:a ", "x", "text: b\nc ", "y", "text:"]
    );
    assert_eq!(
        interpolation_parts("\"\"\"\r\n  \\(x)\r\n    d\r\n  \"\"\""),
        ["text:", "x", "text:\n  d"]
    );
    // An interpolation that spans lines leaves the text after it on its
    // line as written.
    assert_eq!(
        interpolation_parts("\"\"\"\n  a \\(x\n foo) b\n  c\n  \"\"\""),
        ["text:a ", "send", "text: b\nc"]
    );
}

/// An interpolated string reads in a module as in a code body, and its
/// expression is any expression.
// spec: syntax.next.interpolation
#[test]
fn a_module_reads_an_interpolation() {
    let module = parsed(indoc! {r#"
        NewspeakNext
        class Root {} {
          method greet: name {
            return "hello \(name , '!') and \(1 + 2)".
          }
        }
    "#});
    let ns_syntax::ast::Member::Method(method) = &module.root_class.instance_side.members[0] else {
        panic!("a method expected");
    };
    let StatementKind::Return(expression) = &method.body.statements[0].kind else {
        panic!("a return expected");
    };
    assert_eq!(
        describe_parts(expression),
        ["text:hello ", "send", "text: and ", "send", "text:"]
    );
}

/// A superclass clause's receiver may be a parenthesized expression, the
/// class's name then sent to what it answers, with a message after it as
/// any clause's, in a mixin application too.
// spec: syntax.next.inheritance-clause.parenthesized
#[test]
fn a_superclass_clause_takes_a_parenthesized_receiver() {
    use ns_syntax::ast::SuperclassReceiver;
    let module = parsed(indoc! {"
        NewspeakNext
        class Root {} {
          class W extends (platform ui) Panel new: 1 with (mixins at: 1) M { } { }
        }
    "});
    let ns_syntax::ast::Member::Class(class) = &module.root_class.instance_side.members[0] else {
        panic!("a class expected");
    };
    let superclass = class.superclass.as_ref().expect("a superclass clause");
    let SuperclassReceiver::Parenthesized { expression, name } = &superclass.receiver else {
        panic!("a parenthesized receiver expected");
    };
    assert!(matches!(expression.kind, ExpressionKind::Send(_)));
    assert_eq!(expression.parentheses.len(), 1);
    assert_eq!(name.name, "Panel");
    assert_eq!(superclass.messages.len(), 1);
    assert!(superclass.prefix().is_none());
    let [mixin] = class.mixin_applications.as_slice() else {
        panic!("one mixin application expected");
    };
    assert!(mixin.is_parenthesized());
    assert_eq!(mixin.name().name, "M");
}

/// `object` before a brace or `extends` begins an object literal, which
/// the parser refuses as Newspeak3's, at the word: its semantics is
/// issue 134's.
// spec: syntax.next.object-literal
// spec: syntax.gap.object-literal
// spec: syntax.next.unreserved-word
#[test]
fn an_object_literal_is_refused_where_it_begins() {
    for statements in [
        "return object { } { }",
        "return object extends P with M { } { }",
        "return object extends P new: 1 { | a = 1. | } { method m { return a } } : { }",
    ] {
        let body = in_a_method(Dialect::NewspeakNext, statements);
        let source = format!("NewspeakNext\nclass Root {{}} {{\n{body}\n}}\n");
        let diagnostics = ns_syntax::parse(&source).expect_err("an object literal is refused");
        assert_eq!(diagnostics[0].rule, "syntax.gap.object-literal", "{source}");
        assert_eq!(
            &source[diagnostics[0].span.start as usize..diagnostics[0].span.end as usize],
            "object"
        );
    }
    // `object` alone is a name.
    same_statements("return object", "^object");
}

/// Every NewspeakNext method begins with the contextual word `method`,
/// after its access modifier: an instance side's, a class side's, and one
/// named `method`, `class` or `lazy`.
// spec: syntax.next.method
// spec: syntax.next.unreserved-word
#[test]
fn a_newspeaknext_method_begins_with_method() {
    same_tree("method foo { return 1 }", "foo = ( ^1 )");
    same_tree(
        "private method top -> <E> { return nil }",
        "private top ^<E> = ( ^nil )",
    );
    same_tree("method method { }", "method = ( )");
    same_tree("method class { return 1 }", "class = ( ^1 )");
    same_tree("method lazy { return 1 }", "lazy = ( ^1 )");
    same_tree(
        "class A {} {} : { method new: x { return self } }",
        "class A = () () : ( new: x = ( ^self ) )",
    );
}

/// Away from a member's start `method` is a name: a slot, a statement's
/// receiver, a lazy slot's and a nested class's name, a variable read and
/// a symbol.
// spec: syntax.next.method
// spec: syntax.next.unreserved-word
#[test]
fn method_is_a_name_away_from_a_members_start() {
    same_tree(
        "class A { | method = 1. | method foo. } { lazy method = 2. class method {} {} \
         method m { return method + #method size } }",
        "class A = ( | method = 1. | method foo. ) ( lazy method = 2. class method = () () \
         m = ( ^method + #method size ) )",
    );
}

/// A NewspeakNext return is the word `return` and an expression, in a
/// method and in a closure, where it returns from the method as `^` does.
// spec: syntax.next.return
#[test]
fn a_newspeaknext_return_is_the_word_return() {
    same_tree("method foo { return 1 }", "foo = ( ^1 )");
    same_tree(
        "method find { items do: {:each | return each}. return nil }",
        "find = ( items do: [:each | ^each]. ^nil )",
    );
}

/// A NewspeakNext return type follows the arrow `->`, after a method's
/// pattern, a binary method `->`'s among them, and after a factory's.
// spec: syntax.next.return-type
#[test]
fn a_newspeaknext_return_type_follows_an_arrow() {
    same_tree(
        "method at: index <Integer> -> <Element> { return index }",
        "at: index <Integer> ^<Element> = ( ^index )",
    );
    same_tree(
        "method -> other -> <Association> { return other }",
        "-> other ^<Association> = ( ^other )",
    );
    let next = parsed("NewspeakNext\nclass A new -> <A> extends S {} {}\n");
    let three = parsed("Newspeak3\nclass A new ^<A> = S () ()\n");
    assert_eq!(
        next.without_positions().root_class,
        three.without_positions().root_class
    );
}

/// A code body standing alone returns with the word too.
// spec: syntax.next.return
#[test]
fn a_code_body_returns_with_the_word() {
    let body = ns_syntax::parse_code_body("return 3 + 4", Dialect::NewspeakNext).expect("parses");
    assert_eq!(body.statements.len(), 1);
    assert!(matches!(
        body.statements[0].kind,
        ns_syntax::ast::StatementKind::Return(_)
    ));
}

/// A keyword that begins with `return` is no reserved word: `return:` is
/// sent as any keyword is.
// spec: syntax.next.return
// spec: syntax.reserved-word
#[test]
fn return_colon_stays_a_keyword() {
    same_statements("x return: 3", "x return: 3");
    same_statements("return: 3", "return: 3");
}

/// After a receiver `return` is a selector like any other: a unary
/// message, and a generic keyword's name; a return's expression may be a
/// tuple (`r[syntax.reserved-word]`).
// spec: syntax.next.return
// spec: syntax.reserved-word
#[test]
fn return_after_a_receiver_is_a_selector() {
    same_statements("e return", "e return");
    same_statements("self return[Integer]: 3", "self return[Integer]: 3");
    same_statements("return [3]", "^{3}");
}
