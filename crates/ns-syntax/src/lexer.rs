//! Single-pass lexer for Newspeak source, in the dialect a module's first
//! token selects (`dialect_of`).

use std::borrow::Cow;

use crate::ast::Dialect;
use crate::comment::{
    Comment, CommentKind, continues_line_block, first_line_break, first_of_either,
};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    /// The dialect the source is lexed in, decided before its first token
    /// (`dialect_of`, `r[lex.next.dialect]`).
    dialect: Dialect,
    position: usize,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    diagnostics: Vec<Diagnostic>,
    /// The interpolations open at the cursor, the innermost last
    /// (`lex.next.string.interpolation`): a stack, not the call stack, so
    /// that an interpolation nested as deep as the text likes costs no
    /// native stack.
    interpolations: Vec<OpenInterpolation>,
}

/// An interpolation whose `\(` has been read and whose closing `)` has
/// not: where its string began, how many of the expression's own
/// parentheses are open, and how the string's text goes on after the
/// closing `)`.
struct OpenInterpolation {
    /// The string's first token, its opening quote through its first
    /// `\(`, at which an interpolation the text ends in is refused.
    head: Span,
    /// The `(` read inside the interpolation and not yet closed: only a
    /// `)` none of them takes closes the interpolation.
    parentheses: usize,
    /// The string's text after the closing `)`.
    text: InterpolatedText,
}

/// How an interpolated string's text is read after an interpolation.
enum InterpolatedText {
    /// A one-line string closed by `quote`.
    OneLine { quote: u8 },
    /// A multi-line string, with what its lines read so far decided.
    MultiLine(MultiLineText),
}

/// How a run of a string's text ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextEnd {
    /// At the string's closing delimiter, or at a refusal that ends it.
    Closed,
    /// At the `\(` of an interpolation, past it.
    Interpolation,
}

/// A source's tokens with its comments kept, for an editor: the parser and
/// the runtime never see a comment, so `run` drops them.
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub diagnostics: Vec<Diagnostic>,
}

/// §4.2's `specialCharacter`. `-` is not one: `binSel → (specialCharacter |
/// "-") specialCharacter*` lets it start a binary selector and nothing
/// more, so `+-` is `+` followed by `-`, and `x +-1` adds a negative one.
const SPECIAL: &[u8] = b"+*/\\~<>=&|@%,?!";

/// The words lexed as tokens of their own, so that a declaration can be
/// recognized by its first token; each is a name wherever the grammar takes
/// an identifier (`docs/spec/`, the rule `lex.unreserved-words`, whose
/// table the lexer's tests hold this one to).
const WORDS_WITH_TOKENS: [(&str, TokenKind); 4] = [
    ("class", TokenKind::Class),
    ("private", TokenKind::Private),
    ("public", TokenKind::Public),
    ("protected", TokenKind::Protected),
];

/// The dialect `source` is written in, decided before its first token is
/// lexed: NewspeakNext when its first token after whitespace and comments
/// is the identifier `NewspeakNext`, Newspeak3 otherwise
/// (`r[lex.next.dialect]`). It is the decision the parser makes from the
/// module's language id (`Module::dialect`, `r[syntax.language-id]`), made
/// here from the characters alone, since the lexer must know the dialect
/// before it reads the tokens the parser decides from. A source longer
/// than a span can address is Newspeak3, as the module answered for it is.
pub fn dialect_of(source: &str) -> Dialect {
    if crate::source_too_long(source.len()).is_some() {
        return Dialect::Newspeak3;
    }
    let mut lexer = Lexer::new(source, Dialect::Newspeak3);
    lexer.skip_trivia();
    let starts_word = lexer
        .peek()
        .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic());
    if starts_word {
        lexer.lex_word();
        if let Some(token) = lexer.tokens.last()
            && token.kind == TokenKind::Identifier
            && token.span.text(source) == "NewspeakNext"
        {
            return Dialect::NewspeakNext;
        }
    }
    Dialect::Newspeak3
}

/// Whether `byte` can start a binary selector.
fn starts_binary_selector(byte: u8) -> bool {
    byte == b'-' || SPECIAL.contains(&byte)
}

