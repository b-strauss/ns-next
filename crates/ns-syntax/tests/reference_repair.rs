//! The exact reference of the editor recovery's definition
//! (`common::reference_repair`), held to the readings the definition
//! fixes: each case's least cost and the members by place `parse` reads
//! in its latest repair of that cost.

mod common;

use common::reference_repair::{
    Edit, EditKind, Inserted, MemberByPlace, Reference, applied, members_by_place, minimal_repair,
    repaired, well_formed,
};
use indoc::{formatdoc, indoc};

/// The bound every case is searched to: one edit and, on these small
/// modules, two.
const MAXIMUM_COST: usize = 2;

/// `places` as `MemberByPlace`s, each a place and a member.
fn members(places: &[(&str, &str)]) -> Vec<MemberByPlace> {
    places
        .iter()
        .map(|(place, member)| MemberByPlace::new(place, member))
        .collect()
}

/// Asserts that the least repair of `source` costs `cost` and that `parse`
/// reads `expected` in the latest of that cost.
fn assert_repaired(source: &str, cost: usize, expected: &[(&str, &str)]) {
    match minimal_repair(source, MAXIMUM_COST) {
        Reference::Repaired {
            cost: found_cost,
            edits,
            members: found,
        } => {
            assert_eq!(found_cost, cost, "{source}: {edits:?}");
            assert_eq!(found, members(expected), "{source}: {edits:?}");
        }
        other => panic!("{source}: {other:?}"),
    }
}

