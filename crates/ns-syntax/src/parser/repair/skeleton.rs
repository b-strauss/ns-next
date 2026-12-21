//! Rule 3's vocabulary: the roles of the groups the pass holds open, the
//! state of a class it reads (`r[syntax.class-declaration]`, §6), and the
//! side level's token tests for a member's head.

use super::free_closers::{FreeClosers, Nesting};
use crate::ast::{Dialect, SidePlace};
use crate::parser::is_name;
use crate::token::{Token, TokenKind};

/// What an entry of the pass's stack is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// The module level, below everything.
    Root,
    /// A class's side, or the side the pass starts in.
    Side(SidePlace),
    /// A class's header, `( | slots | initializer )`.
    Header,
    /// A method's body.
    Body,
    /// Any other group: a parenthesis, a block, a closure, a tuple, a
    /// type's group or an interpolation.
    Code,
}

impl Role {
    /// Whether members stand directly in the entry.
    pub(super) fn is_member_level(self) -> bool {
        matches!(self, Role::Root | Role::Side(_))
    }
}

/// Where the class whose head the pass read last at a member level stands
/// in its skeleton: `class` and its name, the header open (carried by the
/// header's entry), awaiting the instance side, the instance side open
/// (carried by its entry), awaiting the class side, the class side open
/// (carried by its entry); after that it is done and no state is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassState {
    /// `class Name` read; the header's opener not yet.
    Head,
    /// The header closed: only the instance side's opener may follow.
    AwaitInstanceSide,
    /// The instance side closed: a `:` and the class side's opener may
    /// follow, `colon` saying whether the `:` was read.
    AwaitClassSide { colon: bool },
}

/// A class the pass reads at a member level, before or between its
/// groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    pub(super) state: ClassState,
    /// Whether the class is the module's, at the module level: nothing may
    /// follow it but its class side and the end of the input.
    pub(super) top_level: bool,
    /// The reader of the class's head in the pass's table
    /// (`ClassReader`), while its state is `ClassState::Head` and no
    /// skeleton was counted for the class (`Skeleton::count`).
    pub(super) reader: Option<usize>,
}

/// How a class's superclass clause and mixin applications read `<` and
/// `>`, for `ClassReader`: a `<` where an
/// operand is expected -- not after one, nor after the `<-:` that begins
/// an asynchronous message -- opens a pattern literal, `<_>`, and a `>`,
/// or Newspeak3's leading `>`s of a binary selector, closes the ones open
/// (`r[syntax.closing-angle]`), the operand ending there where the token
/// is `>`s alone; every other is an operator, Newspeak3's `<` and `>` in
/// the run of special tokens touching a `||` among them, `||<`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) struct ClausePatterns {
    /// How many pattern literals are open.
    pub(super) open: usize,
    /// The reader's position right after the `>` that closed a pattern
    /// literal last: an operand ends there.
    closed: Option<usize>,
    /// The input position after Newspeak3's run of special tokens
    /// touching a `||`, which is the `||`'s operator.
    operator_until: usize,
}

impl ClausePatterns {
    /// Whether an operand ends right before the reader's `position`,
    /// `previous` the kind of the token before it: a `>` only where it
    /// closed a pattern literal, a name, a literal or a closer otherwise.
    pub(super) fn operand_ended(&self, position: usize, previous: Option<TokenKind>) -> bool {
        self.closed == Some(position) || previous.is_some_and(super::evidence::ends_operand)
    }

    /// Whether the input position `index` lies in Newspeak3's run of
    /// special tokens touching a `||` after it, the `||`'s operator.
    pub(super) fn in_operator(&self, index: usize) -> bool {
        index < self.operator_until
    }

    /// Reads the clause's token at the input position `index`, `previous`
    /// the kind of the token before it and `position` the reader's
    /// position of the token, `position + 1` the one after it.
    pub(super) fn read(
        &mut self,
        heads: &mut Heads<'_>,
        index: usize,
        position: usize,
        previous: Option<TokenKind>,
        steps: &mut usize,
    ) {
        let kind = heads.kind(index);
        if heads.dialect == Dialect::Newspeak3 {
            if index < self.operator_until {
                return;
            }
            if kind == TokenKind::DoubleBar {
                self.operator_until = heads.touching_end(index + 1, steps);
                return;
            }
        }
        let operand = self.operand_ended(position, previous)
            || previous == Some(TokenKind::EventualSendOperator);
        // Newspeak3's leading `>`s of a binary selector close patterns, as
        // they close types: `>>` two, `>=` one, its `=` the operator after
        // the operand.
        let (angles, whole) = match kind {
            TokenKind::GreaterThan => (1, true),
            TokenKind::BinarySelector if heads.dialect == Dialect::Newspeak3 => {
                let text = heads.tokens[index].span.text(heads.source);
                let angles = text.bytes().take_while(|byte| *byte == b'>').count();
                (angles, angles == text.len())
            }
            _ => (0, false),
        };
        if kind == TokenKind::LessThan {
            if !operand {
                self.open = self.open.saturating_add(1);
            }
        } else if angles > 0 && self.open > 0 {
            let closed = angles.min(self.open);
            self.open -= closed;
            if whole && closed == angles {
                self.closed = Some(position + 1);
            }
        }
    }
}

/// Where a class's head reads what: its name, type parameters, factory
/// pattern and where clause before `pattern_end`, and from `clause` on its
/// superclass clause and its mixin applications, expressions in which a
/// `<` or a `>` is an operator and no type's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) struct ClassHead {
    pub(super) pattern_end: usize,
    pub(super) clause: Option<usize>,
}

/// The one reader of a class's head, which a class's skeleton
/// (`Skeleton::count`), the pass at a member level and a code group's
/// class take: each hands it the head's tokens and groups as it passes
/// them, so that it reads the head as they see it, and asks it whether
/// a group of the body bracket opens the header.
///
/// No group inside the factory's pattern, where clause included, is the
/// header. In the clause a `<` where an operand is expected opens a
/// pattern literal and a `>` closes one, every other `<` and `>` is an
/// operator, as are a `|`, a `||`, an `=` and every token of Newspeak3's
/// run touching a `||` that stand after an operand's end or after the
/// `<-:` of an asynchronous message (`ClausePatterns`). A group after an
/// operator, a keyword, a `<-:` or a binary selector that closed no
/// pattern literal is the clause's argument, one after a `:` a class
/// side's or a block's, a group inside a pattern
/// literal the literal's, and a NewspeakNext object literal where an
/// operand is expected holds its own groups -- its header, its instance
/// side and a class side after a `:` -- its clause read as a class's
/// (`r[syntax.next.object-literal]`); every other group of the body
/// bracket is the header. Newspeak3's group right after the class's `=`
/// is the header but where a second `=` read the head with a binary
/// factory and a third group follows the one after it: `class A = p = (
/// 1 ) ( x ) ( )` reads the clause `p = ( 1 )`.
///
/// A clause group is the header unless something makes it an argument,
/// rather than only after an operand's end: on text `parse` accepts the
/// two agree, and on refused text a stray token before the header,
/// `class A = | ( | x | ) ( )`, leaves it the header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ClassReader {
    /// The input position of the class's name.
    name: usize,
    /// The class's own head, then the object literals open in it.
    frames: Vec<ReadFrame>,
    /// How many `=` the class's own head read.
    equals: u8,
    /// How many tokens and groups the reader was handed: the position a
    /// pattern literal's close and an operator's end are kept in, since a
    /// closer the pass drops is handed to no reader.
    count: usize,
}

