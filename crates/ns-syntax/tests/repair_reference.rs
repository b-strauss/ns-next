//! The editor's bracket-repair pass held to the exact reference of the
//! editor recovery's definition (`common::reference_repair`): on every
//! single damage of small modules of both dialects whose least repair
//! writes closers or deletes closers only, and which no member head's
//! lift decides, the pass makes exactly the reference's edits.

mod common;

use common::reference_repair::{
    Edit, EditKind, Reference, edited_stream, free_suffix, minimal_repair,
};
use ns_syntax::{Token, TokenKind};

/// The bound the reference is searched to: one edit and, on these small
/// modules, two.
const MAXIMUM_COST: usize = 2;

/// The modules whose single damages the test runs over: nested classes,
/// class sides, header slots, lazy slots, keyword and binary patterns,
/// blocks, closures, tuples, a block type, an interpolation, empty
/// instance sides before a class side and classes nested three deep.
const MODULES: [&str; 15] = [
    "class A = () ( m = ( ^1 ) n: x = ( ^x ) ) : ( k = ( ^3 ) )",
    "class A = () ( class B = () ( b = ( ^1 ) ) c = ( ^2 ) )",
    "class A = ( | x = 1. | ) ( m = ( ^[:y | y] ) )",
    "class A = () ( m = ( ^{1. 2} ) + y = ( ^(y + 1) ) )",
    "class A = () ( class C = () ( a = ( ^1 ) ) : ( b = ( ^2 ) ) z = ( ^5 ) )",
    "class A = () ( lazy l = 3. m = ( ^l ) )",
    "NewspeakNext class A {} { m { ^1 } n: x { ^x } } : { k { ^3 } }",
    "NewspeakNext class A {} { class B {} { b { ^1 } } c { ^2 } }",
    "NewspeakNext class A { | x = 1. | } { m { ^{:y | y} } }",
    "NewspeakNext class A {} { m { ^[1. 2] } f: g <{:Integer | Integer}> { ^g } }",
    "NewspeakNext class A {} { m { ^'a\\(1)b' } }",
    "NewspeakNext class A {} { class C {} { a { ^1 } } : { b { ^2 } } z { ^5 } }",
    "class A = () ( class C = () () : ( k = ( ^3 ) ) z = ( ^5 ) )",
    "NewspeakNext class A {} { class C {} {} : { k { ^3 } } z { ^5 } }",
    "class A = () ( class B = () ( class D = () ( d = ( ^1 ) ) x = ( ^2 ) ) y = ( ^3 ) )",
];

/// An edit in a form both sides write: its gap, and the closer inserted
/// there or `None` for the token deleted.
type Written = (usize, Option<TokenKind>);

/// The lexer's tokens of `source` without the end of input.
fn tokens_of(source: &str) -> Vec<Token> {
    ns_syntax::lex(source)
        .expect("the damaged text lexes")
        .into_iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect()
}

/// Every text one edit away from `source`: each token deleted, but a
/// language id, and each closer inserted before each token and at the end.
fn single_damages(source: &str) -> Vec<String> {
    let tokens = tokens_of(source);
    let mut damages = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let start = token.span.start as usize;
        let end = token.span.end as usize;
        if !(index == 0 && token.span.text(source) == "NewspeakNext") {
            damages.push(format!("{} {}", &source[..start], &source[end..]));
        }
        for closer in [")", "]", "}"] {
            damages.push(format!(
                "{} {closer} {}",
                &source[..start],
                &source[start..]
            ));
        }
    }
    for closer in [")", "]", "}"] {
        damages.push(format!("{source} {closer}"));
    }
    damages
}

fn is_closer(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
    )
}

fn is_opener(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace
    )
}

/// The pass's edits on `damage`: each synthetic closer at the gap of the
/// next token it stands before, each token it left out deleted.
fn pass_edits(damage: &str, tokens: &[Token]) -> Vec<Written> {
    let (repaired, _) = ns_syntax::bracket_repair(damage);
    let mut edits = Vec::new();
    let mut next = 0;
    for token in repaired
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
    {
        if token.span.start == token.span.end {
            edits.push((next, Some(token.kind)));
            continue;
        }
        while tokens[next] != *token {
            edits.push((next, None));
            next += 1;
        }
        next += 1;
    }
    while next < tokens.len() {
        edits.push((next, None));
        next += 1;
    }
    normalized(edits)
}

/// The reference's edits with its free closers at the end.
fn reference_edits(damage: &str, tokens: &[Token], edits: &[Edit]) -> Vec<Written> {
    let mut written: Vec<Written> = edits
        .iter()
        .map(|edit| match edit.kind {
            EditKind::Insert(inserted) => (edit.gap, Some(inserted.kind())),
            EditKind::Delete => (edit.gap, None),
        })
        .collect();
    for closer in free_suffix(&edited_stream(damage, tokens, edits)) {
        written.push((tokens.len(), Some(closer)));
    }
    normalized(written)
}

