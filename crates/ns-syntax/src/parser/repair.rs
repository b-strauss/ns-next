//! R, the editor's bracket-repair pass (`docs/design/frontend.md`,
//! "Recovery"): it reads the lexer's tokens once, left to right, with an
//! explicit stack and no recursion, and answers the tokens the parser
//! reads for an editor -- the lexer's, minus the closers it drops, plus
//! zero-width synthetic closers -- with one diagnostic per dropped or
//! synthetic token.
//!
//! The pass answers the repair the definition of the least-cost repair
//! picks where one damage stands -- an insertion costing one, a deletion
//! two, the closers at the end of the input nothing, the latest edit
//! winning a tie -- by local rules: a closer closes the innermost group
//! of its kind, closing the groups above it (rule 1); a class's skeleton
//! of header, instance side and class side decides which closer may end
//! one of them and where a class side begins or ends (rule 3); and the
//! end of the input closes every group still open (rule 4).
//!
//! The free-closer count (`FreeClosers`) decides between the two kinds of
//! repair a closer can stand for. Where the text after a closer closes
//! every group open there, a closer that ends a group too early -- a
//! deeper group's, or its own where what follows cannot follow the group
//! or the group cannot end yet -- is the surplus one, and deleting it is
//! the repair. Where the text leaves a group open, a closer of a deeper
//! group closes the groups above it, and a lift closes a group before
//! what follows it, since closing it there costs nothing more than the
//! closer the end of the input brings anyway.

mod free_closers;
mod skeleton;
#[cfg(test)]
mod tests;

use crate::ast::{Dialect, SidePlace};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Token, TokenKind};
use free_closers::{FreeClosers, is_bracket_closer};
use skeleton::{ClassState, Heads, Pending, Role};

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

/// The tokens the parser reads for an editor and the repair's
/// diagnostics.
pub(crate) struct Repaired {
    /// The repaired tokens, ending with the input's `EndOfInput`.
    pub(crate) tokens: Vec<Token>,
    /// One per dropped or synthetic token, in the order of the tokens they
    /// stand at.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// The work the pass did: each token read, pushed and popped, each
    /// position the free-closer scan passed and each token a head test
    /// walked.
    #[cfg(test)]
    pub(crate) steps: usize,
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
        open_of: Default::default(),
        types: Vec::new(),
        instance_sides: Vec::new(),
        out: Vec::with_capacity(tokens.len()),
        insertions: Vec::new(),
        diagnostics: Vec::new(),
        position: 0,
        end_span: end_token.span,
        steps,
    };
    for index in 0..end_of_input {
        pass.position = index;
        pass.read(index);
    }
    pass.position = end_of_input;
    pass.end();
    pass.finish(end_token)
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
        }
    }
}

/// A type annotation the pass reads: the groups opened inside it close
/// before its last `>`.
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

