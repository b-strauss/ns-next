//! The module `parse_for_editor` answers for a source with errors: what an
//! editor shows while a file is typed. Each test asserts that what follows
//! the error survives, with its name and span.

mod common;

use common::reference_repair::{placed_members, selector, well_formed};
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

/// A statement in a block, itself in a statement, each re-parsed up to the
/// same member start: the bound each sets is lifted again, so the member
/// and everything after it are read in full.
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
            "expected RightBracket, found the start of the next member",
            "expected `)` to end the method body, found Identifier",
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

/// A lazy slot after an unclosed body is a member the body swallowed only
/// when it parses without an error of its own, as a method or a nested
/// class must. The `.` ending it is the error of the unclosed parenthesis
/// either way: the clean slot is declared, the one whose type annotation is
/// not closed stays in the statement that swallowed it, and the method after
/// either survives.
#[test]
fn a_lazy_slot_after_an_unclosed_body_is_a_member_only_when_clean() {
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
    assert_eq!(instance_side.slots().count(), 1, "{messages:?}");
    assert_eq!(
        instance_side
            .slots()
            .next()
            .expect("a slot")
            .span
            .text(clean),
        "lazy cache = 1 + 2."
    );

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
/// removed. Each body's unfinished keyword message reads the pattern after
/// it as its next part, so the methods up to the next error are the first
/// one's statement; `emit:` holds that error and is a member. Recovery
/// once spent its budget walking to the class's close for every member
/// it found, and `emit:` was swallowed as well.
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
        ["keywordPatternNode:", "emit:"],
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

/// `MinitestTests.ns` with twenty `)` removed from its first nested test
/// contexts on: a run of unclosed methods through a class side and into
/// the next class. Its statements ask again and again for the same
/// members, and parsed afresh each time the run cost work cubic in its
/// length and spent the budget before `createFailureResultFor:description:`
/// was found. The `) : (` after the last of them begins the class side,
/// which holds `TEST_CONTEXT`; the next class, a class side holding no
/// class, is the module's, its own groups left open too.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.class-side
// spec: syntax.method
#[test]
fn a_run_of_unclosed_methods_through_a_class_side_keeps_its_members() {
    let source = indoc! {"
        class Module = () (
            class Context = () (
                public testErrorCreation = (
                    assert: [ 1 zork ]

                public testFailureCreation = (
                    assert: false description: 'better not see this'

                public testSuccess = (
                    assert: true

                public createFailureResultFor: testCase <TestCase> description: description <String> ^<TestFailure> = (
                    ^TestFailure case: testCase description: 'created here'

            ) : (
                TEST_CONTEXT = (


            public class ShouldShouldntTestContext new = TestContext new (
            ) (
                public testShouldFail = (
                    [ should: [ TestException1 new signal ] signal: TestException2 ] on: TestException1
                        do: [:exception | exception resume: nil ]

                public testShouldFailWithDescription = (
                    [
                        should: [ TestException1 new signal ]
                            signal: TestException2
                            description: 'custom description'
                    ] on: TestException1 do: [:exception | exception resume: nil ]

                public testShouldPassExceptionSubclass = (
                    should: [ TestException1 new signal ] signal: Exception

                public testShouldPassSameExceptionClass = (
                    should: [ TestException1 new signal ] signal: TestException1

                public testShouldntFail = (
                    shouldnt: [ TestException1 new signal ] signal: TestException1

                public testShouldntFailWithDescription = (
                    shouldnt: [ TestException1 new signal ]
                        signal: TestException1
                        description: 'custom description'

                public testShouldntPass = (
                    [ shouldnt: [ TestException1 new signal ] signal: TestException2 ] on: TestException1
                        do: [:exception | exception resume: nil ]

            ) : (
                TEST_CONTEXT = (


        ) : ()
    "};
    let (module, messages) = recovered(source);
    // Each unclosed method's body reads the methods after it as its
    // expression's continuation as well as members, until an error stops
    // it -- the type `<TestCase>` in `createFailureResultFor:`'s pattern
    // in `Context`, nothing before the class side's `) : (` in
    // `ShouldShouldntTestContext` --, so the first method of each run
    // holds the rest. A nested class's `) (` continues no statement: the
    // second class is the module's, after `Context`'s class side.
    assert_eq!(
        class_structure(&module.root_class),
        "Module||[Context||[testErrorCreation, createFailureResultFor:description:]\
         :[TEST_CONTEXT], ShouldShouldntTestContext||[testShouldFail]:[TEST_CONTEXT]]",
        "{messages:?}"
    );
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
        ["expected `)` to end the method body, found Identifier"]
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

/// A run of unclosed methods far longer than `MAX_DEPTH` keeps only its
/// first method, whose statement takes the rest as one chain of sends, a
/// link per method: `1 m = ( … ) m = ( … ) …`. The chain is built in a
/// loop, but each link holds the one before it, so it nests as deep as the
/// run is long, and the speculative member parses dropped such chains by
/// recursion: 10,000 methods overflowed this stack, and 60,000 the
/// language server's 8 MiB. The chain is dropped link by link now, so the
/// stack the parse needs does not grow with the source.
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
    assert_eq!(names, ["m"]);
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
#[ignore = "Task 17.5: the repair pass restores it"]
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

/// A `.` missing before a statement that begins with a closure, after a
/// unary or a keyword message: `foo { 1 }` reads as a member's head and
/// body, but what follows it stands in no side, so the method keeps its
/// statements and the class every member after it -- in a method's body
/// and in a closure's.
#[ignore = "Task 17.5: the repair pass restores it"]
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
#[ignore = "Task 17.5: the repair pass restores it"]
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
                  class B {} {
                    method m { return 1 }
                    method n: f <{:Integer | Integer x { return f }
                    method p { return 5 }
                  } : {
                    method k { return 3 }
                  }
                  method other { return true }
                  method z { return 4 }
                }
            "},
            "A||[B||[m, n:, p]:[k], other, z]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class B {} {
                    method n: f <{:Integer | Integer x { return f }
                  } : {
                    method k { return 3 }
                  }
                  method > other { return true }
                }
            "},
            "A||[B||[n:]:[k], >]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class G {
                    | x = 1. |
                    (x +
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
                    x do: [ :a | a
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
                NewspeakNext
                class A {
                  | x = 1. |
                  x at: object {
                {
                  method m { return 1 }
                  class H {} { h { return 2 } }
                  method z { return 3 }
                } : {
                  method k { return 4 }
                }
            "},
            "A|x|[m, H||[h], z]:[k]",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class B {} {
                    method m { return 1 }
                    n: f <{:List[Integer] :{:Integer} :{:Integer} | Integer}> x { return f }
                    method p { return 5 }

                  method am { return 3 }
                } : {
                  method ak { return 4 }
                }
            "},
            "A||[B||[m, >, p, am]:[ak]]",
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
                  m = ( ^1 )
                  B = ( | x = 1. | x foo. ) (
                    b = ( ^[:e | e] value: 2 )
                    c: f = ( ^f )
                  )
                  z = ( ^3 )
                )
            "},
            "A||[m, B, b, c:, z]",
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

/// Damage to one method of a well-formed NewspeakNext module, made in
/// every way a half-typed method is: one token of its body taken away, its
/// own closing `}` taken away, or its body cut off after any token, the
/// rest of the file kept. Whatever the damage, decision 16's properties
/// hold -- an accepted text is answered as `parse` answers it and without
/// an error, a refused one with an error -- and every member of every
/// class, nested classes and class sides included, that the damaged method
/// does not overlap is kept in its class and side, but where the text
/// holds both readings (`damage_of`).
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: vm.compiler.only-error-free-source
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn damage_to_one_newspeak_next_method_keeps_every_other_member() {
    damage_keeps_every_other_member(well_formed_modules(true));
}

/// Damage to one method of a well-formed Newspeak3 module, as
/// `damage_to_one_newspeak_next_method_keeps_every_other_member` makes it:
/// the editor keeps every member the damage leaves alone, but where the
/// text holds both readings, and `parse` refuses the damaged text.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: vm.compiler.only-error-free-source
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn damage_to_one_newspeak3_method_keeps_every_other_member() {
    damage_keeps_every_other_member(well_formed_modules(false));
}

/// A nested class written into a method behind an unended statement --
/// a parenthesis, a block or closure, or a tuple left open, a statement
/// without its end, or one ended with `.` -- in every method of the
/// well-formed NewspeakNext modules. No statement reads `class Foo {} {`,
/// so the editor keeps the class with its methods, and every member of
/// the module besides, wherever the bracket left open places them.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.next.class-body
// spec: syntax.next.method
#[test]
fn a_newspeak_next_class_behind_an_open_bracket_or_an_unended_statement_is_kept() {
    class_behind_an_unended_statement_is_kept(well_formed_modules(true));
}

/// A nested class written into a method behind an unended statement, as
/// `a_newspeak_next_class_behind_an_open_bracket_or_an_unended_statement_is_kept`
/// writes it, in every method of the well-formed Newspeak3 modules.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.class-body
// spec: syntax.method
#[test]
fn a_newspeak3_class_behind_an_open_bracket_or_an_unended_statement_is_kept() {
    class_behind_an_unended_statement_is_kept(well_formed_modules(false));
}

/// `class Foo` with its methods `a` and `b` written before the closer of
/// each instance-side method of `modules` behind each unended statement,
/// held to: the editor keeps `Foo` with `a` and `b`, and every member of
/// the module.
fn class_behind_an_unended_statement_is_kept(modules: Vec<(String, String)>) {
    let mut cases = 0;
    let mut failures = Vec::new();
    for (name, source) in modules {
        let newspeak3 = !source.starts_with("NewspeakNext");
        let (statements, class): (&[&str], &str) = if newspeak3 {
            (
                &["x foo: ( y ", "x do: [ ", "^{ 1. ", "x foo. ", "x foo "],
                "class Foo = () ( a = ( ^1 ) b = ( ^2 ) ) ",
            )
        } else {
            (
                &[
                    "x foo: ( y ",
                    "x do: { ",
                    "x do: {:each | ",
                    "^[ 1. ",
                    "x foo. ",
                    "x foo ",
                ],
                "class Foo {} { a { return 1 } b { return 2 } } ",
            )
        };
        let module = ns_syntax::parse_for_editor(&source).module;
        let mut expected: Vec<String> = placed_members(&module)
            .into_iter()
            .map(|(_, member, _)| member)
            .collect();
        expected.sort();
        // A class side holds methods only, so no class stands in its
        // methods' text.
        for method in methods_of(&module)
            .into_iter()
            .filter(|method| matches!(method.side, Side::Instance { .. }))
        {
            for statement in statements {
                cases += 1;
                let inserted = format!("{statement}{class}");
                let text = replaced(&source, method.close.start, method.close.start, &inserted);
                let found = placed_members(&ns_syntax::parse_for_editor(&text).module);
                let class_members: Vec<&str> = found
                    .iter()
                    .filter(|(place, _, _)| place.ends_with("/Foo instance"))
                    .map(|(_, member, _)| member.as_str())
                    .collect();
                let mut kept: Vec<String> =
                    found.iter().map(|(_, member, _)| member.clone()).collect();
                kept.sort();
                let mut missing = expected.clone();
                missing.retain(|member| {
                    let Some(index) = kept.iter().position(|other| other == member) else {
                        return true;
                    };
                    kept.remove(index);
                    false
                });
                if class_members != ["method a", "method b"] || !missing.is_empty() {
                    failures.push(format!(
                        "{name}, `{}` before the closer of the method at {}: Foo holds {class_members:?}, \
                         lost {missing:?}",
                        statement.trim_end(),
                        method.span.start
                    ));
                }
            }
        }
    }
    assert!(cases > 400, "only {cases} texts");
    assert!(
        failures.is_empty(),
        "{} of {cases} texts fail:\n{}",
        failures.len(),
        failures.join("\n")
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

/// Every damage `damage_of` makes to every method of `modules`, held to
/// decision 16's properties and to the members it leaves alone.
fn damage_keeps_every_other_member(modules: Vec<(String, String)>) {
    let mut cases = 0;
    let mut failures = Vec::new();
    for (name, source) in modules {
        assert!(well_formed(&source), "{name} is no well-formed module");
        let module = ns_syntax::parse_for_editor(&source).module;
        let members = placed_members(&module);
        let tokens = ns_syntax::lex(&source).unwrap_or_else(|_| panic!("{name} lexes"));
        for mut method in methods_of(&module) {
            if !method.in_root {
                method.after = members
                    .iter()
                    .filter(|(_, _, span)| span.start >= method.span.end)
                    .map(|(_, _, span)| *span)
                    .collect();
            }
            for damaged in damage_of(&source, &tokens, &method) {
                cases += 1;
                if let Some(failure) = check_damage(&damaged, &members) {
                    failures.push(format!(
                        "{name}, the method at {}, {}: {failure}\n{}",
                        method.span.start, damaged.damage, damaged.text
                    ));
                }
            }
        }
        for damaged in class_damage_of(&source, &tokens, &module) {
            cases += 1;
            if let Some(failure) = check_damage(&damaged, &members) {
                failures.push(format!(
                    "{name}, {}: {failure}\n{}",
                    damaged.damage, damaged.text
                ));
            }
        }
    }
    assert!(cases > 1000, "only {cases} damaged texts");
    assert!(
        failures.is_empty(),
        "{} of {cases} damaged texts fail:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// The damaged texts of `method` in `source`: each with what it does and
/// the spans of the members it may take as its own. Left out, or a member
/// exempted, only where the text holds both readings and only the layout
/// tells them apart:
///
/// - An opening bracket taken away in a nested class: the closer that
///   closed its group closes the method there, and the method's own
///   closer then closes the side early or is the side's own, so the
///   members after the method are the side's or the enclosing side's,
///   kept in either. In the top-level class nothing may stand after the
///   class, so the members are its own, in their place.
/// - The body left open -- a closer taken away, the body cut off, or its
///   own closer taken away -- in the last member of a nested class's
///   instance side with no class side after it: the body then ends at the
///   side's closer, and the members after the class are the side's or the
///   enclosing side's, the side's missing closer anywhere up to the end of
///   the text. In the last method of a nested class's class side, the
///   methods right after the class are exempt for the same reason, but a
///   nested class or a lazy slot after them is the enclosing side's, since
///   a class side holds methods only -- unless none follows and the
///   enclosing side is itself nested, which leaves the closers to the end
///   of the text to decide. In the last member of the top-level class's
///   sides nothing follows.
/// - In an object literal, whose class body is a side of its own: a cut,
///   after which the literal and the method's side both could hold what
///   follows, and a closer taken away in the literal's header, in the last
///   member of a side of it or of the side's own -- an instance side's
///   with no class side after it --, which leaves the literal's side open
///   over what follows.
/// - The member after the method where the method's unended text reads it
///   as its own (`NextMember::joins`).
fn damage_of(source: &str, tokens: &[ns_syntax::Token], method: &DamagedMethod) -> Vec<Damaged> {
    use ns_syntax::TokenKind;
    let (open, close) = (method.open, method.close);
    let inside: Vec<_> = tokens
        .iter()
        .filter(|token| token.span.start >= open.end && token.span.end <= close.start)
        .collect();
    let literals = object_literals(source, tokens, open.end, close.start);
    let in_literal = |offset: u32| {
        literals
            .iter()
            .any(|literal| literal.start <= offset && offset < literal.end)
    };
    let left_open_in_literal = |offset: u32| {
        literals.iter().any(|literal| {
            literal
                .open_ranges
                .iter()
                .any(|(start, end)| *start <= offset && offset < *end)
        })
    };
    // The members a body left open may take: `None` where the damage is
    // left out.
    let left_open: Option<Vec<ns_syntax::Span>> = if !method.last || method.in_root {
        Some(Vec::new())
    } else {
        match &method.side {
            Side::Instance { class_side_after } => class_side_after.then(Vec::new),
            Side::Class {
                after_class,
                enclosing_is_root,
            } => {
                let methods: Vec<_> = after_class
                    .iter()
                    .take_while(|member| member.method)
                    .map(|member| member.span)
                    .collect();
                (methods.len() < after_class.len() || *enclosing_is_root).then_some(methods)
            }
        }
    };
    let opening = |kind: TokenKind| match kind {
        TokenKind::LeftBrace => true,
        TokenKind::LeftParenthesis | TokenKind::LeftBracket => method.newspeak3,
        _ => false,
    };
    let closing = |kind: TokenKind| match kind {
        TokenKind::RightBrace => true,
        TokenKind::RightParenthesis | TokenKind::RightBracket => method.newspeak3,
        _ => false,
    };
    let mut damaged = Vec::new();
    for (index, token) in inside.iter().enumerate() {
        let before = index.checked_sub(1).map(|before| inside[before]);
        let taken_away = if opening(token.kind) {
            Some((Vec::new(), method.after.clone(), Brackets::SurplusCloser))
        } else if closing(token.kind) {
            if left_open_in_literal(token.span.start) {
                None
            } else {
                left_open
                    .clone()
                    .map(|exempt| (exempt, Vec::new(), Brackets::LeftOpen))
            }
        } else {
            Some((Vec::new(), Vec::new(), Brackets::Balanced))
        };
        if let Some((exempt, movable, brackets)) = taken_away {
            let ends_on = if index + 1 == inside.len() {
                before
            } else {
                inside.last().copied()
            };
            damaged.push((
                format!("without the token at {}", token.span.start),
                replaced(source, token.span.start, token.span.end, " "),
                method.span.end,
                exempt,
                movable,
                ends_on,
                brackets,
            ));
        }
        if let Some(exempt) = left_open.clone()
            && !in_literal(token.span.start)
        {
            damaged.push((
                format!("cut off at {}", token.span.start),
                replaced(source, token.span.start, close.end, ""),
                token.span.start,
                exempt,
                Vec::new(),
                before,
                Brackets::LeftOpen,
            ));
        }
    }
    // A return type left open, its bracket a body's in NewspeakNext:
    // the group it opens holds what follows by the brackets' count.
    if let Some(exempt) = left_open.clone() {
        let type_left_open = if method.newspeak3 {
            "<[:Integer | Integer "
        } else {
            "<{:Integer | Integer "
        };
        damaged.push((
            format!("with a type left open at {}", open.start),
            replaced(source, open.start, open.start, type_left_open),
            method.span.end + u32::try_from(type_left_open.len()).expect("a short type"),
            exempt,
            Vec::new(),
            None,
            Brackets::LeftOpen,
        ));
    }
    if let Some(exempt) = left_open {
        damaged.push((
            "without its closer".to_string(),
            replaced(source, close.start, close.end, " "),
            method.span.end,
            exempt,
            Vec::new(),
            inside.last().copied(),
            Brackets::LeftOpen,
        ));
    }
    damaged
        .into_iter()
        .map(
            |(damage, text, damaged_end, mut exempt, movable, ends_on, brackets)| {
                let last = ends_on.map(|token| text_of(source, *token));
                let mut joined = None;
                if let Some(next) = &method.next
                    && next.joins(last)
                {
                    exempt.push(next.span);
                    joined = last.map(|selector| format!("method {selector}"));
                }
                Damaged {
                    damage,
                    brackets,
                    text,
                    damaged: method.span,
                    damaged_end,
                    exempt,
                    movable,
                    joined,
                }
            },
        )
        .collect()
}

/// What a damage does to the text's brackets, which decides where its
/// other reading puts a member (`may_move`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Brackets {
    /// A closer made surplus -- an opening bracket taken away or a stray
    /// closer added.
    SurplusCloser,
    /// A group left open -- a closer taken away or the text cut off.
    LeftOpen,
    /// Neither.
    Balanced,
}

/// A damaged text and what `check_damage` holds it to.
struct Damaged {
    /// What the damage did.
    damage: String,
    /// What it did to the brackets.
    brackets: Brackets,
    text: String,
    /// What the damage touched in the original: a member inside it is
    /// none the text must keep.
    damaged: ns_syntax::Span,
    /// Where the damaged part ends in `text`: a member that starts in it
    /// is that part's own text read as one, never one invented elsewhere.
    damaged_end: u32,
    /// The members the text may read as another side's or as its own
    /// text, each named where `damage_of` makes it.
    exempt: Vec<ns_syntax::Span>,
    /// The members the text keeps, of their kind and name, in a place the
    /// damage leaves open.
    movable: Vec<ns_syntax::Span>,
    /// A member the text may hold that the original does not: the method
    /// an unended statement's last selector makes of the member after it
    /// (`NextMember::joins`).
    joined: Option<String>,
}

/// The damage to a class rather than to one method, which
/// `damage_of` makes: each class's header's closer taken away, each class
/// side's closer taken away, the header's closers of each two nested
/// classes of one side taken away together, and the `.` after each header
/// slot's initializer taken away. A class side's closer taken away leaves
/// it open over what follows, as a body left open in its last method does
/// (`damage_of`): the methods right after a nested class are exempt, and
/// the damage is left out where only methods follow and the side around
/// the class is itself nested. A slot's `.` taken away can leave a text
/// whose slot's initializer derives over the next slot, which then has
/// two readings (`check_damage`).
fn class_damage_of(source: &str, tokens: &[ns_syntax::Token], module: &Module) -> Vec<Damaged> {
    /// A class `class_damage_of` damages.
    struct Damageable {
        /// Its header's opening bracket.
        header: Option<ns_syntax::Span>,
        class_side_open: Option<ns_syntax::Span>,
        class_side_close: Option<ns_syntax::Span>,
        /// The `.` after each header slot's initializer.
        slot_dots: Vec<ns_syntax::Span>,
        /// The members after it in the side around it, and whether that
        /// side is the top-level class's; `None` for the top-level class.
        after_class: Option<(Vec<NextMember>, bool)>,
        /// The side around it, by its index among the sides walked.
        side: Option<usize>,
    }
    fn walk(
        class: &ns_syntax::ast::ClassDeclaration,
        after_class: Option<(Vec<NextMember>, bool)>,
        side: Option<usize>,
        sides: &mut usize,
        tokens: &[ns_syntax::Token],
        found: &mut Vec<Damageable>,
    ) {
        let slot_dots = class
            .instance_side
            .header_slots
            .iter()
            .filter(|slot| slot.initializer.is_some())
            .filter_map(|slot| {
                tokens
                    .iter()
                    .find(|token| {
                        token.kind == ns_syntax::TokenKind::Dot && token.span.end == slot.span.end
                    })
                    .map(|token| token.span)
            })
            .collect();
        let in_root = after_class.is_none();
        found.push(Damageable {
            header: class
                .instance_side
                .delimiters
                .map(|delimiters| delimiters.open),
            class_side_open: class
                .class_side
                .as_ref()
                .and_then(|body| body.delimiters)
                .map(|delimiters| delimiters.open),
            class_side_close: class
                .class_side
                .as_ref()
                .and_then(|body| body.delimiters)
                .and_then(|delimiters| delimiters.close),
            slot_dots,
            after_class,
            side,
        });
        let own = *sides;
        *sides += 1;
        for (index, member) in class.instance_side.members.iter().enumerate() {
            if let ns_syntax::ast::Member::Class(nested) = member {
                let after = class.instance_side.members[index + 1..]
                    .iter()
                    .map(next_member_of)
                    .collect();
                walk(
                    nested,
                    Some((after, in_root)),
                    Some(own),
                    sides,
                    tokens,
                    found,
                );
            }
        }
    }
    // The closer of the group whose opening bracket is at `open`.
    let closer = |open: ns_syntax::Span| {
        let first = tokens.iter().position(|token| token.span == open)?;
        let opening = tokens[first].kind;
        let mut depth = 0usize;
        for token in &tokens[first..] {
            if token.kind == opening {
                depth += 1;
            } else if Some(token.kind) == closer_of(opening) {
                depth -= 1;
                if depth == 0 {
                    return Some(token.span);
                }
            }
        }
        None
    };
    let mut classes = Vec::new();
    walk(&module.root_class, None, None, &mut 0, tokens, &mut classes);
    let damaged_at = |damage: String,
                      brackets: Brackets,
                      spans: &[ns_syntax::Span],
                      exempt: Vec<ns_syntax::Span>| {
        let mut text = source.to_string();
        for span in spans {
            text = replaced(&text, span.start, span.end, " ");
        }
        Damaged {
            damage,
            brackets,
            text,
            damaged: spans[0],
            damaged_end: spans[0].end,
            exempt,
            movable: Vec::new(),
            joined: None,
        }
    };
    // The text with `replacement` in the place of `span`: what the damage
    // adds is no member.
    let damaged_with =
        |damage: String, brackets: Brackets, span: ns_syntax::Span, replacement: &str| Damaged {
            damage,
            brackets,
            text: replaced(source, span.start, span.end, replacement),
            damaged: span,
            damaged_end: span.start
                + u32::try_from(replacement.len()).expect("a short replacement"),
            exempt: Vec::new(),
            movable: Vec::new(),
            joined: None,
        };
    let newspeak3 = !source.starts_with("NewspeakNext");
    let mut damaged = Vec::new();
    let headers: Vec<_> = classes
        .iter()
        .map(|class| class.header.and_then(closer))
        .collect();
    for (class, header) in classes.iter().zip(&headers) {
        if let Some(header) = header {
            damaged.push(damaged_at(
                format!("without the header's closer at {}", header.start),
                Brackets::LeftOpen,
                &[*header],
                Vec::new(),
            ));
            // An unfinished last expression, and one that leaves a
            // bracket open as well.
            // The last two each a group of the side's bracket that holds
            // a bracket left open before anything else.
            let open_brackets = if newspeak3 {
                [
                    " (x + ",
                    " x do: [ :a | a ",
                    " x at: {1. 2 ",
                    " (x do: [ :a | a ",
                    " (x at: {1. 2 ",
                ]
            } else {
                [
                    " (x + ",
                    " x at: [1. 2 ",
                    " x do: { :a | a ",
                    " x do: { (a ",
                    " x do: { y at: [1 ",
                ]
            };
            for unfinished in [" x + ", " x at: "].into_iter().chain(open_brackets) {
                damaged.push(damaged_with(
                    format!(
                        "without the header's closer at {}, ending in `{}`",
                        header.start,
                        unfinished.trim()
                    ),
                    Brackets::LeftOpen,
                    *header,
                    unfinished,
                ));
            }
        }
        if let Some(open) = class.class_side_open {
            let stray = if newspeak3 { ") " } else { "} " };
            damaged.push(damaged_with(
                format!(
                    "a stray closer before the class side's opener at {}",
                    open.start
                ),
                Brackets::SurplusCloser,
                ns_syntax::Span::new(open.start, open.start),
                stray,
            ));
        }
        if let Some(close) = class.class_side_close {
            let exempt = match &class.after_class {
                None => Some(Vec::new()),
                Some((after, enclosing_is_root)) => {
                    let methods: Vec<_> = after
                        .iter()
                        .take_while(|member| member.method)
                        .map(|member| member.span)
                        .collect();
                    (methods.len() < after.len() || *enclosing_is_root).then_some(methods)
                }
            };
            if let Some(exempt) = exempt {
                damaged.push(damaged_at(
                    format!("without the class side's closer at {}", close.start),
                    Brackets::LeftOpen,
                    &[close],
                    exempt,
                ));
            }
        }
        for dot in &class.slot_dots {
            damaged.push(damaged_at(
                format!("without the slot's `.` at {}", dot.start),
                Brackets::Balanced,
                &[*dot],
                Vec::new(),
            ));
        }
    }
    for (first, (first_class, first_header)) in classes.iter().zip(&headers).enumerate() {
        for (second_class, second_header) in classes.iter().zip(&headers).skip(first + 1) {
            if let (Some(side), Some(one), Some(other)) =
                (first_class.side, first_header, second_header)
                && second_class.side == Some(side)
            {
                damaged.push(damaged_at(
                    format!(
                        "without the header's closers at {} and {}",
                        one.start, other.start
                    ),
                    Brackets::LeftOpen,
                    &[*one, *other],
                    Vec::new(),
                ));
            }
        }
    }
    damaged.extend(damaged_class_after_method_of(source, tokens, module));
    damaged.extend(statement_before_group_of(source, module));
    damaged.extend(types_left_open_of(source, module));
    damaged.extend(type_arguments_left_open_of(source, module));
    damaged.extend(side_level_damage_of(source, tokens, module));
    damaged.extend(block_types_closed_early_of(source, tokens, module));
    damaged
}

/// Every side's methods each given a return type left open before its
/// body, `<{:Integer | Integer` -- `<[:Integer | Integer` before its `=`
/// in Newspeak3 --, all together: each method's type ends at its body, which holds what
/// no type holds, so every member keeps its place and its name.
/// Two types in one code body, each without its type arguments' `]`, put
/// first in each method's body: a temporary's and a block or closure
/// parameter's. Each type ends at its own `>`, so the method and every
/// member after it stand where they did.
fn type_arguments_left_open_of(source: &str, module: &Module) -> Vec<Damaged> {
    let newspeak3 = !source.starts_with("NewspeakNext");
    let statement = if newspeak3 {
        " | u <List[Integer> | [:e <List[Integer> | e ]. "
    } else {
        " | u <List[Integer> | {:e <List[Integer> | e }. "
    };
    let mut damaged = Vec::new();
    for method in methods_of(module) {
        if source[method.open.end as usize..method.close.start as usize]
            .trim_start()
            .starts_with('|')
        {
            continue;
        }
        let offset = method.open.end;
        damaged.push(Damaged {
            damage: format!(
                "two types without their `]` put first in the method at {}",
                method.span.start
            ),
            brackets: Brackets::Balanced,
            text: replaced(source, offset, offset, statement),
            damaged: ns_syntax::Span::new(offset, offset),
            // No member may begin in what the damage adds.
            damaged_end: offset,
            exempt: Vec::new(),
            movable: Vec::new(),
            joined: None,
        });
    }
    damaged
}

fn types_left_open_of(source: &str, module: &Module) -> Vec<Damaged> {
    let newspeak3 = !source.starts_with("NewspeakNext");
    let type_left_open = if newspeak3 {
        "<[:Integer | Integer "
    } else {
        "<{:Integer | Integer "
    };
    let mut sides: std::collections::BTreeMap<String, Vec<DamagedMethod>> =
        std::collections::BTreeMap::new();
    for method in methods_of(module) {
        // A head whose type stands right before its body takes no second.
        if source[method.span.start as usize..method.open.start as usize]
            .trim_end()
            .trim_end_matches('=')
            .trim_end()
            .ends_with('>')
        {
            continue;
        }
        let place = placed_members(module)
            .into_iter()
            .find(|(_, _, span)| *span == method.span)
            .map(|(place, _, _)| place)
            .unwrap_or_default();
        sides.entry(place).or_default().push(method);
    }
    let mut damaged = Vec::new();
    for (place, methods) in sides {
        if methods.len() < 2 {
            continue;
        }
        let mut text = source.to_string();
        for method in methods.iter().rev() {
            // Before the body in NewspeakNext, before its `=` in Newspeak3.
            let offset = if newspeak3 {
                source[..method.open.start as usize]
                    .rfind('=')
                    .map_or(method.open.start, |equals| {
                        u32::try_from(equals).expect("a short source")
                    })
            } else {
                method.open.start
            };
            text = replaced(&text, offset, offset, type_left_open);
        }
        let first = methods[0].span.start;
        damaged.push(Damaged {
            damage: format!("every method of {place} with a type left open"),
            brackets: Brackets::LeftOpen,
            text,
            damaged: ns_syntax::Span::new(first, first),
            damaged_end: first,
            exempt: Vec::new(),
            movable: Vec::new(),
            joined: None,
        });
    }
    damaged
}

/// Every NewspeakNext method of a nested class whose type holds a block
/// type parameter, `<{:{:Integer | Integer} …`, given a `}` after the
/// type's first `{:` -- which closes that group early, so that the
/// type's own groups after it are followed by its ` :{` -- together with
/// the class's header's closer taken away: a closer of a group the type
/// holds is the type's, never a side's before a class side, so every
/// member but the method keeps its place.
fn block_types_closed_early_of(
    source: &str,
    tokens: &[ns_syntax::Token],
    module: &Module,
) -> Vec<Damaged> {
    fn nested(
        class: &ns_syntax::ast::ClassDeclaration,
        tokens: &[ns_syntax::Token],
        found: &mut Vec<(ns_syntax::Span, ns_syntax::Span)>,
    ) {
        let sides = std::iter::once(&class.instance_side).chain(class.class_side.iter());
        for side in sides {
            for member in &side.members {
                if let ns_syntax::ast::Member::Class(inner) = member {
                    let close = inner
                        .instance_side
                        .delimiters
                        .and_then(|header| group_closer(tokens, header.open));
                    if let Some(close) = close {
                        found.push((inner.span, close));
                    }
                    nested(inner, tokens, found);
                }
            }
        }
    }
    if !source.starts_with("NewspeakNext") {
        return Vec::new();
    }
    let mut classes = Vec::new();
    nested(&module.root_class, tokens, &mut classes);
    let mut damaged = Vec::new();
    for method in methods_of(module) {
        let text = &source[method.span.start as usize..method.open.start as usize];
        let Some(type_start) = text.find("<{:{") else {
            continue;
        };
        let inserted = method.span.start + u32::try_from(type_start + 3).expect("a short head");

        let Some(header) = classes
            .iter()
            .filter(|(span, _)| span.start < method.span.start && method.span.end <= span.end)
            .max_by_key(|(span, _)| span.start)
            .map(|(_, header)| *header)
        else {
            continue;
        };
        let text = replaced(
            &replaced(source, inserted, inserted, "} "),
            header.start,
            header.end,
            " ",
        );
        damaged.push(Damaged {
            damage: format!(
                "the header's closer at {} taken away and a `}}` put into the type at {}",
                header.start, inserted
            ),
            brackets: Brackets::LeftOpen,
            text,
            damaged: method.span,
            damaged_end: method.span.end + 2,
            exempt: Vec::new(),
            movable: Vec::new(),
            joined: None,
        });
    }
    damaged
}

/// Every nested class with its `class` word taken away, and with its name
/// taken away, and every member of every side with a group holding a
/// method put before it -- `( zz = ( 1 ) )`, in each bracket -- each
/// damage alone. Between the members of a side no statement
/// stands: the class's members are kept, one class out where its word or
/// name is lost, its header free, and a stray group's member is a member
/// of the side, its closer surplus, so the members after it are kept, in
/// their place or one class out. A class is left out whose class side would be read as
/// the side around it's, whose clauses read as a method's head without
/// its word, or whose name is a word the grammar reads otherwise, and a
/// module nesting classes past the depth a small text needs.
fn side_level_damage_of(
    source: &str,
    tokens: &[ns_syntax::Token],
    module: &Module,
) -> Vec<Damaged> {
    fn nested(
        class: &ns_syntax::ast::ClassDeclaration,
        found: &mut Vec<ns_syntax::ast::ClassDeclaration>,
    ) {
        let sides = std::iter::once(&class.instance_side).chain(class.class_side.iter());
        for side in sides {
            for member in &side.members {
                if let ns_syntax::ast::Member::Class(inner) = member {
                    found.push((**inner).clone());
                    nested(inner, found);
                }
            }
        }
    }
    let newspeak3 = !source.starts_with("NewspeakNext");
    let members = placed_members(module);
    // A nest past the depth a small text needs moves past the depth guard.
    if members
        .iter()
        .any(|(place, _, _)| place.matches('/').count() > 8)
    {
        return Vec::new();
    }
    let mut classes = Vec::new();
    nested(&module.root_class, &mut classes);
    let mut damaged = Vec::new();
    let contextual = [
        "public",
        "protected",
        "private",
        "lazy",
        "class",
        "object",
        "extends",
        "with",
        "satisfies",
    ];
    for class in &classes {
        if class.class_side.is_some()
            || class.superclass.is_some()
            || !class.mixin_applications.is_empty()
            || contextual.contains(&class.name.name.as_str())
        {
            continue;
        }
        let Some(instance_open) = class
            .instance_side
            .members_delimiters
            .map(|delimiters| delimiters.open)
        else {
            continue;
        };
        let Some(word) = tokens
            .iter()
            .find(|token| {
                class.span.start <= token.span.start
                    && &source[token.span.start as usize..token.span.end as usize] == "class"
            })
            .map(|token| token.span)
        else {
            continue;
        };
        let instance_close = class
            .instance_side
            .members_delimiters
            .and_then(|delimiters| delimiters.close)
            .map_or(class.span.end, |close| close.end);
        // The members of its instance side move out with it; its header's
        // slots and its class side are text the damage reads otherwise.
        let movable: Vec<ns_syntax::Span> = members
            .iter()
            .filter(|(_, _, span)| instance_open.end <= span.start && span.end <= instance_close)
            .map(|(_, _, span)| *span)
            .collect();
        let exempt: Vec<ns_syntax::Span> = members
            .iter()
            .filter(|(_, _, span)| {
                (class.span.start <= span.start && span.end <= class.span.end)
                    && !movable.contains(span)
            })
            .map(|(_, _, span)| *span)
            .collect();
        // Without its name, a class beside a method `class` reads as a
        // second one.
        let beside_class_method = members
            .iter()
            .any(|(_, member, _)| member == "method class");
        for (what, cut) in [("word", word), ("name", class.name.span)] {
            // Without its name, a class whose next word is contextual
            // takes that word for its name.
            let next_word = source[class.name.span.end as usize..]
                .split_whitespace()
                .next()
                .unwrap_or_default();
            if what == "name" && (beside_class_method || contextual.contains(&next_word)) {
                continue;
            }
            let text = replaced(source, cut.start, cut.end, "");
            damaged.push(Damaged {
                damage: format!("the class at {} without its {what}", class.span.start),
                brackets: Brackets::SurplusCloser,
                text,
                damaged: ns_syntax::Span::new(word.start, cut.end),
                damaged_end: instance_open.start - (cut.end - cut.start),
                exempt: exempt.clone(),
                movable: movable.clone(),
                joined: None,
            });
        }
    }
    let groups: &[&str] = if newspeak3 {
        &["( zz = ( 1 ) ) ", "[ zz = ( 1 ) ] ", "{ zz = ( 1 ) } "]
    } else {
        &["( zz { 1 } ) ", "[ zz { 1 } ] ", "{ zz { 1 } } "]
    };
    for (place, member, span) in &members {
        if place.ends_with(" header") || member.starts_with("slot ") {
            continue;
        }
        // Before the member's access modifier, which its span leaves out.
        let head = source[..span.start as usize].trim_end();
        let start = ["public", "protected", "private"]
            .iter()
            .find(|word| head.ends_with(*word))
            .map_or(span.start, |word| {
                u32::try_from(head.len() - word.len()).expect("a short source")
            });
        // The group's member stands, a side's member, and its closer is
        // then surplus: every member after it in a nested class is read
        // one class out, as after any surplus closer, and the top-level
        // class's may stand on its class side, which the members after its
        // class side join. A class side's member read one class out stands
        // on the side around its class, the instance side: free.
        let (after_class_side, after): (Vec<_>, Vec<_>) = members
            .iter()
            .filter(|(_, _, other)| start <= other.start)
            .partition(|(other_place, _, _)| {
                other_place.ends_with(" class") || other_place.matches('/').count() < 2
            });
        let after: Vec<ns_syntax::Span> = after.iter().map(|(_, _, other)| *other).collect();
        let after_class_side: Vec<ns_syntax::Span> = after_class_side
            .iter()
            .map(|(_, _, other)| *other)
            .collect();
        // The damage stands just before the member, outside it.
        let before = start.saturating_sub(1);
        for group in groups {
            let text = replaced(source, start, start, group);
            let length = u32::try_from(group.len()).expect("a short group");
            damaged.push(Damaged {
                damage: format!(
                    "the group `{}` put before the member at {start}",
                    group.trim_end()
                ),
                brackets: Brackets::SurplusCloser,
                text,
                damaged: ns_syntax::Span::new(before, before),
                damaged_end: start + length,
                exempt: after_class_side.clone(),
                movable: after.clone(),
                joined: None,
            });
        }
    }
    damaged
}

/// A damage to a class: what it does, its replacements -- each a range
/// and its new text -- and the members it leaves free.
type ClassDamage = (String, Vec<(u32, u32, String)>, Vec<ns_syntax::Span>);

/// Every nested class right after a method of its side, damaged together
/// with that method: the method's body left open -- its closer taken away,
/// or replaced by an unended statement, `x at:` or `x +` -- and the class's
/// instance side damaged as well -- its first member's head (the `=` taken
/// away in Newspeak3, an `=` put before the body in NewspeakNext) or body
/// (`x +` put first), or the instance side emptied --, each with the
/// class's header empty as it is and holding an expression, `self init`,
/// where it is empty. A statement reads none of these classes' text as
/// far as the class does, so the class stands, and every member but the
/// two damaged ones, and an emptied side's, keeps its place.
fn damaged_class_after_method_of(
    source: &str,
    tokens: &[ns_syntax::Token],
    module: &Module,
) -> Vec<Damaged> {
    use ns_syntax::ast::Member;
    fn walk<'module>(
        class: &'module ns_syntax::ast::ClassDeclaration,
        found: &mut Vec<(
            &'module ns_syntax::ast::MethodDeclaration,
            &'module ns_syntax::ast::ClassDeclaration,
        )>,
    ) {
        let sides = std::iter::once(&class.instance_side).chain(class.class_side.iter());
        for side in sides {
            for pair in side.members.windows(2) {
                if let [Member::Method(method), Member::Class(nested)] = pair {
                    found.push((method, nested));
                }
            }
            for member in &side.members {
                if let Member::Class(nested) = member {
                    walk(nested, found);
                }
            }
        }
    }
    let newspeak3 = !source.starts_with("NewspeakNext");
    let mut pairs = Vec::new();
    walk(&module.root_class, &mut pairs);
    let mut damaged = Vec::new();
    for (method, class) in pairs {
        let Some(close) = method
            .body_delimiters
            .and_then(|delimiters| delimiters.close)
        else {
            continue;
        };
        let side = &class.instance_side;
        // The class's own damages, each a list of replacements and the
        // members they leave free.
        let mut class_damages: Vec<ClassDamage> = Vec::new();
        if let Some(Member::Method(first)) = side.members.first()
            && let Some(body) = first.body_delimiters
        {
            let head = if newspeak3 {
                tokens
                    .iter()
                    .rev()
                    .find(|token| token.span.end <= body.open.start)
                    .filter(|token| token.kind == ns_syntax::TokenKind::Equals)
                    .map(|token| (token.span.start, token.span.end, " ".to_string()))
            } else {
                Some((body.open.start, body.open.start, "= ".to_string()))
            };
            if let Some(head) = head {
                class_damages.push((
                    "its first head damaged".to_string(),
                    vec![head],
                    vec![first.span],
                ));
            }
            class_damages.push((
                "its first body damaged".to_string(),
                vec![(body.open.end, body.open.end, " x + ".to_string())],
                vec![first.span],
            ));
        }
        if let (Some(first), Some(last)) = (side.members.first(), side.members.last()) {
            let span_of = |member: &Member| match member {
                Member::Method(method) => method.span,
                Member::Class(nested) => nested.span,
                Member::LazySlot(slot) => slot.span,
            };
            let (start, end) = (span_of(first).start, span_of(last).end);
            class_damages.push((
                "its instance side emptied".to_string(),
                vec![(start, end, " ".to_string())],
                placed_members(module)
                    .into_iter()
                    .map(|(_, _, span)| span)
                    .filter(|span| start <= span.start && span.end <= end)
                    .collect(),
            ));
        }
        // An empty header, given an expression as well.
        let header_expression = side
            .delimiters
            .filter(|header| {
                tokens
                    .iter()
                    .position(|token| token.span == header.open)
                    .is_some_and(|index| {
                        Some(tokens[index + 1].span) == group_closer(tokens, header.open)
                    })
            })
            .map(|header| (header.open.end, header.open.end, " self init ".to_string()));
        let method_damages = [
            ("without its closer", " "),
            ("ending in `x at:`", " x at: "),
            ("ending in `x +`", " x + "),
        ];
        for (method_damage, replacement) in method_damages {
            for (class_damage, replacements, free) in &class_damages {
                for header in [None, header_expression.clone()] {
                    let mut edits = replacements.clone();
                    edits.push((close.start, close.end, replacement.to_string()));
                    edits.extend(header.clone());
                    edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
                    let mut text = source.to_string();
                    for (start, end, with) in &edits {
                        text = replaced(&text, *start, *end, with);
                    }
                    damaged.push(Damaged {
                        damage: format!(
                            "the method at {} {method_damage} before the class at {}, {class_damage}{}",
                            method.span.start,
                            class.span.start,
                            if header.is_some() { ", its header an expression" } else { "" }
                        ),
                        brackets: Brackets::LeftOpen,
                        text,
                        damaged: method.span,
                        damaged_end: method.span.end
                            + u32::try_from(replacement.len()).expect("a short replacement")
                            - (close.end - close.start),
                        exempt: free.clone(),
                        movable: Vec::new(),
                        joined: None,
                    });
                }
            }
        }
    }
    damaged
}

/// Every method whose body begins with a statement, given a statement
/// before it that lost its `.` before a parenthesized group a class's
/// instance side could be: `self class name = (self other) (a = (1))
/// printString.` -- in NewspeakNext with closures, `self class name {
/// self other } { method a { 1 } } printString.`. The brace count closes the
/// method after it, so the statement stands and no class `name` is
/// invented; the method itself is free.
fn statement_before_group_of(source: &str, module: &Module) -> Vec<Damaged> {
    let newspeak3 = !source.starts_with("NewspeakNext");
    let statements: &[&str] = if newspeak3 {
        &[
            " self class name = (self other) (a = (1)) printString. ",
            " self class name = (self other) (count = (items size)) ifTrue: [ ^1 ]. ",
            " self class name = (self other) (a = (1 + )) printString. ",
        ]
    } else {
        &[
            " self class name { self other } { method a { 1 } } printString. ",
            " self class name { self other } (count = (items size)) printString. ",
        ]
    };
    let mut damaged = Vec::new();
    for method in methods_of(module) {
        let first = &source[method.open.end as usize..method.close.start as usize];
        if first.trim_start().starts_with('|') || first.trim().is_empty() {
            continue;
        }
        for statement in statements {
            damaged.push(Damaged {
                damage: format!(
                    "a statement that lost its `.` put first in the method at {}: `{}`",
                    method.span.start,
                    statement.trim()
                ),
                brackets: Brackets::Balanced,
                text: replaced(source, method.open.end, method.open.end, statement),
                damaged: method.span,
                // No member may begin in what the damage adds.
                damaged_end: method.span.start,
                exempt: Vec::new(),
                movable: Vec::new(),
                joined: None,
            });
        }
    }
    damaged
}

/// The closer of the group whose opening bracket is at `open`, by the
/// brackets' count. A class's `delimiters` span its header's opening
/// bracket and its instance side's closer.
fn group_closer(tokens: &[ns_syntax::Token], open: ns_syntax::Span) -> Option<ns_syntax::Span> {
    let first = tokens.iter().position(|token| token.span == open)?;
    let mut depth = 0_usize;
    tokens[first..].iter().find_map(|token| {
        if closer_of(token.kind).is_some() {
            depth += 1;
        } else if matches!(
            token.kind,
            ns_syntax::TokenKind::RightBrace
                | ns_syntax::TokenKind::RightParenthesis
                | ns_syntax::TokenKind::RightBracket
        ) {
            depth -= 1;
            if depth == 0 {
                return Some(token.span);
            }
        }
        None
    })
}

/// The bracket that closes a group `kind` opens, if it opens one.
fn closer_of(kind: ns_syntax::TokenKind) -> Option<ns_syntax::TokenKind> {
    use ns_syntax::TokenKind;
    match kind {
        TokenKind::LeftParenthesis => Some(TokenKind::RightParenthesis),
        TokenKind::LeftBracket => Some(TokenKind::RightBracket),
        TokenKind::LeftBrace => Some(TokenKind::RightBrace),
        _ => None,
    }
}

/// `source` with the bytes from `start` to `end` replaced by `with`.
fn replaced(source: &str, start: u32, end: u32, with: &str) -> String {
    let (start, end) = (start as usize, end as usize);
    format!("{}{with}{}", &source[..start], &source[end..])
}

/// What fails decision 16's properties, a member the damage left alone
/// lost or found in another place -- another class, another side, or as
/// another kind of member -- or a member the original does not have, for
/// the damaged text `damaged`. `members` are the original's
/// (`placed_members`). A member inside the damaged part is none the text
/// must keep; one the text has that starts in the damaged part is that
/// part's text read as one; and the members `damaged.exempt` names, with
/// the damaged member itself, may stand anywhere.
fn check_damage(
    damaged: &Damaged,
    members: &[(String, String, ns_syntax::Span)],
) -> Option<String> {
    let text = &damaged.text;
    let editor = ns_syntax::parse_for_editor(text);
    match ns_syntax::parse(text) {
        Ok(module) => {
            if !editor.diagnostics.is_empty() {
                return Some("an accepted text has editor errors".to_string());
            }
            if editor.module != module {
                return Some("an accepted text has another editor tree".to_string());
            }
        }
        Err(_) if editor.diagnostics.is_empty() => {
            return Some("a refused text has no editor error".to_string());
        }
        Err(_) => {}
    }
    let inside = |span: &ns_syntax::Span| {
        damaged.damaged.start <= span.start && span.end <= damaged.damaged.end
    };
    let mut recovered: Vec<Option<(String, String, ns_syntax::Span)>> =
        placed_members(&editor.module)
            .into_iter()
            .map(Some)
            .collect();
    let mut take = |place: &str, member: &str| {
        recovered
            .iter_mut()
            .find(|found| {
                found
                    .as_ref()
                    .is_some_and(|(other_place, other, _)| other_place == place && other == member)
            })
            .map(Option::take)
            .is_some()
    };
    let free = |span: &ns_syntax::Span| {
        inside(span) || damaged.exempt.contains(span) || damaged.movable.contains(span)
    };
    // The innermost class the damage stands in, by its path.
    let damaged_class = members
        .iter()
        .filter(|(_, member, span)| {
            member.starts_with("class ")
                && span.start <= damaged.damaged.start
                && damaged.damaged.start < span.end
        })
        .filter_map(|(place, member, _)| {
            let (path, _) = place.rsplit_once(' ')?;
            Some(format!("{path}/{}", &member["class ".len()..]))
        })
        .max_by_key(String::len)
        .or_else(|| {
            let (path, _) = members.first()?.0.rsplit_once(' ')?;
            Some(format!("/{}", path.split('/').nth(1)?))
        })
        .unwrap_or_default();
    // A slot's `.` taken away can leave slots with two readings:
    // `| x = 3 y = 4. |` is the slots `x = 3` and `y = 4` with a `.` lost,
    // or the one slot `x = (3 y) = 4`, and `side = length public scale =
    // (1 + 1).` the slot `side = length` before `public scale`, or one
    // initializer sending `public` and `scale` to `length`. Both derive,
    // `parse` reads the second, and the editor reads what `parse` does
    // (decision 16): a slot inside the initializer of a slot the editor
    // read is not lost.
    let editor_slots: Vec<(String, ns_syntax::Span)> =
        if damaged.damage.starts_with("without the slot's") {
            placed_members(&editor.module)
                .into_iter()
                .filter(|(_, member, _)| member.starts_with("slot "))
                .map(|(place, _, span)| (place, span))
                .collect()
        } else {
            Vec::new()
        };
    let read_as_initializer = |place: &str, span: &ns_syntax::Span| {
        editor_slots.iter().any(|(other_place, other)| {
            other_place == place && other.start < span.start && span.end <= other.end
        })
    };
    let mut lost: Vec<_> = members
        .iter()
        .filter(|(_, _, span)| !free(span))
        .filter(|(place, _, span)| !read_as_initializer(place, span))
        .filter(|(place, member, _)| !take(place, member))
        .map(|(place, member, _)| format!("{place} {member}"))
        .collect();
    // The members that may stand anywhere, those not found in their own
    // place, and whether each must be kept.
    let mut movable: Vec<(&str, bool, &str)> = members
        .iter()
        .filter(|(_, _, span)| free(span))
        .filter(|(place, member, _)| !take(place, member))
        .map(|(place, member, span)| {
            (
                member.as_str(),
                damaged.movable.contains(span) && !inside(span),
                place.as_str(),
            )
        })
        .collect();
    let mut joined = damaged.joined.clone();
    let invented: Vec<_> = recovered
        .into_iter()
        .flatten()
        .filter(|(_, _, span)| {
            !(damaged.damaged.start <= span.start && span.start < damaged.damaged_end)
        })
        .filter(|(found_place, member, _)| {
            match movable.iter().position(|(other, _, place)| {
                *other == member.as_str()
                    && may_move(place, found_place, &damaged_class, damaged.brackets)
            }) {
                Some(index) => {
                    movable.remove(index);
                    false
                }
                None if joined.as_deref() == Some(member.as_str()) => {
                    joined = None;
                    false
                }
                None => true,
            }
        })
        .map(|(place, member, _)| format!("{place} {member}"))
        .collect();
    lost.extend(
        movable
            .into_iter()
            .filter(|(_, kept, _)| *kept)
            .map(|(member, _, place)| format!("{place} {member}")),
    );
    match (lost.is_empty(), invented.is_empty()) {
        (true, true) => None,
        (false, true) => Some(format!("lost {lost:?}")),
        (true, false) => Some(format!("invented {invented:?}")),
        (false, false) => Some(format!("lost {lost:?}, invented {invented:?}")),
    }
}

/// Whether a member a damage leaves free to move, at `original`, may be
/// found at `found`: in its place, or where the other reading of the
/// damage in the class `damaged`, by what it did to the brackets, puts it.
/// A closer the damage makes surplus -- an opening bracket taken away, a
/// stray closer added -- closes every group after it one level early, so
/// a member after it is read one class out: the innermost class around
/// both the damage and the member, but the top-level class, gone from its
/// path, on the same side -- `C`'s instance members on the side around
/// `C`, its class side's on that class's class side. A group the damage
/// leaves open -- a closer taken away, the text cut off -- leaves
/// `damaged`'s class side open, so a member right after `damaged` is read
/// one class in: on `damaged`'s class side.
fn may_move(original: &str, found: &str, damaged: &str, brackets: Brackets) -> bool {
    if original == found {
        return true;
    }
    let split = |place: &str| -> Option<(Vec<String>, String)> {
        let (path, side) = place.rsplit_once(' ')?;
        Some((
            path.split('/').map(str::to_string).collect(),
            side.to_string(),
        ))
    };
    let (Some((path, side)), Some((found_path, found_side))) = (split(original), split(found))
    else {
        return false;
    };
    if side == "header" || found_side == "header" {
        return false;
    }
    let damaged: Vec<String> = damaged.split('/').map(str::to_string).collect();
    // The top-level class's member after a surplus closer, which ends its
    // instance side early: its class side, which the members after that
    // side join (`Parser::read_members_after_root`).
    if brackets == Brackets::SurplusCloser
        && path.len() == 2
        && found_path == path
        && side == "instance"
        && found_side == "class"
    {
        return true;
    }
    // One class in: `damaged`'s class side, from the side `damaged`
    // stands on.
    if brackets == Brackets::LeftOpen
        && damaged.len() == path.len() + 1
        && damaged[..path.len()] == path[..]
        && side == "instance"
        && found_path == damaged
        && found_side == "class"
    {
        return true;
    }
    // One class out: without the innermost class around both, never the
    // top-level class (index 1, after the leading empty segment).
    let common = path
        .iter()
        .zip(&damaged)
        .take_while(|(one, other)| one == other)
        .count();
    if brackets != Brackets::SurplusCloser || common < 3 {
        return false;
    }
    let mut without = path.clone();
    without.remove(common - 1);
    // A class side's member stands, one class out, on the side around
    // its class, an instance side.
    without == found_path && (found_side == side || found_side == "instance")
}

/// A method `methods_of` answers.
struct DamagedMethod {
    span: ns_syntax::Span,
    /// Its body's brackets.
    open: ns_syntax::Span,
    close: ns_syntax::Span,
    /// Whether its module is Newspeak3's, whose bodies open with `(` and
    /// whose blocks with `[`.
    newspeak3: bool,
    /// Whether it is a member of the top-level class.
    in_root: bool,
    /// Whether it is the last member of its side.
    last: bool,
    side: Side,
    /// The member after it in its side.
    next: Option<NextMember>,
    /// In a nested class, every member after it in the text, header slots
    /// included: an opening bracket taken away in it leaves their places
    /// open (`damage_of`).
    after: Vec<ns_syntax::Span>,
}

/// The side a damaged method stands on.
enum Side {
    Instance {
        /// Whether a class side follows.
        class_side_after: bool,
    },
    Class {
        /// The members after the method's class in the side around it.
        after_class: Vec<NextMember>,
        /// Whether that side is the top-level class's.
        enclosing_is_root: bool,
    },
}

/// A member after a damaged method or its class.
#[derive(Clone)]
struct NextMember {
    span: ns_syntax::Span,
    lazy: bool,
    method: bool,
}

impl NextMember {
    /// Whether a damaged method that leaves its last statement unended on
    /// the token `last` reads this member as its own text. Excluded where
    /// the text holds both readings and only the layout tells them apart:
    /// a lazy slot, whose `lazy x = e` is a unary, a unary and a binary
    /// message to an unended expression; and a method after a keyword or
    /// a binary selector -- `do:` above `tuple {`, a closure's `|` above
    /// `n {` -- which with its unary head is a keyword or binary method's
    /// head, the earlier member start.
    fn joins(&self, last: Option<&str>) -> bool {
        let operator = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|character| "!%&*+,-/<=>?@\\~|".contains(character))
        };
        self.lazy || last.is_some_and(|text| text.ends_with(':') || operator(text))
    }
}

/// Every method of every class in `module`.
/// A member as `NextMember` names it.
fn next_member_of(member: &ns_syntax::ast::Member) -> NextMember {
    match member {
        ns_syntax::ast::Member::Method(method) => NextMember {
            span: method.span,
            lazy: false,
            method: true,
        },
        ns_syntax::ast::Member::Class(class) => NextMember {
            span: class.span,
            lazy: false,
            method: false,
        },
        ns_syntax::ast::Member::LazySlot(slot) => NextMember {
            span: slot.span,
            lazy: true,
            method: false,
        },
    }
}

fn methods_of(module: &Module) -> Vec<DamagedMethod> {
    /// `after_class`: the members after `class` in the side around it,
    /// and whether that side is the top-level class's; `None` for the
    /// top-level class.
    fn walk(
        class: &ns_syntax::ast::ClassDeclaration,
        after_class: Option<(Vec<NextMember>, bool)>,
        newspeak3: bool,
        found: &mut Vec<DamagedMethod>,
    ) {
        let in_root = after_class.is_none();
        let sides = [
            Some((
                &class.instance_side,
                Side::Instance {
                    class_side_after: class.class_side.is_some(),
                },
            )),
            class.class_side.as_ref().map(|side| {
                let (after_class, enclosing_is_root) = after_class.clone().unwrap_or_default();
                (
                    side,
                    Side::Class {
                        after_class,
                        enclosing_is_root,
                    },
                )
            }),
        ];
        for (body, side) in sides.into_iter().flatten() {
            for (index, member) in body.members.iter().enumerate() {
                match member {
                    ns_syntax::ast::Member::Method(method) => {
                        if let Some(delimiters) = method.body_delimiters
                            && let Some(close) = delimiters.close
                        {
                            let next = body.members.get(index + 1).map(next_member_of);
                            found.push(DamagedMethod {
                                span: method.span,
                                open: delimiters.open,
                                close,
                                newspeak3,
                                in_root,
                                last: next.is_none(),
                                side: match &side {
                                    Side::Instance { class_side_after } => Side::Instance {
                                        class_side_after: *class_side_after,
                                    },
                                    Side::Class {
                                        after_class,
                                        enclosing_is_root,
                                    } => Side::Class {
                                        after_class: after_class.clone(),
                                        enclosing_is_root: *enclosing_is_root,
                                    },
                                },
                                next,
                                after: Vec::new(),
                            });
                        }
                    }
                    ns_syntax::ast::Member::Class(nested) => {
                        let after = body.members[index + 1..]
                            .iter()
                            .map(next_member_of)
                            .collect();
                        walk(nested, Some((after, in_root)), newspeak3, found);
                    }
                    ns_syntax::ast::Member::LazySlot(_) => {}
                }
            }
        }
    }
    let mut found = Vec::new();
    let newspeak3 = module.dialect == ns_syntax::ast::Dialect::Newspeak3;
    walk(&module.root_class, None, newspeak3, &mut found);
    found
}

/// The text of `token` in `source`.
fn text_of(source: &str, token: ns_syntax::Token) -> &str {
    &source[token.span.start as usize..token.span.end as usize]
}

/// An object literal `object_literals` found.
struct ObjectLiteral {
    /// From its `object` to the end of its last side.
    start: u32,
    end: u32,
    /// Where a closer taken away leaves a side of it open over what
    /// follows: its header, the last group of each side -- the instance
    /// side's only with no class side after it -- and the side's own
    /// closer.
    open_ranges: Vec<(u32, u32)>,
}

/// The object literals between the offsets `start` and `end`, found in the
/// tokens: the word `object` before a `{` or `extends`, its header and its
/// instance side the first two groups after it, and a class side the
/// `: {` after them.
fn object_literals(
    source: &str,
    tokens: &[ns_syntax::Token],
    start: u32,
    end: u32,
) -> Vec<ObjectLiteral> {
    use ns_syntax::TokenKind;
    let group_end = |open: usize| {
        let mut depth = 0;
        for (index, token) in tokens.iter().enumerate().skip(open) {
            match token.kind {
                TokenKind::LeftBrace => depth += 1,
                TokenKind::RightBrace => {
                    depth -= 1;
                    if depth == 0 {
                        return index;
                    }
                }
                _ => {}
            }
        }
        tokens.len() - 1
    };
    // The last group directly inside the group from `open` to `close`, to
    // its closer, and the closer itself.
    let last_part = |open: usize, close: usize| {
        let mut last = None;
        let mut index = open + 1;
        while index < close {
            if tokens[index].kind == TokenKind::LeftBrace {
                let end = group_end(index);
                last = Some(tokens[index].span.start);
                index = end + 1;
            } else {
                index += 1;
            }
        }
        (
            last.unwrap_or(tokens[close].span.start),
            tokens[close].span.end,
        )
    };
    let mut literals = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.span.start < start || token.span.end > end || text_of(source, *token) != "object" {
            continue;
        }
        let Some(next) = tokens.get(index + 1) else {
            continue;
        };
        if next.kind != TokenKind::LeftBrace && text_of(source, *next) != "extends" {
            continue;
        }
        let Some(header) = (index + 1..tokens.len())
            .find(|position| tokens[*position].kind == TokenKind::LeftBrace)
        else {
            continue;
        };
        let header_end = group_end(header);
        let mut open_ranges = vec![(tokens[header].span.start, tokens[header_end].span.end)];
        let mut after = header_end + 1;
        let instance = tokens
            .get(after)
            .is_some_and(|token| token.kind == TokenKind::LeftBrace)
            .then(|| (after, group_end(after)));
        if let Some((_, instance_end)) = instance {
            after = instance_end + 1;
        }
        let class_side = (tokens
            .get(after)
            .is_some_and(|token| token.kind == TokenKind::Colon)
            && tokens
                .get(after + 1)
                .is_some_and(|token| token.kind == TokenKind::LeftBrace))
        .then(|| (after + 1, group_end(after + 1)));
        if let Some((open, close)) = class_side {
            open_ranges.push(last_part(open, close));
            after = close + 1;
        } else if let Some((open, close)) = instance {
            open_ranges.push(last_part(open, close));
        }
        let last = tokens[after.min(tokens.len()) - 1].span.end;
        literals.push(ObjectLiteral {
            start: token.span.start,
            end: last,
            open_ranges,
        });
    }
    literals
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

/// A nested class whose header lost its closer ends at the member after
/// it, which the side around the class holds, in both dialects; for
/// Newspeak3 in the editor alone.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.next.class-body
// spec: syntax.class-header
#[test]
fn a_nested_class_whose_header_lost_its_closer_keeps_the_members_after_it() {
    for source in [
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
    ] {
        let (module, messages) = recovered(source);
        assert_eq!(
            class_structure(&module.root_class),
            "A||[G|x|[m], H||[h], z]",
            "{messages:?}"
        );
    }
}

/// Nothing stands after the top-level class, so the members after a
/// closer that ended its side early -- a block's or a closure's opening
/// bracket taken away above it -- are its own, and its class side after
/// them stays its class side.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.next.class-body
// spec: syntax.compilation-unit
#[test]
fn the_members_after_a_top_level_class_closed_early_are_its_own() {
    for source in [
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
        indoc! {"
            class A = () (
              m = ( ^x foo: 1 ] )
              n = ( ^2 )
              o = ( ^3 )
            ) : (
              make = ( ^self new )
            )
        "},
        indoc! {"
            class A = () (
              m = ( ^x * 1 + 2) . ^3 )
              n = ( ^2 )
              o = ( ^3 )
            ) : (
              make = ( ^self new )
            )
        "},
    ] {
        let (module, messages) = recovered(source);
        assert_eq!(
            member_shape(&module.root_class.instance_side),
            ["m", "n", "o"],
            "{messages:?}"
        );
        assert_eq!(
            method_names(module.root_class.class_side.as_ref().expect("a class side")),
            ["make"],
            "{messages:?}"
        );
        let (rule, _) = first_refusal(source);
        assert_ne!(rule, "", "{source}");
    }
}

/// A class side holds methods only: a nested class or a lazy slot after a
/// class side whose last method took its closer is the side's around the
/// class, and so is every member after it.
#[ignore = "Task 17.5: the repair pass restores it"]
// spec: syntax.next.class-body
// spec: syntax.class-side
#[test]
fn a_class_side_left_open_holds_no_nested_class_and_no_lazy_slot() {
    for (source, members) in [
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
            ["class C [a] [b]", "class D [d] []", "z"],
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
            ["class C [a] [b]", "lazy l", "z"],
        ),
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
            ["class C [a] [b]", "class D [d] []", "z"],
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
            ["class C [a] [b]", "lazy l", "z"],
        ),
    ] {
        let (module, messages) = recovered(source);
        assert_eq!(
            member_shape(&module.root_class.instance_side),
            members,
            "{messages:?}"
        );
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
#[ignore = "Task 17.5: the repair pass restores it"]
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
                    "  class G{index} {{\n    | x = 1. |\n    {{\n    m {{ return 1 }}\n  }}\n  z{index} {{ return 3 }}\n"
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
                class A = () (
                  class G = (
                    | public a ::= 'a' public b ::= 'b'. |
                  ) (
                    m = ( ^1 )
                  )
                )
            "}
            .to_string(),
            "A||[G|a, b|[m]]",
        ),
        (
            indoc! {"
                NewspeakNext class A {
                  | a ::= 1 b ::= 2 c ::= 3. |
                } {
                  method m { return 1 }
                }
            "}
            .to_string(),
            "A|a, b, c|[m]",
        ),
        (
            indoc! {"
                class A = (
                  ||
                    header = 1
                  ||
                ) (
                  m = ( ^1 )
                )
            "}
            .to_string(),
            "A|header|[m]",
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
