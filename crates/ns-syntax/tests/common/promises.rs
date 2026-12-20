//! The promises of the editor's recovery, contract A
//! (`docs/design/frontend.md`, "Recovery", "The promises"): the members a
//! single damage leaves outside its reach, which the editor keeps in their
//! places, and the declarations of a module whose names the text does not
//! spell, of which the editor makes none.

use ns_syntax::ast::{
    ClassBody, ClassDeclaration, CodeBody, Dialect, Expression, ExpressionKind, Member,
    MessagePattern, Module, SlotDeclaration, StatementKind, SuperclassReceiver,
};
use ns_syntax::{Span, Token, TokenKind};

use super::reference_repair::{
    Edit, EditKind, Inserted, MemberByPlace, applied, selector, well_formed,
};

/// What a member of `M` is, for its reach.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Method,
    Lazy,
    Class,
    Slot,
}

/// A member of `M` by place, with the tokens it spans.
struct Entry {
    place: String,
    member: String,
    kind: Kind,
    /// The indices of its first and last token in `M`'s tokens.
    first: usize,
    last: usize,
    /// Whether it is a certain head, judged on `M`.
    certain: bool,
}

/// The members of `source` (a module `parse` accepts) outside the reach of
/// `edit`, as "The promises" defines it, in source order.
pub fn members_outside_reach(source: &str, edit: Edit) -> Vec<MemberByPlace> {
    let module = ns_syntax::parse_but_for_object_literal_gaps(source).expect("the module parses");
    let tokens: Vec<Token> = ns_syntax::lex(source)
        .expect("the module lexes")
        .into_iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect();
    let entries = entries_of(&tokens, &module);
    let reach = reach_of(&tokens, &module, &entries, edit);
    entries
        .iter()
        .zip(reach)
        .filter(|(_, inside)| !inside)
        .map(|(entry, _)| MemberByPlace::new(&entry.place, &entry.member))
        .collect()
}

/// The members the editor must keep for a damaged text `D` that each of
/// `origins` -- a module `parse` accepts and the one edit that turns it
/// into `D` -- makes: those outside the reach of every origin, at the same
/// place below the module's class in each. The editor cannot know which
/// origin the user had, so a member whose place differs between two
/// origins is in reach. Only the origins given are seen: an origin outside
/// them may differ again.
pub fn members_promised(origins: &[(&str, Edit)]) -> Vec<MemberByPlace> {
    let mut promised: Option<Vec<MemberByPlace>> = None;
    for (source, edit) in origins {
        let outside: Vec<MemberByPlace> = members_outside_reach(source, *edit)
            .into_iter()
            .map(below_root)
            .collect();
        promised = Some(match promised {
            None => outside,
            Some(earlier) => earlier
                .into_iter()
                .filter(|member| outside.contains(member))
                .collect(),
        });
    }
    promised.unwrap_or_default()
}

/// The origins of `damaged` one edit of the promises' kind away: each
/// module `parse` accepts, object-literal gaps aside, that inserting a
/// token of Σ into or deleting a token from turns into `damaged` -- found
/// by deleting from `damaged` each token Σ spells and by inserting each
/// token of Σ at each gap. An origin whose edit deleted a token outside Σ
/// is not found here: the domain's own origins add those it holds.
pub fn neighbouring_origins(damaged: &str) -> Vec<(String, Edit)> {
    let Ok(lexed) = ns_syntax::lex(damaged) else {
        return Vec::new();
    };
    let tokens: Vec<Token> = lexed
        .iter()
        .copied()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect();
    let mut origins = Vec::new();
    for gap in 0..=tokens.len() {
        for inserted in Inserted::ALL {
            let origin = applied(
                damaged,
                &lexed,
                &[Edit {
                    gap,
                    kind: EditKind::Insert(inserted),
                }],
            );
            if well_formed(&origin) {
                origins.push((
                    origin,
                    Edit {
                        gap,
                        kind: EditKind::Delete,
                    },
                ));
            }
        }
        let Some(token) = tokens.get(gap) else {
            continue;
        };
        let Some(inserted) = Inserted::ALL
            .into_iter()
            .find(|inserted| token.span.text(damaged) == inserted.spelling())
        else {
            continue;
        };
        let origin = applied(
            damaged,
            &lexed,
            &[Edit {
                gap,
                kind: EditKind::Delete,
            }],
        );
        if well_formed(&origin) {
            origins.push((
                origin,
                Edit {
                    gap,
                    kind: EditKind::Insert(inserted),
                },
            ));
        }
    }
    origins
}

