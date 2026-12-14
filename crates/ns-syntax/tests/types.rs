//! Types read by the canonical type grammar (`docs/spec/language/grammar.md`,
//! "Types"): each production into its node, each refusal naming its rule,
//! a closing `>` split where it touches what follows, and a type's comments
//! printed back where they stood.

use indoc::indoc;
use ns_syntax::ast::{
    ClassDeclaration, Expression, ExpressionKind, InferenceExpression, MessagePattern,
    MethodDeclaration, Module, Selector, Statement, StatementKind, TypeAnnotation, TypeExpression,
    TypeExpressionKind, TypeOperator, TypeParameterForm, WhereClause,
};

fn module(source: &str) -> Module {
    match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

/// The rules the refusals of `source` name.
fn refusals(source: &str) -> Vec<&'static str> {
    match ns_syntax::parse(source) {
        Ok(_) => panic!("{source}: accepted"),
        Err(diagnostics) => diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.rule)
            .collect(),
    }
}

fn refused_by(source: &str, rule: &str) {
    let rules = refusals(source);
    assert!(rules.contains(&rule), "{source}: {rules:?}");
}

/// The type annotation of slot `x` in `class A = (| x <TYPE> |) ()`.
fn slot_type(source: &str) -> TypeAnnotation {
    let text = format!("class A = (| x {source} |) ()");
    let module = module(&text);
    module.root_class.instance_side.header_slots[0]
        .type_annotation
        .clone()
        .unwrap_or_else(|| panic!("{text}: no annotation"))
}

fn first_method(class: &ClassDeclaration) -> &MethodDeclaration {
    class.instance_side.methods().next().expect("a method")
}

