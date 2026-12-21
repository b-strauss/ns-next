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

    /// Every position past `from` moves by `delta`: each span's start and
    /// end, a delimiter's, a selector's and an attached comment's, the two
    /// ends of a span each on its own. A start moves where it is at or
    /// after `from`, an end only where it is past `from`, and a span of no
    /// width at `from` moves whole, as a start would: so a node that holds
    /// `from` strictly inside it grows or shrinks by `delta`, and a node
    /// that ends at `from` stays as it is. The incremental entry shifts
    /// from the end of the region it read again, which may be empty -- an
    /// insertion right after a member, or right after a side's opener --
    /// and the member or the opener that ends there does not take in the
    /// text inserted after it. A block comment's column, which counts
    /// from its line's start, stays: the language server's incremental
    /// entry moves a comment only where its line keeps what stands before
    /// it, and attaches afresh the comments of the text it read again
    /// (`crate::attach_read_members_comments`).
    ///
    /// An offset that `delta` would move below zero or past `u32::MAX` is
    /// a caller's bug: a debug build panics, and a release build stops it
    /// at the bound.
    pub fn shift_offsets_from(&mut self, from: u32, delta: i64) {
        self.shift_offsets(&[(from, delta)]);
    }

    /// Every position moved by several shifts at once, each `(from,
    /// delta)` moving the positions from its `from` on, up to the next
    /// shift's, by its `delta`, offsets of this module as it is: a start by
    /// the last shift whose `from` it is at or after, an end by the last
    /// whose `from` it is past, and a span of no width as its start, as
    /// [`Module::shift_offsets_from`] moves them for one shift. The `from`s
    /// rise strictly. One walk, however many shifts: the language server's
    /// incremental entry moves a module read from an older text to every
    /// place where the newer text's tokens stand further or nearer -- after
    /// each region it read again, and after each run of whitespace or
    /// comments that changed -- and a walk per place would make its work
    /// grow with their number times the module's size.
    ///
    /// A member that ends before the first shift that moves anything is
    /// not walked: every position of a member stands before the next
    /// member's start, or before its side's closer for the last, members
    /// standing in source order in every module the parser answers. So the
    /// work grows with what stands after the first change, and the
    /// incremental entry, which moves a module from its first change on,
    /// pays nothing for the members before it.
    pub fn shift_offsets(&mut self, shifts: &[(u32, i64)]) {
        debug_assert!(
            shifts.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "the shifts' offsets rise strictly"
        );
        if let Some(&(first_moving, _)) = shifts.iter().find(|&&(_, delta)| delta != 0) {
            walk(
                self,
                &mut Shift {
                    shifts,
                    first_moving,
                },
            );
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
    /// Whether a member every position of which stands before `bound` is
    /// left out of the walk.
    fn skips_member_before(&self, _bound: u32) -> bool {
        false
    }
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

/// `Module::shift_offsets`'s walk.
struct Shift<'shifts> {
    shifts: &'shifts [(u32, i64)],
    /// The `from` of the first shift that moves anything: no position
    /// before it moves.
    first_moving: u32,
}

impl Shift<'_> {
    /// The delta of the last shift whose `from` is at or before `offset`,
    /// or strictly before it where `at_from` is false; 0 before the first.
    fn delta_at(&self, offset: u32, at_from: bool) -> i64 {
        let applying = self.shifts.partition_point(|&(from, _)| {
            if at_from {
                from <= offset
            } else {
                from < offset
            }
        });
        applying
            .checked_sub(1)
            .map_or(0, |last| self.shifts[last].1)
    }

    fn offset(offset: &mut u32, delta: i64) {
        let moved = i64::from(*offset) + delta;
        debug_assert!(
            u32::try_from(moved).is_ok(),
            "an offset moves to {moved}, outside a span's range"
        );
        *offset = u32::try_from(moved.clamp(0, i64::from(u32::MAX))).unwrap_or(u32::MAX);
    }
}

