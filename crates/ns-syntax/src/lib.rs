#![warn(clippy::all)]

//! Lexer, AST, and parser for Newspeak's textual syntax, in each dialect a
//! module's language id selects (`ast::Dialect`).

pub mod ast;
mod attach;
pub mod comment;
pub mod convert;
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
mod work;

pub use ast::Module;
pub use comment::{Comment, CommentKind};
pub use convert::{convert, convert_source};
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
#[cfg(any(test, feature = "test-support"))]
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
    /// The lexer's diagnostics, then the repair pass's and the parser's
    /// merged by their start offsets, the repair pass's first at one
    /// offset.
    pub diagnostics: Vec<Diagnostic>,
}

/// Parse `source` for an editor, which shows a file while it is typed: a
/// lexer error does not stop the parse, and the module is answered even
/// when the source has errors, its comments attached as [`parse`] attaches
/// them. Nothing compiles such a module; [`parse`] is the entry for that.
///
/// A source [`parse`] accepts is answered as [`accepted_for_editor`]
/// answers it: `parse`'s module and no error. Any other is read by the
/// bracket-repair pass, R, which places the class skeleton and the members
/// and writes and drops only the closers its decisions need, and then by
/// the parser over R's tokens, which reads each placed group and member
/// with its end as the end of input and repairs where it refuses inside
/// them (`docs/design/frontend.md`, "Recovery"). Its tokens are the
/// lexer's; its diagnostics the lexer's, then R's and the parser's merged
/// by where they stand, R's first at one place.
pub fn parse_for_editor(source: &str) -> EditorParse {
    match lexed_for_editor(source) {
        Some(lexed) => parse_for_editor_lexed(source, lexed),
        None => EditorParse {
            tokens: Vec::new(),
            module: empty_module(),
            comments: Vec::new(),
            diagnostics: source_too_long(source.len()).into_iter().collect(),
        },
    }
}

/// [`parse_for_editor`]'s answer for `source` and the units of work its
/// lexer, repair pass and parser did (`work.rs`): every byte read and
/// every token fetched or peeked at, a re-read included, so that a test
/// holds the parse to linear work without a clock.
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub fn parse_for_editor_counting(source: &str) -> (EditorParse, u64) {
    work::counted(|| parse_for_editor(source))
}

/// The lexer's answer for `source`, in the dialect it decides before the
/// first token, as the editor's entries read it; `None` for a source
/// longer than a span can address, which [`parse_for_editor`] answers with
/// its one diagnostic. The language server's incremental entry lexes a
/// text once and hands the answer to [`accepted_for_editor_lexed`], then
/// to [`parse_for_editor_lexed`] where it falls back, so that a refused
/// text is not lexed twice.
pub fn lexed_for_editor(source: &str) -> Option<lexer::Lexed> {
    if source_too_long(source.len()).is_some() {
        return None;
    }
    Some(lexer::Lexer::new(source, lexer::dialect_of(source)).run_keeping_comments())
}

/// [`parse_for_editor`] over `lexed`, [`lexed_for_editor`]'s answer for
/// `source`.
pub fn parse_for_editor_lexed(source: &str, lexed: lexer::Lexed) -> EditorParse {
    debug_assert!(
        source_too_long(source.len()).is_none(),
        "a source too long for a span has no lexer's answer"
    );
    let dialect = lexer::dialect_of(source);
    let lexer::Lexed {
        tokens,
        comments,
        diagnostics: lexer_diagnostics,
    } = lexed;
    let read = editor_read(
        source,
        tokens,
        dialect,
        EditorReading {
            lexer_refused: has_error(&lexer_diagnostics),
            start: parser::repair::RepairStart::Module,
            depth: 0,
        },
        &mut 0,
        |parser| parser.parse_module(),
        |parser| parser.parse_module(),
    );
    match read {
        EditorRead::Accepted(accepted) => {
            accepted_answer(source, accepted, comments, lexer_diagnostics)
        }
        EditorRead::Repaired {
            read: mut module,
            tokens,
            diagnostics: repaired_diagnostics,
        } => {
            attach::attach_comments(&mut module, &tokens, &comments, source);
            let mut diagnostics = lexer_diagnostics;
            diagnostics.extend(repaired_diagnostics);
            EditorParse {
                tokens,
                module,
                comments,
                diagnostics,
            }
        }
    }
}

