//! Recursive-descent + Pratt parser for Newspeak3.

mod declaration;
mod expression;
pub(crate) mod repair;
mod tokens;
mod types;

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::token::{Token, TokenKind};
use tokens::Tokens;

/// Maximum nesting depth for the recursive parser productions guarded by
/// [`Parser::enter`] / [`Parser::leave`] (`parse_primary`,
/// `parse_class_declaration`, a chain of setter keywords in `parse_expression`,
/// `parse_pattern_literal`). The deepest real corpus
/// program nests in the single digits; 128 is far past any genuine program
/// and well short of the (uncatchable) debug-build stack-overflow point at
/// roughly 250 frames.
const MAX_DEPTH: u32 = 128;

/// How many steps the recovery (`docs/design/frontend.md`, "Recovery") may
/// take per token of the source: each token a speculative member parse or
/// a recovering re-parse consumes, each position rule 1's scan passes, each
/// free closer it looks up, and each member-start check the scan or a
/// recovery skip makes, with its lookahead. Each speculative member parse
/// can hold another, and the re-parse of a statement repeats the work of
/// the statements nested in it, so without a bound the work grows
/// exponentially with the nesting of half-typed members: 197 bytes nested
/// twelve deep took 0.6 s. Spent, the recovery stops looking for a member a
/// statement swallowed, and a skip stops only at a nested class or a lazy
/// slot: a file folds worse, never wrongly. The parse's work stays linear
/// in the source -- the budget's, one pass, and the speculative parses in
/// flight finishing. Ordinary edits spend little of it: twenty `)` removed
/// from `KernelTests.ns` spend 17,000 of 9.8 million, while a keyword
/// message of 8,000 parts holding an error spends it all, in 5 ms.
const RECOVERY_WORK_PER_TOKEN: usize = 256;

pub struct Parser<'a> {
    source: &'a str,
    /// The tokens as split so far, a gap buffer so that a split costs
    /// what the parse already paid for ([`Tokens`]).
    tokens: Tokens,
    position: usize,
    diagnostics: Vec<Diagnostic>,
    /// Current recursion depth across the guarded productions. Incremented by
    /// [`Parser::enter`], decremented by [`Parser::leave`].
    depth: u32,
    /// The member starts a recovering re-parse reads as the end of input
    /// (`parse_statement`), innermost last: a diagnostic there names the
    /// member, not an end of input the source does not have.
    bounds: Vec<crate::span::Span>,
    /// How many more steps the recovery may take
    /// ([`RECOVERY_WORK_PER_TOKEN`]): spent by every token bumped while
    /// `recovering`, every position `member_holding_error` scans, every
    /// free closer `inside_block_or_tuple` looks up and every
    /// `recovery_at_member_start`. Never refilled, so the whole parse is
    /// bounded, not each statement.
    recovery_work_left: usize,
    /// How many speculative member parses, recovering re-parses and
    /// member-start checks of the recovery are running, nested. Raised and
    /// lowered around one call each, so it is zero between statements.
    recovering: u32,
    /// The free closers `inside_block_or_tuple` asks for, built the first
    /// time it asks, so a source without errors never builds them.
    free_closers: Option<declaration::FreeClosers>,
    /// The end `speculative_member_end` answered for a member, keyed by
    /// the offset it starts at and the bound the parse ran under. The
    /// answer depends on the depth it was asked at and on the budget left
    /// as well; those are kept out of the key by not keeping an answer the
    /// depth guard or a spent budget cut short, so every answer kept is
    /// the member's own. Reused at a depth or with a budget that would
    /// have refused, it is better than the refusal would have been, never
    /// wrong. Each statement of a run of half-typed members asks again for
    /// the members after it.
    member_ends: std::collections::HashMap<(u32, u32), Option<u32>>,
    /// Whether a class declaration whose name an `=` and a name follow
    /// was read with a message pattern (`parse_class_declaration`), keyed
    /// by the offset of that `=`, the innermost bound after it and the
    /// depth it was parsed at -- all its choice depends on. The budget is
    /// not: the reading is decided by where each reading's first failure
    /// to derive stands, and a recovery, the budget's only spender, runs
    /// only after a failure to derive, never before the first.
    /// Each reading is tried at most once per key, so a nest of such
    /// declarations that each fail with a factory is parsed again only for
    /// the reading each level keeps, not anew for every reading of every
    /// level above it, which took work exponential in the nest's depth.
    class_readings: std::collections::HashMap<(u32, u32, u32), bool>,
    /// The depth a NewspeakNext superclass clause's message is read at,
    /// while it is: there no unary message `with` is sent, since `with`
    /// begins the next mixin application (`r[syntax.next.mixin-application]`).
    /// The unary messages of the message's arguments are read at the same
    /// depth, those inside a primary of theirs deeper, where `with` is a
    /// selector again.
    mixin_word_depth: Option<u32>,
    /// Whether a slot section that opens with two bars was read as a
    /// simultaneous one (`parse_slot_declarations`), keyed as
    /// `class_readings` is, by the offset of its first bar, the innermost
    /// bound after it and the depth, and for the same reason: the
    /// simultaneous reading is tried over the whole section first and the
    /// sequential one where it fails, so a nest of such sections in
    /// initializers that each fail the simultaneous reading -- `[ || a = [
    /// || a = 1 || a ] || a ]`, valid -- took work exponential in the
    /// nest's depth.
    slot_section_readings: std::collections::HashMap<(u32, u32, u32), bool>,
    /// How many times [`Parser::enter`] refused to go deeper: an answer
    /// the depth guard cut short depends on the depth it was asked at, so
    /// `member_ends` does not keep it.
    depth_refusals: usize,
    /// The empty parts parsed so far, for the
    /// attachment of a parse without an error (`attach::Exclusions`);
    /// rolled back with the cursor by [`Parser::restore`].
    exclusions: crate::attach::Exclusions,
    /// The tokens split -- a closing `>` off a binary selector
    /// ([`Parser::take_closing_angle`]), a `||` into two `|`
    /// ([`Parser::take_bar`]), a negative number --, in the order split,
    /// so that [`Parser::restore`] puts back the token a speculative parse
    /// split.
    splits: Vec<Split>,
    /// The indices in `diagnostics` of the refusals made where the book's
    /// grammar fails without a label (`r[syntax.peg]`): a message pattern
    /// none of whose forms begins, a binary pattern without its parameter.
    /// A choice that meets one goes on to its next alternative, where a
    /// thrown label would end the parse (`Parser::first_failure_throws`).
    plain_failures: Vec<usize>,
    /// Whether a statement's recovery keeps the diagnostic it drops, put
    /// before what it reports instead: set for `parse` and
    /// `parse_code_body`, whose first diagnostic is the book's refusal,
    /// the first derivation failure of the parse without recovery; left
    /// unset for `parse_for_editor`, which shows the member it recovered.
    keeps_dropped_failure: bool,
    /// Whether the parse never looks at a statement again and finds no
    /// member start inside what a production reads, as the editor's mode
    /// does, without its placements and closer bookkeeping
    /// (`Parser::without_relook`): the editor's first read of a source,
    /// which answers `parse`'s module where the source has no error and
    /// costs no recovery work where it has one.
    reads_without_relook: bool,
    /// Whether the read stops at its first derivation failure, as the
    /// editor's first read of a source does (`Parser::stopping_at_first_failure`):
    /// it only decides whether the source is accepted, and a source with
    /// an error is read again by the repair pass, so reading it on would
    /// be spent for nothing.
    stops_at_first_failure: bool,
    /// The index among the diagnostics of the failure the read stopped
    /// at, while it stands: the cursor is held at the end of input, so
    /// that every production ends as at the end of a text. A restore that
    /// discards the failure resumes the read where the checkpoint stood.
    stopped_at: Option<usize>,
    /// How many lookaheads are open (`Parser::begin_lookahead`): a
    /// speculation that is always undone, whose answer must be the one a
    /// read to the end gives, so that a failure inside one never stops
    /// the read.
    lookaheads: u32,
    /// The dialect the source is written in (`r[syntax.dialect]`): a
    /// module's, which the lexer decided before its first token
    /// (`lexer::dialect_of`, `r[lex.next.dialect]`), or the one a code body
    /// standing alone is read in. The parser takes it from its caller and
    /// never decides it again, so that the lexer's tokens and the parser's
    /// productions are one dialect's. Every production NewspeakNext
    /// changes branches on it (`r[syntax.dialect]`).
    dialect: Dialect,
    /// The rule of the label the book's grammar meets where the
    /// expression being parsed cannot begin (`r[syntax.peg]`): the closer
    /// of the body a statement stands in, `syntax.statements` after a `^`,
    /// `syntax.primary` in parentheses and a keyword's argument, the
    /// rule of the construct an initializer or an element stands in.
    expression_rule: &'static str,
    /// The rule of the label met where a statement of the body being
    /// parsed is not followed by a `.` or the body's end: the closer of a
    /// method's, a block's or a code body's standing alone.
    closer_rule: &'static str,
    /// Every step the parse takes -- each token bumped, each position the
    /// recovery scans or checks for a member, each closer it looks up -- so
    /// a test can hold the parse's work to a bound without timing it.
    #[cfg(test)]
    steps: usize,
    /// How many tokens the splits standing behind the cursor have
    /// inserted: a token at the cursor is the one R's output holds at the
    /// cursor less this many, so that the editor's mode finds a placement
    /// by R's index.
    split_inserted: usize,
    /// The editor's mode over R's tokens (`Parser::reading_repaired_stream`),
    /// `None` for `parse`, `parse_code_body` and every other reading.
    editor: Option<Box<EditorState>>,
}

/// What the editor's mode keeps (`docs/design/frontend.md`, "The
/// parser's local repair"): R's placements by the index of the token
/// they start at, the closers the open groups expect, the bounds and the
/// closers skipped.
struct EditorState {
    /// For each of R's tokens, the index of the closer of the placed
    /// header, side or body it opens, `NOT_PLACED` where it opens none.
    group_end: Vec<usize>,
    /// For each token, the kind of the placed group it opens.
    group_kind: Vec<Option<repair::PlacedKind>>,
    /// The module's class's groups as R placed them; none for a side's
    /// members read alone.
    root: ClassGroups,
    /// Each nested class's groups as R placed them, by the index of its
    /// `class` among R's tokens (`repair::PlacedClass`).
    nested: std::collections::HashMap<usize, ClassGroups>,
    /// The groups of each class declaration being read, innermost last; an
    /// object literal's none.
    classes: Vec<ClassGroups>,
    /// Whether the next class declaration read is the module's class.
    module_class_next: bool,
    /// For each of R's tokens, the index of the token that ends the reach
    /// of the placed member it begins, `NOT_PLACED` where it begins none.
    member_end: Vec<usize>,
    /// The closers the open groups expect, innermost last.
    open_closers: Vec<TokenKind>,
    /// How many of `open_closers` each slot holds (`closer_slot`).
    open_counts: [usize; CLOSER_SLOTS],
    /// Every closer popped from `open_closers`, with the index it stood
    /// at, so that `restore` rebuilds the stack a speculation changed
    /// below its checkpoint's height.
    popped_closers: Vec<(usize, TokenKind)>,
    /// The bounds, innermost last.
    bounds: Vec<EditorBound>,
    /// The closers skipped because no open group expects them.
    skipped_closers: Vec<SkippedCloser>,
}

/// A closer the editor's parser skipped because no open group expected
/// it: one of the source's, or a zero-width closer R wrote for a group the
/// parser closed earlier by its own rule.
#[derive(Clone, Copy)]
pub(crate) struct SkippedCloser {
    /// Its index among the parser's tokens, which only the editor's edits
    /// read (`editor_edits`), and among R's.
    #[cfg(feature = "test-support")]
    pub(crate) index: usize,
    pub(crate) repaired: Option<usize>,
    pub(crate) span: crate::span::Span,
}

