//! The converter between the dialects (`r[syntax.next.conversion]`): a
//! module of one dialect written as the module of the other that means
//! the same, or refused, each refusal naming the rule of the book that
//! leaves its construct without a form in the other dialect and the place
//! where it stands.
//!
//! The printer writes each dialect's own brackets, words and bars from
//! the module's dialect (`ast::Dialect`), so most of a conversion is the
//! dialect itself. What the converter changes is what the tree keeps as
//! written -- the language id, the spellings of strings, symbols and
//! numbers -- what one dialect has and the other writes otherwise --
//! NewspeakNext's interpolation, written in Newspeak3 as the
//! concatenation it means -- what the target dialect would read
//! otherwise -- a name `object` before `extends` or a class body, put in
//! parentheses for NewspeakNext -- and the comments between the own
//! tokens one dialect counts and the other does not (`attach.rs`): the
//! method's word `method` and the `=` before its body, a class header's
//! `=` without a superclass clause, a simultaneous slot section's bars
//! and the language id a Newspeak3 module may leave out.

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::printer::{
    LineEnding, class_tokens_before_inheritance, kept_simultaneous_section,
    method_tokens_before_body, print_module,
};
use crate::span::Span;

/// `module` written in `target`, or the refusals of what it holds that
/// has no form in `target`, in source order. A module already in `target`
/// is answered as it is.
///
/// To NewspeakNext: the language id `NewspeakNext`, a string spelled
/// readably and a quoted symbol with escapes where its Newspeak3
/// spelling does not read the same (`next_string_spelling`), a number as
/// written. Refused: a name NewspeakNext reserves, `return`, where a name
/// stands (`r[syntax.reserved-word]`), a factory `extends` that a `{`
/// does not follow (`r[syntax.next.class-declaration]`), and a
/// superclass clause's unary message `with` that the class body does not
/// follow (`r[syntax.next.inheritance-clause]`).
///
/// To Newspeak3: the language id `Newspeak3`, every string and quoted
/// symbol in single quotes, its escapes read, a number without
/// separators and a base prefix as its radix, and an interpolation as
/// the concatenation it means. Refused: a string, a quoted symbol or an
/// interpolation's text holding a character that is neither visible nor
/// a space, a tab or a line feed, but a variation selector after a
/// visible character and a zero width joiner between two
/// (`r[syntax.next.conversion]`), a
/// parenthesized superclass receiver
/// (`r[syntax.next.inheritance-clause.parenthesized]`), an object
/// literal (`r[syntax.gap.object-literal]`) and a unary method named
/// `public`, `protected` or `private` without an access modifier, whose
/// name Newspeak3 reads as one (`r[syntax.access-modifier]`).
pub fn convert(module: &Module, target: Dialect) -> Result<Module, Vec<Diagnostic>> {
    if module.dialect == target {
        return Ok(module.clone());
    }
    let mut converted = module.clone();
    let mut converter = Converter {
        target,
        refusals: Vec::new(),
    };
    converter.module(&mut converted);
    if converter.refusals.is_empty() {
        Ok(converted)
    } else {
        converter
            .refusals
            .sort_by_key(|refusal| (refusal.span.start, refusal.span.end));
        Err(converter.refusals)
    }
}

/// `source` parsed, converted to `target` and printed, its line endings
/// kept; the parser's refusals of `source`, or the converter's of the
/// module (`convert`).
///
/// The text answered is held to its contract before it is answered: it
/// is parsed again and must say what the converted module says, or the
/// member whose text reads otherwise is refused (`reads_back`), so that
/// no form the converter misses ever reaches a file or an editor as text
/// that means something else.
pub fn convert_source(source: &str, target: Dialect) -> Result<String, Vec<Diagnostic>> {
    let module = crate::parse(source)?;
    let converted = convert(&module, target)?;
    let printed = print_module(&converted, LineEnding::first_in(source));
    reads_back(&converted, &printed).map_err(|refusal| vec![refusal])?;
    Ok(printed)
}

/// Whether `printed`, the text `converted` was printed as, parses as
/// exactly `converted`, positions aside; otherwise the refusal of the
/// first member -- slot, method or the header of a class whose members
/// all read back -- that reads otherwise or does not parse, at its place
/// in the source `converted` was converted from (`r[syntax.next.conversion]`).
fn reads_back(converted: &Module, printed: &str) -> Result<(), Diagnostic> {
    let (actual, parses) = match crate::parse(printed) {
        Ok(module) => (module, true),
        Err(_) => (crate::parse_for_editor(printed).module, false),
    };
    let expected = converted.without_positions();
    let actual = actual.without_positions();
    if parses && expected == actual {
        return Ok(());
    }
    let span = if expected.root_class == actual.root_class {
        converted.span
    } else {
        first_difference(
            &converted.root_class,
            &expected.root_class,
            &actual.root_class,
        )
    };
    let dialect = match converted.dialect {
        Dialect::Newspeak3 => "Newspeak3",
        Dialect::NewspeakNext => "NewspeakNext",
    };
    let reading = if parses {
        "reads otherwise"
    } else {
        "does not parse"
    };
    Err(Diagnostic::refusal(
        span,
        format!("this has no {dialect} form the converter knows: its text {reading} there"),
        CONVERSION,
    ))
}

