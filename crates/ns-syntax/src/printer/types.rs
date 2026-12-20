//! Types lowered to documents: annotations, type arguments, type
//! parameters and where clauses, each written from its structure and its
//! comments where the attachment put them (`attach.rs`).
//!
//! A type is never broken (rule 20). Its tokens are spaced as they always
//! were, from the tokens alone (`spaced`): the structure decides which
//! tokens stand and which node counts each, the spacing what stands
//! between two of them, so that a reprinted type reads back as the same
//! tokens.

use super::comments::{OwnTokens, after, before};
use super::document::{Document, concat, text};
use crate::ast::Dialect;
use crate::ast::{
    InferenceExpression, Selector, TypeAnnotation, TypeArguments, TypeExpression,
    TypeExpressionKind, TypeOperator, TypeParameterForm, TypeParameters, TypePrimary, WhereClause,
};
use crate::token::TokenKind;

/// A type annotation `<…>` after `separator`, its `<` and `>` own tokens
/// of the node `tokens` counts, the type expression inside a child.
pub(super) fn annotation(
    dialect: Dialect,
    annotation: &TypeAnnotation,
    tokens: &mut OwnTokens,
    separator: &str,
) -> Document {
    let mut writer = Writer {
        dialect,
        items: Vec::new(),
    };
    writer.token(tokens.next_opener(), TokenKind::LessThan, "<");
    writer.child(&annotation.expression);
    tokens.child();
    writer.token(tokens.next_closer(), TokenKind::GreaterThan, ">");
    writer.finish(separator)
}

/// Type arguments, `[A, B]`, right after the name they follow, their
/// brackets and commas own tokens of the node `tokens` counts.
pub(super) fn type_arguments(
    dialect: Dialect,
    arguments: &TypeArguments,
    tokens: &mut OwnTokens,
) -> Document {
    let mut writer = Writer {
        dialect,
        items: Vec::new(),
    };
    writer.arguments(arguments, tokens);
    writer.finish("")
}

/// A class's or a selector's type parameters: §6's ` <[K, V]>` after a
/// space, the bracketed `[E <: Bound]` right after the name.
pub(super) fn type_parameters(
    dialect: Dialect,
    parameters: &TypeParameters,
    tokens: &mut OwnTokens,
) -> Document {
    let mut writer = Writer {
        dialect,
        items: Vec::new(),
    };
    let angled = parameters.form == TypeParameterForm::Angled;
    if angled {
        writer.token(tokens.next_opener(), TokenKind::LessThan, "<");
    }
    writer.token(tokens.next_opener(), TokenKind::LeftBracket, "[");
    for (index, parameter) in parameters.parameters.iter().enumerate() {
        if index > 0 {
            writer.token(tokens.next(), TokenKind::BinarySelector, ",");
        }
        writer.name(tokens.next(), &parameter.name.name);
        if let Some(bound) = &parameter.bound {
            writer.bound_operator(tokens.next());
            writer.child(bound);
            tokens.child();
        }
    }
    writer.token(tokens.next_closer(), TokenKind::RightBracket, "]");
    if angled {
        writer.token(tokens.next_closer(), TokenKind::GreaterThan, ">");
        writer.finish(" ")
    } else {
        writer.finish("")
    }
}

/// A where clause after a space, `where { E <: Bound :: arg 1 }`, its
/// words, punctuation and inference expressions own tokens of the node
/// `tokens` counts, its bounds children.
pub(super) fn where_clause(
    dialect: Dialect,
    clause: &WhereClause,
    tokens: &mut OwnTokens,
) -> Document {
    let mut writer = Writer {
        dialect,
        items: Vec::new(),
    };
    writer.token(tokens.next(), TokenKind::Identifier, "where");
    writer.token(tokens.next_opener(), TokenKind::LeftBrace, "{");
    for (index, entry) in clause.entries.iter().enumerate() {
        if index > 0 {
            writer.token(tokens.next(), TokenKind::BinarySelector, ",");
        }
        writer.name(tokens.next(), &entry.name.name);
        if let Some(bound) = &entry.bound {
            writer.bound_operator(tokens.next());
            writer.child(bound);
            tokens.child();
        }
        // The `::` touches the name before it -- the entry's own or the
        // bound's last primary's -- as one setter keyword.
        if entry.setter_keyword {
            writer.glued("::");
        } else {
            writer.token(tokens.next(), TokenKind::Colon, ":");
            writer.token(tokens.next(), TokenKind::Colon, ":");
        }
        writer.inference(&entry.inference, tokens);
    }
    writer.token(tokens.next_closer(), TokenKind::RightBrace, "}");
    writer.finish(" ")
}

