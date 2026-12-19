//! Every parser diagnostic names the specification's rule that refuses its
//! text: the rule of the production that fails to derive there, or of the
//! side condition the derived tree breaks, so that the formal model's
//! refusals can be compared with the parser's rule by rule. Each message
//! the parser emits is reached by a text here, and the rules are read from
//! the book itself, so that renaming one there fails here.

use std::collections::BTreeSet;

use indoc::indoc;
use ns_syntax::Diagnostic;
use ns_syntax::ast::Dialect;

/// The identifiers of the rules of the book's grammar and lexical
/// structure, read as `cargo xtask spec` reads them: a line `r[<identifier>]`
/// alone.
fn book_rules() -> &'static BTreeSet<String> {
    static RULES: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
    RULES.get_or_init(read_book_rules)
}

fn read_book_rules() -> BTreeSet<String> {
    ["grammar.md", "lexical-structure.md"]
        .iter()
        .flat_map(|chapter| {
            let path = format!(
                "{}/../../docs/spec/language/{chapter}",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = std::fs::read_to_string(&path).expect("a chapter of the book");
            text.lines()
                .filter_map(|line| line.trim_end().strip_prefix("r[")?.strip_suffix(']'))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every diagnostic of `diagnostics` names a rule the book declares.
fn assert_every_rule_in_the_book(
    source: &str,
    diagnostics: &[Diagnostic],
    rules: &BTreeSet<String>,
) {
    for diagnostic in diagnostics {
        let rule = diagnostic.rule;
        assert!(
            rules.contains(rule),
            "{source:?}: {rule}, named by {:?}, is no rule of the book",
            diagnostic.message
        );
    }
}

/// `source` is refused, its first diagnostic says `message` -- its text
/// begins so -- under `rule`, and every diagnostic names a rule of the book.
fn assert_refused(source: &str, message: &str, rule: &str) {
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("{source:?} is refused");
    };
    let first = &diagnostics[0];
    assert!(
        first.message.starts_with(message),
        "{source:?}: the first diagnostic says {message:?}, not {diagnostics:?}"
    );
    assert_eq!(first.rule, rule, "{source:?}: {:?}", first.message);
    assert_every_rule_in_the_book(source, &diagnostics, book_rules());
}

/// `source` is refused, its first diagnostic says exactly `message` under
/// `rule`, and every diagnostic names a rule of the book: for a message
/// whose whole text is pinned, a continuation's stray spaces among it.
fn assert_refused_exactly(source: &str, message: &str, rule: &str) {
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("{source:?} is refused");
    };
    let first = &diagnostics[0];
    assert_eq!(first.message, message, "{source:?}: the first diagnostic");
    assert_eq!(first.rule, rule, "{source:?}: {:?}", first.message);
    assert_every_rule_in_the_book(source, &diagnostics, book_rules());
}

/// `source` is refused, a diagnostic after its first says `message` under
/// `rule`, and every diagnostic names a rule of the book: for a message the
/// parser emits only after an error it reported first.
fn assert_refused_later(source: &str, message: &str, rule: &str) {
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("{source:?} is refused");
    };
    let Some(diagnostic) = diagnostics
        .iter()
        .skip(1)
        .find(|diagnostic| diagnostic.message.starts_with(message))
    else {
        panic!("{source:?}: a later diagnostic says {message:?}, not {diagnostics:?}");
    };
    assert_eq!(diagnostic.rule, rule, "{source:?}: {message:?}");
    assert_every_rule_in_the_book(source, &diagnostics, book_rules());
}

/// `body` as the body of a method `m` of a class `A`.
fn in_method(body: &str) -> String {
    format!("class A = () ( m = ( {body} ) )")
}

// spec: syntax.compilation-unit
// spec: syntax.language-id.unknown
// spec: syntax.module-class-access
// spec: syntax.class-declaration
// spec: syntax.reserved-word
#[test]
fn a_module_is_refused_under_the_rules_of_its_header() {
    assert_refused(
        "class A = () () x",
        "unexpected tokens after the top-level class",
        "syntax.compilation-unit",
    );
    assert_refused(
        "Newspeak2 class A = () ()",
        "unknown language id `Newspeak2`",
        "syntax.language-id.unknown",
    );
    assert_refused(
        "Newspeak3 public class A = () ()",
        "a module's class takes no access modifier",
        "syntax.module-class-access",
    );
    assert_refused(
        "'category'",
        "expected Class, found EndOfInput",
        "syntax.compilation-unit",
    );
    assert_refused(
        "class 3 = () ()",
        "expected a name to name a class",
        "syntax.compilation-unit",
    );
    assert_refused(
        "class nil = () ()",
        "`nil` is a reserved word and cannot name a class",
        "syntax.reserved-word",
    );
}

/// A failure to derive comes before a condition on the tree, wherever the
/// condition stands: a module that does not derive is refused under the
/// rule of the production that fails, and only a module that derives is
/// refused under a condition its tree breaks, the first in the text
/// (`r[syntax.peg]`, decision 37 of `docs/design/formal-model.md`).
// spec: syntax.peg
// spec: syntax.method
// spec: syntax.reserved-word
#[test]
fn a_failure_to_derive_comes_before_a_condition_on_the_tree() {
    let source = "class A = () ( m = ( 3 nil. ] ) )";
    assert_refused(
        source,
        "expected `)` to end the method body",
        "syntax.method",
    );
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("{source:?} is refused");
    };
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.rule != "syntax.reserved-word"),
        "{source:?}: a condition of a module that does not derive: {diagnostics:?}"
    );
    assert_refused(
        "class A = () ( m = ( 3 nil. ) )",
        "`nil` is a reserved word and cannot be a message selector",
        "syntax.reserved-word",
    );
    assert_refused(
        "class A = () ( m: x = ( ^x foo: 37r1 bar: (nil:: 3) ) )",
        "the radix of `37r1` is not between 2 and 36",
        "syntax.literal.number",
    );
}

/// A failure to derive comes before every condition on the tree, not the
/// reserved word's alone: a malformed number, an unknown language id and
/// an access modifier on the module's class each give way to the
/// method's missing `)` (`r[syntax.peg]`, decision 37 of
/// `docs/design/formal-model.md`).
// spec: syntax.peg
// spec: syntax.literal.number
// spec: syntax.language-id.unknown
// spec: syntax.module-class-access
#[test]
fn every_condition_gives_way_to_a_failure_to_derive() {
    for source in [
        "class A = () ( m = ( 37r1. ] ) )",
        "Foo class A = () ( m = ( 3. ] ) )",
        "Foo public class A = () ( m = ( 3. ] ) )",
    ] {
        assert_refused(
            source,
            "expected `)` to end the method body",
            "syntax.method",
        );
    }
}

/// A malformed number is a condition on the tree, so it steers no choice
/// between two readings: in `[ || x <A> = 37r1. || x ]` the simultaneous
/// slot section derives, and its number is refused. Were the number a
/// failure to derive, the parser would take the other reading, an empty
/// sequential section before the statement `x < A > = …`, which fails at
/// its `=` before the number, and refuse the text there
/// (`r[syntax.peg]`).
// spec: syntax.peg
// spec: syntax.literal.number
// spec: syntax.slot-section
#[test]
fn a_malformed_number_steers_no_choice_between_readings() {
    assert_refused(
        "class A = () ( m = ( [ || x <A> = 37r1. || x ] ) )",
        "the radix of `37r1` is not between 2 and 36",
        "syntax.literal.number",
    );
}

/// `count` classes nested in a module's class, the innermost holding
/// `member`.
fn nested_classes(count: usize, member: &str) -> String {
    let opens: String = (1..=count)
        .map(|index| format!(" class C{index} = () ("))
        .collect();
    format!("class C0 = () ({opens} {member}{} )", " )".repeat(count))
}

/// A method whose parameter's type is `type_text`.
fn typed_parameter(type_text: &str) -> String {
    format!("class A = () ( m: p <{type_text}> = ( ^p ) )")
}

/// `source` is accepted.
fn assert_accepted(source: &str) {
    if let Err(diagnostics) = ns_syntax::parse(source) {
        panic!("{source:?} is accepted, not refused with {diagnostics:?}");
    }
}

