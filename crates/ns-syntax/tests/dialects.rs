//! The language id selects the dialect a module is written in
//! (`docs/spec/language/grammar.md`, "Modules"): Newspeak3 or NewspeakNext,
//! which derive the same trees until a production says otherwise. The
//! lexer decides the dialect before the first token (`lex.next.dialect`,
//! `docs/spec/language/lexical-structure.md`, "NewspeakNext"), as the
//! parser does from the language id.

use std::path::{Path, PathBuf};

use indoc::{formatdoc, indoc};
use ns_syntax::TokenKind;
use ns_syntax::ast::{Dialect, Module};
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

// spec: syntax.language-id
// spec: syntax.dialect
#[test]
fn newspeak_next_selects_its_dialect_and_derives_what_newspeak3_derives() {
    let next = parsed(&headed("NewspeakNext"));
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
    for id in ["Newspeak3", "NewspeakNext"] {
        let source = headed(id);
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
    let source = "x: 1 + 2.5e3. ^ #at:put: , 'it''s' , \"a\" | y ::= 16rFF |";
    assert_eq!(
        kinds_in(Dialect::Newspeak3, source),
        kinds_in(Dialect::NewspeakNext, source)
    );
}