/// A head the reader reads: the class's own, or an object literal's,
/// `object [extends clause] { … } { … } [: { … }]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReadFrame {
    pattern_end: usize,
    clause: Option<usize>,
    patterns: ClausePatterns,
    /// The reader's position after the clause's token read last as an
    /// operator, whose argument a group there is.
    operator_end: Option<usize>,
    /// The kind of the token read last, a group's closer's for a group.
    previous: Option<TokenKind>,
    /// Its input position, the opener's for a group.
    previous_position: usize,
    /// An object literal's: how many of its class body's groups were read
    /// -- its header, its instance side, its class side.
    object: Option<u8>,
}

impl ReadFrame {
    fn new(pattern_end: usize, clause: Option<usize>, object: bool) -> Self {
        ReadFrame {
            pattern_end,
            clause,
            patterns: ClausePatterns::default(),
            operator_end: None,
            previous: None,
            previous_position: 0,
            object: object.then_some(0),
        }
    }

    fn in_clause(&self, position: usize) -> bool {
        self.clause.is_some_and(|clause| position >= clause)
    }

    /// Whether what the frame read last awaits an operand at the reader's
    /// `count`: a keyword, a `<-:`, a binary selector that closed no
    /// pattern literal or, in the clause, an operator -- or makes a group
    /// no header: after a `:` it is a class side's or a block's.
    fn awaits_argument(&self, input: usize, count: usize) -> bool {
        match self.previous {
            Some(TokenKind::Keyword | TokenKind::EventualSendOperator | TokenKind::Colon) => true,
            // A binary selector of `>`s that closed pattern literals ends
            // an operand.
            Some(TokenKind::BinarySelector) => !self.patterns.operand_ended(count, self.previous),
            _ => self.in_clause(input) && self.operator_end == Some(count),
        }
    }
}

impl ClassReader {
    /// A reader of the head of the class whose name is at `name`.
    pub(super) fn new(
        heads: &mut Heads<'_>,
        name: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Self {
        let head = heads.class_head(name, closers, steps);
        let mut frame = ReadFrame::new(head.pattern_end, head.clause, false);
        frame.previous = Some(heads.kind(name));
        frame.previous_position = name;
        ClassReader {
            name,
            frames: vec![frame],
            equals: 0,
            count: 0,
        }
    }

    /// How many `=` the class's own head read: Newspeak3's header follows
    /// the class's `=`.
    pub(super) fn equals(&self) -> u8 {
        self.equals
    }

    /// Reads the head's token at the input position `position`, which is
    /// neither an opener nor a closer, and answers whether it is the
    /// `object` of an object literal, whose groups the reader takes as the
    /// literal's.
    pub(super) fn token(
        &mut self,
        heads: &mut Heads<'_>,
        closers: &FreeClosers,
        position: usize,
        steps: &mut usize,
    ) -> bool {
        if position <= self.name {
            return false;
        }
        let kind = heads.kind(position);
        // A literal's class body ends at what is none of it; a `:` before
        // its class side stays in it.
        while let Some(read) = self.frames.last().and_then(|frame| frame.object) {
            if read == 0 {
                break;
            }
            if read == 2 && kind == TokenKind::Colon {
                self.read_last(kind, position);
                self.count += 1;
                return false;
            }
            self.end_literal(position);
        }
        if kind == TokenKind::Equals && self.frames.len() == 1 {
            self.equals = self.equals.saturating_add(1);
        }
        let index = self.count;
        self.count += 1;
        let Some(&frame) = self.frames.last() else {
            return false;
        };
        if frame.in_clause(position) || frame.object.is_some() {
            // An object literal stands where an operand is expected;
            // elsewhere `object` names a class, `extends object { }`.
            if heads.object_literal_at(position, closers) && frame.awaits_argument(position, index)
            {
                let next = closers.next_non_closer(position + 1);
                let clause = heads.is_word(next, "extends").then_some(next + 1);
                let mut literal = ReadFrame::new(position + 1, clause, true);
                literal.previous = Some(kind);
                literal.previous_position = position;
                self.frames.push(literal);
                return true;
            }
            let previous = frame.previous;
            let operator = matches!(
                kind,
                TokenKind::LessThan
                    | TokenKind::GreaterThan
                    | TokenKind::Bar
                    | TokenKind::DoubleBar
                    | TokenKind::Equals
            );
            // A `>` that closes a pattern literal ends an operand.
            let closes_pattern = kind == TokenKind::GreaterThan
                && frame.patterns.open > 0
                && !frame.patterns.in_operator(position);
            let mut updated = frame;
            if operator
                && !closes_pattern
                && (frame.patterns.operand_ended(index, previous)
                    || previous == Some(TokenKind::EventualSendOperator)
                    || frame.patterns.in_operator(position))
            {
                updated.operator_end = Some(index + 1);
            }
            if matches!(
                kind,
                TokenKind::LessThan
                    | TokenKind::GreaterThan
                    | TokenKind::BinarySelector
                    | TokenKind::DoubleBar
            ) {
                updated
                    .patterns
                    .read(heads, position, index, previous, steps);
            }
            if let Some(top) = self.frames.last_mut() {
                *top = updated;
            }
        }
        self.read_last(kind, position);
        false
    }

    /// Whether the group of the body bracket opening at the input position
    /// `position` is the class's header.
    pub(super) fn opens_header(
        &self,
        heads: &Heads<'_>,
        closers: &FreeClosers,
        position: usize,
    ) -> bool {
        match self.frames.as_slice() {
            [frame] => {
                heads.kind(position) == heads.dialect.brackets().body.open
                    && self.opens(heads, closers, frame, position)
            }
            _ => false,
        }
    }

    /// Reads a group of the head that opened at the input position
    /// `opener`, `after` the input position of the first token after it.
    pub(super) fn group(
        &mut self,
        heads: &Heads<'_>,
        closers: &FreeClosers,
        opener: usize,
        after: usize,
    ) {
        let kind = heads.kind(opener);
        while let Some(&frame) = self.frames.last() {
            let Some(read) = frame.object else {
                break;
            };
            // The literal's header after its head, then its instance side,
            // then a class side after a `:`.
            let own = kind == TokenKind::LeftBrace
                && match read {
                    0 => self.opens(heads, closers, &frame, opener),
                    1 => true,
                    _ => frame.previous == Some(TokenKind::Colon),
                };
            if own {
                self.count += 1;
                let read = read + 1;
                if read == 3 || (read == 2 && !class_side_follows(heads, closers, after)) {
                    self.end_literal(opener);
                } else if let Some(top) = self.frames.last_mut() {
                    top.object = Some(read);
                    top.previous = Some(TokenKind::RightBrace);
                    top.previous_position = opener;
                }
                return;
            }
            if read == 0 {
                break;
            }
            // A literal's class body ends at what is none of it.
            self.end_literal(opener);
        }
        self.count += 1;
        let closer = super::Group::opened_by(kind).map(super::Group::closer);
        self.read_last(closer.unwrap_or(TokenKind::RightParenthesis), opener);
    }

    /// Whether the group of the body bracket at `position` opens the head
    /// `frame` reads.
    fn opens(
        &self,
        heads: &Heads<'_>,
        closers: &FreeClosers,
        frame: &ReadFrame,
        position: usize,
    ) -> bool {
        if position < frame.pattern_end || frame.patterns.open > 0 {
            return false;
        }
        let class_equals = frame
            .clause
            .is_none_or(|clause| frame.previous_position + 1 == clause);
        if heads.dialect == Dialect::Newspeak3
            && frame.object.is_none()
            && frame.previous == Some(TokenKind::Equals)
            && class_equals
        {
            if self.equals <= 1 {
                return true;
            }
            // Both of §6's readings: the factory's ends at its instance
            // side, the group after this one, and nothing may follow that
            // but a class side's `:`, so a third group in a row makes the
            // clause `p = ( … )` and the next group the header.
            let body = heads.dialect.brackets().body.open;
            let Some(closer) = closers.partner(position) else {
                return true;
            };
            if heads.kind(closer + 1) != body {
                return false;
            }
            return closers
                .partner(closer + 1)
                .is_none_or(|second| heads.kind(second + 1) != body);
        }
        !frame.awaits_argument(position, self.count)
    }

    /// The innermost object literal ended before the input position
    /// `position`: an operand of the head it stands in.
    fn end_literal(&mut self, position: usize) {
        self.frames.pop();
        self.read_last(TokenKind::RightBrace, position);
    }

    fn read_last(&mut self, kind: TokenKind, position: usize) {
        if let Some(frame) = self.frames.last_mut() {
            frame.previous = Some(kind);
            frame.previous_position = position;
        }
    }
}

/// Whether an object literal's class side, `: {`, follows at the input
/// position `after`.
fn class_side_follows(heads: &Heads<'_>, closers: &FreeClosers, after: usize) -> bool {
    let colon = closers.next_non_closer(after);
    heads.kind(colon) == TokenKind::Colon
        && heads.kind(closers.next_non_closer(colon + 1)) == TokenKind::LeftBrace
}

/// The groups of a class's skeleton, by their openers' input positions,
/// counted from the end of the class's extent (`Skeleton::count`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Skeleton {
    pub(super) header: Option<usize>,
    pub(super) instance_side: Option<usize>,
    pub(super) class_side: Option<usize>,
}