/// The editor's answer for a source [`parse`] accepts -- the lexer's
/// tokens read by the parser with no speculation of the recovery's -- or
/// `None` for a source with any error, the lexer's included.
pub fn accepted_for_editor(source: &str) -> Option<EditorParse> {
    accepted_for_editor_lexed(source, lexed_for_editor(source)?).ok()
}

/// [`accepted_for_editor`] over `lexed`, [`lexed_for_editor`]'s answer for
/// `source`, which it gives back where the source has an error.
pub fn accepted_for_editor_lexed(
    source: &str,
    lexed: lexer::Lexed,
) -> Result<EditorParse, lexer::Lexed> {
    accepted_of(
        source,
        lexed,
        lexer::dialect_of(source),
        FirstRead::Stopping,
    )
    .map_err(|(_, lexed)| lexed)
}

/// Whether `tokens` balance in each pair of brackets -- parentheses,
/// square brackets and braces, each pair counted on its own -- closing
/// every bracket they open and none they did not open. Every module
/// `parse` accepts does: the formal model proves it of the reference
/// parser (`parseText_accepted_balanced` in
/// `formal-model/FormalModel/Grammar/Composition.lean`), whose tokens the
/// lexer's are held to kind by kind by the lexer's differential run, an
/// interpolation's `\(` and `)` pieces of its string's tokens there as
/// here. So a source whose tokens do not balance is refused without a
/// read: one pass over the tokens, which the editor's parse of a source
/// `parse` accepts pays for and the parse of one with a closer missing
/// gains a read by.
fn brackets_balance(tokens: &[Token]) -> bool {
    let mut open = [0usize; 3];
    for token in tokens {
        let (pair, opens) = match token.kind {
            TokenKind::LeftParenthesis => (0, true),
            TokenKind::RightParenthesis => (0, false),
            TokenKind::LeftBracket => (1, true),
            TokenKind::RightBracket => (1, false),
            TokenKind::LeftBrace => (2, true),
            TokenKind::RightBrace => (2, false),
            _ => continue,
        };
        if opens {
            open[pair] += 1;
        } else if open[pair] == 0 {
            return false;
        } else {
            open[pair] -= 1;
        }
    }
    open == [0; 3]
}

/// How the editor's first read of a source reads one it refuses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstRead {
    /// Stopping at the first failure, which decides that the source is
    /// refused (`Parser::stopping_at_first_failure`); its refusals are
    /// not the book's.
    Stopping,
    /// To the end, as `parse` reads, for the book's refusals.
    ToTheEnd,
}

/// [`accepted_for_editor`] over the lexer's answer, or, where the source
/// is refused, the parser's diagnostics -- none where the lexer refuses
/// it, and no refusal of the book's where `read` stops -- and the lexer's
/// answer given back.
fn accepted_of(
    source: &str,
    lexed: lexer::Lexed,
    dialect: ast::Dialect,
    read: FirstRead,
) -> Result<EditorParse, (Vec<Diagnostic>, lexer::Lexed)> {
    let lexer::Lexed {
        tokens,
        comments,
        diagnostics: lexer_diagnostics,
    } = lexed;
    if has_error(&lexer_diagnostics) {
        return Err((
            Vec::new(),
            lexer::Lexed {
                tokens,
                comments,
                diagnostics: lexer_diagnostics,
            },
        ));
    }
    match plain_read(source, tokens, dialect, 0, read, &mut 0, |parser| {
        parser.parse_module()
    }) {
        Ok(accepted) => Ok(accepted_answer(
            source,
            accepted,
            comments,
            lexer_diagnostics,
        )),
        Err((refusals, tokens)) => Err((
            refusals,
            lexer::Lexed {
                tokens,
                comments,
                diagnostics: lexer_diagnostics,
            },
        )),
    }
}

