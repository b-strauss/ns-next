//! The exact reference of the editor recovery's definition: the
//! minimal-cost repair of a refused text, found by an exhaustive search
//! by cost, and the members by place `parse` reads in the repaired text.
//!
//! The definition (`docs/superpowers/plans/2026-12-18-1501-editor-recovery-repair-pass.md`,
//! "The definition"): an edit inserts a token of Σ = ( `)` `]` `}` `(`
//! `[` `{` `.` `|` `>` `=` ⟨expression⟩ ), in this order, at a cost of 1,
//! or deletes any token, at a cost of 2; the closers of the groups still
//! open at the end of the input cost nothing. A repair is a set of edits
//! after which `parse` accepts the text, an object literal's gap counting
//! as accepted (`well_formed`). Among the repairs of the least cost the
//! latest wins: compared edit by edit from the first, a greater gap wins,
//! at one gap an insertion over a deletion, and an earlier token of Σ over
//! a later one.
//!
//! An edit is a token edit: a candidate counts only where its text lexes
//! as exactly the edited token stream, in the dialect of the text edited
//! (`repairs`). The members of an accepted text come from
//! `parse`'s own tree (`ns_syntax::parse_but_for_object_literal_gaps`),
//! never from `parse_for_editor`, whose recovery the reference checks.
//!
//! The search is slow on purpose -- exponential in the cost -- and lives
//! in the tests only: it is the oracle the editor's linear recovery is
//! held to, and it computes the definition, never a reading tuned to an
//! expectation.

use ns_syntax::ast::{ClassDeclaration, Member, MessagePattern, Module};
use ns_syntax::{Span, Token, TokenKind};

/// A token an insertion writes, in Σ's order: an earlier one wins a tie
/// over a later one at one gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Inserted {
    CloseParenthesis,
    CloseBracket,
    CloseBrace,
    OpenParenthesis,
    OpenBracket,
    OpenBrace,
    Dot,
    Bar,
    ClosingAngle,
    Equals,
    /// An expression, written `nil`.
    Expression,
}

impl Inserted {
    /// Σ, in its order.
    pub const ALL: [Inserted; 11] = [
        Inserted::CloseParenthesis,
        Inserted::CloseBracket,
        Inserted::CloseBrace,
        Inserted::OpenParenthesis,
        Inserted::OpenBracket,
        Inserted::OpenBrace,
        Inserted::Dot,
        Inserted::Bar,
        Inserted::ClosingAngle,
        Inserted::Equals,
        Inserted::Expression,
    ];

    /// How the token is written in the repaired text.
    pub fn spelling(self) -> &'static str {
        match self {
            Inserted::CloseParenthesis => ")",
            Inserted::CloseBracket => "]",
            Inserted::CloseBrace => "}",
            Inserted::OpenParenthesis => "(",
            Inserted::OpenBracket => "[",
            Inserted::OpenBrace => "{",
            Inserted::Dot => ".",
            Inserted::Bar => "|",
            Inserted::ClosingAngle => ">",
            Inserted::Equals => "=",
            Inserted::Expression => "nil",
        }
    }

    /// The token kind the spelling lexes as, in either dialect.
    pub fn kind(self) -> TokenKind {
        match self {
            Inserted::CloseParenthesis => TokenKind::RightParenthesis,
            Inserted::CloseBracket => TokenKind::RightBracket,
            Inserted::CloseBrace => TokenKind::RightBrace,
            Inserted::OpenParenthesis => TokenKind::LeftParenthesis,
            Inserted::OpenBracket => TokenKind::LeftBracket,
            Inserted::OpenBrace => TokenKind::LeftBrace,
            Inserted::Dot => TokenKind::Dot,
            Inserted::Bar => TokenKind::Bar,
            Inserted::ClosingAngle => TokenKind::GreaterThan,
            Inserted::Equals => TokenKind::Equals,
            Inserted::Expression => TokenKind::Identifier,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Insert(Inserted),
    Delete,
}

impl EditKind {
    /// An insertion costs 1 and a deletion 2: a half-typed text lacks
    /// tokens far more often than it holds surplus ones.
    pub fn cost(self) -> usize {
        match self {
            EditKind::Insert(_) => 1,
            EditKind::Delete => 2,
        }
    }
}

/// `gap`: the index of the token the edit stands before (an insertion) or
/// removes (a deletion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub gap: usize,
    pub kind: EditKind,
}

/// A member by its place: `place` the class path and side, as
/// `"/A/B instance"`, `"/A class"`, or `"/A header"` for a header's slot;
/// `member` its kind and name, as `"method foo:bar:"`, `"class Inner"`,
/// `"slot x"` or `"lazy l"`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemberByPlace {
    pub place: String,
    pub member: String,
}

