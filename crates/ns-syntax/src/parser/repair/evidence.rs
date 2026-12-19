//! Rule 2's certain member evidence: a member's head no statement can
//! hold, found inside a group the text left open, and the lift that
//! closes the groups above the member's level before it.
//!
//! - NewspeakNext's methods are decided by their tokens: `[access] method`,
//!   a pattern, an optional return type and where clause, and `{`
//!   (`r[syntax.next.method]`), the head starting at `method` or at the
//!   access modifier directly before it.
//! - Newspeak3's are decided bottom up: a `(` group whose opener follows
//!   `=` after a message pattern holds no parenthesized expression when its
//!   top level is empty, begins with `|`, holds a `.`, a `^` at a
//!   statement's start or a certain head (`Summary::certain`), and its head
//!   starts at the shortest pattern suffix after what can end the text
//!   before it (`newspeak3_head_start`).
//! - A class's head inside an open group, `class` and its name in either
//!   dialect, is certain where its header's closer is followed by the
//!   opener of its instance side: the lift happens at that second opener.
//!
//! A lift closes the groups above the innermost entry that can hold a
//! member -- a side, the module, or a group directly inside a header, which
//! becomes the class's instance side, the header closing before it --
//! only where the text never closes them (`missing`), so a head whose
//! groups close later stays a statement. Closing a group whose own head was
//! evidence moves the closers below it before that head instead, so a run
//! of open methods closes each before the next (`Redirect`).

use super::{Before, End, Entry, Group, Pass, PlacedKind, Role};
use crate::ast::{Dialect, SidePlace};
use crate::parser::is_name;
use crate::token::{Token, TokenKind};

/// A group's top level as the pass read it, Newspeak3's classification of
/// its content.
#[derive(Clone, Copy, Debug)]
pub(super) struct Summary {
    /// Whether no token stood at its top level yet.
    empty: bool,
    begins_with_bar: bool,
    holds_dot: bool,
    /// A `^` as the group's first token or right after a `.`.
    holds_statement_caret: bool,
    /// A certain head stood at its top level.
    pub(super) holds_head: bool,
    /// Whether the last token at its top level was a `.`.
    after_dot: bool,
    /// Whether the statement being read at its top level began with `^`.
    in_return: bool,
    /// The output index of the latest `.` that ended a return statement at
    /// its top level.
    pub(super) return_ended: Option<usize>,
    /// The output index of the latest token at its top level after which
    /// no statement goes on -- a `.` that ended a return statement, or the
    /// closer of a `(` group holding statements, a body --: a head after
    /// it starts right after it.
    pub(super) head_floor: Option<usize>,
    /// The section a leading `|` opened.
    pub(super) section: Section,
}

/// The section a group's leading `|` opens, its temporaries or slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    None,
    Open,
    /// Closed by the `|` (or the leading `||`) at this index of the
    /// output.
    Closed(usize),
}

impl Summary {
    pub(super) fn new() -> Self {
        Summary {
            empty: true,
            begins_with_bar: false,
            holds_dot: false,
            holds_statement_caret: false,
            holds_head: false,
            after_dot: false,
            in_return: false,
            return_ended: None,
            head_floor: None,
            section: Section::None,
        }
    }

    /// A token other than a closer read at the group's top level, emitted at
    /// `out_index`; `return_word` for NewspeakNext's `return`, which begins
    /// a return statement as `^` does.
    pub(super) fn note(&mut self, kind: TokenKind, out_index: usize, return_word: bool) {
        let statement_start = self.empty || self.after_dot;
        match kind {
            TokenKind::Bar | TokenKind::DoubleBar if self.empty => {
                self.begins_with_bar = true;
                self.section = if kind == TokenKind::DoubleBar {
                    Section::Closed(out_index)
                } else {
                    Section::Open
                };
            }
            TokenKind::Bar | TokenKind::DoubleBar if self.section == Section::Open => {
                self.section = Section::Closed(out_index);
            }
            TokenKind::Dot => {
                self.holds_dot = true;
                if self.in_return {
                    self.return_ended = Some(out_index);
                    self.head_floor = Some(out_index);
                }
            }
            TokenKind::Caret if statement_start => {
                self.holds_statement_caret = true;
                self.in_return = true;
            }
            _ if statement_start && return_word => self.in_return = true,
            _ => {}
        }
        if statement_start && kind != TokenKind::Caret && !return_word {
            self.in_return = false;
        }
        self.empty = false;
        self.after_dot = kind == TokenKind::Dot;
    }

