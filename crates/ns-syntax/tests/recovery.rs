//! The module `parse_for_editor` answers for a source with errors: what an
//! editor shows while a file is typed. Each test asserts that what follows
//! the error survives, with its name and span.

mod common;

use common::reference_repair::{selector, well_formed};
use indoc::{formatdoc, indoc};
use ns_syntax::ast::{ClassBody, Module, SlotDeclaration};

fn recovered(source: &str) -> (Module, Vec<String>) {
    let parsed = ns_syntax::parse_for_editor(source);
    let messages = parsed
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    (parsed.module, messages)
}

fn method_names(body: &ClassBody) -> Vec<String> {
    body.methods()
        .map(|method| selector(&method.pattern))
        .collect()
}

fn class_names(body: &ClassBody) -> Vec<String> {
    body.nested_classes()
        .map(|class| class.name.name.clone())
        .collect()
}

#[test]
fn a_clean_source_parses_as_parse_parses_it() {
    let source = indoc! {"
        (* A module. *)
        class Module = () (
            run = ( ^1 )
        ) : ()
    "};
    let parsed = ns_syntax::parse_for_editor(source);
    assert!(parsed.diagnostics.is_empty());
    assert_eq!(Ok(parsed.module), ns_syntax::parse(source).map_err(|_| ()));
    assert_eq!(Ok(parsed.tokens), ns_syntax::lex(source).map_err(|_| ()));
    assert_eq!(parsed.comments.len(), 1);
}

/// A block of `///` lines reaches the editor as one comment with its text.
#[test]
fn a_line_comment_block_is_one_comment_with_its_text() {
    let source = indoc! {"
        /// A module,
        /// documented.
        class Module = () (
            run = ( ^1 )
        ) : ()
    "};
    let parsed = ns_syntax::parse_for_editor(source);
    assert!(parsed.diagnostics.is_empty());
    let [comment] = parsed.comments.as_slice() else {
        panic!("one comment, not {}", parsed.comments.len());
    };
    assert_eq!(comment.kind, ns_syntax::CommentKind::Line);
    assert_eq!(comment.text(source), "A module,\ndocumented.");
}

/// A lexer error does not stop the parse: the editor still gets the
/// members around it.
#[test]
fn every_lexer_error_still_answers_a_module() {
    for broken in ["^#", "^#(1)", "^\u{00a7}", "^x := 1"] {
        let source = formatdoc! {"
            class Module = () (
                first = ( {broken} )
                second = ( ^2 )
            ) : ()
        "};
        let (module, messages) = recovered(&source);
        assert!(!messages.is_empty(), "{broken}");
        assert!(
            method_names(&module.root_class.instance_side).contains(&"second".to_string()),
            "{broken}: {messages:?}"
        );
    }
    for unterminated in ["^'open", "(* open"] {
        let source = formatdoc! {"
            class Module = () (
                first = ( {unterminated}
        "};
        let (_, messages) = recovered(&source);
        assert!(!messages.is_empty(), "{unterminated}");
    }
}

#[test]
fn an_empty_source_answers_a_module() {
    for source in ["", "   \n\t\n"] {
        let (module, messages) = recovered(source);
        assert!(!messages.is_empty());
        assert!(module.root_class.instance_side.methods().next().is_none());
    }
}

/// The case that matters most while typing: a method whose body is not
/// closed yet keeps every member after it.
#[test]
fn a_half_typed_method_keeps_the_members_after_it() {
    let source = indoc! {"
        class Module = () (
            broken = (
                ^1
            second = (
                ^2
            )
            class Inner = () ()
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["broken", "second"],
        "{messages:?}"
    );
    assert_eq!(class_names(&root.instance_side), ["Inner"]);
    let class_side = root.class_side.as_ref().expect("the class side survives");
    assert_eq!(method_names(class_side), ["make"]);
    let broken = root.instance_side.methods().next().expect("a method");
    assert_eq!(
        broken
            .body_delimiters
            .and_then(|delimiters| delimiters.close),
        None
    );
    assert!(
        broken.span.text(source).ends_with("^1"),
        "{}",
        broken.span.text(source)
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// A body not begun yet: the member after it is the statement's own first
/// token, so the body is empty and only its missing `)` is reported.
#[test]
fn an_empty_unclosed_method_keeps_the_members_after_it() {
    let source = indoc! {"
        class Module = () (
            broken = (
            second = (
                ^2
            )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["broken", "second"], "{messages:?}");
    assert!(
        body.methods()
            .next()
            .expect("a method")
            .body
            .statements
            .is_empty()
    );
    assert_eq!(
        body.methods().next().expect("a method").span.text(source),
        "broken = ("
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// A block left open in a method left open: the repair pass closes both
/// before the next member, which and everything after it are read in full.
#[test]
fn an_unclosed_block_in_an_unclosed_method_keeps_the_members_after_it() {
    let source = indoc! {"
        class Module = () (
            first = ( ^[ :each | each
            second = ( ^2 )
            class Inner = () ()
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert_eq!(
        root.instance_side
            .methods()
            .nth(1)
            .expect("a method")
            .span
            .text(source),
        "second = ( ^2 )"
    );
    assert_eq!(class_names(&root.instance_side), ["Inner"]);
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"]
    );
    assert_eq!(
        messages,
        [
            "expected `]` to close the block before the next member",
            "expected `)` to close the method's body before the next member",
        ]
    );
}

/// `name = (expression)` is a comparison as much as a member's start. A
/// statement whose error lies after such a comparison, or inside one that
/// is no clean member, swallowed no member: nothing is invented, and the
/// members after it stay, as without the re-parse.
#[test]
fn a_comparison_that_reads_as_a_member_is_not_one() {
    for statement in [
        "(count = (limit + 1)) ifTrue: [ foo: ]. ^count",
        "^items detect: [:each | each size = (limit + 1)] ifNone: [ foo: ]",
    ] {
        let source = formatdoc! {"
            class Module = () (
                first = ( {statement} )
                second = ( ^2 )
            ) : (
                make = ( ^self new )
            )
        "};
        let (module, messages) = recovered(&source);
        let root = &module.root_class;
        assert_eq!(
            method_names(&root.instance_side),
            ["first", "second"],
            "{statement}: {messages:?}"
        );
        let class_side = root.class_side.as_ref().expect("a class side");
        assert_eq!(method_names(class_side), ["make"], "{statement}");
        assert_eq!(messages.len(), 1, "{statement}: {messages:?}");
    }
}

/// `x = (1 + )` fails as a member itself, so it is none: no method `x` is
/// invented, and the members after it stay.
#[test]
fn a_comparison_that_fails_as_a_member_invents_none() {
    let source = indoc! {"
        class Module = () (
            first = ( x = (1 + ). ^x )
            second = ( ^2 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"],
        "{messages:?}"
    );
    assert_eq!(
        root.instance_side
            .methods()
            .next()
            .expect("a method")
            .body
            .statements
            .len(),
        2
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// An ambiguous source: `+ second = ( ^2 )` and `at: second = ( ^2 )` are
/// members themselves, a binary and a keyword method, so the half-typed
/// send's selector starts the member that holds the error and `second`
/// becomes its parameter.
#[test]
fn a_half_typed_send_before_a_member_starts_the_member_with_its_selector() {
    for (statement, member) in [("^1 +", "+"), ("^dict at:", "at:")] {
        let source = formatdoc! {"
            class Module = () (
                first = ( {statement}
                second = ( ^2 )
            ) : ()
        "};
        let (module, messages) = recovered(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["first", member],
            "{statement}: {messages:?}"
        );
        assert_eq!(messages.len(), 1, "{statement}: {messages:?}");
    }
}

/// A bare `= (` has no message pattern, so it starts no method and no
/// method with an empty selector is invented for it.
#[test]
fn an_equals_sign_without_a_pattern_starts_no_method() {
    let source = indoc! {"
        class Module = () (
            = ( ^1 )
            first = ( ^1 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    assert_eq!(method_names(&module.root_class.instance_side), ["first"]);
    assert_eq!(messages.len(), 1, "{messages:?}");
}

#[test]
fn a_statement_after_a_return_is_skipped_to_the_end_of_the_body() {
    let source = indoc! {"
        class Module = () (
            first = ( ^1. 2 + 3 )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(
        body.methods()
            .next()
            .expect("a method")
            .body
            .statements
            .len(),
        1
    );
    assert!(
        body.methods()
            .next()
            .expect("a method")
            .body_delimiters
            .and_then(|delimiters| delimiters.close)
            .is_some()
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

#[test]
fn junk_between_statements_is_skipped_to_the_next_statement() {
    let source = indoc! {"
        class Module = () (
            first = ( | x | x:: 1 'stray'. ^x )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(
        body.methods()
            .next()
            .expect("a method")
            .body
            .statements
            .len(),
        2
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// A run of tokens no member starts with is one error, not one per token.
#[test]
fn a_run_of_junk_in_a_class_side_is_one_error() {
    let source = indoc! {"
        class Module = () (
            3 4 (5 6) 7
            first = ( ^1 )
        ) : (
            8 9
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(method_names(&root.instance_side), ["first"]);
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"]
    );
    assert_eq!(messages.len(), 2, "{messages:?}");
}

/// Nothing but indentation says where a nested class missing its `)`
/// ends, so the members after it become its own; they survive all the
/// same, with their spans.
#[test]
fn a_nested_class_missing_its_close_keeps_the_members_after_it() {
    let source = indoc! {"
        class Module = () (
            class Inner = () (
                inside = ( ^1 )
            outside = ( ^2 )
        ) : ()
    "};
    let (module, _) = recovered(source);
    let inner = module
        .root_class
        .instance_side
        .nested_classes()
        .next()
        .expect("a nested class");
    assert_eq!(method_names(&inner.instance_side), ["inside", "outside"]);
    assert_eq!(
        inner
            .instance_side
            .methods()
            .nth(1)
            .expect("a method")
            .span
            .text(source),
        "outside = ( ^2 )"
    );
}

#[test]
fn an_unclosed_block_ends_at_the_method_close() {
    let source = indoc! {"
        class Module = () (
            first = ( ^[:each | each
            )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert!(
        body.methods()
            .next()
            .expect("a method")
            .body_delimiters
            .and_then(|delimiters| delimiters.close)
            .is_some()
    );
    let ns_syntax::ast::StatementKind::Return(ns_syntax::ast::Expression {
        kind: ns_syntax::ast::ExpressionKind::Block(block),
        ..
    }) = &body.methods().next().expect("a method").body.statements[0].kind
    else {
        panic!("a returned block");
    };
    assert_eq!(
        block.delimiters.and_then(|delimiters| delimiters.close),
        None
    );
    assert!(
        block.span.text(source).ends_with("each"),
        "{}",
        block.span.text(source)
    );
}

#[test]
fn an_unclosed_parenthesis_stops_at_the_end_of_its_statement() {
    let source = indoc! {"
        class Module = () (
            first = ( | x | x:: (1 + 2. ^x )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(
        body.methods()
            .next()
            .expect("a method")
            .body
            .statements
            .len(),
        2
    );
    assert_eq!(messages.len(), 1, "{messages:?}");
}

#[test]
fn a_tuple_with_junk_keeps_its_elements_and_its_close() {
    let source = indoc! {"
        class Module = () (
            first = ( ^{ 1. 2 3. 4 } )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    let ns_syntax::ast::StatementKind::Return(ns_syntax::ast::Expression {
        kind: ns_syntax::ast::ExpressionKind::DynamicArray { elements, span },
        ..
    }) = &body.methods().next().expect("a method").body.statements[0].kind
    else {
        panic!("a returned tuple");
    };
    assert_eq!(elements.len(), 3);
    assert_eq!(span.text(source), "{ 1. 2 3. 4 }");
}

#[test]
fn an_unclosed_slot_section_stops_at_the_header_close() {
    let source = indoc! {"
        class Module = (
            | first second
        ) (
            run = ( ^first )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    let slot_names: Vec<&str> = body.slots().map(|slot| slot.name.name.as_str()).collect();
    assert_eq!(slot_names, ["first", "second"], "{messages:?}");
    // The last slot ends at its own name, not at the header's `)`.
    assert_eq!(
        body.slots().nth(1).expect("a slot").span.text(source),
        "second"
    );
    assert_eq!(
        body.slot_delimiters.and_then(|delimiters| delimiters.close),
        None
    );
    assert_eq!(method_names(body), ["run"]);
}

/// A type annotation's scan ends at a bracket the annotation did not open,
/// rather than taking it and the rest of the class with it.
#[test]
fn a_half_typed_annotation_does_not_swallow_the_class() {
    let source = indoc! {"
        class Module = (
            | first <Foo |
        ) (
            run = ( ^first )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(body.slots().count(), 1, "{messages:?}");
    assert_eq!(method_names(body), ["run"], "{messages:?}");
    // `|` is a type operator too (`<E | X>`), so the type takes the bar
    // and finds no type after it at the header's `)`: the section is left
    // unclosed, and each of the two is reported.
    assert_eq!(
        messages,
        [
            "expected a type -- a name, a block type, a tuple type or a type in parentheses -- \
             found RightParenthesis",
            "expected Bar, found RightParenthesis",
        ]
    );
    let delimiters = body.slot_delimiters.expect("the section's open bar");
    assert_eq!(delimiters.close, None);
    assert_eq!(
        body.slots().next().expect("a slot").span.text(source),
        "first <Foo |"
    );
}

#[test]
fn half_a_keyword_message_stays_inside_its_statement() {
    let source = indoc! {"
        class Module = () (
            first = ( ^self at: )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(messages.len(), 1, "{messages:?}");
}

/// `| public |` declares no slot; the access modifier takes `public`, and
/// the section's closing bar must stay the close.
#[test]
fn a_slot_section_of_a_modifier_alone_keeps_its_close() {
    let source = indoc! {"
        class Module = (
            | public |
        ) (
            run = ( ^1 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert!(body.slots().next().is_none());
    assert!(
        body.slot_delimiters
            .and_then(|delimiters| delimiters.close)
            .is_some(),
        "{messages:?}"
    );
    assert_eq!(method_names(body), ["run"]);
}

/// A declaration whose name is missing is left out, so the resolver never
/// sees two empty names to call duplicates.
// spec: vm.compiler.only-error-free-source
#[test]
fn a_missing_name_declares_nothing() {
    let source = indoc! {"
        class Module () (
            class Inner = outer () ()
            first = ( ^[: | 1] )
            second = ( ^self foo; )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(root.factory, None, "{messages:?}");
    assert_eq!(
        root.instance_side
            .nested_classes()
            .next()
            .expect("a nested class")
            .superclass,
        None
    );
    assert_eq!(method_names(&root.instance_side), ["first", "second"]);
    let ns_syntax::ast::StatementKind::Return(ns_syntax::ast::Expression {
        kind: ns_syntax::ast::ExpressionKind::Block(block),
        ..
    }) = &root
        .instance_side
        .methods()
        .next()
        .expect("a method")
        .body
        .statements[0]
        .kind
    else {
        panic!("a returned block");
    };
    assert!(block.parameters.is_empty());
    let ns_syntax::ast::StatementKind::Return(ns_syntax::ast::Expression {
        kind: ns_syntax::ast::ExpressionKind::Cascade(cascade),
        ..
    }) = &root
        .instance_side
        .methods()
        .nth(1)
        .expect("a method")
        .body
        .statements[0]
        .kind
    else {
        panic!("a returned cascade");
    };
    assert!(cascade.rest.is_empty());
}

/// The root class is the one declaration kept without a name: without it
/// there is no module, and no class holds it as a member.
#[test]
fn a_root_class_without_a_name_is_kept() {
    let source = indoc! {"
        class = () (
            run = ( ^1 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    assert_eq!(module.root_class.name.name, "", "{messages:?}");
    assert_eq!(method_names(&module.root_class.instance_side), ["run"]);
}

/// A member written inside a block is the block's content: the `|` that
/// ends the block's parameters starts no binary method `|`, and the
/// statement holding it stays whole.
#[test]
fn a_member_inside_a_block_is_none() {
    let source = indoc! {"
        class Module = () (
            first = ( ^items detect: [:each | each = ( ^each ) ] )
            second = ( ^2 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert_eq!(
        root.instance_side
            .methods()
            .next()
            .expect("a method")
            .span
            .text(source),
        "first = ( ^items detect: [:each | each = ( ^each ) ] )"
    );
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"]
    );
    assert_eq!(messages, ["expected an expression, found Caret"]);
}

/// An element that consumed nothing has its one diagnostic; the missing
/// `.` after it is not a second.
#[test]
fn an_empty_tuple_element_is_one_error() {
    let source = indoc! {"
        class Module = () (
            first = ( ^{ = } )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(messages, ["expected an expression, found Equals"]);
}

/// A parenthesis holding junk after its expression skips the junk and
/// takes its own `)`: the statement after it goes on, whole.
#[test]
fn junk_in_a_parenthesis_is_skipped_to_its_close() {
    let source = indoc! {"
        class Module = () (
            first = ( ^( 1 2 ) + 3 )
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(method_names(body), ["first", "second"], "{messages:?}");
    assert_eq!(
        messages,
        ["expected `)` to close the parenthesis, found Number"]
    );
    let statements = &body.methods().next().expect("a method").body.statements;
    assert_eq!(statements.len(), 1);
    let ns_syntax::ast::StatementKind::Return(ns_syntax::ast::Expression {
        kind: ns_syntax::ast::ExpressionKind::Send(send),
        ..
    }) = &statements[0].kind
    else {
        panic!("a returned send");
    };
    assert_eq!(
        send.message.selector,
        ns_syntax::ast::Selector::Binary("+".to_string())
    );
    assert!(matches!(
        send.receiver.kind,
        ns_syntax::ast::ExpressionKind::Literal(ns_syntax::ast::Literal::Integer { .. })
    ));
}

/// A `<:` clause without its receiver is left out, and the `.` after it
/// still ends the application: one error, and the member after it stays.
#[test]
fn a_mixin_clause_without_a_name_keeps_its_dot() {
    let source = indoc! {"
        class Module = () (
            class Inner = Object <: .
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let body = &module.root_class.instance_side;
    assert_eq!(class_names(body), ["Inner"], "{messages:?}");
    assert!(
        body.nested_classes()
            .next()
            .expect("a nested class")
            .mixin_applications
            .is_empty()
    );
    assert_eq!(method_names(body), ["second"]);
    assert_eq!(
        messages,
        ["expected a name to name a superclass, found Dot"]
    );
}

/// A member in a parenthesis in a block is the block's content as well:
/// the parenthesis the statement opened is closed after it, and then the
/// block's `]`.
#[test]
fn a_member_inside_a_parenthesis_inside_a_block_is_none() {
    let source = indoc! {"
        class Module = () (
            first = ( ^items detect: [:each | (each = ( ^each )) ] )
            second = ( ^2 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert_eq!(
        root.instance_side
            .methods()
            .next()
            .expect("a method")
            .span
            .text(source),
        "first = ( ^items detect: [:each | (each = ( ^each )) ] )"
    );
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"]
    );
    assert_eq!(messages, ["expected an expression, found Caret"]);
}

/// A block left open before a member: the next closing bracket after the
/// member is its owner's `)`, so the member is one.
#[test]
fn a_member_after_an_open_block_is_one() {
    let source = indoc! {"
        class Module = () (
            first = ( ^items do: [:each | each foo
            second = ( ^2 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert_eq!(
        root.instance_side
            .methods()
            .nth(1)
            .expect("a method")
            .span
            .text(source),
        "second = ( ^2 )"
    );
    assert_eq!(
        method_names(root.class_side.as_ref().expect("a class side")),
        ["make"]
    );
}

/// A lazy slot missing its `.` ends at its initializer, not at the `)`
/// after it.
#[test]
fn a_lazy_slot_without_its_dot_ends_at_its_initializer() {
    let source = indoc! {"
        class Module = () (
            lazy x = 1
        ) : ()
    "};
    let (module, messages) = recovered(source);
    let slots: Vec<&SlotDeclaration> = module.root_class.instance_side.slots().collect();
    assert_eq!(slots.len(), 1, "{messages:?}");
    assert_eq!(slots[0].span.text(source), "lazy x = 1");
}

/// Left as it is: a lazy slot after an unclosed parenthesis is read on as
/// its statement, `(1 lazy cache = 1 + 2`, a valid expression, whether its
/// type annotation is closed or not -- no clean parse of a member decides
/// it -- and the `.` ending it is the parenthesis's error. The method after
/// it survives either way.
#[test]
fn a_lazy_slot_after_an_unclosed_parenthesis_continues_its_statement() {
    let clean = indoc! {"
        class Module = () (
            first = ( (1
            lazy cache = 1 + 2.
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(clean);
    let instance_side = &module.root_class.instance_side;
    assert_eq!(
        method_names(instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert!(instance_side.slots().next().is_none(), "{messages:?}");

    let broken = indoc! {"
        class Module = () (
            first = ( (1
            lazy cache <Cache = 1 + 2.
            second = ( ^2 )
        ) : ()
    "};
    let (module, messages) = recovered(broken);
    let instance_side = &module.root_class.instance_side;
    assert_eq!(
        method_names(instance_side),
        ["first", "second"],
        "{messages:?}"
    );
    assert!(instance_side.slots().next().is_none(), "{messages:?}");
}

/// Half-typed members nested twenty deep, each in a block of the one
/// around it. Every speculative member parse holds the next, and the
/// re-parse of a statement repeats the work of those nested in it, so
/// without the recovery's work budget the parse grows exponentially with
/// the depth -- in a release build 0.6 s at depth 12 and 90 s at 16 -- and
/// this test would not finish. With it the parse is linear in the source,
/// and the method around the nest survives.
#[test]
fn deeply_nested_lookalike_members_parse_in_bounded_time() {
    let depth = 20;
    let source = formatdoc! {"
        class Module = () (
            run = ( {opened}^{closed} )
            after = ( ^2 )
        ) : ()
        ",
        opened = "x = ( [ ".repeat(depth),
        closed = " ] )".repeat(depth),
    };
    let (module, messages) = recovered(&source);
    assert!(!messages.is_empty());
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["run", "after"],
        "{messages:?}"
    );
}

/// `NewspeakPrettyPrinter.ns` with the `)` of five consecutive methods
/// removed. The repair pass ends each body before the next method's head,
/// so the five are members; the last one's unfinished keyword message reads
/// the two closed methods after it as its next parts, a valid expression
/// left as it is, up to `emit:`, whose body holds a statement no
/// parenthesis can and is a member.
#[test]
fn five_unclosed_methods_keep_the_member_after_the_message_they_continue() {
    let source = indoc! {"
        class Module = () (
            public keywordPatternNode: node = (
                visitKeywordPattern: node

            public literalPatternNode: node = (
                visitLiteralPattern: node

            public messageNode: node = (
                visitMessage: node

            public messagePatternNode: node = (
                visitMessagePattern: node

            public methodNode: node = (
                visitMethod: node

            public mixinApplication: node = (
                visitMixinApplication: node
            )
            public mixinApplicationClass: node = (
                visitMixinApplicationClass: node
            )
            emit: text = (
                output add: text.
                column:: column + text size
            )
        ) : ()
    "};
    let (module, messages) = recovered(source);
    assert_eq!(
        method_names(&module.root_class.instance_side),
        [
            "keywordPatternNode:",
            "literalPatternNode:",
            "messageNode:",
            "messagePatternNode:",
            "methodNode:",
            "emit:"
        ],
        "{messages:?}"
    );
}

/// A run of twenty unclosed methods, as `KernelTests.ns`'s `FloatTests`
/// becomes with twenty `)` removed, before fifty methods more: every one
/// is kept. Recovery once walked to the class's close for every member it
/// found, and the class after the run decided how many survived.
#[test]
fn a_run_of_unclosed_methods_in_a_long_class_keeps_every_method() {
    let unclosed: String = (0..20)
        .map(|index| format!("    open{index} = ( ^{index}\n"))
        .collect();
    let closed: String = (0..50)
        .map(|index| format!("    closed{index} = ( ^{index} )\n"))
        .collect();
    let source = formatdoc! {"
        class Module = () (
        {unclosed}{closed}) : ()
    "};
    let (module, messages) = recovered(&source);
    let names = method_names(&module.root_class.instance_side);
    assert_eq!(names.len(), 70, "{names:?}");
    assert_eq!(names[19], "open19");
    assert_eq!(names[69], "closed49");
    assert_eq!(messages.len(), 20, "{messages:?}");
}

/// A slot whose initializer lacks its `.` before the header's `)` ends at
/// the initializer.
#[test]
fn a_slot_initializer_without_its_dot_ends_at_the_initializer() {
    let source = indoc! {"
        class Module = (
            | a = 1
        ) () : ()
    "};
    let (module, messages) = recovered(source);
    let slots: Vec<&SlotDeclaration> = module.root_class.instance_side.slots().collect();
    assert_eq!(slots.len(), 1, "{messages:?}");
    assert_eq!(slots[0].span.text(source), "a = 1");
}

/// Left as it is: an unfinished body whose next line is a valid expression
/// is read as that expression. `bar = ( 2 )` is a comparison, so `bar` is
/// no method, and the missing `)` is reported at `baz`, which survives.
#[test]
fn an_unfinished_body_before_a_valid_expression_reads_it_as_one() {
    let source = indoc! {"
        class Module = () (
            first = (
                x foo.
                bar = ( 2 )
            baz = ( ^3 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(
        method_names(&root.instance_side),
        ["first", "baz"],
        "{messages:?}"
    );
    let class_side = root.class_side.as_ref().expect("the class side survives");
    assert_eq!(method_names(class_side), ["make"]);
    assert_eq!(
        messages,
        ["expected `)` to close the method's body before the next member"]
    );
}

/// Left as it is: half a keyword pattern above a method is a valid method
/// whose parameter is the next method's name, `foo: bar`.
#[test]
fn half_a_keyword_pattern_above_a_method_is_a_keyword_method() {
    let source = indoc! {"
        class Module = () (
            foo:
            bar = ( ^2 )
        ) : (
            make = ( ^self new )
        )
    "};
    let (module, messages) = recovered(source);
    let root = &module.root_class;
    assert_eq!(method_names(&root.instance_side), ["foo:"], "{messages:?}");
    let class_side = root.class_side.as_ref().expect("the class side survives");
    assert_eq!(method_names(class_side), ["make"]);
    assert!(messages.is_empty(), "{messages:?}");
}

/// A run of unclosed methods far longer than `MAX_DEPTH` keeps every
/// method: the repair pass closes each body before the next method's
/// head, and the instance side at the end, so neither the pass nor the parser nests
/// as deep as the run is long. A reading that took the run as one chain of
/// sends, `1 m = ( … ) m = ( … ) …`, once overflowed this stack at 10,000
/// methods.
#[test]
fn a_run_of_unclosed_methods_far_past_the_depth_limit_parses_on_a_small_stack() {
    const METHODS: usize = 10_000;
    const STACK_BYTES: usize = 512 * 1024;
    let source = formatdoc! {"
        class Module = () (
        {unclosed}",
        unclosed = "    m = ( ^1\n".repeat(METHODS),
    };
    let (names, message_count) = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            let (module, messages) = recovered(&source);
            (
                method_names(&module.root_class.instance_side),
                messages.len(),
            )
        })
        .expect("spawn the parsing thread")
        .join()
        .expect("the parse answers on a small stack");
    assert_eq!(names.len(), METHODS);
    assert_eq!(message_count, METHODS + 1);
}

/// Decision 16's two properties of a half-written NewspeakNext module
/// (`docs/design/formal-model.md`, "What the model covers"): `parse`
/// refuses it and `parse_for_editor` answers a module beside at least one
/// error, its root class kept. Answers that module and the rules of the
/// editor's diagnostics, and of `parse`'s first refusal.
fn half_written(source: &str) -> (Module, Vec<&'static str>, &'static str) {
    let refused = match ns_syntax::parse(source) {
        Ok(_) => panic!("`parse` accepts a half-written module:\n{source}"),
        Err(diagnostics) => diagnostics.first().expect("a refusal").rule,
    };
    let parsed = ns_syntax::parse_for_editor(source);
    assert!(
        !parsed.diagnostics.is_empty(),
        "the editor reports no error:\n{source}"
    );
    let rules = parsed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.rule)
        .collect();
    (parsed.module, rules, refused)
}

/// A `{` still open at the end of the file, a method's and then a
/// closure's: the class keeps the method before it and the one being
/// typed, and each group missing its `}` is reported under its rule.
// spec: syntax.next.method
// spec: syntax.next.block
// spec: syntax.next.class-body
#[test]
fn an_unclosed_brace_at_the_end_of_a_newspeak_next_file_keeps_the_class() {
    let source = indoc! {"
        NewspeakNext
        class Module {} {
          method first { return 1 }
          method second {
    "};
    let (module, rules, refused) = half_written(source);
    assert_eq!(module.root_class.name.name, "Module");
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["first", "second"]
    );
    assert_eq!(rules, ["syntax.next.method", "syntax.next.class-body"]);
    assert_eq!(refused, "syntax.next.method");

    let source = indoc! {"
        NewspeakNext
        class Module {} {
          method first { return 1 }
          method second { return {:x | x
    "};
    let (module, rules, refused) = half_written(source);
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["first", "second"]
    );
    assert_eq!(
        rules,
        [
            "syntax.next.block",
            "syntax.next.method",
            "syntax.next.class-body"
        ]
    );
    assert_eq!(refused, "syntax.next.block");

    let (module, rules, _) = half_written("NewspeakNext\nclass Module {");
    assert_eq!(module.root_class.name.name, "Module");
    assert!(rules.iter().all(|rule| *rule == "syntax.next.class-body"));
}

/// `class A extends` and nothing after it: the class is kept with its
/// name, and the missing superclass is refused under the clause's rule
/// first.
// spec: syntax.next.inheritance-clause
#[test]
fn a_newspeak_next_class_extending_nothing_keeps_the_class() {
    for source in [
        "NewspeakNext\nclass A extends",
        "NewspeakNext\nclass A extends\n",
    ] {
        let (module, rules, refused) = half_written(source);
        assert_eq!(module.root_class.name.name, "A");
        assert!(module.root_class.instance_side.members.is_empty());
        assert_eq!(rules[0], "syntax.next.inheritance-clause");
        assert_eq!(refused, "syntax.next.inheritance-clause");
    }
}

/// An interpolation still open at the end of the file, `'a \(b`: the
/// lexer reports the open interpolation and the parser the `)` missing,
/// and the class keeps the method being typed.
// spec: lex.next.string.interpolation
// spec: syntax.next.interpolation
#[test]
fn an_unterminated_interpolation_at_the_end_of_a_newspeak_next_file_keeps_the_class() {
    let source = indoc! {r"
        NewspeakNext
        class Module {} {
          method first { return 1 }
          method second { return 'a \(b"};
    let (module, rules, refused) = half_written(source);
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["first", "second"]
    );
    assert_eq!(
        rules,
        [
            "lex.next.string.interpolation",
            "syntax.next.interpolation",
            "syntax.next.method",
            "syntax.next.class-body"
        ]
    );
    assert_eq!(refused, "lex.next.string.interpolation");
}

/// An interpolation open inside an interpolation at the end of the file:
/// each level's missing `)` is reported once, and the class is kept.
// spec: lex.next.string.interpolation
// spec: syntax.next.interpolation
#[test]
fn a_nested_unterminated_interpolation_reports_each_level_once() {
    let source = indoc! {r"
        NewspeakNext
        class Module {} {
          method first { return 1 }
          method second { return 'a \('b \(c"};
    let (module, rules, refused) = half_written(source);
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["first", "second"]
    );
    assert_eq!(
        rules,
        [
            "lex.next.string.interpolation",
            "syntax.next.interpolation",
            "syntax.next.interpolation",
            "syntax.next.method",
            "syntax.next.class-body"
        ]
    );
    assert_eq!(refused, "lex.next.string.interpolation");
}

/// An interpolation open in a multi-line string at the end of the file:
/// the string runs to the end as a one-line string's does, and the class
/// keeps the method being typed.
// spec: lex.next.string.interpolation
// spec: lex.next.string.multi-line
// spec: syntax.next.interpolation
#[test]
fn an_unterminated_interpolation_in_a_multi_line_string_keeps_the_class() {
    let source = indoc! {r#"
        NewspeakNext
        class Module {} {
          method first { return 1 }
          method second { return """
            a \(b
    "#};
    let (module, rules, refused) = half_written(source);
    assert_eq!(
        method_names(&module.root_class.instance_side),
        ["first", "second"]
    );
    assert_eq!(
        rules,
        [
            "lex.next.string.interpolation",
            "syntax.next.interpolation",
            "syntax.next.method",
            "syntax.next.class-body"
        ]
    );
    assert_eq!(refused, "lex.next.string.interpolation");
}

/// A NewspeakNext method being typed above the next member keeps every
/// member after it and the class side. A member's body is no part of an
/// expression, so the statement above it ends before its `{` without an
/// error of its own -- `^1 second`, `x foo second: y` -- and the member
/// is found there as it is at an error inside the statement.
// spec: syntax.next.method
#[test]
fn a_half_typed_newspeak_next_method_keeps_the_members_after_it() {
    for unfinished in ["return 1", "x foo", ""] {
        let source = formatdoc! {"
            NewspeakNext
            class Module {{}} {{
              method first {{
                {unfinished}
              method second: y {{ return y }}
              method third {{ return 3 }}
            }} : {{
              method fourth {{ return 4 }}
            }}
        "};
        let (module, rules, refused) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["first", "second:", "third"],
            "{unfinished:?}"
        );
        let class_side = module.root_class.class_side.as_ref().expect("a class side");
        assert_eq!(method_names(class_side), ["fourth"], "{unfinished:?}");
        assert_eq!(rules, ["syntax.next.method"], "{unfinished:?}");
        assert_eq!(refused, "syntax.next.method", "{unfinished:?}");
    }
}

/// A NewspeakNext closure the file leaves open above the next member, as
/// a return's value or an argument: the closure ends at the member, which
/// no expression could hold, and the method being typed keeps every member
/// after it and the class side, as Newspeak3's open block does.
// spec: syntax.next.block
// spec: syntax.next.method
#[test]
fn an_unclosed_newspeak_next_closure_keeps_the_members_after_it() {
    for unfinished in ["return {:x | x", "x do: {:each | each foo", "return [1. {"] {
        let source = formatdoc! {"
            NewspeakNext
            class Module {{}} {{
              method first {{ {unfinished}
              method second {{ return 2 }}
              method third {{ return 3 }}
            }} : {{
              method fourth {{ return 4 }}
            }}
        "};
        let (module, _, _) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["first", "second", "third"],
            "{unfinished:?}"
        );
        let class_side = module.root_class.class_side.as_ref().expect("a class side");
        assert_eq!(method_names(class_side), ["fourth"], "{unfinished:?}");
    }
}

/// A complete object literal is refused as the gap it is, its members
/// read whole, and no method is made of its `object {`: the class keeps
/// the members after it -- as a return's value, after `extends`, as an
/// argument and inside a closure.
// spec: syntax.gap.object-literal
// spec: syntax.next.object-literal
#[test]
fn a_complete_object_literal_keeps_the_members_after_it() {
    for literal in [
        "return object {} {}",
        "return object extends Object {} { method m { return 1 } }",
        "return x at: object {} {}",
        "return { object {} {} }",
    ] {
        let source = formatdoc! {"
            NewspeakNext
            class A {{}} {{
              method m {{ {literal} }}
              method n {{ return 2 }}
            }}
        "};
        let (module, rules, refused) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["m", "n"],
            "{literal:?}: {rules:?}"
        );
        assert_eq!(rules, ["syntax.gap.object-literal"], "{literal:?}");
        assert_eq!(refused, "syntax.gap.object-literal", "{literal:?}");
    }
}

/// The refusal a NewspeakNext statement meets at a member's `{` says what
/// the body expected there: the end of the body after a return, a `.`
/// between statements.
// spec: syntax.next.method
#[test]
fn a_newspeak_next_statement_ended_at_a_member_says_what_was_expected() {
    for (unfinished, expected) in [
        (
            "return 1",
            "expected the end of the body after a return (§7.2)",
        ),
        ("x foo", "expected `.` between statements"),
    ] {
        let source = formatdoc! {"
            NewspeakNext
            class Module {{}} {{
              method first {{ {unfinished}
              method second {{ return 2 }}
            }}
        "};
        let Err(diagnostics) = ns_syntax::parse(&source) else {
            panic!("`parse` accepts {unfinished:?}");
        };
        assert!(
            diagnostics[0].message.starts_with(expected),
            "{unfinished:?}: {}",
            diagnostics[0].message
        );
    }
}

/// The re-review's object literal whose own method is half-typed: the
/// literal's next member stays the literal's, and the class keeps every
/// member after the method holding the literal.
// spec: syntax.next.object-literal
// spec: syntax.next.method
#[test]
fn a_half_typed_method_inside_an_object_literal_stays_the_literals() {
    for inner in ["method k { return 1", "method k { return {:x | x"] {
        let source = formatdoc! {"
            NewspeakNext
            class A {{}} {{
              method m {{
                ^object {{}} {{
                  {inner}
                  method j {{ return 2 }}
                }}
              }}
              method n {{ return 2 }}
              method o {{ return 3 }}
            }}
        "};
        let (module, _, _) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["m", "n", "o"],
            "{inner:?}"
        );
    }
}

/// A header that lost its closer before an object literal whose own
/// group lost its closer: the certain heads inside the group after the
/// literal's lift to the literal's group, which the header's repair makes
/// the instance side, so the members stay the class's.
// spec: syntax.next.object-literal
// spec: syntax.next.class-body
#[test]
fn a_header_left_open_before_an_object_literal_keeps_the_members_after_it() {
    let source = indoc! {"
        NewspeakNext
        class A {
          | x = 1. |
          x at: object {
        {
          method m { return 1 }
          class H {} { method h { return 2 } }
          method z { return 3 }
        } : {
          method k { return 4 }
        }
    "};
    let found: Vec<String> = placed(source)
        .into_iter()
        .map(|(place, member)| format!("{place} {member}"))
        .collect();
    assert_eq!(
        found,
        [
            "/A header slot x",
            "/A instance method m",
            "/A instance class H",
            "/A/H instance method h",
            "/A instance method z",
            "/A class method k",
        ]
    );
}

/// A `.` missing before a statement that begins with a closure, after a
/// unary or a keyword message: `foo { 1 }` reads as a member's head and
/// body, but what follows it stands in no side, so the method keeps its
/// statements and the class every member after it -- in a method's body
/// and in a closure's.
// spec: syntax.next.method
// spec: syntax.next.block
#[test]
fn a_missing_dot_before_a_closure_keeps_the_method_whole() {
    for (body, rule) in [
        (
            "each foo\n    { 1 } value.\n    return 2",
            "syntax.next.method",
        ),
        (
            "each at: index\n    { 1 } value.\n    return 2",
            "syntax.next.method",
        ),
        (
            "items do: {:each | each foo\n    { 1 } value }.\n    return 2",
            "syntax.next.block",
        ),
        (
            "items do: {:each | each at: index\n    { 1 } value }.\n    return 2",
            "syntax.next.block",
        ),
        ("return {:each | each foo\n    { 1 } }", "syntax.next.block"),
    ] {
        let source = formatdoc! {"
            NewspeakNext
            class M {{}} {{
              method first {{ {body} }}
              method second {{ return 2 }}
              method third {{ return 3 }}
            }}
        "};
        let (module, rules, refused) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["first", "second", "third"],
            "{body:?}: {rules:?}"
        );
        assert_eq!(rules, [rule], "{body:?}");
        assert_eq!(refused, rule, "{body:?}");
    }
}

/// An object literal without its class body ends where its clause does:
/// the method's `}`, a `)` or a `.` after it stays the enclosing
/// construct's, and the class keeps every member after the method.
// spec: syntax.gap.object-literal
// spec: syntax.next.object-literal
// spec: syntax.next.class-body
#[test]
fn an_object_literal_without_its_class_body_keeps_the_members_after_it() {
    for body in [
        "return object extends",
        "return object extends Object",
        "return (object extends)",
        "| x | x:: object extends. return x",
        "| x | x:: object extends Object. return x",
    ] {
        let source = formatdoc! {"
            NewspeakNext
            class A {{}} {{
              method m {{ {body} }}
              method n {{ return 2 }}
            }}
        "};
        let (module, rules, refused) = half_written(&source);
        assert_eq!(
            method_names(&module.root_class.instance_side),
            ["m", "n"],
            "{body:?}: {rules:?}"
        );
        assert_eq!(refused, "syntax.gap.object-literal", "{body:?}");
        assert!(
            rules.contains(&"syntax.next.class-body"),
            "{body:?}: {rules:?}"
        );
    }
}

/// `parse` names an object literal's gap once, however the recovery after
/// it re-parses the statement that holds it.
// spec: syntax.gap.object-literal
#[test]
fn parse_names_an_object_literals_gap_once() {
    for body in [
        "method m { return object {} {} foo",
        "method m { return object {} {}",
        "method m { return {:x | object {} {}",
        "method m { return object {} { method k { return 1\n  method n { return 2 }",
    ] {
        let source = formatdoc! {"
            NewspeakNext
            class A {{}} {{
              {body}
              method n {{ return 2 }}
            }}
        "};
        let Err(diagnostics) = ns_syntax::parse(&source) else {
            panic!("`parse` accepts {body:?}");
        };
        let gaps: Vec<_> = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.rule == "syntax.gap.object-literal")
            .map(|diagnostic| diagnostic.span)
            .collect();
        let mut distinct = gaps.clone();
        distinct.dedup();
        assert_eq!(gaps, distinct, "{body:?}");
        assert_eq!(diagnostics[0].rule, "syntax.gap.object-literal", "{body:?}");
    }
}

/// The skeleton decides by the text's structure, never by a token's
/// shape. A damaged nested class whose header is an expression is a
/// statement's `class` message where the group after the header holds no
/// member's head first, so a statement that lost its `.` stays one, its
/// first diagnostic the missing `.`; where the group begins with a
/// member's head, after `^`, a keyword or an operand alike, or the header
/// is empty, the class stands. A bracket a damaged header leaves open
/// holds nothing past the header's end, even where the side's group
/// stands behind it, and a group whose content begins with no member is
/// no side. A type's group is any group inside an open `<…>` holding
/// only what a type holds, so no class side begins inside a block type
/// whose parameters' types are names, and a refused type ends at the
/// next member's head or at a class side's start.
// spec: syntax.class-header
// spec: syntax.class-side
// spec: syntax.method
// spec: syntax.next.class-body
#[test]
fn the_skeleton_decides_classes_open_brackets_and_types_by_structure() {
    let cases = [
        (
            indoc! {"
                class A = () (
                  m = (
                    | x |
                    x:: self class name = (self other)
                    (x foo: 1) printString.
                    ^x
                  )
                  z = ( ^3 )
                )
            "},
            "A||[m, z]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^self class name = (1) (2) )
                  z = ( ^3 )
                )
            "},
            "A||[m, z]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^[ :x | x
                  class Foo = () ( bad = ( ^1 + ) good = ( ^2 ) )
                  z = ( ^3 )
                )
            "},
            "A||[m, Foo||[bad, good], z]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( x at:
                  class Foo = ( self init ) ( bad = ( ^1 + ) good = ( ^2 ) )
                  z = ( ^3 )
                )
            "},
            "A||[m, Foo||[bad, good], z]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x
                  class Foo = ( self init ) ( bad = ( ^1 + ) good = ( ^2 ) )
                  z = ( ^3 )
                )
            "},
            "A||[m, Foo||[bad, good], z]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    x do: { y at: [1
                  {
                    class D {} {}
                  }
                  method z { return 2 }
                }
            "},
            "A||[G|x|[D||[]], z]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | x = 1. |
                    (x do: [ :a | a
                  (
                    m = ( ^1 )
                  )
                  z = ( ^2 )
                  w = ( ^3 )
                )
            "},
            "A||[G|x|[m], z, w]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    x do: { :a | a
                  {
                    method m { return 1 }
                  }
                  method z { return 2 }
                  method w { return 3 }
                }
            "},
            "A||[G|x|[m], z, w]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | x = 1. |
                    (x +
                  (
                    m = ( ^1 )
                  )
                  z = ( ^2 )
                  w = ( ^3 )
                )
            "},
            "A||[G|x|[m], z, w]",
        ),
        (
            indoc! {"
                class A = () (
                  class B = () (
                    m = ( ^1 )
                    n: f <[:Integer :(Integer | String) :(Integer | String) | Integer]> x = ( ^f )
                    p = ( ^5 )

                  am = ( ^3 )
                ) : (
                  ak = ( ^4 )
                )
            "},
            "A||[B||[m, >, p, am]:[ak]]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( self x (a = (1)) (b = (2)) printString.
                    ^1 )
                  z = ( ^3 )
                )
            "},
            "A||[m, z]",
        ),
    ];
    let mut failures = Vec::new();
    for (source, expected) in cases {
        let (module, messages) = recovered(source);
        let found = class_structure(&module.root_class);
        if found != expected {
            failures.push(format!(
                "expected {expected}\n   found {found}\n{messages:?}\n{source}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The missing `.` is the editor's first error, as it is `parse`'s.
    let (_, messages) = recovered(cases[0].0);
    assert!(
        messages[0].starts_with("expected `.` between statements"),
        "{messages:?}"
    );
}

/// Nested classes, each in a method of the one around it behind an
/// unended statement, as deep as the depth guard and past it: the
/// editor's speculative readings below the guard are kept and asked once
/// each, so twice the nesting takes about twice the time, never a power
/// of it. Timed against itself in the build it runs in, a debug build
/// included.
// spec: syntax.nesting-limit
#[test]
fn nested_classes_behind_unended_statements_past_the_depth_guard_parse_in_linear_time() {
    fn nest(newspeak3: bool, shape: usize, depth: usize) -> String {
        let (open, close) = if newspeak3 {
            (
                [
                    "m = ( x foo. class C = ( self init ) (\n",
                    "m = ( x do: [ y at: ( x foo. class C = ( self init ) (\n",
                    "x:: self class C = (self other) (a = (\n",
                ][shape],
                ") ) ",
            )
        } else {
            (
                [
                    "method m { x foo. class C { self init } {\n",
                    "method m { x do: { y at: ( x foo. class C { self init } {\n",
                    "x:: self class C { self other } { method a {\n",
                ][shape],
                "} } ",
            )
        };
        let header = if newspeak3 {
            "class A = () (\n"
        } else {
            "NewspeakNext\nclass A {} {\n"
        };
        let mut text = String::from(header);
        for _ in 0..depth {
            text.push_str(open);
        }
        for _ in 0..depth {
            text.push_str(close);
        }
        text.push_str(if newspeak3 { ")\n" } else { "}\n" });
        text
    }
    fn timed(text: String) -> std::time::Duration {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || {
                let start = std::time::Instant::now();
                drop(ns_syntax::parse_for_editor(&text));
                sender.send(start.elapsed()).ok();
            })
            .expect("a thread");
        receiver
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the editor's parse ends within a minute")
    }
    for newspeak3 in [true, false] {
        for shape in 0..3 {
            // The faster of two runs, so that a pause of the machine's
            // does not decide.
            let shallow =
                timed(nest(newspeak3, shape, 150)).min(timed(nest(newspeak3, shape, 150)));
            let deep = timed(nest(newspeak3, shape, 300)).min(timed(nest(newspeak3, shape, 300)));
            let floor = std::time::Duration::from_millis(20);
            assert!(
                deep <= shallow.max(floor) * 4,
                "newspeak3 {newspeak3}, shape {shape}: 150 deep {shallow:?}, 300 deep {deep:?}"
            );
        }
    }
}
/// The well-formed modules the damage is made to, NewspeakNext's or
/// Newspeak3's: the goldens of the syntax and the formal model's fixtures
/// `parse` accepts, and modules written for it with several methods,
/// nested closures or blocks, object literals, a class side and nested
/// classes. An object literal counts as well formed (`well_formed`):
/// `parse` refuses it as a gap but reads it whole, and the members kept
/// are the editor's.
fn well_formed_modules(newspeak_next: bool) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut modules = Vec::new();
    let mut directories = vec![
        root.join("goldens/language/syntax"),
        root.join("formal-model/fixtures/syntax/modules"),
    ];
    while let Some(directory) = directories.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&directory)
            .unwrap_or_else(|_| panic!("{} is read", directory.display()))
            .map(|entry| entry.expect("an entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                let source = std::fs::read_to_string(&path).expect("the file is read");
                if source.starts_with("NewspeakNext") == newspeak_next && well_formed(&source) {
                    modules.push((path.display().to_string(), source));
                }
            }
        }
    }
    let written = [
        indoc! {"
            NewspeakNext
            class Shapes extends Object {
              | count ::= 0. |
            } {
              method area: width by: height {
                | product |
                product:: width * height.
                return product
              }

              method each: items do: action {
                items do: {:item |
                  item isNil ifFalse: {
                    action value: item.
                    count:: count + 1 } }.
                return count
              }

              method tuple {
                return [1. [2. 3]. { 4 } value]
              }

              method literal {
                return object {} {
                  method inner { return {:x | x + 1 } }
                  method other: y { return y * 2 }
                }
              }

              class Square side: length {
                | side = length. public scale = (1 + 1). |
              } {
                method area { return side * side }

                method scaled: factor {
                  return factor > 0 ifTrue: { Square side: side * factor }
                }
              } : {
                method unit { return self side: 1 }
              }

              class Circle radius: length {
                | radius = length. |
              } {
                method area { return radius * radius * 3 }
              }

              method + other { return count + other }

              lazy cached = count + 1.

              method last { return count > 0 ifTrue: { self area: 2 by: 3 } }
            } : {
              method make { return self new }

              method makeWith: items {
                | made |
                made:: self new.
                made each: items do: {:each | each }.
                return made
              }
            }
        "},
        indoc! {"
            NewspeakNext
            class Nest {} {
              class Outer {} {
                class Inner {} {
                  method deep { return { {:a | { a } } } }
                } : {
                  method build { return self new }
                }

                method outer: x { return x ifTrue: { 1 } ifFalse: { 2 } }
              }

              method first {
                return [object {} { method m { return 1 } }. 2]
              }

              method second { return 'text \\(1 + 2) more' }

              method third {
                | a b |
                a:: 1.
                b:: a + 2.
                return a < b
              }
            }
        "},
        indoc! {"
            NewspeakNext
            class Sides {} {
              class Inner {} {
                method im { return 1 }
              } : {
                method ik { return 2 }
              }

              method am { return 3 }

              class Middle {} {
                class Deep {} {
                  method dm { return 4 }
                } : {
                  method dk { return 5 }
                }

                method mm { return 6 }
              } : {
                method mk { return 7 }
              }

              method an { return 8 }
            } : {
              method ak { return 9 }
            }
        "},
        indoc! {"
            NewspeakNext
            class Types {} {
              method m { return 1 }
              class Inner { | x = 1. | x foo. } {
                method b { return {:e | e} value: 2 }
                method c: f <{:{:Integer | Integer} :{:Integer | Integer} | Integer}> { return f }
              } : {
                method bc { return [ 1. 2 ] }
                method bd: g <{:{:Integer | Integer} :{:Integer | Integer} | Integer}> { return g }
              }
              lazy l = 3.
              method n: f <{:{:Integer | Integer} :{:Integer | Integer} | Integer}> { return f }
              class Other {} {
                method p { return 2 }
              }
              method o { return { 1 } }
            } : {
              method k { return 3 }
              method j: h <{:{:Integer | Integer} :{:Integer | Integer} | Integer}> { return h }
            }
        "},
    ];
    let written_newspeak3 = [
        indoc! {"
        class Shapes = (
          | count ::= 0. |
        ) (
          area: width by: height = (
            | product |
            product:: width * height.
            ^product
          )

          each: items do: action = (
            items do: [:item |
              item isNil ifFalse: [
                action value: item.
                count:: count + 1 ] ].
            ^count
          )

          tuple = (
            ^{1. {2. 3}. [ 4 ] value}
          )

          class Square side: length = (
            | side = length. public scale = (1 + 1). |
          ) (
            area = ( ^side * side )

            scaled: factor = (
              ^factor > 0 ifTrue: [ Square side: side * factor ]
            )
          ) : (
            unit = ( ^self side: 1 )
          )

          class Nest = () (
            class Inner = () (
              deep = ( ^[ [:a | [ a ] ] ] )
            ) : (
              build = ( ^self new )
            )

            lazy cached = 3.

            outer: x = ( ^x ifTrue: [ 1 ] ifFalse: [ 2 ] )
          )

          class Circle radius: length = (
            | radius = length. |
          ) (
            area = ( ^radius * radius * 3 )
          )

          + other = ( ^count + other )

          lazy cached = count + 1.

          last = ( ^count > 0 ifTrue: [ self area: 2 by: 3 ] )
        ) : (
          make = ( ^self new )

          makeWith: items = (
            | made |
            made:: self new.
            made each: items do: [:each | each ].
            ^made
          )
        )
    "},
        indoc! {"
        class Sides = () (
          class Inner = () (
            im = ( ^1 )
          ) : (
            ik = ( ^2 )
          )

          am = ( ^3 )

          class Middle = () (
            class Deep = () (
              dm = ( ^4 )
            ) : (
              dk = ( ^5 )
            )

            mm = ( ^6 )
          ) : (
            mk = ( ^7 )
          )

          an = ( ^8 )
        ) : (
          ak = ( ^9 )
        )
    "},
    ];
    let written = if newspeak_next {
        written.to_vec()
    } else {
        written_newspeak3.to_vec()
    };
    for (index, source) in written.into_iter().enumerate() {
        assert!(
            well_formed(source),
            "the written module {index} is well formed"
        );
        modules.push((format!("written module {index}"), source.to_string()));
    }
    modules
}

/// The members of `body` by name, a nested class's as `class C [its
/// instance side's] [its class side's]`, a lazy slot's as `lazy x`.
fn member_shape(body: &ClassBody) -> Vec<String> {
    body.members
        .iter()
        .map(|member| match member {
            ns_syntax::ast::Member::Method(method) => selector(&method.pattern),
            ns_syntax::ast::Member::Class(class) => format!(
                "class {} [{}] [{}]",
                class.name.name,
                member_shape(&class.instance_side).join(", "),
                class
                    .class_side
                    .as_ref()
                    .map(member_shape)
                    .unwrap_or_default()
                    .join(", ")
            ),
            ns_syntax::ast::Member::LazySlot(slot) => format!("lazy {}", slot.name.name),
        })
        .collect()
}

/// `parse`'s first diagnostic for `source`, which it refuses: its rule
/// and its message.
fn first_refusal(source: &str) -> (&'static str, String) {
    match ns_syntax::parse(source) {
        Ok(_) => panic!("`parse` accepts:\n{source}"),
        Err(diagnostics) => {
            let first = diagnostics.into_iter().next().expect("a refusal");
            (first.rule, first.message)
        }
    }
}

/// A block type whose parameter is a block type, `{:{:Integer} |
/// Integer}`, holds a `: {` that begins no class side: a broken method
/// head or statement around one keeps the members after it.
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn a_colon_and_brace_inside_a_block_type_begin_no_class_side() {
    for (source, members) in [
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m: f <{:{:Integer} | Integer}> ] { return f }
                  method n { return 2 }
                  method o { return 3 }
                }
            "},
            vec!["m:", "n", "o"],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m {
                    return 1.
                    x:: {:g <{:{:Integer} | Integer}> | g }.
                  }
                  method n { return 2 }
                  method o { return 3 }
                }
            "},
            vec!["m", "n", "o"],
        ),
    ] {
        let (module, messages) = recovered(source);
        assert_eq!(
            member_shape(&module.root_class.instance_side),
            members,
            "{messages:?}"
        );
        assert!(module.root_class.class_side.is_none(), "{source}");
    }
}

/// `parse` names the refusal of the parse without recovery first, the
/// recovery's own diagnostics after it: a stray `: {` inside 126 closures
/// is refused once where no expression begins, never once a closure, a missing `}` before a
/// class side where no member begins, and a keyword after a keyword where
/// no expression begins, as the token it is.
// spec: syntax.next.block
// spec: syntax.next.class-body
// spec: syntax.primary
#[test]
fn parse_names_the_refusal_before_the_recovery() {
    let closures = format!(
        "NewspeakNext class A {{}} {{ method m {{ return {}: {{:x | 1{} }} }}",
        "{:x | ".repeat(126),
        "}".repeat(127)
    );
    let flood = match ns_syntax::parse(&closures) {
        Ok(_) => panic!("`parse` accepts a stray class side"),
        Err(diagnostics) => diagnostics,
    };
    assert_eq!(
        flood.len(),
        1,
        "{:?}",
        flood
            .iter()
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    assert_eq!(flood[0].message, "expected an expression, found Colon");
    assert_eq!(
        first_refusal(indoc! {"
            NewspeakNext class A {} { method m { return 1 } method n { return 2 } : { method make { return self new } }
        "}),
        (
            "syntax.next.class-body",
            "expected a method, nested class, or lazy slot declaration".to_string()
        )
    );
    assert_eq!(
        first_refusal(indoc! {"
            NewspeakNext
            class A {} {
              method m { return x do:
                at: i put: v }
              method o { return 3 }
            }
        "}),
        (
            "syntax.primary",
            "expected an expression, found Keyword".to_string()
        )
    );
}

/// The whole structure of `class`: its header's slots, its instance side's
/// members, a nested class's own structure in brackets, and its class
/// side's members after a `:`.
fn class_structure(class: &ns_syntax::ast::ClassDeclaration) -> String {
    let members = |body: &ClassBody| {
        body.members
            .iter()
            .map(|member| match member {
                ns_syntax::ast::Member::Method(method) => selector(&method.pattern),
                ns_syntax::ast::Member::Class(nested) => class_structure(nested),
                ns_syntax::ast::Member::LazySlot(slot) => format!("lazy {}", slot.name.name),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let slots = class
        .instance_side
        .header_slots
        .iter()
        .map(|slot| slot.name.name.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let class_side = class
        .class_side
        .as_ref()
        .map(|side| format!(":[{}]", members(side)))
        .unwrap_or_default();
    format!(
        "{}|{slots}|[{}]{class_side}",
        class.name.name,
        members(&class.instance_side)
    )
}

/// The re-reviews' half-written modules whose text decides where every
/// member stands, each held to that whole structure: a closer taken away
/// above the top-level class side, both top-level sides left open, a
/// nested class's header without its closer -- once and twice, with a
/// class side, in both dialects -- a header slot without its `.`, one
/// before the next slot, a run of them and one in a simultaneous section,
/// and a body left open above binary methods named with bars.
// spec: syntax.slot-section
// spec: syntax.next.class-body
// spec: syntax.class-header
// spec: syntax.class-side
// spec: syntax.slot-definition
#[test]
fn a_lost_closer_leaves_every_member_where_the_text_places_it() {
    let header_lost_twice_next = indoc! {"
        NewspeakNext
        class A {} {
          class G {
            | x = 1. |
            {
            method m { return 1 }
          }
          method y { return 2 }
          class H {
            | x = 1. |
            {
            method h { return 1 }
          }
          method z { return 3 }
          method w { return 4 }
        }
    "};
    let header_lost_twice = indoc! {"
        class A = () (
          class G = (
            | x = 1. |
            (
            m = ( ^1 )
          )
          y = ( ^2 )
          class H = (
            | x = 1. |
            (
            h = ( ^1 )
          )
          z = ( ^3 )
          w = ( ^4 )
        )
    "};
    let four_headers_lost = format!(
        "NewspeakNext\nclass A {{}} {{\n{}}}\n",
        (0..4)
            .map(|index| {
                format!(
                    "  class G{index} {{\n    | x = 1. |\n    {{\n    method m {{ return 1 }}\n  }}\n  method z{index} {{ return 3 }}\n"
                )
            })
            .collect::<String>()
    );
    let cases: Vec<(String, &str)> = vec![
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1 }
                  method o { return x ifTrue: 1 } }
                } : {
                  method k { return 3 }
                }
            "}
            .to_string(),
            "A||[m, o]:[k]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^1 )
                  o = ( ^x foo: 1 ] )
                ) : (
                  k = ( ^3 )
                )
            "}
            .to_string(),
            "A||[m, o]:[k]",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^1 )
                  o = ( ^x foo: 1 ) )
                ) : (
                  k = ( ^3 )
                )
            "}
            .to_string(),
            "A||[m, o]:[k]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1
                } : {
                  method k { return 2
                }
            "}
            .to_string(),
            "A||[m]:[k]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1 }
                  method n { return 2
                } : {
                  method k { return 3 }
                  method j { return 4
                }
            "}
            .to_string(),
            "A||[m, n]:[k, j]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    {
                    method m { return 1 }
                  }
                  method y { return 2 }
                  method w { return 4 }
                }
            "}
            .to_string(),
            "A||[G|x|[m], y, w]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | x = 1. |
                    (
                    m = ( ^1 )
                  )
                  class H = () (
                    h = ( ^2 )
                  )
                  z = ( ^3 )
                )
            "}
            .to_string(),
            "A||[G|x|[m], H||[h], z]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    {
                    method m { return 1 }
                  }
                  class H {} {
                    method h { return 2 }
                  }
                  method z { return 3 }
                }
            "}
            .to_string(),
            "A||[G|x|[m], H||[h], z]",
        ),
        (
            header_lost_twice_next.to_string(),
            "A||[G|x|[m], y, H|x|[h], z, w]",
        ),
        (
            header_lost_twice.to_string(),
            "A||[G|x|[m], y, H|x|[h], z, w]",
        ),
        (
            four_headers_lost,
            "A||[G0|x|[m], z0, G1|x|[m], z1, G2|x|[m], z2, G3|x|[m], z3]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | x = 1. |
                    (
                    m = ( ^1 )
                  ) : (
                    gc = ( ^5 )
                  )
                  class H = () (
                    h = ( ^2 )
                  )
                  z = ( ^3 )
                )
            "}
            .to_string(),
            "A||[G|x|[m]:[gc], H||[h], z]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | public x = (1 + 2) |
                  ) (
                    m = ( ^1 )
                  )
                  z = ( ^3 )
                )
            "}
            .to_string(),
            "A||[G|x|[m], z]",
        ),
        (
            indoc! {"
                class A = () (
                  class G = (
                    | public x = (1 + 2). public y = (3) |
                  ) (
                    m = ( ^1 )
                  )
                  z = ( ^3 )
                )
            "}
            .to_string(),
            "A||[G|x, y|[m], z]",
        ),
        (
            indoc! {"
                NewspeakNext class A {} {
                  method ||| other {
                  method || other { }
                  method | other { }
                }
            "}
            .to_string(),
            "A||[|||, ||, |]",
        ),
    ];
    let mut failures = Vec::new();
    for (source, expected) in &cases {
        let (module, messages) = recovered(source);
        let found = class_structure(&module.root_class);
        if found != *expected {
            failures.push(format!(
                "expected {expected}\n   found {found}\n{messages:?}\n{source}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} fail:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// A setter keyword right after a cascade's `;` is refused once, under the
/// cascade's rule, even after a `<-:` already refused there; the setter
/// and its argument are taken, so that a later `; baz` stays a message of
/// the cascade.
// spec: syntax.cascade
#[test]
fn a_setter_after_a_cascade_s_semicolon_is_one_error_and_the_cascade_goes_on() {
    let cascade_of = |module: &Module| {
        let method = module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method");
        let ns_syntax::ast::StatementKind::Expression(ns_syntax::ast::Expression {
            kind: ns_syntax::ast::ExpressionKind::Cascade(cascade),
            ..
        }) = &method.body.statements[0].kind
        else {
            panic!("a cascade");
        };
        cascade
            .rest
            .iter()
            .map(|message| match &message.selector {
                ns_syntax::ast::Selector::Unary(name)
                | ns_syntax::ast::Selector::Binary(name)
                | ns_syntax::ast::Selector::Keyword(name) => name.clone(),
            })
            .collect::<Vec<_>>()
    };
    for (body, message, rest) in [
        ("x foo; bar:: 3", "expected a message after `;`", vec![]),
        (
            "x foo; <-: bar:: 3",
            "expected a message after `<-:` (§5.6)",
            vec![],
        ),
        (
            "x foo; bar:: 3; baz",
            "expected a message after `;`",
            vec!["baz"],
        ),
    ] {
        let source = format!("class A = () ( m = ( {body} ) )");
        let (module, messages) = recovered(&source);
        assert_eq!(messages, [message], "{body}");
        assert_eq!(cascade_of(&module), rest, "{body}");
        let Err(diagnostics) = ns_syntax::parse(&source) else {
            panic!("{body} is refused");
        };
        assert_eq!(diagnostics[0].rule, "syntax.cascade", "{body}");
    }
}

/// Contract A's promises over every single damage: a token of a module
/// `parse` accepts deleted, or a token of Σ inserted, wherever `parse`
/// refuses the text, the editor answers an error, invents no declaration
/// and keeps in its place every member outside the damage's reach
/// (`docs/design/frontend.md`, "Recovery", "The promises"). A text two
/// origins give -- modules `parse` accepts, each turned into it by one
/// edit -- promises only the members every origin keeps outside its reach
/// at one place: the origins are the domain's damages that give the text
/// and the modules one edit of Σ's away from it, and an origin outside
/// those, one whose edit deleted a token Σ does not spell from a module
/// the domain does not hold, is not seen. The default
/// domain always; with `NS_NEXT_RECOVERY_EXHAUSTIVE` set, the goldens'
/// and the formal model's well-formed modules of both dialects as well.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-side
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn every_single_damage_keeps_every_member_outside_its_reach() {
    let mut modules = common::domain::default_domain();
    if std::env::var_os("NS_NEXT_RECOVERY_EXHAUSTIVE").is_some() {
        for newspeak_next in [false, true] {
            modules.extend(
                well_formed_modules(newspeak_next)
                    .into_iter()
                    .map(|(_, source)| source),
            );
        }
    }
    let damages: Vec<(&str, common::reference_repair::Edit, String)> = modules
        .iter()
        .flat_map(|module| {
            common::domain::single_damages(module)
                .into_iter()
                .map(move |(edit, text)| (module.as_str(), edit, text))
        })
        .collect();
    // Every origin of each damaged text across the domain: two damages
    // that give one text promise only what both agree on.
    let mut origins: std::collections::HashMap<_, Vec<usize>> = std::collections::HashMap::new();
    for (index, (_, _, damaged)) in damages.iter().enumerate() {
        origins
            .entry(common::promises::damaged_key(damaged))
            .or_default()
            .push(index);
    }
    let groups: Vec<Vec<usize>> = origins.into_values().collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    let checked = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(group) = groups.get(index) else {
                        break;
                    };
                    let (_, _, first) = &damages[group[0]];
                    if ns_syntax::parse(first).is_ok() {
                        continue;
                    }
                    let domain_origins: Vec<(&str, common::reference_repair::Edit)> = group
                        .iter()
                        .map(|&member| (damages[member].0, damages[member].1))
                        .collect();
                    // More origins promise less, so the neighbouring ones,
                    // costly to find, are sought only where the domain's
                    // promise is broken.
                    let promised = common::promises::members_promised(&domain_origins);
                    let broken = |promised: &[common::reference_repair::MemberByPlace]| {
                        group
                            .iter()
                            .filter_map(|&member| {
                                let (module, edit, damaged) = &damages[member];
                                promise_broken(module, *edit, damaged, promised)
                            })
                            .collect::<Vec<_>>()
                    };
                    checked.fetch_add(group.len(), std::sync::atomic::Ordering::Relaxed);
                    let mut group_failures = broken(&promised);
                    if !group_failures.is_empty() {
                        let neighbouring = common::promises::neighbouring_origins(first);
                        let all_origins: Vec<(&str, common::reference_repair::Edit)> =
                            domain_origins
                                .iter()
                                .copied()
                                .chain(
                                    neighbouring
                                        .iter()
                                        .map(|(origin, edit)| (origin.as_str(), *edit)),
                                )
                                .collect();
                        group_failures = broken(&common::promises::members_promised(&all_origins));
                    }
                    failures
                        .lock()
                        .expect("the failures")
                        .extend(group_failures);
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("the failures");
    failures.sort_by_key(String::len);
    let kind_count = |kind: &str| {
        failures
            .iter()
            .filter(|failure| failure.starts_with(kind))
            .count()
    };
    println!(
        "{} modules, {} damages, {} refused, {} breaking a promise (no error {}, invented {}, lost {})",
        modules.len(),
        damages.len(),
        checked.into_inner(),
        failures.len(),
        kind_count("no error"),
        kind_count("invented"),
        kind_count("lost")
    );
    for failure in failures.iter().take(60) {
        println!("{failure}\n");
    }
    if let Some(path) = std::env::var_os("NS_NEXT_RECOVERY_FAILURES") {
        std::fs::write(path, failures.join("\n\u{1e}\n")).expect("the failures are written");
    }
    assert!(
        failures.is_empty(),
        "{} damages break a promise",
        failures.len()
    );
}

/// The promise `damaged`, `edit` made of `module`, breaks, if any:
/// `promised` the members every origin of `damaged` keeps outside its
/// reach, below the module's class.
fn promise_broken(
    module: &str,
    edit: common::reference_repair::Edit,
    damaged: &str,
    promised: &[common::reference_repair::MemberByPlace],
) -> Option<String> {
    let editor = ns_syntax::parse_for_editor(damaged);
    if !editor
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
    {
        return Some(format!("no error:\n{damaged}"));
    }
    let invented = common::promises::invented_declarations(damaged, &editor.module);
    if !invented.is_empty() {
        return Some(format!("invented {invented:?}:\n{damaged}"));
    }
    let found: Vec<_> = common::reference_repair::members_by_place(&editor.module)
        .into_iter()
        .map(common::promises::below_root)
        .collect();
    let lost: Vec<_> = promised
        .iter()
        .filter(|member| !found.contains(member))
        .cloned()
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "lost [{}] by {edit:?}:\n{damaged}",
            common::promises::damage_site(module, edit)
        ) + &format!("\n{lost:?}")
    })
}

/// The members `parse_for_editor` places for `source`, each as its place
/// and its member, `members_by_place`'s form.
fn placed(source: &str) -> Vec<(String, String)> {
    common::reference_repair::members_by_place(&ns_syntax::parse_for_editor(source).module)
        .into_iter()
        .map(|found| (found.place, found.member))
        .collect()
}

fn written(members: &[(&str, &str)]) -> Vec<(String, String)> {
    members
        .iter()
        .map(|(place, member)| (place.to_string(), member.to_string()))
        .collect()
}

/// The shapes reviews found and the user decided, and the texts whose
/// minimal repair the reference's reading tests pin: each recovers with
/// its members where its text places them.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-header
// spec: syntax.class-side
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn the_fixed_cases_recover_as_pinned() {
    let header_lost = [
        ("/A instance", "class G"),
        ("/A/G header", "slot x"),
        ("/A/G instance", "method m"),
        ("/A instance", "class H"),
        ("/A/H instance", "method h"),
        ("/A instance", "method z"),
    ];
    let class_after = [
        ("/A instance", "class C"),
        ("/A/C instance", "method a"),
        ("/A/C class", "method b"),
        ("/A instance", "class D"),
        ("/A/D instance", "method d"),
        ("/A instance", "method z"),
    ];
    let lazy_after = [
        ("/A instance", "class C"),
        ("/A/C instance", "method a"),
        ("/A/C class", "method b"),
        ("/A instance", "lazy l"),
        ("/A instance", "method z"),
    ];
    let three = [
        ("/A instance", "method m"),
        ("/A instance", "method n"),
        ("/A instance", "method o"),
    ];
    let two = [("/A instance", "method m"), ("/A instance", "method n")];
    let with_class_side = [
        ("/A instance", "method m"),
        ("/A instance", "method n"),
        ("/A instance", "method o"),
        ("/A class", "method make"),
    ];
    let cases: Vec<(&str, &[(&str, &str)])> = vec![
        // k01 and h01: a header that lost its closer.
        (
            indoc! {"
                class A = () (
                  class G = (
                    | x = 1. |
                    (
                    m = ( ^1 )
                  )
                  class H = () (
                    h = ( ^2 )
                  )
                  z = ( ^3 )
                )
            "},
            &header_lost,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    {
                    method m { return 1 }
                  }
                  class H {} {
                    method h { return 2 }
                  }
                  method z { return 3 }
                }
            "},
            &header_lost,
        ),
        // y01, y02, x01 and x02: a class side's open last method.
        (
            indoc! {"
                class A = () (
                  class C = () (
                    a = ( ^1 )
                  ) : (
                    b = ( ^2
                  )
                  class D = () (
                    d = ( ^4 )
                  )
                  z = ( ^5 )
                )
            "},
            &class_after,
        ),
        (
            indoc! {"
                class A = () (
                  class C = () (
                    a = ( ^1 )
                  ) : (
                    b = ( ^2.
                  )
                  lazy l = 3.
                  z = ( ^5 )
                )
            "},
            &lazy_after,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class C {} {
                    method a { return 1 }
                  } : {
                    method b { return 2
                  }
                  class D {} {
                    method d { return 4 }
                  }
                  method z { return 5 }
                }
            "},
            &class_after,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class C {} {
                    method a { return 1 }
                  } : {
                    method b { return 2.
                  }
                  lazy l = 3.
                  method z { return 5 }
                }
            "},
            &lazy_after,
        ),
        // y19's three texts and x19: a top-level block that lost its
        // opener.
        (
            indoc! {"
                class A = () (
                  m = ( ^x foo: 1 ) )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            &three,
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x ifTrue: 1 ) )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            &three,
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x foo ) )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            &three,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return x ifTrue: 1 } }
                  method n { return 2 }
                  method o { return 3 }
                }
            "},
            &three,
        ),
        // y10: a lost opener before a `.`.
        (
            indoc! {"
                class A = () (
                  m = ( ^x * 1 + 2) . ^3 )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            &three,
        ),
        // The user's shapes: the members after a top-level class's side
        // closed early, its class side kept.
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return x ifTrue: 1 } }
                  method n { return 2 }
                  method o { return 3 }
                } : {
                  method make { return self new }
                }
            "},
            &with_class_side,
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x foo: 1 ] )
                  n = ( ^2 )
                  o = ( ^3 )
                ) : (
                  make = ( ^self new )
                )
            "},
            &with_class_side,
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x * 1 + 2) . ^3 )
                  n = ( ^2 )
                  o = ( ^3 )
                ) : (
                  make = ( ^self new )
                )
            "},
            &with_class_side,
        ),
        // The main case.
        (
            indoc! {"
                class A = () (
                  m = ( ^1
                  n = ( ^2 )
                ) : ()
            "},
            &two,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1
                  method n { return 2 }
                } : {}
            "},
            &two,
        ),
        // The texts of `reference_repair.rs`'s reading tests, each with the
        // members the reference reads (its header and class side texts are
        // the cases above).
        (
            indoc! {"
                class Module = () (
                  first = ( x foo. bar = ( 2 )
                  baz = ( ^3 )
                ) : ()
            "},
            &[
                ("/Module instance", "method first"),
                ("/Module instance", "method baz"),
            ],
        ),
        (
            indoc! {"
                class Module = () (
                  first = ( x foo. bar = ( ^2 )
                  baz = ( ^3 )
                ) : ()
            "},
            &[
                ("/Module instance", "method first"),
                ("/Module instance", "method bar"),
                ("/Module instance", "method baz"),
            ],
        ),
        (
            indoc! {"
                class Module = () (
                  first = ( ^1 +
                  second = ( ^2 )
                ) : ()
            "},
            &[
                ("/Module instance", "method first"),
                ("/Module instance", "method +"),
            ],
        ),
        (
            indoc! {"
                class Module = () (
                  first = ( ^dict at:
                  second = ( ^2 )
                ) : ()
            "},
            &[
                ("/Module instance", "method first"),
                ("/Module instance", "method at:"),
            ],
        ),
        (
            indoc! {"
                class Module = () (
                    class Inner = () (
                        inside = ( ^1 )
                    outside = ( ^2 )
                ) : ()
            "},
            &[
                ("/Module instance", "class Inner"),
                ("/Module/Inner instance", "method inside"),
                ("/Module/Inner instance", "method outside"),
            ],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m: f <{:{:Integer} | Integer}> ] { return f }
                  method n { return 2 }
                  method o { return 3 }
                }
            "},
            &[
                ("/A instance", "method m:"),
                ("/A instance", "method n"),
                ("/A instance", "method o"),
            ],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m {
                    return 1.
                    x:: {:g <{:{:Integer} | Integer}> | g }.
                  }
                  method n { return 2 }
                  method o { return 3 }
                }
            "},
            &[
                ("/A instance", "method m"),
                ("/A instance", "method n"),
                ("/A instance", "method o"),
            ],
        ),
        (
            indoc! {"
                class Module = () (
                  m = (
                    x foo
                    (a = (1)) printString.
                    ^1
                  )
                  n = ( ^2 )
                ) : ()
            "},
            &[
                ("/Module instance", "method m"),
                ("/Module instance", "method n"),
            ],
        ),
        ("class A = () ( m = ( ^1 )", &[("/A instance", "method m")]),
        (
            indoc! {"
                class A = () (
                  m = ( ^1
                  n = ( 2 )
                  o = ( ^3 )
                )
            "},
            &[("/A instance", "method m"), ("/A instance", "method o")],
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^1
                  n = ( ^2 )
                )
            "},
            &two,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 'a \\(x . y) b' }
                }
            "},
            &[("/A instance", "method m")],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return object {} { method k { return 1 } } }
                  method n { return 2 }
            "},
            &[("/A instance", "method m"), ("/A instance", "method n")],
        ),
    ];
    let mut failures = Vec::new();
    for (source, expected) in cases {
        let found = placed(source);
        if found != written(expected) {
            failures.push(format!("{source}\n{found:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The editor's diagnostics of `source`, each as its message and rule.
fn diagnosed(source: &str) -> Vec<(String, String)> {
    ns_syntax::parse_for_editor(source)
        .diagnostics
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.rule.to_string()))
        .collect()
}

/// The gap before the first token `source` spells as `text`.
fn gap_of(source: &str, text: &str) -> usize {
    ns_syntax::lex(source)
        .expect("the text lexes")
        .iter()
        .position(|token| token.span.text(source) == text)
        .expect("the text is a token")
}

/// A group open where the closer of a group around it stands is closed
/// there by a zero-width closer; a closer of no open group is skipped.
// spec: syntax.block
// spec: syntax.method
// spec: syntax.primary
// spec: syntax.next.method
#[test]
fn the_parser_closes_a_group_whose_enclosing_groups_closer_it_meets() {
    use ns_syntax::EditorEdit;
    use ns_syntax::token::TokenKind;
    let unclosed_block = "class A = () ( m = ( [ 1 ) )";
    assert_eq!(
        ns_syntax::editor_edits(unclosed_block),
        [EditorEdit::Insert {
            gap: gap_of(unclosed_block, "1") + 1,
            kind: TokenKind::RightBracket,
        }]
    );
    assert_eq!(
        diagnosed(unclosed_block),
        [(
            "expected RightBracket, found RightParenthesis".to_string(),
            "syntax.block".to_string()
        )]
    );
    let stray_bracket = "class A = () ( m = ( ^x ] ) )";
    assert_eq!(
        ns_syntax::editor_edits(stray_bracket),
        [EditorEdit::Delete {
            gap: gap_of(stray_bracket, "]"),
        }]
    );
    assert_eq!(
        diagnosed(stray_bracket),
        [(
            "unexpected `]`: it closes no open group".to_string(),
            "syntax.method".to_string()
        )]
    );
    let unclosed_parenthesis = indoc! {"
        NewspeakNext
        class A {} { method m { return (1 } }
    "};
    assert_eq!(
        ns_syntax::editor_edits(unclosed_parenthesis),
        [EditorEdit::Insert {
            gap: gap_of(unclosed_parenthesis, "1") + 1,
            kind: TokenKind::RightParenthesis,
        }]
    );
    assert_eq!(diagnosed(unclosed_parenthesis).len(), 1);
    let stray_parenthesis = indoc! {"
        NewspeakNext
        class A {} { method m { return x ) } }
    "};
    assert_eq!(
        ns_syntax::editor_edits(stray_parenthesis),
        [EditorEdit::Delete {
            gap: gap_of(stray_parenthesis, ")"),
        }]
    );
    assert_eq!(
        diagnosed(stray_parenthesis),
        [(
            "unexpected `)`: it closes no open group".to_string(),
            "syntax.next.method".to_string()
        )]
    );
}

/// A group left open in a method closes before the next member, never
/// inside it.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn no_repair_crosses_a_member_bound() {
    for source in [
        indoc! {"
            class A = () (
              m = ( ( 1
              n = ( ^2 )
            )
        "},
        indoc! {"
            NewspeakNext
            class A {} {
              method m { (1
              method n { return 2 }
            }
        "},
    ] {
        assert_eq!(
            placed(source),
            written(&[("/A instance", "method m"), ("/A instance", "method n")]),
            "{source}"
        );
    }
}

/// A member whose head the parser reads otherwise than R placed it still
/// ends where R's placement ends, the bound reading as the end of its
/// input: what follows it stays in place.
// spec: syntax.method
// spec: syntax.class-declaration
#[test]
fn a_placed_group_the_parser_reads_otherwise_keeps_its_member_bounded() {
    for (source, expected) in [
        (
            indoc! {"
                class A = () (
                  m: = ( ^1 )
                  n = ( ^2 )
                )
            "},
            vec![("/A instance", "method n")],
        ),
        (
            indoc! {"
                class A = () (
                  class B = Object new: () (
                    b = ( ^1 )
                  )
                  n = ( ^2 )
                )
            "},
            vec![("/A instance", "class B"), ("/A instance", "method n")],
        ),
    ] {
        assert!(ns_syntax::parse(source).is_err(), "{source}");
        let found = placed(source);
        for member in written(&expected) {
            assert!(found.contains(&member), "{source}\n{found:?}");
        }
    }
}

/// A comment beside a closer the editor repaired attaches to the member
/// it stands above.
// spec: syntax.method
// spec: lex.comment.line
#[test]
fn comments_beside_a_repaired_closer_attach_to_their_member() {
    for source in [
        indoc! {"
            class A = () (
              m = ( ^1
              /// Answers two.
              n = ( ^2 )
            )
        "},
        indoc! {"
            class A = () (
              m = ( ^1 ) )
              /// Answers two.
              n = ( ^2 )
            )
        "},
    ] {
        let module = ns_syntax::parse_for_editor(source).module;
        let method = module
            .root_class
            .instance_side
            .methods()
            .find(|method| selector(&method.pattern) == "n")
            .unwrap_or_else(|| panic!("n is kept: {source}"));
        assert!(
            method
                .comments
                .iter()
                .any(|comment| comment.span.text(source).contains("Answers two.")),
            "{source}"
        );
    }
}

/// A text the lexer refuses answers a module with an error, and every
/// member that ends before the lexer's first error in its place.
// spec: syntax.method
// spec: lex.string.single-quoted
// spec: lex.comment.block
#[test]
fn lexer_errors_answer_the_members_before_them() {
    for (source, expected) in [
        (
            indoc! {"
                class A = () (
                  m = ( ^1 )
                  n = ( ^'two )
                )
            "},
            vec![("/A instance", "method m")],
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^1 )
                  (* n = ( ^2 )
                )
            "},
            vec![("/A instance", "method m")],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1 }
                  method n { return 'a{1 + }
                }
            "},
            vec![("/A instance", "method m")],
        ),
    ] {
        let editor = ns_syntax::parse_for_editor(source);
        assert!(ns_syntax::lex(source).is_err(), "{source}");
        assert!(!editor.diagnostics.is_empty(), "{source}");
        let found = placed(source);
        for member in written(&expected) {
            assert!(found.contains(&member), "{source}\n{found:?}");
        }
    }
}

/// The shapes the exhaustive domain's damages showed: each keeps the
/// members after its damage where the text places them -- a `(` after an
/// operand in Newspeak3 code, which no expression holds; a setter keyword
/// after a method's head, which begins its body; an access modifier's or
/// a lazy slot's word before a closer; a lazy slot that lost its `.`
/// before a mutable lazy slot; a return type after a surplus `=`; a type
/// that lost its `>` before a body; a `|` after a closer in a `||`
/// operator's head; a group beginning with a binary operator; an
/// interpolation the text never ends; and type parameters after a surplus
/// closer in the module's class's head.
// spec: syntax.primary
// spec: syntax.method
// spec: syntax.lazy-slot
// spec: syntax.type
// spec: syntax.next.type
// spec: syntax.next.method
// spec: syntax.next.interpolation
// spec: syntax.compilation-unit
#[test]
fn the_exhaustive_domains_shapes_keep_the_members_after_them() {
    let nested: &[&str] = &["/A/C instance method n", "/A instance method o"];
    let lazy: &[&str] = &[
        "/A/C instance lazy l",
        "/A/C instance method n",
        "/A instance method o",
    ];
    let two_lazy: &[&str] = &[
        "/A/C instance lazy k",
        "/A/C instance method n",
        "/A instance method o",
    ];
    let after: &[&str] = &["/A instance class C", "/A instance method n"];
    let top: &[&str] = &["/A instance method m", "/A instance method n"];
    for (source, members) in [
        (
            "class A = () ( class C = () ( m = ( ^1 ( * 3 ) ) n = ( ^2 ) ) o = ( ^3 ) )",
            nested,
        ),
        (
            "class A = () ( class C = () ( m = x:: 1. ) n = ( ^2 ) ) o = ( ^3 ) )",
            nested,
        ),
        (
            "NewspeakNext class A {} { class C {} { method m x:: 1. } method n { return 2 } } method o { return 3 } }",
            nested,
        ),
        (
            "class A = () ( class C = () ( lazy ) l = 1. n = ( ^2 ) ) o = ( ^3 ) )",
            lazy,
        ),
        (
            "class A = () ( class C = () ( public lazy l = 1 lazy k ::= 2. n = ( ^2 ) ) o = ( ^3 ) )",
            two_lazy,
        ),
        (
            "class A = () ( class C = () ( m = ^<Integer> = ( ^1 ) ) n = ( ^2 ) )",
            after,
        ),
        (
            "class A = () ( class C = () ( m ^<(Integer> = ( ^1 ) ) n = ( ^2 ) )",
            after,
        ),
        (
            "NewspeakNext class A {} { class C {} { method m: f <{:Integer | Integer} { return f } } method n { return 2 } }",
            after,
        ),
        (
            "class A = () ( class C = () ( || ) | other = ( ^other ) n = ( ^2 ) ) o = ( ^3 ) )",
            nested,
        ),
        (
            "NewspeakNext class A {} { class C {} { method m { return object { + 1. } method n { return 2 } } method o { return 3 } }",
            nested,
        ),
        (
            "NewspeakNext class A {} { class C {} { method m { return 'a \\(b .\n } } method n { return 2 } }",
            after,
        ),
        (
            "NewspeakNext class } A[K] {} { method m { return 1 } method n { return 2 } }",
            top,
        ),
    ] {
        let found: Vec<String> = placed(source)
            .into_iter()
            .map(|(place, member)| format!("{place} {member}"))
            .collect();
        for member in members {
            assert!(
                found.iter().any(|placed| placed == member),
                "{source}: {member} in {found:?}"
            );
        }
    }
}

/// Whether any of `diagnostics` is an error.
fn has_error(diagnostics: &[ns_syntax::Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
}

/// What breaks decision 16 or promise 2 in the editor's answer for
/// `text`, if anything: an accepted text answered otherwise than `parse`
/// answers it or with an error, a refused one without an error, a
/// declaration whose name the text does not spell, or a diagnostic that
/// describes a token as "the start of the next member" (issue 314).
fn editor_breach(text: &str) -> Option<String> {
    breach_in(text, &ns_syntax::parse_for_editor(text))
}

/// `editor_breach` of `editor`, the editor's answer for `text`.
fn breach_in(text: &str, editor: &ns_syntax::EditorParse) -> Option<String> {
    match ns_syntax::parse(text) {
        Ok(module) => {
            if has_error(&editor.diagnostics) {
                return Some("an error for an accepted text".to_string());
            }
            if editor.module != module {
                return Some("not parse's module for an accepted text".to_string());
            }
        }
        Err(_) => {
            if !has_error(&editor.diagnostics) {
                return Some("no error for a refused text".to_string());
            }
        }
    }
    let invented = common::promises::invented_declarations(text, &editor.module);
    if !invented.is_empty() {
        return Some(format!("invented {invented:?}"));
    }
    editor
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("the start of the next member"))
        .map(|diagnostic| format!("described as a member's start: {}", diagnostic.message))
}

/// The seed of a test's random texts: `NS_NEXT_RECOVERY_SEED`, which
/// repeats a run, or the clock's, printed so that a failure can be.
fn recovery_seed() -> u64 {
    let seed = std::env::var("NS_NEXT_RECOVERY_SEED")
        .ok()
        .map(|seed| seed.parse().expect("NS_NEXT_RECOVERY_SEED is a number"))
        .unwrap_or_else(|| {
            let since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is past the epoch");
            u64::try_from(since.as_nanos() % u128::from(u64::MAX)).expect("the seed fits")
        });
    println!("seed {seed} (NS_NEXT_RECOVERY_SEED repeats it)");
    seed
}

/// A number below `bound` from the generator's `state`.
fn random_below(state: &mut u64, bound: usize) -> usize {
    let bound = u64::try_from(bound).expect("a bound fits");
    usize::try_from(common::domain::split_mix(state) % bound).expect("a number below the bound")
}

/// A damage the fuzzing makes at a gap of a module's tokens: the token
/// there deleted, or a spelling inserted before it.
#[derive(Clone, Copy)]
enum Damage {
    Delete,
    Insert(&'static str),
}

/// The texts that make the lexer refuse what follows them: a string, a
/// comment and an interpolation the text never ends, and a character no
/// token begins with.
const LEXER_DAMAGES: [&str; 3] = ["'", "(*", "\u{a7}"];

/// `source` with `damages` made at the gaps of its tokens, the end of
/// input left out: each insertion spaced from its neighbours, a deleted
/// token replaced by a space, a token deleted twice deleted once.
fn damaged_text(source: &str, tokens: &[ns_syntax::Token], damages: &[(usize, Damage)]) -> String {
    let mut damages = damages.to_vec();
    damages.sort_by_key(|(gap, damage)| (*gap, matches!(damage, Damage::Delete)));
    let mut text = String::with_capacity(source.len() + 4 * damages.len());
    let mut written = 0;
    let mut damages = damages.into_iter().peekable();
    for gap in 0..=tokens.len() {
        let start = tokens
            .get(gap)
            .map_or(source.len(), |token| token.span.start as usize);
        text.push_str(&source[written..start]);
        written = start;
        let mut deleted = false;
        while let Some((_, damage)) = damages.next_if(|(damage_gap, _)| *damage_gap == gap) {
            match damage {
                Damage::Insert(spelling) => {
                    text.push(' ');
                    text.push_str(spelling);
                    text.push(' ');
                }
                Damage::Delete => deleted = true,
            }
        }
        if let Some(token) = tokens.get(gap) {
            let end = token.span.end as usize;
            if deleted {
                text.push(' ');
            } else {
                text.push_str(&source[start..end]);
            }
            written = end;
        }
    }
    text.push_str(&source[written..]);
    text
}

/// Two to five damages at once, of every kind a typed text shows --
/// tokens deleted, tokens of Σ inserted, and texts that make the lexer
/// refuse the rest -- over the well-formed modules of both dialects, 2,000
/// texts each from a fresh seed: the editor answers every one without a
/// panic, keeps decision 16, declares nothing the text does not, and
/// never describes a token as the start of a member (issue 314).
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn multi_damage_fuzzing_keeps_decision_16_and_declares_nothing() {
    const TEXTS_PER_DIALECT: usize = 2_000;
    let seed = recovery_seed();
    let mut state = seed;
    let mut failures = Vec::new();
    let mut refused = 0;
    for newspeak_next in [false, true] {
        let mut modules: Vec<String> = well_formed_modules(newspeak_next)
            .into_iter()
            .map(|(_, source)| source)
            .collect();
        modules.extend(
            common::domain::MODULES
                .iter()
                .chain(common::domain::CONSTRUCTS.iter())
                .filter(|module| module.starts_with("NewspeakNext") == newspeak_next)
                .map(|module| (*module).to_string()),
        );
        let lexer_damages: Vec<&'static str> = if newspeak_next {
            LEXER_DAMAGES.iter().copied().chain(["'\\("]).collect()
        } else {
            LEXER_DAMAGES.to_vec()
        };
        for _ in 0..TEXTS_PER_DIALECT {
            let module = &modules[random_below(&mut state, modules.len())];
            let tokens: Vec<ns_syntax::Token> = ns_syntax::lex(module)
                .expect("a well-formed module lexes")
                .into_iter()
                .filter(|token| token.kind != ns_syntax::TokenKind::EndOfInput)
                .collect();
            let count = 2 + random_below(&mut state, 4);
            let damages: Vec<(usize, Damage)> = (0..count)
                .map(|_| {
                    let kind = random_below(&mut state, 8);
                    let gap = random_below(&mut state, tokens.len() + 1);
                    if kind < 3 && gap < tokens.len() {
                        (gap, Damage::Delete)
                    } else if kind < 7 {
                        let inserted =
                            common::reference_repair::Inserted::ALL[random_below(&mut state, 11)];
                        (gap, Damage::Insert(inserted.spelling()))
                    } else {
                        let spelling = lexer_damages[random_below(&mut state, lexer_damages.len())];
                        (gap, Damage::Insert(spelling))
                    }
                })
                .collect();
            let text = damaged_text(module, &tokens, &damages);
            if ns_syntax::parse(&text).is_err() {
                refused += 1;
            }
            let breach = std::panic::catch_unwind(|| editor_breach(&text))
                .unwrap_or_else(|_| Some("a panic".to_string()));
            if let Some(breach) = breach {
                failures.push(format!("{breach}:\n{text}"));
            }
        }
    }
    println!(
        "{} texts, {refused} refused, {} breaking a promise",
        2 * TEXTS_PER_DIALECT,
        failures.len()
    );
    failures.sort_by_key(String::len);
    for failure in failures.iter().take(20) {
        println!("{failure}\n");
    }
    assert!(
        failures.is_empty(),
        "seed {seed}: {} texts break a promise",
        failures.len()
    );
}

/// A shape of Task 17.1's stack measurement nested `depth` levels deep,
/// with its closers or, `closed` false, with every closer of its levels
/// removed: nested classes, parentheses, blocks or closures, tuples,
/// classes each in a method the text leaves open, and class headers left
/// open.
fn nested_shape(shape: &str, newspeak_next: bool, depth: usize, closed: bool) -> String {
    let (head, close) = if newspeak_next {
        ("NewspeakNext\nclass A {} {\n", "}")
    } else {
        ("class A = () (\n", ")")
    };
    let in_method = |opener: &str, closer: &str| {
        let body = format!(
            "{}1{}",
            opener.repeat(depth),
            if closed {
                closer.repeat(depth)
            } else {
                String::new()
            }
        );
        match (newspeak_next, closed) {
            (true, true) => format!("{head}method m {{ return {body} }}\n}}\n"),
            (true, false) => format!("{head}method m {{ return {body}\n"),
            (false, true) => format!("{head}m = ( ^{body} )\n)\n"),
            (false, false) => format!("{head}m = ( ^{body}\n"),
        }
    };
    let levels = |level: &dyn Fn(usize) -> String| {
        let mut text = head.to_string();
        for index in 1..depth {
            text.push_str(&level(index));
        }
        if closed {
            text.push_str(&format!("{close}\n").repeat(depth));
        }
        text
    };
    match (shape, newspeak_next) {
        ("classes", true) => levels(&|index| format!("class B{index} {{}} {{\n")),
        ("classes", false) => levels(&|index| format!("class B{index} = () (\n")),
        ("parentheses", _) => in_method("(", ")"),
        ("blocks", true) | ("tuples", false) => in_method("{", "}"),
        ("blocks", false) | ("tuples", true) => in_method("[", "]"),
        ("open methods", true) => levels(&|index| {
            let closer = if closed { " }" } else { "" };
            format!("class B{index} {{}} {{ method m {{ return 1{closer}\n")
        }),
        ("open methods", false) => levels(&|index| {
            let closer = if closed { " )" } else { "" };
            format!("class B{index} = () ( m = ( ^1{closer}\n")
        }),
        ("open headers", true) => levels(&|index| format!("class B{index} {{\n")),
        ("open headers", false) => levels(&|index| format!("class B{index} = (\n")),
        _ => panic!("no shape {shape}"),
    }
}

/// The shapes of `nested_shape`.
const NESTED_SHAPES: [&str; 6] = [
    "classes",
    "parentheses",
    "blocks",
    "tuples",
    "open methods",
    "open headers",
];

/// The region of the members of `source`'s module's instance side, as
/// the editor's parse reads it: from its first member's first token to
/// the last token before the side's closer, or to the text's end where
/// the closer is missing. `None` where the side has no member.
fn instance_side_region(source: &str) -> Option<ns_syntax::Span> {
    let module = ns_syntax::parse_for_editor(source).module;
    let (tokens, _) =
        ns_syntax::lexer::Lexer::new(source, ns_syntax::lexer::dialect_of(source)).run();
    let side = common::regions::sides(&module).into_iter().next()?;
    common::regions::region_of(&side, &tokens)
}

/// Every shape of Task 17.1's stack measurement, 128 levels deep, closed
/// and with every closer of its levels removed, in both dialects: the
/// editor answers each on a thread of 1 MiB, keeping decision 16 -- held
/// to `parse`'s answer on the test's own thread -- and declaring nothing
/// the text does not (promise 5; the stack per level of each, `parse`'s
/// beside the editor's, is in `docs/design/frontend.md`, "Recovery",
/// rule 7); and so does the region entry over the module's instance
/// side's members, an error where `parse` refuses the text and none where
/// it accepts it.
// spec: syntax.nesting-limit
#[test]
fn every_depth_128_shape_recovers_on_a_one_mebibyte_stack() {
    const STACK_BYTES: usize = 1 << 20;
    for shape in NESTED_SHAPES {
        for newspeak_next in [false, true] {
            for closed in [true, false] {
                let text = nested_shape(shape, newspeak_next, 128, closed);
                if let Some(region) = instance_side_region(&text) {
                    let region_errors = std::thread::Builder::new()
                        .stack_size(STACK_BYTES)
                        .spawn({
                            let text = text.clone();
                            move || {
                                let dialect = ns_syntax::lexer::dialect_of(&text);
                                let (tokens, _) =
                                    ns_syntax::lexer::Lexer::new(&text, dialect).run();
                                ns_syntax::parse_members_for_editor(
                                    &text,
                                    &tokens,
                                    dialect,
                                    region,
                                    ns_syntax::ast::SidePlace::Instance,
                                    0,
                                )
                                .diagnostics
                                .iter()
                                .filter(|diagnostic| {
                                    diagnostic.severity == ns_syntax::Severity::Error
                                })
                                .count()
                            }
                        })
                        .expect("spawn the parsing thread")
                        .join()
                        .expect("the region entry answers on 1 MiB");
                    assert_eq!(
                        region_errors > 0,
                        ns_syntax::parse(&text).is_err(),
                        "the region of {shape}, NewspeakNext {newspeak_next}, closed {closed}"
                    );
                }
                let editor = std::thread::Builder::new()
                    .stack_size(STACK_BYTES)
                    .spawn({
                        let text = text.clone();
                        move || ns_syntax::parse_for_editor(&text)
                    })
                    .expect("spawn the parsing thread")
                    .join()
                    .expect("the editor answers on 1 MiB");
                assert_eq!(
                    breach_in(&text, &editor),
                    None,
                    "{shape}, NewspeakNext {newspeak_next}, closed {closed}"
                );
            }
        }
    }
}

/// A run of 1,000 methods the text leaves open, eight times the depth
/// guard, before the side's closer: every method is kept, one diagnostic
/// each, in both dialects (issue 311). The repair pass closes each body
/// before the certain head after it, so nothing nests as deep as the run.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn more_than_128_consecutive_unclosed_methods_keep_every_method() {
    const METHODS: usize = 1_000;
    for newspeak_next in [false, true] {
        let methods: String = (0..METHODS)
            .map(|index| {
                if newspeak_next {
                    format!("  method open{index} {{ return {index}\n")
                } else {
                    format!("  open{index} = ( ^{index}\n")
                }
            })
            .collect();
        let source = if newspeak_next {
            format!("NewspeakNext\nclass A {{}} {{\n{methods}}} : {{}}\n")
        } else {
            format!("class A = () (\n{methods}) : ()\n")
        };
        let (module, messages) = recovered(&source);
        let names = method_names(&module.root_class.instance_side);
        let expected: Vec<String> = (0..METHODS).map(|index| format!("open{index}")).collect();
        assert_eq!(names, expected, "NewspeakNext {newspeak_next}");
        assert_eq!(
            messages.len(),
            METHODS,
            "NewspeakNext {newspeak_next}: {:?}",
            &messages[..messages.len().min(5)]
        );
    }
}

/// A keyword message of 8,000 parts holding an error, before a method the
/// text leaves open, a statement between members and a method after it:
/// every member is kept, the class side's too (issue 312). The editor's
/// work has no budget the message could spend, and its skip at a side's
/// level stops at every member R placed.
// spec: syntax.method
// spec: syntax.expression
// spec: syntax.next.method
#[test]
fn a_keyword_message_of_eight_thousand_parts_keeps_the_members_after_it() {
    let parts = "at: 1 ".repeat(8_000);
    for newspeak_next in [false, true] {
        let source = if newspeak_next {
            formatdoc! {"
                NewspeakNext
                class A {{}} {{
                  method m {{ return x {parts}+ }}
                  method open {{ return 1
                  method after {{ return 2 }}
                  junk junk.
                  method last {{ return 3 }}
                }} : {{
                  method k {{ return 4 }}
                }}
            "}
        } else {
            formatdoc! {"
                class A = () (
                  m = ( ^x {parts}+ )
                  open = ( ^1
                  after = ( ^2 )
                  junk junk.
                  last = ( ^3 )
                ) : (
                  k = ( ^4 )
                )
            "}
        };
        let (module, messages) = recovered(&source);
        let root = &module.root_class;
        assert_eq!(
            method_names(&root.instance_side),
            ["m", "open", "after", "last"],
            "NewspeakNext {newspeak_next}: {messages:?}"
        );
        let class_side = root.class_side.as_ref().expect("the class side is kept");
        assert_eq!(method_names(class_side), ["k"], "{messages:?}");
        assert_eq!(editor_breach(&source), None);
    }
}

/// Sources with no module in them, or junk only -- nothing, `class`
/// alone, a lone closer, openers or closers only, and 10,000 random
/// tokens, in both dialects: the editor answers a module, with an error,
/// declaring nothing the text does not.
// spec: syntax.compilation-unit
// spec: syntax.class-declaration
#[test]
fn degenerate_sources_answer_a_module_and_invent_nothing() {
    const VOCABULARY: [&str; 34] = [
        "class", "A", "B", "=", "(", ")", "[", "]", "{", "}", "|", "||", ".", "^", ":", "::", "x",
        "foo:", "1", "'s'", "+", "<", ">", "#sym", "lazy", "public", "private", "method", "return",
        "->", "extends", ";", "::=", "object",
    ];
    let mut state = recovery_seed();
    let random: Vec<String> = (0..2)
        .map(|_| {
            (0..10_000)
                .map(|_| VOCABULARY[random_below(&mut state, VOCABULARY.len())])
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let bodies: Vec<&str> = ["", "class", "}", ")", "( ( (", ") ) )"]
        .into_iter()
        .chain(random.iter().map(String::as_str))
        .collect();
    for language_id in ["", "NewspeakNext\n"] {
        for body in &bodies {
            let source = format!("{language_id}{body}");
            let editor = ns_syntax::parse_for_editor(&source);
            assert!(ns_syntax::parse(&source).is_err(), "{source}");
            assert!(has_error(&editor.diagnostics), "{source}");
            let invented = common::promises::invented_declarations(&source, &editor.module);
            assert!(invented.is_empty(), "{invented:?}: {source}");
        }
    }
}

/// Long damaged inputs -- runs of methods the text leaves open, of groups
/// left open, of classes left open and of closers no group expects inside
/// members, and a run of valid methods and classes with factories before
/// one refused member, whose brackets balance, so that the editor's first
/// read, its speculations included, reads the whole run -- in both
/// dialects: the editor's parse of four times the run does at most four
/// times the work, and `WORK_CONSTANT` more. The work is counted, not
/// timed (`ns_syntax::parse_for_editor_counting`): every byte the lexer
/// reads and every token R and the parser fetch or peek at, so that a
/// rescan or a backtrack over the run shows as work growing faster than
/// the run, while a clock measured the allocator's page faults as much as
/// the parse.
// spec: syntax.method
// spec: syntax.next.method
// spec: syntax.nesting-limit
#[test]
fn the_editor_parse_is_linear_on_long_damaged_inputs() {
    /// The units of a run: past the depth guard's 128 levels in every
    /// shape that nests, so that each unit after the first few is read as
    /// every other is, and short enough for a debug build.
    const LENGTH: usize = 512;
    /// What four times a run may take beyond four times its work. Past the
    /// depth guard each shape's work is `a * length + b` exactly -- every
    /// unit read as every other -- and its fixed part `b`, the text's head
    /// and tail and the units read before the guard refuses, is done once
    /// at either length: measured from 223 to 11,203 units, never
    /// negative, in a debug build and without debug assertions. Four times
    /// the short run counts `b` three times more than the long run does,
    /// so the bound holds with nothing added, and anything that grows
    /// faster than the run -- a rescan of one token in thousands included
    /// -- breaks it.
    const WORK_CONSTANT: u64 = 0;
    fn run(shape: usize, newspeak_next: bool, length: usize) -> String {
        text_of(shape, newspeak_next, length, "1 +")
    }
    fn text_of(shape: usize, newspeak_next: bool, length: usize, last: &str) -> String {
        // The index is written in six digits, so that every unit is as
        // long at either length and the lexer's work per unit the same.
        let unit = |index: usize| match (shape, newspeak_next) {
            (0, false) => format!("m{index:06} = ( ^1\n"),
            (0, true) => format!("method m{index:06} {{ return 1\n"),
            (1, _) => "( [ ".to_string(),
            (2, false) => format!("class B{index:06} = () (\n"),
            (2, true) => format!("class B{index:06} {{}} {{\n"),
            (3, false) => format!("m{index:06} = ( ^x ] )\n"),
            (3, true) => format!("method m{index:06} {{ return x ) }}\n"),
            (4, false) => format!(
                "m{index:06}: a <Integer> = ( ^a + 1 )\n\
                 class C{index:06} x: y = Object new (\n| a = y. |\n) (\nn = ( ^a )\n)\n"
            ),
            (4, true) => format!(
                "method m{index:06}: a <Integer> {{ return a + 1 }}\n\
                 class C{index:06} x: y extends Object new {{\n| a = y. |\n}} {{\n\
                 method n {{ return a }}\n}}\n"
            ),
            _ => panic!("no shape {shape}"),
        };
        let head = match (shape, newspeak_next) {
            (1, false) => "class A = () (\nm = ( ^",
            (1, true) => "NewspeakNext\nclass A {} {\nmethod m { return ",
            (_, false) => "class A = () (\n",
            (_, true) => "NewspeakNext\nclass A {} {\n",
        };
        let mut text = head.to_string();
        for index in 0..length {
            text.push_str(&unit(index));
        }
        // The balanced shape ends in one refused member and the class's
        // closer.
        match (shape, newspeak_next) {
            (4, false) => text.push_str(&format!("z = ( ^{last} )\n)\n")),
            (4, true) => text.push_str(&format!("method z {{ return {last} }}\n}}\n")),
            _ => {}
        }
        text
    }
    for newspeak_next in [false, true] {
        let valid = text_of(4, newspeak_next, 2, "1 + 2");
        assert!(ns_syntax::parse(&valid).is_ok(), "{valid}");
        let damaged = run(4, newspeak_next, 2);
        assert!(ns_syntax::parse(&damaged).is_err(), "{damaged}");
    }
    let measured = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            let work = |text: &str| ns_syntax::parse_for_editor_counting(text).1;
            let mut measured = Vec::new();
            for shape in 0..5 {
                for newspeak_next in [false, true] {
                    let short = work(&run(shape, newspeak_next, LENGTH));
                    let long = work(&run(shape, newspeak_next, 4 * LENGTH));
                    measured.push((shape, newspeak_next, short, long));
                }
            }
            measured
        })
        .expect("spawn the counting thread")
        .join()
        .expect("the counting thread ends");
    for (shape, newspeak_next, short, long) in measured {
        println!(
            "shape {shape}, NewspeakNext {newspeak_next}: {LENGTH} units {short}, four times {long}"
        );
        assert!(
            long <= 4 * short + WORK_CONSTANT,
            "shape {shape}, NewspeakNext {newspeak_next}: {LENGTH} units {short}, four times {long}"
        );
    }
}
