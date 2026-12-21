use super::Parser;
use crate::ast::*;
use crate::token::TokenKind;

/// The rule a pattern literal none of its forms is refused under.
const PATTERN: &str = "syntax.pattern";

/// The rule an interpolation's missing expression, middle or tail is
/// refused under.
const INTERPOLATION: &str = "syntax.next.interpolation";

impl<'a> Parser<'a> {
    /// Recursion-depth-guarded entry to `primary`. Deeply nested input
    /// (`((((…`, `[[[[…`, …) would otherwise recurse until the
    /// process aborts with an uncatchable stack overflow, violating the
    /// "malformed source produces `Diagnostic`s" contract. On exceeding
    /// [`MAX_DEPTH`](super::MAX_DEPTH) we emit one diagnostic, skip forward to
    /// the nearest structural token, and return a `Literal::Nil` recovery node
    /// (matching the `_ =>` arm below).
    pub(super) fn parse_primary(&mut self) -> Expression {
        let ok = self.enter();
        let expression = if ok {
            self.parse_primary_inner()
        } else {
            let token = self.current();
            self.push_refusal(
                token.span,
                "expression nested too deeply",
                super::types::NESTING_LIMIT,
            );
            self.skip_to_structural();
            bare(ExpressionKind::Literal(Literal::Nil { span: token.span }))
        };
        self.leave();
        expression
    }