/// `member` with its place named below the module's class: a member's
/// place names the classes it is nested in from the module's class down,
/// and a damage to that class's name leaves it no name the editor could
/// give it without inventing one.
pub fn below_root(member: MemberByPlace) -> MemberByPlace {
    let place = member.place.strip_prefix('/').unwrap_or(&member.place);
    let rest = place
        .find(['/', ' '])
        .map_or("", |boundary| &place[boundary..]);
    MemberByPlace::new(rest, &member.member)
}

/// What makes two damaged texts one `D` for the promises: their tokens,
/// kind and spelling, the layout between them aside; the text itself
/// where the lexer refuses it.
pub fn damaged_key(text: &str) -> Vec<String> {
    match ns_syntax::lex(text) {
        Ok(tokens) => tokens
            .into_iter()
            .map(|token| format!("{:?} {}", token.kind, token.span.text(text)))
            .collect(),
        Err(_) => vec![format!("refused {text}")],
    }
}

/// For each entry, whether it lies in the reach of `edit`.
fn reach_of(tokens: &[Token], module: &Module, entries: &[Entry], edit: Edit) -> Vec<bool> {
    let gap = edit.gap;
    let deleted = edit.kind == EditKind::Delete;
    let holds = |entry: &Entry| {
        if deleted {
            entry.first <= gap && gap <= entry.last
        } else {
            entry.first < gap && gap <= entry.last
        }
    };
    let after = |entry: &Entry| {
        if deleted {
            entry.first > gap
        } else {
            entry.first >= gap
        }
    };
    let within =
        |inner: &Entry, outer: &Entry| outer.first <= inner.first && inner.last <= outer.last;
    let innermost = |test: &dyn Fn(&Entry) -> bool| {
        entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.kind != Kind::Slot && test(entry))
            .min_by_key(|(_, entry)| entry.last - entry.first)
            .map(|(index, _)| index)
    };
    // A damage before or to the module's language id decides the dialect
    // the lexer reads the whole text in (`r[lex.next.dialect]`): every
    // member is in its reach.
    if let Some(language_id) = &module.language_id
        && let Some(id_index) = tokens
            .iter()
            .position(|token| token.span.start == language_id.span.start)
        && gap <= id_index
    {
        return vec![true; entries.len()];
    }
    let mut reach = vec![false; entries.len()];
    // A group the damage closes early: where it ends, the text gives no
    // sign (the user's decision, 2026-12-19), so every member after the
    // damage is in reach.
    if closes_early(tokens, module, edit) {
        for (index, entry) in entries.iter().enumerate() {
            if after(entry) {
                reach[index] = true;
            }
        }
    }
    match innermost(&holds) {
        Some(damaged) => {
            // A damage to a nested class's skeleton past its name that
            // leaves its extent closed -- no bracket deleted or inserted --
            // reaches what the same damage to the module's class's reaches:
            // the parser skips a stray token before each class's groups
            // (`Parser::class_side_ahead`). A `.` inserted in its head ends
            // it, a body-less declaration's (§6.2), which the module's class,
            // the module's one class, never is. Any other damage inside a
            // member reaches the whole member.
            let skeleton = (entries[damaged].kind == Kind::Class
                && !edits_a_bracket(tokens, edit)
                && edit.kind != EditKind::Insert(Inserted::Dot))
            .then(|| nested_class(tokens, &module.root_class, entries[damaged].first))
            .flatten()
            // Its name kept: its members' places name it.
            .filter(|(class, _)| {
                tokens
                    .iter()
                    .position(|token| token.span.start == class.name.span.start)
                    .is_some_and(|name| gap > name)
            })
            .and_then(|(class, path)| {
                let outer = &entries[damaged];
                skeleton_reach(
                    tokens,
                    class,
                    &path,
                    (outer.first, outer.last),
                    entries,
                    edit,
                )
            });
            match skeleton {
                Some(added) => {
                    for index in added {
                        reach[index] = true;
                    }
                }
                None => {
                    for (index, entry) in entries.iter().enumerate() {
                        if within(entry, &entries[damaged]) {
                            reach[index] = true;
                        }
                    }
                }
            }
        }
        None => {
            let root = &module.root_class;
            let path = format!("/{}", root.name.name);
            let skeleton = skeleton_reach(tokens, root, &path, (0, usize::MAX), entries, edit);
            for index in skeleton.unwrap_or_default() {
                reach[index] = true;
            }
        }
    }
    let Some(opener) = left_open(tokens, edit) else {
        return reach;
    };
    // Where the group left open lies: its opener in `M`, or the gap an
    // inserted one stands at.
    let holder = match opener {
        Opener::Token(index) => {
            innermost(&|entry: &Entry| entry.first <= index && index <= entry.last)
        }
        Opener::Inserted => innermost(&|entry: &Entry| entry.first < gap && gap <= entry.last),
    };
    match holder.filter(|holder| matches!(entries[*holder].kind, Kind::Method | Kind::Lazy)) {
        Some(holder) => {
            let place = &entries[holder].place;
            for (index, entry) in entries.iter().enumerate() {
                if entry.kind == Kind::Slot || entry.place != *place || !after(entry) {
                    continue;
                }
                if entry.certain {
                    break;
                }
                reach[index] = true;
            }
        }
        None => {
            for (index, entry) in entries.iter().enumerate() {
                if after(entry) {
                    reach[index] = true;
                }
            }
        }
    }
    reach
}

