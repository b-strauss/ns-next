//! Declarations lowered to documents: the module, its classes, their
//! slots, members and methods, message patterns and type annotations, each
//! with the comments attached to it.

use crate::ast::Dialect;
use std::rc::Rc;

use super::comments::{
    OwnTokens, after, before, before_line_break, leading_on_its_line, on_its_line,
};
use super::document::{Document, concat, group, hard_line, indent, line, text};
use super::expressions::{as_written, expression, message, statement};
use super::types;
use crate::ast::{
    AccessModifier, AttachedComment, ClassBody, ClassDeclaration, CodeBody, Delimiters, Member,
    MessagePattern, MethodDeclaration, Module, ObjectLiteral, Parameter, SlotDeclaration,
    SlotMutability, SuperclassClause, SuperclassPrefix, SuperclassReceiver,
};
use crate::positions::holds_a_comment;

/// One indentation level.
const LEVEL: u32 = 2;
/// A continuation line: a broken class header, method pattern or `<:` chain.
const CONTINUATION: u32 = 4;

/// The prologue as written, each part on its own line, then the root class.
pub(super) fn module(dialect: Dialect, module: &Module) -> Document {
    let mut tokens = OwnTokens::new(&module.comments);
    let mut parts = Vec::new();
    let mut prologue = false;
    if let Some(language_id) = &module.language_id {
        parts.push(tokens.next());
        parts.push(text(&language_id.name));
        prologue = true;
    }
    if let Some(category) = &module.category {
        parts.push(tokens.next());
        if prologue {
            parts.push(hard_line());
        }
        parts.push(as_written(&category.text));
        prologue = true;
    }
    parts.push(tokens.end());
    let class = &module.root_class;
    let line_break = if prologue { hard_line() } else { text("") };
    parts.push(on_its_line(
        &class.comments,
        line_break,
        class_declaration(dialect, class),
    ));
    concat(parts)
}

/// A class without the comments leading and trailing it, which the side or
/// module it stands in writes around its line.
fn class_declaration(dialect: Dialect, class: &ClassDeclaration) -> Document {
    let mut tokens = OwnTokens::new(&class.comments);
    let mut parts = vec![class_header(dialect, class, &mut tokens)];
    let instance_side = &class.instance_side;
    if instance_side.delimiters.is_none() {
        // A mixin application ended by `.` has no body at all.
        parts.push(text("."));
        return concat(parts);
    }
    parts.push(sides(
        dialect,
        instance_side,
        class.class_side.as_ref(),
        &mut tokens,
    ));
    parts.push(tokens.end());
    concat(parts)
}

/// A class's or an object literal's instance side, then its class side
/// after `:`, an empty class side, which carries nothing, dropped.
fn sides(
    dialect: Dialect,
    instance_side: &ClassBody,
    class_side: Option<&ClassBody>,
    tokens: &mut OwnTokens,
) -> Document {
    let mut parts = vec![
        text(" "),
        before(&instance_side.comments),
        instance_side_body(dialect, instance_side),
        after(&instance_side.comments),
    ];
    tokens.child();
    if let Some(class_side) = class_side
        .filter(|class_side| !class_side.members.is_empty() || !class_side.comments.is_empty())
    {
        parts.push(tokens.next());
        parts.push(text(" : "));
        parts.push(before(&class_side.comments));
        let mut side_tokens = OwnTokens::new(&class_side.comments);
        // The side's `(`.
        side_tokens.next();
        parts.push(members(dialect, &class_side.members, &mut side_tokens));
        parts.push(after(&class_side.comments));
        tokens.child();
    }
    concat(parts)
}