/// The editor's answer for a source its plain read accepted: the module,
/// its comments attached as [`parse`] attaches them, and the lexer's
/// tokens, the read's splits undone.
fn accepted_answer(
    source: &str,
    accepted: PlainRead<Module>,
    comments: Vec<Comment>,
    lexer_diagnostics: Vec<Diagnostic>,
) -> EditorParse {
    let PlainRead {
        read: mut module,
        tokens,
        splits,
        diagnostics: parser_diagnostics,
        exclusions,
    } = accepted;
    attach::attach_clean_comments(&mut module, &tokens, &comments, source, &exclusions);
    let tokens = if splits.is_empty() {
        tokens
    } else {
        parser::unsplit(tokens, splits)
    };
    let mut diagnostics = lexer_diagnostics;
    diagnostics.extend(parser_diagnostics);
    EditorParse {
        tokens,
        module,
        comments,
        diagnostics,
    }
}

/// What a plain read the editor's first read accepted answers: the
/// reading, the parser's tokens and the splits that undo them to the
/// lexer's, its diagnostics, none an error, and its exclusions from the
/// clean attachment.
struct PlainRead<Read> {
    read: Read,
    tokens: Vec<Token>,
    splits: Vec<parser::Split>,
    diagnostics: Vec<Diagnostic>,
    exclusions: attach::Exclusions,
}

/// The editor's plain read of `tokens` with `parse`, which reads a module
/// or a side's members, its depth guard at `depth`: the parser without the
/// statements' re-look (`Parser::without_relook`), stopping at its first
/// failure where `read` says so. Its answer where it accepts them, or its
/// refusals -- none where it stops, or where the brackets do not balance,
/// which refuses them without a read -- and the tokens given back, the
/// splits undone.
///
/// The one first read decision 16 rests on in both of the editor's
/// entries, [`parse_for_editor`] and [`parse_members_for_editor`]. A read
/// without the statements' re-look reads as `parse` does, but for that
/// re-look, which only an error starts: on a source with an error it reads
/// on as `parse` does, never spending the recovery's budget. It is not the
/// editor's mode, whose closer bookkeeping was a measurable part of a
/// clean source's read; and it reads the lexer's own tokens, not a copy,
/// its splits undone after to give them back, since most sources need
/// none and the copy was measurable too.
fn plain_read<Read: PartialEq>(
    source: &str,
    tokens: Vec<Token>,
    dialect: ast::Dialect,
    depth: u32,
    read: FirstRead,
    steps: &mut usize,
    parse: impl Fn(&mut parser::Parser) -> Read,
) -> Result<PlainRead<Read>, (Vec<Diagnostic>, Vec<Token>)> {
    let reader = |tokens: Vec<Token>, read: FirstRead| {
        let parser = parser::Parser::in_dialect(source, tokens, dialect)
            .keeping_dropped_failures()
            .without_relook()
            .at_depth(depth);
        match read {
            FirstRead::Stopping => parser.stopping_at_first_failure(),
            FirstRead::ToTheEnd => parser,
        }
    };
    // Tokens whose brackets do not balance are refused, so that the
    // editor reads them with the repair pass at once, without a first
    // read up to its first failure.
    if read == FirstRead::Stopping && !brackets_balance(&tokens) {
        // A debug build reads them to the end, which refuses exactly what
        // `parse` refuses, in the editor's stack.
        #[cfg(debug_assertions)]
        {
            let mut parser = reader(tokens.clone(), FirstRead::ToTheEnd);
            drop(parse(&mut parser));
            let (_, diagnostics) = parser.into_parts();
            assert!(
                has_error(&diagnostics),
                "tokens whose brackets do not balance are refused"
            );
        }
        return Err((Vec::new(), tokens));
    }
    #[cfg(debug_assertions)]
    let given = tokens.clone();
    let mut parser = reader(tokens, read);
    let reading = parse(&mut parser);
    *steps += parser.steps();
    let exclusions = parser.take_exclusions();
    let (tokens, diagnostics, splits) = parser.into_parts_and_splits();
    // A debug build holds the stopping read to the read to the end: the
    // same answer whether the tokens are accepted, and the same reading
    // where they are.
    #[cfg(debug_assertions)]
    if read == FirstRead::Stopping {
        let mut to_the_end = reader(given.clone(), FirstRead::ToTheEnd);
        let whole = parse(&mut to_the_end);
        let (_, whole_diagnostics) = to_the_end.into_parts();
        debug_assert_eq!(
            has_error(&diagnostics),
            has_error(&whole_diagnostics),
            "the stopping read refuses exactly what the read to the end refuses"
        );
        debug_assert!(
            has_error(&whole_diagnostics) || whole == reading,
            "where the tokens are accepted, the stopping read is the read to the end"
        );
    }
    if has_error(&diagnostics) {
        let tokens = parser::unsplit(tokens, splits);
        #[cfg(debug_assertions)]
        debug_assert!(
            tokens == given,
            "the parser's splits undo to the lexer's tokens"
        );
        return Err((diagnostics, tokens));
    }
    #[cfg(debug_assertions)]
    debug_assert!(
        parser::unsplit(tokens.clone(), splits.clone()) == given,
        "the parser's splits undo to the lexer's tokens"
    );
    Ok(PlainRead {
        read: reading,
        tokens,
        splits,
        diagnostics,
        exclusions,
    })
}