    /// Skip forward to the nearest structural token (`)` `]` `}` `.` or end of
    /// input) without consuming end-of-input. Used to bail out of an
    /// over-deep recursion onto a token the unwinding callers can resynchronise
    /// on.
    pub(super) fn skip_to_structural(&mut self) {
        loop {
            match self.peek() {
                TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::RightBrace
                | TokenKind::Dot
                | TokenKind::EndOfInput => break,
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn parse_primary_inner(&mut self) -> Expression {
        match self.peek() {
            TokenKind::LeftParenthesis if self.in_editor_mode() => {
                let open = self.bump().span;
                let before = self.position;
                self.opened(TokenKind::RightParenthesis);
                let mut expression =
                    self.with_expression_rule("syntax.primary", |parser| parser.parse_expression());
                // A parenthesis holds one expression and no `.`: a `.`
                // means it was never closed. An expression that consumed
                // nothing has reported its token already.
                let close = self
                    .repair_closer(
                        TokenKind::RightParenthesis,
                        "syntax.primary",
                        &|found| format!("expected `)` to close the parenthesis, found {found}"),
                        &[TokenKind::Dot],
                        self.position == before,
                    )
                    .map(|token| token.span);
                self.closed();
                expression.span = open.merge(close.unwrap_or(expression.span));
                expression.parentheses.push(Parenthesis {
                    delimiters: Delimiters { open, close },
                });
                expression
            }
            TokenKind::LeftParenthesis => {
                let open = self.bump().span;
                let before = self.position;
                let mut expression =
                    self.with_expression_rule("syntax.primary", |parser| parser.parse_expression());
                let mut close = self.eat_token(TokenKind::RightParenthesis);
                if close.is_none() {
                    // An expression that consumed nothing has reported its
                    // token already: one diagnostic for one fault.
                    if self.position != before {
                        let token = self.current();
                        self.push_refusal(
                            token.span,
                            &format!(
                                "expected `)` to close the parenthesis, found {}",
                                self.found(token)
                            ),
                            "syntax.primary",
                        );
                    }
                    // A parenthesis holds one expression and no `.`: a `.`
                    // means it was never closed, so the skip stops there and
                    // leaves an enclosing body's `)` alone.
                    self.skip_balanced(&[TokenKind::Dot]);
                    close = self.eat_token(TokenKind::RightParenthesis);
                }
                let close = close.map(|token| token.span);
                expression.span = open.merge(close.unwrap_or(expression.span));
                expression.parentheses.push(Parenthesis {
                    delimiters: Delimiters { open, close },
                });
                expression
            }
            // Newspeak3 writes a block in brackets and a tuple in braces,
            // NewspeakNext the other way round (`r[syntax.next.block]`,
            // `r[syntax.next.tuple]`).
            kind if kind == self.dialect.brackets().block.open => self.parse_block(),
            kind if kind == self.dialect.brackets().tuple.open => self.parse_dynamic_array(),
            TokenKind::Number | TokenKind::String | TokenKind::Symbol => {
                bare(ExpressionKind::Literal(self.parse_literal()))
            }
            // Only NewspeakNext's lexer reads an interpolated string's head
            // (`r[lex.next.string.interpolation]`).
            TokenKind::StringHead => self.parse_interpolation(),
            TokenKind::Identifier if self.at_object_literal() => self.parse_object_literal(),
            TokenKind::Identifier => {
                let token = self.current();
                // Type arguments follow every word the canonical grammar
                // reads as a name, the reserved words included
                // (`r[syntax.primary]`): `self[T]`, `nil[T]`, `super[T] foo`,
                // `outer[T] Bank`.
                match self.text(token) {
                    // NewspeakNext's `return` is reserved and no primary's
                    // name (`r[lex.next.reserved-words]`, `r[syntax.primary]`):
                    // `(return 1)` is refused where it stands.
                    "return" if self.dialect == Dialect::NewspeakNext => {
                        self.push_refusal(
                            token.span,
                            &format!("expected an expression, found {}", self.found(token)),
                            self.expression_rule,
                        );
                        bare(ExpressionKind::Literal(Literal::Nil { span: token.span }))
                    }
                    "nil" => {
                        self.bump();
                        self.with_type_arguments(bare(ExpressionKind::Literal(Literal::Nil {
                            span: token.span,
                        })))
                    }
                    "true" | "false" => {
                        self.bump();
                        self.with_type_arguments(bare(ExpressionKind::Literal(Literal::Boolean {
                            value: self.text(token) == "true",
                            span: token.span,
                        })))
                    }
                    "super" => {
                        let identifier = self.identifier();
                        let expression =
                            self.with_type_arguments(bare(ExpressionKind::Identifier(identifier)));
                        // §5.10: "A super send consists of the reserved word
                        // super, followed by a message clause"; alone it
                        // denotes nothing.
                        if !self.at_message() {
                            self.push_refusal(
                                token.span,
                                "`super` is followed by a message (§5.10)",
                                "syntax.super",
                            );
                        }
                        expression
                    }
                    "outer" => {
                        let identifier = self.identifier();
                        let expression =
                            self.with_type_arguments(bare(ExpressionKind::Identifier(identifier)));
                        // §5.9: "An outer send consists of the reserved word
                        // outer, an identifier N, and a message clause". The
                        // name is required; the message is not, because
                        // `outer N` alone is the enclosing object the send
                        // would go to, as in canonical Newspeak (decided
                        // with the user on 2026-09-27;
                        // `docs/design/frontend.md`).
                        if !self.at_name() {
                            self.push_refusal(
                                token.span,
                                "`outer` is followed by the name of an enclosing class (§5.9)",
                                "syntax.outer.send",
                            );
                        }
                        expression
                    }
                    _ => {
                        let identifier = self.identifier();
                        self.with_type_arguments(bare(ExpressionKind::Identifier(identifier)))
                    }
                }
            }
            // `class` and the access modifiers have tokens of their own, but
            // in an expression they are names (`super::is_name`): `class
            // onContext: it`, a slot read `^public`.
            TokenKind::Class | TokenKind::Public | TokenKind::Protected | TokenKind::Private => {
                let identifier = self.identifier();
                self.with_type_arguments(bare(ExpressionKind::Identifier(identifier)))
            }
            TokenKind::LessThan => bare(ExpressionKind::Literal(self.parse_pattern_literal())),
            _ => {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!("expected an expression, found {}", self.found(token)),
                    self.expression_rule,
                );
                bare(ExpressionKind::Literal(Literal::Nil { span: token.span }))
            }
        }
    }

    /// `interpolation → stringHead expression (stringMiddle expression)*
    /// stringTail`, a NewspeakNext literal (`r[syntax.next.interpolation]`):
    /// each interpolated expression read as a parenthesized one is, and a
    /// missing expression, middle or tail refused under the
    /// interpolation's rule, as the reference parser labels them. An
    /// interpolation inside one is a primary of its expression, so the
    /// nesting count bounds it as it bounds every primary
    /// (`r[syntax.nesting-limit]`).
    fn parse_interpolation(&mut self) -> Expression {
        let head = self.bump();
        self.opened(TokenKind::StringTail);
        let mut tokens = vec![head];
        let mut expressions = Vec::new();
        let mut tail = None;
        loop {
            let expression =
                self.with_expression_rule(INTERPOLATION, |parser| parser.parse_expression());
            expressions.push(expression);
            match self.peek() {
                TokenKind::StringMiddle => tokens.push(self.bump()),
                TokenKind::StringTail => {
                    let token = self.bump();
                    tokens.push(token);
                    tail = Some(token);
                    break;
                }
                _ if self.in_editor_mode() => {
                    let token = self.repair_closer(
                        TokenKind::StringTail,
                        INTERPOLATION,
                        &|found| format!("expected `)` to close the interpolation, found {found}"),
                        &[],
                        false,
                    );
                    if let Some(token) = token {
                        tokens.push(token);
                        tail = Some(token);
                    }
                    break;
                }
                _ => {
                    let token = self.current();
                    self.push_refusal(
                        token.span,
                        &format!(
                            "expected `)` to close the interpolation, found {}",
                            self.found(token)
                        ),
                        INTERPOLATION,
                    );
                    break;
                }
            }
        }
        self.closed();
        let spellings: Vec<&str> = tokens.iter().map(|token| self.text(*token)).collect();
        let values = crate::literal_values::interpolation_values(&spellings, tail.is_some());
        let mut parts = Vec::with_capacity(tokens.len() + expressions.len());
        let mut expressions = expressions.into_iter();
        for (token, value) in tokens.iter().zip(values) {
            parts.push(InterpolationPart::Text {
                value,
                text: self.text(*token).to_string(),
                span: token.span,
            });
            if let Some(expression) = expressions.next() {
                parts.push(InterpolationPart::Expression(expression));
            }
        }
        let end = match parts.last() {
            Some(InterpolationPart::Text { span, .. }) => *span,
            Some(InterpolationPart::Expression(expression)) => expression.span,
            None => head.span,
        };
        bare(ExpressionKind::Interpolation(Box::new(Interpolation {
            parts,
            span: head.span.merge(end),
        })))
    }

    /// `objectLiteral → "object" ["extends" inheritanceClause ("with"
    /// inheritanceClause)*] classBody`, NewspeakNext's object literal
    /// (`r[syntax.next.object-literal]`), refused where it begins, as the
    /// reference parser refuses it before reading on
    /// (`r[syntax.gap.object-literal]`), and read on for the editor's tree.
    fn parse_object_literal(&mut self) -> Expression {
        let word = self.bump();
        self.push_refusal(
            word.span,
            "object literals are not supported (§5.1.10)",
            super::OBJECT_LITERAL_GAP,
        );
        let mut superclass = None;
        let mut mixin_applications = Vec::new();
        if self.at_word("extends") {
            self.bump();
            superclass = self.parse_superclass_clause(
                "syntax.next.inheritance-clause",
                "syntax.next.inheritance-clause",
            );
            while superclass.is_some() && self.at_word("with") {
                self.bump();
                mixin_applications.extend(self.parse_superclass_clause(
                    "syntax.next.mixin-application",
                    "syntax.next.mixin-application",
                ));
            }
        }
        // A literal without its class body ends where it stops, so that the
        // closer, the `.` or the member after it stays the enclosing
        // construct's, which a class body's recovery would read past.
        if !self.at_kind(TokenKind::LeftBrace) {
            let token = self.current();
            self.push_refusal(
                token.span,
                &format!(
                    "expected the object literal's class body `{{ ... }} {{ ... }}`, found {}",
                    self.found(token)
                ),
                "syntax.next.class-body",
            );
            let end = self.previous_span();
            return bare(ExpressionKind::ObjectLiteral(Box::new(ObjectLiteral {
                superclass,
                mixin_applications,
                body: ClassBody {
                    header_slots: Vec::new(),
                    initializer_expressions: Vec::new(),
                    members: Vec::new(),
                    delimiters: None,
                    members_delimiters: None,
                    slot_delimiters: None,
                    comments: Vec::new(),
                    span: end,
                },
                class_side: None,
                span: word.span.merge(end),
            })));
        }
        let entered = self.enter_no_class_groups();
        let (body, class_side, end) = self.parse_class_sides("syntax.next.class-body");
        self.leave_class_groups(entered);
        bare(ExpressionKind::ObjectLiteral(Box::new(ObjectLiteral {
            superclass,
            mixin_applications,
            body,
            class_side,
            span: word.span.merge(end),
        })))
    }

    fn parse_literal(&mut self) -> Literal {
        let token = self.bump();
        let raw = self.text(token).to_string();
        match token.kind {
            TokenKind::Number => {
                self.check_radix_number(&raw, token.span);
                // §5.1.1: "A number that includes neither a fraction nor an
                // exponent denotes an object that obeys the protocol of class
                // Integer"; the others are non-integral. A radix number's
                // extended digits are uppercase, so an `e` in one is its
                // exponent, as in a decimal one.
                let non_integral = raw.contains('.') || raw.contains('e');
                if non_integral {
                    Literal::Float {
                        text: raw,
                        span: token.span,
                    }
                } else {
                    Literal::Integer {
                        text: raw,
                        span: token.span,
                    }
                }
            }
            TokenKind::String => Literal::String {
                value: crate::literal_values::string_value(&raw, self.dialect),
                text: raw,
                span: token.span,
            },
            TokenKind::Symbol => Literal::Symbol {
                value: crate::literal_values::symbol_value(&raw, self.dialect),
                text: raw,
                span: token.span,
            },
            _ => unreachable!("parse_literal called on {:?}", token.kind),
        }
    }

    /// A radix number whose radix or digits denote no number: §4.2's grammar
    /// derives `radix → digits "r"` and `extendedDigits → (digit |
    /// uppercaseLetter)+` for any radix and any such digit, but §5.1.1
    /// gives a value only to digits below the radix. The canonical parser
    /// refuses the rest while it parses ("Malformed number: digit exceeds
    /// radix", `NewspeakParsing.ns`), and so does this one; a radix is
    /// between 2 and 36, the most that ten digits and 26 letters can spell.
    /// NewspeakNext's separators and base prefixes are read out first
    /// (`lexer::number_in_radix_form`): `1_6rF_F` is checked as `16rFF`
    /// and `0x1F` as `16r1F`, and a negative one's sign, which only a
    /// prefixed number has before its radix, is no digit of the radix:
    /// `-0x1F` is checked as `16r1F`.
    pub(super) fn check_radix_number(&mut self, text: &str, span: crate::span::Span) {
        let spelled = crate::lexer::number_in_radix_form(text);
        let unsigned = spelled.strip_prefix('-').unwrap_or(&spelled);
        let Some((radix_text, rest)) = unsigned.split_once('r') else {
            return;
        };
        let radix = match radix_text.parse::<u32>() {
            Ok(radix) if (2..=36).contains(&radix) => radix,
            _ => {
                self.push_refusal(
                    span,
                    &format!("the radix of `{text}` is not between 2 and 36 (§5.1.1)"),
                    "syntax.literal.number",
                );
                return;
            }
        };
        let mantissa = rest.split('e').next().unwrap_or(rest);
        if let Some(digit) = mantissa
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .find(|character| character.to_digit(36).is_none_or(|value| value >= radix))
        {
            self.push_refusal(
                span,
                &format!("`{digit}` is not a digit of radix {radix} in `{text}` (§5.1.1)"),
                "syntax.literal.number",
            );
        }
    }

    /// §5.1.9's pattern literal (`r[syntax.pattern]`):
    ///
    /// ```text
    /// pattern → "<" ("_" | patternLiteral | (keyword [patternValue])+) ">"
    /// patternLiteral → number | symbol | string | tuple
    /// patternValue → "_" | patternLiteral | "?" name | pattern
    /// ```
    ///
    /// Patterns nest under the depth limit (`r[syntax.nesting-limit]`).
    fn parse_pattern_literal(&mut self) -> Literal {
        let span = self.current().span;
        match self.parse_guarded_pattern() {
            Some(pattern) => Literal::Pattern(Box::new(pattern)),
            None => Literal::Nil { span },
        }
    }

    /// A pattern at the cursor's `<`, or `None` past the depth limit,
    /// refused.
    fn parse_guarded_pattern(&mut self) -> Option<Pattern> {
        if !self.enter() {
            self.leave();
            let token = self.current();
            self.push_refusal(
                token.span,
                "pattern nested too deeply",
                super::types::NESTING_LIMIT,
            );
            self.skip_to_structural();
            return None;
        }
        let pattern = self.parse_pattern();
        self.leave();
        Some(pattern)
    }

    fn parse_pattern(&mut self) -> Pattern {
        let open = self.bump().span; // `<`
        let body = if self.at_kind(TokenKind::Keyword) {
            // `keyword [patternValue]`: a keyword's value is optional
            // before the next keyword too, `<x: y: 1>`.
            let mut keywords = Vec::new();
            while self.at_kind(TokenKind::Keyword) {
                let keyword = self.identifier();
                let value = if self.at_closing_angle()
                    || self.at_kind(TokenKind::Keyword)
                    || !self.pattern_value_may_begin()
                {
                    None
                } else {
                    self.parse_pattern_value()
                };
                keywords.push(PatternKeyword { keyword, value });
            }
            PatternBody::Keywords(keywords)
        } else if let Some(span) = self.take_wildcard() {
            PatternBody::Wildcard(span)
        } else if let Some(literal) = self.parse_pattern_literal_value() {
            PatternBody::Literal(literal)
        } else {
            self.push_refusal(
                self.current().span,
                "expected `_`, a literal or a keyword in a pattern (§5.1.9)",
                PATTERN,
            );
            PatternBody::Keywords(Vec::new())
        };
        let close = self.take_closing_angle();
        if close.is_none() {
            let token = self.current();
            let message = self.unclosed_angle_message("pattern", || {
                format!(
                    "expected `>` to close the pattern, found {}",
                    self.found(token)
                )
            });
            self.push_refusal(
                token.span,
                &message,
                self.dialect
                    .rule_of(PATTERN, super::types::NEXT_CLOSING_ANGLE),
            );
        }
        let span = open.merge(close.unwrap_or_else(|| self.previous_span()));
        Pattern {
            body,
            delimiters: Delimiters { open, close },
            comments: Vec::new(),
            span,
        }
    }

    /// Whether a keyword's value may begin at the cursor. In Newspeak3
    /// whatever stands there is read as one and refused if it is none; in
    /// NewspeakNext only `<`, `?` and a name, `_` and a literal's first
    /// token begin one, since the reference parser's optional value
    /// backtracks to the closing `>`, whose label is NewspeakNext's own
    /// (`r[syntax.next.closing-angle]`).
    fn pattern_value_may_begin(&self) -> bool {
        match self.dialect {
            crate::ast::Dialect::Newspeak3 => true,
            crate::ast::Dialect::NewspeakNext => {
                self.at_kind(TokenKind::LessThan)
                    || self.at_binding()
                    || self.at_wildcard()
                    || self.at_pattern_literal()
            }
        }
    }

    /// Whether `"?" name` begins at the cursor, which whitespace may
    /// separate and which may be any word that names (`docs/spec/`, the
    /// rules `syntax.whitespace-free` and `syntax.unreserved-word`).
    fn at_binding(&self) -> bool {
        self.at_kind(TokenKind::BinarySelector)
            && self.text(self.current()) == "?"
            && super::is_name(self.peek2())
    }

    /// Whether `"_"` stands at the cursor.
    fn at_wildcard(&self) -> bool {
        self.at_kind(TokenKind::Identifier) && self.text(self.current()) == "_"
    }

    /// Whether a `patternLiteral` begins at the cursor: a number, a string,
    /// a symbol or a tuple's opening bracket.
    fn at_pattern_literal(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Number | TokenKind::String | TokenKind::Symbol
        ) || self.peek() == self.dialect.brackets().tuple.open
    }

    /// `patternValue`, or `None` after refusing what stands there.
    fn parse_pattern_value(&mut self) -> Option<PatternValue> {
        if self.at_kind(TokenKind::LessThan) {
            return self
                .parse_guarded_pattern()
                .map(|nested| PatternValue::Nested(Box::new(nested)));
        }
        if self.at_binding() {
            self.bump();
            return Some(PatternValue::Binding(self.identifier()));
        }
        if let Some(span) = self.take_wildcard() {
            return Some(PatternValue::Wildcard(span));
        }
        if let Some(literal) = self.parse_pattern_literal_value() {
            return Some(PatternValue::Literal(literal));
        }
        self.push_refusal(
            self.current().span,
            "expected `_`, a literal, `?name` or a nested pattern (§5.1.9)",
            PATTERN,
        );
        if !self.at_closing_angle() && !self.at_kind(TokenKind::EndOfInput) {
            self.bump();
        }
        None
    }

    /// `"_"`, consumed, at its span.
    fn take_wildcard(&mut self) -> Option<crate::span::Span> {
        if self.at_wildcard() {
            Some(self.bump().span)
        } else {
            None
        }
    }

    /// `patternLiteral`, consumed, or `None` with nothing consumed.
    fn parse_pattern_literal_value(&mut self) -> Option<PatternLiteral> {
        if !self.at_pattern_literal() {
            return None;
        }
        match self.peek() {
            TokenKind::Number | TokenKind::String | TokenKind::Symbol => {
                Some(match self.parse_literal() {
                    Literal::Integer { text, span } => PatternLiteral::Integer { text, span },
                    Literal::Float { text, span } => PatternLiteral::Float { text, span },
                    Literal::String { value, text, span } => {
                        PatternLiteral::String { value, text, span }
                    }
                    Literal::Symbol { value, text, span } => {
                        PatternLiteral::Symbol { value, text, span }
                    }
                    other => unreachable!("a number, a string or a symbol reads as {other:?}"),
                })
            }
            _ => Some(PatternLiteral::Tuple(Box::new(self.parse_dynamic_array()))),
        }
    }

    /// `block → "[" [blockParameters] codeBody "]"`, in braces in
    /// NewspeakNext (`r[syntax.next.block]`).
    fn parse_block(&mut self) -> Expression {
        let brackets = self.dialect.brackets().block;
        let left_bracket = self
            .expect(brackets.open, self.dialect.bracket_rule("syntax.block"))
            .unwrap_or(self.current());
        self.opened(brackets.close);
        let mut parameters = Vec::new();
        // `blockParameters → blockParameter+ vbar`, `blockParameter → colon
        // slotDecl` (§5.1.8). A parameter without its name is left out, and
        // the `|` is still the parameters' end, not a temporaries section;
        // a `||` there is that `|` and the next (`r[syntax.vertical-bar]`).
        let mut has_parameters = false;
        while self.at_kind(TokenKind::Colon) {
            self.bump();
            has_parameters = true;
            let name = self.declared_identifier("name a block parameter", "syntax.message-pattern");
            // `[:x <T> :y <T> | ...]` — block parameters carry the same
            // declaration-position `<Type>` annotations as method parameters.
            let type_annotation = self.take_type();
            parameters.extend(name.map(|name| Parameter {
                name,
                type_annotation,
            }));
        }
        if has_parameters {
            self.expect_bar(self.dialect.bracket_rule("syntax.block"));
        }
        let body = self.with_closer_rule(self.dialect.bracket_rule("syntax.block"), |parser| {
            parser.parse_code_body()
        });
        let right_bracket = if self.in_editor_mode() {
            self.repair_closer(
                brackets.close,
                self.dialect.bracket_rule("syntax.block"),
                &|found| format!("expected {:?}, found {found}", brackets.close),
                &[],
                false,
            )
        } else {
            self.expect(brackets.close, self.dialect.bracket_rule("syntax.block"))
        };
        self.closed();
        let end = right_bracket.map_or_else(|| self.previous_span(), |token| token.span);
        let span = left_bracket.span.merge(end);
        bare(ExpressionKind::Block(Box::new(BlockExpression {
            parameters,
            body,
            delimiters: Some(Delimiters {
                open: left_bracket.span,
                close: right_bracket.map(|token| token.span),
            }),
            comments: Vec::new(),
            span,
        })))
    }

    /// `tuple → "{" [expression ("." expression)* ["."]] "}"`, in brackets
    /// in NewspeakNext (`r[syntax.next.tuple]`). The elements end at any
    /// closer or the end of input in either dialect.
    fn parse_dynamic_array(&mut self) -> Expression {
        let close = self.dialect.brackets().tuple.close;
        let left_brace = self.bump(); // the opener
        self.opened(close);
        let mut elements = Vec::new();
        loop {
            if self.at_stray_closer() {
                self.skip_stray_closer(self.dialect.bracket_rule("syntax.tuple"));
                continue;
            }
            if matches!(
                self.peek(),
                TokenKind::RightBrace
                    | TokenKind::RightBracket
                    | TokenKind::RightParenthesis
                    | TokenKind::EndOfInput
            ) {
                break;
            }
            let before = self.position;
            elements.push(
                self.with_expression_rule(self.dialect.bracket_rule("syntax.tuple"), |parser| {
                    parser.parse_expression()
                }),
            );
            if self.eat(TokenKind::Dot) || self.at_kind(close) {
                continue;
            }
            // An element that consumed nothing has reported its token
            // already: one diagnostic for one fault.
            if self.position != before {
                let token = self.current();
                self.push_refusal(
                    token.span,
                    &format!(
                        "expected `.` between a tuple's elements, found {}",
                        self.found(token)
                    ),
                    self.dialect.bracket_rule("syntax.tuple"),
                );
            }
            // The skip stops at the tuple's own closer, which closes no group it
            // skipped, and at an enclosing body's close: the tuple keeps the
            // elements after the junk and never takes its owner's bracket.
            if !self.skip_balanced(&[TokenKind::Dot]) || !self.eat(TokenKind::Dot) {
                break;
            }
        }
        let right_brace = if self.in_editor_mode() {
            self.repair_closer(
                close,
                self.dialect.bracket_rule("syntax.tuple"),
                &|found| format!("expected {close:?}, found {found}"),
                &[],
                false,
            )
        } else {
            self.expect(close, self.dialect.bracket_rule("syntax.tuple"))
        };
        self.closed();
        let end = right_brace.map_or_else(|| self.previous_span(), |token| token.span);
        bare(ExpressionKind::DynamicArray {
            elements,
            span: left_brace.span.merge(end),
        })
    }
}

impl<'a> Parser<'a> {
    /// `expression → setterKeyword* sendExpression` (§5.4.3). The grammar
    /// writes `[setterKeyword]`, but the section's own rationale is "to
    /// enable chaining of setter sends, e.g., `w::x::y`", and the canonical
    /// grammar has `setterKeyword star`, so a chain is accepted. A setter
    /// keyword stands only here, at an expression's head.
    ///
    /// The lexer emits `x::` as a single `SetterKeyword` token whose text is
    /// `x::`, so the name is split off the lexeme here.
    pub(crate) fn parse_expression(&mut self) -> Expression {
        if self.at_kind(TokenKind::SetterKeyword) {
            if !self.enter() {
                self.leave();
                let token = self.current();
                self.push_refusal(
                    token.span,
                    "expression nested too deeply",
                    super::types::NESTING_LIMIT,
                );
                self.skip_to_structural();
                return bare(ExpressionKind::Literal(Literal::Nil { span: token.span }));
            }
            let keyword = self.bump();
            let name = self.text(keyword).trim_end_matches(':');
            let target = Identifier {
                name: name.to_string(),
                span: crate::span::Span::from_offsets(
                    keyword.span.start as usize,
                    keyword.span.start as usize + name.len(),
                ),
            };
            self.refuse_reserved_word(&target.name, target.span, "be assigned");
            let value = self.parse_expression();
            self.leave();
            let span = target.span.merge(expression_span(&value));
            return bare(ExpressionKind::Assign {
                target,
                value: Box::new(value),
                span,
            });
        }
        let expression = self.parse_send_expression();
        self.refuse_what_follows_an_expression();
        expression
    }

