use super::{PlacedKind, RepairStart, Repaired, repair};
use crate::ast::SidePlace;
use crate::lexer::{Lexer, dialect_of};
use crate::token::{Token, TokenKind};
use indoc::indoc;
use std::path::{Path, PathBuf};

/// The lexer's tokens of `source`, its refusals left aside, and the pass's
/// answer for them.
fn run(source: &str) -> (Vec<Token>, Repaired) {
    let dialect = dialect_of(source);
    let (tokens, _) = Lexer::new(source, dialect).run();
    let repaired = repair(source, &tokens, dialect, RepairStart::Module);
    (tokens, repaired)
}

/// Whether `token` is one the pass wrote: a closer of no width.
fn is_synthetic(token: Token) -> bool {
    token.kind != TokenKind::EndOfInput && token.span.start == token.span.end
}

/// The tokens' spellings, one space apart, a synthetic closer written
/// `⟨)⟩` and an interpolation's `⟨)'⟩`, the end of input left out.
fn spelled(source: &str, tokens: &[Token]) -> String {
    tokens
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .map(|token| {
            if is_synthetic(*token) {
                let closer = match token.kind {
                    TokenKind::RightParenthesis => ")",
                    TokenKind::RightBracket => "]",
                    TokenKind::RightBrace => "}",
                    _ => ")'",
                };
                format!("⟨{closer}⟩")
            } else {
                token.span.text(source).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The repaired tokens' spellings (`spelled`) and the diagnostics'
/// messages.
fn repaired(source: &str) -> (String, Vec<String>) {
    let (_, repaired) = run(source);
    (
        spelled(source, &repaired.tokens),
        repaired
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect(),
    )
}

/// The tokens' spellings with no repair.
fn lexed(source: &str) -> String {
    let (tokens, _) = run(source);
    spelled(source, &tokens)
}

/// `lexed(source)` with the `occurrence`-th (from 0) token spelled
/// `spelling` left out.
fn without(source: &str, spelling: &str, occurrence: usize) -> String {
    let (tokens, _) = run(source);
    let mut seen = 0;
    let kept: Vec<Token> = tokens
        .into_iter()
        .filter(|token| {
            if token.kind != TokenKind::EndOfInput && token.span.text(source) == spelling {
                seen += 1;
                seen - 1 != occurrence
            } else {
                true
            }
        })
        .collect();
    spelled(source, &kept)
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.ns` source of `goldens/language/syntax` and the formal model's
/// syntax fixtures that `parse` accepts, but for object literals' gaps.
fn well_formed_modules() -> Vec<(PathBuf, String)> {
    let mut modules = Vec::new();
    for directory in [
        "goldens/language/syntax",
        "formal-model/fixtures/syntax/modules",
    ] {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(repository().join(directory))
            .expect("the directory exists")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "ns"))
            .collect();
        paths.sort();
        for path in paths {
            let source = std::fs::read_to_string(&path).expect("the source reads");
            if crate::parse_but_for_object_literal_gaps(&source).is_some() {
                modules.push((path, source));
            }
        }
    }
    assert!(modules.len() > 100, "the well-formed modules are found");
    modules
}

/// Every text one bracket edit away from `source`: each token deleted,
/// and each of `(`, `)`, `[`, `]`, `{` and `}` inserted before each token.
fn single_damages(source: &str) -> Vec<String> {
    let (tokens, _) = run(source);
    let mut damages = Vec::new();
    for token in &tokens {
        let start = token.span.start as usize;
        let end = token.span.end as usize;
        if token.kind != TokenKind::EndOfInput {
            damages.push(format!("{} {}", &source[..start], &source[end..]));
        }
        for inserted in ["(", ")", "[", "]", "{", "}"] {
            damages.push(format!(
                "{} {inserted} {}",
                &source[..start],
                &source[start..]
            ));
        }
    }
    damages
}

/// Whether the placements of `repaired` nest: sorted by start, each
/// group's end a closer of its opener's kind, each placement inside the
/// one enclosing it -- a group from its opener to its closer, a member
/// from its first token to the token before its end -- and each member
/// ending at its side's closer at the latest.
fn placements_nest(repaired: &Repaired) -> Result<(), String> {
    let tokens = &repaired.tokens;
    let placed = &repaired.placed;
    if !placed.windows(2).all(|pair| pair[0].start < pair[1].start) {
        return Err("the placements are not sorted by start".to_string());
    }
    // Each open placement's last token and kind.
    let mut enclosing: Vec<(usize, PlacedKind)> = Vec::new();
    for placement in placed {
        let last = if placement.kind == PlacedKind::Member {
            if placement.end <= placement.start {
                return Err(format!("{placement:?} ends before it starts"));
            }
            placement.end - 1
        } else {
            let opener = tokens[placement.start].kind;
            let closer = tokens[placement.end].kind;
            let pairs = matches!(
                (opener, closer),
                (TokenKind::LeftParenthesis, TokenKind::RightParenthesis)
                    | (TokenKind::LeftBracket, TokenKind::RightBracket)
                    | (TokenKind::LeftBrace, TokenKind::RightBrace)
            );
            if !pairs {
                return Err(format!("{placement:?} pairs {opener:?} with {closer:?}"));
            }
            placement.end
        };
        while enclosing
            .last()
            .is_some_and(|(enclosing_last, _)| *enclosing_last < placement.start)
        {
            enclosing.pop();
        }
        if let Some((enclosing_last, enclosing_kind)) = enclosing.last() {
            if last > *enclosing_last {
                return Err(format!(
                    "{placement:?} reaches out of its enclosing placement"
                ));
            }
            if placement.kind == PlacedKind::Member
                && matches!(
                    enclosing_kind,
                    PlacedKind::InstanceSide | PlacedKind::ClassSide
                )
                && placement.end > *enclosing_last
            {
                return Err(format!("{placement:?} ends past its side's closer"));
            }
        }
        enclosing.push((last, placement.kind));
    }
    if tokens.last().map(|token| token.kind) != Some(TokenKind::EndOfInput) {
        return Err("the tokens do not end with the end of input".to_string());
    }
    Ok(())
}

/// Whether the placed groups' openers and closers, read alone in token
/// order, pair by a plain stack.
fn placed_groups_pair(repaired: &Repaired) -> bool {
    let mut events: Vec<(usize, bool, usize)> = Vec::new();
    for (number, placement) in repaired.placed.iter().enumerate() {
        if placement.kind != PlacedKind::Member {
            events.push((placement.start, true, number));
            events.push((placement.end, false, number));
        }
    }
    events.sort_by_key(|(index, opens, _)| (*index, !*opens));
    let mut stack = Vec::new();
    for (_, opens, number) in events {
        if opens {
            stack.push(number);
        } else if stack.pop() != Some(number) {
            return false;
        }
    }
    stack.is_empty()
}

/// The single damages of the well-formed modules the properties run
/// over, each with its tokens and the pass's answer.
fn damaged_runs(mut check: impl FnMut(&str, &[Token], &Repaired)) {
    for (_, source) in well_formed_modules() {
        let damages = single_damages(&source);
        for damage in &damages {
            let (tokens, repaired) = run(damage);
            check(damage, &tokens, &repaired);
        }
    }
}

// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_balanced_stream_is_answered_as_it_is() {
    for (path, source) in well_formed_modules() {
        let (tokens, repaired) = run(&source);
        assert_eq!(
            spelled(&source, &repaired.tokens),
            spelled(&source, &tokens),
            "{}",
            path.display()
        );
        assert_eq!(repaired.tokens, tokens, "{}", path.display());
        assert!(
            repaired.diagnostics.is_empty(),
            "{}: {:?}",
            path.display(),
            repaired.diagnostics
        );
    }
}

// spec: syntax.compilation-unit
// spec: syntax.instance-side
#[test]
fn a_closer_that_closes_nothing_is_dropped() {
    let (tokens, diagnostics) = repaired("class A = () ( ) )");
    assert_eq!(tokens, "class A = ( ) ( )");
    assert_eq!(diagnostics, ["unexpected `)`: it closes no open group"]);
    let (_, repaired) = run("class A = () ( ) )");
    assert_eq!(repaired.diagnostics[0].rule, "syntax.compilation-unit");
}

/// A closer that closes nothing in the module's class's head, before a
/// NewspeakNext clause's receiver in parentheses, leaves the header and the
/// instance side after it as they are: the parenthesized group is the
/// clause's, as the class's head reads it, and no header lost its opener.
// spec: syntax.next.inheritance-clause.parenthesized
#[test]
fn a_dropped_closer_before_a_parenthesized_receiver_keeps_the_header() {
    let source = indoc! {"
        NewspeakNext
        class R extends } (self kind) Base {} {
          public method main { }
        }
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class R extends ( self kind ) Base { } { public method main { } }"
    );
    assert_eq!(diagnostics, ["unexpected `}`: it closes no open group"]);
    let (_, result) = run(source);
    let kinds: Vec<PlacedKind> = result.placed.iter().map(|placed| placed.kind).collect();
    assert_eq!(
        kinds,
        [
            PlacedKind::Header,
            PlacedKind::InstanceSide,
            PlacedKind::Member,
            PlacedKind::Body
        ]
    );
}

/// A closer inside a member closes its group, the code groups above it
/// left open, and a closer of no open group inside a member is kept: both
/// are the parser's to repair, and the method's body ends at its own
/// closer.
// spec: syntax.method
// spec: syntax.block
// spec: syntax.next.method
#[test]
fn a_closer_inside_a_member_closes_its_group_and_leaves_the_rest_to_the_parser() {
    for (source, closer) in [
        ("class A = () ( m = ( [ 1 ) )", ")"),
        ("class A = () ( m = ( ^x ] ) )", ")"),
        ("NewspeakNext class A {} { method m { return (1 } }", "}"),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, lexed(source), "{source}");
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        let (_, repaired) = run(source);
        let body = repaired
            .placed
            .iter()
            .find(|placement| placement.kind == PlacedKind::Body)
            .expect("the body of m is placed");
        let closers: Vec<usize> = repaired
            .tokens
            .iter()
            .enumerate()
            .filter(|(_, token)| token.span.text(source) == closer)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(body.end, closers[1], "{source}");
    }
}

// spec: syntax.method
// spec: syntax.block
// spec: syntax.instance-side
#[test]
fn the_end_of_input_closes_every_open_group() {
    let (tokens, diagnostics) = repaired("class A = () ( m = ( [ 1");
    assert_eq!(tokens, "class A = ( ) ( m = ( [ 1 ⟨]⟩ ⟨)⟩ ⟨)⟩");
    assert_eq!(
        diagnostics,
        [
            "expected `]` to close the block before the end of the text",
            "expected `)` to close the method's body before the end of the text",
            "expected `)` to close the instance side before the end of the text",
        ]
    );
    let (_, repaired) = run("class A = () ( m = ( [ 1");
    let rules: Vec<&str> = repaired
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.rule)
        .collect();
    assert_eq!(
        rules,
        ["syntax.block", "syntax.method", "syntax.instance-side"]
    );
}

/// Nothing may follow the module's class but its class side, so the
/// closer before `n` is the surplus one, and `n` and `o` stay in the
/// side. Where the closer before it cannot end the method's body either
/// -- a `.` follows it -- that one is the surplus: the members stay in
/// the side all the same.
// spec: syntax.class-side
// spec: syntax.instance-side
// spec: syntax.next.class-body
#[test]
fn a_side_closer_followed_by_a_member_of_the_top_level_class_is_surplus() {
    for (source, closer, occurrence, group) in [
        (
            indoc! {"
                class A = () (
                  m = ( ^x foo: 1 ) )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            ")",
            2,
            "the instance side",
        ),
        (
            indoc! {"
                class A = () (
                  m = ( ^x * 1 + 2) . ^3 )
                  n = ( ^2 )
                  o = ( ^3 )
                )
            "},
            ")",
            1,
            "the method's body",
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
            "}",
            2,
            "the instance side",
        ),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, without(source, closer, occurrence), "{source}");
        assert_eq!(
            diagnostics,
            [format!("unexpected `{closer}`: {group} cannot end here")],
            "{source}"
        );
    }
}

/// Where the text after a closer closes every group open at it, a closer
/// that ends its group before what cannot follow the group is the
/// surplus one: deleting it is the one repair, and closing the group
/// there would move the members after it out of their class.
// spec: syntax.method
// spec: syntax.instance-side
#[test]
fn a_closer_that_ends_its_group_too_early_is_the_surplus_one() {
    for (source, occurrence) in [
        ("class A = () ( m = ( ) ^1 ) n = ( ^2 ) )", 1),
        (
            indoc! {"
                class A = () (
                  class B = () (
                    class D = () (
                      d = ( ) ^1
                    )
                  )
                  x = ( ^2 )
                )
                y = ( ^3 )
                )
            "},
            3,
        ),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, without(source, ")", occurrence), "{source}");
        assert_eq!(
            diagnostics,
            ["unexpected `)`: the method's body cannot end here"],
            "{source}"
        );
    }
}

/// A NewspeakNext body cannot end right after a statement's `return`, as
/// Newspeak3's cannot after `^`: the closer there is the surplus one. After
/// an operand `return` is a unary message, and the body may end there.
// spec: syntax.next.return
// spec: syntax.next.method
#[test]
fn a_closer_right_after_return_is_the_surplus_one() {
    let source = "NewspeakNext class A {} { method m { return } 1 } method n { return 2 } }";
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(tokens, without(source, "}", 1), "{source}");
    assert_eq!(
        diagnostics,
        ["unexpected `}`: the method's body cannot end here"],
        "{source}"
    );
    let sent = "NewspeakNext class A {} { method m { e return } method n { return 2 } }";
    let (tokens, diagnostics) = repaired(sent);
    assert_eq!(tokens, lexed(sent), "{sent}");
    assert!(diagnostics.is_empty(), "{sent}: {diagnostics:?}");
}

/// A stray closer between a side's closer and what may follow it is the
/// surplus one, not the side's closer: the head or the class side after
/// it is read past it.
// spec: syntax.class-side
// spec: syntax.instance-side
// spec: syntax.next.class-body
#[test]
fn a_stray_closer_after_a_sides_closer_is_the_surplus_one() {
    for (source, closer, occurrence, reason) in [
        (
            "class A = () ( m = ( ^1 ) ) : ) ( k = ( ^3 ) )",
            ")",
            3,
            "it closes no open group",
        ),
        (
            "class A = () ( class B = () ( b = ( ^1 ) ) c ) = ( ^2 ) )",
            ")",
            4,
            "the instance side cannot end here",
        ),
        (
            "NewspeakNext class A {} { class C {} { method a { return 1 } } : { method b { return 2 } } m ) { return 3 } }",
            ")",
            0,
            "it closes no open group",
        ),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, without(source, closer, occurrence), "{source}");
        assert_eq!(
            diagnostics,
            [format!("unexpected `{closer}`: {reason}")],
            "{source}"
        );
    }
}

/// A side's opener begins no block's parameters, so a `:` and an opener
/// right after it begin the class side, the empty instance side closed
/// before the `:`.
// spec: syntax.class-side
// spec: syntax.next.class-body
#[test]
fn a_colon_right_after_a_sides_opener_begins_the_class_side() {
    for (source, closer) in [
        (
            "class A = () ( class C = () ( : ( k = ( ^3 ) ) z = ( ^5 ) )",
            ")",
        ),
        (
            "NewspeakNext class A {} { class C {} { : { method k { return 3 } } method z { return 5 } }",
            "}",
        ),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(
            tokens,
            lexed(source).replacen(" : ", &format!(" ⟨{closer}⟩ : "), 1),
            "{source}"
        );
        assert_eq!(
            diagnostics,
            [format!(
                "expected `{closer}` to close the instance side before the class side"
            )]
        );
    }
}

/// A group a type annotation leaves open closes before the type's `>`
/// when the body's opener follows it, which no group of a head holds:
/// the group lost its closer, rather than the `>` being one too many.
/// After it, `n {` without the word `method` is no head, left to the
/// parser.
// spec: syntax.next.type
// spec: syntax.next.return-type
// spec: syntax.next.method
#[test]
fn a_group_left_open_in_a_type_closes_before_the_head_ends() {
    for source in [
        "NewspeakNext class A {} { method m: f <{:Integer | Integer> { return f } n { return 2 } }",
        "NewspeakNext class A {} { method m -> <{:Integer | Integer> { return f } n { return 2 } }",
        "NewspeakNext class A {} { method m: f <{:Integer | Integer> { return f } method n { return 2 } }",
        "NewspeakNext class A {} { method m -> <{:Integer | Integer> { return f } method n { return 2 } }",
        "class A = () ( m ^<(Integer> = ( ^1 ) n = ( ^2 ) )",
    ] {
        let (tokens, diagnostics) = repaired(source);
        let closer = if source.starts_with("class") {
            ")"
        } else {
            "}"
        };
        assert_eq!(tokens, closed_before(source, ">", 0, closer), "{source}");
        let noun = if source.starts_with("class") {
            "the type in parentheses"
        } else {
            "the block type"
        };
        assert_eq!(
            diagnostics,
            [format!(
                "expected `{closer}` to close {noun} before the type's `>`"
            )],
            "{source}"
        );
    }
}

// spec: syntax.class-side
// spec: syntax.next.class-body
// spec: syntax.next.method
#[test]
fn a_colon_and_opener_after_a_member_begin_the_class_side() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          method m { return 1
        : { method make { return 2 } }
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class A { } { method m { return 1 ⟨}⟩ ⟨}⟩ : { method make { return 2 } }"
    );
    assert_eq!(
        diagnostics,
        [
            "expected `}` to close the method's body before the class side",
            "expected `}` to close the instance side before the class side",
        ]
    );
}

// spec: syntax.next.type
// spec: syntax.next.class-body
#[test]
fn a_colon_and_brace_inside_a_block_type_begin_nothing() {
    for source in [
        indoc! {"
            NewspeakNext
            class A {} {
              method m: f <{:{:Integer} | Integer}> { return f }
              method n { return 2 }
            }
        "},
        indoc! {"
            NewspeakNext
            class A {} {
              method m {
                | g <{:Integer :{:Integer} | Integer}> |
                return g
              }
            }
        "},
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, lexed(source));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }
}

/// A class side holds methods only: a class's head on one closes it.
// spec: syntax.class-side
// spec: syntax.next.class-body
#[test]
fn a_class_head_on_a_class_side_closes_the_class_side() {
    for (source, closer) in [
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
            ")",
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
            "}",
        ),
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(
            tokens,
            lexed(source).replace("class D", &format!("⟨{closer}⟩ class D")),
            "{source}"
        );
        assert_eq!(
            diagnostics,
            [format!(
                "expected `{closer}` to close the class side before the next member"
            )]
        );
    }
}

// spec: syntax.next.interpolation
// spec: lex.next.string.interpolation
#[test]
fn an_interpolation_left_open_closes_at_the_end() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          method m { return 'a\\(x [ 1
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class A { } { method m { return 'a\\( x [ 1 ⟨]⟩ ⟨)'⟩ ⟨}⟩ ⟨}⟩"
    );
    assert_eq!(
        diagnostics[1],
        "expected `)` to close the interpolation before the end of the text"
    );
    let (_, repaired) = run(source);
    let tail = repaired
        .tokens
        .iter()
        .find(|token| token.kind == TokenKind::StringTail)
        .expect("a synthetic tail");
    assert_eq!(tail.span.start, tail.span.end);
    assert_eq!(repaired.diagnostics[1].rule, "syntax.next.interpolation");
}

/// An object literal nested in another one holds its own members: where
/// the inner literal's side lost its `}`, `method x` stays its member
/// rather than lifting out of it to the outer literal, and the closers
/// after it close the groups below as the text has them.
// spec: syntax.next.object-literal
// spec: syntax.next.method
#[test]
fn a_literal_nested_in_a_literal_holds_its_own_members() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          method m { return object { | s = object {} { method x { return 1 } . | } { method y { return 2 } } }
        }
    "};
    let (tokens, _) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class A { } { method m { return object { | s = object { } \
         { method x { return 1 } . | } { method y { return 2 } } } } ⟨}⟩"
    );
}

/// A pass started in a side reads its tokens as the side's members: a
/// closer of no group the tokens opened is surplus, a class's head on a
/// class side ends nothing, and the end of the input closes the groups
/// the tokens opened, never the side.
// spec: syntax.instance-side
// spec: syntax.class-side
#[test]
fn a_pass_started_in_a_side_reads_its_members() {
    let source = "m = ( ^1 ) ) n = ( ^2";
    let (tokens, _) = run(source);
    let repaired = repair(
        source,
        &tokens,
        crate::ast::Dialect::Newspeak3,
        RepairStart::Side(SidePlace::Instance),
    );
    assert_eq!(
        spelled(source, &repaired.tokens),
        "m = ( ^ 1 ) n = ( ^ 2 ⟨)⟩"
    );
    let messages: Vec<&str> = repaired
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "unexpected `)`: it closes no open group",
            "expected `)` to close the method's body before the end of the text",
        ]
    );
    assert_eq!(repaired.diagnostics[0].rule, "syntax.instance-side");
    let source = "b = ( ^1 ) class D = () ()";
    let (tokens, _) = run(source);
    let repaired = repair(
        source,
        &tokens,
        crate::ast::Dialect::Newspeak3,
        RepairStart::Side(SidePlace::Class),
    );
    assert_eq!(repaired.tokens, tokens);
    assert!(repaired.diagnostics.is_empty());
}

// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn every_placement_nests_in_order() {
    damaged_runs(|damage, _, repaired| {
        if let Err(error) = placements_nest(repaired) {
            panic!("{damage}: {error}");
        }
    });
}

// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn the_placed_groups_pair_as_a_stack() {
    damaged_runs(|damage, _, repaired| {
        assert!(placed_groups_pair(repaired), "{damage}");
    });
}

/// The first tokens of `class`'s members at every depth, and each of its
/// groups and its methods' bodies by kind, opener and closer, as `parse`
/// recorded them.
fn parsed_placements(
    class: &crate::ast::ClassDeclaration,
    members: &mut Vec<u32>,
    groups: &mut Vec<(PlacedKind, u32, u32)>,
) {
    use crate::ast::Member;
    let side = &class.instance_side;
    if let (Some(all), Some(own)) = (&side.delimiters, &side.members_delimiters) {
        groups.push((PlacedKind::Header, all.open.start, u32::MAX));
        groups.push((
            PlacedKind::InstanceSide,
            own.open.start,
            own.close.map_or(u32::MAX, |close| close.start),
        ));
    }
    if let Some(class_side) = &class.class_side
        && let Some(delimiters) = &class_side.delimiters
    {
        groups.push((
            PlacedKind::ClassSide,
            delimiters.open.start,
            delimiters.close.map_or(u32::MAX, |close| close.start),
        ));
    }
    let sides = std::iter::once(side).chain(class.class_side.iter());
    for body in sides {
        for member in &body.members {
            match member {
                Member::Method(method) => {
                    members.push(method.span.start);
                    if let Some(delimiters) = &method.body_delimiters {
                        groups.push((
                            PlacedKind::Body,
                            delimiters.open.start,
                            delimiters.close.map_or(u32::MAX, |close| close.start),
                        ));
                    }
                }
                Member::LazySlot(slot) => members.push(slot.span.start),
                Member::Class(nested) => {
                    members.push(nested.span.start);
                    parsed_placements(nested, members, groups);
                }
            }
        }
    }
}

/// Where `source`, a module `parse` accepts, is placed otherwise than
/// `parse` reads it: the pass places exactly `parse`'s members and groups
/// -- a header from its opener to the token before the instance side's
/// opener, the sides and the methods' bodies at the delimiters `parse`
/// recorded -- and each member reaches to the next member of its side or
/// to its side's closer.
fn placement_failures(label: &str, source: &str) -> Vec<String> {
    let module = crate::parse_but_for_object_literal_gaps(source).expect("well formed");
    let mut members = Vec::new();
    let mut groups = Vec::new();
    parsed_placements(&module.root_class, &mut members, &mut groups);
    let (_, repaired) = run(source);
    let start_of = |index: usize| repaired.tokens[index].span.start;
    let placed_members: Vec<u32> = repaired
        .placed
        .iter()
        .filter(|placement| placement.kind == PlacedKind::Member)
        .map(|placement| start_of(placement.start))
        .collect();
    members.sort_unstable();
    if placed_members != members {
        return vec![format!(
            "{label}: members at {placed_members:?}, parse's at {members:?}"
        )];
    }
    let mut failures = Vec::new();
    let mut placed_groups: Vec<(PlacedKind, u32, u32)> = Vec::new();
    for placement in &repaired.placed {
        if placement.kind == PlacedKind::Member {
            continue;
        }
        let end = if placement.kind == PlacedKind::Header {
            u32::MAX
        } else {
            start_of(placement.end)
        };
        placed_groups.push((placement.kind, start_of(placement.start), end));
        // The header's closer stands right before the instance side's
        // opener.
        if placement.kind == PlacedKind::Header
            && repaired.tokens[placement.end + 1].kind != repaired.tokens[placement.start].kind
        {
            failures.push(format!("{label}: {placement:?} ends early"));
        }
    }
    let key = |group: &(PlacedKind, u32, u32)| (group.1, group.0 as u8);
    placed_groups.sort_by_key(key);
    groups.sort_by_key(key);
    if placed_groups != groups {
        failures.push(format!(
            "{label}: groups {placed_groups:?}, parse's {groups:?}"
        ));
    }
    failures.extend(
        member_end_failures(&repaired)
            .into_iter()
            .map(|failure| format!("{label}: {failure}")),
    );
    failures
}

/// The members whose end is neither the next member of their side nor
/// their side's closer.
fn member_end_failures(repaired: &Repaired) -> Vec<String> {
    let sides: Vec<_> = repaired
        .placed
        .iter()
        .filter(|placement| {
            matches!(
                placement.kind,
                PlacedKind::InstanceSide | PlacedKind::ClassSide
            )
        })
        .collect();
    let members: Vec<_> = repaired
        .placed
        .iter()
        .filter(|placement| placement.kind == PlacedKind::Member)
        .collect();
    // A member's side is the innermost side around it; a member of the
    // module's own level has none.
    let side_of = |start: usize| {
        sides
            .iter()
            .filter(|side| side.start < start && start < side.end)
            .max_by_key(|side| side.start)
            .map(|side| (side.start, side.end))
    };
    let mut failures = Vec::new();
    for (position, member) in members.iter().enumerate() {
        let side = side_of(member.start);
        let next = members[position + 1..]
            .iter()
            .find(|other| side_of(other.start) == side);
        let expected = match (next, side) {
            (Some(next), _) => Some(next.start),
            (None, Some((_, closer))) => Some(closer),
            (None, None) => None,
        };
        if let Some(expected) = expected
            && member.end != expected
        {
            failures.push(format!(
                "the member at token {} ends at token {}, not {expected}",
                member.start, member.end
            ));
        }
    }
    failures
}

/// The `class` that begins the module's class declaration: the first,
/// but a `class` the module begins with that is its language id, where a
/// `toplevelClass` follows it (`toplevel_class_starts`).
fn declared_class(tokens: &[Token]) -> Option<&Token> {
    let kind = |index: usize| {
        tokens
            .get(index)
            .map_or(TokenKind::EndOfInput, |token| token.kind)
    };
    let language_id = crate::parser::is_name(kind(0))
        && crate::parser::toplevel_class_starts(|offset| kind(1 + offset));
    tokens
        .iter()
        .skip(usize::from(language_id))
        .find(|token| token.kind == TokenKind::Class)
}

/// `source`'s class declared again as the one member of an outer class's
/// instance side, in its dialect, where `parse` accepts the result: every
/// class head the modules write is placed nested as well as at the top.
fn nested(source: &str) -> Option<String> {
    let (tokens, _) = run(source);
    let class = declared_class(&tokens)?;
    let split = class.span.start as usize;
    let (prefix, declaration) = source.split_at(split);
    let wrapped = if dialect_of(source) == crate::ast::Dialect::NewspeakNext {
        format!("{prefix}class Outer {{}} {{ {declaration}\n}}")
    } else {
        format!("{prefix}class Outer = () ( {declaration}\n)")
    };
    crate::parse_but_for_object_literal_gaps(&wrapped).map(|_| wrapped)
}

/// On a module `parse` accepts, the pass places exactly `parse`'s members
/// and groups, and each member reaches to the next member of its side or
/// to its side's closer -- on every well-formed module, its class nested
/// in an outer class, and the class heads written here, each at the top
/// and nested.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn on_a_well_formed_module_the_placements_are_parses_members() {
    let heads = [
        "class A = () ( class B = p = (S) foo ( ) ( ) m = ( ) )",
        "class A = () ( class B = S <: M <: N ( ) ( ) m = ( ) )",
        "class A = () ( class B new: x = S new: x ( ) ( ) : ( ) m = ( ) )",
        "class A = () ( class B = p = S foo bar ( ) ( ) m = ( ) )",
        "class A = () ( class B[T] = ( ) ( ) m = ( ) )",
        "NewspeakNext class A {} { class B extends S with M {} {} method m { } }",
        "NewspeakNext class A {} { class B extends (S) foo with M {} {} method m { } }",
        "NewspeakNext class A {} { class B x: a extends S new: a with M1 m: a {} {} method m { } }",
        "NewspeakNext class A {} { class B[T] extends S {} {} : {} method m { } }",
        "NewspeakNext class A {} { class B[T satisfies U] {} {} method m { } }",
        // A `>` of a clause is an operator, but where it closes a pattern
        // literal; a `<` after `<-:` is an asynchronous binary message's.
        "class A = () ( class B = S > (x) foo ( ) ( ) m = ( ) )",
        "class A = () ( class B = S foo: <_> ( ) ( ) m = ( ) )",
        "class A = () ( class B = S at: x <-: < (y) ( ) ( ) m = ( ) )",
        "NewspeakNext class A {} { class B extends S > {} with M {} {} method m { } }",
        "NewspeakNext class A {} { class B extends S foo: <_> {} {} method m { } }",
        // A factory's return type and where clause hold no header.
        "NewspeakNext class A {} { class B x: a -> <T> where { T satisfies U :: receiverType } {} {} method m { } }",
        // A later `=` of a clause read without a factory is an operator.
        "class B = self e = (S) ( ) ( )",
        "class A = () ( class B = self e = (S) ( ) ( ) m = ( ) )",
        "class B = outer A e = (x) ( ) ( )",
        "class A = () ( class B = outer A e = (x) ( ) ( ) m = ( ) )",
        // A `<` touching a `||` is part of its operator, and a `>=` closes
        // a pattern with its `>`, an operator following.
        "class B = S foo: x ||< e > (y) bar ( ) ( )",
        "class A = () ( class B = S foo: x ||< e > (y) bar ( ) ( ) m = ( ) )",
        "class B = S foo: <_>= x > (y) bar ( ) ( )",
        "class A = () ( class B = S foo: <_>= x > (y) bar ( ) ( ) m = ( ) )",
        // Three groups after a factory reading's `=`: the factory reading
        // ends at its second group, and no third may follow it, so an
        // accepted text reads the clause `p = ( … )` and the second group
        // is the header.
        "class A = p = ( self ) ( x ) ( )",
        "class A <[T]> = p = ( 1 ) ( x ) ( )",
        "class A = p = ( 1 ) ( | x | ) ( )",
        "class A = p = ( 1 ) ( 2 ) ( m = ( ) ) : ( k = ( ) )",
        "class A = p = ( a ) ( b ) ( c = ( ) )",
        "class O = () ( class A = p = ( 1 ) ( x ) ( ) m = ( ) )",
        "class O = () ( class A = p = ( a ) ( b ) ( c = ( ) ) m = ( ) )",
        "class A = p = ( 1 ) ( ) : ( )",
        "class O = () ( class A = p = ( 1 ) ( ) : ( ) m = ( ) )",
        // A `|` or `||` after an operand is a binary operator, whose
        // argument a group after it is.
        "NewspeakNext class B extends (S) foo | { :x | x } { | y = 1. | } {}",
        "NewspeakNext class B extends (S) foo || { 1 } {} {}",
        // A binary method's `<` after its access modifier opens no type.
        "class A = () ( public < other = ( ^1 ) m = ( ) )",
        "NewspeakNext class A {} { public method < other { return 1 } method m { } }",
    ];
    let mut failures = Vec::new();
    let mut checked = 0;
    for head in heads {
        assert!(
            crate::parse_but_for_object_literal_gaps(head).is_some(),
            "{head} is well formed"
        );
        failures.extend(placement_failures(head, head));
        checked += 1;
    }
    for (path, source) in well_formed_modules() {
        let label = path.display().to_string();
        failures.extend(placement_failures(&label, &source));
        if let Some(wrapped) = nested(&source) {
            failures.extend(placement_failures(&format!("{label}, nested"), &wrapped));
            checked += 1;
        }
        checked += 1;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(checked > 200, "the nested modules are checked");
}

/// Whether R places every member and group of each of `heads`, every one
/// well formed, where `parse` does, at the top level and nested.
fn heads_placed_as_parsed(heads: &[&str]) {
    let mut failures = Vec::new();
    for head in heads {
        assert!(
            crate::parse_but_for_object_literal_gaps(head).is_some(),
            "{head} is well formed"
        );
        failures.extend(placement_failures(head, head));
        let wrapped = nested(head).expect("the class nests");
        failures.extend(placement_failures(&format!("{head}, nested"), &wrapped));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The module's groups and the pass take a class's head from its one
/// reader (`ClassReader`): no group inside its factory's pattern, its
/// where clause's among them, is one of its skeleton's, and its clause
/// reads `<` and `>` by `ClausePatterns` -- a binary operator
/// after a `<-:` is an asynchronous message's, a `<` after an operand an
/// operator, a `>` after a pattern literal's own `>` one -- so that a
/// group after such an operator is its argument, and a group after a `:`
/// is no header. A NewspeakNext argument
/// that holds a `.` or begins with `||`, counted as a group of the
/// skeleton, made the three groups from it a header, an instance side and
/// a class side that lost its colon.
// spec: syntax.next.class-declaration
// spec: syntax.class-declaration
// spec: syntax.eventual-send
// spec: syntax.binary-operator
// spec: syntax.where-clause
// spec: syntax.next.where-clause
#[test]
fn the_modules_groups_read_the_classs_clause_as_the_pass_does() {
    heads_placed_as_parsed(&[
        "NewspeakNext class B extends S foo: x <-: > { a. b } {} {}",
        "NewspeakNext class B extends S foo: x <-: > { || y || a } {} {}",
        "NewspeakNext class B extends S foo: x <-: | { a. b } {} {}",
        "NewspeakNext class B extends S foo: x <-: || { a. b } {} {}",
        "NewspeakNext class B extends S foo: x <-: = { a. b } {} {}",
        "NewspeakNext class B extends S foo: x <-: < y > { a. b } {} {}",
        "NewspeakNext class B extends S foo: x < y > { a. b } {} {}",
        "NewspeakNext class B[T] extends S foo: x < y > { a. b } {} {}",
        "NewspeakNext class B x: a <T> -> <U> extends S foo: x < y > { a. b } {} {}",
        "NewspeakNext class B extends S foo: <_> > { a. b } {} {}",
        "NewspeakNext class B extends S foo: 1 = { a. b } {} {}",
        "NewspeakNext class B extends S foo: (x) = {} {} {}",
        "NewspeakNext class B extends S foo: {} = {} {} {}",
        "NewspeakNext class B extends S foo: x <-: > { a. b } with M {} {} : {}",
        "NewspeakNext class B new: p <T> where { E satisfies B:: arg 1 } extends S {} {}",
        "NewspeakNext class B new: p <T> where { E satisfies B:: arg 1 } {} {}",
        "NewspeakNext class B new: p <T> -> <{:A | R}> where { E satisfies B:: arg 1 } extends S {} {}",
        "class B = S foo: x <-: > (y) ( ) ( )",
        "class B = S foo: x = (y) ( ) ( )",
        "class B = S foo: x <-: = (y) ( ) ( )",
        "class B = S foo [ x ] : ( y ) ( ) ( )",
        "class B = S foo: x <-: < y > (z) ( ) ( ) : ( )",
        "class B new: p <T> where { E <: B:: arg 1 } = S () ()",
        "class B new: p <T> where { E <: B:: arg 1 } = ( ) ( )",
        "class D a: dc <X class> b: w = Object new ( | x = dc. | ) ( )",
        "class A = p = ( 1 ) ( x ) ( )",
        "class A = p = ( ) ( )",
    ]);
}

/// The types a head's `>` ends, as the static pairs read them
/// (`Heads::head_types`), and whether those pairs hold: every opener
/// outside the types has its partner, and no bracket of `source` shifts
/// the pairs around it.
fn static_pairs(source: &str) -> (Vec<(usize, usize)>, bool) {
    let (tokens, _) = run(source);
    let end = tokens
        .iter()
        .position(|token| token.kind == TokenKind::EndOfInput)
        .unwrap_or(tokens.len());
    let mut heads = super::skeleton::Heads::new(source, &tokens[..end], dialect_of(source));
    let mut steps = 0;
    let (types, closers) = heads.head_types(&mut steps);
    let in_type = |index: usize| {
        types
            .iter()
            .any(|(angle, last)| (*angle..=*last).contains(&index))
    };
    let paired = (0..end).all(|index| {
        super::Group::opened_by(tokens[index].kind).is_none()
            || in_type(index)
            || closers.partner(index).is_some()
    });
    let hold = paired && closers.pairs_hold_from(0);
    (types, hold)
}

/// An expression's comparisons, `( z < y ) + ( w > ( v ) )`, are no
/// head's type, though a `<` after a name and a `>` before the body
/// bracket read as one: on a text whose every opener pairs, the text
/// pairs the groups they stand in across them, which a type's groups
/// never are, and an interpolation's pieces, which no type holds, end
/// the stretch -- so that the static pairs keep the text's. Read as a
/// type that lost a bracket, the stretch unpaired the groups around it,
/// and a class after a binary factory's pattern placed its instance side
/// as its header and none of its members. Both dialects, the `>` alone,
/// touching an `=` and doubled.
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
// spec: syntax.binary-operator
// spec: syntax.method
// spec: syntax.next.method
// spec: lex.next.string.interpolation
#[test]
fn an_expressions_comparisons_are_no_heads_type() {
    let mut failures = Vec::new();
    for source in [
        "class A = of = ( ) ( class B = ( ( z < y ) + ( w > ( v ) ) ) ( ) )",
        "class A = of = ( ) ( class B = ( z < y + ( w > ( v ) ) ) ( ) )",
        "class A = of = ( ) ( class B = ( ( z < y ) | ( w > ( v ) ) ) ( ) m = ( ) )",
        "class A = of = ( ) ( class B = ( x: ( z < y ) + ( w > ( v ) ) ) ( ) )",
        "class A = of = ( ) ( class B = ( ( z < y ) + ( w >= ( v ) ) ) ( ) )",
        "class A = of = ( ) ( class B = ( ( z < y ) + ( w >> ( v ) ) ) ( ) )",
        "class A = () ( m = ( ^( z < y ) + ( w > ( v ) ) ) n = ( ^2 ) )",
        "NewspeakNext class A {} { class B {} { method m { return ( z < y ) + ( w > { v } ) } } }",
        "NewspeakNext class A {} { class B {} { method m { return z < y + ( w > { v } ) } } }",
        "NewspeakNext class A {} { method m { return z < '\\(w > {v})' } method n { return 1 } }",
        "NewspeakNext class A {} { method m { return '\\(z < y)b\\(w > {v})c' } method n { return 1 } }",
    ] {
        assert!(
            crate::parse_but_for_object_literal_gaps(source).is_some(),
            "{source} is well formed"
        );
        let wrapped = nested(source).expect("the class nests");
        for (label, text) in [
            (source.to_string(), source),
            (format!("{source}, nested"), &wrapped),
        ] {
            let (types, hold) = static_pairs(text);
            if !hold {
                failures.push(format!(
                    "{label}: the static pairs do not hold, types {types:?}"
                ));
            }
            failures.extend(evidence_failures(&label, text));
            failures.extend(placement_failures(&label, text));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A type that lost the closer of a group of the kind of a group around
/// it, `( m ^<(Integer> = ( ^1 ) )`, is still a head's type: the text's
/// own scan pairs the lost closer's opener with the closer of the group
/// around the type, which leaves an opener before the type unpaired, and
/// the static pairs then close the group at the type's `>`, as the pass
/// does (`Pass::type_closes`). They hold, and the pass places what it
/// places on the text with the closer -- at the top and nested.
// spec: syntax.type
// spec: syntax.next.type
// spec: syntax.next.return-type
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn a_type_that_lost_a_closer_of_its_sides_kind_closes_it_at_its_angle() {
    let mut failures = Vec::new();
    for (declaration, closer) in [
        ("class A = () ( m ^<(Integer> = ( ^1 ) n = ( ^2 ) )", ")"),
        (
            "NewspeakNext class A {} { method m: f <{:Integer | Integer> { return f } method n { return 2 } }",
            "}",
        ),
        (
            "NewspeakNext class A {} { method m -> <{:Integer | Integer> { return f } method n { return 2 } }",
            "}",
        ),
    ] {
        let wrapped = if let Some(class) = declaration.strip_prefix("NewspeakNext ") {
            format!("NewspeakNext class O {{}} {{ {class} }}")
        } else {
            format!("class O = () ( {declaration} )")
        };
        for source in [declaration.to_string(), wrapped] {
            let (types, hold) = static_pairs(&source);
            let (tokens, _) = run(&source);
            let angle = tokens
                .iter()
                .position(|token| token.kind == TokenKind::LessThan)
                .expect("a type");
            if !hold || !types.iter().any(|(start, _)| *start == angle) {
                failures.push(format!("{source}: types {types:?}, pairs hold {hold}"));
            }
            let closed = source.replacen("Integer>", &format!("Integer{closer}>"), 1);
            let (_, damaged) = run(&source);
            let (_, whole) = run(&closed);
            if damaged.placed != whole.placed {
                failures.push(format!(
                    "{source}: placed {:?}, with the closer {:?}",
                    damaged.placed, whole.placed
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An object literal in a NewspeakNext class's clause holds its own
/// groups -- its header, its instance side and a class side after a `:`
/// -- and its clause is read as a class's, so that none of them is a
/// group of the class's skeleton: counted, the literal's two groups and
/// the class's made a header, an instance side and a class side that lost
/// its colon.
// spec: syntax.next.object-literal
// spec: syntax.next.class-declaration
#[test]
fn an_object_literal_in_a_classs_clause_holds_its_own_groups() {
    heads_placed_as_parsed(&[
        "NewspeakNext class B extends S foo: object {} {} {} {}",
        "NewspeakNext class B extends S foo: object { a. b } {} {} {}",
        "NewspeakNext class B extends S foo: object extends T {} {} {} {}",
        "NewspeakNext class B extends S foo: object extends T bar: object {} {} {} {} {} {}",
        "NewspeakNext class B extends S foo: object {} {} : {} {} {}",
        "NewspeakNext class B extends S > object {} {} {} {}",
        "NewspeakNext class B extends S foo: x <-: > object {} {} {} {}",
        "NewspeakNext class B extends S foo: object {} {} bar {} {}",
        "NewspeakNext class B extends S foo: object {} {} with M {} {}",
        "NewspeakNext class B extends S foo: (object {} {}) {} {}",
        "NewspeakNext class A extends object {} {}",
    ]);
}

/// A module's class whose level holds one group of the body bracket, an
/// empty one or one that begins with a slot section's `|` or `||`, has
/// lost its instance side: the group is its header, in either dialect.
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
// spec: syntax.slot-section
// spec: syntax.next.slot-section
#[test]
fn a_lone_group_that_begins_with_a_slot_section_is_the_header() {
    for source in [
        "NewspeakNext class B extends S { || a = 1 || }",
        "NewspeakNext class B extends S { | a | }",
        "class B = S ( || )",
        "class B = S ( | a | )",
    ] {
        let (_, repaired) = run(source);
        let kinds: Vec<PlacedKind> = repaired
            .placed
            .iter()
            .map(|placement| placement.kind)
            .collect();
        assert_eq!(kinds, [PlacedKind::Header], "{source}");
    }
}

/// The generated programs `parse` accepts under `directory`, sorted.
fn accepted_programs(directory: &Path) -> Vec<(PathBuf, String)> {
    let mut paths = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let source = std::fs::read_to_string(&path).ok()?;
            crate::parse_but_for_object_literal_gaps(&source).map(|_| (path, source))
        })
        .collect()
}

/// The placements of the generated programs `parse` accepts, each also
/// nested, held to `parse`'s as above, the pass changing nothing and every
/// head it finds certain a member it placed. Run where
/// `NS_NEXT_REPAIR_PLACEMENTS` is `all` or a sample's size, over
/// `random/` and `exhaustive/` of `NS_NEXT_REPAIR_PROGRAMS` or else
/// `target/formal-model/generated-programs`, which the `lean` gate
/// writes and runs this over in a build without debug assertions;
/// `NS_NEXT_REPAIR_SEED` orders the sample (17 otherwise).
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn on_generated_programs_the_placements_are_parses_members() {
    let Ok(requested) = std::env::var("NS_NEXT_REPAIR_PLACEMENTS") else {
        return;
    };
    let sample = if requested == "all" {
        usize::MAX
    } else {
        requested
            .parse::<usize>()
            .expect("NS_NEXT_REPAIR_PLACEMENTS is `all` or a count")
    };
    let seed = std::env::var("NS_NEXT_REPAIR_SEED")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(17);
    let root = std::env::var("NS_NEXT_REPAIR_PROGRAMS").map_or_else(
        |_| repository().join("target/formal-model/generated-programs"),
        PathBuf::from,
    );
    let mut summary = Vec::new();
    let mut failures = Vec::new();
    for part in ["random", "exhaustive"] {
        let directory = root.join(part);
        assert!(directory.is_dir(), "{} is written", directory.display());
        let mut programs = accepted_programs(&directory);
        let accepted = programs.len();
        let mut state = seed;
        // A Fisher-Yates shuffle by SplitMix64, so that a seed names one
        // sample.
        for index in (1..programs.len()).rev() {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut mixed = state;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            mixed ^= mixed >> 31;
            let bound = u64::try_from(index + 1).expect("an index fits");
            let other = usize::try_from(mixed % bound).expect("an index");
            programs.swap(index, other);
        }
        programs.truncate(sample);
        let mut nested_count = 0;
        let before = failures.len();
        for (path, source) in &programs {
            let label = path.display().to_string();
            failures.extend(evidence_failures(&label, source));
            failures.extend(placement_failures(&label, source));
            if let Some(wrapped) = nested(source) {
                let label = format!("{label}, nested");
                failures.extend(evidence_failures(&label, &wrapped));
                failures.extend(placement_failures(&label, &wrapped));
                nested_count += 1;
            }
        }
        summary.push(format!(
            "{part}: accepted {accepted}, checked {}, nested {nested_count}, failures {}",
            programs.len(),
            failures.len() - before
        ));
    }
    println!("{}", summary.join("; "));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A class's type parameters closed by the first `>` of a `>>` end inside
/// that token: the second `>` is the factory's binary pattern, and its
/// parameter's type holds a group that is no header.
// spec: syntax.class-declaration
#[test]
fn a_type_closed_inside_a_double_angle_ends_where_the_pattern_begins() {
    let source = "class A <[B]>> of <{C} | D ; (E) F> = Object new <: M.";
    assert!(
        crate::parse_but_for_object_literal_gaps(source).is_some(),
        "{source}"
    );
    let mut failures = placement_failures(source, source);
    let wrapped = nested(source).expect("a nesting");
    failures.extend(placement_failures(&wrapped, &wrapped));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A `<` right after a class's name begins the factory's binary pattern,
/// as the head's reader reads it, never a type: a `>` its clause sends
/// later, before a closure, closes no type and leaves no group of the
/// clause to close.
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
#[test]
fn a_binary_factory_patterns_angle_opens_no_type() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          class E < b extends (c > { :x | x }) D with M.
          method m { return 1 }
        }
    "};
    assert!(
        crate::parse_but_for_object_literal_gaps(source).is_some(),
        "{source}"
    );
    let failures = placement_failures(source, source);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A skeleton group's closer dropped because a code group stands open
/// above it is named for the skeleton group it would end too early, and
/// stands under that group's rule.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn a_closer_dropped_for_ending_a_skeleton_group_early_names_that_group() {
    for (source, rule) in [
        ("class A = () ( m = ( x [ 1 ) ] ) )", "syntax.method"),
        (
            "NewspeakNext class A {} { method m { x ( 1 } ) } }",
            "syntax.next.method",
        ),
    ] {
        let (_, repaired) = run(source);
        let dropped: Vec<_> = repaired
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .message
                    .ends_with("the method's body cannot end here")
            })
            .collect();
        assert_eq!(
            dropped.len(),
            1,
            "{source}: {:?}",
            repaired
                .diagnostics
                .iter()
                .map(|diagnostic| &diagnostic.message)
                .collect::<Vec<_>>()
        );
        assert_eq!(dropped[0].rule, rule, "{source}");
    }
}

/// A member's reach runs from its first token to the next member's first
/// token at its level, or to its side's closer: a stray token between
/// two members lies in the reach of the member before it.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn a_member_reaches_to_the_next_member_or_its_sides_closer() {
    for source in [
        "class A = () ( m = ( ^1 ) . n = ( ^2 ) )",
        "NewspeakNext class A {} { method m { return 1 } . method n { return 2 } }",
    ] {
        let (_, repaired) = run(source);
        // A NewspeakNext member is named by its pattern after the word
        // `method` it begins with.
        let named = |index: usize| {
            let text = repaired.tokens[index].span.text(source);
            if source.starts_with("NewspeakNext") && text == "method" {
                repaired.tokens[index + 1].span.text(source)
            } else {
                text
            }
        };
        let members: Vec<(&str, &str)> = repaired
            .placed
            .iter()
            .filter(|placement| placement.kind == PlacedKind::Member)
            .map(|placement| (named(placement.start), named(placement.end)))
            .collect();
        let closer = if source.starts_with("NewspeakNext") {
            "}"
        } else {
            ")"
        };
        assert_eq!(members, [("m", "n"), ("n", closer)], "{source}");
        let side_closer = repaired
            .placed
            .iter()
            .find(|placement| placement.kind == PlacedKind::InstanceSide)
            .expect("the instance side is placed")
            .end;
        let last = repaired.placed.last().expect("a placement");
        assert!(
            repaired
                .placed
                .iter()
                .rfind(|placement| placement.kind == PlacedKind::Member)
                .is_some_and(|member| member.end == side_closer),
            "{source}: {last:?}"
        );
    }
}

// spec: syntax.method
// spec: syntax.class-body
#[test]
fn each_synthetic_or_dropped_token_has_one_diagnostic() {
    damaged_runs(|damage, tokens, repaired| {
        let synthetic = repaired
            .tokens
            .iter()
            .filter(|token| is_synthetic(**token))
            .count();
        let dropped = tokens.len() - (repaired.tokens.len() - synthetic);
        assert_eq!(repaired.diagnostics.len(), synthetic + dropped, "{damage}");
        let mut previous = 0;
        for diagnostic in &repaired.diagnostics {
            assert!(diagnostic.span.start >= previous, "{damage}");
            previous = diagnostic.span.start;
        }
    });
}

// spec: syntax.method
// spec: syntax.class-body
#[test]
fn a_synthetic_closer_is_zero_width_at_the_end_of_the_token_before() {
    damaged_runs(|damage, _, repaired| {
        let mut end_before = 0;
        for token in &repaired.tokens {
            if is_synthetic(*token) {
                assert_eq!(token.span.start, end_before, "{damage}");
            } else {
                end_before = token.span.end;
            }
        }
    });
}

/// The shapes that made earlier recoveries superlinear, and those that
/// make each closer ask what may follow it: long damaged inputs that
/// the pass's steps and the editor's work per token are held on.
fn adversarial_shapes() -> Vec<String> {
    let open_methods = format!("class A = () ( {}", "m = ( ^1 ".repeat(100_000));
    // Methods and classes with factories whose brackets balance, before
    // one refused member: the first read, its speculations included,
    // reads them all.
    let balanced_run = format!(
        "class A = () ( {}z = ( ^1 + ) )",
        "m: a <Integer> = ( ^a + 1 ) class C x: y = Object new ( | a = y. | ) ( n = ( ^a ) ) "
            .repeat(5_000)
    );
    let next_balanced_run = format!(
        "NewspeakNext\nclass A {{}} {{ {}method z {{ return 1 + }} }}",
        "method m: a <Integer> { return a + 1 } \
         class C x: y extends Object new { | a = y. | } { method n { return a } } "
            .repeat(5_000)
    );
    let nested_groups = format!("class A = () ( m = ( {}", "( ".repeat(10_000));
    let keyword_message = format!("class A = () ( m = ( ^x {}", "at: 1 ".repeat(8_000));
    let next_open_methods = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "method m { return 1 ".repeat(100_000)
    );
    // Each `)` meets the nested side's rule-3 check, whose head test
    // walks into a type no `>` closes.
    let unclosed_types = format!(
        "class A = () ( class B = () ( {}",
        "k: x < [ ) ".repeat(4_000)
    );
    let next_unclosed_types = format!(
        "NewspeakNext\nclass A {{}} {{ class B {{}} {{ {}",
        "method k: x < ( } ".repeat(4_000)
    );
    // Every nested class's closers ask what follows it, a member's head
    // with a long keyword pattern among them.
    let nested_classes = format!(
        "class A = () ( {}",
        "class B = () ( m = ( ^1 ) ) ) a: x b: y c: z = ( ^x ) ".repeat(5_000)
    );
    let next_nested_classes = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "class B {} { method m { return 1 } } } method a: x b: y c: z { return x } ".repeat(5_000)
    );
    let deep_classes = format!(
        "class A = () ( {}{}",
        "class B = () ( ".repeat(5_000),
        ") ".repeat(12_000)
    );
    // Every `||` of the run stands at the side's level, where each asks
    // whether a member's head begins, whose pattern reads the run of
    // touching special tokens after it.
    let touching_bars = format!("class A = () ( m = ( ^1 ) {}", "||".repeat(20_000));
    // Every class's head is read for its parts, and its clause for its
    // pattern literals.
    let class_heads = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "class B x: a -> <T> where { T satisfies U :: receiverType } extends S < <_> > "
            .repeat(5_000)
    );
    // Rule 2's evidence: a run of open methods closed before each head at
    // the end of the input, in Newspeak3 bottom up, typed keyword patterns
    // read back, groups after `=` that the text closes later, open
    // methods nested in groups, classes inside open methods.
    let evidence_at_end = format!("class A = () ( m = ( ^1 {}", "n = ( ^2 ".repeat(50_000));
    let typed_patterns = format!(
        "class A = () ( m = ( ^1 {}",
        "x a: b <T> c: d <{:T | T}> e: f <T> = ( ^2 ".repeat(10_000)
    );
    let closed_later = format!(
        "class A = () ( m = ( ^1 {}) ) )",
        "[ x. n = ( ^2 ) ".repeat(20_000)
    );
    let nested_open = format!("class A = () ( m = ( ^1 {}", "[ n = ( ^2 ( ".repeat(20_000));
    let classes_in_methods = format!(
        "class A = () ( {}",
        "m = ( ^1 class B = () ( b = ( ^2 ".repeat(10_000)
    );
    // NewspeakNext's tokens: runs of access modifiers and `method`, of
    // `name {`, of patterns without `{`, and of classes inside methods.
    let modifiers_and_words = format!(
        "NewspeakNext\nclass A {{}} {{ method m {{ return 1 {}",
        "private public method method ".repeat(20_000)
    );
    let names_and_braces = format!(
        "NewspeakNext\nclass A {{}} {{ method m {{ return 1 {}",
        "name { ".repeat(30_000)
    );
    let patterns_without_brace = format!(
        "NewspeakNext\nclass A {{}} {{ method m {{ return 1 {}",
        "method a: x b: y method foo ".repeat(10_000)
    );
    let next_classes_in_methods = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "method m { return 1 class B {} { method b { return 2 ".repeat(10_000)
    );
    // Every walk back stops at an earlier walk's start, an `=` or a
    // return type's `>` touching it, or a run of groups after a touching
    // `>=`, a `>` run, returns and typed patterns would walk back over every
    // earlier group.
    let walk_starts = [
        ">= () ",
        ">= ( | | ) ",
        ">= ( . ) ",
        ">>= () ",
        "> = () ",
        ">> = ( . ) ",
        "^<A> = () ",
        "^<A>= () ",
        "a: x <T> = () ",
        "+ y <T>= ( | | ) ",
    ]
    .map(|unit| format!("class A = () ( m = ( x {}", unit.repeat(4_000)));
    // The rules of the editor's repair: surplus openers after a return,
    // inside a member level and after a literal; bodies that lost their
    // opener after a head; lazy slots as evidence and closers inside a
    // member's head; joined `||` selectors; the class side of a module
    // whose instance side lost its opener.
    let surplus_openers = format!(
        "class A = () ( {}",
        "m = ( ^1. ( ) n = ( ^x ( ) ( ".repeat(5_000)
    );
    let next_surplus_openers = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "method m { return 1. { } method n { 1 { } ".repeat(5_000)
    );
    let lost_body_openers = format!("class A = () ( {}", "m = ^1 ) n: x = 'a' ) ".repeat(10_000));
    let next_lost_body_openers = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "method m return 1 } ".repeat(10_000)
    );
    let lazy_evidence = format!(
        "class A = () ( m = ( ^1 {}",
        "lazy x = 3. lazy ) y = 4. ".repeat(10_000)
    );
    let joined_bars = format!(
        "class A = () ( m = ( ^1 {}",
        "||= x = ( ||> y = ( ".repeat(10_000)
    );
    let root_side_lost = format!(
        "class A = () {}) : ( k = ( ^3 ) )",
        "m = ( ^1 ) ".repeat(20_000)
    );
    walk_starts
        .into_iter()
        .chain([
            balanced_run,
            next_balanced_run,
            surplus_openers,
            next_surplus_openers,
            lost_body_openers,
            next_lost_body_openers,
            lazy_evidence,
            joined_bars,
            root_side_lost,
            evidence_at_end,
            typed_patterns,
            closed_later,
            nested_open,
            classes_in_methods,
            modifiers_and_words,
            names_and_braces,
            patterns_without_brace,
            next_classes_in_methods,
            open_methods,
            nested_groups,
            keyword_message,
            next_open_methods,
            unclosed_types,
            next_unclosed_types,
            nested_classes,
            next_nested_classes,
            deep_classes,
            touching_bars,
            class_heads,
        ])
        .collect()
}

/// The pass's steps per token stay below a constant on the adversarial
/// shapes.
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn the_pass_is_linear() {
    for source in adversarial_shapes() {
        let (tokens, repaired) = run(&source);
        println!(
            "{:.2} steps per token: {}",
            repaired.steps as f64 / tokens.len() as f64,
            source[..source.len().min(60)].replace('\n', " ")
        );
        assert!(
            repaired.steps <= 8 * tokens.len(),
            "{} steps for {} tokens",
            repaired.steps,
            tokens.len()
        );
        assert!(placed_groups_pair(&repaired));
    }
}

/// The most steps the editor's parse of a source takes per token of the
/// lexer's: its first read, which stops at the first failure and is
/// skipped where the brackets do not balance, R's steps, the parser's
/// over R's tokens and, where neither reports an error, the read to the
/// end (promise 4, `docs/design/frontend.md`, "Recovery"), counted by the
/// entry's own `crate::editor_read`. Measured by
/// `editor_work_per_token_stays_below_the_bound_on_every_damage` over
/// every single deletion of a closer or a `.` in every module under
/// `goldens/` and `corpus/` and over the adversarial shapes, 131,216
/// texts: at most 7.50 steps per token on a shape, whose walks back stop
/// at a touching `> =`, and at most 7.56 on a deletion, rounded up to a
/// power of two.
const EDITOR_STEPS_PER_TOKEN: usize = 8;

/// The most steps the region entry (`crate::parse_members_for_editor`)
/// takes per token of its region, the end of input among them: its first
/// read, R's steps, the parser's over R's tokens and the read to the end,
/// as `EDITOR_STEPS_PER_TOKEN` counts the editor's. Measured by
/// `editor_work_per_token_stays_below_the_bound_on_every_damage` over the
/// region of the module's instance side of each of its 131,216 texts: at
/// most 7.50 on a shape and 8.22 on a deletion, `corpus/modules/CommitTest.ns`
/// without the `.` that ends its one lazy slot -- 19 steps of the first
/// read, which meets the failure at the region's last token and so reads
/// all of it, 29 of R and 26 of the parser, over 8 tokens and the end of
/// input. Every pass is one the editor makes over a module too; a region
/// is all member tokens, the costliest a pass reads, where a module also
/// holds its head and header, so its ratio is the higher. The measured
/// maximum is rounded up to a power of two for the bound.
const REGION_STEPS_PER_TOKEN: usize = 16;

/// The steps the editor's parse of `source` takes, as
/// `EDITOR_STEPS_PER_TOKEN` counts them, and the lexer's tokens, the end
/// of input among them.
fn editor_steps(source: &str) -> (usize, usize) {
    let dialect = dialect_of(source);
    let (tokens, diagnostics) = Lexer::new(source, dialect).run();
    let token_count = tokens.len();
    let mut steps = 0;
    drop(crate::editor_read(
        source,
        tokens,
        dialect,
        crate::EditorReading {
            lexer_refused: crate::has_error(&diagnostics),
            start: RepairStart::Module,
            depth: 0,
        },
        &mut steps,
        |parser| parser.parse_module(),
        |parser| parser.parse_module(),
    ));
    (steps, token_count)
}

/// The steps the region entry (`crate::parse_members_for_editor`) takes
/// over the members of `source`'s module's instance side, as the
/// editor's parse reads them -- from the first member's first token to
/// the last token before the side's closer, or to the text's end where
/// the closer is missing -- and the region's tokens, its end of input
/// among them; `None` where the side has no member. The integration
/// tests compute the same region in `tests/common/regions.rs`, which a
/// unit test cannot reach.
fn region_steps(source: &str) -> Option<(usize, usize)> {
    let dialect = dialect_of(source);
    let (tokens, _) = Lexer::new(source, dialect).run();
    let module = crate::parse_for_editor(source).module;
    let side = &module.root_class.instance_side;
    let start = match side.members.first()? {
        crate::ast::Member::Class(class) => class.span.start,
        crate::ast::Member::LazySlot(slot) => slot.span.start,
        crate::ast::Member::Method(method) => method.span.start,
    };
    let closer = side
        .members_delimiters
        .and_then(|delimiters| delimiters.close)
        .filter(|close| close.start < close.end)
        .map_or(u32::MAX, |close| close.start);
    let inside: Vec<&Token> = tokens
        .iter()
        .filter(|token| {
            token.kind != TokenKind::EndOfInput
                && token.span.start >= start
                && token.span.end <= closer
        })
        .collect();
    let end = inside.last()?.span.end;
    let region = crate::span::Span::new(start, end);
    let read = crate::members_for_editor(source, &tokens, dialect, region, SidePlace::Instance, 0);
    Some((read.steps, inside.len() + 1))
}

/// The editor's work per token on the adversarial shapes and on every
/// single deletion of a closer or a `.` in the modules under `goldens/`
/// and `corpus/` -- or on every `sample`th of them -- held below
/// `EDITOR_STEPS_PER_TOKEN`, and the region entry's over each text's
/// instance side below `REGION_STEPS_PER_TOKEN`: their time is linear in
/// the source, counted rather than timed.
fn check_editor_work(sample: usize) {
    let texts: Vec<(String, String)> = adversarial_shapes()
        .into_iter()
        .map(|source| {
            let label = source[..source.len().min(60)].replace('\n', " ");
            (label, source)
        })
        .collect();
    let mut modules: Vec<(String, String)> = Vec::new();
    for directory in ["goldens", "corpus"] {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the source reads");
            let label = path
                .strip_prefix(repository())
                .unwrap_or(&path)
                .display()
                .to_string();
            modules.push((label, source));
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    // The worst ratio seen among the shapes, among the deletions and
    // among the regions of the instance side's members of both, as steps
    // and tokens, with its text's label.
    let worst = std::sync::Mutex::new([
        (0usize, 1usize, String::new()),
        (0, 1, String::new()),
        (0, 1, String::new()),
    ]);
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let record = |kind: usize, steps: usize, tokens: usize, label: &dyn Fn() -> String| {
        let mut worst = worst.lock().expect("the worst ratio");
        let (worst_steps, worst_tokens, _) = worst[kind];
        if steps * worst_tokens > worst_steps * tokens {
            worst[kind] = (steps, tokens, label());
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if let Some((label, source)) = texts.get(index) {
                        let (steps, tokens) = editor_steps(source);
                        checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        record(0, steps, tokens, &|| label.clone());
                        if let Some((steps, tokens)) = region_steps(source) {
                            record(2, steps, tokens, &|| format!("the region of {label}"));
                        }
                        continue;
                    }
                    let Some((path, source)) = modules.get(index - texts.len()) else {
                        break;
                    };
                    let dialect = dialect_of(source);
                    let (tokens, _) = Lexer::new(source, dialect).run();
                    let deleted = tokens.iter().filter(|token| {
                        matches!(
                            token.kind,
                            TokenKind::RightParenthesis
                                | TokenKind::RightBracket
                                | TokenKind::RightBrace
                                | TokenKind::Dot
                        )
                    });
                    for token in deleted.step_by(sample) {
                        let start = token.span.start as usize;
                        let end = token.span.end as usize;
                        let damaged = format!("{} {}", &source[..start], &source[end..]);
                        let (steps, tokens) = editor_steps(&damaged);
                        checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        record(1, steps, tokens, &|| {
                            format!("{path} without the token at {start}")
                        });
                        if let Some((steps, tokens)) = region_steps(&damaged) {
                            record(2, steps, tokens, &|| {
                                format!("the region of {path} without the token at {start}")
                            });
                        }
                    }
                }
            });
        }
    });
    println!("{} texts", checked.into_inner());
    for (kind, (steps, tokens, label)) in ["shapes", "deletions", "regions"]
        .into_iter()
        .zip(worst.into_inner().expect("the worst ratio"))
    {
        println!(
            "{kind}: at most {:.2} steps per token: {label}",
            steps as f64 / tokens as f64
        );
        let bound = if kind == "regions" {
            REGION_STEPS_PER_TOKEN
        } else {
            EDITOR_STEPS_PER_TOKEN
        };
        assert!(
            steps <= bound * tokens,
            "{steps} steps for {tokens} tokens: {label}"
        );
    }
}

/// The editor's work per token stays below `EDITOR_STEPS_PER_TOKEN` on
/// the adversarial shapes and on every sixteenth deletion of a closer or
/// a `.` in the modules under `goldens/` and `corpus/`; the profile
/// `release-checks` runs every deletion
/// (`editor_work_per_token_stays_below_the_bound_on_every_damage`).
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn editor_work_per_token_stays_below_the_bound() {
    check_editor_work(16);
}

/// `editor_work_per_token_stays_below_the_bound` on every deletion, in
/// the nextest profile `release-checks` only (`.config/nextest.toml`),
/// which the CI runs without debug assertions on every pull request that
/// changes the runtime and on every push to `master`.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.method
// spec: syntax.next.class-body
#[test]
fn editor_work_per_token_stays_below_the_bound_on_every_damage() {
    check_editor_work(1);
}

/// The member placements of `source`, each named by the source's text
/// from its first token to the token its reach ends at.
fn member_starts(source: &str) -> Vec<String> {
    let (_, repaired) = run(source);
    repaired
        .placed
        .iter()
        .filter(|placement| placement.kind == PlacedKind::Member)
        .map(|placement| {
            let start = repaired.tokens[placement.start].span.start as usize;
            let end = repaired.tokens[placement.end].span.start as usize;
            source[start..end].trim_end().to_string()
        })
        .collect()
}

/// A NewspeakNext member's head begins with its word -- `method`, after an
/// access modifier where one stands, `lazy` or `class` and a name -- and a
/// pattern and a body without the word begin none.
// spec: syntax.next.class-body
#[test]
fn a_newspeak_next_member_head_begins_with_its_word() {
    assert_eq!(
        member_starts(
            "NewspeakNext class A {} { method m { return 1 } private method n { return 2 } lazy l = 3. \
             class B {} {} }"
        ),
        [
            "method m { return 1 }",
            "private method n { return 2 }",
            "lazy l = 3.",
            "class B {} {}"
        ]
    );
    assert_eq!(
        member_starts("NewspeakNext class A {} { method m { return 1 } foo { return 2 } }"),
        ["method m { return 1 } foo { return 2 }"]
    );
}

/// `lexed(source)` with a synthetic `closer` written before the
/// `occurrence`-th (from 0) token spelled `spelling`.
fn closed_before(source: &str, spelling: &str, occurrence: usize, closer: &str) -> String {
    let (tokens, _) = run(source);
    let mut seen = 0;
    let mut written = Vec::new();
    for token in tokens
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
    {
        let text = token.span.text(source);
        if text == spelling {
            if seen == occurrence {
                written.push(format!("⟨{closer}⟩"));
            }
            seen += 1;
        }
        written.push(text.to_string());
    }
    written.join(" ")
}

/// The open method's body closes before the certain head after it: in
/// Newspeak3 a group holding a return after its pattern's `=`, in
/// NewspeakNext the word `method`, a pattern and its `{`. The head starts
/// a member reaching to the side's closer.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn an_open_method_closes_before_the_certain_head_after_it() {
    for (source, head, closer, members) in [
        (
            indoc! {"
                class A = () (
                  m = ( ^1
                  n = ( ^2 )
                ) : ()
            "},
            "n",
            ")",
            ["m = ( ^1", "n = ( ^2 )"],
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {
                  method m { return 1
                  method n { return 2 }
                } : {}
            "},
            "method",
            "}",
            ["method m { return 1", "method n { return 2 }"],
        ),
    ] {
        let occurrence = usize::from(head == "method");
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(
            tokens,
            closed_before(source, head, occurrence, closer),
            "{source}"
        );
        assert_eq!(
            diagnostics,
            [format!(
                "expected `{closer}` to close the method's body before the next member"
            )],
            "{source}"
        );
        assert_eq!(member_starts(source), members, "{source}");
    }
}

/// A run of open methods closes each before the next, a closer before
/// every head but the first (issue 311's shape), each head a member.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn a_run_of_open_methods_closes_each_before_the_next() {
    let count = 1_000;
    let newspeak3 = format!(
        "class A = () ( {}) : ()",
        (1..=count)
            .map(|number| format!("m{number} = ( ^{number} "))
            .collect::<String>()
    );
    let newspeak_next = format!(
        "NewspeakNext class A {{}} {{ {}}} : {{}}",
        (1..=count)
            .map(|number| format!("method m{number} {{ return {number} "))
            .collect::<String>()
    );
    for (source, closer) in [(newspeak3, ")"), (newspeak_next, "}")] {
        let (_, repaired) = run(&source);
        let spelling = spelled(&source, &repaired.tokens);
        for number in 2..=count {
            let head = if closer == ")" {
                format!("⟨{closer}⟩ m{number} =")
            } else {
                format!("⟨{closer}⟩ method m{number} {{")
            };
            assert!(spelling.contains(&head), "no closer before m{number}");
        }
        assert!(!spelling.contains(&format!("⟨{closer}⟩ m1 ")));
        let placed = |kind: PlacedKind| {
            repaired
                .placed
                .iter()
                .filter(|placement| placement.kind == kind)
                .count()
        };
        assert_eq!(placed(PlacedKind::Member), count);
        assert_eq!(placed(PlacedKind::Body), count);
        assert!(placements_nest(&repaired).is_ok());
        assert!(placed_groups_pair(&repaired));
    }
}

/// A group both a method's body and a parenthesized expression can be
/// holds no evidence: `bar = ( 2 )` is a comparison, and only the certain
/// head after it closes the open body.
// spec: syntax.method
#[test]
fn a_head_both_readings_allow_is_no_evidence() {
    let source = indoc! {"
        class A = () (
          first = ( x foo. bar = ( 2 )
          baz = ( ^3 )
        )
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(tokens, closed_before(source, "baz", 0, ")"));
    assert_eq!(
        diagnostics,
        ["expected `)` to close the method's body before the next member"]
    );
    let (_, repaired) = run(source);
    assert_eq!(repaired.evidence.len(), 1);
}

/// A certain head inside groups the text closes later stays a statement:
/// the lift closes only groups the text never closes.
// spec: syntax.method
// spec: syntax.block
#[test]
fn a_head_whose_groups_close_later_stays_a_statement() {
    for source in [
        "class A = () ( m = ( c do: [:each | each = ( ^each ) ]. ^c ) n = ( ^2 ) )",
        "class A = () ( m = ( c do: [ x. each = ( ^each ) ]. ^c ) n = ( ^2 ) )",
    ] {
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, lexed(source), "{source}");
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        let members = member_starts(source);
        assert_eq!(members.len(), 2, "{source}: {members:?}");
        assert!(members[0].starts_with("m = ( c do: ["), "{source}");
        assert_eq!(members[1], "n = ( ^2 )", "{source}");
    }
    // The head after a `.` reads back, so the second is found, and still
    // stays a statement.
    let (_, repaired) = run("class A = () ( m = ( c do: [ x. each = ( ^each ) ]. ^c ) )");
    assert_eq!(repaired.evidence.len(), 1);
}

/// A Newspeak3 head starts at the shortest pattern suffix after what can
/// end the text before it: a binary operator after an operand, a keyword
/// part after an operand; a NewspeakNext head at its access modifier.
// spec: syntax.method
// spec: syntax.next.method
#[test]
fn the_head_starts_at_the_shortest_pattern_after_an_end() {
    for (source, head, occurrence, closer) in [
        (
            "class A = () (\n  m = ( ^1 +\n  second = ( ^2 )\n)",
            "+",
            0,
            ")",
        ),
        (
            "class A = () (\n  m = ( ^dict at:\n  key = ( ^2 )\n)",
            "at:",
            0,
            ")",
        ),
        (
            "class A = () (\n  m = ( ^x foo: a\n  bar: b = ( ^2 )\n)",
            "bar:",
            0,
            ")",
        ),
        (
            "NewspeakNext\nclass A {} {\n  method m { return 1 +\n  private method n { return 2 }\n}",
            "private",
            0,
            "}",
        ),
    ] {
        let (tokens, _) = repaired(source);
        assert_eq!(
            tokens,
            closed_before(source, head, occurrence, closer),
            "{source}"
        );
        let (_, repaired) = run(source);
        let member = repaired
            .placed
            .iter()
            .filter(|placement| placement.kind == PlacedKind::Member)
            .nth(1)
            .expect("the lifted member");
        assert_eq!(
            repaired.tokens[member.start].span.text(source),
            head,
            "{source}"
        );
    }
}

/// A header that lost its closer ends before the group holding a certain
/// head, which becomes the class's instance side: the head is a member of
/// it, and the members after it stay where they are.
// spec: syntax.class-header
// spec: syntax.instance-side
// spec: syntax.next.class-body
#[test]
fn a_header_that_lost_its_closer_ends_before_the_group_holding_a_head() {
    for (source, closer) in [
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
            ")",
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
            "}",
        ),
    ] {
        let opener = if closer == ")" { "(" } else { "{" };
        let (tokens, diagnostics) = repaired(source);
        assert_eq!(tokens, closed_before(source, opener, 3, closer), "{source}");
        assert_eq!(
            diagnostics,
            [format!(
                "expected `{closer}` to close the class header before the instance side"
            )],
            "{source}"
        );
        let (_, repaired) = run(source);
        let opener_index = repaired
            .tokens
            .iter()
            .enumerate()
            .filter(|(_, token)| token.span.text(source) == opener)
            .nth(3)
            .expect("the group holding m")
            .0;
        assert!(
            repaired.placed.iter().any(|placement| {
                placement.kind == PlacedKind::InstanceSide && placement.start == opener_index
            }),
            "{source}"
        );
        let header = repaired
            .placed
            .iter()
            .filter(|placement| placement.kind == PlacedKind::Header)
            .nth(1)
            .expect("G's header");
        assert_eq!(header.end + 1, opener_index, "{source}");
        let names: Vec<String> = member_starts(source)
            .iter()
            .map(|member| {
                member
                    .split_whitespace()
                    .find(|word| !matches!(*word, "class" | "method"))
                    .expect("a name")
                    .to_string()
            })
            .collect();
        assert_eq!(names, ["G", "m", "H", "h", "z"], "{source}");
        assert!(placements_nest(&repaired).is_ok(), "{source}");
    }
}

/// Only a group of the dialect's body bracket directly inside a header can
/// become the instance side a header that lost its closer holds: a head in
/// another group there closes nothing of the header, and every placed
/// group pairs its opener with a closer of its kind.
// spec: syntax.class-header
// spec: syntax.next.class-body
#[test]
fn a_group_of_another_bracket_in_a_header_is_no_instance_side() {
    for source in [
        "NewspeakNext class method { ( method m { )",
        "NewspeakNext class A {} { class G { | x | ( method m { return 1 } } method z { return 3 } }",
        "class A = () ( class G = ( | x | [ m = ( ^1 ) ) z = ( ^3 ) )",
    ] {
        let (_, repaired) = run(source);
        if let Err(error) = placements_nest(&repaired) {
            panic!("{source}: {error}");
        }
        assert!(
            repaired.placed.iter().all(|placement| {
                placement.kind != PlacedKind::InstanceSide
                    || matches!(
                        repaired.tokens[placement.start].kind,
                        TokenKind::LeftParenthesis | TokenKind::LeftBrace
                    ) && (repaired.tokens[placement.start].kind == TokenKind::LeftBrace)
                        == source.starts_with("NewspeakNext")
            }),
            "{source}: {:?}",
            repaired.placed
        );
        assert!(
            !spelled(source, &repaired.tokens).contains("⟩ ( method"),
            "{source}"
        );
    }
}

/// A Newspeak3 class's head inside an open method is certain at its
/// second group, its instance side's opener right after its header's
/// closer: the method's body closes before `class`, and the class's
/// skeleton is read at the side's level.
// spec: syntax.class-declaration
// spec: syntax.method
#[test]
fn a_newspeak3_class_after_an_open_method_is_lifted_at_its_second_group() {
    let source = indoc! {"
        class A = () (
          m = ( ^1
          class B = () ( b = ( ^2 ) )
          z = ( ^3 )
        )
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(tokens, closed_before(source, "class", 1, ")"));
    assert_eq!(
        diagnostics,
        ["expected `)` to close the method's body before the next member"]
    );
    assert_eq!(
        member_starts(source),
        [
            "m = ( ^1",
            "class B = () ( b = ( ^2 ) )",
            "b = ( ^2 )",
            "z = ( ^3 )"
        ]
    );
    let (_, repaired) = run(source);
    let kinds: Vec<PlacedKind> = repaired
        .placed
        .iter()
        .map(|placement| placement.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            PlacedKind::Header,
            PlacedKind::InstanceSide,
            PlacedKind::Member,
            PlacedKind::Body,
            PlacedKind::Member,
            PlacedKind::Header,
            PlacedKind::InstanceSide,
            PlacedKind::Member,
            PlacedKind::Body,
            PlacedKind::Member,
            PlacedKind::Body,
        ]
    );
    assert!(placements_nest(&repaired).is_ok());
}

/// A NewspeakNext head inside a group is decided by its tokens: `method`
/// with a pattern and its `{`, or `class` and a name (lifted at its
/// instance side's opener); `object {`, `extends {`, `with {`, `foo {` and
/// `method foo` before no `{` are no evidence, and the `{` of `foo {}` no
/// closure, its opener the surplus one.
// spec: syntax.next.method
// spec: syntax.next.unreserved-word
#[test]
fn a_newspeak_next_head_begins_with_method_or_class() {
    let open = "NewspeakNext\nclass A {} {\n  method m { return 1\n  ";
    for (member, word) in [
        ("method foo { return 2 }", "method"),
        ("class X {} { method x { return 2 } }", "class"),
    ] {
        let source = format!("{open}{member}\n}}");
        let (tokens, diagnostics) = repaired(&source);
        assert_eq!(tokens, closed_before(&source, word, 1, "}"), "{source}");
        assert_eq!(
            diagnostics,
            ["expected `}` to close the method's body before the next member"],
            "{source}"
        );
        let (_, repaired) = run(&source);
        assert_eq!(repaired.evidence.len(), 1, "{source}");
    }
    for member in [
        "object {}",
        "extends {}",
        "with {}",
        "foo {}",
        "method foo",
        "self class name",
    ] {
        let source = format!("{open}{member}\n}}");
        let (_, repaired) = run(&source);
        assert!(repaired.evidence.is_empty(), "{source}");
        let spelling = spelled(&source, &repaired.tokens);
        let expected = if member == "foo {}" {
            "foo } }".to_string()
        } else {
            format!("{} }} ⟨}}⟩", lexed(member))
        };
        assert!(spelling.ends_with(&expected), "{source}: {spelling}");
    }
}

/// Every `.ns` file under `directory`, at any depth.
fn modules_under(directory: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths
}

/// Every `(` group the pass classifies as no parenthesized expression's is
/// refused as one: `^` before its text is no code body `parse_code_body`
/// accepts, over every Newspeak3 module of the corpus, the goldens, the
/// core library and the benchmarks.
// spec: syntax.primary
#[test]
fn a_group_newspeak3_classifies_as_no_expression_is_refused_as_one() {
    let mut checked = 0;
    for directory in [
        "corpus",
        "goldens",
        "crates/ns-runtime/core-library",
        "benchmarks",
    ] {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the source reads");
            if dialect_of(&source) != crate::ast::Dialect::Newspeak3 {
                continue;
            }
            let (tokens, _) = Lexer::new(&source, crate::ast::Dialect::Newspeak3).run();
            // Each opener's closer, by a plain stack.
            let mut closers = vec![None; tokens.len()];
            let mut open: Vec<usize> = Vec::new();
            for (index, token) in tokens.iter().enumerate() {
                match token.kind {
                    TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                        open.push(index);
                    }
                    TokenKind::RightParenthesis
                    | TokenKind::RightBracket
                    | TokenKind::RightBrace => {
                        if let Some(opener) = open.pop() {
                            closers[opener] = Some(index);
                        }
                    }
                    _ => {}
                }
            }
            for (opener, certain) in super::newspeak3_group_classes(&source, &tokens) {
                let Some(closer) = closers[opener].filter(|_| certain) else {
                    continue;
                };
                let text =
                    &source[tokens[opener].span.start as usize..tokens[closer].span.end as usize];
                assert!(
                    crate::parse_code_body(&format!("^{text}"), crate::ast::Dialect::Newspeak3)
                        .is_err(),
                    "{}: `{text}` is classified as no expression",
                    path.display()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 1_000, "{checked} groups are checked");
}

/// Where the pass changes `source`, a module `parse` accepts, or finds a
/// head certain that is no member it placed.
fn evidence_failures(label: &str, source: &str) -> Vec<String> {
    let (tokens, repaired) = run(source);
    let mut failures = Vec::new();
    if repaired.tokens != tokens || !repaired.diagnostics.is_empty() {
        failures.push(format!("{label}: the tokens change"));
    }
    let members: Vec<usize> = repaired
        .placed
        .iter()
        .filter(|placement| placement.kind == PlacedKind::Member)
        .map(|placement| placement.start)
        .collect();
    for head in &repaired.evidence {
        if !members.contains(head) {
            failures.push(format!("{label}: the head at token {head} is no member"));
        }
    }
    failures
}

/// On a module `parse` accepts, in either dialect, the pass changes
/// nothing, every head it finds certain is the first token of a member it
/// placed, and its placements are `parse`'s.
// spec: syntax.method
// spec: syntax.next.method
// spec: syntax.class-body
#[test]
fn on_a_well_formed_module_every_evidence_is_a_member_and_nothing_changes() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (path, source) in well_formed_modules() {
        let label = path.display().to_string();
        let wrapped = nested(&source);
        for (label, source) in std::iter::once((label.clone(), source.clone()))
            .chain(wrapped.map(|wrapped| (format!("{label}, nested"), wrapped)))
        {
            failures.extend(evidence_failures(&label, &source));
            failures.extend(placement_failures(&label, &source));
            checked += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(checked > 200, "the nested modules are checked");
}

/// Whether the editor's first read, which stops at its first derivation
/// failure, refuses `source` exactly where the read to the end does, and
/// reads the same module where neither refuses it.
fn stopping_read_agrees(source: &str) -> bool {
    let dialect = dialect_of(source);
    let (tokens, _) = Lexer::new(source, dialect).run();
    let read = |stopping: bool| {
        let mut parser = crate::parser::Parser::in_dialect(source, tokens.clone(), dialect)
            .keeping_dropped_failures()
            .without_relook();
        if stopping {
            parser = parser.stopping_at_first_failure();
        }
        let module = parser.parse_module();
        let (_, diagnostics) = parser.into_parts();
        (module, crate::has_error(&diagnostics))
    };
    let (stopped_module, stopped_refuses) = read(true);
    let (whole_module, whole_refuses) = read(false);
    stopped_refuses == whole_refuses && (whole_refuses || stopped_module == whole_module)
}

/// The editor's first read stops at its first derivation failure, and
/// still refuses exactly what a read to the end refuses -- decision 16
/// rests on it -- over every module of the goldens with any one token
/// deleted, or with a closer or an opener inserted before any one token.
// spec: syntax.compilation-unit
// spec: syntax.peg
#[test]
fn the_stopping_read_refuses_exactly_what_the_read_to_the_end_refuses() {
    let modules: Vec<PathBuf> = modules_under(&repository().join("goldens"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let disagreements = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) =
                    modules.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let source = std::fs::read_to_string(path).expect("the source reads");
                    let (tokens, _) = Lexer::new(&source, dialect_of(&source)).run();
                    for token in &tokens {
                        let start = token.span.start as usize;
                        let end = token.span.end as usize;
                        let mut damaged = vec![format!("{} {}", &source[..start], &source[end..])];
                        for inserted in [")", "]", "}", "(", "[", "{"] {
                            damaged.push(format!(
                                "{} {inserted} {}",
                                &source[..start],
                                &source[start..]
                            ));
                        }
                        for text in damaged {
                            checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if !stopping_read_agrees(&text) {
                                disagreements
                                    .lock()
                                    .expect("the disagreements")
                                    .push(format!("{} damaged at {start}", path.display()));
                            }
                        }
                    }
                }
            });
        }
    });
    let disagreements = disagreements.into_inner().expect("the disagreements");
    let checked = checked.into_inner();
    assert!(checked > 100_000, "only {checked} texts were checked");
    assert!(
        disagreements.is_empty(),
        "{} of {checked} texts disagree, among them {:?}",
        disagreements.len(),
        &disagreements[..disagreements.len().min(10)]
    );
}

/// The editor's bracket scan never sends a source `parse` accepts to the
/// repair pass: every module of the goldens and the corpus balances, and
/// each with any one closer deleted balances no longer and is refused
/// (`parseText_accepted_balanced` in the formal model).
// spec: syntax.compilation-unit
#[test]
fn a_source_whose_brackets_do_not_balance_is_refused() {
    let mut modules = modules_under(&repository().join("goldens"));
    modules.extend(modules_under(&repository().join("corpus")));
    let mut deletions = 0;
    for path in &modules {
        let source = std::fs::read_to_string(path).expect("the source reads");
        let (tokens, _) = Lexer::new(&source, dialect_of(&source)).run();
        if crate::parse(&source).is_ok() {
            assert!(
                crate::brackets_balance(&tokens),
                "{} is accepted, so its brackets balance",
                path.display()
            );
        }
        if !path.starts_with(repository().join("goldens")) {
            continue;
        }
        for token in &tokens {
            if !matches!(
                token.kind,
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
            ) {
                continue;
            }
            let start = token.span.start as usize;
            let end = token.span.end as usize;
            let damaged = format!("{} {}", &source[..start], &source[end..]);
            let (damaged_tokens, _) = Lexer::new(&damaged, dialect_of(&damaged)).run();
            assert!(
                !crate::brackets_balance(&damaged_tokens),
                "{} without the closer at {start}",
                path.display()
            );
            assert!(
                crate::parse(&damaged).is_err(),
                "{} without the closer at {start}",
                path.display()
            );
            deletions += 1;
        }
    }
    assert!(deletions > 1_000, "only {deletions} closers were deleted");
}

/// `source`'s class from its `class` on declared again as the one member
/// of an outer class's instance side, in its dialect, whatever `parse`
/// says of either: the wrapped text and the offsets of the declaration in
/// `source` and in it.
fn wrapped_in_outer(source: &str) -> Option<(String, usize, usize)> {
    let (tokens, _) = run(source);
    let class = declared_class(&tokens)?;
    let split = class.span.start as usize;
    let (prefix, declaration) = source.split_at(split);
    let opening = if dialect_of(source) == crate::ast::Dialect::NewspeakNext {
        "class Outer {} { "
    } else {
        "class Outer = () ( "
    };
    let closing = if dialect_of(source) == crate::ast::Dialect::NewspeakNext {
        "\n}"
    } else {
        "\n)"
    };
    let wrapped = format!("{prefix}{opening}{declaration}{closing}");
    Some((wrapped, split, split + opening.len()))
}

/// The placements of the class whose `class` stands at the byte `offset`
/// of `source` -- its skeleton's groups and every placement inside them,
/// its members and their bodies at every depth -- as byte offsets from
/// it, each end past the class's `length` bytes taken as its end, and
/// whether the pass counted its skeleton (`Skeleton::count`).
fn class_placements(
    source: &str,
    offset: usize,
    length: usize,
) -> (Vec<(PlacedKind, usize, usize)>, bool) {
    let (tokens, repaired) = run(source);
    let relative = |index: usize| {
        let start = repaired.tokens[index].span.start as usize;
        start.saturating_sub(offset).min(length)
    };
    let counted = repaired
        .counted_classes
        .iter()
        .any(|(class, counted)| *counted && tokens[*class].span.start as usize == offset);
    let mut placements: Vec<(PlacedKind, usize, usize)> = repaired
        .placed
        .iter()
        .filter(|placement| {
            let start = repaired.tokens[placement.start].span.start as usize;
            start >= offset
                && start < offset + length
                && !(placement.kind == PlacedKind::Member && start == offset)
        })
        .map(|placement| {
            (
                placement.kind,
                relative(placement.start),
                relative(placement.end),
            )
        })
        .collect();
    placements.sort_by_key(|placement| (placement.1, placement.0 as u8, placement.2));
    // The class's own groups are its skeleton's, inside no other: what
    // follows its extent is a member of the outer class nested, and of no
    // class at the top.
    let inside = |inner: &(PlacedKind, usize, usize), outer: &(PlacedKind, usize, usize)| {
        outer.1 < inner.1 && inner.1 < outer.2
    };
    let own: Vec<(PlacedKind, usize, usize)> = placements
        .iter()
        .filter(|placement| {
            matches!(
                placement.0,
                PlacedKind::Header | PlacedKind::InstanceSide | PlacedKind::ClassSide
            ) && !placements.iter().any(|other| inside(placement, other))
        })
        .copied()
        .collect();
    placements.retain(|placement| {
        own.iter()
            .any(|group| group == placement || inside(placement, group))
    });
    (placements, counted)
}

/// Every `sample`th of the texts `check_nesting` reads, and how many
/// there are: every `.ns` under `goldens/` and `corpus/`, each also with
/// every single deletion of a token outside its class's instance side's
/// members -- its head, its header, the instance side's brackets and what
/// follows them --, and every generated program under `random/` and
/// `exhaustive/` of `NS_NEXT_REPAIR_PROGRAMS` or else
/// `target/formal-model/generated-programs`, where the `lean` gate wrote
/// them.
fn nesting_texts(sample: usize) -> (Vec<(String, String)>, usize) {
    let mut texts = Vec::new();
    let mut count = 0usize;
    let take = |count: &mut usize| {
        *count += 1;
        (*count - 1).is_multiple_of(sample)
    };
    for directory in ["goldens", "corpus"] {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the source reads");
            let label = path
                .strip_prefix(repository())
                .unwrap_or(&path)
                .display()
                .to_string();
            if let Some(module) = crate::parse_but_for_object_literal_gaps(&source)
                && let Some(delimiters) = module.root_class.instance_side.members_delimiters
            {
                let members_start = delimiters.open.end;
                let members_end = delimiters.close.map_or(u32::MAX, |close| close.start);
                let (tokens, _) = Lexer::new(&source, dialect_of(&source)).run();
                for token in &tokens {
                    if token.kind == TokenKind::EndOfInput
                        || (token.span.start >= members_start && token.span.start < members_end)
                        || !take(&mut count)
                    {
                        continue;
                    }
                    let start = token.span.start as usize;
                    let end = token.span.end as usize;
                    texts.push((
                        format!("{label} without the token at {start}"),
                        format!("{} {}", &source[..start], &source[end..]),
                    ));
                }
            }
            if take(&mut count) {
                texts.push((label, source));
            }
        }
    }
    let generated = std::env::var("NS_NEXT_REPAIR_PROGRAMS").map_or_else(
        |_| repository().join("target/formal-model/generated-programs"),
        PathBuf::from,
    );
    for part in ["random", "exhaustive"] {
        for path in modules_under(&generated.join(part)) {
            if take(&mut count)
                && let Ok(source) = std::fs::read_to_string(&path)
            {
                texts.push((path.display().to_string(), source));
            }
        }
    }
    (texts, count)
}

/// A class nested as the one member of an outer class's instance side is
/// placed as the module's class it was -- its header, its sides, its
/// members and their bodies, at every depth, at the same offsets from its
/// `class` -- the one rule (`Skeleton::count`) reading the module's class
/// and a nested one alike. Over the texts `parse` accepts, but for the
/// object literals it leaves as gaps, every `sample`th of
/// `nesting_texts`: how many members the pass keeps on damaged text is
/// best effort, and a damaged text is held only to the hard properties --
/// decision 16, nothing invented, promise 3, linear time and the stack
/// bound --, which their own tests check.
fn check_nesting(sample: usize) {
    let (texts, count) = nesting_texts(sample);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let failures = std::sync::Mutex::new(Vec::new());
    let compared = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((label, source)) = texts.get(index) else {
                        break;
                    };
                    if crate::parse_but_for_object_literal_gaps(source).is_none() {
                        continue;
                    }
                    let Some((wrapped, top_offset, nested_offset)) = wrapped_in_outer(source)
                    else {
                        continue;
                    };
                    let length = source[top_offset..].trim_end().len();
                    let (top, _) = class_placements(source, top_offset, length);
                    let (nested, _) = class_placements(&wrapped, nested_offset, length);
                    compared.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if top != nested {
                        failures
                            .lock()
                            .expect("the failures")
                            .push(format!("{label}: at the top {top:?}, nested {nested:?}"));
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().expect("the failures");
    if let Ok(path) = std::env::var("NS_NEXT_NESTING_FAILURES") {
        std::fs::write(path, failures.join("\n")).expect("the failures write");
    }
    println!(
        "{} of {count} texts, {} compared, {} failures",
        texts.len(),
        compared.into_inner(),
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{}",
        failures[..failures.len().min(40)].join("\n")
    );
}

/// `check_nesting` over every 256th text; the profile `release-checks`
/// reads every one
/// (`a_nested_class_is_placed_as_the_modules_class_on_every_text`).
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
#[test]
fn a_nested_class_is_placed_as_the_modules_class() {
    check_nesting(256);
}

/// `check_nesting` over every text, in the nextest profile
/// `release-checks` only (`.config/nextest.toml`).
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
#[test]
fn a_nested_class_is_placed_as_the_modules_class_on_every_text() {
    check_nesting(1);
}

/// A group of the body bracket inside a factory's pattern that lost its
/// type's `>`, or after a type parameter's `<` the clause never closes,
/// is no header: counted from the extent's end, the class's header and
/// instance side are its last two groups, nested as at the top.
// spec: syntax.class-declaration
// spec: syntax.next.class-declaration
// spec: syntax.next.type
#[test]
fn a_group_in_a_damaged_head_before_the_skeleton_is_no_header() {
    for (source, expected) in [
        (
            "NewspeakNext class O {} { class A f: x <{:Integer | Integer} {} { method m { return 1 } } }",
            [
                (PlacedKind::Header, 17),
                (PlacedKind::InstanceSide, 19),
                (PlacedKind::Member, 20),
                (PlacedKind::Body, 22),
            ],
        ),
        (
            "class O = () ( class B < ( x ) = S ( ) ( m = ( ^1 ) ) )",
            [
                (PlacedKind::Header, 14),
                (PlacedKind::InstanceSide, 16),
                (PlacedKind::Member, 17),
                (PlacedKind::Body, 19),
            ],
        ),
    ] {
        let (_, repaired) = run(source);
        let placed: Vec<(PlacedKind, usize)> = repaired
            .placed
            .iter()
            .skip(3)
            .map(|placement| (placement.kind, placement.start))
            .collect();
        assert_eq!(placed, expected, "{source}");
        // The same class at the top is placed alike.
        let start = source.find("{ class ").or_else(|| source.find("( class "));
        let declaration = &source[start.expect("an outer side") + 2..source.len() - 2];
        let top = if source.starts_with("NewspeakNext") {
            format!("NewspeakNext {declaration}")
        } else {
            declaration.to_string()
        };
        let (wrapped, top_offset, nested_offset) = wrapped_in_outer(&top).expect("the class nests");
        let length = top[top_offset..].trim_end().len();
        let (at_top, top_counted) = class_placements(&top, top_offset, length);
        let (nested, nested_counted) = class_placements(&wrapped, nested_offset, length);
        assert!(top_counted && nested_counted, "{top}");
        assert_eq!(at_top, nested, "{top}");
    }
}

/// The corpus's modules each with one token deleted where a factory's
/// parameter type lost a bracket -- `withGlobals: globals_ <Map [Symbol,
/// Object>` without its `]`, and `supplier: ms <[{Symbol | {String. ]}}]>`
/// without a `[` -- keep the members the undamaged module's editor parse
/// keeps: the pass reads a class head's factory type as it reads a member
/// head's, closing at the type's `>` the groups still open in it, and the
/// static pairs read the type as the pass does (`Heads::head_types`), so
/// that the module's class keeps its skeleton and a nested class counted
/// before the type is not forgotten. `VictoryFuel.ns` keeps every member
/// outside the damaged class; `HopscotchForCroquet.ns` keeps every member
/// of the damaged class `Menu`, whose skeleton was counted.
// spec: syntax.class-declaration
#[test]
fn a_factory_type_that_lost_a_bracket_closes_it_at_its_angle() {
    // The module, the token deleted, and the path whose members are held:
    // outside it, or inside it.
    for (module, deleted, path, outside) in [
        ("VictoryFuel.ns", 186, "/VictoryFuel/Deserializer", true),
        ("VictoryFuel.ns", 2054, "/VictoryFuel/Serializer", true),
        (
            "HopscotchForCroquet.ns",
            3223,
            "/HopscotchForCroquet/Hopscotch/Menu",
            false,
        ),
    ] {
        let source = std::fs::read_to_string(repository().join("corpus/modules").join(module))
            .expect("the module reads");
        let (tokens, _) = run(&source);
        let span = tokens[deleted].span;
        let damaged = format!(
            "{} {}",
            &source[..span.start as usize],
            &source[span.end as usize..]
        );
        let before = members_named(&source);
        let after = members_named(&damaged);
        let held = |name: &&String| name.starts_with(path) != outside;
        assert!(before.iter().filter(held).count() > 1, "{module}: {path}");
        let lost: Vec<&String> = before
            .iter()
            .filter(held)
            .filter(|name| !after.contains(name))
            .collect();
        assert!(
            lost.is_empty(),
            "{module} without the token at {deleted} loses {lost:?}"
        );
    }
}

/// A Newspeak3 header's slot with an initializer, `| y = 2. |`, after a
/// clause that lost its keyword, `S (1)`, leaves the method after the
/// header on the instance side: the argument, the header and the instance
/// side are three groups without a `:`, and the header holds an
/// expression, so no class side that lost its colon is read.
// spec: syntax.class-declaration
#[test]
fn a_header_slots_initializer_leaves_the_method_on_the_instance_side() {
    let source = "class A = S (1) ( | y = 2. | ) ( m = ( ^y ) )";
    assert_eq!(members_named(source), ["/A", "/A>>m"], "{source}");
}

/// A module whose first token, a name, stands before a class declaration
/// -- `class class A`, `public class A` -- begins with its language id, as
/// the parser reads it: the pass places the class after it and every
/// member is kept, the unknown id the one error.
// spec: syntax.language-id
#[test]
fn a_name_before_the_modules_class_is_its_language_id() {
    for source in [
        "class class A = ( | x = 1. | ) ( m = ( ^x ) n = ( ^x ) )",
        "public class A = ( | x = 1. | ) ( m = ( ^x ) n = ( ^x ) )",
    ] {
        let editor = crate::parse_for_editor(source);
        assert_eq!(editor.diagnostics.len(), 1, "{source}");
        assert_eq!(members_named(source), ["/A", "/A>>m", "/A>>n"], "{source}");
    }
}

/// The classes and methods `parse_for_editor` keeps in `source`, each by
/// its path of classes: `/A/B` a class, `/A/B class>>m` a method.
fn members_named(source: &str) -> Vec<String> {
    fn visit(class: &crate::ast::ClassDeclaration, path: &str, names: &mut Vec<String>) {
        let path = format!("{path}/{}", class.name.name);
        names.push(path.clone());
        for (side, body) in [
            ("", Some(&class.instance_side)),
            (" class", class.class_side.as_ref()),
        ] {
            let Some(body) = body else {
                continue;
            };
            for method in body.methods() {
                let selector = match &method.pattern {
                    crate::ast::MessagePattern::Unary { selector, .. }
                    | crate::ast::MessagePattern::Binary { selector, .. } => selector.name.clone(),
                    crate::ast::MessagePattern::Keyword { parts, .. } => parts
                        .iter()
                        .map(|part| format!("{}:", part.keyword.name))
                        .collect(),
                };
                names.push(format!("{path}{side}>>{selector}"));
            }
            for nested in body.nested_classes() {
                visit(nested, &path, names);
            }
        }
    }
    let mut names = Vec::new();
    visit(
        &crate::parse_for_editor(source).module.root_class,
        "",
        &mut names,
    );
    names
}
