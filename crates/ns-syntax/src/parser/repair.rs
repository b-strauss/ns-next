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
use skeleton::{ClassHead, ClassState, Heads, Pending, Role};

/// Where the pass starts: at a module's level, or inside a side whose
/// members are the tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepairStart {
    Module,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "only the tests start the pass in a side yet")
    )]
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
    /// A group's opener; a member's first token. Never a synthetic token.
    pub(crate) start: usize,
    /// A group's closer; for a member, the next member's first token at
    /// its level, its side's closer, or the end of input where the pass
    /// started in a side.
    pub(crate) end: usize,
}

/// The tokens the parser reads for an editor, the repair's diagnostics
/// and the placements.
pub(crate) struct Repaired {
    /// The repaired tokens, ending with the input's `EndOfInput`.
    pub(crate) tokens: Vec<Token>,
    /// One per dropped or synthetic token, in the order of the tokens they
    /// stand at.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Sorted by `start`, an enclosing placement before those inside it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the parser reads the placements from Task 17.5 on"
        )
    )]
    pub(crate) placed: Vec<Placed>,
    /// The work the pass did: each token read, pushed and popped, each
    /// position the free-closer scan passed and each token a head test
    /// walked.
    #[cfg(test)]
    pub(crate) steps: usize,
    /// The first token of every head the pass found certain (rule 2),
    /// lifted or not.
    #[cfg(test)]
    pub(crate) evidence: Vec<usize>,
    /// Each `(` group's opener, a lexer index, and whether the pass
    /// classifies its content as no parenthesized expression's.
    #[cfg(test)]
    pub(crate) group_classes: Vec<(usize, bool)>,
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
    let free_closers = FreeClosers::count(tokens_before_end, &mut steps);
    let bottom = match start {
        RepairStart::Module => Role::Root,
        RepairStart::Side(place) => Role::Side(place),
    };
    let mut pass = Pass {
        heads: Heads::new(source, tokens_before_end, dialect),
        free_closers,
        body: dialect.brackets().body.open,
        body_closer: dialect.brackets().body.close,
        stack: vec![Entry::new(None, bottom, false, 0, false)],
        holders: vec![0],
        redirect: None,
        pending_evidence: None,
        open_of: Default::default(),
        types: Vec::new(),
        instance_sides: Vec::new(),
        out: Vec::with_capacity(tokens.len()),
        insertions: Vec::new(),
        placements: Vec::new(),
        diagnostics: Vec::new(),
        position: 0,
        end_span: end_token.span,
        steps,
        last_written: None,
        operator_until: 0,
        #[cfg(test)]
        evidence: Vec::new(),
        #[cfg(test)]
        group_classes: Vec::new(),
    };
    for index in 0..end_of_input {
        pass.position = index;
        pass.read(index);
    }
    pass.position = end_of_input;
    pass.end();
    pass.finish(end_token)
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
    /// The lexer index of the token that opened it.
    opener: Option<usize>,
    /// Its top level as read so far (rule 2's classification).
    summary: Summary,
    /// Whether it is a NewspeakNext object literal's group or inside one:
    /// its members are code, and no head in it is evidence.
    in_object: bool,
    /// Whether NewspeakNext's `object` before a `{` or `extends` was read
    /// at its top level, and no `.` since: the `{` groups opened there are
    /// the literal's.
    object_pending: bool,
    /// Inside a group, the class whose head was read there last.
    code_class: Option<CodeClass>,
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
            lazy: false,
            fresh: true,
            parameters: false,
            placed: None,
            member: None,
            head_until: None,
            pattern_start: None,
            opener: None,
            summary: Summary::new(),
            in_object: false,
            object_pending: false,
            code_class: None,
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

/// A synthetic closer recorded at the index in the output it stands
/// before.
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
    end: Option<End>,
}

/// The diagnostics' places: what each stands before.
enum Before {
    NextMember,
    ClassSide,
    EndOfText,
}

