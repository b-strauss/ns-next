//! The converter between Newspeak3 and NewspeakNext
//! (`r[syntax.next.conversion]`): what each direction writes, what it
//! refuses and where, and every module of the repository converted to
//! NewspeakNext and back saying what it said.

use std::path::{Path, PathBuf};

use indoc::indoc;
use ns_syntax::ast::{Anchor, Dialect, Identifier, Module};
use ns_syntax::span::Span;
use ns_syntax::{convert, convert_source, parse};

/// `source` converted to `to`, or a panic naming the refusals.
fn converted(source: &str, target: Dialect) -> String {
    convert_source(source, target).unwrap_or_else(|refusals| {
        let described: Vec<String> = refusals
            .iter()
            .map(|refusal| format!("{} ({})", refusal.message, refusal.rule))
            .collect();
        panic!("{source:?} converts, but: {described:?}")
    })
}

/// The refusals of converting `source` to `to`, each as its rule and the
/// text it stands on.
fn refusals(source: &str, target: Dialect) -> Vec<(&'static str, String)> {
    match convert_source(source, target) {
        Ok(converted) => panic!("{source:?} is refused, but converts to {converted:?}"),
        Err(refusals) => refusals
            .iter()
            .map(|refusal| (refusal.rule, refusal.span.text(source).to_string()))
            .collect(),
    }
}

/// The refusals of converting `source` to `target`, each as its rule and
/// the line and column, from 1, it starts at.
fn refused_places(source: &str, target: Dialect) -> Vec<(&'static str, usize, usize)> {
    match convert_source(source, target) {
        Ok(converted) => panic!("{source:?} is refused, but converts to {converted:?}"),
        Err(refusals) => refusals
            .iter()
            .map(|refusal| {
                let before = &source[..refusal.span.start as usize];
                let line = before.matches('\n').count() + 1;
                let column = before.len() - before.rfind('\n').map_or(0, |index| index + 1) + 1;
                (refusal.rule, line, column)
            })
            .collect(),
    }
}

/// A Newspeak3 module whose root's method `test` answers `expression`.
fn newspeak3_answering(expression: &str) -> String {
    format!("Newspeak3\nclass A = () (\n  test = (\n    ^{expression}.\n  )\n)\n")
}

/// The NewspeakNext module `newspeak3_answering` converts to.
fn next_answering(expression: &str) -> String {
    format!("NewspeakNext\nclass A {{}} {{\n  method test {{\n    return {expression}.\n  }}\n}}\n")
}

/// A one-line string's NewspeakNext spelling.
fn to_next_string(spelling: &str) -> String {
    let next = converted(&newspeak3_answering(spelling), Dialect::NewspeakNext);
    next.strip_prefix("NewspeakNext\nclass A {} {\n  method test {\n    return ")
        .and_then(|rest| rest.strip_suffix(".\n  }\n}\n"))
        .unwrap_or_else(|| panic!("an answered expression: {next:?}"))
        .to_string()
}

/// A NewspeakNext expression's Newspeak3 spelling.
fn to_newspeak3_expression(expression: &str) -> String {
    let newspeak3 = converted(&next_answering(expression), Dialect::Newspeak3);
    newspeak3
        .strip_prefix("Newspeak3\nclass A = () (\n  test = (\n    ^")
        .and_then(|rest| rest.strip_suffix(".\n  )\n)\n"))
        .unwrap_or_else(|| panic!("an answered expression: {newspeak3:?}"))
        .to_string()
}

/// `newspeak3` converts to `next` and back, each written in the
/// printer's layout.
fn assert_converts_both_ways(newspeak3: &str, next: &str) {
    let newspeak3 = ns_syntax::format(newspeak3).expect("the Newspeak3 module parses");
    let next = ns_syntax::format(next).expect("the NewspeakNext module parses");
    assert_eq!(converted(&newspeak3, Dialect::NewspeakNext), next);
    assert_eq!(converted(&next, Dialect::Newspeak3), newspeak3);
}