impl<'a> Lexer<'a> {
    /// A lexer of `source` in `dialect`, which is [`dialect_of`]'s for a
    /// module and the dialect of the module it stands in for a fragment.
    pub fn new(source: &'a str, dialect: Dialect) -> Lexer<'a> {
        Lexer {
            source,
            bytes: source.as_bytes(),
            dialect,
            position: 0,
            tokens: Vec::new(),
            comments: Vec::new(),
            diagnostics: Vec::new(),
            interpolations: Vec::new(),
        }
    }

    /// The dialect this lexer reads its source in.
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    pub fn run(self) -> (Vec<Token>, Vec<Diagnostic>) {
        let lexed = self.run_keeping_comments();
        (lexed.tokens, lexed.diagnostics)
    }

    pub fn run_keeping_comments(mut self) -> Lexed {
        while self.position < self.bytes.len() {
            self.skip_trivia();
            if self.position >= self.bytes.len() {
                break;
            }
            let start = self.position;
            let diagnostics = self.diagnostics.len();
            let one_line = self.in_one_line_interpolation();
            self.lex_one();
            self.refuse_line_break_in_one_line_literal(one_line, start, diagnostics);
        }
        // An interpolation the text ends in is refused once, at the head of
        // the innermost string still open (`lex.next.string.interpolation`):
        // the reading stops there, as at every refusal the book states.
        if let Some(open) = self.interpolations.last() {
            self.diagnostics.push(Diagnostic::refusal(
                open.head,
                "an interpolation is not closed by a `)` before the end of the text",
                "lex.next.string.interpolation",
            ));
        }
        self.interpolations.clear();
        self.push(TokenKind::EndOfInput, self.position, self.position);
        Lexed {
            tokens: self.tokens,
            comments: self.comments,
            diagnostics: self.diagnostics,
        }
    }

    fn skip_trivia(&mut self) {
        let one_line = self.in_one_line_interpolation();
        loop {
            let start = self.position;
            let diagnostics = self.diagnostics.len();
            match self.peek() {
                // The run counted in a local, not `self.position` stored at
                // every byte: indentation is most of a source's whitespace.
                Some(byte) if byte.is_ascii_whitespace() => {
                    let run = self.bytes[self.position..]
                        .iter()
                        .take_while(|byte| byte.is_ascii_whitespace())
                        .count();
                    crate::work::count(run);
                    self.position += run;
                }
                Some(b'(') if self.peek_at(1) == Some(b'*') => self.skip_block_comment(),
                Some(b'/') if self.starts_line_comment(0) => self.skip_line_comment(),
                _ => break,
            }
            self.refuse_line_break_in_one_line_literal(one_line, start, diagnostics);
        }
    }

    /// Whether the innermost open interpolation is a one-line string's.
    fn in_one_line_interpolation(&self) -> bool {
        matches!(
            self.interpolations.last(),
            Some(OpenInterpolation {
                text: InterpolatedText::OneLine { .. },
                ..
            })
        )
    }

    /// A one-line string stands on one line, its interpolations included
    /// (`lex.next.string.one-line`, `lex.next.string.interpolation`): a
    /// piece read from `start` inside a one-line string's interpolation,
    /// `one_line`, that holds a line break is refused at its first -- in
    /// whitespace, in a block comment, in a multi-line string, whose
    /// opening needs one -- unless the piece was refused for its own
    /// reason, which the diagnostics past `diagnostics` say. A line feed
    /// or a carriage return byte is never part of a longer UTF-8
    /// character, so the bytes are searched as they are.
    fn refuse_line_break_in_one_line_literal(
        &mut self,
        one_line: bool,
        start: usize,
        diagnostics: usize,
    ) {
        if !one_line || self.diagnostics.len() != diagnostics {
            return;
        }
        if let Some(offset) = self.bytes[start..self.position]
            .iter()
            .position(|byte| matches!(byte, b'\n' | b'\r'))
        {
            let line_break = start + offset;
            self.diagnostics.push(Diagnostic::refusal(
                Span::from_offsets(line_break, line_break + 1),
                "a one-line string's interpolation holds no line break",
                "lex.next.string.one-line",
            ));
        }
    }

    fn skip_block_comment(&mut self) {
        let start = self.position;
        self.position += 2;
        let mut depth = 1u32;
        while depth > 0 {
            match (self.peek(), self.peek_at(1)) {
                (Some(b'('), Some(b'*')) => {
                    self.position += 2;
                    depth += 1;
                }
                (Some(b'*'), Some(b')')) => {
                    self.position += 2;
                    depth -= 1;
                    if depth == 0 {
                        self.comments.push(Comment {
                            kind: CommentKind::Block,
                            span: Span::from_offsets(start, self.position),
                        });
                    }
                }
                // Straight to the next byte that can open or close a
                // comment, rather than one byte at a time through the text.
                (Some(_), _) => {
                    let rest = &self.bytes[self.position + 1..];
                    let skipped = 1 + first_of_either(rest, b'(', b'*').unwrap_or(rest.len());
                    crate::work::count(skipped);
                    self.position += skipped;
                }
                (None, _) => {
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(start, self.position),
                        "unterminated comment",
                        "lex.comment.block",
                    ));
                    self.comments.push(Comment {
                        kind: CommentKind::Block,
                        span: Span::from_offsets(start, self.position),
                    });
                    return;
                }
            }
        }
    }

    /// Whether ns-next's `///` line comment starts `offset` bytes ahead.
    /// It is a deviation from §4.2, whose `binSel` admits `///` and every
    /// run of special characters containing it; a comment wherever it
    /// stands is what a reader expects (`docs/spec/`, the rule
    /// `lex.comment.line`, and its appendix's "Differences from Bracha's
    /// Newspeak").
    fn starts_line_comment(&self, offset: usize) -> bool {
        let start = self.position + offset;
        self.bytes.get(start..start + 3) == Some(b"///".as_slice())
    }

    /// Whether a `:` that ends a keyword stands `offset` bytes ahead:
    /// one that no second `:` and no `=` follows (`lex.keyword`).
    fn keyword_colon_at(&self, offset: usize) -> bool {
        self.peek_at(offset) == Some(b':') && !matches!(self.peek_at(offset + 1), Some(b':' | b'='))
    }

    /// Whether the byte `offset` ahead continues a binary selector: a
    /// special character that does not start a line comment.
    fn continues_binary_selector(&self, offset: usize) -> bool {
        self.peek_at(offset)
            .is_some_and(|byte| SPECIAL.contains(&byte))
            && !self.starts_line_comment(offset)
    }

    /// A `///` comment, to the end of its line. It joins the comment before
    /// it when the two form one block (`continues_line_block`), so a reader
    /// gets one comment, with one text, per block.
    fn skip_line_comment(&mut self) {
        let start = self.position;
        self.position = first_line_break(&self.bytes[start..])
            .map_or(self.bytes.len(), |length| start + length);
        crate::work::count(self.position - start);
        let span = Span::from_offsets(start, self.position);
        if let Some(previous) = self.comments.last_mut()
            && previous.kind == CommentKind::Line
            && continues_line_block(self.source, previous.span, start)
        {
            previous.span = previous.span.merge(span);
            return;
        }
        self.comments.push(Comment {
            kind: CommentKind::Line,
            span,
        });
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::from_offsets(start, end),
        });
    }

    /// The byte at the cursor: every byte the lexer reads one at a time,
    /// counted as a unit of the editor's work (`crate::work`), as are the
    /// runs it reads at once.
    fn peek(&self) -> Option<u8> {
        crate::work::count(1);
        self.bytes.get(self.position).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        crate::work::count(1);
        self.bytes.get(self.position + offset).copied()
    }

    fn lex_one(&mut self) {
        let start = self.position;
        let byte = self.bytes[self.position];
        match byte {
            // Inside an interpolation a `(` is counted, so that only the
            // `)` none takes closes it (`lex.next.string.interpolation`).
            b'(' => {
                if let Some(open) = self.interpolations.last_mut() {
                    open.parentheses += 1;
                }
                self.single(TokenKind::LeftParenthesis)
            }
            b')' => match self.interpolations.last_mut() {
                Some(open) if open.parentheses == 0 => self.lex_string_after_interpolation(),
                Some(open) => {
                    open.parentheses -= 1;
                    self.single(TokenKind::RightParenthesis)
                }
                None => self.single(TokenKind::RightParenthesis),
            },
            b'[' => self.single(TokenKind::LeftBracket),
            b']' => self.single(TokenKind::RightBracket),
            b'{' => self.single(TokenKind::LeftBrace),
            b'}' => self.single(TokenKind::RightBrace),
            // NewspeakNext returns with the word `return` and writes a
            // return type after `->` (`r[lex.next.caret-refused]`): `^`
            // begins none of its tokens. Named here, and the rest read on,
            // so that the editor keeps the module after it.
            b'^' if self.dialect == Dialect::NewspeakNext => {
                self.position += 1;
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(start, self.position),
                    "`^` is not NewspeakNext syntax; a return is written `return expression` \
                     and a return type `-> <Type>`",
                    "lex.next.caret-refused",
                ));
            }
            b'^' => self.single(TokenKind::Caret),
            b'.' => self.single(TokenKind::Dot),
            b';' => self.single(TokenKind::Semicolon),
            // Smalltalk's literal array. Newspeak has none -- neither the
            // specification's `literal` (§5.1) nor the canonical grammar --
            // and writes a tuple, `{ 1. 2 }`, instead (§5.1.7). Named here,
            // because a bare `#` would surface as an unrelated error.
            b'#' if self.peek_at(1) == Some(b'(') => {
                self.position += 1;
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(start, self.position),
                    "`#( ... )` is not Newspeak syntax; a tuple is written `{ element. element }`",
                    "lex.literal-array-refused",
                ));
            }
            b'#' => self.lex_symbol(),
            // In NewspeakNext the bar is read by maximal munch, as every
            // special character is: a run of exactly one `|` is the bar, of
            // exactly `||` the double bar, and any longer run a binary
            // selector (`lex.next.binary-selector`).
            b'|' if self.dialect == Dialect::NewspeakNext => {
                let mut length = 1;
                while self.continues_binary_selector(length) {
                    length += 1;
                }
                match length {
                    1 => self.single(TokenKind::Bar),
                    2 if self.peek_at(1) == Some(b'|') => {
                        self.position += 2;
                        self.push(TokenKind::DoubleBar, start, self.position);
                    }
                    _ => self.lex_operator(),
                }
            }
            b'|' => {
                if self.peek_at(1) == Some(b'|') {
                    self.position += 2;
                    self.push(TokenKind::DoubleBar, start, self.position);
                } else if self.continues_binary_selector(1) {
                    // `|` starting a multi-character run (`|>`, `|=`, ...) is a
                    // binary selector, not a slot/temporary delimiter.
                    self.lex_operator();
                } else {
                    self.single(TokenKind::Bar);
                }
            }
            b':' => {
                if self.peek_at(1) == Some(b':') && self.peek_at(2) == Some(b'=') {
                    self.position += 3;
                    self.push(TokenKind::ColonColonEquals, start, self.position);
                } else if self.peek_at(1) == Some(b'=') {
                    // Smalltalk's assignment. §5.4.3 gives Newspeak one
                    // assignment form, the setter send, and nothing in the
                    // specification's grammar, the canonical grammar, Primordial
                    // Soup or SOMns accepts `:=`. Named here, because split into
                    // `:` and `=` it would surface as an unrelated parse error
                    // further on.
                    self.position += 2;
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(start, self.position),
                        "`:=` is not Newspeak syntax; a setter send is written `name:: expression`",
                        "lex.assignment-refused",
                    ));
                } else {
                    self.single(TokenKind::Colon);
                }
            }
            b'r' if self.dialect == Dialect::NewspeakNext && self.raw_prefix_stands() => {
                self.scan_raw_string();
                self.push(TokenKind::String, start, self.position);
            }
            _ if byte == b'_' || byte.is_ascii_alphabetic() => self.lex_word(),
            _ if byte.is_ascii_digit() => self.lex_number(),
            b'"' if self.dialect == Dialect::NewspeakNext
                && self.stands_at(0, MULTI_LINE_QUOTES.as_bytes()) =>
            {
                match self.scan_multi_line_string(start, MultiLineForm::ESCAPED) {
                    (TextEnd::Interpolation, Some(text)) => {
                        self.open_interpolation(start, InterpolatedText::MultiLine(text));
                    }
                    _ => self.push(TokenKind::String, start, self.position),
                }
            }
            b'\'' | b'"' if self.dialect == Dialect::NewspeakNext => {
                self.position += 1;
                match self.scan_one_line_text(start, byte, true) {
                    TextEnd::Interpolation => {
                        self.open_interpolation(start, InterpolatedText::OneLine { quote: byte });
                    }
                    TextEnd::Closed => self.push(TokenKind::String, start, self.position),
                }
            }
            b'\'' => self.lex_string(),
            b'"' => self.lex_double_quoted_string(),
            // §4.2's `decimalNum → ["-"] digits ...`: a `-` against a digit is
            // a negative literal's sign wherever a literal can stand. Where a
            // binary message can, the PEG takes it as the selector instead
            // (`3 -4` subtracts), which only the parser knows, so the parser
            // splits it there (`Parser::split_negative_number`).
            _ if byte == b'-'
                && self
                    .peek_at(1)
                    .is_some_and(|next_byte| next_byte.is_ascii_digit()) =>
            {
                self.lex_number()
            }
            _ if starts_binary_selector(byte) => self.lex_operator(),
            _ => {
                // Decode the real UTF-8 character at `self.position` rather than
                // Latin-1-decoding a single byte: `byte as char` mangles a
                // multi-byte codepoint (e.g. `é` -> `Ã©`, reported twice) and
                // leaves the span ending mid-codepoint, which panics later in
                // `Span::text`. Advance by the whole character; one diagnostic per
                // stray character, span aligned to codepoint boundaries.
                let character = self.source[self.position..]
                    .chars()
                    .next()
                    .unwrap_or('\u{FFFD}');
                self.position += character.len_utf8();
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(start, self.position),
                    format!("unexpected character {character:?}"),
                    "lex.source",
                ));
            }
        }
    }

    fn single(&mut self, kind: TokenKind) {
        let start = self.position;
        self.position += 1;
        self.push(kind, start, self.position);
    }

    fn lex_word(&mut self) {
        let start = self.position;
        while matches!(self.peek(), Some(byte) if byte == b'_' || byte.is_ascii_alphanumeric()) {
            self.position += 1;
        }
        // keyword / setter-keyword?
        if self.peek() == Some(b':') {
            if self.peek_at(1) == Some(b'=')
                || (self.peek_at(1) == Some(b':') && self.peek_at(2) == Some(b'='))
            {
                // `id::=` -> Identifier then ColonColonEquals, and `id:=` ->
                // Identifier then the `:` arm's refusal of `:=`. Emit the bare
                // word and let `lex_one`'s `:` arm take the rest.
                let kind = self.word_kind(start, self.position);
                self.push(kind, start, self.position);
                return;
            }
            if self.peek_at(1) == Some(b':') {
                self.position += 2;
                self.push(TokenKind::SetterKeyword, start, self.position);
                return;
            }
            self.position += 1;
            self.push(TokenKind::Keyword, start, self.position);
            return;
        }
        let kind = self.word_kind(start, self.position);
        self.push(kind, start, self.position);
    }

    fn word_kind(&self, start: usize, end: usize) -> TokenKind {
        let word = &self.source[start..end];
        WORDS_WITH_TOKENS
            .iter()
            .find(|(spelling, _)| *spelling == word)
            .map_or(TokenKind::Identifier, |(_, kind)| *kind)
    }

    fn lex_operator(&mut self) {
        let start = self.position;
        // Fixed single-character punctuation that also happens to be `specialCharacter`.
        let byte = self.bytes[self.position];
        let next = self.peek_at(1);
        // `<:` is §6.2's `mixinOperator`, taken as one token even though `<`
        // alone is a `specialCharacter` that a binary selector may start with.
        // The longest match is safe because `:` is *not* a `specialCharacter`
        // (the specification's lexical grammar, `specialCharacter`), so no
        // binary selector spelled `<:` exists that a program could have meant
        // instead. `<` and `<=` are unaffected: neither is followed by `:`.
        // NewspeakNext has no mixin operator (`lex.next.binary-selector`):
        // there `<:` is `<` and `:`.
        if byte == b'<' && next == Some(b':') && self.dialect == Dialect::Newspeak3 {
            self.position += 2;
            self.push(TokenKind::MixinOperator, start, self.position);
            return;
        }
        // §5.6's asynchronous send token. No binary selector is spelled `<-`,
        // since `-` cannot continue one, so the three characters are
        // unambiguous.
        if byte == b'<' && next == Some(b'-') && self.peek_at(2) == Some(b':') {
            self.position += 3;
            self.push(TokenKind::EventualSendOperator, start, self.position);
            return;
        }
        let is_run_of_two_plus = self.continues_binary_selector(1);
        if !is_run_of_two_plus {
            match byte {
                b'=' => return self.single(TokenKind::Equals),
                b'<' => return self.single(TokenKind::LessThan),
                b'>' => return self.single(TokenKind::GreaterThan),
                _ => {}
            }
        }
        // `::=` / `:=` are handled in `lex_one`'s `:` arm before we get here; a
        // binary selector is its first character and the special characters
        // after it.
        self.position += 1;
        while self.continues_binary_selector(0) {
            self.position += 1;
        }
        self.push(TokenKind::BinarySelector, start, self.position);
    }

    /// §4.2's `num → radixNum | decimalNum`. Each optional part is taken only
    /// when it is complete -- a radix `r` with an extended digit after it, a
    /// fraction's `.` with a digit -- so `16r` is `16` followed by `r`, and
    /// `1.foo` a `1` and a statement's end. Only `decimalNum` has a leading
    /// `-`, so `-16rFF` is `-16` followed by the name `rFF`. NewspeakNext
    /// reads two things more: a `_` between two digits of any of the
    /// number's runs (`r[lex.next.number.separator]`) and an integer
    /// after the base prefix `0x`, `0o` or `0b`
    /// (`r[lex.next.number.prefix]`), and refuses a number that a
    /// misplaced separator follows.
    fn lex_number(&mut self) {
        let start = self.position;
        let negative = self.peek() == Some(b'-');
        if negative {
            self.position += 1;
        }
        let digits_start = self.position;
        if let Some(is_base_digit) = self.base_prefix() {
            self.position += 2;
            self.eat_digits_of(is_base_digit);
        } else {
            self.lex_radix_or_decimal_number(negative);
        }
        if self.dialect == Dialect::NewspeakNext && self.separator_misplaced(digits_start) {
            if negative {
                // The sign is the binary selector it is before any number
                // (`r[lex.number.sign]`), so that the refusal stands at the
                // number's first digit, where the next call finds it.
                self.position = digits_start;
                self.push(TokenKind::BinarySelector, start, digits_start);
                return;
            }
            self.refuse_misplaced_separator(digits_start);
            return;
        }
        self.push(TokenKind::Number, start, self.position);
    }

    /// A radix or decimal number's digits, fraction and exponent, the
    /// cursor at its first digit.
    fn lex_radix_or_decimal_number(&mut self, negative: bool) {
        self.eat_digits_of(is_decimal_digit);
        let extended_digit_at = |offset: usize| self.peek_at(offset).is_some_and(is_extended_digit);
        let radix = !negative
            && self.peek() == Some(b'r')
            && (extended_digit_at(1) || (self.peek_at(1) == Some(b'-') && extended_digit_at(2)));
        if radix {
            self.position += 1; // `r`
            if self.peek() == Some(b'-') {
                self.position += 1;
            }
            self.eat_digits_of(is_extended_digit);
            if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(is_extended_digit) {
                self.position += 1;
                self.eat_digits_of(is_extended_digit);
            }
        } else if self.peek() == Some(b'.')
            && self.peek_at(1).is_some_and(|byte| byte.is_ascii_digit())
        {
            self.position += 1;
            self.eat_digits_of(is_decimal_digit);
        }
        if self.peek() == Some(b'e') && self.exponent_follows() {
            self.position += 1;
            if self.peek() == Some(b'-') {
                self.position += 1;
            }
            self.eat_digits_of(is_decimal_digit);
        }
    }

    /// NewspeakNext's base prefix at the cursor -- `0x`, `0o` or `0b` that a
    /// digit of its base follows -- as its digits' test
    /// (`r[lex.next.number.prefix]`); none in Newspeak3 and where no digit
    /// of the base follows, `0x` alone being `0` and `x`.
    fn base_prefix(&self) -> Option<fn(u8) -> bool> {
        if self.dialect != Dialect::NewspeakNext || self.peek() != Some(b'0') {
            return None;
        }
        let is_base_digit: fn(u8) -> bool = match self.peek_at(1)? {
            b'x' => is_hexadecimal_digit,
            b'o' => is_octal_digit,
            b'b' => is_binary_digit,
            _ => return None,
        };
        self.peek_at(2)
            .is_some_and(is_base_digit)
            .then_some(is_base_digit)
    }

    /// Whether the number from `digits_start` to the cursor is followed by
    /// a separator no digit can take (`r[lex.next.number.separator]`): `__`
    /// or `_.`, or, after the number `0`, a base prefix's letter and `_`.
    fn separator_misplaced(&self, digits_start: usize) -> bool {
        let after = |offset: usize| self.peek_at(offset);
        let doubled_or_before_point =
            after(0) == Some(b'_') && matches!(after(1), Some(b'_' | b'.'));
        let after_bare_prefix = self.position == digits_start + 1
            && self.bytes[digits_start] == b'0'
            && matches!(after(0), Some(b'x' | b'o' | b'b'))
            && after(1) == Some(b'_');
        doubled_or_before_point || after_bare_prefix
    }

    /// Refuses the number from `digits_start` to the cursor and the
    /// misplaced separator after it -- a base prefix's letter, then the
    /// run of `_` -- as one diagnostic, and goes on after them.
    fn refuse_misplaced_separator(&mut self, digits_start: usize) {
        if matches!(self.peek(), Some(b'x' | b'o' | b'b')) {
            self.position += 1;
        }
        while self.peek() == Some(b'_') {
            self.position += 1;
        }
        self.diagnostics.push(Diagnostic::refusal(
            Span::from_offsets(digits_start, self.position),
            "a `_` in a number stands between two digits, one at a time",
            "lex.next.number.separator",
        ));
    }

    fn exponent_follows(&self) -> bool {
        let mut offset = 1;
        if self.peek_at(offset) == Some(b'-') {
            offset += 1;
        }
        self.peek_at(offset)
            .is_some_and(|byte| byte.is_ascii_digit())
    }

    /// A run of the digits `is_digit_of` holds of; in NewspeakNext a `_`
    /// that such a digit follows continues it
    /// (`r[lex.next.number.separator]`).
    fn eat_digits_of(&mut self, is_digit_of: fn(u8) -> bool) {
        loop {
            match self.peek() {
                Some(byte) if is_digit_of(byte) => self.position += 1,
                Some(b'_')
                    if self.dialect == Dialect::NewspeakNext
                        && self.peek_at(1).is_some_and(is_digit_of) =>
                {
                    self.position += 2;
                }
                _ => return,
            }
        }
    }

    fn lex_string(&mut self) {
        let start = self.position;
        self.position += 1; // opening quote
        loop {
            match self.peek() {
                None => {
                    // A `#'` that reaches the end unclosed is refused here
                    // as well, at its quote: the book refers it to this rule.
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(start, self.position),
                        "unterminated string literal",
                        "lex.string.single-quoted",
                    ));
                    break;
                }
                Some(b'\'') => {
                    if self.peek_at(1) == Some(b'\'') {
                        self.position += 2;
                    } else {
                        self.position += 1;
                        break;
                    }
                }
                Some(_) => self.position += 1,
            }
        }
        self.push(TokenKind::String, start, self.position);
    }

    fn lex_symbol(&mut self) {
        let start = self.position;
        self.position += 1; // '#'
        match self.peek() {
            // NewspeakNext's quoted symbol, `#` and a one-line string of
            // either quote, its escapes applying (`lex.next.symbol.quoted`).
            // `"""` begins a multi-line string wherever it stands, and a
            // quoted symbol's string is a one-line string, so `#"""` is a
            // `#` no symbol's form follows.
            Some(b'\'' | b'"')
                if self.dialect == Dialect::NewspeakNext
                    && !self.stands_at(0, MULTI_LINE_QUOTES.as_bytes()) =>
            {
                let opening = self.position;
                let quote = self.bytes[opening];
                self.position += 1;
                self.scan_one_line_text(opening, quote, false);
            }
            Some(b'\'') => {
                self.lex_string();
                self.tokens.pop(); // replace String token with Symbol span
            }
            // §4.2's `sym → str | kws | binSel | id`: an identifier, or a run
            // of keywords each ending in its colon (`#at:put:`). A word after
            // the last colon belongs to the symbol only when its own colon
            // follows, so `#at:put` is `#at:` followed by `put`. A colon
            // ends a keyword only where `lex.keyword` lets it, with no
            // second `:` and no `=` after it: `#at:=` is `#at` and the
            // refused `:=`, `#at::` is `#at`, `:` and `:`. A further keyword
            // is an identifier first, so it begins with a letter or `_`:
            // `#at:1x:` is `#at:`, `1` and `x:`.
            Some(byte) if starts_identifier(byte) => {
                self.eat_word();
                while self.keyword_colon_at(0) {
                    self.position += 1;
                    let after_colon = self.position;
                    if !self.peek().is_some_and(starts_identifier) {
                        break;
                    }
                    self.eat_word();
                    if self.position == after_colon || !self.keyword_colon_at(0) {
                        self.position = after_colon;
                        break;
                    }
                }
            }
            // §4.2's `binSel`: a run of special characters, `||` among its
            // starts, since no token `||` is read after a `#` (`#||`,
            // `#||>`); it ends before `///`, which begins a line comment
            // wherever it stands.
            Some(byte) if starts_binary_selector(byte) && !self.starts_line_comment(0) => {
                self.position += 1;
                while self.continues_binary_selector(0) {
                    self.position += 1;
                }
            }
            _ => {
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(start, self.position),
                    "expected symbol after `#`",
                    "lex.symbol",
                ));
            }
        }
        self.push(TokenKind::Symbol, start, self.position);
    }

    /// NewspeakNext's one-line string text from the cursor, past its
    /// opening quote or the `)` that closed an interpolation, to past its
    /// closing `quote` or, where `interpolates`, past the `\(` of an
    /// interpolation (`lex.next.string`, `lex.next.string.interpolation`):
    /// a quote is never doubled, and a `\` begins an escape (`escape_at`).
    /// An escape no rule takes is refused at its `\` and the string goes on
    /// after it -- a quoted symbol's `\(` among them, since a symbol does
    /// not interpolate; a line break before the closing quote is refused
    /// where it stands and ends the string past it, so that the string
    /// stands for the refused text; a string the text ends in is refused
    /// at its opening quote, `opening`.
    fn scan_one_line_text(&mut self, opening: usize, quote: u8, interpolates: bool) -> TextEnd {
        loop {
            match self.peek() {
                None => {
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(opening, self.position),
                        "unterminated string literal",
                        "lex.next.string",
                    ));
                    return TextEnd::Closed;
                }
                Some(byte) if byte == quote => {
                    self.position += 1;
                    return TextEnd::Closed;
                }
                Some(b'\\') if interpolates && self.peek_at(1) == Some(b'(') => {
                    self.position += 2;
                    return TextEnd::Interpolation;
                }
                Some(b'\\') => self.scan_escape(),
                Some(b'\n' | b'\r') => {
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(self.position, self.position + 1),
                        "a line break ends a one-line string before its closing quote",
                        "lex.next.string.one-line",
                    ));
                    self.position += 1;
                    return TextEnd::Closed;
                }
                // Every other byte, the bytes of a character outside ASCII
                // among them, which are none of the ASCII bytes above.
                Some(_) => self.position += 1,
            }
        }
    }

    /// The string's head, from `opening` to the cursor past its `\(`, and
    /// the interpolation it opens, whose string's text goes on as `text`.
    fn open_interpolation(&mut self, opening: usize, text: InterpolatedText) {
        self.push(TokenKind::StringHead, opening, self.position);
        self.interpolations.push(OpenInterpolation {
            head: Span::from_offsets(opening, self.position),
            parentheses: 0,
            text,
        });
    }

    /// The string's text from the `)` at the cursor, which closes the
    /// innermost interpolation, to past the next interpolation's `\(`, a
    /// middle, or past the string's closing delimiter, its tail, which
    /// closes the interpolation's string (`lex.next.string.interpolation`).
    /// A refusal that ends the string ends its tail.
    fn lex_string_after_interpolation(&mut self) {
        let start = self.position;
        self.position += 1;
        let Some(mut open) = self.interpolations.pop() else {
            return;
        };
        let opening = open.head.start as usize;
        let end = match &mut open.text {
            InterpolatedText::OneLine { quote } => {
                let quote = *quote;
                self.scan_one_line_text(opening, quote, true)
            }
            InterpolatedText::MultiLine(text) => self.scan_multi_line_text(text, false),
        };
        match end {
            TextEnd::Interpolation => {
                self.push(TokenKind::StringMiddle, start, self.position);
                self.interpolations.push(open);
            }
            TextEnd::Closed => self.push(TokenKind::StringTail, start, self.position),
        }
    }

    /// The escape whose `\\` is at the cursor, to past it
    /// (`lex.next.string.escape`). An escape no rule takes is refused at
    /// its `\\`, and the string goes on after the `\\`.
    fn scan_escape(&mut self) {
        let backslash = self.position;
        match crate::literal_values::escape_at(&self.source[backslash + 1..]) {
            Some((_, length)) => self.position += 1 + length,
            None => {
                self.position += 1;
                let escaped = self.source[self.position..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(backslash, self.position + escaped),
                    "invalid escape: a string's escapes are `\\n`, `\\t`, `\\r`, \
                     `\\0`, `\\\\`, `\\'`, `\\\"` and `\\u{…}` of one to six \
                     hexadecimal digits naming a Unicode scalar value",
                    "lex.next.string.escape.invalid",
                ));
            }
        }
    }

    /// Whether `expected` stands `offset` bytes past the cursor.
    fn stands_at(&self, offset: usize, expected: &[u8]) -> bool {
        self.bytes
            .get(self.position + offset..)
            .is_some_and(|rest| rest.starts_with(expected))
    }

    /// Whether a NewspeakNext raw string's prefix stands at the cursor, an
    /// `r` directly followed by a quote, or by `#`s and a `"`
    /// (`lex.next.string.raw`); an `r` before anything else is the
    /// identifier it begins.
    fn raw_prefix_stands(&self) -> bool {
        match self.peek_at(1) {
            Some(b'\'' | b'"') => true,
            Some(b'#') => {
                let after_hashes = self.bytes[self.position + 1..]
                    .iter()
                    .position(|&byte| byte != b'#');
                after_hashes.is_some_and(|offset| self.peek_at(1 + offset) == Some(b'"'))
            }
            _ => false,
        }
    }

    /// NewspeakNext's raw string from its `r` to past its closing
    /// delimiter (`lex.next.string.raw`): `r`, its `#`s and a quote, any
    /// characters but a line break, and the quote again with as many `#`;
    /// no `\` begins an escape. A `"""` after the `#`s opens a multi-line
    /// raw string (`lex.next.string.raw.multi-line`). A line break before
    /// the closing delimiter is refused where it stands and ends the
    /// string past it, as in an ordinary string
    /// (`lex.next.string.one-line`); a string the text ends in is refused
    /// at its `r`.
    fn scan_raw_string(&mut self) {
        let opening = self.position;
        self.position += 1;
        let hashes_start = self.position;
        while self.peek() == Some(b'#') {
            self.position += 1;
        }
        let hashes = self.position - hashes_start;
        if self.stands_at(0, MULTI_LINE_QUOTES.as_bytes()) {
            self.scan_multi_line_string(opening, MultiLineForm { raw: true, hashes });
            return;
        }
        let quote = self.bytes[self.position];
        self.position += 1;
        loop {
            match self.peek() {
                None => {
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(opening, self.position),
                        "unterminated raw string literal",
                        "lex.next.string.raw",
                    ));
                    return;
                }
                Some(byte) if byte == quote && self.hashes_stand(1, hashes) => {
                    self.position += 1 + hashes;
                    return;
                }
                Some(b'\n' | b'\r') => {
                    self.diagnostics.push(Diagnostic::refusal(
                        Span::from_offsets(self.position, self.position + 1),
                        "a line break ends a one-line string before its closing quote",
                        "lex.next.string.one-line",
                    ));
                    self.position += 1;
                    return;
                }
                Some(_) => self.position += 1,
            }
        }
    }

    /// Whether `count` `#`s stand `offset` bytes past the cursor.
    fn hashes_stand(&self, offset: usize, count: usize) -> bool {
        self.bytes
            .get(self.position + offset..self.position + offset + count)
            .is_some_and(|hashes| hashes.iter().all(|&byte| byte == b'#'))
    }

    /// Whether a multi-line string of `form` closes at the cursor: `"""`,
    /// and after a raw string's `"""` as many `#` as its opening has.
    fn closing_stands(&self, form: MultiLineForm) -> bool {
        self.stands_at(0, MULTI_LINE_QUOTES.as_bytes())
            && self.hashes_stand(MULTI_LINE_QUOTES.len(), form.hashes)
    }

    /// NewspeakNext's multi-line string of `form` opened at `opening`, its
    /// `"""` at the cursor, to past its closing delimiter
    /// (`lex.next.string.multi-line`, `lex.next.string.raw.multi-line`):
    /// `"""` and a line break, the lines, and the closing delimiter after
    /// nothing but spaces and tabs on a line of its own -- or, an ordinary
    /// string's, to past the `\(` of its first interpolation, its text
    /// then answered to be read on after the interpolation
    /// (`lex.next.string.interpolation`). A `"""` no line break follows
    /// is refused, and ends the string past it.
    fn scan_multi_line_string(
        &mut self,
        opening: usize,
        form: MultiLineForm,
    ) -> (TextEnd, Option<MultiLineText>) {
        let rule = form.rule();
        self.position += MULTI_LINE_QUOTES.len();
        let Some(length) = line_break_length(self.bytes, self.position) else {
            self.diagnostics.push(Diagnostic::refusal(
                Span::from_offsets(opening, self.position),
                "a multi-line string's opening `\"\"\"` is followed by a line break",
                rule,
            ));
            return (TextEnd::Closed, None);
        };
        let mut text = MultiLineText {
            opening: Span::from_offsets(opening, self.position),
            form,
            indentation: Indentation::default(),
        };
        self.position += length;
        let end = self.scan_multi_line_text(&mut text, true);
        (end, Some(text))
    }

    /// A multi-line string's text from the cursor, at the start of a line
    /// where `at_line_start`, otherwise just past the `)` that closed an
    /// interpolation, to past the string's closing delimiter or the next
    /// interpolation's `\(`. Its lines are read once, front to back: each
    /// line that is not blank and begins in the string's text -- not inside
    /// an interpolation -- narrows the indentation the lines share
    /// ([`Indentation`]), so that the first line the closing line's
    /// indentation does not begin is known when the closing delimiter is
    /// read, without a second pass over the lines
    /// (`lex.next.string.indentation`). The refusals come in the order the
    /// reading meets them: an escape no rule takes where it stands, then
    /// the closing delimiter after other text on its line where it stands,
    /// the end of the text at the opening, or, once the closing delimiter
    /// is read, the first line indented otherwise. A raw string's `\`
    /// begins nothing.
    fn scan_multi_line_text(&mut self, text: &mut MultiLineText, at_line_start: bool) -> TextEnd {
        let form = text.form;
        let rule = form.rule();
        let closing_length = MULTI_LINE_QUOTES.len() + form.hashes;
        // The `\\` of the continuation that ended the line before, which the
        // closing line may not follow (`lex.next.string.continuation`).
        let mut continued_at = None;
        let mut at_line_start = at_line_start;
        loop {
            if at_line_start {
                let line_start = self.position;
                while matches!(self.peek(), Some(b' ' | b'\t')) {
                    self.position += 1;
                }
                let whitespace_end = self.position;
                if self.closing_stands(form) {
                    if let Some(backslash) = continued_at {
                        self.position += closing_length;
                        self.diagnostics.push(Diagnostic::refusal(
                            Span::from_offsets(backslash, backslash + 1),
                            "a continuation ends a multi-line string's last line",
                            "lex.next.string.continuation",
                        ));
                        return TextEnd::Closed;
                    }
                    self.position += closing_length;
                    let closing = &self.bytes[line_start..whitespace_end];
                    if let Some(line) = text
                        .indentation
                        .first_line_not_beginning_with(self.bytes, closing)
                    {
                        self.diagnostics.push(Diagnostic::refusal(
                            line,
                            "a line of a multi-line string does not begin with the indentation \
                             of its closing `\"\"\"`",
                            "lex.next.string.indentation",
                        ));
                    }
                    return TextEnd::Closed;
                }
                continued_at = None;
                if let Some(length) = line_break_length(self.bytes, self.position) {
                    // A blank line, which needs no indentation.
                    self.position += length;
                    continue;
                }
                if self.position == self.bytes.len() {
                    self.refuse_unterminated_multi_line_string(text.opening, rule);
                    return TextEnd::Closed;
                }
                let first_character = self.source[whitespace_end..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
                text.indentation.record(
                    self.bytes,
                    Span::from_offsets(line_start, whitespace_end + first_character),
                    whitespace_end - line_start,
                );
            }
            at_line_start = true;
            // The rest of the line, to past its line break.
            loop {
                match self.peek() {
                    None => {
                        self.refuse_unterminated_multi_line_string(text.opening, rule);
                        return TextEnd::Closed;
                    }
                    Some(b'\n' | b'\r') => {
                        self.position += line_break_length(self.bytes, self.position).unwrap_or(1);
                        break;
                    }
                    Some(b'"') if self.closing_stands(form) => {
                        let quotes = self.position;
                        self.position += closing_length;
                        self.diagnostics.push(Diagnostic::refusal(
                            Span::from_offsets(quotes, self.position),
                            "a multi-line string's closing `\"\"\"` stands on a line of its own",
                            rule,
                        ));
                        return TextEnd::Closed;
                    }
                    // `\(` opens an interpolation (`lex.next.string.interpolation`).
                    Some(b'\\') if !form.raw && self.peek_at(1) == Some(b'(') => {
                        self.position += 2;
                        return TextEnd::Interpolation;
                    }
                    // `\\` before a line break, directly or after spaces and
                    // tabs, joins the lines (`lex.next.string.continuation`).
                    Some(b'\\') if !form.raw => {
                        let mut line_break = self.position + 1;
                        while matches!(self.bytes.get(line_break), Some(b' ' | b'\t')) {
                            line_break += 1;
                        }
                        match line_break_length(self.bytes, line_break) {
                            Some(length) => {
                                continued_at = Some(self.position);
                                self.position = line_break + length;
                                break;
                            }
                            None => self.scan_escape(),
                        }
                    }
                    Some(_) => self.position += 1,
                }
            }
        }
    }

    fn refuse_unterminated_multi_line_string(&mut self, opening: Span, rule: &'static str) {
        self.diagnostics.push(Diagnostic::refusal(
            opening,
            "unterminated multi-line string literal",
            rule,
        ));
    }

    /// A double-quoted string literal (§5.1.5), which has no escape: it ends
    /// at the next `"`. The one exception is the one-character form -- any
    /// single character between two quotes, `"` included -- so `"""` is the
    /// string `"`, which is how the Newspeak corpus writes it; a `"` anywhere
    /// else is written in a single-quoted string instead. §5.1.4's character
    /// literals are gone, as it announces: `"c"` is a one-character string.
    fn lex_double_quoted_string(&mut self) {
        let start = self.position;
        self.position += 1; // opening `"` (ASCII, one byte)
        // Advance by the whole codepoint, so the span never ends mid-character.
        if let Some(character) = self.source[self.position..].chars().next() {
            let after = self.position + character.len_utf8();
            if self.source.as_bytes().get(after) == Some(&b'"') {
                self.position = after + 1;
                self.push(TokenKind::String, start, self.position);
                return;
            }
        }
        match self.source[self.position..].find('"') {
            Some(offset) => {
                crate::work::count(offset + 1);
                self.position += offset + 1;
            }
            None => {
                crate::work::count(self.source.len() - self.position);
                self.position = self.source.len();
                self.diagnostics.push(Diagnostic::refusal(
                    Span::from_offsets(start, self.position),
                    "unterminated string literal",
                    "lex.string.double-quoted",
                ));
            }
        }
        self.push(TokenKind::String, start, self.position);
    }

    fn eat_word(&mut self) {
        while matches!(self.peek(), Some(byte) if byte == b'_' || byte.is_ascii_alphanumeric()) {
            self.position += 1;
        }
    }
}