/// Every kind the nesting limit counts is accepted 128 deep and refused
/// at the entry of the 129th level, which is entered only where its
/// reading commits -- a nested class at `[accessModifier] class name`,
/// a primary wherever an expression is read, a pattern, a type factor and
/// type arguments at their opening token, an inference expression and a
/// setter keyword where they stand -- as the formal model's reference
/// parser throws (`r[syntax.nesting-limit]`).
// spec: syntax.nesting-limit
#[test]
fn every_kind_the_limit_counts_nests_128_deep_and_no_deeper() {
    for member in [
        "m = ( )",
        "public m = ( )",
        "private m = ( )",
        "protected m = ( )",
    ] {
        assert_accepted(&nested_classes(128, member));
    }
    assert_refused(
        &nested_classes(129, "m = ( )"),
        "class nesting too deep",
        "syntax.nesting-limit",
    );
    let parenthesized = |count: usize, inside: &str| {
        in_method(&format!(
            "^{}{inside}{}",
            "(".repeat(count),
            ")".repeat(count)
        ))
    };
    assert_accepted(&parenthesized(127, "1"));
    assert_accepted(&parenthesized(127, "[ ]"));
    assert_accepted(&parenthesized(127, "{ }"));
    assert_refused(
        &parenthesized(127, " "),
        "expected an expression",
        "syntax.primary",
    );
    for inside in ["1", " ", "[ ]", "{ }"] {
        assert_refused(
            &parenthesized(128, inside),
            "expression nested too deeply",
            "syntax.nesting-limit",
        );
    }
    assert_accepted(&in_method(&format!("{}1", "x:: ".repeat(127))));
    assert_refused(
        &in_method(&format!("{}1", "x:: ".repeat(128))),
        "expression nested too deeply",
        "syntax.nesting-limit",
    );
    let patterns =
        |count: usize| in_method(&format!("^{}1{}", "<x: ".repeat(count), ">".repeat(count)));
    assert_accepted(&patterns(127));
    assert_refused(
        &patterns(128),
        "pattern nested too deeply",
        "syntax.nesting-limit",
    );
    for (open, close) in [("(", ")"), ("A[", "]"), ("{", "}"), ("[: ", "]")] {
        let types = |count: usize| {
            typed_parameter(&format!("{}A{}", open.repeat(count), close.repeat(count)))
        };
        assert_accepted(&types(128));
        assert_refused(
            &types(129),
            "type nested too deeply",
            "syntax.nesting-limit",
        );
    }
    let inference = |count: usize| {
        format!(
            "class A = () ( m: p <A> ^<A> where {{ X <: x:: {}receiverType{} }} = ( ^p ) )",
            "returnType of ( ".repeat(count),
            " )".repeat(count)
        )
    };
    assert_accepted(&inference(127));
    assert_refused(
        &inference(128),
        "type nested too deeply",
        "syntax.nesting-limit",
    );
}

/// A unary pattern's type parameters open no level, so a class nested 128
/// deep may declare `m[T] = ( )`: the generic keyword pattern, tried
/// first, throws at its type arguments' 129th level, and the patterns'
/// labeled choice takes the unary one. Where no form derives, the refusal
/// is that first label, the nesting limit; where the generic keyword's
/// type arguments stay within the limit, its missing parameter
/// (`r[syntax.message-pattern]`, `r[syntax.peg]`).
// spec: syntax.nesting-limit
// spec: syntax.message-pattern
// spec: syntax.peg
#[test]
fn a_unary_pattern_s_type_parameters_open_no_level() {
    assert_accepted(&nested_classes(128, "m[T] = ( )"));
    assert_accepted(&nested_classes(127, "m[T]: x = ( )"));
    for (depth, member) in [
        (128, "m[T]: x = ( )"),
        (128, "m[T]: = ( )"),
        (128, "m[T] <T> = ( )"),
        (127, "at[List[T]]: x = ( )"),
        (126, "at[List[List[T]]]: x = ( )"),
    ] {
        assert_refused(
            &nested_classes(depth, member),
            "type nested too deeply",
            "syntax.nesting-limit",
        );
    }
    assert_refused(
        &nested_classes(127, "m[T]: = ( )"),
        "expected a name to name a parameter",
        "syntax.message-pattern",
    );
}

/// A reserved word naming the enclosing class after `outer` is refused,
/// with or without type arguments between them, and the places of a type
/// and a generic keyword's name take one.
// spec: syntax.reserved-word
#[test]
fn a_reserved_word_is_refused_after_outer_and_taken_where_a_type_stands() {
    assert_refused(
        &in_method("^outer nil bar"),
        "`nil` is a reserved word and cannot name an enclosing class after `outer` (§4.1)",
        "syntax.reserved-word",
    );
    assert_refused(
        &in_method("^outer[T] nil"),
        "`nil` is a reserved word and cannot name an enclosing class after `outer` (§4.1)",
        "syntax.reserved-word",
    );
    for accepted in [
        "class A = () ( m: x <Integer> ^<Integer> where { nil:: arg 1 } = ( ^x ) )",
        "class A = () ( m = ( ^self nil[Integer]: 3 ) )",
    ] {
        if let Err(diagnostics) = ns_syntax::parse(accepted) {
            panic!("{accepted:?} is accepted, not refused with {diagnostics:?}");
        }
    }
}

// spec: syntax.class-declaration
// spec: syntax.message-pattern
// spec: syntax.inheritance-clause
// spec: syntax.class-body
#[test]
fn a_class_declaration_is_refused_under_the_production_that_fails() {
    assert_refused(
        "class A () ()",
        "expected Equals, found LeftParenthesis",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A foo () ()",
        "expected Equals, found Identifier",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A = 3 () ()",
        "expected a name to name a superclass",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A = outer 3 () ()",
        "expected a name to name an enclosing class",
        "syntax.inheritance-clause",
    );
    assert_refused(
        "class A = Object new foo () ()",
        "a superclass clause sends at most one message to the class it names (§6.1)",
        "syntax.inheritance-clause",
    );
    assert_refused(
        "class A = A",
        "expected LeftParenthesis, found EndOfInput",
        "syntax.inheritance-clause",
    );
    assert_refused(
        "class A = S <: M",
        "expected LeftParenthesis, found EndOfInput",
        "syntax.mixin-application",
    );
    assert_refused(
        "class A = S <: 3 ()",
        "expected a name to name a superclass",
        "syntax.mixin-application",
    );
    assert_refused(
        "class A = ()",
        "expected the instance side's `( ... )` after the class header (§6.3)",
        "syntax.class-body",
    );
    assert_refused(
        "class A = () ( m = ( ^1 )",
        "expected RightParenthesis, found EndOfInput",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () () : m",
        "expected LeftParenthesis, found Identifier",
        "syntax.class-side",
    );
    assert_refused(
        "class A = () () : ( m = ( ^1 )",
        "expected RightParenthesis, found EndOfInput",
        "syntax.class-side",
    );
    assert_refused_later(
        "class A = ( ()",
        "expected RightParenthesis, found EndOfInput",
        "syntax.class-header",
    );
}

// spec: syntax.class-header
// spec: syntax.primary
#[test]
fn a_class_header_is_refused_under_its_rule() {
    assert_refused(
        "class A = ( . ) ()",
        "a `.` ends an initializer expression, and none is here",
        "syntax.class-header",
    );
    assert_refused(
        "class A = ( 1 2 ) ()",
        "expected `.` between initializer expressions (§6.3)",
        "syntax.class-header",
    );
    assert_refused(
        "class A = ( ] ) ()",
        "expected an expression, found RightBracket",
        "syntax.class-header",
    );
    assert_refused_later(
        "class A = ( ] ) ()",
        "expected an init expression or `)`",
        "syntax.class-header",
    );
}

// spec: syntax.instance-side
// spec: syntax.class-side
// spec: syntax.nesting-limit
#[test]
fn a_class_side_and_an_instance_side_are_refused_under_their_rules() {
    assert_refused(
        "class A = () ( . )",
        "no `.` stands between a class's members (§6.3)",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () ( | a | )",
        "a `|...|` slot section is not allowed in the class body",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () ( 3 )",
        "expected a method, nested class, or lazy slot declaration",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () ( lazy 3 = 4. )",
        "expected a method, nested class, or lazy slot declaration",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () ( lazy public = 1. )",
        "expected a method, nested class, or lazy slot declaration",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () () : ( . )",
        "no `.` stands between a class side's methods (§6.3)",
        "syntax.class-side",
    );
    assert_refused(
        "class A = () () : ( 3 )",
        "expected a method declaration",
        "syntax.class-side",
    );
    let depth = 130;
    let nested = format!(
        "class A = () ( {}{} )",
        "class B = () ( ".repeat(depth),
        ")".repeat(depth)
    );
    assert_refused(&nested, "class nesting too deep", "syntax.nesting-limit");
}

