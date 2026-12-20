//! The free-closer count: how many of the groups open at a position the
//! text closes later, so that a lift closes a group only where the text
//! never does.

use super::Group;
use crate::token::{Token, TokenKind};

/// What one backward scan over the tokens answers.
pub(super) struct FreeClosers {
    /// For each position `index`, the number of closers in
    /// `tokens[index..]` that close a group opened before `index`; one
    /// entry past the last token, which is zero.
    closers_after: Vec<u32>,
    /// The same count for each bracket group, `)`, `]` and `}`.
    closers_after_of: Vec<[u32; 3]>,
    /// For each position, the first position at or after it whose token is
    /// no bracket closer.
    next_non_closer: Vec<u32>,
    /// For each opener, the position of the closer it pops from the top
    /// of the scan's stack; `u32::MAX` for every other token.
    partner: Vec<u32>,
    /// For each bracket, whether it shifts the pairs around it: an opener
    /// no closer of its kind follows, which the pass keeps open, or a
    /// closer no opener takes, which closes a group before the one the
    /// text pairs it with.
    shifting: Vec<bool>,
    /// For each position, how many brackets at or after it shift the
    /// pairs around them (`FreeClosers::count_shifting`).
    shifting_after: Vec<u32>,
}

impl FreeClosers {
    /// Scans `tokens` from the end: a closer pushes its group, an opener
    /// pops its own group where it is on top, pops down to it where it is
    /// deeper and pops nothing where it is absent, and the stack's size at
    /// a position is the count there. Each token is pushed and popped at
    /// most once, which `steps` counts.
    pub(super) fn count(tokens: &[Token], steps: &mut usize) -> FreeClosers {
        let length = tokens.len();
        let mut closers_after = vec![0; length + 1];
        let mut closers_after_of = vec![[0; 3]; length + 1];
        let mut next_non_closer = vec![0; length + 1];
        next_non_closer[length] = to_u32(length);
        let mut partner = vec![u32::MAX; length];
        let mut shifting = vec![false; length];
        let mut stack: Vec<(Group, usize)> = Vec::new();
        let mut on_stack = [0usize; Group::COUNT];
        for index in (0..length).rev() {
            *steps += 1;
            let kind = tokens[index].kind;
            // A middle closes the interpolation before it and opens the
            // next: read backwards, it opens first.
            if let Some(group) = Group::opened_by(kind) {
                if let Some((_, closer)) = stack.last().filter(|(top, _)| *top == group) {
                    partner[index] = to_u32(*closer);
                }
                // A closer of another kind it pops is a group's whose
                // opener the text lost inside the opener's group: the
                // opener stays unpaired, and the pairs around both hold.
                if on_stack[group.slot()] == 0 {
                    shifting[index] = true;
                } else {
                    while let Some((top, _)) = stack.pop() {
                        *steps += 1;
                        on_stack[top.slot()] -= 1;
                        if top == group {
                            break;
                        }
                    }
                }
            }
            if let Some(group) = Group::closed_by(kind) {
                stack.push((group, index));
                on_stack[group.slot()] += 1;
            }
            closers_after[index] = to_u32(stack.len());
            for (slot, count) in closers_after_of[index].iter_mut().enumerate() {
                *count = to_u32(on_stack[slot]);
            }
            next_non_closer[index] = if is_bracket_closer(kind) {
                next_non_closer[index + 1]
            } else {
                to_u32(index)
            };
        }
        for &(_, closer) in &stack {
            shifting[closer] = true;
        }
        FreeClosers {
            closers_after,
            closers_after_of,
            next_non_closer,
            partner,
            shifting,
            shifting_after: Vec::new(),
        }
    }

    /// The number of closers at or after `index` that close a group opened
    /// before it.
    pub(super) fn closers_after(&self, index: usize) -> usize {
        self.closers_after
            .get(index)
            .map_or(0, |count| *count as usize)
    }

    /// The number of closers of `group`, a bracket group, at or after
    /// `index` that close a group opened before it.
    pub(super) fn closers_after_of(&self, index: usize, group: Group) -> usize {
        self.closers_after_of
            .get(index)
            .and_then(|counts| counts.get(group.slot()))
            .map_or(0, |count| *count as usize)
    }

    /// The position of the closer that closes the opener at `index` with
    /// every group between them closed, if the text has one.
    pub(super) fn partner(&self, index: usize) -> Option<usize> {
        self.partner
            .get(index)
            .filter(|position| **position != u32::MAX)
            .map(|position| *position as usize)
    }

    /// Whether no bracket at or after `from` shifts the pairs around it.
    pub(super) fn pairs_hold_from(&self, from: usize) -> bool {
        self.shifting_after
            .get(from)
            .is_none_or(|count| *count == 0)
    }

    /// Counts, for the position `index`, the brackets at or after it that
    /// shift the pairs around them, the positions after it counted
    /// already: a walk back over the tokens the pass makes anyway takes
    /// it, so that it costs no step of its own.
    pub(super) fn count_shifting(&mut self, index: usize) {
        if self.shifting_after.is_empty() {
            self.shifting_after = vec![0; self.partner.len() + 1];
        }
        self.shifting_after[index] =
            self.shifting_after[index + 1] + u32::from(self.shifting[index]);
    }

    /// The first position at or after `index` whose token is no bracket
    /// closer.
    pub(super) fn next_non_closer(&self, index: usize) -> usize {
        self.next_non_closer
            .get(index)
            .map_or(index, |position| *position as usize)
    }
}

/// Whether `kind` is `)`, `]` or `}`.
pub(super) fn is_bracket_closer(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
    )
}

/// A token index as stored: a source a span can address holds fewer
/// tokens than `u32::MAX`.
fn to_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