/// A placement's end standing as the end of input while its content is
/// read: the token at it reads as `EndOfInput` (`Parser::push_bound`).
struct EditorBound {
    /// The token's index when the bound was pushed, and the splits'
    /// insertions then: the splits since stand before it and move it on.
    index: usize,
    inserted: usize,
    /// The token the bound stands for, where this bound replaced it; `None`
    /// where an enclosing bound or the input's end already stood there.
    original: Option<Token>,
    /// How many closers were open when the bound was pushed, by slot: the
    /// closers expected inside the bound are those above them.
    base: [usize; CLOSER_SLOTS],
    /// For a code body's or a header's bound at a zero-width closer R
    /// wrote, the group's closer: one the source writes inside the bound,
    /// where no group inside expects it, ends the group there
    /// (`Parser::push_group_bound`).
    early_closer: Option<TokenKind>,
}

/// A class's groups as R placed them, R's indices: the openers of its
/// header, instance side and class side, and its instance side's closer.
/// The parser skips what stands before each, read where its cursor is
/// before it (`Parser::class_body_ahead`).
#[derive(Clone, Copy, Default)]
struct ClassGroups {
    header: Option<usize>,
    side: Option<usize>,
    class_side: Option<usize>,
    side_end: Option<usize>,
}

/// A placement's index meaning none.
const NOT_PLACED: usize = usize::MAX;

/// The slots `EditorState::open_counts` keeps a count in: the three
/// brackets, an interpolation's tail and a type annotation's `>`.
const CLOSER_SLOTS: usize = 5;

/// The slot of an expected closer.
fn closer_slot(kind: TokenKind) -> Option<usize> {
    match kind {
        TokenKind::RightParenthesis => Some(0),
        TokenKind::RightBracket => Some(1),
        TokenKind::RightBrace => Some(2),
        TokenKind::StringTail | TokenKind::StringMiddle => Some(3),
        TokenKind::GreaterThan => Some(4),
        _ => None,
    }
}

/// Whether `kind` closes a group the editor's mode tracks: a bracket or
/// an interpolation's middle or tail. A type's `>` is no such closer: it
/// is an operator outside a type, and never skipped.
pub(super) fn is_group_closer(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::StringTail
            | TokenKind::StringMiddle
    )
}

/// Where a speculative parse started, so that [`Parser::restore`] undoes
/// everything it did.
#[derive(Clone, Copy)]
pub(crate) struct Checkpoint {
    pub(crate) position: usize,
    pub(crate) diagnostics: usize,
    empty_bars: usize,
    empty_class_sides: usize,
    joined_selectors: usize,
    splits: usize,
    /// The editor's open closers, popped closers and skipped closers then.
    open_closers: usize,
    popped_closers: usize,
    skipped_closers: usize,
}