struct Pass<'tokens> {
    heads: Heads<'tokens>,
    free_closers: FreeClosers,
    /// The dialect's body bracket, `(` in Newspeak3 and `{` in
    /// NewspeakNext, and its closer.
    body: TokenKind,
    body_closer: TokenKind,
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
    /// The lift under way, if one is.
    redirect: Option<Redirect>,
    /// NewspeakNext's body opener of a head whose lift the text refused,
    /// with the head's output index.
    pending_evidence: Option<(usize, usize)>,
    /// The type annotations open, innermost last.
    types: Vec<TypeAnnotation>,
    out: Vec<Token>,
    insertions: Vec<Insertion>,
    placements: Vec<Placement>,
    /// Each diagnostic with the index in the output it stands at.
    diagnostics: Vec<(usize, Diagnostic)>,
    /// The index of the token being read.
    position: usize,
    /// The end of the input's span.
    end_span: Span,
    steps: usize,
    #[cfg(test)]
    evidence: Vec<usize>,
    #[cfg(test)]
    group_classes: Vec<(usize, bool)>,
    /// The index of the lexer's token written last.
    last_written: Option<usize>,
    /// The position after Newspeak3's run of special tokens touching a
    /// `||` in a class's clause: one operator, `||<`, the parser reads
    /// as it reads a binary pattern's (`Heads::touching_end`).
    operator_until: usize,
}