/// Where the editor's read of some tokens starts and what it knows of
/// them before it reads.
#[derive(Clone, Copy)]
struct EditorReading {
    /// Whether the lexer refused the text: then no plain read accepts it,
    /// and it is read by R and the parser at once.
    lexer_refused: bool,
    start: parser::repair::RepairStart,
    /// The depth guard's level at the start (`Parser::at_depth`).
    depth: u32,
}

/// What [`editor_read`] answers.
enum EditorRead<Read> {
    /// The plain read accepted the tokens.
    Accepted(PlainRead<Read>),
    /// R and the parser read them: the reading, the lexer's tokens given
    /// back, and R's and the parser's diagnostics merged by where they
    /// start, the plain read's refusals after them where neither refused.
    Repaired {
        read: Read,
        tokens: Vec<Token>,
        diagnostics: Vec<Diagnostic>,
    },
}

/// The editor's read of `tokens`, which keeps decision 16 in both of its
/// entries ([`parse_for_editor`] and [`parse_members_for_editor`]): the
/// plain read with `plain`, stopping at its first failure, whose reading
/// is the answer where it accepts; otherwise R, started at
/// `reading.start`, and the parser over R's tokens in its editor mode,
/// reading with `placed`; and where neither reports an error, the plain
/// read's refusals, read to the end this once.
fn editor_read<Read: PartialEq>(
    source: &str,
    tokens: Vec<Token>,
    dialect: ast::Dialect,
    reading: EditorReading,
    steps: &mut usize,
    plain: impl Fn(&mut parser::Parser) -> Read,
    placed: impl FnOnce(&mut parser::Parser) -> Read,
) -> EditorRead<Read> {
    let tokens = if reading.lexer_refused {
        tokens
    } else {
        match plain_read(
            source,
            tokens,
            dialect,
            reading.depth,
            FirstRead::Stopping,
            steps,
            &plain,
        ) {
            Ok(accepted) => return EditorRead::Accepted(accepted),
            Err((_, given_back)) => given_back,
        }
    };
    let repaired = repaired_read(
        source,
        &tokens,
        dialect,
        reading.start,
        reading.depth,
        placed,
    );
    #[cfg(test)]
    {
        *steps += repaired.steps;
    }
    let mut diagnostics = merged_by_start(repaired.repair_diagnostics, repaired.parser_diagnostics);
    // Where the text is ambiguous and R's skeleton follows a reading that
    // derives while the grammar's ordered choice takes one that does not,
    // the repaired read finds no error: the refusals of the plain read,
    // read to the end now, stand, so that refused tokens always show an
    // error. The first read stopped at its first failure, since only this
    // rare case needs its refusals.
    let tokens = if reading.lexer_refused || has_error(&diagnostics) {
        tokens
    } else {
        match plain_read(
            source,
            tokens,
            dialect,
            reading.depth,
            FirstRead::ToTheEnd,
            steps,
            &plain,
        ) {
            // The stopping read refuses only what the read to the end
            // refuses (`Parser::stopping_at_first_failure`); were it ever
            // otherwise, the accepted answer is still the one decision 16
            // gives.
            Ok(accepted) => return EditorRead::Accepted(accepted),
            Err((refusals, given_back)) => {
                diagnostics.extend(refusals);
                given_back
            }
        }
    };
    EditorRead::Repaired {
        read: repaired.read,
        tokens,
        diagnostics,
    }
}

