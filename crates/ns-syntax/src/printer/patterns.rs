//! Pattern literals lowered to documents, each written from its structure
//! and its comments where the attachment put them (`attach.rs`).
//!
//! A pattern is never broken (rule 18). Nothing stands inside its angles,
//! one space follows each keyword and separates the pairs, `?` touches its
//! name, a literal is spelled as written and a tuple is written as it
//! stood, comments inside included. A `>` that would join the token before
//! it into another token is kept apart from it, but for the `>` of a
//! nested pattern: `>>` closes both (`r[syntax.closing-angle]`).

use super::comments::{OwnTokens, after, before};
use super::document::{Document, concat, text};
use super::expressions::as_written;
use crate::ast::{Literal, Pattern, PatternBody, PatternLiteral, PatternValue};
use crate::token::TokenKind;

/// A pattern literal without the comments leading and trailing it.
pub(super) fn pattern(pattern: &Pattern) -> Document {
    let mut writer = Writer::default();
    writer.pattern(pattern, Space::None);
    writer.finish()
}

/// What stands between a token and the one before it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    None,
    One,
    /// A closing `>`: a space only where the token before it would
    /// swallow it.
    Closing,
}

/// What a pattern is written as, in order: its tokens and the comments
/// between them.
enum Item {
    /// Comments due before the next token -- between two own tokens, or
    /// trailing a child -- written before the space.
    Comments(Document),
    /// Comments leading a child, written after the space before its first
    /// token.
    Leading(Document),
    Token {
        written: Document,
        /// The token's text, for the spacing of a `>` after it.
        text: String,
        space: Space,
    },
}

#[derive(Default)]
struct Writer {
    items: Vec<Item>,
}

impl Writer {
    fn token(&mut self, comments: Document, written: &str, space: Space) {
        self.items.push(Item::Comments(comments));
        self.items.push(Item::Token {
            written: as_written(written),
            text: written.to_string(),
            space,
        });
    }

    /// A pattern -- the outermost, whose surrounding comments its
    /// expression writes, or a nested one, a child written with its own --
    /// `space` before its `<`.
    fn pattern(&mut self, pattern: &Pattern, space: Space) {
        let mut tokens = OwnTokens::new(&pattern.comments);
        self.token(tokens.next_opener(), "<", space);
        match &pattern.body {
            PatternBody::Wildcard(_) => self.token(tokens.next(), "_", Space::None),
            PatternBody::Literal(literal) => self.literal(literal, &mut tokens, Space::None),
            PatternBody::Keywords(keywords) => {
                for (index, keyword) in keywords.iter().enumerate() {
                    let space = if index == 0 { Space::None } else { Space::One };
                    self.token(tokens.next(), &keyword.keyword.name, space);
                    match &keyword.value {
                        None => {}
                        Some(PatternValue::Wildcard(_)) => {
                            self.token(tokens.next(), "_", Space::One);
                        }
                        Some(PatternValue::Literal(literal)) => {
                            self.literal(literal, &mut tokens, Space::One);
                        }
                        Some(PatternValue::Binding(name)) => {
                            self.token(tokens.next(), "?", Space::One);
                            self.token(tokens.next(), &name.name, Space::None);
                        }
                        Some(PatternValue::Nested(nested)) => {
                            self.items.push(Item::Leading(before(&nested.comments)));
                            self.pattern(nested, Space::One);
                            self.items.push(Item::Comments(after(&nested.comments)));
                            tokens.child();
                        }
                    }
                }
            }
        }
        self.token(tokens.next_closer(), ">", Space::Closing);
        self.items.push(Item::Comments(tokens.end()));
    }

    /// A literal, an own token of the pattern `tokens` counts, or a tuple,
    /// a child written as it stood.
    fn literal(&mut self, literal: &PatternLiteral, tokens: &mut OwnTokens, space: Space) {
        match literal {
            PatternLiteral::Literal(literal) => {
                let written = match literal {
                    Literal::Integer { text, .. }
                    | Literal::Float { text, .. }
                    | Literal::String { text, .. }
                    | Literal::Symbol { text, .. } => text.as_str(),
                    // The parser puts a number, a string or a symbol there;
                    // a tree built otherwise is written as best it reads.
                    Literal::Boolean { value: true, .. } => "true",
                    Literal::Boolean { value: false, .. } => "false",
                    Literal::Nil { .. } | Literal::Pattern(_) => "nil",
                };
                self.token(tokens.next(), written, space);
            }
            PatternLiteral::Tuple { tuple, text } => {
                self.items.push(Item::Leading(before(&tuple.comments)));
                self.items.push(Item::Token {
                    written: as_written(text),
                    // What a `>` after it touches.
                    text: "}".to_string(),
                    space,
                });
                self.items.push(Item::Comments(after(&tuple.comments)));
                tokens.child();
            }
        }
    }

    /// The items laid out: the comments due before a token, the space,
    /// the comments leading a child that starts there, the token.
    fn finish(self) -> Document {
        let mut parts = Vec::new();
        let mut comments = Vec::new();
        let mut leading = Vec::new();
        let mut previous: Option<String> = None;
        for item in self.items {
            match item {
                Item::Comments(document) => comments.push(document),
                Item::Leading(document) => leading.push(document),
                Item::Token {
                    written,
                    text: token,
                    space,
                } => {
                    let spaced = match space {
                        Space::None => false,
                        Space::One => true,
                        Space::Closing => previous
                            .as_deref()
                            .is_some_and(|previous| previous != ">" && swallows(previous)),
                    };
                    parts.append(&mut comments);
                    if spaced {
                        parts.push(text(" "));
                    }
                    parts.append(&mut leading);
                    parts.push(written);
                    previous = Some(token);
                }
            }
        }
        parts.append(&mut comments);
        parts.append(&mut leading);
        concat(parts)
    }
}

/// Whether `previous` written right before a `>` lexes as another token
/// than itself: `#+>` is one symbol.
fn swallows(previous: &str) -> bool {
    let joined = format!("{previous}>");
    let (tokens, diagnostics) = crate::lexer::Lexer::new(&joined).run();
    !diagnostics.is_empty()
        || tokens.first().is_none_or(|first| {
            first.span.text(&joined) != previous || first.kind == TokenKind::EndOfInput
        })
}
