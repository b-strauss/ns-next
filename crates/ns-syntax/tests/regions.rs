//! The region entry the language server's incremental path reads the
//! members an edit touched with (`parse_members_for_editor`), and what it
//! needs beside it: a module's offsets moved, and its comments removed and
//! attached afresh.

mod common;

use std::path::Path;

use common::domain::{CONSTRUCTS, MODULES, SOURCE_DIRECTORIES, modules_under, single_damages};
use common::reference_repair::EditKind;
use common::regions::{member_span, region_of, sides};
use indoc::indoc;
use ns_syntax::ast::{Member, SidePlace};
use ns_syntax::{Module, Span, Token, TokenKind};

fn lexed(source: &str) -> Vec<Token> {
    ns_syntax::lex(source).expect("the source lexes")
}

/// `parse`'s module of `source`, its comments removed, since the region
/// entry attaches none; `None` where `parse` refuses it, an object
/// literal's gap among the refusals.
fn parsed_without_comments(source: &str) -> Option<Module> {
    let mut module = ns_syntax::parse(source).ok()?;
    module.clear_comments();
    Some(module)
}

fn names(members: &[Member]) -> Vec<String> {
    members
        .iter()
        .map(|member| match member {
            Member::Class(class) => class.name.name.clone(),
            Member::LazySlot(slot) => slot.name.name.clone(),
            Member::Method(method) => common::reference_repair::selector(&method.pattern),
        })
        .collect()
}

fn repository() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// Every module of the repository's sources and the formal model's
/// fixtures that `parse` accepts, with the domain's construct modules.
fn well_formed_modules() -> Vec<(String, String)> {
    let mut modules: Vec<(String, String)> = MODULES
        .iter()
        .chain(CONSTRUCTS.iter())
        .map(|module| ((*module).to_string(), (*module).to_string()))
        .collect();
    for directory in SOURCE_DIRECTORIES {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the module reads");
            modules.push((path.display().to_string(), source));
        }
    }
    modules.retain(|(_, source)| ns_syntax::parse(source).is_ok());
    modules
}

/// Every side of every well-formed module, read as a region from its
/// first member to the end of its last: the members `parse` read there,
/// spans included, and no diagnostic.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_region_of_whole_members_reads_as_parse_reads_them() {
    let mut regions = 0;
    for (label, source) in well_formed_modules() {
        let module = parsed_without_comments(&source).expect("the module parses");
        let tokens = lexed(&source);
        for side in sides(&module) {
            let Some(region) = region_of(&side, &tokens) else {
                continue;
            };
            let parse = ns_syntax::parse_members_for_editor(
                &source,
                &tokens,
                module.dialect,
                region,
                side.place,
                side.depth,
            );
            let messages: Vec<&str> = parse
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect();
            assert!(
                messages.is_empty(),
                "{label}, {:?} side at {}: {messages:?}",
                side.place,
                region.start
            );
            assert!(
                parse.members == side.members,
                "{label}, {:?} side at {}: the members differ from parse's",
                side.place,
                region.start
            );
            regions += 1;
        }
    }
    println!("{regions} regions");
    assert!(regions > 1_000, "{regions} regions read");
}