impl MemberByPlace {
    pub fn new(place: &str, member: &str) -> Self {
        MemberByPlace {
            place: place.to_string(),
            member: member.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reference {
    /// `parse` accepts the text as it stands.
    Valid,
    /// The lexer refuses the text: no token stream to repair.
    LexerRefuses,
    /// The least-cost repair, the latest among those of that cost, and
    /// the members `parse` reads in the repaired text, in source order.
    Repaired {
        cost: usize,
        edits: Vec<Edit>,
        members: Vec<MemberByPlace>,
    },
    /// No repair costs `maximum_cost` or less. That includes a text no
    /// repair mends at any cost -- an empty text, `class` alone, a lone
    /// `)` -- since Σ holds no name and so no edit can declare a class:
    /// such a text lies above every bound.
    AboveBound,
}

/// The minimal-cost repair of `source`, searched by cost from 0 up to
/// `maximum_cost`.
pub fn minimal_repair(source: &str, maximum_cost: usize) -> Reference {
    let Ok(tokens) = ns_syntax::lex(source) else {
        return Reference::LexerRefuses;
    };
    if well_formed(source) {
        return Reference::Valid;
    }
    let tokens = real_tokens(&tokens);
    for cost in 0..=maximum_cost {
        let mut search = Search {
            source,
            tokens: &tokens,
            dialect: ns_syntax::lexer::dialect_of(source),
            edits: Vec::new(),
        };
        if search.latest_of_cost(cost) {
            let text = repaired(source, &tokens, &search.edits);
            let module = ns_syntax::parse_but_for_object_literal_gaps(&text)
                .expect("the search accepted the repaired text");
            return Reference::Repaired {
                cost,
                members: members_by_place(&module),
                edits: search.edits,
            };
        }
    }
    Reference::AboveBound
}

/// The tokens an edit may name: the lexer's without its `EndOfInput`.
fn real_tokens(tokens: &[Token]) -> Vec<Token> {
    tokens
        .iter()
        .copied()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect()
}

/// The exhaustive search of the edit sets of one cost.
struct Search<'source> {
    source: &'source str,
    tokens: &'source [Token],
    /// The dialect `source` is written in, which no edit may change.
    dialect: ns_syntax::ast::Dialect,
    /// The edits chosen so far, in the canonical order: gaps
    /// non-decreasing, at one gap the insertions, in either order, before
    /// the deletion.
    edits: Vec<Edit>,
}

impl Search<'_> {
    /// Whether an edit set of exactly `cost` after the edits chosen so far
    /// repairs the text, leaving the latest such set in `edits`. The sets
    /// are visited latest first -- every next edit from the greatest gap
    /// down, at one gap the insertions in Σ's order before the deletion --
    /// so the first that repairs is the latest, compared edit by edit.
    fn latest_of_cost(&mut self, cost: usize) -> bool {
        if cost == 0 {
            return self.repairs();
        }
        // After an insertion the next edit may stand at its gap too; after
        // a deletion only past it, the gap's insertions coming first.
        let lowest_gap = match self.edits.last() {
            None => 0,
            Some(Edit {
                gap,
                kind: EditKind::Insert(_),
            }) => *gap,
            Some(Edit {
                gap,
                kind: EditKind::Delete,
            }) => gap + 1,
        };
        for gap in (lowest_gap..=self.tokens.len()).rev() {
            let mut kinds: Vec<EditKind> = Inserted::ALL
                .iter()
                .copied()
                .map(EditKind::Insert)
                .collect();
            if gap < self.tokens.len() {
                kinds.push(EditKind::Delete);
            }
            for kind in kinds {
                if kind.cost() > cost {
                    continue;
                }
                self.edits.push(Edit { gap, kind });
                if self.latest_of_cost(cost - kind.cost()) {
                    return true;
                }
                self.edits.pop();
            }
        }
        false
    }

    /// Whether the edits chosen are a repair (`repairs`).
    fn repairs(&self) -> bool {
        repairs(self.source, self.tokens, self.dialect, &self.edits)
    }
}

/// Whether `edits` repair `source`, which lexes (`repairs`).
pub fn is_repair(source: &str, edits: &[Edit]) -> bool {
    let tokens = real_tokens(&ns_syntax::lex(source).expect("the text lexes"));
    repairs(source, &tokens, ns_syntax::lexer::dialect_of(source), edits)
}

/// Whether `edits` repair `source`, whose tokens are `tokens` and whose
/// dialect is `dialect`: `parse` accepts the edited token stream with its
/// free closers, but for object literals' gaps.
///
/// The edits are token edits, so the text they write must lex as exactly
/// the edited stream, kind by kind and spelling by spelling: a `)` written
/// inside an interpolation would end it and turn the tokens after it into
/// string text, and a deleted string piece would turn the rest of the
/// string into other tokens -- several edits for the price of one. A text
/// that lexes otherwise is no repair by these edits, and a text in another
/// dialect -- a token before NewspeakNext's language id, or the id deleted
/// -- is not the module edited.
///
/// First, `balanced` rejects the stream before anything is written; it is
/// exact, rejecting no stream `parse` would accept (its doc comment proves
/// it).
fn repairs(
    source: &str,
    tokens: &[Token],
    dialect: ns_syntax::ast::Dialect,
    edits: &[Edit],
) -> bool {
    let edited = edited_stream(source, tokens, edits);
    if !balanced(&edited) {
        return false;
    }
    let text = repaired(source, tokens, edits);
    if ns_syntax::lexer::dialect_of(&text) != dialect {
        return false;
    }
    lexes_as_edited(&text, &edited) && well_formed(&text)
}

/// Whether the text `edits` write of `source` lexes as exactly the edited
/// token stream with its free closers, kind by kind and spelling by
/// spelling (`repairs`).
pub fn lexes_as_written(source: &str, tokens: &[Token], edits: &[Edit]) -> bool {
    let edited = edited_stream(source, tokens, edits);
    lexes_as_edited(&repaired(source, tokens, edits), &edited)
}

/// Whether `text` lexes as exactly `edited` followed by its free closers.
fn lexes_as_edited(text: &str, edited: &[(TokenKind, &str)]) -> bool {
    let Ok(lexed) = ns_syntax::lex(text) else {
        return false;
    };
    let expected = edited.iter().copied().chain(
        free_suffix(edited)
            .into_iter()
            .map(|closer| (closer, spelling_of_closer(closer))),
    );
    let mut lexed = real_tokens(&lexed).into_iter();
    for (kind, spelling) in expected {
        match lexed.next() {
            Some(token) if token.kind == kind && token.span.text(text) == spelling => {}
            _ => return false,
        }
    }
    lexed.next().is_none()
}

/// The token stream `edits` make of `tokens`, each token by its kind and
/// its spelling: the deleted ones left out, the inserted ones added where
/// they stand.
pub fn edited_stream<'text>(
    source: &'text str,
    tokens: &[Token],
    edits: &[Edit],
) -> Vec<(TokenKind, &'text str)> {
    let tokens = real_tokens(tokens);
    let mut stream = Vec::with_capacity(tokens.len() + edits.len());
    let mut edits = edits.iter().peekable();
    for gap in 0..=tokens.len() {
        let mut deleted = false;
        while let Some(edit) = edits.next_if(|edit| edit.gap == gap) {
            match edit.kind {
                EditKind::Insert(inserted) => stream.push((inserted.kind(), inserted.spelling())),
                EditKind::Delete => deleted = true,
            }
        }
        if let Some(token) = tokens.get(gap)
            && !deleted
        {
            stream.push((token.kind, token.span.text(source)));
        }
    }
    stream
}