/// The quotes that open and close a NewspeakNext multi-line string.
pub(crate) const MULTI_LINE_QUOTES: &str = "\"\"\"";

/// A multi-line string's text as far as it is read: its opening `"""`,
/// its form, and the indentation the lines read so far share, which its
/// closing line is judged against (`lex.next.string.indentation`).
struct MultiLineText {
    opening: Span,
    form: MultiLineForm,
    indentation: Indentation,
}

/// What a multi-line string's lines are read as: an ordinary one's, its
/// escapes and continuations taken, or a raw one's, closed by `"""` and
/// the `#`s of its opening (`lex.next.string.raw.multi-line`).
#[derive(Clone, Copy)]
struct MultiLineForm {
    raw: bool,
    hashes: usize,
}

impl MultiLineForm {
    /// An ordinary multi-line string, `"""` alone.
    const ESCAPED: Self = Self {
        raw: false,
        hashes: 0,
    };

    /// The rule whose refusals of the string's opening, its closing and
    /// its end name.
    fn rule(self) -> &'static str {
        if self.raw {
            "lex.next.string.raw.multi-line"
        } else {
            "lex.next.string.multi-line"
        }
    }
}

/// The length of the line break at `offset`, a carriage return and a line
/// feed together one, none where no line break stands
/// (`lex.next.string.line-ending`).
pub(crate) fn line_break_length(bytes: &[u8], offset: usize) -> Option<usize> {
    match bytes.get(offset..)? {
        [b'\r', b'\n', ..] => Some(2),
        [b'\n' | b'\r', ..] => Some(1),
        _ => None,
    }
}

