//! The canonical type grammar (`docs/spec/language/grammar.md`, "Type
//! annotations"): types, type arguments, type parameters and where
//! clauses, each parsed into its node. A type has no meaning
//! (`r[syntax.type-annotation]`); the tree keeps it for the printer and
//! the later type checker. NewspeakNext writes a tuple type in brackets
//! and a block type in braces, as their values are written, a bound after
//! `satisfies` where Newspeak3 writes `<:`, and closes at the token `>`
//! alone (`r[syntax.next.type]`, `r[syntax.next.type-parameters]`,
//! `r[syntax.next.where-clause]`, `r[syntax.next.closing-angle]`); its
//! refusals name its own rules where its productions differ.

use super::Parser;
use crate::ast::*;
use crate::span::Span;
use crate::token::{Token, TokenKind};

/// The rules the refusals of this module name.
const TYPE: &str = "syntax.type";
const TYPE_PARAMETERS: &str = "syntax.type-parameters";
const WHERE_CLAUSE: &str = "syntax.where-clause";
const NEXT_TYPE: &str = "syntax.next.type";
const NEXT_TYPE_PARAMETERS: &str = "syntax.next.type-parameters";
const NEXT_WHERE_CLAUSE: &str = "syntax.next.where-clause";
pub(super) const NEXT_CLOSING_ANGLE: &str = "syntax.next.closing-angle";
pub(super) const NESTING_LIMIT: &str = "syntax.nesting-limit";

impl<'a> Parser<'a> {
    /// `type → "<" typeExpr closingAngle` when the cursor is at a `<`, else `None`
    /// and nothing consumed. A type that is not one is refused, and the
    /// rest of it skipped up to its `>`.
    pub(super) fn take_type(&mut self) -> Option<TypeAnnotation> {
        if !self.at_kind(TokenKind::LessThan) {
            return None;
        }
        let open = self.bump().span;
        let inside = self.position;
        let Some((expression, _)) = self.parse_type_expression(false) else {
            // Skipped from the start, so that each group the refused part
            // opened is skipped whole.
            self.position = inside;
            self.skip_rest_of_type();
            return None;
        };
        let close = match self.take_closing_angle() {
            Some(close) => Some(close),
            None => {
                let token = self.current();
                let message = self.unclosed_angle_message("type", || {
                    format!(
                        "expected `>` to close the type, found {}: a type holds one type \
                         expression",
                        self.found(token)
                    )
                });
                self.push_refusal(
                    token.span,
                    &message,
                    self.dialect.rule_of(TYPE, NEXT_CLOSING_ANGLE),
                );
                self.skip_rest_of_type()
            }
        };
        let end = close.unwrap_or(expression.span);
        Some(TypeAnnotation {
            expression,
            delimiters: Delimiters { open, close },
            span: open.merge(end),
        })
    }