/// The entries a damage to a class's skeleton adds to the reach: the
/// header's slots for its head, superclass clause, mixin applications or
/// header, a side's members for the side's opener, the class side's for
/// its `:` -- for the module's class and, where its extent stays closed,
/// a nested one, whose tokens span `extent` and whose place is `path`.
/// `None` where the damage stands inside one of its sides rather than on
/// its skeleton.
fn skeleton_reach(
    tokens: &[Token],
    class: &ClassDeclaration,
    path: &str,
    extent: (usize, usize),
    entries: &[Entry],
    edit: Edit,
) -> Option<Vec<usize>> {
    let (start, end) = extent;
    let index_of = |span: Span| {
        tokens
            .iter()
            .position(|token| token.span.start == span.start)
    };
    let gap = edit.gap;
    let deleted = edit.kind == EditKind::Delete;
    // Whether the gap stands strictly inside the group from `open` to
    // `close`, between its members.
    let inside = |open: usize, close: usize| {
        if deleted {
            open < gap && gap < close
        } else {
            open < gap && gap <= close
        }
    };
    let header_open = class
        .instance_side
        .delimiters
        .and_then(|delimiters| index_of(delimiters.open));
    let members_open = class
        .instance_side
        .members_delimiters
        .and_then(|delimiters| index_of(delimiters.open));
    let members_close = class
        .instance_side
        .delimiters
        .and_then(|delimiters| delimiters.close)
        .and_then(index_of)
        .unwrap_or(tokens.len());
    let class_side = class
        .class_side
        .as_ref()
        .and_then(|side| side.delimiters)
        .and_then(|delimiters| {
            Some((
                index_of(delimiters.open)?,
                delimiters.close.and_then(index_of).unwrap_or(tokens.len()),
            ))
        });
    if members_open.is_some_and(|open| inside(open, members_close))
        || class_side.is_some_and(|(open, close)| inside(open, close))
    {
        return None;
    }
    let mut added = Vec::new();
    if let (Some(header_open), Some(members_open)) = (header_open, members_open) {
        let header_close = members_open - 1;
        let in_head_or_header = if deleted {
            start <= gap && gap <= header_close
        } else {
            start < gap && gap <= header_close
        };
        if in_head_or_header && header_open <= members_open {
            added.extend(
                entries
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.place == format!("{path} header"))
                    .map(|(index, _)| index),
            );
        }
        if deleted && gap == members_open {
            added.extend(
                entries
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.first > members_open && entry.last < members_close)
                    .map(|(index, _)| index),
            );
        }
    }
    if let Some((class_open, _)) = class_side
        && deleted
        && (gap == class_open || gap + 1 == class_open)
    {
        added.extend(
            entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.first > class_open && entry.last <= end)
                .map(|(index, _)| index),
        );
    }
    Some(added)
}

