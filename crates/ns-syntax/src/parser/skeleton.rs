//! The class skeleton the editor's recovery reads where the text lost a
//! closer or holds one too many, decided from the brace structure of the
//! whole text -- its free closers, counted once per parse -- and the
//! member heads it holds, never from its layout, each answer kept at its
//! first question (`docs/design/frontend.md`, "Recovery"):
//!
//! - where a class header that lost its closer ends (`Parser::header_end`),
//!   which bounds its initializer expressions;
//! - which groups are types' (`Parser::type_group`): every group inside an
//!   open `<…>`, and a block type parameter's;
//! - where a class side begins, at each `:` for the side being read
//!   (`Parser::class_side_starts_at`), and whether closers before its
//!   opening bracket are surplus (`Parser::colon_before_group`);
//! - whether a nested class or a lazy slot on a class side is the
//!   enclosing side's (`Parser::at_member_of_enclosing_side`);
//! - where a slot an initializer swallowed begins
//!   (`Parser::slot_inside_initializer`);
//! - whether a statement, and so a member it swallowed, may begin at a
//!   token (`Parser::statement_may_begin_at`).
//!
//! A side's end is its free closer: a member stands in the innermost side
//! being read where no more closers follow it than that side's groups
//! hold (`Parser::in_member_scope_of`).

use super::Parser;
use super::declaration::FreeClosers;
use crate::ast::Dialect;
use crate::token::TokenKind;

/// The skeleton's answers, each decided at its first question and kept.
#[derive(Default)]
pub(super) struct Skeleton {
    /// For each class header's opening bracket, by its offset, the
    /// offset of the token the header ends before where the text lost the
    /// header's closer (`Parser::header_end`).
    header_ends: std::collections::HashMap<u32, Option<u32>>,
    /// Raised while the header is read as the reference parser reads it,
    /// for the refusal `parse` keeps (`keep_plain_header_failure`): the
    /// skeleton then answers nothing.
    pub(super) suspended: u32,
    /// The refusal `keep_plain_header_failure` kept in front of the
    /// recovery's, until the header's closer is expected: met there
    /// again, it stands once.
    pub(super) kept_header_failure: Option<crate::diagnostic::Diagnostic>,
    /// For each token of the free closers' table, whether it opens a
    /// type's group (`Parser::type_group`).
    type_groups: Option<Vec<bool>>,
    /// For each `:` by its offset, and the side being read by its opening
    /// bracket's, whether a class side begins there
    /// (`Parser::class_side_starts_at`).
    class_side_starts: std::collections::HashMap<(Option<u32>, u32), bool>,
    /// For each slot initializer that ran past its `.`, by its first
    /// token's and its end's offsets, where the slot it swallowed begins
    /// (`Parser::slot_inside_initializer`).
    slot_restarts: std::collections::HashMap<(u32, u32), Option<u32>>,
}

impl<'a> Parser<'a> {
    /// The free closers of the whole text, built at the first question.
    pub(super) fn free_closer_table(&mut self) -> &FreeClosers {
        self.free_closers.get_or_insert_with(|| {
            FreeClosers::new(&self.tokens.iter().copied().collect::<Vec<_>>())
        })
    }

    /// Where the class header whose opening bracket starts at `open` --
    /// `None` where the text lost it -- ends where the text lost its
    /// closer, as the offset of the token it ends before; `None` where it
    /// keeps its closer, or where nothing in the text says where it ends.
    /// `from` is where its initializer expressions begin. A header keeps
    /// its closer when the group it opens closes and the instance side's
    /// opening bracket follows. Otherwise its closer is lost -- the closer
    /// the group takes is a later group's -- and it ends before the first
    /// group at its level that holds a member's head at its own top level,
    /// the instance side, or else before the first member's head at its
    /// level, the level ending at the next nested class. No
    /// initializer expression holds a member's head: in NewspeakNext no
    /// expression goes on at a `{` after a name or a selector, and in
    /// Newspeak3 a head, `m = ( … )`, is a member's only where it parses
    /// as one through its closer (`Parser::speculative_member_end`).
    /// Decided once per header, from the brace structure of the whole
    /// text, so the header reads alike wherever it is asked; in Newspeak3
    /// for the editor alone (`recovers_lost_closers`).
    pub(super) fn header_end(&mut self, open: Option<u32>, from: u32) -> Option<u32> {
        if !self.recovers_lost_closers() || self.skeleton.suspended > 0 {
            return None;
        }
        let key = open.unwrap_or(from);
        if let Some(end) = self.skeleton.header_ends.get(&key) {
            return *end;
        }
        let end = self.decide_header_end(open, from);
        self.skeleton.header_ends.insert(key, end);
        end
    }