/// Whether the brackets of `stream` nest: every `)`, `]` and `}` closes
/// the innermost open `(`, `[` or `{`, which must be its own; groups left
/// open at the end are allowed, since the free suffix closes them.
///
/// Exact: `parse` accepts no stream this rejects. Every production of
/// either dialect's grammar that takes one of these six tokens takes the
/// opener and its own closer as one pair, with balanced tokens between
/// them -- a group, a body, a block, a closure, a tuple, a block type or
/// type arguments -- and no production takes a lone opener or closer; an
/// interpolation's delimiters are no such tokens, the lexer making them
/// parts of a `StringHead`, `StringMiddle` or `StringTail`, and a bracket
/// inside a string, symbol or comment is no token at all. So the bracket
/// tokens of an accepted stream nest. The repaired stream is the edited
/// stream followed by closers only, and a closer appended at the end
/// cannot mend a mismatch before it: a stream whose closer meets another
/// kind's opener on top is refused with any suffix.
pub fn balanced(stream: &[(TokenKind, &str)]) -> bool {
    let mut stack = Vec::new();
    for (kind, _) in stream {
        match kind {
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                stack.push(*kind)
            }
            // The guard pops the opener either way: a closer of its own
            // kind closes it, any other refuses the stream.
            TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
                if stack.pop().and_then(closer_of) != Some(*kind) =>
            {
                return false;
            }
            _ => {}
        }
    }
    true
}