// spec: syntax.instance-side
// spec: syntax.class-side
// spec: syntax.class-declaration
#[test]
fn an_instance_side_member_that_begins_as_a_nested_class_is_one() {
    assert_refused(
        "class A = () ( class where { T :: receiverType } = ( ^1 ) )",
        "expected Equals, found LeftBrace",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A = () ( public class where { T :: receiverType } = ( ^1 ) )",
        "expected Equals, found LeftBrace",
        "syntax.class-declaration",
    );
    assert_accepted("class A = () () : ( class where { T :: receiverType } = ( ^1 ) )");
    assert_accepted("class A = () ( class = ( ^1 ) )");
    assert_accepted("class A = () ( class: x = ( ^1 ) )");
    assert_accepted("class A = () ( public class = ( ^1 ) )");
    assert_accepted("class A = () ( class where = () () )");
}

// spec: syntax.slot-section
// spec: syntax.slot-definition
// spec: syntax.lazy-slot
#[test]
fn a_slot_is_refused_under_the_rule_of_its_section_or_its_definition() {
    assert_refused(
        "class A = ( | a ) ()",
        "expected Bar, found RightParenthesis",
        "syntax.slot-section",
    );
    assert_refused(
        "class A = ( | public | ) ()",
        "expected a slot name",
        "syntax.slot-definition",
    );
    assert_refused(
        "class A = ( | a = 1 | ) ()",
        "expected `.` after a slot's initializer (§6.3.2)",
        "syntax.slot-definition",
    );
    assert_refused(
        "class A = ( | a = | ) ()",
        "expected an expression, found Bar",
        "syntax.slot-definition",
    );
    // The simultaneous reading throws at `+`, where its closing bars are
    // missing; the sequential one, an empty section, derives, and the
    // statement `x` is followed by a `+` no operand follows, so the block's
    // closer is met (`r[syntax.peg]`'s labeled choice).
    assert_refused(
        &in_method("^[:x | || x + ]"),
        "expected `.` between statements, found BinarySelector",
        "syntax.block",
    );
    assert_refused(
        "class A = () ( m = ( | 3 | ^1 ) )",
        "expected a slot name",
        "syntax.slot-section",
    );
    assert_refused(
        "class A = () ( lazy a = 1 )",
        "expected `.` after a lazy slot's initializer (§6.3.3)",
        "syntax.lazy-slot",
    );
    assert_refused(
        "class A = () ( lazy a 1. )",
        "expected Equals, found Number",
        "syntax.lazy-slot",
    );
}

// spec: syntax.method
// spec: syntax.message-pattern
// spec: syntax.statements
// spec: syntax.type-parameters
#[test]
fn a_method_is_refused_under_the_rule_of_its_pattern_or_its_body() {
    assert_refused(
        "class A = () ( m = ( ^1 2 ) n = ( ^1 ) )",
        "expected the end of the body after a return (§7.2)",
        "syntax.method",
    );
    assert_refused(
        "class A = () ( m = ( ^1 ] ) )",
        "expected `)` to end the method body, found RightBracket",
        "syntax.method",
    );
    assert_refused(
        "class A[3] = () ()",
        "expected a name to name a type parameter",
        "syntax.type-parameters",
    );
}

/// A message pattern throws its label where a keyword's parameter is
/// missing or a unary selector is followed by a type; where no form of it
/// begins or a binary selector's parameter is missing it fails without a
/// label, and the member is no method: the side's closer is met, or for a
/// factory the second alternative's `=` (`r[syntax.peg]`).
// spec: syntax.message-pattern
// spec: syntax.method
// spec: syntax.instance-side
// spec: syntax.class-declaration
// spec: syntax.type
#[test]
fn a_message_pattern_throws_its_label_or_fails_without_one() {
    assert_refused(
        "class A = () ( foo: = ( ^1 ) )",
        "expected a name to name a parameter",
        "syntax.message-pattern",
    );
    assert_refused_exactly(
        "class A = () ( foo <T> = ( ^1 ) )",
        "a unary pattern's selector takes no type: a return type is written `^<Type>`",
        "syntax.message-pattern",
    );
    assert_refused(
        "class A = () ( + = ( ^1 ) )",
        "expected a method, nested class, or lazy slot declaration",
        "syntax.instance-side",
    );
    assert_refused(
        "class A = () ( foo bar = ( ^1 ) )",
        "expected a method, nested class, or lazy slot declaration",
        "syntax.instance-side",
    );
    assert_refused(
        "class A foo: = () ()",
        "expected a name to name a parameter",
        "syntax.message-pattern",
    );
    assert_refused(
        "class A + = () ()",
        "expected Equals, found",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A = () ( pick[T]: = ( ^1 ) )",
        "expected a name to name a parameter",
        "syntax.message-pattern",
    );
    assert_refused(
        "class A = () ( pick[T]: x or: = ( ^1 ) )",
        "expected a name to name a parameter",
        "syntax.message-pattern",
    );
    // The form whose bound ends in a setter keyword stands first, so its
    // inference expression's failure is the where clause's, not the type's
    // label the bound before two `:` throws at `B::`.
    for source in [
        "class A = () ( foo where { E <: Object :: nil } = ( ^1 ) )",
        "class A = () ( foo where { E <: A | B:: nil } = ( ^1 ) )",
        "class A = () ( foo where { E <: A | B:: returnType } = ( ^1 ) )",
    ] {
        assert_refused(source, "expected", "syntax.where-clause");
    }
    assert_refused(
        "class A = () ( echo[3] = ( ^1 ) )",
        "expected a name to name a type parameter",
        "syntax.type",
    );
    assert_refused(
        "class A = () ( echo[R <: Object] = ( ^self ) )",
        "a selector's type parameters are names only",
        "syntax.type",
    );
}

// spec: syntax.type-parameters
// spec: syntax.type
// spec: syntax.generic-keyword
#[test]
fn an_unclosed_type_parameter_list_names_the_production_that_expects_its_bracket() {
    assert_refused(
        "class A[E = () ()",
        "expected `]` to close the type parameters",
        "syntax.type-parameters",
    );
    assert_refused(
        "class A <[K = () ()",
        "expected `]` to close the type parameters",
        "syntax.type-parameters",
    );
    // The generic keyword pattern is tried before the unary one and reads
    // `[R` as type arguments, whose `]` label is thrown at the `=`; the
    // labeled choice reports it where the unary pattern fails too
    // (decision 36).
    assert_refused(
        "class A = () ( echo[R = ( ^1 ) )",
        "expected `]` to close the type parameters",
        "syntax.type",
    );
}

// spec: syntax.code-body
// spec: syntax.statements
// spec: syntax.primary
#[test]
fn statements_are_refused_under_their_rule() {
    assert_refused(
        &in_method(". ^1"),
        "a `.` ends a statement, and none is here",
        "syntax.statements",
    );
    assert_refused(
        &in_method("1 2"),
        "expected `.` between statements",
        "syntax.method",
    );
    assert_refused(
        &in_method("a 3"),
        "expected `.` between statements",
        "syntax.method",
    );
    assert_refused(
        "class A = () ( m = ( [ 1 2 ] ) )",
        "expected `.` between statements",
        "syntax.block",
    );
    assert_refused(
        &in_method("^ )"),
        "expected an expression, found RightParenthesis",
        "syntax.statements",
    );
    // Each statement's error lies in what reads as the next member; the
    // recovery reads that member as one, and `parse` keeps the failure it
    // drops in front, the book's label.
    for source in [
        "class A = () ( m = ( ^ public n = ( ^1 ) ) )",
        "class A = () ( m = ( ^1 n = ( ^2 ) ) )",
        "class A = () ( m = ( x foo: y = ( ^1 ) ) )",
        "class A = () ( m = ( x. y foo = ( ^1 ) ) )",
    ] {
        assert_refused(
            source,
            "expected an expression, found Caret",
            "syntax.primary",
        );
    }
    let Err(diagnostics) = ns_syntax::parse_code_body("+ 3", Dialect::Newspeak3) else {
        panic!("a binary selector begins no statement");
    };
    assert_eq!(diagnostics[0].rule, "syntax.code-body", "{diagnostics:?}");
    let Err(diagnostics) = ns_syntax::parse_code_body("count ) foo", Dialect::Newspeak3) else {
        panic!("a closing parenthesis ends no code body standing alone");
    };
    assert!(
        diagnostics[0]
            .message
            .starts_with("expected the end of the code"),
        "{diagnostics:?}"
    );
    assert_eq!(diagnostics[0].rule, "syntax.code-body");
}

// spec: syntax.super
// spec: syntax.method
#[test]
fn super_takes_a_message_by_its_first_tokens() {
    // `foo` begins a message, so `super` takes it; the unary message stops
    // before the `:`, where no statement goes on.
    assert_refused(
        &in_method("super foo : 1"),
        "expected `.` between statements",
        "syntax.method",
    );
    // `foo` begins a message, so `super` takes it; the `<` after it opens
    // no type arguments and has no operand after it, and no statement goes
    // on there.
    assert_refused(
        &in_method("super foo< "),
        "expected `.` between statements",
        "syntax.method",
    );
}

