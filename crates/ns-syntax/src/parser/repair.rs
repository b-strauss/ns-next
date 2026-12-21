//! R, the editor's bracket-repair pass (`docs/design/frontend.md`,
//! "Recovery"): it reads the lexer's tokens once, left to right, with an
//! explicit stack and no recursion, and answers the tokens the parser
//! reads for an editor -- the lexer's, minus the closers it drops, plus
//! zero-width synthetic closers -- with one diagnostic per dropped or
//! synthetic token.
//!
//! The pass decides only what it can know from the brackets and the
//! class skeleton: a class's header, instance side and class side, which
//! closer may end one of them and where a class side begins (rule 3),
//! each method body's end, and the end of the input, which closes every
//! group still open (rule 4). It pairs every bracket so that it can find
//! those groups, but writes no closer for a code group and drops none on
//! a code group's account, except where one of its own decisions closes
//! the groups above a skeleton group -- a lift, a header's end, a class
//! side's `:`, a class head on a class side, the end of the input: every
//! other repair inside a member is the parser's, which reads the pass's
//! tokens within its placements -- where each header, side, body and
//! member begins and ends.
//!
//! The free-closer count (`FreeClosers`) decides what a closer of a
//! header, a side or a body stands for. Where the text after it closes
//! every group open there, a closer that ends its group too early -- a
//! deeper group's, or its own where what follows cannot follow the group
//! or the group cannot end yet -- is the surplus one, and deleting it is
//! the repair. A lift closes a group before what follows it only where
//! the text never closes it, since closing it there costs nothing more
//! than the closer the end of the input brings anyway.

mod evidence;
mod free_closers;
mod skeleton;
#[cfg(test)]
mod tests;

use crate::ast::{Dialect, SidePlace};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Token, TokenKind};
use evidence::{CodeClass, CodeClassPhase, Redirect, Summary};
use free_closers::{FreeClosers, is_bracket_closer};
use skeleton::{ClassReader, ClassState, Heads, Pending, Role, Skeleton};

/// Where the pass starts: at a module's level, or inside a side whose
/// members are the tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepairStart {
    Module,
    Side(SidePlace),
}

/// What a placement is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlacedKind {
    Header,
    InstanceSide,
    ClassSide,
    Body,
    Member,
}

/// A group or a member the pass placed: indices into `Repaired::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) kind: PlacedKind,
    /// A group's opener; a member's first token. A synthetic token only
    /// for the module's class's instance side whose opener the text lost.
    pub(crate) start: usize,
    /// A group's closer; for a member, the next member's first token at
    /// its level, its side's closer, or the end of input where the pass
    /// started in a side.
    pub(crate) end: usize,
}

/// A class nested in a side and the groups the pass placed for it, so
/// that the parser skips to them as to the module's class's: indices into
/// `Repaired::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacedClass {
    /// Its `class`.
    pub(crate) class: usize,
    /// Its header's opener.
    pub(crate) header: Option<usize>,
    /// Its instance side's opener and closer.
    pub(crate) side: Option<(usize, usize)>,
    /// Its class side's opener.
    pub(crate) class_side: Option<usize>,
}

/// The tokens the parser reads for an editor, the repair's diagnostics
/// and the placements.
pub(crate) struct Repaired {
    /// The repaired tokens, ending with the input's `EndOfInput`.
    pub(crate) tokens: Vec<Token>,
    /// One per dropped or synthetic token, in the order of the tokens they
    /// stand at.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// For each of `diagnostics`, the index in `tokens` of the synthetic
    /// closer it reports, `None` for a dropped token's.
    pub(crate) synthetic_of: Vec<Option<usize>>,
    /// Sorted by `start`, an enclosing placement before those inside it.
    pub(crate) placed: Vec<Placed>,
    /// Each class nested in a side, with the groups placed for it.
    pub(crate) classes: Vec<PlacedClass>,
    /// The work the pass did: each token read, pushed and popped, each
    /// position the free-closer scan passed and each token a head test
    /// walked.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) steps: usize,
    /// The first token of every head the pass found certain (rule 2),
    /// lifted or not.
    #[cfg(test)]
    pub(crate) evidence: Vec<usize>,
    /// Each `(` group's opener, a lexer index, and whether the pass
    /// classifies its content as no parenthesized expression's.
    #[cfg(test)]
    pub(crate) group_classes: Vec<(usize, bool)>,
    /// Each class head read at a member level, its `class` a lexer index,
    /// and whether its skeleton was counted (`Skeleton::count`) and kept
    /// (`Pass::pop`) rather than read token by token.
    #[cfg(test)]
    pub(crate) counted_classes: Vec<(usize, bool)>,
}

/// The bracket-repair pass over `tokens`, the lexer's tokens of `source`
/// in `dialect`.
pub(crate) fn repair(
    source: &str,
    tokens: &[Token],
    dialect: Dialect,
    start: RepairStart,
) -> Repaired {
    let end_of_input = tokens
        .iter()
        .position(|token| token.kind == TokenKind::EndOfInput)
        .unwrap_or(tokens.len());
    let tokens_before_end = &tokens[..end_of_input];
    let end_token = tokens.get(end_of_input).copied().unwrap_or_else(|| {
        let end = u32::try_from(source.len()).unwrap_or(u32::MAX);
        Token {
            kind: TokenKind::EndOfInput,
            span: Span::new(end, end),
        }
    });
    let mut steps = 0;
    // One reader of the tokens' heads, the module's groups' and the
    // pass's, so that a class's head is read once; the types a head's `>`
    // ends, which pair their groups among themselves, read first.
    let mut heads = Heads::new(source, tokens_before_end, dialect);
    heads.module = start == RepairStart::Module;
    let head_types = heads.head_types(&mut steps);
    let free_closers = FreeClosers::count(tokens_before_end, &head_types, &mut steps);
    let root = match start {
        RepairStart::Module => root_skeleton(&mut heads, &free_closers, &mut steps),
        RepairStart::Side(_) => None,
    };
    let root_side_closer = match start {
        RepairStart::Module if root.is_none() => {
            root_side_closer(tokens_before_end, &free_closers, dialect, &mut steps)
        }
        _ => None,
    };
    let bottom = match start {
        RepairStart::Module => Role::Root,
        RepairStart::Side(place) => Role::Side(place),
    };
    let mut pass = Pass {
        heads,
        free_closers,
        head_types,
        classes: Vec::new(),
        readers: Vec::new(),
        reading_at: 0,
        body: dialect.brackets().body.open,
        body_closer: dialect.brackets().body.close,
        root_side_closer,
        stack: vec![Entry {
            skeleton: root,
            ..Entry::new(None, bottom, false, 0, false)
        }],
        holders: vec![0],
        counted: Vec::new(),
        redirect: None,
        pending_evidence: None,
        open_of: Default::default(),
        types: Vec::new(),
        instance_sides: Vec::new(),
        out: Vec::with_capacity(tokens.len()),
        removed: Vec::new(),
        insertions: Vec::new(),
        placements: Vec::new(),
        diagnostics: Vec::new(),
        position: 0,
        end_span: end_token.span,
        steps,
        last_written: None,
        #[cfg(test)]
        evidence: Vec::new(),
        #[cfg(test)]
        group_classes: Vec::new(),
        #[cfg(test)]
        counted_classes: Vec::new(),
    };
    for index in 0..end_of_input {
        pass.position = index;
        pass.read(index);
    }
    pass.position = end_of_input;
    pass.end();
    pass.finish(end_token)
}

/// The skeleton of the module's class (`Skeleton::count`), whose extent
/// begins at the first class head of the module's level, or at the level's
/// start where none stands. Counted where the level is balanced up to that
/// head -- each group it opens closed and no closer at it -- and the
/// extent closes; otherwise the pass reads the head token by token.
fn root_skeleton(
    heads: &mut Heads<'_>,
    closers: &FreeClosers,
    steps: &mut usize,
) -> Option<Skeleton> {
    let mut position = 0;
    loop {
        *steps += 1;
        let kind = heads.kind(position);
        if kind == TokenKind::EndOfInput {
            return Skeleton::count(heads, closers, None, None, steps);
        }
        if heads.class_head_starts(position) {
            let name = position + if heads.is_access(position) { 2 } else { 1 };
            return Skeleton::count(heads, closers, Some(name), None, steps);
        }
        if Group::opened_by(kind).is_some() {
            position = closers.partner(position)? + 1;
        } else if Group::closed_by(kind).is_some() {
            return None;
        } else {
            position += 1;
        }
    }
}

/// Where the module's level ends with a closer of no group, a `:` and a
/// group of the body bracket -- the module's class's class side --, that
/// closer: the instance side's own, every closer of it before being
/// surplus.
fn root_side_closer(
    tokens: &[Token],
    closers: &FreeClosers,
    dialect: Dialect,
    steps: &mut usize,
) -> Option<usize> {
    #[derive(Clone, Copy)]
    enum Tail {
        Other,
        Closer(usize),
        Colon(usize),
        ClassSide(usize),
    }
    let body = dialect.brackets().body;
    let mut tail = Tail::Other;
    let mut position = 0;
    while position < tokens.len() {
        *steps += 1;
        let kind = tokens[position].kind;
        if Group::opened_by(kind).is_some() {
            let closer = closers.partner(position)?;
            tail = match tail {
                Tail::Colon(free) if kind == body.open => Tail::ClassSide(free),
                _ => Tail::Other,
            };
            position = closer + 1;
            continue;
        }
        tail = match tail {
            _ if kind == body.close => Tail::Closer(position),
            Tail::Closer(free) if kind == TokenKind::Colon => Tail::Colon(free),
            _ => Tail::Other,
        };
        position += 1;
    }
    match tail {
        Tail::ClassSide(free) => Some(free),
        _ => None,
    }
}

/// Each `(` group of `source`, a Newspeak3 module, by its opener's index
/// in `tokens`, and whether the pass classifies its content as no
/// parenthesized expression's (rule 2's bottom-up classification).
#[cfg(test)]
pub(crate) fn newspeak3_group_classes(source: &str, tokens: &[Token]) -> Vec<(usize, bool)> {
    repair(source, tokens, Dialect::Newspeak3, RepairStart::Module).group_classes
}

