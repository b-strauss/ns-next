//! The expression the debugger's value hint evaluates for a position, for
//! the custom request `newspeak/expressionAt`: the JetBrains plugin asks
//! it for the pointer's offset and evaluates the answer in the stopped
//! frame, since the plugin parses no Newspeak and the text under the
//! pointer alone does not say what the code computes there -- `printString`
//! in `point printString` is a send to `point`, not to the frame's
//! receiver (`docs/design/editor-support.md`, "The hover's expression").
//!
//! The rule is the one IntelliJ's Java and Kotlin debuggers follow: the
//! smallest expression of the source that holds the token under the
//! pointer and means, evaluated alone in the frame, what the code means
//! there. A name read is the name; a selector token is the send it belongs
//! to, its receiver and every keyword part and argument with it; a
//! declared name -- a slot, a temporary, a parameter -- is a read of what
//! it declares. Nothing else answers: a literal shows its value already,
//! and a comment, a string, a symbol, a pattern's selector, a class's name
//! or a `super` or `outer` alone is no expression to evaluate.

use ns_syntax::Span;
use ns_syntax::ast;

/// The method of the request.
pub const METHOD: &str = "newspeak/expressionAt";

/// What a position over one token of the source evaluates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The token a position must stand in: a name or a selector token.
    pub token: Span,
    /// The source the editor marks, and evaluates unless `cascade_receiver`
    /// says otherwise.
    pub range: Span,
    /// For a cascade's message after the first, which the source spells
    /// without its receiver: the receiver the message goes to, written
    /// before the message's own text to make the expression evaluated.
    pub cascade_receiver: Option<CascadeReceiver>,
}

/// A cascade's receiver, as a later message of the cascade is evaluated
/// with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CascadeReceiver {
    pub span: Span,
    /// The receiver is a binary send without parentheses, which a message
    /// written after it would bind into: `a + b` before `printString` is
    /// `a + (b printString)`, so it is written `(a + b)`.
    pub parenthesized: bool,
}

/// The expression a position evaluates: the range of the document the
/// editor marks and the text evaluated, the range's own text but for a
/// cascade's later message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionAt {
    pub range: Span,
    pub expression: String,
}

/// Every token of `module` a position evaluates something at, ordered by
/// the token's start.
pub fn targets(module: &ast::Module) -> Vec<Target> {
    let mut collector = Collector {
        targets: Vec::new(),
    };
    collector.class(&module.root_class);
    collector.targets.sort_by_key(|target| target.token.start);
    collector.targets
}

/// The expression at `offset` of `text`, the source `targets` were
/// collected from: the target whose token holds the offset's character;
/// `None` where no token does.
pub fn expression_at(targets: &[Target], text: &str, offset: u32) -> Option<ExpressionAt> {
    let after = targets.partition_point(|target| target.token.start <= offset);
    let target = targets[..after]
        .iter()
        .rev()
        .find(|target| offset < target.token.end)?;
    let own = text.get(target.range.start as usize..target.range.end as usize)?;
    let expression = match target.cascade_receiver {
        None => own.to_string(),
        Some(receiver) => {
            let receiver_text =
                text.get(receiver.span.start as usize..receiver.span.end as usize)?;
            if receiver.parenthesized {
                format!("({receiver_text}) {own}")
            } else {
                format!("{receiver_text} {own}")
            }
        }
    };
    Some(ExpressionAt {
        range: target.range,
        expression,
    })
}

struct Collector {
    targets: Vec<Target>,
}

impl Collector {
    fn push(&mut self, token: Span, range: Span) {
        self.push_cascaded(token, range, None);
    }

    fn push_cascaded(&mut self, token: Span, range: Span, receiver: Option<CascadeReceiver>) {
        // A token recovery made up spells nothing to point at.
        if token.start < token.end {
            self.targets.push(Target {
                token,
                range,
                cascade_receiver: receiver,
            });
        }
    }

    /// A declared name, which a position evaluates as a read of it.
    fn name(&mut self, name: &ast::Identifier) {
        self.push(name.span, name.span);
    }

    /// A class's slots, initializer, methods and nested classes. Neither
    /// its name nor its superclass clause is evaluated: the clause runs in
    /// the scope of the class's factory, not of a frame the debugger stops
    /// in.
    fn class(&mut self, class: &ast::ClassDeclaration) {
        if let Some(factory) = &class.factory {
            self.pattern(factory);
        }
        let instance = &class.instance_side;
        for slot in instance.slots() {
            self.slot(slot);
        }
        for statement in &instance.initializer_expressions {
            self.statement(statement);
        }
        for method in instance.methods() {
            self.method(method);
        }
        for nested in instance.nested_classes() {
            self.class(nested);
        }
        if let Some(class_side) = &class.class_side {
            for method in class_side.methods() {
                self.method(method);
            }
        }
    }