/// A token the parser split -- a binary selector into a closing `>` and
/// the tokens of the rest of its characters, a `||` into two `|`, or a
/// negative number into `-` and the number -- recorded so that `restore`
/// undoes it: the token at `index` was `original`, and the `inserted`
/// tokens after it are the split's. Every change to the tokens is one, so
/// the splits are undone newest first and each index is exact.
#[derive(Clone, Copy)]
pub(crate) struct Split {
    index: usize,
    original: Token,
    inserted: usize,
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str, tokens: Vec<Token>) -> Parser<'a> {
        let recovery_work_left = tokens.len().saturating_mul(RECOVERY_WORK_PER_TOKEN);
        Parser {
            source,
            tokens: Tokens::new(tokens),
            position: 0,
            diagnostics: Vec::new(),
            depth: 0,
            bounds: Vec::new(),
            recovery_work_left,
            recovering: 0,
            free_closers: None,
            member_ends: std::collections::HashMap::new(),
            class_readings: std::collections::HashMap::new(),
            mixin_word_depth: None,
            slot_section_readings: std::collections::HashMap::new(),
            depth_refusals: 0,
            exclusions: crate::attach::Exclusions::default(),
            splits: Vec::new(),
            plain_failures: Vec::new(),
            keeps_dropped_failure: false,
            reads_without_relook: false,
            stops_at_first_failure: false,
            stopped_at: None,
            lookaheads: 0,
            dialect: Dialect::Newspeak3,
            expression_rule: "syntax.compilation-unit",
            closer_rule: "syntax.code-body",
            #[cfg(test)]
            steps: 0,
            split_inserted: 0,
            editor: None,
        }
    }

    /// The editor's mode over R's tokens: each group and member `placed`
    /// names is read with its end as the end of input, a production
    /// meeting a token its closer is not inserts or skips as "The parser's
    /// local repair" says, no statement is looked at again and no budget is
    /// spent. With no placements it reads a source as `parse` does, but
    /// for the statements' re-look, which it never makes.
    pub(crate) fn reading_repaired_stream(
        mut self,
        placed: &[repair::Placed],
        classes: &[repair::PlacedClass],
    ) -> Parser<'a> {
        let count = self.tokens.len();
        let mut group_end = vec![NOT_PLACED; count];
        let mut group_kind = vec![None; count];
        let mut member_end = vec![NOT_PLACED; count];
        for placement in placed {
            if placement.start >= count || placement.end >= count {
                debug_assert!(false, "a placement lies in R's tokens");
                continue;
            }
            match placement.kind {
                repair::PlacedKind::Member => member_end[placement.start] = placement.end,
                kind => {
                    group_end[placement.start] = placement.end;
                    group_kind[placement.start] = Some(kind);
                }
            }
        }
        // The module's class's groups: the first placement, a header or an
        // instance side, every other inside or after them.
        let first_after = |kind: repair::PlacedKind, after: usize| {
            placed
                .iter()
                .find(|placement| placement.kind == kind && placement.start > after)
        };
        let (root_header, root_side) = match placed.first() {
            Some(header) if header.kind == repair::PlacedKind::Header => (
                Some(header),
                first_after(repair::PlacedKind::InstanceSide, header.end),
            ),
            Some(side) if side.kind == repair::PlacedKind::InstanceSide => (None, Some(side)),
            _ => (None, None),
        };
        let root_class_side = root_side
            .and_then(|side| first_after(repair::PlacedKind::ClassSide, side.end))
            .map(|side| side.start);
        let root = ClassGroups {
            header: root_header.map(|header| header.start),
            side: root_side.map(|side| side.start),
            class_side: root_class_side,
            side_end: root_side.map(|side| side.end),
        };
        let nested = classes
            .iter()
            .map(|class| {
                let groups = ClassGroups {
                    header: class.header,
                    side: class.side.map(|(start, _)| start),
                    class_side: class.class_side,
                    side_end: class.side.map(|(_, end)| end),
                };
                (class.class, groups)
            })
            .collect();
        self.editor = Some(Box::new(EditorState {
            group_end,
            group_kind,
            root,
            nested,
            classes: Vec::new(),
            module_class_next: true,
            member_end,
            open_closers: Vec::new(),
            open_counts: [0; CLOSER_SLOTS],
            popped_closers: Vec::new(),
            bounds: Vec::new(),
            skipped_closers: Vec::new(),
        }));
        self
    }

    /// [`Parser::reading_repaired_stream`] over R's tokens and placements
    /// of a side's members standing alone (`repair::RepairStart::Side`):
    /// no placement is the module's class's, so that a nested class among
    /// the members is read as the nested class it is.
    pub(crate) fn reading_repaired_side(
        self,
        placed: &[repair::Placed],
        classes: &[repair::PlacedClass],
    ) -> Parser<'a> {
        let mut parser = self.reading_repaired_stream(placed, classes);
        if let Some(editor) = parser.editor.as_mut() {
            editor.root = ClassGroups::default();
            editor.module_class_next = false;
        }
        parser
    }

    /// Makes the read start at `depth` levels of the depth guard
    /// (`r[syntax.nesting-limit]`), as a side of a class nested `depth`
    /// classes deep is read in its module: a region of its members nests
    /// no deeper than the module would let it.
    pub(crate) fn at_depth(mut self, depth: u32) -> Parser<'a> {
        self.depth = depth;
        self
    }

    /// The steps the parse took, which a test holds to a bound; none
    /// outside a test, which counts none.
    pub(crate) fn steps(&self) -> usize {
        #[cfg(test)]
        let steps = self.steps;
        #[cfg(not(test))]
        let steps = 0;
        steps
    }

    /// The closers skipped because no open group expects them.
    pub(crate) fn skipped_closers(&self) -> &[SkippedCloser] {
        self.editor
            .as_ref()
            .map_or(&[], |editor| editor.skipped_closers.as_slice())
    }

    /// The start of the innermost bound after `start` -- a recovering
    /// re-parse's or the editor's --, `u32::MAX` where none stands: a
    /// reading kept for a declaration depends on it.
    pub(super) fn innermost_bound_after(&self, start: u32) -> u32 {
        let editor_bounds = self.editor.iter().flat_map(|editor| {
            editor
                .bounds
                .iter()
                .filter_map(|bound| bound.original.map(|original| original.span.start))
        });
        self.bounds
            .iter()
            .map(|bound| bound.start)
            .chain(editor_bounds)
            .filter(|bound| *bound > start)
            .min()
            .unwrap_or(u32::MAX)
    }

    /// Whether the parser reads R's tokens for the editor.
    pub(super) fn in_editor_mode(&self) -> bool {
        self.editor.is_some()
    }

    /// The index in R's tokens of the token at the cursor: every split
    /// stands behind it.
    fn repaired_index(&self) -> Option<usize> {
        self.position.checked_sub(self.split_inserted)
    }

    /// In the editor's mode, the index of the closer of the placed group
    /// whose opener stands at the cursor.
    pub(super) fn placed_group_end(&self) -> Option<usize> {
        let editor = self.editor.as_ref()?;
        let index = self.repaired_index()?;
        let end = *editor.group_end.get(index)?;
        (end != NOT_PLACED && end > index).then(|| self.position + (end - index))
    }

    /// In the editor's mode, the kind of the placed group whose opener
    /// stands at the cursor.
    pub(super) fn placed_group_kind(&self) -> Option<repair::PlacedKind> {
        let editor = self.editor.as_ref()?;
        let index = self.repaired_index()?;
        *editor.group_kind.get(index)?
    }

    /// The groups of the class declaration being read: the innermost
    /// one entered, or the module's class before it is entered.
    fn class_groups(&self) -> Option<ClassGroups> {
        let editor = self.editor.as_ref()?;
        Some(editor.classes.last().copied().unwrap_or(editor.root))
    }

    /// In the editor's mode, enters the class declaration whose access
    /// modifier or `class` stands at the cursor: its groups as R placed
    /// them, the module's class's for the first one a module reads.
    /// Answers whether it entered one, for `leave_class_groups`.
    pub(super) fn enter_class_groups(&mut self) -> bool {
        let class = if self.at_kind(TokenKind::Class) {
            self.repaired_index()
        } else {
            self.repaired_index().map(|index| index + 1)
        };
        let Some(editor) = self.editor.as_mut() else {
            return false;
        };
        let groups = if editor.module_class_next {
            editor.module_class_next = false;
            editor.root
        } else {
            class
                .and_then(|class| editor.nested.get(&class).copied())
                .unwrap_or_default()
        };
        editor.classes.push(groups);
        true
    }

    /// In the editor's mode, enters an object literal's class body, whose
    /// groups R places none of.
    pub(super) fn enter_no_class_groups(&mut self) -> bool {
        let Some(editor) = self.editor.as_mut() else {
            return false;
        };
        editor.classes.push(ClassGroups::default());
        true
    }

    /// Leaves the class declaration `enter_class_groups` entered.
    pub(super) fn leave_class_groups(&mut self, entered: bool) {
        if entered && let Some(editor) = self.editor.as_mut() {
            editor.classes.pop();
        }
    }

    /// In the editor's mode, where the first group of the class being
    /// read -- its header, or its instance side where R placed no header
    /// -- stands, while the cursor is before it: the parser's index.
    pub(super) fn class_body_ahead(&self) -> Option<usize> {
        let groups = self.class_groups()?;
        self.ahead(groups.header.or(groups.side)?)
    }

    /// The kind of the token at `index`, the parser's, as written where
    /// the innermost bound stands on it: a class's head asks whether its
    /// header's opener follows, which its bound stands on.
    pub(super) fn kind_beyond_bound(&self, index: usize) -> TokenKind {
        let kind = self.kind_at(index);
        if kind != TokenKind::EndOfInput {
            return kind;
        }
        self.editor
            .as_ref()
            .and_then(|editor| editor.bounds.last())
            .filter(|bound| bound.index + (self.split_inserted - bound.inserted) == index)
            .and_then(|bound| bound.original)
            .map_or(kind, |original| original.kind)
    }

    /// `class_body_ahead` for the instance side of the class being read.
    pub(super) fn class_side_ahead(&self) -> Option<usize> {
        self.ahead(self.class_groups()?.side?)
    }

    /// `class_body_ahead` for the class side of the class being read,
    /// while the cursor is past its instance side's closer: a nested
    /// class's class side stands before it.
    pub(super) fn class_class_side_ahead(&self) -> Option<usize> {
        let groups = self.class_groups()?;
        let side_end = groups.side_end?;
        if self.repaired_index()? <= side_end {
            return None;
        }
        self.ahead(groups.class_side?)
    }

    /// Whether the cursor stands on the opener of the class side R placed
    /// for the class being read.
    pub(super) fn at_class_class_side(&self) -> bool {
        let Some(groups) = self.class_groups() else {
            return false;
        };
        let Some(index) = self.repaired_index() else {
            return false;
        };
        groups.class_side == Some(index) && groups.side_end.is_some_and(|side_end| index > side_end)
    }

    /// The parser's index of R's token `repaired`, where it lies after the
    /// cursor.
    fn ahead(&self, repaired: usize) -> Option<usize> {
        let index = self.repaired_index()?;
        (repaired > index).then(|| self.position + (repaired - index))
    }

    /// Skips the tokens before `index`, the parser's, with one diagnostic
    /// under `rule` where any is skipped.
    pub(super) fn skip_to_index(&mut self, index: usize, message: &str, rule: &'static str) {
        if self.position >= index || self.at_kind(TokenKind::EndOfInput) {
            return;
        }
        let token = self.current();
        self.push_refusal(token.span, message, rule);
        while self.position < index && !self.at_kind(TokenKind::EndOfInput) {
            self.bump();
        }
    }

    /// In the editor's mode, the index of the token that ends the reach of
    /// the placed member whose first token stands at the cursor.
    pub(super) fn placed_member_end(&self) -> Option<usize> {
        let editor = self.editor.as_ref()?;
        let index = self.repaired_index()?;
        let end = *editor.member_end.get(index)?;
        (end != NOT_PLACED && end > index).then(|| self.position + (end - index))
    }

    /// Makes the token at `index` read as the end of input until
    /// [`Parser::pop_bound`]: `bump` never passes it, so nothing read
    /// inside reaches past it. A token an enclosing bound, or the input's
    /// end, already stands at is left as it is.
    pub(super) fn push_bound(&mut self, index: usize) {
        let inserted = self.split_inserted;
        let original = match self.tokens.get(index) {
            Some(token) if token.kind != TokenKind::EndOfInput => Some(*token),
            _ => None,
        };
        if original.is_some() {
            self.tokens[index].kind = TokenKind::EndOfInput;
        }
        let Some(editor) = self.editor.as_mut() else {
            debug_assert!(false, "a bound is the editor's");
            return;
        };
        editor.bounds.push(EditorBound {
            index,
            inserted,
            original,
            base: editor.open_counts,
            early_closer: None,
        });
    }

    /// Pushes the bound of a placed code body or header whose opener was
    /// just taken and its closer recorded open (`Parser::opened`), at the
    /// placement's closer `index`. Where that closer is one R wrote, a
    /// zero-width token, R placed it on the evidence of a member after it;
    /// a closer of the group's kind the source writes before it, which no
    /// group inside expects, is then one that only a group the parser
    /// closed by its own rule -- a parenthesis at the end of its statement
    /// -- left free, and it closes the group where it stands, as a plain
    /// stack pairs it.
    pub(super) fn push_group_bound(&mut self, index: usize) {
        let synthetic = self.tokens.get(index).is_some_and(|token| {
            token.kind != TokenKind::EndOfInput && token.span.start == token.span.end
        });
        self.push_bound(index);
        if let Some(editor) = self.editor.as_mut()
            && synthetic
        {
            let closer = editor.open_closers.last().copied();
            if let Some(bound) = editor.bounds.last_mut() {
                bound.early_closer = closer;
            }
        }
    }

    /// Lifts the innermost bound: its token reads as itself again.
    pub(super) fn pop_bound(&mut self) {
        let inserted = self.split_inserted;
        let Some(bound) = self.editor.as_mut().and_then(|editor| editor.bounds.pop()) else {
            debug_assert!(false, "a bound to lift");
            return;
        };
        if let Some(original) = bound.original {
            let index = bound.index + inserted.saturating_sub(bound.inserted);
            debug_assert!(
                self.tokens.get(index).is_some_and(
                    |token| token.span == original.span && token.kind == TokenKind::EndOfInput
                ),
                "the bound stays at its token"
            );
            if let Some(token) = self.tokens.get(index).copied()
                && token.span == original.span
                && token.kind == TokenKind::EndOfInput
            {
                self.tokens[index] = original;
            }
        }
    }

    /// In the editor's mode, records that a group whose closer is
    /// `closer` is open; a no-op outside it.
    pub(super) fn opened(&mut self, closer: TokenKind) {
        if let Some(editor) = self.editor.as_mut()
            && let Some(slot) = closer_slot(closer)
        {
            editor.open_closers.push(closer);
            editor.open_counts[slot] += 1;
        }
    }

    /// In the editor's mode, records that the innermost open group closed;
    /// a no-op outside it.
    pub(super) fn closed(&mut self) {
        if let Some(editor) = self.editor.as_mut()
            && let Some(closer) = editor.open_closers.pop()
        {
            editor
                .popped_closers
                .push((editor.open_closers.len(), closer));
            if let Some(slot) = closer_slot(closer) {
                editor.open_counts[slot] -= 1;
            }
        }
    }

    /// In the editor's mode, whether an open group inside the innermost
    /// bound expects `kind` as its closer.
    pub(super) fn closer_expected(&self, kind: TokenKind) -> bool {
        let (Some(editor), Some(slot)) = (self.editor.as_ref(), closer_slot(kind)) else {
            return false;
        };
        let Some(bound) = editor.bounds.last() else {
            return editor.open_counts[slot] > 0;
        };
        editor.open_counts[slot] > bound.base[slot] || bound.early_closer == Some(kind)
    }

    /// In the editor's mode, whether the cursor is at a closer no open
    /// group inside the innermost bound expects.
    pub(super) fn at_stray_closer(&self) -> bool {
        self.in_editor_mode() && is_group_closer(self.peek()) && !self.closer_expected(self.peek())
    }

    /// Skips the stray closer at the cursor, with one diagnostic under
    /// `rule`, recorded among the skipped closers.
    ///
    /// A zero-width closer is R's, written for a group the parser closed
    /// earlier by its own rule -- a parenthesis at the end of its
    /// statement --: R reported it where it wrote it, so it is passed
    /// without a word.
    pub(super) fn skip_stray_closer(&mut self, rule: &'static str) {
        let token = self.current();
        if token.span.start != token.span.end {
            self.push_refusal(
                token.span,
                &format!("unexpected `{}`: it closes no open group", self.text(token)),
                rule,
            );
        }
        #[cfg(feature = "test-support")]
        let index = self.position;
        let repaired = self.repaired_index();
        if let Some(editor) = self.editor.as_mut() {
            editor.skipped_closers.push(SkippedCloser {
                #[cfg(feature = "test-support")]
                index,
                repaired,
                span: token.span,
            });
        }
        self.bump();
    }

    /// Inserts a zero-width `closer` before the cursor, at the end of the
    /// token before it, and takes it: a split, so that `restore` undoes it.
    fn insert_closer(&mut self, closer: TokenKind) -> Token {
        let Some(previous_index) = self.position.checked_sub(1) else {
            let current = self.current();
            let token = Token {
                kind: closer,
                span: crate::span::Span::new(current.span.start, current.span.start),
            };
            self.split_current(token, &[current]);
            return self.bump();
        };
        let previous = self.tokens[previous_index];
        let end = previous.span.end;
        let token = Token {
            kind: closer,
            span: crate::span::Span::new(end, end),
        };
        self.splits.push(Split {
            index: previous_index,
            original: previous,
            inserted: 1,
        });
        self.split_inserted += 1;
        self.tokens.split(previous_index, previous, &[token]);
        self.bump()
    }

    /// In the editor's mode, takes `closer`, inserting it or skipping
    /// stray closers first, as "The parser's local repair" says: the
    /// closer itself is taken; at a bound, the end of input, a closer an
    /// enclosing open group expects or, for a type's closer, a type's `>`,
    /// a zero-width one is inserted, with the production's refusal
    /// `message` and `rule`; a closer no open group expects is skipped and
    /// the cursor looked at again; any other token is refused as the
    /// production refuses it and skipped, balanced, up to a closer, a token
    /// of `stops` or the end of input, and the cursor looked at again. The
    /// production's refusal is given once, and not at all where
    /// `reported` says the fault's token was refused already -- one
    /// diagnostic for one fault, as `parse` gives it.
    ///
    /// Answers the closer the source writes there, or `None` where it
    /// writes none -- a zero-width closer, R's or inserted here -- as
    /// `Delimiters::close` says.
    pub(super) fn repair_closer(
        &mut self,
        closer: TokenKind,
        rule: &'static str,
        message: &dyn Fn(&str) -> String,
        stops: &[TokenKind],
        reported: bool,
    ) -> Option<Token> {
        let token = self.repair_closer_token(closer, rule, message, stops, reported);
        (token.span.start != token.span.end).then_some(token)
    }

    /// `repair_closer`'s closer, zero-width where the source writes none.
    pub(super) fn repair_closer_token(
        &mut self,
        closer: TokenKind,
        rule: &'static str,
        message: &dyn Fn(&str) -> String,
        stops: &[TokenKind],
        mut reported: bool,
    ) -> Token {
        loop {
            let token = self.current();
            if token.kind == closer {
                return self.bump();
            }
            let type_closer = matches!(
                closer,
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
            ) && self.closer_expected(TokenKind::GreaterThan)
                && self.at_closing_angle();
            if token.kind == TokenKind::EndOfInput
                || (is_group_closer(token.kind) && self.closer_expected(token.kind))
                || type_closer
            {
                if !reported {
                    let found = self.found(token);
                    self.push_refusal(token.span, &message(&found), rule);
                }
                return self.insert_closer(closer);
            }
            if is_group_closer(token.kind) {
                self.skip_stray_closer(rule);
                continue;
            }
            if !reported {
                let found = self.found(token);
                self.push_refusal(token.span, &message(&found), rule);
                reported = true;
            }
            let before = self.position;
            self.skip_balanced(stops);
            if self.position == before || stops.contains(&self.peek()) {
                return self.insert_closer(closer);
            }
        }
    }

    /// Makes a statement's recovery keep the diagnostic it drops
    /// (`Parser::keeps_dropped_failure`), as `parse` and `parse_code_body`
    /// need.
    pub fn keeping_dropped_failures(mut self) -> Parser<'a> {
        self.keeps_dropped_failure = true;
        self
    }

    /// Makes the parse read without rule 1's re-look and without member
    /// starts inside a production, as the editor's mode reads
    /// (`Parser::reads_without_relook`).
    pub(crate) fn without_relook(mut self) -> Parser<'a> {
        self.reads_without_relook = true;
        self
    }

    /// Makes the read stop at its first derivation failure
    /// (`Parser::stops_at_first_failure`). Whether the source is accepted
    /// is its answer: where no derivation failure stops it, it read the
    /// source to the end as a read that does not stop would. Every
    /// speculation keeps or undoes a failure by whether one occurred since
    /// its checkpoint, which is the same in both reads, and the
    /// speculations that decide otherwise are lookaheads, in which no
    /// failure stops the read; so where the stopping read keeps a failure
    /// the read to the end keeps it too.
    pub(crate) fn stopping_at_first_failure(mut self) -> Parser<'a> {
        self.stops_at_first_failure = true;
        self
    }

    /// A checkpoint for a lookahead, which [`Parser::end_lookahead`] or,
    /// for a skip whose cursor stays where it went,
    /// [`Parser::end_skipped`] closes: inside one no failure stops the
    /// read (`Parser::lookaheads`).
    pub(super) fn begin_lookahead(&mut self) -> Checkpoint {
        self.lookaheads += 1;
        self.checkpoint()
    }

    /// Restores a lookahead's checkpoint and closes it.
    pub(super) fn end_lookahead(&mut self, checkpoint: Checkpoint) {
        self.lookaheads -= 1;
        self.restore(checkpoint);
    }

    /// Drops what a skip begun with [`Parser::begin_lookahead`] refused,
    /// the cursor left where the skip went, and closes it.
    pub(super) fn end_skipped(&mut self, checkpoint: Checkpoint) {
        self.lookaheads -= 1;
        self.drop_diagnostics_since(checkpoint);
    }

    /// Moves the cursor back to `position` after a failure, to skip what
    /// the failure left from there -- unless the read stopped at it, whose
    /// cursor stays at the end of input.
    pub(super) fn rewind_after_failure(&mut self, position: usize) {
        if self.stopped_at.is_none() {
            self.position = position;
        }
    }

    /// Stops the read at the diagnostic just pushed, if it should
    /// (`Parser::stops_at_first_failure`).
    #[cold]
    #[inline(never)]
    fn stop_if_first_failure(&mut self) {
        if self.stops_at_first_failure
            && self.stopped_at.is_none()
            && self.lookaheads == 0
            && let Some(index) = self.diagnostics.len().checked_sub(1)
            && !is_condition(&self.diagnostics[index])
        {
            self.stopped_at = Some(index);
            self.position = self.tokens.len() - 1;
        }
    }

    /// Whether the parse never looks at a statement again: the editor's
    /// mode or a read `without_relook`.
    pub(super) fn reads_without_relook(&self) -> bool {
        self.reads_without_relook || self.editor.is_some()
    }

    /// The parser over a source written in `dialect`: for a module the
    /// dialect its lexer read it in, `lexer::dialect_of`'s, and for a code
    /// body standing alone the dialect of the module it stands in.
    pub fn in_dialect(source: &'a str, tokens: Vec<Token>, dialect: Dialect) -> Parser<'a> {
        let mut parser = Parser::new(source, tokens);
        parser.dialect = dialect;
        parser
    }

    /// Enter a guarded recursive production. Returns `false` once the nesting
    /// limit is exceeded; the caller must then push a diagnostic, recover, and
    /// return a placeholder node instead of recursing. Every call must be
    /// paired with exactly one [`Parser::leave`] on every return path (both the
    /// `true` and the `false` branch), so the count never leaks.
    fn enter(&mut self) -> bool {
        self.depth += 1;
        let allowed = self.depth <= MAX_DEPTH;
        if !allowed {
            self.depth_refusals += 1;
        }
        allowed
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn current(&self) -> Token {
        self.tokens[self.position.min(self.tokens.len() - 1)]
    }

    fn peek(&self) -> TokenKind {
        self.current().kind
    }

    // One-token lookahead, used by the message-send precedence ladder.
    fn peek2(&self) -> TokenKind {
        self.tokens
            .get(self.position + 1)
            .map_or(TokenKind::EndOfInput, |token| token.kind)
    }

    fn at_kind(&self, kind: TokenKind) -> bool {
        self.peek() == kind
    }

    /// Consumes the current token, never an end of input: neither the real
    /// one nor the bound a recovering re-parse sets (`parse_statement`), so
    /// nothing parsed under that bound reaches past it.
    fn bump(&mut self) -> Token {
        let token = self.current();
        if self.position < self.tokens.len() - 1 && token.kind != TokenKind::EndOfInput {
            self.position += 1;
            self.count_step();
            if self.recovering > 0 {
                self.recovery_work_left = self.recovery_work_left.saturating_sub(1);
            }
        }
        token
    }

    /// A step of the parse's work, which only the tests count (`steps`, and
    /// `crate::work` for the steps no token fetch shows, a walk over the
    /// free closers' table among them).
    fn count_step(&mut self) {
        crate::work::count(1);
        #[cfg(test)]
        {
            self.steps += 1;
        }
    }

    /// The span of the last token consumed: where a node that recovery ended
    /// early ends, so its span never reaches an unrelated token after it.
    pub(super) fn previous_span(&self) -> crate::span::Span {
        match self.position.checked_sub(1) {
            Some(index) => self.tokens[index].span,
            None => self.current().span,
        }
    }

    /// What a diagnostic says it found at `token`.
    ///
    /// In the editor's mode a bound is described by the token it stands
    /// for, so that one token is never described two ways.
    fn found(&self, token: Token) -> String {
        if token.kind == TokenKind::EndOfInput
            && let Some(editor) = self.editor.as_ref()
            && let Some(original) = editor.bounds.iter().rev().find_map(|bound| {
                bound
                    .original
                    .filter(|original| original.span == token.span)
            })
        {
            return format!("{:?}", original.kind);
        }
        if token.kind == TokenKind::EndOfInput && self.bounds.contains(&token.span) {
            "the start of the next member".to_string()
        } else {
            format!("{:?}", token.kind)
        }
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at_kind(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// `eat`, answering the token consumed.
    fn eat_token(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at_kind(kind) {
            Some(self.bump())
        } else {
            None
        }
    }

    /// Consumes a token of `kind`, or refuses the text under `rule`, the
    /// rule of the production that expects the token there and fails to
    /// derive without it.
    fn expect(&mut self, kind: TokenKind, rule: &'static str) -> Option<Token> {
        if self.at_kind(kind) {
            Some(self.bump())
        } else {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!("expected {kind:?}, found {}", self.found(token)),
                rule,
            );
            None
        }
    }

    // Returns `&'a str`, not an elided lifetime: the slice borrows
    // `self.source: &'a str`, not `&self`, so a caller can write
    // `self.text(self.bump())` without a borrow-checker conflict.
    fn text(&self, token: Token) -> &'a str {
        token.span.text(self.source)
    }

    /// Whether the current token can be an `identifier` (§4.2's `id`).
    fn at_name(&self) -> bool {
        is_name(self.peek())
    }

    fn identifier(&mut self) -> Identifier {
        let token = self.bump();
        Identifier {
            name: self.text(token).to_string(),
            span: token.span,
        }
    }

    /// §4.1: `self`, `super`, `outer`, `true`, `false` and `nil` are
    /// reserved words, so a program may not declare or send one as an
    /// ordinary identifier. The lexer keeps them identifiers, as the canonical
    /// grammar does (`identifier = tokenFor: id`); the parser refuses them at
    /// every place an identifier is declared or sent, with a message naming
    /// that place (`docs/design/frontend.md`, "The six reserved words").
    /// `role` completes "cannot ...": "name a parameter", "be assigned".
    ///
    /// The refusal is a condition on a tree already derived, as Bracha's
    /// compiler checks it, never a failure to derive: it is pushed under
    /// [`RESERVED_WORD`], which [`Parser::first_derivation_failure_since`]
    /// passes over, so that a forbidden word is an error and never a reason
    /// to read the text another way (`r[syntax.reserved-word]`).
    ///
    /// NewspeakNext reserves `return` beside the six where a name stands,
    /// never where a selector does (`r[lex.next.reserved-words]`), so that
    /// `e return` and `method return { }` stay writable.
    fn refuse_reserved_word(&mut self, name: &str, span: crate::span::Span, role: &str) {
        let reserved = if role == SELECTOR_ROLE {
            reserved_words(Dialect::Newspeak3)
        } else {
            reserved_words(self.dialect)
        };
        if reserved.contains(&name) {
            self.push_refusal(
                span,
                &format!("`{name}` is a reserved word and cannot {role} (§4.1)"),
                RESERVED_WORD,
            );
        }
    }

    /// Where the first diagnostic since `checkpoint` that fails a
    /// derivation starts: an error, but not a side condition's refusal
    /// over the derived tree ([`is_condition`]). Every
    /// choice between two readings of the same tokens asks this, never
    /// whether any error was pushed, so that a side condition never steers
    /// it.
    pub(crate) fn first_derivation_failure_since(&self, checkpoint: Checkpoint) -> Option<u32> {
        self.first_derivation_failure_index(checkpoint)
            .map(|index| self.diagnostics[index].span.start)
    }

    /// Where the first derivation failure since `checkpoint` starts that
    /// leaves the text broken for the editor's recovery: as
    /// [`Parser::first_derivation_failure_since`], but past an object
    /// literal's gap ([`OBJECT_LITERAL_GAP`]), after which the parser reads
    /// the literal on whole, so that a complete object literal is no
    /// reason to look for a member the statement swallowed -- its `object
    /// {` reads as a method's head -- and the members after it stay
    /// members.
    pub(super) fn first_broken_place_since(&self, checkpoint: Checkpoint) -> Option<u32> {
        self.diagnostics[checkpoint.diagnostics..]
            .iter()
            .find(|diagnostic| {
                diagnostic.severity == crate::diagnostic::Severity::Error
                    && !is_condition(diagnostic)
                    && diagnostic.rule != OBJECT_LITERAL_GAP
            })
            .map(|diagnostic| diagnostic.span.start)
    }

    /// The index in `diagnostics` of the first diagnostic since
    /// `checkpoint` that fails a derivation, as
    /// [`Parser::first_derivation_failure_since`] counts one.
    fn first_derivation_failure_index(&self, checkpoint: Checkpoint) -> Option<usize> {
        (checkpoint.diagnostics..self.diagnostics.len()).find(|index| {
            let diagnostic = &self.diagnostics[*index];
            diagnostic.severity == crate::diagnostic::Severity::Error && !is_condition(diagnostic)
        })
    }

    /// The first derivation failure since `checkpoint`, copied, for a
    /// recovery that is about to drop it (`Parser::keeps_dropped_failure`).
    pub(super) fn first_derivation_failure(&self, checkpoint: Checkpoint) -> Option<Diagnostic> {
        self.first_derivation_failure_index(checkpoint)
            .map(|index| self.diagnostics[index].clone())
    }

    /// Puts `diagnostic` at `index` of `diagnostics`, the indices of the
    /// plain failures after it moved on with it.
    pub(super) fn insert_diagnostic(&mut self, index: usize, diagnostic: Diagnostic) {
        self.diagnostics.insert(index, diagnostic);
        for plain in &mut self.plain_failures {
            if *plain >= index {
                *plain += 1;
            }
        }
    }

    /// `parse` with `expression_rule` set to `rule` for its length, and
    /// restored after it.
    pub(super) fn with_expression_rule<T>(
        &mut self,
        rule: &'static str,
        parse: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = std::mem::replace(&mut self.expression_rule, rule);
        let result = parse(self);
        self.expression_rule = saved;
        result
    }

    /// `parse` with `closer_rule` and `expression_rule` set to `rule` for
    /// its length -- a body whose statements end at that closer -- and
    /// restored after it.
    pub(super) fn with_closer_rule<T>(
        &mut self,
        rule: &'static str,
        parse: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = std::mem::replace(&mut self.closer_rule, rule);
        let result = self.with_expression_rule(rule, parse);
        self.closer_rule = saved;
        result
    }

    /// [`Parser::declared_identifier`] at a place where the book's grammar
    /// fails without a label: its refusal is recorded as a plain failure
    /// (`Parser::plain_failures`).
    fn declared_identifier_without_label(
        &mut self,
        role: &str,
        rule: &'static str,
    ) -> Option<Identifier> {
        let index = self.diagnostics.len();
        let identifier = self.declared_identifier(role, rule);
        if identifier.is_none() {
            self.plain_failures.push(index);
        }
        identifier
    }

    /// Whether the first derivation failure since `checkpoint` throws a
    /// label, `Some(false)` where it is a plain failure, `None` where
    /// nothing failed.
    pub(crate) fn first_failure_throws(&self, checkpoint: Checkpoint) -> Option<bool> {
        let index = self.first_derivation_failure_index(checkpoint)?;
        Some(!self.plain_failures.contains(&index))
    }

    /// `identifier`, refused if it is a reserved word (`refuse_reserved_word`)
    /// or no name at all -- then nothing is consumed and there is none: a
    /// declaration without its name is left out, never given an empty one
    /// the resolver would call a duplicate. A missing name is refused under
    /// `rule`, the label the book's grammar throws there.
    fn declared_identifier(&mut self, role: &str, rule: &'static str) -> Option<Identifier> {
        if !self.at_name() {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!("expected a name to {role}, found {}", self.found(token)),
                rule,
            );
            return None;
        }
        let identifier = self.identifier();
        self.refuse_reserved_word(&identifier.name, identifier.span, role);
        Some(identifier)
    }

    /// An error the book's rule `rule` refuses the text under. Every
    /// diagnostic the parser pushes is one, so that a tool comparing a
    /// refusal with the formal model's names the rule the book does.
    fn push_refusal(&mut self, span: crate::span::Span, message: &str, rule: &'static str) {
        self.diagnostics
            .push(Diagnostic::refusal(span, message.to_string(), rule));
        if self.stops_at_first_failure {
            self.stop_if_first_failure();
        }
    }

    /// Whether the cursor is at a `>` that can close a type, a class's §6
    /// type parameters or a pattern literal: the `>` token, or in
    /// Newspeak3 a binary selector that begins with one
    /// (`r[syntax.closing-angle]`, `r[syntax.next.closing-angle]`).
    pub(super) fn at_closing_angle(&self) -> bool {
        self.at_kind(TokenKind::GreaterThan)
            || (self.dialect.splits_closing_angle()
                && self.at_kind(TokenKind::BinarySelector)
                && self.text(self.current()).starts_with('>'))
    }

    /// Consumes the `>` that closes a type, a class's §6 type parameters or
    /// a pattern literal, and answers its span; `None`, consuming nothing,
    /// when no `>` stands at the cursor. In Newspeak3 a binary selector
    /// that begins with `>` is split: its first character is the `>` consumed, and the
    /// rest of its characters are read by the lexical rules into the
    /// tokens that follow it, so that `| count <Integer>| … |` closes the
    /// slot section with the `|` and `<x: <y: 1>>` closes both patterns
    /// (`r[syntax.closing-angle]`; a closing `>` further out may split the
    /// rest again). The split is undone by [`Parser::restore`] when a
    /// speculative parse made it; [`Parser::take_bar`] splits a `||` the
    /// same way. NewspeakNext splits nothing: its closing `>` is the token
    /// `>` alone (`r[syntax.next.closing-angle]`).
    pub(super) fn take_closing_angle(&mut self) -> Option<crate::span::Span> {
        if self.at_kind(TokenKind::GreaterThan) {
            return Some(self.bump().span);
        }
        if !self.at_closing_angle() {
            return None;
        }
        let original = self.current();
        let start = original.span.start;
        let rest_start = start as usize + 1;
        let rest = &self.source[rest_start..original.span.end as usize];
        // The rest of a binary selector's characters are special characters
        // alone, which the lexer reads without any context.
        let (lexed, _) = crate::lexer::Lexer::new(rest, self.dialect).run();
        let rest_tokens: Vec<Token> = lexed
            .into_iter()
            .filter(|token| token.kind != TokenKind::EndOfInput)
            .map(|token| Token {
                kind: token.kind,
                span: crate::span::Span::from_offsets(
                    rest_start + token.span.start as usize,
                    rest_start + token.span.end as usize,
                ),
            })
            .collect();
        let closing = Token {
            kind: TokenKind::GreaterThan,
            span: crate::span::Span::new(start, start + 1),
        };
        self.split_current(closing, &rest_tokens);
        Some(self.bump().span)
    }

    /// Replaces the current token by `first` and the `rest` after it,
    /// recorded so that [`Parser::restore`] undoes it. The split is made
    /// at the cursor, where [`Tokens`] makes it cost no more than the
    /// cursor's way there.
    pub(super) fn split_current(&mut self, first: Token, rest: &[Token]) {
        let index = self.position;
        self.splits.push(Split {
            index,
            original: self.current(),
            inserted: rest.len(),
        });
        self.split_inserted += rest.len();
        self.tokens.split(index, first, rest);
    }

    /// Whether a `|` stands at the cursor where the grammar expects one:
    /// the token `|`, or `||`, which is two of them there
    /// (`r[syntax.vertical-bar]`).
    pub(super) fn at_bar(&self) -> bool {
        matches!(self.peek(), TokenKind::Bar | TokenKind::DoubleBar)
    }

    /// Whether two `|` stand at the cursor, as a simultaneous slot section
    /// opens: `||`, or in Newspeak3 `|` and a `|` or `||` after it,
    /// whatever stands between them (`r[syntax.vertical-bar]`); in
    /// NewspeakNext the token `||` alone (`r[syntax.next.vertical-bar]`).
    pub(super) fn at_two_bars(&self) -> bool {
        self.at_kind(TokenKind::DoubleBar)
            || (self.dialect.splits_double_bar()
                && self.at_kind(TokenKind::Bar)
                && matches!(self.peek2(), TokenKind::Bar | TokenKind::DoubleBar))
    }

    /// Consumes the `|` the grammar expects at the cursor -- a block's
    /// parameters' end, a slot section's delimiter -- and answers it;
    /// `None`, consuming nothing, when no bar stands there. In Newspeak3 a
    /// `||` is split into its two `|`, the first consumed, as Bracha's
    /// grammar, which has no `||` token, reads it
    /// (`r[syntax.vertical-bar]`); the split is undone by
    /// [`Parser::restore`] when a speculative parse made it, as
    /// [`Parser::take_closing_angle`]'s is. NewspeakNext splits nothing:
    /// its delimiter `|` is the token `|` alone
    /// (`r[syntax.next.vertical-bar]`).
    pub(super) fn take_bar(&mut self) -> Option<Token> {
        match self.peek() {
            TokenKind::Bar => Some(self.bump()),
            TokenKind::DoubleBar if self.dialect.splits_double_bar() => {
                let start = self.current().span.start;
                let bar = |offset: u32| Token {
                    kind: TokenKind::Bar,
                    span: crate::span::Span::new(start + offset, start + offset + 1),
                };
                self.split_current(bar(0), &[bar(1)]);
                Some(self.bump())
            }
            _ => None,
        }
    }

    /// [`Parser::take_bar`], refusing the text under `rule` where no bar
    /// stands, as [`Parser::expect`] refuses a missing token. A NewspeakNext
    /// `||` there is named as written, its bars to be written apart
    /// (`r[syntax.next.vertical-bar]`).
    pub(super) fn expect_bar(&mut self, rule: &'static str) -> Option<Token> {
        if let Some(bar) = self.take_bar() {
            return Some(bar);
        }
        if self.at_kind(TokenKind::DoubleBar) {
            self.push_refusal(
                self.current().span,
                "`||` stands where one `|` is expected: NewspeakNext reads `||` as one \
                 token, never as two `|`",
                rule,
            );
            return None;
        }
        self.expect(TokenKind::Bar, rule)
    }

    /// The `||` that closes a NewspeakNext simultaneous slot section,
    /// refusing the text under `r[syntax.next.slot-section]` where none
    /// stands; a `|` there is named as written, the section's bars to be
    /// written together (`r[syntax.next.vertical-bar]`).
    pub(super) fn expect_double_bar(&mut self) -> Option<Token> {
        if let Some(bars) = self.eat_token(TokenKind::DoubleBar) {
            return Some(bars);
        }
        let token = self.current();
        let message = if token.kind == TokenKind::Bar {
            "`|` stands where `||` ends a simultaneous slot section: NewspeakNext \
             writes it as the one token `||`, never as two `|`"
                .to_string()
        } else {
            format!(
                "expected `||` to end the simultaneous slot section, found {}",
                self.found(token)
            )
        };
        self.push_refusal(token.span, &message, NEXT_SLOT_SECTION);
        None
    }

    /// The index of the first token past the binary selector that begins
    /// at the cursor, where the grammar expects one: a `||` and every token
    /// of special characters alone that touches the one before it, nothing
    /// -- no whitespace, no comment -- between them, are one selector, as
    /// Bracha's greedy `binSel` reads `|||`, `||>` and `||=`
    /// (`r[syntax.double-bar-selector]`). Any other token is a selector of
    /// its own. The tokens are only read, never joined in place: what
    /// expects no binary selector -- a slot section's `||` -- reads them
    /// as the lexer left them.
    pub(super) fn binary_selector_end(&self) -> usize {
        let mut end = self.position + 1;
        if self.peek() != TokenKind::DoubleBar {
            return end;
        }
        while let (Some(previous), Some(next)) = (self.tokens.get(end - 1), self.tokens.get(end))
            && next.span.start == previous.span.end
            && self.is_special_characters_alone(*next)
        {
            end += 1;
        }
        end
    }

    /// Whether `token` is spelled with special characters alone: `=`, `<`,
    /// `>`, `|`, `||` or a binary selector that does not begin with `-`,
    /// the one character that begins a selector but continues none.
    fn is_special_characters_alone(&self, token: Token) -> bool {
        match token.kind {
            TokenKind::Equals
            | TokenKind::LessThan
            | TokenKind::GreaterThan
            | TokenKind::Bar
            | TokenKind::DoubleBar => true,
            TokenKind::BinarySelector => !self.text(token).starts_with('-'),
            _ => false,
        }
    }

    /// The kind of the token at `index`, the end of input past the last.
    pub(super) fn kind_at(&self, index: usize) -> TokenKind {
        self.tokens
            .get(index)
            .map_or(TokenKind::EndOfInput, |token| token.kind)
    }

    /// Consumes the binary selector at the cursor, its tokens to
    /// [`Parser::binary_selector_end`], and answers its spelling and span.
    pub(super) fn take_binary_selector(&mut self) -> (String, crate::span::Span) {
        let end = self.binary_selector_end();
        let mut span = self.bump().span;
        while self.position < end {
            span = span.merge(self.bump().span);
        }
        let selector = span.text(self.source).to_string();
        // The printer writes the selector as one token, so the attachment
        // counts it as one (`attach::is_joined_selector`).
        if crate::attach::is_joined_selector(&selector) {
            self.exclusions.joined_selectors.push(span);
        }
        (selector, span)
    }

    /// Save the cursor position, the current diagnostics length and the
    /// exclusions' lengths, so a speculative parse can be rewound with
    /// [`Parser::restore`].
    pub(crate) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            position: self.position,
            diagnostics: self.diagnostics.len(),
            empty_bars: self.exclusions.empty_bars.len(),
            empty_class_sides: self.exclusions.empty_class_sides.len(),
            joined_selectors: self.exclusions.joined_selectors.len(),
            splits: self.splits.len(),
            open_closers: self
                .editor
                .as_ref()
                .map_or(0, |editor| editor.open_closers.len()),
            popped_closers: self
                .editor
                .as_ref()
                .map_or(0, |editor| editor.popped_closers.len()),
            skipped_closers: self
                .editor
                .as_ref()
                .map_or(0, |editor| editor.skipped_closers.len()),
        }
    }

    /// Drop the diagnostics pushed since a [`Parser::checkpoint`], the
    /// cursor left where it is: what a skip read refuses nothing.
    pub(crate) fn drop_diagnostics_since(&mut self, checkpoint: Checkpoint) {
        debug_assert!(
            self.stopped_at
                .is_none_or(|stopped_at| stopped_at < checkpoint.diagnostics),
            "a skip whose refusals are dropped is a lookahead, in which no failure stops the read"
        );
        self.diagnostics.truncate(checkpoint.diagnostics);
        while self
            .plain_failures
            .last()
            .is_some_and(|index| *index >= checkpoint.diagnostics)
        {
            self.plain_failures.pop();
        }
    }

    /// Rewind to a [`Parser::checkpoint`]: restore the cursor and drop any
    /// diagnostics pushed since (so speculative errors are discarded), and
    /// any exclusion recorded since, which names a part the tree will not
    /// hold.
    pub(crate) fn restore(&mut self, checkpoint: Checkpoint) {
        self.position = checkpoint.position;
        self.diagnostics.truncate(checkpoint.diagnostics);
        while self
            .plain_failures
            .last()
            .is_some_and(|index| *index >= checkpoint.diagnostics)
        {
            self.plain_failures.pop();
        }
        self.exclusions.empty_bars.truncate(checkpoint.empty_bars);
        self.exclusions
            .empty_class_sides
            .truncate(checkpoint.empty_class_sides);
        self.exclusions
            .joined_selectors
            .truncate(checkpoint.joined_selectors);
        while self.splits.len() > checkpoint.splits {
            let Some(split) = self.splits.pop() else {
                break;
            };
            debug_assert_eq!(
                self.tokens[split.index].span.start, split.original.span.start,
                "a split is undone where it was made"
            );
            self.split_inserted -= split.inserted;
            self.tokens
                .undo_split(split.index, split.original, split.inserted);
        }
        if let Some(editor) = self.editor.as_mut() {
            // The stack below the lowest index a speculation popped is
            // unchanged; above it, up to the checkpoint's height, each
            // index held what was first popped from it since.
            let since = &editor.popped_closers[checkpoint.popped_closers..];
            let lowest = since
                .iter()
                .map(|(index, _)| *index)
                .min()
                .unwrap_or(usize::MAX)
                .min(checkpoint.open_closers)
                .min(editor.open_closers.len());
            let mut restored: Vec<Option<TokenKind>> = vec![None; checkpoint.open_closers - lowest];
            for (index, closer) in since {
                if let Some(slot) = index
                    .checked_sub(lowest)
                    .and_then(|offset| restored.get_mut(offset))
                    && slot.is_none()
                {
                    *slot = Some(*closer);
                }
            }
            while editor.open_closers.len() > lowest {
                if let Some(slot) = editor.open_closers.pop().and_then(closer_slot) {
                    editor.open_counts[slot] -= 1;
                }
            }
            for closer in restored {
                let closer = closer.expect("every index above the lowest was popped since");
                editor.open_closers.push(closer);
                if let Some(slot) = closer_slot(closer) {
                    editor.open_counts[slot] += 1;
                }
            }
            editor.popped_closers.truncate(checkpoint.popped_closers);
            editor.skipped_closers.truncate(checkpoint.skipped_closers);
        }
        if let Some(stopped_at) = self.stopped_at {
            if stopped_at >= checkpoint.diagnostics {
                // The failure the read stopped at is undone: it reads on
                // from the checkpoint, as the read to the end does.
                self.stopped_at = None;
            } else {
                self.position = self.tokens.len() - 1;
            }
        }
    }

    /// Records an exclusion, an empty part.
    pub(crate) fn record_exclusion(&mut self, record: impl FnOnce(&mut crate::attach::Exclusions)) {
        record(&mut self.exclusions);
    }

    /// The empty parts recorded so far, for the
    /// attachment of a parse without an error.
    pub(crate) fn take_exclusions(&mut self) -> crate::attach::Exclusions {
        std::mem::take(&mut self.exclusions)
    }

    /// The tokens as the parser ended with them (after it split `-4` and
    /// a closing `>`), and its diagnostics. Comments are attached against these
    /// tokens, so a reader that prints `-` and `4` apart counts as the
    /// attachment did.
    pub(crate) fn into_parts(self) -> (Vec<Token>, Vec<Diagnostic>) {
        (self.tokens.into_vec(), self.diagnostics)
    }

    /// `into_parts`, and the splits standing, oldest first, which
    /// [`unsplit`] undoes to give the tokens the parser was given back:
    /// every change the parser makes to its tokens is a split.
    pub(crate) fn into_parts_and_splits(self) -> (Vec<Token>, Vec<Diagnostic>, Vec<Split>) {
        (self.tokens.into_vec(), self.diagnostics, self.splits)
    }

    // `parse_expression` and the full precedence ladder live in
    // `expression.rs`.
}