// spec: syntax.method
// spec: syntax.class-body
#[test]
fn a_valid_module_needs_no_repair() {
    let source = indoc! {"
        class Module = () (
          foo:
          bar = ( 1 )
        ) : ()
    "};
    assert_eq!(minimal_repair(source, MAXIMUM_COST), Reference::Valid);
}

// spec: syntax.method
// spec: syntax.class-body
// spec: lex.string.single-quoted
#[test]
fn a_text_the_lexer_refuses_is_outside_the_definition() {
    let source = indoc! {"
        class Module = () (
          m = ( ^'unterminated )
        ) : ()
    "};
    assert_eq!(
        minimal_repair(source, MAXIMUM_COST),
        Reference::LexerRefuses
    );
}

/// `bar = ( 2 )` is a comparison as well as a method: a `)` after
/// `x foo.` or after `( 2 )` repairs the text at one cost, and the later
/// reads `bar` as part of `first`'s statement.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.statements
#[test]
fn an_unfinished_body_before_a_valid_expression_reads_it_as_one() {
    let source = indoc! {"
        class Module = () (
          first = ( x foo. bar = ( 2 )
          baz = ( ^3 )
        ) : ()
    "};
    assert_repaired(
        source,
        1,
        &[
            ("/Module instance", "method first"),
            ("/Module instance", "method baz"),
        ],
    );
}

/// `( ^2 )` is no expression, so only the `)` before `bar` repairs it.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.statements
#[test]
fn a_return_in_the_next_group_makes_it_a_method() {
    let source = indoc! {"
        class Module = () (
          first = ( x foo. bar = ( ^2 )
          baz = ( ^3 )
        ) : ()
    "};
    assert_repaired(
        source,
        1,
        &[
            ("/Module instance", "method first"),
            ("/Module instance", "method bar"),
            ("/Module instance", "method baz"),
        ],
    );
}

/// A `)` before the selector costs one; completing the operand costs two.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.message-pattern
#[test]
fn a_half_typed_send_starts_the_member_with_its_selector() {
    for (statement, member) in [("^1 +", "method +"), ("^dict at:", "method at:")] {
        let source = formatdoc! {"
            class Module = () (
              first = ( {statement}
              second = ( ^2 )
            ) : ()
        "};
        assert_repaired(
            &source,
            1,
            &[
                ("/Module instance", "method first"),
                ("/Module instance", member),
            ],
        );
    }
}

/// The `)` the nested class lacks may stand after any later member, and
/// at the end of the input it costs nothing: the members after it are
/// its own.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-declaration
#[test]
fn a_nested_class_missing_its_close_takes_the_members_after_it() {
    let source = indoc! {"
        class Module = () (
            class Inner = () (
                inside = ( ^1 )
            outside = ( ^2 )
        ) : ()
    "};
    assert_repaired(
        source,
        0,
        &[
            ("/Module instance", "class Inner"),
            ("/Module/Inner instance", "method inside"),
            ("/Module/Inner instance", "method outside"),
        ],
    );
}

/// A later closer would put the group holding `m` into the header's
/// initializer, which reads no method, so only the closer before that
/// group repairs the header.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-header
// spec: syntax.next.class-body
#[test]
fn a_header_that_lost_its_closer_ends_before_the_group_holding_a_member() {
    for source in [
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
        indoc! {"
            NewspeakNext
            class A {} {
              class G {
                | x = 1. |
                {
                m { ^1 }
              }
              class H {} {
                h { ^2 }
              }
              z { ^3 }
            }
        "},
    ] {
        assert_repaired(
            source,
            1,
            &[
                ("/A instance", "class G"),
                ("/A/G header", "slot x"),
                ("/A/G instance", "method m"),
                ("/A instance", "class H"),
                ("/A/H instance", "method h"),
                ("/A instance", "method z"),
            ],
        );
    }
}

/// A class side holds methods only, so a closer after the nested class or
/// the lazy slot below its open last method repairs nothing.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-side
// spec: syntax.next.class-body
#[test]
fn a_class_side_holds_no_nested_class() {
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
    for (source, expected) in [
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
            &class_after[..],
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
            &lazy_after[..],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class C {} {
                    a { ^1 }
                  } : {
                    b { ^2
                  }
                  class D {} {
                    d { ^4 }
                  }
                  z { ^5 }
                }
            "},
            &class_after[..],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  class C {} {
                    a { ^1 }
                  } : {
                    b { ^2.
                  }
                  lazy l = 3.
                  z { ^5 }
                }
            "},
            &lazy_after[..],
        ),
    ] {
        assert_repaired(source, 1, expected);
    }
}

/// A block type whose parameter is a block type holds a `: {` that begins
/// no class side: no repair reads one there. The stray `]` of the first
/// text costs its deletion; the statement after a return in the second
/// costs two brackets around both, the latest repair of that cost.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.method
// spec: syntax.next.class-body
// spec: syntax.next.type
#[test]
fn a_colon_and_brace_inside_a_block_type_begin_no_class_side() {
    for (source, expected) in [
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  m: f <{:{:Integer} | Integer}> ] { ^f }
                  n { ^2 }
                  o { ^3 }
                }
            "},
            [
                ("/A instance", "method m:"),
                ("/A instance", "method n"),
                ("/A instance", "method o"),
            ],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  m {
                    ^1.
                    x:: {:g <{:{:Integer} | Integer}> | g }.
                  }
                  n { ^2 }
                  o { ^3 }
                }
            "},
            [
                ("/A instance", "method m"),
                ("/A instance", "method n"),
                ("/A instance", "method o"),
            ],
        ),
    ] {
        assert_repaired(source, 2, &expected);
    }
}

/// A `.` before the parenthesized comparison costs one; reading the group
/// as a class costs more.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.statements
#[test]
fn a_lost_dot_before_a_parenthesized_comparison_is_a_statement() {
    let source = indoc! {"
        class Module = () (
          m = (
            x foo
            (a = (1)) printString.
            ^1
          )
          n = ( ^2 )
        ) : ()
    "};
    assert_repaired(
        source,
        1,
        &[
            ("/Module instance", "method m"),
            ("/Module instance", "method n"),
        ],
    );
}

// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.instance-side
#[test]
fn the_closers_at_the_end_of_input_cost_nothing() {
    let source = "class A = () ( m = ( ^1 )";
    assert_eq!(
        minimal_repair(source, MAXIMUM_COST),
        Reference::Repaired {
            cost: 0,
            edits: Vec::new(),
            members: members(&[("/A instance", "method m")]),
        }
    );
}

/// `n = ( 2 )` is a comparison as well as a method: a `)` before `n` and
/// one before `o` both repair the text at cost 1, and the later wins.
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn of_two_repairs_of_one_cost_the_latest_wins() {
    let source = indoc! {"
        class A = () (
          m = ( ^1
          n = ( 2 )
          o = ( ^3 )
        )
    "};
    let tokens = ns_syntax::lex(source).expect("the text lexes");
    let gap_of = |name: &str| {
        tokens
            .iter()
            .position(|token| token.span.text(source) == name)
            .expect("the name is a token")
    };
    let close_before = |name: &str| {
        vec![Edit {
            gap: gap_of(name),
            kind: EditKind::Insert(Inserted::CloseParenthesis),
        }]
    };
    let earlier = repaired(source, &tokens, &close_before("n"));
    assert!(well_formed(&earlier), "{earlier}");
    assert_eq!(
        members_by_place(&ns_syntax::parse(&earlier).expect("parse accepts it")),
        members(&[
            ("/A instance", "method m"),
            ("/A instance", "method n"),
            ("/A instance", "method o"),
        ])
    );
    assert_eq!(
        minimal_repair(source, MAXIMUM_COST),
        Reference::Repaired {
            cost: 1,
            edits: close_before("o"),
            members: members(&[("/A instance", "method m"), ("/A instance", "method o")]),
        }
    );
    // The edit is written between two spaces.
    assert!(applied(source, &tokens, &close_before("o")).contains(" ) o = ( ^3 )"));
}

/// Closing `m` before `n` costs one insertion; deleting `n`'s `^`, which
/// makes it a comparison the free closers end, costs a deletion's two.
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn a_half_typed_method_keeps_the_last_member_before_the_free_closers() {
    let source = indoc! {"
        class A = () (
          m = ( ^1
          n = ( ^2 )
        )
    "};
    assert_repaired(
        source,
        1,
        &[("/A instance", "method m"), ("/A instance", "method n")],
    );
}

/// The statement lacks a `.` and the identifier after the class is
/// surplus: an insertion and a deletion, three, past a bound of two.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.compilation-unit
#[test]
fn a_text_beyond_the_bound_is_above_it() {
    let source = "class A = () ( m = ( 1 ^2 ) ) x";
    assert_eq!(minimal_repair(source, MAXIMUM_COST), Reference::AboveBound);
    match minimal_repair(source, 3) {
        Reference::Repaired { cost, members, .. } => {
            assert_eq!(cost, 3);
            assert_eq!(members, self::members(&[("/A instance", "method m")]));
        }
        other => panic!("{other:?}"),
    }
}