/// NewspeakNext's object literal, `object [extends superclass [with
/// mixin …]] { … } [: { … }]`, on the expression's own tokens
/// (`r[syntax.next.object-literal]`). `format` never meets one, since
/// `parse` refuses it (`r[syntax.gap.object-literal]`); a tree that holds
/// one prints as its class declaration would after the name.
pub(super) fn object_literal(
    dialect: Dialect,
    literal: &ObjectLiteral,
    tokens: &mut OwnTokens,
) -> Document {
    let mut parts = vec![tokens.next(), text("object")];
    if let Some(superclass) = &literal.superclass {
        parts.push(tokens.next());
        parts.push(text(" extends "));
        parts.push(clause(dialect, superclass));
        tokens.child();
        for mixin in &literal.mixin_applications {
            parts.push(tokens.next());
            parts.push(text(" with "));
            parts.push(clause(dialect, mixin));
            tokens.child();
        }
    }
    parts.push(sides(
        dialect,
        &literal.body,
        literal.class_side.as_ref(),
        tokens,
    ));
    concat(parts)
}

/// `[access] class Name [type parameters] [factory] = [superclass] [<: …]`,
/// in NewspeakNext `… [factory] [extends superclass [with …]]`, broken
/// outside in: in the first of three layouts whose first line fits
/// -- all on one line; broken before `=`; every factory keyword on its own
/// line as well -- and, once broken before `=`, the `<:` chain on the `=`
/// line while that fits, else before each `<:`.
fn class_header(dialect: Dialect, class: &ClassDeclaration, tokens: &mut OwnTokens) -> Document {
    let mut lead = Vec::new();
    if let Some(access) = class.access {
        lead.push(tokens.next());
        lead.push(text(access_word(access)));
    }
    lead.push(tokens.next());
    lead.push(text(if class.access.is_some() {
        " class"
    } else {
        "class"
    }));
    lead.push(tokens.next());
    lead.push(text(format!(" {}", class.name.name)));
    if let Some(type_parameters) = &class.type_parameters {
        lead.push(types::type_parameters(dialect, type_parameters, tokens));
    }
    let factory = match &class.factory {
        Some(pattern) => {
            let (before_first, parts) = pattern_parts(dialect, pattern, tokens, true);
            lead.push(before_first);
            parts
        }
        None => Vec::new(),
    };
    let mut tail = Vec::new();
    if let Some(return_type) = &class.factory_return_type {
        tail.push(tokens.next());
        tail.push(text(return_arrow(dialect)));
        tail.push(types::annotation(dialect, return_type, tokens, ""));
    }
    if let Some(where_clause) = &class.factory_where_clause {
        tail.push(types::where_clause(dialect, where_clause, tokens));
    }
    // NewspeakNext writes no `=`, and `extends` only before a superclass
    // clause (`r[syntax.next.class-declaration]`): without one the
    // header ends at its pattern.
    let inherits = dialect == Dialect::Newspeak3 || class.superclass.is_some();
    if inherits {
        tail.push(tokens.next());
    }
    let lead = Rc::new(concat(lead));
    let factory: Vec<Rc<Document>> = factory.into_iter().map(Rc::new).collect();
    let tail = Rc::new(concat(tail));
    let equals_superclass = Rc::new(equals_superclass(dialect, class, tokens));
    let shared = |document: &Rc<Document>| Document::Shared(Rc::clone(document));
    // What follows the pattern on its own line: ` = …` or ` extends …`.
    let inheritance = |separator: Document| {
        if inherits {
            concat(vec![separator, shared(&equals_superclass)])
        } else {
            text("")
        }
    };

    let mut pattern_line = vec![shared(&lead)];
    for part in &factory {
        pattern_line.push(text(" "));
        pattern_line.push(shared(part));
    }
    pattern_line.push(shared(&tail));
    let pattern_line = Rc::new(concat(pattern_line));

    let one_line = concat(vec![shared(&pattern_line), inheritance(text(" "))]);
    let mut alternatives = vec![one_line];
    if inherits {
        alternatives.push(concat(vec![
            shared(&pattern_line),
            indent(CONTINUATION, inheritance(hard_line())),
        ]));
    }
    if matches!(class.factory, Some(MessagePattern::Keyword { .. })) {
        let mut keywords = Vec::new();
        for part in &factory {
            keywords.push(hard_line());
            keywords.push(shared(part));
        }
        keywords.push(shared(&tail));
        keywords.push(inheritance(hard_line()));
        alternatives.push(concat(vec![
            shared(&lead),
            indent(CONTINUATION, concat(keywords)),
        ]));
    }
    Document::Choice(alternatives)
}

