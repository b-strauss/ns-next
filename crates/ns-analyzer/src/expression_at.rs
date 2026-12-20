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
//!
//! An expression means that only in a frame that sees the names it reads
//! as its text does: each answer names its scope, the code body a frame
//! must stand in, and the bodies inside it that declare one of its names
//! again, in which a frame must not stand.

use ns_syntax::Span;
use ns_syntax::ast;

/// The method of the request.
pub const METHOD: &str = "newspeak/expressionAt";

/// Every token of a module a position evaluates something at, with the
/// code bodies and the name reads that decide each expression's scope.
#[derive(Debug, Clone, Default)]
pub struct ExpressionIndex {
    /// Ordered by the token's start; no two tokens overlap.
    targets: Vec<Target>,
    scopes: Vec<Scope>,
    reads: Vec<Read>,
}

/// What a position over one token of the source evaluates.
#[derive(Debug, Clone)]
struct Target {
    /// The token a position must stand in: a name or a selector token.
    token: Span,
    /// The source the editor marks, and evaluates unless `cascade_receiver`
    /// says otherwise.
    range: Span,
    /// For a cascade's message after the first, which the source spells
    /// without its receiver: the name of the variable the message goes to,
    /// written before the message's own text to make the expression.
    cascade_receiver: Option<Span>,
    /// The innermost code body the token stands in.
    location: usize,
}

/// A code body a frame runs: a method, a class's initializer -- its
/// header, the factory's parameters, the slots and the initializer
/// expressions -- a lazy slot's initializer, a declaration's clauses'
/// receivers, or a block.
#[derive(Debug, Clone)]
struct Scope {
    /// Where a frame of the body stands: a block's past its `[`, since a
    /// statement that begins with a block literal is its home's.
    frame_span: Span,
    /// The source the body spans.
    span: Span,
    /// The body whose names a block sees; `None` for every other body,
    /// which sees no other body's.
    parent: Option<usize>,
    depth: u32,
    /// The names the body declares: its parameters and temporaries.
    declared: Vec<String>,
}

/// A name the source reads, or declares, and the innermost body it stands in.
#[derive(Debug, Clone)]
struct Read {
    name: String,
    span: Span,
    scope: usize,
}

/// The expression a position evaluates: the range of the document the
/// editor marks, the text evaluated, the range's own text but for a
/// cascade's later message, and where a frame must stand to evaluate it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionAt {
    pub range: Span,
    pub expression: String,
    /// The code body whose names the expression reads -- the innermost
    /// declaring one of them, else the method, initializer or lazy slot
    /// the expression stands in: a frame outside it sees other names, or
    /// another receiver's class.
    pub scope: Span,
    /// The bodies inside `scope` that declare a name the expression reads
    /// again: a frame in one of them reads its own.
    pub shadows: Vec<Span>,
}

/// The index of `module`.
pub fn index(module: &ast::Module) -> ExpressionIndex {
    let mut collector = Collector {
        index: ExpressionIndex::default(),
        stack: Vec::new(),
        class_slots: Vec::new(),
    };
    collector.class(&module.root_class);
    collector
        .index
        .targets
        .sort_by_key(|target| target.token.start);
    collector.index
}

/// The expression at `offset` of `text`, the source `index` was made of:
/// the target whose token holds the offset's character; `None` where no
/// token does.
pub fn expression_at(index: &ExpressionIndex, text: &str, offset: u32) -> Option<ExpressionAt> {
    // Tokens never overlap, so only the last one starting at or before
    // the offset can hold it.
    let after = index
        .targets
        .partition_point(|target| target.token.start <= offset);
    let target = index.targets[..after]
        .last()
        .filter(|target| offset < target.token.end)?;
    let own = text.get(target.range.start as usize..target.range.end as usize)?;
    let expression = match target.cascade_receiver {
        None => own.to_string(),
        Some(receiver) => {
            let receiver_text = text.get(receiver.start as usize..receiver.end as usize)?;
            format!("{receiver_text} {own}")
        }
    };
    let (scope, shadows) = index.scope_of(target);
    Some(ExpressionAt {
        range: target.range,
        expression,
        scope,
        shadows,
    })
}