/// `tokens`, a parser's, with its `splits` undone, newest first: the
/// tokens the parser was given (`Parser::into_parts_and_splits`).
pub(crate) fn unsplit(tokens: Vec<Token>, splits: Vec<Split>) -> Vec<Token> {
    if splits.is_empty() {
        return tokens;
    }
    let mut tokens = Tokens::new(tokens);
    for split in splits.into_iter().rev() {
        tokens.undo_split(split.index, split.original, split.inserted);
    }
    tokens.into_vec()
}

/// The rule a NewspeakNext slot section is refused under where its
/// productions stop deriving (`r[syntax.next.slot-section]`).
pub(super) const NEXT_SLOT_SECTION: &str = "syntax.next.slot-section";

/// The rule a NewspeakNext object literal is refused under where it
/// begins, the parser reading it on whole for the editor
/// (`r[syntax.gap.object-literal]`).
pub(super) const OBJECT_LITERAL_GAP: &str = "syntax.gap.object-literal";

/// §4.1's reserved words, which no program may use as an ordinary identifier.
/// The rule a reserved word where a name stands is refused under, a side
/// condition over the derived tree, not a failure to derive.
const RESERVED_WORD: &str = "syntax.reserved-word";

/// The rules of the conditions on a derived tree (`r[syntax.peg]`): a
/// reserved word where a name stands, a number that denotes none, an
/// unknown language id and an access modifier on the module's class. A
/// refusal under one of them never fails a derivation, so no choice asks
/// it, and the module's first diagnostic is one only where the module
/// derives (decision 37 of `docs/design/formal-model.md`).
const CONDITION_RULES: [&str; 4] = [
    RESERVED_WORD,
    "syntax.literal.number",
    "syntax.language-id.unknown",
    "syntax.module-class-access",
];