/// Whether `edit` inserts or deletes a bracket, which leaves the extent of
/// every class around it unclosed.
fn edits_a_bracket(tokens: &[Token], edit: Edit) -> bool {
    let bracket = |kind: TokenKind| {
        matches!(
            kind,
            TokenKind::LeftParenthesis
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::RightBrace
        )
    };
    match edit.kind {
        EditKind::Delete => bracket(tokens[edit.gap].kind),
        EditKind::Insert(inserted) => bracket(inserted.kind()),
    }
}

/// The class nested in `class` at any depth whose first token is at
/// `first`, with its place's path.
fn nested_class<'module>(
    tokens: &[Token],
    class: &'module ClassDeclaration,
    first: usize,
) -> Option<(&'module ClassDeclaration, String)> {
    let mut pending = vec![(class, format!("/{}", class.name.name))];
    while let Some((current, path)) = pending.pop() {
        let sides = std::iter::once(&current.instance_side).chain(current.class_side.iter());
        for side in sides {
            for member in &side.members {
                if let Member::Class(nested) = member {
                    let nested_path = format!("{path}/{}", nested.name.name);
                    if tokens
                        .iter()
                        .position(|token| token.span.start >= nested.span.start)
                        == Some(first)
                    {
                        return Some((nested, nested_path));
                    }
                    pending.push((nested, nested_path));
                }
            }
        }
    }
    None
}

/// Whether `edit` closes a group of `M` early: a plain stack over the
/// damaged tokens pops one of `M`'s openers before a stack over `M`'s
/// tokens does -- at an inserted closer, or at the closer of a deleted
/// opener. A closer surplus at its level is no such closer: one with no
/// opener on the stack, or one that would end a side of the module's
/// class, after which nothing may stand.
fn closes_early(tokens: &[Token], module: &Module, edit: Edit) -> bool {
    let opens = |kind: TokenKind| {
        matches!(
            kind,
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace
        )
    };
    let closes = |kind: TokenKind| {
        matches!(
            kind,
            TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
        )
    };
    let index_of = |span: Span| {
        tokens
            .iter()
            .position(|token| token.span.start == span.start)
    };
    let root = &module.root_class;
    let root_sides: Vec<usize> = [
        root.instance_side.members_delimiters,
        root.class_side.as_ref().and_then(|side| side.delimiters),
    ]
    .into_iter()
    .flatten()
    .filter_map(|delimiters| index_of(delimiters.open))
    .collect();
    let early = |popped: Option<usize>| popped.is_some_and(|opener| !root_sides.contains(&opener));
    // The stack over `M`'s tokens before `end`.
    let stack_before = |end: usize| {
        let mut stack = Vec::new();
        for (index, token) in tokens.iter().enumerate().take(end) {
            if opens(token.kind) {
                stack.push(index);
            } else if closes(token.kind) {
                stack.pop();
            }
        }
        stack
    };
    match edit.kind {
        EditKind::Insert(inserted) if closes(inserted.kind()) => {
            early(stack_before(edit.gap).last().copied())
        }
        EditKind::Delete if opens(tokens[edit.gap].kind) => {
            // `M`'s closer of the deleted opener pops, in the damaged text,
            // the opener below it.
            let below = stack_before(edit.gap).last().copied();
            let mut depth = 0usize;
            let has_closer = tokens.iter().skip(edit.gap).any(|token| {
                if opens(token.kind) {
                    depth += 1;
                } else if closes(token.kind) {
                    depth -= 1;
                }
                depth == 0
            });
            has_closer && early(below)
        }
        _ => false,
    }
}

/// Where the group a damage leaves open begins.
#[derive(Clone, Copy)]
enum Opener {
    /// The opener of `M`'s group whose closer was deleted.
    Token(usize),
    /// The opener inserted.
    Inserted,
}

