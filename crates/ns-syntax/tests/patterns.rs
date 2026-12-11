//! Pattern literals read by the book's productions
//! (`docs/spec/language/grammar.md`, `r[syntax.pattern]`): each form into
//! its node, each closing `>` split where a run of them closes several
//! patterns, the refusal naming its rule, and a pattern's comments
//! attached to it and printed back where they stood.

use indoc::indoc;
use ns_syntax::ast::{
    Anchor, Expression, ExpressionKind, Literal, Module, Pattern, PatternBody, PatternLiteral,
    PatternValue, Selector, Statement, StatementKind,
};

fn module(source: &str) -> Module {
    match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

/// The expression `^EXPRESSION` returns in a method `m`.
fn returned(expression: &str) -> Expression {
    let text = format!("class A = () ( m = ( ^{expression} ) )");
    let module = module(&text);
    let method = module
        .root_class
        .instance_side
        .methods()
        .next()
        .expect("a method");
    match &method.body.statements[..] {
        [
            Statement {
                kind: StatementKind::Return(value),
                ..
            },
        ] => value.clone(),
        other => panic!("{text}: {other:?}"),
    }
}

/// The pattern literal `^PATTERN` returns.
fn pattern(source: &str) -> Pattern {
    let expression = returned(source);
    match expression.kind {
        ExpressionKind::Literal(Literal::Pattern(pattern)) => *pattern,
        other => panic!("{source}: {other:?}"),
    }
}

/// The keywords of a keyword pattern, each with its value.
fn keywords(pattern: &Pattern) -> Vec<(String, Option<PatternValue>)> {
    let PatternBody::Keywords(keywords) = &pattern.body else {
        panic!("a keyword pattern: {pattern:?}");
    };
    keywords
        .iter()
        .map(|keyword| (keyword.keyword.name.clone(), keyword.value.clone()))
        .collect()
}

/// The text of a literal a pattern holds, a tuple's from the source.
fn literal_text(literal: &PatternLiteral) -> String {
    match literal {
        PatternLiteral::Tuple(tuple) => {
            let ExpressionKind::DynamicArray { elements, .. } = &tuple.kind else {
                panic!("a tuple: {tuple:?}");
            };
            format!("{{{} elements}}", elements.len())
        }
        spelled => spelled.text().expect("a spelling").to_string(),
    }
}

/// The rules the refusals of `source` name, with their messages.
fn refusals(source: &str) -> Vec<(Option<&'static str>, String)> {
    match ns_syntax::parse(source) {
        Ok(_) => panic!("{source}: accepted"),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.rule, diagnostic.message.clone()))
            .collect(),
    }
}

