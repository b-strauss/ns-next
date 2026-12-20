//! Declaration-level parsing: classes, methods, slots and code bodies.

use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::token::{Token, TokenKind};

/// The annotations a message pattern carries after it, before its `=`: a
/// method keeps them on its declaration, a class on its factory.
#[derive(Default)]
pub(crate) struct PatternTypes {
    /// The `^<Type>`, the caret left out.
    pub(crate) return_type: Option<TypeAnnotation>,
    /// The `where { ... }` clause.
    pub(crate) where_clause: Option<WhereClause>,
}

/// How the reading of a class declaration with a factory fares before its
/// class body (`Parser::factory_reading_head`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FactoryHead {
    /// The pattern, the `=` and the superclass clause derive, up to a `(`
    /// or a `<:`.
    Reaches,
    /// A label beneath the head is thrown.
    Throws,
    /// The head fails where no label stands: no `=` after the pattern, or
    /// nothing after it that begins a body or a superclass clause.
    FailsWithoutLabel,
}

/// What a class declaration holds before its factory or its `=`, parsed
/// once and handed to each reading of the rest.
#[derive(Clone)]
struct ClassHead {
    start: crate::span::Span,
    access: Option<AccessModifier>,
    name: Identifier,
    type_parameters: Option<TypeParameters>,
}

/// What a class header reads after its name and type parameters: the
/// factory, the superclass clause and the mixin applications, and the
/// label met where neither the body nor a mixin application's `.`
/// follows them.
struct ClassInheritance {
    factory: Option<MessagePattern>,
    factory_types: PatternTypes,
    superclass: Option<SuperclassClause>,
    mixin_applications: Vec<SuperclassClause>,
    applies_mixin: bool,
    body_rule: &'static str,
}

impl<'a> Parser<'a> {
    /// `codeBody → [temporaries] statements` (§5.1.8, and §7.2 for the return), where
    /// `statements → returnStatement | statementSequence | empty`,
    /// `statementSequence → expression [dot statements]` and
    /// `returnStatement → hat expression [dot]`: statements separated by
    /// single dots, a trailing one allowed, nothing after a return, and no
    /// dot that ends no statement. Stops where a body closes
    /// (`Parser::at_body_close`): at `]`, `)` or the end of input in
    /// Newspeak3, at `}` or the end of input in NewspeakNext.
    pub(crate) fn parse_code_body(&mut self) -> CodeBody {
        let start = self.current().span;
        let (temporaries, temporaries_delimiters) = self.parse_temporaries();
        let mut statements = Vec::new();
        loop {
            // In the editor's mode a closer no open group expects is
            // skipped by the statements' loop.
            if self.at_stray_closer() {
                self.skip_stray_closer(self.closer_rule);
                continue;
            }
            if self.at_body_close() {
                break;
            }
            match self.peek() {
                _ if self.at_return() => {
                    let caret = self.bump();
                    // `statements ← "^" expression^syntax.statements ["."]`
                    // (`r[syntax.statements]`), in NewspeakNext `statements
                    // ← "return" expression^syntax.next.return ["."]`
                    // (`r[syntax.next.return]`).
                    let rule = match self.dialect {
                        Dialect::Newspeak3 => "syntax.statements",
                        Dialect::NewspeakNext => "syntax.next.return",
                    };
                    let expression = self
                        .with_expression_rule(rule, |parser| parser.parse_statement())
                        .unwrap_or_else(|| {
                            let token = self.current();
                            self.push_refusal(
                                token.span,
                                &format!("expected an expression, found {}", self.found(token)),
                                rule,
                            );
                            super::expression::bare(ExpressionKind::Literal(Literal::Nil {
                                span: caret.span,
                            }))
                        });
                    statements.push(Statement {
                        span: caret.span.merge(expression.span),
                        kind: StatementKind::Return(expression),
                        comments: Vec::new(),
                    });
                    self.eat(TokenKind::Dot); // optional trailing dot
                    while self.at_stray_closer() {
                        self.skip_stray_closer(self.closer_rule);
                    }

                    // Nothing follows a return (§7.2). What does is skipped to
                    // the body's end, unless a member starts there: then the
                    // body was never closed, which its owner reports.
                    if !self.at_body_close() && !self.at_member_start() {
                        let token = self.current();
                        self.push_refusal(
                            token.span,
                            &format!(
                                "expected the end of the body after a return (§7.2), found {}",
                                self.found(token)
                            ),
                            // What the book meets here is the closer of the
                            // body the statements stand in (`r[syntax.peg]`).
                            self.closer_rule,
                        );
                        self.skip_rest_of_body();
                    }
                    break;
                }
                TokenKind::Dot => {
                    let dot = self.bump();
                    self.push_refusal(
                        dot.span,
                        "a `.` ends a statement, and none is here",
                        "syntax.statements",
                    );
                }
                _ => {
                    let before = self.position;
                    let Some(expression) = self.parse_statement() else {
                        break;
                    };
                    statements.push(Statement::of_expression(expression));
                    if self.eat(TokenKind::Dot) || self.at_body_close() {
                        continue;
                    }
                    if self.at_member_start() {
                        break;
                    }
                    // A statement the expression did not end: skip to the next
                    // one, so one error does not end the body. An expression
                    // that consumed nothing has reported its token already.
                    if self.position != before {
                        let token = self.current();
                        self.push_refusal(
                            token.span,
                            &format!(
                                "expected `.` between statements, found {}",
                                self.found(token)
                            ),
                            self.closer_rule,
                        );
                    }
                    self.skip_rest_of_statement();
                }
            }
        }
        let end = if self.at_body_close() && !self.at_kind(TokenKind::EndOfInput) {
            self.current().span
        } else {
            self.previous_span()
        };
        CodeBody {
            temporaries,
            temporaries_delimiters,
            statements,
            comments: Vec::new(),
            span: start.merge(end),
        }
    }

    /// A code body that is the whole input, as a tool writes one outside
    /// any module -- the debugger's evaluated expression: `parse_code_body`,
    /// then the end of input, so that a `)` or `]` it stops at is an error
    /// rather than the silent end of what is compiled.
    pub(crate) fn parse_whole_code_body(&mut self) -> CodeBody {
        // A code body standing alone is the second start symbol, whose
        // statements end at the end of input (`r[syntax.code-body]`).
        let body = self.with_closer_rule("syntax.code-body", |parser| parser.parse_code_body());
        if !self.at_kind(TokenKind::EndOfInput) {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!("expected the end of the code, found {}", self.found(token)),
                "syntax.code-body",
            );
        }
        body
    }

    /// A statement's expression. When it reported an error inside a member
    /// that starts in what it consumed, the body was never closed and the
    /// member is the next one in the class: the expression is parsed again
    /// up to that member start, its first diagnostics dropped, so the member
    /// is read as one and the half-typed method keeps the class around it. A
    /// statement without an error is never parsed again, so a valid parse
    /// stays as it is. Answers `None` when the member starts at the
    /// statement's first token: there is no statement.
    fn parse_statement(&mut self) -> Option<Expression> {
        // The editor's mode reads R's tokens within its placements and
        // never looks at a statement again (`Parser::reading_repaired_stream`),
        // nor does its first read (`Parser::without_relook`).
        if self.reads_without_relook() {
            return Some(self.parse_expression());
        }
        let checkpoint = self.checkpoint();
        let expression = self.parse_expression();
        let (first_error, dropped) = match self.first_broken_place_since(checkpoint) {
            Some(first_error) => (first_error, self.first_derivation_failure(checkpoint)),
            None => match self.unended_statement(checkpoint) {
                // An object literal's gap before it is still the first
                // failure `parse` names.
                Some(unended) => (
                    unended.span.start,
                    self.first_derivation_failure(checkpoint).or(Some(unended)),
                ),
                None => return Some(expression),
            },
        };
        let reached = self.position;
        let reached_offset = self.current().span.start;
        let member_start = self.member_holding_error(checkpoint.position, first_error);
        // Found by its offset: a negative literal the speculative parses
        // split in two moves the index on.
        self.position = (reached..self.tokens.len())
            .find(|index| self.tokens[*index].span.start == reached_offset)
            .unwrap_or(reached);
        let Some(member_start) = member_start else {
            return Some(expression);
        };
        // Found by its offset again after the restore, which puts back a
        // closing `>` the parse split before it.
        let member_offset = self.tokens[member_start].span.start;
        self.restore(checkpoint);
        let member_start = (checkpoint.position..self.tokens.len())
            .find(|index| self.tokens[*index].span.start == member_offset)
            .unwrap_or(member_start);
        // `parse` keeps the failure the recovery drops in front of what it
        // reports instead, so that its first diagnostic is the book's label
        // (`Parser::keeps_dropped_failure`). In NewspeakNext the parse up to
        // the member can meet that failure again -- an object literal's gap
        // before the member -- and then it is not kept twice. A failure met
        // at the same place with another message -- "the start of the next
        // member" for the token the text has there -- is another.
        let keep_dropped = |parser: &mut Self| {
            if parser.keeps_dropped_failure
                && let Some(dropped) = dropped.clone()
                && !(parser.dialect == Dialect::NewspeakNext
                    && parser.diagnostics[checkpoint.diagnostics..]
                        .iter()
                        .any(|met| {
                            met.rule == dropped.rule
                                && met.span == dropped.span
                                && met.message == dropped.message
                        }))
            {
                parser.insert_diagnostic(checkpoint.diagnostics, dropped);
            }
        };
        if member_start == checkpoint.position {
            keep_dropped(self);
            return None;
        }
        // The member start reads as the end of input while the expression is
        // parsed again: `bump` never passes one, so nothing reaches past it.
        // Set and lifted around one call, whatever it parses -- a block's
        // body bounds its own statements the same way, inside this bound.
        let bound = self.tokens[member_start];
        self.tokens[member_start].kind = TokenKind::EndOfInput;
        self.bounds.push(bound.span);
        self.recovering += 1;
        let expression = self.parse_expression();
        self.recovering -= 1;
        self.bounds.pop();
        // A negative literal split in two before the bound moves it on.
        let index = (member_start..self.tokens.len()).find(|index| {
            self.tokens[*index].span == bound.span
                && self.tokens[*index].kind == TokenKind::EndOfInput
        });
        debug_assert!(index.is_some(), "the bound left the token stream");
        if let Some(index) = index {
            self.tokens[index] = bound;
        }
        keep_dropped(self);
        Some(expression)
    }

    /// In NewspeakNext, the refusal a statement that parsed without an
    /// error meets at the token after it, where that token neither ends
    /// it -- a `.` or the body's close -- nor starts a member: the
    /// statement's first error, at which `parse_statement` looks for a
    /// member it swallowed, as at an error inside it. A NewspeakNext
    /// member's body is no part of an expression -- no expression goes on
    /// at a `{` after a name or a selector -- so a member below a
    /// half-typed body ends the statement before its `{`, `return 1`
    /// above `method second { return 2 }` reading
    /// `return 1 method second`, where Newspeak3's `= (` takes
    /// the member's body into the statement and meets the error inside it.
    /// The refusal is the one the body reports where it finds no member
    /// (`parse_code_body`), its message and the rule of the body's closer,
    /// kept as the statement's dropped failure. Newspeak3's statements
    /// answer `None`: their recovery is as it was.
    fn unended_statement(&mut self, checkpoint: super::Checkpoint) -> Option<Diagnostic> {
        if self.dialect != Dialect::NewspeakNext
            || self.at_kind(TokenKind::Dot)
            || self.at_body_close()
            || self.at_member_start()
        {
            return None;
        }
        let token = self.current();
        let after_return = checkpoint
            .position
            .checked_sub(1)
            .and_then(|before| self.tokens.get(before))
            .is_some_and(|before| {
                before.kind == TokenKind::Identifier && self.text(*before) == "return"
            });
        let message = if after_return {
            format!(
                "expected the end of the body after a return (§7.2), found {}",
                self.found(token)
            )
        } else {
            format!(
                "expected `.` between statements, found {}",
                self.found(token)
            )
        };
        Some(Diagnostic::refusal(token.span, message, self.closer_rule))
    }

    /// The first position, from `first` up to the statement's first error,
    /// at which a member starts that holds that error: one that parses
    /// without an error of its own through its `)`, or, its body clean, up to
    /// where an unclosed body ends. An ordinary comparison such as `size =
    /// (limit + 1)` reads as a member too, so one that ends before the error,
    /// or fails itself, is no member the statement swallowed. `None` too once
    /// the recovery's work is spent (`RECOVERY_WORK_PER_TOKEN`): the
    /// statement then stays as it was parsed.
    fn member_holding_error(&mut self, first: usize, first_error: u32) -> Option<usize> {
        let mut position = first;
        // The groups the statement opened before `position`, kept as the
        // scan moves on rather than gathered again for each member.
        let mut opened = OpenGroups::default();
        while self.tokens.get(position).is_some_and(|token| {
            token.span.start <= first_error && token.kind != TokenKind::EndOfInput
        }) {
            if self.recovery_work_left == 0 {
                return None;
            }
            self.recovery_work_left -= 1;
            self.count_step();
            if self.member_starts_at(position)
                && self.speculative_member_end(position).is_some_and(|end| {
                    first_error < end && !self.inside_block_or_tuple(&opened, end)
                })
            {
                return Some(position);
            }
            opened.take(self.tokens[position].kind);
            position += 1;
        }
        None
    }

    /// Whether a member that ends at `end` stands inside a block or a
    /// tuple: a `]` or a `}` after it closes a group the statement `opened`
    /// before the member. No member stands there -- `| each = ( ^each )` in
    /// `[:each | each = ( ^each ) ]` is the block's content. A `)` that
    /// closes a parenthesis the statement opened leaves the question open;
    /// a closer that closes nothing the statement opened is the owner's,
    /// and a `)` there -- a method body's or a class side's -- leaves the
    /// member one. What stands between the member and such a closer is
    /// passed over in one step ([`FreeClosers`]): walked token by token, it
    /// is the rest of the class for every member found, and a run of
    /// members spent the recovery's budget on walking instead of on finding
    /// them. In NewspeakNext no member stands inside one: answers `false`.
    fn inside_block_or_tuple(&mut self, opened: &OpenGroups, end: u32) -> bool {
        // No NewspeakNext member's head stands in an expression -- no
        // expression goes on at a `{` after a name or a selector -- so a
        // member found in a closure or a tuple the statement opened is the
        // class's, that group left unclosed above it, as the recovery
        // inside the group ends it there; and a closure's `}` is the
        // class's too, which no closer could tell apart.
        if self.dialect == Dialect::NewspeakNext {
            return false;
        }
        // The walk ends at an end of input: the real one, or the member a
        // recovering re-parse around this statement reads as one.
        let stop = self
            .bounds
            .iter()
            .map(|bound| bound.start)
            .filter(|start| *start >= end)
            .min()
            .unwrap_or(u32::MAX);
        let free_closers = self.free_closers.get_or_insert_with(|| {
            FreeClosers::new(&self.tokens.iter().copied().collect::<Vec<_>>())
        });
        let from = free_closers.first_at(end);
        let owner_closer = self.dialect.brackets().body.close;
        let (inside, steps) =
            closes_an_opened_block_or_tuple(opened, free_closers, from, stop, owner_closer);
        // One step per parenthesis of the statement's that closes after the
        // member: few, but as many as the statement opened, so paid for.
        self.recovery_work_left = self.recovery_work_left.saturating_sub(steps);
        for _ in 0..steps {
            self.count_step();
        }
        inside
    }

    /// Where a member parsed from `position` ends, if it parses cleanly: see
    /// `member_holding_error`. Nothing of the parse is kept, and the cursor
    /// stays; the answer is kept (`member_ends`). Asked again, it is answered
    /// without the parse: in a run of consecutive unclosed methods every
    /// statement asks for each method after it, and parsed afresh each
    /// time the run costs work cubic in its length.
    fn speculative_member_end(&mut self, position: usize) -> Option<u32> {
        let start = self.tokens[position].span.start;
        // The parse ends at the innermost bound after the member at the
        // latest, so that bound is part of the question.
        let bound = self
            .bounds
            .iter()
            .map(|bound| bound.start)
            .filter(|bound| *bound > start)
            .min()
            .unwrap_or(u32::MAX);
        if let Some(end) = self.member_ends.get(&(start, bound)) {
            return *end;
        }
        let depth_refusals = self.depth_refusals;
        let cursor = self.position;
        self.position = position;
        let checkpoint = self.checkpoint();
        // Each speculative member can hold another: the depth guard bounds
        // the chain a run of half-typed members makes.
        self.recovering += 1;
        let end = if self.enter() {
            self.clean_member_end()
        } else {
            None
        };
        self.leave();
        self.recovering -= 1;
        self.restore(checkpoint);
        self.position = cursor;
        // An answer the depth guard or a spent budget cut short is not the
        // member's: asked again elsewhere, it could be another.
        if self.recovery_work_left > 0 && self.depth_refusals == depth_refusals {
            self.member_ends.insert((start, bound), end);
        }
        end
    }

    /// `speculative_member_end`'s parse, at the member start.
    fn clean_member_end(&mut self) -> Option<u32> {
        let diagnostics = self.diagnostics.len();
        if self.at_nested_class() {
            let _ = self.parse_class_declaration();
            return (self.diagnostics.len() == diagnostics).then(|| self.previous_span().end);
        }
        if self.at_lazy_slot() {
            let _ = self.parse_lazy_slot_declaration();
            self.eat(TokenKind::Dot);
            return (self.diagnostics.len() == diagnostics).then(|| self.previous_span().end);
        }
        if !self.at_derived_method_head() {
            return None;
        }
        let _ = self.parse_access_modifier();
        let _ = self.eat_method_word();
        let _ = self.parse_message_pattern();
        let brackets = self.dialect.brackets();
        if brackets.equals_before_body {
            self.expect(
                TokenKind::Equals,
                self.dialect.bracket_rule("syntax.method"),
            );
        }
        self.expect(
            brackets.body.open,
            self.dialect.bracket_rule("syntax.method"),
        );
        let _ = self.parse_code_body();
        if self.diagnostics.len() != diagnostics {
            return None;
        }
        if self.at_kind(brackets.body.close) {
            return Some(self.bump().span.end);
        }
        (self.at_kind(TokenKind::EndOfInput) || self.at_member_start())
            .then(|| self.previous_span().end)
    }

    /// `recovery_at_member_start` at another position, the cursor left
    /// where it was.
    fn member_starts_at(&mut self, position: usize) -> bool {
        let cursor = self.position;
        self.position = position;
        let starts = self.recovery_at_member_start();
        self.position = cursor;
        starts
    }

    /// `at_member_start` where the recovery asks it at every token it
    /// passes: rule 1's scan and a recovery skip. Its lookahead is the
    /// recovery's work -- a method pattern is read to its end, and one
    /// begins at every keyword of a long keyword message, so unpaid, the
    /// checks along one are quadratic in its length. Once the budget is
    /// spent only the members whose start takes a fixed look are found: a
    /// nested class and a lazy slot.
    fn recovery_at_member_start(&mut self) -> bool {
        self.count_step();
        if self.recovery_work_left == 0 {
            return self.at_nested_class() || self.at_lazy_slot_prefix();
        }
        self.recovery_work_left -= 1;
        self.recovering += 1;
        let starts = self.at_member_start();
        self.recovering -= 1;
        starts
    }

    /// After an error in a statement: skip to the `.` that ends it and past
    /// it. A stray closer that closes nothing and ends no body -- a tuple's
    /// -- is skipped as well, so the body always moves on.
    fn skip_rest_of_statement(&mut self) {
        let stray = self.dialect.brackets().tuple.close;
        if !self.skip_balanced(&[TokenKind::Dot]) && self.at_kind(stray) {
            self.bump();
        }
        self.eat(TokenKind::Dot);
    }

    /// After a statement nothing may follow: skip to the body's close, or to
    /// a member start, a stray tuple's closer included.
    fn skip_rest_of_body(&mut self) {
        let stray = self.dialect.brackets().tuple.close;
        loop {
            self.skip_balanced(&[]);
            if !self.at_kind(stray) {
                break;
            }
            self.bump();
        }
    }

    /// `codeBody` temporaries. Per the grammar
    /// (`corpus/reference/NewspeakGrammar.ns:148-150`), `temporaries =
    /// slotDecls`, i.e. a temporary list has the full slot-declaration form,
    /// including initialized locals `| x = expression. |`. `CodeBody::temporaries`
    /// keeps the full declaration, so the runtime can initialize each slot in
    /// declaration order (§3.6) and tell an immutable one from a mutable one;
    /// a temporary's `lazy` is still dropped, since the grammar gives a
    /// temporary no `lazy` form -- a class body's is kept, `lazy: true`, in
    /// `parse_lazy_slot_declaration`. A code body never
    /// legitimately starts with a binary `|` send (there is no left operand),
    /// so a leading `Bar` / `DoubleBar` is unambiguously a temporary section.
    fn parse_temporaries(&mut self) -> (Vec<SlotDeclaration>, Option<Delimiters>) {
        if !self.at_kind(TokenKind::Bar) && !self.at_kind(TokenKind::DoubleBar) {
            return (Vec::new(), None);
        }
        let (temporaries, delimiters) = self.parse_slot_declarations();
        self.record_if_empty(&temporaries, delimiters);
        (temporaries, delimiters)
    }

    /// Records a slot section or temporaries without a declaration for the
    /// attachment (`attach::Exclusions`).
    fn record_if_empty(&mut self, slots: &[SlotDeclaration], delimiters: Option<Delimiters>) {
        if let (true, Some(delimiters)) = (slots.is_empty(), delimiters) {
            self.record_exclusion(|exclusions| exclusions.empty_bars.push(delimiters));
        }
    }

    pub(crate) fn parse_access_modifier(&mut self) -> Option<AccessModifier> {
        match self.peek() {
            TokenKind::Public => {
                self.bump();
                Some(AccessModifier::Public)
            }
            TokenKind::Protected => {
                self.bump();
                Some(AccessModifier::Protected)
            }
            TokenKind::Private => {
                self.bump();
                Some(AccessModifier::Private)
            }
            _ => None,
        }
    }

    /// `=`, `<` and `>` lex as the dedicated punctuation tokens `Equals` /
    /// `LessThan` / `GreaterThan` (they carry declaration syntax), but the
    /// grammar's `binarySelector` (`corpus/reference/NewspeakGrammar.ns:126`)
    /// includes them, so `public = other = (...)` / `< other = (...)` /
    /// `> other = (...)` are binary-operator method declarations. In
    /// message-pattern position such a token followed by an identifier is a
    /// binary selector, not the pattern's `=` terminator. A `||` with the
    /// special characters touching it is one selector
    /// (`Parser::binary_selector_end`): `||| other = (...)`.
    fn at_binary_selector_pattern(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::BinarySelector
                | TokenKind::Equals
                | TokenKind::LessThan
                | TokenKind::GreaterThan
                | TokenKind::Bar
                | TokenKind::DoubleBar
        ) && super::is_name(self.kind_at(self.binary_selector_end()))
    }

    /// A message pattern, or `None` when its selector or a parameter is
    /// missing: a pattern without one is left out whole, after its tokens
    /// are consumed as a whole one's would be. The pattern's `^<Type>` and
    /// `where { ... }` clause come with it.
    pub(crate) fn parse_message_pattern(&mut self) -> (Option<MessagePattern>, PatternTypes) {
        // Declarations may carry `<Type>` annotations after each parameter name,
        // and a `^<Type>` return annotation before the `=`.
        let pattern = if self.at_binary_selector_pattern() {
            let (name, span) = self.take_binary_selector();
            let selector = Identifier { name, span };
            // `binaryPattern ← binaryOperator parameter` carries no label:
            // `class A = ( ... )` is read past the first alternative's `=`
            // pattern without its parameter (`r[syntax.class-declaration]`).
            let name = self
                .declared_identifier_without_label("name a parameter", "syntax.message-pattern");
            let type_annotation = self.take_type();
            name.map(|name| MessagePattern::Binary {
                selector,
                parameter: Parameter {
                    name,
                    type_annotation,
                },
            })
        } else if self.at_kind(TokenKind::Keyword) || self.at_generic_keyword() {
            // `keywordPattern → genericKeywordPattern | (keyword parameter)+`
            // (`r[syntax.message-pattern]`, `r[syntax.generic-keyword]`): a
            // setter keyword `name::` is not a keyword.
            let mut parts = Vec::new();
            let mut missing = false;
            let mut type_arguments = None;
            loop {
                let keyword = if self.at_kind(TokenKind::Keyword) {
                    let keyword = self.bump();
                    Identifier {
                        name: self.text(keyword).trim_end_matches(':').to_string(),
                        span: keyword.span,
                    }
                } else if parts.is_empty() && !missing && type_arguments.is_none() {
                    let (keyword, arguments) = self.parse_generic_keyword();
                    type_arguments = arguments;
                    keyword
                } else {
                    break;
                };
                let name = self.declared_identifier("name a parameter", "syntax.message-pattern");
                let type_annotation = self.take_type();
                match name {
                    Some(name) => parts.push(KeywordPart {
                        keyword,
                        parameter: Parameter {
                            name,
                            type_annotation,
                        },
                    }),
                    None => missing = true,
                }
            }
            (!missing).then_some(MessagePattern::Keyword {
                parts,
                type_arguments,
            })
        } else {
            // No form of a message pattern begins: a failure without a
            // label, after which a member or a class declaration tries its
            // next alternative. The patterns are a labeled choice
            // (`r[syntax.message-pattern]`), the generic keyword pattern
            // tried first: where its type arguments threw the nesting limit,
            // or NewspeakNext's closing bracket of a block or tuple type,
            // the refusal is that label unless the unary pattern
            // `name [selectorTypeParameters] !":" !"<"` derives, since a
            // unary pattern's type parameters open no level and hold names
            // only.
            let generic_refusal = self.generic_keyword_labeled_refusal();
            let selector = self.declared_identifier_without_label(
                "be a message selector",
                "syntax.message-pattern",
            );
            // `unaryPattern ← name [selectorTypeParameters] !":" !"<"`
            // (`r[syntax.type-parameters]`): `echo[R] = (...)`.
            let checkpoint = self.checkpoint();
            let mut type_parameters = None;
            if self.at_kind(TokenKind::LeftBracket) {
                type_parameters = Some(self.parse_selector_type_parameters());
            }
            let unary_derives = self.first_derivation_failure_since(checkpoint).is_none()
                && !self.at_kind(TokenKind::Colon)
                && !self.at_kind(TokenKind::LessThan);
            if let Some(refusal) = generic_refusal.filter(|_| !unary_derives) {
                self.restore(checkpoint);
                type_parameters = None;
                self.push_refusal(refusal.span, &refusal.message, refusal.rule);
                self.skip_to_structural();
            } else if self.at_kind(TokenKind::LessThan) {
                // `!"<"^syntax.message-pattern` throws at the `<`, before
                // anything after it is read: the refusal comes first, and
                // the type, skipped, refuses nothing of its own.
                let start = self.current().span;
                let skipped = self.begin_lookahead();
                let _ = self.take_type();
                self.end_skipped(skipped);
                let written = match self.dialect {
                    Dialect::Newspeak3 => "`^<Type>`",
                    Dialect::NewspeakNext => "`-> <Type>`",
                };
                self.push_refusal(
                    start.merge(self.previous_span()),
                    &format!(
                        "a unary pattern's selector takes no type: a return type is written \
                         {written}"
                    ),
                    "syntax.message-pattern",
                );
            }
            selector.map(|selector| MessagePattern::Unary {
                selector,
                type_parameters,
            })
        };
        let return_type = self.take_return_type();
        let where_clause = self.take_where_clause();
        (
            pattern,
            PatternTypes {
                return_type,
                where_clause,
            },
        )
    }

    /// `returnType → "^" type` (`r[syntax.type-annotation]`), kept without
    /// its caret: `storageKey ^<String> = (...)`. A bare `^` with no `<`
    /// after it is left in place (it is then a syntax error the caller
    /// reports). NewspeakNext writes `-> <Type>`, the binary selector
    /// `->` read as the arrow, which commits the return type
    /// (`r[syntax.next.return-type]`): a type missing after it is refused
    /// under that rule.
    fn take_return_type(&mut self) -> Option<TypeAnnotation> {
        if self.dialect == Dialect::NewspeakNext {
            if !(self.at_kind(TokenKind::BinarySelector) && self.text(self.current()) == "->") {
                return None;
            }
            self.bump(); // `->`
            if !self.at_kind(TokenKind::LessThan) {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!(
                        "expected a return type `<Type>` after `->`, found {}",
                        self.found(token)
                    ),
                    "syntax.next.return-type",
                );
                return None;
            }
            return self.take_type();
        }
        if self.at_kind(TokenKind::Caret) && self.peek2() == TokenKind::LessThan {
            self.bump(); // `^`
            return self.take_type();
        }
        None
    }

    /// A method, parsed whole; `None` when its pattern is missing a name,
    /// so no method the source does not name is declared.
    pub(crate) fn parse_method_declaration(&mut self) -> Option<MethodDeclaration> {
        let start = self.current().span;
        let access = self.parse_access_modifier();
        let (pattern, types) = if self.dialect == Dialect::NewspeakNext {
            // `method (NewspeakNext) ← [accessModifier] "method"
            // messagePattern^syntax.next.method "{"^syntax.next.method
            // codeBody "}"^syntax.next.method` (`r[syntax.next.method]`):
            // the word commits the member, so a pattern that fails without
            // a label of its own is refused under the method's rule.
            if !self.eat_method_word() {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!(
                        "expected the word `method` before a method's pattern, found {}",
                        self.found(token)
                    ),
                    "syntax.next.method",
                );
            }
            let checkpoint = self.checkpoint();
            let (pattern, types) = self.parse_message_pattern();
            if self.first_failure_throws(checkpoint) == Some(false)
                && let Some(index) =
                    (checkpoint.diagnostics..self.diagnostics.len()).find(|index| {
                        let diagnostic = &self.diagnostics[*index];
                        diagnostic.severity == crate::diagnostic::Severity::Error
                            && !super::is_condition(diagnostic)
                    })
            {
                self.plain_failures.retain(|plain| *plain != index);
                self.diagnostics[index].rule = "syntax.next.method";
            }
            (pattern, types)
        } else {
            self.parse_message_pattern()
        };
        let brackets = self.dialect.brackets();
        if brackets.equals_before_body {
            self.expect(
                TokenKind::Equals,
                self.dialect.bracket_rule("syntax.method"),
            );
        }
        let placed = if self.at_kind(brackets.body.open) {
            self.placed_group_end()
        } else {
            None
        };
        let open = self.expect(
            brackets.body.open,
            self.dialect.bracket_rule("syntax.method"),
        );
        let editor_group = self.in_editor_mode() && open.is_some();
        if editor_group {
            self.open_editor_method_body(placed);
        }
        let body = self.with_closer_rule(self.dialect.bracket_rule("syntax.method"), |parser| {
            parser.parse_code_body()
        });
        let close = if !self.in_editor_mode() {
            self.close_method_body()
        } else if editor_group {
            self.close_editor_method_body(placed.is_some())
        } else {
            None
        };
        let end = close.map_or_else(|| self.previous_span(), |token| token.span);
        pattern.map(|pattern| MethodDeclaration {
            access,
            pattern,
            return_type: types.return_type,
            where_clause: types.where_clause,
            body,
            body_delimiters: open.map(|open| Delimiters {
                open: open.span,
                close: close.map(|token| token.span),
            }),
            comments: Vec::new(),
            span: start.merge(end),
        })
    }

    /// In the editor's mode, a method body's opener taken: its closer
    /// expected, and the group R placed ending at `placed` bounding the
    /// body. A frame of its own, so that the method's frame, which every
    /// level of nested members recurses through, does not grow for it.
    #[inline(never)]
    fn open_editor_method_body(&mut self, placed: Option<usize>) {
        self.opened(self.dialect.brackets().body.close);
        if let Some(end) = placed {
            self.push_group_bound(end);
        }
    }

    /// In the editor's mode, a method body's closer after its code body:
    /// the bound of the group R placed popped where `placed` says there
    /// was one, then the closer taken or repaired. A frame of its own, as
    /// `open_editor_method_body` is.
    #[inline(never)]
    fn close_editor_method_body(&mut self, placed: bool) -> Option<Token> {
        if placed {
            self.pop_bound();
        }
        let body = self.dialect.brackets().body;
        let close = self.repair_closer(
            body.close,
            self.dialect.bracket_rule("syntax.method"),
            &|found| {
                format!(
                    "expected `{}` to end the method body, found {found}",
                    body.close_text
                )
            },
            &[],
            false,
        );
        self.closed();
        close
    }

    /// A method body's `)` (`}` in NewspeakNext). When it is missing and a
    /// member starts here, the method ends where its body did, so the
    /// member after it is read as one -- the method being typed keeps the
    /// class around it. Otherwise what is left is skipped, balanced, up to
    /// the method's closer.
    fn close_method_body(&mut self) -> Option<Token> {
        let body = self.dialect.brackets().body;
        if self.at_kind(body.close) {
            return Some(self.bump());
        }
        let token = self.current();
        self.push_refusal(
            token.span,
            &format!(
                "expected `{}` to end the method body, found {}",
                body.close_text,
                self.found(token)
            ),
            self.dialect.bracket_rule("syntax.method"),
        );
        self.skip_rest_of_body();
        self.eat_token(body.close)
    }

    /// `slotDecls → simSlotDecls | seqSlotDecls` (§6.3.2), `| slotDef* |`
    /// or `|| slotDef* ||`, over the token `|`: a `||` where a bar stands
    /// is two of them, and the simultaneous section's may be written
    /// `| |` (`r[syntax.vertical-bar]`). The canonical grammar tries
    /// `simSlotDecls` first and falls back to the sequential reading when
    /// it does not match -- `[:x | || x + 1]` is an empty section and a
    /// statement -- and so does this. (The specification lists
    /// `seqSlotDecls` first, which over characters would read every `||` as
    /// the empty section and leave `simSlotDecls` unreachable.) The reading
    /// a section takes is kept (`Parser::slot_section_readings`), so that a
    /// nest of sections whose simultaneous reading fails is not read both
    /// ways again at each level of it. NewspeakNext decides by the token
    /// at the cursor: `||` opens a simultaneous section and `|` a
    /// sequential one, neither ever read the other way
    /// (`r[syntax.next.slot-section]`).
    pub(crate) fn parse_slot_declarations(&mut self) -> (Vec<SlotDeclaration>, Option<Delimiters>) {
        if !self.at_two_bars() {
            return self.parse_slot_section(false);
        }
        if !self.dialect.splits_double_bar() {
            return self.parse_slot_section(true);
        }
        let start = self.current().span.start;
        let bound = self.innermost_bound_after(start);
        let key = (start, bound, self.depth);
        if let Some(simultaneous) = self.slot_section_readings.get(&key).copied() {
            return self.parse_slot_section(simultaneous);
        }
        let checkpoint = self.checkpoint();
        let section = self.parse_slot_section(true);
        if self.first_derivation_failure_since(checkpoint).is_none() {
            self.slot_section_readings.insert(key, true);
            return section;
        }
        self.restore(checkpoint);
        let section = self.parse_slot_section(false);
        if self.first_derivation_failure_since(checkpoint).is_none() {
            self.slot_section_readings.insert(key, false);
            return section;
        }
        // The two are the book's labeled choice, whose refusal where both
        // fail is the first reading's label (`r[syntax.peg]`); but the
        // sequential reading derives an empty section from the two bars
        // the simultaneous one was tried at, so both never fail.
        debug_assert!(
            false,
            "the sequential reading of a slot section derives wherever the simultaneous one is tried"
        );
        self.restore(checkpoint);
        self.slot_section_readings.insert(key, true);
        self.parse_slot_section(true)
    }

    /// One section, opened and closed by two bars when `simultaneous`, by
    /// one otherwise. A simultaneous section's delimiter spans both its
    /// bars, and whatever stands between them; NewspeakNext's is the
    /// token `||` (`r[syntax.next.slot-section]`).
    fn parse_slot_section(
        &mut self,
        simultaneous: bool,
    ) -> (Vec<SlotDeclaration>, Option<Delimiters>) {
        let newspeak_next = !self.dialect.splits_double_bar();
        let section_rule = self
            .dialect
            .rule_of("syntax.slot-section", super::NEXT_SLOT_SECTION);
        let first = if simultaneous && newspeak_next {
            self.eat_token(TokenKind::DoubleBar)
        } else {
            self.take_bar()
        };
        let Some(first) = first else {
            return (Vec::new(), None);
        };
        let mut open = first.span;
        if simultaneous
            && !newspeak_next
            && let Some(second) = self.expect_bar("syntax.slot-section")
        {
            open = open.merge(second.span);
        }
        let mut slots = Vec::new();
        while !self.at_slot_section_end() {
            let start = self.current().span;
            // `slotDef → [accessModifier] slotDecl ...` (§6.3.2), a PEG: an
            // access modifier's word is taken as the modifier whenever it
            // stands first, and never tried again as the name, so
            // `| public |` declares nothing and is refused, while
            // `| public public |` declares a public slot named `public`.
            let access = self.parse_access_modifier();
            if !self.at_name() {
                let token = self.current();
                // After an access modifier the name is the slot
                // definition's label; with none, no slot definition
                // begins and the section's closing bar is met
                // (`r[syntax.slot-section]`).
                // NewspeakNext names the delimiter it expects there.
                let (rule, message) = match (access, newspeak_next) {
                    (Some(_), _) => ("syntax.slot-definition", "expected a slot name".to_string()),
                    (None, false) => (section_rule, "expected a slot name".to_string()),
                    (None, true) => (
                        section_rule,
                        format!(
                            "expected a slot name or `{}` to end the {}slot section, found {}",
                            if simultaneous { "||" } else { "|" },
                            if simultaneous { "simultaneous " } else { "" },
                            self.found(token)
                        ),
                    ),
                };
                self.push_refusal(token.span, &message, rule);
                // The section's close stays for `expect` below, and an
                // owner's bracket for its owner; a token the skip refuses
                // that is neither is taken, so the loop always moves on.
                let before = self.position;
                self.skip_balanced(&[TokenKind::Dot, TokenKind::Bar, TokenKind::DoubleBar]);
                if self.position == before && !self.at_slot_section_end() {
                    self.bump();
                }
                self.eat(TokenKind::Dot);
                continue;
            }
            // A name stands here (`at_name` above).
            let name = self.identifier();
            self.refuse_reserved_word(&name.name, name.span, "name a slot or a temporary");
            let type_annotation = self.take_type();
            let (mutability, initializer) = match self.peek() {
                TokenKind::Equals => {
                    self.bump();
                    (
                        SlotMutability::Immutable,
                        Some(self.parse_slot_initializer()),
                    )
                }
                TokenKind::ColonColonEquals => {
                    self.bump();
                    (
                        SlotMutability::MutableInitialized,
                        Some(self.parse_slot_initializer()),
                    )
                }
                _ => (SlotMutability::MutableBare, None),
            };
            // A slot ends at its `.`, or a bare one at what follows it: the
            // section's close or the next slot. Anything else is an error,
            // and the slot then ends at its own last token, never at an
            // unrelated one after it -- an owner's `)` among them.
            let end = if self.at_kind(TokenKind::Dot)
                || (initializer.is_none() && (self.at_bar() || self.at_name()))
            {
                self.current().span
            } else {
                self.previous_span()
            };
            // §6.3.2: "The trailing dot is mandatory after an initializer
            // and optional after an uninitialized slot".
            if !self.eat(TokenKind::Dot) && initializer.is_some() {
                self.push_refusal(
                    self.current().span,
                    "expected `.` after a slot's initializer (§6.3.2)",
                    "syntax.slot-definition",
                );
            }
            slots.push(SlotDeclaration {
                access,
                name,
                type_annotation,
                mutability,
                initializer,
                lazy: false,
                access_before_lazy: false,
                simultaneous,
                comments: Vec::new(),
                span: start.merge(end),
            });
        }
        if simultaneous && newspeak_next {
            let close = self.expect_double_bar().map(|token| token.span);
            return (slots, Some(Delimiters { open, close }));
        }
        let mut close = self.expect_bar(section_rule).map(|token| token.span);
        if simultaneous
            && let Some(first) = close
            && let Some(second) = self.expect_bar("syntax.slot-section")
        {
            close = Some(first.merge(second.span));
        }
        (slots, Some(Delimiters { open, close }))
    }

    /// A slot's initializer, the expression after its `=` or `::=`, which
    /// the slot definition's label requires (`r[syntax.slot-definition]`).
    fn parse_slot_initializer(&mut self) -> Expression {
        self.with_expression_rule("syntax.slot-definition", |parser| parser.parse_expression())
    }

    /// What ends a slot section's loop: a bar, which closes it, or a
    /// closing bracket, which no slot declaration holds at its top level --
    /// the section was never closed, and the bracket is its owner's.
    fn at_slot_section_end(&self) -> bool {
        self.at_bar()
            || matches!(
                self.peek(),
                TokenKind::RightParenthesis
                    | TokenKind::RightBracket
                    | TokenKind::RightBrace
                    | TokenKind::EndOfInput
            )
    }
}