/// `= [superclass] [<: mixin …]`, in NewspeakNext `extends superclass
/// [with mixin …]`, the `=` or `extends` counted already. The `<:` chain is
/// the outer level: it stays on the `=` line when all of it fits there, else
/// every `<:` starts a line of its own, and only then is a clause's message
/// that is still too long for its line broken.
fn equals_superclass(
    dialect: Dialect,
    class: &ClassDeclaration,
    tokens: &mut OwnTokens,
) -> Document {
    // NewspeakNext's words for Newspeak3's `=` and `<:`
    // (`r[syntax.next.inheritance-clause]`,
    // `r[syntax.next.mixin-application]`).
    let (equals, mixin_operator) = match dialect {
        Dialect::Newspeak3 => ("=", "<: "),
        Dialect::NewspeakNext => ("extends", "with "),
    };
    let mut parts = vec![text(equals)];
    if let Some(superclass) = &class.superclass {
        parts.push(text(" "));
        parts.push(clause(dialect, superclass));
        tokens.child();
    }
    if class.mixin_applications.is_empty() {
        return concat(parts);
    }
    let mut links = Vec::new();
    for mixin in &class.mixin_applications {
        let comments = tokens.next();
        let written = Rc::new(concat(vec![text(mixin_operator), clause(dialect, mixin)]));
        links.push((Rc::new(comments), written));
        tokens.child();
    }
    let shared = |document: &Rc<Document>| Document::Shared(Rc::clone(document));
    let mut on_the_line = Vec::new();
    let mut broken = Vec::new();
    for (comments, written) in &links {
        on_the_line.extend([shared(comments), line(), shared(written)]);
        broken.extend([shared(comments), hard_line(), shared(written)]);
    }
    let head = Rc::new(concat(parts));
    // Measured flat, the first alternative is the whole `=` line; a comment
    // that forces a break still breaks its group, which then reads as the
    // second.
    Document::Choice(vec![
        concat(vec![shared(&head), group(concat(on_the_line))]),
        concat(vec![shared(&head), concat(broken)]),
    ])
}

/// A superclass or mixin clause with its comments.
fn clause(dialect: Dialect, clause: &SuperclassClause) -> Document {
    concat(vec![
        before(&clause.comments),
        superclass_clause(dialect, clause),
        after(&clause.comments),
    ])
}

/// `[self | super | outer Name] Receiver [message]`.
fn superclass_clause(dialect: Dialect, clause: &SuperclassClause) -> Document {
    let mut tokens = OwnTokens::new(&clause.comments);
    let mut parts = Vec::new();
    let mut separator = "";
    if let SuperclassReceiver::Parenthesized {
        expression: receiver,
        ..
    } = &clause.receiver
    {
        // Its parentheses are the expression's own
        // (`r[syntax.next.inheritance-clause.parenthesized]`).
        parts.push(expression(dialect, receiver));
        tokens.child();
        separator = " ";
    }
    match clause.prefix() {
        Some(SuperclassPrefix::SelfPrefix) => {
            parts.push(tokens.next());
            parts.push(text("self"));
            separator = " ";
        }
        Some(SuperclassPrefix::SuperPrefix) => {
            parts.push(tokens.next());
            parts.push(text("super"));
            separator = " ";
        }
        Some(SuperclassPrefix::Outer(name)) => {
            parts.push(tokens.next());
            parts.push(text("outer"));
            parts.push(tokens.next());
            parts.push(text(format!(" {}", name.name)));
            separator = " ";
        }
        None => {}
    }
    parts.push(tokens.next());
    parts.push(text(format!("{separator}{}", clause.name().name)));
    if let Some(type_arguments) = &clause.receiver_type_arguments {
        parts.push(types::type_arguments(dialect, type_arguments, &mut tokens));
    }
    for sent in &clause.messages {
        parts.push(text(" "));
        parts.push(message(dialect, sent));
        tokens.child();
    }
    parts.push(tokens.end());
    concat(parts)
}