/// The expression `^EXPRESSION` returns in a method `m`.
fn returned(expression: &str) -> Expression {
    let text = format!("class A = () ( m = ( ^{expression} ) )");
    let module = module(&text);
    let method = first_method(&module.root_class);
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

fn names(expression: &TypeExpression) -> Vec<String> {
    match &expression.kind {
        TypeExpressionKind::Primary(primary) => vec![primary.name.name.clone()],
        TypeExpressionKind::Term { factor, operators } => {
            let mut all = names(factor);
            all.extend(operators.iter().map(|primary| primary.name.name.clone()));
            all
        }
        TypeExpressionKind::Combined { operands, .. } => operands.iter().flat_map(names).collect(),
        TypeExpressionKind::Block {
            parameters, result, ..
        } => parameters
            .iter()
            .chain(result.as_deref())
            .flat_map(names)
            .collect(),
        TypeExpressionKind::Tuple(elements) => elements.iter().flat_map(names).collect(),
        TypeExpressionKind::Parenthesized(inner) => names(inner),
    }
}

// spec: syntax.type
#[test]
fn a_type_term_is_a_factor_followed_by_primaries() {
    let annotation = slot_type("<JS Array[String]>");
    let TypeExpressionKind::Term { factor, operators } = &annotation.expression.kind else {
        panic!("{annotation:?}");
    };
    assert_eq!(names(factor), ["JS"]);
    assert_eq!(operators.len(), 1);
    assert_eq!(operators[0].name.name, "Array");
    let arguments = operators[0].arguments.as_ref().expect("[String]");
    assert_eq!(arguments.arguments.len(), 1);
}

// spec: syntax.type
#[test]
fn a_type_expression_combines_terms() {
    let annotation = slot_type("<A | B ; C / D>");
    let TypeExpressionKind::Combined {
        operands,
        operators,
    } = &annotation.expression.kind
    else {
        panic!("{annotation:?}");
    };
    assert_eq!(operands.len(), 4);
    assert_eq!(
        operators,
        &[
            TypeOperator::Bar,
            TypeOperator::Semicolon,
            TypeOperator::Slash
        ]
    );
}

// spec: syntax.type
#[test]
fn a_block_type_has_argument_types_and_a_result() {
    let annotation = slot_type("<[:A :B | R]>");
    let TypeExpressionKind::Block {
        parameters, result, ..
    } = &annotation.expression.kind
    else {
        panic!("{annotation:?}");
    };
    assert_eq!(parameters.len(), 2);
    assert_eq!(names(result.as_deref().expect("R")), ["R"]);
    for (source, parameter_count, has_result) in [("<[]>", 0, false), ("<[R]>", 0, true)] {
        let annotation = slot_type(source);
        let TypeExpressionKind::Block {
            parameters, result, ..
        } = &annotation.expression.kind
        else {
            panic!("{source}: {annotation:?}");
        };
        assert_eq!(parameters.len(), parameter_count, "{source}");
        assert_eq!(result.is_some(), has_result, "{source}");
    }
}

// spec: syntax.type
#[test]
fn a_keyword_in_a_block_type_is_a_name_and_the_next_argument_colon() {
    let annotation = slot_type("<[:Class:Symbol]>");
    let TypeExpressionKind::Block {
        parameters,
        colons_in_keywords,
        result,
    } = &annotation.expression.kind
    else {
        panic!("{annotation:?}");
    };
    assert_eq!(
        parameters.iter().flat_map(names).collect::<Vec<_>>(),
        ["Class", "Symbol"]
    );
    assert_eq!(colons_in_keywords, &[false, true]);
    assert!(result.is_none());
}

// spec: syntax.type
#[test]
fn a_tuple_type_separates_its_elements_by_dots() {
    for (source, count) in [("<{A. B}>", 2), ("<{}>", 0)] {
        let annotation = slot_type(source);
        let TypeExpressionKind::Tuple(elements) = &annotation.expression.kind else {
            panic!("{source}: {annotation:?}");
        };
        assert_eq!(elements.len(), count, "{source}");
    }
}

// spec: syntax.type
#[test]
fn a_type_primary_may_be_named_by_a_reserved_word() {
    let annotation = slot_type("<Integer | nil>");
    assert_eq!(names(&annotation.expression), ["Integer", "nil"]);
    let annotation = slot_type("<Promise[nil, E]>");
    let TypeExpressionKind::Primary(primary) = &annotation.expression.kind else {
        panic!("{annotation:?}");
    };
    assert_eq!(
        primary
            .arguments
            .as_ref()
            .expect("[nil, E]")
            .arguments
            .len(),
        2
    );
}

// spec: syntax.type
#[test]
fn nothing_else_stands_inside_a_type() {
    refused_by("class A = (| x <Foo <: Bar> |) ()", "syntax.type");
    refused_by("class A = (| x <List<E>> |) ()", "syntax.type");
}

// spec: syntax.type-parameters
#[test]
fn a_class_takes_type_parameters_in_either_form() {
    let angled = module("class Map <[K, V]> new: c <Integer> = () ()");
    let parameters = angled
        .root_class
        .type_parameters
        .as_ref()
        .expect("<[K, V]>");
    assert_eq!(parameters.form, TypeParameterForm::Angled);
    assert_eq!(parameters.parameters.len(), 2);
    let bracketed = module("class List[E <: Object] = () ()");
    let parameters = bracketed.root_class.type_parameters.as_ref().expect("[E]");
    assert_eq!(parameters.form, TypeParameterForm::Bracketed);
    assert_eq!(
        names(parameters.parameters[0].bound.as_ref().expect("<: Object")),
        ["Object"]
    );
}

// spec: syntax.type-parameters
// spec: syntax.class-declaration
#[test]
fn a_class_takes_one_form_of_type_parameters_at_most() {
    // `classTypeParameters` is optional once: the declaration's `=`
    // throws at the second list's `[`.
    refused_by("class M <[K]>[E] = () ()", "syntax.class-declaration");
}

// spec: syntax.type-parameters
// spec: syntax.type
#[test]
fn a_selector_type_parameter_takes_no_bound() {
    let accepted = module("class A = () ( echo[R] ^<R> = ( ^self ) )");
    let MessagePattern::Unary {
        type_parameters, ..
    } = &first_method(&accepted.root_class).pattern
    else {
        panic!("echo[R]");
    };
    assert_eq!(type_parameters.as_ref().expect("[R]").parameters.len(), 1);
    refused_by(
        "class A = () ( echo[R <: Object] = ( ^self ) )",
        "syntax.type",
    );
}

// spec: syntax.message-pattern
#[test]
fn a_unary_pattern_takes_no_type() {
    refused_by(
        "class A = () ( run <Integer> = ( ^1 ) )",
        "syntax.message-pattern",
    );
}

// spec: syntax.generic-keyword
#[test]
fn a_keyword_pattern_first_keyword_may_carry_type_arguments() {
    let module = module("class A = () ( pick[T]: x <T> or: y <T> ^<T> = ( ^x ) )");
    let MessagePattern::Keyword {
        parts,
        type_arguments,
    } = &first_method(&module.root_class).pattern
    else {
        panic!("pick[T]:or:");
    };
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].keyword.name, "pick");
    assert_eq!(type_arguments.as_ref().expect("[T]").arguments.len(), 1);
}