impl<'a> Parser<'a> {
    /// Top level: `languageId? category? classDecl EndOfInput`.
    ///
    /// `languageId` is a leading name (`Newspeak3`); `category` is a leading
    /// `String` literal. Missing pieces and trailing tokens are reported but
    /// parsing continues (recovery).
    pub(crate) fn parse_module(&mut self) -> Module {
        let start = self.current().span;
        // §8.1 requires the language id; ns-next makes it optional, a
        // module without one written in Newspeak3 (`r[syntax.language-id]`;
        // `docs/design/frontend.md`, "The module header"). An identifier can
        // only be the id, but `class` and the access modifiers are unreserved
        // words that also open a declaration: one of them is the id only when
        // a `toplevelClass` follows it.
        // In the editor's mode, what stands before the module's class and
        // cannot begin the module -- a language id, a category, an access
        // modifier or `class` -- is skipped up to the class R read.
        if let Some(body) = self.class_body_ahead()
            && !matches!(
                self.peek(),
                TokenKind::Identifier
                    | TokenKind::String
                    | TokenKind::Public
                    | TokenKind::Protected
                    | TokenKind::Private
                    | TokenKind::Class
            )
            && let Some(class) =
                (self.position..body).find(|index| self.kind_at(*index) == TokenKind::Class)
        {
            self.skip_to_index(
                class,
                "unexpected tokens before the module's class",
                "syntax.compilation-unit",
            );
        }
        let is_language_id = match self.peek() {
            TokenKind::Identifier => true,
            kind if super::is_name(kind) => self.toplevel_class_starts_at(self.position + 1),
            _ => false,
        };
        let language_id = if is_language_id {
            let token = self.bump();
            Some(Identifier {
                name: self.text(token).to_string(),
                span: token.span,
            })
        } else {
            None
        };
        if let Some(identifier) = &language_id {
            // The id is read once the tree has it, a condition on the
            // derived tree: an unknown one is refused and the module read
            // on, for an editor. The dialect is not decided here but by the
            // lexer before the first token (`self.dialect`,
            // `r[lex.next.dialect]`): on a text the lexer accepts, the id
            // is that first token and the two agree; only on one it refused
            // -- a refused character before the id, which leaves no token
            // -- can the id name another, and the lexer's decision stands.
            if Dialect::of_language_id(&identifier.name).is_none() {
                self.push_refusal(
                    identifier.span,
                    &format!(
                        "unknown language id `{}`: a module is written in `Newspeak3` or `NewspeakNext`",
                        identifier.name
                    ),
                    "syntax.language-id.unknown",
                );
            }
        }
        // §8.1's `toplevelClass → classCategory classDeclaration`, with
        // `classCategory → [string]`: the category is optional, and an access
        // modifier before the module's class, which nothing encloses, is
        // derived with the class and refused (`r[syntax.module-class-access]`).
        let category = if self.at_kind(TokenKind::String) {
            let token = self.bump();
            Some(Category {
                value: crate::literal_values::string_value(self.text(token), self.dialect),
                text: self.text(token).to_string(),
                span: token.span,
            })
        } else {
            None
        };
        if matches!(
            self.peek(),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        ) {
            // A condition on the derived tree, as §8.1 states it: the class
            // declaration below derives the modifier, as Bracha's
            // `classDecl` does, and is read as it would be without it.
            self.push_refusal(
                self.current().span,
                "a module's class takes no access modifier; only a nested class does (§8.1)",
                "syntax.module-class-access",
            );
        }
        let root_class = *self.parse_class_declaration();
        let end = self.current().span;
        if !self.at_kind(TokenKind::EndOfInput) {
            self.push_refusal(
                self.current().span,
                "unexpected tokens after the top-level class",
                "syntax.compilation-unit",
            );
        }
        Module {
            language_id,
            dialect: self.dialect,
            category,
            root_class,
            comments: Vec::new(),
            span: start.merge(end),
        }
    }

    /// Whether the tokens from `position` on open a `toplevelClass`: a
    /// category, or `class` and the class's name, an access modifier before
    /// it included (refused afterwards, but a declaration all the same).
    fn toplevel_class_starts_at(&self, position: usize) -> bool {
        super::toplevel_class_starts(|offset| {
            self.tokens
                .get(position + offset)
                .map_or(TokenKind::EndOfInput, |token| token.kind)
        })
    }

    /// The real Newspeak3 class grammar
    /// (`corpus/reference/NewspeakGrammar.ns:199,200,208,212`):
    ///
    /// ```text
    /// classDeclaration = classHeader , sideDecl , classSideDecl?
    /// classHeader   = accessModifier? 'class' classId messagePattern? '='
    ///                 superclassClause? '(' classComment? slotDecls? initExprs ')'
    /// sideDecl      = '(' ( classDecl | lazySlotDecl | methodDecl )* ')'
    /// classSideDecl = ':' '(' methodDecl* ')'
    /// ```
    ///
    /// So a class is
    /// `class Id pattern? = superclause? ( '<:' clause )* ( G1 ) ( G2 ) ( ':' '(' G3 ')' )?`
    /// with three distinct paren groups (the `<:` clauses are §6.2's mixin
    /// application; with at least one of them the whole body may be replaced by
    /// a single `.`):
    /// - **G1** (`classHeader` body): class comment, ONE slot section, then
    ///   initializer expressions. No methods, no nested classes.
    /// - **G2** (`sideDecl` body): nested classes, methods, and lazy slot declarations.
    /// - **G3** (`classSideDecl` body): methods only.
    ///
    /// The AST keeps a single `instance_side: ClassBody`: G1's slots land in
    /// `header_slots`, G1's initializer expressions in
    /// `initializer_expressions`, and G2's members, in source order, in
    /// `members`. `class_side` is G3.
    pub(crate) fn parse_class_declaration(&mut self) -> Box<ClassDeclaration> {
        let entered = self.enter_class_groups();
        let declaration = self.parse_class_declaration_entered();
        self.leave_class_groups(entered);
        declaration
    }

    /// `parse_class_declaration` with the class's groups entered (`Parser::
    /// enter_class_groups`), in a frame of its own, the depth guard's
    /// stack paying for one of the two a level (`MAX_DEPTH`).
    #[inline(never)]
    fn parse_class_declaration_entered(&mut self) -> Box<ClassDeclaration> {
        let head = self.parse_class_head();
        if self.dialect == Dialect::NewspeakNext {
            return self.parse_next_class_declaration_rest(head);
        }
        // §6's two alternatives, `messagePattern equalSign ...` before
        // `empty equalSign ...`. Only an `=` and a name after the class's
        // name begin both; any other token begins one of them at most.
        if self.at_kind(TokenKind::Equals) && self.at_binary_selector_pattern() {
            self.parse_class_read_both_ways(head)
        } else if self.at_kind(TokenKind::Equals) {
            // `class A = 3 ...`: the first alternative's binary pattern has
            // no parameter, a failure without a label, so the second
            // alternative decides.
            self.parse_class_declaration_rest(head, false)
        } else {
            self.parse_class_with_written_factory(head)
        }
    }

    /// A class declaration's access modifier, `class`, name and type
    /// parameters. Read in a frame of its own, as every part of a
    /// declaration but the recursion's path is: every level of nested
    /// classes recurses through `parse_class_declaration`, whose frame the
    /// depth guard's stack pays for once a level (`MAX_DEPTH`).
    #[inline(never)]
    fn parse_class_head(&mut self) -> Box<ClassHead> {
        let start = self.current().span;
        let access = self.parse_access_modifier();
        // A nested declaration is entered only at `class` and a name
        // (`at_nested_class`), so these two refuse only the module's class,
        // where no label stands before the name -- `class` and the access
        // modifiers may also name a method -- and the start symbol's
        // default is met (`r[syntax.peg]`).
        self.expect(TokenKind::Class, "syntax.compilation-unit");
        // The root class is kept without a name: without it there is no
        // module. A nested one always has its name (`at_nested_class`).
        let name = self
            .declared_identifier("name a class", "syntax.compilation-unit")
            .unwrap_or_else(|| {
                let offset = self.current().span.start;
                Identifier {
                    name: String::new(),
                    span: crate::span::Span::new(offset, offset),
                }
            });
        // A generic class's type parameters: §6's `class Map <[K, V]> ...`
        // or the canonical grammar's `class List[E <: Object] ...`
        // (`r[syntax.type-parameters]`).
        let type_parameters = self.take_class_type_parameters();
        Box::new(ClassHead {
            start,
            access,
            name,
            type_parameters,
        })
    }

    /// A class declaration whose name is not followed by `=`: only the
    /// first of §6's alternatives can derive it, with a message pattern.
    /// Where the pattern fails without a label of its own -- no pattern
    /// begins, a parameter is missing -- or no `=` follows it, the first
    /// alternative fails and the second's `"="^syntax.class-declaration` is
    /// met at the token after the class's name (`r[syntax.class-declaration]`).
    /// Where the pattern throws a label -- a type's -- that label is the
    /// refusal, the labeled choice's p1 (`r[syntax.peg]`).
    fn parse_class_with_written_factory(&mut self, head: Box<ClassHead>) -> Box<ClassDeclaration> {
        let first = self.current();
        let checkpoint = self.begin_lookahead();
        let (pattern, _) = self.parse_message_pattern();
        let failure = self.first_failure_throws(checkpoint);
        let consumed = self.position != checkpoint.position;
        let equals_follows = self.at_kind(TokenKind::Equals);
        self.end_lookahead(checkpoint);
        let throws = failure == Some(true);
        if throws || (pattern.is_some() && failure.is_none() && equals_follows) {
            return self.parse_class_declaration_rest(head, true);
        }
        if !consumed {
            return self.parse_class_declaration_rest(head, false);
        }
        self.push_refusal(
            first.span,
            &format!("expected Equals, found {}", self.found(first)),
            "syntax.class-declaration",
        );
        self.parse_class_declaration_rest(head, true)
    }

    /// A class declaration both of §6's alternatives begin, `class A = p =
    /// ...`, read as Bracha's parsing expression grammar reads it
    /// (`r[syntax.peg]`, `r[syntax.class-declaration]`): the alternative
    /// with a message pattern is tried over the whole declaration, its
    /// class body included, and committed to where it derives one, whatever
    /// follows -- `class A = p = (S) () ()` is the factory `= p`, the header
    /// `(S)`, and a `()` no member begins --; the one without only where
    /// it derives none, `class A = p = (S) foo () ()` the superclass `p`
    /// sent `=` with `(S) foo`. A reading fails only where it does not
    /// derive: a reserved word where a name stands is a side condition,
    /// refused after the choice and never steering it
    /// (`Parser::first_derivation_failure_since`), so `class A = p = nil ()
    /// ()` keeps its factory and is refused for its `nil`, as Bracha's
    /// grammar, whose names are any identifier, reads it. Where neither
    /// derives one, the error is the first alternative's: the two are the
    /// book's labeled choice, `p1 /{L} p2`, whose refusal where both fail is
    /// p1's label (`r[syntax.peg]`). Where the first alternative fails in
    /// its head without a label -- no `=` after its pattern, nothing after
    /// that `=` that begins a body or a superclass clause -- the choice is
    /// ordered and the second alternative's outcome stands, its refusal
    /// included. The reading chosen is kept
    /// (`Parser::class_readings`), so that a nest of such declarations is
    /// not parsed again at each level of it.
    fn parse_class_read_both_ways(&mut self, head: Box<ClassHead>) -> Box<ClassDeclaration> {
        let start = self.current().span.start;
        let bound = self.innermost_bound_after(start);
        let key = (start, bound, self.depth);
        if let Some(with_factory) = self.class_readings.get(&key).copied() {
            return self.parse_class_declaration_rest(head, with_factory);
        }
        let head_outcome = self.factory_reading_head();
        if head_outcome == FactoryHead::FailsWithoutLabel {
            return self.parse_class_declaration_rest(head, false);
        }
        let checkpoint = self.checkpoint();
        if head_outcome == FactoryHead::Reaches {
            let with_factory = self.parse_class_declaration_rest(head.clone(), true);
            if self.first_derivation_failure_since(checkpoint).is_none() {
                self.class_readings.insert(key, true);
                return with_factory;
            }
            self.restore(checkpoint);
        }
        let without_factory = self.parse_class_declaration_rest(head.clone(), false);
        if self.first_derivation_failure_since(checkpoint).is_none() {
            self.class_readings.insert(key, false);
            return without_factory;
        }
        self.restore(checkpoint);
        self.class_readings.insert(key, true);
        self.parse_class_declaration_rest(head, true)
    }

    /// How the reading with a factory fares up to its class body: the
    /// message pattern, the `=`, and the superclass clause if any, up to
    /// the class body's `(` or a mixin application's `<:`. Where it fails
    /// without a label, the reading is never parsed further: `class C =
    /// Object new ( ... ) ( ... )`, whose `= Object` could begin a factory,
    /// is read once, without one. Nothing is kept.
    fn factory_reading_head(&mut self) -> FactoryHead {
        let checkpoint = self.begin_lookahead();
        let _ = self.parse_message_pattern();
        let outcome = if let Some(throws) = self.first_failure_throws(checkpoint) {
            if throws {
                FactoryHead::Throws
            } else {
                FactoryHead::FailsWithoutLabel
            }
        } else if !self.eat(TokenKind::Equals) {
            FactoryHead::FailsWithoutLabel
        } else if self.at_kind(self.dialect.brackets().body.open) {
            FactoryHead::Reaches
        } else if !self.at_superclass_clause_start() {
            FactoryHead::FailsWithoutLabel
        } else {
            let _ = self
                .parse_superclass_clause("syntax.class-declaration", "syntax.inheritance-clause");
            if self.first_derivation_failure_since(checkpoint).is_none()
                && (self.at_kind(self.dialect.brackets().body.open)
                    || self.at_kind(TokenKind::MixinOperator))
            {
                FactoryHead::Reaches
            } else {
                FactoryHead::Throws
            }
        };
        self.end_lookahead(checkpoint);
        outcome
    }

    /// Whether a superclass clause begins at the cursor: a name, or one
    /// of the prefixes `outer`, `self` and `super`.
    fn at_superclass_clause_start(&self) -> bool {
        self.at_name()
    }

    /// A class declaration after its name and type parameters, read with a
    /// factory's message pattern or without one: the factory, the `=`, the
    /// superclass clause, the mixin applications and the class body.
    fn parse_class_declaration_rest(
        &mut self,
        head: Box<ClassHead>,
        with_factory: bool,
    ) -> Box<ClassDeclaration> {
        let inheritance = self.parse_class_inheritance(with_factory);
        self.parse_class_declaration_body(head, inheritance)
    }