// spec: syntax.next.conversion
// spec: lex.next.string
// spec: lex.next.string.raw
// spec: lex.next.string.multi-line
#[test]
fn strings_go_over_readably() {
    assert_eq!(to_next_string("'plain'"), "'plain'");
    assert_eq!(to_next_string("\"double\""), "\"double\"");
    assert_eq!(to_next_string("'it''s'"), "\"it's\"");
    assert_eq!(to_next_string("'say \"hi\" it''s'"), "'say \"hi\" it\\'s'");
    assert_eq!(to_next_string("'C:\\temp'"), "r'C:\\temp'");
    assert_eq!(to_next_string("'C:\\it''s'"), "r\"C:\\it's\"");
    assert_eq!(to_next_string("'\\''\"'"), "r#\"\\'\"\"#");
    // Newspeak3's one-character string `"` opens a multi-line string in
    // NewspeakNext.
    assert_eq!(to_next_string("\"\"\""), "'\"'");
    let lines = converted(&newspeak3_answering("'one\ntwo'"), Dialect::NewspeakNext);
    assert!(
        lines.contains("return \"\"\"\none\ntwo\n\"\"\"."),
        "{lines}"
    );
    let both = converted(
        &newspeak3_answering("'C:\\one\ntwo'"),
        Dialect::NewspeakNext,
    );
    assert!(
        both.contains("return r\"\"\"\nC:\\one\ntwo\n\"\"\"."),
        "{both}"
    );
    // Each string reads back as the value it had.
    for source in [
        newspeak3_answering("'it''s'"),
        newspeak3_answering("'C:\\one\ntwo'"),
        newspeak3_answering("'say \"\"\" \\ it''s\ntwo'"),
        newspeak3_answering("#'it''s\\'"),
    ] {
        let before = parse(&source).expect("parses").without_positions();
        let next = converted(&source, Dialect::NewspeakNext);
        let back = parse(&converted(&next, Dialect::Newspeak3)).expect("reparses");
        assert_eq!(values(&before), values(&back), "{source:?} over {next:?}");
    }
}

/// The values of the strings and symbols of `module`'s `test`, in order.
fn values(module: &Module) -> Vec<String> {
    let debug = format!("{module:#?}");
    debug
        .lines()
        .filter_map(|line| line.trim().strip_prefix("value: "))
        .map(str::to_string)
        .collect()
}

// spec: syntax.next.conversion
// spec: lex.next.string.escape
#[test]
fn escapes_come_back_as_characters() {
    assert_eq!(to_newspeak3_expression("\"it's\""), "'it''s'");
    assert_eq!(to_newspeak3_expression("'a\\tb'"), "'a\tb'");
    assert_eq!(to_newspeak3_expression("'\\u{48}i'"), "'Hi'");
    assert_eq!(to_newspeak3_expression("'back\\\\slash'"), "'back\\slash'");
    assert_eq!(to_newspeak3_expression("r'C:\\temp'"), "'C:\\temp'");
    assert_eq!(to_newspeak3_expression("#'it\\'s'"), "#'it''s'");
    assert_eq!(to_newspeak3_expression("'line\\nbreak'"), "'line\nbreak'");
}

// spec: syntax.next.conversion
#[test]
fn an_invisible_code_point_is_refused_going_to_newspeak3() {
    for (escape, code) in [
        ("\\0", "U+0000"),
        ("\\r", "U+000D"),
        ("\\u{202E}", "U+202E"),
    ] {
        let source = next_answering(&format!("'a{escape}b'"));
        assert_eq!(
            refusals(&source, Dialect::Newspeak3),
            vec![("syntax.next.conversion", format!("'a{escape}b'"))],
        );
        let message = convert_source(&source, Dialect::Newspeak3)
            .expect_err("refused")
            .remove(0)
            .message;
        assert!(message.contains(code), "{message}");
    }
    // A symbol and an interpolation's text are strings as well.
    assert_eq!(
        refusals(&next_answering("#'\\u{200B}'"), Dialect::Newspeak3),
        vec![("syntax.next.conversion", "#'\\u{200B}'".to_string())],
    );
    let interpolated = refusals(&next_answering("\"a\\u{FEFF}\\(1)\""), Dialect::Newspeak3);
    assert_eq!(interpolated.len(), 1);
    assert_eq!(interpolated[0].0, "syntax.next.conversion");
    // A tab and a line feed stand as they are.
    assert_eq!(to_newspeak3_expression("'a\\tb'"), "'a\tb'");
    // A variation selector after a visible character and a zero width
    // joiner between two shape what an emoji shows, and stand as they
    // are: a red heart, a family, a heart on fire.
    for emoji in [
        "\u{2764}\u{FE0F}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "\u{2764}\u{FE0F}\u{200D}\u{1F525}",
        "\u{845B}\u{E0100}",
    ] {
        assert_eq!(
            to_newspeak3_expression(&format!("'{emoji}'")),
            format!("'{emoji}'")
        );
    }
    // Alone, at a string's end or after a space they shape nothing.
    for (spelling, code) in [
        ("'\u{FE0F}a'", "U+FE0F"),
        ("'a \u{FE0F}'", "U+FE0F"),
        ("'\u{2764}\u{FE0F}\u{FE0F}'", "U+FE0F"),
        ("'a\u{200D}'", "U+200D"),
        ("'\u{200D}a'", "U+200D"),
        ("'a\u{200D} '", "U+200D"),
        ("'a\u{202E}b'", "U+202E"),
    ] {
        let source = next_answering(spelling);
        assert_eq!(
            refusals(&source, Dialect::Newspeak3),
            vec![("syntax.next.conversion", spelling.to_string())],
        );
        let message = convert_source(&source, Dialect::Newspeak3)
            .expect_err("refused")
            .remove(0)
            .message;
        assert!(message.contains(code), "{spelling}: {message}");
    }
}