/// What a type is written as, in order: its tokens and the comments
/// between them.
enum Item {
    /// Comments due before the next token -- between two own tokens, or
    /// trailing a child -- written before the space.
    Comments(Document),
    /// Comments leading a child, written after the space before its first
    /// token.
    Leading(Document),
    Token {
        kind: TokenKind,
        role: TokenKind,
        text: String,
    },
    /// Text that touches the token before it: the `::` of a setter keyword
    /// whose name a type primary or an entry's name spells. A space always
    /// follows it.
    Glued(&'static str),
}

/// The token written before the next one, for the spacing.
#[derive(Clone)]
struct Written {
    kind: TokenKind,
    /// The kind the spacing reads the token as: a block type's and a tuple
    /// type's brackets, in either dialect's spelling, are both read as
    /// Newspeak3's block type brackets, with no space inside, so that both
    /// dialects lay a type out alike (rule 26) and a tuple type is spaced
    /// as a tuple expression is (rule 17); only a `where` clause's braces
    /// are read as braces, with a space inside.
    role: TokenKind,
    text: String,
}

struct Writer {
    /// The dialect of the module being printed, in which a token written
    /// touching the next is lexed back.
    dialect: Dialect,
    items: Vec<Item>,
}

impl Writer {
    fn comments(&mut self, comments: Document) {
        self.items.push(Item::Comments(comments));
    }

    fn leading(&mut self, comments: Document) {
        self.items.push(Item::Leading(comments));
    }

    /// An own token and the comments due before it.
    fn token(&mut self, comments: Document, kind: TokenKind, written: &str) {
        self.comments(comments);
        self.items.push(Item::Token {
            kind,
            role: kind,
            text: written.to_string(),
        });
    }

    /// A block type's or a tuple type's bracket in the dialect's `bracket`,
    /// spaced as Newspeak3's `role` is.
    fn bracket(&mut self, comments: Document, bracket: TokenKind, role: TokenKind) {
        self.comments(comments);
        let text = match bracket {
            TokenKind::LeftBracket => "[",
            TokenKind::RightBracket => "]",
            TokenKind::LeftBrace => "{",
            TokenKind::RightBrace => "}",
            other => unreachable!("a block or tuple type's bracket is no {other:?}"),
        };
        self.items.push(Item::Token {
            kind: bracket,
            role,
            text: text.to_string(),
        });
    }

    /// A bound's operator in the dialect's spelling, Newspeak3's `<:` or
    /// NewspeakNext's `satisfies` (`r[syntax.next.type-parameters]`),
    /// spaced as the operator is.
    fn bound_operator(&mut self, comments: Document) {
        let (kind, written) = match self.dialect {
            Dialect::Newspeak3 => (TokenKind::MixinOperator, "<:"),
            Dialect::NewspeakNext => (TokenKind::Identifier, "satisfies"),
        };
        self.comments(comments);
        self.items.push(Item::Token {
            kind,
            role: TokenKind::MixinOperator,
            text: written.to_string(),
        });
    }

    /// A name, of the kind the lexer reads it as.
    fn name(&mut self, comments: Document, name: &str) {
        self.token(comments, name_kind(name), name);
    }

    fn glued(&mut self, written: &'static str) {
        self.items.push(Item::Glued(written));
    }

