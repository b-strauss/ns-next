//! The language server's incremental entry: a document read from the last
//! version of it that `parse` accepted, so that an edit leaves every member
//! it did not touch where it was (`docs/design/editor-support.md`,
//! "Incremental recovery").
//!
//! A text `parse` accepts is answered as `parse_for_editor` answers it and
//! becomes the version kept. A refused one is compared with the version
//! kept token by token; each change is widened to the members of the
//! innermost side that holds it, or to the gap between two of them; only
//! those regions are read again, with `parse_members_for_editor`, and every
//! other member of the version kept is moved to where the new text puts
//! it, keeping its comments; only the comments the regions hold are placed.
//! Where the change does not stand inside a side, reaches outside its
//! region or makes the regions most of the module, the answer is the pure
//! entry's, `parse_for_editor`.
//!
//! The answer's module is the kept version's own, lent and changed in
//! place rather than copied -- a copy of a large module costs about as much
//! as reading it -- and given back after its use, which undoes the change
//! (`AcceptedVersion::give_back`). Moving it, attaching its comments and
//! giving it back each cost what the regions hold and what stands after
//! the first change, never the members before it.

use std::ops::Range;

use ns_syntax::ast::{AttachedComment, ClassBody, ClassDeclaration, Member, SidePlace};
use ns_syntax::lexer::Lexed;
use ns_syntax::{EditorParse, MembersParse, Module, Severity, Span, Token, TokenKind};

/// The last version of a document `parse` accepted: its text, the lexer's
/// tokens of it and `parse`'s module, which an answer read from the version
/// borrows until it is given back.
#[derive(Clone)]
pub struct AcceptedVersion {
    text: String,
    tokens: Vec<Token>,
    /// `parse`'s module, its comments attached; `None` while an answer
    /// borrows it.
    module: Option<Module>,
    /// What undoes the change the borrowed module carries.
    loan: Option<Loan>,
}

/// What an answer read from a kept version changed in its module, to be
/// undone when it is given back: each region's old members, which the
/// region's read replaced, and how many members the read put in their
/// place; the shifts that move the rest back; and what the shifts do not
/// undo -- the comment lists of the members beside a region and of a
/// region's side, a class side's start and the module's end -- as they
/// were.
#[derive(Clone)]
struct Loan {
    regions: Vec<Region>,
    replaced: Vec<Vec<Member>>,
    read_counts: Vec<usize>,
    shifts_back: Shifts,
    restores: Vec<Restore>,
    span_end: u32,
}

/// A part of the old module the answer changed otherwise than by moving
/// it, as it was, named in the old module's member indices.
#[derive(Clone)]
enum Restore {
    MemberComments {
        side: SideName,
        index: usize,
        comments: Vec<AttachedComment>,
    },
    SideComments {
        side: SideName,
        comments: Vec<AttachedComment>,
    },
    SideStart {
        side: SideName,
        start: u32,
    },
}

/// A side of the module: the path from the module's class down to its
/// class, each step the side and the index of the member that is the next
/// class, and its place.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SideName {
    path: Vec<(SidePlace, usize)>,
    place: SidePlace,
}

impl AcceptedVersion {
    /// The version of `text`, the lexer's `tokens` of it and `parse`'s
    /// `module`, its comments attached.
    pub fn new(text: String, tokens: Vec<Token>, module: Module) -> AcceptedVersion {
        AcceptedVersion {
            text,
            tokens,
            module: Some(module),
            loan: None,
        }
    }

    /// The version `text` is, from the editor's answer for it, which
    /// [`parse_with_history`] gave as [`Answered::Accepted`].
    pub fn copied_from(text: &str, accepted: &EditorParse) -> AcceptedVersion {
        AcceptedVersion::new(
            text.to_string(),
            accepted.tokens.clone(),
            accepted.module.clone(),
        )
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// `parse`'s module of the text, its comments attached; `None` while
    /// an answer borrows it.
    pub fn module(&self) -> Option<&Module> {
        self.module.as_ref()
    }

    /// Takes back the module an answer [`Answered::FromLastAccepted`]
    /// borrowed, as the answer gave it -- the resolver hands it back
    /// unchanged -- and undoes the answer's change to it: the read members
    /// taken out, everything else moved back, what the shifts do not undo
    /// put back as it was, and the old members put back, so that the work
    /// grows with what the answer changed and moved, as the answer's did. A
    /// version whose module is not given back keeps no module, and falls
    /// back to the pure entry from then on.
    pub fn give_back(&mut self, mut module: Module) {
        let Some(loan) = self.loan.take() else {
            debug_assert!(false, "a module is given back to a version that lent none");
            return;
        };
        let old_counts: Vec<usize> = loan
            .regions
            .iter()
            .map(|region| region.members.len())
            .collect();
        // The read members out, the last region first, the regions before
        // it still holding their reads.
        let mut counts = loan.read_counts.clone();
        for index in (0..loan.regions.len()).rev() {
            let (side, start) =
                side_and_start(&mut module, &loan.regions, index, &counts, &old_counts);
            side.members.drain(start..start + loan.read_counts[index]);
            counts[index] = 0;
        }
        module.shift_offsets(&loan.shifts_back);
        // The old members back, the last region first, the regions before
        // it still empty.
        for (index, replaced) in loan.replaced.into_iter().enumerate().rev() {
            let (side, start) =
                side_and_start(&mut module, &loan.regions, index, &counts, &old_counts);
            side.members.splice(start..start, replaced);
            counts[index] = old_counts[index];
        }
        // Restored in the reverse of the order saved, so that a part saved
        // twice ends as it was first.
        for restore in loan.restores.into_iter().rev() {
            match restore {
                Restore::MemberComments {
                    side,
                    index,
                    comments,
                } => {
                    if let Some(member) =
                        named_side(&mut module, &side).and_then(|side| side.members.get_mut(index))
                    {
                        *member_comments(member) = comments;
                    }
                }
                Restore::SideComments { side, comments } => {
                    if let Some(side) = named_side(&mut module, &side) {
                        side.comments = comments;
                    }
                }
                Restore::SideStart { side, start } => {
                    if let Some(side) = named_side(&mut module, &side) {
                        side.span = Span::new(start, side.span.end);
                    }
                }
            }
        }
        module.span = Span::new(module.span.start, loan.span_end);
        self.module = Some(module);
    }
}

/// How [`parse_with_history`] answered a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    /// `parse` accepts the text: the answer is its module, and the text is
    /// the version to keep for the next change.
    Accepted,
    /// The text is refused, and the answer is the version kept with the
    /// regions the change touched read again. Its module is the version's,
    /// borrowed: give it back ([`AcceptedVersion::give_back`]) before the
    /// next change.
    FromLastAccepted,
    /// The text is refused, and the answer is `parse_for_editor`'s.
    Pure,
}

/// The edit distance, in tokens, up to which the changes are found one by
/// one; past it, the one range between the common prefix and suffix
/// stands in for them. Myers' diff takes time in the tokens times the
/// distance, so the bound keeps it linear.
pub const EDIT_DISTANCE_CAP: usize = 64;