impl Skeleton {
    /// The opener of the skeleton's last group: past it, the class awaits
    /// nothing its extent holds.
    pub(super) fn last(&self) -> usize {
        self.class_side
            .or(self.instance_side)
            .or(self.header)
            .unwrap_or(0)
    }

    /// The role of the group of the body bracket opening at `opener`, if
    /// it is one of the skeleton's.
    pub(super) fn role_at(&self, opener: usize) -> Option<Role> {
        if self.header == Some(opener) {
            Some(Role::Header)
        } else if self.instance_side == Some(opener) {
            Some(Role::Side(SidePlace::Instance))
        } else if self.class_side == Some(opener) {
            Some(Role::Side(SidePlace::Class))
        } else {
            None
        }
    }

    /// The skeleton of the class whose name is at `name` -- or, with none,
    /// of the class whose head the module's level lost, read from the
    /// level's start --, counted from the end of its extent, where the text
    /// closes that extent: the module's class and a class nested in a side
    /// take this one rule (`r[syntax.class-declaration]`, §6).
    ///
    /// The extent runs from the name over the class's level, each group
    /// jumped from its opener to its partner, to the level's end -- the end
    /// of input at the module's level, `level_end`, the closer of the side
    /// the class stands in, otherwise -- or to where the next member
    /// begins: another class's head anywhere; once a group of the skeleton
    /// was read, any member's head by the side level's token test
    /// (`Heads::member_head_at`), since no clause goes on past its header;
    /// past an instance side, a group of the body bracket after other
    /// tokens and no `:`, a method's body; after a class side, the next
    /// class side's candidate; and before the skeleton, a `.` in a named
    /// class's head, as a body-less declaration's, `class C = S <: M.`
    /// (§6.2), ends it. Where the extent
    /// ends early, the rest of its level must reach the level's end as
    /// well, `Heads::level_stop`. The extent closes where every group it
    /// opens has a partner within it, no closer but `level_end` stands at
    /// its level, and no bracket from the name to the end of input shifts
    /// the pairs around it (`FreeClosers::pairs_hold_from`): an opener the
    /// text never closes, or a closer no opener takes, pairs the extent's
    /// groups otherwise than rule 1 does. Tokens that begin no member after
    /// the last candidate, up to the level's end, leave the level with no
    /// group of the class, which no count describes. Otherwise there is no
    /// skeleton to count and the pass reads the head token by token
    /// (`ClassReader`). A closer of another kind inside a group, whose
    /// opener a damage took, is rule 1's to drop or the parser's to skip;
    /// where the pass still closes a group otherwise than the text pairs
    /// it, the skeletons of the classes nested in a side forget their count
    /// (`Pass::pop`).
    ///
    /// The class's reader classifies the groups of its head up to the first
    /// of the skeleton: a clause's argument, an object literal's own group,
    /// a group inside the factory's pattern -- or a candidate for the
    /// skeleton, as `ClassReader::opens_header` answers. From the first
    /// candidate on, every group of the body bracket is one, a class side's
    /// where a `:` stands between it and the one before: nothing but the
    /// skeleton follows the header, so a token there that cannot stand
    /// there moves no group. The instance side is the last candidate, or
    /// the one before a class side's; the header the candidate before the
    /// instance side; three candidates and no `:`, the first holding no
    /// parenthesized expression (`no_expression`), are a header, an
    /// instance side and a class side that lost its colon; and a lone
    /// candidate, empty or beginning with a slot section's `|` or `||`, is
    /// a header whose instance side is missing, as `parse` reads it.
    ///
    /// The work is one step a token of the extent's level and one a group
    /// jumped, beside the head tests and the level's stops, which `Heads`
    /// decides once a position, and the group test (`no_expression`),
    /// reading the top level of the third candidate from the end once, so
    /// that a token is read by at most the test of the class whose
    /// candidate holds it: extents of one level are
    /// disjoint, each ending at the next member, and an extent that meets a
    /// closer of a deeper or shallower level than its own ends there, so
    /// that no token is walked by two extents and the count adds a bounded
    /// number of steps a token to the pass. Whether the pairs hold is one
    /// lookup of a count the pass's walk back over the tokens wrote.
    pub(super) fn count(
        heads: &mut Heads<'_>,
        closers: &FreeClosers,
        name: Option<usize>,
        level_end: Option<usize>,
        steps: &mut usize,
    ) -> Option<Skeleton> {
        let body = heads.dialect.brackets().body.open;
        // A head that lost its `class` and name has no clause to read: its
        // every group of the body bracket is a candidate.
        let mut reader = name.map(|name| ClassReader::new(heads, name, closers, steps));
        // Each candidate's opener, and whether a `:` stands between it and
        // the one before.
        let mut candidates: Vec<(usize, bool)> = Vec::new();
        let mut colon = false;
        let mut any_colon = false;
        // Whether a token or a group stands since the last candidate.
        let mut since_last = false;
        let start = name.map_or(0, |name| name + 1);
        let mut position = start;
        let level_stop = level_end.unwrap_or(heads.tokens.len());
        loop {
            *steps += 1;
            if position == level_stop {
                // Tokens after the last candidate up to the level's end
                // are no member's: the level ends with no group of the
                // class, which the candidates do not describe.
                if since_last && !candidates.is_empty() {
                    return None;
                }
                break;
            }
            let kind = heads.kind(position);
            // Past an instance side, only a class side goes on: after a
            // `:`, or right after it where the `:` was lost.
            let past_sides = kind == body && candidates.len() >= 2 && since_last && !colon;
            // A `.` in a named class's head before the skeleton ends it,
            // as it ends the head the pass reads token by token: a
            // body-less declaration's, `class C = S <: M.` (§6.2).
            let body_less = kind == TokenKind::Dot && reader.is_some() && candidates.is_empty();
            if past_sides
                || body_less
                || heads.class_head_starts(position)
                || (!candidates.is_empty() && heads.member_head_at(position, closers, steps))
            {
                // The level must close past the extent too, so that the
                // pass pairs the extent's groups as the text does.
                if heads.level_stop(closers, position, steps) != Some(level_stop) {
                    return None;
                }
                break;
            }
            if super::Group::opened_by(kind).is_some() {
                let closer = closers.partner(position)?;
                let candidate = kind == body
                    && (!candidates.is_empty()
                        || reader
                            .as_ref()
                            .is_none_or(|reader| reader.opens_header(heads, closers, position)));
                since_last = !candidate;
                if candidate {
                    candidates.push((position, colon));
                    colon = false;
                } else if candidates.is_empty() {
                    if let Some(reader) = &mut reader {
                        reader.group(heads, closers, position, closer + 1);
                    }
                    colon = false;
                }
                position = closer + 1;
                // A class side ends the class.
                if candidate
                    && candidates.len() >= 2
                    && candidates
                        .last()
                        .is_some_and(|(_, after_colon)| *after_colon)
                {
                    if heads.level_stop(closers, position, steps) != Some(level_stop) {
                        return None;
                    }
                    break;
                }
                continue;
            }
            if super::Group::closed_by(kind).is_some() || kind == TokenKind::EndOfInput {
                return None;
            }
            if kind == TokenKind::Colon {
                colon = true;
                any_colon = true;
            }
            since_last = true;
            if candidates.is_empty()
                && let Some(reader) = &mut reader
            {
                reader.token(heads, closers, position, steps);
            }
            position += 1;
        }
        // No bracket from the name on shifts the pairs around it, which
        // would pair the extent's groups otherwise than rule 1 does.
        if !closers.pairs_hold_from(start) {
            return None;
        }
        let &(last, before_last) = candidates.last()?;
        if candidates.len() == 1
            && closers.partner(last).is_some_and(|closer| {
                closer == last + 1
                    || matches!(heads.kind(last + 1), TokenKind::Bar | TokenKind::DoubleBar)
            })
        {
            return Some(Skeleton {
                header: Some(last),
                instance_side: None,
                class_side: None,
            });
        }
        let from_end = |back: usize| {
            candidates
                .len()
                .checked_sub(back)
                .map(|index| candidates[index].0)
        };
        // Three candidates and no `:`: a header that holds no expression
        // makes the last a class side that lost its colon rather than the
        // first a group before the header.
        if !any_colon
            && candidates.len() >= 3
            && from_end(3).is_some_and(|first| no_expression(heads, closers, first, steps))
        {
            return Some(Skeleton {
                header: from_end(3),
                instance_side: from_end(2),
                class_side: Some(last),
            });
        }
        Some(if before_last && candidates.len() >= 2 {
            Skeleton {
                header: from_end(3),
                instance_side: from_end(2),
                class_side: Some(last),
            }
        } else {
            Skeleton {
                header: from_end(2),
                instance_side: Some(last),
                class_side: None,
            }
        })
    }
}