    /// `sendExpression → implicitKeywordSend | cascadedMessageExpression`,
    /// where `cascadedMessageExpression → primary [msgCascade]` and
    /// `msgCascade → nonEmptyMessages cascadeMsg*` (§5.4.4): a cascade
    /// follows a primary and at least one message sent to it, never an
    /// implicit-receiver keyword send and never a primary alone.
    fn parse_send_expression(&mut self) -> Expression {
        if self.at_implicit_keyword_message() {
            // `implicitKeywordSend`: a keyword message with no explicit
            // receiver (`foo: x bar: y`), asynchronous too (`<-: at: 1`, as
            // Bracha's `keywordHereSend = keywordMsg` derives it), is an
            // implicit send to `self`, whose receiver is modelled as the
            // identifier `self` with a zero-width span at the message's
            // start.
            let selector_start = self.current().span.start;
            let mut receiver = bare(ExpressionKind::Identifier(Identifier {
                name: "self".to_string(),
                span: crate::span::Span::new(selector_start, selector_start),
            }));
            receiver.synthesized = true;
            let expression = self.parse_keyword_messages(receiver);
            self.refuse_setter_after_receiver();
            if self.at_kind(TokenKind::Semicolon) {
                self.push_refusal(
                    self.current().span,
                    "a keyword send to the implicit receiver cannot be cascaded (§5.4.4)",
                    "syntax.implicit-keyword-send",
                );
                return self.parse_cascade_on(expression);
            }
            return expression;
        }
        let primary = self.parse_primary_operand();
        let (expression, sent) = self.parse_message_tails(primary);
        if !self.at_kind(TokenKind::Semicolon) {
            return expression;
        }
        // `outer Bank` is one primary, the enclosing object an outer send
        // goes to (`r[syntax.outer.alone]`), though the tree sends the
        // class's name to `outer` as a unary message: a cascade after it
        // follows no message sent to its receiver (`r[syntax.cascade]`).
        if !sent || names_enclosing_object(&expression) {
            self.push_refusal(
                self.current().span,
                "a cascade follows a message sent to its receiver (§5.4.4)",
                "syntax.cascade",
            );
        }
        self.parse_cascade_on(expression)
    }