/// Whether `diagnostic` refuses a condition on the derived tree rather
/// than failing its derivation.
pub(crate) fn is_condition(diagnostic: &crate::diagnostic::Diagnostic) -> bool {
    CONDITION_RULES.contains(&diagnostic.rule)
}

/// The diagnostics of a source `parse` or `parse_code_body` refuses, in the
/// order the reference parser answers its refusal (`r[syntax.peg]`,
/// decision 37 of `docs/design/formal-model.md`): where the derivation
/// failed, its failures as the parser met them and no condition, since a
/// condition is one of a derived tree; where it derived, the conditions
/// the tree breaks in the order of the text.
pub(crate) fn derivation_failures_first(
    mut diagnostics: Vec<crate::diagnostic::Diagnostic>,
) -> Vec<crate::diagnostic::Diagnostic> {
    let derivation_failed = diagnostics.iter().any(|diagnostic| {
        diagnostic.severity == crate::diagnostic::Severity::Error && !is_condition(diagnostic)
    });
    if derivation_failed {
        diagnostics.retain(|diagnostic| !is_condition(diagnostic));
    } else {
        diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
    }
    diagnostics
}

/// The words reserved where a name stands (`r[lex.reserved-words]`,
/// `r[lex.next.reserved-words]`): Newspeak3's six, and in NewspeakNext
/// `return` besides, which begins its return statement.
pub(crate) fn reserved_words(dialect: Dialect) -> &'static [&'static str] {
    match dialect {
        Dialect::Newspeak3 => &["self", "super", "outer", "true", "false", "nil"],
        Dialect::NewspeakNext => &["self", "super", "outer", "true", "false", "nil", "return"],
    }
}