/// Whether the group opened at `opener` holds no parenthesized
/// expression: it is empty, begins with `|`, or holds a `.` or a `^` at
/// its top level.
fn no_expression(
    heads: &Heads<'_>,
    closers: &FreeClosers,
    opener: usize,
    steps: &mut usize,
) -> bool {
    let Some(closer) = closers.partner(opener) else {
        return false;
    };
    if closer == opener + 1
        || matches!(
            heads.kind(opener + 1),
            TokenKind::Bar | TokenKind::DoubleBar
        )
    {
        return true;
    }
    let mut position = opener + 1;
    while position < closer {
        *steps += 1;
        let kind = heads.kind(position);
        if super::Group::opened_by(kind).is_some() {
            let Some(partner) = closers.partner(position) else {
                return false;
            };
            position = partner + 1;
            continue;
        }
        if matches!(kind, TokenKind::Dot | TokenKind::Caret) {
            return true;
        }
        position += 1;
    }
    false
}

/// The token tests of the side level, over the lexer's tokens, the end of
/// input past the last.
///
/// A head test reads past the bracket closers between a head's tokens,
/// since a closer standing there is a surplus one the pass drops when it
/// reaches it: `c ) = ( … )` holds the head of `c`. Every answer is
/// decided once and kept -- a member's head per position, a type's end
/// per `<`, a run of keyword parts' end per keyword and a run of touching
/// special tokens' end per position -- so that no walk passes a token
/// another walk passed, however many closers and side-level tokens ask.
pub(super) struct Heads<'tokens> {
    pub(super) source: &'tokens str,
    pub(super) tokens: &'tokens [Token],
    pub(super) dialect: Dialect,
    /// Whether the tokens are a module's, whose first may be its language
    /// id, rather than a side's members.
    pub(super) module: bool,
    /// Where the member's head starting at a position ends -- the
    /// position of its last token, `Some(None)` where no head starts
    /// there; `None` while undecided.
    heads: Vec<Option<Option<usize>>>,
    /// The position after the type whose `<` is at a position, `Some(None)`
    /// where none ends it; `None` while undecided.
    type_ends: Vec<Option<Option<usize>>>,
    /// Whether the walk that ended the type whose `<` is at a position
    /// read past a closer of no bracket it opened, or left brackets open
    /// at the `>` that ends a head: whether it took the text to have lost
    /// a bracket.
    type_tolerant: Vec<bool>,
    /// The position after the keyword parts starting at a keyword,
    /// `Some(None)` where a part lacks its parameter; `None` while
    /// undecided.
    keyword_ends: Vec<Option<Option<usize>>>,
    /// The position after the run of special tokens touching one another
    /// that goes on from a position, a `||` split where a `|` is expected
    /// taking them as its operator; `None` while undecided.
    touching_ends: Vec<Option<usize>>,
    /// Each class's head (`class_head`), by the position of its name, so
    /// that the module's groups and the pass read the module's class's
    /// head once.
    class_heads: std::collections::HashMap<usize, ClassHead>,
    /// Where the walk over a position's level stops (`level_stop`), by
    /// each position a walk passed.
    level_stops: std::collections::HashMap<usize, Option<usize>>,
}