    fn slot(&mut self, slot: &ast::SlotDeclaration) {
        self.name(&slot.name);
        if let Some(initializer) = &slot.initializer {
            self.expression(initializer);
        }
    }

    /// A pattern's parameters, each a read of its argument; its selector
    /// names the method, nothing a frame holds.
    fn pattern(&mut self, pattern: &ast::MessagePattern) {
        match pattern {
            ast::MessagePattern::Unary { .. } => {}
            ast::MessagePattern::Binary { parameter, .. } => self.name(&parameter.name),
            ast::MessagePattern::Keyword { parts } => {
                for part in parts {
                    self.name(&part.parameter.name);
                }
            }
        }
    }

    fn method(&mut self, method: &ast::MethodDeclaration) {
        self.pattern(&method.pattern);
        self.body(&method.body);
    }

    fn body(&mut self, body: &ast::CodeBody) {
        for temporary in &body.temporaries {
            self.slot(temporary);
        }
        for statement in &body.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &ast::Statement) {
        match &statement.kind {
            ast::StatementKind::Expression(expression) | ast::StatementKind::Return(expression) => {
                self.expression(expression);
            }
        }
    }

    fn expression(&mut self, expression: &ast::Expression) {
        match &expression.kind {
            ast::ExpressionKind::Identifier(identifier) => {
                // The implicit receiver is no token of the source, and
                // `super` and `outer` alone denote nothing a frame holds:
                // each is a send's receiver, the send what is evaluated.
                if !expression.synthesized && !matches!(identifier.name.as_str(), "super" | "outer")
                {
                    self.name(identifier);
                }
            }
            ast::ExpressionKind::Literal(_) => {}
            // A chain of messages is walked link by link: it nests as deep
            // as the source is long. Each link is the send up to its own
            // selector, its receiver chain included.
            ast::ExpressionKind::Send(send) => {
                let (links, receiver) = send.receiver_chain();
                self.expression(receiver);
                for link in links.iter().rev() {
                    for token in &link.message.selector_spans {
                        self.push(*token, link.span);
                    }
                    for argument in &link.message.arguments {
                        self.expression(argument);
                    }
                }
            }
            ast::ExpressionKind::Cascade(cascade) => self.cascade(cascade),
            ast::ExpressionKind::Assign { target, value, .. } => {
                self.name(target);
                self.expression(value);
            }
            ast::ExpressionKind::Block(block) => {
                for parameter in &block.parameters {
                    self.name(&parameter.name);
                }
                self.body(&block.body);
            }
            ast::ExpressionKind::DynamicArray { elements, .. } => {
                for element in elements {
                    self.expression(element);
                }
            }
        }
    }

    /// A cascade's first message is the send the source spells with its
    /// receiver; each later one is evaluated as its message sent to that
    /// receiver, the receiver evaluated again, as Bracha §5.4.4 has every
    /// message of the cascade go to the one object. A cascade on `self`,
    /// on `super`, on `outer N` or on the implicit receiver evaluates no
    /// message: written as a send of its own, the message would be a self,
    /// super or outer send, which reaches members an ordinary send of the
    /// cascade does not (`r[semantics.send.cascade]`).
    fn cascade(&mut self, cascade: &ast::Cascade) {
        self.expression(&cascade.receiver);
        let messages = std::iter::once(&cascade.first).chain(&cascade.rest);
        if receives_as_a_reserved_word(&cascade.receiver) {
            for message in messages {
                message
                    .arguments
                    .iter()
                    .for_each(|argument| self.expression(argument));
            }
            return;
        }
        let first_range = cascade.receiver.span.merge(cascade.first.span);
        for token in &cascade.first.selector_spans {
            self.push(*token, first_range);
        }
        let receiver = CascadeReceiver {
            span: cascade.receiver.span,
            parenthesized: binds_a_following_message(&cascade.receiver),
        };
        for message in &cascade.rest {
            for token in &message.selector_spans {
                self.push_cascaded(*token, message.span, Some(receiver));
            }
        }
        for message in std::iter::once(&cascade.first).chain(&cascade.rest) {
            message
                .arguments
                .iter()
                .for_each(|argument| self.expression(argument));
        }
    }
}

/// Whether a send to `receiver` is a self, super or outer send, or one to
/// the implicit receiver, rather than an ordinary send to the object it
/// answers.
fn receives_as_a_reserved_word(receiver: &ast::Expression) -> bool {
    if receiver.synthesized {
        return true;
    }
    match &receiver.kind {
        ast::ExpressionKind::Identifier(identifier) => {
            matches!(identifier.name.as_str(), "self" | "super" | "outer")
        }
        ast::ExpressionKind::Send(send) => matches!(
            &send.receiver.kind,
            ast::ExpressionKind::Identifier(identifier) if identifier.name == "outer"
        ),
        _ => false,
    }
}