/// Every single damage inside one member of a side of the domain's
/// construct modules: the region of that side's members answers at least
/// one error where `parse` refuses the damaged text, and `parse`'s members
/// and no error where it accepts it, every diagnostic inside the region.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_region_with_a_damaged_member_reports_an_error_inside_it() {
    let mut damaged_regions = 0;
    let mut accepted_regions = 0;
    for source in MODULES.iter().chain(CONSTRUCTS.iter()) {
        let Some(module) = parsed_without_comments(source) else {
            continue;
        };
        let tokens = lexed(source);
        let tokens_before_end: Vec<Token> = tokens
            .iter()
            .copied()
            .filter(|token| token.kind != TokenKind::EndOfInput)
            .collect();
        let sides = sides(&module);
        for (edit, text) in single_damages(source) {
            // The original offsets the edit stands between, or the token
            // it deletes spans: inside a member, its tokens on both sides.
            let (before, after) = match edit.kind {
                EditKind::Delete => {
                    let span = tokens_before_end[edit.gap].span;
                    (span.start, span.end)
                }
                EditKind::Insert(_) => {
                    let (Some(previous), Some(next)) = (
                        edit.gap
                            .checked_sub(1)
                            .and_then(|index| tokens_before_end.get(index)),
                        tokens_before_end.get(edit.gap),
                    ) else {
                        continue;
                    };
                    (previous.span.end, next.span.start)
                }
            };
            let delta = i64::try_from(text.len()).expect("a length")
                - i64::try_from(source.len()).expect("a length");
            let damaged_tokens = ns_syntax::lexer::Lexer::new(&text, module.dialect).run().0;
            let accepted = parsed_without_comments(&text);
            for side in &sides {
                let inside_a_member = side.members.iter().any(|member| {
                    let span = member_span(member);
                    span.start <= before
                        && after <= span.end
                        && (span.start < before || matches!(edit.kind, EditKind::Insert(_)))
                        && (after < span.end || matches!(edit.kind, EditKind::Insert(_)))
                });
                if !inside_a_member {
                    continue;
                }
                let Some(original) = region_of(side, &tokens) else {
                    continue;
                };
                let end = u32::try_from(i64::from(original.end) + delta).expect("an offset");
                let region = Span::new(original.start, end);
                let parse = ns_syntax::parse_members_for_editor(
                    &text,
                    &damaged_tokens,
                    module.dialect,
                    region,
                    side.place,
                    side.depth,
                );
                let errors = parse
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
                    .count();
                match &accepted {
                    None => assert!(errors > 0, "{text}: no error in the region"),
                    Some(accepted) => {
                        assert_eq!(errors, 0, "{text}: accepted, yet an error");
                        // The side of `parse`'s module whose members start
                        // where the region does, the edit lying after.
                        let parsed = common::regions::sides(accepted)
                            .into_iter()
                            .find(|parsed| {
                                parsed.place == side.place
                                    && parsed.depth == side.depth
                                    && parsed
                                        .members
                                        .first()
                                        .map(|member| member_span(member).start)
                                        == Some(region.start)
                            })
                            .unwrap_or_else(|| panic!("{text}: parse has no side at {region:?}"));
                        assert!(
                            parse.members == parsed.members,
                            "{text}: the members differ from parse's"
                        );
                        accepted_regions += 1;
                    }
                }
                for diagnostic in &parse.diagnostics {
                    assert!(
                        region.start <= diagnostic.span.start && diagnostic.span.end <= region.end,
                        "{text}: `{}` at {:?} outside the region {region:?}",
                        diagnostic.message,
                        diagnostic.span
                    );
                }
                damaged_regions += 1;
            }
        }
    }
    println!("{damaged_regions} damaged regions, {accepted_regions} accepted");
    assert!(damaged_regions > 1_000, "{damaged_regions} damaged regions");
    assert!(
        accepted_regions > 100,
        "{accepted_regions} accepted regions"
    );
}

/// A class side's region reads methods, and refuses what a class side
/// cannot hold, in both dialects; an open method there keeps the method
/// after it.
// spec: syntax.class-side
// spec: syntax.next.class-body
#[test]
fn a_class_side_region_reads_class_side_members() {
    let cases = [
        (
            "class A = () ( m = ( ^1 ) ) : ( k = ( ^2 ) j: x = ( ^x ) )",
            "k = ( ^2 ) j: x = ( ^x )",
            vec!["k", "j:"],
            false,
        ),
        (
            "class A = () ( m = ( ^1 ) ) : ( k = ( ^2 j: x = ( | y | ^x ) )",
            "k = ( ^2 j: x = ( | y | ^x )",
            vec!["k", "j:"],
            true,
        ),
        (
            "class A = () ( m = ( ^1 ) ) : ( k = ( ^2 ) class B = () () )",
            "k = ( ^2 ) class B = () ()",
            vec!["k"],
            true,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} { method m { return 1 } } : { method k { return 2 } method j: x { return x } }
            "},
            "method k { return 2 } method j: x { return x }",
            vec!["k", "j:"],
            false,
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} { method m { return 1 } } : { method k { return 2 method j: x { return x } }
            "},
            "method k { return 2 method j: x { return x }",
            vec!["k", "j:"],
            true,
        ),
    ];
    for (source, region_text, expected, refused) in cases {
        let start = source
            .find(region_text)
            .expect("the region stands in the source");
        let region = Span::from_offsets(start, start + region_text.len());
        let dialect = ns_syntax::lexer::dialect_of(source);
        let (tokens, _) = ns_syntax::lexer::Lexer::new(source, dialect).run();
        let parse = ns_syntax::parse_members_for_editor(
            source,
            &tokens,
            dialect,
            region,
            SidePlace::Class,
            0,
        );
        assert_eq!(names(&parse.members), expected, "{source}");
        let messages: Vec<&str> = parse
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(!messages.is_empty(), refused, "{source}: {messages:?}");
    }
}