// spec: syntax.next.conversion
// spec: lex.next.number.separator
// spec: lex.next.number.prefix
// spec: syntax.next.type-parameters
#[test]
fn numbers_and_bounds_convert() {
    assert_eq!(to_newspeak3_expression("0x1F"), "16r1F");
    assert_eq!(to_newspeak3_expression("0o17"), "8r17");
    assert_eq!(to_newspeak3_expression("0b1010"), "2r1010");
    assert_eq!(to_newspeak3_expression("1_000_000"), "1000000");
    assert_eq!(to_newspeak3_expression("-0x1F"), "16r-1F");
    assert_eq!(to_newspeak3_expression("1_000.5e1_0"), "1000.5e10");
    assert_eq!(to_next_string("16r1F"), "16r1F");
    assert_eq!(to_next_string("-3.5e2"), "-3.5e2");
    let bounded = indoc! {"
        Newspeak3
        class A[T <: Object] = () (
          first = (
            ^nil
          )
        )
    "};
    assert_converts_both_ways(
        bounded,
        indoc! {"
            NewspeakNext
            class A[T satisfies Object] {} {
              method first {
                return nil
              }
            }
        "},
    );
}

// spec: syntax.next.conversion
// spec: syntax.next.inheritance-clause.parenthesized
// spec: syntax.gap.object-literal
// spec: syntax.next.inheritance-clause
// spec: syntax.next.class-declaration
// spec: syntax.access-modifier
#[test]
fn what_has_no_form_is_refused_with_its_place() {
    let parenthesized = indoc! {"
        NewspeakNext
        class A extends (Object) S {} {
        }
    "};
    assert_eq!(
        refusals(parenthesized, Dialect::Newspeak3),
        vec![(
            "syntax.next.inheritance-clause.parenthesized",
            "(Object)".to_string()
        )],
    );
    let mixin = indoc! {"
        NewspeakNext
        class A extends Object with (M) N {} {
        }
    "};
    assert_eq!(
        refusals(mixin, Dialect::Newspeak3),
        vec![(
            "syntax.next.inheritance-clause.parenthesized",
            "(M)".to_string()
        )],
    );
    // A unary `with` in a Newspeak3 superclass clause has a NewspeakNext
    // form only right before the class body.
    let with_before_mixin = indoc! {"
        Newspeak3
        class A = Object with <: M (
        ) (
        )
    "};
    assert_eq!(
        refusals(with_before_mixin, Dialect::NewspeakNext),
        vec![("syntax.next.inheritance-clause", "with".to_string())],
    );
    let with_last = indoc! {"
        Newspeak3
        class A = Object with (
        ) (
        )
    "};
    assert_converts_both_ways(with_last, "NewspeakNext class A extends Object with {} {}");
    assert_converts_both_ways(
        "Newspeak3 class A = Object new: x with () ()",
        "NewspeakNext class A extends Object new: x with {} {}",
    );
    // `outer with` names an enclosing class `with` in both dialects.
    assert_converts_both_ways(
        "Newspeak3 class A = () ( class B = Object <: M at: outer with () () )",
        "NewspeakNext class A {} { class B extends Object with M at: outer with {} {} }",
    );
    assert_eq!(
        refusals("class A = Object with[T] () ()", Dialect::NewspeakNext),
        vec![("syntax.next.inheritance-clause", "with[T]".to_string())],
    );
    assert_eq!(
        refusals("class A extends ^<A> = () ()", Dialect::NewspeakNext),
        vec![("syntax.next.class-declaration", "extends".to_string())],
    );
    // A factory `extends` before anything but the class body.
    let factory = indoc! {"
        Newspeak3
        class A extends = Object (
        ) (
        )
    "};
    assert_eq!(
        refusals(factory, Dialect::NewspeakNext),
        vec![("syntax.next.class-declaration", "extends".to_string())],
    );
    assert!(
        converted(
            "Newspeak3\nclass A extends = () ()\n",
            Dialect::NewspeakNext
        )
        .contains("class A extends {} {")
    );
    // An object literal is a gap of Newspeak3, with a superclass clause
    // or without.
    let object_literals = indoc! {"
        NewspeakNext
        class A {} {
          method test {
            return object {} { method x { return 1 } }.
          }
          method other {
            return object extends Object {} {}.
          }
        }
    "};
    assert_eq!(
        refused_places(object_literals, Dialect::Newspeak3),
        [
            ("syntax.gap.object-literal", 4, 12),
            ("syntax.gap.object-literal", 7, 12),
        ],
    );
    // Newspeak3 reads a member's leading `public`, `protected` or
    // `private` as its access modifier: a unary method so named needs
    // one of its own there, and a keyword one is no modifier.
    let access_names = indoc! {"
        NewspeakNext
        class A {} {
          method protected {
            return 1
          }
          method public[T] {
            return 2
          }
          method private: x {
            return x
          }
          public method private {
            return 3
          }
        } : {
          method private {
            return 4
          }
        }
    "};
    let access = "syntax.access-modifier";
    assert_eq!(
        refused_places(access_names, Dialect::Newspeak3),
        [(access, 3, 10), (access, 6, 10), (access, 16, 10)],
    );
    assert_converts_both_ways(
        "Newspeak3 class A = () ( private: x = ( ^x ) public private = ( ^3 ) )",
        "NewspeakNext class A {} { method private: x { return x } public method private { return 3 } }",
    );
    // Several refusals come in source order.
    let several = indoc! {"
        NewspeakNext
        class A extends (Object) S {} {
          method test {
            return '\\r' , '\\u{202E}'.
          }
        }
    "};
    let rules: Vec<&str> = refusals(several, Dialect::Newspeak3)
        .into_iter()
        .map(|(rule, _)| rule)
        .collect();
    assert_eq!(
        rules,
        [
            "syntax.next.inheritance-clause.parenthesized",
            "syntax.next.conversion",
            "syntax.next.conversion"
        ]
    );
}

// spec: syntax.next.method
// spec: syntax.next.return
// spec: syntax.next.return-type
// spec: syntax.next.conversion
#[test]
fn method_return_and_the_arrow_convert_both_ways() {
    let newspeak3 = indoc! {"
        Newspeak3
        class A new: x ^<A> = (
        ) (
          foo = (
            ^1
          )
          at: i ^<E> = (
            ^i
          )
          private bar = (
          )
        ) : (
          make = (
            ^self new: 1
          )
        )
    "};
    let next = indoc! {"
        NewspeakNext
        class A new: x -> <A> {} {
          method foo {
            return 1
          }
          method at: i -> <E> {
            return i
          }
          private method bar {
          }
        } : {
          method make {
            return self new: 1
          }
        }
    "};
    assert_converts_both_ways(newspeak3, next);
}

/// `return` names nothing in NewspeakNext, so a Newspeak3 module that
/// names a slot, a temporary, a parameter or a block parameter `return`
/// is refused; a method `return` and the message sending it convert, as
/// NewspeakNext declares and sends them.
// spec: syntax.reserved-word
// spec: syntax.next.conversion
#[test]
fn a_newspeak3_return_name_is_handled_as_decided() {
    let names = indoc! {"
        Newspeak3
        class A = (
        | return = 1. |
        ) (
          at: return = (
            | return |
            ^[:return | return]
          )
        )
    "};
    let reserved = "syntax.reserved-word";
    // The slot, the parameter, the temporary, the block parameter and
    // the name read.
    assert_eq!(
        refused_places(names, Dialect::NewspeakNext),
        [
            (reserved, 3, 3),
            (reserved, 5, 7),
            (reserved, 6, 7),
            (reserved, 7, 8),
            (reserved, 7, 17),
        ],
    );
    let declarations = indoc! {"
        Newspeak3
        class A = () (
          class return = () ()
          class B = return () ()
          class C = outer return B () ()
          test[return] = (
            return:: 1.
            ^outer return
          )
        )
    "};
    // The class, the superclass, the enclosing class after `outer` in a
    // superclass clause, the type parameter, the setter's target and
    // the enclosing class after `outer` in an expression.
    assert_eq!(
        refused_places(declarations, Dialect::NewspeakNext),
        [
            (reserved, 3, 9),
            (reserved, 4, 13),
            (reserved, 5, 19),
            (reserved, 6, 8),
            (reserved, 7, 5),
            (reserved, 8, 12),
        ],
    );
    let method = indoc! {"
        Newspeak3
        class A = () (
          return = (
            ^self return
          )
        )
    "};
    assert_converts_both_ways(
        method,
        indoc! {"
            NewspeakNext
            class A {} {
              method return {
                return self return
              }
            }
        "},
    );
}

// spec: syntax.next.interpolation
// spec: semantics.interpolation
// spec: syntax.next.conversion
#[test]
fn an_interpolation_goes_to_newspeak3_as_what_it_means() {
    assert_eq!(
        to_newspeak3_expression("\"x = \\(a + 1)!\""),
        "('x = ' , (a + 1) asString , '!')"
    );
    assert_eq!(
        to_newspeak3_expression("\"\\(a)\\(b foo)\""),
        "('' , a asString , b foo asString)"
    );
    assert_eq!(
        to_newspeak3_expression("(\"it's \\(a)\") size"),
        "('it''s ' , a asString) size"
    );
}

// spec: syntax.next.unreserved-word
// spec: syntax.next.conversion
#[test]
fn a_name_object_goes_to_newspeak_next_in_parentheses_where_it_would_read_otherwise() {
    let source = indoc! {"
        Newspeak3
        class A = S new: object (
        ) (
          test = (
            ^object extends
          )
        )
    "};
    let next = converted(source, Dialect::NewspeakNext);
    assert!(
        next.contains("class A extends S new: (object) {} {"),
        "{next}"
    );
    assert!(next.contains("return (object) extends."), "{next}");
    parse(&next).expect("the NewspeakNext module parses");
}

/// Every module of the repository Newspeak3 reads, converted to
/// NewspeakNext and back, says what it said -- comments in their places,
/// its strings' values, its numbers -- but for the spelling of its
/// strings and the language id; the NewspeakNext module between parses
/// as the tree the converter made, so that its comments stand where the
/// converter put them. A module that names something `return` is
/// refused on the way there, as decided (`r[syntax.reserved-word]`).
///
/// Each source is read with line feeds for its line breaks, which a
/// checkout may write otherwise: Newspeak3 keeps a carriage return in a
/// multi-line string's value, which the way back refuses as every
/// invisible character. A string holding one goes to NewspeakNext with
/// its escape, and the way back refuses it (`r[syntax.next.conversion]`).
// spec: syntax.next.conversion
#[test]
fn every_golden_and_corpus_module_round_trips() {
    let sources = newspeak3_sources();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = sources.len().div_ceil(threads);
    let outcomes: Vec<(PathBuf, Outcome)> = std::thread::scope(|scope| {
        let workers: Vec<_> = sources
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(path, source)| {
                            outcome(path, source).map(|outcome| (path.clone(), outcome))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker finishes"))
            .collect()
    });
    let count = |wanted: Outcome| {
        outcomes
            .iter()
            .filter(|(_, outcome)| *outcome == wanted)
            .count()
    };
    assert!(
        count(Outcome::Kept) > 700,
        "only {} modules round-trip",
        count(Outcome::Kept)
    );
    // Upstream's corpus alone names something `return` or holds an
    // invisible character in a string.
    for (path, outcome) in &outcomes {
        assert!(
            *outcome == Outcome::Kept || path.components().any(|part| part.as_os_str() == "corpus"),
            "{} does not round-trip",
            path.display()
        );
    }
    // Upstream's test runner holds an emoji with its variation selector,
    // which stands as it is in both dialects.
    assert!(
        outcomes
            .iter()
            .any(|(path, outcome)| path.ends_with("NewspeakTestRunner.ns")
                && *outcome == Outcome::Kept),
        "NewspeakTestRunner.ns round-trips"
    );
    assert!(count(Outcome::ReservedName) < 10);
    assert!(count(Outcome::Invisible) < 20);
}

/// What converting a module there and back found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The module said what it said.
    Kept,
    /// The module names something `return`, which NewspeakNext reserves,
    /// and was refused there (`r[syntax.reserved-word]`).
    ReservedName,
    /// A string of the module holds an invisible character, which the
    /// way back refused (`r[syntax.next.conversion]`).
    Invisible,
}

/// What converting `source` there and back finds, or nothing for a
/// source `parse` refuses.
fn outcome(path: &Path, source: &str) -> Option<Outcome> {
    let original = parse(source).ok()?;
    let refusals = match round_trip(path, source, original) {
        Ok(kept) => return Some(kept),
        Err(refusals) => refusals,
    };
    for refusal in &refusals {
        let named = refusal
            .message
            .split("U+")
            .nth(1)
            .and_then(|rest| u32::from_str_radix(&rest[..4], 16).ok())
            .and_then(char::from_u32);
        assert!(
            refusal.rule == "syntax.next.conversion"
                && named.is_some_and(|character| source.contains(character)),
            "{} does not convert back: {} ({})",
            path.display(),
            refusal.message,
            refusal.rule
        );
    }
    Some(Outcome::Invisible)
}

/// `original` converted to NewspeakNext and back, held to saying what it
/// said, or refused on the way there only for a name `return`; the
/// refusals of the way back.
fn round_trip(
    path: &Path,
    source: &str,
    original: Module,
) -> Result<Outcome, Vec<ns_syntax::Diagnostic>> {
    let next = match convert(&original, Dialect::NewspeakNext) {
        Ok(next) => next,
        Err(refusals) => {
            for refusal in &refusals {
                assert!(
                    refusal.rule == "syntax.reserved-word",
                    "{} is refused otherwise than decided: {} ({})",
                    path.display(),
                    refusal.message,
                    refusal.rule
                );
            }
            return Ok(Outcome::ReservedName);
        }
    };
    let next_source = ns_syntax::print_module(&next, ns_syntax::LineEnding::LineFeed);
    let reparsed = parse(&next_source).unwrap_or_else(|diagnostics| {
        panic!(
            "{} converts to a NewspeakNext module that does not parse: {:?}\n{next_source}",
            path.display(),
            diagnostics
                .iter()
                .map(|diagnostic| &diagnostic.message)
                .collect::<Vec<_>>()
        )
    });
    assert_same(path, "the NewspeakNext module", &next, &reparsed);
    // The text `convert_source` answers is the one printed here, read
    // back by its own check.
    assert_eq!(
        convert_source(source, Dialect::NewspeakNext).as_deref(),
        Ok(next_source.as_str()),
        "{}",
        path.display()
    );
    let back = convert(&reparsed, Dialect::Newspeak3)?;
    if let Err(refusals) = convert_source(&next_source, Dialect::Newspeak3) {
        panic!(
            "{} is refused back by the text's check alone: {:?}",
            path.display(),
            refusals
                .iter()
                .map(|refusal| &refusal.message)
                .collect::<Vec<_>>()
        );
    }
    let back_source = ns_syntax::print_module(&back, ns_syntax::LineEnding::LineFeed);
    let back = parse(&back_source).unwrap_or_else(|diagnostics| {
        panic!(
            "{} converts back to a module that does not parse: {:?}",
            path.display(),
            diagnostics
                .iter()
                .map(|diagnostic| &diagnostic.message)
                .collect::<Vec<_>>()
        )
    });
    assert_same(
        path,
        "the module converted there and back",
        &with_language_id(original),
        &back,
    );
    Ok(Outcome::Kept)
}

/// `module` with the language id Newspeak3 written where it had none:
/// the converter writes one, and the comments after it count it.
fn with_language_id(mut module: Module) -> Module {
    if module.language_id.is_none() {
        module.language_id = Some(Identifier {
            name: "Newspeak3".to_string(),
            span: Span::new(0, 0),
        });
        for comment in &mut module.comments {
            if let Anchor::Inner(count) = comment.anchor
                && count > 0
            {
                comment.anchor = Anchor::Inner(count + 1);
            }
        }
    }
    module
}

/// Holds `expected` and `actual` to saying the same, positions aside and
/// strings by their values: a string's spelling is what a conversion
/// changes.
fn assert_same(path: &Path, what: &str, expected: &Module, actual: &Module) {
    let expected = expected.without_positions();
    let actual = actual.without_positions();
    if spelling_free(&format!("{expected:?}")) == spelling_free(&format!("{actual:?}")) {
        return;
    }
    let expected = spelling_free(&format!("{expected:#?}"));
    let actual = spelling_free(&format!("{actual:#?}"));
    let expected_lines: Vec<&str> = expected.lines().collect();
    let actual_lines: Vec<&str> = actual.lines().collect();
    let differing = expected_lines
        .iter()
        .zip(&actual_lines)
        .position(|(first, second)| first != second)
        .unwrap_or(expected_lines.len().min(actual_lines.len()));
    let start = differing.saturating_sub(12);
    panic!(
        "{}: {what} says something else:\n--- expected\n{}\n--- actual\n{}",
        path.display(),
        expected_lines[start..(differing + 3).min(expected_lines.len())].join("\n"),
        actual_lines[start..(differing + 3).min(actual_lines.len())].join("\n"),
    );
}

/// A module's structure as `Debug` writes it, every spelling of a string
/// or a symbol -- a `text` right after its `value` -- left out.
fn spelling_free(debug: &str) -> String {
    let mut kept = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(found) = rest.find("text: \"") {
        let (before, from) = rest.split_at(found);
        let trimmed = before.trim_end();
        let after_value = trimmed.ends_with("\",") && trimmed.contains("value: ");
        let length = "text: \"".len() + debug_string_length(&from["text: \"".len()..]);
        if after_value {
            kept.push_str(before);
        } else {
            kept.push_str(&rest[..found + length]);
        }
        rest = &from[length..];
    }
    kept.push_str(rest);
    kept
}

/// The length of a `Debug` string's rest after its opening quote, its
/// closing quote included.
fn debug_string_length(rest: &str) -> usize {
    let mut escaped = false;
    for (index, character) in rest.char_indices() {
        match character {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return index + 1,
            _ => escaped = false,
        }
    }
    rest.len()
}

/// Every Newspeak3 `.ns` file of the goldens, the corpus, the benchmarks
/// and the core library, its line breaks line feeds.
fn newspeak3_sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for directory in [
        "corpus/modules",
        "goldens",
        "benchmarks",
        "crates/ns-runtime/core-library",
    ] {
        collect(&root.join(directory), &mut files);
    }
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let source = std::fs::read_to_string(&path).expect("a readable source");
            let source = source.replace("\r\n", "\n").replace('\r', "\n");
            (ns_syntax::lexer::dialect_of(&source) == Dialect::Newspeak3).then_some((path, source))
        })
        .collect()
}

/// Every `.ns` file under `directory`, recursively.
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

/// Every NewspeakNext module of the repository converts to Newspeak3, or
/// is refused for what has no form there, and the Newspeak3 module parses
/// as the tree the converter made -- its comments where the converter put
/// them, an interpolation's among them -- and converts back to a module
/// NewspeakNext reads.
// spec: syntax.next.conversion
// spec: syntax.next.interpolation
#[test]
fn every_newspeak_next_module_converts_to_newspeak3() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for directory in [
        "goldens",
        "formal-model/fixtures/syntax/modules",
        "formal-model/fixtures/lexical",
        "crates/ns-analyzer/tests/fixtures/syntax",
    ] {
        collect(&root.join(directory), &mut files);
    }
    let decided = [
        "syntax.next.conversion",
        "syntax.next.inheritance-clause.parenthesized",
        "syntax.gap.object-literal",
    ];
    let mut converted_modules = 0;
    for path in files {
        let source = std::fs::read_to_string(&path).expect("a readable source");
        let source = source.replace("\r\n", "\n").replace('\r', "\n");
        if ns_syntax::lexer::dialect_of(&source) != Dialect::NewspeakNext {
            continue;
        }
        let Ok(original) = parse(&source) else {
            continue;
        };
        let newspeak3 = match convert(&original, Dialect::Newspeak3) {
            Ok(newspeak3) => newspeak3,
            Err(refusals) => {
                for refusal in &refusals {
                    assert!(
                        decided.contains(&refusal.rule),
                        "{} is refused otherwise than decided: {} ({})",
                        path.display(),
                        refusal.message,
                        refusal.rule
                    );
                }
                continue;
            }
        };
        let printed = ns_syntax::print_module(&newspeak3, ns_syntax::LineEnding::LineFeed);
        let reparsed = parse(&printed).unwrap_or_else(|diagnostics| {
            panic!(
                "{} converts to a Newspeak3 module that does not parse: {:?}\n{printed}",
                path.display(),
                diagnostics
                    .iter()
                    .map(|diagnostic| &diagnostic.message)
                    .collect::<Vec<_>>()
            )
        });
        assert_same(&path, "the Newspeak3 module", &newspeak3, &reparsed);
        assert_eq!(
            convert_source(&source, Dialect::Newspeak3).as_deref(),
            Ok(printed.as_str()),
            "{}",
            path.display()
        );
        let back = convert(&reparsed, Dialect::NewspeakNext).unwrap_or_else(|refusals| {
            panic!(
                "{} does not convert back: {:?}",
                path.display(),
                refusals
                    .iter()
                    .map(|refusal| &refusal.message)
                    .collect::<Vec<_>>()
            )
        });
        let printed = ns_syntax::print_module(&back, ns_syntax::LineEnding::LineFeed);
        parse(&printed).unwrap_or_else(|diagnostics| {
            panic!(
                "{} converts back to a module that does not parse: {:?}",
                path.display(),
                diagnostics
            )
        });
        converted_modules += 1;
    }
    assert!(
        converted_modules >= 40,
        "converted only {converted_modules}"
    );
}

/// NewspeakNext's selectors of bars, `|||`, `||=` and `|>`, are selectors
/// Newspeak3 reads too, joining a `||` and the characters after it
/// wherever a binary selector stands (`r[syntax.double-bar-selector]`):
/// they go over as they are, and a simultaneous section's `||` as
/// Newspeak3's bars.
// spec: syntax.double-bar-selector
// spec: syntax.next.vertical-bar
// spec: syntax.next.conversion
#[test]
fn bar_selectors_go_over_unchanged() {
    let next = indoc! {"
        NewspeakNext
        class A {} {
          method ||| other {
            return self ||= other |> 1.
          }
          method ||= other {
            return 1.
          }
          method |> other {
            return 1.
          }
          method test {
            ||
              a = 1.
              b ::= 2.
            ||
            return a ||| b.
          }
        }
    "};
    let newspeak3 = indoc! {"
        Newspeak3
        class A = () (
          ||| other = (
            ^self ||= other |> 1.
          )
          ||= other = (
            ^1.
          )
          |> other = (
            ^1.
          )
          test = (
            ||
              a = 1.
              b ::= 2.
            ||
            ^a ||| b.
          )
        )
    "};
    assert_converts_both_ways(newspeak3, next);
    let module = convert(&parse(next).expect("parses"), Dialect::Newspeak3).expect("converts");
    let printed = ns_syntax::print_module(&module, ns_syntax::LineEnding::LineFeed);
    assert_same(
        Path::new("bars"),
        "the Newspeak3 module",
        &module,
        &parse(&printed).expect("reparses"),
    );
}

/// A comment between the own tokens one dialect counts and the other does
/// not -- a module's language id, a class header's `=`, a method's word
/// `method` and the `=` before its body, a simultaneous section's bars
/// -- stands where it stood after a conversion there and back, and the
/// module between parses with it where the converter put it.
// spec: syntax.next.conversion
// spec: syntax.next.method
// spec: syntax.next.class-declaration
#[test]
fn comments_keep_their_places_across_the_changed_tokens() {
    for source in [
        "(* c *) class A = () ()",
        "class A = (* c *) () ()",
        "class A new: x (* c *) = Object () ()",
        "class A new: x ^<A> (* c *) = (* d *) Object () ()",
        "class A = Object (* c *) <: Mixin () ()",
        "class A = () ( public (* c *) m = () )",
        "class A = () ( (* c *) m = () )",
        "class A = () ( m (* c *) = ( ^1 ) )",
        "class A = () ( at: i (* c *) ^<E> (* d *) = ( ^i ) )",
        "class A = () ( m = ( || (* c *) a (* d *) || ^a ) )",
        "class A = ( || (* c *) a = 1. (* d *) || ) ()",
        "class A = ( || (* c *) || ) ()",
        "class A = () ( m = ( ^[:x || (* c *) y | x] ) )",
        "class A = () () : ( (* c *) m = ( ^1 ) )",
    ] {
        let original = parse(source)
            .unwrap_or_else(|diagnostics| panic!("{source:?} parses: {diagnostics:?}"));
        let kept = round_trip(Path::new(source), source, original)
            .unwrap_or_else(|_| panic!("{source:?} converts back"));
        assert!(matches!(kept, Outcome::Kept), "{source:?}");
    }
    // NewspeakNext has no token where Newspeak3 writes the `=` of a class
    // without a superclass clause: a comment before it leads the class
    // body, and comes back after the `=`.
    let next = converted("class A (* c *) = () ()", Dialect::NewspeakNext);
    assert_eq!(next, "NewspeakNext\nclass A (* c *) {} {}\n");
    assert_eq!(
        converted(&next, Dialect::Newspeak3),
        "Newspeak3\nclass A = (* c *) () ()\n"
    );
}

/// An interpolation's comments stand where they stood once it is the
/// concatenation it means: one between its texts after the piece its
/// expression became.
// spec: syntax.next.conversion
// spec: syntax.next.interpolation
#[test]
fn an_interpolations_comments_go_with_its_pieces() {
    for expression in [
        "\"a\\(1)b\" (* c *) size",
        "(* c *) \"a\\(1)b\"",
        "( (* c *) \"a\\(1)b\")",
        "\"a\\(1 (* c *))b\"",
        "\"\\(1)\\(2)\" , ''",
    ] {
        let source = next_answering(expression);
        let original = parse(&source)
            .unwrap_or_else(|diagnostics| panic!("{source:?} parses: {diagnostics:?}"));
        let newspeak3 = convert(&original, Dialect::Newspeak3).expect("converts");
        let printed = ns_syntax::print_module(&newspeak3, ns_syntax::LineEnding::LineFeed);
        let reparsed = parse(&printed)
            .unwrap_or_else(|diagnostics| panic!("{printed:?} parses: {diagnostics:?}"));
        assert_same(
            Path::new(expression),
            "the Newspeak3 module",
            &newspeak3,
            &reparsed,
        );
        let comments = |text: &str| text.matches("(* c *)").count();
        assert_eq!(comments(&printed), comments(&source), "{printed}");
    }
}
