//! Every position of a module, walked once: erased, so two parses that
//! say the same compare equal however they are laid out; moved, so a
//! module read from an older text stands where an edit put its nodes; and
//! its comments removed, so that they can be attached afresh.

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
        walk(&mut module, &mut Eraser);
        module
    }

    /// Every offset at or after `from` moves by `delta`: each span's start
    /// and end, a delimiter's, a selector's and an attached comment's, the
    /// two ends of a span each on its own, so that a node holding `from`
    /// grows or shrinks by `delta`. A block comment's column, which counts
    /// from its line's start, stays: the language server's incremental
    /// entry removes the comments before it moves a module and attaches
    /// them afresh after (`Module::clear_comments`,
    /// `crate::attach_comments_for_editor`).
    ///
    /// An offset that `delta` would move below zero or past `u32::MAX` is
    /// a caller's bug: a debug build panics, and a release build stops it
    /// at the bound.
    pub fn shift_offsets_from(&mut self, from: u32, delta: i64) {
        if delta != 0 {
            walk(self, &mut Shift { from, delta });
        }
    }

    /// Every attached comment removed, at every node, so that
    /// `crate::attach_comments_for_editor` attaches afresh.
    pub fn clear_comments(&mut self) {
        walk(self, &mut ClearComments);
    }
}

/// What a walk over a module does at each position: at each span, at
/// each node's comments, and at a class, a side and a code body before
/// their parts are walked.
trait Positions {
    fn span(&mut self, span: &mut Span);
    fn comments(&mut self, comments: &mut Vec<AttachedComment>);
    fn class(&mut self, _class: &mut ClassDeclaration) {}
    fn side(&mut self, _side: &mut ClassBody) {}
    fn body(&mut self, _body: &mut CodeBody) {}
}

const NOWHERE: Span = Span { start: 0, end: 0 };

/// `Module::without_positions`'s walk.
struct Eraser;

impl Positions for Eraser {
    fn span(&mut self, span: &mut Span) {
        *span = NOWHERE;
    }

    fn comments(&mut self, comments: &mut Vec<AttachedComment>) {
        erase_comments(comments);
    }

    fn class(&mut self, class: &mut ClassDeclaration) {
        if class
            .class_side
            .as_ref()
            .is_some_and(|side| side.members.is_empty() && side.comments.is_empty())
        {
            class.class_side = None;
        }
    }

    fn side(&mut self, side: &mut ClassBody) {
        if side.header_slots.is_empty() && !holds_a_comment(side.slot_delimiters, &side.comments) {
            side.slot_delimiters = None;
        }
    }

    fn body(&mut self, body: &mut CodeBody) {
        if body.temporaries.is_empty()
            && !holds_a_comment(body.temporaries_delimiters, &body.comments)
        {
            body.temporaries_delimiters = None;
        }
    }
}

/// `Module::shift_offsets_from`'s walk.
struct Shift {
    from: u32,
    delta: i64,
}

impl Shift {
    fn offset(&self, offset: &mut u32) {
        if *offset >= self.from {
            let moved = i64::from(*offset) + self.delta;
            debug_assert!(
                u32::try_from(moved).is_ok(),
                "an offset moves to {moved}, outside a span's range"
            );
            *offset = u32::try_from(moved.clamp(0, i64::from(u32::MAX))).unwrap_or(u32::MAX);
        }
    }
}

impl Positions for Shift {
    fn span(&mut self, span: &mut Span) {
        self.offset(&mut span.start);
        self.offset(&mut span.end);
    }

    fn comments(&mut self, comments: &mut Vec<AttachedComment>) {
        for comment in comments {
            self.span(&mut comment.span);
        }
    }
}

/// `Module::clear_comments`'s walk.
struct ClearComments;

impl Positions for ClearComments {
    fn span(&mut self, _span: &mut Span) {}

    fn comments(&mut self, comments: &mut Vec<AttachedComment>) {
        comments.clear();
    }
}