/// The header's `( … )` and the members' `( … )` of an instance side: the
/// slots, then the initializer expressions, one per line; `()` when it has
/// neither.
fn instance_side_body(dialect: Dialect, side: &ClassBody) -> Document {
    let mut tokens = OwnTokens::new(&side.comments);
    tokens.on_own_lines(true);
    let mut inner = Vec::new();
    // The header's `(`.
    tokens.next();
    let bars_kept =
        !side.header_slots.is_empty() || holds_a_comment(side.slot_delimiters, &side.comments);
    if bars_kept {
        let bars = bars_of(&side.header_slots, side.slot_delimiters);
        inner.push(tokens.next());
        inner.push(hard_line());
        inner.push(text("|"));
        inner.push(later_bars(dialect, bars, &mut tokens));
        let mut slots = Vec::new();
        for each in &side.header_slots {
            slots.push(on_its_line(
                &each.comments,
                hard_line(),
                concat(vec![slot(dialect, each), text(".")]),
            ));
            tokens.child();
        }
        // The comments before the closing delimiter's first bar close the
        // slots, one level in.
        slots.push(tokens.next());
        inner.push(indent(LEVEL, concat(slots)));
        inner.push(hard_line());
        inner.push(text("|"));
        inner.push(later_bars(dialect, bars, &mut tokens));
    }
    for each in &side.initializer_expressions {
        inner.push(on_its_line(
            &each.comments,
            hard_line(),
            concat(vec![statement(dialect, each), text(".")]),
        ));
        tokens.child();
    }
    inner.push(tokens.next());
    let header = opened_up(dialect, inner);
    tokens.on_own_lines(false);
    // Between the header's `)` and the members' `(`.
    let between = tokens.next();
    concat(vec![
        header,
        between,
        text(" "),
        members(dialect, &side.members, &mut tokens),
    ])
}

/// One side's members in `( … )`, a blank line between each two; `()` when
/// it has none. `tokens` have counted the side's `(`.
fn members(dialect: Dialect, members: &[Member], tokens: &mut OwnTokens) -> Document {
    tokens.on_own_lines(true);
    let mut inner = Vec::new();
    for (index, each) in members.iter().enumerate() {
        let line_break = if index > 0 {
            concat(vec![hard_line(), hard_line()])
        } else {
            hard_line()
        };
        inner.push(on_its_line(
            member_comments(each),
            line_break,
            member(dialect, each),
        ));
        tokens.child();
    }
    inner.push(tokens.next());
    tokens.on_own_lines(false);
    opened_up(dialect, inner)
}

/// `inner` between `(` and `)`, one level in, or `()` when it is empty;
/// between `{` and `}` in NewspeakNext.
fn opened_up(dialect: Dialect, inner: Vec<Document>) -> Document {
    let body = dialect.brackets().body;
    if inner.iter().all(is_empty) {
        return text(format!("{}{}", body.open_text, body.close_text));
    }
    concat(vec![
        text(body.open_text),
        indent(LEVEL, concat(inner)),
        hard_line(),
        text(body.close_text),
    ])
}

/// Whether `document` writes nothing at all.
fn is_empty(document: &Document) -> bool {
    let mut pending = vec![document];
    while let Some(document) = pending.pop() {
        match document {
            Document::Concat(parts) => pending.extend(parts),
            Document::Text(content) if content.is_empty() => {}
            _ => return false,
        }
    }
    true
}