// spec: syntax.primary
// spec: syntax.super
// spec: syntax.outer.send
// spec: syntax.literal.number
// spec: syntax.tuple
// spec: syntax.block
// spec: syntax.pattern
// spec: syntax.nesting-limit
#[test]
fn a_primary_is_refused_under_the_rule_of_its_form() {
    assert_refused(
        &in_method("(1 2)"),
        "expected `)` to close the parenthesis",
        "syntax.primary",
    );
    assert_refused(
        &in_method("super"),
        "`super` is followed by a message (§5.10)",
        "syntax.super",
    );
    assert_refused(
        &in_method("super )"),
        "`super` is followed by a message (§5.10)",
        "syntax.super",
    );
    assert_refused(
        &in_method("outer 3"),
        "`outer` is followed by the name of an enclosing class (§5.9)",
        "syntax.outer.send",
    );
    assert_refused(
        &in_method("37r1"),
        "the radix of `37r1` is not between 2 and 36 (§5.1.1)",
        "syntax.literal.number",
    );
    assert_refused(
        &in_method("2r12"),
        "`2` is not a digit of radix 2 in `2r12` (§5.1.1)",
        "syntax.literal.number",
    );
    // A where clause's argument index is a number like any other.
    assert_refused(
        "class A = () ( m: x ^<Integer> where { E:: arg 37r1 } = ( ^x ) )",
        "the radix of `37r1` is not between 2 and 36 (§5.1.1)",
        "syntax.literal.number",
    );
    assert_refused(
        "class A = () ( m: x ^<Integer> where { E:: arg 2r12 } = ( ^x ) )",
        "`2` is not a digit of radix 2 in `2r12` (§5.1.1)",
        "syntax.literal.number",
    );
    assert_refused(
        &in_method("{1 2}"),
        "expected `.` between a tuple's elements",
        "syntax.tuple",
    );
    assert_refused(
        &in_method("{1. 2."),
        "expected RightBrace, found RightParenthesis",
        "syntax.tuple",
    );
    assert_refused(
        &in_method("[:x x]"),
        "expected Bar, found Identifier",
        "syntax.block",
    );
    assert_refused(
        &in_method("[: | 1]"),
        "expected a name to name a block parameter",
        "syntax.message-pattern",
    );
    assert_refused(
        &in_method("[:x | x"),
        "expected RightBracket, found RightParenthesis",
        "syntax.block",
    );
    assert_refused(
        &in_method("<x: 1"),
        "expected `>` to close the pattern, found RightParenthesis",
        "syntax.pattern",
    );
    assert_refused(
        &in_method("<]>"),
        "expected `_`, a literal or a keyword in a pattern (§5.1.9)",
        "syntax.pattern",
    );
    let depth = 130;
    assert_refused(
        &in_method(&format!("{}1{}", "(".repeat(depth), ")".repeat(depth))),
        "expression nested too deeply",
        "syntax.nesting-limit",
    );
    assert_refused(
        &in_method(&format!("{}1", "a:: ".repeat(depth))),
        "expression nested too deeply",
        "syntax.nesting-limit",
    );
}

// spec: syntax.expression
// spec: syntax.implicit-keyword-send
// spec: syntax.cascade
// spec: syntax.eventual-send
// spec: syntax.super
#[test]
fn a_message_is_refused_under_the_rule_of_its_kind() {
    assert_refused(
        &in_method("self foo:: 3"),
        "a setter send `name:: value` stands only at the start of an expression (§5.4.3)",
        "syntax.expression",
    );
    assert_refused(
        &in_method("at: 1; foo"),
        "a keyword send to the implicit receiver cannot be cascaded (§5.4.4)",
        "syntax.implicit-keyword-send",
    );
    assert_refused(
        &in_method("self; foo"),
        "a cascade follows a message sent to its receiver (§5.4.4)",
        "syntax.cascade",
    );
    // `outer Bank` is one primary, the enclosing object, and its class's
    // name no message sent to `outer`.
    assert_refused(
        &in_method("outer Bank; foo"),
        "a cascade follows a message sent to its receiver (§5.4.4)",
        "syntax.cascade",
    );
    assert_refused(
        &in_method("self foo;"),
        "expected a message after `;`",
        "syntax.cascade",
    );
    assert_refused(
        &in_method("x foo; <-: 3"),
        "expected a message after `<-:` (§5.6)",
        "syntax.cascade",
    );
    assert_refused(
        &in_method("self <-:"),
        "expected a message after `<-:` (§5.6)",
        "syntax.eventual-send",
    );
    // A `<-:` no message follows is refused under the rule of the place
    // the message was expected: after `super`, `super`'s.
    assert_refused(
        &in_method("super <-:"),
        "`super` is followed by a message (§5.10)",
        "syntax.super",
    );
}

/// Each text a generated program found refused under another rule than
/// the book's grammar's, or accepted where it derives nothing: the
/// refusal is the label the PEG meets first.
// spec: syntax.expression
// spec: syntax.generic-keyword
// spec: syntax.type
// spec: syntax.outer.send
// spec: syntax.message-pattern
// spec: syntax.mixin-application
// spec: syntax.method
// spec: syntax.eventual-send
// spec: syntax.where-clause
// spec: syntax.lazy-slot
// spec: syntax.cascade
#[test]
fn a_generated_program_is_refused_where_the_book_s_grammar_refuses_it() {
    // `lazySlot /{L} method`: past `lazy` and a name the lazy slot throws,
    // and a method reading that throws too leaves the lazy slot's label.
    assert_refused(
        "class A = () ( lazy where { )",
        "expected Equals, found LeftBrace",
        "syntax.lazy-slot",
    );
    // A method that derives in full is still taken.
    assert!(ns_syntax::parse("class A = () ( lazy where { T :: arg 1 } = ( ) )").is_ok());
    // `!"<-:"^syntax.eventual-send` ends an expression: a `<-:` before a
    // keyword no message of the expression takes is refused there.
    assert_refused(
        &in_method("x at: 1 <-: put: 2"),
        "expected a message after `<-:` (§5.6)",
        "syntax.eventual-send",
    );
    assert_refused(
        &in_method("(at: 1 <-: put:)"),
        "expected a message after `<-:` (§5.6)",
        "syntax.eventual-send",
    );
    // A setter keyword right after a cascade's `;` begins no cascade
    // message: the cascade's label refuses it before the expression's
    // `!setterKeyword` is reached.
    assert_refused(
        &in_method("x foo; bar:: 1"),
        "expected a message after `;`",
        "syntax.cascade",
    );
    // `!setterKeyword^syntax.expression` ends a cascade too.
    assert_refused(
        &in_method("x foo; bar y:: 1"),
        "a setter send `name:: value` stands only at the start of an expression (§5.4.3)",
        "syntax.expression",
    );
    // A bound no type can begin derives no form of a where clause's
    // entry, and none throws: the entry's label refuses it.
    assert_refused(
        "class A = () ( m ^<Object> where { E <: } = ( ^1 ) )",
        "expected a bound after `<:` in a where clause's entry",
        "syntax.where-clause",
    );
    // `!setterKeyword^syntax.expression` follows an implicit receiver's
    // keyword message as it follows any other.
    assert_refused(
        &in_method("a: 1 x:: 2"),
        "a setter send `name:: value` stands only at the start of an expression (§5.4.3)",
        "syntax.expression",
    );
    // A generic keyword's `[` commits it after a `<-:` too: type arguments
    // that do not derive throw `syntax.type`.
    assert_refused(&in_method("<-: a ["), "expected a type", "syntax.type");
    assert_refused(&in_method("x <-: a [ ]"), "expected a type", "syntax.type");
    // The class an outer send names is no generic keyword: `outer A[T]: 1`
    // derives no statement.
    assert_refused(
        &in_method("outer A[T]: 1"),
        "expected `.` between statements",
        "syntax.method",
    );
    // A unary pattern's `!"<"` throws at the `<`, before the type after it
    // is read.
    assert_refused_exactly(
        "class A = () ( m < )",
        "a unary pattern's selector takes no type: a return type is written `^<Type>`",
        "syntax.message-pattern",
    );
    // A mixin application's second message is met by its own label,
    // `("." | classBody)^syntax.mixin-application`.
    assert_refused(
        "class A = Object <: B foo bar ()",
        "a superclass clause sends at most one message to the class it names (§6.1)",
        "syntax.mixin-application",
    );
}