    /// `parse_class_declaration_rest`'s factory, `=`, superclass clause
    /// and mixin applications, in a frame of its own
    /// (`Parser::parse_class_head`).
    #[inline(never)]
    fn parse_class_inheritance(&mut self, with_factory: bool) -> Box<ClassInheritance> {
        let body_ahead = self.class_body_ahead();
        if let Some(body) = body_ahead {
            self.push_bound(body);
        }
        let inheritance = self.parse_class_inheritance_inner(with_factory);
        if body_ahead.is_some() {
            self.leave_class_head();
        }
        inheritance
    }

    /// In the editor's mode, the end of a class's head, read with its
    /// first group as the end of input: what the head's parse left before
    /// the group is skipped, with one diagnostic, and the bound lifted. A
    /// token there that cannot continue the head moves neither the header
    /// nor the sides R placed.
    fn leave_class_head(&mut self) {
        if !self.at_kind(TokenKind::EndOfInput) {
            let token = self.current();
            self.push_refusal(
                token.span,
                "unexpected tokens before the class's header",
                "syntax.class-declaration",
            );
            while !self.at_kind(TokenKind::EndOfInput) {
                self.bump();
            }
        }
        self.pop_bound();
    }

    /// `parse_class_inheritance` inside its bound.
    fn parse_class_inheritance_inner(&mut self, with_factory: bool) -> Box<ClassInheritance> {
        let (factory, factory_types) = if with_factory {
            self.parse_message_pattern()
        } else {
            (None, PatternTypes::default())
        };
        self.expect(TokenKind::Equals, "syntax.class-declaration");
        let body = self.dialect.brackets().body;
        let superclass = if self.kind_beyond_bound(self.position) == body.open {
            None
        } else {
            self.parse_superclass_clause("syntax.class-declaration", "syntax.inheritance-clause")
        };
        // §6.2's mixin application, `class C = S someMessage <: M otherMessage`:
        //
        // ```text
        // explicitInheritanceListAndOrBody = inheritanceClause mixinSpec
        // mixinSpec       = classBody | mixinAppSuffix
        // mixinAppSuffix  = (mixinOperator inheritanceClause)+ (dot | classBody)
        // ```
        //
        // Each `<:` clause is §6.1's `inheritanceClause`, the same production
        // the superclass clause above is, so `parse_superclass_clause` parses
        // it unchanged rather than a near-copy drifting from it. The suffix may
        // only follow an explicit superclass clause, which is why it is parsed
        // here and not where an implicit `Object` superclass is assumed.
        let mut mixin_applications = Vec::new();
        // Whether a `<:` was written, a clause left out for its missing name
        // included: the `.` that ends the application is its, not an error.
        let mut applies_mixin = false;
        while self.eat(TokenKind::MixinOperator) {
            applies_mixin = true;
            mixin_applications.extend(
                self.parse_superclass_clause(
                    "syntax.mixin-application",
                    "syntax.mixin-application",
                ),
            );
        }
        // What follows a superclass clause is `(classBody |
        // mixinApplications)^syntax.inheritance-clause`, what follows a
        // mixin application `("." | classBody)^syntax.mixin-application`.
        let body_rule = if applies_mixin {
            "syntax.mixin-application"
        } else if superclass.is_some() {
            "syntax.inheritance-clause"
        } else {
            "syntax.class-declaration"
        };
        Box::new(ClassInheritance {
            factory,
            factory_types,
            superclass,
            mixin_applications,
            applies_mixin,
            body_rule,
        })
    }

    /// A NewspeakNext class declaration after its name and type
    /// parameters (`r[syntax.next.class-declaration]`): the factory's
    /// message pattern unless `extends` stands first, then `extends` and
    /// the superclass clause (`r[syntax.next.inheritance-clause]`), `with`
    /// and a clause for each mixin application
    /// (`r[syntax.next.mixin-application]`), and the class body, or a `.`
    /// after a mixin application. No `=` stands in the header, and no
    /// declaration is read two ways: the one pattern that begins with
    /// `extends` is the unary `extends` before the body's `{`
    /// (`r[syntax.next.unreserved-word]`), and nothing after the name but
    /// a pattern, `extends` and the body's `{` begins the rest.
    fn parse_next_class_declaration_rest(&mut self, head: Box<ClassHead>) -> Box<ClassDeclaration> {
        let inheritance = self.parse_next_class_inheritance();
        self.parse_class_declaration_body(head, inheritance)
    }

    /// `parse_next_class_declaration_rest`'s factory, superclass clause
    /// and mixin applications, in a frame of its own
    /// (`Parser::parse_class_head`).
    #[inline(never)]
    fn parse_next_class_inheritance(&mut self) -> Box<ClassInheritance> {
        let body_ahead = self.class_body_ahead();
        if let Some(body) = body_ahead {
            self.push_bound(body);
        }
        let inheritance = self.parse_next_class_inheritance_inner();
        if body_ahead.is_some() {
            self.leave_class_head();
        }
        inheritance
    }

    /// `parse_next_class_inheritance` inside its bound.
    fn parse_next_class_inheritance_inner(&mut self) -> Box<ClassInheritance> {
        // `[classFactory]`: a pattern that fails without a label is no
        // factory, and what follows the name decides; one that throws is
        // the refusal. `extends` begins the superclass clause, but before a
        // `{` it is the unary pattern `extends` (`r[syntax.next.unreserved-word]`).
        let at_clause = self.at_word("extends")
            && self.kind_beyond_bound(self.position + 1) != TokenKind::LeftBrace;
        let (factory, factory_types) =
            if at_clause || self.kind_beyond_bound(self.position) == TokenKind::LeftBrace {
                (None, PatternTypes::default())
            } else {
                let checkpoint = self.checkpoint();
                let (pattern, types) = self.parse_message_pattern();
                if self.first_failure_throws(checkpoint) == Some(false) {
                    self.restore(checkpoint);
                    (None, PatternTypes::default())
                } else {
                    (pattern, types)
                }
            };
        let superclass = if self.at_word("extends") {
            self.bump();
            self.parse_superclass_clause(
                "syntax.next.inheritance-clause",
                "syntax.next.inheritance-clause",
            )
        } else {
            None
        };
        // `("with" inheritanceClause)+ ("." | classBody)`, after a
        // superclass clause only: each mixin level carries a message of its
        // own, so `with` is written before every one.
        let mut mixin_applications = Vec::new();
        let mut applies_mixin = false;
        if superclass.is_some() {
            while self.at_word("with") {
                self.bump();
                applies_mixin = true;
                mixin_applications.extend(self.parse_superclass_clause(
                    "syntax.next.mixin-application",
                    "syntax.next.mixin-application",
                ));
            }
        }
        let body_rule = if applies_mixin {
            "syntax.next.mixin-application"
        } else if superclass.is_some() {
            "syntax.next.inheritance-clause"
        } else {
            "syntax.next.class-declaration"
        };
        Box::new(ClassInheritance {
            factory,
            factory_types,
            superclass,
            mixin_applications,
            applies_mixin,
            body_rule,
        })
    }

    /// The `.` that ends a mixin application, or the class body, after the
    /// header's inheritance: `inheritance.body_rule` is the label met where
    /// neither stands.
    fn parse_class_declaration_body(
        &mut self,
        head: Box<ClassHead>,
        inheritance: Box<ClassInheritance>,
    ) -> Box<ClassDeclaration> {
        // `(dot | classBody)`: a mixin application may end at a `.` instead of
        // carrying a body. It then declares no slots, no methods, no nested
        // classes, no class side and no class comment — the applied mixin
        // supplies all of its behaviour.
        if inheritance.applies_mixin && self.at_kind(TokenKind::Dot) {
            return self.mixin_application_without_body(head, inheritance);
        }
        let (instance_side, class_side, end) = self.parse_class_sides(inheritance.body_rule);
        class_declaration(head, inheritance, instance_side, class_side, end)
    }