    /// The `cascadeMsg*` after `first`, whose last message's receiver is the
    /// cascade's receiver.
    fn parse_cascade_on(&mut self, first: Expression) -> Expression {
        let ExpressionKind::Send(boxed) = first.kind else {
            while self.eat(TokenKind::Semicolon) {
                let _ = self.parse_cascade_message();
            }
            return first;
        };
        let first_span = boxed.span;
        let (receiver, message) = boxed.into_receiver_and_message();
        let mut rest = Vec::new();
        while self.eat(TokenKind::Semicolon) {
            rest.extend(self.parse_cascade_message());
        }
        let last = rest
            .last()
            .map(|message| message.span)
            .unwrap_or(first_span);
        bare(ExpressionKind::Cascade(Box::new(Cascade {
            span: expression_span(&receiver).merge(last),
            receiver,
            first: message,
            rest,
        })))
    }

    /// A primary, which takes its own type arguments when it is a name
    /// (`parse_primary_inner`). No other primary -- a literal, a tuple, a
    /// block, a parenthesized expression -- takes them
    /// (`r[syntax.primary]`): a `[` after one is left to what encloses the
    /// expression, which refuses it under its own rule, where the book's
    /// grammar meets it.
    fn parse_primary_operand(&mut self) -> Expression {
        self.parse_primary()
    }

