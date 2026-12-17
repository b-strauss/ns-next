//! The abstract syntax of a module or a code body as JSON, for the formal
//! model's differential run, which compares `ns-syntax`'s parser with the
//! model's reference parser on it (`docs/design/formal-model.md`, "The
//! abstract syntax as JSON").
//!
//! The abstract syntax is `ns-syntax`'s AST without layout: spans,
//! comments, delimiters, parentheses and the other fields that say only
//! how a source was written are left out. A chain of messages is one send
//! with its messages in a list, taken from `Send::receiver_chain` -- never
//! by recursing along a receiver, since a chain is as long as the source
//! and every length is valid Newspeak -- and the implicit receiver is
//! `null`. `outer`, which the AST sends its class's name as a unary
//! message, is an expression of its own with the name, as the book's
//! `outerSend` derives it. Every literal holds its value beside its text,
//! a number's read by the runtime's reader, since the AST keeps a
//! number's text alone.
//!
//! The JSON is written as the model's `Json.compress` writes it, so that
//! the model's `FromJson` and `ToJson` reproduce a line byte for byte: an
//! object's keys in ascending order, no whitespace, and a string's `"`,
//! `\`, line feed and carriage return escaped as `\"`, `\\`, `\n` and
//! `\r`, every other character below U+0020 as `\u00xx` in lowercase
//! hexadecimal, every other character as it is.

use ns_runtime::number_literal::{NumberLiteral, read_number_literal};
use ns_syntax::ast::{
    AccessModifier, ClassBody, ClassDeclaration, CodeBody, Dialect, Expression, ExpressionKind,
    InferenceExpression, Interpolation, InterpolationPart, Literal, Member, MessagePattern,
    MessageSend, MethodDeclaration, Module, Parameter, Pattern, PatternBody, PatternLiteral,
    PatternValue, Selector, SlotDeclaration, SlotMutability, Statement, StatementKind,
    SuperclassClause, SuperclassPrefix, SuperclassReceiver, TypeAnnotation, TypeArguments,
    TypeExpression, TypeExpressionKind, TypeOperator, TypeParameterForm, TypeParameters,
    TypePrimary, WhereClause,
};
use serde_json::{Map, Value, json};

/// What a file holds: a module, or a code body standing alone in a
/// dialect (`ns_syntax::parse_code_body`).
#[derive(Clone, Copy)]
pub enum Reading {
    Module,
    CodeBody(Dialect),
}

/// The dialect a name on the command line names: `Newspeak3` or
/// `NewspeakNext`.
pub fn dialect_named(name: &str) -> Option<Dialect> {
    Dialect::of_language_id(name)
}

/// The line `ns-next-analyzer dump-syntax` prints for `text`, read as
/// `reading`, from the file `file`: `{"dialect", "file", "syntax"}` for
/// an accepted text, `{"file", "refusal": {"rule"}}` for a refused one,
/// the rule the first diagnostic names -- the lexer's first where it
/// refuses the text, the parser's first in the reference parser's order
/// otherwise (`ns_syntax::parse`). Positions are not compared, so none
/// is written. A code body's line names its dialect whether it is
/// accepted or refused; a module's line carries `editor`, what
/// `ns_syntax::parse_for_editor` answered for the same text
/// (`editor_verdict`), so that a line is a module's exactly where it has
/// one.
pub fn dump(text: &str, file: &str, reading: Reading) -> String {
    let line = match reading {
        Reading::Module => {
            let parsed = ns_syntax::parse(text);
            let editor = editor_verdict(text, parsed.as_ref().ok());
            match parsed {
                Ok(module) => json!({
                    "dialect": dialect_json(module.dialect),
                    "editor": editor,
                    "file": file,
                    "syntax": module_json(&module),
                }),
                Err(diagnostics) => json!({
                    "editor": editor,
                    "file": file,
                    "refusal": refusal_json(&diagnostics),
                }),
            }
        }
        Reading::CodeBody(dialect) => match ns_syntax::parse_code_body(text, dialect) {
            Ok(body) => json!({
                "dialect": dialect_json(dialect),
                "file": file,
                "syntax": code_body_json(&body),
            }),
            Err(diagnostics) => json!({
                "dialect": dialect_json(dialect),
                "file": file,
                "refusal": refusal_json(&diagnostics),
            }),
        },
    };
    compress(&line)
}