/// The indentation the lines of a multi-line string read so far share,
/// kept as the lines are read (`lex.next.string.indentation`): the
/// indentation of the first line that is not blank, the reference, and
/// each line at which the prefix of the reference that every such line
/// begins with became shorter, with that prefix's length. The lengths only
/// shrink, so the list is no longer than the reference. The closing line's
/// indentation begins every line exactly when it is a prefix of the shared
/// one, so the first line it does not begin is the first at which the
/// shared prefix fell below its length -- or the first line, where it is
/// no prefix of the reference at all.
#[derive(Default)]
struct Indentation {
    /// The byte offset of the reference, the first such line's start.
    reference: usize,
    /// Each line at which the shared prefix became shorter, with its new
    /// length, the first line first; empty before such a line is read.
    narrowings: Vec<(Span, usize)>,
}

impl Indentation {
    /// The line `line`, which is not blank and whose indentation is
    /// `length` bytes from its start.
    fn record(&mut self, bytes: &[u8], line: Span, length: usize) {
        let start = line.start as usize;
        let Some(&(_, shared)) = self.narrowings.last() else {
            self.reference = start;
            self.narrowings.push((line, length));
            return;
        };
        let common = bytes[self.reference..self.reference + shared]
            .iter()
            .zip(&bytes[start..start + length])
            .take_while(|(reference, own)| reference == own)
            .count();
        if common < shared {
            self.narrowings.push((line, common));
        }
    }