fn member_comments(member: &Member) -> &[AttachedComment] {
    match member {
        Member::Class(class) => &class.comments,
        Member::LazySlot(lazy_slot) => &lazy_slot.comments,
        Member::Method(method) => &method.comments,
    }
}

/// A member without the comments leading and trailing it.
fn member(dialect: Dialect, member: &Member) -> Document {
    match member {
        Member::Class(class) => class_declaration(dialect, class),
        Member::LazySlot(lazy_slot) => concat(vec![slot(dialect, lazy_slot), text(".")]),
        Member::Method(method) => method_declaration(dialect, method),
    }
}

/// `[access] pattern [^<Type>] = (` on one line when it fits, `[access]
/// method pattern [-> <Type>] {` in NewspeakNext, the word after the access
/// modifier and no `=` (`r[syntax.next.method]`); otherwise every keyword
/// after the first on its own continuation line.
fn method_declaration(dialect: Dialect, method: &MethodDeclaration) -> Document {
    let mut tokens = OwnTokens::new(&method.comments);
    let mut first = Vec::new();
    if let Some(access) = method.access {
        first.push(tokens.next());
        first.push(text(access_word(access)));
        first.push(text(" "));
    }
    let word = dialect == Dialect::NewspeakNext;
    if word {
        first.push(tokens.next());
        first.push(text("method"));
        first.push(text(" "));
    }
    let (before_first, parts) = pattern_parts(dialect, &method.pattern, &mut tokens, false);
    // The comments before the pattern follow the access modifier or the
    // word, before the space.
    if method.access.is_some() || word {
        first.insert(first.len() - 1, before_first);
    } else {
        first.push(before_first);
    }
    let mut rest = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        if index == 0 {
            first.push(part);
        } else {
            rest.push(line());
            rest.push(part);
        }
    }
    let mut tail = Vec::new();
    if let Some(return_type) = &method.return_type {
        tail.push(tokens.next());
        tail.push(text(return_arrow(dialect)));
        tail.push(types::annotation(dialect, return_type, &mut tokens, ""));
    }
    if let Some(where_clause) = &method.where_clause {
        tail.push(types::where_clause(dialect, where_clause, &mut tokens));
    }
    if dialect.brackets().equals_before_body {
        tail.push(tokens.next());
        tail.push(text(" ="));
    }
    tail.push(tokens.next());
    tail.push(text(" "));
    concat(vec![
        group(concat(vec![
            concat(first),
            indent(CONTINUATION, concat(rest)),
            concat(tail),
        ])),
        method_body(dialect, &method.body, &mut tokens),
    ])
}

/// A method's `( … )`, always opened up: the temporaries between their
/// bars, then one statement per line, each with its period; `()` when it
/// holds nothing. `tokens` are the method's, its `(` counted.
fn method_body(dialect: Dialect, body: &CodeBody, tokens: &mut OwnTokens) -> Document {
    let lines = code_body(dialect, body, false);
    let mut inner = vec![lines.ending_the_line_before, lines.lines];
    if !lines.empty {
        tokens.child();
    }
    tokens.on_own_lines(true);
    inner.push(tokens.next());
    tokens.on_own_lines(false);
    opened_up(dialect, inner)
}

/// A code body laid out one line per element.
pub(super) struct BodyLines {
    /// The comments leading the body that ended the line before it.
    pub(super) ending_the_line_before: Document,
    /// The temporaries and statements, every one after a line break but
    /// the first of a block's, and the comments among and after them.
    pub(super) lines: Document,
    /// The body has no token.
    pub(super) empty: bool,
}

