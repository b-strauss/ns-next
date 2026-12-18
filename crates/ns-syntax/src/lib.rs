#![warn(clippy::all)]

//! Lexer, AST, and parser for Newspeak's textual syntax, in each dialect a
//! module's language id selects (`ast::Dialect`).

pub mod ast;
mod attach;
pub mod comment;
pub mod diagnostic;
pub mod doc_comment;
pub mod lexer;
mod literal_values;
pub mod metadata;
mod parser;
mod positions;
mod printer;
pub mod span;
#[cfg(test)]
mod spec_tables;
pub mod token;

pub use ast::Module;
pub use comment::{Comment, CommentKind};
pub use diagnostic::{Diagnostic, Severity};
pub use doc_comment::DocComment;
pub use metadata::{Metadata, MetadataTarget, metadata_of};
pub use printer::{LineEnding, format, print_module};
pub use span::Span;
pub use token::{Token, TokenKind};

/// Lex `source` into tokens, in the dialect its first token selects
/// (`lexer::dialect_of`). Returns `Err` if any error-severity diagnostic was
/// produced, or if `source` is longer than a `Span` can address.
pub fn lex(source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    if let Some(diagnostic) = source_too_long(source.len()) {
        return Err(vec![diagnostic]);
    }
    let (tokens, diagnostics) = lexer::Lexer::new(source, lexer::dialect_of(source)).run();
    if has_error(&diagnostics) {
        Err(diagnostics)
    } else {
        Ok(tokens)
    }
}

/// Parse `source` into a [`Module`], every comment attached to the node it
/// belongs to (`ast::AttachedComment`). Returns `Err` on any error-severity
/// diagnostic (from either the lexer or the parser), or if `source` is
/// longer than a `Span` can address. The parser's diagnostics come in the
/// reference parser's order (`r[syntax.peg]`): a failure to derive first,
/// without the conditions on a tree, and where the module derives, the
/// conditions it breaks by position.
pub fn parse(source: &str) -> Result<Module, Vec<Diagnostic>> {
    let mut parsed = parse_unattached(source)?;
    if has_error(&parsed.diagnostics) {
        return Err(parser::derivation_failures_first(parsed.diagnostics));
    }
    attach::attach_clean_comments(
        &mut parsed.module,
        &parsed.tokens,
        &parsed.comments,
        source,
        &parsed.exclusions,
    );
    Ok(parsed.module)
}

/// The module [`parse`] builds for `source` where its only refusals are
/// object literals' gaps (`r[syntax.gap.object-literal]`), each read whole,
/// its comments not attached; `None` where anything else refuses it.
///
/// The editor recovery's exact reference in the tests reads the members of
/// a repaired text through it: such a text counts as accepted, and its
/// members have to come from `parse`'s own tree, never from
/// [`parse_for_editor`], whose recovery is what the reference checks.
/// Nothing compiles the module.
#[doc(hidden)]
pub fn parse_but_for_object_literal_gaps(source: &str) -> Option<Module> {
    let parsed = parse_unattached(source).ok()?;
    parsed
        .diagnostics
        .iter()
        .all(|diagnostic| {
            diagnostic.severity != Severity::Error || diagnostic.rule == "syntax.gap.object-literal"
        })
        .then_some(parsed.module)
}

/// The editor's bracket-repair pass over `source`'s tokens, its lexer's
/// refusals left aside: the tokens the editor's parse reads and one
/// diagnostic per closer the pass dropped or wrote.
///
/// The measuring run compares the pass with the minimal-cost repair of
/// the editor recovery's definition through it; nothing else calls it.
#[doc(hidden)]
pub fn bracket_repair(source: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let dialect = lexer::dialect_of(source);
    let (tokens, _) = lexer::Lexer::new(source, dialect).run();
    let repaired = parser::repair::repair(
        source,
        &tokens,
        dialect,
        parser::repair::RepairStart::Module,
    );
    (repaired.tokens, repaired.diagnostics)
}