/// A group of brackets the pass pairs: `(`…`)`, `[`…`]`, `{`…`}`, and an
/// interpolation, which a `StringHead` opens, a `StringMiddle` closes and
/// opens again and a `StringTail` closes. A `<`…`>` is no group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Parenthesis,
    Bracket,
    Brace,
    Interpolation,
}

impl Group {
    const COUNT: usize = 4;

    /// The group `kind` opens.
    fn opened_by(kind: TokenKind) -> Option<Group> {
        match kind {
            TokenKind::LeftParenthesis => Some(Group::Parenthesis),
            TokenKind::LeftBracket => Some(Group::Bracket),
            TokenKind::LeftBrace => Some(Group::Brace),
            TokenKind::StringHead | TokenKind::StringMiddle => Some(Group::Interpolation),
            _ => None,
        }
    }

    /// The group `kind` closes.
    fn closed_by(kind: TokenKind) -> Option<Group> {
        match kind {
            TokenKind::RightParenthesis => Some(Group::Parenthesis),
            TokenKind::RightBracket => Some(Group::Bracket),
            TokenKind::RightBrace => Some(Group::Brace),
            TokenKind::StringTail | TokenKind::StringMiddle => Some(Group::Interpolation),
            _ => None,
        }
    }

    fn slot(self) -> usize {
        match self {
            Group::Parenthesis => 0,
            Group::Bracket => 1,
            Group::Brace => 2,
            Group::Interpolation => 3,
        }
    }

    /// The token a synthetic closer of the group is.
    fn closer(self) -> TokenKind {
        match self {
            Group::Parenthesis => TokenKind::RightParenthesis,
            Group::Bracket => TokenKind::RightBracket,
            Group::Brace => TokenKind::RightBrace,
            Group::Interpolation => TokenKind::StringTail,
        }
    }

    /// How a closer of the group is written in a diagnostic.
    fn closer_spelling(self) -> &'static str {
        match self {
            Group::Parenthesis | Group::Interpolation => ")",
            Group::Bracket => "]",
            Group::Brace => "}",
        }
    }
}

/// An entry of the pass's stack: an open group, or the bottom.
struct Entry {
    /// `None` for the bottom, which no token opened.
    group: Option<Group>,
    role: Role,
    /// For a header or a side, whether its class is the module's.
    top_level: bool,
    /// The index in the output of the token that opened it.
    out_index: usize,
    /// Whether it was opened inside a type annotation: a block type, a
    /// tuple type or type arguments.
    in_type: bool,
    /// At a member level, the class whose head was read there last and
    /// whose skeleton is not done.
    class: Option<Pending>,
    /// At a member level, where the factory's pattern of the class whose
    /// head was read there last ends (`ClassHead::pattern_end`): a type
    /// before it is a parameter's.
    class_pattern_end: usize,
    /// At a side's level, the record in `Pass::classes` of the class whose
    /// head was read there last.
    class_record: Option<usize>,
    /// At a member level, whether a lazy slot is being read, whose value
    /// a group may follow without being a method's body.
    lazy: bool,
    /// Whether no token has been read inside the group yet.
    fresh: bool,
    /// Whether the group began with `:`, the parameters of a block, a
    /// closure or a block type, and its `|` has not come yet.
    parameters: bool,
    /// The placement of a header, a side or a body.
    placed: Option<usize>,
    /// In a side, the placement of the member whose reach runs on.
    member: Option<usize>,
    /// In a side, the position of the last token of the head of the
    /// member that started last: no member starts within it.
    head_until: Option<usize>,
    /// In a side, the position of the first token of the pattern of the
    /// member that started last, past its access modifier.
    pattern_start: Option<usize>,
    /// In a side, the position right after the head of the method that
    /// started last where the text lost its body's opener: a synthetic
    /// one goes there.
    body_missing_at: Option<usize>,
    /// In a side, whether the member that started last is a method, whose
    /// head holds no class's.
    method_head: bool,
    /// The lexer index of the token that opened it.
    opener: Option<usize>,
    /// Its top level as read so far (rule 2's classification).
    summary: Summary,
    /// Whether it is a NewspeakNext object literal's group or inside one:
    /// its members are code, and no head in it is evidence.
    in_object: bool,
    /// Whether it is one of an object literal's own groups, which holds
    /// the literal's members as a side does.
    object_group: bool,
    /// Whether NewspeakNext's `object` before a `{` or `extends` was read
    /// at its top level, and no `.` since: the `{` groups opened there are
    /// the literal's.
    object_pending: bool,
    /// Inside a group, the class whose head was read there last.
    code_class: Option<CodeClass>,
    /// At a member level, the skeleton of the class whose head was read
    /// there last, where its extent closes (`Skeleton::count`): the
    /// module's class's at the bottom, counted before the pass.
    skeleton: Option<Skeleton>,
    /// The place in the record of the counted classes of the class whose
    /// skeleton `skeleton` holds.
    #[cfg(test)]
    counted_class: Option<usize>,
    /// For a NewspeakNext body opened inside a group, the output index of
    /// its head, whose lift the text refused.
    evidence_head: Option<usize>,
}

impl Entry {
    fn new(
        group: Option<Group>,
        role: Role,
        top_level: bool,
        out_index: usize,
        in_type: bool,
    ) -> Self {
        Entry {
            group,
            role,
            top_level,
            out_index,
            in_type,
            class: None,
            class_pattern_end: 0,
            class_record: None,
            lazy: false,
            fresh: true,
            parameters: false,
            placed: None,
            member: None,
            head_until: None,
            pattern_start: None,
            body_missing_at: None,
            method_head: false,
            opener: None,
            summary: Summary::new(),
            in_object: false,
            object_group: false,
            object_pending: false,
            code_class: None,
            skeleton: None,
            #[cfg(test)]
            counted_class: None,
            evidence_head: None,
        }
    }
}

/// A type annotation the pass reads, so that a diagnostic can name a
/// group opened inside it.
struct TypeAnnotation {
    /// The stack's height at its `<`: the groups above are its own.
    height: usize,
    /// How many of its `<` its `>`s have not closed yet.
    angles: usize,
}

/// A synthetic token -- a closer, or the opener of the module's class's
/// instance side -- recorded at the index in the output it stands before.
struct Insertion {
    index: usize,
    kind: TokenKind,
}

/// Where a placement ends: at a token of the output, or at a synthetic
/// closer, by the order it was recorded in.
#[derive(Clone, Copy)]
enum End {
    Out(usize),
    Synthetic(usize),
}

/// A placement while the pass runs, by indices of the output.
struct Placement {
    kind: PlacedKind,
    start: usize,
    /// For a group whose opener the text lost, the synthetic opener's
    /// order among the insertions, which stands for `start`.
    synthetic_start: Option<usize>,
    end: Option<End>,
}

/// A class nested in a side, while the pass reads it (`PlacedClass`).
struct ClassRecord {
    class: usize,
    header: Option<usize>,
    side: Option<usize>,
    class_side: Option<usize>,
}

/// The diagnostics' places: what each stands before.
enum Before {
    NextMember,
    ClassSide,
    EndOfText,
    TypeEnd,
    EnclosingCloser,
}

struct Pass<'tokens> {
    heads: Heads<'tokens>,
    free_closers: FreeClosers,
    /// The types a head's `>` ends (`Heads::head_types`), as `(<, >)`, in
    /// order.
    head_types: Vec<(usize, usize)>,
    /// Each class nested in a side: its `class`'s output index, and its
    /// header's, instance side's and class side's placements.
    classes: Vec<ClassRecord>,
    /// The readers of the heads of the classes the pass met, by the index
    /// a pending class names (`Pending::reader`).
    readers: Vec<ClassReader>,
    /// The input position of the token being read.
    reading_at: usize,
    /// The dialect's body bracket, `(` in Newspeak3 and `{` in
    /// NewspeakNext, and its closer.
    body: TokenKind,
    body_closer: TokenKind,
    /// The closer of the module's class's instance side, where the
    /// module's level ends with a closer of no group before its class
    /// side (`root_side_closer`).
    root_side_closer: Option<usize>,
    stack: Vec<Entry>,
    /// For each group, the stack indices of its open entries, innermost
    /// last, so that a closer finds its group without a walk.
    open_of: [Vec<usize>; Group::COUNT],
    /// The stack indices of the open instance sides, innermost last.
    instance_sides: Vec<usize>,
    /// The stack indices of the entries that can hold a member -- the
    /// bottom, a side, a group directly inside a header -- innermost last:
    /// a lift's target.
    holders: Vec<usize>,
    /// The stack indices of the side entries holding the counted skeleton
    /// of a class nested there, innermost last (`Pass::pop`).
    counted: Vec<usize>,
    /// The lift under way, if one is.
    redirect: Option<Redirect>,
    /// NewspeakNext's body opener of a head whose lift the text refused,
    /// with the head's output index.
    pending_evidence: Option<(usize, usize)>,
    /// The type annotations open, innermost last.
    types: Vec<TypeAnnotation>,
    out: Vec<Token>,
    /// The output indices of the openers found surplus after they were
    /// written, in order: `finish` leaves them out.
    removed: Vec<usize>,
    insertions: Vec<Insertion>,
    placements: Vec<Placement>,
    /// Each diagnostic with the index in the output it stands at.
    /// Each with the output index it stands before and, for a synthetic
    /// closer's, the closer's order among the insertions.
    diagnostics: Vec<(usize, Option<usize>, Diagnostic)>,
    /// The index of the token being read.
    position: usize,
    /// The end of the input's span.
    end_span: Span,
    steps: usize,
    #[cfg(test)]
    evidence: Vec<usize>,
    #[cfg(test)]
    group_classes: Vec<(usize, bool)>,
    #[cfg(test)]
    counted_classes: Vec<(usize, bool)>,
    /// The index of the lexer's token written last.
    last_written: Option<usize>,
}

