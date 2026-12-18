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
//! end of the input closes every group still open (rule 4). A lift
//! closes a group before what follows it only where the text never
//! closes it later (`FreeClosers`), since closing it there costs nothing
//! more than the closer the end of the input brings anyway.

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
        stack: vec![Entry::new(None, bottom, false)],
        open_of: Default::default(),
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
    fn new(group: Option<Group>, role: Role, top_level: bool) -> Self {
        Entry {
            group,
            role,
            top_level,
            class: None,
            lazy: false,
            fresh: true,
            parameters: false,
        }
    }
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
        self.advance_pending(index, kind);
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
                self.push(Group::Interpolation, Role::Code, false);
            }
            TokenKind::Colon => {
                self.colon(index);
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
            top.parameters = kind == TokenKind::Colon;
        } else if top.parameters && matches!(kind, TokenKind::Bar | TokenKind::DoubleBar) {
            top.parameters = false;
        }
    }

    /// Rule 2's certain member evidence: the pass lifts no member head
    /// out of an open group yet, so it looks for none.
    fn member_evidence(&mut self, _index: usize) {}

    /// Moves the skeleton of the class read at the member level on: a
    /// token that cannot continue it ends what the class awaited.
    fn advance_pending(&mut self, index: usize, kind: TokenKind) {
        if !self.top().role.is_member_level() {
            return;
        }
        let next = self.kind(index + 1);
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
            && crate::parser::is_name(self.kind(index + 1))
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
        if top.role.is_member_level() && kind == self.body {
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
                _ if matches!(top.role, Role::Side(_)) && !top.lazy && self.body_opener(index) => {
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
        self.push(group, role, top_level);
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
        let Some(before) = index.checked_sub(1) else {
            return false;
        };
        let kind = self.kind(before);
        if self.dialect() == Dialect::Newspeak3 && kind == TokenKind::Equals {
            return equals <= 1
                || self
                    .free_closers
                    .partner(index)
                    .is_none_or(|closer| self.kind(closer + 1) == self.body);
        }
        ends_operand(kind)
    }

    /// Whether the body bracket at `index`, directly in a side, opens a
    /// method's body: after a method's `=` in Newspeak3, after a pattern's
    /// last token in NewspeakNext.
    fn body_opener(&self, index: usize) -> bool {
        let Some(before) = index.checked_sub(1) else {
            return false;
        };
        let kind = self.kind(before);
        match self.dialect() {
            Dialect::Newspeak3 => kind == TokenKind::Equals,
            Dialect::NewspeakNext => {
                crate::parser::is_name(kind)
                    || matches!(kind, TokenKind::GreaterThan | TokenKind::RightBracket)
            }
        }
    }

    fn push(&mut self, group: Group, role: Role, top_level: bool) {
        self.steps += 1;
        let index = self.stack.len();
        self.open_of[group.slot()].push(index);
        if role == Role::Side(SidePlace::Instance) {
            self.instance_sides.push(index);
        }
        self.stack.push(Entry::new(Some(group), role, top_level));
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

    /// A closer (rule 1): it closes the innermost group of its kind,
    /// synthetic closers closing every group above it; it is dropped where
    /// no group of its kind is open, or where the group is a header or a
    /// side that rule 3 says cannot end before what follows.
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
        let role = self.stack[target].role;
        if matches!(role, Role::Header | Role::Side(_)) && !self.may_end(target, index + 1) {
            let what = role_noun(role);
            self.drop_closer(index, &format!("{what} cannot end here"));
            return;
        }
        let spelling = group.closer_spelling();
        while self.stack.len() - 1 > target {
            self.close_top(Before::Closer(spelling));
        }
        self.pop();
        self.emit(index);
    }

    /// Rule 3: whether the header or side at stack index `target` may end
    /// before the token at `index`. After a header only the instance
    /// side's opener may follow; after a side, a `:` and the class side's
    /// opener (after an instance side), the end of the input, and for a
    /// nested class the enclosing side's closer or a member's head. The
    /// closers right after it are read past, each judged where it stands:
    /// of two closers the later one is the surplus.
    fn may_end(&mut self, target: usize, index: usize) -> bool {
        self.steps += 1;
        if self.follows_end(target, index) {
            return true;
        }
        if is_bracket_closer(self.kind(index)) {
            let after = self.free_closers.next_non_closer(index);
            return self.follows_end(target, after);
        }
        false
    }

    fn follows_end(&mut self, target: usize, index: usize) -> bool {
        let entry = &self.stack[target];
        let kind = self.kind(index);
        match entry.role {
            Role::Header => kind == self.body,
            Role::Side(place) => {
                let top_level = entry.top_level;
                if kind == TokenKind::EndOfInput {
                    return true;
                }
                if place == SidePlace::Instance
                    && kind == TokenKind::Colon
                    && self.kind(index + 1) == self.body
                {
                    return true;
                }
                !top_level
                    && (kind == self.body_closer
                        || self.heads.member_head_at(index, &mut self.steps))
            }
            _ => true,
        }
    }

    /// Rule 3's class side: a `:` and an opener, the `:` neither right
    /// after an opener nor among a block type's parameters, begin the class
    /// side of the innermost class whose instance side is open, closing
    /// that side and the groups above it where the text never closes them.
    fn colon(&mut self, index: usize) {
        if self.kind(index + 1) != self.body {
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
        let after_opener = index
            .checked_sub(1)
            .is_some_and(|before| Group::opened_by(self.kind(before)).is_some());
        if after_opener || top.parameters {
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
            "expected `{}` to close {} before {place}",
            group.closer_spelling(),
            self.group_noun(&entry)
        );
        let span = self.current_span();
        let rule = self.rule_of(&entry);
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
        match entry.role {
            Role::Code => match entry.group {
                Some(Group::Parenthesis) | None => "the parenthesis",
                Some(Group::Interpolation) => "the interpolation",
                Some(Group::Bracket) => match self.dialect() {
                    Dialect::Newspeak3 => "the block",
                    Dialect::NewspeakNext => "the tuple",
                },
                Some(Group::Brace) => match self.dialect() {
                    Dialect::Newspeak3 => "the tuple",
                    Dialect::NewspeakNext => "the closure",
                },
            },
            role => role_noun(role),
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
