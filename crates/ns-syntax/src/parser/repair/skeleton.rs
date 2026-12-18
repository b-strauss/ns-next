//! Rule 3's vocabulary: the roles of the groups the pass holds open, the
//! state of a class it reads (`r[syntax.class-declaration]`, §6), and the
//! side level's token tests for a member's head.

use super::free_closers::FreeClosers;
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
    /// How many `=` the member level read since the class's head.
    pub(super) equals: u8,
}

/// The token tests of the side level, over the lexer's tokens, the end of
/// input past the last.
///
/// A head test reads past the bracket closers between a head's tokens,
/// since a closer standing there is a surplus one the pass drops when it
/// reaches it: `c ) = ( … )` holds the head of `c`. Every answer is
/// decided once and kept -- a member's head per position, a type's end
/// per `<` and a run of keyword parts' end per keyword -- so that no token
/// is walked over twice, however many closers ask.
pub(super) struct Heads<'tokens> {
    pub(super) source: &'tokens str,
    pub(super) tokens: &'tokens [Token],
    pub(super) dialect: Dialect,
    /// Where the member's head starting at a position ends -- the
    /// position of its last token, `Some(None)` where no head starts
    /// there; `None` while undecided.
    heads: Vec<Option<Option<usize>>>,
    /// The position after the type whose `<` is at a position, `Some(None)`
    /// where none ends it; `None` while undecided.
    type_ends: Vec<Option<Option<usize>>>,
    /// The position after the keyword parts starting at a keyword,
    /// `Some(None)` where a part lacks its parameter; `None` while
    /// undecided.
    keyword_ends: Vec<Option<Option<usize>>>,
}

impl<'tokens> Heads<'tokens> {
    pub(super) fn new(source: &'tokens str, tokens: &'tokens [Token], dialect: Dialect) -> Self {
        Heads {
            source,
            tokens,
            dialect,
            heads: Vec::new(),
            type_ends: Vec::new(),
            keyword_ends: Vec::new(),
        }
    }

    /// The kind of the token at `index`, the end of input past the last.
    pub(super) fn kind(&self, index: usize) -> TokenKind {
        self.tokens
            .get(index)
            .map_or(TokenKind::EndOfInput, |token| token.kind)
    }

    /// Whether the token at `index` is the identifier `word`.
    fn is_word(&self, index: usize, word: &str) -> bool {
        self.tokens.get(index).is_some_and(|token| {
            token.kind == TokenKind::Identifier && token.span.text(self.source) == word
        })
    }

    fn is_access(&self, index: usize) -> bool {
        matches!(
            self.kind(index),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        )
    }

    /// Whether a nested class's head starts at `index`: `[access] class
    /// Name`, starting at the access modifier where one stands.
    pub(super) fn class_head_starts(&self, index: usize) -> bool {
        if self.is_access(index) {
            return self.kind(index + 1) == TokenKind::Class && is_name(self.kind(index + 2));
        }
        self.kind(index) == TokenKind::Class
            && is_name(self.kind(index + 1))
            && !(index > 0 && self.is_access(index - 1))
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
    fn lazy_prefix_name(&self, index: usize, next: impl Fn(usize) -> usize) -> Option<usize> {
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
    /// `[access] pattern` followed by Newspeak3's `=` or NewspeakNext's
    /// `{` -- the pattern's types, a return type and a where clause
    /// included -- the closers between its tokens read past.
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
            } else {
                self.method_head_at(position, closers, steps)
                    .map(|opener| match self.dialect {
                        Dialect::Newspeak3 => opener,
                        Dialect::NewspeakNext => opener.saturating_sub(1),
                    })
            }
        };
        if let Some(slot) = self.heads.get_mut(index) {
            *slot = Some(head);
        }
        head
    }

    /// `pattern [^<Type>] [where { … }]` from `index` and the body's start:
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
        if self.kind(position) == TokenKind::Caret {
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
                while self.touches_previous(position)
                    && matches!(
                        self.kind(position),
                        TokenKind::Equals
                            | TokenKind::LessThan
                            | TokenKind::GreaterThan
                            | TokenKind::Bar
                            | TokenKind::DoubleBar
                            | TokenKind::BinarySelector
                    )
                {
                    *steps += 1;
                    position += 1;
                }
            }
            return self.parameter_end(next(position), closers, steps);
        }
        None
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

    /// The position after the type whose `<` is at `index`: its `>`s
    /// counted against its `<`s and its brackets balanced; `None` where a
    /// token no type holds comes first. One walk decides every `<` it
    /// passes, each against the brackets open where it stands.
    fn type_end(&mut self, index: usize, steps: &mut usize) -> Option<usize> {
        if self.type_ends.is_empty() {
            self.type_ends = vec![None; self.tokens.len() + 1];
        }
        if let Some(Some(known)) = self.type_ends.get(index) {
            return *known;
        }
        // The `<`s open, each with the brackets open where it stands.
        let mut open: Vec<(usize, usize)> = vec![(index, 0)];
        let mut brackets = 0usize;
        let mut position = index + 1;
        let failed = loop {
            *steps += 1;
            let Some(token) = self.tokens.get(position) else {
                break true;
            };
            let base = open.last().map_or(0, |(_, base)| *base);
            match token.kind {
                TokenKind::LessThan => match self.type_ends.get(position).copied().flatten() {
                    Some(Some(end)) => {
                        position = end;
                        continue;
                    }
                    Some(None) => break true,
                    None => open.push((position, brackets)),
                },
                TokenKind::GreaterThan => {
                    if brackets != base {
                        break true;
                    }
                    if let Some((angle, _)) = open.pop() {
                        self.type_ends[angle] = Some(Some(position + 1));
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
                    if brackets != base {
                        break true;
                    }
                    let text = token.span.text(self.source);
                    let angles = text.bytes().take_while(|byte| *byte == b'>').count();
                    for closed in 0..angles {
                        let Some((angle, _)) = open.pop() else {
                            break;
                        };
                        let whole = closed + 1 == angles && angles == text.len();
                        let end = if whole || closed + 1 < angles {
                            position + 1
                        } else {
                            position
                        };
                        self.type_ends[angle] = Some(Some(end));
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
                    brackets = brackets.saturating_sub(1).max(base);
                }
                TokenKind::Dot if brackets > base => {}
                TokenKind::EndOfInput
                | TokenKind::Equals
                | TokenKind::Caret
                | TokenKind::Semicolon
                | TokenKind::Dot
                | TokenKind::Class
                | TokenKind::ColonColonEquals => break true,
                _ => {}
            }
            position += 1;
        };
        if failed {
            for (angle, _) in open {
                self.type_ends[angle] = Some(None);
            }
        }
        self.type_ends[index].flatten()
    }
}