impl<'tokens> Heads<'tokens> {
    pub(super) fn new(source: &'tokens str, tokens: &'tokens [Token], dialect: Dialect) -> Self {
        Heads {
            source,
            tokens,
            dialect,
            module: true,
            heads: Vec::new(),
            type_ends: Vec::new(),
            type_tolerant: Vec::new(),
            keyword_ends: Vec::new(),
            touching_ends: Vec::new(),
            class_heads: std::collections::HashMap::new(),
            level_stops: std::collections::HashMap::new(),
        }
    }

    /// Where a walk over the level of the position `from`, each group
    /// jumped from its opener to its partner, stops: at the level's first
    /// closer, at the end of input (`tokens.len()`), or -- `None` -- at an
    /// opener the text does not close. Every position a walk passes keeps
    /// the answer, which is the same from each, so that no position is
    /// walked twice.
    pub(super) fn level_stop(
        &mut self,
        closers: &FreeClosers,
        from: usize,
        steps: &mut usize,
    ) -> Option<usize> {
        let mut passed = Vec::new();
        let mut position = from;
        let stop = loop {
            if let Some(stop) = self.level_stops.get(&position) {
                break *stop;
            }
            *steps += 1;
            passed.push(position);
            let kind = self.kind(position);
            if kind == TokenKind::EndOfInput {
                break Some(self.tokens.len());
            }
            if super::Group::opened_by(kind).is_some() {
                match closers.partner(position) {
                    Some(closer) => position = closer + 1,
                    None => break None,
                }
            } else if super::Group::closed_by(kind).is_some() {
                break Some(position);
            } else {
                position += 1;
            }
        };
        for position in passed {
            self.level_stops.insert(position, stop);
        }
        stop
    }

    /// The kind of the token at `index`, the end of input past the last:
    /// R's peek, counted as a unit of work (`crate::work`).
    pub(super) fn kind(&self, index: usize) -> TokenKind {
        crate::work::count(1);
        self.tokens
            .get(index)
            .map_or(TokenKind::EndOfInput, |token| token.kind)
    }

    /// Whether the token at `index` is the identifier `word`.
    pub(super) fn is_word(&self, index: usize, word: &str) -> bool {
        crate::work::count(1);
        self.tokens.get(index).is_some_and(|token| {
            token.kind == TokenKind::Identifier && token.span.text(self.source) == word
        })
    }

    /// Whether the token at `index` stands before a return type:
    /// Newspeak3's `^`, NewspeakNext's arrow `->`
    /// (`r[syntax.next.return-type]`).
    fn is_return_arrow(&self, index: usize) -> bool {
        match self.dialect {
            Dialect::Newspeak3 => self.kind(index) == TokenKind::Caret,
            Dialect::NewspeakNext => self.tokens.get(index).is_some_and(|token| {
                token.kind == TokenKind::BinarySelector && token.span.text(self.source) == "->"
            }),
        }
    }

    pub(super) fn is_access(&self, index: usize) -> bool {
        matches!(
            self.kind(index),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        )
    }

    /// Whether a nested class's head starts at `index`: `[access] class
    /// Name`, starting at the access modifier where one stands.
    pub(super) fn class_head_starts(&self, index: usize) -> bool {
        if self.names_a_class(index) || self.language_id_at(index) {
            return false;
        }
        if self.is_access(index) {
            return self.kind(index + 1) == TokenKind::Class && is_name(self.kind(index + 2));
        }
        self.kind(index) == TokenKind::Class
            && is_name(self.kind(index + 1))
            && !(index > 0 && self.is_access(index - 1) && !self.language_id_at(index - 1))
    }

    /// Whether the token at `index` is the module's language id, as the
    /// parser reads it: the module's first token, a name, where a
    /// `toplevelClass` follows it (`parser::toplevel_class_starts`) --
    /// `class class A` is the id `class` and the class `A`.
    pub(super) fn language_id_at(&self, index: usize) -> bool {
        index == 0
            && self.module
            && is_name(self.kind(0))
            && (self.kind(0) == TokenKind::Identifier
                || crate::parser::toplevel_class_starts(|offset| self.kind(1 + offset)))
    }

    /// Whether the token at `index` is the name of a class whose `class`
    /// stands right before it: `class class`, `class public` name classes.
    pub(super) fn names_a_class(&self, index: usize) -> bool {
        index > 0 && self.kind(index - 1) == TokenKind::Class && !self.language_id_at(index - 1)
    }

    /// Whether a lazy slot's prefix starts at `index`: `lazy [access]
    /// name` or `access lazy name` (§6.3.3), starting at its first word.
    pub(super) fn lazy_prefix_starts(&self, index: usize) -> bool {
        if index > 0 && self.is_access(index - 1) && self.is_word(index, "lazy") {
            return false;
        }
        self.lazy_prefix_at(index, |position| position + 1)
    }

    /// `lazy [access] name` or `access lazy name` from `index`, `next`
    /// answering the position of the token after one.
    fn lazy_prefix_at(&self, index: usize, next: impl Fn(usize) -> usize) -> bool {
        self.lazy_prefix_name(index, next).is_some()
    }

    /// The position of the slot's name in the lazy slot's prefix at
    /// `index` (`lazy_prefix_at`).
    pub(super) fn lazy_prefix_name(
        &self,
        index: usize,
        next: impl Fn(usize) -> usize,
    ) -> Option<usize> {
        if self.is_access(index) {
            let lazy = next(index);
            let name = next(lazy);
            return (self.is_word(lazy, "lazy") && is_name(self.kind(name))).then_some(name);
        }
        if !self.is_word(index, "lazy") {
            return None;
        }
        let mut name = next(index);
        if self.is_access(name) {
            name = next(name);
        }
        is_name(self.kind(name)).then_some(name)
    }

