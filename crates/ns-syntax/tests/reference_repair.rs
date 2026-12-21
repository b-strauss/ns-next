//! The exact reference of the editor recovery's definition
//! (`common::reference_repair`), held to the readings the definition
//! fixes: each case's least cost and the members by place `parse` reads
//! in its latest repair of that cost.

mod common;

use common::reference_repair::{
    Edit, EditKind, Inserted, MemberByPlace, Reference, applied, edited_stream, free_suffix,
    is_repair, lexes_as_written, members_by_place, minimal_repair, repaired, well_formed,
};
use indoc::{formatdoc, indoc};
use ns_syntax::TokenKind;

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
                method m { return 1 }
              }
              class H {} {
                method h { return 2 }
              }
              method z { return 3 }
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
            &class_after[..],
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
                  method m: f <{:{:Integer} | Integer}> ] { return f }
                  method n { return 2 }
                  method o { return 3 }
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
                  method m {
                    return 1.
                    x:: {:g <{:{:Integer} | Integer}> | g }.
                  }
                  method n { return 2 }
                  method o { return 3 }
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

/// An edit is a token edit: a `)` written inside an interpolation would
/// end it and turn ` . y` into string text, and a deleted `StringHead`
/// would turn the rest of the string into other tokens, several edits for
/// the price of one; neither text lexes as its edited stream, so neither
/// is a repair, and the least is deleting the `.`, which does.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.interpolation
// spec: lex.next.string.interpolation
#[test]
fn an_edit_inside_an_interpolation_stays_a_token_edit() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          method m { return 'a \\(x . y) b' }
        }
    "};
    let tokens = ns_syntax::lex(source).expect("the text lexes");
    let dot = tokens
        .iter()
        .position(|token| token.kind == TokenKind::Dot)
        .expect("a dot");
    let head = tokens
        .iter()
        .position(|token| token.kind == TokenKind::StringHead)
        .expect("a string head");
    let close_inside = [Edit {
        gap: dot,
        kind: EditKind::Insert(Inserted::CloseParenthesis),
    }];
    let delete = |gap| {
        [Edit {
            gap,
            kind: EditKind::Delete,
        }]
    };
    assert!(!lexes_as_written(source, &tokens, &close_inside));
    assert!(!lexes_as_written(source, &tokens, &delete(head)));
    assert!(lexes_as_written(source, &tokens, &delete(dot)));
    assert!(!is_repair(source, &close_inside));
    assert_eq!(
        minimal_repair(source, MAXIMUM_COST),
        Reference::Repaired {
            cost: 2,
            edits: vec![Edit {
                gap: dot,
                kind: EditKind::Delete,
            }],
            members: members(&[("/A instance", "method m")]),
        }
    );
}

/// Each token of Σ lexes, written between two spaces, as the kind the
/// edited stream gives it, in both dialects: otherwise no insertion of it
/// could ever be a token edit.
// spec: lex.punctuation
// spec: lex.identifier
#[test]
fn each_inserted_token_lexes_as_its_kind() {
    for prefix in [
        "class A = () ( m = ( x",
        "NewspeakNext class A {} { method m { x",
    ] {
        for inserted in Inserted::ALL {
            let source = format!("{prefix} {} y", inserted.spelling());
            let tokens = ns_syntax::lex(&source).expect("the text lexes");
            let token = tokens[tokens.len() - 3];
            assert_eq!(token.kind, inserted.kind(), "{source}");
            assert_eq!(token.span.text(&source), inserted.spelling(), "{source}");
        }
    }
}

/// At one gap an earlier token of Σ wins over a later one: before `2`, a
/// `.`, a `|`, a `>` and a `=` each repair `x 2`, and the `.` wins; in
/// NewspeakNext a tuple's `[` and a closure's `{` each take `1. 2`, and
/// the `[` wins.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.tuple
// spec: syntax.next.block
#[test]
fn at_one_gap_the_earlier_token_of_sigma_wins() {
    for (source, before, winner, others) in [
        (
            "class A = () ( m = ( x 2 ) )",
            "2",
            Inserted::Dot,
            &[Inserted::Bar, Inserted::ClosingAngle, Inserted::Equals][..],
        ),
        (
            "NewspeakNext class A {} { method m { return x foo: 1. 2",
            "1",
            Inserted::OpenBracket,
            &[Inserted::OpenBrace][..],
        ),
    ] {
        let tokens = ns_syntax::lex(source).expect("the text lexes");
        let gap = tokens
            .iter()
            .position(|token| token.span.text(source) == before)
            .expect("the token is there");
        let insert = |inserted| {
            vec![Edit {
                gap,
                kind: EditKind::Insert(inserted),
            }]
        };
        for other in others {
            assert!(is_repair(source, &insert(*other)), "{source}: {other:?}");
        }
        match minimal_repair(source, MAXIMUM_COST) {
            Reference::Repaired { cost, edits, .. } => {
                assert_eq!(cost, 1, "{source}");
                assert_eq!(edits, insert(winner), "{source}");
            }
            other => panic!("{source}: {other:?}"),
        }
    }
}

