//! `ns-next-analyzer dump-syntax`: the abstract syntax the formal model's
//! differential run compares (`docs/design/formal-model.md`, "The abstract
//! syntax as JSON").

mod common;

use common::ScratchDirectory;
use indoc::indoc;
use ns_analyzer::syntax_dump::{Reading, dump, editor_verdict, module_json};
use ns_syntax::ast::Dialect;

/// A module with a node of every kind the abstract syntax has dumps as the
/// line recorded beside it, which the model's `FromJson` reads back and
/// its `ToJson` writes again byte for byte (`lake exe syntax-round-trip`)
/// and the model's `abstractOf` of its own parse reproduces. Its string
/// literal holds a tab, a line feed, a control character, a backslash, a
/// quote and characters beyond ASCII, which the line escapes as the
/// model's `Json.compress` does.
// spec: syntax.compilation-unit
// spec: syntax.language-id
// spec: syntax.class-declaration
// spec: syntax.class-body
// spec: syntax.slot-definition
// spec: syntax.lazy-slot
// spec: syntax.method
// spec: syntax.message-pattern
// spec: syntax.type
// spec: syntax.where-clause
// spec: syntax.code-body
// spec: syntax.statements
// spec: syntax.precedence
// spec: syntax.cascade
// spec: syntax.eventual-send
// spec: syntax.generic-keyword
// spec: syntax.implicit-keyword-send
// spec: syntax.outer.send
// spec: syntax.outer.alone
// spec: syntax.literal
// spec: syntax.pattern
// spec: syntax.tuple
// spec: syntax.block
// spec: syntax.primary
#[test]
fn a_module_with_every_node_kind_dumps_the_recorded_line() {
    let source = include_str!("fixtures/syntax/every_node_kind.ns");
    let expected = include_str!("fixtures/syntax/every_node_kind.json");
    assert_eq!(
        dump(source, "every_node_kind.ns", Reading::Module),
        expected.trim_end()
    );
}

