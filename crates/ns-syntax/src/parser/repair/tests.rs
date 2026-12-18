use super::{RepairStart, Repaired, repair};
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

/// Whether every closer of `tokens` closes the group on top, an
/// interpolation's pieces included, and nothing is open at the end.
fn balanced(tokens: &[Token]) -> bool {
    let mut stack = Vec::new();
    for token in tokens {
        match token.kind {
            TokenKind::LeftParenthesis => stack.push(TokenKind::RightParenthesis),
            TokenKind::LeftBracket => stack.push(TokenKind::RightBracket),
            TokenKind::LeftBrace => stack.push(TokenKind::RightBrace),
            TokenKind::StringHead => stack.push(TokenKind::StringTail),
            TokenKind::StringMiddle => {
                if stack.pop() != Some(TokenKind::StringTail) {
                    return false;
                }
                stack.push(TokenKind::StringTail);
            }
            TokenKind::RightParenthesis
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::StringTail
                if stack.pop() != Some(token.kind) =>
            {
                return false;
            }
            _ => {}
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

// spec: syntax.method
// spec: syntax.block
#[test]
fn a_closer_of_a_deeper_group_closes_the_groups_above_it() {
    let (tokens, diagnostics) = repaired("class A = () ( m = ( [ 1 ) )");
    assert_eq!(tokens, "class A = ( ) ( m = ( [ 1 ⟨]⟩ ) )");
    assert_eq!(diagnostics, ["expected `]` to close the block before `)`"]);
    let (_, repaired) = run("class A = () ( m = ( [ 1 ) )");
    assert_eq!(repaired.diagnostics[0].rule, "syntax.block");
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
                  m { ^x ifTrue: 1 } }
                  n { ^2 }
                  o { ^3 }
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
            "NewspeakNext class A {} { class C {} { a { ^1 } } : { b { ^2 } } m ) { ^3 } }",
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
            "NewspeakNext class A {} { class C {} { : { k { ^3 } } z { ^5 } }",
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

/// A group a type annotation opens closes before the type's last `>`.
// spec: syntax.next.type
#[test]
fn a_group_left_open_in_a_type_closes_before_its_closing_angle() {
    let source = "NewspeakNext class A {} { m: f <{:Integer | Integer> { ^f } n { ^2 } }";
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(tokens, lexed(source).replace("Integer >", "Integer ⟨}⟩ >"));
    assert_eq!(
        diagnostics,
        ["expected `}` to close the block type before `>`"]
    );
    let (_, repaired) = run(source);
    assert_eq!(repaired.diagnostics[0].rule, "syntax.next.type");
}

// spec: syntax.class-side
// spec: syntax.next.class-body
// spec: syntax.next.method
#[test]
fn a_colon_and_opener_after_a_member_begin_the_class_side() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          m { ^1
        : { make { ^2 } }
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class A { } { m { ^ 1 ⟨}⟩ ⟨}⟩ : { make { ^ 2 } }"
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
              m: f <{:{:Integer} | Integer}> { ^f }
              n { ^2 }
            }
        "},
        indoc! {"
            NewspeakNext
            class A {} {
              m {
                | g <{:Integer :{:Integer} | Integer}> |
                ^g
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
          m { ^'a\\(x [ 1
    "};
    let (tokens, diagnostics) = repaired(source);
    assert_eq!(
        tokens,
        "NewspeakNext class A { } { m { ^ 'a\\( x [ 1 ⟨]⟩ ⟨)'⟩ ⟨}⟩ ⟨}⟩"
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
#[test]
fn every_repaired_stream_is_balanced() {
    damaged_runs(|damage, _, repaired| {
        assert!(balanced(&repaired.tokens), "{damage}");
        assert_eq!(
            repaired.tokens.last().map(|token| token.kind),
            Some(TokenKind::EndOfInput),
            "{damage}"
        );
    });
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

/// The pass's steps per token stay below a constant on the shapes that
/// made earlier recoveries superlinear, and on those that make each
/// closer ask what may follow it.
// spec: syntax.method
// spec: syntax.class-body
#[test]
fn the_pass_is_linear() {
    let open_methods = format!("class A = () ( {}", "m = ( ^1 ".repeat(100_000));
    let nested_groups = format!("class A = () ( m = ( {}", "( ".repeat(10_000));
    let keyword_message = format!("class A = () ( m = ( ^x {}", "at: 1 ".repeat(8_000));
    let next_open_methods = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "m { ^1 ".repeat(100_000)
    );
    // Each `)` meets the nested side's rule-3 check, whose head test
    // walks into a type no `>` closes.
    let unclosed_types = format!(
        "class A = () ( class B = () ( {}",
        "k: x < [ ) ".repeat(4_000)
    );
    let next_unclosed_types = format!(
        "NewspeakNext\nclass A {{}} {{ class B {{}} {{ {}",
        "k: x < ( } ".repeat(4_000)
    );
    // Every nested class's closers ask what follows it, a member's head
    // with a long keyword pattern among them.
    let nested_classes = format!(
        "class A = () ( {}",
        "class B = () ( m = ( ^1 ) ) ) a: x b: y c: z = ( ^x ) ".repeat(5_000)
    );
    let next_nested_classes = format!(
        "NewspeakNext\nclass A {{}} {{ {}",
        "class B {} { m { ^1 } } } a: x b: y c: z { ^x } ".repeat(5_000)
    );
    let deep_classes = format!(
        "class A = () ( {}{}",
        "class B = () ( ".repeat(5_000),
        ") ".repeat(12_000)
    );
    for source in [
        open_methods,
        nested_groups,
        keyword_message,
        next_open_methods,
        unclosed_types,
        next_unclosed_types,
        nested_classes,
        next_nested_classes,
        deep_classes,
    ] {
        let (tokens, repaired) = run(&source);
        assert!(
            repaired.steps <= 8 * tokens.len(),
            "{} steps for {} tokens",
            repaired.steps,
            tokens.len()
        );
        assert!(balanced(&repaired.tokens));
    }
}