    /// Whether the content is one no parenthesized expression can be:
    /// empty, temporaries, statements or a return -- a method's body's
    /// content.
    pub(super) fn statements(&self) -> bool {
        self.empty || self.begins_with_bar || self.holds_dot || self.holds_statement_caret
    }

    /// Whether no parenthesized expression holds the content: a method's
    /// body, temporaries, statements, a return or a member's head.
    pub(super) fn certain(&self) -> bool {
        self.empty
            || self.begins_with_bar
            || self.holds_dot
            || self.holds_statement_caret
            || self.holds_head
    }
}

/// A class's head read inside a group, before its header, in its header
/// or awaiting its instance side's opener right after its header's
/// closer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CodeClass {
    pub(super) pending: super::skeleton::Pending,
    /// The output index of the head's first token: `class`, or its access
    /// modifier.
    pub(super) start: usize,
    pub(super) phase: CodeClassPhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CodeClassPhase {
    /// `class` and its name read; the header not yet.
    Head,
    /// The header open: the stack index of its entry and the output index
    /// of its opener.
    InHeader { index: usize, opener: usize },
    /// The header closed by its own closer, at these output indices: only
    /// the instance side's opener right after it makes the head certain.
    AwaitSide { opener: usize, closer: usize },
}

/// A lift under way: the closers of the groups above `holder` go before
/// `before`, which moves to the head of each closed group whose own head was
/// evidence; `heads` are the members the lift places, latest first.
pub(super) struct Redirect {
    pub(super) before: usize,
    pub(super) holder: usize,
    pub(super) heads: Vec<usize>,
}

/// Whether a token of this kind can end what stands before a head that
/// starts right after it: a name, a literal or a closer ending an
/// expression, a `.` ending a statement, or an opener beginning the group.
fn can_end_before(kind: TokenKind) -> bool {
    ends_operand(kind)
        || matches!(
            kind,
            TokenKind::Dot
                | TokenKind::LeftParenthesis
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
        )
}

/// Whether a token of this kind ends an operand an access modifier after
/// it would be sent to as a unary message: a name, a literal or a closer.
pub(super) fn ends_operand(kind: TokenKind) -> bool {
    is_name(kind)
        || matches!(
            kind,
            TokenKind::Number
                | TokenKind::String
                | TokenKind::Symbol
                | TokenKind::StringTail
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::RightBrace
        )
}

fn is_access(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Public | TokenKind::Protected | TokenKind::Private
    )
}

/// The output tokens a Newspeak3 head is read back over, within the group
/// whose opener is at `floor`.
struct Backward<'pass> {
    out: &'pass [Token],
    source: &'pass str,
    floor: usize,
    /// The output index of the `|` that closed the group's leading
    /// section, if one did.
    section_closer: Option<usize>,
    steps: &'pass mut usize,
}

