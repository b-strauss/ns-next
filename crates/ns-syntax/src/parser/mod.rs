//! Recursive-descent + Pratt parser for Newspeak3.

mod declaration;
mod expression;
mod skeleton;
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
/// program nests in the single digits; 128 is far past any genuine program.
/// A nested class is the costliest level: in a debug build on x86-64 a
/// NewspeakNext one takes about 6.7 KiB of the stack, its 128 levels about
/// 900 KiB, within a 1 MiB thread, and a Newspeak3 one, read both ways
/// (`parse_class_read_both_ways`), about 8.2 KiB, its 128 levels about
/// 1.1 MiB, within the 2 MiB of a test's thread. Past the limit the
/// overflow is uncatchable, so a frame on the nested class's path --
/// `parse_side_body`, `parse_class_sides`, `parse_class_declaration_body`
/// -- keeps what it does before and after the recursion in frames of
/// its own.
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
    /// Where statements read from an offset stop (`Parser::statements_stop`),
    /// keyed by that offset and the bound the parse ran under, every
    /// statement start the reading passed answered by the same stop: the
    /// recovery asks at each member start inside a skipped group, and a
    /// run of groups read as one chain of statements is parsed once.
    statement_stops: std::collections::HashMap<(u32, u32), u32>,
    /// Where a method that does not parse cleanly first fails
    /// (`Parser::method_failure`), keyed as `member_ends` is.
    method_failures: std::collections::HashMap<(u32, u32), u32>,
    /// Whether statements read a nested class's text
    /// (`Parser::statements_read`), keyed by the offset they start at, the
    /// class's first failure and end and the bound the parse ran under.
    statement_readings: std::collections::HashMap<(u32, u32, u32, u32), bool>,
    /// The tokens the editor's speculation turned into the end of input
    /// where the depth guard refused it, each with the token it was, until
    /// the outermost speculation ends (`Parser::stop_recovering`).
    cuts: Vec<(usize, Token)>,
    /// The sides being read, innermost last: the offset of each side's
    /// opening bracket, `None` where it is missing. A member the
    /// NewspeakNext recovery finds is the innermost side's
    /// (`Parser::in_member_scope`); a member after a class side whose
    /// closer its last method took is the side's around it
    /// (`Parser::at_member_of_enclosing_side`).
    member_scopes: Vec<Option<u32>>,
    /// The class skeleton's answers (`skeleton::Skeleton`), decided at
    /// their first question.
    skeleton: skeleton::Skeleton,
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
}

/// A token the parser split -- a binary selector into a closing `>` and
/// the tokens of the rest of its characters, a `||` into two `|`, or a
/// negative number into `-` and the number -- recorded so that `restore`
/// undoes it: the token at `index` was `original`, and the `inserted`
/// tokens after it are the split's. Every change to the tokens is one, so
/// the splits are undone newest first and each index is exact.
#[derive(Clone, Copy)]
struct Split {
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
            statement_stops: std::collections::HashMap::new(),
            method_failures: std::collections::HashMap::new(),
            statement_readings: std::collections::HashMap::new(),
            cuts: Vec::new(),
            member_scopes: Vec::new(),
            skeleton: skeleton::Skeleton::default(),
            class_readings: std::collections::HashMap::new(),
            mixin_word_depth: None,
            slot_section_readings: std::collections::HashMap::new(),
            depth_refusals: 0,
            exclusions: crate::attach::Exclusions::default(),
            splits: Vec::new(),
            plain_failures: Vec::new(),
            keeps_dropped_failure: false,
            dialect: Dialect::Newspeak3,
            expression_rule: "syntax.compilation-unit",
            closer_rule: "syntax.code-body",
            #[cfg(test)]
            steps: 0,
        }
    }

    /// Makes a statement's recovery keep the diagnostic it drops
    /// (`Parser::keeps_dropped_failure`), as `parse` and `parse_code_body`
    /// need.
    pub fn keeping_dropped_failures(mut self) -> Parser<'a> {
        self.keeps_dropped_failure = true;
        self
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
            self.cut_speculation();
        }
        allowed
    }

    /// Where the depth guard refuses the editor's speculation, the
    /// speculation ends there: the text from the cursor on reads as the
    /// end of input until the outermost speculation ends. Its answers --
    /// each speculation nested in it included -- are the guard's refusal,
    /// kept as such, so that the text past the guard is read once by the
    /// parse itself and at most to the guard's depth by each speculation,
    /// never again by every speculation above it, each with a skip to its
    /// own bound, which costs time quadratic in the nesting.
    fn cut_speculation(&mut self) {
        if self.recovering == 0 || self.keeps_dropped_failure {
            return;
        }
        // The skeleton's table of the text's closers is the whole text's,
        // never the cut one's: built first where nothing built it yet.
        let _ = self.free_closer_table();
        let index = self.position.min(self.tokens.len() - 1);
        let token = self.tokens[index];
        if token.kind != TokenKind::EndOfInput {
            self.tokens[index].kind = TokenKind::EndOfInput;
            self.cuts.push((index, token));
        }
    }

    /// Ends a speculation `recovering` counts; the outermost restores the
    /// tokens its speculations cut (`Parser::cut_speculation`).
    fn stop_recovering(&mut self) {
        self.recovering -= 1;
        if self.recovering == 0 {
            while let Some((index, token)) = self.cuts.pop() {
                self.tokens[index] = token;
            }
        }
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

    /// A step of the parse's work, which only the tests count (`steps`).
    fn count_step(&mut self) {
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
    fn found(&self, token: Token) -> String {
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
    fn refuse_reserved_word(&mut self, name: &str, span: crate::span::Span, role: &str) {
        if RESERVED_WORDS.contains(&name) {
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

    /// Where every error since `checkpoint` that
    /// [`Parser::first_broken_place_since`] would count stands, in the
    /// order of the text.
    pub(super) fn broken_places_since(&self, checkpoint: Checkpoint) -> Vec<u32> {
        let mut places: Vec<u32> = self.diagnostics[checkpoint.diagnostics..]
            .iter()
            .filter(|diagnostic| {
                diagnostic.severity == crate::diagnostic::Severity::Error
                    && !is_condition(diagnostic)
                    && diagnostic.rule != OBJECT_LITERAL_GAP
            })
            .map(|diagnostic| diagnostic.span.start)
            .collect();
        places.sort_unstable();
        places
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
        }
    }

    /// Drop the diagnostics pushed since a [`Parser::checkpoint`], the
    /// cursor left where it is: what a skip read refuses nothing.
    pub(crate) fn drop_diagnostics_since(&mut self, checkpoint: Checkpoint) {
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
            self.tokens
                .undo_split(split.index, split.original, split.inserted);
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

    // `parse_expression` and the full precedence ladder live in
    // `expression.rs`.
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

pub(super) const RESERVED_WORDS: [&str; 6] = ["self", "super", "outer", "true", "false", "nil"];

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
        let mut reserved: Vec<String> =
            RESERVED_WORDS.iter().map(|word| word.to_string()).collect();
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