/// The group `edit` leaves open to the end that `M` closes, where a plain
/// stack over the damaged tokens ends deeper than over `M`'s: the group of
/// `M` whose closer was deleted, or the opener inserted.
fn left_open(tokens: &[Token], edit: Edit) -> Option<Opener> {
    let opens = |kind: TokenKind| {
        matches!(
            kind,
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace
        )
    };
    let closes = |kind: TokenKind| {
        matches!(
            kind,
            TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
        )
    };
    match edit.kind {
        EditKind::Delete if closes(tokens[edit.gap].kind) => {
            let mut stack = Vec::new();
            for (index, token) in tokens.iter().enumerate() {
                if opens(token.kind) {
                    stack.push(index);
                } else if closes(token.kind) {
                    let opener = stack.pop();
                    if index == edit.gap {
                        return opener.map(Opener::Token);
                    }
                }
            }
            None
        }
        EditKind::Insert(inserted) if opens(inserted.kind()) => Some(Opener::Inserted),
        _ => None,
    }
}

/// Every member of `module` with the tokens it spans: methods, lazy slots
/// and nested classes at every depth, and header slots.
fn entries_of(tokens: &[Token], module: &Module) -> Vec<Entry> {
    let first_of = |span: Span| {
        tokens
            .iter()
            .position(|token| token.span.start >= span.start)
            .unwrap_or(tokens.len())
    };
    let last_of = |span: Span| {
        tokens
            .iter()
            .rposition(|token| token.span.end <= span.end)
            .unwrap_or(0)
    };
    let next_dialect = module.dialect == Dialect::NewspeakNext;
    let mut entries = Vec::new();
    let mut pending = vec![(&module.root_class, String::new())];
    while let Some((class, path)) = pending.pop() {
        let path = format!("{path}/{}", class.name.name);
        let mut found = Vec::new();
        for slot in &class.instance_side.header_slots {
            found.push(Entry {
                place: format!("{path} header"),
                member: format!("slot {}", slot.name.name),
                kind: Kind::Slot,
                first: first_of(slot.span),
                last: last_of(slot.span),
                certain: false,
            });
        }
        let sides = std::iter::once(("instance", &class.instance_side))
            .chain(class.class_side.iter().map(|side| ("class", side)));
        for (side, body) in sides {
            let place = format!("{path} {side}");
            for member in &body.members {
                let (member, kind, span, certain) = match member {
                    Member::Method(method) => (
                        format!("method {}", selector(&method.pattern)),
                        Kind::Method,
                        method.span,
                        next_dialect || certain_body(tokens, method),
                    ),
                    Member::Class(nested) => {
                        pending.push((nested, path.clone()));
                        (
                            format!("class {}", nested.name.name),
                            Kind::Class,
                            nested.span,
                            true,
                        )
                    }
                    Member::LazySlot(slot) => (
                        format!("lazy {}", slot.name.name),
                        Kind::Lazy,
                        slot.span,
                        next_dialect,
                    ),
                };
                found.push(Entry {
                    place: place.clone(),
                    member,
                    kind,
                    first: first_of(span),
                    last: last_of(span),
                    certain,
                });
            }
        }
        entries.extend(found);
    }
    entries.sort_by_key(|entry| (entry.first, std::cmp::Reverse(entry.last)));
    entries
}