/// A node whose positions are still to be walked.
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
/// of messages nests as deep as the source is long. Each struct is
/// destructured whole where a new field could hold a position, so that
/// such a field fails to compile here.
fn walk<V: Positions>(module: &mut Module, visitor: &mut V) {
    let Module {
        language_id,
        dialect: _,
        category,
        root_class,
        comments,
        span,
    } = module;
    visitor.span(span);
    if let Some(identifier) = language_id {
        visitor.span(&mut identifier.span);
    }
    if let Some(category) = category {
        visitor.span(&mut category.span);
    }
    visitor.comments(comments);
    let mut pending = vec![Pending::Class(root_class)];
    while let Some(node) = pending.pop() {
        match node {
            Pending::Class(class) => walk_class(class, visitor, &mut pending),
            Pending::Side(side) => walk_side(side, visitor, &mut pending),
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
                            visitor.span(&mut outer.span);
                        }
                        visitor.span(&mut name.span);
                    }
                    SuperclassReceiver::Parenthesized { expression, name } => {
                        visitor.span(&mut name.span);
                        pending.push(Pending::Expression(expression));
                    }
                }
                walk_arguments(receiver_type_arguments, visitor);
                visitor.comments(comments);
                visitor.span(span);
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
                visitor.span(&mut name.span);
                walk_annotation(type_annotation, visitor);
                visitor.comments(comments);
                visitor.span(span);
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
                walk_pattern(pattern, visitor);
                walk_annotation(return_type, visitor);
                walk_where_clause(where_clause, visitor);
                walk_optional_delimiters(body_delimiters, visitor);
                visitor.comments(comments);
                visitor.span(span);
                pending.push(Pending::Body(body));
            }
            Pending::Body(body) => {
                visitor.body(body);
                let CodeBody {
                    temporaries,
                    temporaries_delimiters,
                    statements,
                    comments,
                    span,
                } = body;
                walk_optional_delimiters(temporaries_delimiters, visitor);
                visitor.comments(comments);
                visitor.span(span);
                pending.extend(temporaries.iter_mut().map(Pending::Slot));
                pending.extend(statements.iter_mut().map(Pending::Statement));
            }
            Pending::Statement(statement) => {
                let Statement {
                    kind,
                    comments,
                    span,
                } = statement;
                visitor.comments(comments);
                visitor.span(span);
                let (StatementKind::Expression(expression) | StatementKind::Return(expression)) =
                    kind;
                pending.push(Pending::Expression(expression));
            }
            Pending::Expression(expression) => walk_expression(expression, visitor, &mut pending),
            Pending::Message(message) => {
                let MessageSend {
                    arguments,
                    type_arguments,
                    comments,
                    selector_spans,
                    span,
                    ..
                } = message;
                walk_arguments(type_arguments, visitor);
                visitor.comments(comments);
                selector_spans
                    .iter_mut()
                    .for_each(|selector_span| visitor.span(selector_span));
                visitor.span(span);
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
                parameters
                    .iter_mut()
                    .for_each(|parameter| walk_parameter(parameter, visitor));
                walk_optional_delimiters(delimiters, visitor);
                visitor.comments(comments);
                visitor.span(span);
                pending.push(Pending::Body(body));
            }
        }
    }
}

fn walk_class<'tree, V: Positions>(
    class: &'tree mut ClassDeclaration,
    visitor: &mut V,
    pending: &mut Vec<Pending<'tree>>,
) {
    visitor.class(class);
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
    visitor.span(&mut name.span);
    walk_type_parameters(type_parameters, visitor);
    if let Some(pattern) = factory {
        walk_pattern(pattern, visitor);
    }
    walk_annotation(factory_return_type, visitor);
    walk_where_clause(factory_where_clause, visitor);
    visitor.comments(comments);
    visitor.span(span);
    pending.extend(superclass.as_mut().map(Pending::Superclass));
    pending.extend(mixin_applications.iter_mut().map(Pending::Superclass));
    pending.push(Pending::Side(instance_side));
    pending.extend(class_side.as_mut().map(Pending::Side));
}

fn walk_side<'tree, V: Positions>(
    side: &'tree mut ClassBody,
    visitor: &mut V,
    pending: &mut Vec<Pending<'tree>>,
) {
    visitor.side(side);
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
    walk_optional_delimiters(delimiters, visitor);
    walk_optional_delimiters(members_delimiters, visitor);
    walk_optional_delimiters(slot_delimiters, visitor);
    visitor.comments(comments);
    visitor.span(span);
    pending.extend(header_slots.iter_mut().map(Pending::Slot));
    pending.extend(initializer_expressions.iter_mut().map(Pending::Statement));
    pending.extend(members.iter_mut().map(|member| match member {
        Member::Class(class) => Pending::Class(class),
        Member::LazySlot(slot) => Pending::Slot(slot),
        Member::Method(method) => Pending::Method(method),
    }));
}