/// Every span a module's `Debug` writes, in order: the walk of
/// `shift_offsets_from` must reach each.
fn spans_written(module: &Module) -> Vec<(u32, u32)> {
    let text = format!("{module:?}");
    let mut spans = Vec::new();
    let mut rest = text.as_str();
    while let Some(index) = rest.find("Span { start: ") {
        rest = &rest[index + "Span { start: ".len()..];
        let (start, after) = rest.split_once(", end: ").expect("a span's end");
        let (end, after) = after.split_once(" }").expect("a span's close");
        spans.push((
            start.parse().expect("a start offset"),
            end.parse().expect("an end offset"),
        ));
        rest = after;
    }
    spans
}

/// A module shifted from an offset: every start at or after it and every
/// end past it moved by the delta, a span of no width at it moved whole,
/// every other offset unchanged and the rest of the tree unchanged;
/// shifting by zero changes nothing, and shifting back restores it. Over
/// two modules written for it, with what `parse` refuses beside what it
/// accepts, every well-formed module, and each with the token in its
/// middle deleted, as the editor recovers it -- the walk leaves out the
/// members before the first shift, which holds of recovered members too.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn shifting_by_zero_changes_nothing_and_by_delta_moves_every_span_after() {
    let written = [
        indoc! {"
            (* :module: com.acme.Shapes@1.0.0 *)
            class Shapes = (
              | x <Integer> = 1. |
            ) (
              /// A method.
              m: argument <Integer> ^<Integer> = (
                | t |
                t:: argument + x. (* inside *)
                ^[:each | each > t] value: 3
              )
              class Inner = () ( n = ( ^{1. 2} ) ) : ( make = ( ^self new ) )
            ) : (
              k = ( ^'k' )
            )
        "},
        indoc! {"
            NewspeakNext
            class Shapes { | x = 1. | } {
              /// A method.
              method m: argument -> <Integer> where { E satisfies B:: arg 1 } {
                return {:each | each > x} value: 'a\\(argument)b'
              }
              method o { return object { } { method p { return [1. 2] } } }
            } : {
              method k { return 'k' }
            }
        "},
    ];
    let mut modules: Vec<(String, String)> = written
        .iter()
        .map(|source| ((*source).to_string(), (*source).to_string()))
        .collect();
    modules.extend(well_formed_modules());
    let damaged: Vec<(String, String)> = modules
        .iter()
        .filter_map(|(label, source)| {
            let dialect = ns_syntax::lexer::dialect_of(source);
            let tokens = ns_syntax::lexer::Lexer::new(source, dialect)
                .run_keeping_comments()
                .tokens;
            let middle = tokens.get(tokens.len() / 2)?;
            let (start, end) = (middle.span.start as usize, middle.span.end as usize);
            let text = format!("{} {}", &source[..start], &source[end..]);
            Some((format!("{label}, its middle token deleted"), text))
        })
        .collect();
    modules.extend(damaged);
    for (label, source) in &modules {
        let module = ns_syntax::parse_for_editor(source).module;
        let original = spans_written(&module);
        assert!(!original.is_empty(), "{label}");
        let mut unchanged = module.clone();
        unchanged.shift_offsets_from(0, 0);
        assert!(unchanged == module, "{label}: a shift by zero changed it");
        let erased = module.without_positions();
        for from in [0, 1, source.len() / 3, source.len() / 2, source.len()] {
            let from = u32::try_from(from).expect("an offset");
            for delta in [7_i64, 1] {
                let mut shifted = module.clone();
                shifted.shift_offsets_from(from, delta);
                assert!(
                    shifted.without_positions() == erased,
                    "{label}: a shift changed more than positions"
                );
                let moved = spans_written(&shifted);
                assert_eq!(moved.len(), original.len());
                let offset = |old: u32| u32::try_from(i64::from(old) + delta).expect("an offset");
                for (old, new) in original.iter().zip(&moved) {
                    let whole = old.0 == old.1 && old.0 >= from;
                    let start = if old.0 >= from { offset(old.0) } else { old.0 };
                    let end = if old.1 > from || whole {
                        offset(old.1)
                    } else {
                        old.1
                    };
                    assert_eq!(*new, (start, end), "{label}: from {from} by {delta}");
                }
                let back_from = u32::try_from(i64::from(from) + delta).expect("an offset");
                shifted.shift_offsets_from(back_from, -delta);
                assert!(
                    shifted == module,
                    "{label}: shifting from {from} by {delta} and back changed it"
                );
            }
        }
    }
}

/// Several shifts in one walk move every span as the shifts made one
/// after another from the first do, each `from` moved by the shifts before
/// it: a start by the last shift it is at or after, an end by the last it
/// is past, and a span of no width as its start. Over every well-formed
/// module, with shifts at three offsets of each, of either sign, two of
/// them at once or apart.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn several_shifts_in_one_walk_are_the_shifts_one_after_another() {
    for (label, source) in well_formed_modules() {
        let module = ns_syntax::parse_for_editor(&source).module;
        let length = source.len();
        let offsets = [length / 4, length / 2, 3 * length / 4]
            .map(|offset| u32::try_from(offset).expect("an offset"));
        if offsets.windows(2).any(|pair| pair[0] >= pair[1]) {
            continue;
        }
        for deltas in [[5_i64, 2, 9], [3, -2, 4], [0, 6, 6]] {
            let shifts: Vec<(u32, i64)> = offsets.iter().copied().zip(deltas).collect();
            let mut at_once = module.clone();
            at_once.shift_offsets(&shifts);
            let mut in_turn = module.clone();
            let mut moved = 0_i64;
            for &(from, delta) in &shifts {
                let from_now = u32::try_from(i64::from(from) + moved).expect("an offset");
                in_turn.shift_offsets_from(from_now, delta - moved);
                moved = delta;
            }
            assert!(
                at_once == in_turn,
                "{label}: the shifts {shifts:?} at once and in turn differ"
            );
        }
    }
}