/// `body`'s lines: in a method, each statement after a line break and with
/// its period; in a block, the first written where the block puts it and
/// the last with a period only when the block breaks (rule 6).
pub(super) fn code_body(dialect: Dialect, body: &CodeBody, in_block: bool) -> BodyLines {
    let mut tokens = OwnTokens::new(&body.comments);
    tokens.on_own_lines(true);
    let bars_kept = !body.temporaries.is_empty()
        || holds_a_comment(body.temporaries_delimiters, &body.comments);
    let empty = !bars_kept && body.statements.is_empty();
    let mut lines = Vec::new();
    // A block puts its first line where it opens; a method's starts after
    // a line break, the body's leading comments after that.
    if !in_block && !empty {
        lines.push(hard_line());
    }
    lines.push(leading_on_its_line(&body.comments));
    let mut written = false;
    if bars_kept {
        let bars = bars_of(&body.temporaries, body.temporaries_delimiters);
        lines.push(slot_delimiter(1, &mut tokens));
        lines.push(later_bars(dialect, bars, &mut tokens));
        let mut temporaries = Vec::new();
        for each in &body.temporaries {
            temporaries.push(on_its_line(
                &each.comments,
                hard_line(),
                temporary(dialect, each),
            ));
            tokens.child();
        }
        temporaries.push(tokens.next());
        lines.push(indent(LEVEL, concat(temporaries)));
        lines.push(hard_line());
        lines.push(text("|"));
        lines.push(later_bars(dialect, bars, &mut tokens));
        written = true;
    }
    let count = body.statements.len();
    for (index, each) in body.statements.iter().enumerate() {
        let period = if in_block && index + 1 == count {
            Document::IfBreak {
                broken: ".".to_string(),
                flat: String::new(),
            }
        } else {
            text(".")
        };
        let line_break = if written { hard_line() } else { text("") };
        lines.push(on_its_line(
            &each.comments,
            line_break,
            concat(vec![statement(dialect, each), period]),
        ));
        tokens.child();
        written = true;
    }
    lines.push(tokens.end());
    lines.push(after(&body.comments));
    BodyLines {
        ending_the_line_before: before_line_break(&body.comments),
        lines: concat(lines),
        empty,
    }
}

/// The parts of a pattern a broken header puts on lines of their own: each
/// keyword with its parameter, or the whole of a unary or binary pattern;
/// and before them, the comments that precede the pattern's first token.
/// The comments before a later part's first token close the part before;
/// `first_part_indented`: the layout puts the first part at the
/// continuation indent too (a factory broken at every keyword).
fn pattern_parts(
    dialect: Dialect,
    pattern: &MessagePattern,
    tokens: &mut OwnTokens,
    first_part_indented: bool,
) -> (Document, Vec<Document>) {
    let before_first = tokens.next();
    let parts = match pattern {
        MessagePattern::Unary {
            selector,
            type_parameters,
        } => {
            let mut part = vec![text(&selector.name)];
            if let Some(type_parameters) = type_parameters {
                part.push(types::type_parameters(dialect, type_parameters, tokens));
            }
            vec![concat(part)]
        }
        MessagePattern::Binary {
            selector,
            parameter: argument,
        } => {
            let mut part = vec![text(&selector.name)];
            part.push(parameter(dialect, argument, tokens, " "));
            vec![concat(part)]
        }
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            let mut written: Vec<Vec<Document>> = Vec::new();
            for (index, part) in parts.iter().enumerate() {
                if index > 0 {
                    let mut before_keyword = tokens.next();
                    // A comment on a line of its own there stands at the
                    // continuation indent, as the keywords after the first do.
                    if index == 1 && !first_part_indented {
                        before_keyword = indent(CONTINUATION, before_keyword);
                    }
                    if let Some(previous) = written.last_mut() {
                        previous.push(before_keyword);
                    }
                }
                let keyword = match (index, type_arguments) {
                    // A generic keyword: its name, its type arguments and
                    // its `:`, each an own token.
                    (0, Some(arguments)) => concat(vec![
                        text(&part.keyword.name),
                        types::type_arguments(dialect, arguments, tokens),
                        tokens.next(),
                        text(":"),
                    ]),
                    _ => text(format!("{}:", part.keyword.name)),
                };
                written.push(vec![
                    keyword,
                    parameter(dialect, &part.parameter, tokens, " "),
                ]);
            }
            written.into_iter().map(concat).collect()
        }
    };
    (before_first, parts)
}