/// A superclass clause's message is a message clause, which no `<-:`
/// begins (§5.4.2, §6.1): the clause ends before the `<-:`, and what must
/// follow it refuses it, under the clause's label or the mixin
/// application's. An argument in parentheses may still send
/// asynchronously.
// spec: syntax.inheritance-clause
// spec: syntax.mixin-application
// spec: syntax.eventual-send
#[test]
fn a_superclass_clause_s_message_is_never_asynchronous() {
    for clause in [
        "S <-: new",
        "S <-: + 1",
        "S <-: at: 1",
        "S <-: at[Object]: 1",
    ] {
        assert_refused(
            &format!("class A = {clause} ( ) ( )"),
            "expected LeftParenthesis, found EventualSendOperator",
            "syntax.inheritance-clause",
        );
    }
    assert_refused(
        "class A = S <: M <-: new.",
        "expected LeftParenthesis, found EventualSendOperator",
        "syntax.mixin-application",
    );
    assert!(ns_syntax::parse("class A = S new: (x <-: value) ( ) ( )").is_ok());
}

/// A superclass clause's unary message is a unary message, whose
/// selector no reserved word is.
// spec: syntax.reserved-word
#[test]
fn a_superclass_clause_s_unary_selector_is_no_reserved_word() {
    for (source, word) in [
        ("class A = S self ( ) ( )", "self"),
        ("class A = S [ X ] nil ( ) ( )", "nil"),
        ("class A = S <: M true .", "true"),
    ] {
        assert_refused(
            source,
            &format!("`{word}` is a reserved word and cannot be a message selector (§4.1)"),
            "syntax.reserved-word",
        );
    }
}

/// A module of most of the grammar's productions, every prefix and every
/// text with one token left out of which is refused or accepted with every
/// diagnostic naming a rule of the book -- `parse`'s and `parse_for_editor`'s,
/// whose recovery reports what `parse` reports and more.
// spec: syntax.peg
#[test]
fn every_diagnostic_of_a_broken_module_names_a_rule_of_the_book() {
    let module = indoc! {"
        Newspeak3
        'Category'
        class Root <[K]> new: x <Integer> = Object new <: Mixin new (
          || a = 1. b ::= 2. c <List[E]> ||
          a + 1.
        ) (
          public class Inner = Root new: 3 (
            | public d = 4. |
          ) (
            lazy e = 5.
          )
          private lazy f = 6.
          at: key <K> put: value ^<K> = (
            | t <Integer> |
            t:: key -> value.
            [:x <Integer> || s | s:: x. s] value: 1.
            {1. 2. -3}.
            <x: <y: ?z>>.
            self foo; bar: 2r101; <-: + 3.
            outer Root a.
            super at: #sym put: 'string'.
            ^t
          )
          pick[T]: x <T> or: y <T> ^<T> where { T <: Object :: arg 1 } = ( ^x )
          echo[R] ^<[:R | R]> = ( ^self make[Integer]: 3 )
        ) : (
          make = ( ^self new: 1 )
        )
    "};
    let rules = book_rules();
    assert!(
        ns_syntax::parse(module).is_ok(),
        "{:?}",
        ns_syntax::parse(module).err()
    );
    let check = |source: &str| {
        if let Err(diagnostics) = ns_syntax::parse(source) {
            assert_every_rule_in_the_book(source, &diagnostics, rules);
        }
        let editor = ns_syntax::parse_for_editor(source);
        assert_every_rule_in_the_book(source, &editor.diagnostics, rules);
    };
    for end in (0..module.len()).filter(|end| module.is_char_boundary(*end)) {
        check(&module[..end]);
    }
    let tokens = ns_syntax::lex(module).expect("the module lexes");
    for token in tokens
        .iter()
        .filter(|token| token.kind != ns_syntax::TokenKind::EndOfInput)
    {
        let mut source = module[..token.span.start as usize].to_string();
        source.push_str(&module[token.span.end as usize..]);
        check(&source);
    }
}

/// A code body standing alone, every prefix of it, each diagnostic naming a
/// rule of the book.
// spec: syntax.code-body
#[test]
fn every_diagnostic_of_a_broken_code_body_names_a_rule_of_the_book() {
    let body = "| t ::= 0. | t:: t + 1. [:x | x * 2] value: t. {t. -1}. ^t";
    let rules = book_rules();
    assert!(ns_syntax::parse_code_body(body, Dialect::Newspeak3).is_ok());
    for end in 0..body.len() {
        let source = &body[..end];
        if let Err(diagnostics) = ns_syntax::parse_code_body(source, Dialect::Newspeak3) {
            assert_every_rule_in_the_book(source, &diagnostics, rules);
        }
    }
}

/// Every rule a parser source names in a string -- the rule of a site no
/// text here reaches, a defensive `expect` among them, included -- is a
/// rule of the book, so that a refusal never names one by a typo.
// spec: syntax.peg
#[test]
fn every_rule_the_parser_names_is_a_rule_of_the_book() {
    let rules = book_rules();
    let mut directories = vec![std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/parser"
    ))];
    let mut sources = Vec::new();
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).expect("the parser's sources") {
            let path = entry.expect("a parser source").path();
            if path.is_dir() {
                directories.push(path);
            } else {
                sources.push(path);
            }
        }
    }
    let mut named = 0;
    for path in sources {
        let text = std::fs::read_to_string(&path).expect("a parser source");
        for prefix in ["\"syntax.", "\"lex."] {
            for (start, _) in text.match_indices(prefix) {
                let rest = &text[start + 1..];
                let Some(end) = rest.find('"') else {
                    continue;
                };
                let literal = &rest[..end];
                named += 1;
                assert!(
                    rules.contains(literal),
                    "{}: {literal} is no rule of the book",
                    path.display()
                );
            }
        }
    }
    assert!(named > 50, "the parser names its rules, {named} found");
}

/// A where clause's entry is a labeled choice among its three forms, so a
/// type's label thrown in the first does not refuse what the third
/// derives; and a block type's argument reads a keyword as a type primary
/// and `:` (decision 35). A broken statement's recovery stops only at a
/// member whose head derives, so it does not cascade.
// spec: syntax.where-clause
// spec: syntax.type
// spec: syntax.peg
#[test]
fn a_labeled_choice_refuses_nothing_a_later_alternative_derives() {
    for source in [
        "class A = () ( foo where { E <: A | B:: arg 1 } = ( ^1 ) )",
        "class A = () ( foo: x <[:A B: C]> = ( ^1 ) )",
        "class A = () ( foo: x <[:Class:Symbol]> = ( ^1 ) )",
    ] {
        if let Err(diagnostics) = ns_syntax::parse(source) {
            panic!("{source:?} is accepted, not {diagnostics:?}");
        }
    }
    let Err(diagnostics) = ns_syntax::parse("class A = () ( m = ( ^1. foo: 3 ) n = ( ^2 ) )")
    else {
        panic!("nothing follows a return");
    };
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
}

/// `languageId → ("class" | accessModifier) &(classCategory |
/// [accessModifier] "class" name) | !("class" | accessModifier) name`: an
/// identifier is the id; `class` or an access modifier only before a
/// category or the start of a class declaration.
// spec: syntax.compilation-unit
// spec: syntax.language-id
// spec: syntax.language-id.unknown
#[test]
fn a_language_id_is_read_as_its_production_says() {
    for source in [
        "Newspeak3 class A = () ()",
        "class class = () ()",
        "Newspeak3 'cat' class A = () ()",
    ] {
        if let Err(diagnostics) = ns_syntax::parse(source) {
            panic!("{source:?} is accepted, not {diagnostics:?}");
        }
    }
    assert_refused(
        "class class Root = () ()",
        "unknown language id `class`",
        "syntax.language-id.unknown",
    );
    assert_refused(
        "public class A = () ()",
        "unknown language id `public`",
        "syntax.language-id.unknown",
    );
}

/// An interpolation takes an expression between its head and its middle
/// or tail: one missing, or anything but `)` after it, is refused under
/// the interpolation's rule.
// spec: syntax.next.interpolation
#[test]
fn an_interpolation_is_refused_without_its_expression_or_its_close() {
    assert_refused(
        &in_next_class(r"method m { return 'a\()b' }"),
        "expected an expression, found StringTail",
        "syntax.next.interpolation",
    );
    assert_refused(
        &in_next_class(r"method m { return 'a\(x)\()b' }"),
        "expected an expression, found StringTail",
        "syntax.next.interpolation",
    );
    assert_refused(
        &in_next_class(r"method m { return 'a\(x 3)b' }"),
        "expected `)` to close the interpolation, found",
        "syntax.next.interpolation",
    );
    assert_refused(
        &in_next_class(r"method m { return 'a\(x. y)b' }"),
        "expected `)` to close the interpolation, found",
        "syntax.next.interpolation",
    );
}