    /// After a refusal inside a type, what is left of it up to the `>`
    /// that closes it, each nested `<…>` and bracketed group whole; the
    /// `>` is consumed and its span answered. The skip never runs past a
    /// declaration boundary (`=`, `::=`), a closer the type did not open,
    /// a member's head where the recovery reads one
    /// (`Parser::member_bounds_refused_type`), a body's opening bracket
    /// for the editor (`Parser::body_ends_refused_type`) or the end of
    /// input, so that a malformed type leaves the declaration around it to
    /// its owner. The skeleton's bounds are asked only outside every group
    /// the type owns (`Parser::type_owns_group_at_cursor`), whose closer
    /// is the type's. Where the recovery reads lost closers, a `>` inside
    /// type arguments' brackets the skip opened, no `<` open inside them,
    /// closes the type whose `]` was lost -- `<List[Integer> | ^{ :e
    /// <List[Integer> | e }` holds two types, never one up to the
    /// closure's `}`.
    fn skip_rest_of_type(&mut self) -> Option<Span> {
        let mut angles: u32 = 0;
        // Each group the skip opened, by its closer, whether it is a
        // type's (`Parser::type_group`), and how many `<` are open inside
        // it.
        let mut expected_closers: Vec<(TokenKind, bool, u32)> = Vec::new();
        // How many of them are a type's, counted rather than searched: a
        // skip that runs on through a text of groups opened and never
        // closed would search them all at every token.
        let mut type_groups_open: usize = 0;
        loop {
            if self.at_closing_angle() && expected_closers.is_empty() {
                let close = self.take_closing_angle();
                if angles == 0 {
                    return close;
                }
                angles -= 1;
                continue;
            }
            if self.at_closing_angle() && self.recovers_lost_closers() {
                match expected_closers.last_mut() {
                    Some((_, _, inner)) if *inner > 0 => *inner -= 1,
                    Some((TokenKind::RightBracket, type_group, _)) => {
                        // The type arguments' `]` was lost.
                        if *type_group {
                            type_groups_open -= 1;
                        }
                        expected_closers.pop();
                        continue;
                    }
                    _ => {}
                }
            }
            let kind = self.peek();
            // A closer of a type's group the skip opened is the type's,
            // never a side's before a class side's `:`, and nothing inside
            // such a group is a member: the bounds below are asked only
            // outside every group of the type's.
            let closes_type_group = expected_closers
                .last()
                .is_some_and(|(closer, type_group, _)| *closer == kind && *type_group);
            if !closes_type_group
                && type_groups_open == 0
                && (self.member_bounds_refused_type()
                    || self.type_ended_before_cursor()
                    || self.body_ends_refused_type())
            {
                return None;
            }
            match kind {
                TokenKind::EndOfInput | TokenKind::Equals | TokenKind::ColonColonEquals => {
                    return None;
                }
                TokenKind::LessThan => {
                    angles += 1;
                    if let Some((_, _, inner)) = expected_closers.last_mut() {
                        *inner += 1;
                    }
                }
                TokenKind::LeftBracket | TokenKind::LeftBrace | TokenKind::LeftParenthesis => {
                    let closer = match kind {
                        TokenKind::LeftBracket => TokenKind::RightBracket,
                        TokenKind::LeftBrace => TokenKind::RightBrace,
                        _ => TokenKind::RightParenthesis,
                    };
                    let type_group =
                        self.recovers_lost_closers() && self.type_owns_group_at_cursor();
                    type_groups_open += usize::from(type_group);
                    expected_closers.push((closer, type_group, 0));
                }
                TokenKind::RightBracket | TokenKind::RightBrace | TokenKind::RightParenthesis => {
                    if expected_closers.last().map(|(closer, _, _)| *closer) != Some(kind) {
                        return None;
                    }
                    if let Some((_, true, _)) = expected_closers.pop() {
                        type_groups_open -= 1;
                    }
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// `typeExpr → typeTerm [("|" | ";" | "/") typeExpr]`, its operands
    /// kept in one list. With `setter_end`, the expression may end in a
    /// setter keyword that stands for its last type primary's name and the
    /// `::` after it (`r[syntax.where-clause]`, `setterBound`); the answer
    /// says whether it did.
    pub(super) fn parse_type_expression(
        &mut self,
        setter_end: bool,
    ) -> Option<(TypeExpression, bool)> {
        let mut operands = Vec::new();
        let mut operators = Vec::new();
        let mut ended_by_setter = false;
        let end = if setter_end {
            TermEnd::Setter
        } else {
            TermEnd::Plain
        };
        loop {
            let (term, setter) = self.parse_type_term(end)?;
            operands.push(term);
            if setter {
                ended_by_setter = true;
                break;
            }
            let operator = match self.peek() {
                TokenKind::Bar => TypeOperator::Bar,
                TokenKind::Semicolon => TypeOperator::Semicolon,
                TokenKind::BinarySelector if self.text(self.current()) == "/" => {
                    TypeOperator::Slash
                }
                _ => break,
            };
            self.bump();
            operators.push(operator);
        }
        if operators.is_empty() {
            let operand = operands.pop()?;
            return Some((operand, ended_by_setter));
        }
        let first = operands.first()?.span;
        let last = operands.last()?.span;
        Some((
            TypeExpression {
                kind: TypeExpressionKind::Combined {
                    operands,
                    operators,
                },
                comments: Vec::new(),
                span: first.merge(last),
            },
            ended_by_setter,
        ))
    }

    /// `typeTerm → typeFactor typePrimary*`; with `TermEnd::Setter`, also
    /// `setterTerm → setterKeyword | typeFactor typePrimary* setterKeyword`,
    /// with `TermEnd::Keyword` the same with a keyword. The answer says
    /// whether the term ended in such a keyword.
    fn parse_type_term(&mut self, end: TermEnd) -> Option<(TypeExpression, bool)> {
        let ending = match end {
            TermEnd::Plain => None,
            TermEnd::Setter => Some(TokenKind::SetterKeyword),
            TermEnd::Keyword => Some(TokenKind::Keyword),
        };
        let at_ending = |parser: &Self| ending.is_some_and(|kind| parser.at_kind(kind));
        if at_ending(self) {
            let primary = self.keyword_primary();
            let span = primary.name.span;
            return Some((primary_expression(primary, span), true));
        }
        let factor = self.parse_type_factor()?;
        let mut operators = Vec::new();
        let mut ended_by_keyword = false;
        loop {
            if self.at_name() {
                operators.push(self.parse_type_primary()?);
            } else if at_ending(self) {
                operators.push(self.keyword_primary());
                ended_by_keyword = true;
                break;
            } else {
                break;
            }
        }
        let Some(last) = operators.last() else {
            return Some((factor, ended_by_keyword));
        };
        let end = primary_span(last);
        let span = factor.span.merge(end);
        Some((
            TypeExpression {
                kind: TypeExpressionKind::Term {
                    factor: Box::new(factor),
                    operators,
                },
                comments: Vec::new(),
                span,
            },
            ended_by_keyword,
        ))
    }

    /// The type primary a setter keyword `B::` or a keyword `B:` spells,
    /// its name `B`; the `::` is the where clause entry's, the `:` the
    /// next block parameter's.
    fn keyword_primary(&mut self) -> TypePrimary {
        let token = self.bump();
        let name = self.text(token).trim_end_matches(':');
        let colons = if token.kind == TokenKind::SetterKeyword {
            2
        } else {
            1
        };
        TypePrimary {
            name: Identifier {
                name: name.to_string(),
                span: Span::new(token.span.start, token.span.end - colons),
            },
            arguments: None,
        }
    }

    /// `typeFactor → typePrimary | blockType | tupleType | "(" typeExpr ")"`,
    /// each nesting counted against the depth limit; the block type and
    /// the tuple type in the dialect's brackets of a block and a tuple.
    fn parse_type_factor(&mut self) -> Option<TypeExpression> {
        if self.at_name() {
            let primary = self.parse_type_primary()?;
            let span = primary_span(&primary);
            return Some(primary_expression(primary, span));
        }
        if !matches!(
            self.peek(),
            TokenKind::LeftBracket | TokenKind::LeftBrace | TokenKind::LeftParenthesis
        ) {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!(
                    "expected a type -- a name, a block type, a tuple type or a type in \
                     parentheses -- found {}",
                    self.found(token)
                ),
                TYPE,
            );
            return None;
        }
        if !self.enter_type() {
            return None;
        }
        let brackets = self.dialect.brackets();
        let factor = match self.peek() {
            kind if kind == brackets.block.open => self.parse_block_type(),
            kind if kind == brackets.tuple.open => self.parse_tuple_type(),
            _ => self.parse_parenthesized_type(),
        };
        self.leave();
        factor
    }

    /// Enters a nested type, as `Parser::enter` does a primary; refused
    /// past the nesting limit, the parser then stopping at the next
    /// structural token.
    fn enter_type(&mut self) -> bool {
        if self.enter() {
            return true;
        }
        self.leave();
        let token = self.current();
        self.push_refusal(token.span, "type nested too deeply", NESTING_LIMIT);
        self.skip_to_structural();
        false
    }

    /// `blockType → "[" (nonEmptyBlockArgList | [blockReturnType]) "]"`,
    /// in braces in NewspeakNext. There a `:` or `|` after which no type
    /// begins, and a block type's first type, are read only where one
    /// begins, as the reference parser's optional parts backtrack to the
    /// closing brace, whose label is NewspeakNext's own
    /// (`r[syntax.next.type]`); a type that begins either derives or
    /// throws a label of its own, but for a parameter list whose last
    /// type ends in a keyword no type follows, which derives nothing and
    /// gives way to the closing brace, expected at the list's first `:`.
    fn parse_block_type(&mut self) -> Option<TypeExpression> {
        let bracket = self.dialect.brackets().block;
        let backtracks = self.dialect == Dialect::NewspeakNext;
        let close_expected = format!("`{}` to close the block type", bracket.close_text);
        let refused_close = |parser: &mut Self| {
            parser.expect_in_type(
                bracket.close,
                &close_expected,
                parser.dialect.rule_of(TYPE, NEXT_TYPE),
            )
        };
        let open = self.bump().span;
        let mut parameters = Vec::new();
        let mut colons_in_keywords = Vec::new();
        let mut result = None;
        let parameter_follows =
            |parser: &Self| !backtracks || parser.term_begins_at(parser.position + 1);
        if self.at_kind(TokenKind::Colon) && parameter_follows(self) {
            let first_colon = self.current();
            let mut colon_in_keyword = false;
            loop {
                if colon_in_keyword {
                    if backtracks && !self.term_begins_at(self.position) {
                        self.push_refusal(
                            first_colon.span,
                            &format!(
                                "expected {close_expected}, found {}",
                                self.found(first_colon)
                            ),
                            NEXT_TYPE,
                        );
                        return None;
                    }
                } else if self.at_kind(TokenKind::Colon) && parameter_follows(self) {
                    self.bump();
                } else {
                    break;
                }
                let (parameter, ended_by_keyword) = self.parse_type_term(TermEnd::Keyword)?;
                parameters.push(parameter);
                colons_in_keywords.push(colon_in_keyword);
                colon_in_keyword = ended_by_keyword;
            }
            if self.at_kind(TokenKind::Bar)
                && (!backtracks || self.type_begins_at(self.position + 1))
            {
                self.bump();
                result = Some(Box::new(self.parse_type_expression(false)?.0));
            }
        } else if (backtracks && self.type_begins_at(self.position))
            || (!backtracks && !self.at_kind(bracket.close))
        {
            result = Some(Box::new(self.parse_type_expression(false)?.0));
        }
        let close = refused_close(self)?;
        Some(TypeExpression {
            kind: TypeExpressionKind::Block {
                parameters,
                colons_in_keywords,
                result,
            },
            comments: Vec::new(),
            span: open.merge(close),
        })
    }

    /// `tupleType → "{" [typeExpr ("." typeExpr)*] "}"`, in brackets in
    /// NewspeakNext, where its first type is read only where one begins,
    /// as in a block type (`Parser::parse_block_type`).
    fn parse_tuple_type(&mut self) -> Option<TypeExpression> {
        let bracket = self.dialect.brackets().tuple;
        let open = self.bump().span;
        let mut elements = Vec::new();
        let first_follows = match self.dialect {
            Dialect::Newspeak3 => !self.at_kind(bracket.close),
            Dialect::NewspeakNext => self.type_begins_at(self.position),
        };
        if first_follows {
            loop {
                elements.push(self.parse_type_expression(false)?.0);
                if !self.eat(TokenKind::Dot) {
                    break;
                }
            }
        }
        let close = self.expect_in_type(
            bracket.close,
            &format!("`{}` to close the tuple type", bracket.close_text),
            self.dialect.rule_of(TYPE, NEXT_TYPE),
        )?;
        Some(TypeExpression {
            kind: TypeExpressionKind::Tuple(elements),
            comments: Vec::new(),
            span: open.merge(close),
        })
    }

    /// The refusal's message where `>` must close `what` and none stands
    /// at the cursor: in NewspeakNext a binary selector that begins with
    /// `>` -- `>>`, `>=`, `>|` -- is named as written, with the closing
    /// `>` written apart (`r[syntax.next.closing-angle]`); `otherwise`
    /// anywhere else.
    pub(super) fn unclosed_angle_message(
        &self,
        what: &str,
        otherwise: impl FnOnce() -> String,
    ) -> String {
        let token = self.current();
        let text = self.text(token);
        match text.strip_prefix('>') {
            Some(rest)
                if self.dialect == Dialect::NewspeakNext
                    && token.kind == TokenKind::BinarySelector =>
            {
                format!(
                    "`{text}` closes no {what} in NewspeakNext, whose closing `>` stands \
                     apart: write `> {rest}`"
                )
            }
            _ => otherwise(),
        }
    }

    /// Whether a type expression begins at token `position`: a name, a
    /// block type's or a tuple type's opening bracket or a parenthesis.
    fn type_begins_at(&self, position: usize) -> bool {
        self.tokens.get(position).is_some_and(|token| {
            super::is_name(token.kind)
                || matches!(
                    token.kind,
                    TokenKind::LeftBracket | TokenKind::LeftBrace | TokenKind::LeftParenthesis
                )
        })
    }

    /// Whether a block type's argument type begins at token `position`: a
    /// type, or a keyword that spells its name and the next `:`.
    fn term_begins_at(&self, position: usize) -> bool {
        self.type_begins_at(position)
            || self
                .tokens
                .get(position)
                .is_some_and(|token| token.kind == TokenKind::Keyword)
    }

    /// `"(" typeExpr ")"`.
    fn parse_parenthesized_type(&mut self) -> Option<TypeExpression> {
        let open = self.bump().span;
        let (inner, _) = self.parse_type_expression(false)?;
        let close =
            self.expect_in_type(TokenKind::RightParenthesis, "`)` to close the type", TYPE)?;
        Some(TypeExpression {
            kind: TypeExpressionKind::Parenthesized(Box::new(inner)),
            comments: Vec::new(),
            span: open.merge(close),
        })
    }

    /// `typePrimary → name [typeArguments]`, the cursor at the name, which
    /// may be a reserved word (`r[syntax.reserved-word]`).
    fn parse_type_primary(&mut self) -> Option<TypePrimary> {
        let name = self.identifier();
        let arguments = if self.at_kind(TokenKind::LeftBracket) {
            Some(self.parse_type_arguments()?)
        } else {
            None
        };
        Some(TypePrimary { name, arguments })
    }

    /// `typeArguments` when the cursor is at a `[`, else `None` and nothing
    /// consumed. Refused type arguments are skipped up to their `]`.
    pub(super) fn take_type_arguments(&mut self) -> Option<TypeArguments> {
        if !self.at_kind(TokenKind::LeftBracket) {
            return None;
        }
        let inside = self.position + 1;
        let arguments = self.parse_type_arguments();
        if arguments.is_none() {
            self.position = inside;
            self.skip_rest_of_brackets();
        }
        arguments
    }

    /// After a refusal inside brackets, what is left of them up to and with
    /// the `]` that closes them.
    fn skip_rest_of_brackets(&mut self) {
        let before = self.position;
        if self.skip_balanced(&[TokenKind::RightBracket]) || self.position == before {
            self.eat(TokenKind::RightBracket);
        }
    }

    /// `typeArguments → "[" typeExpr ("," typeExpr)* "]"`, the cursor at
    /// the `[`.
    fn parse_type_arguments(&mut self) -> Option<TypeArguments> {
        if !self.enter_type() {
            return None;
        }
        let arguments = self.parse_type_arguments_inner();
        self.leave();
        arguments
    }

    fn parse_type_arguments_inner(&mut self) -> Option<TypeArguments> {
        let open = self.bump().span;
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.parse_type_expression(false)?.0);
            if !self.at_comma() {
                break;
            }
            self.bump();
        }
        let close = self.expect_in_type(
            TokenKind::RightBracket,
            "`]` to close the type arguments",
            TYPE,
        )?;
        Some(TypeArguments {
            arguments,
            span: open.merge(close),
        })
    }

    /// The rule a refusal in a class's type parameters names: its own
    /// in NewspeakNext, whose type parameters take `satisfies`.
    fn type_parameters_rule(&self) -> &'static str {
        self.dialect.rule_of(TYPE_PARAMETERS, NEXT_TYPE_PARAMETERS)
    }