/// Whether a Newspeak3 method is a certain head: its body is empty, begins
/// with temporaries, or holds a `.` or a return at its top level.
fn certain_body(tokens: &[Token], method: &ns_syntax::ast::MethodDeclaration) -> bool {
    let body = &method.body;
    if body.temporaries_delimiters.is_some()
        || body
            .statements
            .iter()
            .any(|statement| matches!(statement.kind, StatementKind::Return(_)))
    {
        return true;
    }
    let Some(delimiters) = method.body_delimiters else {
        return false;
    };
    let Some(close) = delimiters.close else {
        return false;
    };
    let inside: Vec<&Token> = tokens
        .iter()
        .filter(|token| token.span.start > delimiters.open.start && token.span.end <= close.start)
        .collect();
    if inside.is_empty() {
        return true;
    }
    let mut depth = 0usize;
    for token in inside {
        match token.kind {
            TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                depth += 1
            }
            TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace => {
                depth = depth.saturating_sub(1)
            }
            TokenKind::Dot if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Every declaration of `module` whose name is empty or whose name span
/// does not spell it in `text`: classes, methods and each selector part,
/// slots, lazy slots, parameters, temporaries and block parameters. The
/// module's class without a name declares none: the editor keeps it so
/// that there is a module.
pub fn invented_declarations(text: &str, module: &Module) -> Vec<String> {
    let mut invented = Vec::new();
    let mut check = |what: &str, name: &str, span: Span| {
        let spelled = text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("");
        if name.is_empty() || (spelled != name && spelled.trim_end_matches(':') != name) {
            invented.push(format!(
                "{what} `{name}` at {}..{} spelling {spelled:?}",
                span.start, span.end
            ));
        }
    };
    let root = &module.root_class;
    let mut classes: Vec<&ClassDeclaration> = vec![root];
    let mut expressions: Vec<&Expression> = Vec::new();
    let mut bodies: Vec<&CodeBody> = Vec::new();
    while let Some(class) = classes.pop() {
        if !(std::ptr::eq(class, root) && class.name.name.is_empty()) {
            check("class", &class.name.name, class.name.span);
        }
        if let Some(factory) = &class.factory {
            pattern_names(factory, &mut check);
        }
        for clause in class.superclass.iter().chain(&class.mixin_applications) {
            if let SuperclassReceiver::Parenthesized { expression, .. } = &clause.receiver {
                expressions.push(expression);
            }
            for message in &clause.messages {
                expressions.extend(&message.arguments);
            }
        }
        side_names(
            &class.instance_side,
            &mut check,
            &mut classes,
            &mut expressions,
            &mut bodies,
        );
        if let Some(side) = &class.class_side {
            side_names(
                side,
                &mut check,
                &mut classes,
                &mut expressions,
                &mut bodies,
            );
        }
        // An object literal's sides hold declarations too.
        while !expressions.is_empty() || !bodies.is_empty() {
            if let Some(body) = bodies.pop() {
                for temporary in &body.temporaries {
                    slot_names("temporary", temporary, &mut check, &mut expressions);
                }
                for statement in &body.statements {
                    match &statement.kind {
                        StatementKind::Expression(expression)
                        | StatementKind::Return(expression) => expressions.push(expression),
                    }
                }
                continue;
            }
            let Some(expression) = expressions.pop() else {
                break;
            };
            match &expression.kind {
                ExpressionKind::Identifier(_) | ExpressionKind::Literal(_) => {}
                ExpressionKind::Send(send) => {
                    expressions.push(&send.receiver);
                    expressions.extend(&send.message.arguments);
                }
                ExpressionKind::Cascade(cascade) => {
                    expressions.push(&cascade.receiver);
                    expressions.extend(&cascade.first.arguments);
                    for message in &cascade.rest {
                        expressions.extend(&message.arguments);
                    }
                }
                ExpressionKind::Assign { value, .. } => expressions.push(value),
                ExpressionKind::Block(block) => {
                    for parameter in &block.parameters {
                        check("block parameter", &parameter.name.name, parameter.name.span);
                    }
                    bodies.push(&block.body);
                }
                ExpressionKind::DynamicArray { elements, .. } => expressions.extend(elements),
                ExpressionKind::Interpolation(interpolation) => {
                    expressions.extend(interpolation.expressions())
                }
                ExpressionKind::ObjectLiteral(literal) => {
                    for clause in literal.superclass.iter().chain(&literal.mixin_applications) {
                        for message in &clause.messages {
                            expressions.extend(&message.arguments);
                        }
                    }
                    side_names(
                        &literal.body,
                        &mut check,
                        &mut classes,
                        &mut expressions,
                        &mut bodies,
                    );
                    if let Some(side) = &literal.class_side {
                        side_names(
                            side,
                            &mut check,
                            &mut classes,
                            &mut expressions,
                            &mut bodies,
                        );
                    }
                }
            }
        }
    }
    invented
}

/// The names a side declares, its nested classes, expressions and bodies
/// left to the caller.
fn side_names<'module>(
    side: &'module ClassBody,
    check: &mut dyn FnMut(&str, &str, Span),
    classes: &mut Vec<&'module ClassDeclaration>,
    expressions: &mut Vec<&'module Expression>,
    bodies: &mut Vec<&'module CodeBody>,
) {
    for slot in &side.header_slots {
        slot_names("slot", slot, check, expressions);
    }
    for statement in &side.initializer_expressions {
        match &statement.kind {
            StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                expressions.push(expression)
            }
        }
    }
    for member in &side.members {
        match member {
            Member::Method(method) => {
                pattern_names(&method.pattern, check);
                bodies.push(&method.body);
            }
            Member::Class(nested) => classes.push(nested),
            Member::LazySlot(slot) => slot_names("lazy slot", slot, check, expressions),
        }
    }
}