impl Positions for Shift<'_> {
    fn skips_member_before(&self, bound: u32) -> bool {
        // An end at `first_moving` stays and a start there moves: strictly
        // before, so that a span of no width at the bound moves.
        bound < self.first_moving
    }

    fn span(&mut self, span: &mut Span) {
        let Span { start, end } = span;
        let start_delta = self.delta_at(*start, true);
        // A span of no width moves whole, as its start does.
        let end_delta = if *start == *end {
            start_delta
        } else {
            self.delta_at(*end, false)
        };
        Shift::offset(start, start_delta);
        Shift::offset(end, end_delta);
    }

    fn comments(&mut self, comments: &mut Vec<AttachedComment>) {
        for AttachedComment {
            kind: _,
            lines: _,
            column: _,
            anchor: _,
            placement: _,
            span,
        } in comments
        {
            self.span(span);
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
        walk_identifier(identifier, visitor);
    }
    if let Some(Category {
        value: _,
        text: _,
        span,
    }) = category
    {
        visitor.span(span);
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
                        match prefix {
                            Some(SuperclassPrefix::Outer(outer)) => walk_identifier(outer, visitor),
                            Some(SuperclassPrefix::SelfPrefix | SuperclassPrefix::SuperPrefix)
                            | None => {}
                        }
                        walk_identifier(name, visitor);
                    }
                    SuperclassReceiver::Parenthesized { expression, name } => {
                        walk_identifier(name, visitor);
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
                    access: _,
                    name,
                    type_annotation,
                    mutability: _,
                    initializer,
                    lazy: _,
                    access_before_lazy: _,
                    simultaneous: _,
                    comments,
                    span,
                } = slot;
                walk_identifier(name, visitor);
                walk_annotation(type_annotation, visitor);
                visitor.comments(comments);
                visitor.span(span);
                pending.extend(initializer.as_mut().map(Pending::Expression));
            }
            Pending::Method(method) => {
                let MethodDeclaration {
                    access: _,
                    pattern,
                    return_type,
                    where_clause,
                    body,
                    body_delimiters,
                    comments,
                    span,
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
                    selector: _,
                    arguments,
                    eventual: _,
                    type_arguments,
                    comments,
                    selector_spans,
                    span,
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
        access: _,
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
    } = class;
    walk_identifier(name, visitor);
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
    // Each member's bound, the start of what follows it, read before the
    // walk moves the closer.
    let closer = members_delimiters
        .or(*delimiters)
        .and_then(|delimiters| delimiters.close)
        .map(|close| close.start);
    let mut bounds: Vec<Option<u32>> = members
        .iter()
        .skip(1)
        .map(|member| Some(member_start(member)))
        .collect();
    bounds.push(closer);
    walk_optional_delimiters(delimiters, visitor);
    walk_optional_delimiters(members_delimiters, visitor);
    walk_optional_delimiters(slot_delimiters, visitor);
    visitor.comments(comments);
    visitor.span(span);
    pending.extend(header_slots.iter_mut().map(Pending::Slot));
    pending.extend(initializer_expressions.iter_mut().map(Pending::Statement));
    pending.extend(
        members
            .iter_mut()
            .zip(bounds)
            .filter(|(_, bound)| !bound.is_some_and(|bound| visitor.skips_member_before(bound)))
            .map(|(member, _)| match member {
                Member::Class(class) => Pending::Class(class),
                Member::LazySlot(slot) => Pending::Slot(slot),
                Member::Method(method) => Pending::Method(method),
            }),
    );
}

/// Where a member's span starts, its first token's start.
fn member_start(member: &Member) -> u32 {
    match member {
        Member::Class(class) => class.span.start,
        Member::LazySlot(slot) => slot.span.start,
        Member::Method(method) => method.span.start,
    }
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
        synthesized: _,
        comments,
        span,
    } = expression;
    for Parenthesis { delimiters } in parentheses.iter_mut() {
        walk_delimiters(delimiters, visitor);
    }
    walk_arguments(type_arguments, visitor);
    visitor.comments(comments);
    visitor.span(span);
    match kind {
        ExpressionKind::Identifier(identifier) => walk_identifier(identifier, visitor),
        ExpressionKind::Literal(literal) => walk_literal(literal, visitor, pending),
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
            walk_identifier(target, visitor);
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
                    InterpolationPart::Text {
                        value: _,
                        text: _,
                        span,
                    } => visitor.span(span),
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

fn walk_literal<'tree, V: Positions>(
    literal: &'tree mut Literal,
    visitor: &mut V,
    pending: &mut Vec<Pending<'tree>>,
) {
    match literal {
        Literal::Integer { text: _, span }
        | Literal::Float { text: _, span }
        | Literal::String {
            value: _,
            text: _,
            span,
        }
        | Literal::Symbol {
            value: _,
            text: _,
            span,
        }
        | Literal::Boolean { value: _, span }
        | Literal::Nil { span } => visitor.span(span),
        Literal::Pattern(pattern) => walk_pattern_literal(pattern, visitor, pending),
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
            PatternLiteral::Integer { text: _, span }
            | PatternLiteral::Float { text: _, span }
            | PatternLiteral::String {
                value: _,
                text: _,
                span,
            }
            | PatternLiteral::Symbol {
                value: _,
                text: _,
                span,
            } => visitor.span(span),
            PatternLiteral::Tuple(tuple) => pending.push(Pending::Expression(tuple)),
        }
    }
    match body {
        PatternBody::Wildcard(span) => visitor.span(span),
        PatternBody::Literal(value) => literal(value, visitor, pending),
        PatternBody::Keywords(keywords) => {
            for PatternKeyword { keyword, value } in keywords {
                walk_identifier(keyword, visitor);
                match value {
                    None => {}
                    Some(PatternValue::Wildcard(span)) => visitor.span(span),
                    Some(PatternValue::Literal(value)) => literal(value, visitor, pending),
                    Some(PatternValue::Binding(name)) => walk_identifier(name, visitor),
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
            walk_identifier(selector, visitor);
            walk_type_parameters(type_parameters, visitor);
        }
        MessagePattern::Binary {
            selector,
            parameter,
        } => {
            walk_identifier(selector, visitor);
            walk_parameter(parameter, visitor);
        }
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            walk_arguments(type_arguments, visitor);
            for KeywordPart { keyword, parameter } in parts {
                walk_identifier(keyword, visitor);
                walk_parameter(parameter, visitor);
            }
        }
    }
}