/// A refusal: the rule its first diagnostic names, the one the reference
/// parser's refusal names (`r[syntax.peg]`). A refusal without a
/// diagnostic is a defect of `ns-syntax`, and the dump stops on it rather
/// than write a rule the comparison could agree with by chance.
fn refusal_json(diagnostics: &[ns_syntax::Diagnostic]) -> Value {
    let Some(first) = diagnostics.first() else {
        panic!("ns-syntax refused a text without a diagnostic");
    };
    json!({ "rule": first.rule })
}

/// What `ns_syntax::parse_for_editor` answers for `text`, beside what
/// `ns_syntax::parse` answered, `parsed`, the module where it accepted
/// the text -- the two properties the formal model holds the editor's
/// recovery to (`docs/design/formal-model.md`, decision 16): `"errors"`
/// where it reports at least one error, which a refused text must get;
/// `"same"` where it reports none and answers exactly `parse`'s module,
/// which an accepted text must get; `"neither"` otherwise, which no text
/// may get.
pub fn editor_verdict(text: &str, parsed: Option<&Module>) -> &'static str {
    let editor = ns_syntax::parse_for_editor(text);
    if editor
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == ns_syntax::Severity::Error)
    {
        "errors"
    } else if parsed == Some(&editor.module) {
        "same"
    } else {
        "neither"
    }
}

/// `value` written as the model's `Json.compress` writes it.
pub fn compress(value: &Value) -> String {
    let mut output = String::new();
    write_value(value, &mut output);
    output
}

fn write_value(value: &Value, output: &mut String) {
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(true) => output.push_str("true"),
        Value::Bool(false) => output.push_str("false"),
        Value::Number(number) => output.push_str(&number.to_string()),
        Value::String(text) => write_string(text, output),
        Value::Array(elements) => {
            output.push('[');
            for (index, element) in elements.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_value(element, output);
            }
            output.push(']');
        }
        Value::Object(fields) => {
            // The model's objects are ordered maps, whose keys come out in
            // ascending order whatever order this map keeps them in.
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            output.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_string(key, output);
                output.push(':');
                write_value(&fields[key], output);
            }
            output.push('}');
        }
    }
}

