//! Non-fatal lexer/parser errors.

use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub severity: Severity,
    /// The identifier of the specification's rule that refuses the text,
    /// `lex.source` and the like, so that a tool comparing a refusal with
    /// the formal model's names the same rule the book does. Every
    /// diagnostic the lexer and the parser emit names one: the label the
    /// book's grammar throws where it refuses (`r[syntax.peg]`), or the
    /// rule of the side condition the derived tree breaks
    /// (`r[syntax.reserved-word]`, `r[syntax.module-class-access]`,
    /// `r[syntax.language-id.unknown]`).
    pub rule: Option<&'static str>,
}

impl Diagnostic {
    /// An error the specification's rule `rule` refuses the text under.
    pub fn refusal(span: Span, message: impl Into<String>, rule: &'static str) -> Diagnostic {
        Diagnostic {
            span,
            message: message.into(),
            severity: Severity::Error,
            rule: Some(rule),
        }
    }
}