/// A parameter after `separator`, its name and its type counted in
/// `tokens`.
pub(super) fn parameter(
    dialect: Dialect,
    parameter: &Parameter,
    tokens: &mut OwnTokens,
    separator: &str,
) -> Document {
    let mut parts = vec![
        tokens.next(),
        text(format!("{separator}{}", parameter.name.name)),
    ];
    if let Some(type_annotation) = &parameter.type_annotation {
        parts.push(types::annotation(dialect, type_annotation, tokens, " "));
    }
    concat(parts)
}

/// A slot without its period: `[lazy] [access] name [<Type>] [= value]`.
pub(super) fn slot(dialect: Dialect, slot: &SlotDeclaration) -> Document {
    let mut tokens = OwnTokens::new(&slot.comments);
    let mut words = Vec::new();
    match (slot.lazy, slot.access_before_lazy) {
        (true, true) => {
            words.extend(slot.access.map(access_word));
            words.push("lazy");
        }
        (true, false) => {
            words.push("lazy");
            words.extend(slot.access.map(access_word));
        }
        (false, _) => words.extend(slot.access.map(access_word)),
    }
    words.push(&slot.name.name);
    let mut parts = Vec::new();
    for (index, word) in words.iter().enumerate() {
        parts.push(tokens.next());
        parts.push(text(if index == 0 {
            (*word).to_string()
        } else {
            format!(" {word}")
        }));
    }
    if let Some(type_annotation) = &slot.type_annotation {
        parts.push(types::annotation(
            dialect,
            type_annotation,
            &mut tokens,
            " ",
        ));
    }
    let assignment = match slot.mutability {
        SlotMutability::Immutable => Some(" ="),
        SlotMutability::MutableInitialized => Some(" ::="),
        SlotMutability::MutableBare => None,
    };
    if let (Some(assignment), Some(initializer)) = (assignment, &slot.initializer) {
        parts.push(tokens.next());
        parts.push(text(format!("{assignment} ")));
        parts.push(expression(dialect, initializer));
        tokens.child();
    }
    parts.push(tokens.end());
    concat(parts)
}

/// A temporary: a bare one has no period, an initialized one needs it.
pub(super) fn temporary(dialect: Dialect, temporary: &SlotDeclaration) -> Document {
    if temporary.initializer.is_some() {
        concat(vec![slot(dialect, temporary), text(".")])
    } else {
        slot(dialect, temporary)
    }
}

/// How many own tokens `class`'s header counts in `dialect` before its
/// `=` -- NewspeakNext's `extends`, or the instance side where it has no
/// superclass clause --, as `class_header` counts them: the converter
/// moves the comments after that point where the dialects count the
/// `=` differently (`crate::convert`).
pub(crate) fn class_tokens_before_inheritance(dialect: Dialect, class: &ClassDeclaration) -> u32 {
    let mut tokens = OwnTokens::new(&[]);
    if class.access.is_some() {
        tokens.next();
    }
    // `class` and the name.
    tokens.next();
    tokens.next();
    if let Some(type_parameters) = &class.type_parameters {
        types::type_parameters(dialect, type_parameters, &mut tokens);
    }
    if let Some(pattern) = &class.factory {
        pattern_parts(dialect, pattern, &mut tokens, true);
    }
    if let Some(return_type) = &class.factory_return_type {
        tokens.next();
        types::annotation(dialect, return_type, &mut tokens, "");
    }
    if let Some(where_clause) = &class.factory_where_clause {
        types::where_clause(dialect, where_clause, &mut tokens);
    }
    tokens.count()
}