/// The token comparisons Myers' diff may make per token it compares, beyond
/// the square of [`EDIT_DISTANCE_CAP`], past which the one range between
/// the common prefix and suffix stands in for the changes, as past the
/// cap: on a text whose tokens repeat -- `1 + 1 + …` -- every diagonal's
/// snake runs long, and the diff's work would grow with the tokens times
/// the distance.
pub const DIFF_WORK_PER_TOKEN: usize = 2;

/// The share of the old tokens, in percent, past which the regions are not
/// read and the pure entry answers: measured on a module whose one method
/// holds nearly every token and on a module whose one nested class holds
/// every member, both read again whole (`editor-support.md`, "Incremental
/// recovery", "Cost").
pub const REGION_SHARE_PERCENT: usize = 80;

/// The editor's parse of `text`, from the last accepted version where one
/// is given and the change allows, and how it was answered. A text `parse`
/// accepts answers `accepted_for_editor`'s parse, and is the version to keep
/// for the next change ([`Answered::Accepted`]); the caller keeps
/// `previous` otherwise. The text is lexed once, and a refused text always
/// answers an error (decision 16).
pub fn parse_with_history(
    previous: Option<&mut AcceptedVersion>,
    text: &str,
) -> (EditorParse, Answered) {
    let Some(lexed) = ns_syntax::lexed_for_editor(text) else {
        return (ns_syntax::parse_for_editor(text), Answered::Pure);
    };
    let lexed = match ns_syntax::accepted_for_editor_lexed(text, lexed) {
        Ok(accepted) => return (accepted, Answered::Accepted),
        Err(lexed) => lexed,
    };
    let lexed = match previous {
        Some(previous) => match from_last_accepted(previous, text, lexed) {
            Ok(parse) => return (parse, Answered::FromLastAccepted),
            Err(lexed) => lexed,
        },
        None => lexed,
    };
    (
        ns_syntax::parse_for_editor_lexed(text, lexed),
        Answered::Pure,
    )
}

/// The refused `text` read from `previous`, given the lexer's answer for
/// it, which it gives back where the change does not allow the read.
fn from_last_accepted(
    previous: &mut AcceptedVersion,
    text: &str,
    lexed: Lexed,
) -> Result<EditorParse, Lexed> {
    let Some(module) = &previous.module else {
        return Err(lexed);
    };
    let dialect = ns_syntax::lexer::dialect_of(text);
    if dialect != module.dialect {
        return Err(lexed);
    }
    match read_regions(previous, module, text, dialect, &lexed) {
        Some(Reads {
            regions,
            reads,
            diff,
            shifts,
        }) => Ok(spliced(
            previous, text, lexed, regions, reads, &diff, shifts,
        )),
        None => Err(lexed),
    }
}

/// The regions of `previous` the change to `text` touched and their reads,
/// with the diff they come from; `None` where the change does not allow
/// reading them alone.
fn read_regions(
    previous: &AcceptedVersion,
    module: &Module,
    text: &str,
    dialect: ns_syntax::ast::Dialect,
    lexed: &Lexed,
) -> Option<Reads> {
    let tokens = &lexed.tokens;
    let old = Tokens {
        text: &previous.text,
        tokens: &previous.tokens,
    };
    let new = Tokens { text, tokens };
    // Where the one change between the prefix and the suffix lies among
    // the members of one side, the regions finer changes would give are
    // those members' or fewer of them; a single member that is no class, or
    // the gap between two, they cannot make smaller.
    let diff = token_diff(old, new, |whole| {
        locate(module, &previous.tokens, whole).is_none_or(|region| {
            region.members.len() > 1
                || matches!(
                    old_side(module, &region)
                        .and_then(|side| side.members.get(region.members.start)),
                    Some(Member::Class(_))
                )
        })
    });
    if diff.hunks.is_empty() {
        // The tokens are the old ones, which `parse` accepted: what
        // refuses the text is the lexer's, outside any token.
        return None;
    }
    let mut regions = Vec::with_capacity(diff.hunks.len());
    for hunk in &diff.hunks {
        regions.push(locate(module, &previous.tokens, hunk)?);
    }
    let regions = merged(regions)?;
    // Regions that hold most of the module cost their read as much as the
    // pure entry's read of the whole, and the history's work besides.
    let region_tokens: usize = regions.iter().map(|region| region.tokens.len()).sum();
    if region_tokens * 100 > previous.tokens.len() * REGION_SHARE_PERCENT {
        return None;
    }
    let shifts = shifts(&diff, &regions, old, new);
    if !keeps_block_comment_columns(&regions, old, new, &diff, &shifts.0, &lexed.comments) {
        return None;
    }
    let mut reads = Vec::with_capacity(regions.len());
    let mut refused = lexed
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    for region in &regions {
        let before = diff.new_of(region.tokens.start.checked_sub(1)?)?;
        let after = diff.new_of(region.tokens.end)?;
        if !closes_only_what_it_opens(&previous.tokens[region.tokens.clone()])
            || !closes_only_what_it_opens(&tokens[before + 1..after])
        {
            return None;
        }
        let span = Span::new(tokens[before].span.end, tokens[after].span.start);
        let read = ns_syntax::parse_members_for_editor(
            text,
            tokens,
            dialect,
            span,
            region.place,
            region.depth,
        );
        refused |= read
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error);
        reads.push(read);
    }
    // Members that every region's read accepts, where the lexer refuses
    // nothing, are those of a text `parse` accepts around them, and this
    // one it refuses: the change reaches past its regions.
    if !refused || !keeps_class_sides_empty(module, &regions, &reads) {
        return None;
    }
    Some(Reads {
        regions,
        reads,
        diff,
        shifts,
    })
}

/// The regions a change touched, their reads, the diff they come from and
/// the shifts that move the module to the new text and back.
struct Reads {
    regions: Vec<Region>,
    reads: Vec<MembersParse>,
    diff: TokenDiff,
    shifts: (Shifts, Shifts),
}