/// The role a reserved word refused as a selector names: NewspeakNext's
/// `return` is reserved as a name alone.
pub(super) const SELECTOR_ROLE: &str = "be a message selector";

/// Whether the tokens from a position on, `kind_at` answering the kind at
/// each offset from it, open a `toplevelClass`: a category, or `class` and
/// the class's name, an access modifier before it included -- which makes
/// a name before them the module's language id (`Parser::parse_module`,
/// and the repair pass's module level, `repair::Heads::language_id_at`).
pub(super) fn toplevel_class_starts(kind_at: impl Fn(usize) -> TokenKind) -> bool {
    let class_offset = match kind_at(0) {
        TokenKind::String => return true,
        TokenKind::Public | TokenKind::Protected | TokenKind::Private => 1,
        _ => 0,
    };
    kind_at(class_offset) == TokenKind::Class && is_name(kind_at(class_offset + 1))
}

/// Whether a token of this kind is an `id` (§4.2). §4.1 reserves only its six
/// words, and the grammar is a PEG with no separate scanner, so `class`,
/// `public`, `protected` and `private` are ids like any other: the
/// productions that start with one (`classToken`, `accessModifier`) try it
/// first, and wherever the grammar takes an `identifier` -- a name declared,
/// read, written or sent -- it is a name. The lexer gives the four words
/// tokens of their own only so the declarations can find them; this is the
/// one place that says they are names too (`docs/design/frontend.md`, "Words
/// that are not reserved").
pub(super) fn is_name(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::Class
            | TokenKind::Public
            | TokenKind::Protected
            | TokenKind::Private
    )
}

/// Strip the first and last character from a lexeme — the quotes of a
/// single- or double-quoted string literal, the inner `'...'` of a quoted
/// symbol.
///
/// Panic-safe: a lexeme shorter than two characters is returned unchanged
/// rather than sliced through a byte range that could underflow or land in the
/// middle of a multi-byte UTF-8 sequence. Behaviour is identical to
/// `&raw[1..raw.len() - 1]` for every well-formed ASCII-delimited lexeme.
pub(super) fn lexeme_body(raw: &str) -> &str {
    let mut chars = raw.char_indices();
    match (chars.next(), chars.next_back()) {
        (Some((_, first)), Some((last_start, _))) => &raw[first.len_utf8()..last_start],
        _ => raw,
    }
}