fn write_string(text: &str, output: &mut String) {
    const HEXADECIMAL: &[u8; 16] = b"0123456789abcdef";
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            control if u32::from(control) < 0x20 => {
                let code = u32::from(control) as usize;
                output.push_str("\\u00");
                output.push(char::from(HEXADECIMAL[code / 16]));
                output.push(char::from(HEXADECIMAL[code % 16]));
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

/// An object whose `"kind"` names the variant, beside its fields.
fn variant(kind: &str, fields: Vec<(&str, Value)>) -> Value {
    let mut object = Map::new();
    object.insert("kind".to_string(), Value::String(kind.to_string()));
    for (name, value) in fields {
        object.insert(name.to_string(), value);
    }
    Value::Object(object)
}

fn optional<T>(value: Option<&T>, encode: impl Fn(&T) -> Value) -> Value {
    value.map_or(Value::Null, encode)
}

/// A dialect as the language id that selects it, the spelling both dumps
/// write.
pub(crate) fn dialect_json(dialect: Dialect) -> Value {
    Value::String(
        match dialect {
            Dialect::Newspeak3 => "Newspeak3",
            Dialect::NewspeakNext => "NewspeakNext",
        }
        .to_string(),
    )
}

/// A module (`r[syntax.compilation-unit]`): its language id, dialect,
/// category as written and class.
pub fn module_json(module: &Module) -> Value {
    json!({
        "language_id": optional(module.language_id.as_ref(), |id| json!(id.name)),
        "dialect": dialect_json(module.dialect),
        "category": optional(module.category.as_ref(), |category| json!(category.text)),
        "root_class": class_declaration_json(&module.root_class),
    })
}

fn access_json(access: Option<AccessModifier>) -> Value {
    match access {
        None => Value::Null,
        Some(AccessModifier::Public) => json!("Public"),
        Some(AccessModifier::Protected) => json!("Protected"),
        Some(AccessModifier::Private) => json!("Private"),
    }
}

fn class_declaration_json(declaration: &ClassDeclaration) -> Value {
    json!({
        "access": access_json(declaration.access),
        "name": declaration.name.name,
        "type_parameters": optional(declaration.type_parameters.as_ref(), type_parameters_json),
        "factory": optional(declaration.factory.as_ref(), message_pattern_json),
        "factory_return_type": optional(declaration.factory_return_type.as_ref(), annotation_json),
        "factory_where_clause":
            optional(declaration.factory_where_clause.as_ref(), where_clause_json),
        "superclass": optional(declaration.superclass.as_ref(), inheritance_clause_json),
        "mixin_applications":
            declaration.mixin_applications.iter().map(inheritance_clause_json).collect::<Vec<_>>(),
        "instance_side": class_body_json(&declaration.instance_side),
        // An empty class side `: ()` and an absent one are the same
        // program (`r[semantics.class-side]`; formal-model.md, decision
        // 44): the AST keeps the first as written, for the comments inside
        // it, and the abstract syntax reads it as absent.
        "class_side": optional(
            declaration
                .class_side
                .as_ref()
                .filter(|side| !side.members.is_empty()),
            class_body_json
        ),
    })
}

fn class_body_json(body: &ClassBody) -> Value {
    json!({
        "header_slots": body.header_slots.iter().map(slot_json).collect::<Vec<_>>(),
        "initializer_expressions":
            body.initializer_expressions.iter().map(statement_expression_json).collect::<Vec<_>>(),
        "members": body.members.iter().map(member_json).collect::<Vec<_>>(),
    })
}

/// A header's initializer expression, which the AST keeps as a statement.
/// The book's `initExprs` holds expressions, no return
/// (`r[syntax.class-header]`), and the abstract syntax has no place for
/// one: the parser refuses a `^` there, and the dump stops on a return
/// it meets rather than write its expression alone, which would hide the
/// `^` from the comparison.
fn statement_expression_json(statement: &Statement) -> Value {
    match &statement.kind {
        StatementKind::Expression(expression) => expression_json(expression),
        StatementKind::Return(_) => {
            panic!("a class header's initializer expression is a return, which no module derives")
        }
    }
}

fn member_json(member: &Member) -> Value {
    match member {
        Member::Class(declaration) => variant(
            "Class",
            vec![("class", class_declaration_json(declaration))],
        ),
        Member::LazySlot(slot) => variant("LazySlot", vec![("slot", slot_json(slot))]),
        Member::Method(method) => variant("Method", vec![("method", method_json(method))]),
    }
}

/// A clause's prefix is `null`, `self`, `super`, `outer` and a name, or
/// NewspeakNext's parenthesized receiver, `Parenthesized` with its
/// expression; `receiver` is the name the clause sends
/// (`r[syntax.next.inheritance-clause.parenthesized]`).
fn inheritance_clause_json(clause: &SuperclassClause) -> Value {
    let prefix = match &clause.receiver {
        SuperclassReceiver::Parenthesized { expression, .. } => variant(
            "Parenthesized",
            vec![("expression", expression_json(expression))],
        ),
        SuperclassReceiver::Name { prefix, .. } => {
            prefix.as_ref().map_or(Value::Null, |prefix| match prefix {
                SuperclassPrefix::SelfPrefix => variant("SelfPrefix", Vec::new()),
                SuperclassPrefix::SuperPrefix => variant("SuperPrefix", Vec::new()),
                SuperclassPrefix::Outer(name) => variant("Outer", vec![("name", json!(name.name))]),
            })
        }
    };
    json!({
        "prefix": prefix,
        "receiver": clause.name().name,
        "receiver_type_arguments": type_arguments_json(clause.receiver_type_arguments.as_ref()),
        "messages": clause.messages.iter().map(message_send_json).collect::<Vec<_>>(),
    })
}

fn slot_json(slot: &SlotDeclaration) -> Value {
    let mutability = match slot.mutability {
        SlotMutability::Immutable => "Immutable",
        SlotMutability::MutableInitialized => "MutableInitialized",
        SlotMutability::MutableBare => "MutableBare",
    };
    json!({
        "access": access_json(slot.access),
        "name": slot.name.name,
        "type_annotation": optional(slot.type_annotation.as_ref(), annotation_json),
        "mutability": mutability,
        "initializer": optional(slot.initializer.as_ref(), expression_json),
        "lazy": slot.lazy,
        "simultaneous": slot.simultaneous,
    })
}

fn method_json(method: &MethodDeclaration) -> Value {
    json!({
        "access": access_json(method.access),
        "pattern": message_pattern_json(&method.pattern),
        "return_type": optional(method.return_type.as_ref(), annotation_json),
        "where_clause": optional(method.where_clause.as_ref(), where_clause_json),
        "body": code_body_json(&method.body),
    })
}

fn message_pattern_json(pattern: &MessagePattern) -> Value {
    match pattern {
        MessagePattern::Unary {
            selector,
            type_parameters,
        } => variant(
            "Unary",
            vec![
                ("selector", json!(selector.name)),
                (
                    "type_parameters",
                    optional(type_parameters.as_ref(), type_parameters_json),
                ),
            ],
        ),
        MessagePattern::Binary {
            selector,
            parameter,
        } => variant(
            "Binary",
            vec![
                ("selector", json!(selector.name)),
                ("parameter", parameter_json(parameter)),
            ],
        ),
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            let parts: Vec<Value> = parts
                .iter()
                .map(|part| {
                    json!({
                        "keyword": part.keyword.name,
                        "parameter": parameter_json(&part.parameter),
                    })
                })
                .collect();
            variant(
                "Keyword",
                vec![
                    ("parts", Value::Array(parts)),
                    (
                        "type_arguments",
                        type_arguments_json(type_arguments.as_ref()),
                    ),
                ],
            )
        }
    }
}

fn parameter_json(parameter: &Parameter) -> Value {
    json!({
        "name": parameter.name.name,
        "type_annotation": optional(parameter.type_annotation.as_ref(), annotation_json),
    })
}

/// A code body (`r[syntax.code-body]`): its temporaries and statements.
pub fn code_body_json(body: &CodeBody) -> Value {
    json!({
        "temporaries": body.temporaries.iter().map(slot_json).collect::<Vec<_>>(),
        "statements": body.statements.iter().map(statement_json).collect::<Vec<_>>(),
    })
}

fn statement_json(statement: &Statement) -> Value {
    match &statement.kind {
        StatementKind::Expression(expression) => variant(
            "Expression",
            vec![("expression", expression_json(expression))],
        ),
        StatementKind::Return(expression) => {
            variant("Return", vec![("expression", expression_json(expression))])
        }
    }
}

/// An expression that may be the implicit receiver, which is `null`.
fn receiver_json(expression: &Expression) -> Value {
    if expression.synthesized {
        Value::Null
    } else {
        expression_json(expression)
    }
}

fn expression_json(expression: &Expression) -> Value {
    let type_arguments = || type_arguments_json(expression.type_arguments.as_ref());
    match &expression.kind {
        ExpressionKind::Identifier(identifier) => match identifier.name.as_str() {
            "self" => variant("Self", vec![("type_arguments", type_arguments())]),
            "super" => variant("Super", vec![("type_arguments", type_arguments())]),
            name => variant(
                "Name",
                vec![("name", json!(name)), ("type_arguments", type_arguments())],
            ),
        },
        ExpressionKind::Literal(literal) => match literal {
            Literal::Pattern(pattern) => {
                variant("Pattern", vec![("pattern", pattern_json(pattern))])
            }
            Literal::Integer { text, .. } | Literal::Float { text, .. } => {
                literal_json(number_json(text))
            }
            Literal::String { value, text, .. } => literal_json(text_json("String", text, value)),
            Literal::Symbol { value, text, .. } => literal_json(text_json("Symbol", text, value)),
            Literal::Boolean { value, .. } => literal_json(variant(
                "Boolean",
                vec![
                    ("value", json!(value)),
                    ("type_arguments", type_arguments()),
                ],
            )),
            Literal::Nil { .. } => {
                literal_json(variant("Nil", vec![("type_arguments", type_arguments())]))
            }
        },
        ExpressionKind::Send(send) => {
            // The chain's links outermost first, and the receiver it starts
            // from, which is no send: walked here rather than recursed into.
            let (links, start) = send.receiver_chain();
            let messages = links.iter().rev().map(|link| &link.message);
            chain_json(start, messages.collect())
        }
        ExpressionKind::Cascade(cascade) => variant(
            "Cascade",
            vec![
                ("receiver", receiver_json(&cascade.receiver)),
                ("first", message_send_json(&cascade.first)),
                (
                    "rest",
                    Value::Array(cascade.rest.iter().map(message_send_json).collect()),
                ),
            ],
        ),
        ExpressionKind::Assign { target, value, .. } => variant(
            "Assignment",
            vec![
                ("target", json!(target.name)),
                ("value", expression_json(value)),
            ],
        ),
        ExpressionKind::Block(block) => variant(
            "Block",
            vec![
                (
                    "parameters",
                    Value::Array(block.parameters.iter().map(parameter_json).collect()),
                ),
                ("body", code_body_json(&block.body)),
            ],
        ),
        ExpressionKind::DynamicArray { elements, .. } => tuple_json(elements),
        ExpressionKind::Interpolation(interpolation) => interpolation_json(interpolation),
        ExpressionKind::ObjectLiteral(_) => {
            unreachable!(
                "internal: `parse` refuses an object literal (`r[syntax.gap.object-literal]`)"
            )
        }
    }
}

/// An interpolated string: its parts in source order, each text as its
/// token is written and the text it holds (`r[syntax.next.interpolation]`).
fn interpolation_json(interpolation: &Interpolation) -> Value {
    let parts = interpolation
        .parts
        .iter()
        .map(|part| match part {
            InterpolationPart::Text { value, text, .. } => text_json("Text", text, value),
            InterpolationPart::Expression(expression) => variant(
                "Expression",
                vec![("expression", expression_json(expression))],
            ),
        })
        .collect();
    variant("Interpolation", vec![("parts", Value::Array(parts))])
}

fn literal_json(literal: Value) -> Value {
    variant("Literal", vec![("literal", literal)])
}

/// A string or a symbol literal: its text as written and the text it
/// denotes, which the parser read (`r[semantics.literal.string]`,
/// `r[semantics.literal.symbol]`).
fn text_json(kind: &str, text: &str, value: &str) -> Value {
    variant(kind, vec![("text", json!(text)), ("value", json!(value))])
}

/// A number literal: its text and the value the runtime compiles it to,
/// read by the runtime's own reader (`ns_runtime::number_literal`), so
/// that the differential run compares the value a program runs with: an
/// integer in lowercase hexadecimal after a `-` where it is negative
/// (`r[semantics.literal.integer]`), which is written from its bits in
/// time linear in its length where decimal would take time quadratic in
/// it -- a mebibyte of digits is a valid literal --, a float as its
/// binary64 bits in sixteen hexadecimal digits
/// (`r[semantics.literal.float]`, `r[semantics.literal.radix]`).
fn number_json(text: &str) -> Value {
    match read_number_literal(text) {
        Ok(NumberLiteral::Integer(value)) => variant(
            "Integer",
            vec![
                ("text", json!(text)),
                (
                    "value",
                    json!(value.to_radix_string(16).to_ascii_lowercase()),
                ),
            ],
        ),
        Ok(NumberLiteral::Float(value)) => variant(
            "Float",
            vec![
                ("text", json!(text)),
                ("value", json!(format!("{:016x}", value.to_bits()))),
            ],
        ),
        Err(message) => {
            panic!("ns-syntax admitted a number literal that denotes nothing: {message}")
        }
    }
}

fn tuple_json(elements: &[Expression]) -> Value {
    variant(
        "Tuple",
        vec![(
            "elements",
            Value::Array(elements.iter().map(expression_json).collect()),
        )],
    )
}

/// The chain of `messages`, innermost first, sent to `start`. An outer
/// send's receiver is `outer` and the class's name, which the AST sends to
/// `outer` as the chain's first message (`r[syntax.outer.send]`); a chain
/// of no other message is that expression alone.
fn chain_json(start: &Expression, messages: Vec<&MessageSend>) -> Value {
    let is_outer = !start.synthesized
        && matches!(&start.kind, ExpressionKind::Identifier(identifier) if identifier.name == "outer");
    let (receiver, rest) = match (is_outer, messages.split_first()) {
        (true, Some((first, rest))) if matches!(first.selector, Selector::Unary(_)) => {
            let Selector::Unary(name) = &first.selector else {
                unreachable!("internal: the outer send's class name is a unary selector")
            };
            let outer = variant(
                "Outer",
                vec![
                    (
                        "type_arguments",
                        type_arguments_json(start.type_arguments.as_ref()),
                    ),
                    ("name", json!(name)),
                    (
                        "name_type_arguments",
                        type_arguments_json(first.type_arguments.as_ref()),
                    ),
                ],
            );
            if rest.is_empty() {
                return outer;
            }
            (outer, rest)
        }
        _ => (receiver_json(start), messages.as_slice()),
    };
    variant(
        "Send",
        vec![
            ("receiver", receiver),
            (
                "messages",
                Value::Array(
                    rest.iter()
                        .map(|message| message_send_json(message))
                        .collect(),
                ),
            ),
        ],
    )
}

fn message_send_json(message: &MessageSend) -> Value {
    json!({
        "selector": selector_json(&message.selector),
        "arguments": message.arguments.iter().map(expression_json).collect::<Vec<_>>(),
        "eventual": message.eventual,
        "type_arguments": type_arguments_json(message.type_arguments.as_ref()),
    })
}

fn selector_json(selector: &Selector) -> Value {
    match selector {
        Selector::Unary(name) => variant("Unary", vec![("name", json!(name))]),
        Selector::Binary(name) => variant("Binary", vec![("name", json!(name))]),
        Selector::Keyword(name) => variant("Keyword", vec![("name", json!(name))]),
    }
}

fn pattern_json(pattern: &Pattern) -> Value {
    match &pattern.body {
        PatternBody::Wildcard(_) => variant("Wildcard", Vec::new()),
        PatternBody::Literal(literal) => {
            variant("Literal", vec![("literal", pattern_literal_json(literal))])
        }
        PatternBody::Keywords(keywords) => {
            let keywords: Vec<Value> = keywords
                .iter()
                .map(|keyword| {
                    json!({
                        "keyword": keyword.keyword.name,
                        "value": optional(keyword.value.as_ref(), pattern_value_json),
                    })
                })
                .collect();
            variant("Keywords", vec![("keywords", Value::Array(keywords))])
        }
    }
}

fn pattern_value_json(value: &PatternValue) -> Value {
    match value {
        PatternValue::Wildcard(_) => variant("Wildcard", Vec::new()),
        PatternValue::Literal(literal) => {
            variant("Literal", vec![("literal", pattern_literal_json(literal))])
        }
        PatternValue::Binding(name) => variant("Binding", vec![("name", json!(name.name))]),
        PatternValue::Nested(pattern) => {
            variant("Nested", vec![("pattern", pattern_json(pattern))])
        }
    }
}

fn pattern_literal_json(literal: &PatternLiteral) -> Value {
    match literal {
        PatternLiteral::Integer { text, .. } | PatternLiteral::Float { text, .. } => {
            number_json(text)
        }
        PatternLiteral::String { value, text, .. } => text_json("String", text, value),
        PatternLiteral::Symbol { value, text, .. } => text_json("Symbol", text, value),
        PatternLiteral::Tuple(tuple) => match &tuple.kind {
            ExpressionKind::DynamicArray { elements, .. } => variant(
                "Tuple",
                vec![(
                    "elements",
                    Value::Array(elements.iter().map(expression_json).collect()),
                )],
            ),
            _ => unreachable!("internal: a pattern's tuple is a tuple"),
        },
    }
}

fn annotation_json(annotation: &TypeAnnotation) -> Value {
    type_expression_json(&annotation.expression)
}

fn type_arguments_json(arguments: Option<&TypeArguments>) -> Value {
    optional(arguments, |arguments| {
        Value::Array(
            arguments
                .arguments
                .iter()
                .map(type_expression_json)
                .collect(),
        )
    })
}

fn type_expression_json(expression: &TypeExpression) -> Value {
    match &expression.kind {
        TypeExpressionKind::Primary(primary) => {
            variant("Primary", vec![("primary", type_primary_json(primary))])
        }
        TypeExpressionKind::Term { factor, operators } => variant(
            "Term",
            vec![
                ("factor", type_expression_json(factor)),
                (
                    "operators",
                    Value::Array(operators.iter().map(type_primary_json).collect()),
                ),
            ],
        ),
        TypeExpressionKind::Combined {
            operands,
            operators,
        } => {
            let operators = operators.iter().map(|operator| {
                json!(match operator {
                    TypeOperator::Bar => "Bar",
                    TypeOperator::Semicolon => "Semicolon",
                    TypeOperator::Slash => "Slash",
                })
            });
            variant(
                "Combined",
                vec![
                    (
                        "operands",
                        Value::Array(operands.iter().map(type_expression_json).collect()),
                    ),
                    ("operators", Value::Array(operators.collect())),
                ],
            )
        }
        TypeExpressionKind::Block {
            parameters, result, ..
        } => variant(
            "Block",
            vec![
                (
                    "parameters",
                    Value::Array(parameters.iter().map(type_expression_json).collect()),
                ),
                ("result", optional(result.as_deref(), type_expression_json)),
            ],
        ),
        TypeExpressionKind::Tuple(elements) => variant(
            "Tuple",
            vec![(
                "elements",
                Value::Array(elements.iter().map(type_expression_json).collect()),
            )],
        ),
        TypeExpressionKind::Parenthesized(inner) => variant(
            "Parenthesized",
            vec![("expression", type_expression_json(inner))],
        ),
    }
}

fn type_primary_json(primary: &TypePrimary) -> Value {
    json!({
        "name": primary.name.name,
        "arguments": type_arguments_json(primary.arguments.as_ref()),
    })
}

fn type_parameters_json(parameters: &TypeParameters) -> Value {
    let form = match parameters.form {
        TypeParameterForm::Bracketed => "Bracketed",
        TypeParameterForm::Angled => "Angled",
    };
    let list: Vec<Value> = parameters
        .parameters
        .iter()
        .map(|parameter| {
            json!({
                "name": parameter.name.name,
                "bound": optional(parameter.bound.as_ref(), type_expression_json),
            })
        })
        .collect();
    json!({"form": form, "parameters": list})
}

fn where_clause_json(clause: &WhereClause) -> Value {
    let entries: Vec<Value> = clause
        .entries
        .iter()
        .map(|entry| {
            json!({
                "name": entry.name.name,
                "bound": optional(entry.bound.as_ref(), type_expression_json),
                "inference": inference_json(&entry.inference),
            })
        })
        .collect();
    json!({"entries": entries})
}

fn inference_json(inference: &InferenceExpression) -> Value {
    match inference {
        InferenceExpression::Message {
            selector, argument, ..
        } => variant(
            "Message",
            vec![
                ("selector", selector_json(selector)),
                ("argument", inference_json(argument)),
            ],
        ),
        InferenceExpression::Argument {
            index, argument, ..
        } => variant(
            "Argument",
            vec![
                ("index", json!(index)),
                ("argument", optional(argument.as_deref(), inference_json)),
            ],
        ),
        InferenceExpression::ReceiverType { .. } => variant("ReceiverType", Vec::new()),
        InferenceExpression::ReturnType { argument, .. } => {
            variant("ReturnType", vec![("argument", inference_json(argument))])
        }
    }
}