/// Whether every block comment the regions do not hold keeps its column,
/// which counts from its line's start: a comment outside the regions keeps
/// what was attached, and a column that changes would need the comment
/// attached afresh. Its anchor and its placement read no further than the
/// tokens around it, which are kept with the whitespace and comments
/// between them, but its column reads every byte before it on its line,
/// so any byte that differs there, in the old text or the new, can move
/// it. The bytes that differ lie in the regions and in the gaps between
/// two kept tokens whose whitespace differs -- in length or not, a line
/// break added, removed or moved among them --, the kept tokens and every
/// other gap being the same bytes in both; each such stretch ends at a
/// kept token, and the comments a byte in it can move stand between that
/// token and the end of its line, in both texts, since what lies between
/// them is the same bytes.
fn keeps_block_comment_columns(
    regions: &[Region],
    old: Tokens<'_>,
    new: Tokens<'_>,
    diff: &TokenDiff,
    forwards: &Shifts,
    comments: &[ns_syntax::Comment],
) -> bool {
    let line_start = |text: &str, offset: usize| {
        text[..offset]
            .rfind(['\n', '\r'])
            .map_or(0, |index| index + 1)
    };
    let column = |text: &str, offset: usize| text[line_start(text, offset)..offset].chars().count();
    // Each region's span in the new text, whose comments are attached
    // afresh.
    let mut region_spans = Vec::with_capacity(regions.len());
    let mut change_ends = Vec::with_capacity(regions.len() + diff.whitespace_changed.len());
    for region in regions {
        let (Some(before), Some(after)) = (
            region
                .tokens
                .start
                .checked_sub(1)
                .and_then(|index| diff.new_of(index)),
            diff.new_of(region.tokens.end),
        ) else {
            return false;
        };
        region_spans
            .push(new.tokens[before].span.end as usize..new.tokens[after].span.start as usize);
        change_ends.push(new.tokens[after].span.start as usize);
    }
    let destination = |&(from, delta): &(u32, i64)| {
        usize::try_from(i64::from(from) + delta).expect("a shift lands inside the new text")
    };
    change_ends.extend(
        diff.whitespace_changed
            .iter()
            .map(|&index| new.tokens[index].span.start as usize),
    );
    change_ends.sort_unstable();
    change_ends.dedup();
    let mut checked_up_to = 0;
    for end in change_ends {
        let line_end = new.text[end..]
            .find(['\n', '\r'])
            .map_or(new.text.len(), |index| end + index);
        let first = comments
            .partition_point(|comment| (comment.span.start as usize) < end.max(checked_up_to));
        for comment in comments[first..]
            .iter()
            .take_while(|comment| (comment.span.start as usize) < line_end)
        {
            let start = comment.span.start as usize;
            if comment.kind != ns_syntax::CommentKind::Block
                || region_spans.iter().any(|span| span.contains(&start))
            {
                continue;
            }
            // The old comment stands where the last shift before it moved
            // it from.
            let shift = forwards.partition_point(|shift| destination(shift) <= start);
            let delta = shift.checked_sub(1).map_or(0, |index| forwards[index].1);
            let Ok(old_start) = usize::try_from(i64::try_from(start).unwrap_or(i64::MAX) - delta)
            else {
                return false;
            };
            if old_start > old.text.len() || column(old.text, old_start) != column(new.text, start)
            {
                return false;
            }
        }
        checked_up_to = checked_up_to.max(line_end);
    }
    true
}

/// Whether every class side a region reads members into holds members
/// after the reads exactly where it held some before: an empty class side's
/// delimiters and its `:` are no node's tokens, so a side that becomes empty
/// or stops being so changes where the comments around its class go.
fn keeps_class_sides_empty(module: &Module, regions: &[Region], reads: &[MembersParse]) -> bool {
    regions.iter().all(|region| {
        if region.place != SidePlace::Class {
            return true;
        }
        let Some(side) = old_side(module, region) else {
            return false;
        };
        let name = region.side_name();
        let (removed, added) = regions
            .iter()
            .zip(reads)
            .filter(|(other, _)| other.side_name() == name)
            .fold((0, 0), |(removed, added), (other, read)| {
                (removed + other.members.len(), added + read.members.len())
            });
        let before = side.members.len();
        (before == 0) == (before - removed + added == 0)
    })
}

/// The side `region` stands in, in the old module.
fn old_side<'module>(module: &'module Module, region: &Region) -> Option<&'module ClassBody> {
    let mut class = &module.root_class;
    for &(place, index) in &region.path {
        let side = match place {
            SidePlace::Instance => &class.instance_side,
            SidePlace::Class => class.class_side.as_ref()?,
        };
        let Member::Class(nested) = side.members.get(index)? else {
            return None;
        };
        class = nested;
    }
    match region.place {
        SidePlace::Instance => Some(&class.instance_side),
        SidePlace::Class => class.class_side.as_ref(),
    }
}

/// The answer for `text` from `previous`: its module, borrowed, with every
/// region's old members taken out, every other position from the first
/// change on moved to the new text's, the regions' reads put in, and the
/// comments of the new text that lie in the regions attached among the
/// read members, the members beside them and their sides; every other
/// member keeps its comments, moved with it.
fn spliced(
    previous: &mut AcceptedVersion,
    text: &str,
    lexed: Lexed,
    regions: Vec<Region>,
    reads: Vec<MembersParse>,
    diff: &TokenDiff,
    (shifts, shifts_back): (Shifts, Shifts),
) -> EditorParse {
    let Lexed {
        tokens,
        comments,
        diagnostics: lexer_diagnostics,
    } = lexed;
    let mut module = previous
        .module
        .take()
        .expect("a version lends the module it read the regions from");
    let span_end = module.span.end;
    let mut restores = Vec::new();
    // In the old module, before anything moves: the comments of the
    // members beside each region and of its side that lie in the region's
    // old span are the region's, attached afresh below, and a class side
    // whose members the region starts at starts where its read does.
    for region in &regions {
        let name = region.side_name();
        let old_span = Span::new(
            previous.tokens[region.tokens.start - 1].span.end,
            previous.tokens[region.tokens.end].span.start,
        );
        let side = named_side(&mut module, &name).expect("a region names a side of its module");
        let outside = |comment: &AttachedComment| {
            comment.span.end <= old_span.start || comment.span.start >= old_span.end
        };
        restores.push(Restore::SideComments {
            side: name.clone(),
            comments: side.comments.clone(),
        });
        side.comments.retain(outside);
        let beside = region
            .members
            .start
            .checked_sub(1)
            .into_iter()
            .chain((region.members.end < side.members.len()).then_some(region.members.end));
        for index in beside {
            let comments = member_comments(&mut side.members[index]);
            restores.push(Restore::MemberComments {
                side: name.clone(),
                index,
                comments: comments.clone(),
            });
            comments.retain(outside);
        }
        if region.starts_class_side {
            restores.push(Restore::SideStart {
                side: name,
                start: side.span.start,
            });
        }
    }
    let old_counts: Vec<usize> = regions.iter().map(|region| region.members.len()).collect();
    let read_counts: Vec<usize> = reads.iter().map(|read| read.members.len()).collect();
    // The old members out, the last region first, the regions before it
    // still holding them.
    let mut counts = old_counts.clone();
    let mut replaced: Vec<Vec<Member>> = vec![Vec::new(); regions.len()];
    for index in (0..regions.len()).rev() {
        let (side, start) = side_and_start(&mut module, &regions, index, &counts, &old_counts);
        replaced[index] = side
            .members
            .drain(start..start + old_counts[index])
            .collect();
        counts[index] = 0;
    }
    module.shift_offsets(&shifts);
    let mut diagnostics = lexer_diagnostics;
    let mut read_members = Vec::with_capacity(reads.len());
    for read in reads {
        diagnostics.extend(read.diagnostics);
        read_members.push(read.members);
    }
    // The reads in, the last region first, the regions before it still
    // empty.
    for (index, members) in read_members.into_iter().enumerate().rev() {
        let (side, start) = side_and_start(&mut module, &regions, index, &counts, &old_counts);
        side.members.splice(start..start, members);
        counts[index] = read_counts[index];
    }
    // A class side starts at the token after its opener
    // (`parse_class_side_body`): where a region starts its members, the
    // read's first token or the closer.
    for (index, region) in regions.iter().enumerate() {
        if region.starts_class_side {
            let opener = diff
                .new_of(region.tokens.start - 1)
                .expect("a region's opener is a kept token");
            let start = tokens[opener + 1].span.start;
            let (side, _) = side_and_start(&mut module, &regions, index, &counts, &old_counts);
            side.span = Span::new(start, side.span.end);
        }
    }
    // The module's span ends at the end of input, which moves with the
    // whitespace after the class, not with the shift before it.
    let end = tokens
        .last()
        .map_or(module.span.end, |token| token.span.end);
    module.span = Span::new(module.span.start, end);
    // Each side's regions attached together, in source order.
    for (index, region) in regions.iter().enumerate() {
        let name = region.side_name();
        if regions[..index]
            .iter()
            .any(|earlier| earlier.side_name() == name)
        {
            continue;
        }
        let mut read = Vec::new();
        for (other, region) in regions.iter().enumerate().skip(index) {
            if region.side_name() == name {
                let (_, start) = side_and_start(&mut module, &regions, other, &counts, &old_counts);
                let before = diff.new_of(region.tokens.start - 1).expect("a kept token");
                let after = diff.new_of(region.tokens.end).expect("a kept token");
                read.push((
                    start..start + read_counts[other],
                    Span::new(tokens[before].span.end, tokens[after].span.start),
                ));
            }
        }
        let (side, _) = side_and_start(&mut module, &regions, index, &counts, &old_counts);
        ns_syntax::attach_read_members_comments(side, &read, &tokens, &comments, text);
    }
    previous.loan = Some(Loan {
        regions,
        replaced,
        read_counts,
        shifts_back,
        restores,
        span_end,
    });
    EditorParse {
        tokens,
        module,
        comments,
        diagnostics,
    }
}

