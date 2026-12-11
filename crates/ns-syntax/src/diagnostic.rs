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
    /// the formal model's names the same rule the book does. Every lexer
    /// diagnostic names one; a parser diagnostic does not yet.
    pub rule: Option<&'static str>,
}

impl Diagnostic {
    pub fn error(span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span,
            message: message.into(),
            severity: Severity::Error,
            rule: None,
        }
    }

    /// An error the specification's rule `rule` refuses the text under.
    pub fn refusal(span: Span, message: impl Into<String>, rule: &'static str) -> Diagnostic {
        Diagnostic {
            rule: Some(rule),
            ..Diagnostic::error(span, message)
        }
    }
}
