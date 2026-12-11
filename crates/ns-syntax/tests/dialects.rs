//! The language id selects the dialect a module is written in
//! (`docs/spec/language/grammar.md`, "Modules"): Newspeak3 or NewspeakNext,
//! which derive the same trees until a production says otherwise.

use indoc::{formatdoc, indoc};
use ns_syntax::ast::{Dialect, Module};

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
            [Some("syntax.language-id.unknown")],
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
        [Some("syntax.language-id.unknown")]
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