/// The side region `index` of `regions` stands in, in `module`, and the index
/// its members start at there, where each region before it holds
/// `counts[region]` members in place of its `old_counts[region]`.
fn side_and_start<'module>(
    module: &'module mut Module,
    regions: &[Region],
    index: usize,
    counts: &[usize],
    old_counts: &[usize],
) -> (&'module mut ClassBody, usize) {
    let region = &regions[index];
    // How far the regions before `index` in the side `path[..depth]` with
    // `place` moved the members from `member` on.
    let moved = |depth: usize, place: SidePlace, member: usize| -> usize {
        let mut position = member;
        for (other, earlier) in regions[..index].iter().enumerate() {
            if earlier.path.len() == depth
                && earlier.path[..] == region.path[..depth]
                && earlier.place == place
                && earlier.members.end <= member
            {
                position = position + counts[other] - old_counts[other];
            }
        }
        position
    };
    let mut class = &mut module.root_class;
    for (depth, &(place, member)) in region.path.iter().enumerate() {
        let side = side_of(class, place).expect("a region's path names sides of its module");
        let Some(Member::Class(nested)) = side.members.get_mut(moved(depth, place, member)) else {
            panic!("a region's path names nested classes of its module");
        };
        class = nested;
    }
    let start = moved(region.path.len(), region.place, region.members.start);
    let side = side_of(class, region.place).expect("a region names a side of its module");
    (side, start)
}

/// The side `name` names, in the old module's member indices.
fn named_side<'module>(
    module: &'module mut Module,
    name: &SideName,
) -> Option<&'module mut ClassBody> {
    let mut class = &mut module.root_class;
    for &(place, index) in &name.path {
        let side = side_of(class, place)?;
        let Member::Class(nested) = side.members.get_mut(index)? else {
            return None;
        };
        class = nested;
    }
    side_of(class, name.place)
}

/// The comments attached to a member itself.
fn member_comments(member: &mut Member) -> &mut Vec<AttachedComment> {
    match member {
        Member::Class(class) => &mut class.comments,
        Member::LazySlot(slot) => &mut slot.comments,
        Member::Method(method) => &mut method.comments,
    }
}

/// A text and the lexer's tokens of it, the end of input last.
#[derive(Clone, Copy)]
struct Tokens<'text> {
    text: &'text str,
    tokens: &'text [Token],
}

impl Tokens<'_> {
    fn touches_previous(self, index: usize) -> bool {
        index > 0 && self.tokens[index - 1].span.end == self.tokens[index].span.start
    }
}

/// The old and the new tokens compared, with the bytes the two texts share
/// at their start and at their end.
struct Comparison<'text> {
    old: Tokens<'text>,
    new: Tokens<'text>,
    /// How many bytes the texts share at their start.
    common_start: usize,
    /// How many bytes they share at their end, not overlapping
    /// `common_start` in either.
    common_end: usize,
}

impl<'text> Comparison<'text> {
    fn new(old: Tokens<'text>, new: Tokens<'text>) -> Comparison<'text> {
        let (old_bytes, new_bytes) = (old.text.as_bytes(), new.text.as_bytes());
        let common_start = common_prefix_length(old_bytes, new_bytes);
        let common_end =
            common_suffix_length(&old_bytes[common_start..], &new_bytes[common_start..]);
        Comparison {
            old,
            new,
            common_start,
            common_end,
        }
    }

    /// Whether the old token at `old_index` may be the new one at
    /// `new_index`: the same kind, the same spelling, and touching the token
    /// before it in both or in neither. The parser reads tokens that touch
    /// otherwise than tokens apart -- `::`, a `||` and the special
    /// characters after it -- so a token that comes to touch its neighbour,
    /// or to stand apart from it, changed. Two tokens at one place in the
    /// bytes the texts share have one spelling, which is then not compared.
    fn same(&self, old_index: usize, new_index: usize) -> bool {
        self.same_place(old_index, new_index) || {
            let (old, new) = (self.old.tokens[old_index], self.new.tokens[new_index]);
            old.kind == new.kind
                && self.old.touches_previous(old_index) == self.new.touches_previous(new_index)
                && old.span.text(self.old.text) == new.span.text(self.new.text)
        }
    }

    /// Whether the old token at `old_index` and the new one at `new_index`
    /// are one token at one place in the bytes the texts share: the same
    /// kind and touching the token before it in both or in neither, at the
    /// same offset inside the shared start or the same distance from the
    /// end inside the shared end.
    fn same_place(&self, old_index: usize, new_index: usize) -> bool {
        let (old, new) = (self.old.tokens[old_index], self.new.tokens[new_index]);
        if old.kind != new.kind
            || self.old.touches_previous(old_index) != self.new.touches_previous(new_index)
        {
            return false;
        }
        let (old_length, new_length) = (self.old.text.len(), self.new.text.len());
        let (old_start, old_end) = (old.span.start as usize, old.span.end as usize);
        let (new_start, new_end) = (new.span.start as usize, new.span.end as usize);
        let in_common_start = old.span == new.span && old_end <= self.common_start;
        let in_common_end = old_length - old_start == new_length - new_start
            && old_length - old_end == new_length - new_end
            && old_start >= old_length - self.common_end;
        in_common_start || in_common_end
    }
}