fn walk_identifier<V: Positions>(identifier: &mut Identifier, visitor: &mut V) {
    let Identifier { name: _, span } = identifier;
    visitor.span(span);
}

fn walk_parameter<V: Positions>(parameter: &mut Parameter, visitor: &mut V) {
    let Parameter {
        name,
        type_annotation,
    } = parameter;
    walk_identifier(name, visitor);
    walk_annotation(type_annotation, visitor);
}

fn walk_annotation<V: Positions>(annotation: &mut Option<TypeAnnotation>, visitor: &mut V) {
    if let Some(TypeAnnotation {
        expression,
        delimiters,
        span,
    }) = annotation
    {
        visitor.span(span);
        walk_delimiters(delimiters, visitor);
        walk_type(expression, visitor);
    }
}

/// A type expression's positions; its nesting is bounded by the parser's
/// depth limit, so the recursion is too.
fn walk_type<V: Positions>(expression: &mut TypeExpression, visitor: &mut V) {
    let TypeExpression {
        kind,
        comments,
        span,
    } = expression;
    visitor.span(span);
    visitor.comments(comments);
    match kind {
        TypeExpressionKind::Primary(primary) => walk_primary(primary, visitor),
        TypeExpressionKind::Term { factor, operators } => {
            walk_type(factor, visitor);
            operators
                .iter_mut()
                .for_each(|operator| walk_primary(operator, visitor));
        }
        TypeExpressionKind::Combined {
            operands,
            operators: _,
        } => operands
            .iter_mut()
            .for_each(|operand| walk_type(operand, visitor)),
        TypeExpressionKind::Block {
            parameters,
            colons_in_keywords: _,
            result,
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
    let TypePrimary { name, arguments } = primary;
    walk_identifier(name, visitor);
    walk_arguments(arguments, visitor);
}

fn walk_arguments<V: Positions>(arguments: &mut Option<TypeArguments>, visitor: &mut V) {
    if let Some(TypeArguments { arguments, span }) = arguments {
        visitor.span(span);
        arguments
            .iter_mut()
            .for_each(|argument| walk_type(argument, visitor));
    }
}

fn walk_type_parameters<V: Positions>(parameters: &mut Option<TypeParameters>, visitor: &mut V) {
    if let Some(TypeParameters {
        form: _,
        parameters,
        span,
    }) = parameters
    {
        visitor.span(span);
        for TypeParameter { name, bound } in parameters {
            walk_identifier(name, visitor);
            if let Some(bound) = bound {
                walk_type(bound, visitor);
            }
        }
    }
}

fn walk_where_clause<V: Positions>(clause: &mut Option<WhereClause>, visitor: &mut V) {
    if let Some(WhereClause { entries, span }) = clause {
        visitor.span(span);
        for WhereEntry {
            name,
            bound,
            setter_keyword: _,
            inference,
            span,
        } in entries
        {
            walk_identifier(name, visitor);
            visitor.span(span);
            if let Some(bound) = bound {
                walk_type(bound, visitor);
            }
            walk_inference(inference, visitor);
        }
    }
}

fn walk_inference<V: Positions>(inference: &mut InferenceExpression, visitor: &mut V) {
    match inference {
        InferenceExpression::Message {
            selector: _,
            selector_spans,
            argument,
            span,
        } => {
            selector_spans
                .iter_mut()
                .for_each(|selector_span| visitor.span(selector_span));
            visitor.span(span);
            walk_inference(argument, visitor);
        }
        InferenceExpression::Argument {
            index: _,
            argument,
            span,
        } => {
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
    let Delimiters { open, close } = delimiters;
    visitor.span(open);
    if let Some(close) = close {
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