#[cfg(test)]
impl<'a> Parser<'a> {
    pub(crate) fn parse_expression_for_test(&mut self) -> Expression {
        self.parse_expression()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: lex.reserved-words
    #[test]
    fn the_reserved_words_are_the_specifications() {
        let mut table = crate::spec_tables::lexical_table("reserved-words");
        let mut reserved: Vec<String> = reserved_words(Dialect::Newspeak3)
            .iter()
            .map(|word| word.to_string())
            .collect();
        table.sort_unstable();
        reserved.sort_unstable();
        assert_eq!(table, reserved);
    }

    fn parse_expression(source: &str) -> Expression {
        let tokens = crate::lex(source).expect("lex");
        let mut parser = Parser::new(source, tokens);
        let expression = parser.parse_expression_for_test();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        expression
    }

    /// The kinds and texts of `parser`'s tokens, the end of input left out.
    fn token_texts(parser: &Parser) -> Vec<(TokenKind, String)> {
        parser
            .tokens
            .iter()
            .filter(|token| token.kind != TokenKind::EndOfInput)
            .map(|token| (token.kind, parser.text(*token).to_string()))
            .collect()
    }

    // spec: syntax.closing-angle
    #[test]
    fn a_split_closing_angle_is_undone_by_a_restore() {
        let source = "x >=| y >| z";
        let tokens = crate::lex(source).expect("lex");
        let mut parser = Parser::new(source, tokens);
        let before = token_texts(&parser);
        parser.bump();
        let checkpoint = parser.checkpoint();
        assert!(parser.take_closing_angle().is_some());
        // `=|` lexes again as one binary selector, split again by nothing.
        assert_eq!(
            token_texts(&parser)[1..3],
            [
                (TokenKind::GreaterThan, ">".to_string()),
                (TokenKind::BinarySelector, "=|".to_string()),
            ]
        );
        parser.bump();
        parser.bump();
        assert!(parser.take_closing_angle().is_some());
        assert_eq!(token_texts(&parser)[5], (TokenKind::Bar, "|".to_string()));
        parser.restore(checkpoint);
        assert_eq!(token_texts(&parser), before);
        assert_eq!(parser.current().span.text(source), ">=|");
    }

    // spec: syntax.vertical-bar
    #[test]
    fn a_split_double_bar_is_undone_by_a_restore() {
        let source = "|| x || y";
        let tokens = crate::lex(source).expect("lex");
        let mut parser = Parser::new(source, tokens);
        let before = token_texts(&parser);
        let checkpoint = parser.checkpoint();
        let first = parser.take_bar().expect("a bar");
        assert_eq!(first.span.text(source), "|");
        assert!(parser.at_bar());
        parser.bump();
        parser.bump();
        assert!(parser.at_two_bars());
        assert!(parser.expect_bar("syntax.slot-section").is_some());
        assert_eq!(
            token_texts(&parser),
            [
                (TokenKind::Bar, "|".to_string()),
                (TokenKind::Bar, "|".to_string()),
                (TokenKind::Identifier, "x".to_string()),
                (TokenKind::Bar, "|".to_string()),
                (TokenKind::Bar, "|".to_string()),
                (TokenKind::Identifier, "y".to_string()),
            ]
        );
        assert!(parser.expect_bar("syntax.slot-section").is_some());
        assert!(
            parser.expect_bar("syntax.slot-section").is_none(),
            "no bar before `y`"
        );
        parser.restore(checkpoint);
        assert_eq!(token_texts(&parser), before);
    }

    // spec: syntax.literal.number
    // spec: syntax.closing-angle
    #[test]
    fn a_split_negative_number_is_undone_by_a_restore_with_the_splits_after_it() {
        let source = "x -4 >| y";
        let tokens = crate::lex(source).expect("lex");
        let mut parser = Parser::new(source, tokens);
        let before = token_texts(&parser);
        parser.bump();
        let checkpoint = parser.checkpoint();
        parser.split_negative_number();
        parser.bump();
        parser.bump();
        assert!(parser.take_closing_angle().is_some());
        assert_eq!(
            token_texts(&parser),
            [
                (TokenKind::Identifier, "x".to_string()),
                (TokenKind::BinarySelector, "-".to_string()),
                (TokenKind::Number, "4".to_string()),
                (TokenKind::GreaterThan, ">".to_string()),
                (TokenKind::Bar, "|".to_string()),
                (TokenKind::Identifier, "y".to_string()),
            ]
        );
        parser.restore(checkpoint);
        assert_eq!(token_texts(&parser), before);
    }

    /// The most tokens moving the gap of [`Tokens`] may carry per token of
    /// the source. Each split moves the gap from the last split to the
    /// cursor, and a restore back past splits moves it back over what the
    /// parse read, so the gap travels about as far as the cursor does: a
    /// parse that reads a class declaration both ways reads its first
    /// reading's splits twice, once to make them and once to undo them.
    /// The runs of `splits_move_tokens_in_proportion_to_the_source` move
    /// two tokens a token, the declaration read both ways four; inserted
    /// into a vector, the splits of 4,000 statements moved about 2,000
    /// tokens a token of the source.
    const MOVES_PER_TOKEN_AT_MOST: usize = 8;

    /// How many tokens a parse of `source` moved across the gap per token
    /// of the source, and whether it parsed without a diagnostic.
    fn moves_per_token(source: &str) -> (usize, bool) {
        let tokens = crate::lex(source).expect("lex");
        let count = tokens.len();
        let mut parser = Parser::new(source, tokens);
        let _ = parser.parse_module_for_test();
        (parser.tokens.moves / count, parser.diagnostics.is_empty())
    }

    /// A split costs what the parse already paid for, however many there
    /// are: a run of statements each splitting a closing `>>`, a run of
    /// methods whose annotation's `>` touches their `=`, a run of blocks
    /// splitting a `||` and a run of subtractions splitting a negative
    /// number move a bounded number of tokens per token, and so does a
    /// class declaration read both ways, whose first reading, the header
    /// `( … )` of a factory `= p`, splits a long send's tokens and is
    /// undone at `foo` before the second, the superclass `p` sent `=`,
    /// splits them again.
    /// The bound is counted, not timed, so that a loaded machine cannot
    /// fail the test and a quadratic split cannot pass it.
    // spec: syntax.closing-angle
    // spec: syntax.vertical-bar
    // spec: lex.number.sign
    #[test]
    fn splits_move_tokens_in_proportion_to_the_source() {
        let in_method =
            |statement: &str| format!("class A = () ( m = ( {} ) )\n", statement.repeat(4_000));
        let sources = [
            in_method("<x: <y: 1>>. "),
            in_method("[:a || t | t]. "),
            in_method("x -1. "),
            format!(
                "class A = () ( {})\n",
                "foo: x <Integer>= ( ) ".repeat(4_000)
            ),
            format!(
                "class A = () ( class B = p = ({}<x: <y: 1>>) foo () () )\n",
                "<x: <y: 1>> , ".repeat(4_000)
            ),
        ];
        for source in &sources {
            let (moves, clean) = moves_per_token(source);
            let shown: String = source.chars().take(60).collect();
            assert!(clean, "{shown}: refused");
            assert!(
                moves <= MOVES_PER_TOKEN_AT_MOST,
                "{shown}: {moves} moves per token"
            );
        }
    }

    // Sibling of `parse_expression` that does NOT assert a clean diagnostics
    // list, for exercising error recovery.
    fn parse_with_diagnostics(source: &str) -> (Expression, Vec<Diagnostic>) {
        let tokens = crate::lex(source).expect("lex");
        let mut parser = Parser::new(source, tokens);
        let expression = parser.parse_expression_for_test();
        (expression, parser.diagnostics)
    }

    // spec: syntax.primary
    #[test]
    fn bare_identifier() {
        match parse_expression("foo").kind {
            ExpressionKind::Identifier(id) => assert_eq!(id.name, "foo"),
            other => panic!("{other:?}"),
        }
    }

    // spec: syntax.literal.number
    #[test]
    fn integer_versus_float_literal() {
        assert!(matches!(
            parse_expression("42").kind,
            ExpressionKind::Literal(Literal::Integer { .. })
        ));
        assert!(matches!(
            parse_expression("3.5").kind,
            ExpressionKind::Literal(Literal::Float { .. })
        ));
        assert!(matches!(
            parse_expression("16rFF").kind,
            ExpressionKind::Literal(Literal::Integer { .. })
        ));
    }

    // spec: syntax.literal
    #[test]
    fn nil_true_false_are_literals() {
        assert!(matches!(
            parse_expression("nil").kind,
            ExpressionKind::Literal(Literal::Nil { .. })
        ));
        assert!(matches!(
            parse_expression("true").kind,
            ExpressionKind::Literal(Literal::Boolean { value: true, .. })
        ));
    }

    // spec: syntax.primary
    #[test]
    fn parenthesized() {
        assert!(matches!(
            parse_expression("(foo)").kind,
            ExpressionKind::Identifier(_)
        ));
    }

    // spec: syntax.precedence
    #[test]
    fn unary_chain() {
        // foo bar baz  ==  ((foo bar) baz)
        let expression = parse_expression("foo bar baz");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Unary("baz".into()));
        assert!(matches!(send.receiver.kind, ExpressionKind::Send(_)));
    }