/// The place of the first part of `class` -- `expected` and `actual`
/// being it and its reading erased of positions -- that reads otherwise:
/// a slot or a member, a nested class's own part, or else the class
/// itself.
fn first_difference(
    class: &ClassDeclaration,
    expected: &ClassDeclaration,
    actual: &ClassDeclaration,
) -> Span {
    let sides = [
        (
            Some(&class.instance_side),
            Some(&expected.instance_side),
            Some(&actual.instance_side),
        ),
        (
            class.class_side.as_ref(),
            expected.class_side.as_ref(),
            actual.class_side.as_ref(),
        ),
    ];
    for (side, expected_side, actual_side) in sides {
        let (Some(side), Some(expected_side)) = (side, expected_side) else {
            continue;
        };
        let Some(actual_side) = actual_side else {
            return side.span;
        };
        let slots = expected_side
            .header_slots
            .iter()
            .zip(&actual_side.header_slots);
        if let Some(index) = slots
            .into_iter()
            .position(|(first, second)| first != second)
        {
            return side.header_slots[index].span;
        }
        let members = expected_side.members.iter().zip(&actual_side.members);
        if let Some(index) = members
            .into_iter()
            .position(|(first, second)| first != second)
        {
            return match (
                &side.members[index],
                &expected_side.members[index],
                &actual_side.members[index],
            ) {
                (Member::Class(nested), Member::Class(expected), Member::Class(actual)) => {
                    first_difference(nested, expected, actual)
                }
                (member, _, _) => member_span(member),
            };
        }
        let shorter = actual_side.members.len().min(expected_side.members.len());
        if let Some(member) = side.members.get(shorter)
            && actual_side.members.len() != expected_side.members.len()
        {
            return member_span(member);
        }
    }
    class.span
}

fn member_span(member: &Member) -> Span {
    match member {
        Member::Class(class) => class.span,
        Member::LazySlot(slot) => slot.span,
        Member::Method(method) => method.span,
    }
}

/// The rule a refusal names where the converter's own rule refuses: a
/// character Newspeak3 would hold invisibly, or a text that does not
/// read back as the converted module (`reads_back`).
const CONVERSION: &str = "syntax.next.conversion";

struct Converter {
    target: Dialect,
    refusals: Vec<Diagnostic>,
}

impl Converter {
    fn to_next(&self) -> bool {
        self.target == Dialect::NewspeakNext
    }

    fn refuse(&mut self, span: Span, message: impl Into<String>, rule: &'static str) {
        self.refusals.push(Diagnostic::refusal(span, message, rule));
    }

    /// A name `return` where NewspeakNext reads only a name, refused as
    /// its parser refuses it (`r[syntax.reserved-word]`): renaming it
    /// could collide with another name.
    fn reserved_name(&mut self, identifier: &Identifier, role: &str) {
        if self.to_next() && identifier.name == "return" {
            self.refuse(
                identifier.span,
                format!(
                    "`return` is a reserved word of NewspeakNext and cannot {role}: the module has \
                     no NewspeakNext form"
                ),
                "syntax.reserved-word",
            );
        }
    }

    fn module(&mut self, module: &mut Module) {
        let name = match self.target {
            Dialect::Newspeak3 => "Newspeak3",
            Dialect::NewspeakNext => "NewspeakNext",
        };
        match &mut module.language_id {
            Some(language_id) => language_id.name = name.to_string(),
            None => {
                // The language id is the module's first own token.
                insert_token(&mut module.comments, 0, Boundary::Before);
                module.language_id = Some(Identifier {
                    name: name.to_string(),
                    span: Span::new(module.span.start, module.span.start),
                });
            }
        }
        module.dialect = self.target;
        if let Some(category) = &mut module.category {
            let spelled = self.string_spelling(&category.text, &category.value, category.span);
            category.text = spelled;
        }
        self.class(&mut module.root_class);
    }

    fn class(&mut self, class: &mut ClassDeclaration) {
        self.reserved_name(&class.name, "name a class");
        if let Some(type_parameters) = &class.type_parameters {
            self.type_parameters(type_parameters);
        }
        if let Some(pattern) = &class.factory {
            self.pattern(pattern);
        }
        if self.to_next() {
            self.factory_named_extends(class);
        }
        // NewspeakNext writes nothing where Newspeak3 writes the `=` of a
        // class without a superclass clause (`r[syntax.next.class-declaration]`).
        if class.superclass.is_none() {
            match self.target {
                Dialect::NewspeakNext => {
                    let before = class_tokens_before_inheritance(Dialect::Newspeak3, class);
                    // A comment before the `=` would stand after the class
                    // body with no token after it: it leads the instance
                    // side, as NewspeakNext's attachment puts it there.
                    let (leading, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut class.comments)
                        .into_iter()
                        .partition(|comment| comment.anchor == Anchor::Inner(before));
                    class.comments = kept;
                    remove_token(&mut class.comments, before);
                    let side = &mut class.instance_side.comments;
                    let later = std::mem::take(side);
                    side.extend(leading.into_iter().map(|mut comment| {
                        comment.anchor = Anchor::Before;
                        comment
                    }));
                    side.extend(later);
                }
                Dialect::Newspeak3 => {
                    let before = class_tokens_before_inheritance(Dialect::NewspeakNext, class);
                    insert_token(&mut class.comments, before, Boundary::Before);
                }
            }
        }
        let has_body = class.instance_side.delimiters.is_some();
        let clauses = usize::from(class.superclass.is_some()) + class.mixin_applications.len();
        let mut index = 0;
        if let Some(superclass) = &mut class.superclass {
            index += 1;
            self.clause(superclass, has_body && index == clauses);
        }
        for mixin in &mut class.mixin_applications {
            index += 1;
            self.clause(mixin, has_body && index == clauses);
        }
        self.side(&mut class.instance_side);
        if let Some(class_side) = &mut class.class_side {
            self.side(class_side);
        }
    }

