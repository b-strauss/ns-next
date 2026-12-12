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
        let Some(rule) = diagnostic.rule else {
            panic!("{source:?}: {:?} names no rule", diagnostic.message);
        };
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
    assert_eq!(first.rule, Some(rule), "{source:?}: {:?}", first.message);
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
    assert_eq!(diagnostic.rule, Some(rule), "{source:?}: {message:?}");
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
        "syntax.class-declaration",
    );
    assert_refused(
        "class 3 = () ()",
        "expected a name to name a class",
        "syntax.class-declaration",
    );
    assert_refused(
        "class nil = () ()",
        "`nil` is a reserved word and cannot name a class",
        "syntax.reserved-word",
    );
}

// spec: syntax.class-declaration
// spec: syntax.message-pattern
// spec: syntax.inheritance-clause
// spec: syntax.class-body
#[test]
fn a_class_declaration_is_refused_under_the_production_that_fails() {
    assert_refused(
        "class A () ()",
        "expected a name to be a message selector",
        "syntax.message-pattern",
    );
    assert_refused_later(
        "class A () ()",
        "expected Equals",
        "syntax.class-declaration",
    );
    assert_refused(
        "class A = 3 () ()",
        "expected a name to name a superclass",
        "syntax.inheritance-clause",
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
        "syntax.class-body",
    );
    assert_refused(
        "class A = ()",
        "expected the instance side's `( ... )` after the class header (§6.3)",
        "syntax.class-body",
    );
    assert_refused(
        "class A = () ( m = ( ^1 )",
        "expected RightParenthesis, found EndOfInput",
        "syntax.class-body",
    );
    assert_refused(
        "class A = () () : m",
        "expected LeftParenthesis, found Identifier",
        "syntax.class-body",
    );
    assert_refused(
        "class A = () () : ( m = ( ^1 )",
        "expected RightParenthesis, found EndOfInput",
        "syntax.class-body",
    );
    assert_refused_later(
        "class A = ( ()",
        "expected RightParenthesis, found EndOfInput",
        "syntax.class-body",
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
        "syntax.primary",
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
        "class A = () ( m = ( | 3 | ^1 ) )",
        "expected a slot name",
        "syntax.slot-definition",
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
        "syntax.statements",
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
    // `[R` as type arguments, whose `]` is the first expectation that
    // fails at the `=` (decision 36).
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
        "syntax.statements",
    );
    assert_refused(
        &in_method("^ )"),
        "expected an expression, found RightParenthesis",
        "syntax.primary",
    );
    assert_refused(
        "class A = () ( m = ( ^ public n = ( ^1 ) ) )",
        "expected an expression, found Public",
        "syntax.primary",
    );
    let Err(diagnostics) = ns_syntax::parse_code_body("count ) foo", Dialect::Newspeak3) else {
        panic!("a closing parenthesis ends no code body standing alone");
    };
    assert!(
        diagnostics[0]
            .message
            .starts_with("expected the end of the code"),
        "{diagnostics:?}"
    );
    assert_eq!(diagnostics[0].rule, Some("syntax.code-body"));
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
        "syntax.block",
    );
    assert_refused(
        &in_method("[:x | x"),
        "expected RightBracket, found RightParenthesis",
        "syntax.block",
    );
    assert_refused(
        &in_method("<x: 1"),
        "expected GreaterThan, found RightParenthesis",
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
    assert_refused(
        &in_method("self foo;"),
        "expected a message after `;`",
        "syntax.cascade",
    );
    assert_refused(
        &in_method("self <-:"),
        "expected a message after `<-:` (§5.6)",
        "syntax.eventual-send",
    );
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
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/src/parser");
    let mut named = 0;
    for entry in std::fs::read_dir(directory).expect("the parser's sources") {
        let path = entry.expect("a parser source").path();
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
