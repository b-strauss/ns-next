//! The helpers that state contract A's promises
//! (`docs/design/frontend.md`, "Recovery", "The promises"), held to
//! hand-written cases.

mod common;

use common::promises::{invented_declarations, members_outside_reach, members_promised};
use common::reference_repair::{Edit, EditKind, Inserted, MemberByPlace};
use ns_syntax::TokenKind;

/// The index of the `occurrence`th token of `source` spelled `text`,
/// counted from 0.
fn gap_of(source: &str, text: &str, occurrence: usize) -> usize {
    ns_syntax::lex(source)
        .expect("the module lexes")
        .into_iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .enumerate()
        .filter(|(_, token)| token.span.text(source) == text)
        .nth(occurrence)
        .map(|(index, _)| index)
        .expect("the token stands in the module")
}

/// The number of tokens of `source`, its last gap.
fn token_count(source: &str) -> usize {
    ns_syntax::lex(source).expect("the module lexes").len() - 1
}

fn deleted(gap: usize) -> Edit {
    Edit {
        gap,
        kind: EditKind::Delete,
    }
}

fn inserted(gap: usize, token: Inserted) -> Edit {
    Edit {
        gap,
        kind: EditKind::Insert(token),
    }
}

fn members(expected: &[(&str, &str)]) -> Vec<MemberByPlace> {
    expected
        .iter()
        .map(|(place, member)| MemberByPlace::new(place, member))
        .collect()
}

// spec: syntax.class-body
#[test]
fn the_reach_of_a_damage_is_the_damaged_member_and_what_the_damage_leaves_open() {
    let module = "class A = () ( m = ( ^1 ) n: x = ( ^x ) ) : ( k = ( ^3 ) )";
    let every = [
        ("/A instance", "method m"),
        ("/A instance", "method n:"),
        ("/A class", "method k"),
    ];
    let cases = [
        (
            deleted(gap_of(module, "1", 0)),
            members(&[every[1], every[2]]),
        ),
        (
            inserted(gap_of(module, "n:", 0), Inserted::CloseParenthesis),
            members(&every),
        ),
        (
            deleted(gap_of(module, ":", 0)),
            members(&[every[0], every[1]]),
        ),
        (deleted(token_count(module) - 1), members(&every)),
        (
            inserted(token_count(module), Inserted::CloseParenthesis),
            members(&every),
        ),
    ];
    for (edit, expected) in cases {
        assert_eq!(members_outside_reach(module, edit), expected, "{edit:?}");
    }

    let nested = "class A = () ( a = ( ^0 ) class B = () ( b = ( ^1 ) c = ( ^2 ) ) d = ( ^3 ) )";
    assert_eq!(
        members_outside_reach(
            nested,
            inserted(gap_of(nested, "c", 0), Inserted::CloseParenthesis)
        ),
        members(&[("/A instance", "method a")]),
        "a `)` between two members of B closes B early: every member after it is in reach"
    );
    let top_level = "class A = () ( a = ( ^0 ) b = ( ^1 ) )";
    assert_eq!(
        members_outside_reach(
            top_level,
            inserted(gap_of(top_level, "b", 0), Inserted::CloseParenthesis)
        ),
        members(&[("/A instance", "method a"), ("/A instance", "method b")]),
        "a surplus `)` between two top-level methods would end the module's class's side"
    );
    let opener_lost = "class A = () ( class B = () ( b = ( ^1 ) c = ( ^2 ) ) d = ( ^3 ) )";
    assert_eq!(
        members_outside_reach(opener_lost, deleted(gap_of(opener_lost, "(", 4))),
        members(&[("/A instance", "class B")]),
        "b's body opener deleted: its closer closes B early"
    );
    // B's instance side closer: the `)` before `d`.
    let side_closer = gap_of(nested, "d", 0) - 1;
    assert_eq!(
        members_outside_reach(nested, deleted(side_closer)),
        members(&[("/A instance", "method a")]),
        "B's instance side closer deleted"
    );

    let header = "class A = () ( a = ( ^0 ) class G = Object () ( g = ( ^1 ) ) d = ( ^3 ) )";
    assert_eq!(
        members_outside_reach(header, deleted(gap_of(header, "Object", 0))),
        members(&[
            ("/A instance", "method a"),
            ("/A instance", "class G"),
            ("/A/G instance", "method g"),
            ("/A instance", "method d"),
        ]),
        "a token of G's superclass clause deleted: G's extent closes, so its skeleton places its groups"
    );

    let slots = "class A = ( | x = 1. | ) ( m = ( ^1 ) ) : ( k = ( ^3 ) )";
    assert_eq!(
        members_outside_reach(slots, deleted(gap_of(slots, ".", 0))),
        members(&[("/A instance", "method m"), ("/A class", "method k")]),
        "a header slot's `.` deleted"
    );

    let unclosed = "class A = () ( first = ( x foo ) bar = ( 2 ) baz = ( ^3 ) )";
    assert_eq!(
        members_outside_reach(unclosed, deleted(gap_of(unclosed, ")", 1))),
        members(&[("/A instance", "method baz")]),
        "first's body closer deleted"
    );
}