    /// A factory `extends` is NewspeakNext's only right before the class
    /// body's `{`: before anything else the word begins the superclass
    /// clause (`r[syntax.next.class-declaration]`).
    fn factory_named_extends(&mut self, class: &ClassDeclaration) {
        let Some(MessagePattern::Unary {
            selector,
            type_parameters,
        }) = &class.factory
        else {
            return;
        };
        if selector.name != "extends" {
            return;
        }
        let followed = if type_parameters.is_some() {
            Some("type parameters")
        } else if class.factory_return_type.is_some() {
            Some("a return type")
        } else if class.factory_where_clause.is_some() {
            Some("a where clause")
        } else if class.superclass.is_some() {
            Some("a superclass clause")
        } else {
            None
        };
        if let Some(followed) = followed {
            self.refuse(
                selector.span,
                format!(
                    "a factory `extends` followed by {followed} has no NewspeakNext form: there \
                     `extends` before anything but the class body's `{{` begins the superclass \
                     clause"
                ),
                "syntax.next.class-declaration",
            );
        }
    }

    /// A superclass clause or a mixin application's, `followed_by_body`
    /// whether the class body follows it directly.
    fn clause(&mut self, clause: &mut SuperclassClause, followed_by_body: bool) {
        match &mut clause.receiver {
            SuperclassReceiver::Name { prefix, name } => {
                if let Some(SuperclassPrefix::Outer(outer)) = prefix {
                    self.reserved_name(outer, "name an enclosing class after `outer`");
                }
                self.reserved_name(name, "name a superclass");
            }
            SuperclassReceiver::Parenthesized { expression, .. } => {
                if self.to_next() {
                    self.expression(expression);
                } else {
                    self.refuse(
                        expression.span,
                        "a superclass clause's parenthesized receiver has no Newspeak3 form",
                        "syntax.next.inheritance-clause.parenthesized",
                    );
                }
            }
        }
        if self.to_next() {
            self.clause_withs(clause, followed_by_body);
            if followed_by_body
                && let Some(last) = clause.messages.last_mut()
                && let Some(argument) = last.arguments.last_mut()
                && let Rightmost::Primary(primary) = rightmost(argument)
                && is_bare_object(primary)
            {
                // `object` before the class body's `{` would begin an
                // object literal (`r[syntax.next.unreserved-word]`).
                parenthesize(primary);
            }
        }
        for message in &mut clause.messages {
            self.message(message);
        }
    }

    /// Every unary message `with` of `clause`'s message outside
    /// parentheses and closures, refused but for the clause's last token
    /// right before the class body: NewspeakNext reads such a `with`
    /// before anything but a `{` as the next mixin application
    /// (`r[syntax.next.inheritance-clause]`).
    fn clause_withs(&mut self, clause: &mut SuperclassClause, followed_by_body: bool) {
        let mut withs = Vec::new();
        for message in &clause.messages {
            if is_unary_with(message) {
                withs.push(message.span);
            }
            for argument in &message.arguments {
                unary_withs(argument, &mut withs);
            }
        }
        let allowed = if followed_by_body {
            match clause.messages.last_mut() {
                Some(message) if is_unary_with(message) => {
                    (message.type_arguments.is_none()).then_some(message.span)
                }
                Some(message) => match message.arguments.last_mut().map(rightmost) {
                    Some(Rightmost::UnaryWith { span, typed: false }) => Some(span),
                    _ => None,
                },
                None => None,
            }
        } else {
            None
        };
        for span in withs {
            if Some(span) != allowed {
                self.refuse(
                    span,
                    "a superclass clause's unary message `with` before anything but the class \
                     body has no NewspeakNext form: there `with` begins a mixin application",
                    "syntax.next.inheritance-clause",
                );
            }
        }
    }

    fn side(&mut self, side: &mut ClassBody) {
        // The header's slot section: its `(` is the side's first own token.
        if kept_simultaneous_section(&side.header_slots, side.slot_delimiters, &side.comments) {
            self.simultaneous_bars(&mut side.comments, 1);
        }
        for slot in &mut side.header_slots {
            self.slot(slot);
        }
        for statement in &mut side.initializer_expressions {
            self.statement(statement);
        }
        for member in &mut side.members {
            match member {
                Member::Class(class) => self.class(class),
                Member::LazySlot(slot) => self.slot(slot),
                Member::Method(method) => self.method(method),
            }
        }
    }

    /// A kept simultaneous section's bars after the node's first `before`
    /// own tokens and its slots, which are children: Newspeak3 counts its
    /// `||` as the two bars its parser splits it into, NewspeakNext as one
    /// token (`r[syntax.vertical-bar]`, `r[syntax.next.vertical-bar]`).
    fn simultaneous_bars(&self, comments: &mut [AttachedComment], before: u32) {
        match self.target {
            Dialect::NewspeakNext => {
                // The closing bars first, while the opening ones still
                // count two: each pair's second bar goes.
                remove_token(comments, before + 3);
                remove_token(comments, before + 1);
            }
            Dialect::Newspeak3 => {
                insert_token(comments, before + 2, Boundary::After);
                insert_token(comments, before + 1, Boundary::After);
            }
        }
    }

    fn slot(&mut self, slot: &mut SlotDeclaration) {
        self.reserved_name(&slot.name, "name a slot or a temporary");
        if let Some(initializer) = &mut slot.initializer {
            self.expression(initializer);
        }
    }

    fn method(&mut self, method: &mut MethodDeclaration) {
        self.pattern(&method.pattern);
        // Newspeak3 reads a member's leading `public`, `protected` or
        // `private` as its access modifier (`r[syntax.access-modifier]`),
        // so a unary method of that name and the default access has no
        // form there: `public protected = (…)` would change its access.
        if let MessagePattern::Unary { selector, .. } = &method.pattern
            && !self.to_next()
            && method.access.is_none()
            && matches!(selector.name.as_str(), "public" | "protected" | "private")
        {
            self.refuse(
                selector.span,
                format!(
                    "a method named `{}` without an access modifier has no Newspeak3 form: \
                     Newspeak3 reads its name as the access modifier",
                    selector.name
                ),
                "syntax.access-modifier",
            );
        }
        // NewspeakNext's word after the access modifier, Newspeak3's `=`
        // before the body (`r[syntax.next.method]`).
        let access = u32::from(method.access.is_some());
        match self.target {
            Dialect::NewspeakNext => {
                let before = method_tokens_before_body(Dialect::Newspeak3, method);
                remove_token(&mut method.comments, before);
                insert_token(&mut method.comments, access, Boundary::Before);
            }
            Dialect::Newspeak3 => {
                let before = method_tokens_before_body(Dialect::NewspeakNext, method);
                insert_token(&mut method.comments, before, Boundary::Before);
                remove_token(&mut method.comments, access);
            }
        }
        if let Some(where_clause) = &mut method.where_clause {
            self.where_clause(where_clause);
        }
        self.body(&mut method.body);
    }