    /// Whether a member of a side starts at `index` by the side level's
    /// token test: a nested class's head, a lazy slot's prefix, or
    /// Newspeak3's `[access] pattern` followed by its `=`, NewspeakNext's
    /// `[access] method pattern` followed by its `{` -- the pattern's
    /// types, a return type and a where clause included -- the closers
    /// between its tokens read past.
    pub(super) fn member_head_at(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> bool {
        self.member_head_end(index, closers, steps).is_some()
    }

    /// The position of the last token of the member's head starting at
    /// `index` (`member_head_at`): a class's name, a lazy slot's name, or
    /// the token before a method's body -- Newspeak3's `=`, the last before
    /// NewspeakNext's `{`.
    pub(super) fn member_head_end(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Option<usize> {
        if self.heads.is_empty() {
            self.heads = vec![None; self.tokens.len() + 1];
        }
        if let Some(Some(decided)) = self.heads.get(index) {
            return *decided;
        }
        *steps += 1;
        let next = |position: usize| closers.next_non_closer(position + 1);
        let head = {
            let mut position = index;
            if self.is_access(position) {
                position = next(position);
            }
            if self.kind(position) == TokenKind::Class && is_name(self.kind(next(position))) {
                Some(next(position))
            } else if let Some(name) = self.lazy_prefix_name(index, next) {
                Some(name)
            } else if self.dialect == Dialect::NewspeakNext {
                // `[access] method pattern … {` (`r[syntax.next.method]`):
                // without the word no method begins.
                if self.is_word(position, "method") {
                    match self.method_head_at(next(position), closers, steps) {
                        Some(opener) => Some(opener.saturating_sub(1)),
                        // A head whose body lost its opener.
                        None => self
                            .pattern_end(next(position), closers, steps)
                            .filter(|end| self.begins_only_a_body(*end))
                            .map(|end| end - 1),
                    }
                } else {
                    None
                }
            } else {
                self.method_head_at(position, closers, steps)
            }
        };
        if let Some(slot) = self.heads.get_mut(index) {
            *slot = Some(head);
        }
        head
    }

    /// Whether the head that ends at `until` is Newspeak3's method's, at
    /// its `=` or a return type's `>` touching it.
    pub(super) fn ends_method_head(&self, until: usize) -> bool {
        let token = self.tokens[until];
        let text = token.span.text(self.source);
        token.kind == TokenKind::Equals
            || (token.kind == TokenKind::BinarySelector
                && text.starts_with('>')
                && text.ends_with('='))
    }

    /// Whether the token at `index`, right after a method's head, can only
    /// begin its body's first statement: a return -- `^`, NewspeakNext's
    /// `return` --, a literal or a setter keyword, `x::`, which no head
    /// goes on with.
    pub(super) fn begins_only_a_body(&self, index: usize) -> bool {
        match self.kind(index) {
            TokenKind::Number
            | TokenKind::String
            | TokenKind::Symbol
            | TokenKind::StringHead
            | TokenKind::SetterKeyword => true,
            TokenKind::Caret => self.dialect == Dialect::Newspeak3,
            _ => self.dialect == Dialect::NewspeakNext && self.is_word(index, "return"),
        }
    }

    /// Whether a Newspeak3 return type and the `=` after it stand at
    /// `index`, `^<Type> =`: a head goes on there, its `=` before it a
    /// surplus one, and no body begins.
    pub(super) fn return_type_at(&mut self, index: usize, steps: &mut usize) -> bool {
        self.dialect == Dialect::Newspeak3
            && self.kind(index) == TokenKind::Caret
            && self.kind(index + 1) == TokenKind::LessThan
            && self
                .type_end(index + 1, steps)
                .is_some_and(|end| end < self.tokens.len() && self.ends_method_head(end))
    }

    /// Whether NewspeakNext's `object` at `index` begins an object literal
    /// where an operand is expected: a `{` or `extends` follows it.
    pub(super) fn object_literal_at(&self, index: usize, closers: &FreeClosers) -> bool {
        self.dialect == Dialect::NewspeakNext && self.is_word(index, "object") && {
            let next = closers.next_non_closer(index + 1);
            self.kind(next) == TokenKind::LeftBrace || self.is_word(next, "extends")
        }
    }

    /// The parts of the head of the class whose name is at `name`
    /// (`ClassHead`): the type parameters, `<[K]>` or `[E]`, then
    /// Newspeak3's factory pattern and its `=`, read with the factory
    /// where both of §6's readings begin, or NewspeakNext's factory pattern
    /// unless `extends` begins the clause, a return type and a where
    /// clause after either pattern, and NewspeakNext's `extends`.
    pub(super) fn class_head(
        &mut self,
        name: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> ClassHead {
        if let Some(head) = self.class_heads.get(&name) {
            return *head;
        }
        let head = self.read_class_head(name, closers, steps);
        self.class_heads.insert(name, head);
        head
    }

    /// `class_head`, read.
    fn read_class_head(
        &mut self,
        name: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> ClassHead {
        *steps += 1;
        let next = |position: usize| closers.next_non_closer(position);
        let mut position = next(name + 1);
        if self.kind(position) == TokenKind::LessThan
            && self.kind(position + 1) == TokenKind::LeftBracket
            && let Some(end) = self.type_end(position, steps)
        {
            position = next(end);
        }
        if self.kind(position) == TokenKind::LeftBracket
            && let Some(closer) = closers.partner(position)
        {
            position = next(closer + 1);
        }
        let start = position;
        let clause_word = |heads: &Self, position: usize| match heads.dialect {
            Dialect::Newspeak3 => heads.kind(position) == TokenKind::Equals,
            Dialect::NewspeakNext => {
                heads.is_word(position, "extends")
                    && heads.kind(position + 1) != TokenKind::LeftBrace
            }
        };
        if self.dialect == Dialect::NewspeakNext && clause_word(self, start) {
            return ClassHead {
                pattern_end: start,
                clause: Some(start + 1),
            };
        }
        let mut pattern_end = match self.pattern_end(start, closers, steps) {
            Some(end) => next(end),
            None => start,
        };
        if pattern_end != start
            && self.is_return_arrow(pattern_end)
            && self.kind(next(pattern_end + 1)) == TokenKind::LessThan
            && let Some(end) = self.type_end(next(pattern_end + 1), steps)
        {
            pattern_end = next(end);
        }
        if self.is_word(pattern_end, "where")
            && self.kind(pattern_end + 1) == TokenKind::LeftBrace
            && let Some(closer) = closers.partner(pattern_end + 1)
        {
            pattern_end = next(closer + 1);
        }
        if clause_word(self, pattern_end) {
            ClassHead {
                pattern_end,
                clause: Some(pattern_end + 1),
            }
        } else if self.dialect == Dialect::Newspeak3 && self.kind(start) == TokenKind::Equals {
            // No factory: the first `=` is the class's.
            ClassHead {
                pattern_end: start,
                clause: Some(start + 1),
            }
        } else {
            ClassHead {
                pattern_end,
                clause: None,
            }
        }
    }

    /// `pattern [^<Type>] [where { … }]` from `index` and the body's start,
    /// NewspeakNext's return type `-> <Type>`:
    /// the position of Newspeak3's `=` or NewspeakNext's `{`.
    fn method_head_at(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Option<usize> {
        let next = |position: usize| closers.next_non_closer(position);
        let end = self.pattern_end(index, closers, steps)?;
        let mut position = next(end);
        if self.is_return_arrow(position) {
            let angle = next(position + 1);
            if self.kind(angle) != TokenKind::LessThan {
                return None;
            }
            position = next(self.type_end(angle, steps)?);
        }
        if self.is_word(position, "where") && self.kind(position + 1) == TokenKind::LeftBrace {
            position = next(closers.partner(position + 1)? + 1);
        }
        let opens = match self.dialect {
            // A type's `>` split from the `=` touching it, `^<T>= (`.
            Dialect::Newspeak3 => {
                self.kind(position) == TokenKind::Equals
                    || (self.kind(position) == TokenKind::BinarySelector
                        && self.tokens[position]
                            .span
                            .text(self.source)
                            .trim_start_matches('>')
                            == "="
                        && self.tokens[position]
                            .span
                            .text(self.source)
                            .starts_with('>'))
            }
            Dialect::NewspeakNext => self.kind(position) == TokenKind::LeftBrace,
        };
        opens.then_some(position)
    }

    /// The position after the message pattern at `index`: keyword parts
    /// (a generic keyword's type arguments first), a binary operator and
    /// its parameter, or a unary selector with its type parameters; `None`
    /// where none stands.
    fn pattern_end(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Option<usize> {
        let next = |position: usize| closers.next_non_closer(position);
        let kind = self.kind(index);
        if kind == TokenKind::Keyword {
            return self.keyword_parts_end(index, closers, steps);
        }
        if is_name(kind) {
            if self.kind(index + 1) != TokenKind::LeftBracket {
                return Some(index + 1);
            }
            let after = closers.partner(index + 1)? + 1;
            if self.kind(after) != TokenKind::Colon {
                return Some(after);
            }
            let parameter = self.parameter_end(next(after + 1), closers, steps)?;
            let following = next(parameter);
            return if self.kind(following) == TokenKind::Keyword {
                self.keyword_parts_end(following, closers, steps)
            } else {
                Some(parameter)
            };
        }
        if matches!(
            kind,
            TokenKind::BinarySelector
                | TokenKind::Equals
                | TokenKind::LessThan
                | TokenKind::GreaterThan
                | TokenKind::Bar
                | TokenKind::DoubleBar
        ) {
            let mut position = index + 1;
            if kind == TokenKind::DoubleBar {
                // A `||` split where a `|` is expected: the operator goes on
                // through the special characters touching it.
                position = self.touching_end(position, steps);
                // A `|` after the closers read past goes on with the
                // operator too: no parameter is a `|`.
                let after = next(position);
                if after != position && self.kind(after) == TokenKind::Bar {
                    position = self.touching_end(after + 1, steps);
                }
            }
            return self.parameter_end(next(position), closers, steps);
        }
        None
    }

    /// The position after the run of special tokens touching one another
    /// from `index`, its end kept for every position of the run.
    pub(super) fn touching_end(&mut self, index: usize, steps: &mut usize) -> usize {
        if self.touching_ends.is_empty() {
            self.touching_ends = vec![None; self.tokens.len() + 1];
        }
        let mut walked = Vec::new();
        let mut position = index;
        let end = loop {
            if let Some(Some(known)) = self.touching_ends.get(position) {
                break *known;
            }
            let special = matches!(
                self.kind(position),
                TokenKind::Equals
                    | TokenKind::LessThan
                    | TokenKind::GreaterThan
                    | TokenKind::Bar
                    | TokenKind::DoubleBar
                    | TokenKind::BinarySelector
            );
            if !(special && self.touches_previous(position)) {
                break position;
            }
            *steps += 1;
            walked.push(position);
            position += 1;
        };
        for position in walked {
            if let Some(slot) = self.touching_ends.get_mut(position) {
                *slot = Some(end);
            }
        }
        end
    }

    /// Whether the token at `index` touches the one before it.
    fn touches_previous(&self, index: usize) -> bool {
        match (
            index
                .checked_sub(1)
                .and_then(|before| self.tokens.get(before)),
            self.tokens.get(index),
        ) {
            (Some(before), Some(token)) => before.span.end == token.span.start,
            _ => false,
        }
    }

    /// `(keyword name [<Type>])+` from the keyword at `index`, its end kept
    /// for every keyword of the run.
    fn keyword_parts_end(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Option<usize> {
        if self.keyword_ends.is_empty() {
            self.keyword_ends = vec![None; self.tokens.len() + 1];
        }
        let mut walked = Vec::new();
        let mut position = index;
        let end = loop {
            if let Some(Some(known)) = self.keyword_ends.get(position) {
                break *known;
            }
            if self.kind(position) != TokenKind::Keyword {
                break Some(position);
            }
            *steps += 1;
            walked.push(position);
            match self.parameter_end(closers.next_non_closer(position + 1), closers, steps) {
                Some(after) => position = closers.next_non_closer(after),
                None => break None,
            }
        };
        for keyword in walked {
            if let Some(slot) = self.keyword_ends.get_mut(keyword) {
                *slot = Some(end);
            }
        }
        end
    }

    /// `name [<Type>]` from `index`.
    fn parameter_end(
        &mut self,
        index: usize,
        closers: &FreeClosers,
        steps: &mut usize,
    ) -> Option<usize> {
        *steps += 1;
        if !is_name(self.kind(index)) {
            return None;
        }
        let after = closers.next_non_closer(index + 1);
        if self.kind(after) == TokenKind::LessThan {
            self.type_end(after, steps)
        } else {
            Some(index + 1)
        }
    }

    /// Whether the `>` at `index` that ends a type ends a member's or a
    /// class's head too: the body's opener or Newspeak3's `=` follows it,
    /// or touches it, `>=`. No group of a head holds that, so that a group
    /// still open in the type lost its closer before the `>`.
    pub(super) fn type_ends_head(&self, index: usize) -> bool {
        let next = self.kind(index + 1);
        next == self.dialect.brackets().body.open
            || (self.dialect == Dialect::Newspeak3
                && (next == TokenKind::Equals
                    || self
                        .tokens
                        .get(index)
                        .is_some_and(|token| token.span.text(self.source).ends_with('='))))
    }

    /// Every type a head's `>` ends (`type_ends_head`), its `<` after a
    /// name or a return type's `^` or `->`, as `(<, >)`: the pass closes
    /// every group still open in it at its `>`, so that the groups it
    /// holds pair among themselves. A type read as one that lost a
    /// bracket -- read past a closer of no bracket it opened, or ended
    /// with brackets open -- is a head's only where no pair of the text's
    /// own crosses it (`Nesting`), or where the text leaves an opener
    /// before it unpaired. A type's groups lie inside it, so on a text
    /// whose every opener pairs, a stretch a pair crosses is no type: an
    /// expression's operators, `( a < b ) + ( c > ( d ) )`, which the
    /// pass never reads as a type in code, and which read as a type
    /// unpaired the groups around them. A bracket a type lost may still
    /// pair outside it, with the closer of a group of its kind around
    /// the type, `( m ^<(Integer> = ( ^1 ) )`; the group whose closer it
    /// took then takes the next one out, and the outermost is left
    /// unpaired, before the type. One walk over the tokens, each
    /// type read once (`type_end`), the nesting scanned only where such a
    /// type ends a head. With the types, the free closers of the tokens:
    /// the scan the nesting made where no type holds an opener, which it
    /// pairs as that scan did (`FreeClosers::count`), and otherwise one
    /// that reads the types.
    pub(super) fn head_types(&mut self, steps: &mut usize) -> (Vec<(usize, usize)>, FreeClosers) {
        let mut nesting: Option<Nesting> = None;
        let mut found = Vec::new();
        let mut position = 1;
        while position < self.tokens.len() {
            *steps += 1;
            if self.kind(position) == TokenKind::LessThan
                && self.type_may_open(position)
                && let Some(end) = self.type_end(position, steps)
                && end > position + 1
                && self.type_ends_head(end - 1)
                && (!self.type_tolerant[position] || {
                    let nesting = nesting.get_or_insert_with(|| Nesting::count(self.tokens, steps));
                    nesting.holds_within(position, end - 1) || nesting.unpaired_before(position)
                })
            {
                found.push((position, end - 1));
                position = end;
                continue;
            }
            position += 1;
        }
        let free_closers = match nesting {
            Some(nesting) if !self.any_opener_in(&found, steps) => nesting.into_pairs(),
            _ => FreeClosers::count(self.tokens, &found, steps),
        };
        (found, free_closers)
    }

    /// Whether a token of one of `types`, each `(<, >)`, opens a group.
    fn any_opener_in(&self, types: &[(usize, usize)], steps: &mut usize) -> bool {
        types.iter().any(|&(angle, end)| {
            (angle..end).any(|position| {
                *steps += 1;
                super::Group::opened_by(self.kind(position)).is_some()
            })
        })
    }

    /// Whether a type begins at the `<` at `index` and ends: in a class's
    /// head, where the pass reads its factory's pattern's types as the
    /// head's reader does.
    pub(super) fn reads_type(&mut self, index: usize, steps: &mut usize) -> bool {
        self.type_may_open(index) && self.type_end(index, steps).is_some()
    }

    /// Whether the `<` at `index` may begin a type: after a name, or after
    /// a return type's `^` in Newspeak3 and `->` in NewspeakNext
    /// (`r[syntax.next.return-type]`) -- but right after a class's name,
    /// where it begins the factory's binary pattern, `class A < b`, unless
    /// it opens Newspeak3's type parameters, `<[K]>`, as the head's reader
    /// reads it (`read_class_head`).
    fn type_may_open(&self, index: usize) -> bool {
        let Some(before) = index.checked_sub(1) else {
            return false;
        };
        if self.names_a_class(before) {
            return self.dialect == Dialect::Newspeak3
                && self.kind(index + 1) == TokenKind::LeftBracket;
        }
        let kind = self.kind(before);
        is_name(kind)
            || match self.dialect {
                Dialect::Newspeak3 => kind == TokenKind::Caret,
                Dialect::NewspeakNext => {
                    kind == TokenKind::BinarySelector
                        && self.tokens[before].span.text(self.source) == "->"
                }
            }
    }

    /// The position after the type whose `<` is at `index`: its `>`s
    /// counted against its `<`s and its brackets balanced; `None` where a
    /// token no type holds comes first. One walk decides every `<` it
    /// passes, each against the brackets open where it stands. The type's
    /// last `>` ends it with brackets still open where it ends a head
    /// (`type_ends_head`), as the pass reads it: the pass closes every
    /// group the type opened there (`Pass::type_closes`).
    fn type_end(&mut self, index: usize, steps: &mut usize) -> Option<usize> {
        if self.type_ends.is_empty() {
            self.type_ends = vec![None; self.tokens.len() + 1];
            self.type_tolerant = vec![false; self.tokens.len() + 1];
        }
        if let Some(Some(known)) = self.type_ends.get(index) {
            return *known;
        }
        // The `<`s open, each with the brackets open where it stands and
        // the times the walk took the text to have lost a bracket before
        // it: a type is tolerant where the walk did so since its `<`.
        let mut open: Vec<(usize, usize, usize)> = vec![(index, 0, 0)];
        let mut brackets = 0usize;
        let mut tolerances = 0usize;
        let mut position = index + 1;
        let closes_open = |heads: &Self, open: &[(usize, usize, usize)], position: usize| {
            open.len() == 1 && heads.type_ends_head(position)
        };
        let failed = loop {
            *steps += 1;
            let Some(token) = self.tokens.get(position) else {
                break true;
            };
            let base = open.last().map_or(0, |(_, base, _)| *base);
            match token.kind {
                TokenKind::LessThan => match self.type_ends.get(position).copied().flatten() {
                    Some(Some(end)) => {
                        tolerances += usize::from(self.type_tolerant[position]);
                        position = end;
                        continue;
                    }
                    Some(None) => break true,
                    None => open.push((position, brackets, tolerances)),
                },
                TokenKind::GreaterThan => {
                    if brackets != base && !closes_open(self, &open, position) {
                        break true;
                    }
                    tolerances += usize::from(brackets != base);
                    if let Some((angle, _, before)) = open.pop() {
                        self.type_ends[angle] = Some(Some(position + 1));
                        self.type_tolerant[angle] = tolerances > before;
                    }
                    if open.is_empty() {
                        break false;
                    }
                }
                // Newspeak3's `>>` closing two types at once, and a `>`
                // touching what follows, `>=`, split from it: a type that
                // ends inside the token ends at it, the rest following.
                TokenKind::BinarySelector
                    if self.dialect == Dialect::Newspeak3
                        && token.span.text(self.source).starts_with('>') =>
                {
                    let text = token.span.text(self.source);
                    let angles = text.bytes().take_while(|byte| *byte == b'>').count();
                    if brackets != base && !(angles == 1 && closes_open(self, &open, position)) {
                        break true;
                    }
                    tolerances += usize::from(brackets != base);
                    for closed in 0..angles {
                        let Some((angle, _, before)) = open.pop() else {
                            break;
                        };
                        let whole = closed + 1 == angles && angles == text.len();
                        // The outermost type ends inside the token where
                        // a `>` of it follows that closes none of them,
                        // `<[A]>> of`: the rest is the pattern's.
                        let end = if whole || (closed + 1 < angles && !open.is_empty()) {
                            position + 1
                        } else {
                            position
                        };
                        self.type_ends[angle] = Some(Some(end));
                        self.type_tolerant[angle] = tolerances > before;
                    }
                    if open.is_empty() {
                        break false;
                    }
                }
                TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    brackets += 1;
                }
                // A closer of no bracket the type opened is a surplus one,
                // read past as between a head's tokens.
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    tolerances += usize::from(brackets == base);
                    brackets = brackets.saturating_sub(1).max(base);
                }
                // A tuple type's elements are separated by `.`; a `;` is a
                // type operator, as `|` and `/` are.
                TokenKind::Dot if brackets > base => {}
                // No type holds a string, so none holds an interpolation's
                // piece, which pairs as a bracket does.
                TokenKind::EndOfInput
                | TokenKind::Equals
                | TokenKind::Caret
                | TokenKind::Dot
                | TokenKind::Class
                | TokenKind::ColonColonEquals
                | TokenKind::StringHead
                | TokenKind::StringMiddle
                | TokenKind::StringTail => break true,
                _ => {}
            }
            position += 1;
        };
        if failed {
            for (angle, _, _) in open {
                self.type_ends[angle] = Some(None);
            }
        }
        self.type_ends[index].flatten()
    }
}