/// A superclass clause's parenthesized receiver takes an expression, its
/// `)` and the class's name after it: each missing is refused under the
/// parenthesized receiver's rule.
// spec: syntax.next.inheritance-clause.parenthesized
#[test]
fn a_parenthesized_receiver_is_refused_without_its_parts() {
    assert_refused(
        &in_next_class("class W extends () Panel { } { }"),
        "expected an expression",
        "syntax.next.inheritance-clause.parenthesized",
    );
    assert_refused(
        &in_next_class("class W extends (a b { } { }"),
        "expected `)` to close the superclass clause's receiver",
        "syntax.next.inheritance-clause.parenthesized",
    );
    assert_refused(
        &in_next_class("class W extends (a b) { } { }"),
        "",
        "syntax.next.inheritance-clause.parenthesized",
    );
    assert_refused(
        &in_next_class("class W extends S with (a) { } { }"),
        "",
        "syntax.next.inheritance-clause.parenthesized",
    );
    // Newspeak3 has no parenthesized receiver: the parentheses are the
    // class header, and the name stands where the instance side begins.
    assert_refused(
        "Newspeak3\nclass A = () ( class W = (a b) Panel () () )",
        "expected the instance side's `( ... )` after the class header",
        "syntax.class-body",
    );
}

/// `members` as the instance side of a NewspeakNext class `A`.
fn in_next_class(members: &str) -> String {
    format!("NewspeakNext\nclass A {{}} {{ {members} }}")
}

/// NewspeakNext's class body is three groups in braces: a class written
/// in Newspeak3's parentheses is refused where the braces are expected,
/// every group's refusal under the class body's rule.
// spec: syntax.next.class-body
#[test]
fn a_newspeaknext_class_body_is_refused_in_parentheses() {
    assert_refused(
        "NewspeakNext\nclass A () ()",
        "expected LeftBrace, found LeftParenthesis",
        "syntax.next.class-declaration",
    );
    assert_refused(
        "NewspeakNext\nclass A {}",
        "expected the instance side's `{ ... }` after the class header (§6.3)",
        "syntax.next.class-body",
    );
    assert_refused(
        "NewspeakNext\nclass A {} {} : ()",
        "expected LeftBrace, found LeftParenthesis",
        "syntax.next.class-body",
    );
}

/// No `=` stands before a NewspeakNext method's body, and a body in
/// parentheses is none: `method foo = { }` and `method foo ( | t | )`
/// are refused where the method's `{` is expected.
// spec: syntax.next.method
#[test]
fn a_newspeaknext_method_is_refused_with_an_equals_or_parentheses() {
    assert_refused(
        &in_next_class("method foo = { }"),
        "expected LeftBrace, found Equals",
        "syntax.next.method",
    );
    assert_refused(
        &in_next_class("method foo ( | t | )"),
        "expected LeftBrace, found LeftParenthesis",
        "syntax.next.method",
    );
    assert_refused(
        "NewspeakNext\nclass A {} { method foo { return 1 ",
        "expected `}` to end the method body, found EndOfInput",
        "syntax.next.method",
    );
}

/// A NewspeakNext closure closes with its `}`, and a `]` in its body
/// closes nothing.
// spec: syntax.next.block
#[test]
fn a_newspeaknext_closure_is_refused_unclosed() {
    assert_refused(
        &in_next_class("method foo { return {:x | x ] }"),
        "expected `.` between statements, found RightBracket",
        "syntax.next.block",
    );
    assert_refused(
        &in_next_class("method foo { return {:x x} }"),
        "expected Bar, found Identifier",
        "syntax.next.block",
    );
}

/// A `)` ends a NewspeakNext closure's or method's body, as a `]` ends
/// a Newspeak3 method's: no statement begins at it, and the body's `}`
/// is refused there, the parse going on past it.
// spec: syntax.next.block
// spec: syntax.next.method
#[test]
fn a_newspeaknext_body_ends_at_a_parenthesis() {
    assert_refused(
        &in_next_class("method foo { return (x: {) }"),
        "expected RightBrace, found RightParenthesis",
        "syntax.next.block",
    );
    assert_refused(
        &in_next_class("method foo { x ) }"),
        "expected `}` to end the method body, found RightParenthesis",
        "syntax.next.method",
    );
    for text in [
        "NewspeakNext class a=(lazy a:{)()",
        "NewspeakNext class a=(a:{)()",
    ] {
        assert!(ns_syntax::parse(text).is_err(), "{text}");
        let _ = ns_syntax::parse_for_editor(text);
    }
}

/// `{1. 2}` is a closure in NewspeakNext, never a tuple, and a tuple's
/// brackets that do not close, or elements without a dot between them,
/// are refused under the tuple's rule.
// spec: syntax.next.tuple
#[test]
fn a_newspeaknext_tuple_is_refused_unclosed() {
    let Ok(body) =
        ns_syntax::parse_code_body("return {1. 2}", ns_syntax::ast::Dialect::NewspeakNext)
    else {
        panic!("`{{1. 2}}` is read");
    };
    let [statement] = &body.statements[..] else {
        panic!("one statement");
    };
    let ns_syntax::ast::StatementKind::Return(answered) = &statement.kind else {
        panic!("a return");
    };
    assert!(
        matches!(answered.kind, ns_syntax::ast::ExpressionKind::Block(_)),
        "`{{1. 2}}` is a closure"
    );
    assert_refused(
        &in_next_class("method foo { return [1. 2 }"),
        "expected `.` between a tuple's elements, found RightBrace",
        "syntax.next.tuple",
    );
    assert_refused(
        &in_next_class("method foo { return [1 2] }"),
        "expected `.` between a tuple's elements, found Number",
        "syntax.next.tuple",
    );
}

/// `[` after a name opens type arguments in NewspeakNext too, so a tuple
/// there is refused as type arguments are: `1` stands where a type
/// must.
// spec: syntax.next.type-arguments
#[test]
fn a_newspeaknext_bracket_after_a_name_is_read_as_type_arguments() {
    assert_refused(
        &in_next_class("method foo { return x [1. 2] }"),
        "expected a type -- a name, a block type, a tuple type or a type in parentheses -- found Number",
        "syntax.type",
    );
}

/// A NewspeakNext class header writes no `=`: an `=` after the name
/// begins the binary factory pattern `= S`, after which a message to `S`
/// stands where the class body's `{` is expected, and without its
/// instance side the class body is refused where that side's braces are
/// expected.
// spec: syntax.next.class-declaration
#[test]
fn a_newspeaknext_class_header_is_refused_with_an_equals() {
    assert_refused(
        "NewspeakNext\nclass A = S new { } { }",
        "expected LeftBrace, found Identifier",
        "syntax.next.class-declaration",
    );
    assert_refused(
        "NewspeakNext\nclass A = S { }",
        "expected the instance side's `{ ... }` after the class header (§6.3)",
        "syntax.next.class-body",
    );
    assert_refused(
        "NewspeakNext\nclass A foo bar { } { }",
        "expected LeftBrace, found Identifier",
        "syntax.next.class-declaration",
    );
}

/// `extends` takes a superclass clause, after which the class body or a
/// mixin application's `with` follows; NewspeakNext has no `<:`, so `<`
/// and `:` stand where they are expected.
// spec: syntax.next.inheritance-clause
#[test]
fn a_newspeaknext_superclass_clause_is_refused_without_its_body() {
    assert_refused(
        "NewspeakNext\nclass A extends S <: M { }",
        "expected LeftBrace, found LessThan",
        "syntax.next.inheritance-clause",
    );
    assert_refused(
        "NewspeakNext\nclass A extends 3 { } { }",
        "expected a name to name a superclass, found Number",
        "syntax.next.inheritance-clause",
    );
    assert_refused(
        "NewspeakNext\nclass B extends S.",
        "expected LeftBrace, found Dot",
        "syntax.next.inheritance-clause",
    );
    assert_refused(
        "NewspeakNext\nclass A extends S foo bar { } { }",
        "a superclass clause sends at most one message to the class it names (§6.1)",
        "syntax.next.inheritance-clause",
    );
}

/// `with` takes a mixin's clause, after which a `.`, the class body or
/// another `with` follows; a `<-:` before `with` begins no message.
// spec: syntax.next.mixin-application
// spec: syntax.next.inheritance-clause
#[test]
fn a_newspeaknext_mixin_application_is_refused_without_its_clause_or_end() {
    assert_refused(
        "NewspeakNext\nclass A extends S with 3 { }",
        "expected a name to name a superclass, found Number",
        "syntax.next.mixin-application",
    );
    assert_refused(
        "NewspeakNext\nclass A extends S with M",
        "expected LeftBrace, found EndOfInput",
        "syntax.next.mixin-application",
    );
    assert_refused(
        "NewspeakNext\nclass A extends S new: a <-: with M { } { }",
        "expected LeftBrace, found EventualSendOperator",
        "syntax.next.inheritance-clause",
    );
}