/// At one gap an insertion wins over a deletion: deleting the `;` and
/// writing `| nil` before it both cost 2, and the insertion wins.
// spec: syntax.method
// spec: syntax.cascade
#[test]
fn at_one_gap_an_insertion_wins_over_a_deletion() {
    let source = "class A = () ( m = ( ^1 ; foo ) )";
    let tokens = ns_syntax::lex(source).expect("the text lexes");
    let gap = tokens
        .iter()
        .position(|token| token.kind == TokenKind::Semicolon)
        .expect("a semicolon");
    assert!(is_repair(
        source,
        &[Edit {
            gap,
            kind: EditKind::Delete,
        }]
    ));
    match minimal_repair(source, MAXIMUM_COST) {
        Reference::Repaired { cost, edits, .. } => {
            assert_eq!(cost, 2);
            assert_eq!(
                edits,
                [Inserted::Bar, Inserted::Expression].map(|inserted| Edit {
                    gap,
                    kind: EditKind::Insert(inserted),
                })
            );
        }
        other => panic!("{other:?}"),
    }
}

/// Two insertions at one gap are tried in both orders: the only repair at
/// the latest gap writes `nil ]` before `foo:`, the later token of Σ
/// first, and `] nil` there repairs nothing.
// spec: syntax.method
// spec: syntax.block
#[test]
fn two_insertions_at_one_gap_are_tried_in_both_orders() {
    let source = "class A = () ( n = ( ^x [ foo: 2 ) )";
    let tokens = ns_syntax::lex(source).expect("the text lexes");
    let gap = tokens
        .iter()
        .position(|token| token.span.text(source) == "foo:")
        .expect("the keyword");
    let insert = |first, second| {
        [first, second].map(|inserted| Edit {
            gap,
            kind: EditKind::Insert(inserted),
        })
    };
    assert!(!is_repair(
        source,
        &insert(Inserted::CloseBracket, Inserted::Expression)
    ));
    match minimal_repair(source, MAXIMUM_COST) {
        Reference::Repaired { cost, edits, .. } => {
            assert_eq!(cost, 2);
            assert_eq!(edits, insert(Inserted::Expression, Inserted::CloseBracket));
        }
        other => panic!("{other:?}"),
    }
}

/// No edit changes the dialect: deleting NewspeakNext's language id would
/// leave a valid Newspeak3 module, but the module edited is a
/// NewspeakNext one, which no repair of cost 2 mends.
// spec: syntax.dialect
// spec: lex.next.dialect
#[test]
fn no_edit_changes_the_dialect() {
    let source = "NewspeakNext class A = () ( m = ( return 1 ) )";
    assert!(well_formed("class A = () ( m = ( ^1 ) )"));
    assert!(!is_repair(
        source,
        &[Edit {
            gap: 0,
            kind: EditKind::Delete,
        }]
    ));
    assert!(!is_repair(
        source,
        &[Edit {
            gap: 0,
            kind: EditKind::Insert(Inserted::Dot),
        }]
    ));
    assert_eq!(minimal_repair(source, MAXIMUM_COST), Reference::AboveBound);
}

/// The free suffix's stack pops only a closer's own opener at the top: in
/// `( ( [ 1 )` the `)` meets the `[` and leaves it, so the suffix closes
/// all three groups.
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn the_free_suffix_pops_only_its_own_opener_at_the_top() {
    let source = "( ( [ 1 )";
    let tokens = ns_syntax::lex(source).expect("the text lexes");
    assert_eq!(
        free_suffix(&edited_stream(source, &tokens, &[])),
        [
            TokenKind::RightBracket,
            TokenKind::RightParenthesis,
            TokenKind::RightParenthesis
        ]
    );
    assert!(repaired(source, &tokens, &[]).ends_with("\n ] ) )\n"));
}

/// An object literal's gap counts as accepted, and the members of a text
/// holding one come from `parse`'s own tree, never from
/// `parse_for_editor`'s recovery, which the reference checks: the closer
/// the class lacks at the end costs nothing, and the literal's `k` is no
/// member of the class.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.gap.object-literal
// spec: syntax.next.object-literal
#[test]
fn an_object_literals_gap_counts_as_accepted() {
    let complete = indoc! {"
        NewspeakNext
        class A {} {
          method m { return object {} { method k { return 1 } } }
          method n { return 2 }
        }
    "};
    assert!(ns_syntax::parse(complete).is_err());
    assert_eq!(minimal_repair(complete, MAXIMUM_COST), Reference::Valid);
    let open = complete.trim_end().trim_end_matches('}');
    assert_eq!(
        minimal_repair(open, MAXIMUM_COST),
        Reference::Repaired {
            cost: 0,
            edits: Vec::new(),
            members: members(&[("/A instance", "method m"), ("/A instance", "method n")]),
        }
    );
}
