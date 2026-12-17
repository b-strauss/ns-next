//! A module with its layout erased, so two parses that say the same
//! compare equal however they are laid out.

use crate::ast::*;
use crate::comment::CommentKind;
use crate::span::Span;

impl Module {
    /// This module with every position erased -- spans, delimiters' spans
    /// and block comments' columns zeroed, and every comment's `placement`
    /// set to `OwnLine`, since where a comment stands on its line is
    /// layout -- so two parses of differently laid out sources compare
    /// equal when they say the same; anchors stay compared. A block
    /// comment's continuation lines lose as much leading whitespace as its
    /// column, at most what they have: the indentation they keep is the
    /// one relative to `(*`, which a reprint moves with it.
    ///
    /// An empty part reads as absent, because a reprint drops it: a header
    /// slot section without a slot and without a comment between its bars
    /// (`| |`, `||`, `|| ||`) has no `slot_delimiters`, such temporaries
    /// no `temporaries_delimiters`, and a class side without a member and
    /// without a comment is no `class_side`. The attachment counts none of
    /// their tokens (`attach.rs`), so dropping them moves no comment.
    pub fn without_positions(&self) -> Module {
        let mut module = self.clone();
        erase(&mut module);
        module
    }
}

const NOWHERE: Span = Span { start: 0, end: 0 };

