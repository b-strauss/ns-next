//! The language server's incremental entry (`parse_with_history`): a
//! refused text read from the document's last accepted version, every
//! member the change did not touch kept where it was.

use std::path::{Path, PathBuf};

use indoc::indoc;
use ns_analyzer::incremental::{AcceptedVersion, Answered, parse_with_history};
use ns_syntax::ast::{ClassBody, ClassDeclaration, Member, MessagePattern, SidePlace};
use ns_syntax::{EditorParse, Module, Severity, Span, Token};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every module of `goldens/language/syntax` and of the formal model's
/// syntax fixtures that `parse` accepts, in both dialects.
fn well_formed_modules() -> Vec<(String, String)> {
    let mut modules = Vec::new();
    for directory in [
        "goldens/language/syntax",
        "formal-model/fixtures/syntax/modules",
    ] {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(repository().join(directory))
            .expect("the directory reads")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "ns"))
            .collect();
        paths.sort();
        for path in paths {
            let source = std::fs::read_to_string(&path).expect("the module reads");
            if ns_syntax::parse(&source).is_ok() {
                modules.push((path.display().to_string(), source));
            }
        }
    }
    for (index, source) in BLOCK_COMMENTS_BESIDE_CODE.iter().enumerate() {
        assert!(ns_syntax::parse(source).is_ok(), "the module is accepted");
        modules.push((
            format!("block comments beside code {index}"),
            (*source).to_string(),
        ));
    }
    modules.push((
        "a multi-line string in the middle member".to_string(),
        MULTI_LINE_STRING_IN_THE_MIDDLE.to_string(),
    ));
    modules
}