    /// `expression` with the type arguments at the cursor, if any, its
    /// span widened over them.
    fn with_type_arguments(&mut self, mut expression: Expression) -> Expression {
        expression.type_arguments = self.take_type_arguments();
        if let Some(arguments) = &expression.type_arguments {
            expression.span = expression.span.merge(arguments.span);
        }
        expression
    }

    /// `unarySelector* binaryMsg* [keywordMsg]` sent to `receiver`, and
    /// whether any message was.
    fn parse_message_tails(&mut self, receiver: Expression) -> (Expression, bool) {
        let before = self.position;
        let receiver = self.parse_unary_messages(receiver);
        let receiver = self.parse_binary_messages(receiver);
        let receiver = if self.at_keyword_message() {
            self.parse_keyword_messages(receiver)
        } else {
            receiver
        };
        self.refuse_setter_after_receiver();
        (receiver, self.position != before)
    }

    /// `binaryExpression → unaryExpression binaryMsg*`, a keyword message's
    /// argument.
    pub(super) fn parse_binary_message(&mut self) -> Expression {
        let receiver = self.parse_unary_message();
        self.parse_binary_messages(receiver)
    }

    /// `unaryExpression → primary unarySelector*`, a binary message's
    /// argument.
    pub(super) fn parse_unary_message(&mut self) -> Expression {
        let primary = self.parse_primary_operand();
        self.parse_unary_messages(primary)
    }