    fn pattern(&mut self, pattern: &MessagePattern) {
        match pattern {
            MessagePattern::Unary {
                type_parameters, ..
            } => {
                if let Some(type_parameters) = type_parameters {
                    self.type_parameters(type_parameters);
                }
            }
            MessagePattern::Binary { parameter, .. } => {
                self.reserved_name(&parameter.name, "name a parameter");
            }
            MessagePattern::Keyword { parts, .. } => {
                for part in parts {
                    self.reserved_name(&part.parameter.name, "name a parameter");
                }
            }
        }
    }

    fn type_parameters(&mut self, type_parameters: &TypeParameters) {
        for parameter in &type_parameters.parameters {
            self.reserved_name(&parameter.name, "name a type parameter");
        }
    }

    /// An inference expression's `arg n` is a number as every number is.
    fn where_clause(&mut self, clause: &mut WhereClause) {
        if self.to_next() {
            return;
        }
        let mut pending: Vec<&mut InferenceExpression> = clause
            .entries
            .iter_mut()
            .map(|entry| &mut entry.inference)
            .collect();
        while let Some(inference) = pending.pop() {
            match inference {
                InferenceExpression::Message { argument, .. }
                | InferenceExpression::ReturnType { argument, .. } => {
                    pending.push(argument.as_mut())
                }
                InferenceExpression::Argument {
                    index, argument, ..
                } => {
                    *index = newspeak3_number(index);
                    if let Some(argument) = argument {
                        pending.push(argument.as_mut());
                    }
                }
                InferenceExpression::ReceiverType { .. } => {}
            }
        }
    }