/// Whether a message written after `receiver` would bind into it rather
/// than to it: a binary or keyword send not in parentheses.
fn binds_a_following_message(receiver: &ast::Expression) -> bool {
    receiver.parentheses.is_empty()
        && matches!(
            &receiver.kind,
            ast::ExpressionKind::Send(send)
                if !matches!(send.message.selector, ast::Selector::Unary(_))
        )
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's offsets are into the small modules it writes"
    )]

    use super::*;
    use indoc::indoc;

    /// A module whose methods hold every case: its slots, temporaries and
    /// parameters, and the sends they read.
    const MODULE: &str = indoc! {"
        class Module = (
          | slot = 1. |
        ) (
          run: argument = (
            | point dictionary stream first second third |
            point:: Point new.
            (* point printString *)
            dictionary at: #key put: 'printString'.
            stream nextPut: first; nextPut: second; yourself.
            first + second - third; printString.
            ^point x y printString
          )
          sum = (
            ^slot + argument * 3 + (first foo) bar
          )
          walk = (
            self foo; bar.
            super foo.
            ^outer Module slot
          )
          implicit = (
            ^at: 1 put: [:each | each foo]
          )
        ) : ()
    "};

    /// The expression a hover evaluates in `text` at the first character
    /// of the `occurrence`-th (from 0) appearance of `needle`.
    fn hovered(text: &str, needle: &str, occurrence: usize) -> Option<String> {
        let start = text
            .match_indices(needle)
            .nth(occurrence)
            .unwrap_or_else(|| panic!("`{needle}` appears {} times", occurrence + 1))
            .0;
        let analysis = crate::analysis::analyze(text);
        expression_at(&analysis.expression_targets, text, start as u32)
            .map(|expression| expression.expression)
    }

    fn hovered_in_module(needle: &str, occurrence: usize) -> Option<String> {
        hovered(MODULE, needle, occurrence)
    }

    #[test]
    fn a_unary_selector_evaluates_its_send_up_to_it() {
        assert_eq!(hovered_in_module("x y", 0).as_deref(), Some("point x"));
        assert_eq!(
            hovered_in_module("y printString", 0).as_deref(),
            Some("point x y")
        );
        assert_eq!(
            hovered_in_module("printString\n", 0).as_deref(),
            Some("point x y printString")
        );
        assert_eq!(hovered_in_module("new", 0).as_deref(), Some("Point new"));
    }

    #[test]
    fn a_keyword_part_evaluates_the_whole_send() {
        let whole = "dictionary at: #key put: 'printString'";
        assert_eq!(hovered_in_module("at:", 0).as_deref(), Some(whole));
        assert_eq!(hovered_in_module("put:", 0).as_deref(), Some(whole));
    }

    /// A keyword send to the implicit receiver is all its parts and
    /// arguments, no receiver spelled.
    // spec: syntax.implicit-keyword-send
    #[test]
    fn an_implicit_keyword_send_evaluates_its_parts() {
        let whole = "at: 1 put: [:each | each foo]";
        assert_eq!(hovered_in_module("at: 1", 0).as_deref(), Some(whole));
        assert_eq!(hovered_in_module("put: [", 0).as_deref(), Some(whole));
    }

    #[test]
    fn a_binary_operator_evaluates_its_send() {
        assert_eq!(
            hovered_in_module("+ argument", 0).as_deref(),
            Some("slot + argument")
        );
        assert_eq!(
            hovered_in_module("* 3", 0).as_deref(),
            Some("slot + argument * 3")
        );
        assert_eq!(
            hovered_in_module("+ (first", 0).as_deref(),
            Some("slot + argument * 3 + (first foo) bar")
        );
        // A receiver in parentheses stays with its send.
        assert_eq!(
            hovered_in_module("bar\n", 0).as_deref(),
            Some("(first foo) bar")
        );
        assert_eq!(
            hovered_in_module("foo) bar", 0).as_deref(),
            Some("first foo")
        );
    }

    // spec: semantics.send.cascade
    #[test]
    fn a_cascade_s_message_evaluates_as_sent_to_the_cascade_s_receiver() {
        assert_eq!(
            hovered_in_module("nextPut: first", 0).as_deref(),
            Some("stream nextPut: first")
        );
        assert_eq!(
            hovered_in_module("nextPut: second", 0).as_deref(),
            Some("stream nextPut: second")
        );
        assert_eq!(
            hovered_in_module("yourself", 0).as_deref(),
            Some("stream yourself")
        );
        // The receiver of `- third`, a binary send, is written in
        // parentheses before a later message, which would bind into it.
        assert_eq!(
            hovered_in_module("printString.", 0).as_deref(),
            Some("(first + second) printString")
        );
        assert_eq!(
            hovered_in_module("- third", 0).as_deref(),
            Some("first + second - third")
        );
    }

    /// A later message's range is the message alone, the text the
    /// editor marks; the receiver is only written before it.
    #[test]
    fn a_cascade_s_later_message_marks_itself() {
        let analysis = crate::analysis::analyze(MODULE);
        let offset = MODULE.find("yourself").expect("the message") as u32;
        let expression =
            expression_at(&analysis.expression_targets, MODULE, offset).expect("an expression");
        assert_eq!(
            &MODULE[expression.range.start as usize..expression.range.end as usize],
            "yourself"
        );
    }

    /// `self foo; bar` sends `bar` to `self` as an ordinary send, which
    /// `self bar` alone is not, so no message of it is evaluated.
    // spec: semantics.send.cascade
    #[test]
    fn a_cascade_on_self_evaluates_no_message() {
        assert_eq!(hovered_in_module("foo; bar", 0), None);
        assert_eq!(hovered_in_module("bar.", 0), None);
        assert_eq!(hovered_in_module("self foo", 0).as_deref(), Some("self"));
    }

    // spec: syntax.super
    // spec: syntax.outer.alone
    #[test]
    fn super_and_outer_are_evaluated_with_their_message() {
        assert_eq!(hovered_in_module("super", 0), None);
        assert_eq!(
            hovered_in_module("foo.\n    ^outer", 0).as_deref(),
            Some("super foo")
        );
        assert_eq!(hovered_in_module("outer", 0), None);
        assert_eq!(
            hovered_in_module("Module slot", 0).as_deref(),
            Some("outer Module")
        );
        assert_eq!(
            hovered_in_module("slot\n  )", 0).as_deref(),
            Some("outer Module slot")
        );
    }

    #[test]
    fn a_name_is_read() {
        assert_eq!(hovered_in_module("point x y", 0).as_deref(), Some("point"));
        assert_eq!(hovered_in_module("first;", 0).as_deref(), Some("first"));
        assert_eq!(hovered_in_module("self foo", 0).as_deref(), Some("self"));
        assert_eq!(hovered_in_module("each foo", 0).as_deref(), Some("each"));
        // The target of an assignment is read: the value the frame holds.
        assert_eq!(hovered_in_module("point::", 0).as_deref(), Some("point"));
    }

    #[test]
    fn a_declared_name_is_read() {
        assert_eq!(hovered_in_module("slot = 1", 0).as_deref(), Some("slot"));
        assert_eq!(
            hovered_in_module("point dictionary", 0).as_deref(),
            Some("point")
        );
        assert_eq!(
            hovered_in_module("argument = (", 0).as_deref(),
            Some("argument")
        );
        assert_eq!(hovered_in_module(":each", 0), None, "the colon is no name");
        assert_eq!(hovered(MODULE, "each |", 0).as_deref(), Some("each"));
    }

    #[test]
    fn nothing_else_is_evaluated() {
        assert_eq!(hovered_in_module("printString *)", 0), None, "a comment");
        assert_eq!(hovered_in_module("printString'", 0), None, "a string");
        assert_eq!(hovered_in_module("#key", 0), None, "a symbol");
        assert_eq!(hovered_in_module("1.", 0), None, "a literal");
        assert_eq!(hovered_in_module("run:", 0), None, "a pattern's selector");
        assert_eq!(hovered_in_module("sum", 0), None, "a unary pattern");
        assert_eq!(hovered_in_module("Module =", 0), None, "a class's name");
        assert_eq!(hovered_in_module(". |", 0), None, "punctuation");
    }

    /// The editor's text is often broken: whatever recovery made of it is
    /// answered, and nothing panics.
    #[test]
    fn a_broken_source_answers_what_recovery_made() {
        let text = indoc! {"
            class Module = () (
              run = (
                | point |
                ^point printString at:
              broken = ( ^(point
            ) : ()
        "};
        assert_eq!(
            hovered(text, "printString", 0).as_deref(),
            Some("point printString")
        );
        let analysis = crate::analysis::analyze(text);
        for offset in 0..=text.len() as u32 + 1 {
            let _ = expression_at(&analysis.expression_targets, text, offset);
        }
    }

    /// A chain is walked link by link: one as long as the source allows
    /// leaves the stack alone.
    #[test]
    fn a_long_chain_is_collected_link_by_link() {
        const LINKS: usize = 20_000;
        let mut text = String::from("class Module = () ( run = ( ^1");
        for _ in 0..LINKS {
            text.push_str(" + 1");
        }
        text.push_str(" ) ) : ()\n");
        let parse = ns_syntax::parse_for_editor(&text);
        let collected = targets(&parse.module);
        assert_eq!(collected.len(), LINKS);
    }
}
