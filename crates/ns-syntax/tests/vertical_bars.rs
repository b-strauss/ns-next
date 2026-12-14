//! Vertical bars read as Bracha's canonical grammar reads them
//! (`docs/spec/language/grammar.md`, `r[syntax.vertical-bar]`): where the
//! grammar expects a `|` -- a block's parameters' end, a slot section's
//! delimiters -- the token `||` is two of them, and a simultaneous
//! section's `||` may be written `| |`. Each text into its tree, the
//! refusals Bracha's grammar refuses too, the printed form a fixed point
//! that says what the source says, and a comment between two bars
//! attached and printed back.

use indoc::indoc;
use ns_syntax::ast::{
    Anchor, BlockExpression, CodeBody, Expression, ExpressionKind, Module, Selector, StatementKind,
};

fn module(source: &str) -> Module {
    match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

/// `body` as the body of a method `m` of a class `A`.
fn in_method(body: &str) -> String {
    format!("class A = () ( m = ( {body} ) )")
}

/// The body of the method `m` whose body is `body`.
fn method_body(body: &str) -> CodeBody {
    let source = in_method(body);
    let module = module(&source);
    let method = module
        .root_class
        .instance_side
        .methods()
        .next()
        .expect("a method");
    method.body.clone()
}

/// The block `^BLOCK` returns.
fn block(source: &str) -> BlockExpression {
    let body = method_body(&format!("^{source}"));
    match &body.statements[..] {
        [statement] => match &statement.kind {
            StatementKind::Return(Expression {
                kind: ExpressionKind::Block(block),
                ..
            }) => (**block).clone(),
            other => panic!("{source}: {other:?}"),
        },
        other => panic!("{source}: {other:?}"),
    }
}

fn parameter_names(block: &BlockExpression) -> Vec<&str> {
    block
        .parameters
        .iter()
        .map(|parameter| parameter.name.name.as_str())
        .collect()
}

/// Each temporary's name and whether it was declared simultaneous.
fn temporaries(body: &CodeBody) -> Vec<(&str, bool)> {
    body.temporaries
        .iter()
        .map(|slot| (slot.name.name.as_str(), slot.simultaneous))
        .collect()
}

fn refused(source: &str) -> bool {
    ns_syntax::parse(source).is_err()
}

fn formatted(source: &str) -> String {
    match ns_syntax::format(source) {
        Ok(text) => text,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

/// Formats `source` and holds the result to being a fixed point that says
/// what `source` says, comments and their anchors included.
fn reprinted(source: &str) -> String {
    let printed = formatted(source);
    assert_eq!(formatted(&printed), printed, "not idempotent:\n{printed}");
    assert_eq!(
        module(&printed).without_positions(),
        module(source).without_positions(),
        "the reprint of {source} says something else:\n{printed}"
    );
    printed
}

// spec: syntax.vertical-bar
// spec: syntax.block
// spec: syntax.slot-section
#[test]
fn a_double_bar_after_block_parameters_ends_them_and_opens_the_temporaries() {
    let read = block("[:x || t | t]");
    assert_eq!(parameter_names(&read), ["x"]);
    assert_eq!(temporaries(&read.body), [("t", false)]);
    assert_eq!(read.body.statements.len(), 1);
}

// spec: syntax.vertical-bar
// spec: syntax.block
// spec: syntax.slot-section
#[test]
fn three_bars_after_block_parameters_end_them_and_write_an_empty_section() {
    // The parameters' `|`, then `||`: the simultaneous reading needs four
    // bars, so the sequential one reads an empty section.
    let read = block("[:x ||| x]");
    assert_eq!(parameter_names(&read), ["x"]);
    assert!(read.body.temporaries.is_empty());
    assert!(read.body.temporaries_delimiters.is_some());
    assert_eq!(read.body.statements.len(), 1);
}

// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn a_simultaneous_section_may_be_written_with_spaced_bars() {
    let body = method_body("| | a = 1. | | ^a");
    assert_eq!(temporaries(&body), [("a", true)]);
    assert_eq!(body.statements.len(), 1);
    let source = "class C = ( | | a = 1. | | ) ()";
    let header = module(source);
    let slots: Vec<(&str, bool)> = header
        .root_class
        .instance_side
        .header_slots
        .iter()
        .map(|slot| (slot.name.name.as_str(), slot.simultaneous))
        .collect();
    assert_eq!(slots, [("a", true)]);
    // Written either way, the delimiter is the same.
    assert_eq!(
        module(source).without_positions(),
        module("class C = ( || a = 1. || ) ()").without_positions()
    );
}

// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn two_bars_before_a_statement_are_an_empty_sequential_section() {
    for body in ["| | ^1", "|| ^1"] {
        let read = method_body(body);
        assert!(read.temporaries.is_empty(), "{body}");
        assert!(read.temporaries_delimiters.is_some(), "{body}");
        assert_eq!(read.statements.len(), 1, "{body}");
    }
}

// spec: syntax.vertical-bar
// spec: syntax.slot-section
// spec: syntax.block
#[test]
fn the_forms_read_before_stay_read_as_before() {
    let read = block("[:x | || x]");
    assert_eq!(parameter_names(&read), ["x"]);
    assert!(read.body.temporaries.is_empty());
    assert_eq!(read.body.statements.len(), 1);
    let body = method_body("|| a = 1. || ^a");
    assert_eq!(temporaries(&body), [("a", true)]);
    let joined = method_body("|| a = 1. b = 2. || ^a ||| b");
    assert_eq!(temporaries(&joined), [("a", true), ("b", true)]);
    let StatementKind::Return(Expression {
        kind: ExpressionKind::Send(send),
        ..
    }) = &joined.statements[0].kind
    else {
        panic!("`^a ||| b`");
    };
    assert_eq!(send.message.selector, Selector::Binary("|||".to_string()));
}

// spec: syntax.vertical-bar
// spec: syntax.binary-operator
// spec: syntax.double-bar-selector
#[test]
fn a_double_bar_where_a_selector_stands_is_a_selector() {
    let body = method_body("^self || self");
    let StatementKind::Return(Expression {
        kind: ExpressionKind::Send(send),
        ..
    }) = &body.statements[0].kind
    else {
        panic!("`self || self`");
    };
    assert_eq!(send.message.selector, Selector::Binary("||".to_string()));
    // A cascade's `||` takes no `|` apart from it as its argument.
    assert!(refused(&in_method("^self foo; || | 3")));
    assert!(!refused(&in_method("^self foo; ||| 3")));
}

/// What Bracha's grammar refuses: four bars after a block's parameters
/// are its `|`, then an empty section, then a `|` no statement begins
/// with; a block whose `||` ends its parameters has a `|` left that
/// opens a section never closed; and a simultaneous section closed by
/// `||` before a third bar leaves that bar where a statement or an
/// initializer expression stands.
// spec: syntax.vertical-bar
// spec: syntax.block
// spec: syntax.slot-section
#[test]
fn a_bar_left_over_is_refused() {
    for body in [
        "^[:x |||| y = 1. || y]",
        "^[:x || x]",
        "|| a ||| b || ^a",
        "||| a",
    ] {
        assert!(refused(&in_method(body)), "`{body}` parsed");
    }
    assert!(refused("class C = ( || a ||| b || ) ()"));
}

// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn spaced_bars_print_as_the_double_bar() {
    let printed = reprinted(&in_method("| | a = 1. | | ^a"));
    assert_eq!(
        printed,
        indoc! {"
            class A = () (
              m = (
                ||
                  a = 1.
                ||
                ^a.
              )
            )
        "}
    );
    assert_eq!(
        reprinted("class C = ( | | a = 1. | | ) ()"),
        indoc! {"
            class C = (
              ||
                a = 1.
              ||
            ) ()
        "}
    );
}

// spec: syntax.vertical-bar
// spec: syntax.block
#[test]
fn every_accepted_form_prints_as_a_fixed_point_that_says_the_same() {
    for body in [
        "^[:x || t | t]",
        "^[:x ||| x]",
        "| | a = 1. | | ^a",
        "| | ^1",
        "|| ^1",
        "^[:x | || x]",
        "|| a = 1. || ^a",
        "^[:x | | | a = x. | | a]",
    ] {
        reprinted(&in_method(body));
    }
}

/// A comment between the two bars of a simultaneous section's delimiter
/// is an inner comment of the body after the first bar, and prints back
/// between them, on a line of its own.
// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn a_comment_between_two_bars_is_attached_and_printed_back() {
    let opening = method_body("| (* c *) | a = 1. || ^a");
    assert_eq!(temporaries(&opening), [("a", true)]);
    let anchors: Vec<Anchor> = opening
        .comments
        .iter()
        .map(|comment| comment.anchor)
        .collect();
    assert_eq!(anchors, [Anchor::Inner(1)]);
    let closing = method_body("|| a = 1. | (* d *) | ^a");
    let anchors: Vec<Anchor> = closing
        .comments
        .iter()
        .map(|comment| comment.anchor)
        .collect();
    assert_eq!(anchors, [Anchor::Inner(3)]);
    assert_eq!(
        reprinted(&in_method("| (* c *) | a = 1. | (* d *) | ^a")),
        indoc! {"
            class A = () (
              m = (
                |
                (* c *)
                |
                  a = 1.
                |
                (* d *)
                |
                ^a.
              )
            )
        "}
    );
}

/// An empty simultaneous section holding a comment keeps its four bars,
/// so that the comment keeps its place among them.
// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn an_empty_simultaneous_section_holding_a_comment_keeps_its_bars() {
    for (body, anchor) in [
        ("|| (* c *) || ^1", Anchor::Inner(2)),
        ("| (* c *) | | | ^1", Anchor::Inner(1)),
    ] {
        let read = method_body(body);
        assert!(read.temporaries.is_empty(), "{body}");
        let anchors: Vec<Anchor> = read.comments.iter().map(|comment| comment.anchor).collect();
        assert_eq!(anchors, [anchor], "{body}");
        reprinted(&in_method(body));
    }
    assert_eq!(
        reprinted(&in_method("| (* c *) | | | ^1")),
        indoc! {"
            class A = () (
              m = (
                |
                (* c *)
                |
                ||
                ^1.
              )
            )
        "}
    );
    let header = "class C = ( | (* c *) | | | ) ()";
    assert!(
        module(header)
            .root_class
            .instance_side
            .header_slots
            .is_empty()
    );
    assert_eq!(
        reprinted(header),
        indoc! {"
            class C = (
              |
              (* c *)
              |
              ||
            ) ()
        "}
    );
    // The sequential one keeps its two.
    let read = method_body("| (* c *) | ^1");
    let anchors: Vec<Anchor> = read.comments.iter().map(|comment| comment.anchor).collect();
    assert_eq!(anchors, [Anchor::Inner(1)]);
    reprinted(&in_method("| (* c *) | ^1"));
}

/// An empty section's tokens are nobody's, however its bars are written,
/// and a comment around it attaches as it does without it.
// spec: syntax.vertical-bar
// spec: syntax.slot-section
#[test]
fn an_empty_section_written_with_spaced_bars_is_dropped() {
    for body in ["| | | | ^1", "|| || ^1", "| | ^1", "|| ^1"] {
        assert_eq!(
            reprinted(&in_method(&format!("(* lead *) {body}"))),
            reprinted(&in_method("(* lead *) ^1")),
            "{body}"
        );
    }
}