/// What [`parse`] reads before it decides: the module, the parser's tokens
/// and diagnostics, the lexer's comments and the parser's exclusions from
/// the clean attachment.
struct Unattached {
    module: Module,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    exclusions: attach::Exclusions,
    diagnostics: Vec<Diagnostic>,
}

/// [`parse`]'s parse before its decision: `Err` for a source too long or
/// one the lexer refuses.
fn parse_unattached(source: &str) -> Result<Unattached, Vec<Diagnostic>> {
    if let Some(diagnostic) = source_too_long(source.len()) {
        return Err(vec![diagnostic]);
    }
    // Lexer-error gate: the parser assumes well-formed string/symbol lexemes,
    // so a token stream that carried lexer errors must not reach it.
    let dialect = lexer::dialect_of(source);
    let lexed = lexer::Lexer::new(source, dialect).run_keeping_comments();
    if has_error(&lexed.diagnostics) {
        return Err(lexed.diagnostics);
    }
    let mut parser =
        parser::Parser::in_dialect(source, lexed.tokens, dialect).keeping_dropped_failures();
    let module = parser.parse_module();
    let exclusions = parser.take_exclusions();
    let (tokens, diagnostics) = parser.into_parts();
    Ok(Unattached {
        module,
        tokens,
        comments: lexed.comments,
        exclusions,
        diagnostics,
    })
}

/// Parse `source` as a code body standing alone -- temporaries, then
/// statements, as a method's or a block's body is written -- the whole of
/// it, for a tool that compiles code outside any module, as the
/// debugger's evaluation does, read in `dialect`, the dialect of the module
/// the code stands in (`r[syntax.dialect]`). Returns `Err` on any
/// error-severity diagnostic, ordered as [`parse`] orders them; its comments are not
/// attached.
pub fn parse_code_body(
    source: &str,
    dialect: ast::Dialect,
) -> Result<ast::CodeBody, Vec<Diagnostic>> {
    if let Some(diagnostic) = source_too_long(source.len()) {
        return Err(vec![diagnostic]);
    }
    let (tokens, lexer_diagnostics) = lexer::Lexer::new(source, dialect).run();
    if has_error(&lexer_diagnostics) {
        return Err(lexer_diagnostics);
    }
    let mut parser = parser::Parser::in_dialect(source, tokens, dialect).keeping_dropped_failures();
    let body = parser.parse_whole_code_body();
    let (_, diagnostics) = parser.into_parts();
    if has_error(&diagnostics) {
        return Err(parser::derivation_failures_first(diagnostics));
    }
    Ok(body)
}