    /// A mixin application that ends at its `.`, the cursor there: it
    /// declares no slots, no methods, no nested classes, no class side and
    /// no class comment. Built apart from `parse_class_declaration_body`,
    /// which every level of nested classes recurses through, so that its
    /// declaration costs that frame nothing (`MAX_DEPTH`).
    #[inline(never)]
    #[allow(
        clippy::boxed_local,
        reason = "the box comes from the recursion's frame, which holds only its pointer"
    )]
    fn mixin_application_without_body(
        &mut self,
        head: Box<ClassHead>,
        inheritance: Box<ClassInheritance>,
    ) -> Box<ClassDeclaration> {
        let ClassHead {
            start,
            access,
            name,
            type_parameters,
        } = *head;
        let ClassInheritance {
            factory,
            factory_types,
            superclass,
            mixin_applications,
            ..
        } = *inheritance;
        let dot = self.bump();
        let span = start.merge(dot.span);
        Box::new(ClassDeclaration {
            access,
            name,
            type_parameters,
            factory,
            factory_return_type: factory_types.return_type,
            factory_where_clause: factory_types.where_clause,
            superclass,
            mixin_applications,
            instance_side: ClassBody {
                header_slots: Vec::new(),
                initializer_expressions: Vec::new(),
                members: Vec::new(),
                delimiters: None,
                members_delimiters: None,
                slot_delimiters: None,
                comments: Vec::new(),
                span,
            },
            class_side: None,
            comments: Vec::new(),
            span,
        })
    }

    /// `classBody`'s groups: the header's, the instance side's members' and
    /// the optional class side, in the dialect's brackets, and where the
    /// last of them ends. `body_rule` is the label met where the header's
    /// opening bracket is missing.
    pub(super) fn parse_class_sides(
        &mut self,
        body_rule: &'static str,
    ) -> (ClassBody, Option<ClassBody>, crate::span::Span) {
        let header = self.parse_class_header(body_rule);
        if let Some(side) = self.class_side_ahead() {
            self.skip_to_index(
                side,
                "unexpected tokens before the instance side",
                self.dialect.bracket_rule("syntax.class-body"),
            );
        }
        // --- G2: sideDecl body `( ( classDecl | lazySlotDecl | methodDecl )* )` ---
        // §6.3's `classBody → classHeader sideDecl [classSideDecl]`: the
        // instance side is not optional, however empty. Only the members'
        // read is in this frame, which every level of nested classes
        // recurses through (`MAX_DEPTH`); what comes before and after it
        // is in frames of its own.
        if !self.at_kind(self.dialect.brackets().body.open) {
            return self.class_sides_without_instance_side(header);
        }
        let placed = self.placed_group_end();
        let open = self.bump();
        // The editor's mode expects the side's closer; a side R did not
        // place -- an object literal's, or any in a source `parse`
        // accepts -- is read as `parse` reads it, so that a level of nested
        // classes takes no more stack in the editor than in `parse`.
        self.opened(self.dialect.brackets().body.close);
        let members = match placed {
            Some(end) => self.parse_placed_side_body(end),
            None => self.parse_side_body(),
        };
        self.finish_class_sides(header, open, members)
    }

    /// G1, the class header's group `( classComment? slotDecls? initExprs )`
    /// -- in NewspeakNext in braces (`r[syntax.next.class-body]`) -- up to
    /// the instance side. `body_rule` is the label met where its opening
    /// bracket is missing.
    #[inline(never)]
    fn parse_class_header(&mut self, body_rule: &'static str) -> Box<ClassHeaderGroup> {
        let body = self.dialect.brackets().body;
        // A group R placed as the instance side where the header stands:
        // the header lost its opener, and the group is the side.
        if self.at_kind(body.open)
            && self.placed_group_kind() == Some(super::repair::PlacedKind::InstanceSide)
        {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!(
                    "expected the class header's `{} ... {}` before the instance side (§6.3)",
                    body.open_text, body.close_text
                ),
                self.dialect.bracket_rule("syntax.class-header"),
            );
            let span = self.previous_span();
            return Box::new(ClassHeaderGroup {
                open: None,
                slots: Vec::new(),
                slot_delimiters: None,
                initializer_expressions: Vec::new(),
                span,
                end: span,
            });
        }
        let placed = if self.at_kind(body.open) {
            self.placed_group_end()
        } else {
            None
        };
        let open = self.expect(body.open, body_rule);
        let editor_group = self.in_editor_mode() && open.is_some();
        if editor_group {
            self.opened(body.close);
            if let Some(end) = placed {
                self.push_group_bound(end);
            }
        }
        let (slots, slot_delimiters, initializer_expressions, span) = self.parse_header_body();
        if editor_group && placed.is_some() {
            self.pop_bound();
        }
        let end = self.end_of_group();
        if editor_group {
            self.repair_closer(
                body.close,
                self.dialect.bracket_rule("syntax.class-header"),
                &|found| format!("expected {:?}, found {found}", body.close),
                &[],
                false,
            );
            self.closed();
        } else {
            self.expect(body.close, self.dialect.bracket_rule("syntax.class-header"));
        }
        Box::new(ClassHeaderGroup {
            open,
            slots,
            slot_delimiters,
            initializer_expressions,
            span,
            end,
        })
    }

    /// `parse_class_sides` where the instance side's group is missing.
    #[inline(never)]
    fn class_sides_without_instance_side(
        &mut self,
        header: Box<ClassHeaderGroup>,
    ) -> (ClassBody, Option<ClassBody>, crate::span::Span) {
        let body = self.dialect.brackets().body;
        self.push_refusal(
            self.current().span,
            &format!(
                "expected the instance side's `{} ... {}` after the class header (§6.3)",
                body.open_text, body.close_text
            ),
            self.dialect.bracket_rule("syntax.class-body"),
        );
        let end = header.end;
        self.class_sides_after_members(header, Vec::new(), end, None, None)
    }

    /// `parse_class_sides` after the members of the instance side opened
    /// at `open`: its close and the class side.
    #[inline(never)]
    fn finish_class_sides(
        &mut self,
        header: Box<ClassHeaderGroup>,
        open: Token,
        members: Vec<Member>,
    ) -> (ClassBody, Option<ClassBody>, crate::span::Span) {
        let end = self.end_of_group();
        let close = if self.in_editor_mode() {
            let closer = self.dialect.brackets().body.close;
            let close = self.repair_closer(
                closer,
                self.dialect.bracket_rule("syntax.instance-side"),
                &|found| format!("expected {closer:?}, found {found}"),
                &[],
                false,
            );
            self.closed();
            close
        } else {
            self.expect(
                self.dialect.brackets().body.close,
                self.dialect.bracket_rule("syntax.instance-side"),
            )
        };
        let delimiters = Delimiters {
            open: open.span,
            close: close.map(|token| token.span),
        };
        self.class_sides_after_members(header, members, end, Some(delimiters), close)
    }

    /// The instance side of `header` and `members`, the instance side's
    /// group ending at `members_end`, then the class side.
    #[allow(
        clippy::boxed_local,
        reason = "the box comes from the recursion's frame, which holds only its pointer"
    )]
    fn class_sides_after_members(
        &mut self,
        header: Box<ClassHeaderGroup>,
        members: Vec<Member>,
        members_end: crate::span::Span,
        members_delimiters: Option<Delimiters>,
        instance_close: Option<Token>,
    ) -> (ClassBody, Option<ClassBody>, crate::span::Span) {
        let instance_side = ClassBody {
            header_slots: header.slots,
            initializer_expressions: header.initializer_expressions,
            members,
            delimiters: header.open.map(|open| Delimiters {
                open: open.span,
                close: instance_close.map(|token| token.span),
            }),
            members_delimiters,
            slot_delimiters: header.slot_delimiters,
            comments: Vec::new(),
            span: header.span.merge(members_end),
        };
        let class_side = self.parse_class_side();
        let end = class_side
            .as_ref()
            .map(|body| body.span)
            .unwrap_or(members_end);
        (instance_side, class_side, end)
    }

    /// G3, `classSideDecl`'s `: ( methodDecl* )`, if a `:` begins it.
    fn parse_class_side(&mut self) -> Option<ClassBody> {
        let body = self.dialect.brackets().body;
        // In the editor's mode, what stands between the instance side and
        // the class side R placed, but for the class side's `:`, is
        // skipped with one diagnostic.
        let mut colon = false;
        if let Some(class_side) = self.class_class_side_ahead() {
            let mut reported = false;
            while self.position < class_side && !self.at_kind(TokenKind::EndOfInput) {
                if self.at_kind(TokenKind::Colon) {
                    colon = true;
                } else if !reported {
                    reported = true;
                    let token = self.current();
                    self.push_refusal(
                        token.span,
                        "unexpected tokens before the class side",
                        self.dialect.bracket_rule("syntax.class-side"),
                    );
                }
                self.bump();
            }
        }
        // R placed a class side whose `:` the text lost.
        if !colon && self.at_class_class_side() {
            let token = self.current();
            self.push_refusal(
                token.span,
                "expected `:` before the class side",
                self.dialect.bracket_rule("syntax.class-side"),
            );
            colon = true;
        }
        if colon || self.eat(TokenKind::Colon) {
            let placed = if self.at_kind(body.open) {
                self.placed_group_end()
            } else {
                None
            };
            let open = self.expect(body.open, self.dialect.bracket_rule("syntax.class-side"));
            let editor_group = self.in_editor_mode() && open.is_some();
            if editor_group {
                self.opened(body.close);
            }
            // A class side R did not place is read as `parse` reads it,
            // as `parse_class_sides` reads an instance side.
            let mut side = match placed {
                Some(end) => self.parse_placed_class_side_body(end),
                None => self.parse_class_side_body(),
            };
            let close = if editor_group {
                self.close_editor_class_side()
            } else {
                self.expect(body.close, self.dialect.bracket_rule("syntax.class-side"))
            };
            side.delimiters = open.map(|open| Delimiters {
                open: open.span,
                close: close.map(|token| token.span),
            });
            if let (true, Some(delimiters)) = (side.members.is_empty(), side.delimiters) {
                self.record_exclusion(|exclusions| exclusions.empty_class_sides.push(delimiters));
            }
            Some(side)
        } else {
            None
        }
    }

    /// `[inheritancePrefix] unarySelector [message]` (§6.1) — the receiver's
    /// name and at most one message to it (`Object new`, `superclass
    /// subclassMixin: m`). `None` when the receiver or the `outer` name is
    /// missing: the clause is left out rather than naming nothing.
    /// `receiver_rule` is the label a missing receiver meets where no
    /// prefix stands: the class declaration's after its `=`, the mixin
    /// application's after a `<:`; after a prefix it is the clause's own.
    /// `end_rule` is the label met where a second message follows the
    /// clause: the class declaration's clause's after which a class body
    /// or the mixin applications are expected, a mixin application's after
    /// which a `.` or a class body is.
    pub(crate) fn parse_superclass_clause(
        &mut self,
        receiver_rule: &'static str,
        end_rule: &'static str,
    ) -> Option<SuperclassClause> {
        let start = self.current().span;
        // NewspeakNext's `"(" expression ")" name`: the name sent to what
        // the parenthesized expression evaluates to
        // (`r[syntax.next.inheritance-clause.parenthesized]`).
        let parenthesized =
            if self.dialect == Dialect::NewspeakNext && self.at_kind(TokenKind::LeftParenthesis) {
                Some(self.parse_parenthesized_receiver()?)
            } else {
                None
            };
        let prefix = match self.peek() {
            _ if parenthesized.is_some() => None,
            TokenKind::Identifier => match self.text(self.current()) {
                "self" => {
                    self.bump();
                    Some(SuperclassPrefix::SelfPrefix)
                }
                "super" => {
                    self.bump();
                    Some(SuperclassPrefix::SuperPrefix)
                }
                "outer" => {
                    self.bump();
                    Some(SuperclassPrefix::Outer(self.declared_identifier(
                        "name an enclosing class",
                        "syntax.inheritance-clause",
                    )?))
                }
                _ => None,
            },
            _ => None,
        };
        // §6.1's `inheritanceClause → [inheritancePrefix] unarySelector
        // [message]`: the receiver is a unary selector, an identifier, never
        // a literal or a reserved word.
        let receiver_rule = if parenthesized.is_some() {
            PARENTHESIZED_RECEIVER
        } else if prefix.is_some() {
            "syntax.inheritance-clause"
        } else {
            receiver_rule
        };
        let name = self.declared_identifier("name a superclass", receiver_rule)?;
        let receiver = match parenthesized {
            Some(expression) => SuperclassReceiver::Parenthesized {
                expression: Box::new(expression),
                name,
            },
            None => SuperclassReceiver::Name { prefix, name },
        };
        // `Collection[E] new` — type arguments on the superclass receiver.
        let receiver_type_arguments = self.take_type_arguments();
        let mut messages = Vec::new();
        let saved = self.mixin_word_depth;
        if self.dialect == Dialect::NewspeakNext {
            self.mixin_word_depth = Some(self.depth);
        }
        self.parse_trailing_sends(&mut messages, end_rule);
        self.mixin_word_depth = saved;
        let end = messages.last().map_or_else(
            || {
                super::expression::through_arguments(
                    receiver_name_span(&receiver),
                    receiver_type_arguments.as_ref(),
                )
            },
            |message| message.span,
        );
        Some(SuperclassClause {
            receiver,
            receiver_type_arguments,
            messages,
            comments: Vec::new(),
            span: start.merge(end),
        })
    }

    /// A NewspeakNext superclass clause's parenthesized receiver, `(platform
    /// ui)`, the expression with its parentheses, or `None` after refusing
    /// what stands where its expression or its `)` is expected
    /// (`r[syntax.next.inheritance-clause.parenthesized]`). Its expression
    /// is read as a parenthesized primary's, no level of its own: the
    /// clause is no primary, and the expression's own primaries count
    /// (`r[syntax.nesting-limit]`).
    fn parse_parenthesized_receiver(&mut self) -> Option<Expression> {
        let open = self.bump().span;
        let before = self.position;
        let mut expression =
            self.with_expression_rule(PARENTHESIZED_RECEIVER, |parser| parser.parse_expression());
        let Some(close) = self.eat_token(TokenKind::RightParenthesis) else {
            // An expression that consumed nothing has reported its token
            // already: one diagnostic for one fault.
            if self.position != before {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!(
                        "expected `)` to close the superclass clause's receiver, found {}",
                        self.found(token)
                    ),
                    PARENTHESIZED_RECEIVER,
                );
            }
            return None;
        };
        expression.span = open.merge(close.span);
        expression.parentheses.push(Parenthesis {
            delimiters: Delimiters {
                open,
                close: Some(close.span),
            },
        });
        Some(expression)
    }

    /// The clause's `[message]` (§6.1's `inheritanceClause → [inheritancePrefix]
    /// unarySelector [message]`, `message → keywordMsg | unarySelector |
    /// binaryMsg`): at most one message to the class the receiver names, whose
    /// arguments may be any binary or unary expressions.
    fn parse_trailing_sends(&mut self, out: &mut Vec<MessageSend>, end_rule: &'static str) {
        // A generic keyword commits at its `[`: type arguments that do not
        // derive throw their label (`r[syntax.type]`), after a NewspeakNext
        // `with` too, which no unary message takes.
        if self.at_kind(TokenKind::Keyword)
            || self.at_generic_keyword()
            || self.at_throwing_type_arguments()
        {
            let start = self.current().span;
            let (selector, selector_spans, arguments, type_arguments, end) =
                self.parse_keyword_parts(start);
            out.push(MessageSend {
                selector: Selector::Keyword(selector),
                arguments,
                eventual: false,
                type_arguments,
                comments: Vec::new(),
                selector_spans,
                span: start.merge(end),
            });
        } else if self.at_name() && !self.at_mixin_word() {
            let selector_token = self.bump();
            // Any identifier derives the selector, as Bracha's `unaryMsg`
            // reads it; a reserved word is refused after (`r[syntax.reserved-word]`).
            let selector = self.text(selector_token).to_string();
            self.refuse_reserved_word(&selector, selector_token.span, "be a message selector");
            // `Object new[Integer]` (`r[syntax.inheritance-clause]`).
            let type_arguments = self.take_type_arguments();
            out.push(MessageSend {
                selector: Selector::Unary(selector),
                arguments: Vec::new(),
                eventual: false,
                comments: Vec::new(),
                selector_spans: vec![selector_token.span],
                span: super::expression::through_arguments(
                    selector_token.span,
                    type_arguments.as_ref(),
                ),
                type_arguments,
            });
        } else if self.at_binary_message() {
            if self.at_kind(TokenKind::Number) {
                self.split_negative_number();
            }
            let (operator, operator_span) = self.take_binary_selector();
            let argument = self.parse_unary_message();
            out.push(MessageSend {
                selector: Selector::Binary(operator),
                eventual: false,
                type_arguments: None,
                comments: Vec::new(),
                selector_spans: vec![operator_span],
                span: operator_span.merge(super::expression::expression_span(&argument)),
                arguments: vec![argument],
            });
        }
        // After the message a `with` begins the next mixin application
        // even before a `{`, where the mixin application refuses it
        // (`r[syntax.next.mixin-application]`): only a clause without a
        // message sends it `with`.
        let mixin_word_after_message =
            self.mixin_word_depth == Some(self.depth) && self.at_word("with");
        if (self.at_name() && !mixin_word_after_message)
            || self.at_binary_operator()
            || self.at_kind(TokenKind::Keyword)
        {
            self.push_refusal(
                self.current().span,
                "a superclass clause sends at most one message to the class it names (§6.1)",
                end_rule,
            );
        }
    }

    /// **G1** — `classHeader` body (`NewspeakGrammar.ns:208`):
    /// `classComment? , slotDecls? , initExprs`. The class comment is a
    /// comment like any other, attached after the parse
    /// (`ClassDeclaration::class_comment`). Here: an optional single slot
    /// section (`| .. |` or `|| .. ||`), then zero or more
    /// `Dot`-separated/terminated initializer expressions, until `)` or end
    /// of input. Methods, nested classes and a second slot section are NOT
    /// accepted here — they belong to G2.
    fn parse_header_body(
        &mut self,
    ) -> (
        Vec<SlotDeclaration>,
        Option<Delimiters>,
        Vec<Statement>,
        crate::span::Span,
    ) {
        let start = self.current().span;
        let (slots, slot_delimiters) =
            if self.at_kind(TokenKind::Bar) || self.at_kind(TokenKind::DoubleBar) {
                self.parse_slot_declarations()
            } else {
                (Vec::new(), None)
            };
        self.record_if_empty(&slots, slot_delimiters);
        let mut initializer_expressions = Vec::new();
        let close = self.dialect.brackets().body.close;
        loop {
            if self.at_stray_closer() {
                self.skip_stray_closer(self.dialect.bracket_rule("syntax.class-header"));
                continue;
            }
            if self.in_editor_mode() && self.at_body_close() {
                break;
            }
            match self.peek() {
                kind if kind == close || kind == TokenKind::EndOfInput => break,
                // `initExprs → [expression (dot expression)* [dot]]`.
                TokenKind::Dot => {
                    let dot = self.bump();
                    self.push_refusal(
                        dot.span,
                        "a `.` ends an initializer expression, and none is here",
                        self.dialect.bracket_rule("syntax.class-header"),
                    );
                }
                _ => {
                    let before = self.position;
                    let expression = self.with_expression_rule(
                        self.dialect.bracket_rule("syntax.class-header"),
                        |parser| parser.parse_expression(),
                    );
                    if !self.eat(TokenKind::Dot)
                        && !self.at_kind(close)
                        && !self.at_kind(TokenKind::EndOfInput)
                    {
                        self.push_refusal(
                            self.current().span,
                            "expected `.` between initializer expressions (§6.3)",
                            self.dialect.bracket_rule("syntax.class-header"),
                        );
                    }
                    if self.position == before {
                        // `parse_expression` can return a recovery node without
                        // consuming a token (a stray `^ ; + = ]` etc). Force
                        // progress and drop the bogus node.
                        let token = self.bump();
                        self.push_refusal(
                            token.span,
                            &format!(
                                "expected an init expression or `{}`",
                                self.dialect.brackets().body.close_text
                            ),
                            self.dialect.bracket_rule("syntax.class-header"),
                        );
                    } else {
                        initializer_expressions.push(Statement::of_expression(expression));
                    }
                }
            }
        }
        let end = self.current().span;
        (
            slots,
            slot_delimiters,
            initializer_expressions,
            start.merge(end),
        )
    }

    /// **G2** — `sideDecl` body (`NewspeakGrammar.ns:199`):
    /// `( classDecl | lazySlotDecl | methodDecl )*`. Returns the members in
    /// source order. A `| .. |` slot section, a bare initializer expression or a
    /// class comment here is malformed (those belong to G1).
    #[inline(never)]
    fn parse_side_body(&mut self) -> Vec<Member> {
        let mut members = Vec::new();
        let close = self.dialect.brackets().body.close;
        loop {
            if self.at_kind(close) || self.at_kind(TokenKind::EndOfInput) {
                break;
            }
            let before = self.position;
            match self.peek() {
                // `sideDecl → lparen (nestedClassDecl | lazySlotDecl |
                // methodDecl)* rparen` has no separator.
                TokenKind::Dot => {
                    let dot = self.bump();
                    self.push_refusal(
                        dot.span,
                        "no `.` stands between a class's members (§6.3)",
                        self.dialect.bracket_rule("syntax.instance-side"),
                    );
                }
                // A `| parameter ... = (...)` binary-operator method named `|`
                // is valid here; only a genuine `|...|` slot section is not.
                TokenKind::Bar | TokenKind::DoubleBar if !self.looks_like_method() => {
                    let token = self.bump();
                    self.push_refusal(
                        token.span,
                        "a `|...|` slot section is not allowed in the class body \
                         (grammar line 199); it belongs in the class header",
                        self.dialect.bracket_rule("syntax.instance-side"),
                    );
                }
                _ if self.at_nested_class() => {
                    // Recursion-depth guard for nested classes
                    // (`class C = () ( class C = () ( … `). Without it deeply
                    // nested classes recurse until an uncatchable stack
                    // overflow. On exceeding the limit: one diagnostic, skip to
                    // the nearest structural token, and stop the nested-class
                    // loop for this body.
                    if !self.enter() {
                        self.leave();
                        let token = self.current();
                        self.push_refusal(
                            token.span,
                            "class nesting too deep",
                            super::types::NESTING_LIMIT,
                        );
                        self.skip_to_structural();
                        break;
                    }
                    members.push(Member::Class(self.parse_class_declaration()));
                    self.leave();
                }
                // `sideDecl`'s alternatives in their PEG order: a nested class
                // above, then a lazy slot, then a method. Each is tried in
                // full before the next, so `private lazy = ( ^1 )`, which is
                // no lazy slot, is a method named `lazy`.
                _ if self.at_lazy_slot() => {
                    members.extend(self.parse_lazy_slot_declaration().map(Member::LazySlot));
                }
                // `lazySlot /{L} method`: past a lazy slot's modifiers and
                // name the lazy slot throws where it goes no further, so the
                // method is taken only where it derives in full, and the
                // lazy slot's refusal stands otherwise, whatever the method
                // threw: `lazy where { )` is refused under
                // `syntax.lazy-slot`, not under the where clause its
                // method reading throws in.
                _ if self.at_lazy_slot_prefix() => {
                    let checkpoint = self.checkpoint();
                    let method = self.parse_method_declaration();
                    if self.first_derivation_failure_since(checkpoint).is_none() {
                        members.extend(method.map(Member::Method));
                    } else {
                        self.restore(checkpoint);
                        members.extend(self.parse_lazy_slot_declaration().map(Member::LazySlot));
                    }
                }
                _ if self.looks_like_method() => {
                    members.extend(self.parse_method_declaration().map(Member::Method));
                }
                _ => {
                    let token = self.current();
                    self.push_refusal(
                        token.span,
                        "expected a method, nested class, or lazy slot declaration",
                        self.dialect.bracket_rule("syntax.instance-side"),
                    );
                    // One error for the whole run, up to the next member.
                    if !self.skip_balanced(&[]) && !self.at_kind(close) {
                        self.bump(); // a stray closer of another kind
                    }
                }
            }
            if self.position == before {
                // Forward-progress guard: nothing above consumed a token.
                let token = self.bump();
                self.push_refusal(
                    token.span,
                    "unexpected token in class body",
                    self.dialect.bracket_rule("syntax.instance-side"),
                );
            }
        }
        members
    }

    /// The members of an instance side R placed, ending at `end`, in the
    /// editor's mode, its opener consumed and its closer expected: its
    /// content is read with its closer as the end of input and each placed
    /// member with the end of its reach as the end of input. The side's
    /// closer is left to `finish_class_sides`. A frame of its own, as
    /// `parse_side_body`'s is.
    #[inline(never)]
    fn parse_placed_side_body(&mut self, end: usize) -> Vec<Member> {
        self.push_bound(end);
        let rule = self.dialect.bracket_rule("syntax.instance-side");
        let mut members = Vec::new();
        while !self.at_kind(TokenKind::EndOfInput) {
            let Some(member_end) = self.placed_member_end() else {
                self.skip_to_placed_member(rule, INSTANCE_SIDE_JUNK);
                continue;
            };
            self.push_bound(member_end);
            match self.peek() {
                _ if self.at_nested_class() => {
                    // The depth guard of `parse_side_body`.
                    if self.enter() {
                        members.push(Member::Class(self.parse_class_declaration()));
                    } else {
                        let token = self.current();
                        self.push_refusal(
                            token.span,
                            "class nesting too deep",
                            super::types::NESTING_LIMIT,
                        );
                        while !self.at_kind(TokenKind::EndOfInput) {
                            self.bump();
                        }
                    }
                    self.leave();
                }
                _ if self.at_lazy_slot() => {
                    members.extend(self.parse_lazy_slot_declaration().map(Member::LazySlot));
                }
                // `lazySlot /{L} method`, as `parse_side_body` decides it.
                _ if self.at_lazy_slot_prefix() => {
                    let checkpoint = self.checkpoint();
                    let method = self.parse_method_declaration();
                    if self.first_derivation_failure_since(checkpoint).is_none() {
                        members.extend(method.map(Member::Method));
                    } else {
                        self.restore(checkpoint);
                        members.extend(self.parse_lazy_slot_declaration().map(Member::LazySlot));
                    }
                }
                _ if self.looks_like_method() => {
                    members.extend(self.parse_method_declaration().map(Member::Method));
                }
                _ => {}
            }
            self.skip_to_bound(rule, INSTANCE_SIDE_JUNK);
            self.pop_bound();
        }
        self.pop_bound();
        members
    }

    /// In the editor's mode, a class side's closer after its body, taken
    /// or repaired. A frame of its own, so that `parse_class_side`'s does
    /// not grow for it.
    #[inline(never)]
    fn close_editor_class_side(&mut self) -> Option<Token> {
        let close = self.dialect.brackets().body.close;
        let token = self.repair_closer(
            close,
            self.dialect.bracket_rule("syntax.class-side"),
            &|found| format!("expected {close:?}, found {found}"),
            &[],
            false,
        );
        self.closed();
        token
    }

    /// The body of a class side R placed, ending at `end`, in the editor's
    /// mode, its opener consumed and its closer expected, as
    /// `parse_placed_side_body` reads an instance side: a class side holds
    /// methods only.
    #[inline(never)]
    fn parse_placed_class_side_body(&mut self, end: usize) -> ClassBody {
        let start = self.current().span;
        self.push_bound(end);
        let rule = self.dialect.bracket_rule("syntax.class-side");
        let mut members = Vec::new();
        while !self.at_kind(TokenKind::EndOfInput) {
            let Some(member_end) = self.placed_member_end() else {
                self.skip_to_placed_member(rule, CLASS_SIDE_JUNK);
                continue;
            };
            self.push_bound(member_end);
            if self.looks_like_method() {
                members.extend(self.parse_method_declaration().map(Member::Method));
            }
            self.skip_to_bound(rule, CLASS_SIDE_JUNK);
            self.pop_bound();
        }
        self.pop_bound();
        let end = self.end_of_group();
        ClassBody {
            header_slots: Vec::new(),
            initializer_expressions: Vec::new(),
            members,
            delimiters: None,
            members_delimiters: None,
            slot_delimiters: None,
            comments: Vec::new(),
            span: start.merge(end),
        }
    }

    /// In a placed side, the tokens at its level that begin no placed
    /// member, skipped with one diagnostic up to the next placed member or
    /// the side's end.
    fn skip_to_placed_member(&mut self, rule: &'static str, message: &str) {
        let token = self.current();
        self.push_refusal(token.span, message, rule);
        loop {
            self.pass_skipped_token(rule);
            if self.at_kind(TokenKind::EndOfInput) || self.placed_member_end().is_some() {
                break;
            }
        }
    }

    /// Passes one token of a run skipped with one diagnostic. A zero-width
    /// closer R wrote there closes a group the run opened, which the run's
    /// diagnostic already reports: it is passed as a skipped closer, so
    /// that R's diagnostic for it is dropped (`repaired_read`), and a run
    /// whose groups R closed at the end of input -- a region's read, whose
    /// end is no end of the text -- shows one error, not one per group.
    fn pass_skipped_token(&mut self, rule: &'static str) {
        let token = self.current();
        if super::is_group_closer(token.kind) && token.span.start == token.span.end {
            self.skip_stray_closer(rule);
        } else {
            self.bump();
        }
    }

    /// What a placed member's parse left before the end of its reach,
    /// skipped with one diagnostic.
    ///
    /// A zero-width closer R wrote for a group that ended before it -- a
    /// body that its own closer ended early (`Parser::push_group_bound`)
    /// -- is passed without a word first.
    fn skip_to_bound(&mut self, rule: &'static str, message: &str) {
        while super::is_group_closer(self.peek())
            && self.current().span.start == self.current().span.end
        {
            self.skip_stray_closer(rule);
        }
        if self.at_kind(TokenKind::EndOfInput) {
            return;
        }
        let token = self.current();
        self.push_refusal(token.span, message, rule);
        while !self.at_kind(TokenKind::EndOfInput) {
            self.pass_skipped_token(rule);
        }
    }

    /// **G3** — `classSideDecl` body (`NewspeakGrammar.ns:200`):
    /// `methodDecl*`. Methods only; the header's slots and initializer
    /// expressions stay empty.
    #[inline(never)]
    fn parse_class_side_body(&mut self) -> ClassBody {
        let start = self.current().span;
        let mut members = Vec::new();
        let close = self.dialect.brackets().body.close;
        loop {
            if self.at_kind(close) || self.at_kind(TokenKind::EndOfInput) {
                break;
            }
            let before = self.position;
            match self.peek() {
                TokenKind::Dot => {
                    let dot = self.bump();
                    self.push_refusal(
                        dot.span,
                        "no `.` stands between a class side's methods (§6.3)",
                        self.dialect.bracket_rule("syntax.class-side"),
                    );
                }
                _ if self.looks_like_method() => {
                    members.extend(self.parse_method_declaration().map(Member::Method));
                }
                _ => {
                    let token = self.current();
                    self.push_refusal(
                        token.span,
                        "expected a method declaration",
                        self.dialect.bracket_rule("syntax.class-side"),
                    );
                    // One error for the whole run, up to the next method.
                    if !self.skip_balanced(&[]) && !self.at_kind(close) {
                        self.bump(); // a stray closer of another kind
                    }
                }
            }
            if self.position == before {
                let token = self.bump();
                self.push_refusal(
                    token.span,
                    "unexpected token on the class side",
                    self.dialect.bracket_rule("syntax.class-side"),
                );
            }
        }
        let end = self.end_of_group();
        ClassBody {
            header_slots: Vec::new(),
            initializer_expressions: Vec::new(),
            members,
            delimiters: None,
            members_delimiters: None,
            slot_delimiters: None,
            comments: Vec::new(),
            span: start.merge(end),
        }
    }

    /// The members of a side of `place` that are the whole input, read by
    /// the side's member loop as `parse` reads a side's members. The loop
    /// ends at a closer of the side's bracket, which ends a side in a
    /// module; standing alone, the members have no closer, so one is
    /// refused as a closer of no open group, under the side's rule.
    pub(crate) fn parse_side_members(&mut self, place: SidePlace) -> Vec<Member> {
        let (members, rule) = match place {
            SidePlace::Instance => (
                self.parse_side_body(),
                self.dialect.bracket_rule("syntax.instance-side"),
            ),
            SidePlace::Class => (
                self.parse_class_side_body().members,
                self.dialect.bracket_rule("syntax.class-side"),
            ),
        };
        if !self.at_kind(TokenKind::EndOfInput) {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!("unexpected `{}`: it closes no open group", self.text(token)),
                rule,
            );
        }
        members
    }

    /// The members of a side of `place` that are the whole input, in the
    /// editor's mode over R's tokens and placements, R started in the side
    /// (`repair::RepairStart::Side`): read as the members of a side R
    /// placed, up to the end of input.
    pub(crate) fn parse_placed_side_members(&mut self, place: SidePlace) -> Vec<Member> {
        let end = self.tokens.len() - 1;
        match place {
            SidePlace::Instance => self.parse_placed_side_body(end),
            SidePlace::Class => self.parse_placed_class_side_body(end).members,
        }
    }

    /// Where a class's `( … )` group ends: its `)` (`}` in NewspeakNext),
    /// or, when recovery found none, the last token it consumed.
    fn end_of_group(&self) -> crate::span::Span {
        if self.at_kind(self.dialect.brackets().body.close) {
            self.current().span
        } else {
            self.previous_span()
        }
    }

    /// A nested class is `accessModifier? 'class' classId ...` — the token
    /// after `class` must be the class name, any name (`class public = ...`
    /// declares a class named `public`). `public class = (...)` (a method
    /// literally named `class`, common in the mirror libraries) has `=`
    /// there, so it is NOT a nested class. Once `class` and a name are seen
    /// neither of the other two alternatives can match, so the parser commits
    /// to the class and reports its errors rather than retrying.
    fn at_nested_class(&self) -> bool {
        let class_position = if matches!(
            self.peek(),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        ) {
            self.position + 1
        } else {
            self.position
        };
        let kind_at = |position: usize| self.tokens.get(position).map(|token| token.kind);
        kind_at(class_position) == Some(TokenKind::Class)
            && kind_at(class_position + 1).is_some_and(super::is_name)
    }

    /// Whether a return statement begins here: Newspeak3's `^`,
    /// NewspeakNext's word `return` (`r[syntax.next.return]`).
    pub(super) fn at_return(&self) -> bool {
        match self.dialect {
            Dialect::Newspeak3 => self.at_kind(TokenKind::Caret),
            Dialect::NewspeakNext => {
                self.at_kind(TokenKind::Identifier) && self.text(self.current()) == "return"
            }
        }
    }

    /// Consumes the word `method` that begins a NewspeakNext method after
    /// its access modifier (`r[syntax.next.method]`), and answers whether
    /// it stood there; in Newspeak3, which writes no such word, it
    /// consumes nothing and answers `true`.
    fn eat_method_word(&mut self) -> bool {
        if self.dialect != Dialect::NewspeakNext {
            return true;
        }
        let word = self.at_kind(TokenKind::Identifier) && self.text(self.current()) == "method";
        if word {
            self.bump();
        }
        word
    }

    fn at_lazy_word(&self, position: usize) -> bool {
        self.tokens
            .get(position)
            .is_some_and(|token| token.kind == TokenKind::Identifier && self.text(*token) == "lazy")
    }

    /// §6.3.3's `lazySlotDecl`, a PEG:
    ///
    /// ```text
    /// ((lazyModifier [accessModifier]) | (accessModifier lazyModifier))
    ///     slotDecl (equalSign | "::=") expression dot
    /// ```
    ///
    /// `lazy` lexes as an `Identifier`; it is the modifier only here. Whether
    /// the whole production matches decides it, not its first tokens: `lazy =
    /// ( ^1 )` and `private lazy = ( ^1 )` are no lazy slot but methods named
    /// `lazy`, and `lazy lazy = 1.` is a lazy slot named `lazy`. The optional
    /// access modifier is taken whenever it stands there and never retried
    /// as the name, so `lazy public = 1.` matches nothing. It states §6.3.3
    /// as a production, deciding by derivation alone as the other choice
    /// points do (`Parser::first_derivation_failure_since`). Where it fails
    /// past the modifiers and a name (`at_lazy_slot_prefix`), the side body
    /// tries the member as a method in full and keeps it only where it
    /// derives, reading it as a lazy slot otherwise, so that the lazy
    /// slot's refusal stands, as the labeled choice `lazySlot /{L} method`
    /// decides.
    fn at_lazy_slot(&mut self) -> bool {
        let checkpoint = self.begin_lookahead();
        let matched = self.lazy_slot_modifiers().is_some()
            && self.at_name()
            && {
                self.bump(); // the name
                let _ = self.take_type();
                self.eat(TokenKind::Equals) || self.eat(TokenKind::ColonColonEquals)
            }
            && {
                let before = self.checkpoint();
                let _ = self.parse_expression();
                self.first_derivation_failure_since(before).is_none()
            }
            && self.at_kind(TokenKind::Dot);
        self.end_lookahead(checkpoint);
        matched
    }

    /// Whether the cursor sits at a lazy slot's modifiers and a name, past
    /// which a lazy slot that goes no further throws its label. It decides
    /// that the side body tries such a member as a method in full and,
    /// where the method does not derive, reports the lazy slot's refusal;
    /// and it is one of the starts `at_member_start` asks for at every
    /// member-start check -- a side's end read speculatively, each check
    /// recovery makes while its work budget lasts -- and one of the two
    /// recovery still finds once the budget is spent.
    fn at_lazy_slot_prefix(&mut self) -> bool {
        let checkpoint = self.begin_lookahead();
        let matched = self.lazy_slot_modifiers().is_some() && self.at_name();
        self.end_lookahead(checkpoint);
        matched
    }

    /// Consumes `lazy [accessModifier]` or `accessModifier lazy` and answers
    /// the access modifier and whether it came first; `None` means neither
    /// is there.
    fn lazy_slot_modifiers(&mut self) -> Option<(Option<AccessModifier>, bool)> {
        if self.at_lazy_word(self.position) {
            self.bump(); // `lazy`
            return Some((self.parse_access_modifier(), false));
        }
        if matches!(
            self.peek(),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        ) && self.at_lazy_word(self.position + 1)
        {
            let access = self.parse_access_modifier();
            self.bump(); // `lazy`
            return Some((access, true));
        }
        None
    }

    /// Parse a lazy slot declaration (§6.3.3), in either order of `lazy` and
    /// the access modifier. The caller has checked that the declaration
    /// starts as one (`at_lazy_slot_prefix`). `None` when its name is
    /// missing: the slot is left out, after its initializer is parsed.
    fn parse_lazy_slot_declaration(&mut self) -> Option<SlotDeclaration> {
        let start = self.current().span;
        let (access, access_before_lazy) = self.lazy_slot_modifiers().unwrap_or((None, false));
        let name = self.declared_identifier("name a slot or a temporary", "syntax.lazy-slot");
        let type_annotation = self.take_type();
        let mutability = if self.eat(TokenKind::ColonColonEquals) {
            SlotMutability::MutableInitialized
        } else {
            self.expect(TokenKind::Equals, "syntax.lazy-slot");
            SlotMutability::Immutable
        };
        let initializer =
            Some(self.with_expression_rule("syntax.lazy-slot", |parser| parser.parse_expression()));
        // Without its `.` the slot ends at its own last token.
        let end = if self.at_kind(TokenKind::Dot) {
            self.current().span
        } else {
            self.previous_span()
        };
        if !self.eat(TokenKind::Dot) {
            self.push_refusal(
                self.current().span,
                "expected `.` after a lazy slot's initializer (§6.3.3)",
                "syntax.lazy-slot",
            );
        }
        name.map(|name| SlotDeclaration {
            access,
            name,
            type_annotation,
            mutability,
            initializer,
            lazy: true,
            access_before_lazy,
            simultaneous: false,
            comments: Vec::new(),
            span: start.merge(end),
        })
    }

    /// Whether a member of a class side starts at the cursor -- a nested
    /// class, a lazy slot or a method, an access modifier before it
    /// included. A recovery skip stops here, so the member after an error is
    /// read as one rather than swallowed.
    ///
    /// In the editor's mode no member starts inside what a production
    /// reads: R placed every member, and the next one's first token reads
    /// as the end of input.
    pub(super) fn at_member_start(&mut self) -> bool {
        if self.reads_without_relook() {
            return false;
        }
        self.at_nested_class() || self.at_lazy_slot_prefix() || self.at_derived_method_head()
    }

    /// Skips what is left of a construct after an error, each bracketed
    /// group whole, so a recovery never stops at a bracket inside a group nor
    /// takes a bracket that closes an enclosing one. Stops -- consuming
    /// nothing more -- at a token of `stops` outside every group, at a
    /// closing bracket no skipped group opened, at a member start
    /// (`recovery_at_member_start`), or at the end of input. Answers whether
    /// it skipped anything.
    pub(super) fn skip_balanced(&mut self, stops: &[TokenKind]) -> bool {
        let start = self.position;
        let mut expected_closers: Vec<TokenKind> = Vec::new();
        let without_relook = self.reads_without_relook();
        loop {
            let kind = self.peek();
            if kind == TokenKind::EndOfInput || (!without_relook && self.recovery_at_member_start())
            {
                break;
            }
            match kind {
                TokenKind::LeftParenthesis => expected_closers.push(TokenKind::RightParenthesis),
                TokenKind::LeftBracket => expected_closers.push(TokenKind::RightBracket),
                TokenKind::LeftBrace => expected_closers.push(TokenKind::RightBrace),
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                    match expected_closers
                        .iter()
                        .rposition(|expected| *expected == kind)
                    {
                        Some(index) => expected_closers.truncate(index),
                        None => break,
                    }
                }
                _ if expected_closers.is_empty() && stops.contains(&kind) => break,
                _ => {}
            }
            self.bump();
        }
        self.position != start
    }

    /// Whether the cursor is at what ends a code body: its `)` or `]`, or
    /// the end of input, in Newspeak3, where a method's body closes with
    /// `)` and a block's with `]`; its `}`, a `)` or the end of input in
    /// NewspeakNext, where both close with `}`. Every closer but the
    /// tuple's ends a body, since no statement begins at it and the
    /// statements' loop could not get past it; a stray tuple's closer is
    /// skipped instead (`skip_rest_of_statement`).
    ///
    /// In the editor's mode, the end of input -- a bound among them -- or a
    /// closer an open group inside the innermost bound expects.
    pub(super) fn at_body_close(&self) -> bool {
        if self.in_editor_mode() {
            return self.at_kind(TokenKind::EndOfInput)
                || (super::is_group_closer(self.peek()) && self.closer_expected(self.peek()));
        }
        match self.dialect {
            Dialect::Newspeak3 => matches!(
                self.peek(),
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::EndOfInput
            ),
            Dialect::NewspeakNext => matches!(
                self.peek(),
                TokenKind::RightBrace | TokenKind::RightParenthesis | TokenKind::EndOfInput
            ),
        }
    }

    /// Whether a member of a side is read as a method: `method ←
    /// [accessModifier] messagePattern "=" "(" codeBody ")"^syntax.method`
    /// is the member where its pattern throws a label of its own, or
    /// derives with `= (` after it; where the pattern or the `= (` fails
    /// without a label, it is none, and the side's closer is met
    /// (`r[syntax.method]`). A bare `= (` starts no method: without a
    /// pattern there is none.
    fn looks_like_method(&mut self) -> bool {
        self.method_head(true)
    }

    /// Whether a method's head derives at the cursor, its pattern and `=
    /// (` clean: the member start a recovery stops at
    /// (`Parser::at_member_start`), which a pattern that throws is not, so
    /// that a broken statement is not cut where no member stands.
    fn at_derived_method_head(&mut self) -> bool {
        self.method_head(false)
    }

    /// [`Parser::looks_like_method`] where `throwing_counts`, otherwise
    /// [`Parser::at_derived_method_head`]. In NewspeakNext the word
    /// `method` after the optional access modifier commits the member
    /// (`r[syntax.next.method]`): without it no method begins, and with
    /// it a method does, whatever its pattern does, but for a recovery's
    /// member start, which asks the pattern and the `{` to derive too.
    fn method_head(&mut self, throwing_counts: bool) -> bool {
        let checkpoint = self.begin_lookahead();
        self.parse_access_modifier();
        if self.dialect == Dialect::NewspeakNext {
            let word = self.eat_method_word();
            if !word || throwing_counts {
                self.end_lookahead(checkpoint);
                return word;
            }
        }
        let (pattern, _) = self.parse_message_pattern();
        let is_method = match self.first_failure_throws(checkpoint) {
            Some(throws) => throwing_counts && throws,
            None => {
                let brackets = self.dialect.brackets();
                pattern.is_some()
                    && if brackets.equals_before_body {
                        self.at_kind(TokenKind::Equals)
                            && self.tokens.get(self.position + 1).map(|token| token.kind)
                                == Some(brackets.body.open)
                    } else {
                        self.at_kind(brackets.body.open)
                    }
            }
        };
        self.end_lookahead(checkpoint);
        is_method
    }
}

/// The groups a statement's tokens opened and left open before a member,
/// innermost last, matched as a recovery skip matches them: a closer closes
/// the innermost open group of its kind and every group inside it, and one
/// that closes no group is passed over.
#[derive(Default)]
struct OpenGroups {
    /// How many groups are open.
    depth: usize,
    /// For each closer (`closer_slot`), the depths at which the open groups
    /// it closes were opened, innermost last.
    opened_at: [Vec<usize>; 3],
}

impl OpenGroups {
    /// The groups after one more token of the statement.
    fn take(&mut self, kind: TokenKind) {
        if let Some(closer) = closer_of(kind) {
            self.opened_at[closer_slot(closer)].push(self.depth);
            self.depth += 1;
        } else if is_closer(kind)
            && let Some(&group) = self.opened_at[closer_slot(kind)].last()
        {
            self.depth = group;
            for depths in &mut self.opened_at {
                while depths.last().is_some_and(|depth| *depth >= group) {
                    depths.pop();
                }
            }
        }
    }

    /// The depth of the innermost group `closer` closes among the
    /// outermost `below` open ones.
    fn innermost_below(&self, closer: TokenKind, below: usize) -> Option<usize> {
        let depths = &self.opened_at[closer_slot(closer)];
        let count = depths.partition_point(|depth| *depth < below);
        count.checked_sub(1).map(|index| depths[index])
    }
}

/// What a placed instance side says of a token that begins no member.
const INSTANCE_SIDE_JUNK: &str = "expected a method, nested class, or lazy slot declaration";

/// What a placed class side says of a token that begins no method.
const CLASS_SIDE_JUNK: &str = "expected a method declaration";

/// The rule a parenthesized superclass receiver's missing expression,
/// `)` or name is refused under.
const PARENTHESIZED_RECEIVER: &str = "syntax.next.inheritance-clause.parenthesized";

/// The span of the name a superclass clause's receiver sends.
fn receiver_name_span(receiver: &SuperclassReceiver) -> crate::span::Span {
    match receiver {
        SuperclassReceiver::Name { name, .. } | SuperclassReceiver::Parenthesized { name, .. } => {
            name.span
        }
    }
}

/// `inside_block_or_tuple`'s question, from the token at `from` on, the
/// tokens from `stop` on read as the end of input: whether a `]` or a `}`
/// closes one of the groups `opened` before `from`, a `)` that closes one
/// passed over, since parentheses group an expression in either dialect.
/// A free closer is the owner's -- a method body's or a class side's,
/// `owner_closer`, `)` in Newspeak3 and `}` in NewspeakNext -- and leaves
/// the member one. Answers how many free closers it looked at, too.
fn closes_an_opened_block_or_tuple(
    opened: &OpenGroups,
    free_closers: &FreeClosers,
    mut from: usize,
    stop: u32,
    owner_closer: TokenKind,
) -> (bool, usize) {
    let mut open_below = opened.depth;
    let mut steps = 0;
    loop {
        steps += 1;
        let Some((kind, start, closer)) = free_closers.free_closer_of(from) else {
            return (false, steps);
        };
        if start >= stop {
            return (false, steps);
        }
        match opened.innermost_below(kind, open_below) {
            None => return (kind != owner_closer, steps),
            Some(_) if kind != TokenKind::RightParenthesis => return (true, steps),
            Some(group) => {
                open_below = group;
                from = closer + 1;
            }
        }
    }
}