    fn body(&mut self, body: &mut CodeBody) {
        // The temporaries' opening bar is the body's first own token.
        if kept_simultaneous_section(
            &body.temporaries,
            body.temporaries_delimiters,
            &body.comments,
        ) {
            self.simultaneous_bars(&mut body.comments, 0);
        }
        for temporary in &mut body.temporaries {
            self.slot(temporary);
        }
        for statement in &mut body.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match &mut statement.kind {
            StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                self.expression(expression);
            }
        }
    }

    fn message(&mut self, message: &mut MessageSend) {
        for argument in &mut message.arguments {
            self.expression(argument);
        }
    }

    /// An expression, a chain of messages walked link by link: it is as
    /// deep as the source is long (`ast::Send`'s `Drop`).
    fn expression(&mut self, expression: &mut Expression) {
        let mut current = expression;
        while matches!(current.kind, ExpressionKind::Send(_)) {
            let ExpressionKind::Send(send) = &mut current.kind else {
                unreachable!("the kind was just matched");
            };
            self.message(&mut send.message);
            self.receiver_of(&mut send.receiver, &send.message);
            current = &mut send.receiver;
        }
        self.shape(current);
    }

    /// What a receiver is sent decides two readings of NewspeakNext's: a
    /// name `object` before `extends` begins an object literal
    /// (`r[syntax.next.unreserved-word]`), and `outer return` names an
    /// enclosing class `return` (`r[syntax.reserved-word]`).
    fn receiver_of(&mut self, receiver: &mut Expression, message: &MessageSend) {
        if !self.to_next() {
            return;
        }
        let Selector::Unary(selector) = &message.selector else {
            return;
        };
        if selector == "extends" && is_bare_object(receiver) {
            parenthesize(receiver);
        }
        if selector == "return"
            && receiver.parentheses.is_empty()
            && matches!(&receiver.kind, ExpressionKind::Identifier(name) if name.name == "outer")
        {
            let span = message
                .selector_spans
                .first()
                .copied()
                .unwrap_or(message.span);
            self.reserved_name(
                &Identifier {
                    name: selector.clone(),
                    span,
                },
                "name an enclosing class after `outer`",
            );
        }
    }

    /// An expression that is no send.
    fn shape(&mut self, expression: &mut Expression) {
        match &mut expression.kind {
            ExpressionKind::Identifier(identifier) => {
                if !expression.synthesized {
                    self.reserved_name(identifier, "be read as a name");
                }
            }
            ExpressionKind::Literal(literal) => self.literal(literal),
            ExpressionKind::Send(_) => unreachable!("a send is walked as a chain"),
            ExpressionKind::Cascade(cascade) => {
                self.message(&mut cascade.first);
                for message in &mut cascade.rest {
                    self.message(message);
                }
                self.receiver_of(&mut cascade.receiver, &cascade.first);
                self.expression(&mut cascade.receiver);
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.reserved_name(target, "be assigned");
                self.expression(value);
            }
            ExpressionKind::Block(block) => {
                for parameter in &block.parameters {
                    self.reserved_name(&parameter.name, "name a block parameter");
                }
                self.body(&mut block.body);
            }
            ExpressionKind::DynamicArray { elements, .. } => {
                for element in elements {
                    self.expression(element);
                }
            }
            ExpressionKind::Interpolation(interpolation) => {
                for part in &mut interpolation.parts {
                    if let InterpolationPart::Expression(inner) = part {
                        self.expression(inner);
                    }
                }
                if !self.to_next() {
                    self.concatenation(expression);
                }
            }
            ExpressionKind::ObjectLiteral(literal) => {
                // An object literal is refused in both dialects; it has a
                // form in NewspeakNext alone (`r[syntax.gap.object-literal]`).
                if !self.to_next() {
                    self.refuse(
                        literal.span,
                        "an object literal has no Newspeak3 form (§5.1.10)",
                        "syntax.gap.object-literal",
                    );
                }
            }
        }
    }

    fn literal(&mut self, literal: &mut Literal) {
        match literal {
            Literal::Integer { text, .. } | Literal::Float { text, .. } => {
                if !self.to_next() {
                    *text = newspeak3_number(text);
                }
            }
            Literal::String { value, text, span } => {
                *text = self.string_spelling(text, value, *span);
            }
            Literal::Symbol { value, text, span } => {
                *text = self.symbol_spelling(text, value, *span);
            }
            Literal::Pattern(pattern) => self.pattern_literal(pattern),
            Literal::Boolean { .. } | Literal::Nil { .. } => {}
        }
    }

    fn pattern_literal(&mut self, pattern: &mut Pattern) {
        let mut pending = vec![pattern];
        while let Some(pattern) = pending.pop() {
            match &mut pattern.body {
                PatternBody::Wildcard(_) => {}
                PatternBody::Literal(literal) => self.pattern_literal_value(literal),
                PatternBody::Keywords(keywords) => {
                    for keyword in keywords {
                        match &mut keyword.value {
                            Some(PatternValue::Literal(literal)) => {
                                self.pattern_literal_value(literal);
                            }
                            Some(PatternValue::Nested(nested)) => pending.push(nested),
                            Some(PatternValue::Wildcard(_) | PatternValue::Binding(_)) | None => {}
                        }
                    }
                }
            }
        }
    }

    fn pattern_literal_value(&mut self, literal: &mut PatternLiteral) {
        match literal {
            PatternLiteral::Integer { text, .. } | PatternLiteral::Float { text, .. } => {
                if !self.to_next() {
                    *text = newspeak3_number(text);
                }
            }
            PatternLiteral::String { value, text, span } => {
                *text = self.string_spelling(text, value, *span);
            }
            PatternLiteral::Symbol { value, text, span } => {
                *text = self.symbol_spelling(text, value, *span);
            }
            PatternLiteral::Tuple(tuple) => self.expression(tuple),
        }
    }

    /// A string's spelling in the target dialect, refusing for Newspeak3
    /// one that holds an invisible character.
    fn string_spelling(&mut self, text: &str, value: &str, span: Span) -> String {
        match self.target {
            Dialect::NewspeakNext => next_string_spelling(text, value),
            Dialect::Newspeak3 => {
                self.visible_in_newspeak3(value, span, "a string");
                newspeak3_quoted(value)
            }
        }
    }

    /// A symbol's spelling in the target dialect: a quoted one's string
    /// spelled as the dialect spells a symbol's string, every other as
    /// written, the two dialects spelling it alike (`r[lex.symbol]`,
    /// `r[lex.next.symbol.quoted]`).
    fn symbol_spelling(&mut self, text: &str, value: &str, span: Span) -> String {
        let body = text.strip_prefix('#').unwrap_or(text);
        if !body.starts_with(['\'', '"']) {
            return text.to_string();
        }
        match self.target {
            Dialect::NewspeakNext => {
                if unchanged_in_next(body) {
                    text.to_string()
                } else {
                    format!("#{}", next_escaped_one_line(value))
                }
            }
            Dialect::Newspeak3 => {
                self.visible_in_newspeak3(value, span, "a symbol");
                format!("#{}", newspeak3_quoted(value))
            }
        }
    }

    /// Refuses `value` for Newspeak3 if it holds a character Newspeak3
    /// would hold as it stands, invisibly (`first_invisible`).
    fn visible_in_newspeak3(&mut self, value: &str, span: Span, what: &str) {
        if let Some(character) = first_invisible(value) {
            self.refuse(
                span,
                format!(
                    "{what} holding U+{:04X}, which is neither visible nor a space, a tab or a \
                     line feed, has no Newspeak3 form: there it would stand as it is, unseen",
                    u32::from(character)
                ),
                CONVERSION,
            );
        }
    }

    /// An interpolated string written in Newspeak3 as what it means,
    /// `('h' , e asString , 't')`: its head, kept when empty, then for
    /// each interpolation its expression sent `asString` and the text
    /// after it, left out when empty, joined by `,`
    /// (`r[semantics.interpolation]`), in parentheses of its own unless it
    /// stands in some.
    fn concatenation(&mut self, expression: &mut Expression) {
        let ExpressionKind::Interpolation(interpolation) = &mut expression.kind else {
            return;
        };
        let span = interpolation.span;
        let parts = std::mem::take(&mut interpolation.parts);
        let mut pieces: Vec<Expression> = Vec::new();
        // For each text but the tail, the piece its expression became:
        // a comment after that text and expression trails that piece.
        let mut expression_pieces = Vec::new();
        for (index, part) in parts.into_iter().enumerate() {
            match part {
                InterpolationPart::Text { value, span, .. } => {
                    self.visible_in_newspeak3(&value, span, "an interpolated string's text");
                    if index == 0 || !value.is_empty() {
                        pieces.push(string_piece(value, span));
                    }
                }
                InterpolationPart::Expression(inner) => {
                    expression_pieces.push(pieces.len());
                    pieces.push(as_string(inner));
                }
            }
        }
        let texts = u32::try_from(expression_pieces.len() + 1).expect("an interpolation's count");
        let opened = u32::try_from(expression.parentheses.len()).expect("a parenthesis count");
        let added = u32::from(opened == 0);
        // The interpolation's own tokens are its parentheses' `(`, its
        // texts and its `)`; the concatenation's, its `(` and `)` around
        // the send.
        let mut kept = Vec::new();
        for mut comment in std::mem::take(&mut expression.comments) {
            match comment.anchor {
                Anchor::Inner(count) if count > opened && count < opened + texts => {
                    let text = (count - opened) as usize;
                    comment.anchor = Anchor::After;
                    pieces[expression_pieces[text - 1]].comments.push(comment);
                }
                Anchor::Inner(count) if count >= opened + texts => {
                    comment.anchor = Anchor::Inner(count - texts + added);
                    kept.push(comment);
                }
                _ => kept.push(comment),
            }
        }
        let mut pieces = pieces.into_iter();
        let mut joined = pieces.next().expect("an interpolation has a head");
        for piece in pieces {
            joined = Expression::bare(
                ExpressionKind::Send(Box::new(Send {
                    receiver: joined,
                    message: message_of(Selector::Binary(",".to_string()), vec![piece], span),
                    span,
                })),
                span,
            );
        }
        expression.kind = joined.kind;
        expression.comments = kept;
        if opened == 0 {
            expression.parentheses.push(Parenthesis {
                delimiters: Delimiters {
                    open: Span::new(span.start, span.start),
                    close: Some(Span::new(span.end, span.end)),
                },
            });
        }
    }
}

