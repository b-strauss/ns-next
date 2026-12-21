//! The incremental entry (`parse_with_history`) over every comment and
//! whitespace shape at every position of modules of comments beside code:
//! each answer read from the history holds its comments as the whole
//! module's attachment would place them, and the module it gives back is
//! `parse`'s of the kept text again. The shapes are enumerated, not drawn,
//! so that a shape at one place is never left to chance: a line break
//! replaced by a space or moved past the indentation, which keeps every
//! offset after it, moved a kept block comment's column unseen while the
//! drawn scripts passed.
//!
//! The suite runs in the `analyzer` group (`cargo xtask gates analyzer`,
//! the nextest profile `hints`), at every commit that touches the
//! analyzer.

use std::collections::BTreeMap;
use std::path::Path;

use indoc::indoc;
use ns_analyzer::incremental::{AcceptedVersion, Answered, parse_with_history};
use ns_syntax::{Comment, Token};

/// Block, doc and line comments beside code, touching it and apart.
const BESIDE: &str = indoc! {"
    class Beside = (
      | (* a slot *) first = 1. second (* after *) = 2. |
    ) (
      a = ( ^1 + (* one *) 2 )
      (* before b *) b = ( ^(first)(* touching *) + second )
      c: x = ( (* c *)^x (* end *) )
      d = (
        | t (* t *) |
        t:: 3. (* three *)
        ^t (* t *) + (* plus *) 4
      )
      /// doc e
      /// more doc
      e = ( ^1 ) /// trailing e
      f = ( ^2 )/// touching f
      g = ( ^3 + /// addend below
        4 )
      class Inner = ( (* inner *) ) (
        h = ( ^'e' (* e *) )
        (* f *) i = ( ^#f )
      )
    ) : (
      (* class side *) j = ( ^7 (* seven *) )
      k = (* h *)( ^8 )
    )
"};

/// NewspeakNext's interpolated strings beside comments, touching them and
/// apart.
const INTERPOLATIONS: &str = indoc! {r"
    NewspeakNext
    class Interpolations {
      | n ::= 1. |
    } {
      /// doc a
      method a { return 'x \(n) y' (* after *). }
      /// doc b
      method b { return '\(n)'(* touching *) , 'z'. }
      method c { return 'p \(n + 1) q' (* c *). }
      method d { return n. } /// trailing
      (* lead *)method e { return 'a\(n)'(* e *). }
      method f { (* f *)return 'q \(n) r \(n) s'. }
    }
"};

/// Tabs for indentation and between tokens.
const TABS: &str = indoc! {"
    class Tabs = (
    \t| x = 1. (* x *) |
    ) (
    \ta = ( ^1\t(* one *) )
    \tb = (\t^2 (* two *)\t)
    \t/// doc c
    \tc = ( ^3 )
    \td = ( ^4 ) (* d *)
    )
"};

/// A change: the bytes `start..end` replaced by `inserted`.
type Edit = (usize, usize, String);

fn lexed(text: &str) -> (Vec<Token>, Vec<Comment>) {
    let dialect = ns_syntax::lexer::dialect_of(text);
    let lexed = ns_syntax::lexer::Lexer::new(text, dialect).run_keeping_comments();
    let mut tokens = lexed.tokens;
    tokens.pop();
    (tokens, lexed.comments)
}

/// Every shape at every place of `text`, named: at each token, a line
/// comment or a block comment written against it on either side and the
/// token deleted; at each comment, a line break, a space or a tab at
/// every position on its line before it, the line break before its line
/// removed, replaced by a space or moved past the line's indentation, a
/// blank line before its line, a line break directly before or after it
/// and its text edited; and over the whole text, each space to a tab or
/// removed, each tab to one or two spaces and each line break to the
/// other line endings.
fn shapes(text: &str) -> Vec<(&'static str, Vec<Edit>)> {
    let (tokens, comments) = lexed(text);
    let mut shapes: Vec<(&'static str, Vec<Edit>)> = Vec::new();
    let line_start = |offset: usize| {
        text[..offset]
            .rfind(['\n', '\r'])
            .map_or(0, |index| index + 1)
    };
    let insertion = |offset: usize, inserted: &str| vec![(offset, offset, inserted.to_string())];
    for token in &tokens {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        shapes.push(("a line comment before a token", insertion(start, "/// d\n")));
        shapes.push(("a line comment after a token", insertion(end, "/// d\n")));
        shapes.push((
            "a line comment after a token, indented",
            insertion(end, "/// d\n  "),
        ));
        shapes.push((
            "a block comment before a token",
            insertion(start, "(* c *)"),
        ));
        shapes.push(("a block comment after a token", insertion(end, "(* c *)")));
        shapes.push((
            "block comments on both sides of a token",
            vec![
                (start, start, "(*a*)".to_string()),
                (end, end, "(*b*)".to_string()),
            ],
        ));
        shapes.push(("a token deleted", vec![(start, end, String::new())]));
    }
    for comment in &comments {
        let (start, end) = (comment.span.start as usize, comment.span.end as usize);
        let line = line_start(start);
        for offset in (line..start).filter(|offset| text.is_char_boundary(*offset)) {
            shapes.push((
                "a line break on a comment's line before it",
                insertion(offset, "\n"),
            ));
            shapes.push((
                "a space on a comment's line before it",
                insertion(offset, " "),
            ));
            shapes.push((
                "a tab on a comment's line before it",
                insertion(offset, "\t"),
            ));
        }
        if line > 0 {
            let break_start = if text[..line].ends_with("\r\n") {
                line - 2
            } else {
                line - 1
            };
            shapes.push((
                "the line break before a comment's line removed",
                vec![(break_start, line, String::new())],
            ));
            shapes.push((
                "the line break before a comment's line replaced by a space",
                vec![(break_start, line, " ".to_string())],
            ));
            shapes.push((
                "a blank line before a comment's line",
                insertion(line, "\n"),
            ));
            let indentation = text[line..start].len() - text[line..start].trim_start().len();
            if indentation > 0 && break_start + 1 == line {
                // The same bytes after it: no offset moves.
                shapes.push((
                    "the line break before a comment's line moved past its indentation",
                    vec![(
                        break_start,
                        line + indentation,
                        format!("{}\n", &text[line..line + indentation]),
                    )],
                ));
            }
        }
        shapes.push(("a line break after a comment", insertion(end, "\n")));
        shapes.push((
            "a line break directly before a comment",
            insertion(start, "\n"),
        ));
        shapes.push(("a comment's text edited", insertion(end - 1, "x")));
    }
    for (index, character) in text.char_indices() {
        match character {
            ' ' => {
                shapes.push((
                    "a space to a tab",
                    vec![(index, index + 1, "\t".to_string())],
                ));
                shapes.push(("a space removed", vec![(index, index + 1, String::new())]));
            }
            '\t' => {
                shapes.push((
                    "a tab to two spaces",
                    vec![(index, index + 1, "  ".to_string())],
                ));
                shapes.push((
                    "a tab to a space",
                    vec![(index, index + 1, " ".to_string())],
                ));
            }
            '\n' if index > 0 && text.as_bytes()[index - 1] == b'\r' => {
                shapes.push((
                    "a CRLF to a LF",
                    vec![(index - 1, index + 1, "\n".to_string())],
                ));
            }
            '\n' => {
                shapes.push((
                    "a LF to a CRLF",
                    vec![(index, index + 1, "\r\n".to_string())],
                ));
                shapes.push(("a LF to a CR", vec![(index, index + 1, "\r".to_string())]));
            }
            _ => {}
        }
    }
    shapes
}

/// `text` with `edits` made, `None` where two of them overlap.
fn edited(text: &str, mut edits: Vec<Edit>) -> Option<String> {
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    if edits
        .windows(2)
        .any(|pair| pair[1].0 < pair[0].1 || pair[1].0 == pair[0].0)
    {
        return None;
    }
    let mut result = text.to_string();
    for (start, end, inserted) in edits.iter().rev() {
        result.replace_range(*start..*end, inserted);
    }
    Some(result)
}

fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn below(state: &mut u64, bound: usize) -> usize {
    usize::try_from(split_mix(state) % u64::try_from(bound).expect("a bound"))
        .expect("below the bound")
}

/// The answers read from the history and the failures of the two checks,
/// each failure with its shape and its text.
#[derive(Default)]
struct Outcome {
    from_history: usize,
    failures: Vec<String>,
}

/// Every shape of `source` made alone and with each of two damages drawn
/// elsewhere besides -- a token deleted, ` )` after a token or `^ ` before
/// one -- so that the shape stands beside a region; each answer read from
/// the history held to the whole module's attachment and to the give-back.
fn run_shapes(label: &str, source: &str) -> Outcome {
    assert!(
        ns_syntax::parse(source).is_ok(),
        "{label}: the module is accepted"
    );
    let (tokens, _) = lexed(source);
    let (accepted, _) = parse_with_history(None, source);
    let mut state = 0xC0FF_EE00_u64 ^ u64::try_from(label.len()).expect("a length");
    let mut outcome = Outcome::default();
    let mut by_shape: BTreeMap<&str, usize> = BTreeMap::new();
    for (shape, edits) in shapes(source) {
        for damage in 0..3 {
            let mut all = edits.clone();
            if damage > 0 {
                let token = tokens[below(&mut state, tokens.len())];
                let (start, end) = (token.span.start as usize, token.span.end as usize);
                all.push(match below(&mut state, 3) {
                    0 => (start, end, String::new()),
                    1 => (end, end, " )".to_string()),
                    _ => (start, start, "^ ".to_string()),
                });
            }
            let Some(text) = edited(source, all) else {
                continue;
            };
            let mut kept = AcceptedVersion::copied_from(source, &accepted);
            let (parse, answered) = parse_with_history(Some(&mut kept), &text);
            if answered != Answered::FromLastAccepted {
                continue;
            }
            outcome.from_history += 1;
            *by_shape.entry(shape).or_default() += 1;
            let mut whole = parse.module.clone();
            whole.clear_comments();
            ns_syntax::attach_comments_for_editor(
                &mut whole,
                &parse.tokens,
                &parse.comments,
                &text,
            );
            if whole != parse.module {
                outcome
                    .failures
                    .push(format!("{label}: {shape}: the comments differ\n{text:?}"));
            }
            kept.give_back(parse.module);
            if kept.module() != Some(&ns_syntax::parse(source).expect("accepted")) {
                outcome.failures.push(format!(
                    "{label}: {shape}: the module given back differs\n{text:?}"
                ));
            }
        }
    }
    println!("{label}: {} answers from the history", outcome.from_history);
    for (shape, count) in by_shape {
        println!("  {shape}: {count}");
    }
    outcome
}

fn assert_every_shape_holds(label: &str, source: &str) {
    let outcome = run_shapes(label, source);
    assert!(
        outcome.failures.is_empty(),
        "{} of {} answers fail:\n{}",
        outcome.failures.len(),
        outcome.from_history,
        outcome.failures[..outcome.failures.len().min(5)].join("\n")
    );
    assert!(
        outcome.from_history > 0,
        "{label}: some shapes are read from the history"
    );
}

fn golden(path: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .expect("the golden reads")
}

// spec: lex.comment.block
#[test]
fn every_shape_beside_block_and_line_comments() {
    assert_every_shape_holds("beside", BESIDE);
}

// spec: lex.comment.block
#[test]
fn every_shape_beside_block_and_line_comments_with_crlf() {
    assert_every_shape_holds("beside, CRLF", &BESIDE.replace('\n', "\r\n"));
}

// spec: syntax.next.class-body
#[test]
fn every_shape_beside_interpolations() {
    assert_every_shape_holds("interpolations", INTERPOLATIONS);
}

// spec: syntax.next.class-body
#[test]
fn every_shape_beside_interpolations_with_crlf() {
    assert_every_shape_holds(
        "interpolations, CRLF",
        &INTERPOLATIONS.replace('\n', "\r\n"),
    );
}

// spec: lex.comment.block
#[test]
fn every_shape_among_tabs() {
    assert_every_shape_holds("tabs", TABS);
}

// spec: lex.comment.block
#[test]
fn every_shape_among_tabs_with_crlf() {
    assert_every_shape_holds("tabs, CRLF", &TABS.replace('\n', "\r\n"));
}

// spec: lex.comment.block
#[test]
fn every_shape_of_the_comments_at_the_right_edge() {
    assert_every_shape_holds(
        "comments_at_the_right_edge",
        &golden("goldens/language/syntax/comments_at_the_right_edge.ns"),
    );
}

// spec: syntax.next.class-body
#[test]
fn every_shape_of_the_newspeak_next_dialect() {
    assert_every_shape_holds(
        "dialect_newspeak_next",
        &golden("goldens/language/syntax/dialect_newspeak_next.ns"),
    );
}

/// A line break replaced by a space before a block comment's line, and
/// the line break moved past the indentation, keep every offset after
/// them and move the comment's column: the pure entry answers, since a
/// kept comment's column would be stale. `b` damaged alone moves no
/// column and is read from the history.
// spec: lex.comment.block
#[test]
fn a_line_break_of_the_same_length_moved_keeps_no_stale_column() {
    let kept_text = indoc! {"
        class M = (
        ) (
          a = ( ^1 + (* c *) 2 )
          b = ( ^2 )
        )
    "};
    let space_for_the_line_break = indoc! {"
        class M = (
        ) (   a = ( ^1 + (* c *) 2 )
          b = ( ^2 + )
        )
    "};
    let line_break_past_the_indentation = indoc! {"
        class M = (
        ) (\x20\x20
        a = ( ^1 + (* c *) 2 )
          b = ( ^2 + )
        )
    "};
    let column_kept = indoc! {"
        class M = (
        ) (
          a = ( ^1 + (* c *) 2 )
          b = ( ^2 + )
        )
    "};
    for (text, expected) in [
        (space_for_the_line_break, Answered::Pure),
        (line_break_past_the_indentation, Answered::Pure),
        (column_kept, Answered::FromLastAccepted),
    ] {
        let (accepted, _) = parse_with_history(None, kept_text);
        let mut kept = AcceptedVersion::copied_from(kept_text, &accepted);
        let (parse, answered) = parse_with_history(Some(&mut kept), text);
        assert_eq!(answered, expected, "the answer to {text:?}");
        let mut whole = parse.module.clone();
        whole.clear_comments();
        ns_syntax::attach_comments_for_editor(&mut whole, &parse.tokens, &parse.comments, text);
        assert!(
            whole == parse.module,
            "the comments as the whole module's walk attaches them"
        );
        if answered == Answered::FromLastAccepted {
            kept.give_back(parse.module);
            assert!(
                kept.module() == Some(&ns_syntax::parse(kept_text).expect("accepted")),
                "the module given back is the kept one"
            );
        }
    }
}

/// An unbalanced `[` typed back into a member, which the member loop skips
/// as one run: R closes each bracket at the end of the region's read, which
/// is no end of the text, and the run's one error covers them, so the
/// answer read from the history shows that one error, as the whole
/// module's read does, however deep the brackets nest.
// spec: syntax.next.class-body
// spec: syntax.instance-side
#[test]
fn an_unbalanced_bracket_typed_back_reports_no_flood_of_errors() {
    let errors = |diagnostics: &[ns_syntax::Diagnostic]| -> Vec<&'static str> {
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
            .map(|diagnostic| diagnostic.rule)
            .collect()
    };
    // The kept text, and the text typed with the brackets between the
    // two halves, and the rule of the one error.
    let cases = [
        (
            "NewspeakNext class A {} { method a { return 1. } }",
            (
                "NewspeakNext class A {} { method a { return 1. } method m -> <",
                " }",
            ),
            "syntax.next.class-body",
        ),
        (
            "class A = () ( a = ( ^1 ) )",
            ("class A = () ( a = ( ^1 ) m <", " = ( ^1 ) )"),
            "syntax.instance-side",
        ),
    ];
    for (kept_text, (before, after), rule) in cases {
        let (accepted, answered) = parse_with_history(None, kept_text);
        assert_eq!(answered, Answered::Accepted, "the kept text");
        for depth in [1, 4, 32] {
            let text = format!("{before}{}{after}", "[".repeat(depth));
            let mut kept = AcceptedVersion::copied_from(kept_text, &accepted);
            let (parse, answered) = parse_with_history(Some(&mut kept), &text);
            assert_eq!(answered, Answered::FromLastAccepted, "{text:?}");
            let whole = errors(&ns_syntax::parse_for_editor(&text).diagnostics);
            assert_eq!(whole, [rule], "{text:?} read whole");
            assert_eq!(
                errors(&parse.diagnostics),
                whole,
                "{text:?} read from the history"
            );
            kept.give_back(parse.module);
        }
    }
}