/// How many own tokens `method` counts in `dialect` before its body --
/// Newspeak3's `=`, NewspeakNext's `{` --, as `method_declaration` counts
/// them, NewspeakNext's word `method` among them: the converter moves
/// the comments after that point, where the dialects count the word and
/// the `=` differently (`crate::convert`).
pub(crate) fn method_tokens_before_body(dialect: Dialect, method: &MethodDeclaration) -> u32 {
    let mut tokens = OwnTokens::new(&[]);
    if method.access.is_some() {
        tokens.next();
    }
    if dialect == Dialect::NewspeakNext {
        tokens.next();
    }
    pattern_parts(dialect, &method.pattern, &mut tokens, false);
    if let Some(return_type) = &method.return_type {
        tokens.next();
        types::annotation(dialect, return_type, &mut tokens, "");
    }
    if let Some(where_clause) = &method.where_clause {
        types::where_clause(dialect, where_clause, &mut tokens);
    }
    tokens.count()
}

/// Whether a slot section or temporaries of `slots` between `delimiters`
/// is written by the printer, and with two bars on each side: it is kept
/// -- it declares a slot or holds a comment -- and simultaneous. Only
/// then does Newspeak3 count four bars where NewspeakNext counts two
/// tokens `||` (`r[syntax.vertical-bar]`, `r[syntax.next.vertical-bar]`).
pub(crate) fn kept_simultaneous_section(
    slots: &[SlotDeclaration],
    delimiters: Option<Delimiters>,
    comments: &[AttachedComment],
) -> bool {
    let kept = !slots.is_empty() || holds_a_comment(delimiters, comments);
    kept && bars_of(slots, delimiters) == 2
}

/// How many bars delimit a slot section on each side: two for a
/// simultaneous one, else one. An empty section kept for the comment it
/// holds has no slot to say which it is; its opening delimiter tells, a
/// simultaneous one's spanning both its bars (`r[syntax.vertical-bar]`).
fn bars_of(slots: &[SlotDeclaration], delimiters: Option<Delimiters>) -> usize {
    let simultaneous = if slots.is_empty() {
        delimiters.is_some_and(|delimiters| delimiters.open.end - delimiters.open.start > 1)
    } else {
        slots.iter().any(|each| each.simultaneous)
    };
    if simultaneous { 2 } else { 1 }
}

/// A slot section's opening or closing delimiter, `bars` bars each one of
/// `tokens`, the comments counted before each written before it: a
/// simultaneous section's two print as `||`, however written, and a
/// comment between them on a line of its own between them.
fn slot_delimiter(bars: usize, tokens: &mut OwnTokens) -> Document {
    let mut parts = Vec::new();
    for _ in 0..bars {
        parts.push(tokens.next());
        parts.push(text("|"));
    }
    concat(parts)
}

/// The bars of a slot section's delimiter after its first, whose token
/// is counted with that bar: in Newspeak3 each its own token, as the
/// parser splits a `||` (`r[syntax.vertical-bar]`); NewspeakNext's
/// simultaneous delimiter is the one token `||`, its second bar counted
/// with its first (`r[syntax.next.vertical-bar]`).
fn later_bars(dialect: Dialect, bars: usize, tokens: &mut OwnTokens) -> Document {
    if dialect.splits_double_bar() {
        slot_delimiter(bars - 1, tokens)
    } else {
        text("|".repeat(bars - 1))
    }
}

fn access_word(access: AccessModifier) -> &'static str {
    match access {
        AccessModifier::Public => "public",
        AccessModifier::Protected => "protected",
        AccessModifier::Private => "private",
    }
}

/// What stands before a return type: Newspeak3's ` ^`, touching the
/// type, and NewspeakNext's arrow, ` -> ` (`r[syntax.next.return-type]`).
fn return_arrow(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Newspeak3 => " ^",
        Dialect::NewspeakNext => " -> ",
    }
}