/// A unary or binary message the converter writes, its one selector
/// token at `span`.
fn message_of(selector: Selector, arguments: Vec<Expression>, span: Span) -> MessageSend {
    MessageSend {
        selector,
        arguments,
        eventual: false,
        type_arguments: None,
        comments: Vec::new(),
        selector_spans: vec![span],
        span,
    }
}

/// An interpolation's text as a Newspeak3 string literal.
fn string_piece(value: String, span: Span) -> Expression {
    let text = newspeak3_quoted(&value);
    Expression::bare(
        ExpressionKind::Literal(Literal::String { value, text, span }),
        span,
    )
}

/// `expression asString`, the expression in parentheses where the unary
/// message would otherwise go to a part of it.
fn as_string(mut expression: Expression) -> Expression {
    let primary = !expression.parentheses.is_empty()
        || match &expression.kind {
            ExpressionKind::Send(send) => matches!(send.message.selector, Selector::Unary(_)),
            ExpressionKind::Cascade(_) | ExpressionKind::Assign { .. } => false,
            _ => true,
        };
    if !primary {
        parenthesize(&mut expression);
    }
    let span = expression.span;
    Expression::bare(
        ExpressionKind::Send(Box::new(Send {
            receiver: expression,
            message: message_of(Selector::Unary("asString".to_string()), Vec::new(), span),
            span,
        })),
        span,
    )
}

/// `expression` in one more pair of parentheses, outermost: its own
/// tokens gain a `(` first and a `)` last.
fn parenthesize(expression: &mut Expression) {
    insert_token(&mut expression.comments, 0, Boundary::Before);
    let span = expression.span;
    expression.parentheses.push(Parenthesis {
        delimiters: Delimiters {
            open: Span::new(span.start, span.start),
            close: Some(Span::new(span.end, span.end)),
        },
    });
}

/// Whether `expression` is the name `object` with nothing around it,
/// which NewspeakNext reads as an object literal's word before a `{` or
/// `extends` (`r[syntax.next.unreserved-word]`).
fn is_bare_object(expression: &Expression) -> bool {
    expression.parentheses.is_empty()
        && expression.type_arguments.is_none()
        && !expression.synthesized
        && matches!(&expression.kind, ExpressionKind::Identifier(name) if name.name == "object")
}

/// Whether `expression` is the word `outer`, which a name after it
/// completes as an enclosing class's (`r[syntax.outer.send]`).
fn is_outer(expression: &Expression) -> bool {
    expression.parentheses.is_empty()
        && !expression.synthesized
        && matches!(&expression.kind, ExpressionKind::Identifier(name) if name.name == "outer")
}

fn is_unary_with(message: &MessageSend) -> bool {
    matches!(&message.selector, Selector::Unary(selector) if selector == "with")
}

/// The spans of every unary message `with` in `expression` outside
/// parentheses, closures and tuples, where NewspeakNext's superclass
/// clause reads `with` as its own word.
fn unary_withs(expression: &Expression, withs: &mut Vec<Span>) {
    let mut current = expression;
    while current.parentheses.is_empty() {
        let ExpressionKind::Send(send) = &current.kind else {
            return;
        };
        // `outer with` names an enclosing class `with`; NewspeakNext reads
        // it so too.
        if is_unary_with(&send.message) && !is_outer(&send.receiver) {
            withs.push(send.message.span);
        }
        for argument in &send.message.arguments {
            unary_withs(argument, withs);
        }
        current = &send.receiver;
    }
}

/// What an expression of a superclass clause's message ends with.
enum Rightmost<'tree> {
    /// A primary, which nothing follows in the expression.
    Primary(&'tree mut Expression),
    /// A unary message `with`, `typed` with type arguments after it.
    UnaryWith { span: Span, typed: bool },
    /// Anything else: a closing parenthesis, another selector.
    Other,
}

/// What `expression` ends with: the last argument of its last message,
/// followed down, or its primary.
fn rightmost(expression: &mut Expression) -> Rightmost<'_> {
    let mut current = expression;
    loop {
        if !current.parentheses.is_empty() || current.type_arguments.is_some() {
            return Rightmost::Other;
        }
        match current.kind {
            ExpressionKind::Send(ref mut send) => {
                if is_unary_with(&send.message) && !is_outer(&send.receiver) {
                    return Rightmost::UnaryWith {
                        span: send.message.span,
                        typed: send.message.type_arguments.is_some(),
                    };
                }
                match send.message.arguments.last_mut() {
                    Some(argument) => current = argument,
                    None => return Rightmost::Other,
                }
            }
            ExpressionKind::Identifier(_) => return Rightmost::Primary(current),
            _ => return Rightmost::Other,
        }
    }
}