impl Comparison<'_> {
    /// How the whitespace and comments before the old token at `old_index`
    /// and the new one at `new_index` -- after the last token where the
    /// index is the count -- changed: a comment inserted, removed or changed
    /// is a change of its own. A change of whitespace alone between two
    /// kept tokens moves what follows and no comment's anchor or placement,
    /// which read no further than the tokens around the comment; a block
    /// comment's column, which reads its line back to its start, may move,
    /// which `keeps_block_comment_columns` checks.
    fn gap_change(&self, old_index: usize, new_index: usize) -> GapChange {
        let gap = |tokens: Tokens<'_>, index: usize| {
            let start = index
                .checked_sub(1)
                .map_or(0, |previous| tokens.tokens[previous].span.end as usize);
            let end = tokens
                .tokens
                .get(index)
                .map_or(tokens.text.len(), |token| token.span.start as usize);
            (start, end)
        };
        let (old_start, old_end) = gap(self.old, old_index);
        let (new_start, new_end) = gap(self.new, new_index);
        let (old_length, new_length) = (self.old.text.len(), self.new.text.len());
        // A gap at one place in the bytes the texts share is the same.
        if (old_start, old_end) == (new_start, new_end) && old_end <= self.common_start {
            return GapChange::Same;
        }
        if old_length - old_start == new_length - new_start
            && old_length - old_end == new_length - new_end
            && old_start >= old_length - self.common_end
        {
            return GapChange::Same;
        }
        let old_gap = &self.old.text[old_start..old_end];
        let new_gap = &self.new.text[new_start..new_end];
        let holds_a_comment = |gap: &str| gap.chars().any(|character| !character.is_whitespace());
        if old_gap == new_gap {
            GapChange::Same
        } else if holds_a_comment(old_gap) || holds_a_comment(new_gap) {
            GapChange::Comments
        } else {
            GapChange::Whitespace
        }
    }
}

/// How the whitespace and comments between two kept tokens changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GapChange {
    /// The same bytes.
    Same,
    /// Whitespace alone, in length or not.
    Whitespace,
    /// A comment inserted, removed or changed.
    Comments,
}

/// How many bytes two byte strings share at their start, compared a chunk
/// at a time, so that the unchanged text costs a slice comparison per
/// chunk rather than a step per byte.
fn common_prefix_length(first: &[u8], second: &[u8]) -> usize {
    let length = first.len().min(second.len());
    let mut shared = 0;
    while shared + COMPARED_CHUNK <= length
        && first[shared..shared + COMPARED_CHUNK] == second[shared..shared + COMPARED_CHUNK]
    {
        shared += COMPARED_CHUNK;
    }
    shared
        + first[shared..length]
            .iter()
            .zip(&second[shared..length])
            .take_while(|(first, second)| first == second)
            .count()
}

/// How many bytes two byte strings share at their end, as
/// [`common_prefix_length`] compares them.
fn common_suffix_length(first: &[u8], second: &[u8]) -> usize {
    let length = first.len().min(second.len());
    let (first_end, second_end) = (first.len(), second.len());
    let mut shared = 0;
    while shared + COMPARED_CHUNK <= length
        && first[first_end - shared - COMPARED_CHUNK..first_end - shared]
            == second[second_end - shared - COMPARED_CHUNK..second_end - shared]
    {
        shared += COMPARED_CHUNK;
    }
    shared
        + first[..first_end - shared]
            .iter()
            .rev()
            .zip(second[..second_end - shared].iter().rev())
            .take(length - shared)
            .take_while(|(first, second)| first == second)
            .count()
}

/// The bytes [`common_prefix_length`] compares at once.
const COMPARED_CHUNK: usize = 256;

/// A change between two token sequences: the old tokens `old` replaced by
/// the new tokens `new`, one of them possibly empty.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
}

/// The changes between the old and the new tokens, and for each old token
/// the new token it stays as ([`TokenDiff::new_of`]).
struct TokenDiff {
    hunks: Vec<Hunk>,
    /// The new tokens kept whose whitespace before them, after a kept
    /// token, differs from the old one's, in length or not: where a block
    /// comment's column may move.
    whitespace_changed: Vec<usize>,
    /// The old tokens before `moving.start`, the prefix, stay, and from
    /// `moving.end` on, the suffix, each moves as far as the first of them
    /// that lies outside the regions.
    moving: Range<usize>,
    /// The old tokens of `moving` Myers' diff kept, each with the new
    /// token it stays as, in order; every other token of `moving` a change
    /// replaced. The prefix and the suffix take no row, and the tokens
    /// between them none unless the diff ran, so that the diff's memory,
    /// and a fallback's, grows with what Myers' diff compared.
    pairs: Vec<(usize, usize)>,
    old_count: usize,
    new_count: usize,
}

impl TokenDiff {
    /// The new token the old token at `old_index` stays as, `None` for a
    /// token a change replaced or an index past the old tokens.
    fn new_of(&self, old_index: usize) -> Option<usize> {
        if old_index < self.moving.start {
            Some(old_index)
        } else if old_index < self.moving.end {
            self.pairs
                .binary_search_by_key(&old_index, |&(old, _)| old)
                .ok()
                .map(|row| self.pairs[row].1)
        } else if old_index < self.old_count {
            Some(old_index + self.new_count - self.old_count)
        } else {
            None
        }
    }
}