impl Pass<'_> {
    fn dialect(&self) -> Dialect {
        self.heads.dialect
    }

    fn token(&self, index: usize) -> Token {
        crate::work::count(1);
        self.heads.tokens[index]
    }

    fn kind(&self, index: usize) -> TokenKind {
        self.heads.kind(index)
    }

    /// The kind of the last token the pass emitted, if any.
    fn previous_kind(&self) -> Option<TokenKind> {
        self.out.last().map(|token| token.kind)
    }

    fn top(&self) -> &Entry {
        self.stack.last().expect("the bottom is never popped")
    }

    fn top_mut(&mut self) -> &mut Entry {
        self.stack.last_mut().expect("the bottom is never popped")
    }

    /// How many of the groups open at `index` the text never closes.
    fn missing(&self, index: usize) -> usize {
        (self.stack.len() - 1).saturating_sub(self.free_closers.closers_after(index))
    }

    /// Whether the text after the closer at `index` closes every group
    /// open at it, the closer's own included, each by a closer of its
    /// kind: then the closer may be the surplus one, and deleting it
    /// repairs the text.
    fn surplus(&self, index: usize) -> bool {
        [Group::Parenthesis, Group::Bracket, Group::Brace]
            .into_iter()
            .all(|group| {
                self.free_closers.closers_after_of(index + 1, group)
                    >= self.open_of[group.slot()].len()
            })
    }

    /// The innermost interpolation open: no closer reaches past it, since
    /// the lexer pairs the brackets inside it with the string's own.
    fn barrier(&self) -> usize {
        self.open_of[Group::Interpolation.slot()]
            .last()
            .copied()
            .unwrap_or(0)
    }

    fn read(&mut self, index: usize) {
        debug_assert!(self.redirect.is_none(), "a lift ends where it begins");
        self.steps += 1;
        self.reading_at = index;
        let kind = self.kind(index);
        self.implicit_root_side(index, kind);
        self.missing_body_opener(index);
        self.note_inside(kind);
        self.note_summary(index, kind);
        self.member_evidence(index);
        if self.top().role == Role::Side(SidePlace::Class)
            && self.top().group.is_some()
            && (self.heads.class_head_starts(index) || self.heads.lazy_prefix_starts(index))
            && self.missing(index) >= 1
        {
            // A class side holds methods only.
            self.close_top(Before::NextMember);
            self.complete_redirect();
        }
        // A closer moves no skeleton on: one the pass drops stands for
        // nothing, and one it keeps pops its group.
        if !is_bracket_closer(kind) {
            self.advance_pending(index, kind);
            self.member_starts(index);
        }
        match kind {
            TokenKind::LeftParenthesis
            | TokenKind::LeftBracket
            | TokenKind::LeftBrace
            | TokenKind::StringHead => self.open(index),
            TokenKind::RightParenthesis
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::StringTail => self.close(index),
            TokenKind::StringMiddle => {
                self.close(index);
                let out_index = self.out.len() - 1;
                self.push(Group::Interpolation, Role::Code, false, out_index, index);
            }
            TokenKind::Colon => {
                self.colon(index);
                self.emit(index);
            }
            TokenKind::LessThan => {
                self.type_opens(index);
                self.emit(index);
            }
            TokenKind::GreaterThan => {
                self.type_closes(index, 1);
                self.emit(index);
            }
            TokenKind::BinarySelector if self.closes_angles(index) > 0 => {
                self.type_closes(index, self.closes_angles(index));
                self.emit(index);
            }
            TokenKind::BinarySelector => {
                self.member_level_token(index, kind);
                self.emit(index);
            }
            TokenKind::DoubleBar => {
                self.member_level_token(index, kind);
                self.emit(index);
            }
            _ => {
                self.member_level_token(index, kind);
                self.emit(index);
            }
        }
    }

    /// Keeps the innermost group's record of its first token and its
    /// parameters.
    fn note_inside(&mut self, kind: TokenKind) {
        let top = self.top_mut();
        if top.fresh {
            top.fresh = false;
            // A side's opener begins no parameters: a `:` after it is a
            // class side's.
            top.parameters = kind == TokenKind::Colon && top.role == Role::Code;
        } else if top.parameters && matches!(kind, TokenKind::Bar | TokenKind::DoubleBar) {
            top.parameters = false;
        }
    }

    /// Keeps the innermost group's summary of its top level, and
    /// NewspeakNext's object literal beginning there.
    fn note_summary(&mut self, index: usize, kind: TokenKind) {
        if is_bracket_closer(kind)
            || matches!(kind, TokenKind::StringMiddle | TokenKind::StringTail)
        {
            return;
        }
        let out_index = self.out.len();
        // The head of the class pending in its head reads the token; at a
        // member level an object literal stands only in such a head's
        // clause, where its reader finds one.
        let read = self.read_head_token(index, kind);
        let object = if self.top().role.is_member_level() {
            read
        } else {
            self.heads.object_literal_at(index, &self.free_closers)
        };
        let return_word =
            self.dialect() == Dialect::NewspeakNext && self.heads.is_word(index, "return");
        let top = self.top_mut();
        top.summary.note(kind, out_index, return_word);
        if object {
            top.object_pending = true;
        } else if kind == TokenKind::Dot {
            top.object_pending = false;
        }
    }

    /// How many `>` Newspeak3's binary selector at `index` begins with,
    /// where a type is open: a `>>` closes two types, and a `>=` one, its
    /// `=` split from it.
    fn closes_angles(&self, index: usize) -> usize {
        if self.types.is_empty() {
            return 0;
        }
        let text = self.token(index).span.text(self.heads.source);
        let angles = text.bytes().take_while(|byte| *byte == b'>').count();
        // A `>` touching what follows, `>=`, is split from it in Newspeak3.
        if self.dialect() == Dialect::Newspeak3 || angles == text.len() {
            angles
        } else {
            0
        }
    }

    /// A `<` that begins a type annotation -- a parameter's or a return
    /// type's in a member's head, or a block parameter's, where a `<` is
    /// no operator -- or one inside an open type. A binary method's `<`,
    /// the first token of its pattern, begins none: `public < other`.
    fn type_opens(&mut self, index: usize) {
        let height = self.stack.len();
        if let Some(open) = self.types.last_mut() {
            open.angles += 1;
            return;
        }
        let top = self.top();
        let after_name = self.previous_kind().is_some_and(crate::parser::is_name);
        // In a class's head, a type only in its factory's pattern -- its
        // type parameters, a parameter's type, its return type --, where
        // the head's reader reads one (`Heads::reads_type`): a `<` after
        // the class's name may be a binary pattern's.
        let in_class_head = matches!(
            top.class,
            Some(Pending {
                state: ClassState::Head,
                ..
            })
        );
        let in_pattern = index < top.class_pattern_end;
        let member_head = top.role.is_member_level()
            && !top.lazy
            && top.pattern_start != Some(index)
            && (after_name || self.after_return_arrow());
        let in_parameters = top.parameters && after_name;
        let in_head = member_head
            && (!in_class_head || (in_pattern && self.heads.reads_type(index, &mut self.steps)));
        if in_head || in_parameters {
            self.types.push(TypeAnnotation { height, angles: 1 });
        }
    }

    /// Whether the token before the pass's position stands before a return
    /// type: Newspeak3's `^`, NewspeakNext's arrow `->`
    /// (`r[syntax.next.return-type]`).
    fn after_return_arrow(&self) -> bool {
        match self.dialect() {
            Dialect::Newspeak3 => self.previous_kind() == Some(TokenKind::Caret),
            Dialect::NewspeakNext => {
                self.previous_kind() == Some(TokenKind::BinarySelector)
                    && self
                        .out
                        .last()
                        .is_some_and(|token| token.span.text(self.heads.source) == "->")
            }
        }
    }

    /// `count` closing `>` of the open type at `index`: its last ends it.
    /// A group still open inside it stays open, for the parser to repair,
    /// unless the head's end follows -- Newspeak3's `=`, the body's opener
    /// --: no group of a head holds that, so the group lost its closer
    /// before the `>`, rather than the `>` being one too many.
    fn type_closes(&mut self, index: usize, count: usize) {
        let ends_head = self.heads.type_ends_head(index);
        let Some(open) = self.types.last_mut() else {
            return;
        };
        open.angles = open.angles.saturating_sub(count);
        if open.angles == 0 {
            let height = open.height;
            while ends_head && self.stack.len() > height {
                self.steps += 1;
                self.close_top(Before::TypeEnd);
            }
            self.types.pop();
        }
    }

    /// A member of a side starts at `index` where no member's head is
    /// being read -- the head of the member before it, a class whose
    /// skeleton is not done, a lazy slot before its `.` -- and the side
    /// level's head test holds: its reach begins, and the reach of the
    /// member before it ends.
    fn member_starts(&mut self, index: usize) {
        let top = self.top();
        // A lazy slot whose `.` the text lost ends at a lazy slot's prefix
        // and `::=`, which no expression holds.
        let mutable_lazy = top.lazy
            && self.heads.lazy_prefix_starts(index)
            && self
                .heads
                .lazy_prefix_name(index, |position| position + 1)
                .is_some_and(|name| self.kind(name + 1) == TokenKind::ColonColonEquals);
        if !matches!(top.role, Role::Side(_))
            || top.class.is_some()
            || (top.lazy && self.dialect() == Dialect::Newspeak3 && !mutable_lazy)
            || top.head_until.is_some_and(|until| index <= until)
        {
            return;
        }
        if mutable_lazy {
            self.top_mut().lazy = false;
        }
        let Some(until) = self
            .heads
            .member_head_end(index, &self.free_closers, &mut self.steps)
        else {
            return;
        };
        let word = if self.heads.is_access(index) {
            self.free_closers.next_non_closer(index + 1)
        } else {
            index
        };
        let method_head = match self.dialect() {
            Dialect::Newspeak3 => self.heads.ends_method_head(until),
            Dialect::NewspeakNext => self.heads.is_word(word, "method"),
        };
        // A NewspeakNext method or class head is certain: it ends the lazy
        // slot whose `.` the text lost, as no initializer holds it.
        if self.top().lazy {
            if !method_head && self.kind(word) != TokenKind::Class {
                return;
            }
            self.top_mut().lazy = false;
        }
        // A method's head followed by what only its body begins with: the
        // text lost the body's opener.
        let only_a_body = self.heads.begins_only_a_body(until + 1)
            && !self.heads.return_type_at(until + 1, &mut self.steps);
        let body_missing_at = (method_head && only_a_body).then_some(until + 1);
        let start = self.out.len();
        if let Some(member) = self.top().member {
            self.placements[member].end = Some(End::Out(start));
        }
        let member = self.place(PlacedKind::Member, start);
        let mut pattern_start = if matches!(
            self.kind(index),
            TokenKind::Public | TokenKind::Protected | TokenKind::Private
        ) {
            self.free_closers.next_non_closer(index + 1)
        } else {
            index
        };
        // NewspeakNext's word before a method's pattern
        // (`r[syntax.next.method]`).
        if self.dialect() == Dialect::NewspeakNext && self.heads.is_word(pattern_start, "method") {
            pattern_start = self.free_closers.next_non_closer(pattern_start + 1);
        }
        let top = self.top_mut();
        top.member = Some(member);
        top.head_until = Some(until);
        top.pattern_start = Some(pattern_start);
        top.body_missing_at = body_missing_at;
        top.method_head = method_head;
    }

    /// Whether the input position `opener` lies in a type a head's `>`
    /// ends.
    fn in_head_type(&self, opener: Option<usize>) -> bool {
        let Some(opener) = opener else {
            return false;
        };
        let after = self
            .head_types
            .partition_point(|(angle, _)| *angle < opener);
        after
            .checked_sub(1)
            .is_some_and(|before| opener < self.head_types[before].1)
    }

    /// Records a placement starting at the output's index `start`.
    fn place(&mut self, kind: PlacedKind, start: usize) -> usize {
        self.placements.push(Placement {
            kind,
            start,
            synthetic_start: None,
            end: None,
        });
        self.placements.len() - 1
    }

    /// The reader of the head of the class the innermost entry reads in
    /// its head: at a member level its pending class's, in a group its
    /// code class's.
    fn head_reader(&self) -> Option<usize> {
        let top = self.top();
        if top.role.is_member_level() {
            top.class
                .filter(|class| class.state == ClassState::Head)
                .and_then(|class| class.reader)
        } else {
            top.code_class
                .filter(|class| class.phase == CodeClassPhase::Head)
                .and_then(|class| class.pending.reader)
        }
    }

    /// Hands the token at `index`, no opener, to the reader of the head
    /// the innermost entry reads (`head_reader`), and answers whether it
    /// begins an object literal there.
    fn read_head_token(&mut self, index: usize, kind: TokenKind) -> bool {
        if Group::opened_by(kind).is_some() {
            return false;
        }
        let Some(reader) = self.head_reader() else {
            return false;
        };
        self.readers[reader].token(&mut self.heads, &self.free_closers, index, &mut self.steps)
    }

    /// The skeleton of the class nested in the side the pass stands in,
    /// whose `class` is at `index` and name at `name`, where its extent
    /// closes (`Skeleton::count`) and the text closes every group open
    /// around it: its level ends at the side's closer, the end of input for
    /// a pass started in a side.
    fn nested_skeleton(&mut self, index: usize, name: usize) -> Option<Skeleton> {
        // A group open around the class that the text never closes makes
        // rule 1 and the lifts pair its brackets otherwise than the text.
        if name != index + 1 || self.missing(index) > 0 {
            return None;
        }
        let level_end = match self.top().opener {
            Some(opener) => Some(self.free_closers.partner(opener)?),
            None => None,
        };
        Skeleton::count(
            &mut self.heads,
            &self.free_closers,
            Some(name),
            level_end,
            &mut self.steps,
        )
    }

    /// A reader for the head of the class whose name is at `name`, in the
    /// pass's table.
    fn new_reader(&mut self, name: usize) -> usize {
        let reader = ClassReader::new(&mut self.heads, name, &self.free_closers, &mut self.steps);
        self.readers.push(reader);
        self.readers.len() - 1
    }

    /// Moves the skeleton of the class read at the member level on: a
    /// token that cannot continue it ends what the class awaited.
    fn advance_pending(&mut self, index: usize, kind: TokenKind) {
        if !self.top().role.is_member_level() {
            let body = self.body;
            let top = self.top_mut();
            if let Some(class) = top.code_class {
                let keep = match class.phase {
                    CodeClassPhase::Head => kind != TokenKind::Dot,
                    CodeClassPhase::InHeader { .. } => true,
                    CodeClassPhase::AwaitSide { .. } => kind == body,
                };
                if !keep {
                    top.code_class = None;
                }
            }
            return;
        }
        let next = self.kind(self.free_closers.next_non_closer(index + 1));
        let body = self.body;
        let top = self.top_mut();
        let Some(pending) = top.class else {
            return;
        };
        let keep = match pending.state {
            ClassState::Head => kind != TokenKind::Dot,
            ClassState::AwaitInstanceSide => kind == body,
            ClassState::AwaitClassSide { colon: false } => kind == TokenKind::Colon && next == body,
            ClassState::AwaitClassSide { colon: true } => kind == body,
        };
        // The module holds one class: a token that cannot continue the
        // module's class's skeleton is no end of it. A counted skeleton's
        // groups are its class's up to the last.
        let counted = top
            .skeleton
            .is_some_and(|skeleton| index <= skeleton.last());
        if !keep && !pending.top_level && !counted {
            top.class = None;
        }
    }

    /// A member level's own tokens: a class's head, a lazy slot's prefix
    /// and the `.` that ends a slot.
    fn member_level_token(&mut self, index: usize, kind: TokenKind) {
        let role = self.top().role;
        if !role.is_member_level() {
            self.code_level_token(index, kind);
            return;
        }
        let in_head =
            self.top().method_head && self.top().head_until.is_some_and(|until| index <= until);
        // A `class` that names the class before it, `class class`, or
        // stands after an access modifier that does, begins no head.
        let a_name = self.heads.names_a_class(index)
            || self.heads.language_id_at(index)
            || (index > 0
                && self.heads.is_access(index - 1)
                && self.heads.names_a_class(index - 1));
        if kind == TokenKind::Class
            && !in_head
            && !a_name
            && crate::parser::is_name(self.kind(self.free_closers.next_non_closer(index + 1)))
            && role != Role::Side(SidePlace::Class)
        {
            let name = self.free_closers.next_non_closer(index + 1);
            // The module's class's skeleton was counted before the pass;
            // a class nested in a side is counted at its head. Where its
            // extent does not close, its reader reads its head token by
            // token.
            let skeleton = match role {
                Role::Root => self.top().skeleton,
                _ => self.nested_skeleton(index, name),
            };
            let reader = skeleton.is_none().then(|| self.new_reader(name));
            let pattern_end = self
                .heads
                .class_head(name, &self.free_closers, &mut self.steps)
                .pattern_end;
            #[cfg(test)]
            self.counted_classes.push((index, skeleton.is_some()));
            let height = self.stack.len() - 1;
            if role != Role::Root && skeleton.is_some() && self.counted.last() != Some(&height) {
                self.counted.push(height);
            }
            #[cfg(test)]
            let place = self.counted_classes.len() - 1;
            let top = self.top_mut();
            top.skeleton = skeleton;
            #[cfg(test)]
            {
                top.counted_class = Some(place);
            }
            top.class = Some(Pending {
                state: ClassState::Head,
                top_level: role == Role::Root,
                reader,
            });
            top.class_pattern_end = pattern_end;
            top.class_record = None;
            top.lazy = false;
            if matches!(role, Role::Side(_)) {
                let record = self.classes.len();
                self.classes.push(ClassRecord {
                    class: self.out.len(),
                    header: None,
                    side: None,
                    class_side: None,
                });
                self.top_mut().class_record = Some(record);
            }
        } else if self.top().class.is_none() && self.heads.lazy_prefix_starts(index) {
            // A class's head is no lazy slot's: `class X = lazy new () ()`.
            let top = self.top_mut();
            top.lazy = true;
            top.class = None;
        } else if kind == TokenKind::Dot {
            self.top_mut().lazy = false;
        }
    }

    /// A group's own tokens that rule 2 reads: a class's head, which a
    /// lift may move to the member level, and the `=` its header follows.
    fn code_level_token(&mut self, index: usize, kind: TokenKind) {
        if kind == TokenKind::Class {
            self.code_class_head(index);
        }
    }

    /// An opener: a class's header or side where its skeleton awaits one,
    /// a method's body directly in a side, any other group otherwise.
    fn open(&mut self, index: usize) {
        let kind = self.kind(index);
        self.type_lost_its_angle(index, kind);
        let group = Group::opened_by(kind).expect("an opener");
        if !self.top().role.is_member_level()
            && kind == self.body
            && let Some(class) = self.top().code_class
            && let CodeClassPhase::AwaitSide { closer, .. } = class.phase
            && closer + 1 == self.out.len()
        {
            // A class's instance side right after its header's closer:
            // its head is certain (rule 2).
            self.class_evidence(index, class);
        }
        let code_header = !self.top().role.is_member_level()
            && kind == self.body
            && self.types.is_empty()
            && self.top().code_class.is_some_and(|class| {
                // Newspeak3's header follows the class's `=`: without one,
                // `class new name` is a statement.
                class.phase == CodeClassPhase::Head
                    && class.pending.reader.is_some_and(|reader| {
                        let reader = &self.readers[reader];
                        (self.dialect() != Dialect::Newspeak3 || reader.equals() > 0)
                            && reader.opens_header(&self.heads, &self.free_closers, index)
                    })
            });
        let top = self.top();
        let mut role = Role::Code;
        let mut top_level = false;
        if top.role.is_member_level()
            && kind == self.body
            && self.types.is_empty()
            && let Some(skeleton) = top.skeleton
            && (top.role == Role::Root || index <= skeleton.last())
        {
            // The class's counted skeleton decides each group up to its
            // last; the module's class's every group of the module's level.
            if let Some(found) = skeleton.role_at(index) {
                role = found;
                top_level = top.role == Role::Root;
            }
        } else if top.role.is_member_level() && kind == self.body && self.types.is_empty() {
            match top.class {
                Some(Pending {
                    state: ClassState::Head,
                    top_level: top_level_class,
                    reader: Some(reader),
                }) if self.readers[reader].opens_header(&self.heads, &self.free_closers, index) => {
                    role = Role::Header;
                    top_level = top_level_class;
                }
                Some(Pending {
                    state: ClassState::AwaitInstanceSide,
                    top_level: top_level_class,
                    ..
                }) => {
                    role = Role::Side(SidePlace::Instance);
                    top_level = top_level_class;
                }
                Some(Pending {
                    state: ClassState::AwaitClassSide { colon: true },
                    top_level: top_level_class,
                    ..
                }) => {
                    role = Role::Side(SidePlace::Class);
                    top_level = top_level_class;
                }
                // A class pending in its head opens no body: the group is its
                // superclass clause's, `class B = p = (S) foo ( ) ( )`.
                None if matches!(top.role, Role::Side(_))
                    && !top.lazy
                    && self.body_opener(index) =>
                {
                    role = Role::Body;
                }
                _ => {}
            }
        }
        if role != Role::Code && role != Role::Body {
            // The class is carried by its header's or side's entry now, and
            // the object literals of its clause are read.
            self.top_mut().class = None;
            self.top_mut().object_pending = false;
        }
        self.emit(index);
        let out_index = self.out.len() - 1;
        self.push(group, role, top_level, out_index, index);
        if code_header {
            let header = self.stack.len() - 1;
            if let Some(class) = &mut self.stack[header - 1].code_class {
                class.phase = CodeClassPhase::InHeader {
                    index: header,
                    opener: out_index,
                };
            }
        }
    }

    /// Whether the body bracket at `index`, directly in a side, opens a
    /// method's body: right after the head of the member that started
    /// last, never inside it -- a where clause's `{` -- and with no head
    /// read, after a method's `=` in Newspeak3, after a pattern's last
    /// token in NewspeakNext.
    fn body_opener(&self, index: usize) -> bool {
        if let Some(until) = self.top().head_until
            && index <= until + 1
        {
            return index == until + 1;
        }
        let Some(kind) = self.previous_kind() else {
            return false;
        };
        match self.dialect() {
            Dialect::Newspeak3 => kind == TokenKind::Equals,
            // The word `method` with no pattern after it begins no head.
            Dialect::NewspeakNext => {
                (crate::parser::is_name(kind)
                    && !self
                        .out
                        .last()
                        .is_some_and(|token| token.span.text(self.heads.source) == "method"))
                    || matches!(kind, TokenKind::GreaterThan | TokenKind::RightBracket)
            }
        }
    }

    fn push(&mut self, group: Group, role: Role, top_level: bool, out_index: usize, opener: usize) {
        self.steps += 1;
        let index = self.stack.len();
        self.open_of[group.slot()].push(index);
        if role == Role::Side(SidePlace::Instance) {
            self.instance_sides.push(index);
        }
        let parent = self.top();
        // A header's group of the body bracket may be the instance side a
        // header that lost its closer holds.
        let holds = matches!(role, Role::Side(_))
            || (role == Role::Code
                && parent.role == Role::Header
                && Group::opened_by(self.body) == Some(group));
        // Every literal's own group holds, a literal nested in another
        // one's included.
        let object_group = parent.object_pending
            && role == Role::Code
            && group == Group::Brace
            && self.dialect() == Dialect::NewspeakNext;
        let in_object = parent.in_object || object_group;
        // An object literal's own group holds its members: a certain head
        // in a group inside it lifts to it, not past it.
        let holds = holds || object_group;
        if holds {
            self.holders.push(index);
        }
        let evidence_head = match self.pending_evidence {
            Some((body_opener, head)) if body_opener == opener => Some(head),
            _ => None,
        };
        if self
            .pending_evidence
            .is_some_and(|(body_opener, _)| body_opener <= opener)
        {
            self.pending_evidence = None;
        }
        let in_type = !self.types.is_empty();
        let kind = match role {
            Role::Header => Some(PlacedKind::Header),
            Role::Side(SidePlace::Instance) => Some(PlacedKind::InstanceSide),
            Role::Side(SidePlace::Class) => Some(PlacedKind::ClassSide),
            Role::Body => Some(PlacedKind::Body),
            Role::Root | Role::Code => None,
        };
        let placed = kind.map(|kind| self.place(kind, out_index));
        // A header or a side of the class read last at a side's level.
        if let (Some(placement), Some(record)) = (placed, self.top().class_record)
            && matches!(role, Role::Header | Role::Side(_))
        {
            let record = &mut self.classes[record];
            let slot = match role {
                Role::Header => &mut record.header,
                Role::Side(SidePlace::Instance) => &mut record.side,
                _ => &mut record.class_side,
            };
            slot.get_or_insert(placement);
        }
        let mut entry = Entry::new(Some(group), role, top_level, out_index, in_type);
        entry.placed = placed;
        entry.opener = Some(opener);
        entry.in_object = in_object;
        entry.object_group = object_group;
        entry.evidence_head = evidence_head;
        self.stack.push(entry);
    }

    /// Pops the top entry, ending its placement and its last member's at
    /// `end`, and moves the skeleton of its class on.
    fn pop(&mut self, end: End) -> Entry {
        self.steps += 1;
        let entry = self.stack.pop().expect("an open group");
        for placement in [entry.placed, entry.member].into_iter().flatten() {
            self.placements[placement].end = Some(end);
        }
        if let Some(group) = entry.group {
            self.open_of[group.slot()].pop();
        }
        if entry.role == Role::Side(SidePlace::Instance) {
            self.instance_sides.pop();
        }
        let index = self.stack.len();
        if self.holders.last() == Some(&index) {
            self.holders.pop();
        }
        if self.counted.last() == Some(&index) {
            self.counted.pop();
        }
        // A group closed otherwise than by the closer the text pairs its
        // opener with -- a synthetic closer, a closer of a deeper or
        // shallower group, an opener the pass set or kept from a dropped
        // closer's partner -- pairs the brackets after it otherwise than
        // every skeleton counted before it did: each class nested in a
        // side and still open reads the rest of its head and sides by the
        // pending state. The module's class keeps its skeleton: its groups
        // are the module level's, which rule 3's closer of its instance
        // side (`root_side_closer`) and the parser's reading of each class's
        // groups (`Parser::class_side_ahead`) hold to the text's pairs. Each
        // skeleton is forgotten once, so that the forgetting costs a step a
        // counted class.
        // A group opened in a type a head's `>` ends closes by that `>` at
        // the latest, whatever closer the text gives it: the pairs outside
        // the type hold (`FreeClosers::count`).
        if entry.group.is_some() && !(entry.in_type && self.in_head_type(entry.opener)) {
            let paired = matches!(end, End::Out(_))
                && entry.opener.is_some_and(|opener| {
                    self.free_closers.partner(opener) == Some(self.reading_at)
                });
            if !paired {
                for holder in self.counted.drain(..) {
                    self.steps += 1;
                    self.stack[holder].skeleton = None;
                    #[cfg(test)]
                    if let Some(place) = self.stack[holder].counted_class {
                        self.counted_classes[place].1 = false;
                    }
                }
            }
        }
        // A group of a head the reader reads: the closer the pass read, or
        // a synthetic one before the token being read.
        if entry.role == Role::Code
            && let Some(opener) = entry.opener
            && let Some(reader) = self.head_reader()
        {
            let after = match end {
                End::Out(_) => self.reading_at + 1,
                End::Synthetic(_) => self.reading_at,
            };
            self.readers[reader].group(&self.heads, &self.free_closers, opener, after);
        }
        // A class's header read inside a group: its own closer, right
        // before what may be its instance side's opener.
        let header = CodeClassPhase::InHeader {
            index,
            opener: entry.out_index,
        };
        let top = self.top_mut();
        if let Some(class) = top.code_class
            && class.phase == header
        {
            top.code_class = match end {
                End::Out(closer) => Some(CodeClass {
                    phase: CodeClassPhase::AwaitSide {
                        opener: entry.out_index,
                        closer,
                    },
                    ..class
                }),
                End::Synthetic(_) => None,
            };
        }
        // A type whose group closed is over.
        while self
            .types
            .last()
            .is_some_and(|open| open.height > self.stack.len())
        {
            self.types.pop();
        }
        let state = match entry.role {
            Role::Header => Some(ClassState::AwaitInstanceSide),
            Role::Side(SidePlace::Instance) => Some(ClassState::AwaitClassSide { colon: false }),
            _ => None,
        };
        if matches!(entry.role, Role::Header | Role::Side(_)) {
            self.top_mut().class = state.map(|state| Pending {
                state,
                top_level: entry.top_level,
                reader: None,
            });
        }
        entry
    }

    /// A closer (rule 1). It closes the innermost group of its kind, the
    /// code groups above it popped without a closer, for the parser to
    /// repair -- unless that group is a header, a side or a body, the text
    /// after the closer closes every group open here (`surplus`) and the
    /// closer would end the group too early: a deeper group's, which would
    /// leave the groups above it unclosed, or its own where it cannot end
    /// yet or what follows cannot follow it (rule 3 for a header and a
    /// side). Then it is the surplus one and dropped. A closer of no open
    /// group is dropped at a side's, a header's or the module's level, and
    /// left to the parser inside a member.
    fn close(&mut self, index: usize) {
        let kind = self.kind(index);
        let group = Group::closed_by(kind).expect("a closer");
        let barrier = self.barrier();
        let below = self.open_of[group.slot()].last().copied();
        let target = below.filter(|target| group == Group::Interpolation || *target > barrier);
        // A closer of a group around an interpolation the text never ends
        // -- its string's end lost, so that the lexer read on inside it --
        // ends the interpolation first.
        if target.is_none()
            && group != Group::Interpolation
            && below.is_some()
            && barrier > 0
            && self.free_closers.partner(barrier).is_none()
        {
            while self.open_of[Group::Interpolation.slot()].last() == Some(&barrier) {
                self.steps += 1;
                self.close_top(Before::EnclosingCloser);
            }
            self.close(index);
            return;
        }
        let Some(target) = target else {
            if group == Group::Interpolation || matches!(self.top().role, Role::Body | Role::Code) {
                // An interpolation's piece stands only after the lexer's
                // own refusal, which pairs them; a closer inside a member
                // is the parser's to skip.
                self.emit(index);
            } else {
                self.drop_closer(index, "it closes no open group");
                // The module's class awaiting its header: the header lost
                // its opener, and the group after it is the instance side
                // -- unless two groups follow, its header and its side.
                let body_closer = self.body_closer;
                let next_opener =
                    |pass: &Self, position: usize| pass.free_closers.next_opener(position);
                let mut next = next_opener(self, index + 1);
                // Type parameters and arguments in the head, `A[K]`, are
                // neither of the two groups, nor is a NewspeakNext clause's
                // receiver or argument in parentheses, `extends (e) Base`,
                // which the class's head reads as the clause's, never as a
                // body.
                while (self.kind(next) == TokenKind::LeftBracket
                    || (self.dialect() == Dialect::NewspeakNext
                        && self.kind(next) == TokenKind::LeftParenthesis))
                    && let Some(closer) = self.free_closers.partner(next)
                {
                    self.steps += 1;
                    next = next_opener(self, closer + 1);
                }
                let two_groups = self.kind(next) == self.body
                    && self
                        .free_closers
                        .partner(next)
                        .is_some_and(|closer| self.kind(closer + 1) == self.body);
                if kind == body_closer
                    && !two_groups
                    && let Some(pending) = &mut self.top_mut().class
                    && pending.top_level
                    && pending.state == ClassState::Head
                {
                    pending.state = ClassState::AwaitInstanceSide;
                }
            }
            return;
        };
        if let Some(free) = self.root_side_closer
            && index < free
            && kind == self.body_closer
            && self.stack[target].role == Role::Side(SidePlace::Instance)
            && self.stack[target].top_level
        {
            // The module's class's instance side ends at the closer before
            // its class side.
            let rule = self.rule_of(&self.stack[target]);
            self.drop_closer_under(index, "the instance side cannot end here", rule);
            return;
        }
        if self.surplus_opener(target, index) {
            // The closer closes the group below the one whose opener was
            // surplus.
            self.close(index);
            return;
        }
        let skeleton = matches!(
            self.stack[target].role,
            Role::Header | Role::Side(_) | Role::Body
        );
        // The module's class's header ends at its closer where its
        // instance side lost its opener.
        let root_header = self.root_side_closer.is_some()
            && self.stack[target].role == Role::Header
            && self.stack[target].top_level;
        if skeleton && !root_header && self.surplus(index) {
            let top = self.stack.len() - 1;
            let early = target != top || !self.may_end(target, index + 1);
            if early {
                // Named for the skeleton group it would end too early.
                let what = self.group_noun(&self.stack[target]);
                let rule = self.rule_of(&self.stack[target]);
                self.drop_closer_under(index, &format!("{what} cannot end here"), rule);
                return;
            }
        }
        let end = End::Out(self.out.len());
        while self.stack.len() - 1 > target {
            let entry = self.pop(end);
            self.record_class(&entry);
        }
        let entry = self.pop(end);
        self.emit(index);
        let closer = self.out.len() - 1;
        let height = self.stack.len();
        let parent_opener = self.top().out_index;
        self.after_close(&entry, end, index + 1);
        self.run_redirect();
        // A `(` group holding statements is a body: no statement goes on
        // after its closer in the group it stood in, unless a lift left it.
        if self.dialect() == Dialect::Newspeak3
            && entry.group == Some(Group::Parenthesis)
            && entry.summary.statements()
            && self.stack.len() == height
            && self.top().out_index == parent_opener
        {
            self.top_mut().summary.head_floor = Some(closer);
        }
    }

    /// The surplus opener: where the text leaves a group open (`missing`),
    /// a group of the body bracket the closer at `index` would close that
    /// no expression and no body can be -- one right after the `.` that
    /// ends a return statement, which nothing follows; at a member level, any that
    /// begins no body, no class's skeleton and no lazy slot's value; in
    /// Newspeak3's code, a `(` group holding statements or a return, not
    /// after an `=` a head's body may follow; in NewspeakNext's, a `{`
    /// after a literal -- inside a group of the same bracket is no group:
    /// its opener is the surplus one, deleted, and the closer at `index`
    /// closes the group below.
    fn surplus_opener(&mut self, target: usize, index: usize) -> bool {
        let top = self.stack.len() - 1;
        let body = Group::opened_by(self.body);
        // No group begins with a binary operator: no expression, slot
        // section, member or literal's content does.
        let starts_with_operator = self
            .out
            .get(self.stack[top].out_index + 1)
            .is_some_and(|first| first.kind == TokenKind::BinarySelector);
        if target != top
            || top == 0
            || self.stack[top].group != body
            || self.stack[top].role != Role::Code
            || self.stack[top].in_type
            || (self.stack[top].in_object && !starts_with_operator)
        {
            return false;
        }
        let entry = &self.stack[top];
        let parent = &self.stack[top - 1];
        let before = entry
            .out_index
            .checked_sub(1)
            .map(|before| self.out[before]);
        // Nothing follows a return statement in its group.
        let after_return =
            entry.out_index > 0 && parent.summary.return_ended == Some(entry.out_index - 1);
        let impossible = after_return
            || starts_with_operator
            || match self.dialect() {
                Dialect::Newspeak3 => {
                    // After an `=`, or a return type's `>` touching it, the
                    // group may be a head's body.
                    let after_equals = before.is_some_and(|before| {
                        let text = before.span.text(self.heads.source);
                        before.kind == TokenKind::Equals
                            || (before.kind == TokenKind::BinarySelector
                                && text.starts_with('>')
                                && text.ends_with('='))
                    });
                    if parent.role.is_member_level() {
                        parent.class.is_none() && !parent.lazy && !after_equals
                    } else {
                        // No `(` follows an operand in code: Newspeak3
                        // juxtaposes nothing.
                        let after_operand = parent.code_class.is_none()
                            && before.is_some_and(|before| evidence::ends_operand(before.kind));
                        after_operand
                            || parent
                                .code_class
                                .is_none_or(|class| class.phase == CodeClassPhase::Head)
                                && entry.summary.statements()
                                && !after_equals
                    }
                }
                // A closure holds anything; but no `{` follows an operand
                // in code -- but a class's and a method's head's and the
                // words before an object literal's or a factory's --, and
                // at a member level one begins a body, a class's skeleton
                // or a lazy slot's value only.
                Dialect::NewspeakNext => {
                    if parent.role.is_member_level() {
                        // A where clause's group stands in a member's head.
                        let in_head = entry
                            .opener
                            .zip(parent.head_until)
                            .is_some_and(|(opener, until)| opener <= until);
                        parent.class.is_none() && !parent.lazy && !in_head
                    } else {
                        parent.code_class.is_none()
                            && entry.evidence_head.is_none()
                            && before.is_some_and(|before| {
                                let text = before.span.text(self.heads.source);
                                evidence::ends_operand(before.kind)
                                    && !matches!(
                                        text,
                                        "return" | "object" | "extends" | "with" | "method"
                                    )
                            })
                    }
                }
            };
        // The closer must close the group below in its stead.
        if !impossible || parent.group != body || self.missing(index) == 0 {
            return false;
        }
        let entry = self.pop(End::Out(self.out.len()));
        self.record_class(&entry);
        let opener = self.out[entry.out_index];
        let spelling = opener.span.text(self.heads.source).to_string();
        self.removed.push(entry.out_index);
        self.diagnostics.push((
            entry.out_index,
            None,
            Diagnostic::refusal(
                opener.span,
                format!("unexpected `{spelling}`: no expression and no body begins here"),
                self.rule_of(&entry),
            ),
        ));
        true
    }

    /// The module's class's instance side that lost its opener: where the
    /// module's level ends with the side's own closer before the class
    /// side (`root_side_closer`), the first token after the header that
    /// opens no side begins the side.
    fn implicit_root_side(&mut self, index: usize, kind: TokenKind) {
        let Some(free) = self.root_side_closer else {
            return;
        };
        let top = self.top();
        if index > free
            || top.role != Role::Root
            || kind == self.body
            || kind == TokenKind::Colon
            || (is_bracket_closer(kind) && index != free)
            || !matches!(
                top.class,
                Some(Pending {
                    state: ClassState::AwaitInstanceSide,
                    top_level: true,
                    ..
                })
            )
        {
            return;
        }
        self.top_mut().class = None;
        let token = self.token(index);
        let rule = self.dialect().bracket_rule("syntax.instance-side");
        let out_index = self.out.len();
        let recorded = self.insertions.len();
        self.insertions.push(Insertion {
            index: out_index,
            kind: self.body,
        });
        self.diagnostics.push((
            out_index,
            Some(recorded),
            Diagnostic::refusal(
                token.span,
                format!(
                    "expected `{}` to open the instance side",
                    if self.body == TokenKind::LeftParenthesis {
                        "("
                    } else {
                        "{"
                    }
                ),
                rule,
            ),
        ));
        let group = Group::opened_by(self.body).expect("the body bracket");
        self.push(
            group,
            Role::Side(SidePlace::Instance),
            true,
            out_index,
            index,
        );
        if let Some(placed) = self.top().placed {
            self.placements[placed].synthetic_start = Some(recorded);
        }
    }

    /// NewspeakNext's body opener after a whole type in a member's head,
    /// `<{:A | B} {`, which no type goes on with: the type lost its closing
    /// `>`, and a synthetic one ends it before the body.
    fn type_lost_its_angle(&mut self, index: usize, kind: TokenKind) {
        if self.dialect() != Dialect::NewspeakNext
            || kind != self.body
            || !self.top().role.is_member_level()
            || self.types.len() != 1
            || self.types[0].height != self.stack.len()
            || !self.previous_kind().is_some_and(evidence::ends_operand)
        {
            return;
        }
        self.types.clear();
        let token = self.token(index);
        let out_index = self.out.len();
        let recorded = self.insertions.len();
        self.insertions.push(Insertion {
            index: out_index,
            kind: TokenKind::GreaterThan,
        });
        self.diagnostics.push((
            out_index,
            Some(recorded),
            Diagnostic::refusal(
                token.span,
                "expected `>` to close the type before the method's body".to_string(),
                "syntax.next.type",
            ),
        ));
    }

    /// The body of the method whose head ended right before `index` and
    /// whose opener the text lost: a synthetic opener begins it.
    fn missing_body_opener(&mut self, index: usize) {
        let top = self.top();
        if !matches!(top.role, Role::Side(_)) || top.body_missing_at != Some(index) {
            return;
        }
        self.top_mut().body_missing_at = None;
        let token = self.token(index);
        let out_index = self.out.len();
        let recorded = self.insertions.len();
        self.insertions.push(Insertion {
            index: out_index,
            kind: self.body,
        });
        let spelling = if self.body == TokenKind::LeftParenthesis {
            "("
        } else {
            "{"
        };
        self.diagnostics.push((
            out_index,
            Some(recorded),
            Diagnostic::refusal(
                token.span,
                format!("expected `{spelling}` to begin the method's body"),
                self.dialect().bracket_rule("syntax.method"),
            ),
        ));
        let group = Group::opened_by(self.body).expect("the body bracket");
        self.push(group, Role::Body, false, out_index, index);
        if let Some(placed) = self.top().placed {
            self.placements[placed].synthetic_start = Some(recorded);
        }
    }

    /// Records a `(` group popped without a closer, for the tests.
    #[cfg_attr(
        not(test),
        expect(unused_variables, reason = "only the tests read the classes")
    )]
    fn record_class(&mut self, entry: &Entry) {
        #[cfg(test)]
        if entry.group == Some(Group::Parenthesis)
            && let Some(opener) = entry.opener
        {
            self.group_classes.push((opener, entry.summary.certain()));
        }
    }

    /// Whether the group at stack index `target`, the top, may end before
    /// the token at `index`: whether its content is complete, and whether
    /// what follows may follow it. The closers right after it are read
    /// past, each judged where it stands: of two closers the later one is
    /// the surplus.
    fn may_end(&mut self, target: usize, index: usize) -> bool {
        self.steps += 1;
        if !self.complete(target) {
            return false;
        }
        // No side ends inside the head of its member read last, which
        // reads past the closers between its tokens.
        if matches!(self.stack[target].role, Role::Side(_))
            && self.stack[target]
                .head_until
                .is_some_and(|until| index < until)
        {
            return false;
        }
        // A class side right after it is the class's whose instance side
        // closed last at this level, not the side's own class's.
        if matches!(self.stack[target].role, Role::Side(_))
            && matches!(
                self.stack[target].class,
                Some(Pending {
                    state: ClassState::AwaitClassSide { colon: false },
                    ..
                })
            )
            && self.kind(index) == TokenKind::Colon
            && self.kind(self.free_closers.next_non_closer(index + 1)) == self.body
        {
            return false;
        }
        if self.follows_end(target, index) {
            return true;
        }
        if is_bracket_closer(self.kind(index)) {
            let after = self.free_closers.next_non_closer(index);
            return self.follows_end(target, after);
        }
        false
    }

    /// Whether the group at stack index `target`, the top, may end where
    /// the pass stands: a side ends after no access modifier and holds no
    /// class's head without its header
    /// and its instance side, and no body ends after a `^`, an operator, a
    /// keyword or an assignment that lack what follows.
    fn complete(&self, target: usize) -> bool {
        let entry = &self.stack[target];
        if matches!(entry.role, Role::Side(_)) {
            // An access modifier stands before a member, and a class whose
            // head was read lacks its header or its instance side.
            // A lazy slot's `lazy` likewise stands before its name.
            if self.out.len() > entry.out_index + 1 {
                let last = self.out[self.out.len() - 1];
                if matches!(
                    last.kind,
                    TokenKind::Public | TokenKind::Protected | TokenKind::Private
                ) || (last.kind == TokenKind::Identifier
                    && last.span.text(self.heads.source) == "lazy"
                    && (entry
                        .member
                        .is_some_and(|member| self.placements[member].start == self.out.len() - 1)
                        || matches!(
                            self.out[self.out.len() - 2].kind,
                            TokenKind::Public | TokenKind::Protected | TokenKind::Private
                        )))
                {
                    return false;
                }
            }
            return !matches!(
                entry.class,
                Some(Pending {
                    state: ClassState::Head | ClassState::AwaitInstanceSide,
                    ..
                })
            );
        }
        // A header's slot section, or a type in it, still open.
        if entry.role == Role::Header {
            return entry.summary.section != evidence::Section::Open
                && !self.types.last().is_some_and(|open| open.height > target);
        }
        if entry.role != Role::Body {
            return true;
        }
        if self.out.len() - 1 == entry.out_index {
            return true;
        }
        // NewspeakNext's `return` at a statement's start lacks its
        // expression as `^` does (`r[syntax.next.return]`); after an
        // operand it is a unary message, `e return`, which ends one.
        if self.dialect() == Dialect::NewspeakNext
            && self.out.last().is_some_and(|token| {
                token.kind == TokenKind::Identifier
                    && token.span.text(self.heads.source) == "return"
            })
        {
            let before = self.out.len() - 2;
            let at_statement_start = before == entry.out_index
                || matches!(
                    self.out[before].kind,
                    TokenKind::Dot | TokenKind::Bar | TokenKind::DoubleBar | TokenKind::LeftBrace
                );
            if at_statement_start {
                return false;
            }
        }
        !matches!(
            self.previous_kind(),
            Some(
                TokenKind::Caret
                    | TokenKind::Keyword
                    | TokenKind::BinarySelector
                    | TokenKind::Colon
                    | TokenKind::ColonColonEquals
                    | TokenKind::SetterKeyword
                    | TokenKind::Equals
                    | TokenKind::LessThan
                    | TokenKind::EventualSendOperator,
            )
        )
    }

    /// Rule 3 and its kin: whether the token at `index` may follow the end
    /// of the group at stack index `target`. After a header only the
    /// instance side's opener; after a side, a `:` and the class side's
    /// opener (after an instance side), the end of the input, and for a
    /// nested class the enclosing side's closer or a member's head; after
    /// a method's body, a member's head, the side's closer, a class side
    /// or the end of the input.
    fn follows_end(&mut self, target: usize, index: usize) -> bool {
        let kind = self.kind(index);
        let colon_and_body = kind == TokenKind::Colon
            && self.kind(self.free_closers.next_non_closer(index + 1)) == self.body;
        let entry = &self.stack[target];
        match entry.role {
            Role::Header => kind == self.body,
            Role::Side(place) => {
                let top_level = entry.top_level;
                if kind == TokenKind::EndOfInput || (place == SidePlace::Instance && colon_and_body)
                {
                    return true;
                }
                !top_level
                    && (kind == self.body_closer
                        || self
                            .heads
                            .member_head_at(index, &self.free_closers, &mut self.steps))
            }
            Role::Body => {
                kind == TokenKind::EndOfInput
                    || kind == self.body_closer
                    || colon_and_body
                    || self
                        .heads
                        .member_head_at(index, &self.free_closers, &mut self.steps)
            }
            Role::Code | Role::Root => {
                unreachable!("only a header, a side or a body is asked what may follow it")
            }
        }
    }

    /// Rule 3's class side: a `:` and an opener -- the closers between
    /// them read past, the surplus ones -- the `:` neither among a block
    /// type's parameters nor right after an opener but a side's, begin the
    /// class side of the innermost class whose instance side is open,
    /// closing that side and the groups above it where the text never
    /// closes them.
    fn colon(&mut self, index: usize) {
        if self.kind(self.free_closers.next_non_closer(index + 1)) != self.body {
            return;
        }
        let top = self.top();
        if top.role.is_member_level()
            && matches!(
                top.class,
                Some(Pending {
                    state: ClassState::AwaitClassSide { colon: false },
                    ..
                })
            )
        {
            if let Some(pending) = &mut self.top_mut().class {
                pending.state = ClassState::AwaitClassSide { colon: true };
            }
            return;
        }
        // A block's parameters, `[:x` and `{:x`, follow its opener; a
        // side's opener begins no parameters.
        let after_opener = self
            .previous_kind()
            .is_some_and(|kind| Group::opened_by(kind).is_some());
        if (after_opener && !matches!(top.role, Role::Side(_))) || top.parameters {
            return;
        }
        let Some(&side) = self.instance_sides.last() else {
            return;
        };
        if side < self.barrier() {
            return;
        }
        let closing = self.stack.len() - side;
        if self.missing(index) < closing {
            return;
        }
        while self.stack.len() > side {
            self.close_top(Before::ClassSide);
        }
        self.complete_redirect();
        if let Some(pending) = &mut self.top_mut().class {
            pending.state = ClassState::AwaitClassSide { colon: true };
        }
    }

    /// Closes the top group with a synthetic closer before the token being
    /// read. Inside a lift, the closer goes before the head the lift moves the
    /// group's end to (rule 2), and a group closed there whose own head was
    /// evidence moves the closers below it before that head.
    fn close_top(&mut self, before: Before) {
        if self
            .redirect
            .as_ref()
            .is_some_and(|redirect| self.stack.len() - 1 <= redirect.holder)
        {
            self.complete_redirect();
        }
        let redirected = self.redirect.as_ref().map(|redirect| redirect.before);
        let noun = self.group_noun(self.top());
        let rule = self.rule_of(self.top());
        let recorded = self.insertions.len();
        let end = End::Synthetic(recorded);
        let entry = self.pop(end);
        let group = entry.group.expect("the bottom is never closed");
        let index = redirected.unwrap_or(self.out.len());
        self.insertions.push(Insertion {
            index,
            kind: group.closer(),
        });
        let place = match (redirected, before) {
            (Some(_), _) | (None, Before::NextMember) => "the next member",
            (None, Before::ClassSide) => "the class side",
            (None, Before::EndOfText) => "the end of the text",
            (None, Before::TypeEnd) => "the type's `>`",
            (None, Before::EnclosingCloser) => "the closer of a group around it",
        };
        let message = format!(
            "expected `{}` to close {noun} before {place}",
            group.closer_spelling()
        );
        let span = if index < self.out.len() {
            self.out[index].span
        } else {
            self.current_span()
        };
        self.diagnostics.push((
            index,
            Some(recorded),
            Diagnostic::refusal(span, message, rule),
        ));
        self.after_close(&entry, end, self.position);
    }

    /// Drops the closer at `index`, under the innermost open group's rule.
    fn drop_closer(&mut self, index: usize, reason: &str) {
        let rule = self.rule_of(self.top());
        self.drop_closer_under(index, reason, rule);
    }

    /// Drops the closer at `index`, under `rule`.
    fn drop_closer_under(&mut self, index: usize, reason: &str, rule: &'static str) {
        let token = self.token(index);
        let spelling = token.span.text(self.heads.source);
        let message = format!("unexpected `{spelling}`: {reason}");
        self.diagnostics.push((
            self.out.len(),
            None,
            Diagnostic::refusal(token.span, message, rule),
        ));
    }

    /// The span of the token being read, the end of the input's past the
    /// last.
    fn current_span(&self) -> Span {
        self.heads
            .tokens
            .get(self.position)
            .map_or(self.end_span, |token| token.span)
    }

    fn emit(&mut self, index: usize) {
        let token = self.token(index);
        self.out.push(token);
        self.last_written = Some(index);
    }

    /// Rule 4: the end of the input closes every open group, innermost
    /// first.
    fn end(&mut self) {
        while self.stack.len() > 1 {
            self.close_top(Before::EndOfText);
        }
        self.complete_redirect();
        // A pass started in a side: its last member reaches to the end.
        if let Some(member) = self.top().member {
            self.placements[member].end = Some(End::Out(self.out.len()));
        }
    }

    /// The output with the synthetic closers merged in, each zero-width at
    /// the end of the token before it, and the diagnostics in the order of
    /// the tokens they stand at.
    fn finish(mut self, end_token: Token) -> Repaired {
        self.out.push(end_token);
        // Each insertion's place among the merged tokens: its index in the
        // output plus the insertions before it.
        let mut order: Vec<usize> = (0..self.insertions.len()).collect();
        order.sort_by_key(|recorded| self.insertions[*recorded].index);
        let mut merged_insertion = vec![0; self.insertions.len()];
        // The removed openers before each output index.
        let mut removed_before = Vec::with_capacity(self.out.len() + 1);
        let mut removed = 0;
        let mut is_removed = vec![false; self.out.len()];
        for index in &self.removed {
            is_removed[*index] = true;
        }
        for flag in &is_removed {
            removed_before.push(removed);
            removed += usize::from(*flag);
        }
        removed_before.push(removed);
        for (rank, recorded) in order.iter().enumerate() {
            let index = self.insertions[*recorded].index;
            merged_insertion[*recorded] = index + rank - removed_before[index.min(self.out.len())];
        }
        // Each output token's place: its index plus the insertions at or
        // before it, less the removed openers before it; a removed one's
        // is the next kept token's.
        let mut merged_out = Vec::with_capacity(self.out.len());
        let mut before = 0;
        for (index, removed) in removed_before.iter().enumerate().take(self.out.len()) {
            while before < order.len() && self.insertions[order[before]].index <= index {
                before += 1;
            }
            merged_out.push(index + before - removed);
        }
        let translate = |end: End| match end {
            End::Out(index) => {
                // An end is recorded at most at the output's length then,
                // which the end-of-input token pushed above now stands at.
                debug_assert!(index < merged_out.len(), "a placement ends past the output");
                merged_out[index]
            }
            End::Synthetic(recorded) => merged_insertion[recorded],
        };
        let mut placed: Vec<Placed> = self
            .placements
            .iter()
            .map(|placement| Placed {
                kind: placement.kind,
                start: placement
                    .synthetic_start
                    .map_or(merged_out[placement.start], |recorded| {
                        merged_insertion[recorded]
                    }),
                end: translate(placement.end.unwrap_or(End::Out(self.out.len() - 1))),
            })
            .collect();
        let classes = self
            .classes
            .iter()
            .map(|record| {
                let start = |placement: Option<usize>| {
                    placement.map(|placement| {
                        let placement = &self.placements[placement];
                        placement
                            .synthetic_start
                            .map_or(merged_out[placement.start], |recorded| {
                                merged_insertion[recorded]
                            })
                    })
                };
                PlacedClass {
                    class: merged_out[record.class],
                    header: start(record.header),
                    side: start(record.side).map(|opener| {
                        let side = &self.placements[record.side.expect("a side placed")];
                        (
                            opener,
                            translate(side.end.unwrap_or(End::Out(self.out.len() - 1))),
                        )
                    }),
                    class_side: start(record.class_side),
                }
            })
            .collect();
        placed.sort_by_key(|placement| placement.start);
        self.insertions.sort_by_key(|insertion| insertion.index);
        let mut tokens = Vec::with_capacity(self.out.len() + self.insertions.len());
        let mut insertions = self.insertions.iter().peekable();
        for (index, token) in self.out.iter().enumerate() {
            while let Some(insertion) = insertions.next_if(|insertion| insertion.index == index) {
                let end = tokens.last().map_or(0, |before: &Token| before.span.end);
                tokens.push(Token {
                    kind: insertion.kind,
                    span: Span::new(end, end),
                });
            }
            if !is_removed[index] {
                tokens.push(*token);
            }
        }
        self.diagnostics.sort_by_key(|(index, _, _)| *index);
        let synthetic_of = self
            .diagnostics
            .iter()
            .map(|(_, recorded, _)| recorded.map(|recorded| merged_insertion[recorded]))
            .collect();
        #[cfg(test)]
        let evidence = self
            .evidence
            .iter()
            .map(|head| {
                debug_assert!(*head < merged_out.len(), "evidence past the output");
                merged_out[*head]
            })
            .collect();
        Repaired {
            tokens,
            diagnostics: self
                .diagnostics
                .into_iter()
                .map(|(_, _, diagnostic)| diagnostic)
                .collect(),
            synthetic_of,
            placed,
            classes,
            #[cfg(any(test, feature = "test-support"))]
            steps: self.steps,
            #[cfg(test)]
            evidence,
            #[cfg(test)]
            group_classes: self.group_classes,
            #[cfg(test)]
            counted_classes: self.counted_classes,
        }
    }

    /// What a group is called in a diagnostic.
    fn group_noun(&self, entry: &Entry) -> &'static str {
        if self.reads_as_body(entry) {
            return role_noun(Role::Body);
        }
        let (block, tuple) = match self.dialect() {
            Dialect::Newspeak3 => (Group::Bracket, Group::Brace),
            Dialect::NewspeakNext => (Group::Brace, Group::Bracket),
        };
        match (entry.role, entry.group) {
            (Role::Code, Some(Group::Interpolation)) => "the interpolation",
            (Role::Code, Some(Group::Parenthesis)) if entry.in_type => "the type in parentheses",
            (Role::Code, Some(Group::Parenthesis) | None) => "the parenthesis",
            (Role::Code, Some(group)) if entry.in_type && group == block => "the block type",
            (Role::Code, Some(_)) if entry.in_type => "the tuple type",
            (Role::Code, Some(group)) if group == block => match self.dialect() {
                Dialect::Newspeak3 => "the block",
                Dialect::NewspeakNext => "the closure",
            },
            (Role::Code, Some(group)) if group == tuple => "the tuple",
            (role, _) => role_noun(role),
        }
    }

    /// Whether a Newspeak3 code group is a method's body its diagnostics
    /// name as one: a `(` right after an `=` whose content no
    /// parenthesized expression holds (rule 2's certain content), as the
    /// open methods of a run are before the pass lifts each.
    fn reads_as_body(&self, entry: &Entry) -> bool {
        self.dialect() == Dialect::Newspeak3
            && entry.role == Role::Code
            && entry.group == Some(Group::Parenthesis)
            && !entry.in_type
            && entry.summary.certain()
            && entry.out_index > 0
            && self.out[entry.out_index - 1].kind == TokenKind::Equals
    }

    /// The production rule of the group an entry is.
    fn rule_of(&self, entry: &Entry) -> &'static str {
        let dialect = self.dialect();
        if self.reads_as_body(entry) {
            return dialect.bracket_rule("syntax.method");
        }
        match entry.role {
            Role::Root => "syntax.compilation-unit",
            Role::Side(SidePlace::Instance) => dialect.bracket_rule("syntax.instance-side"),
            Role::Side(SidePlace::Class) => dialect.bracket_rule("syntax.class-side"),
            Role::Header => dialect.bracket_rule("syntax.class-header"),
            Role::Body => dialect.bracket_rule("syntax.method"),
            Role::Code => match entry.group {
                Some(Group::Parenthesis) if entry.in_type => {
                    dialect.rule_of("syntax.type", "syntax.next.type")
                }
                Some(Group::Parenthesis) | None => "syntax.primary",
                Some(Group::Interpolation) => "syntax.next.interpolation",
                Some(_) if entry.in_type => dialect.rule_of("syntax.type", "syntax.next.type"),
                Some(Group::Bracket) => match dialect {
                    Dialect::Newspeak3 => "syntax.block",
                    Dialect::NewspeakNext => "syntax.next.tuple",
                },
                Some(Group::Brace) => match dialect {
                    Dialect::Newspeak3 => "syntax.tuple",
                    Dialect::NewspeakNext => "syntax.next.block",
                },
            },
        }
    }
}

/// What a class's group, a method's body or the module is called in a
/// diagnostic.
fn role_noun(role: Role) -> &'static str {
    match role {
        Role::Root => "the module",
        Role::Side(SidePlace::Instance) => "the instance side",
        Role::Side(SidePlace::Class) => "the class side",
        Role::Header => "the class header",
        Role::Body => "the method's body",
        Role::Code => "the group",
    }
}