    /// `header_end`'s decision, over the header's tokens from the offset
    /// `from` on at their level, up to the closer of the group around
    /// them: a header without its opening bracket has no group of its own,
    /// and a slot section the text left open can end inside one of the
    /// header's.
    fn decide_header_end(&mut self, open: Option<u32>, from: u32) -> Option<u32> {
        let body = self.dialect.brackets().body;
        let (first, limit) = {
            let table = self.free_closer_table();
            if let Some(open) = open {
                let index = table.first_at(open);
                if let Some(close) = table.group_closer(index)
                    && table.kind(close + 1) == body.open
                {
                    return None;
                }
            }
            // The header's tokens from the cursor at its level: a slot
            // section the text left open can end inside a group of the
            // header's. A closer at the cursor is its own free closer; one
            // that stands there closes no group of the header's.
            let first = table.first_at(from);
            let past_closer = usize::from(table.free_closer_index(first) == first);
            (first, table.free_closer_index(first + past_closer))
        };
        // One walk over the level, which ends at the next nested class,
        // whose groups are its own, so that a run of headers walks each
        // token once. A group that holds a member is the instance side
        // wherever it stands before that class: the heads before it are
        // the header's initializer expressions read as members, `a` in
        // `| a = 1. | a { m { … } }`. Otherwise the header ends before the
        // first member, or before the empty group right before it, an
        // empty instance side: `{}` in `class Base { {}` above
        // `class Mixin {} {}`.
        let mut first_member = None;
        let mut open_side = None;
        let mut group_before = None;
        let mut token = Some(first).filter(|token| *token < limit);
        while let Some(index) = token {
            if self.recovery_work_left == 0 {
                return None;
            }
            let (kind, offset, head) = {
                let table = self.free_closer_table();
                (
                    table.kind(index),
                    table.start(index),
                    may_begin_member(table, first, index),
                )
            };
            // A closure with parameters, `{ :a | …`, is no side: its
            // content stays on the header's level, where an instance side
            // inside it ends the header -- its closer is then a later
            // group's.
            let closure = self.dialect == Dialect::NewspeakNext
                && kind == body.open
                && self.free_closer_table().kind(index + 1) == TokenKind::Colon;
            let mut step_in = closure;
            if kind == body.open && !closure {
                let open = self.free_closer_table().group_closer(index).is_none();
                let member = self.member_in_group(index);
                step_in = member == Some(false);
                if member == Some(true) {
                    if !open {
                        // Inside a side left open before it, that side is
                        // the instance side.
                        return Some(open_side.unwrap_or(offset));
                    }
                    // A side whose closer the text lost too, or an
                    // unclosed closure, `x do: { :a | a`: a closed group
                    // inside it that holds a member is the instance side.
                    open_side.get_or_insert(offset);
                }
                group_before = Some(index);
            } else if head && !closure {
                if self.nested_class_at(offset) {
                    break;
                }
                if first_member.is_none() && self.member_head_at(offset) {
                    let table = self.free_closer_table();
                    let side =
                        group_before.filter(|group| table.group_closer(*group) == Some(index - 1));
                    first_member = Some(side.map_or(offset, |group| table.start(group)));
                }
                group_before = None;
            }
            // A bracket the text leaves open holds nothing past the
            // header's end: its content stays on the header's level, so
            // the instance side after `(x +` or `x at: [1. 2` ends it.
            token = {
                let table = self.free_closer_table();
                if step_in
                    || (super::declaration::opens_group(kind)
                        && table.group_closer(index).is_none())
                {
                    Some(index + 1).filter(|next| *next < limit)
                } else {
                    next_on_level(table, index, limit)
                }
            };
        }
        if let Some(side) = open_side {
            return Some(first_member.map_or(side, |member: u32| member.min(side)));
        }
        first_member.or_else(|| {
            // The nested class the walk ended at is a member as well.
            let index = token?;
            let table = self.free_closer_table();
            let offset = table.start(index);
            let side = group_before.filter(|group| table.group_closer(*group) == Some(index - 1));
            Some(side.map_or(offset, |group| table.start(group)))
        })
    }