/// The changes from `old` to `new`, by Myers' diff over the tokens between
/// their common prefix and suffix, its edit distance capped at
/// [`EDIT_DISTANCE_CAP`], past which the one range between the prefix and
/// the suffix is the one change: so several edits made at once keep the
/// tokens between them, and a change that rewrites everything after it --
/// a string or a comment opened -- costs one pass. Myers' diff runs only
/// where `finer` says it can find more, given the one change between the
/// prefix and the suffix.
fn token_diff(old: Tokens<'_>, new: Tokens<'_>, finer: impl FnOnce(&Hunk) -> bool) -> TokenDiff {
    let comparison = Comparison::new(old, new);
    let (old_count, new_count) = (old.tokens.len(), new.tokens.len());
    // The prefix and the suffix are the tokens that stand at one place in
    // the bytes the texts share, the prefix's from the start and the
    // suffix's from the end: a token of the same spelling elsewhere may
    // stand for another -- `public` typed before a member that starts with
    // `public`, or the `(` after a comment `(* c *)` written against it --
    // and the change is placed where its bytes are. Each is compared, and
    // the comparison stops at the first that differs: the lexer may read
    // a token at one place otherwise by what follows it, and what it reads
    // at the end depends on everything before -- a string opened earlier
    // swallows it.
    // Between two tokens at one place the touching is the same, so it is
    // compared only for the first token of the prefix, which has none
    // before it, and the first of the suffix.
    let mut prefix = 0;
    while prefix < old_count.min(new_count) && {
        let (old_token, new_token) = (old.tokens[prefix], new.tokens[prefix]);
        old_token.kind == new_token.kind
            && old_token.span == new_token.span
            && old_token.span.end as usize <= comparison.common_start
    } {
        prefix += 1;
    }
    let shared_end = old.text.len() - comparison.common_end;
    let new_shift = new.text.len().wrapping_sub(old.text.len());
    let mut suffix = 0;
    while suffix < (old_count - prefix).min(new_count - prefix) && {
        let (old_token, new_token) = (
            old.tokens[old_count - 1 - suffix],
            new.tokens[new_count - 1 - suffix],
        );
        old_token.kind == new_token.kind
            && old_token.span.start as usize >= shared_end
            && (old_token.span.start as usize).wrapping_add(new_shift)
                == new_token.span.start as usize
            && (old_token.span.end as usize).wrapping_add(new_shift) == new_token.span.end as usize
    } {
        suffix += 1;
    }
    if suffix > 0 && !comparison.same_place(old_count - suffix, new_count - suffix) {
        suffix -= 1;
    }
    let middle_old = prefix..old_count - suffix;
    let middle_new = prefix..new_count - suffix;
    // The pairs to look between: those Myers' diff keeps in the middle and
    // the first of the suffix, the gaps between the prefix's tokens and
    // between the suffix's lying at one place in the bytes the texts share.
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let whole = Hunk {
        old: middle_old.clone(),
        new: middle_new.clone(),
    };
    if (!whole.old.is_empty() || !whole.new.is_empty())
        && finer(&whole)
        && let Some(kept) = myers(&comparison, middle_old, middle_new)
    {
        pairs = kept;
    }
    let first_of_suffix = (suffix > 0).then_some((old_count - suffix, new_count - suffix));
    let mut hunks = Vec::new();
    let mut whitespace_changed = Vec::new();
    let mut next = (prefix, prefix);
    for &(old_index, new_index) in pairs.iter().chain(&first_of_suffix) {
        if next != (old_index, new_index) {
            hunks.push(Hunk {
                old: next.0..old_index,
                new: next.1..new_index,
            });
        } else {
            match comparison.gap_change(old_index, new_index) {
                // The same tokens, but a comment between them and the
                // tokens before changed: a change between the two, whose
                // comments are attached afresh.
                GapChange::Comments => hunks.push(Hunk {
                    old: old_index..old_index,
                    new: new_index..new_index,
                }),
                GapChange::Whitespace => whitespace_changed.push(new_index),
                GapChange::Same => {}
            }
        }
        next = (old_index + 1, new_index + 1);
    }
    if suffix > 0 {
        next = (old_count, new_count);
    }
    if next == (old_count, new_count)
        && comparison.gap_change(old_count, new_count) == GapChange::Comments
    {
        // A comment after the last token changed.
        hunks.push(Hunk {
            old: old_count..old_count,
            new: new_count..new_count,
        });
    }
    if next != (old_count, new_count) {
        hunks.push(Hunk {
            old: next.0..old_count,
            new: next.1..new_count,
        });
    }
    TokenDiff {
        hunks,
        whitespace_changed,
        moving: prefix..old_count - suffix,
        pairs,
        old_count,
        new_count,
    }
}

/// The tokens Myers' diff keeps between the old tokens `old_range` and
/// the new tokens `new_range`, as pairs of indices in order, or `None` where
/// the edit distance exceeds [`EDIT_DISTANCE_CAP`].
fn myers(
    comparison: &Comparison<'_>,
    old_range: Range<usize>,
    new_range: Range<usize>,
) -> Option<Vec<(usize, usize)>> {
    let old_count = isize::try_from(old_range.len()).ok()?;
    let new_count = isize::try_from(new_range.len()).ok()?;
    let cap = isize::try_from(EDIT_DISTANCE_CAP).ok()?;
    // The distance is at least the difference of the lengths: a change
    // that rewrites the lexing of the rest -- a string or a comment opened
    // -- passes the cap at once.
    if (old_count - new_count).abs() > cap {
        return None;
    }
    let width = usize::try_from(2 * cap + 3).ok()?;
    // `furthest[diagonal + cap + 1]`: the furthest old index reached on the
    // diagonal `old - new`.
    let slot = |diagonal: isize| usize::try_from(diagonal + cap + 1).unwrap_or(0);
    let same = |old_index: isize, new_index: isize| {
        comparison.same(
            old_range.start + old_index.unsigned_abs(),
            new_range.start + new_index.unsigned_abs(),
        )
    };
    let mut furthest = vec![0isize; width];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    // Within the distance cap the comparisons that fail number at most the
    // cap's square; those that succeed are what the budget bounds.
    let mut budget = DIFF_WORK_PER_TOKEN
        .saturating_mul(old_range.len() + new_range.len())
        .saturating_add(EDIT_DISTANCE_CAP * EDIT_DISTANCE_CAP);
    'distances: for distance in 0..=cap {
        trace.push(furthest.clone());
        for diagonal in (-distance..=distance).step_by(2) {
            let mut old_index = if diagonal == -distance
                || (diagonal != distance
                    && furthest[slot(diagonal - 1)] < furthest[slot(diagonal + 1)])
            {
                furthest[slot(diagonal + 1)]
            } else {
                furthest[slot(diagonal - 1)] + 1
            };
            let mut new_index = old_index - diagonal;
            while old_index < old_count && new_index < new_count {
                budget = budget.checked_sub(1)?;
                if !same(old_index, new_index) {
                    break;
                }
                old_index += 1;
                new_index += 1;
            }
            furthest[slot(diagonal)] = old_index;
            if old_index >= old_count && new_index >= new_count {
                found = Some(distance);
                break 'distances;
            }
        }
    }
    let distance = found?;
    let mut pairs = Vec::new();
    let (mut old_index, mut new_index) = (old_count, new_count);
    for step in (0..=distance).rev() {
        let reached = &trace[usize::try_from(step).ok()?];
        let diagonal = old_index - new_index;
        let (previous_old, previous_new) = if step == 0 {
            (0, 0)
        } else {
            let previous_diagonal = if diagonal == -step
                || (diagonal != step && reached[slot(diagonal - 1)] < reached[slot(diagonal + 1)])
            {
                diagonal + 1
            } else {
                diagonal - 1
            };
            let previous_old = reached[slot(previous_diagonal)];
            (previous_old, previous_old - previous_diagonal)
        };
        // The snake after the step's edit: tokens kept.
        while old_index > previous_old && new_index > previous_new {
            old_index -= 1;
            new_index -= 1;
            pairs.push((
                old_range.start + old_index.unsigned_abs(),
                new_range.start + new_index.unsigned_abs(),
            ));
        }
        old_index = previous_old;
        new_index = previous_new;
    }
    pairs.reverse();
    Some(pairs)
}