    /// The first line read that `closing`, the closing line's indentation
    /// in `bytes`, does not begin, none where it begins every one.
    fn first_line_not_beginning_with(&self, bytes: &[u8], closing: &[u8]) -> Option<Span> {
        let &(first, reference_length) = self.narrowings.first()?;
        if reference_length < closing.len() || !bytes[self.reference..].starts_with(closing) {
            return Some(first);
        }
        self.narrowings
            .iter()
            .find(|(_, shared)| *shared < closing.len())
            .map(|&(line, _)| line)
    }
}

/// Whether `byte` begins an identifier, a letter or `_` (`lex.identifier`).
fn starts_identifier(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphabetic()
}

/// A decimal digit (`lex.number`).
fn is_decimal_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

/// §4.2's `extendedDigits`: a digit or an uppercase letter.
fn is_extended_digit(byte: u8) -> bool {
    byte.is_ascii_digit() || byte.is_ascii_uppercase()
}

/// A digit of a NewspeakNext number after `0x`: a decimal digit or `A` to
/// `F`, uppercase as a radix number's extended digits are
/// (`r[lex.next.number.prefix]`).
fn is_hexadecimal_digit(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte)
}

/// A digit of a NewspeakNext number after `0o`.
fn is_octal_digit(byte: u8) -> bool {
    (b'0'..=b'7').contains(&byte)
}

