//! The class skeleton the editor's recovery reads: where a class's groups
//! end where the text lost a closer -- its header and the top-level
//! class's sides -- decided once per parse from the brace structure of the
//! whole text and the member heads it holds, never from its layout
//! (`docs/design/frontend.md`, "Recovery").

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
    /// For each group's opening bracket, by its index in the free closers'
    /// table, whether the group is a type's (`Parser::type_group`).
    type_groups: std::collections::HashMap<usize, bool>,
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
            if kind == body.open {
                if self.group_holds_member(index) {
                    return Some(offset);
                }
                group_before = Some(index);
            } else if head {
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
            token = next_on_level(self.free_closer_table(), index, limit);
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
        if self.dialect == Dialect::NewspeakNext && self.opens_object_literal_side(group) {
            return false;
        }
        let (first, limit) = {
            let table = self.free_closer_table();
            (group + 1, table.group_limit(group))
        };
        let mut token = Some(first).filter(|token| *token < limit);
        while let Some(index) = token {
            if self.recovery_work_left == 0 {
                return false;
            }
            let (offset, head) = {
                let table = self.free_closer_table();
                (table.start(index), may_begin_member(table, first, index))
            };
            if head && self.member_head_at(offset) {
                return true;
            }
            token = next_on_level(self.free_closer_table(), index, limit);
        }
        false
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
    /// closers' table -- opens is a type's: one whose opening bracket
    /// follows the `<` that opens a type, or the `:` of a block type's
    /// parameter, a `:` right after a type group's opening bracket or
    /// after the closer of another such parameter's type, as the second
    /// `{` in `<{:{:Integer} :{:Integer} | Integer}>`. A class side's `{`
    /// follows a `:` too, but one after a side's `}`, never a type's:
    /// `} : {` after a nested class side is a class side. Decided by the
    /// chain of such `:`s back to its start, each group once.
    pub(super) fn type_group(&mut self, group: usize) -> bool {
        let mut chain = Vec::new();
        let mut current = group;
        let answer = loop {
            if let Some(known) = self.skeleton.type_groups.get(&current) {
                break *known;
            }
            chain.push(current);
            let table = self.free_closer_table();
            let Some(before) = current.checked_sub(1) else {
                break false;
            };
            match table.kind(before) {
                TokenKind::LessThan => break true,
                TokenKind::Colon => {
                    let Some(previous) = before.checked_sub(1) else {
                        break false;
                    };
                    let kind = table.kind(previous);
                    if super::declaration::opens_group(kind) {
                        current = previous;
                    } else if let Some(opener) = table.opener_of(previous) {
                        current = opener;
                    } else {
                        break false;
                    }
                }
                _ => break false,
            }
        };
        for group in chain {
            self.skeleton.type_groups.insert(group, answer);
        }
        answer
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

/// Whether a member may begin at the token `token` of the level whose
/// first token stands at `first`, by what stands before it: nothing of
/// the level, a closer -- a member's body's --, a `.` -- a lazy slot's --
/// or a slot section's bar.
fn may_begin_member(table: &FreeClosers, first: usize, token: usize) -> bool {
    token == first
        || matches!(
            table.kind(token - 1),
            TokenKind::RightBrace
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::Dot
                | TokenKind::Bar
                | TokenKind::DoubleBar
        )
}