fn formatted(source: &str) -> String {
    match ns_syntax::format(source) {
        Ok(text) => text,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

// spec: syntax.pattern
#[test]
fn a_wildcard_pattern_is_an_underscore() {
    let wildcard = pattern("<_>");
    assert!(
        matches!(wildcard.body, PatternBody::Wildcard(_)),
        "{wildcard:?}"
    );
}

// spec: syntax.pattern
#[test]
fn a_literal_pattern_is_a_number_a_symbol_a_string_or_a_tuple() {
    for (source, expected) in [
        ("<1>", "1"),
        ("<16rFF>", "16rFF"),
        ("<2.5>", "2.5"),
        ("<#foo>", "#foo"),
        ("<#at:put:>", "#at:put:"),
        ("<'it''s'>", "'it''s'"),
        ("<{1. 2}>", "{2 elements}"),
    ] {
        let literal = pattern(source);
        let PatternBody::Literal(value) = &literal.body else {
            panic!("{source}: {literal:?}");
        };
        assert_eq!(literal_text(value), expected, "{source}");
    }
}

// spec: syntax.pattern
#[test]
fn a_tuple_in_a_pattern_holds_its_parsed_elements() {
    let literal = pattern("<{1. <a: 2>}>");
    let PatternBody::Literal(PatternLiteral::Tuple(tuple)) = &literal.body else {
        panic!("{literal:?}");
    };
    let ExpressionKind::DynamicArray { elements, .. } = &tuple.kind else {
        panic!("{tuple:?}");
    };
    assert_eq!(elements.len(), 2);
    assert!(matches!(
        &elements[1].kind,
        ExpressionKind::Literal(Literal::Pattern(_))
    ));
}

// spec: syntax.pattern
#[test]
fn a_keyword_pattern_is_keywords_each_with_an_optional_value() {
    let pairs = keywords(&pattern("<x: _ y: 1 z: ?name w: 'a'>"));
    let names: Vec<&str> = pairs.iter().map(|(keyword, _)| keyword.as_str()).collect();
    assert_eq!(names, ["x:", "y:", "z:", "w:"]);
    assert!(matches!(pairs[0].1, Some(PatternValue::Wildcard(_))));
    let Some(PatternValue::Literal(one)) = &pairs[1].1 else {
        panic!("{pairs:?}");
    };
    assert_eq!(literal_text(one), "1");
    let Some(PatternValue::Binding(name)) = &pairs[2].1 else {
        panic!("{pairs:?}");
    };
    assert_eq!(name.name, "name");
    let Some(PatternValue::Literal(string)) = &pairs[3].1 else {
        panic!("{pairs:?}");
    };
    assert_eq!(literal_text(string), "'a'");
}

// spec: syntax.pattern
#[test]
fn a_binding_s_mark_and_name_may_stand_apart() {
    let pairs = keywords(&pattern("<x: ? name>"));
    let Some(PatternValue::Binding(name)) = &pairs[0].1 else {
        panic!("{pairs:?}");
    };
    assert_eq!(name.name, "name");
}

// spec: syntax.pattern
#[test]
fn a_keyword_s_value_may_be_left_out_before_the_end_and_the_next_keyword() {
    let alone = keywords(&pattern("<x:>"));
    assert_eq!(alone.len(), 1);
    assert!(alone[0].1.is_none());
    let pairs = keywords(&pattern("<x: y: 1>"));
    assert_eq!(pairs.len(), 2);
    assert!(pairs[0].1.is_none());
    assert!(pairs[1].1.is_some());
}

// spec: syntax.pattern
// spec: syntax.closing-angle
#[test]
fn nested_patterns_close_with_one_run_of_angles() {
    let outer = pattern("<x: <y: 1>>");
    let pairs = keywords(&outer);
    let Some(PatternValue::Nested(inner)) = &pairs[0].1 else {
        panic!("{pairs:?}");
    };
    assert_eq!(keywords(inner)[0].0, "y:");
    let outermost = pattern("<x: <y: <z: 1>>>");
    let Some(PatternValue::Nested(middle)) = &keywords(&outermost)[0].1 else {
        panic!("{outermost:?}");
    };
    let Some(PatternValue::Nested(innermost)) = &keywords(middle)[0].1 else {
        panic!("{middle:?}");
    };
    let Some(PatternValue::Literal(one)) = &keywords(innermost)[0].1 else {
        panic!("{innermost:?}");
    };
    assert_eq!(literal_text(one), "1");
    // Each pattern's span ends at its own `>`.
    let source = "class A = () ( m = ( ^<x: <y: <z: 1>>> ) )";
    let start = source.find('<').expect("the pattern");
    let parsed = module(source);
    let method = parsed.root_class.instance_side.methods().next().expect("m");
    let StatementKind::Return(value) = &method.body.statements[0].kind else {
        panic!("a return");
    };
    let ExpressionKind::Literal(Literal::Pattern(outermost)) = &value.kind else {
        panic!("{value:?}");
    };
    assert_eq!(outermost.span.text(source), "<x: <y: <z: 1>>>");
    assert_eq!(outermost.span.start as usize, start);
    let Some(PatternValue::Nested(middle)) = &keywords(outermost)[0].1 else {
        panic!("{outermost:?}");
    };
    assert_eq!(middle.span.text(source), "<y: <z: 1>>");
}

// spec: syntax.closing-angle
#[test]
fn a_pattern_s_closing_angle_splits_what_touches_it() {
    // `>=` after a pattern is its `>` and the `=` sent to it.
    let expression = returned("<x: 1>= 2");
    let ExpressionKind::Send(send) = &expression.kind else {
        panic!("{expression:?}");
    };
    assert!(matches!(
        &send.receiver.kind,
        ExpressionKind::Literal(Literal::Pattern(_))
    ));
    assert_eq!(send.message.selector, Selector::Binary("=".into()));
    let printed = formatted("class A = () ( m = ( ^<x: 1>= 2 ) )");
    assert!(printed.contains("^<x: 1> = 2"), "{printed}");
}

// spec: syntax.pattern
#[test]
fn a_pattern_none_of_the_forms_is_refused_naming_the_rule() {
    for source in [
        "class A = () ( m = ( ^< > ) )",
        "class A = () ( m = ( ^<foo> ) )",
    ] {
        let found = refusals(source);
        assert!(
            found.contains(&(
                Some("syntax.pattern"),
                "expected `_`, a literal or a keyword in a pattern (§5.1.9)".to_string()
            )),
            "{source}: {found:?}"
        );
    }
    let found = refusals("class A = () ( m = ( ^<x: foo> ) )");
    assert!(
        found.contains(&(
            Some("syntax.pattern"),
            "expected `_`, a literal, `?name` or a nested pattern (§5.1.9)".to_string()
        )),
        "{found:?}"
    );
}

// spec: syntax.nesting-limit
#[test]
fn patterns_nest_at_most_as_deep_as_the_limit() {
    let source = format!(
        "class A = () ( m = ( ^{}1{} ) )",
        "<a: ".repeat(200),
        ">".repeat(200)
    );
    let found = refusals(&source);
    assert!(
        found.contains(&(
            Some("syntax.nesting-limit"),
            "pattern nested too deeply".to_string()
        )),
        "{found:?}"
    );
}

// spec: syntax.pattern
#[test]
fn a_comment_inside_a_pattern_is_attached_to_it() {
    let literal = pattern("<x: (* first *) 1 y: (* second *) ?name>");
    assert_eq!(literal.comments.len(), 2, "{literal:?}");
    // `<` and `x:` stand before the first, `1` and `y:` after them before
    // the second.
    assert_eq!(literal.comments[0].anchor, Anchor::Inner(2));
    assert_eq!(literal.comments[1].anchor, Anchor::Inner(4));
    let outer = pattern("<x: (* before *) <y: 1> (* after *)>");
    let Some(PatternValue::Nested(inner)) = &keywords(&outer)[0].1 else {
        panic!("{outer:?}");
    };
    let anchors: Vec<Anchor> = inner
        .comments
        .iter()
        .map(|comment| comment.anchor)
        .collect();
    assert_eq!(anchors, [Anchor::Before, Anchor::After]);
}

// spec: syntax.pattern
#[test]
fn a_comment_inside_a_pattern_is_printed_where_it_stood() {
    let source = indoc! {"
        class A = () (
          m = (
            ^<x: (* first *) 1 y: ?name (* named *) z: (* nested *) <w: _ (* any *)>>.
          )
        )
    "};
    let printed = formatted(source);
    assert_eq!(printed, source);
    assert_eq!(formatted(&printed), printed, "not idempotent:\n{printed}");
}

// spec: syntax.metadata
#[test]
fn a_metadata_comment_inside_a_pattern_is_kept() {
    let source = indoc! {"
        class A = () (
          m = (
            ^<x: (* :note: any *) _>.
          )
        )
    "};
    assert_eq!(formatted(source), source);
}

// spec: syntax.pattern
#[test]
fn every_pattern_form_prints_back_as_itself() {
    // The layout is the formatter's (`docs/design/formatting.md`, rule
    // 18): nothing inside the angles, a space after each keyword and
    // between the pairs, a tuple as every tuple is (rule 17).
    let source = indoc! {"
        class A = () (
          m = (
            ^{<_>. <1>. <#foo>. <'a'>. <{1. 2}>. <x:>. <x: y: 1>. <x: ?y z: _>. <x: <y: <z: 1>>>}.
          )
        )
    "};
    assert_eq!(formatted(source), source);
}

// spec: syntax.pattern
#[test]
fn a_pattern_s_layout_is_decided_from_its_structure() {
    let source = indoc! {"
        class A = () (
          m = (
            ^< x:1    y: ?  z >.
          )
        )
    "};
    let printed = formatted(source);
    assert!(printed.contains("^<x: 1 y: ?z>."), "{printed}");
    // A binary symbol is kept apart from the `>` it would swallow.
    let source = indoc! {"
        class A = () (
          m = (
            ^<#+ >.
          )
        )
    "};
    let printed = formatted(source);
    assert!(printed.contains("^<#+ >."), "{printed}");
    assert_eq!(formatted(&printed), printed);
}

// spec: syntax.pattern
#[test]
fn a_pattern_s_tuple_is_laid_out_as_every_tuple() {
    let source = indoc! {"
        class A = () (
          m = (
            ^<x: {1.   2}>.
          )
        )
    "};
    assert!(formatted(source).contains("^<x: {1. 2}>."));
    // A tuple broken by a comment that ends its line breaks as every
    // tuple, one element a line, wherever it stood in the source.
    let source = indoc! {"
        class A = () (
          m = (
        ^<x: {
        1. /// one
               2}>.
          )
        )
    "};
    let expected = indoc! {"
        class A = () (
          m = (
            ^<x: {
              1. /// one
              2.
            }>.
          )
        )
    "};
    let printed = formatted(source);
    assert_eq!(printed, expected);
    assert_eq!(formatted(&printed), printed);
}

// spec: syntax.pattern
#[test]
fn a_comment_that_ends_its_line_in_a_pattern_keeps_ending_it() {
    let source = indoc! {"
        class A = () (
          m = (
            ^<x: /// first
            1 y: ? (* c *) z>.
          )
        )
    "};
    // The pattern goes on at the line's indentation, and a comment
    // between `?` and its name stays between them (rule 18).
    let expected = indoc! {"
        class A = () (
          m = (
            ^<x: /// first
            1 y: ? (* c *)z>.
          )
        )
    "};
    let printed = formatted(source);
    assert_eq!(printed, expected);
    assert_eq!(
        formatted(&printed),
        printed,
        "not idempotent:
{printed}"
    );
}