/// What [`parse_members_for_editor`] answers: the members a region holds
/// and its diagnostics.
pub struct MembersParse {
    pub members: Vec<ast::Member>,
    /// The parser's diagnostics where the side's member loop accepts the
    /// region; otherwise R's and the parser's merged by their start
    /// offsets, R's first at one offset, and where neither refuses the
    /// region the member loop's own refusals after them.
    pub diagnostics: Vec<Diagnostic>,
}

/// The members `region` of `source` holds, read as members of a side of
/// `place` in `dialect` with the editor's recovery; `tokens` are the
/// lexer's tokens of the whole `source`; spans are offsets into `source`.
/// `depth` is how deep the side's class is nested in its module: 0 for
/// the module's class, one more for each class it is a member of; the
/// depth guard (`r[syntax.nesting-limit]`) starts there, so that the
/// region nests no deeper than the module would let it. A side inside an
/// object literal is not a region.
///
/// The language server's incremental entry reads the members an edit
/// touched with it, keeping every other member of the last version
/// [`parse`] accepted (`docs/design/editor-support.md`). The region's
/// tokens are those that lie wholly inside it, followed by an end of
/// input at its end, and they are read as [`parse_for_editor`] reads a
/// module (`docs/design/frontend.md`, "Recovery"): where the side's member
/// loop accepts them -- a first read stopping at its first failure, made
/// where the brackets balance -- the answer is that loop's reading and no
/// error; otherwise R, started in the side, places the members and the
/// parser reads each placed member in its editor mode, and where neither
/// reports an error the member loop's refusals, read to the end this
/// once, are added, so that a region the loop refuses always shows one.
/// Its comments are not attached: [`attach_read_members_comments`]
/// attaches those the region holds.
pub fn parse_members_for_editor(
    source: &str,
    tokens: &[Token],
    dialect: ast::Dialect,
    region: Span,
    place: ast::SidePlace,
    depth: u32,
) -> MembersParse {
    members_for_editor(source, tokens, dialect, region, place, depth).parse
}

/// Attaches every comment of `comments` to the node it belongs to, as
/// [`parse_for_editor`] does for a source with errors (`attach.rs`'s
/// walk); `tokens` are `source`'s, as the lexer answers them.
pub fn attach_comments_for_editor(
    module: &mut Module,
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
) {
    attach::attach_comments(module, tokens, comments, source);
}

/// Attaches the comments of `side` -- a side of a module whose other nodes
/// hold the comments [`attach_comments_for_editor`] gave the whole module --
/// after the members `read`, each a run of member indices and the span of
/// `source` [`parse_members_for_editor`] read them from, replaced what
/// stood there: the comments in each span placed among the read members,
/// the members beside them and the side, and the side's `Inner` comments
/// after the first span counted afresh, so that the module holds what
/// [`attach_comments_for_editor`] would attach to it. The read members hold
/// no comment and no node holds one lying in a span; a class side is empty
/// after the read exactly where it was before. Its work grows with the
/// read members and the side, not with the module: the language server's
/// incremental entry keeps every other member with its comments
/// (`docs/design/editor-support.md`, "Incremental recovery").
pub fn attach_read_members_comments(
    side: &mut ast::ClassBody,
    read: &[(std::ops::Range<usize>, Span)],
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
) {
    attach::attach_read_members(side, read, tokens, comments, source);
}

/// [`parse_members_for_editor`]'s answer, and in a test the steps it took.
struct MembersRead {
    parse: MembersParse,
    /// The first read's, R's, the parser's over R's tokens and the read to
    /// the end's, as `EDITOR_STEPS_PER_TOKEN` counts them.
    #[cfg(test)]
    steps: usize,
}