/// A region of no width -- text inserted between two members that touch,
/// or right after a side's opener -- shifted from: the member or the
/// opener that ends there keeps its span, and the member that starts
/// there moves, so that neither takes in the text inserted.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_shift_from_an_empty_region_stretches_nothing_that_ends_there() {
    let cases = [
        // Two methods that touch, the region between them.
        ("class A = () (m=(^1)n=(^2))", "(^1)", "n="),
        // Right after the instance side's opener.
        ("class A = () (m = ( ^1 ))", "() (", "m ="),
        (
            indoc! {"
                NewspeakNext
                class A {} {method m {return 1}method n {return 2}}
            "},
            "{return 1}",
            "method n",
        ),
        (
            indoc! {"
                NewspeakNext
                class A {} {method m {return 1}}
            "},
            "{} {",
            "method m",
        ),
    ];
    for (source, before, after) in cases {
        let from = source
            .find(after)
            .expect("the next member stands in the source");
        assert_eq!(
            source[..from]
                .rfind(before)
                .map(|index| index + before.len()),
            Some(from),
            "{source}: the two touch"
        );
        let from = u32::try_from(from).expect("an offset");
        let module = ns_syntax::parse(source).expect("the source parses");
        let mut shifted = module.clone();
        shifted.shift_offsets_from(from, 5);
        let side = &module.root_class.instance_side;
        let shifted_side = &shifted.root_class.instance_side;
        let opener = side.members_delimiters.expect("the side's delimiters").open;
        let shifted_opener = shifted_side
            .members_delimiters
            .expect("the side's delimiters")
            .open;
        if opener.end == from {
            assert_eq!(shifted_opener, opener, "{source}: the opener stretched");
        }
        for (member, moved) in side.members.iter().zip(&shifted_side.members) {
            let span = member_span(member);
            let moved = member_span(moved);
            if span.end <= from {
                assert_eq!(moved, span, "{source}: a member before stretched");
            } else {
                assert_eq!(
                    moved,
                    Span::new(span.start + 5, span.end + 5),
                    "{source}: a member after stayed"
                );
            }
        }
        assert!(
            side.members
                .iter()
                .any(|member| member_span(member).end == from)
                || opener.end == from,
            "{source}: something ends at the region"
        );
        assert_eq!(
            shifted.root_class.span,
            Span::new(module.root_class.span.start, module.root_class.span.end + 5),
            "{source}: the class holding the region grows"
        );
    }
}

/// Texts with comments, as written and with each closer deleted: the
/// editor's module, its comments cleared and attached again over the
/// lexer's tokens, is the module `parse_for_editor` answered; clearing
/// leaves no comment.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn clearing_and_attaching_the_comments_again_gives_parse_for_editor_s_attachment() {
    let mut texts = Vec::new();
    for directory in [
        "goldens/language/syntax",
        "formal-model/fixtures/syntax/modules",
    ] {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the module reads");
            if !source.contains("(*") && !source.contains("///") {
                continue;
            }
            let tokens =
                ns_syntax::lexer::Lexer::new(&source, ns_syntax::lexer::dialect_of(&source))
                    .run()
                    .0;
            for token in tokens.iter().filter(|token| {
                matches!(
                    token.kind,
                    TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
                )
            }) {
                let start = token.span.start as usize;
                let end = token.span.end as usize;
                texts.push(format!("{} {}", &source[..start], &source[end..]));
            }
            texts.push(source);
        }
    }
    let mut compared = 0;
    for text in &texts {
        let editor = ns_syntax::parse_for_editor(text);
        if editor.comments.is_empty() {
            continue;
        }
        let mut module = editor.module.clone();
        module.clear_comments();
        assert!(
            !format!("{module:?}").contains("AttachedComment"),
            "{text}: a comment is left"
        );
        ns_syntax::attach_comments_for_editor(&mut module, &editor.tokens, &editor.comments, text);
        assert!(
            module == editor.module,
            "{text}: attached again unlike parse_for_editor"
        );
        compared += 1;
    }
    println!("{compared} texts");
    assert!(compared > 100, "{compared} texts compared");
}