fn walk_expression<'tree, V: Positions>(
    expression: &'tree mut Expression,
    visitor: &mut V,
    pending: &mut Vec<Pending<'tree>>,
) {
    let Expression {
        kind,
        parentheses,
        type_arguments,
        comments,
        span,
        ..
    } = expression;
    for parenthesis in parentheses.iter_mut() {
        walk_delimiters(&mut parenthesis.delimiters, visitor);
    }
    walk_arguments(type_arguments, visitor);
    visitor.comments(comments);
    visitor.span(span);
    match kind {
        ExpressionKind::Identifier(identifier) => visitor.span(&mut identifier.span),
        ExpressionKind::Literal(Literal::Pattern(pattern)) => {
            walk_pattern_literal(pattern, visitor, pending)
        }
        ExpressionKind::Literal(literal) => walk_literal(literal, visitor),
        ExpressionKind::Send(send) => {
            let Send {
                receiver,
                message,
                span,
            } = &mut **send;
            visitor.span(span);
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
            visitor.span(span);
            pending.push(Pending::Expression(receiver));
            pending.push(Pending::Message(first));
            pending.extend(rest.iter_mut().map(Pending::Message));
        }
        ExpressionKind::Assign {
            target,
            value,
            span,
        } => {
            visitor.span(&mut target.span);
            visitor.span(span);
            pending.push(Pending::Expression(value));
        }
        ExpressionKind::Block(block) => pending.push(Pending::Block(block)),
        ExpressionKind::DynamicArray { elements, span } => {
            visitor.span(span);
            pending.extend(elements.iter_mut().map(Pending::Expression));
        }
        ExpressionKind::Interpolation(interpolation) => {
            let Interpolation { parts, span } = &mut **interpolation;
            visitor.span(span);
            for part in parts {
                match part {
                    InterpolationPart::Text { span, .. } => visitor.span(span),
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
            visitor.span(span);
            pending.extend(superclass.as_mut().map(Pending::Superclass));
            pending.extend(mixin_applications.iter_mut().map(Pending::Superclass));
            pending.push(Pending::Side(body));
            pending.extend(class_side.as_mut().map(Pending::Side));
        }
    }
}

fn walk_literal<V: Positions>(literal: &mut Literal, visitor: &mut V) {
    match literal {
        Literal::Integer { span, .. }
        | Literal::Float { span, .. }
        | Literal::String { span, .. }
        | Literal::Symbol { span, .. }
        | Literal::Boolean { span, .. }
        | Literal::Nil { span } => visitor.span(span),
        // A pattern's expressions are `walk_pattern_literal`'s.
        Literal::Pattern(pattern) => visitor.span(&mut pattern.span),
    }
}

/// A pattern literal's positions; its nesting is bounded by the parser's
/// depth limit, so the recursion is too. Its tuples' expressions go to
/// `pending`.
fn walk_pattern_literal<'tree, V: Positions>(
    pattern: &'tree mut Pattern,
    visitor: &mut V,
    pending: &mut Vec<Pending<'tree>>,
) {
    let Pattern {
        body,
        delimiters,
        comments,
        span,
    } = pattern;
    visitor.span(span);
    walk_delimiters(delimiters, visitor);
    visitor.comments(comments);
    fn literal<'tree, V: Positions>(
        literal: &'tree mut PatternLiteral,
        visitor: &mut V,
        pending: &mut Vec<Pending<'tree>>,
    ) {
        match literal {
            PatternLiteral::Integer { span, .. }
            | PatternLiteral::Float { span, .. }
            | PatternLiteral::String { span, .. }
            | PatternLiteral::Symbol { span, .. } => visitor.span(span),
            PatternLiteral::Tuple(tuple) => pending.push(Pending::Expression(tuple)),
        }
    }
    match body {
        PatternBody::Wildcard(span) => visitor.span(span),
        PatternBody::Literal(value) => literal(value, visitor, pending),
        PatternBody::Keywords(keywords) => {
            for keyword in keywords {
                visitor.span(&mut keyword.keyword.span);
                match &mut keyword.value {
                    None => {}
                    Some(PatternValue::Wildcard(span)) => visitor.span(span),
                    Some(PatternValue::Literal(value)) => literal(value, visitor, pending),
                    Some(PatternValue::Binding(name)) => visitor.span(&mut name.span),
                    Some(PatternValue::Nested(nested)) => {
                        walk_pattern_literal(nested, visitor, pending)
                    }
                }
            }
        }
    }
}

fn walk_pattern<V: Positions>(pattern: &mut MessagePattern, visitor: &mut V) {
    match pattern {
        MessagePattern::Unary {
            selector,
            type_parameters,
        } => {
            visitor.span(&mut selector.span);
            walk_type_parameters(type_parameters, visitor);
        }
        MessagePattern::Binary {
            selector,
            parameter,
        } => {
            visitor.span(&mut selector.span);
            walk_parameter(parameter, visitor);
        }
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            walk_arguments(type_arguments, visitor);
            for part in parts {
                visitor.span(&mut part.keyword.span);
                walk_parameter(&mut part.parameter, visitor);
            }
        }
    }
}