/// [`parse_members_for_editor`], counting its steps in a test.
fn members_for_editor(
    source: &str,
    tokens: &[Token],
    dialect: ast::Dialect,
    region: Span,
    place: ast::SidePlace,
    depth: u32,
) -> MembersRead {
    let first = tokens.partition_point(|token| token.span.start < region.start);
    let mut region_tokens: Vec<Token> = tokens[first..]
        .iter()
        .take_while(|token| token.kind != TokenKind::EndOfInput && token.span.end <= region.end)
        .copied()
        .collect();
    region_tokens.push(Token {
        kind: TokenKind::EndOfInput,
        span: Span::new(region.end, region.end),
    });
    let mut steps = 0;
    let read = editor_read(
        source,
        region_tokens,
        dialect,
        EditorReading {
            lexer_refused: false,
            start: parser::repair::RepairStart::Side(place),
            depth,
        },
        &mut steps,
        |parser| parser.parse_side_members(place),
        |parser| parser.parse_placed_side_members(place),
    );
    let parse = match read {
        EditorRead::Accepted(accepted) => MembersParse {
            members: accepted.read,
            diagnostics: accepted.diagnostics,
        },
        EditorRead::Repaired {
            read, diagnostics, ..
        } => MembersParse {
            members: read,
            diagnostics,
        },
    };
    MembersRead {
        parse,
        #[cfg(test)]
        steps,
    }
}

/// What the editor's parse of a refused source reads: R's diagnostics, and
/// the parser's reading -- a module, or a side's members --, tokens,
/// diagnostics and skipped closers.
struct RepairedParse<Read> {
    read: Read,
    /// The parser's tokens and the closers it skipped, which only the
    /// editor's edits read (`editor_edits`).
    #[cfg(feature = "test-support")]
    tokens: Vec<Token>,
    repair_diagnostics: Vec<Diagnostic>,
    parser_diagnostics: Vec<Diagnostic>,
    #[cfg(feature = "test-support")]
    skipped_closers: Vec<parser::SkippedCloser>,
    /// R's steps and the parser's.
    #[cfg(test)]
    steps: usize,
}

/// R over the lexer's `tokens` of a module, then the parser over R's
/// tokens in the editor's mode.
#[cfg(feature = "test-support")]
fn repaired_parse(source: &str, tokens: &[Token], dialect: ast::Dialect) -> RepairedParse<Module> {
    repaired_read(
        source,
        tokens,
        dialect,
        parser::repair::RepairStart::Module,
        0,
        |parser| parser.parse_module(),
    )
}

/// R over `tokens`, started at `start`, then the parser over R's tokens
/// in the editor's mode, its depth guard at `depth`, reading them with
/// `read`.
fn repaired_read<Read>(
    source: &str,
    tokens: &[Token],
    dialect: ast::Dialect,
    start: parser::repair::RepairStart,
    depth: u32,
    read: impl FnOnce(&mut parser::Parser) -> Read,
) -> RepairedParse<Read> {
    let repaired = parser::repair::repair(source, tokens, dialect, start);
    // R's walks over its own tables are work no token read shows.
    #[cfg(feature = "test-support")]
    work::count(repaired.steps);
    let parser = parser::Parser::in_dialect(source, repaired.tokens, dialect).at_depth(depth);
    let mut parser = match start {
        parser::repair::RepairStart::Module => {
            parser.reading_repaired_stream(&repaired.placed, &repaired.classes)
        }
        parser::repair::RepairStart::Side(_) => {
            parser.reading_repaired_side(&repaired.placed, &repaired.classes)
        }
    };
    let read = read(&mut parser);
    #[cfg(test)]
    let steps = repaired.steps + parser.steps();
    let skipped_closers = parser.skipped_closers().to_vec();
    #[cfg_attr(
        not(feature = "test-support"),
        expect(unused_variables, reason = "only the editor's edits read the tokens")
    )]
    let (tokens, parser_diagnostics) = parser.into_parts();
    // A closer R wrote that the parser passed closed a group the parser
    // had closed already, reporting it, or that its own closer ended
    // (`Parser::push_group_bound`): R's diagnostic for it says nothing
    // true.
    let passed: std::collections::HashSet<usize> = skipped_closers
        .iter()
        .filter(|skipped| skipped.span.start == skipped.span.end)
        .filter_map(|skipped| skipped.repaired)
        .collect();
    let repair_diagnostics = repaired
        .diagnostics
        .into_iter()
        .zip(repaired.synthetic_of)
        .filter(|(_, synthetic)| synthetic.is_none_or(|index| !passed.contains(&index)))
        .map(|(diagnostic, _)| diagnostic)
        .collect();
    RepairedParse {
        read,
        #[cfg(feature = "test-support")]
        tokens,
        repair_diagnostics,
        parser_diagnostics,
        #[cfg(feature = "test-support")]
        skipped_closers,
        #[cfg(test)]
        steps,
    }
}

