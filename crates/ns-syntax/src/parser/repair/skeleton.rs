//! Rule 3's vocabulary: the roles of the groups the pass holds open, the
//! state of a class it reads (`r[syntax.class-declaration]`, §6), and the
//! side level's token tests for a member's head.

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
pub(super) struct Heads<'tokens> {
    pub(super) source: &'tokens str,
    pub(super) tokens: &'tokens [Token],
    pub(super) dialect: Dialect,
    /// Whether a member's head stands at a position, decided once per
    /// position and kept: 0 not decided, 1 a head, 2 none.
    decided: Vec<u8>,
}

impl<'tokens> Heads<'tokens> {
    pub(super) fn new(source: &'tokens str, tokens: &'tokens [Token], dialect: Dialect) -> Self {
        Heads {
            source,
            tokens,
            dialect,
            decided: Vec::new(),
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
        if self.is_access(index) {
            return self.is_word(index + 1, "lazy") && is_name(self.kind(index + 2));
        }
        if !self.is_word(index, "lazy") || (index > 0 && self.is_access(index - 1)) {
            return false;
        }
        let name = if self.is_access(index + 1) {
            index + 2
        } else {
            index + 1
        };
        is_name(self.kind(name))
    }

    /// Whether a member of a side starts at `index` by the side level's
    /// token test: a nested class's head, a lazy slot's prefix, or
    /// `[access] pattern` followed by Newspeak3's `=` or NewspeakNext's
    /// `{` -- the pattern's types, a return type and a where clause
    /// included. Decided once per position.
    pub(super) fn member_head_at(&mut self, index: usize, steps: &mut usize) -> bool {
        if self.decided.is_empty() {
            self.decided = vec![0; self.tokens.len() + 1];
        }
        if let Some(decided) = self.decided.get(index).copied()
            && decided != 0
        {
            return decided == 1;
        }
        let head = self.class_head_starts(index)
            || self.lazy_prefix_starts(index)
            || self.method_head_at(index, steps);
        if let Some(slot) = self.decided.get_mut(index) {
            *slot = if head { 1 } else { 2 };
        }
        head
    }

    /// `[access] pattern [^<Type>] [where { … }]` and the body's start.
    fn method_head_at(&self, index: usize, steps: &mut usize) -> bool {
        let mut position = index;
        if self.is_access(position) {
            position += 1;
        }
        let Some(mut position) = self.pattern_end(position, steps) else {
            return false;
        };
        if self.kind(position) == TokenKind::Caret && self.kind(position + 1) == TokenKind::LessThan
        {
            match self.type_end(position + 1, steps) {
                Some(end) => position = end,
                None => return false,
            }
        }
        if self.is_word(position, "where") && self.kind(position + 1) == TokenKind::LeftBrace {
            match self.balanced_end(position + 1, steps) {
                Some(end) => position = end,
                None => return false,
            }
        }
        match self.dialect {
            Dialect::Newspeak3 => self.kind(position) == TokenKind::Equals,
            Dialect::NewspeakNext => self.kind(position) == TokenKind::LeftBrace,
        }
    }

    /// The position after the message pattern at `index`: keyword parts
    /// (a generic keyword's type arguments first), a binary operator and
    /// its parameter, or a unary selector with its type parameters; `None`
    /// where none stands.
    fn pattern_end(&self, index: usize, steps: &mut usize) -> Option<usize> {
        let kind = self.kind(index);
        if kind == TokenKind::Keyword {
            return self.keyword_parts_end(index, steps);
        }
        if is_name(kind) {
            if self.kind(index + 1) != TokenKind::LeftBracket {
                return Some(index + 1);
            }
            let after = self.balanced_end(index + 1, steps)?;
            if self.kind(after) != TokenKind::Colon {
                return Some(after);
            }
            let parameter = self.parameter_end(after + 1, steps)?;
            return if self.kind(parameter) == TokenKind::Keyword {
                self.keyword_parts_end(parameter, steps)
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
            return self.parameter_end(position, steps);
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

    /// `(keyword name [<Type>])+` from `index`.
    fn keyword_parts_end(&self, index: usize, steps: &mut usize) -> Option<usize> {
        let mut position = index;
        while self.kind(position) == TokenKind::Keyword {
            *steps += 1;
            position = self.parameter_end(position + 1, steps)?;
        }
        Some(position)
    }

    /// `name [<Type>]` from `index`.
    fn parameter_end(&self, index: usize, steps: &mut usize) -> Option<usize> {
        *steps += 1;
        if !is_name(self.kind(index)) {
            return None;
        }
        if self.kind(index + 1) == TokenKind::LessThan {
            self.type_end(index + 1, steps)
        } else {
            Some(index + 1)
        }
    }

    /// The position after the type whose `<` is at `index`: its `>`s
    /// counted against its `<`s and its brackets balanced; `None` where a
    /// token no type holds comes first.
    fn type_end(&self, index: usize, steps: &mut usize) -> Option<usize> {
        let mut angles = 0usize;
        let mut brackets = 0usize;
        let mut position = index;
        loop {
            *steps += 1;
            let token = self.tokens.get(position)?;
            match token.kind {
                TokenKind::LessThan => angles += 1,
                TokenKind::GreaterThan => {
                    angles = angles.checked_sub(1)?;
                    if angles == 0 && brackets == 0 {
                        return Some(position + 1);
                    }
                }
                // Newspeak3's `>>` closing two types at once.
                TokenKind::BinarySelector
                    if token
                        .span
                        .text(self.source)
                        .bytes()
                        .all(|byte| byte == b'>') =>
                {
                    let closed = token.span.text(self.source).len();
                    angles = angles.saturating_sub(closed);
                    if angles == 0 && brackets == 0 {
                        return Some(position + 1);
                    }
                }
                TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    brackets += 1;
                }
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    brackets = brackets.checked_sub(1)?;
                }
                TokenKind::Dot if brackets > 0 => {}
                TokenKind::EndOfInput
                | TokenKind::Equals
                | TokenKind::Caret
                | TokenKind::Semicolon
                | TokenKind::Dot
                | TokenKind::Class
                | TokenKind::ColonColonEquals => return None,
                _ => {}
            }
            position += 1;
        }
    }

    /// The position after the group whose opener is at `index`, every
    /// bracket inside it balanced by count; `None` where the input ends
    /// first or a closer closes more than was opened.
    fn balanced_end(&self, index: usize, steps: &mut usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut position = index;
        loop {
            *steps += 1;
            match self.tokens.get(position)?.kind {
                TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    depth += 1;
                }
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(position + 1);
                    }
                }
                TokenKind::EndOfInput => return None,
                _ => {}
            }
            position += 1;
        }
    }
}