impl Backward<'_> {
    fn kind(&self, index: usize) -> TokenKind {
        self.out[index].kind
    }

    /// How many types the token at `index` closes: a `>`, or Newspeak3's
    /// binary selector of `>`s alone, `>>`.
    fn closing_angles(&self, index: usize) -> usize {
        match self.kind(index) {
            TokenKind::GreaterThan => 1,
            TokenKind::BinarySelector => {
                let text = self.out[index].span.text(self.source);
                if text.bytes().all(|byte| byte == b'>') {
                    text.len()
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// How many types the token at `index` closes where it is a return
    /// type's `>` touching the `=` after it, Newspeak3's binary selector of
    /// `>`s and one `=`, `>=` or `>>=`.
    fn touching_angles(&self, index: usize) -> Option<usize> {
        if self.kind(index) != TokenKind::BinarySelector {
            return None;
        }
        let text = self.out[index].span.text(self.source);
        (text.len() > 1 && text.trim_start_matches('>') == "=").then(|| text.len() - 1)
    }

    /// The index of the `<` that opens the type whose last `>` is in the
    /// token at `last`, `depth` of the `>` in it closing; `None` where the
    /// walk meets a token no type holds or the group's opener first.
    ///
    /// Every token a walk back starts at -- an `=`, or a `>` touching one --
    /// stops it, so no walk passes another's start and the walks of a whole
    /// pass read each token a bounded number of times.
    fn type_start(&mut self, last: usize, depth: usize) -> Option<usize> {
        let mut depth = depth;
        let mut brackets = 0usize;
        let mut index = last;
        loop {
            *self.steps += 1;
            if index <= self.floor + 1 {
                return None;
            }
            index -= 1;
            match self.kind(index) {
                TokenKind::LessThan => {
                    depth -= 1;
                    if depth == 0 {
                        return (brackets == 0).then_some(index);
                    }
                }
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    brackets += 1;
                }
                TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    brackets = brackets.checked_sub(1)?;
                }
                TokenKind::Equals
                | TokenKind::Caret
                | TokenKind::ColonColonEquals
                | TokenKind::Class => return None,
                TokenKind::Dot if brackets == 0 => return None,
                _ if self.touching_angles(index).is_some() => return None,
                _ => depth += self.closing_angles(index),
            }
        }
    }

    /// The first index of the parameter `name [<Type>]` whose last token is
    /// at `last`.
    fn parameter_start(&mut self, last: usize) -> Option<usize> {
        let angles = self.closing_angles(last);
        let name = if angles > 0 {
            self.type_start(last, angles)?.checked_sub(1)?
        } else {
            last
        };
        (name > self.floor && is_name(self.kind(name))).then_some(name)
    }

    /// Whether the token before `start` can end what stands before a head
    /// starting at `start`: a name, a literal, a closer, a `.`, the group's
    /// opener or another opener, or the `|` closing its leading section.
    fn preceded_by_an_end(&self, start: usize) -> bool {
        let before = start - 1;
        if before < self.floor {
            return false;
        }
        let kind = self.kind(before);
        can_end_before(kind)
            || (matches!(kind, TokenKind::Bar | TokenKind::DoubleBar)
                && self.section_closer == Some(before))
    }

    /// The head starting at the pattern's first token `start`, its access
    /// modifier included where the token before the modifier ends no
    /// operand the modifier could be sent to, or where the pattern begins
    /// with an access word, which only a modifier lets name a method.
    fn with_modifier(&self, start: usize) -> usize {
        if start >= self.floor + 2
            && is_access(self.kind(start - 1))
            && (!ends_operand(self.kind(start - 2)) || is_access(self.kind(start)))
        {
            start - 1
        } else {
            start
        }
    }
}

/// The first output index of the head whose body opens at `opener`: the
/// shortest message-pattern suffix before its `=` -- a return type `^<T>`
/// read past -- whose preceding token can end what stands before it,
/// tried as a unary selector, a binary operator and its parameter, then
/// keyword parts from the last; `None` where no such suffix stands, or no
/// `=` before the opener. Where a token after which no statement goes on
/// (`head_floor`) stands before the shortest keyword suffix, no statement
/// can stand between them, so the keyword suffix that starts right after
/// it -- its access modifier included -- is the head where the parts
/// reach back to it.
pub(super) fn newspeak3_head_start(
    out: &[Token],
    source: &str,
    opener: usize,
    floor: usize,
    section_closer: Option<usize>,
    head_floor: Option<usize>,
    steps: &mut usize,
) -> Option<usize> {
    let mut walk = Backward {
        out,
        source,
        floor,
        section_closer,
        steps,
    };
    let equals = opener.checked_sub(1).filter(|equals| *equals > floor)?;
    // A return type's `>` touching the `=`, `^<T>= (`, is one token.
    let touching = if walk.kind(equals) == TokenKind::Equals {
        0
    } else {
        walk.touching_angles(equals)?
    };
    let mut last = if touching > 0 {
        let angle = walk.type_start(equals, touching)?;
        (angle >= floor + 2 && walk.kind(angle - 1) == TokenKind::Caret).then_some(angle - 2)?
    } else {
        equals - 1
    };
    if touching == 0 {
        let angles = walk.closing_angles(last);
        if angles > 0
            && let Some(angle) = walk.type_start(last, angles)
            && angle >= floor + 2
            && walk.kind(angle - 1) == TokenKind::Caret
        {
            last = angle - 2;
        }
    }
    if last <= floor {
        return None;
    }
    *walk.steps += 1;
    if is_name(walk.kind(last)) && walk.preceded_by_an_end(last) {
        return Some(walk.with_modifier(last));
    }
    if let Some(name) = walk.parameter_start(last) {
        let mut operator = name - 1;
        // `||` and the special token touching it, `||=` or `||>`, are one
        // selector the lexer reads as two tokens.
        if operator > floor + 1
            && walk.kind(operator - 1) == TokenKind::DoubleBar
            && walk.out[operator - 1].span.end == walk.out[operator].span.start
            && walk.kind(operator) != TokenKind::DoubleBar
        {
            operator -= 1;
        }
        if operator > floor
            && matches!(
                walk.kind(operator),
                TokenKind::BinarySelector
                    | TokenKind::Equals
                    | TokenKind::LessThan
                    | TokenKind::GreaterThan
                    | TokenKind::Bar
                    | TokenKind::DoubleBar
            )
            && walk.preceded_by_an_end(operator)
        {
            return Some(walk.with_modifier(operator));
        }
    }
    let after_return = head_floor
        .filter(|dot| *dot > floor && *dot < last)
        .map(|dot| dot + 1);
    let mut shortest = None;
    let mut part_end = last;
    loop {
        *walk.steps += 1;
        let Some(name) = walk.parameter_start(part_end) else {
            return shortest;
        };
        let keyword = name - 1;
        if keyword <= floor || walk.kind(keyword) != TokenKind::Keyword {
            return shortest;
        }
        if after_return == Some(keyword) {
            return Some(keyword);
        }
        if after_return == Some(keyword - 1) && is_access(walk.kind(keyword - 1)) {
            return Some(keyword - 1);
        }
        let head = walk.with_modifier(keyword);
        if walk.preceded_by_an_end(keyword) {
            match after_return {
                Some(start) if start < head => {
                    shortest.get_or_insert(head);
                }
                _ => return Some(shortest.unwrap_or(head)),
            }
        }
        let Some(end) = keyword.checked_sub(1).filter(|end| *end > floor) else {
            return shortest;
        };
        part_end = end;
    }
}

impl Pass<'_> {
    /// Whether the entry at stack index `index` is a group of the body
    /// bracket directly inside a header, which a lift makes its class's
    /// instance side.
    pub(super) fn header_group(&self, index: usize) -> bool {
        index > 0
            && self.stack[index].role == Role::Code
            && self.stack[index].group == Group::opened_by(self.body)
            && self.stack[index - 1].role == Role::Header
    }

    /// How many of the groups open at the pass's position the text never
    /// closes, `extra` more open there and the closers counted from
    /// `after`.
    fn missing_with(&self, after: usize, extra: usize) -> usize {
        (self.stack.len() - 1 + extra).saturating_sub(self.free_closers.closers_after(after))
    }

    /// The groups a lift to the innermost entry that can hold a member
    /// closes: those above it, and its header where it is a group directly
    /// inside one. Answers that entry's stack index and the count.
    fn lift_target(&self) -> (usize, usize) {
        let holder = *self.holders.last().expect("the bottom holds members");
        let groups = self.stack.len() - 1 - holder + usize::from(self.header_group(holder));
        (holder, groups)
    }

    /// Records a head the pass found certain, for the tests.
    #[cfg_attr(
        not(test),
        expect(unused_variables, reason = "only the tests read the heads")
    )]
    pub(super) fn found(&mut self, head: usize) {
        #[cfg(test)]
        self.evidence.push(head);
    }

    /// NewspeakNext's evidence by tokens at `index`, inside a group: an
    /// access modifier before `method`, or `method` with none, which begin
    /// a method's head followed by its `{` (`r[syntax.next.method]`). The
    /// head lifts where the text never closes the groups above it;
    /// otherwise its `{` is recorded, so that a later lift closing that
    /// group moves the closers below it before this head.
    pub(super) fn member_evidence(&mut self, index: usize) {
        if self.dialect() != Dialect::NewspeakNext {
            return;
        }
        let top = self.top();
        // At an object literal's own level a head is its member; inside a
        // group within it, evidence that lifts to the literal's group.
        if top.role.is_member_level() || top.object_group {
            return;
        }
        if self.lazy_evidence(index) {
            return;
        }
        let modifier = self.heads.is_access(index);
        if !modifier && !self.heads.is_word(index, "method") {
            return;
        }
        // The head starts at the access modifier directly before `method`.
        if !modifier && index > 0 && self.heads.is_access(index - 1) {
            return;
        }
        let word = if modifier { index + 1 } else { index };
        if !self.heads.is_word(word, "method") {
            return;
        }
        self.steps += 1;
        let Some(until) = self
            .heads
            .member_head_end(index, &self.free_closers, &mut self.steps)
        else {
            return;
        };
        let opener = until + 1;
        // Inside a group a head's tokens stand together: a closer between
        // them that closes no bracket the head opened -- its types' --
        // closes a group or is the parser's. The walk reads each head's
        // tokens once.
        if self.kind(opener) != TokenKind::LeftBrace {
            return;
        }
        let mut depth = 0usize;
        for position in index..opener {
            self.steps += 1;
            let kind = self.kind(position);
            if Group::opened_by(kind).is_some() {
                depth += 1;
            } else if Group::closed_by(kind).is_some() {
                let Some(inner) = depth.checked_sub(1) else {
                    return;
                };
                depth = inner;
            }
        }
        if depth > 0 {
            return;
        }
        let head = self.out.len();
        self.found(head);
        let (holder, groups) = self.lift_target();
        let missing = match self.free_closers.partner(opener) {
            Some(closer) => self.missing_with(closer + 1, 0),
            None => self.missing_with(opener + 1, 1),
        };
        if groups > 0 && missing >= groups {
            self.lift(head, holder, false);
        } else {
            self.pending_evidence = Some((opener, head));
        }
    }

    /// NewspeakNext's lazy slot prefix at `index` inside a group, the
    /// slot's name followed by its `=` or its type's `<`: a member, which
    /// lifts where the text never closes the groups above it. Answers
    /// whether it lifted.
    fn lazy_evidence(&mut self, index: usize) -> bool {
        if !self.heads.lazy_prefix_starts(index) {
            return false;
        }
        let Some(name) = self.heads.lazy_prefix_name(index, |position| position + 1) else {
            return false;
        };
        if !matches!(self.kind(name + 1), TokenKind::Equals | TokenKind::LessThan) {
            return false;
        }
        self.steps += 1;
        let (holder, groups) = self.lift_target();
        if groups == 0 || self.missing_with(index, 0) < groups {
            return false;
        }
        let head = self.out.len();
        self.found(head);
        self.lift(head, holder, false);
        true
    }

    /// A class's head inside a group whose instance side's opener, at
    /// `index`, follows its header's closer: the head is certain, and lifts
    /// where the text never closes the groups above it, the header placed
    /// and the class's skeleton read on at the member level.
    pub(super) fn class_evidence(&mut self, index: usize, class: CodeClass) {
        let CodeClassPhase::AwaitSide { opener, closer } = class.phase else {
            return;
        };
        self.found(class.start);
        self.top_mut().summary.holds_head = true;
        self.top_mut().code_class = None;
        let (holder, groups) = self.lift_target();
        if groups == 0 || self.missing_with(index + 1, 1) < groups {
            return;
        }
        self.lift(class.start, holder, true);
        let header = self.place(PlacedKind::Header, opener);
        self.placements[header].end = Some(End::Out(closer));
        let top_level = self.top().role == Role::Root;
        self.top_mut().class = Some(super::skeleton::Pending {
            state: super::skeleton::ClassState::AwaitInstanceSide,
            top_level,
            equals: 0,
            patterns: super::skeleton::ClausePatterns::default(),
            head: super::skeleton::ClassHead::default(),
        });
    }

    /// Closes the groups above `holder` before the head at output index
    /// `head` -- or before the heads of the groups it closes whose own
    /// head was evidence -- and places the heads as members of the holder,
    /// `head` itself where `place_head` says.
    fn lift(&mut self, head: usize, holder: usize, place_head: bool) {
        self.redirect = Some(Redirect {
            before: head,
            holder,
            heads: if place_head { vec![head] } else { Vec::new() },
        });
        self.run_redirect();
    }

    /// Runs the lift under way to its holder.
    pub(super) fn run_redirect(&mut self) {
        let Some(holder) = self.redirect.as_ref().map(|redirect| redirect.holder) else {
            return;
        };
        while self.stack.len() - 1 > holder {
            self.close_top(Before::NextMember);
        }
        self.complete_redirect();
    }

    /// Ends the lift under way, its holder the top: a group directly inside
    /// a header becomes the class's instance side, the header closing
    /// before it, and the lifted heads become the holder's members.
    pub(super) fn complete_redirect(&mut self) {
        let Some(redirect) = self.redirect.take() else {
            return;
        };
        debug_assert_eq!(self.stack.len() - 1, redirect.holder);
        if self.header_group(redirect.holder) {
            self.header_group_becomes_instance_side();
        }
        if !matches!(self.top().role, Role::Side(_)) {
            return;
        }
        let mut heads = redirect.heads;
        heads.reverse();
        debug_assert!(heads.windows(2).all(|pair| pair[0] < pair[1]));
        for head in heads {
            if let Some(member) = self.top().member {
                self.placements[member].end = Some(End::Out(head));
            }
            let member = self.place(PlacedKind::Member, head);
            self.top_mut().member = Some(member);
        }
        let top = self.top_mut();
        top.head_until = None;
        top.pattern_start = None;
    }

    /// The group on top, directly inside a header, becomes its class's
    /// instance side: the header closes with a synthetic closer before the
    /// group's opener (rule 3's header end).
    fn header_group_becomes_instance_side(&mut self) {
        self.steps += 1;
        let mut group = self.stack.pop().expect("the group inside the header");
        let index = self.stack.len();
        if let Some(kind) = group.group {
            self.open_of[kind.slot()].pop();
        }
        if self.holders.last() == Some(&index) {
            self.holders.pop();
        }
        let noun = self.group_noun(self.top());
        let rule = self.rule_of(self.top());
        let recorded = self.insertions.len();
        let header = self.pop(End::Synthetic(recorded));
        let closer = header.group.expect("a header is a group").closer();
        self.insertions.push(super::Insertion {
            index: group.out_index,
            kind: closer,
        });
        let spelling = header.group.map_or(")", Group::closer_spelling);
        self.diagnostics.push((
            group.out_index,
            Some(recorded),
            crate::diagnostic::Diagnostic::refusal(
                self.out[group.out_index].span,
                format!("expected `{spelling}` to close {noun} before the instance side"),
                rule,
            ),
        ));
        self.top_mut().class = None;
        group.role = Role::Side(SidePlace::Instance);
        group.top_level = header.top_level;
        group.placed = Some(self.place(PlacedKind::InstanceSide, group.out_index));
        let index = self.stack.len();
        if let Some(kind) = group.group {
            self.open_of[kind.slot()].push(index);
        }
        self.instance_sides.push(index);
        self.holders.push(index);
        self.stack.push(group);
    }

    /// What a group the pass closed tells: its Newspeak3 classification,
    /// for the tests, and its own head where that was evidence -- a
    /// Newspeak3 `(` whose content is certain and whose head reads back,
    /// or a NewspeakNext body whose head's lift was refused. Inside a lift,
    /// the closers below it go before that head; otherwise a Newspeak3
    /// head starts a lift where the text, from `after` on, never closes
    /// the groups above it.
    pub(super) fn after_close(&mut self, entry: &Entry, end: End, after: usize) {
        #[cfg(test)]
        if entry.group == Some(Group::Parenthesis)
            && let Some(opener) = entry.opener
        {
            self.group_classes.push((opener, entry.summary.certain()));
        }
        if self.lazy_ended_by(entry, end) {
            return;
        }
        let Some(head) = self.own_head(entry) else {
            return;
        };
        self.top_mut().summary.holds_head = true;
        // NewspeakNext's heads were found at their tokens.
        if self.dialect() == Dialect::Newspeak3 {
            self.found(head);
        }
        if let Some(redirect) = &mut self.redirect {
            redirect.before = head;
            redirect.heads.push(head);
            self.place_body(entry.out_index, end);
            return;
        }
        if self.dialect() != Dialect::Newspeak3 {
            return;
        }
        let (holder, groups) = self.lift_target();
        if groups == 0 || self.missing_with(after, 0) < groups {
            return;
        }
        self.place_body(entry.out_index, end);
        self.redirect = Some(Redirect {
            before: head,
            holder,
            heads: vec![head],
        });
    }

    /// Newspeak3's lazy slot whose `.` the text lost: a certain group at
    /// its side's level after `pattern =` is a method's body, whose head
    /// ends the slot and begins a member. Answers whether it did.
    fn lazy_ended_by(&mut self, entry: &Entry, end: End) -> bool {
        let parent = self.top();
        if self.dialect() != Dialect::Newspeak3
            || entry.role != Role::Code
            || entry.group != Some(Group::Parenthesis)
            || !parent.lazy
            || !matches!(parent.role, Role::Side(_))
            || !entry.summary.certain()
        {
            return false;
        }
        let floor = parent.out_index;
        let Some(head) = newspeak3_head_start(
            &self.out,
            self.heads.source,
            entry.out_index,
            floor,
            None,
            None,
            &mut self.steps,
        ) else {
            return false;
        };
        if let Some(member) = self.top().member {
            self.placements[member].end = Some(End::Out(head));
        }
        let member = self.place(PlacedKind::Member, head);
        self.place_body(entry.out_index, end);
        let top = self.top_mut();
        top.lazy = false;
        top.member = Some(member);
        true
    }

    /// The head of the group `entry`, just popped, where it was evidence.
    fn own_head(&mut self, entry: &Entry) -> Option<usize> {
        if entry.role != Role::Code {
            return None;
        }
        match self.dialect() {
            Dialect::NewspeakNext => entry.evidence_head,
            Dialect::Newspeak3 => {
                let parent = self.top();
                if entry.group != Some(Group::Parenthesis)
                    || parent.role.is_member_level()
                    || !entry.summary.certain()
                {
                    return None;
                }
                // A class's header read inside the group is no method's body.
                if parent.code_class.is_some_and(|class| {
                    matches!(class.phase, CodeClassPhase::AwaitSide { opener, .. } if opener == entry.out_index)
                }) {
                    return None;
                }
                let floor = parent.out_index;
                let section_closer = match parent.summary.section {
                    super::evidence::Section::Closed(closer) => Some(closer),
                    _ => None,
                };
                newspeak3_head_start(
                    &self.out,
                    self.heads.source,
                    entry.out_index,
                    floor,
                    section_closer,
                    parent.summary.head_floor,
                    &mut self.steps,
                )
            }
        }
    }

    /// Places a lifted head's group as its method's body.
    fn place_body(&mut self, opener: usize, end: End) {
        let body = self.place(PlacedKind::Body, opener);
        self.placements[body].end = Some(end);
    }

    /// A class's head read inside a group at `index`: `class` and its
    /// name, outside an object literal, the head starting at `class` or at
    /// the access modifier before it -- in Newspeak3 only where the token
    /// before can end what stands before it or is a message's selector
    /// whose argument the text lost, the modifier only where the token
    /// before the modifier ends no operand. Only the class's skeleton read
    /// on -- a header and a side in a row, which no expression is -- makes
    /// the head evidence.
    pub(super) fn code_class_head(&mut self, index: usize) {
        if self.top().in_object {
            return;
        }
        let name = index + 1;
        if !is_name(self.kind(name)) {
            return;
        }
        let length = self.out.len();
        let kind_at = |position: usize| self.out[position].kind;
        let floor = self.top().out_index;
        let start = match self.dialect() {
            Dialect::NewspeakNext => {
                if length > floor + 1 && is_access(kind_at(length - 1)) {
                    length - 1
                } else {
                    length
                }
            }
            Dialect::Newspeak3 => {
                if length == 0 {
                    return;
                }
                let before = kind_at(length - 1);
                if is_access(before) && length >= floor + 2 && !ends_operand(kind_at(length - 2)) {
                    length - 1
                } else if can_end_before(before)
                    || matches!(before, TokenKind::Keyword | TokenKind::BinarySelector)
                {
                    length
                } else {
                    return;
                }
            }
        };
        let head = self
            .heads
            .class_head(name, &self.free_closers, &mut self.steps);
        self.top_mut().code_class = Some(CodeClass {
            pending: super::skeleton::Pending {
                state: super::skeleton::ClassState::Head,
                top_level: false,
                equals: 0,
                patterns: super::skeleton::ClausePatterns::default(),
                head,
            },
            start,
            phase: CodeClassPhase::Head,
        });
    }
}