impl ExpressionIndex {
    /// The body `target`'s expression must be evaluated in and the
    /// bodies inside it a frame must not stand in.
    fn scope_of(&self, target: &Target) -> (Span, Vec<Span>) {
        let spans = std::iter::once(target.range).chain(target.cascade_receiver);
        let spans: Vec<Span> = spans.collect();
        let mut names: Vec<&str> = Vec::new();
        let mut deepest: Option<usize> = None;
        for read in self
            .reads
            .iter()
            .filter(|read| spans.iter().any(|span| within(read.span, *span)))
        {
            if let Some(declaring) = self.declaring(read) {
                // A name the expression declares itself -- a block's
                // parameter inside it -- is the expression's own.
                if within(self.scopes[declaring].span, target.range) {
                    continue;
                }
                if deepest
                    .is_none_or(|current| self.scopes[declaring].depth > self.scopes[current].depth)
                {
                    deepest = Some(declaring);
                }
            }
            names.push(&read.name);
        }
        let scope = deepest.unwrap_or_else(|| self.root_of(target.location));
        let shadows = self
            .scopes
            .iter()
            .enumerate()
            .filter(|(candidate, body)| {
                *candidate != scope
                    && self.descends_from(*candidate, scope)
                    && body
                        .declared
                        .iter()
                        .any(|name| names.contains(&name.as_str()))
            })
            .map(|(_, body)| body.frame_span)
            .collect();
        (self.scopes[scope].frame_span, shadows)
    }

    /// The body that declares `read`'s name as the read sees it; `None`
    /// for a slot, a member or a name of an enclosing class.
    fn declaring(&self, read: &Read) -> Option<usize> {
        let mut scope = Some(read.scope);
        while let Some(index) = scope {
            if self.scopes[index].declared.contains(&read.name) {
                return Some(index);
            }
            scope = self.scopes[index].parent;
        }
        None
    }

    /// The method, initializer or lazy slot `scope` stands in.
    fn root_of(&self, mut scope: usize) -> usize {
        while let Some(parent) = self.scopes[scope].parent {
            scope = parent;
        }
        scope
    }