// spec: syntax.class-body
#[test]
fn invented_declarations_names_an_empty_or_misplaced_name() {
    let text = "class A = ( | x = 1. | ) ( m: y = ( ^[:z | z] ) class B = () () )";
    let Ok(mut module) = ns_syntax::parse(text) else {
        panic!("the module parses");
    };
    assert!(invented_declarations(text, &module).is_empty());
    // A module's class without a name declares none.
    module.root_class.name.name = String::new();
    assert!(invented_declarations(text, &module).is_empty());
    let ns_syntax::ast::Member::Class(nested) = &mut module.root_class.instance_side.members[1]
    else {
        panic!("B is the second member");
    };
    nested.name.name = String::new();
    module.root_class.instance_side.header_slots[0].name.name = "w".to_string();
    let invented = invented_declarations(text, &module);
    assert_eq!(invented.len(), 2, "{invented:?}");
    assert!(
        invented.iter().any(|found| found.starts_with("class ``")),
        "{invented:?}"
    );
    assert!(
        invented.iter().any(|found| found.starts_with("slot `w`")),
        "{invented:?}"
    );
}

/// Two origins of one damaged text place `c` differently -- in `A`, where
/// the damage deleted the closer of `B`'s instance side, and in `B`, where
/// it deleted the module's last closer -- so the promise holds only what
/// both keep outside their reach at one place: `c` is in reach, and with
/// the late origin, which reaches every member, so is every other.
// spec: syntax.class-body
#[test]
fn a_member_two_origins_place_differently_is_in_reach() {
    let damaged = "class A = () ( class B = () ( b = ( ^1 ) c = ( ^2 ) )";
    let closed_early = "class A = () ( class B = () ( b = ( ^1 ) ) c = ( ^2 ) )";
    let closed_late = "class A = () ( class B = () ( b = ( ^1 ) c = ( ^2 ) ) )";
    let early = deleted(gap_of(closed_early, ")", 3));
    let late = deleted(token_count(closed_late) - 1);
    for (origin, edit) in [(closed_early, early), (closed_late, late)] {
        assert_eq!(
            common::reference_repair::applied(
                origin,
                &ns_syntax::lex(origin).expect("the origin lexes"),
                &[edit]
            )
            .split_whitespace()
            .collect::<Vec<_>>(),
            damaged.split_whitespace().collect::<Vec<_>>(),
            "{origin}"
        );
    }
    let promised = members_promised(&[(closed_early, early), (closed_late, late)]);
    assert!(
        promised.iter().all(|found| found.member != "method c"),
        "{promised:?}"
    );
    assert_eq!(promised, members(&[]));
}