/// For each token, the first closer at or after it that closes no group
/// opened at or after it -- its free closer, which closes a group opened
/// before the token, or none. Groups are matched as `OpenGroups` matches
/// them. Built once, it answers for every member the walk past whatever
/// stands between the member and the closer that decides it.
pub(super) struct FreeClosers {
    /// Each token's start. A query names its token by offset: splitting a
    /// negative number, a run of `>` or a `||` inserts tokens after the
    /// table is built, but never a bracket.
    starts: Vec<u32>,
    kinds: Vec<TokenKind>,
    /// For each token, the index of its free closer, the token count when
    /// it has none; one more entry, past the last token.
    free_closer: Vec<usize>,
}

impl FreeClosers {
    fn new(tokens: &[Token]) -> FreeClosers {
        let count = tokens.len();
        let mut free_closer = vec![count; count + 1];
        for index in (0..count).rev() {
            let kind = tokens[index].kind;
            free_closer[index] = if is_closer(kind) {
                index
            } else if let Some(closer) = closer_of(kind) {
                // The group this token opens ends at the first closer free
                // of everything opened inside it. Its own kind closes the
                // group, and the token's free closer is the one after it;
                // another kind closes nothing opened from here on.
                let end = free_closer[index + 1];
                if end < count && tokens[end].kind == closer {
                    free_closer[end + 1]
                } else {
                    end
                }
            } else {
                free_closer[index + 1]
            };
        }
        FreeClosers {
            starts: tokens.iter().map(|token| token.span.start).collect(),
            kinds: tokens.iter().map(|token| token.kind).collect(),
            free_closer,
        }
    }

    /// The index of the first token that starts at or after `offset`.
    fn first_at(&self, offset: u32) -> usize {
        self.starts.partition_point(|start| *start < offset)
    }

    /// The free closer of the token at `index`: its kind, its start and its
    /// index.
    fn free_closer_of(&self, index: usize) -> Option<(TokenKind, u32, usize)> {
        let closer = *self.free_closer.get(index)?;
        (closer < self.kinds.len()).then(|| (self.kinds[closer], self.starts[closer], closer))
    }
}

/// Whether `kind` closes a group.
fn is_closer(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
    )
}

/// Where `OpenGroups` keeps the groups `closer` closes.
fn closer_slot(closer: TokenKind) -> usize {
    match closer {
        TokenKind::RightParenthesis => 0,
        TokenKind::RightBracket => 1,
        _ => 2,
    }
}

/// The bracket that closes a group `kind` opens, if it opens one.
fn closer_of(kind: TokenKind) -> Option<TokenKind> {
    match kind {
        TokenKind::LeftParenthesis => Some(TokenKind::RightParenthesis),
        TokenKind::LeftBracket => Some(TokenKind::RightBracket),
        TokenKind::LeftBrace => Some(TokenKind::RightBrace),
        _ => None,
    }
}

/// The class declaration of `head` and `inheritance` with its sides, up
/// to `end`. Built in a frame of its own, after the sides are read: a
/// declaration is large, and every level of nested classes recurses
/// through `Parser::parse_class_declaration_body`, whose frame the depth
/// guard's stack pays for once a level (`MAX_DEPTH`).
#[inline(never)]
#[allow(
    clippy::boxed_local,
    reason = "the box comes from the recursion's frame, which holds only its pointer"
)]
fn class_declaration(
    head: Box<ClassHead>,
    inheritance: Box<ClassInheritance>,
    instance_side: ClassBody,
    class_side: Option<ClassBody>,
    end: crate::span::Span,
) -> Box<ClassDeclaration> {
    let ClassInheritance {
        factory,
        factory_types,
        superclass,
        mixin_applications,
        ..
    } = *inheritance;
    Box::new(ClassDeclaration {
        access: head.access,
        name: head.name,
        type_parameters: head.type_parameters,
        factory,
        factory_return_type: factory_types.return_type,
        factory_where_clause: factory_types.where_clause,
        superclass,
        mixin_applications,
        instance_side,
        class_side,
        comments: Vec::new(),
        span: head.start.merge(end),
    })
}

/// A class header's group as `Parser::parse_class_header` read it: its
/// opening bracket, its slots, its initializer expressions, its span and
/// where it ends.
struct ClassHeaderGroup {
    open: Option<Token>,
    slots: Vec<SlotDeclaration>,
    slot_delimiters: Option<Delimiters>,
    initializer_expressions: Vec<Statement>,
    span: crate::span::Span,
    end: crate::span::Span,
}

#[cfg(test)]
impl<'a> Parser<'a> {
    pub(crate) fn parse_method_declaration_for_test(&mut self) -> Option<MethodDeclaration> {
        self.parse_method_declaration()
    }

    pub(crate) fn parse_slot_declarations_for_test(&mut self) -> Vec<SlotDeclaration> {
        self.parse_slot_declarations().0
    }

    pub(crate) fn parse_module_for_test(&mut self) -> Module {
        self.parse_module()
    }

    pub(crate) fn diagnostics_is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub(crate) fn debug_diagnostics(&self) -> String {
        format!("{:?}", self.diagnostics)
    }
}

#[cfg(test)]
mod slot_tests {
    use super::*;
    use crate::parser::Parser;

    fn slots(source: &str) -> Vec<SlotDeclaration> {
        let tokens = crate::lex(source).unwrap();
        let mut parser = Parser::new(source, tokens);
        let slots = parser.parse_slot_declarations_for_test();
        assert!(
            parser.diagnostics_is_empty(),
            "{:?}",
            parser.debug_diagnostics()
        );
        slots
    }

    // spec: syntax.slot-definition
    #[test]
    fn immutable_and_mutable_slots() {
        let slots = slots("| private List = platform collections List. count ::= 0. name. |");
        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].access, Some(AccessModifier::Private));
        assert_eq!(slots[0].mutability, SlotMutability::Immutable);
        assert_eq!(slots[1].mutability, SlotMutability::MutableInitialized);
        assert_eq!(slots[2].mutability, SlotMutability::MutableBare);
    }

    // spec: syntax.slot-section
    #[test]
    fn empty_section() {
        assert!(slots("| |").is_empty());
    }

    // spec: syntax.slot-section
    #[test]
    fn simultaneous_section() {
        let slots = slots("|| a = 1. b = 2. ||");
        assert_eq!(slots.len(), 2);
    }

    // --- Slot type annotations, and `class` as a name ---

    // spec: syntax.type-annotation
    #[test]
    fn slot_type_annotation() {
        let slots = slots("| public foo <Bar> = 1. x <Baz[Y]> ::= 2. n <Q>. |");
        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].name.name, "foo");
        assert_eq!(slots[0].mutability, SlotMutability::Immutable);
        assert_eq!(slots[1].mutability, SlotMutability::MutableInitialized);
        assert_eq!(slots[2].mutability, SlotMutability::MutableBare);
    }

    // spec: syntax.unreserved-word
    #[test]
    fn slot_named_class() {
        // `| class |` locals appear in the mirror libraries.
        let slots = slots("| class |");
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].name.name, "class");
    }
}

#[cfg(test)]
mod class_tests {
    use super::*;
    use crate::comment::CommentKind;
    use crate::span::Span;
    use indoc::indoc;

    fn module(source: &str) -> Module {
        match crate::parse(source) {
            Ok(module) => module,
            Err(diagnostics) => panic!("parse errors: {diagnostics:#?}"),
        }
    }

    /// The name of a unary method's selector.
    fn method_selector(method: &MethodDeclaration) -> &str {
        match &method.pattern {
            MessagePattern::Unary { selector, .. } => selector.name.as_str(),
            other => panic!("expected a unary method, found {other:?}"),
        }
    }