    /// Whether the cursor is at a `with` a NewspeakNext superclass
    /// clause's message reads as the start of the next mixin application,
    /// never as a unary message (`Parser::mixin_word_depth`).
    /// A `with` before a `{` is a unary message `with`, which the class
    /// body follows (`r[syntax.next.unreserved-word]`): two tokens decide.
    pub(super) fn at_mixin_word(&self) -> bool {
        self.mixin_word_depth == Some(self.depth)
            && self.at_word("with")
            && self.kind_at(self.position + 1) != TokenKind::LeftBrace
    }

    /// Whether a NewspeakNext object literal begins at the cursor: `object`
    /// before a `{` or `extends`, two tokens deciding
    /// (`r[syntax.next.unreserved-word]`).
    pub(super) fn at_object_literal(&self) -> bool {
        self.dialect == Dialect::NewspeakNext
            && self.at_word("object")
            && (self.kind_at(self.position + 1) == TokenKind::LeftBrace
                || self.word_at(self.position + 1, "extends"))
    }

    fn parse_unary_messages(&mut self, mut receiver: Expression) -> Expression {
        loop {
            let before = self.checkpoint();
            let eventual = self.eat_eventual_send_operator(None, |parser| {
                parser.at_name() && !parser.at_mixin_word()
            });
            // The name after `outer` is the enclosing class's
            // (`r[syntax.outer.send]`), though the tree sends it to
            // `outer` as a unary message: the refusal names that place.
            let names_enclosing_class = matches!(
                &receiver.kind,
                ExpressionKind::Identifier(identifier) if identifier.name == "outer"
            );
            // A `with` that would begin the next mixin application is the
            // enclosing class's name after `outer`, which `outerSend →
            // "outer" [typeArguments] name` requires
            // (`r[syntax.next.mixin-application]`).
            if !self.at_name() || (self.at_mixin_word() && !names_enclosing_class) {
                return receiver;
            }
            // `unaryMessage ← ["<-:"] name [typeArguments] !":"`: a
            // name, type arguments and `:` are a generic keyword, the
            // keyword message's (`r[syntax.generic-keyword]`) -- but for the
            // class an outer send names, which `outerSend → "outer"
            // [typeArguments] name [typeArguments]` takes whatever follows
            // it, so that `outer A[T]: x` sends nothing to `outer`.
            if !names_enclosing_class && self.at_generic_keyword() {
                self.restore(before);
                return receiver;
            }
            let selector_token = self.bump();
            let selector_name = self.text(selector_token).to_string();
            let role = if names_enclosing_class {
                "name an enclosing class after `outer`"
            } else {
                "be a message selector"
            };
            self.refuse_reserved_word(&selector_name, selector_token.span, role);
            // `foo bar[E]` — type arguments on a unary send result.
            let type_arguments = self.take_type_arguments();
            let span = expression_span(&receiver).merge(through_arguments(
                selector_token.span,
                type_arguments.as_ref(),
            ));
            receiver = bare(ExpressionKind::Send(Box::new(Send {
                span,
                receiver,
                message: MessageSend {
                    selector: Selector::Unary(selector_name),
                    arguments: Vec::new(),
                    eventual,
                    type_arguments,
                    comments: Vec::new(),
                    selector_spans: vec![selector_token.span],
                    span,
                },
            })));
        }
    }

    fn parse_binary_messages(&mut self, mut receiver: Expression) -> Expression {
        loop {
            let eventual =
                self.eat_eventual_send_operator(None, |parser| parser.at_binary_message());
            if !self.at_binary_message() {
                return receiver;
            }
            let (operator, operator_span, argument) = self.parse_binary_operator_and_argument();
            let span = expression_span(&receiver).merge(expression_span(&argument));
            receiver = bare(ExpressionKind::Send(Box::new(Send {
                span,
                receiver,
                message: MessageSend {
                    selector: Selector::Binary(operator),
                    arguments: vec![argument],
                    eventual,
                    type_arguments: None,
                    comments: Vec::new(),
                    selector_spans: vec![operator_span],
                    span,
                },
            })));
        }
    }

    /// `binarySelector unaryExpression`, the cursor at the selector.
    fn parse_binary_operator_and_argument(&mut self) -> (String, crate::span::Span, Expression) {
        if self.at_kind(TokenKind::Number) {
            self.split_negative_number();
        }
        let (operator, operator_span) = self.take_binary_selector();
        let argument =
            self.with_expression_rule("syntax.primary", |parser| parser.parse_unary_message());
        (operator, operator_span, argument)
    }

    /// `keywordMsg → (keyword binaryExpression)+` sent to `receiver`.
    fn parse_keyword_messages(&mut self, receiver: Expression) -> Expression {
        let eventual = self.eat_eventual_send_operator(None, |parser| {
            parser.at_kind(TokenKind::Keyword)
                || parser.at_generic_keyword()
                || parser.at_throwing_type_arguments()
        });
        let start = expression_span(&receiver);
        let (selector, selector_spans, arguments, type_arguments, end) =
            self.parse_keyword_parts(start);
        let span = start.merge(end);
        bare(ExpressionKind::Send(Box::new(Send {
            span,
            receiver,
            message: MessageSend {
                selector: Selector::Keyword(selector),
                arguments,
                eventual,
                type_arguments,
                comments: Vec::new(),
                selector_spans,
                span,
            },
        })))
    }