/// Where a comment between two own tokens goes when a token is inserted
/// between them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundary {
    /// Before the inserted token.
    Before,
    /// After it.
    After,
}

/// A token inserted after a node's first `before` own tokens: every
/// comment after a later token counts one more, and one right after the
/// `before`-th stands where `boundary` says (`Anchor::Inner`).
fn insert_token(comments: &mut [AttachedComment], before: u32, boundary: Boundary) {
    for comment in comments {
        if let Anchor::Inner(count) = comment.anchor
            && (count > before || (count == before && boundary == Boundary::After))
        {
            comment.anchor = Anchor::Inner(count + 1);
        }
    }
}

/// The own token after a node's first `before` removed: a comment right
/// after it stands right after the one before it, and one after a later
/// token counts one less.
fn remove_token(comments: &mut [AttachedComment], before: u32) {
    for comment in comments {
        if let Anchor::Inner(count) = comment.anchor
            && count > before
        {
            comment.anchor = Anchor::Inner(count - 1);
        }
    }
}

/// A number's Newspeak3 spelling: without NewspeakNext's separators, a
/// base prefix as the radix it stands for, the sign after the `r` where
/// a radix number takes it (`r[lex.next.number.separator]`,
/// `r[lex.next.number.prefix]`, `r[lex.number.radix]`). Newspeak3's own
/// spellings stay as they are.
fn newspeak3_number(text: &str) -> String {
    let (sign, unsigned) = match text.strip_prefix('-') {
        Some(unsigned) => ("-", unsigned),
        None => ("", text),
    };
    let digits = unsigned.replace('_', "");
    for (prefix, radix) in [("0x", "16"), ("0o", "8"), ("0b", "2")] {
        if let Some(rest) = digits.strip_prefix(prefix) {
            return format!("{radix}r{sign}{rest}");
        }
    }
    format!("{sign}{digits}")
}

/// A string in Newspeak3's single quotes, a quote in it doubled
/// (`r[lex.string.single-quoted]`).
fn newspeak3_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// The first character of `value` that Newspeak3 would hold in a string
/// as it stands, unseen or read otherwise than it looks: a control
/// character but a tab and a line feed -- a carriage return, which a
/// checkout's line endings may change, among them --, a whitespace
/// character but a space, a tab and a line feed, a format character such
/// as a bidirectional override (CVE-2021-42574) and every other code
/// point Unicode makes default ignorable -- but where it shapes what a
/// visible character shows: a variation selector directly after a
/// visible character, and a zero width joiner between two, a visible
/// character with its variation selector counting as one, as in an
/// emoji's sequence (`r[syntax.next.conversion]`).
fn first_invisible(value: &str) -> Option<char> {
    let mut characters = value.chars().peekable();
    // Whether the character before is visible, or a variation selector
    // after a visible one, and whether it is a visible one itself.
    let mut after_visible = false;
    let mut after_base = false;
    while let Some(character) = characters.next() {
        let seen = visible(character);
        let shaping = if is_variation_selector(character) {
            after_base
        } else if character == '\u{200D}' {
            after_visible && characters.peek().copied().is_some_and(visible)
        } else {
            false
        };
        if !seen && !shaping && !matches!(character, ' ' | '\t' | '\n') {
            return Some(character);
        }
        after_base = seen;
        after_visible = seen || (shaping && character != '\u{200D}');
    }
    None
}

/// Whether `character` is visible: neither a space, a tab nor a line
/// feed, nor a control, whitespace, format or default ignorable one.
fn visible(character: char) -> bool {
    !(character.is_control() || character.is_whitespace() || invisible_code_point(character))
}