impl Pass<'_> {
    fn dialect(&self) -> Dialect {
        self.heads.dialect
    }

    fn token(&self, index: usize) -> Token {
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
        let kind = self.kind(index);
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
                self.clause_angle(index, kind);
                self.type_opens(index);
                self.emit(index);
            }
            TokenKind::GreaterThan => {
                self.clause_angle(index, kind);
                self.type_closes(1);
                self.emit(index);
            }
            TokenKind::BinarySelector if self.closes_angles(index) > 0 => {
                self.type_closes(self.closes_angles(index));
                self.emit(index);
            }
            TokenKind::BinarySelector => {
                self.clause_angle(index, kind);
                self.member_level_token(index, kind);
                self.emit(index);
            }
            TokenKind::DoubleBar => {
                self.clause_angle(index, kind);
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
        let object = self.dialect() == Dialect::NewspeakNext
            && !self.top().role.is_member_level()
            && self.heads.is_word(index, "object")
            && {
                let next = self.free_closers.next_non_closer(index + 1);
                self.kind(next) == TokenKind::LeftBrace || self.heads.is_word(next, "extends")
            };
        let top = self.top_mut();
        top.summary.note(kind, out_index);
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
        let in_head = top.role.is_member_level()
            && !top.lazy
            && !matches!(
                top.class,
                Some(Pending {
                    state: ClassState::Head,
                    ..
                })
            )
            && top.pattern_start != Some(index)
            && (after_name || self.after_return_arrow());
        let in_parameters = top.parameters && after_name;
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

    /// `count` closing `>` of the open type: its last ends it. The groups
    /// still open inside it stay open, for the parser to repair.
    fn type_closes(&mut self, count: usize) {
        let Some(open) = self.types.last_mut() else {
            return;
        };
        open.angles = open.angles.saturating_sub(count);
        if open.angles == 0 {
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
        if !matches!(top.role, Role::Side(_))
            || top.class.is_some()
            || top.lazy
            || top.head_until.is_some_and(|until| index <= until)
        {
            return;
        }
        let Some(until) = self
            .heads
            .member_head_end(index, &self.free_closers, &mut self.steps)
        else {
            return;
        };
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
    }

    /// Records a placement starting at the output's index `start`.
    fn place(&mut self, kind: PlacedKind, start: usize) -> usize {
        self.placements.push(Placement {
            kind,
            start,
            end: None,
        });
        self.placements.len() - 1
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
        if !keep {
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
        if kind == TokenKind::Class
            && crate::parser::is_name(self.kind(self.free_closers.next_non_closer(index + 1)))
            && role != Role::Side(SidePlace::Class)
        {
            let name = self.free_closers.next_non_closer(index + 1);
            let head = self
                .heads
                .class_head(name, &self.free_closers, &mut self.steps);
            let top = self.top_mut();
            top.class = Some(Pending {
                state: ClassState::Head,
                top_level: role == Role::Root,
                equals: 0,
                patterns: 0,
                pattern_closed: None,
                head,
            });
            top.lazy = false;
        } else if kind == TokenKind::Equals {
            if let Some(pending) = &mut self.top_mut().class {
                pending.equals = pending.equals.saturating_add(1);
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
        } else if kind == TokenKind::Equals
            && let Some(class) = &mut self.top_mut().code_class
            && class.phase == CodeClassPhase::Head
        {
            class.pending.equals = class.pending.equals.saturating_add(1);
        }
    }

    /// The class whose head the innermost entry reads: at a member level
    /// its pending class, inside a group the class rule 2 follows, while
    /// its head is read.
    fn head_pending(&self) -> Option<Pending> {
        let top = self.top();
        if top.role.is_member_level() {
            top.class
        } else {
            top.code_class
                .filter(|class| class.phase == CodeClassPhase::Head)
                .map(|class| class.pending)
        }
    }

    /// `head_pending`, to change.
    fn head_pending_mut(&mut self) -> Option<&mut Pending> {
        let top = self.top_mut();
        if top.role.is_member_level() {
            top.class.as_mut()
        } else {
            top.code_class
                .as_mut()
                .filter(|class| class.phase == CodeClassPhase::Head)
                .map(|class| &mut class.pending)
        }
    }

    /// An opener: a class's header or side where its skeleton awaits one,
    /// a method's body directly in a side, any other group otherwise.
    fn open(&mut self, index: usize) {
        let kind = self.kind(index);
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
                class.phase == CodeClassPhase::Head
                    && self.header_opener(index, class.pending.equals, class.pending.head)
            });
        let top = self.top();
        let mut role = Role::Code;
        let mut top_level = false;
        if top.role.is_member_level() && kind == self.body && self.types.is_empty() {
            match top.class {
                Some(Pending {
                    state: ClassState::Head,
                    top_level: top_level_class,
                    equals,
                    head,
                    ..
                }) if self.header_opener(index, equals, head) => {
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
            // The class is carried by its header's or side's entry now.
            self.top_mut().class = None;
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

    /// Whether the body bracket at `index` opens the header of the class
    /// whose head was read, `equals` the `=` read since the head and
    /// `head` its parts: never inside its factory pattern or where clause,
    /// after the class's `=` in Newspeak3, or after what can end a class's
    /// name, factory or superclass clause -- an identifier, a literal, a
    /// closer, or a type's `>` before the clause, where a `>` is an
    /// operator. Newspeak3's later `=` is the class's after a binary
    /// factory, `class A = p = ( ) ( )`, and a binary operator of the
    /// superclass clause otherwise, `class A = p = (S) foo ( ) ( )`: the
    /// group is the header where the instance side's opener follows its
    /// closer and no third group follows that one's, or where the text
    /// never closes it: `class A = p = ( 1 ) ( x ) ( )` reads the clause
    /// `p = ( 1 )` and the header `( x )`.
    fn header_opener(&self, index: usize, equals: u8, head: ClassHead) -> bool {
        let Some(kind) = self.previous_kind() else {
            return false;
        };
        if index < head.pattern_end {
            return false;
        }
        // The equals rule reads only the `=` the head reads as the
        // class's, the one before its clause; a later `=` is the clause's
        // operator.
        let class_equals = match head.clause {
            Some(clause) => self
                .last_written
                .is_some_and(|written| written + 1 == clause),
            None => true,
        };
        if self.dialect() == Dialect::Newspeak3 && kind == TokenKind::Equals && class_equals {
            if equals <= 1 {
                return true;
            }
            // Both of §6's readings: the factory's ends at its instance
            // side, the group after this one, and nothing may follow that
            // but a class side's `:`, so a third group in a row makes the
            // clause `p = ( … )` and the next group the header.
            let Some(closer) = self.free_closers.partner(index) else {
                return true;
            };
            if self.kind(closer + 1) != self.body {
                return false;
            }
            return self
                .free_closers
                .partner(closer + 1)
                .is_none_or(|second| self.kind(second + 1) != self.body);
        }
        if head.clause.is_some_and(|clause| index > clause) {
            return self.clause_operand_ended();
        }
        ends_operand(kind)
    }

    /// Whether an operand of the pending class's clause ends with the
    /// token written last: a `>` only where it closed a pattern literal,
    /// an operator otherwise.
    fn clause_operand_ended(&self) -> bool {
        let closed = self
            .head_pending()
            .and_then(|pending| pending.pattern_closed)
            .is_some_and(|after| after == self.out.len());
        closed
            || self
                .previous_kind()
                .is_some_and(|kind| kind != TokenKind::GreaterThan && ends_operand(kind))
    }

    /// A `<` or `>` in a clause of a class pending in its head: a `<` where
    /// an operand is expected -- not after one, nor after the `<-:` that
    /// begins an asynchronous message -- opens a pattern literal, `<_>`,
    /// and a `>`, or Newspeak3's leading `>`s of a binary selector, closes
    /// the ones open, the operand ending there where the token is `>`s
    /// alone; every other is an operator, Newspeak3's `<` and `>` in the
    /// run of special tokens touching a `||` among them, `||<`.
    fn clause_angle(&mut self, index: usize, kind: TokenKind) {
        let Some(pending) = self.head_pending() else {
            return;
        };
        if pending.state != ClassState::Head
            || !pending.head.clause.is_some_and(|clause| index >= clause)
        {
            return;
        }
        if self.dialect() == Dialect::Newspeak3 {
            if index < self.operator_until {
                return;
            }
            if kind == TokenKind::DoubleBar {
                self.operator_until = self.heads.touching_end(index + 1, &mut self.steps);
                return;
            }
        }
        let operand = self.clause_operand_ended()
            || self.previous_kind() == Some(TokenKind::EventualSendOperator);
        // Newspeak3's leading `>`s of a binary selector close patterns, as
        // they close types (`r[syntax.closing-angle]`): `>>` two, `>=` one,
        // its `=` the operator after the operand.
        let (angles, whole) = match kind {
            TokenKind::GreaterThan => (1, true),
            TokenKind::BinarySelector if self.dialect() == Dialect::Newspeak3 => {
                let text = self.token(index).span.text(self.heads.source);
                let angles = text.bytes().take_while(|byte| *byte == b'>').count();
                (angles, angles == text.len())
            }
            _ => (0, false),
        };
        let after = self.out.len() + 1;
        let Some(pending) = self.head_pending_mut() else {
            return;
        };
        if kind == TokenKind::LessThan {
            if !operand {
                pending.patterns = pending.patterns.saturating_add(1);
            }
        } else if angles > 0 && pending.patterns > 0 {
            let closed = angles.min(pending.patterns);
            pending.patterns -= closed;
            if whole && closed == angles {
                pending.pattern_closed = Some(after);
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
            Dialect::NewspeakNext => {
                crate::parser::is_name(kind)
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
        let in_object = parent.in_object
            || (parent.object_pending
                && group == Group::Brace
                && self.dialect() == Dialect::NewspeakNext);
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
        let mut entry = Entry::new(Some(group), role, top_level, out_index, in_type);
        entry.placed = placed;
        entry.opener = Some(opener);
        entry.in_object = in_object;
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
                equals: 0,
                patterns: 0,
                pattern_closed: None,
                head: ClassHead::default(),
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
        let target = self.open_of[group.slot()]
            .last()
            .copied()
            .filter(|target| group == Group::Interpolation || *target > barrier);
        let Some(target) = target else {
            if group == Group::Interpolation || matches!(self.top().role, Role::Body | Role::Code) {
                // An interpolation's piece stands only after the lexer's
                // own refusal, which pairs them; a closer inside a member
                // is the parser's to skip.
                self.emit(index);
            } else {
                self.drop_closer(index, "it closes no open group");
            }
            return;
        };
        let skeleton = matches!(
            self.stack[target].role,
            Role::Header | Role::Side(_) | Role::Body
        );
        if skeleton && self.surplus(index) {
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
        self.after_close(&entry, end, index + 1);
        self.run_redirect();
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
    /// the pass stands: a side holds no class's head without its header
    /// and its instance side, and no body ends after a `^`, an operator, a
    /// keyword or an assignment that lack what follows.
    fn complete(&self, target: usize) -> bool {
        let entry = &self.stack[target];
        if matches!(entry.role, Role::Side(_)) {
            // A class whose head was read lacks its header or its
            // instance side.
            return !matches!(
                entry.class,
                Some(Pending {
                    state: ClassState::Head | ClassState::AwaitInstanceSide,
                    ..
                })
            );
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
        let end = End::Synthetic(self.insertions.len());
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
        self.diagnostics
            .push((index, Diagnostic::refusal(span, message, rule)));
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
        for (rank, recorded) in order.iter().enumerate() {
            merged_insertion[*recorded] = self.insertions[*recorded].index + rank;
        }
        // Each output token's place: its index plus the insertions at or
        // before it.
        let mut merged_out = Vec::with_capacity(self.out.len());
        let mut before = 0;
        for index in 0..self.out.len() {
            while before < order.len() && self.insertions[order[before]].index <= index {
                before += 1;
            }
            merged_out.push(index + before);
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
                start: merged_out[placement.start],
                end: translate(placement.end.unwrap_or(End::Out(self.out.len() - 1))),
            })
            .collect();
        placed.sort_by_key(|placement| placement.start);
        self.insertions.sort_by_key(|insertion| insertion.index);
        let mut tokens = Vec::with_capacity(self.out.len() + self.insertions.len());
        let mut insertions = self.insertions.iter().peekable();
        for (index, token) in self.out.iter().enumerate() {
            while let Some(insertion) = insertions.next_if(|insertion| insertion.index == index) {
                let end = index
                    .checked_sub(1)
                    .map_or(0, |before| self.out[before].span.end);
                tokens.push(Token {
                    kind: insertion.kind,
                    span: Span::new(end, end),
                });
            }
            tokens.push(*token);
        }
        self.diagnostics.sort_by_key(|(index, _)| *index);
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
                .map(|(_, diagnostic)| diagnostic)
                .collect(),
            placed,
            #[cfg(test)]
            steps: self.steps,
            #[cfg(test)]
            evidence,
            #[cfg(test)]
            group_classes: self.group_classes,
        }
    }

    /// What a group is called in a diagnostic.
    fn group_noun(&self, entry: &Entry) -> &'static str {
        let (block, tuple) = match self.dialect() {
            Dialect::Newspeak3 => (Group::Bracket, Group::Brace),
            Dialect::NewspeakNext => (Group::Brace, Group::Bracket),
        };
        match (entry.role, entry.group) {
            (Role::Code, Some(Group::Interpolation)) => "the interpolation",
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

    /// The production rule of the group an entry is.
    fn rule_of(&self, entry: &Entry) -> &'static str {
        let dialect = self.dialect();
        match entry.role {
            Role::Root => "syntax.compilation-unit",
            Role::Side(SidePlace::Instance) => dialect.bracket_rule("syntax.instance-side"),
            Role::Side(SidePlace::Class) => dialect.bracket_rule("syntax.class-side"),
            Role::Header => dialect.bracket_rule("syntax.class-header"),
            Role::Body => dialect.bracket_rule("syntax.method"),
            Role::Code => match entry.group {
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

/// Whether `kind` can end an operand: an identifier, a literal, a closer
/// or a type's `>`.
fn ends_operand(kind: TokenKind) -> bool {
    crate::parser::is_name(kind)
        || matches!(
            kind,
            TokenKind::Number
                | TokenKind::String
                | TokenKind::Symbol
                | TokenKind::StringTail
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::RightBrace
                | TokenKind::GreaterThan
        )
}