    /// The `(keyword binaryExpression)+` at the cursor, its first keyword
    /// maybe a generic one (`r[syntax.generic-keyword]`): the selector, the
    /// span of each keyword (a generic one's its name alone, without its
    /// `:`), the arguments, the generic keyword's type arguments, and the
    /// span of the last argument (`start` when there is none).
    pub(super) fn parse_keyword_parts(
        &mut self,
        start: crate::span::Span,
    ) -> (
        String,
        Vec<crate::span::Span>,
        Vec<Expression>,
        Option<TypeArguments>,
        crate::span::Span,
    ) {
        let mut selector = String::new();
        let mut selector_spans = Vec::new();
        let mut arguments = Vec::new();
        let mut type_arguments = None;
        let mut end = start;
        if !self.at_kind(TokenKind::Keyword)
            && (self.at_generic_keyword() || self.at_throwing_type_arguments())
        {
            let (keyword, generic_arguments) = self.parse_generic_keyword();
            type_arguments = generic_arguments;
            selector_spans.push(keyword.span);
            selector.push_str(&keyword.name);
            selector.push(':');
            let argument =
                self.with_expression_rule("syntax.primary", |parser| parser.parse_binary_message());
            end = expression_span(&argument);
            arguments.push(argument);
        }
        while self.at_kind(TokenKind::Keyword) {
            let keyword = self.bump();
            selector_spans.push(keyword.span);
            selector.push_str(self.text(keyword).trim_end_matches(':'));
            selector.push(':');
            let argument =
                self.with_expression_rule("syntax.primary", |parser| parser.parse_binary_message());
            end = expression_span(&argument);
            arguments.push(argument);
        }
        (selector, selector_spans, arguments, type_arguments, end)
    }

    /// §5.4.3: a setter keyword begins an expression and is sent to the
    /// implicit receiver; after a receiver, `receiver x:: v` is no message
    /// at all -- `keywordMsg` takes `keyword`, never `setterKeyword`.
    fn refuse_setter_after_receiver(&mut self) {
        if self.at_kind(TokenKind::SetterKeyword) {
            let token = self.bump();
            self.push_refusal(
                token.span,
                "a setter send `name:: value` stands only at the start of an expression (§5.4.3)",
                "syntax.expression",
            );
            let _ = self.parse_binary_message();
        }
    }

    /// `cascadeMsg → semicolon (keywordMsg | binaryMsg | unarySelector)`,
    /// the cursor after the `;`. `None` when no message is there: a cascade
    /// message the source does not have is left out.
    fn parse_cascade_message(&mut self) -> Option<MessageSend> {
        let start = self.current().span;
        let refusals_before = self.diagnostics.len();
        // `cascade ← (";" (keywordMessage | binaryMessage |
        // unaryMessage)^syntax.cascade)+`: a `<-:` no message follows is
        // the cascade message's failure (`r[syntax.cascade]`).
        let eventual = self.eat_eventual_send_operator(Some("syntax.cascade"), |parser| {
            parser.at_kind(TokenKind::Keyword) || parser.at_binary_message() || parser.at_name()
        });
        if self.at_kind(TokenKind::Keyword) || self.at_generic_keyword() {
            let (selector, selector_spans, arguments, type_arguments, end) =
                self.parse_keyword_parts(start);
            return Some(MessageSend {
                selector: Selector::Keyword(selector),
                arguments,
                eventual,
                type_arguments,
                comments: Vec::new(),
                selector_spans,
                span: start.merge(end),
            });
        }
        if self.at_binary_message() {
            let (operator, operator_span, argument) = self.parse_binary_operator_and_argument();
            return Some(MessageSend {
                selector: Selector::Binary(operator),
                eventual,
                type_arguments: None,
                comments: Vec::new(),
                selector_spans: vec![operator_span],
                span: start.merge(expression_span(&argument)),
                arguments: vec![argument],
            });
        }
        if self.at_name() {
            let selector_token = self.bump();
            let selector_name = self.text(selector_token).to_string();
            self.refuse_reserved_word(&selector_name, selector_token.span, "be a message selector");
            let type_arguments = self.take_type_arguments();
            return Some(MessageSend {
                selector: Selector::Unary(selector_name),
                arguments: Vec::new(),
                eventual,
                comments: Vec::new(),
                selector_spans: vec![selector_token.span],
                span: through_arguments(selector_token.span, type_arguments.as_ref()),
                type_arguments,
            });
        }
        // A setter keyword right after the `;` begins none of the three
        // messages, so the cascade's label refuses it before the
        // expression's `!setterKeyword` is reached, as the reference
        // parser does (`r[syntax.cascade]`). The editor's tree goes on
        // past it -- the setter and its argument taken, refused once,
        // even after a `<-:` already refused there -- so that a later
        // `; baz` stays a cascade message.
        let token = self.current();
        if token.kind == TokenKind::SetterKeyword {
            if self.diagnostics.len() == refusals_before {
                self.push_refusal(token.span, "expected a message after `;`", "syntax.cascade");
            }
            self.bump();
            let _ = self.parse_binary_message();
        } else {
            self.push_refusal(token.span, "expected a message after `;`", "syntax.cascade");
        }
        None
    }

    /// Whether a message begins here (`&messageBegins`, `r[syntax.super]`): a
    /// unary, binary or keyword message, after a `<-:` or not. A `<-:` no
    /// message follows begins none, so that `super <-:` is refused as a
    /// `super` without its message, under the rule of the place the
    /// message was expected, as `x foo; <-:` is under the cascade's.
    fn at_message(&mut self) -> bool {
        if self.at_kind(TokenKind::EventualSendOperator) {
            self.position += 1;
            let message_follows = self.at_message_after_operator();
            self.position -= 1;
            return message_follows;
        }
        self.at_message_after_operator()
    }

    /// Whether a unary, binary or keyword message begins here.
    fn at_message_after_operator(&self) -> bool {
        self.at_name() || self.at_binary_operator() || self.at_kind(TokenKind::Keyword)
    }

    /// Whether a keyword message sent to the implicit receiver starts
    /// here: in NewspeakNext, `implicitKeywordMessage`, whose generic
    /// keyword is `name but not "return"`, so that `return[T]: x` with
    /// no receiver before it is no send but a `return` the primary
    /// refuses (`r[syntax.next.return]`); the other reserved words name
    /// such a send as in Newspeak3, `self[T]: x` sending `self:`, and
    /// after a receiver `self return[T]: x` sends `return:`.
    fn at_implicit_keyword_message(&mut self) -> bool {
        if self.dialect == Dialect::NewspeakNext {
            let offset = usize::from(self.at_kind(TokenKind::EventualSendOperator));
            let names_return = self
                .tokens
                .get(self.position + offset)
                .is_some_and(|token| {
                    token.kind == TokenKind::Identifier && self.text(*token) == "return"
                });
            if names_return {
                return false;
            }
        }
        self.at_keyword_message()
    }