/// `object` before a `{` or `extends` begins a NewspeakNext object literal,
/// which ns-next does not parse: it is refused where it stands, wherever
/// an operand begins. Before anything else `object` is a name, refused
/// only where a name is.
// spec: syntax.next.unreserved-word
// spec: syntax.gap.object-literal
#[test]
fn a_newspeaknext_object_literal_is_refused_as_a_gap() {
    assert_refused(
        &in_next_class("method m { return object { } { } }"),
        "object literals are not supported (§5.1.10)",
        "syntax.gap.object-literal",
    );
    assert_refused(
        &in_next_class("method m { return object extends P with M { } { } }"),
        "object literals are not supported (§5.1.10)",
        "syntax.gap.object-literal",
    );
    assert_refused(
        &in_next_class("method m { return 3 + object { } { } }"),
        "object literals are not supported (§5.1.10)",
        "syntax.gap.object-literal",
    );
    assert_refused(
        "NewspeakNext\nclass A extends S new: object { } { }",
        "object literals are not supported (§5.1.10)",
        "syntax.gap.object-literal",
    );
}

/// After a superclass clause's one message a `with` begins a mixin
/// application even before a `{`, refused there as a `with` followed by no
/// clause; only a clause without a message sends it `with`.
// spec: syntax.next.unreserved-word
// spec: syntax.next.mixin-application
// spec: syntax.type
#[test]
fn a_with_after_a_clauses_message_begins_a_mixin_application() {
    assert_refused(
        "NewspeakNext\nclass A extends S new with { } { }",
        "expected a name to name a superclass, found LeftBrace",
        "syntax.next.mixin-application",
    );
    // A generic keyword commits at its `[`, a `with`'s too.
    let Err(diagnostics) = ns_syntax::parse("NewspeakNext\nclass A extends S with [ (x ] { } { }")
    else {
        panic!("type arguments that do not derive are refused");
    };
    assert_eq!(diagnostics[0].rule, "syntax.type");
}

/// A reserved word is refused as a superclass's name after the
/// parenthesized receiver and as a unary message in a mixin application's
/// message, as it is anywhere a name or a selector stands.
// spec: syntax.reserved-word
// spec: syntax.next.inheritance-clause.parenthesized
#[test]
fn a_reserved_word_is_refused_in_a_newspeaknext_clause() {
    assert_refused(
        "NewspeakNext\nclass A extends (a) true { } { }",
        "`true` is a reserved word",
        "syntax.reserved-word",
    );
    assert_refused(
        &in_next_class("class B extends S with M at: super outer."),
        "`outer` is a reserved word",
        "syntax.reserved-word",
    );
}

/// `object` before anything but a `{` or `extends` is a name, refused only
/// where any name is: `object := 1` as `x := 1`.
// spec: syntax.next.unreserved-word
#[test]
fn a_newspeaknext_object_is_refused_only_where_a_name_is() {
    let refusals = |name: &str| {
        let Err(diagnostics) =
            ns_syntax::parse(&in_next_class(&format!("method m {{ {name} := 1 }}")))
        else {
            panic!("{name} := 1 is refused");
        };
        (diagnostics[0].rule, diagnostics[0].message.clone())
    };
    assert_eq!(refusals("object"), refusals("x"));
    assert_ne!(refusals("object").0, "syntax.gap.object-literal");
}

/// A NewspeakNext type, a class's §6 type parameters and a pattern literal
/// close at the token `>` alone: a `>` touching the special characters
/// after it is a binary selector, refused where the `>` is expected and
/// named as written, the `>` to be written apart.
// spec: syntax.next.closing-angle
#[test]
fn a_newspeaknext_closing_angle_is_never_split() {
    assert_refused_exactly(
        "NewspeakNext\nclass A { | count <Integer>= 1. | } { }",
        "`>=` closes no type in NewspeakNext, whose closing `>` stands apart: write `> =`",
        "syntax.next.closing-angle",
    );
    assert_refused_exactly(
        &in_next_class("method m { | t <T>| return t }"),
        "`>|` closes no type in NewspeakNext, whose closing `>` stands apart: write `> |`",
        "syntax.next.closing-angle",
    );
    assert_refused_exactly(
        &in_next_class("method m { return <x: <y: 1>> }"),
        "`>>` closes no pattern in NewspeakNext, whose closing `>` stands apart: write `> >`",
        "syntax.next.closing-angle",
    );
    assert_refused_exactly(
        "NewspeakNext\nclass M <[K]>= { } { }",
        "`>=` closes no type parameters in NewspeakNext, whose closing `>` stands apart: \
         write `> =`",
        "syntax.next.closing-angle",
    );
}

/// A NewspeakNext closing `>` missing before anything but a binary
/// selector that begins with `>` is refused as Newspeak3's is.
// spec: syntax.next.closing-angle
#[test]
fn a_newspeaknext_closing_angle_missing_otherwise_names_what_stands_there() {
    assert_refused(
        &in_next_class("method m { return <x: 1 }"),
        "expected `>` to close the pattern, found RightBrace",
        "syntax.next.closing-angle",
    );
    assert_refused(
        &in_next_class("method m -> <Integer = { return 1 }"),
        "expected `>` to close the type, found Equals",
        "syntax.next.closing-angle",
    );
}

/// NewspeakNext has no `<:`: a type parameter's bound follows `satisfies`,
/// and `<` and `:` after a parameter's name are refused where its list's
/// `,` or `]` is expected.
// spec: syntax.next.type-parameters
#[test]
fn a_newspeaknext_type_parameter_takes_no_mixin_operator() {
    assert_refused(
        "NewspeakNext\nclass A[K <: C] { } { }",
        "expected `]` to close the type parameters, found LessThan",
        "syntax.next.type-parameters",
    );
    assert_refused(
        "NewspeakNext\nclass A[K satisfies] { } { }",
        "expected a type",
        "syntax.type",
    );
    assert_refused(
        "NewspeakNext\nclass M <[K]>[E] { } { }",
        "a class takes its type parameters in one form",
        "syntax.next.class-declaration",
    );
}

/// A NewspeakNext where clause's bound follows `satisfies`, never `<:`.
// spec: syntax.next.where-clause
#[test]
fn a_newspeaknext_where_clause_takes_no_mixin_operator() {
    assert_refused(
        &in_next_class("method m -> <E> where { E <: B:: arg 1 } { return nil }"),
        "expected `::` before a where clause's inference expression",
        "syntax.next.where-clause",
    );
    assert_refused(
        &in_next_class("method m -> <E> where { E satisfies B:: nil } { return nil }"),
        "expected an inference expression",
        "syntax.next.where-clause",
    );
}

/// A NewspeakNext tuple type closes with its `]` and a block type with its
/// `}`; Newspeak3's brackets for them are refused there.
// spec: syntax.next.type
#[test]
fn a_newspeaknext_tuple_or_block_type_is_refused_unclosed() {
    assert_refused(
        &in_next_class("method m -> <[A. B}> { return nil }"),
        "expected `]` to close the tuple type, found RightBrace",
        "syntax.next.type",
    );
    assert_refused(
        &in_next_class("method m -> <{:A | R]> { return nil }"),
        "expected `}` to close the block type, found RightBracket",
        "syntax.next.type",
    );
    assert_refused(
        &in_next_class("method m -> <[:A | R]> { return nil }"),
        "expected `]` to close the tuple type, found Colon",
        "syntax.next.type",
    );
}

/// A block type's parameter list whose last type ends in a keyword no type
/// follows derives nothing and gives way to the closing brace, expected at
/// the list's first `:`, as the reference parser's optional part does.
// spec: syntax.next.type
#[test]
fn a_newspeaknext_block_type_refuses_a_keyword_without_its_next_type() {
    assert_refused(
        &in_next_class("method m: p <{:at:}> { return p }"),
        "expected `}` to close the block type, found Colon",
        "syntax.next.type",
    );
}

/// A selector's type parameters that are no names are refused under the
/// label the generic keyword's type arguments, tried first, throw: in
/// NewspeakNext a block type's closing brace.
// spec: syntax.next.type
// spec: syntax.message-pattern
#[test]
fn a_newspeaknext_selectors_type_parameters_refuse_as_type_arguments_do() {
    assert_refused(
        &in_next_class("method of[{:A] { }"),
        "expected `}` to close the block type, found RightBracket",
        "syntax.next.type",
    );
}