/// A NewspeakNext module whose middle member holds a multi-line string:
/// typing that member back leaves an opening `"""` which pairs with the
/// next member's and turns the code between them into a string, the lexical change outside the edit that the
/// oracle exempts (`changes_the_tokens_after`).
const MULTI_LINE_STRING_IN_THE_MIDDLE: &str = indoc! {"
    NewspeakNext
    class WithMultiLineString {
    } {
      method a { return 1. }
      method b { return 2. }
      method c {
        return \"\"\"
          one
          two
          \"\"\".
      }
      method d {
    return \"\"\"
      four
      \"\"\".
  }
      method e { return 5. }
    }
"};

/// Modules whose block comments stand beside code, before and after
/// tokens on their lines and against them, in both dialects: their
/// columns and their placement are what a change elsewhere on their lines
/// may move.
const BLOCK_COMMENTS_BESIDE_CODE: [&str; 2] = [
    indoc! {"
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
          class Inner = ( (* inner *) ) (
            e = ( ^'e' (* e *) )
            (* f *) f = ( ^#f )
          )
        ) : (
          (* class side *) g = ( ^7 (* seven *) )
          h = (* h *)( ^8 )
        )
    "},
    indoc! {"
        NewspeakNext
        class BesideNext {
          | (* a slot *) first = 1. second (* after *) = 2. |
        } {
          method a { return 1 + (* one *) 2. }
          (* before b *) method b { return (first)(* touching *) + second. }
          method c: x { (* c *)return x (* end *). }
          method d {
            | t (* t *) |
            t:: 3. (* three *)
            return t (* t *) + (* plus *) 4.
          }
          class Inner { (* inner *) } {
            method e { return 'e' (* e *). }
            (* f *) method f { return #f. }
          }
        } : {
          (* class side *) method g { return 7 (* seven *). }
          method h (* h *){ return 8. }
        }
    "},
];

/// Σ, the tokens a single damage inserts.
const INSERTED: [&str; 11] = [")", "]", "}", "(", "[", "{", ".", "|", ">", "=", "nil"];

fn has_error(parse: &EditorParse) -> bool {
    parse
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

fn lexed(text: &str) -> Vec<Token> {
    let dialect = ns_syntax::lexer::dialect_of(text);
    ns_syntax::lexer::Lexer::new(text, dialect)
        .run_keeping_comments()
        .tokens
}

fn accepted(text: &str) -> AcceptedVersion {
    let (parse, answered) = parse_with_history(None, text);
    assert_eq!(answered, Answered::Accepted, "the text is accepted");
    AcceptedVersion::copied_from(text, &parse)
}

fn member_span(member: &Member) -> Span {
    match member {
        Member::Class(class) => class.span,
        Member::LazySlot(slot) => slot.span,
        Member::Method(method) => method.span,
    }
}

fn member_name(member: &Member) -> String {
    match member {
        Member::Class(class) => class.name.name.clone(),
        Member::LazySlot(slot) => slot.name.name.clone(),
        Member::Method(method) => match &method.pattern {
            MessagePattern::Unary { selector, .. } | MessagePattern::Binary { selector, .. } => {
                selector.name.clone()
            }
            MessagePattern::Keyword { parts, .. } => parts
                .iter()
                .map(|part| format!("{}:", part.keyword.name))
                .collect(),
        },
    }
}

fn sides_of(class: &ClassDeclaration) -> Vec<(SidePlace, &ClassBody)> {
    std::iter::once((SidePlace::Instance, &class.instance_side))
        .chain(
            class
                .class_side
                .as_ref()
                .map(|side| (SidePlace::Class, side)),
        )
        .collect()
}

/// The offset of a side's members' closer, where the text writes one.
fn closer_of(side: &ClassBody, place: SidePlace) -> Option<Span> {
    let delimiters = match place {
        SidePlace::Instance => side.members_delimiters,
        SidePlace::Class => side.delimiters,
    }?;
    delimiters.close
}

fn opener_of(side: &ClassBody, place: SidePlace) -> Option<Span> {
    match place {
        SidePlace::Instance => side.members_delimiters,
        SidePlace::Class => side.delimiters,
    }
    .map(|delimiters| delimiters.open)
}

/// What changed between the kept version and a text, in the kept text's
/// offsets: the bytes from the first that differs to the last, the texts'
/// common prefix and suffix apart, empty where the change only inserts;
/// and by how much what follows them moved. Several damages are one change
/// from the first to the last: a member between them is not held to being
/// kept.
struct Change {
    tokens: Span,
    /// Where the characters after the change start in the kept text, and
    /// how far they moved.
    moved_from: u32,
    delta: i64,
}

fn change_between(old_text: &str, new_text: &str) -> Change {
    let (old_bytes, new_bytes) = (old_text.as_bytes(), new_text.as_bytes());
    let mut common_prefix = 0;
    while common_prefix < old_bytes.len().min(new_bytes.len())
        && old_bytes[common_prefix] == new_bytes[common_prefix]
    {
        common_prefix += 1;
    }
    let mut common_suffix = 0;
    while common_suffix < (old_bytes.len() - common_prefix).min(new_bytes.len() - common_prefix)
        && old_bytes[old_bytes.len() - 1 - common_suffix]
            == new_bytes[new_bytes.len() - 1 - common_suffix]
    {
        common_suffix += 1;
    }
    let offset = |offset: usize| u32::try_from(offset).expect("an offset");
    let length = |text: &str| i64::try_from(text.len()).expect("a length");
    let end = old_bytes.len() - common_suffix;
    let new_end = new_bytes.len() - common_suffix;
    // A token beside the change that touches what stands against it, in
    // either text, may be read otherwise -- `::`, `||` -- and is changed
    // with it.
    let touching = |bytes: &[u8], offset: usize| {
        offset > 0
            && offset < bytes.len()
            && !bytes[offset - 1].is_ascii_whitespace()
            && !bytes[offset].is_ascii_whitespace()
    };
    let start = if touching(old_bytes, common_prefix) || touching(new_bytes, common_prefix) {
        common_prefix - 1
    } else {
        common_prefix
    };
    let touched_end = if touching(old_bytes, end) || touching(new_bytes, new_end) {
        end + 1
    } else {
        end
    };
    Change {
        tokens: Span::new(offset(start), offset(touched_end)),
        moved_from: offset(end),
        delta: length(new_text) - length(old_text),
    }
}

/// Whether the extent `[start, end)` overlaps the changed tokens: holds
/// one of them, or holds tokens on both sides of an insertion.
fn overlaps(start: u32, end: u32, changed: Span) -> bool {
    if changed.start == changed.end {
        start < changed.start && changed.start < end
    } else {
        changed.start < end && start < changed.end
    }
}

/// Whether the changed tokens lie inside the members' group of one of
/// `class`'s sides, touching neither delimiter.
fn inside_a_side(class: &ClassDeclaration, changed: Span) -> bool {
    sides_of(class).into_iter().any(|(place, side)| {
        let (Some(open), Some(close)) = (opener_of(side, place), closer_of(side, place)) else {
            return false;
        };
        if changed.start == changed.end {
            changed.start > open.start && changed.start <= close.start
        } else {
            changed.start >= open.end && changed.end <= close.start
        }
    })
}

/// A member of the kept version the incremental answer must keep, with
/// where it stands: the classes down to its side, each its side and name,
/// and its index in its side, counted from the side's first member where
/// it stands before the change and from its last where after.
struct KeptMember {
    path: Vec<(SidePlace, String)>,
    place: SidePlace,
    old: Member,
    shifted: Member,
    index: KeptIndex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeptIndex {
    FromFirst(usize),
    FromLast(usize),
}

/// Every member of the kept version, at any depth, that the change does
/// not overlap -- each member's extent reaching to the next member's start
/// or its side's closer, so that a lazy slot's `.` is its own -- and whose
/// every enclosing class the change overlaps holds the change inside one
/// of its sides' members.
fn kept_members(old: &Module, shifted: &Module, change: &Change) -> Vec<KeptMember> {
    let mut kept = Vec::new();
    let mut pending = vec![(&old.root_class, &shifted.root_class, Vec::new())];
    while let Some((old_class, shifted_class, path)) = pending.pop() {
        for ((place, old_side), (_, shifted_side)) in
            sides_of(old_class).into_iter().zip(sides_of(shifted_class))
        {
            let closer = closer_of(old_side, place).map_or(u32::MAX, |closer| closer.start);
            for (index, (old_member, shifted_member)) in old_side
                .members
                .iter()
                .zip(&shifted_side.members)
                .enumerate()
            {
                let start = member_span(old_member).start;
                let end = old_side
                    .members
                    .get(index + 1)
                    .map_or(closer, |next| member_span(next).start);
                if !overlaps(start, end, change.tokens) {
                    let index = if end <= change.tokens.start {
                        KeptIndex::FromFirst(index)
                    } else {
                        KeptIndex::FromLast(old_side.members.len() - index)
                    };
                    kept.push(KeptMember {
                        path: path.clone(),
                        place,
                        old: old_member.clone(),
                        shifted: shifted_member.clone(),
                        index,
                    });
                } else if let (Member::Class(old_nested), Member::Class(shifted_nested)) =
                    (old_member, shifted_member)
                    && inside_a_side(old_nested, change.tokens)
                {
                    let mut nested_path = path.clone();
                    nested_path.push((place, old_nested.name.name.clone()));
                    pending.push((old_nested, shifted_nested, nested_path));
                }
            }
        }
    }
    kept
}

/// The members of each side `path` and `place` lead to in `module`, of
/// every class the path's names name.
fn sides_at<'module>(
    module: &'module Module,
    path: &[(SidePlace, String)],
    place: SidePlace,
) -> Vec<&'module [Member]> {
    let mut classes = vec![&module.root_class];
    for (step_place, name) in path {
        classes = classes
            .into_iter()
            .flat_map(|class| sides_of(class))
            .filter(|(side_place, _)| side_place == step_place)
            .flat_map(|(_, side)| side.members.iter())
            .filter_map(|member| match member {
                Member::Class(nested) if nested.name.name == *name => Some(&**nested),
                _ => None,
            })
            .collect();
    }
    classes
        .into_iter()
        .flat_map(|class| sides_of(class))
        .filter(|(side_place, _)| *side_place == place)
        .map(|(_, side)| &side.members[..])
        .collect()
}

/// Promise 2 over the whole answer: in every side, at every depth, the
/// members' spans stand in source order without overlapping, inside the
/// side's members' delimiters where it has them, and every declaration's
/// name spells itself in `text`.
fn assert_spans_ordered_and_names_spell(label: &str, module: &Module, text: &str) {
    let spells = |name: &str, span: Span, what: &str| {
        if span.start < span.end {
            assert!(
                span.text(text).starts_with(name),
                "{label}: the {what} {name:?} spells {:?}",
                span.text(text)
            );
        }
    };
    let mut pending = vec![&module.root_class];
    while let Some(class) = pending.pop() {
        spells(&class.name.name, class.name.span, "class");
        for (place, side) in sides_of(class) {
            let mut previous_end = opener_of(side, place).map_or(0, |open| open.end);
            for member in &side.members {
                let span = member_span(member);
                assert!(
                    previous_end <= span.start && span.start <= span.end,
                    "{label}: {} at {span:?} after {previous_end}",
                    member_name(member)
                );
                previous_end = span.end;
                match member {
                    Member::Class(nested) => pending.push(nested),
                    Member::LazySlot(slot) => spells(&slot.name.name, slot.name.span, "slot"),
                    Member::Method(method) => match &method.pattern {
                        MessagePattern::Unary { selector, .. }
                        | MessagePattern::Binary { selector, .. } => {
                            spells(&selector.name, selector.span, "selector");
                        }
                        MessagePattern::Keyword { parts, .. } => {
                            for part in parts {
                                spells(&part.keyword.name, part.keyword.span, "keyword");
                            }
                        }
                    },
                }
            }
            if let Some(close) = closer_of(side, place) {
                assert!(
                    previous_end <= close.start,
                    "{label}: the members end at {previous_end}, past the closer at {close:?}"
                );
            }
        }
    }
}

/// What the edit scripts saw.
#[derive(Default)]
struct Tally {
    accepted: usize,
    from_last_accepted: usize,
    pure: usize,
    kept_members: usize,
    /// Steps read from the kept version whose edit changed the tokens
    /// after it, so that the members after the edit were not demanded.
    lexically_non_local: usize,
}

/// The module of `kept`, its comments removed.
fn kept_module(kept: &AcceptedVersion) -> Module {
    let mut module = kept.module().expect("the module is given back").clone();
    module.clear_comments();
    module
}

/// Whether the edit changes the tokens outside the edited range: the
/// tokens of the kept text that start at or after the end of the changed
/// bytes are not, in the same order, the tokens of the new text from the
/// same place, each of the same kind and the same length, moved by the
/// change. A text edit is usually lexically local; it is not where it
/// opens or closes a construct that swallows what follows -- a NewspeakNext
/// `\"\"\"` lexes the rest of the text as one string. The later members
/// are then gone from the new text's tokens and no parser can keep them, so
/// the oracle demands them only where the tokens after the edit are
/// unchanged. Every other check of a step is held regardless.
fn changes_the_tokens_after(old_text: &str, new_text: &str, change: &Change) -> bool {
    let after = |text: &str, from: i64| {
        lexed(text)
            .into_iter()
            .filter(|token| i64::from(token.span.start) >= from)
            .collect::<Vec<_>>()
    };
    let from = i64::from(change.tokens.end);
    let old_tokens = after(old_text, from);
    let new_tokens = after(new_text, from + change.delta);
    old_tokens.len() != new_tokens.len()
        || old_tokens.iter().zip(&new_tokens).any(|(old, new)| {
            old.kind != new.kind
                || i64::from(new.span.start) - i64::from(old.span.start) != change.delta
                || new.span.end - new.span.start != old.span.end - old.span.start
        })
}

/// One step of a script: `text` answered from `kept`, held to decision 16,
/// to the pure entry where it falls back and to every member outside the
/// change where it reads from the kept version, which holds `parse`'s
/// module of its text again once the answer's module is given back.
fn check_step(label: &str, kept: &mut AcceptedVersion, text: &str, tally: &mut Tally) -> Answered {
    let old_module = kept_module(kept);
    let (parse, answered) = parse_with_history(Some(kept), text);
    match answered {
        Answered::Accepted => {
            tally.accepted += 1;
            let module = ns_syntax::parse(text).unwrap_or_else(|_| panic!("{label}: accepted"));
            assert!(parse.module == module, "{label}: parse's module");
            assert!(!has_error(&parse), "{label}: an accepted text has no error");
        }
        Answered::Pure => {
            tally.pure += 1;
            assert!(has_error(&parse), "{label}: a refused text has an error");
            assert!(
                parse.module == ns_syntax::parse_for_editor(text).module,
                "{label}: the fallback is the pure entry's"
            );
        }
        Answered::FromLastAccepted => {
            tally.from_last_accepted += 1;
            assert!(ns_syntax::parse(text).is_err(), "{label}: refused");
            assert!(has_error(&parse), "{label}: a refused text has an error");
            let change = change_between(kept.text(), text);
            let mut shifted = old_module.clone();
            shifted.shift_offsets_from(change.moved_from, change.delta);
            let mut answer = parse.module.clone();
            answer.clear_comments();
            assert_spans_ordered_and_names_spell(label, &parse.module, text);
            // The comments are attached as the whole module's walk would.
            let mut whole = answer.clone();
            ns_syntax::attach_comments_for_editor(&mut whole, &parse.tokens, &parse.comments, text);
            assert!(
                whole == parse.module,
                "{label}: the comments are attached as over the whole module\n{text}"
            );
            // Member-keeping on damaged text is best effort: a step whose
            // edit changes the lexing of the rest keeps no member demanded.
            let members = if changes_the_tokens_after(kept.text(), text, &change) {
                tally.lexically_non_local += 1;
                Vec::new()
            } else {
                kept_members(&old_module, &shifted, &change)
            };
            for member in members {
                let old_span = member_span(&member.old);
                let new_span = member_span(&member.shifted);
                assert_eq!(
                    new_span.text(text),
                    old_span.text(kept.text()),
                    "{label}: {} keeps its text",
                    member_name(&member.old)
                );
                assert!(
                    sides_at(&answer, &member.path, member.place)
                        .into_iter()
                        .any(|members| {
                            let found = match member.index {
                                KeptIndex::FromFirst(index) => members.get(index),
                                KeptIndex::FromLast(count) => members
                                    .len()
                                    .checked_sub(count)
                                    .and_then(|index| members.get(index)),
                            };
                            found == Some(&member.shifted)
                        }),
                    "{label}: {} at {:?} {:?} {:?} is kept\n{text}",
                    member_name(&member.old),
                    member.path,
                    member.place,
                    member.index
                );
                tally.kept_members += 1;
            }
            kept.give_back(parse.module);
            assert!(
                kept.module()
                    == Some(&ns_syntax::parse(kept.text()).expect("the kept text is accepted")),
                "{label}: the module given back is parse's of the kept text again\n{text}"
            );
        }
    }
    answered
}

/// Carries the history through `texts` one step after another, as the
/// language server does: an accepted step is the version kept from then
/// on.
fn run_script(label: &str, source: &str, texts: &[String], tally: &mut Tally) {
    let mut kept = accepted(source);
    for (step, text) in texts.iter().enumerate() {
        let step_label = format!("{label}, step {step}");
        if check_step(&step_label, &mut kept, text, tally) == Answered::Accepted {
            kept = accepted(text);
        }
    }
}

/// The extents of the members of the module's class's sides: each from
/// its start to the next member's or its side's closer.
fn top_level_extents(module: &Module) -> Vec<(u32, u32)> {
    let mut extents = Vec::new();
    for (place, side) in sides_of(&module.root_class) {
        let closer = closer_of(side, place).map_or(u32::MAX, |closer| closer.start);
        for (index, member) in side.members.iter().enumerate() {
            let end = side
                .members
                .get(index + 1)
                .map_or(closer, |next| member_span(next).start);
            extents.push((member_span(member).start, end));
        }
    }
    extents
}

/// Each single deletion and Σ insertion inside a member of `source`, every
/// fifth.
fn single_damages_inside_members(source: &str) -> Vec<String> {
    let module = ns_syntax::parse(source).expect("well formed");
    let extents = top_level_extents(&module);
    let tokens = lexed(source);
    let real = &tokens[..tokens.len() - 1];
    let inside = |offset: u32, strictly: bool| {
        extents.iter().any(|&(start, end)| {
            (if strictly {
                start < offset
            } else {
                start <= offset
            }) && offset < end
        })
    };
    let mut damages = Vec::new();
    let mut counter = 0usize;
    for token in real {
        let start = token.span.start as usize;
        let mut texts = Vec::new();
        if inside(token.span.start, true) {
            for inserted in INSERTED {
                texts.push(format!(
                    "{} {inserted} {}",
                    &source[..start],
                    &source[start..]
                ));
            }
        }
        if inside(token.span.start, false) {
            texts.push(format!(
                "{} {}",
                &source[..start],
                &source[token.span.end as usize..]
            ));
        }
        for text in texts {
            if counter.is_multiple_of(5) {
                damages.push(text);
            }
            counter += 1;
        }
    }
    damages
}

/// The member of the module's class's instance side in the middle of its
/// members, the one the typing scripts remove and type back.
fn middle_member(module: &Module) -> Option<Span> {
    let members = &module.root_class.instance_side.members;
    members.get(members.len() / 2).map(member_span)
}

/// The middle member removed, then typed back character by character.
fn typed_back(source: &str) -> Vec<String> {
    let module = ns_syntax::parse(source).expect("well formed");
    let Some(span) = middle_member(&module) else {
        return Vec::new();
    };
    let (start, end) = (span.start as usize, span.end as usize);
    let member = &source[start..end];
    let mut texts = vec![format!("{}{}", &source[..start], &source[end..])];
    for (length, _) in member.char_indices().skip(1) {
        texts.push(format!(
            "{}{}{}",
            &source[..start],
            &member[..length],
            &source[end..]
        ));
    }
    texts.push(source.to_string());
    texts
}

/// The middle member deleted character by character from its end.
fn deleted_from_its_end(source: &str) -> Vec<String> {
    let module = ns_syntax::parse(source).expect("well formed");
    let Some(span) = middle_member(&module) else {
        return Vec::new();
    };
    let (start, end) = (span.start as usize, span.end as usize);
    let member = &source[start..end];
    member
        .char_indices()
        .rev()
        .map(|(length, _)| {
            format!(
                "{}{}{}",
                &source[..start],
                &member[..length],
                &source[end..]
            )
        })
        .collect()
}

/// SplitMix64, the seeded generator the several damages are drawn by.
fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

fn below(state: &mut u64, bound: usize) -> usize {
    usize::try_from(split_mix(state) % u64::try_from(bound).expect("a bound")).expect("an index")
}

/// What a damage at a member boundary inserts: a member, a member left
/// open, a class head, comments and line breaks.
const AT_BOUNDARIES: [&str; 8] = [
    "extra = ( ^0 )\n",
    "open = ( ^0\n",
    "class Foo = (\n",
    "/// A comment.\n",
    "(* a block *) ",
    "\n\n",
    ") ",
    "|",
];

/// Texts of `source` with two or three damages each, drawn from a seed of
/// the module's own: a token deleted, a Σ token inserted inside a member,
/// or a member, a class head, a comment or a line break inserted where a
/// member starts or before a side's closer, so that a change reads several
/// regions, gaps among them.
fn several_damages(source: &str, seed: u64) -> Vec<String> {
    let module = ns_syntax::parse(source).expect("well formed");
    let extents = top_level_extents(&module);
    if extents.is_empty() {
        return Vec::new();
    }
    let tokens = lexed(source);
    let inside: Vec<&Token> = tokens[..tokens.len() - 1]
        .iter()
        .filter(|token| {
            extents
                .iter()
                .any(|&(start, end)| start < token.span.start && token.span.start < end)
        })
        .collect();
    let mut boundaries: Vec<u32> = extents.iter().map(|&(start, _)| start).collect();
    boundaries.extend(
        extents
            .iter()
            .map(|&(_, end)| end)
            .filter(|end| *end != u32::MAX),
    );
    boundaries.sort_unstable();
    boundaries.dedup();
    let mut state = seed;
    let mut texts = Vec::new();
    for _ in 0..24 {
        // Each damage as (start, end, inserted), applied from the last so
        // that the offsets before it hold.
        let mut damages: Vec<(usize, usize, &str)> = Vec::new();
        for _ in 0..2 + below(&mut state, 2) {
            let damage = match below(&mut state, 3) {
                0 if !inside.is_empty() => {
                    let token = inside[below(&mut state, inside.len())];
                    (token.span.start as usize, token.span.end as usize, "")
                }
                1 if !inside.is_empty() => {
                    let token = inside[below(&mut state, inside.len())];
                    let start = token.span.start as usize;
                    (start, start, INSERTED[below(&mut state, INSERTED.len())])
                }
                _ => {
                    let boundary = boundaries[below(&mut state, boundaries.len())] as usize;
                    (
                        boundary,
                        boundary,
                        AT_BOUNDARIES[below(&mut state, AT_BOUNDARIES.len())],
                    )
                }
            };
            damages.push(damage);
        }
        damages.sort_by_key(|&(start, end, _)| (start, end));
        damages.dedup_by(|second, first| second.0 < first.1 || second.0 == first.0);
        let mut text = source.to_string();
        for &(start, end, inserted) in damages.iter().rev() {
            let padded = if inserted.is_empty() || inserted.ends_with('\n') {
                inserted.to_string()
            } else {
                format!(" {inserted} ")
            };
            text.replace_range(start..end, &padded);
        }
        texts.push(text);
    }
    texts
}

/// Every edit script over every well-formed module: single damages each
/// from the module, several damages each from the module, and the typing
/// scripts with the history carried.
/// Comments a damage writes against a token, with nothing between.
const TOUCHING_COMMENTS: [&str; 4] = ["(* c *)", "(*c*)", "(* (* nested *) *)", "/// d\n"];

/// Texts with one to three damages each drawn from `seed`, none padded with
/// spaces: a comment written against a token's start or end, a token
/// deleted or inserted against its neighbours, and whitespace alone
/// changed on a line that holds a comment -- before the comment, or the
/// line indented again -- each text with a token deleted inside a member
/// besides, so that most are refused and read from the history.
fn unpadded_damages(source: &str, seed: u64) -> Vec<String> {
    let module = ns_syntax::parse(source).expect("well formed");
    let extents = top_level_extents(&module);
    if extents.is_empty() {
        return Vec::new();
    }
    let dialect = ns_syntax::lexer::dialect_of(source);
    let lexed = ns_syntax::lexer::Lexer::new(source, dialect).run_keeping_comments();
    let tokens = &lexed.tokens[..lexed.tokens.len() - 1];
    let inside: Vec<&Token> = tokens
        .iter()
        .filter(|token| {
            extents
                .iter()
                .any(|&(start, end)| start < token.span.start && token.span.start < end)
        })
        .collect();
    if inside.is_empty() {
        return Vec::new();
    }
    let line_start = |offset: usize| {
        source[..offset]
            .rfind(['\n', '\r'])
            .map_or(0, |index| index + 1)
    };
    let mut state = seed ^ 0x0A0B_0C0D;
    let mut texts = Vec::new();
    for _ in 0..48 {
        let mut damages: Vec<(usize, usize, String)> = Vec::new();
        let deleted = inside[below(&mut state, inside.len())];
        damages.push((
            deleted.span.start as usize,
            deleted.span.end as usize,
            String::new(),
        ));
        for _ in 0..1 + below(&mut state, 2) {
            let damage = match below(&mut state, 4) {
                0 => {
                    let token = tokens[below(&mut state, tokens.len())];
                    let comment = TOUCHING_COMMENTS[below(&mut state, TOUCHING_COMMENTS.len())];
                    let offset = if below(&mut state, 2) == 0 {
                        token.span.start
                    } else {
                        token.span.end
                    } as usize;
                    (offset, offset, comment.to_string())
                }
                1 => {
                    let token = inside[below(&mut state, inside.len())];
                    let offset = if below(&mut state, 2) == 0 {
                        token.span.start
                    } else {
                        token.span.end
                    } as usize;
                    (
                        offset,
                        offset,
                        INSERTED[below(&mut state, INSERTED.len())].to_string(),
                    )
                }
                _ if !lexed.comments.is_empty() => {
                    let comment = lexed.comments[below(&mut state, lexed.comments.len())];
                    let start = comment.span.start as usize;
                    let line = line_start(start);
                    // A gap on the comment's line before it, or the line's
                    // indentation: one or two spaces more, or one less.
                    let gaps: Vec<usize> = std::iter::once(line)
                        .chain(
                            tokens
                                .iter()
                                .map(|token| token.span.end as usize)
                                .filter(|end| (line..start).contains(end)),
                        )
                        .collect();
                    let offset = gaps[below(&mut state, gaps.len())];
                    if source[offset..].starts_with(' ') && below(&mut state, 2) == 0 {
                        (offset, offset + 1, String::new())
                    } else {
                        (offset, offset, " ".repeat(1 + below(&mut state, 2)))
                    }
                }
                _ => {
                    let token = inside[below(&mut state, inside.len())];
                    (
                        token.span.start as usize,
                        token.span.end as usize,
                        String::new(),
                    )
                }
            };
            damages.push(damage);
        }
        damages.sort_by_key(|(start, end, _)| (*start, *end));
        damages.dedup_by(|second, first| second.0 < first.1 || second.0 == first.0);
        let mut text = source.to_string();
        for (start, end, inserted) in damages.iter().rev() {
            text.replace_range(*start..*end, inserted);
        }
        texts.push(text);
    }
    texts
}

fn every_script(mut step: impl FnMut(&str, &str, &[String])) {
    for (module_index, (label, source)) in well_formed_modules().into_iter().enumerate() {
        let seed = 0x5EED_17E8_u64 ^ u64::try_from(module_index).expect("an index");
        for (index, text) in unpadded_damages(&source, seed).into_iter().enumerate() {
            step(
                &format!("{label}, unpadded damages {index}"),
                &source,
                std::slice::from_ref(&text),
            );
        }
        for (index, text) in several_damages(&source, seed).into_iter().enumerate() {
            step(
                &format!("{label}, several damages {index}"),
                &source,
                std::slice::from_ref(&text),
            );
        }
        for (index, text) in single_damages_inside_members(&source)
            .into_iter()
            .enumerate()
        {
            step(
                &format!("{label}, damage {index}"),
                &source,
                std::slice::from_ref(&text),
            );
        }
        step(
            &format!("{label}, typed back"),
            &source,
            &typed_back(&source),
        );
        step(
            &format!("{label}, deleted from its end"),
            &source,
            &deleted_from_its_end(&source),
        );
    }
}

/// A text `parse` accepts answers `parse`'s module, no error, and becomes
/// the version kept.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn an_accepted_text_answers_parse_s_module_and_becomes_the_version_kept() {
    let before = indoc! {"
        class Module = () (
          first = ( ^1 )
        ) : ()
    "};
    let after = indoc! {"
        class Module = () (
          first = ( ^1 )
          second = ( ^2 )
        ) : ()
    "};
    let mut kept = accepted(before);
    let (parse, answered) = parse_with_history(Some(&mut kept), after);
    assert_eq!(answered, Answered::Accepted);
    assert!(!has_error(&parse));
    assert!(parse.module == ns_syntax::parse(after).expect("accepted"));
    let next = AcceptedVersion::copied_from(after, &parse);
    assert_eq!(next.text(), after);
    assert!(next.module() == Some(&parse.module));
}

/// Over every well-formed module of both dialects: each single damage
/// inside a member, a member removed and typed back, and a member deleted
/// from its end, the history carried step by step, and texts with two or
/// three damages each, members, class heads, comments and line breaks
/// among them inserted at member boundaries. An accepted step answers
/// `parse`'s module; a refused one an error, and where it is read from the
/// kept version, every member the change does not overlap at its index,
/// equal to the kept member moved by the change, with its text, the spans
/// of the whole answer in order and its names spelling themselves, its
/// comments attached as the whole module's walk attaches them, and the
/// module given back `parse`'s of the kept text.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn edit_scripts_keep_every_member_the_edit_does_not_touch() {
    let mut tally = Tally::default();
    every_script(|label, source, texts| run_script(label, source, texts, &mut tally));
    println!(
        "{} accepted, {} from the last accepted version ({} exempted as lexically non-local), {} pure, {} members kept",
        tally.accepted,
        tally.from_last_accepted,
        tally.lexically_non_local,
        tally.pure,
        tally.kept_members
    );
    // The small modules' members often hold most of their tokens, which
    // the pure entry reads (`REGION_SHARE_PERCENT`): about half the refused
    // steps are read from the kept version.
    assert!(
        tally.from_last_accepted > 20_000,
        "{} refused steps read from the kept version",
        tally.from_last_accepted
    );
    assert!(
        tally.kept_members > 10_000,
        "{} members",
        tally.kept_members
    );
}

/// Without a history, every refused text of the scripts answers what the
/// pure entry answers.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn without_history_the_answer_is_the_pure_entry_s() {
    let mut refused = 0;
    every_script(|label, _, texts| {
        for text in texts {
            if ns_syntax::parse(text).is_ok() {
                continue;
            }
            let (parse, answered) = parse_with_history(None, text);
            assert_eq!(answered, Answered::Pure, "{label}");
            assert!(
                parse.module == ns_syntax::parse_for_editor(text).module,
                "{label}: the pure entry's module"
            );
            refused += 1;
        }
    });
    assert!(refused > 1_000, "{refused} refused texts");
}

/// The names of the members of the module's class's instance side, and
/// of a nested class's there, by class.
fn instance_members(module: &Module) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    let mut pending = vec![&module.root_class];
    while let Some(class) = pending.pop() {
        found.push((
            class.name.name.clone(),
            class
                .instance_side
                .members
                .iter()
                .map(member_name)
                .collect(),
        ));
        for member in &class.instance_side.members {
            if let Member::Class(nested) = member {
                pending.push(nested);
            }
        }
    }
    found
}

/// A class's head typed between two methods of a valid module: from the
/// history, the methods after it stay the module class's. In Newspeak3,
/// where a method whose body holds no return or `.` is no certain head,
/// the pure entry gives them to the new class.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_class_typed_between_members_keeps_the_members_after_it_in_their_class() {
    let newspeak3 = indoc! {"
        class Module = () (
          first = ( 1 )
          second = ( 2 )
          third = ( 3 )
        ) : ()
    "};
    let newspeak_next = indoc! {"
        NewspeakNext
        class Module {} {
          method first { return 1. }
          method second { return 2. }
          method third { return 3. }
        }
    "};
    for (source, typed) in [(newspeak3, "class Foo = ("), (newspeak_next, "class Foo {")] {
        let mut kept = accepted(source);
        let second = source.find("second").expect("the second method");
        let line = source[..second].rfind('\n').expect("a line before") + 1;
        let text = format!("{}  {typed}\n{}", &source[..line], &source[line..]);
        let (parse, answered) = parse_with_history(Some(&mut kept), &text);
        assert_eq!(answered, Answered::FromLastAccepted, "{text}");
        assert!(has_error(&parse));
        let members = instance_members(&parse.module);
        assert_eq!(
            members[0],
            (
                "Module".to_string(),
                ["first", "Foo", "second", "third"]
                    .map(str::to_string)
                    .to_vec()
            ),
            "{text}"
        );
        if source == newspeak3 {
            let pure = instance_members(&ns_syntax::parse_for_editor(&text).module);
            assert!(
                !pure[0].1.contains(&"second".to_string()),
                "the pure entry gives the methods after it to Foo: {text}"
            );
        }
    }
}

fn falls_back(source: &str, text: &str) {
    let mut kept = accepted(source);
    let (parse, answered) = parse_with_history(Some(&mut kept), text);
    assert_eq!(answered, Answered::Pure, "{text}");
    assert!(has_error(&parse), "{text}");
    assert!(
        parse.module == ns_syntax::parse_for_editor(text).module,
        "{text}"
    );
}

const VALID: &str = indoc! {"
    class Module = ( | slot = 1. | ) (
      first = ( ^1 )
      class Nested = () (
        inner = ( ^2 )
      ) : ()
      last = ( ^3 )
    ) : (
      make = ( ^self new )
    )
"};

/// A change to the module class's head or header, to a side's delimiter
/// or to a nested class's opener, whose closer then closes a group opened
/// before the region, is read by the pure entry.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_change_to_a_header_or_a_delimiter_falls_back() {
    let changes = [
        // The head: the `=` deleted.
        VALID.replacen("Module =", "Module", 1),
        // The header: the slot's `.` deleted, a `)` added.
        VALID.replacen("slot = 1.", "slot = 1", 1),
        VALID.replacen("| slot = 1. |", "| slot = 1. ) |", 1),
        // The instance side's closer deleted.
        VALID.replacen(") : (\n  make", " : (\n  make", 1),
        // The class side's opener deleted.
        VALID.replacen(": (\n  make", ":\n  make", 1),
        // The class side's `:` deleted.
        VALID.replacen(") : (\n  make", ") (\n  make", 1),
        // A nested class's opener deleted.
        VALID.replacen("Nested = () (", "Nested = () ", 1),
    ];
    for text in changes {
        assert_ne!(text, VALID);
        falls_back(VALID, &text);
    }
}

/// An edit that opens a string or a comment changes every token after
/// it, its region runs past the side's closer, and the pure entry reads
/// the text.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn an_edit_that_changes_the_lexing_of_the_rest_falls_back() {
    let newspeak_next = indoc! {"
        NewspeakNext
        class Module {} {
          method first { return 'one'. }
          method second { return 2. }
        }
    "};
    let changes = [
        (VALID, VALID.replacen("^1", "^'1", 1)),
        (VALID, VALID.replacen("^1", "^1 (*", 1)),
        (
            newspeak_next,
            newspeak_next.replacen("return 2.", "return '\\(2.", 1),
        ),
    ];
    for (source, text) in changes {
        falls_back(source, &text);
    }
}

/// Two edits in different members delivered as one change: each read on
/// its own, every member outside them kept, the one between them among
/// them.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn two_edits_in_one_change_keep_every_member_outside_them() {
    let source = indoc! {"
        class Module = () (
          first = ( ^1 )
          second = ( ^2 )
          third = ( ^3 )
          fourth = ( ^4 )
          fifth = ( ^5 )
        ) : ()
    "};
    let text = source
        .replacen("second = ( ^2 )", "second = ( ^2 +", 1)
        .replacen("fourth = ( ^4 )", "fourth = ( ^ )", 1);
    let mut kept = accepted(source);
    let old = kept_module(&kept);
    let (parse, answered) = parse_with_history(Some(&mut kept), &text);
    assert_eq!(answered, Answered::FromLastAccepted);
    assert!(has_error(&parse));
    let names: Vec<String> = parse
        .module
        .root_class
        .instance_side
        .members
        .iter()
        .map(member_name)
        .collect();
    assert_eq!(names, ["first", "second", "third", "fourth", "fifth"]);
    let mut answer = parse.module.clone();
    answer.clear_comments();
    let second_delta =
        i64::try_from("+".len()).expect("small") - i64::try_from(")".len()).expect("small");
    let fourth_delta = -i64::try_from("4".len()).expect("small");
    let member_at =
        |module: &Module, index: usize| module.root_class.instance_side.members[index].clone();
    // First is before both edits; third between them; fifth after both.
    assert!(member_at(&answer, 0) == member_at(&old, 0));
    let mut moved = old.clone();
    moved.shift_offsets_from(
        u32::try_from(source.find("  third").expect("third")).expect("an offset"),
        second_delta,
    );
    assert!(member_at(&answer, 2) == member_at(&moved, 2));
    moved.shift_offsets_from(
        u32::try_from(
            i64::try_from(source.find("  fifth").expect("fifth")).expect("an offset")
                + second_delta,
        )
        .expect("an offset"),
        fourth_delta,
    );
    assert!(member_at(&answer, 4) == member_at(&moved, 4));
}

/// A change of the language id -- into another dialect, or the id written
/// where the module had none -- is read by the pure entry.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_change_of_language_id_falls_back() {
    let source = indoc! {"
        class Module = () (
          first = ( ^1 )
          second = ( ^2 )
        ) : ()
    "};
    let damaged = source.replacen("( ^2 )", "( ^2", 1);
    falls_back(source, &format!("NewspeakNext\n{damaged}"));
    falls_back(source, &format!("Newspeak3\n{damaged}"));
}

/// An edit in the instance side and one in the class side's first method,
/// in one change: the class side starts where the pure entry starts it, at
/// the token after its opener, though the text before it moved, and the
/// module given back is `parse`'s of the kept text, its every position
/// where it was.
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn a_change_at_a_class_side_s_first_member_starts_the_side_at_its_read() {
    let source = indoc! {"
        class Module = () (
          first = ( ^1 )
        ) : (
          second = ( ^2 )
          third = ( ^3 )
        )
    "};
    let text = source
        .replacen("first = ( ^1 )", "first = ( ^1 + )", 1)
        .replacen("second = ( ^2 )", "second = ( ^ )", 1);
    let mut kept = accepted(source);
    let (parse, answered) = parse_with_history(Some(&mut kept), &text);
    assert_eq!(answered, Answered::FromLastAccepted);
    assert!(has_error(&parse));
    let pure = ns_syntax::parse_for_editor(&text);
    let class_side = |module: &Module| {
        module
            .root_class
            .class_side
            .as_ref()
            .expect("a class side")
            .span
    };
    assert_eq!(class_side(&parse.module), class_side(&pure.module));
    assert_spans_ordered_and_names_spell("two sides", &parse.module, &text);
    kept.give_back(parse.module);
    assert!(kept.module() == Some(&ns_syntax::parse(source).expect("accepted")));
}