    // spec: syntax.precedence
    #[test]
    fn binary_left_associative_and_below_unary() {
        // a + b foo  ==  a + (b foo)
        let expression = parse_expression("a + b foo");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Binary("+".into()));
        assert!(matches!(
            send.message.arguments[0].kind,
            ExpressionKind::Send(_)
        ));
    }

    // spec: syntax.precedence
    #[test]
    fn keyword_below_binary() {
        // d at: i + 1 put: x  ==  d at:(i+1) put:x  (one keyword send, selector at:put:)
        let expression = parse_expression("d at: i + 1 put: x");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Keyword("at:put:".into()));
        assert_eq!(send.message.arguments.len(), 2);
    }

    // spec: lex.assignment-refused
    #[test]
    fn a_module_spelling_colon_equals_does_not_parse() {
        let source = indoc::indoc! {"
            class C = () (
                public m = ( | t | t := 1. ^t )
            ) : ()
        "};
        let Err(diagnostics) = crate::parse(source) else {
            panic!("`:=` parsed");
        };
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .starts_with("`:=` is not Newspeak syntax")),
            "{diagnostics:?}"
        );
    }

    // spec: syntax.cascade
    #[test]
    fn cascade() {
        let expression = parse_expression("s add: 1; add: 2; yourself");
        let ExpressionKind::Cascade(cascade) = expression.kind else {
            panic!()
        };
        assert_eq!(cascade.rest.len(), 2);
        assert_eq!(cascade.first.selector, Selector::Keyword("add:".into()));
    }

    // spec: syntax.expression
    #[test]
    fn setter_keyword_at_head_is_assign() {
        let expression = parse_expression("x:: 42");
        let ExpressionKind::Assign { target, value, .. } = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(target.name, "x");
        assert!(matches!(
            value.kind,
            ExpressionKind::Literal(Literal::Integer { .. })
        ));
    }

    #[test]
    fn recovers_from_bad_token() {
        let (expression, diagnostics) = parse_with_diagnostics(")");
        assert!(matches!(
            expression.kind,
            ExpressionKind::Literal(Literal::Nil { .. })
        ));
        assert_eq!(diagnostics.len(), 1);
    }

    // spec: syntax.literal
    #[test]
    fn string_and_symbol_literals() {
        let ExpressionKind::Literal(Literal::String { value, .. }) = parse_expression("'hi'").kind
        else {
            panic!()
        };
        assert_eq!(value, "hi");
        let ExpressionKind::Literal(Literal::Symbol { value, .. }) = parse_expression("#foo").kind
        else {
            panic!()
        };
        assert_eq!(value, "foo");
    }

    // spec: syntax.expression
    #[test]
    fn a_setter_keyword_after_a_receiver_is_refused() {
        // §5.4.3: `keywordMsg` takes a keyword, never a setter keyword, so
        // `receiver x:: v` is no message at all.
        let (_, diagnostics) = parse_with_diagnostics("obj foo:: 5");
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("stands only at the start")),
            "{diagnostics:?}"
        );
    }

    // spec: syntax.expression
    #[test]
    fn nested_setter_keyword_at_head_is_nested_assign() {
        let expression = parse_expression("x:: y:: 1");
        let ExpressionKind::Assign { target, value, .. } = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(target.name, "x");
        let ExpressionKind::Assign { target: inner, .. } = value.kind else {
            panic!()
        };
        assert_eq!(inner.name, "y");
    }

    // spec: syntax.block
    // spec: syntax.code-body
    #[test]
    fn block_with_parameters_and_temporaries() {
        let expression = parse_expression("[:x :y | | t | t:: x. t + y ]");
        let ExpressionKind::Block(block) = expression.kind else {
            panic!()
        };
        assert_eq!(
            block
                .parameters
                .iter()
                .map(|parameter| (
                    parameter.name.name.as_str(),
                    parameter.type_annotation.is_none()
                ))
                .collect::<Vec<_>>(),
            [("x", true), ("y", true)]
        );
        assert_eq!(block.body.temporaries.len(), 1);
        assert_eq!(block.body.statements.len(), 2);
    }

    // spec: syntax.block
    #[test]
    fn empty_block() {
        let expression = parse_expression("[]");
        let ExpressionKind::Block(block) = expression.kind else {
            panic!()
        };
        assert!(block.parameters.is_empty() && block.body.statements.is_empty());
    }

    // spec: syntax.tuple
    #[test]
    fn dynamic_array() {
        let expression = parse_expression("{ 1. 2 + 3. foo }");
        let ExpressionKind::DynamicArray { elements, .. } = expression.kind else {
            panic!()
        };
        assert_eq!(elements.len(), 3);
    }

    // spec: syntax.binary-operator
    #[test]
    fn equals_and_relational_are_binary_sends() {
        // The lexer emits lone `=` / `<` / `>` as punctuation tokens; in
        // operand position they are binary selectors (grammar `binaryMsg`).
        let expression = parse_expression("a = b");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(send.message.selector, Selector::Binary("=".into()));

        let expression = parse_expression("count < limit");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(send.message.selector, Selector::Binary("<".into()));

        // `a = b ifTrue: [...]` == `(a = b) ifTrue: [...]`
        let expression = parse_expression("a = b ifTrue: [ c ]");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(send.message.selector, Selector::Keyword("ifTrue:".into()));
        assert!(matches!(send.receiver.kind, ExpressionKind::Send(_)));
    }

    // spec: syntax.implicit-keyword-send
    #[test]
    fn keyword_here_send_has_implicit_self_receiver() {
        // `selector: argument` with no explicit receiver — grammar
        // `keywordHereSend`.
        let expression = parse_expression("should: [ x ] description: 'oops'");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(
            send.message.selector,
            Selector::Keyword("should:description:".into())
        );
        let ExpressionKind::Identifier(receiver) = &send.receiver.kind else {
            panic!("{:?}", send.receiver)
        };
        assert_eq!(receiver.name, "self");
    }

    // spec: syntax.statements
    #[test]
    fn return_statement_in_body() {
        // exercised via block body
        let expression = parse_expression("[ ^ 42 ]");
        let ExpressionKind::Block(block) = expression.kind else {
            panic!()
        };
        assert!(matches!(
            block.body.statements[0].kind,
            StatementKind::Return(_)
        ));
    }

    // --- Type annotations and other grammar corners ---

    // spec: syntax.block
    // spec: syntax.type-annotation
    #[test]
    fn typed_block_parameters() {
        let source = "[:x <Integer> :y <{A. B}> | x + y ]";
        let expression = parse_expression(source);
        let ExpressionKind::Block(block) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(
            block
                .parameters
                .iter()
                .map(|parameter| (
                    parameter.name.name.as_str(),
                    parameter
                        .type_annotation
                        .as_ref()
                        .map(|annotation| annotation.span.text(source))
                ))
                .collect::<Vec<_>>(),
            [("x", Some("<Integer>")), ("y", Some("<{A. B}>"))]
        );
        let annotation = block.parameters[1]
            .type_annotation
            .as_ref()
            .expect("<{A. B}>");
        assert!(matches!(
            &annotation.expression.kind,
            TypeExpressionKind::Tuple(elements) if elements.len() == 2
        ));
    }

    // spec: syntax.unreserved-word
    #[test]
    fn class_is_a_pseudo_variable_and_a_unary_selector() {
        // `self class` — `class` as unary send.
        let ExpressionKind::Send(send) = parse_expression("self class").kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Unary("class".into()));
        // `class onContext: it` — `class` as the receiver.
        let ExpressionKind::Send(send) = parse_expression("class onContext: it").kind else {
            panic!()
        };
        let ExpressionKind::Identifier(receiver) = &send.receiver.kind else {
            panic!()
        };
        assert_eq!(receiver.name, "class");
    }

    // spec: syntax.binary-operator
    #[test]
    fn bar_is_a_binary_operator_in_operand_position() {
        // `a | b` and `a || b` are ordinary binary sends once a left operand
        // exists (the lexer emits `Bar` / `DoubleBar`).
        let ExpressionKind::Send(send) = parse_expression("a | b").kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Binary("|".into()));
        let ExpressionKind::Send(send) = parse_expression("a || b").kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Binary("||".into()));
    }

    // spec: syntax.eventual-send
    #[test]
    fn an_eventual_send_is_built_as_a_send_of_its_message() {
        // `x <-: new` — async unary send, built as a send of `new` marked eventual.
        let ExpressionKind::Send(send) = parse_expression("x <-: new").kind else {
            panic!("{:?}", parse_expression("x <-: new"))
        };
        assert_eq!(send.message.selector, Selector::Unary("new".into()));
        // `[ b ] <-: value fulfilled: [ r ]` — eventual send inside a keyword argument.
        let expression = parse_expression("Promise when: [ b ] <-: value fulfilled: [ r ]");
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(
            send.message.selector,
            Selector::Keyword("when:fulfilled:".into())
        );
    }

    #[test]
    fn literals_keep_their_spelling() {
        let source = "{'it''s'. \"a\". #foo. #'foo'. #at:put:. 16r1F}";
        let expression = parse_expression(source);
        let ExpressionKind::DynamicArray { elements, .. } = &expression.kind else {
            panic!("a tuple");
        };
        let texts: Vec<String> = elements
            .iter()
            .map(|element| match &element.kind {
                ExpressionKind::Literal(Literal::String { text, .. })
                | ExpressionKind::Literal(Literal::Symbol { text, .. })
                | ExpressionKind::Literal(Literal::Integer { text, .. }) => text.clone(),
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(
            texts,
            ["'it''s'", "\"a\"", "#foo", "#'foo'", "#at:put:", "16r1F"]
        );
    }

    // spec: syntax.eventual-send
    #[test]
    fn an_eventual_send_is_marked() {
        let expression = parse_expression("a <-: foo: 3");
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("a send");
        };
        assert!(send.message.eventual);
        let ExpressionKind::Send(ordinary) = &parse_expression("a foo: 3").kind else {
            panic!("a send");
        };
        assert!(!ordinary.message.eventual);
    }

    #[test]
    fn lexeme_body_strips_first_and_last_character_safely() {
        // Well-formed and degenerate inputs, plus a multi-byte body — none panic.
        assert_eq!(lexeme_body(""), "");
        assert_eq!(lexeme_body("'"), "'");
        assert_eq!(lexeme_body("''"), "");
        assert_eq!(lexeme_body("'x'"), "x");
        assert_eq!(lexeme_body("#sym"), "sy");
        assert_eq!(lexeme_body("'é'"), "é");
    }

    // spec: syntax.pattern
    #[test]
    fn pattern_literal_produces_a_pattern_node() {
        // `parse_pattern_literal` fires for a `<...>` in expression position.
        let ExpressionKind::Send(send) = parse_expression("bar: <at: 1>").kind else {
            panic!()
        };
        assert!(
            matches!(
                send.message.arguments[0].kind,
                ExpressionKind::Literal(Literal::Pattern(_))
            ),
            "{:?}",
            send.message.arguments[0]
        );
    }

    /// A double-quoted string is a string literal (§5.1.5), with no escape:
    /// a doubled quote inside one is two quotes, and a single quote is
    /// itself. The one-character form `"""` is the string `"`.
    // spec: lex.string.double-quoted
    #[test]
    fn a_double_quoted_string_produces_a_string_literal() {
        for (source, expected) in [
            ("\"a\"", "a"),
            ("\"abc\"", "abc"),
            ("\"'\"", "'"),
            ("\"\"\"", "\""),
            ("\"\"", ""),
            ("\"it''s\"", "it''s"),
            ("'it''s'", "it's"),
        ] {
            let ExpressionKind::Literal(Literal::String { value, .. }) =
                parse_expression(source).kind
            else {
                panic!("{source} is not a string literal")
            };
            assert_eq!(value, expected, "{source}");
        }
    }

    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_parentheses_recover_without_overflow() {
        // Public `parse` must return diagnostics, not abort. Completes fast.
        let source = "(".repeat(10_000);
        let tokens = crate::lex(&source).expect("lex");
        let mut parser = Parser::new(&source, tokens);
        let _ = parser.parse_expression_for_test();
        assert!(!parser.diagnostics.is_empty());
        assert!(
            parser
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("nested too deeply"))
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn generic_instantiation_keeps_type_arguments() {
        // `Array[E] new: n` — `[E]` type arguments on a primary.
        let source = "Array[E] new: 3";
        let expression = parse_expression(source);
        let ExpressionKind::Send(send) = expression.kind else {
            panic!("{expression:?}")
        };
        assert_eq!(send.message.selector, Selector::Keyword("new:".into()));
        let ExpressionKind::Identifier(receiver) = &send.receiver.kind else {
            panic!("{:?}", send.receiver)
        };
        assert_eq!(receiver.name, "Array");
        let arguments = send.receiver.type_arguments.as_ref().expect("[E]");
        assert_eq!(arguments.span.text(source), "[E]");
        assert_eq!(arguments.arguments.len(), 1);
    }

    // spec: syntax.primary
    #[test]
    fn parentheses_are_recorded_innermost_first() {
        let expression = parse_expression("((a foo)) bar");
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("a send");
        };
        assert!(expression.parentheses.is_empty());
        let receiver = &send.receiver;
        assert_eq!(receiver.parentheses.len(), 2);
        let source = "((a foo)) bar";
        assert_eq!(receiver.parentheses[0].delimiters.open.text(source), "(");
        assert_eq!(receiver.parentheses[0].delimiters.open.start, 1);
        assert_eq!(receiver.parentheses[1].delimiters.open.start, 0);
        assert_eq!(receiver.span.text(source), "((a foo))");
        assert!(matches!(receiver.kind, ExpressionKind::Send(_)));
    }

    // spec: syntax.implicit-keyword-send
    #[test]
    fn the_implicit_receiver_is_marked_synthesized() {
        let expression = parse_expression("foo: 3");
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("a send");
        };
        assert!(send.receiver.synthesized);
        assert!(!expression.synthesized);
    }

    // spec: syntax.type-annotation
    #[test]
    fn type_arguments_after_a_unary_selector_are_kept() {
        let source = "a foo[E] bar";
        let expression = parse_expression(source);
        let ExpressionKind::Send(outer) = &expression.kind else {
            panic!("a send");
        };
        assert_eq!(outer.message.selector, Selector::Unary("bar".into()));
        assert!(outer.message.type_arguments.is_none());
        let ExpressionKind::Send(inner) = &outer.receiver.kind else {
            panic!("a foo[E]");
        };
        assert_eq!(inner.message.selector, Selector::Unary("foo".into()));
        let type_arguments = inner.message.type_arguments.as_ref().expect("[E]");
        assert_eq!(type_arguments.arguments.len(), 1);
        assert_eq!(type_arguments.span.text(source), "[E]");
        assert!(outer.receiver.type_arguments.is_none());
    }

    // spec: syntax.primary
    #[test]
    fn type_arguments_stand_inside_a_parenthesis_not_after_it() {
        let source = "(Box[Integer]) new";
        let expression = parse_expression(source);
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("a send");
        };
        let arguments = send.receiver.type_arguments.as_ref().expect("[Integer]");
        assert_eq!(arguments.span.text(source), "[Integer]");
        // No production takes a `[` after a parenthesis: the expression
        // ends before it, and the statement's closer refuses it there.
        let source = "(Box)[Integer] new";
        let (expression, _) = parse_with_diagnostics(source);
        assert!(expression.type_arguments.is_none());
        assert_eq!(expression.span.text(source), "(Box)");
    }

    // spec: syntax.eventual-send
    #[test]
    fn every_form_of_eventual_send_is_marked() {
        for (source, selector) in [
            ("a <-: foo", Selector::Unary("foo".into())),
            ("a <-: + 3", Selector::Binary("+".into())),
            ("a <-: at: 3", Selector::Keyword("at:".into())),
        ] {
            let expression = parse_expression(source);
            let ExpressionKind::Send(send) = &expression.kind else {
                panic!("{source}: a send");
            };
            assert_eq!(send.message.selector, selector, "{source}");
            assert!(send.message.eventual, "{source}");
        }
        for source in ["a foo", "a + 3", "a at: 3"] {
            let expression = parse_expression(source);
            let ExpressionKind::Send(send) = &expression.kind else {
                panic!("{source}: a send");
            };
            assert!(!send.message.eventual, "{source}");
        }
    }

    // spec: syntax.eventual-send
    #[test]
    fn every_form_of_eventual_cascade_message_is_marked() {
        let expression = parse_expression("a foo; <-: bar; <-: + 3; <-: at: 3; baz");
        let ExpressionKind::Cascade(cascade) = &expression.kind else {
            panic!("a cascade");
        };
        assert!(!cascade.first.eventual);
        let marks: Vec<(Selector, bool)> = cascade
            .rest
            .iter()
            .map(|message| (message.selector.clone(), message.eventual))
            .collect();
        assert_eq!(
            marks,
            [
                (Selector::Unary("bar".into()), true),
                (Selector::Binary("+".into()), true),
                (Selector::Keyword("at:".into()), true),
                (Selector::Unary("baz".into()), false),
            ]
        );
    }

    #[test]
    fn more_literals_keep_their_spelling() {
        let ExpressionKind::Literal(Literal::Float { text, .. }) = parse_expression("1.5e3").kind
        else {
            panic!("a float");
        };
        assert_eq!(text, "1.5e3");
        for (source, expected) in [("#+", "#+"), ("#'a b'", "#'a b'")] {
            let ExpressionKind::Literal(Literal::Symbol { text, .. }) =
                parse_expression(source).kind
            else {
                panic!("{source}: a symbol");
            };
            assert_eq!(text, expected);
        }
    }

    // spec: syntax.literal.number
    #[test]
    fn a_split_negative_number_keeps_its_spelling() {
        // `3 -4` subtracts: the lexer's `-4` is split into the selector and
        // the number after it.
        for (source, argument_text) in [("3 -4", "4"), ("3 - -4", "-4")] {
            let expression = parse_expression(source);
            let ExpressionKind::Send(send) = &expression.kind else {
                panic!("{source}: a send");
            };
            assert_eq!(
                send.message.selector,
                Selector::Binary("-".into()),
                "{source}"
            );
            let ExpressionKind::Literal(Literal::Integer { text, span }) =
                &send.message.arguments[0].kind
            else {
                panic!("{source}: an integer argument");
            };
            assert_eq!(text, argument_text, "{source}");
            assert_eq!(span.text(source), argument_text, "{source}");
        }
    }
}