    /// Whether the group the bracket at `group` opens holds a member's
    /// head at its own top level: a side's, never an object literal's,
    /// whose class body is a side of its own.
    fn group_holds_member(&mut self, group: usize) -> bool {
        self.member_in_group(group).is_some()
    }

    /// Whether the group the bracket at `group` opens holds a member's
    /// head at its own top level, and if so whether the head is its first
    /// token. A side's first token begins its first member, so only such a
    /// group is a side: one whose content begins otherwise,
    /// `(x + ( m = ( ^1 ) ) …`, is an expression's whose closer the text
    /// lost, the members after its start standing around it.
    fn member_in_group(&mut self, group: usize) -> Option<bool> {
        if self.dialect == Dialect::NewspeakNext && self.opens_object_literal_side(group) {
            return None;
        }
        let (first, limit) = {
            let table = self.free_closer_table();
            (group + 1, table.group_limit(group))
        };
        let mut token = Some(first).filter(|token| *token < limit);
        while let Some(index) = token {
            if self.recovery_work_left == 0 {
                return None;
            }
            let (offset, head) = {
                let table = self.free_closer_table();
                (table.start(index), may_begin_member(table, first, index))
            };
            if head && self.member_head_at(offset) {
                return Some(index == first);
            }
            token = next_on_level(self.free_closer_table(), index, limit);
        }
        None
    }

    /// Whether the group the bracket at the cursor opens holds a member's
    /// head at its own top level (`group_holds_member`).
    pub(super) fn group_at_cursor_holds_member(&mut self) -> bool {
        let offset = self.current().span.start;
        let group = self.free_closer_table().first_at(offset);
        self.group_holds_member(group)
    }

    /// Whether the bracket at `group` opens an object literal's instance
    /// side: the group after one whose opening bracket follows the word
    /// `object`.
    fn opens_object_literal_side(&mut self, group: usize) -> bool {
        let header = {
            let table = self.free_closer_table();
            group
                .checked_sub(1)
                .filter(|before| table.kind(*before) == TokenKind::RightBrace)
                .and_then(|before| table.opener_of(before))
                .and_then(|opener| opener.checked_sub(1))
                .map(|word| table.start(word))
        };
        header
            .and_then(|offset| self.position_of(offset))
            .is_some_and(|position| {
                let token = self.tokens[position];
                token.kind == TokenKind::Identifier && self.text(token) == "object"
            })
    }

    /// Whether a member's head begins at the token starting at `offset`:
    /// a nested class, a lazy slot or a method, its head derived -- in
    /// Newspeak3 the method parsed through its closer as well. Paid from
    /// the recovery's work.
    fn member_head_at(&mut self, offset: u32) -> bool {
        let Some(position) = self.position_of(offset) else {
            return false;
        };
        self.recovery_work_left = self.recovery_work_left.saturating_sub(1);
        self.count_step();
        let cursor = self.position;
        self.position = position;
        self.recovering += 1;
        let head = self.at_nested_class()
            || self.at_lazy_slot_prefix()
            || (self.at_derived_method_head()
                && (self.dialect == Dialect::NewspeakNext
                    || self.speculative_member_end(position).is_some()));
        self.recovering -= 1;
        self.position = cursor;
        head
    }

    /// Whether a nested class begins at the token starting at `offset`.
    fn nested_class_at(&mut self, offset: u32) -> bool {
        let Some(position) = self.position_of(offset) else {
            return false;
        };
        let cursor = self.position;
        self.position = position;
        let class = self.at_nested_class();
        self.position = cursor;
        class
    }