/// A region of the old module to read again: members `members` of the side
/// `place` of the class `path` leads to, which hold the old tokens
/// `tokens`, or an empty range of both, the gap between two members.
#[derive(Clone, Debug)]
struct Region {
    /// From the module's class down to the side's class, each step the
    /// side and the index of the member that is the next class.
    path: Vec<(SidePlace, usize)>,
    place: SidePlace,
    /// How deep the side's class is nested: 0 for the module's class.
    depth: u32,
    members: Range<usize>,
    tokens: Range<usize>,
    /// Whether the region starts right after a class side's opener, where
    /// the side's span starts.
    starts_class_side: bool,
}

impl Region {
    fn side_name(&self) -> SideName {
        SideName {
            path: self.path.clone(),
            place: self.place,
        }
    }
}

/// The sides of `class`: the instance side, then the class side if it has
/// one.
fn sides_of(class: &ClassDeclaration) -> impl Iterator<Item = (SidePlace, &ClassBody)> {
    std::iter::once((SidePlace::Instance, &class.instance_side)).chain(
        class
            .class_side
            .as_ref()
            .map(|side| (SidePlace::Class, side)),
    )
}

/// The index of the token that starts at `offset`, `None` where none does.
fn token_at(tokens: &[Token], offset: u32) -> Option<usize> {
    let index = tokens.partition_point(|token| token.span.start < offset);
    (tokens.get(index)?.span.start == offset).then_some(index)
}

/// The indices of the opener and the closer of a side's members, `None`
/// for a side without them, a mixin application ended by `.`.
fn interior(side: &ClassBody, place: SidePlace, tokens: &[Token]) -> Option<(usize, usize)> {
    let delimiters = match place {
        SidePlace::Instance => side.members_delimiters?,
        SidePlace::Class => side.delimiters?,
    };
    Some((
        token_at(tokens, delimiters.open.start)?,
        token_at(tokens, delimiters.close?.start)?,
    ))
}

/// Whether the old tokens of `hunk` lie inside the members' group whose
/// opener is at `open` and closer at `close`, touching neither; an empty
/// hunk, the gap before its start, may stand right after the opener or
/// right before the closer.
fn holds(open: usize, close: usize, hunk: &Range<usize>) -> bool {
    open < hunk.start && hunk.end <= close
}

fn member_start(member: &Member) -> u32 {
    match member {
        Member::Class(class) => class.span.start,
        Member::LazySlot(slot) => slot.span.start,
        Member::Method(method) => method.span.start,
    }
}

/// The region of the old module that holds `hunk`: the innermost side
/// whose members' group holds it without touching its opener or closer,
/// and of that side the members whose tokens it overlaps -- each member's
/// tokens reaching to the next member's first, so that a lazy slot's `.`
/// is its own -- or the gap between two members where it inserts tokens
/// there. `None` where no side of the module's class holds it: a change to
/// the language id, the class's head or header, a side's delimiter or what
/// stands after the class.
fn locate(module: &Module, tokens: &[Token], hunk: &Hunk) -> Option<Region> {
    let changed = &hunk.old;
    let mut class = &module.root_class;
    let mut path = Vec::new();
    let mut depth = 0;
    'classes: loop {
        for (place, side) in sides_of(class) {
            let Some((open, close)) = interior(side, place, tokens) else {
                continue;
            };
            if !holds(open, close, changed) {
                continue;
            }
            let mut starts = Vec::with_capacity(side.members.len());
            for member in &side.members {
                starts.push(token_at(tokens, member_start(member))?);
            }
            if let Some(first) = starts.first_mut() {
                *first = open + 1;
            }
            let end_of = |index: usize| starts.get(index + 1).copied().unwrap_or(close);
            let (members, region_tokens) = if changed.is_empty() {
                let gap = changed.start;
                // The member whose tokens the gap stands inside, if any.
                let holder = starts.partition_point(|&start| start < gap);
                if gap == close || starts.get(holder) == Some(&gap) {
                    (holder..holder, gap..gap)
                } else {
                    let member = holder - 1;
                    (member..member + 1, starts[member]..end_of(member))
                }
            } else {
                let first = starts.partition_point(|&start| start <= changed.start) - 1;
                let last = starts.partition_point(|&start| start < changed.end) - 1;
                (first..last + 1, starts[first]..end_of(last))
            };
            if members.len() == 1
                && let Member::Class(nested) = &side.members[members.start]
                && sides_of(nested).any(|(nested_place, nested_side)| {
                    interior(nested_side, nested_place, tokens)
                        .is_some_and(|(open, close)| holds(open, close, changed))
                })
            {
                path.push((place, members.start));
                class = nested;
                depth += 1;
                continue 'classes;
            }
            return Some(Region {
                path,
                place,
                depth,
                members,
                starts_class_side: place == SidePlace::Class && region_tokens.start == open + 1,
                tokens: region_tokens,
            });
        }
        return None;
    }
}

/// The regions merged: two of one side that overlap or touch become one,
/// and one inside another's tokens -- a member of a nested class inside
/// that class's region -- is dropped. `None` where two regions of
/// different sides overlap otherwise, which leaves no member to keep
/// between them.
fn merged(mut regions: Vec<Region>) -> Option<Vec<Region>> {
    regions.sort_by(|first, second| {
        first
            .tokens
            .start
            .cmp(&second.tokens.start)
            .then(second.tokens.end.cmp(&first.tokens.end))
    });
    let mut merged: Vec<Region> = Vec::with_capacity(regions.len());
    for region in regions {
        if let Some(last) = merged.last_mut()
            && region.tokens.start <= last.tokens.end
        {
            if region.path == last.path && region.place == last.place {
                last.members = last.members.start.min(region.members.start)
                    ..last.members.end.max(region.members.end);
                last.tokens = last.tokens.start..last.tokens.end.max(region.tokens.end);
                last.starts_class_side |= region.starts_class_side;
                continue;
            }
            if region.tokens.end <= last.tokens.end && region.tokens.start > last.tokens.start {
                continue;
            }
            return None;
        }
        merged.push(region);
    }
    Some(merged)
}

/// Whether `tokens` close only groups they open, each with its own
/// closer -- parentheses, brackets, braces and an interpolation, which a
/// `StringHead` opens, a `StringMiddle` closes and opens again and a
/// `StringTail` closes. A group they leave open is closed at the region's
/// end by the region's read; a closer of a group opened before the region
/// would end a group of the text around it, which the region's read cannot
/// see.
fn closes_only_what_it_opens(tokens: &[Token]) -> bool {
    let mut open: Vec<TokenKind> = Vec::new();
    for token in tokens {
        let closes = match token.kind {
            TokenKind::RightParenthesis => Some(TokenKind::LeftParenthesis),
            TokenKind::RightBracket => Some(TokenKind::LeftBracket),
            TokenKind::RightBrace => Some(TokenKind::LeftBrace),
            TokenKind::StringMiddle | TokenKind::StringTail => Some(TokenKind::StringHead),
            _ => None,
        };
        if let Some(opener) = closes
            && open.pop() != Some(opener)
        {
            return false;
        }
        match token.kind {
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                open.push(token.kind);
            }
            TokenKind::StringHead | TokenKind::StringMiddle => open.push(TokenKind::StringHead),
            _ => {}
        }
    }
    true
}