/// Every condition on a tree `parse` refuses a fixture under -- a
/// reserved word as a name, a radix number, an unknown language id, a
/// module's class with an access modifier -- stands inside one member or
/// outside every member of each side: none spans two, so a region of
/// whole members finds every condition its members break.
// spec: syntax.class-body
// spec: syntax.next.class-body
// spec: syntax.reserved-word
#[test]
fn no_condition_of_a_tree_spans_two_members() {
    let mut conditions = 0;
    for directory in ["formal-model/fixtures/syntax/modules", "goldens"] {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("the module reads");
            let Err(diagnostics) = ns_syntax::parse(&source) else {
                continue;
            };
            let module = ns_syntax::parse_for_editor(&source).module;
            let sides = sides(&module);
            for condition in diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.is_condition())
            {
                for side in &sides {
                    let overlapping: Vec<Span> = side
                        .members
                        .iter()
                        .map(member_span)
                        .filter(|span| {
                            span.start < condition.span.end && condition.span.start < span.end
                        })
                        .collect();
                    assert!(
                        overlapping.len() <= 1,
                        "{}: `{}` spans two members",
                        path.display(),
                        condition.message
                    );
                    if let Some(span) = overlapping.first() {
                        assert!(
                            span.start <= condition.span.start && condition.span.end <= span.end,
                            "{}: `{}` reaches out of its member",
                            path.display(),
                            condition.message
                        );
                    }
                }
                conditions += 1;
            }
        }
    }
    println!("{conditions} conditions");
    assert!(conditions > 0, "no condition met");
}

/// Classes nested to the depth guard's limit and one past it, both
/// dialects: the region of the innermost side, read at its class's depth,
/// is refused exactly where `parse` refuses the module, and read at the
/// module's level it would not be.
// spec: syntax.nesting-limit
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_region_nests_no_deeper_than_its_module_lets_it() {
    for newspeak_next in [false, true] {
        for levels in [127_u32, 128] {
            let (open, close, innermost) = if newspeak_next {
                ("class C {} {\n", "}\n", "class Z {} {}\n")
            } else {
                ("class C = () (\n", ")\n", "class Z = () ()\n")
            };
            let mut source = String::from(if newspeak_next {
                "NewspeakNext\nclass A {} {\n"
            } else {
                "class A = () (\n"
            });
            for _ in 0..levels {
                source.push_str(open);
            }
            source.push_str(innermost);
            for _ in 0..=levels {
                source.push_str(close);
            }
            let refused = ns_syntax::parse(&source).is_err();
            assert_eq!(refused, levels == 128, "{levels} levels");
            let start = source.find("class Z").expect("the innermost class");
            let end = start + innermost.trim_end().len();
            let region = Span::from_offsets(start, end);
            let dialect = ns_syntax::lexer::dialect_of(&source);
            let tokens = ns_syntax::lexer::Lexer::new(&source, dialect).run().0;
            let errors = |depth: u32| {
                ns_syntax::parse_members_for_editor(
                    &source,
                    &tokens,
                    dialect,
                    region,
                    SidePlace::Instance,
                    depth,
                )
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
                .count()
            };
            assert_eq!(
                errors(levels) > 0,
                refused,
                "{levels} levels, NewspeakNext {newspeak_next}"
            );
            assert_eq!(errors(0), 0, "{levels} levels at the module's level");
        }
    }
}