// spec: syntax.generic-keyword
#[test]
fn a_generic_keyword_takes_full_type_arguments() {
    let module = module("class A = () ( pick[List[T]]: x <T> = ( ^x ) )");
    let MessagePattern::Keyword { type_arguments, .. } = &first_method(&module.root_class).pattern
    else {
        panic!("pick[List[T]]:");
    };
    let arguments = type_arguments.as_ref().expect("[List[T]]");
    let TypeExpressionKind::Primary(list) = &arguments.arguments[0].kind else {
        panic!("{arguments:?}");
    };
    assert!(list.arguments.is_some());
}

// spec: syntax.generic-keyword
#[test]
fn a_keyword_message_first_keyword_may_carry_type_arguments() {
    let expression = returned("self make[Integer]: 3");
    let ExpressionKind::Send(send) = &expression.kind else {
        panic!("{expression:?}");
    };
    assert_eq!(send.message.selector, Selector::Keyword("make:".into()));
    assert!(send.message.type_arguments.is_some());
    assert_eq!(send.message.arguments.len(), 1);
}

// spec: syntax.inheritance-clause
#[test]
fn a_superclass_message_may_carry_type_arguments() {
    let module = module("class C = Object new[Integer] () ()");
    let superclass = module
        .root_class
        .superclass
        .as_ref()
        .expect("Object new[Integer]");
    let message = &superclass.messages[0];
    assert_eq!(message.selector, Selector::Unary("new".into()));
    assert!(message.type_arguments.is_some());
}

// spec: syntax.primary
#[test]
fn type_arguments_follow_every_name_a_slot_name_reads() {
    for source in [
        "self[T]",
        "super[T] foo",
        "outer[T] Bank balance",
        "outer Bank[T] balance",
        "true[T]",
        "false[T]",
        "nil[T]",
    ] {
        returned(source);
    }
    let expression = returned("self[T]");
    assert!(expression.type_arguments.is_some());
}

// spec: syntax.primary
// spec: syntax.method
#[test]
fn type_arguments_follow_only_a_name() {
    // No production takes a `[` after a primary that is no name: the
    // method's closer is where the book's grammar meets it, as for any
    // token no statement can go on with.
    refused_by(
        "class A = () ( m = ( ^(Box)[Integer] new ) )",
        "syntax.method",
    );
    refused_by("class A = () ( m = ( ^3[E] ) )", "syntax.method");
    refused_by("class A = () ( m = ( ^'a'[E] ) )", "syntax.method");
    refused_by("class A = () ( m = ( ^#a[E] ) )", "syntax.method");
}

// spec: syntax.where-clause
#[test]
fn a_where_entry_may_be_a_setter_keyword() {
    let module = module("class A = () ( m: x <R> ^<R> where { R:: receiverType } = ( ^x ) )");
    let clause = first_method(&module.root_class)
        .where_clause
        .as_ref()
        .expect("where");
    let entry = &clause.entries[0];
    assert_eq!(entry.name.name, "R");
    assert!(entry.setter_keyword);
    assert!(entry.bound.is_none());
    assert!(matches!(
        entry.inference,
        InferenceExpression::ReceiverType { .. }
    ));
}

/// The where clause of `m: x <E> ^<E> where { ENTRY } = ( ^x )`.
fn where_clause(entry: &str) -> WhereClause {
    let text = format!("class A = () ( m: x <E> ^<E> where {{ {entry} }} = ( ^x ) )");
    let module = module(&text);
    first_method(&module.root_class)
        .where_clause
        .clone()
        .unwrap_or_else(|| panic!("{text}: no where clause"))
}

// spec: syntax.where-clause
#[test]
fn a_bound_may_end_in_a_setter_keyword() {
    for (entry, bound) in [
        ("E <: B:: arg 1", vec!["B"]),
        ("E <: A | JS B:: arg 1", vec!["A", "JS", "B"]),
        ("E <: B :: arg 1", vec!["B"]),
    ] {
        let clause = where_clause(entry);
        let entry_node = &clause.entries[0];
        assert_eq!(
            names(entry_node.bound.as_ref().expect("a bound")),
            bound,
            "{entry}"
        );
        assert!(
            matches!(&entry_node.inference, InferenceExpression::Argument { index, .. } if index == "1"),
            "{entry}"
        );
    }
}