/// `first` and `second`, each in its order, merged by where each
/// diagnostic starts, `first`'s before `second`'s at one place.
fn merged_by_start(first: Vec<Diagnostic>, second: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut merged = Vec::with_capacity(first.len() + second.len());
    let mut second = second.into_iter().peekable();
    for diagnostic in first {
        while let Some(next) = second.next_if(|next| next.span.start < diagnostic.span.start) {
            merged.push(next);
        }
        merged.push(diagnostic);
    }
    merged.extend(second);
    merged
}

/// An edit the editor's recovery makes, a gap counted in the lexer's
/// tokens: a closer inserted before the token at `gap`, or the token at
/// `gap` deleted.
#[cfg(feature = "test-support")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEdit {
    Insert { gap: usize, kind: TokenKind },
    Delete { gap: usize },
}

/// The editor's edits on `source`, gaps counted in the lexer's tokens:
/// R's synthetic and dropped closers and the parser's inserted and
/// skipped ones, by gap, at one gap the insertions in their order before
/// the deletion. None for a source [`parse`] accepts.
///
/// The measuring run compares them with the minimal-cost repair of the
/// editor recovery's definition; nothing else calls it.
#[cfg(feature = "test-support")]
pub fn editor_edits(source: &str) -> Vec<EditorEdit> {
    if source_too_long(source.len()).is_some() {
        return Vec::new();
    }
    let dialect = lexer::dialect_of(source);
    let lexed = lexer::Lexer::new(source, dialect).run_keeping_comments();
    let lexed = match accepted_of(source, lexed, dialect, FirstRead::Stopping) {
        Ok(_) => return Vec::new(),
        Err((_, lexed)) => lexed,
    };
    let lexer_tokens: Vec<Token> = lexed
        .tokens
        .iter()
        .copied()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect();
    let repaired = repaired_parse(source, &lexed.tokens, dialect);
    let mut edits = Vec::new();
    // A zero-width token is an insertion before the first lexer token not
    // yet met; a lexer token the walk passes without meeting it was
    // dropped. A piece of a token the parser split starts inside a lexer
    // token already met.
    let mut next = 0;
    // A closer of R's the parser passed by stands for no edit: the group
    // it closed was closed earlier, by the parser's own insertion.
    let passed: std::collections::HashSet<usize> = repaired
        .skipped_closers
        .iter()
        .filter(|skipped| skipped.span.start == skipped.span.end)
        .map(|skipped| skipped.index)
        .collect();
    // The lexer's gap of each repaired token the walk matched with one.
    let mut gap_of = vec![None; repaired.tokens.len()];
    for (index, token) in repaired
        .tokens
        .iter()
        .enumerate()
        .filter(|(index, token)| token.kind != TokenKind::EndOfInput && !passed.contains(index))
    {
        if token.span.start == token.span.end {
            edits.push(EditorEdit::Insert {
                gap: next,
                kind: token.kind,
            });
            continue;
        }
        while next < lexer_tokens.len() && lexer_tokens[next].span.start < token.span.start {
            if lexer_tokens[next].span.end <= token.span.start {
                edits.push(EditorEdit::Delete { gap: next });
            }
            next += 1;
        }
        if next < lexer_tokens.len() && lexer_tokens[next].span.start == token.span.start {
            gap_of[index] = Some(next);
            next += 1;
        }
    }
    edits.extend((next..lexer_tokens.len()).map(|gap| EditorEdit::Delete { gap }));
    for skipped in &repaired.skipped_closers {
        if skipped.span.start == skipped.span.end {
            continue;
        }
        if let Some(gap) = gap_of.get(skipped.index).copied().flatten() {
            edits.push(EditorEdit::Delete { gap });
        }
    }
    edits.sort_by_key(|edit| match edit {
        EditorEdit::Insert { gap, .. } => (*gap, false),
        EditorEdit::Delete { gap } => (*gap, true),
    });
    edits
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