/// The diagnostics' places: what each stands before.
enum Before {
    NextMember,
    ClassSide,
    Closer(&'static str),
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
    /// The type annotations open, innermost last.
    types: Vec<TypeAnnotation>,
    out: Vec<Token>,
    insertions: Vec<Insertion>,
    /// Each diagnostic with the index in the output it stands at.
    diagnostics: Vec<(usize, Diagnostic)>,
    /// The index of the token being read.
    position: usize,
    /// The end of the input's span.
    end_span: Span,
    steps: usize,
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
        self.steps += 1;
        let kind = self.kind(index);
        self.note_inside(kind);
        self.member_evidence(index);
        if self.top().role == Role::Side(SidePlace::Class)
            && self.top().group.is_some()
            && (self.heads.class_head_starts(index) || self.heads.lazy_prefix_starts(index))
            && self.missing(index) >= 1
        {
            // A class side holds methods only.
            self.close_top(Before::NextMember);
        }
        // A closer moves no skeleton on: one the pass drops stands for
        // nothing, and one it keeps pops its group.
        if !is_bracket_closer(kind) {
            self.advance_pending(index, kind);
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
                self.push(Group::Interpolation, Role::Code, false, out_index);
            }
            TokenKind::Colon => {
                self.colon(index);
                self.emit(index);
            }
            TokenKind::LessThan => {
                self.type_opens();
                self.emit(index);
            }
            TokenKind::GreaterThan => {
                self.type_closes(1);
                self.emit(index);
            }
            TokenKind::BinarySelector if self.closes_angles(index) > 0 => {
                self.type_closes(self.closes_angles(index));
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

    /// Rule 2's certain member evidence: the pass lifts no member head
    /// out of an open group yet, so it looks for none.
    fn member_evidence(&mut self, _index: usize) {}

    /// How many `>` Newspeak3's binary selector at `index` is, where it is
    /// one of `>` alone and a type is open: a `>>` closes two types.
    fn closes_angles(&self, index: usize) -> usize {
        if self.types.is_empty() {
            return 0;
        }
        let text = self.token(index).span.text(self.heads.source);
        if text.bytes().all(|byte| byte == b'>') {
            text.len()
        } else {
            0
        }
    }

    /// A `<` that begins a type annotation -- a parameter's or a return
    /// type's in a member's head, or a block parameter's, where a `<` is
    /// no operator -- or one inside an open type.
    fn type_opens(&mut self) {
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
            && (after_name || self.previous_kind() == Some(TokenKind::Caret));
        let in_parameters = top.parameters && after_name;
        if in_head || in_parameters {
            self.types.push(TypeAnnotation { height, angles: 1 });
        }
    }

    /// `count` closing `>` of the open type: its last closes the groups
    /// still open inside it, before the `>`.
    fn type_closes(&mut self, count: usize) {
        let Some(open) = self.types.last_mut() else {
            return;
        };
        open.angles = open.angles.saturating_sub(count);
        if open.angles > 0 {
            return;
        }
        let height = open.height;
        while self.stack.len() > height {
            self.close_top(Before::Closer(">"));
        }
        self.types.pop();
    }

    /// Moves the skeleton of the class read at the member level on: a
    /// token that cannot continue it ends what the class awaited.
    fn advance_pending(&mut self, index: usize, kind: TokenKind) {
        if !self.top().role.is_member_level() {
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
            return;
        }
        if kind == TokenKind::Class
            && crate::parser::is_name(self.kind(self.free_closers.next_non_closer(index + 1)))
            && role != Role::Side(SidePlace::Class)
        {
            let top = self.top_mut();
            top.class = Some(Pending {
                state: ClassState::Head,
                top_level: role == Role::Root,
                equals: 0,
            });
            top.lazy = false;
        } else if kind == TokenKind::Equals {
            if let Some(pending) = &mut self.top_mut().class {
                pending.equals = pending.equals.saturating_add(1);
            }
        } else if self.heads.lazy_prefix_starts(index) {
            let top = self.top_mut();
            top.lazy = true;
            top.class = None;
        } else if kind == TokenKind::Dot {
            self.top_mut().lazy = false;
        }
    }

    /// An opener: a class's header or side where its skeleton awaits one,
    /// a method's body directly in a side, any other group otherwise.
    fn open(&mut self, index: usize) {
        let kind = self.kind(index);
        let group = Group::opened_by(kind).expect("an opener");
        let top = self.top();
        let mut role = Role::Code;
        let mut top_level = false;
        if top.role.is_member_level() && kind == self.body && self.types.is_empty() {
            match top.class {
                Some(Pending {
                    state: ClassState::Head,
                    top_level: top_level_class,
                    equals,
                }) if self.header_opener(index, equals) => {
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
                _ if matches!(top.role, Role::Side(_)) && !top.lazy && self.body_opener() => {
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
        self.push(group, role, top_level, out_index);
    }

    /// Whether the body bracket at `index` opens the header of the class
    /// whose head was read, `equals` the `=` read since the head: after
    /// the class's `=` in Newspeak3, or after what can end a class's name,
    /// factory or superclass clause -- an identifier, a literal, a closer
    /// or a type's `>`. Newspeak3's later `=` is the class's after a
    /// binary factory, `class A = p = ( ) ( )`, and a binary operator of
    /// the superclass clause otherwise, `class A = p = (S) foo ( ) ( )`:
    /// the group is the header where the instance side's opener follows
    /// its closer, or where the text never closes it.
    fn header_opener(&self, index: usize, equals: u8) -> bool {
        let Some(kind) = self.previous_kind() else {
            return false;
        };
        if self.dialect() == Dialect::Newspeak3 && kind == TokenKind::Equals {
            return equals <= 1
                || self
                    .free_closers
                    .partner(index)
                    .is_none_or(|closer| self.kind(closer + 1) == self.body);
        }
        ends_operand(kind)
    }

    /// Whether the body bracket being read, directly in a side, opens a
    /// method's body: after a method's `=` in Newspeak3, after a pattern's
    /// last token in NewspeakNext.
    fn body_opener(&self) -> bool {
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

    fn push(&mut self, group: Group, role: Role, top_level: bool, out_index: usize) {
        self.steps += 1;
        let index = self.stack.len();
        self.open_of[group.slot()].push(index);
        if role == Role::Side(SidePlace::Instance) {
            self.instance_sides.push(index);
        }
        let in_type = !self.types.is_empty();
        self.stack
            .push(Entry::new(Some(group), role, top_level, out_index, in_type));
    }

    /// Pops the top entry, and moves the skeleton of its class on.
    fn pop(&mut self) -> Entry {
        self.steps += 1;
        let entry = self.stack.pop().expect("an open group");
        if let Some(group) = entry.group {
            self.open_of[group.slot()].pop();
        }
        if entry.role == Role::Side(SidePlace::Instance) {
            self.instance_sides.pop();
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
            });
        }
        entry
    }

    /// A closer (rule 1). It closes the innermost group of its kind,
    /// synthetic closers closing every group above it -- unless the text
    /// after it closes every group open here (`surplus`) and the closer
    /// would end a group too early: a deeper group's, which would leave
    /// the groups above it unclosed, or its own group's where that cannot
    /// end yet or what follows cannot follow it (rule 3 for a header and
    /// a side). Then it is the surplus one and dropped, as it is where no
    /// group of its kind is open.
    fn close(&mut self, index: usize) {
        let kind = self.kind(index);
        let group = Group::closed_by(kind).expect("a closer");
        let barrier = self.barrier();
        let target = self.open_of[group.slot()]
            .last()
            .copied()
            .filter(|target| group == Group::Interpolation || *target > barrier);
        let Some(target) = target else {
            if group == Group::Interpolation {
                // The lexer pairs an interpolation's pieces itself, so this
                // stands only after its own refusal: the piece is kept.
                self.emit(index);
            } else {
                self.drop_closer(index, "it closes no open group");
            }
            return;
        };
        if group != Group::Interpolation && self.surplus(index) {
            let top = self.stack.len() - 1;
            let early = target != top || !self.may_end(target, index + 1);
            if early {
                let what = self.group_noun(self.top());
                self.drop_closer(index, &format!("{what} cannot end here"));
                return;
            }
        }
        let spelling = group.closer_spelling();
        while self.stack.len() - 1 > target {
            self.close_top(Before::Closer(spelling));
        }
        self.pop();
        self.emit(index);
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
    /// and its instance side, a block's or a closure's parameters end with `|`,
    /// a parenthesis holds an expression, and no group ends after a `^`,
    /// an operator, a keyword or an assignment that lack what follows.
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
        if !matches!(entry.role, Role::Body | Role::Code) || entry.in_type {
            return true;
        }
        if entry.parameters {
            return false;
        }
        let empty = self.out.len() - 1 == entry.out_index;
        let parenthesis = entry.role == Role::Code && entry.group == Some(Group::Parenthesis);
        if empty {
            return !parenthesis;
        }
        match self.previous_kind() {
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
            ) => false,
            Some(TokenKind::Dot) => !parenthesis,
            _ => true,
        }
    }

    /// Rule 3 and its kin: whether the token at `index` may follow the end
    /// of the group at stack index `target`. After a header only the
    /// instance side's opener; after a side, a `:` and the class side's
    /// opener (after an instance side), the end of the input, and for a
    /// nested class the enclosing side's closer or a member's head; after
    /// a method's body, a member's head, the side's closer, a class side
    /// or the end of the input; after any other group, anything that may
    /// follow an operand -- no `^`, no literal, and no opener inside a
    /// body.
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
            Role::Code => {
                let in_type = entry.in_type;
                let inside_code = target
                    .checked_sub(1)
                    .is_some_and(|below| matches!(self.stack[below].role, Role::Body | Role::Code));
                !(matches!(
                    kind,
                    TokenKind::Caret
                        | TokenKind::Number
                        | TokenKind::String
                        | TokenKind::Symbol
                        | TokenKind::StringHead
                ) || (inside_code && !in_type && Group::opened_by(kind).is_some()))
            }
            Role::Root => true,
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
        if let Some(pending) = &mut self.top_mut().class {
            pending.state = ClassState::AwaitClassSide { colon: true };
        }
    }

    /// Closes the top group with a synthetic closer before the token being
    /// read.
    fn close_top(&mut self, before: Before) {
        let noun = self.group_noun(self.top());
        let rule = self.rule_of(self.top());
        let entry = self.pop();
        let group = entry.group.expect("the bottom is never closed");
        let index = self.out.len();
        self.insertions.push(Insertion {
            index,
            kind: group.closer(),
        });
        let place = match before {
            Before::NextMember => "the next member".to_string(),
            Before::ClassSide => "the class side".to_string(),
            Before::Closer(spelling) => format!("`{spelling}`"),
            Before::EndOfText => "the end of the text".to_string(),
        };
        let message = format!(
            "expected `{}` to close {noun} before {place}",
            group.closer_spelling()
        );
        let span = self.current_span();
        self.diagnostics
            .push((index, Diagnostic::refusal(span, message, rule)));
    }

    /// Drops the closer at `index`, under the innermost open group's rule.
    fn drop_closer(&mut self, index: usize, reason: &str) {
        let token = self.token(index);
        let spelling = token.span.text(self.heads.source);
        let message = format!("unexpected `{spelling}`: {reason}");
        let rule = self.rule_of(self.top());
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
    }

    /// Rule 4: the end of the input closes every open group, innermost
    /// first.
    fn end(&mut self) {
        while self.stack.len() > 1 {
            self.close_top(Before::EndOfText);
        }
    }

    /// The output with the synthetic closers merged in, each zero-width at
    /// the end of the token before it, and the diagnostics in the order of
    /// the tokens they stand at.
    fn finish(mut self, end_token: Token) -> Repaired {
        self.out.push(end_token);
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
        Repaired {
            tokens,
            diagnostics: self
                .diagnostics
                .into_iter()
                .map(|(_, diagnostic)| diagnostic)
                .collect(),
            #[cfg(test)]
            steps: self.steps,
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