fn slot_names<'module>(
    what: &str,
    slot: &'module SlotDeclaration,
    check: &mut dyn FnMut(&str, &str, Span),
    expressions: &mut Vec<&'module Expression>,
) {
    check(what, &slot.name.name, slot.name.span);
    expressions.extend(slot.initializer.as_ref());
}

fn pattern_names(pattern: &MessagePattern, check: &mut dyn FnMut(&str, &str, Span)) {
    match pattern {
        MessagePattern::Unary { selector, .. } => check("selector", &selector.name, selector.span),
        MessagePattern::Binary {
            selector,
            parameter,
        } => {
            check("selector", &selector.name, selector.span);
            check("parameter", &parameter.name.name, parameter.name.span);
        }
        MessagePattern::Keyword { parts, .. } => {
            for part in parts {
                check("keyword", &part.keyword.name, part.keyword.span);
                check(
                    "parameter",
                    &part.parameter.name.name,
                    part.parameter.name.span,
                );
            }
        }
    }
}

/// Where `edit` damages `source`, for grouping failures: the innermost
/// member holding it, by kind, or the skeleton, with the token deleted or
/// inserted.
pub fn damage_site(source: &str, edit: Edit) -> String {
    let module = ns_syntax::parse_but_for_object_literal_gaps(source).expect("the module parses");
    let tokens: Vec<Token> = ns_syntax::lex(source)
        .expect("the module lexes")
        .into_iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect();
    let entries = entries_of(&tokens, &module);
    let gap = edit.gap;
    type Holds = Box<dyn Fn(&Entry) -> bool>;
    let (token, holds): (String, Holds) = match edit.kind {
        EditKind::Delete => (
            format!("delete {:?}", tokens[gap].kind),
            Box::new(move |entry: &Entry| entry.first <= gap && gap <= entry.last),
        ),
        EditKind::Insert(inserted) => (
            format!("insert {:?}", inserted.kind()),
            Box::new(move |entry: &Entry| entry.first < gap && gap <= entry.last),
        ),
    };
    let site = entries
        .iter()
        .filter(|entry| entry.kind != Kind::Slot && holds(entry))
        .min_by_key(|entry| entry.last - entry.first)
        .map_or_else(
            || skeleton_site(&tokens, &module, gap),
            |entry| {
                let kind = match entry.kind {
                    Kind::Method => "method",
                    Kind::Lazy => "lazy",
                    Kind::Class => "class",
                    Kind::Slot => "slot",
                };
                let offset = if gap == entry.first {
                    "first"
                } else if gap == entry.last {
                    "last"
                } else {
                    "inside"
                };
                format!("{kind} {offset}")
            },
        );
    format!("{site}, {token}")
}

/// Where on the top-level class's skeleton `gap` lies.
fn skeleton_site(tokens: &[Token], module: &Module, gap: usize) -> String {
    let root = &module.root_class;
    let index_of = |span: Span| {
        tokens
            .iter()
            .position(|token| token.span.start == span.start)
    };
    let header = root
        .instance_side
        .delimiters
        .and_then(|delimiters| index_of(delimiters.open));
    let side = root
        .instance_side
        .members_delimiters
        .and_then(|delimiters| index_of(delimiters.open));
    let side_close = root
        .instance_side
        .delimiters
        .and_then(|delimiters| delimiters.close)
        .and_then(index_of);
    let class_side = root
        .class_side
        .as_ref()
        .and_then(|side| side.delimiters)
        .and_then(|delimiters| index_of(delimiters.open));
    let class_token = tokens
        .iter()
        .position(|token| token.kind == TokenKind::Class);
    let place = match (class_token, header, side, side_close) {
        (Some(class), _, _, _) if gap <= class => "before the class",
        (_, Some(header), _, _) if gap <= header => "in the head",
        (_, _, Some(side), _) if gap <= side => "in the header or before the side",
        (_, _, _, Some(close)) if gap <= close => "between the side's members",
        _ if class_side.is_some_and(|open| gap <= open) => "before the class side",
        _ if class_side.is_some() => "in the class side or after",
        _ => "after the side",
    };
    format!("skeleton {place}")
}
