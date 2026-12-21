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
    /// For each position, the first position at or after it whose token
    /// opens a group.
    next_opener: Vec<u32>,
    /// The last bracket that shifts the pairs around it: an opener no
    /// closer of its kind follows, which the pass keeps open, or a closer
    /// no opener takes, which closes a group before the one the text pairs
    /// it with.
    last_shifting: Option<usize>,
}

impl FreeClosers {
    /// Scans `tokens` from the end: a closer pushes its group, an opener
    /// pops its own group where it is on top, pops down to it where it is
    /// deeper and pops nothing where it is absent, and the stack's size at
    /// a position is the count there. Each token is pushed and popped at
    /// most once, which `steps` counts. Inside each of `head_types`, a
    /// type a head's `>` ends (`Heads::head_types`), an opener pairs only
    /// with a closer in the type: the pass closes the groups still open
    /// in it at its `>`, so that such an opener shifts no pair.
    pub(super) fn count(
        tokens: &[Token],
        head_types: &[(usize, usize)],
        steps: &mut usize,
    ) -> FreeClosers {
        let length = tokens.len();
        let mut closers_after = vec![0; length + 1];
        let mut closers_after_of = vec![[0; 3]; length + 1];
        let mut next_non_closer = vec![0; length + 1];
        next_non_closer[length] = to_u32(length);
        let mut partner = vec![u32::MAX; length];
        let mut next_opener = vec![to_u32(length); length + 1];
        let mut last_shifting = None;
        let mut stack: Vec<(Group, usize)> = Vec::new();
        let mut on_stack = [0usize; Group::COUNT];
        let mut types = head_types.iter().rev().peekable();
        // The head's type the scan is in: its `<`, and the closers of each
        // group on the stack where the scan entered it at its `>`.
        let mut in_type: Option<(usize, [usize; Group::COUNT])> = None;
        for index in (0..length).rev() {
            *steps += 1;
            if let Some(&(angle, end)) = types.next_if(|(_, end)| *end == index) {
                debug_assert!(in_type.is_none() && angle < end, "head types do not nest");
                in_type = Some((angle, on_stack));
            }
            let kind = tokens[index].kind;
            // A middle closes the interpolation before it and opens the
            // next: read backwards, it opens first.
            if let Some(group) = Group::opened_by(kind) {
                let base = in_type.map_or(0, |(_, base)| base[group.slot()]);
                // A closer of another kind it pops is a group's whose
                // opener the text lost inside the opener's group: the
                // opener stays unpaired, and the pairs around both hold.
                if on_stack[group.slot()] == base {
                    if in_type.is_none() {
                        last_shifting = last_shifting.max(Some(index));
                    }
                } else {
                    if let Some((_, closer)) = stack.last().filter(|(top, _)| *top == group) {
                        partner[index] = to_u32(*closer);
                    }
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
            next_opener[index] = if Group::opened_by(kind).is_some() {
                to_u32(index)
            } else {
                next_opener[index + 1]
            };
            if in_type.is_some_and(|(angle, _)| angle == index) {
                in_type = None;
            }
        }
        // The stack holds its closers innermost last, the last position
        // first.
        if let Some(&(_, closer)) = stack.first() {
            last_shifting = last_shifting.max(Some(closer));
        }
        FreeClosers {
            closers_after,
            closers_after_of,
            next_non_closer,
            partner,
            next_opener,
            last_shifting,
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
        self.last_shifting.is_none_or(|last| last < from)
    }

    /// The first position at or after `index` whose token opens a group.
    pub(super) fn next_opener(&self, index: usize) -> usize {
        self.next_opener
            .get(index)
            .map_or(index, |position| *position as usize)
    }

    /// The first position at or after `index` whose token is no bracket
    /// closer.
    pub(super) fn next_non_closer(&self, index: usize) -> usize {
        self.next_non_closer
            .get(index)
            .map_or(index, |position| *position as usize)
    }
}

/// The text's own nesting: the pairs the free-closer scan makes reading
/// no type, which nest, so that a stretch of tokens whose brackets the
/// text pairs only among themselves is told from one a pair crosses, and
/// the openers the scan leaves unpaired.
pub(super) struct Nesting {
    /// For each position, the number of pairs open before its token; one
    /// entry past the last token.
    depth: Vec<u32>,
    /// For each position, the closer of the innermost pair open before
    /// its token; `u32::MAX` where none is.
    enclosing: Vec<u32>,
    /// For each position, the number of openers before it the scan
    /// leaves unpaired.
    unpaired_before: Vec<u32>,
    /// The scan that made the pairs.
    pairs: FreeClosers,
}

impl Nesting {
    /// One scan of `tokens` for their pairs, then one walk forward that
    /// holds the closers of the pairs open, each pushed and popped once,
    /// which `steps` counts.
    pub(super) fn count(tokens: &[Token], steps: &mut usize) -> Nesting {
        let length = tokens.len();
        let pairs = FreeClosers::count(tokens, &[], steps);
        let mut depth = vec![0u32; length + 1];
        let mut enclosing = vec![u32::MAX; length];
        let mut unpaired_before = vec![0u32; length + 1];
        let mut open: Vec<usize> = Vec::new();
        let mut unpaired = 0u32;
        for index in 0..length {
            *steps += 1;
            depth[index] = to_u32(open.len());
            enclosing[index] = open.last().map_or(u32::MAX, |closer| to_u32(*closer));
            unpaired_before[index] = unpaired;
            if Group::opened_by(tokens[index].kind).is_some() && pairs.partner(index).is_none() {
                unpaired += 1;
            }
            // A string's middle closes the interpolation before it, then
            // opens the next.
            if open.last() == Some(&index) {
                open.pop();
            }
            if let Some(closer) = pairs.partner(index) {
                open.push(closer);
            }
        }
        depth[length] = to_u32(open.len());
        unpaired_before[length] = unpaired;
        Nesting {
            depth,
            enclosing,
            unpaired_before,
            pairs,
        }
    }

    /// The scan that made the pairs, which reads no type.
    pub(super) fn into_pairs(self) -> FreeClosers {
        self.pairs
    }

    /// Whether the text pairs every bracket from `first` to `last`, both
    /// included, that it pairs at all with one of them: as many pairs are
    /// open after the stretch as before it, and the innermost open before
    /// it closes after it.
    pub(super) fn holds_within(&self, first: usize, last: usize) -> bool {
        self.depth.get(last + 1) == self.depth.get(first)
            && self
                .enclosing
                .get(first)
                .is_some_and(|closer| *closer == u32::MAX || *closer as usize > last)
    }

    /// Whether the scan leaves an opener before `index` unpaired.
    pub(super) fn unpaired_before(&self, index: usize) -> bool {
        self.unpaired_before
            .get(index)
            .is_some_and(|count| *count > 0)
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