/// Edits in one order: by gap, at one gap the insertions in their order
/// before the deletion.
fn normalized(mut edits: Vec<Written>) -> Vec<Written> {
    edits.sort_by_key(|(gap, kind)| (*gap, kind.is_none()));
    edits
}

/// Whether a member's head starts at `index` by its tokens: `[access]
/// class Name`, `lazy`, or a pattern's names, keywords, operators and
/// types up to Newspeak3's `=` or NewspeakNext's `{`.
fn member_head_at(source: &str, tokens: &[Token], index: usize, next: bool) -> bool {
    let kind = |position: usize| tokens.get(position).map(|token| token.kind);
    let mut position = index;
    if matches!(
        kind(position),
        Some(TokenKind::Public | TokenKind::Protected | TokenKind::Private)
    ) {
        position += 1;
    }
    if kind(position) == Some(TokenKind::Class) && kind(position + 1) == Some(TokenKind::Identifier)
    {
        return true;
    }
    if tokens
        .get(position)
        .is_some_and(|token| token.span.text(source) == "lazy")
    {
        return true;
    }
    if position > index && kind(position) == Some(TokenKind::Equals) {
        return false;
    }
    let mut angles = 0usize;
    while let Some(current) = kind(position) {
        match current {
            TokenKind::Equals if !next && angles == 0 && position > index => {
                return kind(position + 1) == Some(TokenKind::LeftParenthesis);
            }
            TokenKind::LeftBrace if next && angles == 0 && position > index => return true,
            TokenKind::LessThan => angles += 1,
            TokenKind::GreaterThan => angles = angles.saturating_sub(1),
            TokenKind::Identifier
            | TokenKind::Keyword
            | TokenKind::BinarySelector
            | TokenKind::Colon
            | TokenKind::Bar => {}
            TokenKind::LeftBrace
            | TokenKind::RightBrace
            | TokenKind::LeftBracket
            | TokenKind::RightBracket
                if angles > 0 => {}
            _ => return false,
        }
        position += 1;
    }
    false
}

/// Whether the reference's repair is a member head's lift, rule 2's,
/// which the pass does not make yet: a closer inserted, but at the end,
/// before a member's head -- a class side's closer before a class's head
/// excepted, which a class side's rule decides -- or before an opener, a
/// header's end.
fn lifts_a_member_head(damage: &str, tokens: &[Token], edits: &[Edit]) -> bool {
    let next = damage.trim_start().starts_with("NewspeakNext");
    edits.iter().any(|edit| {
        let EditKind::Insert(inserted) = edit.kind else {
            return false;
        };
        if edit.gap >= tokens.len() || !is_closer(inserted.kind()) {
            return false;
        }
        if is_opener(tokens[edit.gap].kind) {
            return true;
        }
        if !member_head_at(damage, tokens, edit.gap, next) {
            return false;
        }
        // The opener the closer closes, by a plain stack over the tokens
        // before it: a class side's follows a `:`.
        let mut stack = Vec::new();
        for (index, token) in tokens[..edit.gap].iter().enumerate() {
            if is_opener(token.kind) {
                stack.push(index);
            } else if is_closer(token.kind) {
                stack.pop();
            }
        }
        let closes_class_side = stack
            .last()
            .is_some_and(|opener| *opener > 0 && tokens[*opener - 1].kind == TokenKind::Colon);
        !closes_class_side
    })
}

/// Whether every edit inserts a closer or deletes one.
fn closers_only(tokens: &[Token], edits: &[Edit]) -> bool {
    edits.iter().all(|edit| match edit.kind {
        EditKind::Insert(inserted) => is_closer(inserted.kind()),
        EditKind::Delete => is_closer(tokens[edit.gap].kind),
    })
}

// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.class-side
// spec: syntax.next.class-body
#[test]
fn every_single_damage_the_bracket_rules_decide_is_repaired_as_the_definition_repairs_it() {
    let mut decided = 0;
    let mut lifts = 0;
    let mut disagreements = Vec::new();
    for module in MODULES {
        assert!(
            common::reference_repair::well_formed(module),
            "{module} is well formed"
        );
        for damage in single_damages(module) {
            let Reference::Repaired { edits, .. } = minimal_repair(&damage, MAXIMUM_COST) else {
                continue;
            };
            let tokens = tokens_of(&damage);
            if !closers_only(&tokens, &edits) {
                continue;
            }
            if lifts_a_member_head(&damage, &tokens, &edits) {
                lifts += 1;
                continue;
            }
            decided += 1;
            let expected = reference_edits(&damage, &tokens, &edits);
            let found = pass_edits(&damage, &tokens);
            if expected != found {
                disagreements.push(format!(
                    "{damage}\n  reference {expected:?}\n  pass      {found:?}"
                ));
            }
        }
    }
    assert!(decided > 300, "{decided} damages the bracket rules decide");
    assert!(
        disagreements.is_empty(),
        "{} of {decided} damages disagree ({lifts} left to the member heads' lift):\n{}",
        disagreements.len(),
        disagreements.join("\n")
    );
}