fn walk_parameter<V: Positions>(parameter: &mut Parameter, visitor: &mut V) {
    visitor.span(&mut parameter.name.span);
    walk_annotation(&mut parameter.type_annotation, visitor);
}

fn walk_annotation<V: Positions>(annotation: &mut Option<TypeAnnotation>, visitor: &mut V) {
    if let Some(annotation) = annotation {
        visitor.span(&mut annotation.span);
        walk_delimiters(&mut annotation.delimiters, visitor);
        walk_type(&mut annotation.expression, visitor);
    }
}

/// A type expression's positions; its nesting is bounded by the parser's
/// depth limit, so the recursion is too.
fn walk_type<V: Positions>(expression: &mut TypeExpression, visitor: &mut V) {
    visitor.span(&mut expression.span);
    visitor.comments(&mut expression.comments);
    match &mut expression.kind {
        TypeExpressionKind::Primary(primary) => walk_primary(primary, visitor),
        TypeExpressionKind::Term { factor, operators } => {
            walk_type(factor, visitor);
            operators
                .iter_mut()
                .for_each(|operator| walk_primary(operator, visitor));
        }
        TypeExpressionKind::Combined { operands, .. } => operands
            .iter_mut()
            .for_each(|operand| walk_type(operand, visitor)),
        TypeExpressionKind::Block {
            parameters, result, ..
        } => {
            parameters
                .iter_mut()
                .for_each(|parameter| walk_type(parameter, visitor));
            if let Some(result) = result {
                walk_type(result, visitor);
            }
        }
        TypeExpressionKind::Tuple(elements) => elements
            .iter_mut()
            .for_each(|element| walk_type(element, visitor)),
        TypeExpressionKind::Parenthesized(inner) => walk_type(inner, visitor),
    }
}

fn walk_primary<V: Positions>(primary: &mut TypePrimary, visitor: &mut V) {
    visitor.span(&mut primary.name.span);
    walk_arguments(&mut primary.arguments, visitor);
}

fn walk_arguments<V: Positions>(arguments: &mut Option<TypeArguments>, visitor: &mut V) {
    if let Some(arguments) = arguments {
        visitor.span(&mut arguments.span);
        arguments
            .arguments
            .iter_mut()
            .for_each(|argument| walk_type(argument, visitor));
    }
}

fn walk_type_parameters<V: Positions>(parameters: &mut Option<TypeParameters>, visitor: &mut V) {
    if let Some(parameters) = parameters {
        visitor.span(&mut parameters.span);
        for parameter in &mut parameters.parameters {
            visitor.span(&mut parameter.name.span);
            if let Some(bound) = &mut parameter.bound {
                walk_type(bound, visitor);
            }
        }
    }
}

fn walk_where_clause<V: Positions>(clause: &mut Option<WhereClause>, visitor: &mut V) {
    if let Some(clause) = clause {
        visitor.span(&mut clause.span);
        for entry in &mut clause.entries {
            visitor.span(&mut entry.name.span);
            visitor.span(&mut entry.span);
            if let Some(bound) = &mut entry.bound {
                walk_type(bound, visitor);
            }
            walk_inference(&mut entry.inference, visitor);
        }
    }
}

fn walk_inference<V: Positions>(inference: &mut InferenceExpression, visitor: &mut V) {
    match inference {
        InferenceExpression::Message {
            selector_spans,
            argument,
            span,
            ..
        } => {
            selector_spans
                .iter_mut()
                .for_each(|selector_span| visitor.span(selector_span));
            visitor.span(span);
            walk_inference(argument, visitor);
        }
        InferenceExpression::Argument { argument, span, .. } => {
            visitor.span(span);
            if let Some(argument) = argument {
                walk_inference(argument, visitor);
            }
        }
        InferenceExpression::ReceiverType { span } => visitor.span(span),
        InferenceExpression::ReturnType { argument, span } => {
            visitor.span(span);
            walk_inference(argument, visitor);
        }
    }
}

fn walk_delimiters<V: Positions>(delimiters: &mut Delimiters, visitor: &mut V) {
    visitor.span(&mut delimiters.open);
    if let Some(close) = &mut delimiters.close {
        visitor.span(close);
    }
}

fn walk_optional_delimiters<V: Positions>(delimiters: &mut Option<Delimiters>, visitor: &mut V) {
    if let Some(delimiters) = delimiters {
        walk_delimiters(delimiters, visitor);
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