/// An empty class side `: ()` and an absent one are the same program, so
/// the abstract syntax reads the first as absent and the formatter, which
/// drops it (formatting.md, rule 8), leaves the abstract syntax as it was.
// spec: syntax.class-side
// spec: semantics.class-side
#[test]
fn formatting_away_an_empty_class_side_leaves_the_abstract_syntax_unchanged() {
    let source = "class A = B () () : ()\n";
    let formatted = ns_syntax::format(source).expect("the source is valid");
    assert!(!formatted.contains(':'), "the formatter drops `: ()`");
    let before = dump(source, "A.ns", Reading::Module);
    assert_eq!(dump(&formatted, "A.ns", Reading::Module), before);
    assert!(before.contains(r#""class_side":null"#));
}

/// A refused module dumps the rule its first refusal names, and no
/// position.
// spec: syntax.slot-definition
#[test]
fn a_refused_module_dumps_its_rule() {
    let source = indoc! {"
        class C = ( | x = . | ) ()
    "};
    assert_eq!(
        dump(source, "Refused.ns", Reading::Module),
        r#"{"editor":"errors","file":"Refused.ns","refusal":{"rule":"syntax.slot-definition"}}"#
    );
}

/// A `^` in a class header's initializer expressions is refused, so the
/// dump never meets one there: the book's `initExprs` holds expressions.
// spec: syntax.class-header
#[test]
fn a_return_among_a_header_s_initializer_expressions_is_refused() {
    let source = indoc! {"
        class C = ( ^ 3 ) ()
    "};
    assert!(ns_syntax::parse(source).is_err());
    assert!(dump(source, "Return.ns", Reading::Module).contains(r#""refusal""#));
}

/// A return among a header's initializer expressions, which no module
/// derives, stops the dump rather than dump its expression alone, which
/// would hide the `^` from the comparison.
// spec: syntax.class-header
#[test]
fn a_return_among_a_header_s_initializer_expressions_stops_the_dump() {
    let source = indoc! {"
        class C = ( 3 ) ()
    "};
    let Ok(mut module) = ns_syntax::parse(source) else {
        panic!("a header's initializer expression derives");
    };
    let initializer = &mut module.root_class.instance_side.initializer_expressions[0];
    let ns_syntax::ast::StatementKind::Expression(expression) = initializer.kind.clone() else {
        panic!("the initializer is an expression");
    };
    initializer.kind = ns_syntax::ast::StatementKind::Return(expression);
    let stopped = std::panic::catch_unwind(|| module_json(&module));
    let Err(payload) = stopped else {
        panic!("the dump wrote a return as its expression");
    };
    let message = payload
        .downcast_ref::<&str>()
        .map(|message| message.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    assert!(
        message.contains("a class header's initializer expression is a return"),
        "{message}"
    );
}

/// A text the lexer refuses dumps the lexer's rule.
// spec: lex.string.single-quoted
#[test]
fn a_text_the_lexer_refuses_dumps_the_lexers_rule() {
    let source = indoc! {"
        class C = ( 'open
    "};
    assert_eq!(
        dump(source, "Open.ns", Reading::Module),
        r#"{"editor":"errors","file":"Open.ns","refusal":{"rule":"lex.string.single-quoted"}}"#
    );
}

/// A code body read alone in a dialect dumps its dialect and the body, the
/// implicit receiver of its keyword send `null`.
// spec: syntax.code-body
// spec: syntax.implicit-keyword-send
#[test]
fn a_code_body_dumps_its_dialect_and_body() {
    let line = dump(
        "at: 1. return 2",
        "Body.ns",
        Reading::CodeBody(Dialect::NewspeakNext),
    );
    assert_eq!(
        line,
        concat!(
            r#"{"dialect":"NewspeakNext","file":"Body.ns","syntax":{"statements":["#,
            r#"{"expression":{"kind":"Send","messages":[{"arguments":[{"kind":"Literal","#,
            r#""literal":{"kind":"Integer","text":"1","value":"1"}}],"eventual":false,"#,
            r#""selector":{"kind":"Keyword","name":"at:"},"type_arguments":null}],"#,
            r#""receiver":null},"kind":"Expression"},"#,
            r#"{"expression":{"kind":"Literal","literal":{"kind":"Integer","text":"2","value":"2"}},"#,
            r#""kind":"Return"}],"temporaries":[]}}"#
        )
    );
}

/// A refused code body names its dialect beside its rule, so that the
/// differential run reads it in the dialect it was refused in, and
/// carries no `editor`, which only a module's line has.
// spec: syntax.code-body
// spec: syntax.dialect
#[test]
fn a_refused_code_body_dumps_its_dialect_and_rule() {
    assert_eq!(
        dump("1 +", "Body.ns", Reading::CodeBody(Dialect::Newspeak3)),
        r#"{"dialect":"Newspeak3","file":"Body.ns","refusal":{"rule":"syntax.code-body"}}"#
    );
}

/// The editor's verdict holds `parse_for_editor` to decision 16 of
/// `docs/design/formal-model.md`: an accepted module gets `parse`'s module
/// and no error, `"same"`; a refused one at least one error, `"errors"`;
/// a recovered module without an error that is not `parse`'s is
/// `"neither"`, which the differential run refuses for every text.
// spec: syntax.peg
#[test]
fn the_editor_verdict_says_whether_the_recovery_kept_its_two_properties() {
    let accepted = indoc! {"
        class C = () ( m = ( ^1 ) )
    "};
    let other = indoc! {"
        class D = () ()
    "};
    let module = ns_syntax::parse(accepted).unwrap_or_else(|_| panic!("accepted"));
    let different = ns_syntax::parse(other).unwrap_or_else(|_| panic!("accepted"));
    assert_eq!(editor_verdict(accepted, Some(&module)), "same");
    assert_eq!(editor_verdict(accepted, Some(&different)), "neither");
    assert_eq!(editor_verdict(accepted, None), "neither");
    assert_eq!(editor_verdict("class C = (", None), "errors");
}

/// A chain of 100,000 sends dumps as one send with 100,000 messages on a
/// thread with a stack far smaller than a recursion along the receiver
/// would need: every chain length is valid Newspeak.
// spec: syntax.precedence
#[test]
fn a_chain_of_a_hundred_thousand_sends_dumps_without_recursing_along_it() {
    const LINKS: usize = 100_000;
    let source = format!(
        "class C = () (\n  m = (\n    ^self{}\n  )\n)\n",
        " foo".repeat(LINKS)
    );
    let line = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || dump(&source, "Chain.ns", Reading::Module))
        .expect("spawn the dumping thread")
        .join()
        .expect("the dump does not overflow its stack");
    assert_eq!(line.matches(r#""name":"foo""#).count(), LINKS);
    assert_eq!(line.matches(r#""kind":"Send""#).count(), 1);
}

/// The command prints one line a file, naming the file as given, and
/// refuses an unknown dialect with exit status 2.
// spec: syntax.code-body
#[test]
fn the_command_prints_a_line_a_file_and_refuses_an_unknown_dialect() {
    let directory = ScratchDirectory::new("dump-syntax");
    let module = directory.join("Module.ns");
    std::fs::write(
        &module,
        indoc! {"
            class C = () ()
        "},
    )
    .unwrap();
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next-analyzer"))
        .arg("dump-syntax")
        .arg(&module)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.starts_with(r#"{"dialect":"Newspeak3","editor":"same","file":""#));

    let refused = common::target_command(env!("CARGO_BIN_EXE_ns-next-analyzer"))
        .args(["dump-syntax", "--code-body", "Newspeak4"])
        .arg(&module)
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
}
