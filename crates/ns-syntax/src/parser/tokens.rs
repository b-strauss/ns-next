//! The parser's tokens, held as a gap buffer so that a split costs what
//! the parse already paid for (`docs/design/frontend.md`, "Splitting a
//! token").
//!
//! The parser splits a token where the grammar reads it as several -- a
//! closing `>` off a binary selector (`r[syntax.closing-angle]`), a `||`
//! where a `|` is expected (`r[syntax.vertical-bar]`), a negative number
//! where a binary message stands (`r[lex.number.sign]`) -- and a split
//! makes the token's pieces tokens of their own, at the indices after it.
//! Inserted into a plain vector, every split shifts every later token, so
//! a source of many splits took time quadratic in its length: a mebibyte
//! of `<x: <y: 1>>.` took seconds. Here the tokens stand on either side
//! of a gap, and a split inserts at the gap, which first moves to the
//! split's index; every split stands at the cursor and is undone where it
//! was made, so the gap moves only as far as the cursor moved since the
//! last split, work the parse already did token by token. An index still
//! names the same token as it would in the vector, so the parser reads
//! and indexes the buffer as it did the vector.

use std::ops::{Index, IndexMut};

use crate::token::Token;

pub(crate) struct Tokens {
    /// The tokens before the gap, first first.
    before: Vec<Token>,
    /// The tokens after the gap, last first, so that moving the gap one
    /// token on is one pop and one push.
    after: Vec<Token>,
    /// How many tokens moving the gap has carried across it, so that a
    /// test can hold the splits' work to a bound without timing it.
    #[cfg(test)]
    pub(super) moves: usize,
}

impl Tokens {
    pub(super) fn new(tokens: Vec<Token>) -> Tokens {
        Tokens {
            before: tokens,
            after: Vec::new(),
            #[cfg(test)]
            moves: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.before.len() + self.after.len()
    }

    /// The token at `index`: every token the parser fetches or peeks at,
    /// counted as a unit of work (`crate::work`).
    pub(crate) fn get(&self, index: usize) -> Option<&Token> {
        crate::work::count(1);
        match index.checked_sub(self.before.len()) {
            None => self.before.get(index),
            Some(past_gap) => self
                .after
                .len()
                .checked_sub(past_gap + 1)
                .map(|from_end| &self.after[from_end]),
        }
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut Token> {
        crate::work::count(1);
        match index.checked_sub(self.before.len()) {
            None => self.before.get_mut(index),
            Some(past_gap) => match self.after.len().checked_sub(past_gap + 1) {
                Some(from_end) => Some(&mut self.after[from_end]),
                None => None,
            },
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Token> {
        self.before
            .iter()
            .chain(self.after.iter().rev())
            .inspect(|_| crate::work::count(1))
    }

    /// Moves the gap to stand before the token at `index`.
    fn move_gap(&mut self, index: usize) {
        let before = self.before.len();
        if index < before {
            self.after.extend(self.before.drain(index..).rev());
        } else {
            let carried = index - before;
            let from = self.after.len() - carried;
            self.before.extend(self.after.drain(from..).rev());
        }
        crate::work::count(before.abs_diff(index));
        #[cfg(test)]
        {
            self.moves += before.abs_diff(index);
        }
    }

    /// Replaces the token at `index` by `first` and the `rest` after it.
    pub(super) fn split(&mut self, index: usize, first: Token, rest: &[Token]) {
        self.move_gap(index + 1);
        self.before[index] = first;
        self.before.extend_from_slice(rest);
    }

    /// Undoes [`Tokens::split`]: the token at `index` was `original`, and
    /// the `inserted` tokens after it are the split's.
    pub(super) fn undo_split(&mut self, index: usize, original: Token, inserted: usize) {
        self.move_gap(index + 1 + inserted);
        self.before.truncate(index + 1);
        self.before[index] = original;
    }

    /// The tokens in order, as one vector.
    pub(super) fn into_vec(mut self) -> Vec<Token> {
        self.before.extend(self.after.drain(..).rev());
        self.before
    }
}

impl Index<usize> for Tokens {
    type Output = Token;

    fn index(&self, index: usize) -> &Token {
        match self.get(index) {
            Some(token) => token,
            None => panic!("token {index} of {}", self.len()),
        }
    }
}

impl IndexMut<usize> for Tokens {
    fn index_mut(&mut self, index: usize) -> &mut Token {
        let count = self.len();
        match self.get_mut(index) {
            Some(token) => token,
            None => panic!("token {index} of {count}"),
        }
    }
}