/// A node whose positions are still to be erased.
enum Pending<'tree> {
    Class(&'tree mut ClassDeclaration),
    Side(&'tree mut ClassBody),
    Superclass(&'tree mut SuperclassClause),
    Slot(&'tree mut SlotDeclaration),
    Method(&'tree mut MethodDeclaration),
    Body(&'tree mut CodeBody),
    Statement(&'tree mut Statement),
    Expression(&'tree mut Expression),
    Message(&'tree mut MessageSend),
    Block(&'tree mut BlockExpression),
}

/// One walk over the tree, from a stack rather than by recursion: a chain
/// of messages nests as deep as the source is long.
fn erase(module: &mut Module) {
    let Module {
        language_id,
        dialect: _,
        category,
        root_class,
        comments,
        span,
    } = module;
    *span = NOWHERE;
    if let Some(identifier) = language_id {
        identifier.span = NOWHERE;
    }
    if let Some(category) = category {
        category.span = NOWHERE;
    }
    erase_comments(comments);
    let mut pending = vec![Pending::Class(root_class)];
    while let Some(node) = pending.pop() {
        match node {
            Pending::Class(class) => erase_class(class, &mut pending),
            Pending::Side(side) => erase_side(side, &mut pending),
            Pending::Superclass(clause) => {
                let SuperclassClause {
                    receiver,
                    receiver_type_arguments,
                    messages,
                    comments,
                    span,
                } = clause;
                match receiver {
                    SuperclassReceiver::Name { prefix, name } => {
                        if let Some(SuperclassPrefix::Outer(outer)) = prefix {
                            outer.span = NOWHERE;
                        }
                        name.span = NOWHERE;
                    }
                    SuperclassReceiver::Parenthesized { expression, name } => {
                        name.span = NOWHERE;
                        pending.push(Pending::Expression(expression));
                    }
                }
                erase_arguments(receiver_type_arguments);
                erase_comments(comments);
                *span = NOWHERE;
                pending.extend(messages.iter_mut().map(Pending::Message));
            }
            Pending::Slot(slot) => {
                let SlotDeclaration {
                    name,
                    type_annotation,
                    initializer,
                    comments,
                    span,
                    ..
                } = slot;
                name.span = NOWHERE;
                erase_annotation(type_annotation);
                erase_comments(comments);
                *span = NOWHERE;
                pending.extend(initializer.as_mut().map(Pending::Expression));
            }
            Pending::Method(method) => {
                let MethodDeclaration {
                    pattern,
                    return_type,
                    where_clause,
                    body,
                    body_delimiters,
                    comments,
                    span,
                    ..
                } = method;
                erase_pattern(pattern);
                erase_annotation(return_type);
                erase_where_clause(where_clause);
                erase_delimiters(body_delimiters);
                erase_comments(comments);
                *span = NOWHERE;
                pending.push(Pending::Body(body));
            }
            Pending::Body(body) => {
                let CodeBody {
                    temporaries,
                    temporaries_delimiters,
                    statements,
                    comments,
                    span,
                } = body;
                if temporaries.is_empty() && !holds_a_comment(*temporaries_delimiters, comments) {
                    *temporaries_delimiters = None;
                }
                erase_delimiters(temporaries_delimiters);
                erase_comments(comments);
                *span = NOWHERE;
                pending.extend(temporaries.iter_mut().map(Pending::Slot));
                pending.extend(statements.iter_mut().map(Pending::Statement));
            }
            Pending::Statement(statement) => {
                let Statement {
                    kind,
                    comments,
                    span,
                } = statement;
                erase_comments(comments);
                *span = NOWHERE;
                let (StatementKind::Expression(expression) | StatementKind::Return(expression)) =
                    kind;
                pending.push(Pending::Expression(expression));
            }
            Pending::Expression(expression) => erase_expression(expression, &mut pending),
            Pending::Message(message) => {
                let MessageSend {
                    arguments,
                    type_arguments,
                    comments,
                    selector_spans,
                    span,
                    ..
                } = message;
                erase_arguments(type_arguments);
                erase_comments(comments);
                selector_spans
                    .iter_mut()
                    .for_each(|selector_span| *selector_span = NOWHERE);
                *span = NOWHERE;
                pending.extend(arguments.iter_mut().map(Pending::Expression));
            }
            Pending::Block(block) => {
                let BlockExpression {
                    parameters,
                    body,
                    delimiters,
                    comments,
                    span,
                } = block;
                parameters.iter_mut().for_each(erase_parameter);
                erase_delimiters(delimiters);
                erase_comments(comments);
                *span = NOWHERE;
                pending.push(Pending::Body(body));
            }
        }
    }
}

fn erase_class<'tree>(class: &'tree mut ClassDeclaration, pending: &mut Vec<Pending<'tree>>) {
    let ClassDeclaration {
        name,
        type_parameters,
        factory,
        factory_return_type,
        factory_where_clause,
        superclass,
        mixin_applications,
        instance_side,
        class_side,
        comments,
        span,
        ..
    } = class;
    if class_side
        .as_ref()
        .is_some_and(|side| side.members.is_empty() && side.comments.is_empty())
    {
        *class_side = None;
    }
    name.span = NOWHERE;
    erase_type_parameters(type_parameters);
    if let Some(pattern) = factory {
        erase_pattern(pattern);
    }
    erase_annotation(factory_return_type);
    erase_where_clause(factory_where_clause);
    erase_comments(comments);
    *span = NOWHERE;
    pending.extend(superclass.as_mut().map(Pending::Superclass));
    pending.extend(mixin_applications.iter_mut().map(Pending::Superclass));
    pending.push(Pending::Side(instance_side));
    pending.extend(class_side.as_mut().map(Pending::Side));
}

fn erase_side<'tree>(side: &'tree mut ClassBody, pending: &mut Vec<Pending<'tree>>) {
    let ClassBody {
        header_slots,
        initializer_expressions,
        members,
        delimiters,
        members_delimiters,
        slot_delimiters,
        comments,
        span,
    } = side;
    if header_slots.is_empty() && !holds_a_comment(*slot_delimiters, comments) {
        *slot_delimiters = None;
    }
    erase_delimiters(delimiters);
    erase_delimiters(members_delimiters);
    erase_delimiters(slot_delimiters);
    erase_comments(comments);
    *span = NOWHERE;
    pending.extend(header_slots.iter_mut().map(Pending::Slot));
    pending.extend(initializer_expressions.iter_mut().map(Pending::Statement));
    pending.extend(members.iter_mut().map(|member| match member {
        Member::Class(class) => Pending::Class(class),
        Member::LazySlot(slot) => Pending::Slot(slot),
        Member::Method(method) => Pending::Method(method),
    }));
}

fn erase_expression<'tree>(expression: &'tree mut Expression, pending: &mut Vec<Pending<'tree>>) {
    let Expression {
        kind,
        parentheses,
        type_arguments,
        comments,
        span,
        ..
    } = expression;
    for parenthesis in parentheses.iter_mut() {
        parenthesis.delimiters.open = NOWHERE;
        parenthesis.delimiters.close = parenthesis.delimiters.close.map(|_| NOWHERE);
    }
    erase_arguments(type_arguments);
    erase_comments(comments);
    *span = NOWHERE;
    match kind {
        ExpressionKind::Identifier(identifier) => identifier.span = NOWHERE,
        ExpressionKind::Literal(Literal::Pattern(pattern)) => {
            erase_pattern_literal(pattern, pending)
        }
        ExpressionKind::Literal(literal) => erase_literal(literal),
        ExpressionKind::Send(send) => {
            let Send {
                receiver,
                message,
                span,
            } = &mut **send;
            *span = NOWHERE;
            pending.push(Pending::Expression(receiver));
            pending.push(Pending::Message(message));
        }
        ExpressionKind::Cascade(cascade) => {
            let Cascade {
                receiver,
                first,
                rest,
                span,
            } = &mut **cascade;
            *span = NOWHERE;
            pending.push(Pending::Expression(receiver));
            pending.push(Pending::Message(first));
            pending.extend(rest.iter_mut().map(Pending::Message));
        }
        ExpressionKind::Assign {
            target,
            value,
            span,
        } => {
            target.span = NOWHERE;
            *span = NOWHERE;
            pending.push(Pending::Expression(value));
        }
        ExpressionKind::Block(block) => pending.push(Pending::Block(block)),
        ExpressionKind::DynamicArray { elements, span } => {
            *span = NOWHERE;
            pending.extend(elements.iter_mut().map(Pending::Expression));
        }
        ExpressionKind::Interpolation(interpolation) => {
            let Interpolation { parts, span } = &mut **interpolation;
            *span = NOWHERE;
            for part in parts {
                match part {
                    InterpolationPart::Text { span, .. } => *span = NOWHERE,
                    InterpolationPart::Expression(expression) => {
                        pending.push(Pending::Expression(expression));
                    }
                }
            }
        }
        ExpressionKind::ObjectLiteral(literal) => {
            let ObjectLiteral {
                superclass,
                mixin_applications,
                body,
                class_side,
                span,
            } = &mut **literal;
            *span = NOWHERE;
            pending.extend(superclass.as_mut().map(Pending::Superclass));
            pending.extend(mixin_applications.iter_mut().map(Pending::Superclass));
            pending.push(Pending::Side(body));
            pending.extend(class_side.as_mut().map(Pending::Side));
        }
    }
}

fn erase_literal(literal: &mut Literal) {
    match literal {
        Literal::Integer { span, .. }
        | Literal::Float { span, .. }
        | Literal::String { span, .. }
        | Literal::Symbol { span, .. }
        | Literal::Boolean { span, .. }
        | Literal::Nil { span } => *span = NOWHERE,
        // A pattern's expressions are `erase_pattern_literal`'s.
        Literal::Pattern(pattern) => pattern.span = NOWHERE,
    }
}

/// A pattern literal's positions; its nesting is bounded by the parser's
/// depth limit, so the recursion is too. Its tuples' expressions go to
/// `pending`.
fn erase_pattern_literal<'tree>(pattern: &'tree mut Pattern, pending: &mut Vec<Pending<'tree>>) {
    let Pattern {
        body,
        delimiters,
        comments,
        span,
    } = pattern;
    *span = NOWHERE;
    delimiters.open = NOWHERE;
    delimiters.close = delimiters.close.map(|_| NOWHERE);
    erase_comments(comments);
    let literal =
        |literal: &'tree mut PatternLiteral, pending: &mut Vec<Pending<'tree>>| match literal {
            PatternLiteral::Integer { span, .. }
            | PatternLiteral::Float { span, .. }
            | PatternLiteral::String { span, .. }
            | PatternLiteral::Symbol { span, .. } => *span = NOWHERE,
            PatternLiteral::Tuple(tuple) => pending.push(Pending::Expression(tuple)),
        };
    match body {
        PatternBody::Wildcard(span) => *span = NOWHERE,
        PatternBody::Literal(value) => literal(value, pending),
        PatternBody::Keywords(keywords) => {
            for keyword in keywords {
                keyword.keyword.span = NOWHERE;
                match &mut keyword.value {
                    None => {}
                    Some(PatternValue::Wildcard(span)) => *span = NOWHERE,
                    Some(PatternValue::Literal(value)) => literal(value, pending),
                    Some(PatternValue::Binding(name)) => name.span = NOWHERE,
                    Some(PatternValue::Nested(nested)) => erase_pattern_literal(nested, pending),
                }
            }
        }
    }
}

fn erase_pattern(pattern: &mut MessagePattern) {
    match pattern {
        MessagePattern::Unary {
            selector,
            type_parameters,
        } => {
            selector.span = NOWHERE;
            erase_type_parameters(type_parameters);
        }
        MessagePattern::Binary {
            selector,
            parameter,
        } => {
            selector.span = NOWHERE;
            erase_parameter(parameter);
        }
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            erase_arguments(type_arguments);
            for part in parts {
                part.keyword.span = NOWHERE;
                erase_parameter(&mut part.parameter);
            }
        }
    }
}

fn erase_parameter(parameter: &mut Parameter) {
    parameter.name.span = NOWHERE;
    erase_annotation(&mut parameter.type_annotation);
}

fn erase_annotation(annotation: &mut Option<TypeAnnotation>) {
    if let Some(annotation) = annotation {
        annotation.span = NOWHERE;
        annotation.delimiters.open = NOWHERE;
        annotation.delimiters.close = annotation.delimiters.close.map(|_| NOWHERE);
        erase_type(&mut annotation.expression);
    }
}

/// A type expression's positions; its nesting is bounded by the parser's
/// depth limit, so the recursion is too.
fn erase_type(expression: &mut TypeExpression) {
    expression.span = NOWHERE;
    erase_comments(&mut expression.comments);
    match &mut expression.kind {
        TypeExpressionKind::Primary(primary) => erase_primary(primary),
        TypeExpressionKind::Term { factor, operators } => {
            erase_type(factor);
            operators.iter_mut().for_each(erase_primary);
        }
        TypeExpressionKind::Combined { operands, .. } => operands.iter_mut().for_each(erase_type),
        TypeExpressionKind::Block {
            parameters, result, ..
        } => {
            parameters.iter_mut().for_each(erase_type);
            if let Some(result) = result {
                erase_type(result);
            }
        }
        TypeExpressionKind::Tuple(elements) => elements.iter_mut().for_each(erase_type),
        TypeExpressionKind::Parenthesized(inner) => erase_type(inner),
    }
}

fn erase_primary(primary: &mut TypePrimary) {
    primary.name.span = NOWHERE;
    erase_arguments(&mut primary.arguments);
}

fn erase_arguments(arguments: &mut Option<TypeArguments>) {
    if let Some(arguments) = arguments {
        arguments.span = NOWHERE;
        arguments.arguments.iter_mut().for_each(erase_type);
    }
}

fn erase_type_parameters(parameters: &mut Option<TypeParameters>) {
    if let Some(parameters) = parameters {
        parameters.span = NOWHERE;
        for parameter in &mut parameters.parameters {
            parameter.name.span = NOWHERE;
            if let Some(bound) = &mut parameter.bound {
                erase_type(bound);
            }
        }
    }
}

fn erase_where_clause(clause: &mut Option<WhereClause>) {
    if let Some(clause) = clause {
        clause.span = NOWHERE;
        for entry in &mut clause.entries {
            entry.name.span = NOWHERE;
            entry.span = NOWHERE;
            if let Some(bound) = &mut entry.bound {
                erase_type(bound);
            }
            erase_inference(&mut entry.inference);
        }
    }
}

fn erase_inference(inference: &mut InferenceExpression) {
    match inference {
        InferenceExpression::Message {
            selector_spans,
            argument,
            span,
            ..
        } => {
            selector_spans
                .iter_mut()
                .for_each(|selector_span| *selector_span = NOWHERE);
            *span = NOWHERE;
            erase_inference(argument);
        }
        InferenceExpression::Argument { argument, span, .. } => {
            *span = NOWHERE;
            if let Some(argument) = argument {
                erase_inference(argument);
            }
        }
        InferenceExpression::ReceiverType { span } => *span = NOWHERE,
        InferenceExpression::ReturnType { argument, span } => {
            *span = NOWHERE;
            erase_inference(argument);
        }
    }
}

fn erase_delimiters(delimiters: &mut Option<Delimiters>) {
    if let Some(delimiters) = delimiters {
        delimiters.open = NOWHERE;
        delimiters.close = delimiters.close.map(|_| NOWHERE);
    }
}

/// Whether one of `comments` stands between `delimiters`, or inside one of
/// them -- between the two bars of a simultaneous slot section's
/// (`r[syntax.vertical-bar]`); a part that was never closed holds whatever
/// the recovery gave it.
pub(crate) fn holds_a_comment(
    delimiters: Option<Delimiters>,
    comments: &[AttachedComment],
) -> bool {
    let Some(Delimiters { open, close }) = delimiters else {
        return false;
    };
    let Some(close) = close else {
        return true;
    };
    comments
        .iter()
        .any(|comment| open.start <= comment.span.start && comment.span.end <= close.end)
}

fn erase_comments(comments: &mut [AttachedComment]) {
    for comment in comments {
        if comment.kind == CommentKind::Block {
            let column = comment.column as usize;
            for line in comment.lines.iter_mut().skip(1) {
                let indentation = line
                    .chars()
                    .take(column)
                    .take_while(|character| character.is_whitespace())
                    .map(char::len_utf8)
                    .sum::<usize>();
                line.replace_range(..indentation, "");
            }
        }
        comment.column = 0;
        comment.placement = Placement::OwnLine;
        comment.span = NOWHERE;
    }
}