/// Whether `character` is a variation selector, which chooses how the
/// character before it is shown: U+FE00 to U+FE0F and U+E0100 to U+E01EF.
fn is_variation_selector(character: char) -> bool {
    matches!(u32::from(character), 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// Whether `character` is of Unicode's general category Cf, a format
/// character, or default ignorable (`Default_Ignorable_Code_Point`), as
/// Unicode 16's tables list them.
fn invisible_code_point(character: char) -> bool {
    const RANGES: &[(u32, u32)] = &[
        (0x00AD, 0x00AD),
        (0x034F, 0x034F),
        (0x0600, 0x0605),
        (0x061C, 0x061C),
        (0x06DD, 0x06DD),
        (0x070F, 0x070F),
        (0x0890, 0x0891),
        (0x08E2, 0x08E2),
        (0x115F, 0x1160),
        (0x17B4, 0x17B5),
        (0x180B, 0x180F),
        (0x200B, 0x200F),
        (0x202A, 0x202E),
        (0x2060, 0x206F),
        (0x3164, 0x3164),
        (0xFE00, 0xFE0F),
        (0xFEFF, 0xFEFF),
        (0xFFA0, 0xFFA0),
        (0xFFF0, 0xFFFB),
        (0x110BD, 0x110BD),
        (0x110CD, 0x110CD),
        (0x13430, 0x1343F),
        (0x1BCA0, 0x1BCA3),
        (0x1D173, 0x1D17A),
        (0xE0000, 0xE0FFF),
    ];
    let code = u32::from(character);
    RANGES
        .iter()
        .any(|&(first, last)| (first..=last).contains(&code))
}

/// Whether a Newspeak3 string's spelling `text`, quotes included, reads
/// the same in NewspeakNext: a one-line string of either quote holding
/// no `\` and not its quote -- no doubled `''` --, but Newspeak3's
/// one-character `"""`, which opens a multi-line string in NewspeakNext
/// (`r[lex.next.string]`).
fn unchanged_in_next(text: &str) -> bool {
    let Some(quote) = text
        .chars()
        .next()
        .filter(|quote| matches!(quote, '\'' | '"'))
    else {
        return false;
    };
    if text == "\"\"\"" || text.len() < 2 || !text.ends_with(quote) {
        return false;
    }
    let body = &text[1..text.len() - 1];
    !body.contains(['\\', '\n', '\r', quote])
}

/// A Newspeak3 string written readably in NewspeakNext, its value kept
/// (`r[syntax.next.conversion]`): as written where that reads the same;
/// else a string of several lines `"""`, raw `r"""` where it holds a `\`
/// and no carriage return; a one-line string holding a `\` raw, `r'…'`,
/// `r"…"` or `r#"…"#`; and every other in the quote it does not hold, or
/// with `\'`.
fn next_string_spelling(text: &str, value: &str) -> String {
    if unchanged_in_next(text) {
        return text.to_string();
    }
    let backslash = value.contains('\\');
    if value.contains(['\n', '\r']) {
        if backslash && !value.contains('\r') {
            raw_multi_line(value)
        } else {
            multi_line(value)
        }
    } else if backslash {
        raw_one_line(value)
    } else {
        next_escaped_one_line(value)
    }
}

/// A one-line string in the quote `value` does not hold, or in single
/// quotes with each `'` escaped; a `\`, a line feed and a carriage return
/// written as their escapes (`r[lex.next.string.escape]`).
fn next_escaped_one_line(value: &str) -> String {
    let quote = if !value.contains('\'') {
        '\''
    } else if !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut spelled = String::with_capacity(value.len() + 2);
    spelled.push(quote);
    for character in value.chars() {
        match character {
            '\\' => spelled.push_str("\\\\"),
            '\n' => spelled.push_str("\\n"),
            '\r' => spelled.push_str("\\r"),
            _ if character == quote => {
                spelled.push('\\');
                spelled.push(quote);
            }
            _ => spelled.push(character),
        }
    }
    spelled.push(quote);
    spelled
}

/// A raw one-line string, `r'…'`, `r"…"` or `r#"…"#` with as many `#` as
/// its text needs (`r[lex.next.string.raw]`); `value` holds no line break.
fn raw_one_line(value: &str) -> String {
    if !value.contains('\'') {
        return format!("r'{value}'");
    }
    let hashes = hashes_needed(value, "\"");
    format!("r{hashes}\"{value}\"{hashes}")
}

/// A multi-line string, its closing `"""` at the start of its line so
/// that no line loses indentation, a `\` and a carriage return escaped
/// and a `"` that two more follow written `\"`
/// (`r[lex.next.string.multi-line]`).
fn multi_line(value: &str) -> String {
    let mut spelled = String::from("\"\"\"\n");
    let characters: Vec<char> = value.chars().collect();
    for (index, &character) in characters.iter().enumerate() {
        match character {
            '\\' => spelled.push_str("\\\\"),
            '\r' => spelled.push_str("\\r"),
            '"' if characters.get(index + 1) == Some(&'"')
                && characters.get(index + 2) == Some(&'"') =>
            {
                spelled.push_str("\\\"");
            }
            _ => spelled.push(character),
        }
    }
    spelled.push_str("\n\"\"\"");
    spelled
}

/// A raw multi-line string with as many `#` as its text needs, its
/// closing delimiter at the start of its line
/// (`r[lex.next.string.raw.multi-line]`); `value` holds no carriage
/// return, which such a string reads as a line break.
fn raw_multi_line(value: &str) -> String {
    let hashes = hashes_needed(value, "\"\"\"");
    format!("r{hashes}\"\"\"\n{value}\n\"\"\"{hashes}")
}

/// The fewest `#` -- none included where `quote` itself stands nowhere
/// -- that no `quote` in `value` is followed by.
fn hashes_needed(value: &str, quote: &str) -> String {
    let mut hashes = String::new();
    while value.contains(&format!("{quote}{hashes}")) {
        hashes.push('#');
    }
    hashes
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;

    /// The module `public protected = (…)` declares, its method's access
    /// left out as a converter that missed `r[syntax.access-modifier]`'s
    /// refusal would leave it, and the method's place.
    fn access_lost() -> (Module, Span) {
        let mut module = crate::parse(indoc! {"
            Newspeak3
            class A = () (
              public protected = (
                ^1
              )
            )
        "})
        .expect("a module");
        let Member::Method(method) = &mut module.root_class.instance_side.members[0] else {
            panic!("a method");
        };
        method.access = None;
        let span = method.span;
        (module, span)
    }

    /// The net under every conversion: a converted module whose text
    /// does not parse, or parses as another module, is refused at the
    /// member that reads otherwise, never answered.
    // spec: syntax.next.conversion
    #[test]
    fn a_text_that_does_not_read_back_is_refused_at_its_member() {
        let (module, span) = access_lost();
        let printed = print_module(&module, LineEnding::LineFeed);
        let refusal = reads_back(&module, &printed).expect_err("refused");
        assert_eq!(refusal.rule, CONVERSION);
        assert_eq!(refusal.span, span);
        assert!(
            refusal.message.contains("does not parse"),
            "{}",
            refusal.message
        );

        let mut module = module;
        let Member::Method(method) = &mut module.root_class.instance_side.members[0] else {
            panic!("a method");
        };
        method.access = Some(AccessModifier::Public);
        let printed = print_module(&module, LineEnding::LineFeed);
        assert!(reads_back(&module, &printed).is_ok());
        let refusal = reads_back(&module, &printed.replace("^1", "^2")).expect_err("refused");
        assert_eq!(refusal.span, span);
        assert!(
            refusal.message.contains("reads otherwise"),
            "{}",
            refusal.message
        );
    }
}