// spec: syntax.where-clause
#[test]
fn every_selector_may_stand_in_a_message_inference() {
    for (entry, expected) in [
        (
            "R:: receiverType message of (arg 1)",
            Selector::Unary("receiverType".into()),
        ),
        (
            "R:: at:put: message of (arg 1)",
            Selector::Keyword("at:put:".into()),
        ),
        ("R:: + message of (arg 1)", Selector::Binary("+".into())),
        (
            "R:: nil message of (receiverType)",
            Selector::Unary("nil".into()),
        ),
    ] {
        let clause = where_clause(entry);
        let InferenceExpression::Message { selector, .. } = &clause.entries[0].inference else {
            panic!("{entry}: {:?}", clause.entries[0].inference);
        };
        assert_eq!(selector, &expected, "{entry}");
    }
    let clause = where_clause("E :: returnType of (at: message of (arg 1))");
    assert!(matches!(
        clause.entries[0].inference,
        InferenceExpression::ReturnType { .. }
    ));
}

// spec: syntax.where-clause
#[test]
fn nothing_else_stands_in_a_where_clause() {
    refused_by(
        "class A = () ( m: x <E> where { E <: Object :: nil } = ( ^x ) )",
        "syntax.where-clause",
    );
}

// spec: syntax.closing-angle
#[test]
fn a_closing_angle_splits_what_touches_it() {
    let cases = [
        "class A = (| count <Integer>| ) ()",
        "class A = () ( m = ( ^[:count <Integer>| count] ) )",
        "class A = (| count <Integer>= 1. |) ()",
        "class A = (|| a <A>||) ()",
        "class A = () ( run ^<Integer>= ( ^1 ) )",
        "class A = () ( m = ( ^<x: <y: 1>> ) )",
        "class A = () ( m = ( ^<x: <y: <z: 1>>> ) )",
    ];
    for source in cases {
        module(source);
    }
    let initialized = module("class A = (| count <Integer>= 1. |) ()");
    let slot = &initialized.root_class.instance_side.header_slots[0];
    assert_eq!(slot.name.name, "count");
    assert!(slot.initializer.is_some());
    let block = returned("[:count <Integer>| count]");
    let ExpressionKind::Block(block) = &block.kind else {
        panic!("{block:?}");
    };
    assert_eq!(block.parameters.len(), 1);
    assert_eq!(block.body.statements.len(), 1);
}

// spec: syntax.closing-angle
#[test]
fn a_binary_selector_beginning_with_a_closing_angle_stays_whole_elsewhere() {
    for (source, selector) in [("a >| b", ">|"), ("a >= b", ">=")] {
        let expression = returned(source);
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("{source}: {expression:?}");
        };
        assert_eq!(
            send.message.selector,
            Selector::Binary(selector.into()),
            "{source}"
        );
    }
}

fn formatted(source: &str) -> String {
    match ns_syntax::format(source) {
        Ok(text) => text,
        Err(diagnostics) => panic!("{source}: {diagnostics:?}"),
    }
}