/// The text `edits` make of `source`, whose tokens are `tokens`: an
/// insertion written as its spelling between two spaces directly before
/// the token it stands before -- at the last gap directly after the last
/// token -- and a deleted token as one space; the text between the tokens
/// kept.
pub fn applied(source: &str, tokens: &[Token], edits: &[Edit]) -> String {
    let tokens = real_tokens(tokens);
    let mut text = String::with_capacity(source.len() + 4 * edits.len());
    let mut written = 0;
    let mut edits = edits.iter().peekable();
    for gap in 0..=tokens.len() {
        let start = tokens.get(gap).map_or_else(
            || tokens.last().map_or(0, |last| last.span.end),
            |token| token.span.start,
        ) as usize;
        text.push_str(&source[written..start]);
        written = start;
        let mut deleted = false;
        while let Some(edit) = edits.next_if(|edit| edit.gap == gap) {
            match edit.kind {
                EditKind::Insert(inserted) => {
                    text.push(' ');
                    text.push_str(inserted.spelling());
                    text.push(' ');
                }
                EditKind::Delete => deleted = true,
            }
        }
        if let Some(token) = tokens.get(gap) {
            let end = token.span.end as usize;
            if deleted {
                text.push(' ');
            } else {
                text.push_str(&source[start..end]);
            }
            written = end;
        }
    }
    text.push_str(&source[written..]);
    text
}

/// `applied`'s text with the free suffix appended (`free_suffix`).
pub fn repaired(source: &str, tokens: &[Token], edits: &[Edit]) -> String {
    let mut text = applied(source, tokens, edits);
    let suffix = free_suffix(&edited_stream(source, tokens, edits));
    if !suffix.is_empty() {
        // On a line of its own, so that no line comment at the end of the
        // text takes the closers.
        text.push('\n');
        for closer in suffix {
            text.push(' ');
            text.push_str(spelling_of_closer(closer));
        }
        text.push('\n');
    }
    text
}

/// The closers of the groups `stream` leaves open, innermost first, by a
/// stack in which an opener pushes and a closer pops only its own opener
/// at the top, any other closer leaving the stack as it is.
pub fn free_suffix(stream: &[(TokenKind, &str)]) -> Vec<TokenKind> {
    let mut stack = Vec::new();
    for (kind, _) in stream {
        match kind {
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                stack.push(*kind)
            }
            TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
                if stack.last().copied().and_then(closer_of) == Some(*kind) =>
            {
                stack.pop();
            }
            _ => {}
        }
    }
    stack.into_iter().rev().filter_map(closer_of).collect()
}

fn closer_of(opener: TokenKind) -> Option<TokenKind> {
    match opener {
        TokenKind::LeftParenthesis => Some(TokenKind::RightParenthesis),
        TokenKind::LeftBracket => Some(TokenKind::RightBracket),
        TokenKind::LeftBrace => Some(TokenKind::RightBrace),
        _ => None,
    }
}

fn spelling_of_closer(closer: TokenKind) -> &'static str {
    match closer {
        TokenKind::RightParenthesis => ")",
        TokenKind::RightBracket => "]",
        _ => "}",
    }
}

/// Whether `parse` accepts `source` but for object literals, each refused
/// as the gap it is and read whole.
pub fn well_formed(source: &str) -> bool {
    ns_syntax::parse_but_for_object_literal_gaps(source).is_some()
}

/// A message pattern's selector, a keyword pattern's parts joined.
pub fn selector(pattern: &MessagePattern) -> String {
    match pattern {
        MessagePattern::Unary { selector, .. } | MessagePattern::Binary { selector, .. } => {
            selector.name.clone()
        }
        MessagePattern::Keyword { parts, .. } => parts
            .iter()
            .map(|part| format!("{}:", part.keyword.name))
            .collect(),
    }
}

/// Every member of every class in `module` by place, in source order: a
/// method, a nested class, a lazy slot, and a header's slot, whose place
/// is the class's header.
pub fn members_by_place(module: &Module) -> Vec<MemberByPlace> {
    placed_members(module)
        .into_iter()
        .map(|(place, member, _)| MemberByPlace { place, member })
        .collect()
}

/// `members_by_place`'s places and members, each with its span.
pub fn placed_members(module: &Module) -> Vec<(String, String, Span)> {
    fn walk(class: &ClassDeclaration, path: &str, found: &mut Vec<(String, String, Span)>) {
        let path = format!("{path}/{}", class.name.name);
        for slot in &class.instance_side.header_slots {
            found.push((
                format!("{path} header"),
                format!("slot {}", slot.name.name),
                slot.span,
            ));
        }
        let sides = std::iter::once(("instance", &class.instance_side))
            .chain(class.class_side.iter().map(|side| ("class", side)));
        for (side, body) in sides {
            let place = format!("{path} {side}");
            for member in &body.members {
                match member {
                    Member::Method(method) => {
                        found.push((
                            place.clone(),
                            format!("method {}", selector(&method.pattern)),
                            method.span,
                        ));
                    }
                    Member::Class(nested) => {
                        found.push((
                            place.clone(),
                            format!("class {}", nested.name.name),
                            nested.span,
                        ));
                        walk(nested, &path, found);
                    }
                    Member::LazySlot(slot) => {
                        found.push((place.clone(), format!("lazy {}", slot.name.name), slot.span));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    walk(&module.root_class, "", &mut found);
    found
}
