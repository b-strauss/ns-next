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

    /// The token kind the spelling lexes as, where it is a bracket the
    /// free suffix's stack reads.
    fn kind(self) -> Option<TokenKind> {
        match self {
            Inserted::CloseParenthesis => Some(TokenKind::RightParenthesis),
            Inserted::CloseBracket => Some(TokenKind::RightBracket),
            Inserted::CloseBrace => Some(TokenKind::RightBrace),
            Inserted::OpenParenthesis => Some(TokenKind::LeftParenthesis),
            Inserted::OpenBracket => Some(TokenKind::LeftBracket),
            Inserted::OpenBrace => Some(TokenKind::LeftBrace),
            _ => None,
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
    /// No repair costs `maximum_cost` or less.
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
            edits: Vec::new(),
        };
        if search.latest_of_cost(cost) {
            let text = repaired(source, &tokens, &search.edits);
            return Reference::Repaired {
                cost,
                members: members_of_accepted(&text),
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
            return well_formed(&repaired(self.source, self.tokens, &self.edits));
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

/// `applied`'s text with the free suffix appended: the closers of the
/// groups the edited tokens leave open, innermost first, by a stack in
/// which an opener pushes and a closer pops only its own opener at the
/// top.
pub fn repaired(source: &str, tokens: &[Token], edits: &[Edit]) -> String {
    let tokens = real_tokens(tokens);
    let mut text = applied(source, &tokens, edits);
    let mut stack = Vec::new();
    let mut read = |kind: TokenKind| match kind {
        TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
            stack.push(kind)
        }
        // A closer pops only its own opener at the top; any other closer
        // leaves the stack as it is.
        TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
            if stack.last().copied().and_then(closer_of) == Some(kind) =>
        {
            stack.pop();
        }
        _ => {}
    };
    let mut edits = edits.iter().peekable();
    for gap in 0..=tokens.len() {
        let mut deleted = false;
        while let Some(edit) = edits.next_if(|edit| edit.gap == gap) {
            match edit.kind {
                EditKind::Insert(inserted) => {
                    if let Some(kind) = inserted.kind() {
                        read(kind);
                    }
                }
                EditKind::Delete => deleted = true,
            }
        }
        if let Some(token) = tokens.get(gap)
            && !deleted
        {
            read(token.kind);
        }
    }
    if !stack.is_empty() {
        // On a line of its own, so that no line comment at the end of the
        // text takes the closers.
        text.push('\n');
        for opener in stack.into_iter().rev() {
            text.push(' ');
            text.push_str(match opener {
                TokenKind::LeftParenthesis => ")",
                TokenKind::LeftBracket => "]",
                _ => "}",
            });
        }
        text.push('\n');
    }
    text
}

fn closer_of(opener: TokenKind) -> Option<TokenKind> {
    match opener {
        TokenKind::LeftParenthesis => Some(TokenKind::RightParenthesis),
        TokenKind::LeftBracket => Some(TokenKind::RightBracket),
        TokenKind::LeftBrace => Some(TokenKind::RightBrace),
        _ => None,
    }
}

/// The members by place of a text `well_formed` accepts: `parse`'s, or,
/// where an object literal's gap refuses it, `parse_for_editor`'s, which
/// reads the literal whole.
fn members_of_accepted(text: &str) -> Vec<MemberByPlace> {
    match ns_syntax::parse(text) {
        Ok(module) => members_by_place(&module),
        Err(_) => members_by_place(&ns_syntax::parse_for_editor(text).module),
    }
}

/// Whether `parse` accepts `source` but for object literals, each refused
/// as the gap it is and read whole.
pub fn well_formed(source: &str) -> bool {
    match ns_syntax::parse(source) {
        Ok(_) => true,
        Err(diagnostics) => diagnostics
            .iter()
            .all(|diagnostic| diagnostic.rule == "syntax.gap.object-literal"),
    }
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