/// A NewspeakNext `||` is one token, never two `|`: where one `|` is
/// expected it is refused, named as written, and two `|` apart never
/// delimit a simultaneous section.
// spec: syntax.next.vertical-bar
// spec: syntax.next.block
// spec: syntax.next.slot-section
#[test]
fn a_newspeaknext_double_bar_is_never_two_bars() {
    let one_bar = "`||` stands where one `|` is expected: NewspeakNext reads `||` as one \
                   token, never as two `|`";
    assert_refused_exactly(
        &in_next_class("method m { return {:x || t | t} }"),
        one_bar,
        "syntax.next.block",
    );
    assert_refused_exactly(
        &in_next_class("method m { | t || return t }"),
        one_bar,
        "syntax.next.slot-section",
    );
    assert_refused_exactly(
        "NewspeakNext\nclass A { || a = 1. | } { }",
        "`|` stands where `||` ends a simultaneous slot section: NewspeakNext writes \
         it as the one token `||`, never as two `|`",
        "syntax.next.slot-section",
    );
    assert_refused_exactly(
        &in_next_class("method m { || a = 1. 3 }"),
        "expected a slot name or `||` to end the simultaneous slot section, found Number",
        "syntax.next.slot-section",
    );
    assert_refused(
        "NewspeakNext\nclass A { | | a | | } { }",
        "expected `.` between initializer expressions (§6.3)",
        "syntax.next.class-body",
    );
    assert_refused(
        &in_next_class("method m { | | a | | return a }"),
        "expected `.` between statements, found Bar",
        "syntax.next.method",
    );
}

/// Newspeak3 still reads a `||` where a `|` is expected as two bars.
// spec: syntax.vertical-bar
#[test]
fn a_newspeak3_double_bar_is_still_two_bars_where_a_bar_is_expected() {
    assert_accepted("class A = () ( m = ( ^[:x || t | t] ) )");
    assert_accepted("class A = ( | | a = 1. | | ) ( )");
}

/// `source` is refused, its first diagnostic under `rule` and starting
/// where `place` -- its first occurrence after `after` -- starts.
fn assert_refused_at(source: &str, after: &str, place: &str, rule: &str) {
    let Err(diagnostics) = ns_syntax::parse(source) else {
        panic!("{source:?} is refused");
    };
    let from = source.find(after).expect("the text holds the anchor") + after.len();
    let start = from
        + source[from..]
            .find(place)
            .expect("the text holds the place");
    let first = &diagnostics[0];
    assert_eq!(first.rule, rule, "{source:?}: {:?}", first.message);
    assert_eq!(
        first.span.start as usize, start,
        "{source:?}: {:?}",
        first.message
    );
    assert_every_rule_in_the_book(source, &diagnostics, book_rules());
}

/// Without its word no NewspeakNext method begins: a pattern and a body,
/// with or without an access modifier, named `class` or `lazy`, on either
/// side, is no member, refused where the side's `}` is expected.
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn a_member_without_its_word_is_no_member() {
    for (members, place) in [
        ("foo { }", "foo"),
        ("private foo { }", "private"),
        ("class { return 1 }", "class"),
        ("lazy { return 1 }", "lazy"),
    ] {
        assert_refused_at(
            &in_next_class(members),
            "class A {} {",
            place,
            "syntax.next.class-body",
        );
    }
    assert_refused_at(
        "NewspeakNext\nclass A {} {} : { new { } }",
        ": {",
        "new",
        "syntax.next.class-body",
    );
}

/// The word `method` commits the member: a pattern missing after it, a
/// modifier after it rather than before, and anything but the body's `{`
/// after the pattern are refused under the method's rule.
// spec: syntax.next.method
#[test]
fn the_word_method_commits_the_member() {
    for (members, place) in [
        ("method { }", "{"),
        ("method private foo { }", "foo"),
        ("method foo bar { }", "bar"),
    ] {
        assert_refused_at(
            &in_next_class(members),
            "class A {} {",
            place,
            "syntax.next.method",
        );
    }
}

/// An object literal's methods take the word as a class's do: a literal
/// written so is refused under its gap alone.
// spec: syntax.next.method
// spec: syntax.gap.object-literal
#[test]
fn an_object_literals_methods_take_the_word() {
    let Err(diagnostics) = ns_syntax::parse(&in_next_class(
        "method m { return object {} { method a { return 1 } } }",
    )) else {
        panic!("an object literal is refused");
    };
    let rules: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.rule)
        .collect();
    assert_eq!(rules, ["syntax.gap.object-literal"]);
}

/// The word `return` commits the statement: an expression missing after
/// it -- the body's end, a `.`, a closure's end or another `return` -- is
/// refused under the return's rule where it is expected.
// spec: syntax.next.return
#[test]
fn a_return_needs_its_expression() {
    for (members, place) in [
        ("method m { return }", "}"),
        ("method m { return. }", "."),
        ("method m { {return} }", "} }"),
        ("method m { return return 1 }", "return 1"),
    ] {
        assert_refused_at(
            &in_next_class(members),
            "method m { ",
            place,
            "syntax.next.return",
        );
    }
}

/// `return` is no primary's name in NewspeakNext: inside parentheses and
/// as a keyword's argument it is refused under the primary's rule.
// spec: syntax.primary
// spec: syntax.next.return
#[test]
fn return_is_no_primary() {
    assert_refused_at(
        &in_next_class("method m { return (return 1) }"),
        "(",
        "return",
        "syntax.primary",
    );
    assert_refused_at(
        &in_next_class("method m { x foo: return }"),
        "foo: ",
        "return",
        "syntax.primary",
    );
}

/// A generic keyword sent with no receiver before it never names
/// `return` in NewspeakNext: at a statement's start the word begins a
/// return, which takes the tuple `[Integer]` and leaves the `:` where
/// the method's `}` is expected; elsewhere `return` is a primary's name,
/// refused where the expression is expected, after `<-:` too.
// spec: syntax.next.return
// spec: syntax.reserved-word
#[test]
fn return_names_no_generic_keyword_without_a_receiver() {
    assert_refused_at(
        &in_next_class("method m { return[Integer]: 3 }"),
        "[Integer]",
        ":",
        "syntax.next.method",
    );
    assert_refused_at(
        &in_next_class("method m { (return[Integer]: 3) }"),
        "(",
        "return",
        "syntax.primary",
    );
    assert_refused_at(
        &in_next_class("method m { x:: return[Integer]: 3 }"),
        "x:: ",
        "return",
        "syntax.next.method",
    );
    assert_refused_at(
        &in_next_class("method m { <-: return[Integer]: 3 }"),
        "method m { ",
        "<-:",
        "syntax.next.method",
    );
}

/// No binary operator takes `return` as its operand in NewspeakNext: the
/// messages end before the operator, which is refused where the
/// statement's end is expected, as before a `)`; a cascade's binary
/// message so ended leaves the cascade without its message.
// spec: syntax.next.return
// spec: syntax.cascade
#[test]
fn return_begins_no_operand() {
    assert_refused_at(
        &in_next_class("method m { a - return }"),
        "method m { a ",
        "-",
        "syntax.next.method",
    );
    assert_refused_at(
        &in_next_class("method m { x foo; - return }"),
        "foo; ",
        "-",
        "syntax.cascade",
    );
}

/// Of NewspeakNext's reserved words only `return` names no generic
/// keyword sent with no receiver: `self[T]: x`, `nil[T]: x` and the
/// others are sends to the implicit receiver as in Newspeak3, while
/// `return[T]: x` begins a return.
// spec: syntax.next.return
// spec: syntax.reserved-word
// spec: syntax.implicit-keyword-send
#[test]
fn only_return_names_no_generic_keyword_without_a_receiver() {
    for word in ["self", "super", "outer", "true", "false", "nil"] {
        let source = in_next_class(&format!("method m {{ {word}[Integer]: 3 }}"));
        assert!(
            ns_syntax::parse(&source).is_ok(),
            "{source:?} is a generic keyword send"
        );
    }
    assert_refused_at(
        &in_next_class("method m { return[Integer]: 3 }"),
        "[Integer]",
        ":",
        "syntax.next.method",
    );
}

/// The arrow commits the return type: a type missing after it is refused
/// under the return type's rule, and `-><`, one binary selector, is no
/// arrow, refused where the body's `{` is expected.
// spec: syntax.next.return-type
// spec: syntax.next.method
#[test]
fn an_arrow_needs_its_type() {
    assert_refused_at(
        &in_next_class("method foo -> { }"),
        "-> ",
        "{",
        "syntax.next.return-type",
    );
    assert_refused_at(
        &in_next_class("method foo -><Integer> { }"),
        "foo ",
        "-><",
        "syntax.next.method",
    );
}