    /// The rule a refusal in a where clause names: its own in
    /// NewspeakNext, whose where clause takes `satisfies`.
    fn where_clause_rule(&self) -> &'static str {
        self.dialect.rule_of(WHERE_CLAUSE, NEXT_WHERE_CLAUSE)
    }

    /// How the dialect writes a bound's operator: Newspeak3's mixin
    /// operator `<:`, NewspeakNext's word `satisfies`
    /// (`r[syntax.next.type-parameters]`).
    fn bound_word(&self) -> &'static str {
        match self.dialect {
            Dialect::Newspeak3 => "<:",
            Dialect::NewspeakNext => "satisfies",
        }
    }

    /// Whether a bound's operator stands at the cursor, after a type
    /// parameter's or a where clause entry's name: Newspeak3's token
    /// `<:`, NewspeakNext's identifier `satisfies`, which only that
    /// place makes the word (`r[syntax.next.unreserved-word]`).
    fn at_bound_word(&self) -> bool {
        match self.dialect {
            Dialect::Newspeak3 => self.at_kind(TokenKind::MixinOperator),
            Dialect::NewspeakNext => self.at_word("satisfies"),
        }
    }

    /// Consumes the bound's operator at the cursor, if one stands there.
    fn take_bound_word(&mut self) -> bool {
        let found = self.at_bound_word();
        if found {
            self.bump();
        }
        found
    }

    fn at_comma(&self) -> bool {
        self.at_kind(TokenKind::BinarySelector) && self.text(self.current()) == ","
    }

    /// The token of `kind` that closes a part of a type, or a refusal
    /// naming `what` was expected.
    fn expect_in_type(&mut self, kind: TokenKind, what: &str, rule: &'static str) -> Option<Span> {
        if let Some(token) = self.eat_token(kind) {
            return Some(token.span);
        }
        let token = self.current();
        self.push_refusal(
            token.span,
            &format!("expected {what}, found {}", self.found(token)),
            rule,
        );
        None
    }

    /// A class's type parameters after its name, in either form, or
    /// `None` without any (`classTypeParameters`): §6's `<[K, V]>`, names
    /// only, or the canonical `[E <: Bound, …]`. A class takes one form at
    /// most.
    pub(super) fn take_class_type_parameters(&mut self) -> Option<TypeParameters> {
        let angled = if self.at_kind(TokenKind::LessThan) && self.peek2() == TokenKind::LeftBracket
        {
            Some(self.parse_angled_type_parameters())
        } else {
            None
        };
        if self.at_kind(TokenKind::LeftBracket) {
            let start = self.current().span;
            let skipped = self.checkpoint();
            let bracketed = self.parse_bracketed_type_parameters();
            if angled.is_some() {
                // `classTypeParameters` is optional once: after `<[K]>` no
                // message pattern begins at the `[` and the declaration's
                // `"="^syntax.class-declaration` throws there, before
                // anything in the second list is read.
                self.drop_diagnostics_since(skipped);
                self.push_refusal(
                    start.merge(self.previous_span()),
                    &format!(
                        "a class takes its type parameters in one form, `<[K, V]>` or `[E {} \
                         Bound]`, not both",
                        self.bound_word()
                    ),
                    self.dialect
                        .rule_of("syntax.class-declaration", "syntax.next.class-declaration"),
                );
            } else {
                return Some(bracketed);
            }
        }
        angled
    }

    /// §6's `"<" "[" name ("," name)* "]" ">"`, the cursor at its `<`.
    fn parse_angled_type_parameters(&mut self) -> TypeParameters {
        let open = self.bump().span; // `<`
        self.bump(); // `[`
        let rule = self.type_parameters_rule();
        let parameters = self.parse_type_parameter_names(
            &format!(
                "§6's type parameters, `<[K, V]>`, are names only: a bound is written in the \
                 form `[E {} Bound]`",
                self.bound_word()
            ),
            rule,
        );
        self.expect_in_type(
            TokenKind::RightBracket,
            "`]` to close the type parameters",
            rule,
        );
        let close = match self.take_closing_angle() {
            Some(close) => close,
            None => {
                let token = self.current();
                let message = self.unclosed_angle_message("type parameters", || {
                    format!(
                        "expected `>` to close the type parameters, found {}",
                        self.found(token)
                    )
                });
                self.push_refusal(
                    token.span,
                    &message,
                    self.dialect.rule_of(TYPE_PARAMETERS, NEXT_CLOSING_ANGLE),
                );
                self.previous_span()
            }
        };
        TypeParameters {
            form: TypeParameterForm::Angled,
            parameters,
            span: open.merge(close),
        }
    }

    /// `typeParameterDecl → "[" typeParameter ("," typeParameter)* "]"`,
    /// `typeParameter → name ["<:" typeExpr]`, `name ["satisfies"
    /// typeExpr]` in NewspeakNext, the cursor at the `[`.
    fn parse_bracketed_type_parameters(&mut self) -> TypeParameters {
        let rule = self.type_parameters_rule();
        let open = self.bump().span;
        let mut parameters = Vec::new();
        loop {
            let name = self.declared_identifier("name a type parameter", rule);
            let bound = if self.take_bound_word() {
                let bound = self.parse_type_expression(false).map(|(bound, _)| bound);
                if bound.is_none() {
                    self.skip_rest_of_brackets();
                    break;
                }
                bound
            } else {
                None
            };
            parameters.extend(name.map(|name| TypeParameter { name, bound }));
            if !self.at_comma() {
                break;
            }
            self.bump();
        }
        let close = self
            .expect_in_type(
                TokenKind::RightBracket,
                "`]` to close the type parameters",
                rule,
            )
            .unwrap_or_else(|| self.previous_span());
        TypeParameters {
            form: TypeParameterForm::Bracketed,
            parameters,
            span: open.merge(close),
        }
    }

    /// `selectorTypeParameters → "[" name ("," name)* "]"` after a unary
    /// pattern's selector, the cursor at the `[`: names only.
    pub(super) fn parse_selector_type_parameters(&mut self) -> TypeParameters {
        let open = self.bump().span;
        // Every refusal here is named by the type arguments' label: the
        // generic keyword pattern, tried before the unary one, reads the
        // same `[` as type arguments, and wherever these names fail, the
        // type arguments throw their label first (`r[syntax.peg]`,
        // decision 36).
        let parameters = self.parse_type_parameter_names(
            "a selector's type parameters are names only and take no bound",
            TYPE,
        );
        let close = self
            .expect_in_type(
                TokenKind::RightBracket,
                "`]` to close the type parameters",
                TYPE,
            )
            .unwrap_or_else(|| self.previous_span());
        TypeParameters {
            form: TypeParameterForm::Bracketed,
            parameters,
            span: open.merge(close),
        }
    }

    /// `name ("," name)*`, a bound after a name refused with
    /// `bound_refused` and skipped, each refusal under `rule`.
    fn parse_type_parameter_names(
        &mut self,
        bound_refused: &str,
        rule: &'static str,
    ) -> Vec<TypeParameter> {
        let mut parameters = Vec::new();
        loop {
            let name = self.declared_identifier("name a type parameter", rule);
            if self.at_bound_word() {
                let operator = self.bump().span;
                self.push_refusal(operator, bound_refused, rule);
                let _ = self.parse_type_expression(false);
            }
            parameters.extend(name.map(|name| TypeParameter { name, bound: None }));
            if !self.at_comma() {
                break;
            }
            self.bump();
        }
        parameters
    }

    /// `whereClause` when the cursor is at `where {`, else `None`.
    pub(super) fn take_where_clause(&mut self) -> Option<WhereClause> {
        if !(self.at_kind(TokenKind::Identifier)
            && self.text(self.current()) == "where"
            && self.peek2() == TokenKind::LeftBrace)
        {
            return None;
        }
        let start = self.bump().span; // `where`
        self.bump(); // `{`
        let mut entries = Vec::new();
        loop {
            let entry_start = self.position;
            match self.parse_where_entry() {
                Some(entry) => entries.push(entry),
                None => {
                    self.position = entry_start;
                    self.skip_rest_of_where_clause();
                    return Some(WhereClause {
                        entries,
                        span: start.merge(self.previous_span()),
                    });
                }
            }
            if !self.at_comma() {
                break;
            }
            self.bump();
        }
        let close = match self.eat_token(TokenKind::RightBrace) {
            Some(close) => close.span,
            None => {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!(
                        "expected `,` or `}}` after a where clause's entry, found {}",
                        self.found(token)
                    ),
                    self.where_clause_rule(),
                );
                self.skip_rest_of_where_clause();
                self.previous_span()
            }
        };
        Some(WhereClause {
            entries,
            span: start.merge(close),
        })
    }

    /// After a refusal in a where clause, what is left of it up to and
    /// with its `}`.
    fn skip_rest_of_where_clause(&mut self) {
        let before = self.position;
        if self.skip_balanced(&[TokenKind::RightBrace]) || self.position == before {
            self.eat(TokenKind::RightBrace);
        }
    }

    /// `whereClauseEntry → name "<:" setterBound inferenceExpr | name
    /// ["<:" typeExpr] ":" ~ ":" inferenceExpr | setterKeyword
    /// inferenceExpr`, which the parsing expression grammar tries in that
    /// order (`r[syntax.where-clause]`).
    fn parse_where_entry(&mut self) -> Option<WhereEntry> {
        let start = self.current().span;
        let (name, bound, setter_keyword) = if self.at_kind(TokenKind::SetterKeyword) {
            let primary = self.keyword_primary();
            (primary.name, None, true)
        } else if self.at_name() {
            let name = self.identifier();
            if self.take_bound_word() {
                // A bound no type can begin derives none of the entry's
                // forms, none throwing a label of its own: the refusal is
                // the entry's (`r[syntax.where-clause]`), not the type's.
                if !(self.at_name()
                    || matches!(
                        self.peek(),
                        TokenKind::SetterKeyword
                            | TokenKind::LeftBracket
                            | TokenKind::LeftBrace
                            | TokenKind::LeftParenthesis
                    ))
                {
                    let token = self.current();
                    self.push_refusal(
                        token.span,
                        &format!(
                            "expected a bound after `{}` in a where clause's entry, found {}",
                            self.bound_word(),
                            self.found(token)
                        ),
                        self.where_clause_rule(),
                    );
                    return None;
                }
                let (bound, setter) = self.parse_type_expression(true)?;
                (name, Some(bound), setter)
            } else {
                (name, None, false)
            }
        } else {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!(
                    "expected a where clause's entry, a name, found {}",
                    self.found(token)
                ),
                self.where_clause_rule(),
            );
            return None;
        };
        if !setter_keyword {
            self.expect_double_colon()?;
        }
        let inference = self.parse_inference_expression()?;
        let span = start.merge(inference.span());
        Some(WhereEntry {
            name,
            bound,
            setter_keyword,
            inference,
            span,
        })
    }

    /// `":" ~ ":"`: two colons, the second touching the first.
    fn expect_double_colon(&mut self) -> Option<()> {
        let first = self.current();
        let second = self.tokens.get(self.position + 1).copied();
        let touching =
            |second: Token| second.kind == TokenKind::Colon && second.span.start == first.span.end;
        if first.kind == TokenKind::Colon && second.is_some_and(touching) {
            self.bump();
            self.bump();
            return Some(());
        }
        self.push_refusal(
            first.span,
            &format!(
                "expected `::` before a where clause's inference expression, found {}",
                self.found(first)
            ),
            self.where_clause_rule(),
        );
        None
    }

    /// `inferenceExpr`, the message form tried first.
    fn parse_inference_expression(&mut self) -> Option<InferenceExpression> {
        if !self.enter_type() {
            return None;
        }
        let expression = self.parse_inference_expression_inner();
        self.leave();
        expression
    }

    fn parse_inference_expression_inner(&mut self) -> Option<InferenceExpression> {
        if let Some(message) = self.parse_message_inference()? {
            return Some(message);
        }
        let token = self.current();
        let word = if token.kind == TokenKind::Identifier {
            self.text(token)
        } else {
            ""
        };
        match word {
            "arg" if self.peek2() == TokenKind::Number => {
                self.bump();
                let number = self.bump();
                let index = self.text(number).to_string();
                // A number denotes one wherever it stands
                // (`r[syntax.literal.number]`), an argument's index too.
                self.check_radix_number(&index, number.span);
                let mut end = number.span;
                let argument = if self.at_word("of") {
                    let (argument, close) = self.parse_of_argument()?;
                    end = close;
                    Some(Box::new(argument))
                } else {
                    None
                };
                Some(InferenceExpression::Argument {
                    index,
                    argument,
                    span: token.span.merge(end),
                })
            }
            "receiverType" => {
                self.bump();
                Some(InferenceExpression::ReceiverType { span: token.span })
            }
            "returnType" => {
                self.bump();
                if !self.at_word("of") {
                    self.refuse_inference("`of` after `returnType`");
                    return None;
                }
                let (argument, close) = self.parse_of_argument()?;
                Some(InferenceExpression::ReturnType {
                    argument: Box::new(argument),
                    span: token.span.merge(close),
                })
            }
            _ => {
                self.refuse_inference(
                    "an inference expression -- a selector and `message of (…)`, `arg` and a \
                     number, `receiverType` or `returnType of (…)`",
                );
                None
            }
        }
    }

    /// `messageInferenceExpr → messageSelector "message" "of" "("
    /// inferenceExpr ")"`, when a selector and `message` stand at the
    /// cursor: `Some(None)` when they do not, `None` on a refusal.
    fn parse_message_inference(&mut self) -> Option<Option<InferenceExpression>> {
        let start = self.current().span;
        let (selector, selector_spans) = if self.at_kind(TokenKind::Keyword) {
            let mut position = self.position;
            while self
                .tokens
                .get(position)
                .is_some_and(|token| token.kind == TokenKind::Keyword)
            {
                position += 1;
            }
            if !self.word_at(position, "message") {
                return Some(None);
            }
            let mut selector = String::new();
            let mut spans = Vec::new();
            while self.at_kind(TokenKind::Keyword) {
                let keyword = self.bump();
                selector.push_str(self.text(keyword));
                spans.push(keyword.span);
            }
            (Selector::Keyword(selector), spans)
        } else if self.at_name() && self.word_at(self.position + 1, "message") {
            let token = self.bump();
            (
                Selector::Unary(self.text(token).to_string()),
                vec![token.span],
            )
        } else if self.at_inference_binary_operator()
            && self.word_at(self.binary_selector_end(), "message")
        {
            let (operator, operator_span) = self.take_binary_selector();
            (Selector::Binary(operator), vec![operator_span])
        } else {
            return Some(None);
        };
        self.bump(); // `message`
        if !self.at_word("of") {
            self.refuse_inference("`of` after `message`");
            return None;
        }
        let (argument, close) = self.parse_of_argument()?;
        Some(Some(InferenceExpression::Message {
            selector,
            selector_spans,
            argument: Box::new(argument),
            span: start.merge(close),
        }))
    }

    /// `binaryOperator` in a where clause's message form, a `||` with the
    /// special characters touching it one selector
    /// (`Parser::binary_selector_end`).
    fn at_inference_binary_operator(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::BinarySelector
                | TokenKind::Equals
                | TokenKind::LessThan
                | TokenKind::GreaterThan
                | TokenKind::Bar
                | TokenKind::DoubleBar
        )
    }

    /// `"of" "(" inferenceExpr ")"`, the cursor at `of`: the inference
    /// expression and the `)`'s span.
    fn parse_of_argument(&mut self) -> Option<(InferenceExpression, Span)> {
        self.bump(); // `of`
        if !self.eat(TokenKind::LeftParenthesis) {
            self.refuse_inference("`(` after `of`");
            return None;
        }
        let argument = self.parse_inference_expression()?;
        let Some(close) = self.eat_token(TokenKind::RightParenthesis) else {
            self.refuse_inference("`)` to close an inference expression");
            return None;
        };
        Some((argument, close.span))
    }

    fn refuse_inference(&mut self, expected: &str) {
        let token = self.current();
        self.push_refusal(
            token.span,
            &format!("expected {expected}, found {}", self.found(token)),
            self.where_clause_rule(),
        );
    }

    /// Whether the identifier `word` stands at the cursor.
    pub(super) fn at_word(&self, word: &str) -> bool {
        self.word_at(self.position, word)
    }

    /// Whether the identifier `word` stands at token `position`.
    pub(super) fn word_at(&self, position: usize, word: &str) -> bool {
        self.tokens
            .get(position)
            .is_some_and(|token| token.kind == TokenKind::Identifier && self.text(*token) == word)
    }

    /// Whether a generic keyword, `name typeArguments ":"`, stands at the
    /// cursor (`r[syntax.generic-keyword]`): a lookahead that keeps
    /// nothing.
    pub(super) fn at_generic_keyword(&mut self) -> bool {
        if !(self.at_name() && self.peek2() == TokenKind::LeftBracket) {
            return false;
        }
        let checkpoint = self.checkpoint();
        self.bump();
        let matched = self.parse_type_arguments().is_some()
            && self.first_derivation_failure_since(checkpoint).is_none()
            && self.at_kind(TokenKind::Colon);
        self.restore(checkpoint);
        matched
    }

    /// Whether a name and type arguments that do not derive stand at the
    /// cursor: a generic keyword's, whose `[` commits it, so that their
    /// failure is their label's refusal (`r[syntax.type]`). Nothing is
    /// consumed.
    pub(super) fn at_throwing_type_arguments(&mut self) -> bool {
        if !(self.at_name() && self.peek2() == TokenKind::LeftBracket) {
            return false;
        }
        let checkpoint = self.checkpoint();
        self.bump();
        let throws = self.parse_type_arguments().is_none()
            || self.first_derivation_failure_since(checkpoint).is_some();
        self.restore(checkpoint);
        throws
    }

    /// The refusal a generic keyword's type arguments throw at the
    /// cursor under a label other than `syntax.type`, if they throw one --
    /// the nesting limit's, or NewspeakNext's closing bracket of a block
    /// or tuple type (`r[syntax.next.type]`): the cursor at a name and a
    /// `[`, the type arguments read and given up, nothing consumed. A
    /// message pattern's labeled choice refuses with it where no later
    /// form derives (`r[syntax.message-pattern]`); a selector's type
    /// parameters refuse under `syntax.type` themselves.
    pub(super) fn generic_keyword_labeled_refusal(
        &mut self,
    ) -> Option<crate::diagnostic::Diagnostic> {
        if !(self.at_name() && self.peek2() == TokenKind::LeftBracket) {
            return None;
        }
        let checkpoint = self.checkpoint();
        self.bump();
        let _ = self.parse_type_arguments();
        let refusal = self
            .first_derivation_failure(checkpoint)
            .filter(|diagnostic| diagnostic.rule != TYPE);
        self.restore(checkpoint);
        refusal
    }

    /// `genericKeyword → name typeArguments ":"`, the cursor at the name
    /// and [`Parser::at_generic_keyword`] true: the keyword's name, spanning
    /// the name alone, and its type arguments; the `:` is consumed.
    pub(super) fn parse_generic_keyword(&mut self) -> (Identifier, Option<TypeArguments>) {
        let name = self.identifier();
        let arguments = self.take_type_arguments();
        self.eat_token(TokenKind::Colon);
        (name, arguments)
    }
}

/// A type primary as a type expression of its own.
fn primary_expression(primary: TypePrimary, span: Span) -> TypeExpression {
    TypeExpression {
        kind: TypeExpressionKind::Primary(primary),
        comments: Vec::new(),
        span,
    }
}

/// A type primary's span, its name through its type arguments.
pub(crate) fn primary_span(primary: &TypePrimary) -> Span {
    primary
        .arguments
        .as_ref()
        .map_or(primary.name.span, |arguments| {
            primary.name.span.merge(arguments.span)
        })
}

/// What may end a type term besides its last type primary: nothing, a
/// setter keyword in a where clause's bound, or a keyword in a block
/// type's parameters, each spelling the term's last name and the
/// punctuation after it.
#[derive(Clone, Copy)]
enum TermEnd {
    Plain,
    Setter,
    Keyword,
}