    /// A type expression, a child of the node being written: the comments
    /// leading it, its own tokens and children, the comments trailing it.
    fn child(&mut self, expression: &TypeExpression) {
        self.leading(before(&expression.comments));
        let mut tokens = OwnTokens::new(&expression.comments);
        match &expression.kind {
            TypeExpressionKind::Primary(primary) => self.primary(primary, &mut tokens),
            TypeExpressionKind::Term { factor, operators } => {
                self.child(factor);
                tokens.child();
                for operator in operators {
                    self.primary(operator, &mut tokens);
                }
            }
            TypeExpressionKind::Combined {
                operands,
                operators,
            } => {
                for (index, operand) in operands.iter().enumerate() {
                    if let Some(operator) =
                        index.checked_sub(1).and_then(|index| operators.get(index))
                    {
                        let kind = match operator {
                            TypeOperator::Bar => TokenKind::Bar,
                            TypeOperator::Semicolon => TokenKind::Semicolon,
                            TypeOperator::Slash => TokenKind::BinarySelector,
                        };
                        self.token(tokens.next(), kind, operator.text());
                    }
                    self.child(operand);
                    tokens.child();
                }
            }
            TypeExpressionKind::Block {
                parameters,
                colons_in_keywords,
                result,
            } => {
                let bracket = self.dialect.brackets().block;
                self.bracket(tokens.next_opener(), bracket.open, TokenKind::LeftBracket);
                for (index, parameter) in parameters.iter().enumerate() {
                    if colons_in_keywords.get(index).copied().unwrap_or(false) {
                        // The end of the keyword the name before spelled.
                        self.glued(":");
                    } else {
                        self.token(tokens.next(), TokenKind::Colon, ":");
                    }
                    self.child(parameter);
                    tokens.child();
                }
                if let Some(result) = result {
                    if !parameters.is_empty() {
                        self.token(tokens.next(), TokenKind::Bar, "|");
                    }
                    self.child(result);
                    tokens.child();
                }
                self.bracket(tokens.next_closer(), bracket.close, TokenKind::RightBracket);
            }
            TypeExpressionKind::Tuple(elements) => {
                let bracket = self.dialect.brackets().tuple;
                self.bracket(tokens.next_opener(), bracket.open, TokenKind::LeftBracket);
                for (index, element) in elements.iter().enumerate() {
                    if index > 0 {
                        // A `.` right after a child goes with it, and is not
                        // counted (`attach.rs`).
                        self.token(text(""), TokenKind::Dot, ".");
                    }
                    self.child(element);
                    tokens.child();
                }
                self.bracket(tokens.next_closer(), bracket.close, TokenKind::RightBracket);
            }
            TypeExpressionKind::Parenthesized(inner) => {
                self.token(tokens.next_opener(), TokenKind::LeftParenthesis, "(");
                self.child(inner);
                tokens.child();
                self.token(tokens.next_closer(), TokenKind::RightParenthesis, ")");
            }
        }
        self.comments(tokens.end());
        self.comments(after(&expression.comments));
    }

    /// A type primary, its name and brackets own tokens of the node
    /// `tokens` counts.
    fn primary(&mut self, primary: &TypePrimary, tokens: &mut OwnTokens) {
        self.name(tokens.next(), &primary.name.name);
        if let Some(arguments) = &primary.arguments {
            self.arguments(arguments, tokens);
        }
    }

    fn arguments(&mut self, arguments: &TypeArguments, tokens: &mut OwnTokens) {
        self.token(tokens.next_opener(), TokenKind::LeftBracket, "[");
        for (index, argument) in arguments.arguments.iter().enumerate() {
            if index > 0 {
                self.token(tokens.next(), TokenKind::BinarySelector, ",");
            }
            self.child(argument);
            tokens.child();
        }
        self.token(tokens.next_closer(), TokenKind::RightBracket, "]");
    }

    /// An inference expression, every token of it an own token of the
    /// node `tokens` counts.
    fn inference(&mut self, inference: &InferenceExpression, tokens: &mut OwnTokens) {
        match inference {
            InferenceExpression::Message {
                selector, argument, ..
            } => {
                match selector {
                    Selector::Unary(name) => self.name(tokens.next(), name),
                    Selector::Binary(operator) => {
                        self.token(tokens.next(), operator_kind(operator), operator);
                    }
                    Selector::Keyword(keywords) => {
                        for keyword in keywords.split_terminator(':') {
                            self.token(tokens.next(), TokenKind::Keyword, &format!("{keyword}:"));
                        }
                    }
                }
                self.name(tokens.next(), "message");
                self.of_argument(argument, tokens);
            }
            InferenceExpression::Argument {
                index, argument, ..
            } => {
                self.name(tokens.next(), "arg");
                self.token(tokens.next(), TokenKind::Number, index);
                if let Some(argument) = argument {
                    self.of_argument(argument, tokens);
                }
            }
            InferenceExpression::ReceiverType { .. } => self.name(tokens.next(), "receiverType"),
            InferenceExpression::ReturnType { argument, .. } => {
                self.name(tokens.next(), "returnType");
                self.of_argument(argument, tokens);
            }
        }
    }

    /// `of (inference)`.
    fn of_argument(&mut self, argument: &InferenceExpression, tokens: &mut OwnTokens) {
        self.name(tokens.next(), "of");
        self.token(tokens.next_opener(), TokenKind::LeftParenthesis, "(");
        self.inference(argument, tokens);
        self.token(tokens.next_closer(), TokenKind::RightParenthesis, ")");
    }