fn has_error(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

/// What [`parse_for_editor`] answers: a module for every source, recovered
/// where the source has errors, with what an editor reads beside it.
pub struct EditorParse {
    /// The lexer's tokens, before the parser splits any.
    pub tokens: Vec<Token>,
    pub module: Module,
    /// Every comment, in source order, consecutive `///` lines as one.
    pub comments: Vec<Comment>,
    /// The lexer's diagnostics, then the parser's.
    pub diagnostics: Vec<Diagnostic>,
}

/// Parse `source` for an editor, which shows a file while it is typed: a
/// lexer error does not stop the parse, and the module is answered even
/// when the source has errors, its comments attached as [`parse`] attaches
/// them. Its diagnostics are every one the lexer and the parser met, each
/// in the order it was met, the conditions on a tree among them where the
/// recovered module fails to derive. Nothing compiles such a module;
/// [`parse`] is the entry for that.
pub fn parse_for_editor(source: &str) -> EditorParse {
    if let Some(diagnostic) = source_too_long(source.len()) {
        return EditorParse {
            tokens: Vec::new(),
            module: empty_module(),
            comments: Vec::new(),
            diagnostics: vec![diagnostic],
        };
    }
    let dialect = lexer::dialect_of(source);
    let lexed = lexer::Lexer::new(source, dialect).run_keeping_comments();
    let mut parser = parser::Parser::in_dialect(source, lexed.tokens.clone(), dialect);
    let mut module = parser.parse_module();
    let exclusions = parser.take_exclusions();
    let (tokens, parser_diagnostics) = parser.into_parts();
    // A recovered tree's nodes need not span their children, which the
    // clean path's extents rest on: a source with an error takes the walk.
    if has_error(&lexed.diagnostics) || has_error(&parser_diagnostics) {
        attach::attach_comments(&mut module, &tokens, &lexed.comments, source);
    } else {
        attach::attach_clean_comments(&mut module, &tokens, &lexed.comments, source, &exclusions);
    }
    let mut diagnostics = lexed.diagnostics;
    diagnostics.extend(parser_diagnostics);
    EditorParse {
        tokens: lexed.tokens,
        module,
        comments: lexed.comments,
        diagnostics,
    }
}

/// The module of a source too long to lex: a root class with no name and
/// nothing in it.
fn empty_module() -> Module {
    let span = Span::new(0, 0);
    let body = ast::ClassBody {
        header_slots: Vec::new(),
        initializer_expressions: Vec::new(),
        members: Vec::new(),
        delimiters: None,
        members_delimiters: None,
        slot_delimiters: None,
        comments: Vec::new(),
        span,
    };
    Module {
        language_id: None,
        dialect: ast::Dialect::Newspeak3,
        category: None,
        root_class: ast::ClassDeclaration {
            access: None,
            name: ast::Identifier {
                name: String::new(),
                span,
            },
            type_parameters: None,
            factory: None,
            factory_return_type: None,
            factory_where_clause: None,
            superclass: None,
            mixin_applications: Vec::new(),
            instance_side: body,
            class_side: None,
            comments: Vec::new(),
            span,
        },
        comments: Vec::new(),
        span,
    }
}

/// The diagnostic refusing a source of `length` bytes when a `Span`, whose
/// offsets are `u32`, cannot address its end. Lexed, such a source would
/// wrap its offsets into spans that point at the wrong text, and every count
/// later bounded by source -- the image format's instruction and statement
/// counts among them -- would lose that bound. The book refuses it under
/// `r[lex.source]`, the rule the diagnostic names. Checked on the length
/// alone, before a byte is lexed; public for a tool that runs the lexer
/// itself (`ns-next-analyzer dump-tokens`).
pub fn source_too_long(length: usize) -> Option<Diagnostic> {
    match u32::try_from(length) {
        Ok(_) => None,
        Err(_) => Some(Diagnostic::refusal(
            Span::new(0, 0),
            format!(
                "source too long: {length} bytes, more than the {} a source may have",
                u32::MAX
            ),
            "lex.source",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::ast::Dialect;
    use super::{parse_code_body, source_too_long};

    #[test]
    fn a_code_body_standing_alone_parses_with_its_temporaries() {
        let Ok(body) = parse_code_body(
            "| total ::= 0. | total:: total + 1. total",
            Dialect::Newspeak3,
        ) else {
            panic!("the code body parses");
        };
        assert_eq!(body.temporaries.len(), 1);
        assert_eq!(body.statements.len(), 2);
    }

    #[test]
    fn a_code_body_standing_alone_is_the_whole_input() {
        let Err(diagnostics) = parse_code_body("count ) foo", Dialect::Newspeak3) else {
            panic!("a closing parenthesis ends no body here");
        };
        assert_eq!(
            diagnostics[0].message,
            "expected the end of the code, found RightParenthesis"
        );
    }

    /// A source of exactly `u32::MAX` bytes ends at the last offset a `Span`
    /// holds; one byte more is refused, without allocating either.
    #[test]
    fn a_source_past_four_gibibytes_is_refused() {
        let longest = u32::MAX as usize;
        assert!(source_too_long(0).is_none());
        assert!(source_too_long(longest).is_none());
        let Some(diagnostic) = source_too_long(longest + 1) else {
            panic!("a source of 2^32 bytes is refused");
        };
        assert_eq!(
            diagnostic.message,
            "source too long: 4294967296 bytes, more than the 4294967295 a source may have"
        );
        assert_eq!(diagnostic.severity, super::Severity::Error);
    }
}