// spec: syntax.type
#[test]
fn a_comment_inside_a_type_is_printed_where_it_stood() {
    let source = indoc! {"
        class A = (
          |
          x <List[(* elements *) E] | (* or none *) Nil> ::= nil.
          y <[:A (* argument *) | R]>.
          w <[:Class: (* keyed *) Symbol]>.
          |
        ) (
          m: z <(* first *) T> ^<T (* last *)> where { T <: (* bound *) Object :: arg 1 } = (
            ^self pick[(* which *) T] (* colon *): z or: z
          )

          n: z <R> ^<R> where { R:: (* setter *) receiverType } = (
            ^z
          )

          o: z <E> ^<E> where { E <: B:: (* bound setter *) arg 1 } = (
            ^z
          )

          p: z <E> ^<E> where { E :: returnType of ((* inner *) arg 1) } = (
            ^z
          )
        )
    "};
    let printed = formatted(source);
    for comment in [
        "(* elements *)",
        "(* or none *)",
        "(* argument *)",
        "(* first *)",
        "(* last *)",
        "(* bound *)",
        "(* which *)",
        "(* colon *)",
        "(* keyed *)",
        "(* setter *)",
        "(* bound setter *)",
        "(* inner *)",
    ] {
        assert!(printed.contains(comment), "{comment} lost:\n{printed}");
    }
    assert_eq!(formatted(&printed), printed, "not idempotent:\n{printed}");
    // Each comment keeps its place among the type's tokens.
    assert!(printed.contains("List[(* elements *) E]"), "{printed}");
    assert!(printed.contains("<(* first *) T>"), "{printed}");
    assert!(
        printed.contains("[:Class: (* keyed *) Symbol]"),
        "{printed}"
    );
    assert!(
        printed.contains("R:: (* setter *) receiverType"),
        "{printed}"
    );
    assert!(
        printed.contains("B:: (* bound setter *) arg 1"),
        "{printed}"
    );
    assert!(
        printed.contains("returnType of ((* inner *) arg 1)"),
        "{printed}"
    );
}

// spec: syntax.metadata
#[test]
fn a_metadata_comment_inside_a_type_is_kept() {
    let source = indoc! {"
        class A = (
          | x <List[(* :note: elements *) E]>. |
        ) ()
    "};
    let printed = formatted(source);
    assert!(printed.contains("(* :note: elements *)"), "{printed}");
    assert_eq!(formatted(&printed), printed);
}

// spec: syntax.type
#[test]
fn every_type_form_prints_back_as_itself() {
    // The layout is the formatter's (`docs/design/formatting.md`, rule 20):
    // a tuple type's braces and dots are spaced as they always were.
    let source = indoc! {"
        class Map <[K, V]> new: c <Integer> = (
          |
            a <JS Array[String]>.
            b <[:A :B | R]>.
            c <[]>.
            d < { A.B }>.
            e <Integer | nil>.
            f <[:Class: Symbol]>.
          |
        ) (
          pick[List[T]]: x <T> or: y <T> ^<T> where { T <: B:: arg 1, R:: receiverType } = (
            ^self make[Integer]: 3.
          )

          echo[R] ^<R> = (
            ^self.
          )
        )
    "};
    assert_eq!(formatted(source), source);
}

// spec: syntax.primary
#[test]
fn an_expression_spans_its_type_arguments() {
    let source = "class A = () ( m = ( ^list items[String] ) )";
    let parsed = module(source);
    let method = first_method(&parsed.root_class);
    let [statement] = method.body.statements.as_slice() else {
        panic!("one statement");
    };
    assert_eq!(statement.span.text(source), "^list items[String]");
    let source = "class A = () ( m = ( ^Box[Integer] ) )";
    let parsed = module(source);
    let StatementKind::Return(value) = &first_method(&parsed.root_class).body.statements[0].kind
    else {
        panic!("a return");
    };
    assert_eq!(value.span.text(source), "Box[Integer]");
}

// spec: syntax.nesting-limit
#[test]
fn a_type_nests_at_most_as_deep_as_the_limit_and_a_chain_of_terms_any_length() {
    let deep = format!("{}E{}", "List[".repeat(200), "]".repeat(200));
    refused_by(
        &format!("class A = (| x <{deep}> |) ()"),
        "syntax.nesting-limit",
    );
    let blocks = format!("{}{}", "[".repeat(200), "]".repeat(200));
    refused_by(
        &format!("class A = (| x <{blocks}> |) ()"),
        "syntax.nesting-limit",
    );
    let shallow = format!("{}E{}", "List[".repeat(100), "]".repeat(100));
    module(&format!("class A = (| x <{shallow}> |) ()"));
    let long = vec!["A"; 100_000].join(" | ");
    module(&format!("class A = (| x <{long}> |) ()"));
    let terms = vec!["A"; 100_000].join(" ");
    module(&format!("class A = (| x <{terms}> |) ()"));
}

// spec: syntax.metadata
#[test]
fn a_metadata_comment_after_a_pattern_ending_in_a_type_belongs_to_the_method() {
    for source in [
        "class A = () ( m: x <T> (* :exemplar: m: 1 *) = ( ^x ) )",
        // The comment inside the type stands between the metadata comment
        // and the pattern's last token, and is trivia like any other.
        "class A = () ( m: x <List[T] (* elements *)> (* :exemplar: m: 1 *) = ( ^x ) )",
    ] {
        let parsed = module(source);
        let found = ns_syntax::metadata_of(&parsed, source);
        assert!(
            matches!(
                found.as_slice(),
                [(ns_syntax::MetadataTarget::Method(_), _)]
            ),
            "{source}: {} found",
            found.len()
        );
    }
}

/// A where clause whose entry is `count` inference expressions, each but
/// the innermost `returnType of (…)` around the next.
fn nested_inference(count: usize) -> String {
    let wrappers = count - 1;
    format!(
        "class A = () ( m: x <E> where {{ E :: {}arg 1{} }} = ( ^x ) )",
        "returnType of (".repeat(wrappers),
        ")".repeat(wrappers)
    )
}

// spec: syntax.nesting-limit
#[test]
fn an_inference_expression_nests_at_most_as_deep_as_the_limit() {
    module(&nested_inference(128));
    refused_by(&nested_inference(129), "syntax.nesting-limit");
}