    #[test]
    fn members_keep_their_source_order_across_kinds() {
        let module = module(indoc! {"
            class Outer = (
            ) (
                public b = ( ^2 )
                class Inner = () ()
                lazy cache = 3.
                public a = ( ^1 )
            )
        "});
        let kinds: Vec<&str> = module
            .root_class
            .instance_side
            .members
            .iter()
            .map(|member| match member {
                Member::Method(_) => "method",
                Member::Class(_) => "class",
                Member::LazySlot(_) => "lazy",
            })
            .collect();
        assert_eq!(kinds, ["method", "class", "lazy", "method"]);
        let methods: Vec<&str> = module
            .root_class
            .instance_side
            .methods()
            .map(method_selector)
            .collect();
        assert_eq!(methods, ["b", "a"]);
    }

    #[test]
    fn slots_answers_header_slots_then_lazy_slots() {
        let module = module(indoc! {"
            class Outer = (
                |
                  first = 1.
                |
            ) (
                lazy second = 2.
                public m = ( ^first )
                lazy third = 3.
            )
        "});
        let names: Vec<&str> = module
            .root_class
            .instance_side
            .slots()
            .map(|slot| slot.name.name.as_str())
            .collect();
        assert_eq!(names, ["first", "second", "third"]);
    }

    #[test]
    fn a_statement_spans_its_caret() {
        let source = indoc! {"
            class Outer = () (
                public m = ( ^3 )
            )
        "};
        let module = module(source);
        let method = module.root_class.instance_side.methods().next().expect("m");
        let statement = &method.body.statements[0];
        assert!(matches!(statement.kind, StatementKind::Return(_)));
        assert_eq!(statement.span.text(source), "^3");
    }

    /// An expression statement spans its expression, a leading `(`
    /// included, and not the period after it.
    #[test]
    fn an_expression_statement_spans_its_expression_without_the_period() {
        let source = indoc! {"
            class Outer = () (
                public m = ( (3 + 4) printString. ^nil )
            )
        "};
        let module = module(source);
        let method = module.root_class.instance_side.methods().next().expect("m");
        let statement = &method.body.statements[0];
        assert!(matches!(statement.kind, StatementKind::Expression(_)));
        assert_eq!(statement.span.text(source), "(3 + 4) printString");
    }

    /// The editor folds from an opening token to its closing one, so the
    /// AST records both for every construct that folds.
    #[test]
    fn every_folding_construct_records_its_brackets() {
        let source = indoc! {"
            class Module = (
                | first second |
            ) (
                run = (
                    | temporary |
                    ^[:each | each]
                )
            ) : (
                make = ( ^self new )
            )
        "};
        let module = module(source);
        let text_of = |delimiters: Option<Delimiters>| {
            let delimiters = delimiters.expect("the brackets are recorded");
            let close = delimiters.close.expect("the closing token is there");
            Span::new(delimiters.open.start, close.end)
                .text(source)
                .to_string()
        };
        let root = &module.root_class;
        let instance = text_of(root.instance_side.delimiters);
        assert!(
            instance.starts_with("(\n    | first second |\n) ("),
            "{instance}"
        );
        assert!(
            instance.ends_with("^[:each | each]\n    )\n)"),
            "{instance}"
        );
        assert_eq!(
            text_of(root.instance_side.slot_delimiters),
            "| first second |"
        );
        let class_side = root.class_side.as_ref().expect("a class side");
        assert_eq!(
            text_of(class_side.delimiters),
            "(\n    make = ( ^self new )\n)"
        );
        let run = root.instance_side.methods().next().expect("a method");
        let body = text_of(run.body_delimiters);
        assert!(body.starts_with("(\n        | temporary |"), "{body}");
        assert!(body.ends_with("each]\n    )"), "{body}");
        assert_eq!(text_of(run.body.temporaries_delimiters), "| temporary |");
        let StatementKind::Return(Expression {
            kind: ExpressionKind::Block(block),
            ..
        }) = &run.body.statements[0].kind
        else {
            panic!("a returned block");
        };
        assert_eq!(text_of(block.delimiters), "[:each | each]");
    }

    // Parse a module keeping the (possibly partial) AST *and* the diagnostics,
    // for exercising error recovery.
    fn module_with_diagnostics(source: &str) -> (Module, bool) {
        let tokens = crate::lex(source).unwrap();
        let mut parser = super::Parser::new(source, tokens);
        let module = parser.parse_module_for_test();
        let clean = parser.diagnostics_is_empty();
        (module, clean)
    }

    // A dot-less final slot initializer (invalid — grammar :165 makes the
    // trailing `.` mandatory) must not have its section-closing `|` eaten as
    // a binary `|` operator, which cascades into and swallows the following
    // G2 declaration.
    // spec: syntax.slot-definition
    #[test]
    fn dotless_final_slot_initializer_does_not_swallow_following_declaration() {
        let source = indoc! {"
            class Outer = (
             | a = X new |
            ) (
             class Inner = () () : ()
            ) : ()
        "};
        let (module, _clean) = module_with_diagnostics(source);
        let body = &module.root_class.instance_side;
        assert_eq!(body.slots().count(), 1, "the slot survives");
        assert_eq!(body.slots().next().expect("a slot").name.name, "a");
        assert_eq!(
            body.nested_classes().count(),
            1,
            "the following nested class is not swallowed"
        );
        assert_eq!(
            body.nested_classes()
                .next()
                .expect("a nested class")
                .name
                .name,
            "Inner"
        );
    }

    // The boolean-or case still works: `|` with a primary after it is a binary
    // send even in a slot initializer.
    // spec: syntax.slot-definition
    #[test]
    fn bar_operator_in_slot_initializer() {
        let module = module(indoc! {"
            class C = (
             | flag = a | b. |
            ) ()
        "});
        let initializer = module
            .root_class
            .instance_side
            .slots()
            .next()
            .expect("a slot")
            .initializer
            .as_ref()
            .unwrap();
        let ExpressionKind::Send(send) = &initializer.kind else {
            panic!("{initializer:?}")
        };
        assert_eq!(send.message.selector, Selector::Binary("|".into()));
        let ExpressionKind::Identifier(argument) = &send.message.arguments[0].kind else {
            panic!()
        };
        assert_eq!(argument.name, "b");
    }

    // spec: lex.string.double-quoted
    #[test]
    fn a_double_quoted_category_keeps_its_doubled_quotes() {
        let module = module(indoc! {"
            \"a''b\"
            class Empty usingPlatform: p = () ()
        "});
        let category = module.category.expect("a category");
        assert_eq!(category.value, "a''b");
        assert_eq!(category.text, "\"a''b\"");
    }

    // spec: lex.string.single-quoted
    #[test]
    fn a_single_quoted_category_undoubles_its_quotes() {
        let module = module(indoc! {"
            'a''b'
            class Empty usingPlatform: p = () ()
        "});
        assert_eq!(module.category.expect("a category").value, "a'b");
    }

    // spec: syntax.compilation-unit
    // spec: syntax.class-body
    #[test]
    fn minimal_module() {
        // Real grammar: G1 `()` then G2 `()` (both empty).
        let module = module(indoc! {"
            Newspeak3
            'App'
            class Empty usingPlatform: p = () ()
        "});
        assert_eq!(module.language_id.expect("an id").name, "Newspeak3");
        assert_eq!(module.category.expect("a category").value, "App");
        assert_eq!(module.root_class.name.name, "Empty");
        let MessagePattern::Keyword { parts, .. } = &module.root_class.factory.as_ref().unwrap()
        else {
            panic!()
        };
        assert_eq!(parts[0].keyword.name, "usingPlatform");
        assert!(module.root_class.instance_side.slots().next().is_none());
        assert!(module.root_class.instance_side.methods().next().is_none());
    }

    // spec: syntax.inheritance-clause
    #[test]
    fn superclass_clause_with_send() {
        let module = module(indoc! {"
            class C = Object new () ()
        "});
        let superclass = module.root_class.superclass.as_ref().unwrap();
        assert_eq!(superclass.name().name, "Object");
        assert_eq!(superclass.messages.len(), 1);
    }

    // spec: syntax.mixin-application
    #[test]
    fn a_mixin_application_carries_its_clauses_in_order() {
        let module = module(indoc! {"
            class Applied using: platform = Object new <: Value <: Other with: 1 (
            ) (
            ) : ()
        "});
        let declaration = &module.root_class;
        let superclass = declaration
            .superclass
            .as_ref()
            .expect("a superclass clause");
        assert_eq!(superclass.name().name, "Object");
        let applications = &declaration.mixin_applications;
        assert_eq!(applications.len(), 2);
        assert_eq!(applications[0].name().name, "Value");
        assert!(applications[0].messages.is_empty());
        assert_eq!(applications[1].name().name, "Other");
        assert_eq!(applications[1].messages.len(), 1);
    }

    // spec: syntax.mixin-application
    #[test]
    fn a_mixin_application_may_end_with_a_dot_instead_of_a_body() {
        let module = module(indoc! {"
            class Applied = Object <: Value.
        "});
        let declaration = &module.root_class;
        assert_eq!(declaration.mixin_applications.len(), 1);
        assert!(declaration.instance_side.methods().next().is_none());
        assert!(declaration.instance_side.slots().next().is_none());
    }

    // A declaration without `<:` carries no mixin application at all, and the
    // `<` of a type annotation on the primary factory is still an annotation.
    #[test]
    fn an_ordinary_declaration_has_no_mixin_applications() {
        let module = module(indoc! {"
            class Plain using: platform <Platform> = Object new () ()
        "});
        assert!(module.root_class.mixin_applications.is_empty());
    }

    // spec: syntax.instance-side
    #[test]
    fn slots_methods_and_nested_class() {
        // Comment + `|..|` slot section + initializer expressions live in G1; methods and
        // nested classes live in G2.
        let source = indoc! {"
            class Outer usingPlatform: p = (
                (* a comment *)
                | x ::= 0. |
                x:: 1.
            ) (
                public bump = ( x:: x + 1 )
                class Inner = ( ) ( public ping = ( ^ 42 ) ) : ()
            )
        "};
        let module = module(source);
        let body = &module.root_class.instance_side;
        assert_eq!(body.slots().count(), 1);
        assert_eq!(body.initializer_expressions.len(), 1);
        assert_eq!(body.methods().count(), 1);
        assert_eq!(body.nested_classes().count(), 1);
        let comment = module.root_class.class_comment().expect("a class comment");
        assert_eq!(comment.span.text(source), "(* a comment *)");
    }

    // spec: syntax.class-side
    #[test]
    fn class_side_block() {
        let source = indoc! {"
            class C = () () : ( public default = ( ^ C new ) )
        "};
        let module = module(source);
        assert_eq!(
            module
                .root_class
                .class_side
                .as_ref()
                .unwrap()
                .methods()
                .count(),
            1
        );
    }

    // spec: syntax.compilation-unit
    // spec: vm.compiler.only-error-free-source
    #[test]
    fn trailing_garbage_is_an_error() {
        assert!(
            crate::parse(indoc! {"
            class C = () ()
            extra
        "})
            .is_err()
        );
    }

    // Malformed G1 input must terminate with a diagnostic, not hang:
    // `parse_expression` can return a recovery node without consuming a token,
    // so `parse_header_body`'s loop needs an explicit forward-progress guard.
    // spec: syntax.instance-side
    // spec: vm.compiler.only-error-free-source
    #[test]
    fn malformed_body_caret_is_error() {
        assert!(
            crate::parse(indoc! {"
            class C = ( ^ 1 ) ()
        "})
            .is_err()
        );
    }

    // spec: syntax.instance-side
    // spec: vm.compiler.only-error-free-source
    #[test]
    fn malformed_body_semicolon_is_error() {
        assert!(
            crate::parse(indoc! {"
            class C = ( ; ) ()
        "})
            .is_err()
        );
    }

    // spec: syntax.instance-side
    // spec: vm.compiler.only-error-free-source
    #[test]
    fn malformed_body_binary_selector_is_error() {
        assert!(
            crate::parse(indoc! {"
            class C = ( + ) ()
        "})
            .is_err()
        );
    }

    // A `|..|` slot section inside G2 is malformed (it belongs to G1).
    // spec: syntax.instance-side
    // spec: vm.compiler.only-error-free-source
    #[test]
    fn slot_section_in_g2_is_error() {
        assert!(
            crate::parse(indoc! {"
            class C = () ( | x | ) : ()
        "})
            .is_err()
        );
    }

    // --- corpus-shaped tests (real two-group grammar) ---

    // spec: syntax.class-body
    #[test]
    fn two_group_with_class_side() {
        // Exact shape of corpus/modules/ADummyPush.ns.
        let source = indoc! {"
            class ADummyPush new = Object new (
            ) (
                foo = (
                    ^99
                )
            ) : ()
        "};
        let module = module(source);
        assert_eq!(module.root_class.instance_side.methods().count(), 1);
        assert!(module.root_class.class_side.is_some());
    }

    // spec: syntax.instance-side
    #[test]
    fn nested_class_two_group() {
        let source = indoc! {"
            class C = () ( class Inner = ( ) ( m = () ) : () ) : ()
        "};
        let module = module(source);
        assert_eq!(module.root_class.instance_side.nested_classes().count(), 1);
        assert_eq!(
            module
                .root_class
                .instance_side
                .nested_classes()
                .next()
                .expect("a nested class")
                .instance_side
                .methods()
                .count(),
            1
        );
    }

    // spec: syntax.class-header
    #[test]
    fn initializer_expressions_in_g1_only() {
        let module = module(indoc! {"
            class C = ( x:: 1. y:: 2. ) ()
        "});
        let body = &module.root_class.instance_side;
        assert_eq!(body.initializer_expressions.len(), 2);
        assert!(body.methods().next().is_none());
    }

    // spec: syntax.lazy-slot
    #[test]
    fn lazy_slot_in_g2() {
        let module = module(indoc! {"
            class C = () ( lazy foo = bar baz. ) : ()
        "});
        let body = &module.root_class.instance_side;
        assert_eq!(body.slots().count(), 1);
        assert_eq!(body.slots().next().expect("a slot").name.name, "foo");
        assert_eq!(
            body.slots().next().expect("a slot").mutability,
            SlotMutability::Immutable
        );
        assert!(
            body.slots().next().expect("a slot").lazy,
            "a class body's `lazy` slot is lazy (§6.3.3)"
        );
    }

    // spec: syntax.lazy-slot
    #[test]
    fn lazy_slot_modifier_first_in_g2() {
        let module = module(indoc! {"
            class C = () ( public lazy foo ::= bar. ) : ()
        "});
        let body = &module.root_class.instance_side;
        assert_eq!(body.slots().count(), 1);
        assert_eq!(
            body.slots().next().expect("a slot").access,
            Some(AccessModifier::Public)
        );
        assert_eq!(
            body.slots().next().expect("a slot").mutability,
            SlotMutability::MutableInitialized
        );
        assert!(body.slots().next().expect("a slot").lazy);
    }

    // spec: syntax.lazy-slot
    #[test]
    fn a_header_slot_is_never_lazy() {
        let module = module(indoc! {"
            class C = ( | foo = 1. | ) ( ) : ()
        "});
        let body = &module.root_class.instance_side;
        assert_eq!(body.slots().count(), 1);
        assert!(!body.slots().next().expect("a slot").lazy);
    }

    // A method literally named `lazy` must not be mistaken for a lazy slot.
    // spec: syntax.lazy-slot
    #[test]
    fn method_named_lazy_is_not_a_slot() {
        let module = module(indoc! {"
            class C = () ( lazy = ( ^ 1 ) ) : ()
        "});
        let body = &module.root_class.instance_side;
        assert!(body.slots().next().is_none());
        assert_eq!(body.methods().count(), 1);
    }

    // --- I2: a leading string in the class header body is an initializer expression,
    // not a class comment. ---
    // spec: syntax.class-header
    #[test]
    fn leading_string_in_header_is_an_initializer_expression_not_a_comment() {
        let module = module(indoc! {"
            class C = ( 'hello' printLine. ) ()
        "});
        assert_eq!(module.root_class.class_comment(), None);
        let body = &module.root_class.instance_side;
        assert_eq!(body.initializer_expressions.len(), 1);
        let StatementKind::Expression(Expression {
            kind: ExpressionKind::Send(send),
            ..
        }) = &body.initializer_expressions[0].kind
        else {
            panic!("{:?}", body.initializer_expressions[0])
        };
        assert_eq!(send.message.selector, Selector::Unary("printLine".into()));
        assert!(
            matches!(
                send.receiver.kind,
                ExpressionKind::Literal(Literal::String { .. })
            ),
            "{:?}",
            send.receiver
        );
    }

    /// The class comment of `source`'s root class: its form, the exact
    /// source it spans, and its lines as the tree keeps them.
    fn class_comment_of(source: &str) -> Option<(CommentKind, &str, Vec<String>)> {
        let comment = module(source).root_class.class_comment()?.clone();
        Some((comment.kind, comment.span.text(source), comment.lines))
    }

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    }

    // `(* ... *)` in G1 is the class comment, kept with its markers and
    // layout so a formatter can write it back as it was.
    #[test]
    fn block_comment_in_header_is_still_the_class_comment() {
        assert_eq!(
            class_comment_of(indoc! {"
                class C = ( (* a comment *) ) ()
            "}),
            Some((
                CommentKind::Block,
                "(* a comment *)",
                lines(&["(* a comment *)"])
            ))
        );
        assert_eq!(
            class_comment_of(indoc! {"
                class C = (
                    (* a comment
                       on two lines *)
                ) ()
            "}),
            Some((
                CommentKind::Block,
                "(* a comment
       on two lines *)",
                lines(&["(* a comment", "       on two lines *)"])
            ))
        );
    }

    // A `///` block standing first in the header is the class comment too,
    // spanning its lines from the first `///` on.
    #[test]
    fn line_comment_block_in_header_is_the_class_comment() {
        assert_eq!(
            class_comment_of(indoc! {"
                class C = (
                    /// a comment
                    /// on two lines
                ) ()
            "}),
            Some((
                CommentKind::Line,
                "/// a comment
    /// on two lines",
                lines(&[" a comment", " on two lines"])
            ))
        );
    }

    // A `///` after the header's `(` is a remark on that line and joins no
    // block, so the parser and the whole-source lexer (the editor's folds)
    // must both see the block below it as a comment of its own: the class
    // comment is that block, never the remark merged into it.
    #[test]
    fn a_remark_after_the_open_parenthesis_is_not_part_of_the_class_comment() {
        let source = indoc! {"
            class C = ( /// a
                /// b
            ) ()
        "};
        let lexed = crate::lexer::Lexer::new(source, crate::lexer::dialect_of(source))
            .run_keeping_comments();
        let texts: Vec<String> = lexed
            .comments
            .iter()
            .map(|comment| comment.text(source))
            .collect();
        assert_eq!(texts, ["a", "b"]);
        assert_eq!(
            class_comment_of(source),
            Some((CommentKind::Line, "/// b", lines(&[" b"])))
        );
    }

    // A blank line between the remark and the block changes nothing: the
    // remark is still the `(`'s, and the block is all that remains.
    #[test]
    fn a_remark_and_a_blank_line_before_the_class_comment_leave_it_intact() {
        let source = indoc! {"
            class C = ( /// a

                /// b
            ) ()
        "};
        assert_eq!(
            class_comment_of(source),
            Some((CommentKind::Line, "/// b", lines(&[" b"])))
        );
    }

    // --- C1: recursion-depth guard. None of these may abort the process. ---
    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_open_parentheses_do_not_overflow() {
        assert!(crate::parse(&"(".repeat(10_000)).is_err());
    }

    /// A chain of setter keywords recurses once per keyword; past the
    /// nesting limit it is a diagnostic, never a stack overflow.
    // spec: syntax.nesting-limit
    #[test]
    fn a_long_setter_chain_does_not_overflow() {
        let source = format!(
            "class Module = () ( run = ( {}1 ) ) : ()",
            "x:: ".repeat(100_000)
        );
        let Err(diagnostics) = crate::parse(&source) else {
            panic!("a chain past the limit is refused");
        };
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message == "expression nested too deeply")
        );
    }

    /// Nested pattern literals recurse once per level, past the limit a
    /// diagnostic as well.
    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_pattern_literals_do_not_overflow() {
        let source = format!(
            "class Module = () ( run = ( ^{}1 ) ) : ()",
            "<a: ".repeat(100_000)
        );
        let Err(diagnostics) = crate::parse(&source) else {
            panic!("nesting past the limit is refused");
        };
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message == "pattern nested too deeply")
        );
    }

    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_open_brackets_do_not_overflow() {
        assert!(crate::parse(&"[".repeat(10_000)).is_err());
    }

    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_but_closed_reports_depth_diagnostic() {
        let source = format!("{}x{}", "(".repeat(5000), ")".repeat(5000));
        let Err(diagnostics) = crate::parse(&source) else {
            panic!("expected Err")
        };
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("nested too deeply"))
        );
    }

    // spec: syntax.nesting-limit
    #[test]
    fn deeply_nested_classes_do_not_overflow() {
        let source = "class C = () (".repeat(5000);
        assert!(crate::parse(&source).is_err());
    }

    // spec: syntax.nesting-limit
    #[test]
    fn shallow_nesting_still_parses_clean() {
        let module = module(indoc! {"
            class C = ( ((((x)))). ) ()
        "});
        assert_eq!(
            module
                .root_class
                .instance_side
                .initializer_expressions
                .len(),
            1
        );
    }
}

#[cfg(test)]
mod method_tests {
    use super::*;
    use crate::parser::Parser;

    fn method(source: &str) -> MethodDeclaration {
        let tokens = crate::lex(source).unwrap();
        let mut parser = Parser::new(source, tokens);
        let method = parser
            .parse_method_declaration_for_test()
            .expect("a method");
        assert!(
            parser.diagnostics_is_empty(),
            "{:?}",
            parser.debug_diagnostics()
        );
        method
    }

    // spec: syntax.method
    // spec: syntax.message-pattern
    #[test]
    fn unary_method() {
        let method = method("greeting = ( ^ 'hi' )");
        assert!(matches!(method.pattern, MessagePattern::Unary { .. }));
        assert_eq!(method.body.statements.len(), 1);
    }

    // spec: syntax.method
    // spec: syntax.access-modifier
    #[test]
    fn keyword_method_with_access() {
        let method = method("public at: k put: v = ( slot at: k put: v. ^ v )");
        let MessagePattern::Keyword { parts, .. } = &method.pattern else {
            panic!()
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(method.access, Some(AccessModifier::Public));
    }

    // spec: syntax.method
    // spec: syntax.message-pattern
    #[test]
    fn binary_method() {
        let method = method("+ other = ( ^ self addTo: other )");
        assert!(matches!(method.pattern, MessagePattern::Binary { .. }));
    }

    // --- Declaration-position `<Type>` annotations & friends ---

    // spec: syntax.type-annotation
    #[test]
    fn keyword_method_parameter_type_annotation() {
        let method = method("at: k <Integer> put: v <Object> = ( ^ nil )");
        let MessagePattern::Keyword { parts, .. } = &method.pattern else {
            panic!("{:?}", method.pattern)
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].parameter.name.name, "k");
        assert_eq!(parts[1].parameter.name.name, "v");
    }

    // spec: syntax.type-annotation
    #[test]
    fn binary_method_parameter_type_annotation() {
        let method = method("+ other <Foo> = ( ^ self )");
        let MessagePattern::Binary {
            selector,
            parameter,
        } = &method.pattern
        else {
            panic!()
        };
        assert_eq!(selector.name, "+");
        assert_eq!(parameter.name.name, "other");
    }

    // spec: syntax.type-annotation
    #[test]
    fn nested_type_annotation_is_one_unit() {
        // `<Tuple[String]>` / `<Map[K, V]>` / `<{String. Namespace}>` /
        // `<[:E | Object]>` are each consumed whole.
        for source in [
            "get: k <Map[K, V]> = ( ^ nil )",
            "get: k <Tuple[String]> = ( ^ nil )",
            "on: b <[:E | Object]> = ( ^ nil )",
            "with: p <{String. Namespace}> = ( ^ nil )",
        ] {
            let method = method(source);
            assert!(matches!(method.pattern, MessagePattern::Keyword { .. }));
        }
    }

    // spec: syntax.type-annotation
    #[test]
    fn method_return_type_annotation() {
        let storage_key = method("storageKey ^<String> = ( ^ 'k' )");
        assert!(matches!(storage_key.pattern, MessagePattern::Unary { .. }));
        let seed = method("seed: v <Value> ^<FarReference[Value]> = ( ^ nil )");
        assert!(matches!(seed.pattern, MessagePattern::Keyword { .. }));
    }

    // spec: syntax.message-pattern
    #[test]
    fn equals_and_bar_are_binary_operator_method_names() {
        for (source, expected_selector) in [
            ("= other = ( ^ true )", "="),
            ("< other = ( ^ true )", "<"),
            ("| p <Parser> ^<Parser> = ( ^ self )", "|"),
        ] {
            let method = method(source);
            let MessagePattern::Binary { selector, .. } = &method.pattern else {
                panic!("{source}: {:?}", method.pattern)
            };
            assert_eq!(selector.name, expected_selector);
        }
    }

    // spec: syntax.where-clause
    #[test]
    fn selector_type_parameters_and_where_clause() {
        let list = method("List[E] = ( ^ MutableArrayList[E] )");
        assert!(matches!(list.pattern, MessagePattern::Unary { .. }));
        let reduce =
            method("reduce: f <[:RE :RE | RE]> ^<RE> where { C <: RE :: arg 1 } = ( ^ nil )");
        assert!(matches!(reduce.pattern, MessagePattern::Keyword { .. }));
    }

    // spec: syntax.type-annotation
    #[test]
    fn unterminated_type_annotation_recovers_without_panic() {
        // `take_type` must push a diagnostic and stop, not run away
        // or panic, on a malformed `<...>`.
        let tokens = crate::lex("foo: x <Bad = ( ^ nil )").unwrap();
        let mut parser = Parser::new("foo: x <Bad = ( ^ nil )", tokens);
        let _ = parser.parse_method_declaration_for_test();
        assert!(!parser.diagnostics_is_empty());
    }

    // `codeBody` temporaries: `temporaries = slotDecls` (grammar :148-150).

    // spec: syntax.slot-section
    #[test]
    fn empty_double_bar_temporaries() {
        // A lone `||` is two bars, an empty sequential temporary list where
        // no simultaneous one matches; the body after it must still parse
        // and no diagnostic is emitted.
        let method = method("foo = ( || ^ 1 )");
        assert!(method.body.temporaries.is_empty());
        assert!(matches!(
            method.body.statements.as_slice(),
            [Statement {
                kind: StatementKind::Return(_),
                ..
            }]
        ));
    }

    // spec: syntax.slot-section
    #[test]
    fn empty_sequence_bar_temporaries() {
        let method = method("foo = ( | | ^ 1 )");
        assert!(method.body.temporaries.is_empty());
        assert_eq!(method.body.statements.len(), 1);
    }

    // A well-formed (dot-terminated) single initialized local: the closing `|`
    // is the section terminator, not a binary operator.
    // spec: syntax.slot-definition
    #[test]
    fn single_initialized_local_temporary_with_dot() {
        let method = method("foo = ( | x = 1. | ^ x )");
        assert_eq!(
            method
                .body
                .temporaries
                .iter()
                .map(|temporary| temporary.name.name.as_str())
                .collect::<Vec<_>>(),
            ["x"]
        );
        assert!(matches!(
            method.body.statements.as_slice(),
            [Statement {
                kind: StatementKind::Return(_),
                ..
            }]
        ));
    }

    // spec: syntax.slot-section
    #[test]
    fn plain_sequence_temporaries() {
        let method = method("foo = ( | a b | ^ a )");
        assert_eq!(
            method
                .body
                .temporaries
                .iter()
                .map(|temporary| temporary.name.name.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    // spec: syntax.slot-definition
    #[test]
    fn initialized_local_slot_temporaries() {
        // The `| x = expression. |` full slot-declaration form: the initializer
        // is kept, along with the name.
        let method = method("foo = ( | x = 5. y ::= bar baz. | ^ x )");
        assert_eq!(
            method
                .body
                .temporaries
                .iter()
                .map(|temporary| temporary.name.name.as_str())
                .collect::<Vec<_>>(),
            ["x", "y"]
        );
        assert!(matches!(
            method.body.statements.as_slice(),
            [Statement {
                kind: StatementKind::Return(_),
                ..
            }]
        ));
    }

    // spec: syntax.slot-definition
    #[test]
    fn temporaries_keep_their_full_declaration_including_mutability() {
        // `| x = 1. y ::= 2. z |`: three declarations, their mutabilities and
        // initializers kept, not just their names -- the resolver's
        // `LocalScope` reads `mutability` to tell a setter-bearing local from
        // one that declares no setter.
        let method = method("foo = ( | x = 1. y ::= 2. z | ^ x )");
        assert_eq!(
            method
                .body
                .temporaries
                .iter()
                .map(|temporary| (
                    temporary.name.name.as_str(),
                    temporary.mutability,
                    temporary.initializer.is_some()
                ))
                .collect::<Vec<_>>(),
            [
                ("x", SlotMutability::Immutable, true),
                ("y", SlotMutability::MutableInitialized, true),
                ("z", SlotMutability::MutableBare, false),
            ]
        );
    }
}

/// §4.1: `self`, `super`, `outer`, `true`, `false` and `nil` are reserved
/// words, so none of them may be declared or sent as an ordinary identifier.
#[cfg(test)]
mod reserved_word_tests {
    use indoc::formatdoc;

    const RESERVED_WORDS: [&str; 6] = ["self", "super", "outer", "true", "false", "nil"];

    /// The reserved-word diagnostics `member` produces as the one member of a
    /// module's root class.
    fn reserved_word_errors(member: &str) -> Vec<String> {
        let source = formatdoc! {"
            class Root = Object new () (
              {member}
            ) : ()
        "};
        match crate::parse(&source) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .filter(|message| message.contains("reserved word"))
                .collect(),
        }
    }

    fn assert_refused(member: &str, word: &str, role: &str) {
        let errors = reserved_word_errors(member);
        let expected = format!("`{word}` is a reserved word and cannot {role}");
        assert!(
            errors.iter().any(|message| message.contains(&expected)),
            "{member}: expected {expected:?}, got {errors:?}"
        );
    }

    /// The messages of the reserved-word refusals of the NewspeakNext
    /// module whose root class's one member is `member`.
    fn next_reserved_word_errors(member: &str) -> Result<(), Vec<String>> {
        let source = formatdoc! {"
            NewspeakNext
            class Root {{}} {{
              {member}
            }}
        "};
        match crate::parse(&source) {
            Ok(_) => Ok(()),
            Err(diagnostics) => Err(diagnostics
                .into_iter()
                .filter(|diagnostic| diagnostic.rule == "syntax.reserved-word")
                .map(|diagnostic| diagnostic.message)
                .collect()),
        }
    }

    /// NewspeakNext reserves `return` where a name stands -- a temporary,
    /// a closure's parameter, an assignment's target -- and not where a
    /// selector does: a method `return` and the unary send `return`.
    // spec: syntax.reserved-word
    #[test]
    fn return_is_reserved_as_a_name_in_newspeaknext() {
        for (member, role) in [
            (
                "method m { | return | return 0 }",
                "name a slot or a temporary",
            ),
            (
                "method m { return {:return | 1} }",
                "name a block parameter",
            ),
            ("method m { return:: 3 }", "be assigned"),
        ] {
            let errors = next_reserved_word_errors(member).expect_err("refused");
            let expected = format!("`return` is a reserved word and cannot {role}");
            assert!(
                errors.iter().any(|error| error.starts_with(&expected)),
                "{member}: {errors:?}"
            );
        }
        for member in ["method return { return 1 }", "method m { return e return }"] {
            assert_eq!(next_reserved_word_errors(member), Ok(()), "{member}");
        }
    }

    /// Newspeak3 reserves no `return`: it names a temporary, a method and
    /// a message.
    // spec: syntax.reserved-word
    #[test]
    fn return_stays_a_name_in_newspeak3() {
        for member in [
            "m = ( | return | ^0 )",
            "return = ( ^1 )",
            "m = ( ^e return )",
        ] {
            assert!(reserved_word_errors(member).is_empty(), "{member}");
            let source = format!("class Root = () (\n{member}\n)\n");
            assert!(crate::parse(&source).is_ok(), "{member}");
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_name_a_parameter() {
        for word in RESERVED_WORDS {
            assert_refused(&format!("foo: {word} = ( ^0 )"), word, "name a parameter");
            assert_refused(&format!("+ {word} = ( ^0 )"), word, "name a parameter");
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_name_a_method() {
        for word in RESERVED_WORDS {
            assert_refused(&format!("{word} = ( ^0 )"), word, "be a message selector");
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_name_a_slot_or_a_temporary() {
        for word in RESERVED_WORDS {
            assert_refused(
                &format!("foo = ( | {word} | ^0 )"),
                word,
                "name a slot or a temporary",
            );
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_name_a_block_parameter() {
        for word in RESERVED_WORDS {
            assert_refused(
                &format!("foo = ( ^[:{word} | 0] )"),
                word,
                "name a block parameter",
            );
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_name_a_class() {
        for word in RESERVED_WORDS {
            assert_refused(
                &format!("class {word} = Object new () ()"),
                word,
                "name a class",
            );
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_be_assigned() {
        for word in RESERVED_WORDS {
            assert_refused(&format!("foo = ( {word}:: 3 )"), word, "be assigned");
        }
    }

    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_cannot_be_a_unary_selector() {
        for word in RESERVED_WORDS {
            assert_refused(
                &format!("foo = ( ^3 {word} )"),
                word,
                "be a message selector",
            );
            assert_refused(
                &format!("foo = ( ^3 printString; {word} )"),
                word,
                "be a message selector",
            );
        }
    }

    /// The legal uses stay legal: each as an expression, `super` and `outer`
    /// as a send's receiver, and a keyword that merely begins with one.
    // spec: syntax.reserved-word
    #[test]
    fn the_legal_uses_of_the_reserved_words_are_not_refused() {
        for member in [
            "foo = ( ^self )",
            "foo = ( ^super foo )",
            "foo = ( ^outer Root foo )",
            "foo = ( ^{true. false. nil} )",
            "foo = ( ^3 ifNil: [nil] ifNotNil: [:value | value] )",
            "selfish: selfless = ( ^selfless )",
        ] {
            assert_eq!(
                reserved_word_errors(member),
                Vec::<String>::new(),
                "{member}"
            );
        }
    }
}

/// §4.1 reserves six words and no others, and the grammar is a PEG with no
/// separate scanner (§4.2), so `class`, the access modifiers and `lazy` are
/// names wherever the grammar takes an `identifier`, and are taken as what
/// they introduce only where the production that starts with them matches.
#[cfg(test)]
mod unreserved_word_tests {
    use super::*;
    use indoc::formatdoc;

    const WORDS: [&str; 5] = ["class", "public", "protected", "private", "lazy"];
    const ACCESS_MODIFIERS: [&str; 3] = ["public", "protected", "private"];

    fn parse_sides(instance_side: &str, class_side: &str) -> Result<Module, Vec<String>> {
        let source = formatdoc! {"
            class Root = Object new () (
              {instance_side}
            ) : (
              {class_side}
            )
        "};
        crate::parse(&source).map_err(|diagnostics| {
            diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect()
        })
    }

    fn assert_accepted(instance_side: &str) {
        if let Err(errors) = parse_sides(instance_side, "") {
            panic!("{instance_side}: {errors:?}");
        }
    }

    fn assert_refused(instance_side: &str) {
        assert!(
            parse_sides(instance_side, "").is_err(),
            "{instance_side} parsed"
        );
    }

    // spec: syntax.unreserved-word
    #[test]
    fn every_word_is_a_name_in_an_expression() {
        for word in WORDS {
            for member in [
                format!("read = ( ^{word} )"),
                format!("write = ( {word}:: 3 )"),
                format!("unary = ( ^3 {word} )"),
                format!("cascade = ( ^3 printString; {word} )"),
                format!("keyword = ( ^3 {word}: 4 )"),
                format!("argument = ( ^3 + {word} )"),
                format!("symbol = ( ^#{word} )"),
                format!("receiver = ( ^{word} {word} )"),
            ] {
                assert_accepted(&member);
            }
        }
    }

    // spec: syntax.unreserved-word
    #[test]
    fn every_word_names_a_parameter() {
        for word in WORDS {
            for member in [
                format!("at: {word} = ( ^{word} )"),
                format!("+ {word} = ( ^{word} )"),
                format!("block = ( ^[:{word} | {word}] )"),
                format!("class Box value: {word} = Object new ( | held = {word}. | ) ()"),
            ] {
                assert_accepted(&member);
            }
        }
    }

    // spec: syntax.unreserved-word
    #[test]
    fn every_word_names_a_class_and_a_superclass() {
        for word in WORDS {
            assert_accepted(&format!("class {word} = Object new () ()"));
            assert_accepted(&format!("private class {word} = Object new () ()"));
            assert_accepted(&format!(
                "class {word} = Object new () () class Other = {word} new () ()"
            ));
        }
    }

    /// `slotDef → [accessModifier] slotDecl ...` (§6.3.2) takes an access
    /// modifier's word as the modifier whenever it stands first, so one names
    /// a slot or a temporary only behind a modifier; the other two words need
    /// none.
    // spec: syntax.unreserved-word
    #[test]
    fn every_word_names_a_slot_and_a_temporary_where_the_grammar_lets_it() {
        for word in WORDS {
            assert_accepted(&format!(
                "class Box = Object new ( | private {word} = 1. | ) ()"
            ));
            assert_accepted(&format!("temporaries = ( | public {word} | ^{word} )"));
        }
        for word in ["class", "lazy"] {
            assert_accepted(&format!("class Box = Object new ( | {word} = 1. | ) ()"));
            assert_accepted(&format!("temporaries = ( | {word} | ^{word} )"));
        }
        for word in ACCESS_MODIFIERS {
            assert_refused(&format!("class Box = Object new ( | {word} = 1. | ) ()"));
            assert_refused(&format!("class Box = Object new ( | {word} | ) ()"));
            assert_refused(&format!("temporaries = ( | {word} | ^1 )"));
            assert_refused(&format!("block = ( ^[:each | | {word} | each] )"));
        }
    }

    /// `methodDecl → [accessModifier] messagePattern ...` (§6.3.4), the same
    /// rule, on both sides.
    // spec: syntax.unreserved-word
    #[test]
    fn every_word_names_a_method_where_the_grammar_lets_it() {
        for word in WORDS {
            assert_accepted(&format!("public {word} = ( ^1 )"));
            assert!(
                parse_sides("", &format!("public {word} = ( ^1 )")).is_ok(),
                "class side {word}"
            );
        }
        for word in ["class", "lazy"] {
            assert_accepted(&format!("{word} = ( ^1 )"));
        }
        for word in ACCESS_MODIFIERS {
            assert_refused(&format!("{word} = ( ^1 )"));
            assert!(
                parse_sides("", &format!("{word} = ( ^1 )")).is_err(),
                "class side {word}"
            );
        }
    }

    /// `lazySlotDecl → ((lazyModifier [accessModifier]) | (accessModifier
    /// lazyModifier)) slotDecl ...` (§6.3.3): the modifiers first, then the
    /// name.
    // spec: syntax.unreserved-word
    // spec: syntax.lazy-slot
    #[test]
    fn every_word_names_a_lazy_slot_where_the_grammar_lets_it() {
        for word in WORDS {
            assert_accepted(&format!("lazy private {word} = 1."));
            assert_accepted(&format!("private lazy {word} ::= 1."));
        }
        for word in ["class", "lazy"] {
            assert_accepted(&format!("lazy {word} = 1."));
        }
        for word in ACCESS_MODIFIERS {
            assert_refused(&format!("lazy {word} = 1."));
        }
    }

    fn instance_side_of(member: &str) -> ClassBody {
        match parse_sides(member, "") {
            Ok(module) => module.root_class.instance_side,
            Err(errors) => panic!("{member}: {errors:?}"),
        }
    }

    fn unary_selector(method: &MethodDeclaration) -> &str {
        match &method.pattern {
            MessagePattern::Unary { selector, .. } => &selector.name,
            other => panic!("{other:?}"),
        }
    }

    // spec: syntax.peg
    #[test]
    fn a_declaration_is_what_its_whole_production_matches() {
        // No lazy slot: a private method named `lazy`.
        let body = instance_side_of("private lazy = ( ^1 )");
        assert!(body.slots().next().is_none());
        assert_eq!(
            body.methods().next().expect("a method").access,
            Some(AccessModifier::Private)
        );
        assert_eq!(
            unary_selector(body.methods().next().expect("a method")),
            "lazy"
        );

        // A lazy slot named `lazy`.
        let body = instance_side_of("lazy lazy = 1.");
        assert!(body.methods().next().is_none());
        assert_eq!(body.slots().next().expect("a slot").name.name, "lazy");
        assert!(body.slots().next().expect("a slot").lazy);

        // A public lazy slot named `public`.
        let body = instance_side_of("lazy public public = 1.");
        assert_eq!(body.slots().next().expect("a slot").name.name, "public");
        assert_eq!(
            body.slots().next().expect("a slot").access,
            Some(AccessModifier::Public)
        );
        assert!(body.slots().next().expect("a slot").lazy);

        // A nested class named `public`, and a public method named `class`.
        let body = instance_side_of("class public = Object new () () public class = ( ^1 )");
        assert_eq!(
            body.nested_classes()
                .next()
                .expect("a nested class")
                .name
                .name,
            "public"
        );
        assert_eq!(
            body.methods().next().expect("a method").access,
            Some(AccessModifier::Public)
        );
        assert_eq!(
            unary_selector(body.methods().next().expect("a method")),
            "class"
        );
    }

    /// The one deviation (decided with the user on 2026-09-27): §6.3.4's
    /// `accessModifier` and §6.3.3's `lazyModifier` end in `whitespace`, which
    /// would make `| public= 1. |` a slot named `public` beside an erroneous
    /// `| public = 1. |`. Both are the same tokens here, and both are refused.
    // spec: syntax.whitespace-free
    #[test]
    fn a_modifier_needs_no_whitespace_after_it() {
        assert_refused("class Box = Object new ( | public= 1. | ) ()");
        assert_refused("lazy public= 1.");
        assert_accepted("lazy public public= 1.");
    }

    // spec: syntax.slot-definition
    #[test]
    fn an_initializer_ends_with_a_dot() {
        for (member, expected) in [
            (
                "class Box = Object new ( | held = 1 | ) ()",
                "after a slot's initializer",
            ),
            (
                "temporaries = ( | held = 1 | ^held )",
                "after a slot's initializer",
            ),
            ("lazy held = 1", "after a lazy slot's initializer"),
        ] {
            let Err(errors) = parse_sides(member, "") else {
                panic!("{member} parsed");
            };
            assert!(
                errors.iter().any(|message| message.contains(expected)),
                "{member}: {errors:?}"
            );
        }
        assert_accepted("class Box = Object new ( | held. other | ) ()");
    }
}

/// Each rule of the specification's grammar the parser holds a program to,
/// with the forms it accepts and the ones it refuses (`docs/design/frontend.md`,
/// "Grammar").
#[cfg(test)]
mod specification_tests {
    use super::*;
    use indoc::formatdoc;

    /// The module whose root holds `member` as its one member.
    fn member_source(member: &str) -> String {
        formatdoc! {"
            class Root = Object new () (
              {member}
            ) : ()
        "}
    }

    fn parse_member(member: &str) -> Result<Module, Vec<String>> {
        parse_module_source(&member_source(member))
    }

    /// Every diagnostic the editor's parse of `member` meets, the
    /// conditions of a module that fails to derive among them.
    fn editor_messages(member: &str) -> Vec<String> {
        crate::parse_for_editor(&member_source(member))
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    fn parse_module_source(source: &str) -> Result<Module, Vec<String>> {
        crate::parse(source).map_err(|diagnostics| {
            diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect()
        })
    }

    fn accepted(member: &str) {
        if let Err(errors) = parse_member(member) {
            panic!("{member}: {errors:?}");
        }
    }

    fn refused(member: &str) {
        assert!(parse_member(member).is_err(), "{member} parsed");
    }

    fn expression(source: &str) -> Expression {
        let module = parse_member(&format!("probe = ( ^{source} )"))
            .unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
        let method = module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method");
        match &method.body.statements[0].kind {
            StatementKind::Return(expression) => expression.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// §4.2's `decimalNum → ["-"] digits ...` stands where a literal can, and
    /// `binaryMsg → binarySelector unaryExpression` where a binary message
    /// can: `3 -4` subtracts, `foo: -4` passes a negative number.
    // spec: syntax.literal.number
    // spec: lex.number.sign
    #[test]
    fn a_negative_number_is_one_only_where_a_literal_stands() {
        for source in ["3 -4", "3-4", "3 - 4"] {
            let ExpressionKind::Send(send) = expression(source).kind else {
                panic!("{source}")
            };
            assert_eq!(
                send.message.selector,
                Selector::Binary("-".into()),
                "{source}"
            );
            assert!(
                matches!(&send.message.arguments[0].kind, ExpressionKind::Literal(Literal::Integer { text, .. }) if text == "4"),
                "{source}"
            );
        }
        let ExpressionKind::Send(send) = expression("3 at: -4").kind else {
            panic!()
        };
        assert!(matches!(
            &send.message.arguments[0].kind,
            ExpressionKind::Literal(Literal::Integer { text, .. }) if text == "-4"
        ));
        let ExpressionKind::Send(send) = expression("3 +-4").kind else {
            panic!()
        };
        assert_eq!(send.message.selector, Selector::Binary("+".into()));
        accepted("probe = ( ^3 - -4 )");
        accepted("probe = ( ^Object new; -4 )");
    }

    /// §5.4.3: a setter keyword begins an expression -- chained, as the
    /// section's rationale gives `w::x::y` -- and nowhere else.
    // spec: syntax.expression
    #[test]
    fn a_setter_keyword_begins_an_expression_and_nothing_else() {
        accepted("probe = ( | a b | a:: b:: 3 )");
        refused("probe = ( ^self foo:: 3 )");
        refused("probe = ( ^self foo; bar:: 3 )");
        refused("foo:: value = ( ^value )");
    }

    /// §5.4.4: `cascadedMessageExpression → primary [msgCascade]`,
    /// `msgCascade → nonEmptyMessages cascadeMsg*`.
    // spec: syntax.cascade
    // spec: syntax.implicit-keyword-send
    #[test]
    fn a_cascade_follows_a_primary_and_a_message_to_it() {
        accepted("probe = ( ^self foo; bar; + 1; = 2; at: 3 )");
        accepted("probe = ( ^(self) foo; bar )");
        refused("probe = ( ^self; foo )");
        refused("probe = ( ^(self foo); bar )");
        refused("probe = ( foo: 1; bar: 2 )");
    }

    /// §5.9 and §5.10: `super` is followed by a message, `outer` by a class's
    /// name -- and `outer N` alone is the enclosing object, decided with the
    /// user on 2026-09-27.
    // spec: syntax.super
    // spec: syntax.outer.send
    #[test]
    fn super_takes_a_message_and_outer_a_name() {
        accepted("probe = ( ^super foo )");
        accepted("probe = ( ^super + 1 )");
        accepted("probe = ( ^super at: 1 )");
        refused("probe = ( ^super )");
        refused("probe = ( ^(super) foo )");
        accepted("probe = ( ^outer Root foo )");
        accepted("probe = ( ^outer Root )");
        refused("probe = ( ^outer )");
        refused("probe = ( ^outer foo: 3 )");
    }

    /// §5.6: `<-:` stands before a message sent to an explicit receiver.
    // spec: syntax.eventual-send
    #[test]
    fn an_eventual_send_stands_before_a_message() {
        accepted("probe = ( ^self <-: foo )");
        accepted("probe = ( ^self <-: + 1 )");
        accepted("probe = ( ^self <-: at: 1 )");
        accepted("probe = ( ^self foo; <-: bar )");
        refused("probe = ( ^<-: foo )");
        refused("probe = ( ^self <-: )");
    }

    /// §5.1.9's pattern literal.
    // spec: syntax.pattern
    #[test]
    fn a_pattern_literal_follows_its_grammar() {
        for pattern in [
            "<_>",
            "<3>",
            "<-3>",
            "<#foo>",
            "<'s'>",
            "<{1. 2}>",
            "<x:>",
            "<x: _ y: ?z>",
            "<x: <y: 1>>",
            "<x: <y: <z: 1>>>",
            "<x: y: 1>",
            "<x: y:>",
            "<x: ? z>",
            "<x: ?class>",
        ] {
            accepted(&format!("probe = ( ^{pattern} )"));
        }
        for pattern in ["<>", "<foo>", "<x: foo>", "<x: 1"] {
            refused(&format!("probe = ( ^{pattern} )"));
        }
    }

    /// §5.1.8's `statements → returnStatement | statementSequence | empty`,
    /// `statementSequence → expression [dot statements]`,
    /// `returnStatement → hat expression [dot]`.
    // spec: syntax.gap.object-literal
    // spec: syntax.gap.chain
    // spec: syntax.gap.class-expression
    #[test]
    fn the_gaps_are_refused() {
        refused("probe = ( ^() ( ^1 ) )");
        refused("probe = ( ^self foo :| bar )");
        refused("probe = ( ^class Inner = () () )");
    }

    // spec: syntax.double-bar-selector
    #[test]
    fn a_double_bar_selector_is_one_selector() {
        accepted("probe = ( ^self ||> 1 )");
        accepted("||| other = ( ^other )");
        refused("probe = ( ^self || > 1 )");
    }

    // spec: syntax.statements
    #[test]
    fn a_dot_ends_a_statement_and_nothing_else() {
        accepted("probe = ( self foo. self bar. )");
        accepted("probe = ( self foo. ^self bar. )");
        accepted("probe = ( )");
        refused("probe = ( . self foo )");
        refused("probe = ( self foo.. self bar )");
        refused("probe = ( ^self foo. self bar )");
        refused("probe = ( [:each | . each] )");
    }

    /// §6.3's `initExprs → [expression (dot expression)* [dot]]`, and
    /// `sideDecl` and `classSideDecl`, which have no separator at all.
    // spec: syntax.class-header
    // spec: syntax.instance-side
    #[test]
    fn dots_in_a_class_stand_between_initializer_expressions_only() {
        accepted("class Box = Object new ( self foo. self bar. ) ()");
        refused("class Box = Object new ( . self foo ) ()");
        refused("class Box = Object new ( self foo.. self bar ) ()");
        refused("class Box = Object new ( self foo self bar ) ()");
        refused("first = ( ^1 ). second = ( ^2 )");
        assert!(
            parse_module_source(indoc::indoc! {"
            class Root = () () : ( first = ( ^1 ). )
        "})
            .is_err()
        );
    }

    /// §6.1's `inheritanceClause → [inheritancePrefix] unarySelector [message]`.
    // spec: syntax.inheritance-clause
    #[test]
    fn a_superclass_clause_sends_one_message() {
        accepted("class Box = Object new () ()");
        accepted("class Box = Object + 1 () ()");
        accepted("class Box = Object new: 1 + 2 with: 3 foo () ()");
        accepted("class Box = self Object new () ()");
        refused("class Box = Object new foo () ()");
        refused("class Box = Object new + 1 () ()");
        // The receiver is a unary selector: a name, never a literal or a
        // reserved word, and `outer`'s class is a name too.
        refused("class Box = 3 new () ()");
        refused("class Box = nil new () ()");
        refused("class Box = outer 3 Object new () ()");
    }

    /// §6.3's `classBody → classHeader sideDecl [classSideDecl]`, and §6.2's
    /// `mixinAppSuffix → (mixinOperator inheritanceClause)+ (dot | classBody)`.
    // spec: syntax.class-body
    #[test]
    fn a_class_has_an_instance_side_and_may_have_a_class_side() {
        accepted("class Box = Object new () ()");
        accepted("class Box = Object new () () : ()");
        accepted("class Box = Object new <: Object.");
        refused("class Box = Object new ()");
    }

    /// §8.1's `compilationUnit → languageId toplevelClass`,
    /// `toplevelClass → classCategory classDeclaration`, `classCategory → [string]`.
    // spec: syntax.compilation-unit
    // spec: syntax.module-class-access
    #[test]
    fn a_module_has_an_optional_category_and_no_access_modifier() {
        assert!(parse_module_source("Newspeak3\nclass Root = () ()\n").is_ok());
        assert!(parse_module_source("'T'\nclass Root = () ()\n").is_ok());
        // The modifier is derived with the class and refused after, a
        // condition on the tree.
        for source in [
            "Newspeak3\n'T'\npublic class Root = () ()\n",
            "'T'\npublic class Root = () ()\n",
        ] {
            let diagnostics = crate::parse(source).expect_err(source);
            assert_eq!(
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.rule)
                    .collect::<Vec<_>>(),
                ["syntax.module-class-access"],
                "{source}"
            );
        }
    }

    /// §8.1's `languageId`, which ns-next makes optional
    /// (`docs/design/frontend.md`, "The module header"). `class` and the
    /// access modifiers are unreserved words (§4.1), so each is a language id
    /// exactly when a `toplevelClass` follows it, and opens the declaration
    /// otherwise -- an id refused, since only `Newspeak3` and `NewspeakNext`
    /// are known.
    // spec: syntax.language-id
    // spec: syntax.language-id.unknown
    #[test]
    fn a_module_may_leave_its_language_id_out() {
        let language_id_of = |source: &str| {
            parse_module_source(source)
                .unwrap_or_else(|errors| panic!("{source}: {errors:?}"))
                .language_id
                .map_or_else(String::new, |identifier| identifier.name)
        };
        let without_an_id = indoc::indoc! {"
            class Root = () ()
        "};
        assert_eq!(language_id_of(without_an_id), "");
        let with_a_category = indoc::indoc! {"
            'T'
            class Root = () ()
        "};
        assert_eq!(language_id_of(with_a_category), "");
        let named_class = indoc::indoc! {"
            class class = () ()
        "};
        assert_eq!(language_id_of(named_class), "");
        let newspeak3 = indoc::indoc! {"
            Newspeak3
            class Root = () ()
        "};
        assert_eq!(language_id_of(newspeak3), "Newspeak3");
        let newspeak3_with_a_category = indoc::indoc! {"
            Newspeak3
            'T'
            class Root = () ()
        "};
        assert_eq!(language_id_of(newspeak3_with_a_category), "Newspeak3");
        let class_as_id = indoc::indoc! {"
            class class Root = () ()
        "};
        let class_as_id_with_a_category = indoc::indoc! {"
            class
            'T'
            class Root = () ()
        "};
        let public_as_id = indoc::indoc! {"
            public class Root = () ()
        "};
        for source in [class_as_id, class_as_id_with_a_category, public_as_id] {
            let mut parser = Parser::new(source, crate::lex(source).expect("lexes"));
            let module = parser.parse_module();
            let (_, diagnostics) = parser.into_parts();
            assert!(module.language_id.is_some(), "{source}");
            assert_eq!(
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.rule)
                    .collect::<Vec<_>>(),
                ["syntax.language-id.unknown"],
                "{source}"
            );
        }
    }

    // spec: syntax.language-id
    #[test]
    fn the_prologue_is_kept_when_present_and_absent_otherwise() {
        let with = parse_module_source("Newspeak3\n'Root'\nclass A = () ()").expect("a module");
        assert_eq!(with.language_id.expect("an id").name, "Newspeak3");
        assert_eq!(with.category.expect("a category").text, "'Root'");
        let without = parse_module_source("class A = () ()").expect("a module");
        assert!(without.language_id.is_none());
        assert!(without.category.is_none());
    }

    /// A name is expected where the grammar has an `identifier`.
    // spec: syntax.class-declaration
    #[test]
    fn a_declaration_names_what_it_declares() {
        assert!(parse_module_source("class 3 = () ()\n").is_err());
        refused("foo: 3 = ( ^1 )");
        refused("+ 3 = ( ^1 )");
        refused("probe = ( ^[:3 | 1] )");
    }

    /// §6.3.4's `binaryMsgPattern → binarySelector slotDecl`, any binary
    /// selector, `||` and a negative-looking `-` included.
    // spec: syntax.message-pattern
    #[test]
    fn every_binary_selector_declares_a_binary_method() {
        for selector in ["+", "=", "<", ">", "|", "||", "->", "-", "<=", "\\\\"] {
            accepted(&format!("{selector} other = ( ^other )"));
        }
    }

    /// §5.1.1 gives a radix number a value only when its radix is between 2
    /// and 36 and every digit is below it; the canonical parser refuses the
    /// rest while it parses, and so does this one. A fraction or an exponent
    /// makes a number non-integral, a radix one included.
    // spec: syntax.literal.number
    // spec: lex.number.radix
    #[test]
    fn a_radix_number_denotes_a_number() {
        for number in ["2r1010", "36rZ", "16r1.8", "2r1e3", "16r-1F", "8r7.7e-2"] {
            accepted(&format!("probe = ( ^{number} )"));
        }
        for number in ["2r12", "16rG", "2r1.2", "1r0", "37r1", "0r0"] {
            refused(&format!("probe = ( ^{number} )"));
        }
        for (number, non_integral) in [
            ("16r1F", false),
            ("16r1.8", true),
            ("2r1e3", true),
            ("1e3", true),
        ] {
            let integral = matches!(
                expression(number).kind,
                ExpressionKind::Literal(Literal::Integer { .. })
            );
            assert_eq!(integral, !non_integral, "{number}");
        }
    }

    /// §6's `classDeclaration` tries `messagePattern equalSign` before
    /// `empty equalSign`, so an `=` with a parameter and another `=` after it
    /// is a binary factory, not the end of the header.
    // spec: syntax.class-declaration
    #[test]
    fn a_binary_factory_may_be_named_equals() {
        let module = parse_module_source("class Pair = other = Object new () ()\n")
            .unwrap_or_else(|errors| panic!("{errors:?}"));
        let class = &module.root_class;
        assert!(
            matches!(
                &class.factory,
                Some(MessagePattern::Binary { selector, parameter })
                    if selector.name == "=" && parameter.name.name == "other"
            ),
            "{:?}",
            class.factory
        );
        assert_eq!(
            class
                .superclass
                .as_ref()
                .map(|clause| clause.name().name.as_str()),
            Some("Object")
        );
    }

    /// The class nested in `member`'s module, the first member of its root.
    fn nested_class(member: &str) -> ClassDeclaration {
        let module = parse_member(member).unwrap_or_else(|errors| panic!("{member}: {errors:?}"));
        module
            .root_class
            .instance_side
            .members
            .into_iter()
            .find_map(|member| match member {
                Member::Class(class) => Some(*class),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{member}: no class"))
    }

    /// §6's two alternatives as Bracha's parsing expression grammar reads
    /// them: the one with a message pattern is tried over the whole
    /// declaration, its class body included, and committed to where it
    /// derives a declaration, whatever follows it; the one without only
    /// where it derives none.
    // spec: syntax.class-declaration
    // spec: syntax.peg
    #[test]
    fn a_class_without_a_factory_is_read_only_where_the_one_with_a_factory_fails() {
        for (member, argument) in [
            ("class A = p = S foo bar () ()", "S foo bar"),
            ("class A = p = 3 () ()", "3"),
            ("class A = p = (S) foo () ()", "(S) foo"),
            ("class A = p = (S) (| x |) ()", "(S)"),
            // The run `>>` the reading with a factory split is put back for
            // the other, which splits it again.
            ("class A = p = (<x: <y: 1>>) foo () ()", "(<x: <y: 1>>) foo"),
        ] {
            let class = nested_class(member);
            assert!(class.factory.is_none(), "{member}: {:?}", class.factory);
            let clause = class.superclass.expect("a superclass clause");
            assert_eq!(clause.name().name, "p", "{member}");
            let [message] = clause.messages.as_slice() else {
                panic!("{member}: {:?}", clause.messages);
            };
            assert_eq!(
                message.selector,
                Selector::Binary("=".to_string()),
                "{member}"
            );
            let [sent] = message.arguments.as_slice() else {
                panic!("{member}: {:?}", message.arguments);
            };
            let span = super::super::expression::expression_span(sent);
            let source = member_source(member);
            assert_eq!(
                &source[span.start as usize..span.end as usize],
                argument,
                "{member}"
            );
        }
        // The reading with a factory derives `class A = p = (S) ()`, its
        // header `(S)`; it is committed to, and the `()` after it is no
        // member.
        refused("class A = p = (S) () ()");
        let class = nested_class("class A = p = (S) ()");
        assert!(matches!(
            &class.factory,
            Some(MessagePattern::Binary { selector, parameter })
                if selector.name == "=" && parameter.name.name == "p"
        ));
        assert!(class.superclass.is_none());
        assert_eq!(class.instance_side.initializer_expressions.len(), 1);
        let class = nested_class("class Pair = other = Object new () ()");
        assert!(class.factory.is_some());
        assert_eq!(
            class.superclass.map(|clause| clause.name().name.clone()),
            Some("Object".to_string())
        );
    }

    /// A reserved word where a name stands is refused after the reading is
    /// chosen, never a reason to choose the other: Bracha's grammar reads
    /// it as an identifier, so the reading with a factory derives each of
    /// these, and the text is refused with it -- `nil` as a superclass
    /// under the reserved words' rule; and where the `()` after the
    /// declaration it derived is no member, that alone, which `parse`
    /// answers since a condition is one of a derived module
    /// (`r[syntax.peg]`), the editor beside it `self` as a method's name
    /// refused likewise.
    // spec: syntax.class-declaration
    // spec: syntax.reserved-word
    // spec: syntax.peg
    #[test]
    fn a_reserved_word_never_steers_the_reading_of_a_class() {
        let errors = parse_member("class A = p = nil () ()").expect_err("refused");
        assert_eq!(
            errors,
            ["`nil` is a reserved word and cannot name a superclass (§4.1)"]
        );
        let editor = crate::parse_for_editor(&member_source("class A = p = nil () ()"));
        let Some(Member::Class(class)) = editor.module.root_class.instance_side.members.first()
        else {
            panic!("no class");
        };
        assert!(class.factory.is_some());
        assert_eq!(
            class
                .superclass
                .as_ref()
                .map(|clause| clause.name().name.as_str()),
            Some("nil")
        );
        let member = "class A = p = (S) (self = (1)) ()";
        let errors = parse_member(member).expect_err("refused");
        assert!(
            !errors.is_empty() && errors.iter().all(|error| !error.contains("reserved word")),
            "the trailing `()` alone: {errors:?}"
        );
        let messages = editor_messages(member);
        assert!(
            messages
                .iter()
                .any(|error| error.contains("`self` is a reserved word")),
            "{messages:?}"
        );
        // The superclass clause's one message is any identifier, as
        // Bracha's `unaryMsg` reads it, and a reserved word refused there.
        let errors = parse_member("class Box = Object nil () ()").expect_err("refused");
        assert_eq!(
            errors,
            ["`nil` is a reserved word and cannot be a message selector (§4.1)"]
        );
    }

    /// The other choices between two readings commit as the class header
    /// does: a `||` that opens a simultaneous slot section derives one
    /// whose slot is a reserved word, refused, rather than an empty
    /// sequential section before a `||` send; a lazy slot whose
    /// initializer sends a reserved word stays a lazy slot, refused -- a
    /// side body reports a lazy slot that fails as one, since no method
    /// begins `lazy x =`, so this outcome is the same either way --; and
    /// a class header whose factory reading names a parameter `nil`
    /// keeps that reading, its `()` after the declaration no member,
    /// which `parse` answers and the editor beside the `nil`.
    // spec: syntax.slot-section
    // spec: syntax.lazy-slot
    // spec: syntax.class-declaration
    // spec: syntax.reserved-word
    #[test]
    fn a_reserved_word_never_steers_a_slot_section_a_lazy_slot_or_a_factory() {
        let steered: Vec<&str> = [
            (
                "probe = ( ^[:x | || nil || x] )",
                "`nil` is a reserved word and cannot name a slot or a temporary (§4.1)",
            ),
            (
                "m: x = ( || self || x )",
                "`self` is a reserved word and cannot name a slot or a temporary (§4.1)",
            ),
            (
                "lazy x = 3 nil.",
                "`nil` is a reserved word and cannot be a message selector (§4.1)",
            ),
        ]
        .into_iter()
        .filter(|(member, refusal)| parse_member(member) != Err(vec![refusal.to_string()]))
        .map(|(member, _)| member)
        .collect();
        assert!(steered.is_empty(), "read another way: {steered:?}");
        let member = "class A = p = (S) (foo: nil = (1)) ()";
        let errors = parse_member(member).map(|_| ()).expect_err(member);
        assert!(
            !errors.is_empty() && errors.iter().all(|error| !error.contains("reserved word")),
            "{member}, the trailing `()` alone: {errors:?}"
        );
        let messages = editor_messages(member);
        assert_eq!(
            messages[0], "`nil` is a reserved word and cannot name a parameter (§4.1)",
            "{member}"
        );
    }

    /// Where neither reading derives the declaration, the error is the
    /// reading with a factory's: the two are the book's labeled choice,
    /// whose refusal is the first alternative's label, however far the
    /// other got.
    // spec: syntax.class-declaration
    // spec: syntax.peg
    #[test]
    fn a_class_neither_reading_derives_reports_the_first_readings_label() {
        let first_error = |member: &str| {
            let source = member_source(member);
            let diagnostics = crate::parse(&source).expect_err("refused");
            let span = diagnostics[0].span;
            source[span.start as usize..span.end as usize].to_string()
        };
        // The reading with a factory throws at `bar`, a second message to
        // `S`; the other fails at `+`, a second message to `p`, further on.
        assert_eq!(first_error("class A = p = S foo bar + 1 () ()"), "bar");
        // The reading with a factory fails at `3`, which is no member; the
        // other at the empty parentheses before it.
        assert_eq!(first_error("class A = p = () ( 3 )"), "3");
    }

    /// §6.3.2's `slotDecls → seqSlotDecls | simSlotDecls` in a class header
    /// and in a code body (§5.1.8's `temporaries → slotDecls`) alike: an
    /// empty sequential section may be written `||`, and a simultaneous one
    /// declares slots between `||` and `||`.
    // spec: syntax.slot-section
    #[test]
    fn a_slot_section_is_sequential_or_simultaneous_everywhere() {
        accepted("class Box = Object new ( || ) ( probe = ( || ^1 ) )");
        accepted("class Box = Object new ( | | ) ( probe = ( | | ^1 ) )");
        accepted("class Box = Object new ( || a = 1. b = 2. || ) ()");
        let module = parse_member("probe = ( || c = 3. d = 4. || ^c + d )")
            .unwrap_or_else(|errors| panic!("{errors:?}"));
        assert_eq!(
            module
                .root_class
                .instance_side
                .methods()
                .next()
                .expect("a method")
                .body
                .temporaries
                .len(),
            2
        );
    }

    /// §6.3.2: a declaration remembers which clause it stood in, since a
    /// simultaneous clause initializes differently. A lone `||` is still the
    /// empty sequential section, and a lazy slot belongs to no clause.
    // spec: syntax.slot-section
    #[test]
    fn a_slot_declaration_records_whether_its_clause_is_simultaneous() {
        let source = indoc::indoc! {"
            class Probe = Object new (|| first = second. second = 2. ||) (
                lazy late = 3.
                public sequential = ( | one = 1. | ^one )
                public simultaneous = ( || one = two. two = 2. || ^one )
                public empty = ( || ^nil )
            ) : ()
        "};
        let module = crate::parse(source).expect("parse");
        let body = &module.root_class.instance_side;
        let header: Vec<bool> = body
            .slots()
            .filter(|slot| !slot.lazy)
            .map(|slot| slot.simultaneous)
            .collect();
        assert_eq!(header, vec![true, true]);
        assert!(
            body.slots()
                .filter(|slot| slot.lazy)
                .all(|slot| !slot.simultaneous)
        );
        let temporaries = |selector_name: &str| -> Vec<bool> {
            body.methods()
                .find(|method| match &method.pattern {
                    MessagePattern::Unary { selector, .. } => selector.name == selector_name,
                    _ => false,
                })
                .map(|method| {
                    method
                        .body
                        .temporaries
                        .iter()
                        .map(|temporary| temporary.simultaneous)
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(temporaries("sequential"), vec![false]);
        assert_eq!(temporaries("simultaneous"), vec![true, true]);
        assert_eq!(temporaries("empty"), Vec::<bool>::new());
    }

    /// §6's `typeParameterDecl → langleBracket lbracket identifier (comma
    /// identifier)* rbracket rangleBracket`, kept as its tokens like every type.
    // spec: syntax.type-parameters
    #[test]
    fn a_class_declares_its_type_parameters_as_the_specification_writes_them() {
        accepted("class Map <[K, V]> new: capacity <Integer> = Object new () ()");
        accepted("class Set <[E]> = Object new () ()");
        accepted("class List[E] = Object new () ()");
        refused("class Map <[3]> = Object new () ()");
        refused("class Map <[K V]> = Object new () ()");
        refused("class Map <[K,]> = Object new () ()");
        refused("class Map <[]> = Object new () ()");
    }
}

/// The recovery's work, counted rather than timed: a test holds a parse to
/// a number of steps per token, which a debug build and a loaded machine
/// reach as surely as a release build.
#[cfg(test)]
mod recovery_work_tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's values are small literals and lengths it built"
    )]

    use super::*;
    use crate::parser::{Parser, RECOVERY_WORK_PER_TOKEN};
    use crate::span::Span;
    use indoc::formatdoc;

    /// The steps a parse of `source` took per token, and the module.
    fn steps_per_token(source: &str) -> (usize, Module) {
        let tokens = crate::lex(source).unwrap();
        let count = tokens.len();
        let mut parser = Parser::new(source, tokens);
        let module = parser.parse_module_for_test();
        (parser.steps / count, module)
    }

    fn method_names(module: &Module) -> Vec<String> {
        module
            .root_class
            .instance_side
            .methods()
            .map(|method| match &method.pattern {
                MessagePattern::Unary { selector, .. } => selector.name.clone(),
                pattern => format!("{pattern:?}"),
            })
            .collect()
    }

    /// The budget, and what a parse that spends it does besides: it runs
    /// on through the tokens, a recovery skip checks each for a member at a
    /// fixed cost, and every speculative parse in flight finishes. It holds
    /// the work to linear, not to an exact count: the messages below take
    /// 257 to 259 steps per token, and twice the budget leaves room for
    /// the passes besides it, while the quadratic work it rules out takes
    /// thousands per token -- 64 million steps over their 16,000 tokens.
    const STEPS_PER_TOKEN_AT_MOST: usize = 2 * RECOVERY_WORK_PER_TOKEN;

    /// A keyword message of eight thousand parts with an error at its end.
    /// Each of its keywords starts a pattern that reads to the end of the
    /// message, so rule 1's scan for the member holding the error, unpaid
    /// for its lookahead, is quadratic in the message: 64 million steps.
    #[test]
    fn a_scan_through_a_long_keyword_message_is_paid_for() {
        let source = formatdoc! {"
            class Module = () (
                run = ( x {parts}key: (1 + ) )
                after = ( ^2 )
            ) : ()
            ",
            parts = "key: y ".repeat(8_000),
        };
        let (steps, module) = steps_per_token(&source);
        assert!(steps <= STEPS_PER_TOKEN_AT_MOST, "{steps} steps per token");
        assert_eq!(method_names(&module), ["run", "after"]);
    }

    /// The same message after an error a recovery skip passes over: the
    /// skip asks at each token whether a member starts there, and unpaid
    /// for its lookahead it too is quadratic in the message.
    #[test]
    fn a_recovery_skip_through_a_long_keyword_message_is_paid_for() {
        let source = formatdoc! {"
            class Module = () (
                run = ( x key: (1 + ] {parts})
                after = ( ^2 )
            ) : ()
            ",
            parts = "key: y ".repeat(8_000),
        };
        let (steps, module) = steps_per_token(&source);
        assert!(steps <= STEPS_PER_TOKEN_AT_MOST, "{steps} steps per token");
        assert_eq!(method_names(&module)[0], "run");
    }

    /// Classes nested 128 deep, each header read both ways: `ending`
    /// after each class's instance side.
    fn nested_headers(ending: &str) -> String {
        let mut source = String::from("class Root = () (\n");
        for level in 0..128 {
            source.push_str(&format!("class C{level} = p = () (\n"));
        }
        for _ in 0..128 {
            source.push_str(&format!(") {ending}\n"));
        }
        source.push_str(")\n");
        source
    }

    /// A class header an `=` and a name follow is read with a factory over
    /// the whole declaration first, and without one where that fails. The
    /// reading each declaration takes is kept by where it starts, so that
    /// a nest of them, each failing both ways, is read both ways once per
    /// level and again only in the reading each level above keeps: work
    /// bounded by the tokens times the nesting depth, which the nesting
    /// limit caps, where reading every level both ways afresh took work
    /// exponential in the depth -- longer than two minutes for 128 levels.
    // spec: syntax.class-declaration
    #[test]
    fn a_nest_of_class_headers_read_both_ways_is_parsed_in_work_bounded_by_its_depth() {
        let started = std::time::Instant::now();
        for ending in ["", ": x"] {
            let source = nested_headers(ending);
            let (steps, _) = steps_per_token(&source);
            assert!(steps <= STEPS_PER_TOKEN_AT_MOST, "{steps} steps per token");
            assert_eq!(crate::parse(&source).is_ok(), ending.is_empty());
            let _ = crate::parse_for_editor(&source);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    /// Block types nested 128 deep, plain and with keywords, and a setter
    /// bound over them. A keyword term and a type term begin with the
    /// same type factor, and so do a setter term and a type term; the
    /// parser reads it once over one list of operands, where trying each
    /// reading afresh is work exponential in the depth, as the formal
    /// model's interpreter did before its outcomes were kept.
    // spec: syntax.type
    // spec: syntax.where-clause
    #[test]
    fn nested_block_types_and_setter_bounds_are_parsed_in_work_bounded_by_their_tokens() {
        let started = std::time::Instant::now();
        let nest = |ending: &str| format!("{}A{}", "[: ".repeat(128), ending.repeat(128));
        let bound = nest("]");
        let sources = [
            format!("class A = () ( m: p <{}> = ( ^p ) )", nest("]")),
            format!("class A = () ( m: p <{}> = ( ^p ) )", nest(" k: A]")),
            format!(
                "class A = () ( m: p <A> where {{ T <: {bound} | {bound} x:: arg 1 }} = ( ^p ) )"
            ),
        ];
        for source in sources {
            let (steps, _) = steps_per_token(&source);
            assert!(steps <= STEPS_PER_TOKEN_AT_MOST, "{steps} steps per token");
            assert!(crate::parse(&source).is_ok(), "{source}");
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    /// A slot section that opens with two bars is read as a simultaneous
    /// one over the whole section first, and as a sequential one where that
    /// fails. The reading each section takes is kept by where it starts, so
    /// that a nest of blocks whose sections each fail the simultaneous
    /// reading -- an initializer without its `.`, valid with `||` as an
    /// empty section and a statement -- is read both ways once per level,
    /// where
    /// reading every level both ways afresh took work exponential in the
    /// depth: 40 levels, written with `||` and with `| |`, took minutes.
    // spec: syntax.slot-section
    // spec: syntax.vertical-bar
    #[test]
    fn a_nest_of_slot_sections_read_both_ways_is_parsed_in_work_bounded_by_its_depth() {
        let started = std::time::Instant::now();
        for bars in ["||", "| |"] {
            let mut nest = String::from("1");
            for _ in 0..40 {
                nest = format!("[ {bars} a = {nest} {bars} a ]");
            }
            let source = format!("class A = () ( m = ( ^{nest} ) )");
            let (steps, _) = steps_per_token(&source);
            assert!(steps <= STEPS_PER_TOKEN_AT_MOST, "{steps} steps per token");
            // `| |` before `a` is no binary message's argument, so the
            // spaced nest is refused where its sections end.
            assert_eq!(crate::parse(&source).is_ok(), bars == "||", "{bars}");
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    /// The walk `inside_block_or_tuple` once took token by token over the
    /// statement's tokens `before` the member and every token `after` it,
    /// an end of input included: the oracle the free closers are held to.
    fn block_or_tuple_around(before: &[Token], after: &[Token]) -> bool {
        let mut expected_closers: Vec<TokenKind> = Vec::new();
        for token in before {
            if let Some(closer) = closer_of(token.kind) {
                expected_closers.push(closer);
            } else if let Some(index) = expected_closers
                .iter()
                .rposition(|expected| *expected == token.kind)
            {
                expected_closers.truncate(index);
            }
        }
        // How many of the open groups the statement opened before the member.
        let mut opened_before = expected_closers.len();
        for token in after {
            if token.kind == TokenKind::EndOfInput {
                return false;
            }
            if let Some(closer) = closer_of(token.kind) {
                expected_closers.push(closer);
                continue;
            }
            if !is_closer(token.kind) {
                continue;
            }
            let Some(index) = expected_closers
                .iter()
                .rposition(|expected| *expected == token.kind)
            else {
                return token.kind != TokenKind::RightParenthesis;
            };
            if index < opened_before && token.kind != TokenKind::RightParenthesis {
                return true;
            }
            expected_closers.truncate(index);
            opened_before = opened_before.min(index);
        }
        false
    }

    /// Every sequence of up to five brackets and names, split at every
    /// member start and member end, under every bound after the end: the
    /// free closers answer what the walk answered.
    #[test]
    fn the_free_closers_answer_as_the_walk_did() {
        const KINDS: [TokenKind; 7] = [
            TokenKind::LeftParenthesis,
            TokenKind::RightParenthesis,
            TokenKind::LeftBracket,
            TokenKind::RightBracket,
            TokenKind::LeftBrace,
            TokenKind::RightBrace,
            TokenKind::Identifier,
        ];
        let token = |kind, start: usize| Token {
            kind,
            span: Span::new(start as u32, start as u32 + 1),
        };
        for length in 0..=5u32 {
            for code in 0..KINDS.len().pow(length) {
                let mut tokens: Vec<Token> = (0..length as usize)
                    .map(|index| {
                        token(
                            KINDS[code / KINDS.len().pow(index as u32) % KINDS.len()],
                            index,
                        )
                    })
                    .collect();
                tokens.push(token(TokenKind::EndOfInput, length as usize));
                let free_closers = FreeClosers::new(&tokens);
                for position in 0..=tokens.len() - 1 {
                    let mut opened = OpenGroups::default();
                    for before in &tokens[..position] {
                        opened.take(before.kind);
                    }
                    for after in position..tokens.len() {
                        for bound in after..tokens.len() {
                            let mut bounded = tokens.clone();
                            bounded[bound].kind = TokenKind::EndOfInput;
                            let expected =
                                block_or_tuple_around(&bounded[..position], &bounded[after..]);
                            let (answer, _) = closes_an_opened_block_or_tuple(
                                &opened,
                                &free_closers,
                                after,
                                bound as u32,
                                TokenKind::RightParenthesis,
                            );
                            assert_eq!(
                                answer,
                                expected,
                                "{:?}, member from {position} to {after}, bound {bound}",
                                tokens.iter().map(|token| token.kind).collect::<Vec<_>>()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod type_annotation_tests {
    use super::*;
    use indoc::indoc;

    fn module(source: &str) -> Module {
        match crate::parse(source) {
            Ok(module) => module,
            Err(diagnostics) => panic!("parse errors: {diagnostics:#?}"),
        }
    }

    /// A type node's tokens, as its structure writes them, joined by
    /// spaces.
    fn type_text(node: &impl TypeText) -> String {
        let mut tokens = Vec::new();
        node.push_tokens(&mut tokens);
        tokens.join(" ")
    }

    trait TypeText {
        fn push_tokens(&self, tokens: &mut Vec<String>);
    }

    impl TypeText for TypeAnnotation {
        fn push_tokens(&self, tokens: &mut Vec<String>) {
            tokens.push("<".into());
            self.expression.push_tokens(tokens);
            tokens.push(">".into());
        }
    }

    impl TypeText for TypeArguments {
        fn push_tokens(&self, tokens: &mut Vec<String>) {
            tokens.push("[".into());
            for (index, argument) in self.arguments.iter().enumerate() {
                if index > 0 {
                    tokens.push(",".into());
                }
                argument.push_tokens(tokens);
            }
            tokens.push("]".into());
        }
    }

    impl TypeText for TypePrimary {
        fn push_tokens(&self, tokens: &mut Vec<String>) {
            tokens.push(self.name.name.clone());
            if let Some(arguments) = &self.arguments {
                arguments.push_tokens(tokens);
            }
        }
    }

    impl TypeText for TypeParameters {
        fn push_tokens(&self, tokens: &mut Vec<String>) {
            let angled = self.form == TypeParameterForm::Angled;
            if angled {
                tokens.push("<".into());
            }
            tokens.push("[".into());
            for (index, parameter) in self.parameters.iter().enumerate() {
                if index > 0 {
                    tokens.push(",".into());
                }
                tokens.push(parameter.name.name.clone());
                if let Some(bound) = &parameter.bound {
                    tokens.push("<:".into());
                    bound.push_tokens(tokens);
                }
            }
            tokens.push("]".into());
            if angled {
                tokens.push(">".into());
            }
        }
    }

    impl TypeText for TypeExpression {
        fn push_tokens(&self, tokens: &mut Vec<String>) {
            match &self.kind {
                TypeExpressionKind::Primary(primary) => primary.push_tokens(tokens),
                TypeExpressionKind::Term { factor, operators } => {
                    factor.push_tokens(tokens);
                    for operator in operators {
                        operator.push_tokens(tokens);
                    }
                }
                TypeExpressionKind::Combined {
                    operands,
                    operators,
                } => {
                    for (index, operand) in operands.iter().enumerate() {
                        if index > 0 {
                            tokens.push(operators[index - 1].text().into());
                        }
                        operand.push_tokens(tokens);
                    }
                }
                TypeExpressionKind::Block {
                    parameters, result, ..
                } => {
                    tokens.push("[".into());
                    for parameter in parameters {
                        tokens.push(":".into());
                        parameter.push_tokens(tokens);
                    }
                    if let Some(result) = result {
                        if !parameters.is_empty() {
                            tokens.push("|".into());
                        }
                        result.push_tokens(tokens);
                    }
                    tokens.push("]".into());
                }
                TypeExpressionKind::Tuple(elements) => {
                    tokens.push("{".into());
                    for (index, element) in elements.iter().enumerate() {
                        if index > 0 {
                            tokens.push(".".into());
                        }
                        element.push_tokens(tokens);
                    }
                    tokens.push("}".into());
                }
                TypeExpressionKind::Parenthesized(inner) => {
                    tokens.push("(".into());
                    inner.push_tokens(tokens);
                    tokens.push(")".into());
                }
            }
        }
    }

    // spec: syntax.type-annotation
    #[test]
    fn every_type_annotation_is_kept() {
        let module = module(indoc! {"
            class Map <[K, V]> new: capacity <Integer> = (
                |
                  size <Integer> ::= 0.
                |
            ) (
                public at: key <K> put: value <V> ^<V> = (
                    | previous <V | Nil> |
                    ^[:each <K> | each] value: key
                )
                public items ^<List[V]> = ( ^Box[Integer] new )
            )
        "});
        let class = &module.root_class;
        assert_eq!(
            type_text(class.type_parameters.as_ref().expect("<[K, V]>")),
            "< [ K , V ] >"
        );
        let Some(MessagePattern::Keyword {
            parts: factory_parts,
            ..
        }) = &class.factory
        else {
            panic!("new:");
        };
        assert_eq!(factory_parts[0].keyword.name, "new");
        assert_eq!(factory_parts[0].parameter.name.name, "capacity");
        assert_eq!(
            type_text(
                factory_parts[0]
                    .parameter
                    .type_annotation
                    .as_ref()
                    .expect("<Integer>")
            ),
            "< Integer >"
        );
        let header_slot = &class.instance_side.header_slots[0];
        assert_eq!(
            type_text(header_slot.type_annotation.as_ref().expect("<Integer>")),
            "< Integer >"
        );
        let methods: Vec<&MethodDeclaration> = class.instance_side.methods().collect();
        let MessagePattern::Keyword { parts, .. } = &methods[0].pattern else {
            panic!("at:put:");
        };
        assert_eq!(parts[1].keyword.name, "put");
        assert_eq!(parts[1].parameter.name.name, "value");
        assert_eq!(
            type_text(parts[1].parameter.type_annotation.as_ref().expect("<V>")),
            "< V >"
        );
        assert_eq!(
            type_text(methods[0].return_type.as_ref().expect("^<V>")),
            "< V >"
        );
        assert!(methods[0].where_clause.is_none());
        let temporary = &methods[0].body.temporaries[0];
        assert_eq!(
            type_text(temporary.type_annotation.as_ref().expect("<V | Nil>")),
            "< V | Nil >"
        );
        let StatementKind::Return(returned) = &methods[0].body.statements[0].kind else {
            panic!("a return");
        };
        let ExpressionKind::Send(value_send) = &returned.kind else {
            panic!("[...] value: key");
        };
        let ExpressionKind::Block(block) = &value_send.receiver.kind else {
            panic!("a block");
        };
        assert_eq!(block.parameters[0].name.name, "each");
        assert_eq!(
            type_text(block.parameters[0].type_annotation.as_ref().expect("<K>")),
            "< K >"
        );
        assert_eq!(
            type_text(methods[1].return_type.as_ref().expect("^<List[V]>")),
            "< List [ V ] >"
        );
        let StatementKind::Return(value) = &methods[1].body.statements[0].kind else {
            panic!("a return");
        };
        let ExpressionKind::Send(send) = &value.kind else {
            panic!("Box[Integer] new");
        };
        assert_eq!(
            type_text(send.receiver.type_arguments.as_ref().expect("[Integer]")),
            "[ Integer ]"
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn an_unannotated_declaration_has_no_annotations() {
        let module = module(indoc! {"
            class Plain new: capacity = Object new (
                | size ::= 0. |
            ) (
                public at: key = ( | previous | ^[:each | each] value: key )
                lazy cache = 1.
            )
        "});
        let class = &module.root_class;
        assert!(class.type_parameters.is_none());
        assert!(class.factory_return_type.is_none());
        assert!(class.factory_where_clause.is_none());
        let superclass = class.superclass.as_ref().expect("Object new");
        assert!(superclass.receiver_type_arguments.is_none());
        assert!(
            class.instance_side.header_slots[0]
                .type_annotation
                .is_none()
        );
        let method = class.instance_side.methods().next().expect("at:");
        let MessagePattern::Keyword { parts, .. } = &method.pattern else {
            panic!("at:");
        };
        assert!(parts[0].parameter.type_annotation.is_none());
        assert!(method.return_type.is_none());
        assert!(method.where_clause.is_none());
        assert!(method.body.temporaries[0].type_annotation.is_none());
        let lazy_slot = class.instance_side.lazy_slots().next().expect("cache");
        assert!(lazy_slot.type_annotation.is_none());
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_binary_parameter_keeps_its_type() {
        let module = module(indoc! {"
            class Number = () (
                public + other <Number> = ( ^self )
            )
        "});
        let method = module.root_class.instance_side.methods().next().expect("+");
        let MessagePattern::Binary {
            selector,
            parameter,
        } = &method.pattern
        else {
            panic!("+");
        };
        assert_eq!(selector.name, "+");
        assert_eq!(parameter.name.name, "other");
        assert_eq!(
            type_text(parameter.type_annotation.as_ref().expect("<Number>")),
            "< Number >"
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_unary_pattern_keeps_its_type_parameters() {
        let source = indoc! {"
            class Lists = () (
                public List[E] = ( ^nil )
                public plain = ( ^nil )
            )
        "};
        let module = module(source);
        let methods: Vec<&MethodDeclaration> = module.root_class.instance_side.methods().collect();
        let MessagePattern::Unary {
            selector,
            type_parameters,
        } = &methods[0].pattern
        else {
            panic!("List[E]");
        };
        assert_eq!(selector.name, "List");
        let type_parameters = type_parameters.as_ref().expect("[E]");
        assert_eq!(type_text(type_parameters), "[ E ]");
        assert_eq!(type_parameters.span.text(source), "[E]");
        let MessagePattern::Unary {
            type_parameters, ..
        } = &methods[1].pattern
        else {
            panic!("plain");
        };
        assert!(type_parameters.is_none());
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_where_clause_is_kept() {
        let source = indoc! {"
            class Reducer = () (
                public reduce: function <[:RE :RE | RE]> ^<RE> where { C <: RE :: arg 1 } = ( ^nil )
            )
        "};
        let module = module(source);
        let method = module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("reduce:");
        let where_clause = method.where_clause.as_ref().expect("where { ... }");
        assert_eq!(where_clause.span.text(source), "where { C <: RE :: arg 1 }");
        let [entry] = where_clause.entries.as_slice() else {
            panic!("one entry");
        };
        assert_eq!(entry.name.name, "C");
        assert_eq!(type_text(entry.bound.as_ref().expect("RE")), "RE");
        assert!(matches!(
            &entry.inference,
            InferenceExpression::Argument { index, argument: None, .. } if index == "1"
        ));
        assert_eq!(
            type_text(method.return_type.as_ref().expect("^<RE>")),
            "< RE >"
        );
        let MessagePattern::Keyword { parts, .. } = &method.pattern else {
            panic!("reduce:");
        };
        assert_eq!(
            type_text(
                parts[0]
                    .parameter
                    .type_annotation
                    .as_ref()
                    .expect("<[:RE :RE | RE]>")
            ),
            "< [ : RE : RE | RE ] >"
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_factory_keeps_its_return_type_and_where_clause() {
        let source = indoc! {"
            class Box new: value <E> ^<Box[E]> where { E <: Object :: arg 1 } = () ()
        "};
        let module = module(source);
        let class = &module.root_class;
        assert_eq!(
            type_text(class.factory_return_type.as_ref().expect("^<Box[E]>")),
            "< Box [ E ] >"
        );
        assert_eq!(
            class
                .factory_where_clause
                .as_ref()
                .expect("where { ... }")
                .span
                .text(source),
            "where { E <: Object :: arg 1 }"
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_lazy_slot_keeps_its_type() {
        let module = module(indoc! {"
            class Cache = () (
                lazy public count <Integer> = 0.
            )
        "});
        let slot = module
            .root_class
            .instance_side
            .lazy_slots()
            .next()
            .expect("count");
        assert_eq!(
            type_text(slot.type_annotation.as_ref().expect("<Integer>")),
            "< Integer >"
        );
    }

    // spec: syntax.type-annotation
    #[test]
    fn a_superclass_receiver_keeps_its_type_arguments() {
        let module = module(indoc! {"
            class List = Collection[E] new () ()
        "});
        let superclass = module
            .root_class
            .superclass
            .as_ref()
            .expect("Collection[E] new");
        assert_eq!(superclass.name().name, "Collection");
        assert_eq!(
            type_text(superclass.receiver_type_arguments.as_ref().expect("[E]")),
            "[ E ]"
        );
    }

    // spec: syntax.type-parameters
    #[test]
    fn a_class_keeps_its_bracketed_type_parameters() {
        let module = module(indoc! {"
            class List[E] = () ()
        "});
        assert_eq!(
            type_text(module.root_class.type_parameters.as_ref().expect("[E]")),
            "[ E ]"
        );
    }
}

#[cfg(test)]
mod selector_span_tests {
    use super::*;
    use indoc::indoc;

    fn module(source: &str) -> Module {
        match crate::parse(source) {
            Ok(module) => module,
            Err(diagnostics) => panic!("parse errors: {diagnostics:#?}"),
        }
    }

    /// The texts of the source the first statement's send's selector spans
    /// cover, in a one-class module whose one method holds `body`.
    fn first_send_selector_texts(body: &str) -> Vec<String> {
        let source = format!("class C = () (\n    public m = ( {body} )\n)\n");
        let module = module(&source);
        let method = module.root_class.instance_side.methods().next().expect("m");
        let StatementKind::Expression(expression) = &method.body.statements[0].kind else {
            panic!("an expression statement");
        };
        let ExpressionKind::Send(send) = &expression.kind else {
            panic!("a send");
        };
        send.message
            .selector_spans
            .iter()
            .map(|span| span.text(&source).to_string())
            .collect()
    }

    #[test]
    fn a_keyword_send_keeps_each_keyword_s_span() {
        assert_eq!(first_send_selector_texts("a at: 1 put: 2"), ["at:", "put:"]);
    }

    #[test]
    fn a_unary_and_a_binary_send_keep_their_selector_s_span() {
        assert_eq!(first_send_selector_texts("a foo"), ["foo"]);
        assert_eq!(first_send_selector_texts("a + b"), ["+"]);
        assert_eq!(first_send_selector_texts("a - 1"), ["-"]);
    }

    #[test]
    fn every_message_of_a_cascade_keeps_its_selector_s_spans() {
        let source = indoc! {"
            class C = () (
                public m = ( a foo; bar: 1; + 2; baz )
            )
        "};
        let module = module(source);
        let method = module.root_class.instance_side.methods().next().expect("m");
        let StatementKind::Expression(expression) = &method.body.statements[0].kind else {
            panic!("an expression statement");
        };
        let ExpressionKind::Cascade(cascade) = &expression.kind else {
            panic!("a cascade");
        };
        let texts: Vec<Vec<&str>> = std::iter::once(&cascade.first)
            .chain(&cascade.rest)
            .map(|message| {
                message
                    .selector_spans
                    .iter()
                    .map(|span| span.text(source))
                    .collect()
            })
            .collect();
        assert_eq!(texts, [vec!["foo"], vec!["bar:"], vec!["+"], vec!["baz"]]);
    }

    #[test]
    fn a_clause_message_keeps_its_selector_s_spans() {
        let source = indoc! {"
            class C = S x: 1 y: 2 ( ) ( )
        "};
        let module = module(source);
        let superclass = module.root_class.superclass.as_ref().expect("S x: 1 y: 2");
        let texts: Vec<&str> = superclass.messages[0]
            .selector_spans
            .iter()
            .map(|span| span.text(source))
            .collect();
        assert_eq!(texts, ["x:", "y:"]);
    }
}

#[cfg(test)]
mod double_bar_selector_tests {
    use super::*;
    use indoc::{formatdoc, indoc};

    fn parsed(source: &str) -> Module {
        match crate::parse(source) {
            Ok(module) => module,
            Err(diagnostics) => panic!("parse errors: {diagnostics:#?}"),
        }
    }

    /// The source of a one-class module whose one method's body is `body`.
    fn with_body(body: &str) -> String {
        formatdoc! {"
            class C = () (
              public m = ( {body} )
            )
        "}
    }

    /// The first statement of the module's first method.
    fn first_statement(module: &Module) -> &Expression {
        let method = module.root_class.instance_side.methods().next().expect("m");
        match &method.body.statements[0].kind {
            StatementKind::Expression(expression) | StatementKind::Return(expression) => expression,
        }
    }

    /// The selector and the text its spans cover of the send `body` is.
    fn binary_send(body: &str) -> (Selector, Vec<String>, usize) {
        let source = with_body(body);
        let module = parsed(&source);
        let ExpressionKind::Send(send) = &first_statement(&module).kind else {
            panic!("a send");
        };
        let texts = send
            .message
            .selector_spans
            .iter()
            .map(|span| span.text(&source).to_string())
            .collect();
        (
            send.message.selector.clone(),
            texts,
            send.message.arguments.len(),
        )
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.binary-operator
    #[test]
    fn a_double_bar_and_the_special_characters_touching_it_are_one_selector() {
        for selector in [
            "|||", "||>", "||=", "||<", "||||", "||<=", "|||>", "||//", "||,",
        ] {
            let (selector_read, spans, arguments) = binary_send(&format!("a {selector} b"));
            assert_eq!(
                selector_read,
                Selector::Binary(selector.to_string()),
                "{selector}"
            );
            assert_eq!(spans, [selector], "{selector}");
            assert_eq!(arguments, 1, "{selector}");
        }
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.binary-operator
    #[test]
    fn a_double_bar_alone_and_a_sign_after_it_stay_apart() {
        let (selector_read, _, _) = binary_send("a || b");
        assert_eq!(selector_read, Selector::Binary("||".to_string()));
        // `-` is no special character: `||-1` is `||` and the number `-1`.
        let source = with_body("a ||-1");
        let module = parsed(&source);
        let ExpressionKind::Send(send) = &first_statement(&module).kind else {
            panic!("a send");
        };
        assert_eq!(send.message.selector, Selector::Binary("||".to_string()));
        assert!(matches!(
            send.message.arguments[0].kind,
            ExpressionKind::Literal(Literal::Integer { .. })
        ));
    }

    // spec: syntax.double-bar-selector
    #[test]
    fn a_double_bar_with_whitespace_or_a_comment_before_what_follows_is_two_selectors() {
        for body in [
            "a || > b",
            "a ||(* c *)> b",
            "a || | b",
            "a |||  > b",
            "a ||<: b",
        ] {
            assert!(
                crate::parse(&with_body(body)).is_err(),
                "`{body}` parsed as one send"
            );
        }
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.precedence
    #[test]
    fn a_joined_selector_binds_as_a_binary_message() {
        // `a foo ||| b bar + c` is `((a foo) ||| (b bar)) + c`.
        let source = with_body("a foo ||| b bar + c");
        let module = parsed(&source);
        let ExpressionKind::Send(outer) = &first_statement(&module).kind else {
            panic!("a send");
        };
        assert_eq!(outer.message.selector, Selector::Binary("+".to_string()));
        let ExpressionKind::Send(inner) = &outer.receiver.kind else {
            panic!("the joined send");
        };
        assert_eq!(inner.message.selector, Selector::Binary("|||".to_string()));
        // A keyword message's argument takes it as a binary message.
        let source = with_body("a at: b ||> c put: d");
        let module = parsed(&source);
        let ExpressionKind::Send(send) = &first_statement(&module).kind else {
            panic!("a send");
        };
        assert_eq!(
            send.message.selector,
            Selector::Keyword("at:put:".to_string())
        );
        let ExpressionKind::Send(argument) = &send.message.arguments[0].kind else {
            panic!("the joined send");
        };
        assert_eq!(
            argument.message.selector,
            Selector::Binary("||>".to_string())
        );
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.cascade
    #[test]
    fn a_cascade_s_binary_message_joins_its_selector() {
        let source = with_body("a foo; ||| b; ||= c");
        let module = parsed(&source);
        let ExpressionKind::Cascade(cascade) = &first_statement(&module).kind else {
            panic!("a cascade");
        };
        let selectors: Vec<&Selector> = cascade
            .rest
            .iter()
            .map(|message| &message.selector)
            .collect();
        assert_eq!(
            selectors,
            [
                &Selector::Binary("|||".to_string()),
                &Selector::Binary("||=".to_string())
            ]
        );
        assert_eq!(cascade.rest[0].selector_spans[0].text(&source), "|||");
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.message-pattern
    #[test]
    fn a_binary_method_pattern_joins_its_selector() {
        let source = indoc! {"
            class C = () (
              public ||| other = ( ^other )
              ||> other = ( ^other )
              protected ||= other <Object> ^<Object> = ( ^other )
            ) : (
              ||| other = ( ^other )
            )
        "};
        let module = parsed(source);
        let selectors: Vec<&str> = module
            .root_class
            .instance_side
            .methods()
            .chain(
                module
                    .root_class
                    .class_side
                    .as_ref()
                    .expect("a class side")
                    .methods(),
            )
            .map(|method| match &method.pattern {
                MessagePattern::Binary { selector, .. } => {
                    assert_eq!(selector.span.text(source), selector.name);
                    selector.name.as_str()
                }
                other => panic!("a binary pattern, found {other:?}"),
            })
            .collect();
        assert_eq!(selectors, ["|||", "||>", "||=", "|||"]);
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.inheritance-clause
    #[test]
    fn a_superclass_clause_s_binary_message_joins_its_selector() {
        let module = parsed("class C = S ||| 1 ( ) ( )\n");
        let superclass = module.root_class.superclass.as_ref().expect("S ||| 1");
        assert_eq!(
            superclass.messages[0].selector,
            Selector::Binary("|||".to_string())
        );
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.where-clause
    #[test]
    fn a_where_clause_s_message_form_joins_its_selector() {
        let source = indoc! {"
            class C = () (
              public m: x ^<R> where { R:: ||| message of (arg 1) } = ( ^x )
            )
        "};
        let module = parsed(source);
        let method = module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("m:");
        let entry = &method
            .where_clause
            .as_ref()
            .expect("a where clause")
            .entries[0];
        let InferenceExpression::Message {
            selector,
            selector_spans,
            ..
        } = &entry.inference
        else {
            panic!("the message form, found {:?}", entry.inference);
        };
        assert_eq!(selector, &Selector::Binary("|||".to_string()));
        assert_eq!(selector_spans[0].text(source), "|||");
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.slot-section
    #[test]
    fn simultaneous_slots_keep_their_delimiters_beside_a_joined_selector() {
        let source = indoc! {"
            class C = (
              || a = 1. b = a ||| a. ||
              a ||| b.
            ) (
              public m = ( || x = 1. || ^x ||| x )
            )
        "};
        let module = parsed(source);
        let slots: Vec<_> = module.root_class.instance_side.slots().collect();
        assert_eq!(slots.len(), 2);
        assert!(slots.iter().all(|slot| slot.simultaneous));
        let Some(Expression {
            kind: ExpressionKind::Send(initializer),
            ..
        }) = &slots[1].initializer
        else {
            panic!("`a ||| a`");
        };
        assert_eq!(
            initializer.message.selector,
            Selector::Binary("|||".to_string())
        );
        let method = module.root_class.instance_side.methods().next().expect("m");
        assert_eq!(method.body.temporaries.len(), 1);
        assert!(method.body.temporaries[0].simultaneous);
        let StatementKind::Return(Expression {
            kind: ExpressionKind::Send(send),
            ..
        }) = &method.body.statements[0].kind
        else {
            panic!("`^x ||| x`");
        };
        assert_eq!(send.message.selector, Selector::Binary("|||".to_string()));
    }

    // spec: syntax.double-bar-selector
    // spec: syntax.slot-section
    // spec: syntax.code-body
    #[test]
    fn a_code_body_that_begins_with_three_bars_is_refused() {
        // A code body begins with its slot section, where `||` is a
        // delimiter: `|||` is `||`, an empty section, and a `|` no
        // statement begins with.
        for body in ["||| a", "|||"] {
            assert!(crate::parse(&with_body(body)).is_err(), "`{body}` parsed");
        }
    }

    // spec: lex.symbol
    // spec: syntax.double-bar-selector
    #[test]
    fn a_symbol_spells_a_joined_selector() {
        let source = with_body("#|||");
        let module = parsed(&source);
        let ExpressionKind::Literal(Literal::Symbol { value, .. }) = &first_statement(&module).kind
        else {
            panic!("a symbol");
        };
        assert_eq!(value, "|||");
    }
}