    fn descends_from(&self, mut scope: usize, ancestor: usize) -> bool {
        loop {
            if scope == ancestor {
                return true;
            }
            match self.scopes[scope].parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }
}

/// Whether `inner` lies within `outer`.
fn within(inner: Span, outer: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

struct Collector {
    index: ExpressionIndex,
    /// The bodies the walk stands in, innermost last.
    stack: Vec<usize>,
    /// The private slots of each class the walk stands in, innermost last:
    /// the names a cascade's receiver may read as a variable.
    class_slots: Vec<Vec<String>>,
}

impl Collector {
    fn open(&mut self, frame_span: Span, span: Span, sees_its_home: bool) {
        let parent = if sees_its_home {
            self.stack.last().copied()
        } else {
            None
        };
        let depth = parent.map_or(0, |parent| self.index.scopes[parent].depth + 1);
        self.index.scopes.push(Scope {
            frame_span,
            span,
            parent,
            depth,
            declared: Vec::new(),
        });
        self.stack.push(self.index.scopes.len() - 1);
    }

    fn close(&mut self) {
        self.stack.pop();
    }

    fn declare(&mut self, name: &ast::Identifier) {
        if let Some(&scope) = self.stack.last() {
            self.index.scopes[scope].declared.push(name.name.clone());
        }
    }

    fn push(&mut self, token: Span, range: Span) {
        self.push_cascaded(token, range, None);
    }

    fn push_cascaded(&mut self, token: Span, range: Span, receiver: Option<Span>) {
        // A token recovery made up spells nothing to point at, and one
        // outside every body runs in no frame.
        if let Some(&location) = self.stack.last()
            && token.start < token.end
        {
            self.index.targets.push(Target {
                token,
                range,
                cascade_receiver: receiver,
                location,
            });
        }
    }

    /// A name read, which a position evaluates as itself.
    fn name(&mut self, name: &ast::Identifier) {
        if let Some(&scope) = self.stack.last() {
            self.index.reads.push(Read {
                name: name.name.clone(),
                span: name.span,
                scope,
            });
        }
        self.push(name.span, name.span);
    }

    /// A declared name, which a position evaluates as a read of it.
    fn declared(&mut self, name: &ast::Identifier) {
        self.declare(name);
        self.name(name);
    }

    /// A class's superclass clause, initializer, lazy slots, methods and
    /// nested classes. Its name is not evaluated.
    fn class(&mut self, class: &ast::ClassDeclaration) {
        self.clauses(class);
        let instance = &class.instance_side;
        // Only a private slot's name reads the slot itself: any other
        // slot's getter a subclass may override (`r[semantics.slot.accessors]`).
        self.class_slots.push(
            instance
                .slots()
                .filter(|slot| slot.access == Some(ast::AccessModifier::Private))
                .map(|slot| slot.name.name.clone())
                .collect(),
        );
        let members_start = instance
            .members_delimiters
            .map_or(class.span.end, |members| members.open.start);
        // The initializer's frames stand in the header, from its `(`: the
        // factory's pattern and the superclass clause before it are
        // frames of other receivers -- the class object's, the enclosing
        // object's. A class without a header has no frame there.
        let header_start = instance
            .delimiters
            .map_or(members_start, |header| header.open.start)
            .min(members_start);
        let header = Span::new(header_start, members_start);
        self.open(header, header, false);
        if let Some(factory) = &class.factory {
            self.pattern(factory);
        }
        for slot in &instance.header_slots {
            self.name(&slot.name);
            if let Some(initializer) = &slot.initializer {
                self.expression(initializer);
            }
        }
        for statement in &instance.initializer_expressions {
            self.statement(statement);
        }
        self.close();
        for slot in instance.lazy_slots() {
            self.open(slot.span, slot.span, false);
            self.name(&slot.name);
            if let Some(initializer) = &slot.initializer {
                self.expression(initializer);
            }
            self.close();
        }
        for method in instance.methods() {
            self.method(method);
        }
        for nested in instance.nested_classes() {
            self.class(nested);
        }
        if let Some(class_side) = &class.class_side {
            // The class side has no slots of its own.
            self.class_slots.push(Vec::new());
            for method in class_side.methods() {
                self.method(method);
            }
            self.class_slots.pop();
        }
        self.class_slots.pop();
    }

    /// The receivers of a class's superclass clause and its mixin
    /// applications' clauses, each a body of its own: each clause runs in
    /// an activation of its own, as if it were an instance method of the
    /// enclosing class, whose receiver is the enclosing object and which
    /// sees no factory parameter (`r[semantics.superclass.clause]`,
    /// `r[semantics.superclass.parenthesized-receiver]`), so its frame
    /// stands over the clause's span, the span its body is compiled with.
    /// A clause's messages and their arguments are left out: they run in
    /// the initializer, whose frame stands in the header
    /// (`r[semantics.mixin.clause-order]`).
    fn clauses(&mut self, class: &ast::ClassDeclaration) {
        let Some(superclass) = &class.superclass else {
            return;
        };
        for clause in std::iter::once(superclass).chain(&class.mixin_applications) {
            self.open(clause.span, clause.span, false);
            self.clause_receiver(clause);
            self.close();
        }
    }

    /// A clause's receiver as the send it is: the name sent to the
    /// implicit receiver a name read, a name after a prefix or after a
    /// parenthesized expression the send from the clause's start --
    /// `self Panel`, `outer Module Panel`, `(platform ui) Panel` -- and
    /// `outer N` over `N`, as elsewhere; the parenthesized expression is
    /// walked as any expression.
    fn clause_receiver(&mut self, clause: &ast::SuperclassClause) {
        let name = clause.name();
        let send = Span::new(clause.span.start, name.span.end);
        match &clause.receiver {
            ast::SuperclassReceiver::Name { prefix: None, name } => self.name(name),
            ast::SuperclassReceiver::Name {
                prefix: Some(prefix),
                name,
            } => {
                if let ast::SuperclassPrefix::Outer(enclosing) = prefix {
                    self.push(
                        enclosing.span,
                        Span::new(clause.span.start, enclosing.span.end),
                    );
                }
                self.push(name.span, send);
            }
            ast::SuperclassReceiver::Parenthesized { expression, name } => {
                self.expression(expression);
                self.push(name.span, send);
            }
        }
    }

    /// A pattern's parameters, each a read of its argument; its selector
    /// names the method, nothing a frame holds.
    fn pattern(&mut self, pattern: &ast::MessagePattern) {
        match pattern {
            ast::MessagePattern::Unary { .. } => {}
            ast::MessagePattern::Binary { parameter, .. } => self.declared(&parameter.name),
            ast::MessagePattern::Keyword { parts, .. } => {
                for part in parts {
                    self.declared(&part.parameter.name);
                }
            }
        }
    }

    fn method(&mut self, method: &ast::MethodDeclaration) {
        self.open(method.span, method.span, false);
        self.pattern(&method.pattern);
        self.body(&method.body);
        self.close();
    }

    fn body(&mut self, body: &ast::CodeBody) {
        // Every temporary is declared before any initializer is walked, so
        // that a cascade in one sees them all.
        for temporary in &body.temporaries {
            self.declare(&temporary.name);
        }
        for temporary in &body.temporaries {
            self.name(&temporary.name);
            if let Some(initializer) = &temporary.initializer {
                self.expression(initializer);
            }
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
            // `parse` refuses an object literal.
            ast::ExpressionKind::Literal(_) | ast::ExpressionKind::ObjectLiteral(_) => {}
            // Each interpolated expression is evaluated where the string
            // stands (`r[semantics.interpolation]`); its texts are no
            // expression of their own.
            ast::ExpressionKind::Interpolation(interpolation) => {
                for inner in interpolation.expressions() {
                    self.expression(inner);
                }
            }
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
                let inside = Span::new(
                    block.span.start.saturating_add(1).min(block.span.end),
                    block.span.end,
                );
                self.open(inside, block.span, true);
                for parameter in &block.parameters {
                    self.declared(&parameter.name);
                }
                self.body(&block.body);
                self.close();
            }
            ast::ExpressionKind::DynamicArray { elements, .. } => {
                for element in elements {
                    self.expression(element);
                }
            }
        }
    }

    /// A cascade's first message is the send the source spells with its
    /// receiver. A later one is evaluated as its message sent to the
    /// receiver's text only where that text reads a variable -- a
    /// temporary, a parameter or a private slot of the class -- which answers the
    /// object every message of the cascade went to (Bracha §5.4.4); a
    /// send would be evaluated anew, another object than the cascade's. A
    /// cascade on `self`, on `super`, on `outer N` or on the implicit
    /// receiver evaluates no message: written as a send of its own, the
    /// message would be a self, super or outer send, which reaches members
    /// an ordinary send of the cascade does not (`r[semantics.send.cascade]`).
    fn cascade(&mut self, cascade: &ast::Cascade) {
        self.expression(&cascade.receiver);
        if !receives_as_a_reserved_word(&cascade.receiver) {
            let first_range = cascade.receiver.span.merge(cascade.first.span);
            for token in &cascade.first.selector_spans {
                self.push(*token, first_range);
            }
            if self.reads_a_variable(&cascade.receiver) {
                for message in &cascade.rest {
                    for token in &message.selector_spans {
                        self.push_cascaded(*token, message.span, Some(cascade.receiver.span));
                    }
                }
            }
        }
        for message in std::iter::once(&cascade.first).chain(&cascade.rest) {
            message
                .arguments
                .iter()
                .for_each(|argument| self.expression(argument));
        }
    }

    /// Whether `receiver` is a name that reads a variable: a temporary or
    /// a parameter of the bodies the walk stands in, or a private slot the
    /// class declares. Any other name may be a send, which answers anew --
    /// another slot's too, whose getter a subclass may override.
    fn reads_a_variable(&self, receiver: &ast::Expression) -> bool {
        let ast::ExpressionKind::Identifier(identifier) = &receiver.kind else {
            return false;
        };
        let mut scope = self.stack.last().copied();
        while let Some(index) = scope {
            if self.index.scopes[index].declared.contains(&identifier.name) {
                return true;
            }
            scope = self.index.scopes[index].parent;
        }
        self.class_slots
            .last()
            .is_some_and(|slots| slots.contains(&identifier.name))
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
          collect = (
            Set new add: 1; yourself.
            ^Set new add: 2; yourself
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
        expression_at(&analysis.expression_index, text, start as u32)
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
        // A receiver that is a send is evaluated anew alone, another
        // object than the one the cascade's messages went to.
        assert_eq!(hovered_in_module("printString.", 0), None);
        assert_eq!(
            hovered_in_module(
                "yourself.
    ^Set",
                0
            ),
            None
        );
        assert_eq!(
            hovered_in_module("add: 1", 0).as_deref(),
            Some("Set new add: 1")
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
            expression_at(&analysis.expression_index, MODULE, offset).expect("an expression");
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

    /// A module of nested bodies, for the scopes: a factory's parameter
    /// read in the initializer, a method's temporary read in a block and
    /// declared again by a sibling block's parameter, a slot read in a
    /// nested class's method, and another method's temporary.
    const SCOPES: &str = indoc! {"
        class Scopes x: factoryArgument = (
          | slot = factoryArgument. |
        ) (
          run: argument = (
            | local |
            local:: argument.
            {1} do: [:each | local foo: each].
            [:local | local bar] value: 1.
            ^slot
          )
          other = (
            | local |
            ^local
          )
          class Inner = () (
            inner = ( ^slot )
          )
        ) : ()
    "};

    /// The expression at the start of the first `needle` in `SCOPES`, with
    /// the text of its scope and of each of its shadows.
    fn scoped(needle: &str) -> (String, String, Vec<String>) {
        let start = SCOPES.find(needle).expect("the needle") as u32;
        let analysis = crate::analysis::analyze(SCOPES);
        let found =
            expression_at(&analysis.expression_index, SCOPES, start).expect("an expression");
        let text = |span: Span| SCOPES[span.start as usize..span.end as usize].to_string();
        (
            found.expression,
            text(found.scope),
            found.shadows.into_iter().map(text).collect(),
        )
    }

    fn method_text(selector: &str) -> String {
        let start = SCOPES.find(selector).expect("the method");
        let end = start
            + SCOPES[start..]
                .find(
                    "
  )",
                )
                .expect("its end")
            + "
  )"
            .len();
        SCOPES[start..end].to_string()
    }

    const FIRST_BLOCK: &str = ":each | local foo: each]";
    const SECOND_BLOCK: &str = ":local | local bar]";

    /// A block's parameter is read only in a frame of that block.
    #[test]
    fn a_block_s_parameter_is_scoped_to_its_block() {
        assert_eq!(
            scoped("each]"),
            ("each".to_string(), FIRST_BLOCK.to_string(), Vec::new())
        );
        assert_eq!(
            scoped("each |"),
            ("each".to_string(), FIRST_BLOCK.to_string(), Vec::new())
        );
        // A send reading a block's parameter and a method's temporary is
        // the block's.
        assert_eq!(
            scoped("foo: each"),
            (
                "local foo: each".to_string(),
                FIRST_BLOCK.to_string(),
                Vec::new()
            )
        );
    }

    /// A method's temporary is read in the method's frame and its blocks'
    /// but in a block that declares the name again.
    #[test]
    fn a_temporary_is_scoped_to_its_method_but_where_shadowed() {
        let run = method_text("run: argument");
        for needle in [
            "local foo:",
            "local::",
            "local |
",
        ] {
            assert_eq!(
                scoped(needle),
                (
                    "local".to_string(),
                    run.clone(),
                    vec![SECOND_BLOCK.to_string()]
                ),
                "{needle}"
            );
        }
        assert_eq!(
            scoped("local bar"),
            ("local".to_string(), SECOND_BLOCK.to_string(), Vec::new())
        );
        // A block the expression holds declares its own names.
        let (expression, scope, shadows) = scoped("do:");
        assert_eq!(expression, "{1} do: [:each | local foo: each]");
        assert_eq!(scope, run);
        assert_eq!(shadows, vec![SECOND_BLOCK.to_string()]);
        assert_eq!(
            scoped(
                "local
  )"
            ),
            ("local".to_string(), method_text("other ="), Vec::new())
        );
    }

    /// A name no body declares -- a slot, a member -- is read in the
    /// method, initializer or lazy slot it stands in: elsewhere `self`
    /// may be another class's.
    #[test]
    fn a_slot_is_scoped_to_the_body_it_stands_in() {
        assert_eq!(
            scoped(
                "slot
  )"
            ),
            ("slot".to_string(), method_text("run: argument"), Vec::new())
        );
        assert_eq!(
            scoped("slot )"),
            (
                "slot".to_string(),
                "inner = ( ^slot )".to_string(),
                Vec::new()
            )
        );
    }

    /// A factory's parameters are the initializer's: the class's header,
    /// from its `(`, which leaves out the factory's pattern and the
    /// superclass clause, whose frames have other receivers -- the class
    /// object, the enclosing object.
    #[test]
    fn a_factory_parameter_is_scoped_to_the_header() {
        let header_start = SCOPES.find("(\n  | slot").expect("the header");
        let header =
            SCOPES[header_start..SCOPES.find("(\n  run:").expect("the members")].to_string();
        assert_eq!(
            scoped("factoryArgument."),
            ("factoryArgument".to_string(), header.clone(), Vec::new())
        );
        assert_eq!(
            scoped("factoryArgument ="),
            ("factoryArgument".to_string(), header, Vec::new())
        );
        let text = indoc! {"
            class Sub x: argument = Base with: argument (
              | slot = argument. |
            ) () : ()
        "};
        let analysis = crate::analysis::analyze(text);
        let offset = text.find("argument.").expect("the read") as u32;
        let found = expression_at(&analysis.expression_index, text, offset).expect("the read");
        assert_eq!(
            &text[found.scope.start as usize..found.scope.end as usize],
            "(\n  | slot = argument. |\n) "
        );
    }

    /// A cascade on a slot is evaluated as a later message sent to the
    /// slot's name only where the slot is private: a subclass may override
    /// another slot's getter, which the name, an implicit-receiver send,
    /// reaches and which may answer another object each time.
    // spec: semantics.slot.accessors
    // spec: semantics.access.private
    #[test]
    fn a_cascade_on_a_slot_is_evaluated_only_on_a_private_one() {
        let text = indoc! {"
            class Holder = (
              | private kept = Set new. shared = Set new. |
            ) (
              fill = (
                kept add: 1; yourself.
                ^shared add: 2; yourself
              )
            ) : ()
        "};
        assert_eq!(
            hovered(text, "yourself.", 0).as_deref(),
            Some("kept yourself")
        );
        assert_eq!(hovered(text, "yourself\n", 0), None);
        assert_eq!(hovered(text, "add: 2", 0).as_deref(), Some("shared add: 2"));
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
            let _ = expression_at(&analysis.expression_index, text, offset);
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
        let collected = index(&parse.module);
        assert_eq!(collected.targets.len(), LINKS);
        let last = text.rfind('+').expect("the last link") as u32;
        let whole = expression_at(&collected, &text, last).expect("the whole chain");
        assert_eq!(
            whole.range.end as usize,
            text.rfind(" 1").expect("the last argument") + 2
        );
    }

    /// A name and a send inside an interpolation's `\( … )` are evaluated
    /// as they would be anywhere else in the body: each is an expression
    /// the string evaluates where it stands.
    // spec: semantics.interpolation
    #[test]
    fn a_name_and_a_send_inside_an_interpolation_are_hovered() {
        let text = indoc! {r#"
            NewspeakNext
            class Module {} {
              method run: count {
                return "seen \(count) and \(count printString size)!".
              }
            }
        "#};
        assert_eq!(hovered(text, "count)", 0).as_deref(), Some("count"));
        assert_eq!(
            hovered(text, "size", 0).as_deref(),
            Some("count printString size")
        );
        assert_eq!(
            hovered(text, "printString", 0).as_deref(),
            Some("count printString")
        );
    }

    /// A superclass clause's and a mixin application clause's receivers
    /// are hovered as the sends they are, a parenthesized receiver's
    /// expression as any expression, each in its own clause's body, whose
    /// frame has the enclosing object for its receiver and sees no factory
    /// parameter: the name `count` in the parentheses is the enclosing
    /// class's, read in the clause's frame, never the initializer's.
    // spec: semantics.superclass.parenthesized-receiver
    // spec: semantics.superclass.clause
    #[test]
    fn a_clause_s_receivers_are_hovered_in_the_clause_s_frame() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public class Widget count: count extends (platform ui: count) Panel with (self pick: {:each | each}) Trait {} {}

              public class Plain extends outer Module Base with self Mixin {} {}
            }
        "};
        let analysis = crate::analysis::analyze(text);
        let hovered_at = |needle: &str| {
            let offset = text.find(needle).expect("the needle") as u32;
            let found =
                expression_at(&analysis.expression_index, text, offset).expect("an expression");
            let source = |span: Span| text[span.start as usize..span.end as usize].to_string();
            (found.expression, source(found.scope))
        };
        let superclass_clause = "(platform ui: count) Panel";
        let mixin_clause = "(self pick: {:each | each}) Trait";
        let scoped = |expression: &str, scope: &str| (expression.to_string(), scope.to_string());
        assert_eq!(
            hovered_at("platform"),
            scoped("platform", superclass_clause)
        );
        assert_eq!(
            hovered_at("ui:"),
            scoped("platform ui: count", superclass_clause)
        );
        assert_eq!(hovered_at("count)"), scoped("count", superclass_clause));
        assert_eq!(
            hovered_at("Panel"),
            scoped("(platform ui: count) Panel", superclass_clause)
        );
        assert_eq!(
            hovered_at("pick:"),
            scoped("self pick: {:each | each}", mixin_clause)
        );
        assert_eq!(
            hovered_at("Trait"),
            scoped("(self pick: {:each | each}) Trait", mixin_clause)
        );
        assert_eq!(hovered_at("each}").0, "each");
        assert_eq!(
            hovered_at("Module Base"),
            scoped("outer Module", "outer Module Base")
        );
        assert_eq!(
            hovered_at("Base"),
            scoped("outer Module Base", "outer Module Base")
        );
        assert_eq!(hovered_at("Mixin"), scoped("self Mixin", "self Mixin"));
        // The factory's parameter in its pattern is the initializer's.
        assert_ne!(hovered_at("count extends").1, superclass_clause);
    }
}