    /// Whether the closer at `position` closes a type's group
    /// (`Parser::type_group`).
    pub(super) fn closes_a_type(&mut self, position: usize) -> bool {
        let offset = self.tokens[position].span.start;
        let opener = {
            let table = self.free_closer_table();
            table.opener_of(table.first_at(offset))
        };
        opener.is_some_and(|opener| self.type_group(opener))
    }

    /// Whether the group the bracket at `group` -- its index in the free
    /// closers' table -- opens is a type's: one inside an open `<…>`, the
    /// type grammar's only brackets. A `<` opens a type where a `>` at its
    /// level closes it before anything no type holds -- a name, a `:`, a
    /// bar, a `,` and groups are what one holds --, so a group between
    /// them is a type's, and every group inside a type's group is one:
    /// each of `<{:Integer :{:Integer} :{:Integer} | Integer}>`'s, and
    /// `List[Integer]`'s. A comparison's `<` meets a `.`, a keyword or
    /// another operator first. A class side's `{` follows a side's `}`
    /// and a `:`, outside every `<…>`: `} : {` after a nested class side
    /// is a class side. Decided for the whole text in one pass at the
    /// first question.
    pub(super) fn type_group(&mut self, group: usize) -> bool {
        if self.skeleton.type_groups.is_none() {
            let groups = self.decide_type_groups();
            self.skeleton.type_groups = Some(groups);
        }
        self.skeleton
            .type_groups
            .as_ref()
            .is_some_and(|groups| groups.get(group).copied().unwrap_or(false))
    }