    /// The items laid out, `separator` before the first token: the
    /// comments due before a token, the space, the comments leading a
    /// child that starts there, the token.
    fn finish(self, separator: &str) -> Document {
        let mut parts = Vec::new();
        let mut comments = Vec::new();
        let mut leading = Vec::new();
        let mut before_previous: Option<Written> = None;
        let mut previous: Option<Written> = None;
        let mut after_glued = false;
        for item in self.items {
            match item {
                Item::Comments(document) => comments.push(document),
                Item::Leading(document) => leading.push(document),
                Item::Token {
                    kind,
                    role,
                    text: token,
                } => {
                    let next = Written {
                        kind,
                        role,
                        text: token,
                    };
                    let space = match &previous {
                        None => separator,
                        Some(_) if after_glued => " ",
                        Some(written)
                            if spaced(self.dialect, before_previous.as_ref(), written, &next) =>
                        {
                            " "
                        }
                        Some(_) => "",
                    };
                    parts.append(&mut comments);
                    parts.push(text(space));
                    parts.append(&mut leading);
                    parts.push(text(&next.text));
                    before_previous = previous.replace(next);
                    after_glued = false;
                }
                Item::Glued(written) => {
                    // Written before the comments due here, which then
                    // follow the setter keyword, as they stood after it.
                    parts.push(text(written));
                    parts.append(&mut comments);
                    parts.append(&mut leading);
                    after_glued = true;
                }
            }
        }
        parts.append(&mut comments);
        parts.append(&mut leading);
        concat(parts)
    }
}

/// The kind the lexer reads a name as: `class` and the access modifiers
/// have tokens of their own.
fn name_kind(name: &str) -> TokenKind {
    match name {
        "class" => TokenKind::Class,
        "public" => TokenKind::Public,
        "protected" => TokenKind::Protected,
        "private" => TokenKind::Private,
        _ => TokenKind::Identifier,
    }
}

/// The kind the lexer reads a binary operator as.
fn operator_kind(operator: &str) -> TokenKind {
    match operator {
        "=" => TokenKind::Equals,
        "<" => TokenKind::LessThan,
        ">" => TokenKind::GreaterThan,
        "|" => TokenKind::Bar,
        "||" => TokenKind::DoubleBar,
        _ => TokenKind::BinarySelector,
    }
}

/// Whether one space separates `previous` from `next` inside a type, from
/// the tokens alone: rule 20's spaces, the spacing expressions have (after
/// a keyword, around a binary operator, after a tuple's `.` and a `;`,
/// between an operand and the word or number after it -- two types one
/// after the other, an inference's unary word after its number, a number
/// after its word -- a `where` clause's `::` and its braces), and a space
/// wherever the two written together would lex as something else, so a
/// reprinted type always reads back the same. The token before `previous`
/// tells the second `:` of `::` from a block type's `:`.
fn spaced(
    dialect: Dialect,
    before_previous: Option<&Written>,
    previous: &Written,
    next: &Written,
) -> bool {
    use TokenKind::{
        Bar, BinarySelector, Colon, Dot, DoubleBar, Identifier, Keyword, LeftBrace, LeftBracket,
        LeftParenthesis, LessThan, MixinOperator, Number, RightBrace, RightBracket,
        RightParenthesis, Semicolon,
    };
    let is_comma = |token: &Written| token.kind == BinarySelector && token.text == ",";
    let is_double_colon = before_previous.is_some_and(|before| before.kind == Colon);
    let wanted = if is_comma(next) || (previous.kind == Colon && next.kind == Colon) {
        false
    } else if is_comma(previous) || (previous.kind == Colon && is_double_colon) {
        true
    } else {
        match (previous.role, next.role) {
            (
                Bar | DoubleBar | MixinOperator | BinarySelector | Keyword | LeftBrace | Dot
                | Semicolon,
                _,
            )
            | (_, Bar | DoubleBar | MixinOperator | BinarySelector | LeftBrace | RightBrace) => {
                true
            }
            (Identifier | Number | RightParenthesis | RightBracket, Identifier | Number) => true,
            (Identifier | RightBracket, LessThan) | (Identifier, LeftParenthesis) => true,
            (LeftBracket | LeftParenthesis, Colon) => false,
            (_, Colon) => true,
            _ => false,
        }
    };
    wanted || !joins_cleanly(dialect, previous, next)
}

/// Whether `previous` and `next` written without a space lex back as the
/// same two tokens, read in the dialect of the module being printed.
fn joins_cleanly(dialect: Dialect, previous: &Written, next: &Written) -> bool {
    let joined = format!("{}{}", previous.text, next.text);
    let (tokens, diagnostics) = crate::lexer::Lexer::new(&joined, dialect).run();
    if !diagnostics.is_empty() {
        return false;
    }
    match tokens.as_slice() {
        [first, second, end] => {
            first.kind == previous.kind
                && second.kind == next.kind
                && end.kind == TokenKind::EndOfInput
                && first.span.text(&joined) == previous.text
        }
        _ => false,
    }
}