    fn at_keyword_message(&mut self) -> bool {
        if self.at_kind(TokenKind::Keyword)
            || (self.at_kind(TokenKind::EventualSendOperator) && self.peek2() == TokenKind::Keyword)
        {
            return true;
        }
        if self.at_kind(TokenKind::EventualSendOperator) {
            // `keywordMessage ← genericKeywordMessage | …`, whose
            // `genericKeyword ← name typeArguments ":"` commits at the `[`:
            // type arguments that do not derive throw their label
            // (`r[syntax.type]`), so that `<-: a [` is refused there, as `a
            // [` is, rather than read as no message at all.
            let checkpoint = self.begin_lookahead();
            self.bump();
            let generic = self.at_generic_keyword() || self.at_throwing_type_arguments();
            self.end_lookahead(checkpoint);
            return generic;
        }
        self.at_generic_keyword()
    }

    /// Whether a binary message starts here: a binary selector with an
    /// operand after it. `=`, `<`, `>`, `|` and `||` have tokens of their own
    /// for the declaration syntax but are binary selectors too (§4.2's
    /// `specialCharacter`), a `||` with the special characters touching it is
    /// one selector (`Parser::binary_selector_end`), and a negative number
    /// against its left operand is `-` and a number (§4.2's `binSel`, `3 -4`
    /// subtracts). Like the
    /// PEG's `binaryMsg*`, a selector with no operand after it is not taken:
    /// a slot section's closing `|` stays one.
    pub(super) fn at_binary_operator(&self) -> bool {
        match self.peek() {
            TokenKind::Number => self.text(self.current()).starts_with('-'),
            TokenKind::BinarySelector
            | TokenKind::Equals
            | TokenKind::LessThan
            | TokenKind::GreaterThan
            | TokenKind::Bar
            | TokenKind::DoubleBar => starts_primary(self.kind_at(self.binary_selector_end())),
            _ => false,
        }
    }

    /// Whether a binary message the PEG's `binaryMessage` reads begins
    /// here: a binary operator whose operand begins, but in NewspeakNext
    /// never one before `return`, which names nothing and so begins no
    /// primary (`r[syntax.next.return]`), so that `a - return` ends its
    /// messages before the `-` as `a - )` does. `&messageBegins`, which
    /// the book writes over tokens alone, still counts such an operator
    /// (`at_binary_operator`).
    pub(super) fn at_binary_message(&self) -> bool {
        if !self.at_binary_operator() {
            return false;
        }
        let operand = self.binary_selector_end();
        !(self.dialect == Dialect::NewspeakNext
            && self.tokens.get(operand).is_some_and(|token| {
                token.kind == TokenKind::Identifier && self.text(*token) == "return"
            }))
    }

    /// Splits a negative number at the cursor into its `-` and the number
    /// after it, for the place where the PEG reads the `-` as a binary
    /// selector (`Lexer::lex_number`).
    pub(super) fn split_negative_number(&mut self) {
        let token = self.current();
        let start = token.span.start;
        self.split_current(
            crate::token::Token {
                kind: TokenKind::BinarySelector,
                span: crate::span::Span::new(start, start + 1),
            },
            &[crate::token::Token {
                kind: TokenKind::Number,
                span: crate::span::Span::new(start + 1, token.span.end),
            }],
        );
    }

    /// §5.6's `<-:`, which stands before a message and nowhere else: consumed
    /// when the message after it is one `message_follows` accepts, left in
    /// place otherwise. Where `rule` is given -- a cascade's message,
    /// whose label throws there -- a `<-:` no message follows is refused
    /// under it; an expression's messages leave it to the end of the
    /// expression, `!"<-:"^syntax.eventual-send`, or to the construct
    /// around them (`Parser::refuse_what_follows_an_expression`). The
    /// send is parsed as an ordinary one: there are no actors to send it
    /// to (`docs/design/frontend.md`, "What is kept but ignored, and what a
    /// reprint drops"). Answers whether the operator was consumed for a
    /// message of this kind, which then records `eventual`.
    fn eat_eventual_send_operator(
        &mut self,
        rule: Option<&'static str>,
        message_follows: impl Fn(&mut Self) -> bool,
    ) -> bool {
        if !self.at_kind(TokenKind::EventualSendOperator) {
            return false;
        }
        let operator = self.bump();
        if message_follows(self) {
            return true;
        }
        let no_message =
            !(self.at_kind(TokenKind::Keyword) || self.at_binary_operator() || self.at_name());
        if let Some(rule) = rule.filter(|_| no_message) {
            self.push_refusal(operator.span, "expected a message after `<-:` (§5.6)", rule);
            return false;
        }
        self.position -= 1;
        false
    }

    /// `expression ← opensLevel(setterKeyword)* sendExpression
    /// !setterKeyword^syntax.expression !"<-:"^syntax.eventual-send`: a
    /// setter keyword after a whole expression -- a cascade's too, `x foo;
    /// bar y:: 1` -- is no message of it, and a `<-:` left there began
    /// none -- `self <-:`, `x at: 1 <-: put: 2`; each is refused there.
    fn refuse_what_follows_an_expression(&mut self) {
        self.refuse_setter_after_receiver();
        if self.at_kind(TokenKind::EventualSendOperator) {
            let operator = self.bump();
            self.push_refusal(
                operator.span,
                "expected a message after `<-:` (§5.6)",
                "syntax.eventual-send",
            );
        }
    }
}

/// Whether `expression` is an outer send's receiver alone, `outer Bank`:
/// the class's name sent to `outer` and no message after it.
fn names_enclosing_object(expression: &Expression) -> bool {
    let ExpressionKind::Send(send) = &expression.kind else {
        return false;
    };
    matches!(&send.receiver.kind, ExpressionKind::Identifier(identifier) if identifier.name == "outer")
}

/// Whether a token of this kind can begin a `primary` (§5.4.3): a name, a
/// literal -- `<` opening a pattern -- a block or a parenthesized
/// expression.
pub(super) fn starts_primary(kind: TokenKind) -> bool {
    super::is_name(kind)
        || matches!(
            kind,
            TokenKind::Number
                | TokenKind::String
                | TokenKind::StringHead
                | TokenKind::Symbol
                | TokenKind::LeftParenthesis
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
                | TokenKind::LessThan
        )
}

pub(super) fn expression_span(expression: &Expression) -> crate::span::Span {
    expression.span
}

/// `span` widened over the type arguments after it, if any.
pub(super) fn through_arguments(
    span: crate::span::Span,
    arguments: Option<&crate::ast::TypeArguments>,
) -> crate::span::Span {
    arguments.map_or(span, |arguments| span.merge(arguments.span))
}

/// An expression of `kind` with nothing around it, spanning the shape.
pub(super) fn bare(kind: ExpressionKind) -> Expression {
    let span = kind.span();
    Expression::bare(kind, span)
}