    /// `type_group`'s pass: for each token of the free closers' table,
    /// whether it opens a type's group.
    fn decide_type_groups(&mut self) -> Vec<bool> {
        /// What one level of brackets has seen since its last token no
        /// type holds.
        #[derive(Default)]
        struct Level {
            /// Its opening bracket; `None` for the text's top level.
            opener: Option<usize>,
            /// How many `<` are open.
            open_angles: usize,
            /// The groups opened at this level since the first open `<`.
            candidates: Vec<usize>,
        }
        let source = self.source;
        let table = self.free_closer_table();
        let count = table.token_count();
        let mut types = vec![false; count];
        let mut enclosing = vec![None; count];
        let mut levels = vec![Level::default()];
        for index in 0..count {
            let kind = table.kind(index);
            let level = levels.last_mut().expect("the top level stays");
            if super::declaration::opens_group(kind) {
                if level.open_angles > 0 {
                    level.candidates.push(index);
                }
                if let Some(slot) = enclosing.get_mut(index) {
                    *slot = level.opener;
                }
                levels.push(Level {
                    opener: Some(index),
                    ..Level::default()
                });
                continue;
            }
            match kind {
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    let closes_level =
                        table.opener_of(index).is_some() && table.opener_of(index) == level.opener;
                    if closes_level {
                        levels.pop();
                    } else {
                        // A closer of no group of this level: nothing
                        // after it continues a type begun before it.
                        level.open_angles = 0;
                        level.candidates.clear();
                    }
                }
                TokenKind::LessThan => level.open_angles += 1,
                TokenKind::GreaterThan | TokenKind::BinarySelector => {
                    let start = table.start(index) as usize;
                    let comma = source[start..].starts_with(',')
                        && !source[start + 1..]
                            .starts_with(|character: char| "+-*/\\~<>=@%|&?,!".contains(character));
                    let angles = closing_angles(source, table.start(index), kind);
                    if comma {
                        // Type arguments' separator.
                    } else if angles == 0 || level.open_angles == 0 {
                        level.open_angles = 0;
                        level.candidates.clear();
                    } else {
                        level.open_angles = level.open_angles.saturating_sub(angles);
                        if level.open_angles == 0 {
                            for candidate in level.candidates.drain(..) {
                                types[candidate] = true;
                            }
                        }
                    }
                }
                TokenKind::Identifier
                | TokenKind::Colon
                | TokenKind::Bar
                | TokenKind::DoubleBar => {}
                _ => {
                    level.open_angles = 0;
                    level.candidates.clear();
                }
            }
        }
        // A group inside a type's group is a type's, and so is a block
        // type parameter's, whose opening bracket follows a `:` right after
        // a group's opening bracket or a type group's closer, `{:{` and
        // `} :{`: no expression holds a `:` there, and a class side's `:`
        // follows a side's closer. It stays a type's where a stray closer
        // cut it off from its `<`.
        for index in 0..count {
            if types[index] || !super::declaration::opens_group(table.kind(index)) {
                continue;
            }
            let inside_type = enclosing[index].is_some_and(|outer| types[outer]);
            let parameter = index >= 2
                && table.kind(index - 1) == TokenKind::Colon
                && (super::declaration::opens_group(table.kind(index - 2))
                    || table
                        .opener_of(index - 2)
                        .is_some_and(|opener| types[opener]));
            types[index] = inside_type || parameter;
        }
        types
    }

    /// Whether the class side of the class whose side opens at `scope`
    /// begins at the `:` at `position`: a `: {` -- `: (` in Newspeak3 --
    /// after a side's closer, where a member of that side may stand
    /// (`Parser::in_member_scope_of`), the closer before it no type's.
    /// Decided once for each `:` and side.
    pub(super) fn class_side_starts_at(&mut self, scope: Option<u32>, position: usize) -> bool {
        let body = self.dialect.brackets().body;
        if self.kind_at(position) != TokenKind::Colon
            || self.kind_at(position + 1) != body.open
            || position == 0
            || self.kind_at(position - 1) != body.close
        {
            return false;
        }
        let key = (scope, self.tokens[position].span.start);
        if let Some(known) = self.skeleton.class_side_starts.get(&key) {
            return *known;
        }
        let starts = self.in_member_scope_of(scope, position) && !self.closes_a_type(position - 1);
        self.skeleton.class_side_starts.insert(key, starts);
        starts
    }

    /// Whether the side's opening bracket at `position` follows a class
    /// side's `:`, only closers between them: those are surplus, a closer
    /// the text holds one too many of, and the group the class side's
    /// either way -- `) : ) (`.
    pub(super) fn colon_before_group(&self, position: usize) -> bool {
        let mut before = position;
        while let Some(previous) = before.checked_sub(1) {
            match self.kind_at(previous) {
                TokenKind::Colon => return true,
                TokenKind::RightBrace | TokenKind::RightParenthesis | TokenKind::RightBracket => {
                    before = previous;
                }
                _ => return false,
            }
        }
        false
    }

    /// The position of the first `kind` at the cursor or after it, only
    /// closers before it; past the end where another token comes first.
    pub(super) fn position_of_next(&self, kind: TokenKind) -> usize {
        let mut position = self.position;
        while matches!(
            self.kind_at(position),
            TokenKind::RightBrace | TokenKind::RightParenthesis | TokenKind::RightBracket
        ) {
            position += 1;
        }
        if self.kind_at(position) == kind {
            position
        } else {
            self.tokens.len()
        }
    }

    /// The offset of the first word after the initializer's first token
    /// and up to `reached`, at the initializer's own level, from which a
    /// slot definition derives, its `.`, the section's bar or a closer
    /// after it. Paid for by the recovery's budget, and decided once for
    /// each initializer.
    pub(super) fn slot_inside_initializer(&mut self, start: u32, reached: u32) -> Option<u32> {
        if let Some(known) = self.skeleton.slot_restarts.get(&(start, reached)) {
            return *known;
        }
        let cursor = self.position;
        let mut index = self.free_closer_table().first_at(start);
        let mut found = None;
        self.recovering += 1;
        while self.recovery_work_left > 0 {
            let table = self.free_closer_table();
            index = match table.group_closer(index) {
                Some(closer) => closer + 1,
                None => index + 1,
            };
            if table.kind(index) == TokenKind::EndOfInput || table.start(index) > reached {
                break;
            }
            let offset = table.start(index);
            if !super::is_name(table.kind(index)) {
                continue;
            }
            let Some(position) = self.position_of(offset) else {
                continue;
            };
            self.position = position;
            if !self.slot_fails_at(true) {
                found = Some(offset);
                break;
            }
        }
        self.recovering -= 1;
        self.position = cursor;
        if self.recovery_work_left > 0 {
            self.skeleton.slot_restarts.insert((start, reached), found);
        }
        found
    }

    /// Whether, on a class side, a nested class or a lazy slot starts at
    /// the cursor that the side around the class may hold where it stands
    /// (`Parser::in_member_scope_of`, `recovers_lost_closers`). The
    /// top-level class's class side has no side around it.
    pub(super) fn at_member_of_enclosing_side(&mut self) -> bool {
        if !self.recovers_lost_closers() || self.member_scopes.is_empty() {
            return false;
        }
        // The top-level class's class side: nothing stands around the
        // class, so the member is its instance side's
        // (`read_members_after_root`).
        if self.member_scopes.len() == 1 {
            return self.at_nested_class() || self.at_lazy_slot_prefix();
        }
        let enclosing = self.member_scopes[self.member_scopes.len() - 2];
        (self.at_nested_class() || self.at_lazy_slot_prefix())
            && self.in_member_scope_of(enclosing, self.position)
    }

    /// Whether a statement, and so a member a statement swallowed, may
    /// begin at `position` by what stands before it: the text's start, a
    /// group's opening bracket, a `.` or a bar. After anything else --
    /// a name, a literal, a group's closer -- the token continues an
    /// operand, and a `class` there is a unary message's selector.
    pub(super) fn statement_may_begin_at(&self, position: usize) -> bool {
        position == 0
            || matches!(
                self.kind_at(position - 1),
                TokenKind::LeftParenthesis
                    | TokenKind::LeftBracket
                    | TokenKind::LeftBrace
                    | TokenKind::Dot
                    | TokenKind::Bar
                    | TokenKind::DoubleBar
            )
    }

    /// The index of the token that starts at `offset`.
    pub(super) fn position_of(&self, offset: u32) -> Option<usize> {
        let (mut low, mut high) = (0, self.tokens.len());
        while low < high {
            let middle = (low + high) / 2;
            if self.tokens[middle].span.start < offset {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        (low < self.tokens.len() && self.tokens[low].span.start == offset).then_some(low)
    }
}

/// The token after the one at `token` on its level, before `limit`: past
/// the group it opens, whose tokens are another level's; `None` at the
/// level's end and after a group the text leaves open, which holds the
/// rest.
fn next_on_level(table: &FreeClosers, token: usize, limit: usize) -> Option<usize> {
    let next = if super::declaration::opens_group(table.kind(token)) {
        table.group_closer(token)? + 1
    } else {
        token + 1
    };
    (next < limit).then_some(next)
}

/// How many `<` the token at `start` closes: a `>`, or a binary selector
/// of `>` alone, `>>`, which the lexer reads as one token where a type
/// closes inside another; 0 for any other selector.
fn closing_angles(source: &str, start: u32, kind: TokenKind) -> usize {
    if kind == TokenKind::GreaterThan {
        return 1;
    }
    let text = &source[start as usize..];
    let angles = text
        .chars()
        .take_while(|character| *character == '>')
        .count();
    let after = text[angles..].chars().next();
    let operator = after.is_some_and(|character| "+-*/\\~<>=@%|&?,!".contains(character));
    if operator { 0 } else { angles }
}

/// Whether a member may begin at the token `token` of the level whose
/// first token stands at `first`, by what stands before it: nothing of
/// the level, a group's opening bracket -- a side's, which the walk went
/// into --, a closer -- a member's body's --, a `.` -- a lazy slot's --
/// or a slot section's bar.
fn may_begin_member(table: &FreeClosers, first: usize, token: usize) -> bool {
    token == first
        || matches!(
            table.kind(token - 1),
            TokenKind::LeftBrace
                | TokenKind::LeftParenthesis
                | TokenKind::LeftBracket
                | TokenKind::RightBrace
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::Dot
                | TokenKind::Bar
                | TokenKind::DoubleBar
        )
}