/// Shifts of a module's positions, each `(from, delta)`
/// (`Module::shift_offsets`).
type Shifts = Vec<(u32, i64)>;

/// The shifts that move the old module's positions to the new text's, in
/// the old text's offsets, and those that move them back, in the new
/// text's: one at every kept token outside the regions whose distance from
/// its old place differs from the kept token's before it -- after a region,
/// or after whitespace that changed between two tokens. Every position the
/// module keeps is a kept token's or lies between two kept tokens whose
/// text did not change, so the two lists undo each other there; the
/// regions' members are out of the module while it moves.
fn shifts(
    diff: &TokenDiff,
    regions: &[Region],
    old: Tokens<'_>,
    new: Tokens<'_>,
) -> (Shifts, Shifts) {
    let mut forwards = Vec::new();
    let mut back = Vec::new();
    // The delta the last shift gave.
    let mut moved = 0i64;
    let mut regions = regions.iter().peekable();
    // The prefix stays and the suffix moves as its first token outside the
    // regions: the tokens Myers' diff kept between are those that may move
    // otherwise.
    for old_index in diff
        .pairs
        .iter()
        .map(|&(old_index, _)| old_index)
        .chain(diff.moving.end..diff.old_count)
    {
        while regions
            .peek()
            .is_some_and(|region| region.tokens.end <= old_index)
        {
            regions.next();
        }
        if regions
            .peek()
            .is_some_and(|region| region.tokens.contains(&old_index))
        {
            continue;
        }
        // Outside the regions every token is kept: a change lies in one.
        let Some(new_index) = diff.new_of(old_index) else {
            continue;
        };
        let from = old.tokens[old_index].span.start;
        let destination = new.tokens[new_index].span.start;
        let delta = i64::from(destination) - i64::from(from);
        if delta != moved {
            forwards.push((from, delta));
            back.push((destination, -delta));
            moved = delta;
        }
        if old_index >= diff.moving.end {
            break;
        }
    }
    (forwards, back)
}

fn side_of(class: &mut ClassDeclaration, place: SidePlace) -> Option<&mut ClassBody> {
    match place {
        SidePlace::Instance => Some(&mut class.instance_side),
        SidePlace::Class => class.class_side.as_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SplitMix64, the seeded generator the texts are drawn by.
    fn split_mix(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = *state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(state: &mut u64, bound: usize) -> usize {
        usize::try_from(split_mix(state) % u64::try_from(bound).expect("a bound"))
            .expect("an index")
    }

    const WORDS: [&str; 12] = [
        "alpha", "beta", "gamma", "(", ")", "delta", "epsilon", "zeta", "eta", "theta", "[", "]",
    ];

    fn lexed(text: &str) -> Vec<Token> {
        ns_syntax::lexer::Lexer::new(text, ns_syntax::ast::Dialect::Newspeak3)
            .run_keeping_comments()
            .tokens
    }

    /// The longest common subsequence of the two token sequences, by the
    /// comparison the diff makes.
    fn longest_common_subsequence(comparison: &Comparison<'_>) -> usize {
        let (old_count, new_count) = (comparison.old.tokens.len(), comparison.new.tokens.len());
        let mut lengths = vec![vec![0usize; new_count + 1]; old_count + 1];
        for old_index in (0..old_count).rev() {
            for new_index in (0..new_count).rev() {
                lengths[old_index][new_index] = if comparison.same(old_index, new_index) {
                    lengths[old_index + 1][new_index + 1] + 1
                } else {
                    lengths[old_index + 1][new_index].max(lengths[old_index][new_index + 1])
                };
            }
        }
        lengths[0][0]
    }

    /// Over seeded texts with up to 150 edits each: the tokens the diff
    /// keeps are a common subsequence, every other token lies in a hunk,
    /// and where the edit distance is within the cap the subsequence is a
    /// longest one, so that the hunks are the fewest tokens; past the cap,
    /// one hunk between the common prefix and suffix.
    #[test]
    fn the_diff_keeps_a_longest_common_subsequence_within_the_cap() {
        let mut state = 0x5EED_0FD1_FF00;
        let (mut within, mut past) = (0, 0);
        for _ in 0..400 {
            let words: Vec<&str> = (0..60)
                .map(|_| WORDS[below(&mut state, WORDS.len())])
                .collect();
            let mut edited = words.clone();
            for _ in 0..below(&mut state, 150) {
                let position = below(&mut state, edited.len() + 1);
                match below(&mut state, 3) {
                    0 => edited.insert(position, WORDS[below(&mut state, WORDS.len())]),
                    1 if position < edited.len() => {
                        edited.remove(position);
                    }
                    _ if position < edited.len() => {
                        edited[position] = WORDS[below(&mut state, WORDS.len())]
                    }
                    _ => {}
                }
            }
            let (old_text, new_text) = (words.join(" "), edited.join(" "));
            let (old_tokens, new_tokens) = (lexed(&old_text), lexed(&new_text));
            let old = Tokens {
                text: &old_text,
                tokens: &old_tokens,
            };
            let new = Tokens {
                text: &new_text,
                tokens: &new_tokens,
            };
            let diff = token_diff(old, new, |_| true);
            let comparison = Comparison::new(old, new);
            let kept: Vec<(usize, usize)> = (0..old_tokens.len())
                .filter_map(|old_index| {
                    diff.new_of(old_index)
                        .map(|new_index| (old_index, new_index))
                })
                .collect();
            assert!(kept.windows(2).all(|pair| pair[0].1 < pair[1].1));
            assert!(
                kept.iter()
                    .all(|&(old_index, new_index)| comparison.same(old_index, new_index))
            );
            let in_hunks_old: usize = diff.hunks.iter().map(|hunk| hunk.old.len()).sum();
            let in_hunks_new: usize = diff.hunks.iter().map(|hunk| hunk.new.len()).sum();
            assert_eq!(in_hunks_old + kept.len(), old_tokens.len());
            assert_eq!(in_hunks_new + kept.len(), new_tokens.len());
            let longest = longest_common_subsequence(&comparison);
            let distance = old_tokens.len() + new_tokens.len() - 2 * longest;
            if distance <= EDIT_DISTANCE_CAP {
                assert_eq!(kept.len(), longest, "{old_text}\n{new_text}");
                within += 1;
            } else {
                assert_eq!(diff.hunks.len(), 1, "{old_text}\n{new_text}");
                past += 1;
            }
        }
        assert!(
            within > 100 && past > 10,
            "{within} within the cap, {past} past it"
        );
    }
}