/// A digit of a NewspeakNext number after `0b`.
fn is_binary_digit(byte: u8) -> bool {
    byte == b'0' || byte == b'1'
}

/// A number token's text as Newspeak3 spells its value: every `_` left
/// out and a NewspeakNext base prefix written as its radix, `-0x1F` as
/// `-16r1F` (`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`),
/// so that the checks and the reader of a number's value read one
/// spelling. A Newspeak3 number holds neither and comes back unchanged.
pub fn number_in_radix_form(text: &str) -> Cow<'_, str> {
    let (sign, unsigned) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let radix = match unsigned.as_bytes() {
        [b'0', b'x', ..] => Some("16r"),
        [b'0', b'o', ..] => Some("8r"),
        [b'0', b'b', ..] => Some("2r"),
        _ => None,
    };
    if radix.is_none() && !text.contains('_') {
        return Cow::Borrowed(text);
    }
    let digits = match radix {
        Some(_) => &unsigned[2..],
        None => unsigned,
    };
    let mut spelled = String::with_capacity(text.len() + 1);
    spelled.push_str(sign);
    spelled.push_str(radix.unwrap_or(""));
    spelled.extend(digits.chars().filter(|character| *character != '_'));
    Cow::Owned(spelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comment::CommentKind;
    use crate::token::TokenKind::*;

    /// NewspeakNext reserves `return` beside Newspeak3's six, the book's
    /// two tables joined, and both dialects lex it as an identifier.
    // spec: lex.next.reserved-words
    // spec: lex.reserved-words
    #[test]
    fn return_is_reserved_in_newspeaknext_alone() {
        let sorted = |mut words: Vec<std::string::String>| {
            words.sort_unstable();
            words
        };
        let six = crate::spec_tables::lexical_table("reserved-words");
        let mut seven = six.clone();
        seven.extend(crate::spec_tables::lexical_table("next-reserved-words"));
        let words = |dialect| {
            crate::parser::reserved_words(dialect)
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<std::string::String>>()
        };
        assert_eq!(sorted(words(Dialect::NewspeakNext)), sorted(seven));
        assert_eq!(sorted(words(Dialect::Newspeak3)), sorted(six));
        for dialect in [Dialect::Newspeak3, Dialect::NewspeakNext] {
            let (tokens, diagnostics) = Lexer::new("return", dialect).run();
            assert!(diagnostics.is_empty());
            assert_eq!(tokens[0].kind, Identifier);
        }
    }

    fn kinds(source: &str) -> Vec<crate::token::TokenKind> {
        let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
        assert!(
            diagnostics.is_empty(),
            "unexpected diagnostics: {diagnostics:?}"
        );
        tokens.into_iter().map(|token| token.kind).collect()
    }

    /// A nested comment is one span, outer `(*` to outer `*)`; a `(*` in a
    /// string opens none; an unterminated one runs to the end.
    // spec: lex.comment.block
    #[test]
    fn comment_spans_are_kept_on_request() {
        let source = "a (* outer (* inner *) still *) 'not (* a comment' (* open";
        let lexed = Lexer::new(source, Dialect::Newspeak3).run_keeping_comments();
        let texts: Vec<&str> = lexed
            .comments
            .iter()
            .map(|comment| comment.span.text(source))
            .collect();
        assert_eq!(texts, ["(* outer (* inner *) still *)", "(* open"]);
        assert_eq!(lexed.diagnostics.len(), 1, "the unterminated comment");
    }

    // spec: lex.special-characters
    #[test]
    fn the_special_characters_are_the_specifications() {
        let mut table: Vec<u8> = crate::spec_tables::lexical_table("special-characters")
            .iter()
            .map(|entry| {
                assert_eq!(entry.len(), 1, "`{entry}` is one character");
                entry.as_bytes()[0]
            })
            .collect();
        let mut special = SPECIAL.to_vec();
        table.sort_unstable();
        special.sort_unstable();
        assert_eq!(table, special);
    }

    // spec: lex.unreserved-words
    #[test]
    fn the_words_with_tokens_of_their_own_are_the_specifications() {
        let mut table = crate::spec_tables::lexical_table("words-with-tokens");
        let mut words: Vec<std::string::String> = WORDS_WITH_TOKENS
            .iter()
            .map(|(word, _)| word.to_string())
            .collect();
        table.sort_unstable();
        words.sort_unstable();
        assert_eq!(table, words);
        for (word, kind) in WORDS_WITH_TOKENS {
            assert_eq!(kinds(word)[0], kind, "`{word}`");
        }
        assert_eq!(kinds("lazy")[0], Identifier);
    }

    // spec: lex.identifier
    // spec: lex.keyword
    #[test]
    fn identifiers_and_keywords() {
        assert_eq!(
            kinds("foo bar: baz"),
            vec![Identifier, Keyword, Identifier, EndOfInput]
        );
    }

    // spec: lex.identifier
    #[test]
    fn leading_underscore_identifier() {
        assert_eq!(kinds("_x"), vec![Identifier, EndOfInput]);
    }

    // spec: lex.unreserved-words
    #[test]
    fn reserved_words() {
        assert_eq!(
            kinds("class public private"),
            vec![Class, Public, Private, EndOfInput]
        );
    }

    // spec: lex.punctuation
    // spec: lex.binary-selector
    #[test]
    fn punctuation_versus_binary_selector() {
        assert_eq!(
            kinds("| || = ::= ^ ."),
            vec![
                Bar,
                DoubleBar,
                Equals,
                ColonColonEquals,
                Caret,
                Dot,
                EndOfInput,
            ]
        );
    }

    // spec: lex.assignment-refused
    #[test]
    fn smalltalk_assignment_is_refused_by_name() {
        // §5.4.3 gives Newspeak one assignment form, the setter send. Both the
        // spaced and the glued spelling are named, not split into `:` and `=`.
        for (source, start, end) in [("x := 1", 2, 4), ("x:=1", 1, 3)] {
            let (_, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            let diagnostic = &diagnostics[0];
            assert_eq!(
                diagnostic.severity,
                crate::diagnostic::Severity::Error,
                "{source}"
            );
            assert_eq!(diagnostic.span, Span::new(start, end), "{source}");
            assert!(
                diagnostic
                    .message
                    .starts_with("`:=` is not Newspeak syntax"),
                "{source}: {}",
                diagnostic.message
            );
        }
    }

    // spec: lex.binary-selector
    #[test]
    fn binary_selectors() {
        assert_eq!(
            kinds("a + b <= c"),
            vec![
                Identifier,
                BinarySelector,
                Identifier,
                BinarySelector,
                Identifier,
                EndOfInput,
            ]
        );
    }

    // spec: lex.punctuation
    #[test]
    fn mixin_operator_is_one_token_and_leaves_less_than_alone() {
        // `<:` is §6.2's `mixinOperator`, one token. Everything else that
        // starts with `<` keeps its old lexing: the binary selectors `<` and
        // `<=`, and the `<` that opens a declaration's type annotation.
        assert_eq!(
            kinds("x <: y"),
            vec![Identifier, MixinOperator, Identifier, EndOfInput]
        );
        assert_eq!(
            kinds("Object<:Value"),
            vec![Identifier, MixinOperator, Identifier, EndOfInput]
        );
        assert_eq!(
            kinds("x < y"),
            vec![Identifier, LessThan, Identifier, EndOfInput]
        );
        assert_eq!(
            kinds("x <= y"),
            vec![Identifier, BinarySelector, Identifier, EndOfInput]
        );
        assert_eq!(
            kinds("foo <Bar>"),
            vec![Identifier, LessThan, Identifier, GreaterThan, EndOfInput]
        );
    }

    // spec: lex.setter-keyword
    #[test]
    fn setter_keyword() {
        assert_eq!(kinds("x:: 3"), vec![SetterKeyword, Number, EndOfInput]);
    }

    // spec: lex.special-characters
    #[test]
    fn backslash_is_a_binary_selector() {
        assert_eq!(
            kinds("a \\\\ b"),
            vec![Identifier, BinarySelector, Identifier, EndOfInput]
        );
    }

    // spec: lex.setter-keyword
    #[test]
    fn setter_keyword_initializer_without_spaces() {
        assert_eq!(
            kinds("foo::=bar"),
            vec![Identifier, ColonColonEquals, Identifier, EndOfInput]
        );
    }

    // spec: lex.number
    #[test]
    fn decimal_numbers() {
        assert_eq!(
            kinds("0 42 3.14 1.5e-3"),
            vec![Number, Number, Number, Number, EndOfInput,]
        );
    }

    // spec: lex.number.radix
    #[test]
    fn radix_numbers() {
        assert_eq!(kinds("16rFF 2r1010"), vec![Number, Number, EndOfInput]);
    }

    // spec: lex.number.sign
    #[test]
    fn negative_number_versus_subtraction() {
        assert_eq!(kinds("-42"), vec![Number, EndOfInput]);
        assert_eq!(
            kinds("a - 42"),
            vec![Identifier, BinarySelector, Number, EndOfInput]
        );
        assert_eq!(kinds("a -42"), vec![Identifier, Number, EndOfInput]);
    }

    /// A `-` against a digit is a negative number wherever it stands; the
    /// parser splits it where the grammar has a binary message.
    // spec: lex.number.sign
    #[test]
    fn a_minus_against_a_digit_is_a_negative_number() {
        assert_eq!(kinds("a-42"), vec![Identifier, Number, EndOfInput]);
        assert_eq!(kinds("x (*c*)-42"), vec![Identifier, Number, EndOfInput]);
    }

    /// §4.2's `binSel → (specialCharacter | "-") specialCharacter*`.
    // spec: lex.binary-selector
    #[test]
    fn a_minus_only_starts_a_binary_selector() {
        let source = "a +-1 -> b --c";
        let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let texts: Vec<&str> = tokens.iter().map(|token| token.span.text(source)).collect();
        assert_eq!(texts, vec!["a", "+", "-1", "->", "b", "-", "-", "c", ""]);
    }

    /// §5.6's asynchronous send token.
    // spec: lex.punctuation
    #[test]
    fn an_eventual_send_is_one_token() {
        assert_eq!(
            kinds("a <-: b"),
            vec![Identifier, EventualSendOperator, Identifier, EndOfInput]
        );
    }

    /// §4.2's `num`: a radix needs an extended digit after its `r`, only an
    /// unsigned number has one, and a fraction needs a digit after its dot.
    // spec: lex.number
    // spec: lex.number.radix
    #[test]
    fn each_part_of_a_number_is_taken_only_when_complete() {
        let texts = |source: &'static str| -> Vec<&'static str> {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            tokens.iter().map(|token| token.span.text(source)).collect()
        };
        assert_eq!(texts("16r"), vec!["16", "r", ""]);
        assert_eq!(texts("-16rFF"), vec!["-16", "rFF", ""]);
        assert_eq!(
            texts("16r-1F 2r1.1 16rff"),
            vec!["16r-1F", "2r1.1", "16", "rff", ""]
        );
        assert_eq!(texts("16r1.a"), vec!["16r1", ".", "a", ""]);
        assert_eq!(
            texts("1.5e-3 1e 2.x"),
            vec!["1.5e-3", "1", "e", "2", ".", "x", ""]
        );
    }

    /// §4.2's `sym → str | kws | binSel | id`, `kws → kw+`.
    // spec: lex.symbol
    #[test]
    fn a_symbols_keywords_each_end_in_a_colon() {
        let texts = |source: &'static str| -> Vec<&'static str> {
            let (tokens, _) = Lexer::new(source, Dialect::Newspeak3).run();
            tokens.iter().map(|token| token.span.text(source)).collect()
        };
        assert_eq!(texts("#at:put"), vec!["#at:", "put", ""]);
        assert_eq!(texts("#at:put:"), vec!["#at:put:", ""]);
        assert_eq!(texts("#-> #+-"), vec!["#->", "#+", "-", ""]);
    }

    // spec: lex.string.single-quoted
    #[test]
    fn strings_with_escaped_quote() {
        let (tokens, diagnostics) = Lexer::new("'it''s'", Dialect::Newspeak3).run();
        assert!(diagnostics.is_empty());
        assert_eq!(tokens[0].kind, String);
        assert_eq!(tokens[0].span.text("'it''s'"), "'it''s'");
    }

    // spec: lex.symbol
    #[test]
    fn symbols() {
        assert_eq!(
            kinds("#foo #at:put: #+ #'hi there'"),
            vec![Symbol, Symbol, Symbol, Symbol, EndOfInput,]
        );
    }

    // spec: lex.literal-array-refused
    #[test]
    fn a_literal_array_is_refused_by_name() {
        let (_, diagnostics) = Lexer::new("#(1)", Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .starts_with("`#( ... )` is not Newspeak syntax"),
            "{}",
            diagnostics[0].message
        );
    }

    // spec: lex.string.double-quoted
    #[test]
    fn double_quoted_strings() {
        assert_eq!(
            kinds(r#""a" "'" " " "abc" """#),
            vec![String, String, String, String, String, EndOfInput]
        );
    }

    /// The one-character form takes whatever single character stands between
    /// the quotes, `"` included, so the corpus's `"""` is the string `"`.
    // spec: lex.string.one-character
    #[test]
    fn a_one_character_double_quoted_string_may_be_a_double_quote() {
        let source = r#"(char: """) x"#;
        let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let strings: Vec<_> = tokens
            .iter()
            .filter(|token| token.kind == String)
            .map(|token| token.span.text(source))
            .collect();
        assert_eq!(strings, vec![r#"""""#]);
        assert_eq!(
            kinds(r#"(char: """) x"#),
            vec![
                LeftParenthesis,
                Keyword,
                String,
                RightParenthesis,
                Identifier,
                EndOfInput
            ]
        );
    }

    // spec: lex.string.double-quoted
    #[test]
    fn unterminated_double_quoted_string_is_diagnostic() {
        let (_tokens, diagnostics) = Lexer::new("\"oops", Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1);
    }

    // spec: lex.string.single-quoted
    #[test]
    fn unterminated_string_is_diagnostic() {
        let (_tokens, diagnostics) = Lexer::new("'oops", Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1);
    }

    /// Every comment of `source` as its kind and the text its span covers.
    fn comments_of(source: &str) -> Vec<(CommentKind, &str)> {
        Lexer::new(source, Dialect::Newspeak3)
            .run_keeping_comments()
            .comments
            .iter()
            .map(|comment| (comment.kind, comment.span.text(source)))
            .collect()
    }

    // spec: lex.comment.line
    // spec: lex.comment.block
    // spec: lex.whitespace
    #[test]
    fn line_and_block_comments_are_trivia() {
        assert_eq!(
            kinds("a (* comment *) b"),
            vec![Identifier, Identifier, EndOfInput]
        );
        assert_eq!(
            kinds("a /// comment\nb"),
            vec![Identifier, Identifier, EndOfInput]
        );
        assert_eq!(kinds("a /// comment"), vec![Identifier, EndOfInput]);
        assert_eq!(kinds("x///y"), vec![Identifier, EndOfInput]);
        assert_eq!(
            kinds("a //// four\nb"),
            vec![Identifier, Identifier, EndOfInput]
        );
    }

    /// §4.2's `binSel` would take `+///` whole; ns-next ends every selector
    /// before `///`, the rule `lex.binary-selector` of the specification
    /// (`docs/spec/`), whose appendix records the difference.
    // spec: lex.comment.line
    // spec: lex.binary-selector
    #[test]
    fn a_line_comment_ends_every_selector_before_it() {
        let texts = |source: &'static str| -> Vec<(crate::token::TokenKind, &'static str)> {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
            tokens
                .into_iter()
                .map(|token| (token.kind, token.span.text(source)))
                .collect()
        };
        assert_eq!(
            texts("a +/// x\nb"),
            vec![
                (Identifier, "a"),
                (BinarySelector, "+"),
                (Identifier, "b"),
                (EndOfInput, "")
            ]
        );
        assert_eq!(
            texts("a // b"),
            vec![
                (Identifier, "a"),
                (BinarySelector, "//"),
                (Identifier, "b"),
                (EndOfInput, "")
            ]
        );
        assert_eq!(texts("#+/// x"), vec![(Symbol, "#+"), (EndOfInput, "")]);
        assert_eq!(
            texts("| a |/// x"),
            vec![(Bar, "|"), (Identifier, "a"), (Bar, "|"), (EndOfInput, "")]
        );
        assert_eq!(
            texts("a =/// x"),
            vec![(Identifier, "a"), (Equals, "="), (EndOfInput, "")]
        );
        assert_eq!(
            texts("a </// x"),
            vec![(Identifier, "a"), (LessThan, "<"), (EndOfInput, "")]
        );
        assert_eq!(
            texts("a >/// x"),
            vec![(Identifier, "a"), (GreaterThan, ">"), (EndOfInput, "")]
        );
        assert_eq!(
            texts("a -/// x"),
            vec![(Identifier, "a"), (BinarySelector, "-"), (EndOfInput, "")]
        );
    }

    // spec: lex.symbol
    #[test]
    fn a_hash_before_a_line_comment_names_no_symbol() {
        let (_, diagnostics) = Lexer::new("#/// x", Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "expected symbol after `#`");
    }

    /// A symbol's keyword ends in a colon only as a keyword does, with no
    /// second `:` and no `=` after it, so the symbol stops before such a
    /// colon: `#at:=` is `#at` and the refused `:=`, `#at::` is `#at`, `:`
    /// and `:`, and `#at:put::` is `#at:` and the setter keyword `put::`.
    // spec: lex.symbol
    // spec: lex.keyword
    // spec: lex.assignment-refused
    #[test]
    fn a_symbols_keyword_ends_only_in_a_keywords_colon() {
        let read = |source: &'static str| {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            let tokens: Vec<_> = tokens
                .iter()
                .map(|token| (token.kind, token.span.text(source)))
                .collect();
            let rules: Vec<_> = diagnostics
                .iter()
                .map(|diagnostic| (diagnostic.rule, diagnostic.span.start))
                .collect();
            (tokens, rules)
        };
        assert_eq!(
            read("#at:="),
            (
                vec![(Symbol, "#at"), (EndOfInput, "")],
                vec![("lex.assignment-refused", 3)]
            )
        );
        assert_eq!(
            read("#at::"),
            (
                vec![
                    (Symbol, "#at"),
                    (Colon, ":"),
                    (Colon, ":"),
                    (EndOfInput, "")
                ],
                vec![]
            )
        );
        assert_eq!(
            read("#at:put::"),
            (
                vec![(Symbol, "#at:"), (SetterKeyword, "put::"), (EndOfInput, "")],
                vec![]
            )
        );
        assert_eq!(
            read("#at:put:="),
            (
                vec![(Symbol, "#at:"), (Identifier, "put"), (EndOfInput, "")],
                vec![("lex.assignment-refused", 7)]
            )
        );
        assert_eq!(
            read("#at::="),
            (
                vec![(Symbol, "#at"), (ColonColonEquals, "::="), (EndOfInput, "")],
                vec![]
            )
        );
    }

    /// A symbol's further keyword is an identifier and a colon, so it
    /// begins with a letter or `_`, never a digit: `#at:1x:` is `#at:`, the
    /// number `1` and the keyword `x:`.
    // spec: lex.symbol
    // spec: lex.identifier
    #[test]
    fn a_symbols_further_keyword_begins_as_an_identifier() {
        let read = |source: &'static str| {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            tokens
                .iter()
                .map(|token| (token.kind, token.span.text(source)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read("#at:1x:"),
            [
                (Symbol, "#at:"),
                (Number, "1"),
                (Keyword, "x:"),
                (EndOfInput, "")
            ]
        );
        assert_eq!(
            read("#at:put:1x:"),
            [
                (Symbol, "#at:put:"),
                (Number, "1"),
                (Keyword, "x:"),
                (EndOfInput, "")
            ]
        );
        assert_eq!(read("#at:_x:"), [(Symbol, "#at:_x:"), (EndOfInput, "")]);
    }

    /// After a `#`, a binary selector may begin with `||`, as §4.2's
    /// `binSel` lets it: `#||`, `#|||` and `#||>` are symbols, and
    /// `#||///` is the symbol `#||` before a line comment.
    // spec: lex.symbol
    // spec: lex.binary-selector
    #[test]
    fn a_hash_before_two_bars_names_a_symbol() {
        let read = |source: &'static str| {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            tokens
                .iter()
                .map(|token| (token.kind, token.span.text(source)))
                .collect::<Vec<_>>()
        };
        assert_eq!(read("#||"), [(Symbol, "#||"), (EndOfInput, "")]);
        assert_eq!(read("#|||"), [(Symbol, "#|||"), (EndOfInput, "")]);
        assert_eq!(read("#||>"), [(Symbol, "#||>"), (EndOfInput, "")]);
        assert_eq!(read("#||///"), [(Symbol, "#||"), (EndOfInput, "")]);
        assert_eq!(read("#| |"), [(Symbol, "#|"), (Bar, "|"), (EndOfInput, "")]);
        assert_eq!(kinds("#| #|>"), vec![Symbol, Symbol, EndOfInput]);
    }

    /// Neither form sees the other, and a string sees neither.
    // spec: lex.comment.line
    // spec: lex.comment.block
    #[test]
    fn the_two_comment_forms_do_not_see_each_other() {
        assert_eq!(
            comments_of("(* a /// b *) c /// d (* e\nf"),
            [
                (CommentKind::Block, "(* a /// b *)"),
                (CommentKind::Line, "/// d (* e")
            ]
        );
        assert_eq!(
            kinds("'///' \"///\" '(*'"),
            vec![String, String, String, EndOfInput]
        );
    }

    #[test]
    fn consecutive_line_comments_are_one_block() {
        let source = "    /// one\n    /// two\n    run";
        assert_eq!(
            comments_of(source),
            [(CommentKind::Line, "/// one\n    /// two")]
        );
    }

    #[test]
    fn a_blank_line_or_code_starts_a_new_block() {
        assert_eq!(
            comments_of("/// one\n\n/// two"),
            [
                (CommentKind::Line, "/// one"),
                (CommentKind::Line, "/// two")
            ]
        );
        assert_eq!(
            comments_of("/// one\nx\n/// two"),
            [
                (CommentKind::Line, "/// one"),
                (CommentKind::Line, "/// two")
            ]
        );
        assert_eq!(
            comments_of("(* one *)\n/// two"),
            [
                (CommentKind::Block, "(* one *)"),
                (CommentKind::Line, "/// two")
            ]
        );
    }

    #[test]
    fn a_trailing_line_comment_starts_no_block_with_the_next_line() {
        assert_eq!(
            comments_of("x foo. /// remark\n/// documentation\nbar"),
            [
                (CommentKind::Line, "/// remark"),
                (CommentKind::Line, "/// documentation")
            ]
        );
    }

    #[test]
    fn a_crlf_line_comment_block_is_one_comment() {
        assert_eq!(
            comments_of("/// one\r\n/// two\r\nx"),
            [(CommentKind::Line, "/// one\r\n/// two")]
        );
    }

    // spec: lex.comment.block
    #[test]
    fn comments_nest() {
        assert_eq!(
            kinds("a (* x (* y *) z *) b"),
            vec![Identifier, Identifier, EndOfInput]
        );
    }

    // spec: lex.comment.block
    #[test]
    fn unterminated_comment_is_diagnostic() {
        let (_t, diagnostics) = Lexer::new("a (* oops", Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn lex_api_returns_error_on_diagnostics() {
        assert!(crate::lex("'unterminated").is_err());
        assert!(crate::lex("class Foo = ()").is_ok());
    }

    // spec: lex.longest-token
    #[test]
    fn a_token_is_the_longest_that_begins_at_its_position() {
        assert_eq!(
            kinds("<= ::= <-: || <: foo: foo:: foo"),
            vec![
                BinarySelector,
                ColonColonEquals,
                EventualSendOperator,
                DoubleBar,
                MixinOperator,
                Keyword,
                SetterKeyword,
                Identifier,
                EndOfInput
            ]
        );
    }

    // spec: lex.longest-token
    #[test]
    fn token_stream_ends_with_end_of_input() {
        let tokens = crate::lex("foo").unwrap();
        assert_eq!(tokens.last().unwrap().kind, EndOfInput);
    }

    // spec: lex.source
    #[test]
    fn stray_non_ascii_character_is_one_codepoint_aligned_diagnostic() {
        let source = "é";
        let (_tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        // Span is codepoint-aligned: `text` must not panic and covers the character.
        assert_eq!(diagnostics[0].span.text(source), "é");
    }

    // spec: lex.source
    // spec: lex.string.double-quoted
    #[test]
    fn a_double_quoted_string_may_hold_a_multibyte_character() {
        for source in ["\"é\"", "\"éé\""] {
            let (tokens, diagnostics) = Lexer::new(source, Dialect::Newspeak3).run();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            let strings: Vec<_> = tokens.iter().filter(|token| token.kind == String).collect();
            assert_eq!(strings.len(), 1);
            assert_eq!(strings[0].span.text(source), source);
        }
    }

    // spec: lex.comment.metadata
    #[test]
    fn literalmessage_pragma_comment_is_plain_trivia() {
        // `(* :literalmessage: ... *)` is an ordinary block comment: no tokens,
        // no diagnostics.
        let (tokens, diagnostics) =
            Lexer::new("(* :literalmessage: foo bar *)", Dialect::Newspeak3).run();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            tokens
                .into_iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![EndOfInput]
        );
    }

    #[test]
    fn lexes_vendored_grammar_without_error() {
        let source = std::fs::read_to_string("../../corpus/reference/NewspeakGrammar.ns").unwrap();
        let (_tokens, diagnostics) = Lexer::new(&source, Dialect::Newspeak3).run();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    }
}
