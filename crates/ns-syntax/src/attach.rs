//! Every comment, attached to the node of the syntax tree it belongs to.
//!
//! A reprint from the tree alone puts each comment back where its
//! attachment says, so this rule is the contract the printer mirrors: a
//! printer counts a node's own tokens as listed here.
//!
//! # Commentable nodes and their own tokens
//!
//! The *commentable nodes* are `Module`, `ClassDeclaration`, `ClassBody`,
//! `SlotDeclaration`, `MethodDeclaration`, `CodeBody`, `Statement`,
//! `Expression`, `MessageSend`, `BlockExpression`, `SuperclassClause`,
//! `TypeExpression` and `Pattern`. Every other part -- an `Identifier`, a
//! `TypeAnnotation`'s `<` and `>`, `TypeArguments`' brackets and commas,
//! `TypeParameters`, a `WhereClause`, a `Category`, a keyword, a delimiter
//! -- consists of *own tokens* of the innermost commentable node around it,
//! the type expressions inside them its children. Each node's own tokens
//! and commentable children (in ‹ ›), in source order; "‹a type›" is `<`
//! ‹its type expression› `>`, "type arguments" `[` ‹each type expression›
//! separated by `,` `]`. A binary selector is one own token wherever it
//! stands, a selector the parser joins from `||` and the tokens touching
//! it -- `|||`, `||>` -- among them, as the printer writes it
//! (`r[syntax.double-bar-selector]`; `Exclusions::joined_selectors`):
//!
//! - `Module`: the language id, the category string; ‹the root class›.
//! - `ClassDeclaration`: the access modifier, `class`, the name, the type
//!   parameters -- `<` when angled, `[`, each name, `<:` -- NewspeakNext's
//!   `satisfies` -- ‹its bound›, the
//!   `,` between them, `]`, `>` when angled --, the factory pattern's
//!   tokens (as a method's pattern below), `^` ‹the factory's return
//!   type›, the factory's `where` clause (as a method's below), `=` --
//!   NewspeakNext's `extends`, or nothing where it has no superclass
//!   clause --; ‹the superclass clause›; per mixin application `<:` --
//!   NewspeakNext's `with` -- ‹its clause›; then `.` (a mixin application
//!   without a body) or ‹the instance side›; then `:` ‹the class side›.
//! - `ClassBody`, instance side: `(`, the slot section's opening bar or
//!   two, ‹each header slot› and its `.`, its closing bar or two, ‹each
//!   initializer expression› (a `Statement`) and its `.`, `)`, `(`, ‹each
//!   member› (a lazy slot with its `.`), `)`. Class side: `(` ‹each
//!   method› `)`.
//! - `SlotDeclaration` (a header slot, a temporary or a lazy slot): the
//!   access modifier and `lazy` as written, the name, ‹its type›, `=` or
//!   `::=` ‹the initializer›. The `.` after the slot is its container's.
//! - `MethodDeclaration`: the access modifier; the pattern's tokens -- a
//!   unary selector and its type parameters' `[`, names, `,` and `]`, a
//!   binary selector, its parameter's name and ‹its type›, or each
//!   keyword (a generic one's name, its type arguments and its `:`), its
//!   parameter's name and ‹its type›; `^` ‹the return type›; the `where`
//!   clause's `where`, `{`, and per entry its name, `<:` -- NewspeakNext's
//!   `satisfies` -- ‹its bound›, its
//!   `:` `:` (none of its own where a setter keyword spells the name and
//!   the `::`), every token of its inference expression, the `,` between
//!   entries, `}`; `=`, `(` ‹the code body› and the `.` after its last
//!   statement, `)`.
//! - `CodeBody`: the temporaries' opening bar or two, ‹each temporary›
//!   and its `.`, their closing bar or two, ‹each statement› and the `.`
//!   between it and the next. The `.` after the last statement is the
//!   owner's (the method or the block), and goes with the body.
//! - `Statement`: `^` for a return; ‹the expression›.
//! - `Expression`: each parenthesis's `(`, outermost first; the shape's own
//!   tokens -- an identifier's token, a literal's token (a pattern literal
//!   none: ‹its pattern›), a setter
//!   keyword `name::` before ‹the assigned value›, a tuple's `{` ‹each
//!   element› followed by its `.` `}`, a cascade's ‹receiver› ‹first
//!   message› then `;` ‹message› for each further one, a send's ‹receiver›
//!   ‹message› and a block's ‹block› with no own token between, an
//!   interpolated string's head token, then per interpolation ‹its
//!   expression› and the middle or tail token after it, an object
//!   literal's `object`, `extends` ‹its superclass clause›, per mixin
//!   application `with` ‹its clause›, ‹its instance side› and `:` ‹its
//!   class side› (`r[syntax.next.interpolation]`,
//!   `r[syntax.next.object-literal]`); then the
//!   type arguments after the shape (`Box[Integer]`); then each `)`,
//!   innermost first. An expression the parser made up (the implicit
//!   receiver, `synthesized`) has no token.
//! - `MessageSend`: `<-:` when eventual; then a unary selector and the type
//!   arguments after it, or a binary selector ‹the argument›, or each
//!   keyword ‹its argument›, a generic first keyword its name, its type
//!   arguments and its `:`.
//! - `BlockExpression`: `[`, each parameter's `:`, name and ‹its type›, the
//!   parameters' `|`; ‹the code body› and the `.` after its last
//!   statement; `]`.
//! - `SuperclassClause`: `self`, `super`, or `outer` and the name after
//!   it, or NewspeakNext's parenthesized receiver, ‹its expression› with
//!   its parentheses; the receiver's name and the type arguments after
//!   it; ‹the message›.
//! - `TypeExpression`: a primary's name and type arguments; a term's
//!   ‹factor› and each primary after it; a combination's ‹operands› with
//!   each `|`, `;` or `/` between them; a block type's `[`, each argument
//!   type's `:` (none where a keyword spelled the name before it and the
//!   `:`) ‹the argument type›, `|` ‹the result› and `]`; a tuple type's
//!   `{` ‹each element› followed by its `.` `}`; `(` ‹the type› `)`.
//! - `Pattern`: `<`; `_`, a literal's token or ‹a tuple›; or each keyword
//!   and its value -- `_`, a literal's token, ‹a tuple›, `?` and the name,
//!   or ‹a nested pattern›; `>`, which may be the first character of a run
//!   the parser split (`r[syntax.closing-angle]`).
//!
//! A `.` right after a child goes with that child: it is an own token of
//! the node around it, but one `Inner(n)` does not count, and as `P` below
//! it stands for the child. A cascade's `;` right after a message stands
//! for that message as `P` too, though `Inner(n)` counts it: a reprint
//! writes each `;` right after its message, so a comment beside it, before
//! or after, trails that message wherever the reprint puts the next. A reprint writes the period after a statement,
//! a slot, an initializer expression or a tuple's element by rules of its
//! own, so whether the source had one, and whether a comment stands
//! before or after it, must move no comment: `^1 (* c *).` and
//! `^1. (* c *)` both trail the code body.
//!
//! The tokens counted are the parser's final ones (`Parser::into_parts`):
//! `3 -4` is the three tokens `3`, `-`, `4`, as a printer prints it, and a
//! Newspeak3 slot section's `||` the two bars the parser split it into
//! (`r[syntax.vertical-bar]`), each its own token as the printer writes
//! it, a comment between them standing between them; a NewspeakNext
//! simultaneous section's `||` is one token (`r[syntax.next.vertical-bar]`). The
//! tokens of an *empty part*, which a reprint drops, are nobody's: a slot
//! section or temporaries without a declaration and without a comment
//! between the bars (`| |`, `||`, `|| ||`), and a class side without a
//! method and without a comment between its `( )` -- its `:` included.
//! The tree keeps such a part as written (`Module::without_positions`
//! reads it as absent); counting none of its tokens attaches every comment
//! as it attaches in the source without the part.
//!
//! That is the attachment of a module [`crate::parse`] accepts. The
//! editor's module of a refused source is attached over the lexer's
//! tokens instead (`crate::parse_for_editor`,
//! `crate::attach_comments_for_editor`): a comment stands in the text, so
//! it is placed beside the text's own tokens, never beside a closer the
//! repair pass wrote or a token it dropped. A module the language server
//! put together from an older version and regions read afresh ends
//! attached as the whole source's would be, though only the comments of the
//! regions are placed (`crate::attach_read_members_comments`): every other
//! comment keeps the node it had, since its rule reads only the tokens
//! around it and its own line, which the regions leave as they were.
//!
//! # Where a comment goes
//!
//! A comment lies between two tokens. Find the innermost commentable node
//! `N` with an own token or a child's token on each side of it (the module
//! holds every comment). Among `N`'s commentable children and own tokens,
//! let `P` be the last one ending before the comment and `Q` the first one
//! starting after it; a `.` or a cascade's `;` right after a child stands
//! for that child as `P`.
//!
//! 1. `P` is a child and no line break lies between the token before the
//!    comment and the comment → `After` on `P` (trailing).
//! 2. Otherwise, `Q` is a child → `Before` on `Q` (leading).
//! 3. Otherwise, `P` is a child and `Q` is no closer of `N` (`)`, `]`, `}`,
//!    `|`, `||`) → `After` on `P`.
//! 4. Otherwise → `Inner(n)` on `N`, `n` the number of `N`'s own tokens
//!    before the comment, a `.` that goes with a child not counted
//!    (dangling, before a closer, or between own tokens).
//!
//! A comment before the root class is `Before` it, one after it `After`
//! it, and one among the prologue's tokens `Inner(n)` on the module.
//! Several comments on one node keep their source order. A comment's `Placement` comes from its line: `OwnLine` when only
//! whitespace precedes it there, else `EndOfLine` when only whitespace
//! follows it up to a line break or the end (a `///` block is always one
//! of the two), else `Inline` -- other comments beside it on the line
//! counting as whitespace.
//!
//! The walk takes a chain of messages link by link from a stack, never by
//! recursing along a receiver, and never panics on a recovered tree: a
//! zero-width span covers no token, overlapping nodes from a recovery are
//! taken as they come, and a comment no node holds goes to the module.

use crate::ast::*;
use crate::comment::{Comment, CommentKind, lines, starts_its_line};
use crate::span::Span;
use crate::token::{Token, TokenKind};

#[cfg(test)]
mod reference;

/// Attaches each of `comments` (in source order, as the lexer answers
/// them) to its node of `module`, read from `source`, whose tokens are
/// `tokens`: the lexer's for the editor's module of a refused source.
pub(crate) fn attach_comments(
    module: &mut Module,
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
) {
    attach(module, tokens, comments, source);
}

/// [`attach_comments`], answering the work it did: the nodes its walk
/// visited, the entries it measured, the nodes it expanded, the children
/// those had, each comment once per expansion it is carried into, and the
/// nodes that only received a comment beside them, with the children
/// describing them appended. Only a node a comment lies in is expanded, and
/// the walk and the loop over its records are linear, so a module of many
/// nodes and few comments costs one walk and one loop; a test holds the
/// work to growing linearly with the source.
fn attach(module: &mut Module, tokens: &[Token], comments: &[Comment], source: &str) -> usize {
    if comments.is_empty() {
        return 0;
    }
    let mut work = 0;
    let mut parts = Parts::new(tokens, comments);
    let records = prepass(module, &mut parts, &mut work);
    let changes = parts.sorted();
    let kept = Tokens::kept(tokens, &changes);
    let entries = measure(&records, &kept, &mut work);
    let placed = (0..comments.len()).collect();
    let context = Context {
        tokens: &kept,
        entries: Some(&entries),
        comments,
        source,
    };
    descend(module, &context, placed, &mut work);
    work
}

/// [`attach_comments`] for a parse without an error, given what the
/// parser recorded: no prepass and no extents measured ahead, each child's
/// extent read from the child when its parent is expanded
/// (`local_extent`). A debug build attaches a copy by the walk as well and
/// holds the two equal, so that every clean parse of the debug suites
/// checks the claim `local_extent` rests on.
pub(crate) fn attach_clean_comments(
    module: &mut Module,
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
    exclusions: &Exclusions,
) {
    if comments.is_empty() {
        return;
    }
    #[cfg(debug_assertions)]
    let mut walked = module.clone();
    attach_clean(module, tokens, comments, source, exclusions);
    #[cfg(debug_assertions)]
    {
        attach(&mut walked, tokens, comments, source);
        assert!(
            attached_by_node(module) == attached_by_node(&mut walked),
            "the clean path attached unlike the walk"
        );
    }
}

/// Attaches the comments of a side whose members `read` -- each a run of
/// member indices and the span of `source` they were read from -- were
/// read afresh into a module whose every other node holds the comments the
/// whole module's walk ([`attach_comments`]) attached, so that afterwards
/// the side holds what the walk would attach to the whole module: the
/// comments lying in each read span are placed among the read members,
/// the members beside them and the side, and the count of every `Inner`
/// comment of the side after the first read span is taken afresh, since a
/// read may leave tokens no member holds. Before the call the read members
/// hold no comment, nor does any node hold one lying in a read span, the
/// spans lie in the side's members' group in source order, and the side's
/// emptiness as a class side is what it was when the walk attached.
///
/// Its work grows with the read members, the comments in the spans and the
/// side's members, never with the rest of the module: the language
/// server's incremental entry keeps every other member with its comments.
pub(crate) fn attach_read_members(
    side: &mut ClassBody,
    read: &[(std::ops::Range<usize>, Span)],
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
) {
    if comments.is_empty() || read.is_empty() {
        return;
    }
    let mut work = 0;
    let mut parts = Parts::new(tokens, comments);
    // Each read member's subtree measured as the walk measures it, by its
    // own records; the read members by side index.
    let mut read_records = Vec::new();
    let mut read_member = vec![None; side.members.len()];
    for (members, _) in read {
        for index in members.clone() {
            read_member[index] = Some(read_records.len());
            let root = member_pending(&mut side.members[index]);
            read_records.push(prepass_from(root, 0, &mut parts, &mut work));
        }
    }
    // The side's own empty slot section and an empty class side ending a
    // member beside a span change which tokens a comment is counted among,
    // as the walk's prepass records them.
    if side.header_slots.is_empty() {
        parts.drop_if_empty(side.slot_delimiters);
    }
    for (members, _) in read {
        for neighbour in members
            .start
            .checked_sub(1)
            .into_iter()
            .chain([members.end])
        {
            if let Some(Member::Class(class)) = side.members.get(neighbour)
                && read_member[neighbour].is_none()
                && let Some(class_side) = &class.class_side
                && class_side.members.is_empty()
            {
                parts.drop_empty_class_side(class_side.delimiters);
            }
        }
    }
    let changes = parts.sorted();
    let kept = Tokens::kept(tokens, &changes);
    let entries: Vec<Vec<Entry>> = read_records
        .iter()
        .map(|records| measure(records, &kept, &mut work))
        .collect();
    let context = Context {
        tokens: &kept,
        entries: None,
        comments,
        source,
    };
    let extent_of_member =
        |index: usize, member: &Member, work: &mut usize| match read_member[index] {
            Some(read) => entries[read][0].extent(),
            None => local_extent(member_node(member), &kept, work),
        };
    // Every child of the side with its extent, for the counts of `Inner`
    // comments, made only where one is placed or counted.
    let full_children = |work: &mut usize| {
        let mut children = Vec::new();
        let header = side.header_slots.iter().map(Node::Slot);
        let initializers = side.initializer_expressions.iter().map(Node::Statement);
        let mut position = 0;
        for node in header.chain(initializers) {
            if let Some((first, last)) = local_extent(node, &kept, work) {
                children.push(Child {
                    first,
                    last,
                    index: usize::MAX,
                    position,
                });
            }
            position += 1;
        }
        for (index, member) in side.members.iter().enumerate() {
            if let Some((first, last)) = extent_of_member(index, member, work) {
                children.push(Child {
                    first,
                    last,
                    index: usize::MAX,
                    position,
                });
            }
            position += 1;
        }
        children.sort_by_key(|child| child.first);
        let (known, shape) = known_and_shape(Node::Side(side));
        let children_extent = children
            .iter()
            .map(|child| (child.first, child.last))
            .reduce(merge);
        let first = extent_of(
            &kept,
            &mut Cursors::default(),
            known,
            shape,
            children_extent,
        )
        .map_or(0, |(first, _)| first);
        OwnTokens::new(&context, first, &children)
    };
    let mut own_tokens: Option<OwnTokens> = None;
    // What each comment of the spans was given, decided before any node
    // is changed: by read member, by kept member beside a span, and the
    // side's own.
    let mut placed_in_read: Vec<Placed> =
        (0..read_records.len()).map(|_| Placed::default()).collect();
    let mut placed_beside: Vec<(usize, Placed)> = Vec::new();
    let mut inner: Vec<(usize, u32)> = Vec::new();
    for (members, span) in read {
        let mut children = Vec::new();
        let around = members
            .start
            .checked_sub(1)
            .into_iter()
            .chain(members.clone())
            .chain((members.end < side.members.len()).then_some(members.end));
        for index in around {
            if let Some((first, last)) = extent_of_member(index, &side.members[index], &mut work) {
                children.push(Child {
                    first,
                    last,
                    index,
                    position: index,
                });
            }
        }
        children.sort_by_key(|child| child.first);
        let first_comment = comments.partition_point(|comment| comment.span.start < span.start);
        let in_span = comments[first_comment..]
            .iter()
            .take_while(|comment| comment.span.end <= span.end)
            .count();
        for comment in first_comment..first_comment + in_span {
            let (slot, kind) = match context.place(&children, comment) {
                Target::Inside(slot) => (slot, 0),
                Target::Before(slot) => (slot, 1),
                Target::After(slot) => (slot, 2),
                Target::Inner(gap) => {
                    let own_tokens = own_tokens.get_or_insert_with(|| full_children(&mut work));
                    inner.push((comment, own_tokens.before(gap)));
                    continue;
                }
            };
            let index = children[slot].index;
            let placed = match read_member[index] {
                Some(read) => &mut placed_in_read[read],
                None => {
                    if placed_beside.last().is_none_or(|(last, _)| *last != index) {
                        placed_beside.push((index, Placed::default()));
                    }
                    let last = placed_beside.len() - 1;
                    &mut placed_beside[last].1
                }
            };
            match kind {
                0 => {
                    debug_assert!(
                        read_member[index].is_some(),
                        "a span lies outside kept members"
                    );
                    placed.inside.push(comment);
                }
                1 => placed.before.push(comment),
                _ => placed.after.push(comment),
            }
        }
    }
    // The side's `Inner` comments after the first span, outside every
    // span, counted afresh.
    let first_span = read[0].1.start;
    let mut recounted = Vec::new();
    for (position, attached) in side.comments.iter().enumerate() {
        let start = attached.span.start;
        if matches!(attached.anchor, Anchor::Inner(_))
            && start >= first_span
            && !read
                .iter()
                .any(|(_, span)| span.start <= start && start < span.end)
        {
            let gap = kept
                .starts
                .partition_point(|token_start| *token_start < start);
            let own_tokens = own_tokens.get_or_insert_with(|| full_children(&mut work));
            recounted.push((position, own_tokens.before(gap)));
        }
    }
    drop(own_tokens);
    for (position, count) in recounted {
        side.comments[position].anchor = Anchor::Inner(count);
    }
    for (comment, count) in inner {
        context.push(&mut side.comments, &[comment], Anchor::Inner(count));
    }
    side.comments.sort_by_key(|attached| attached.span.start);
    for (index, Placed { before, after, .. }) in placed_beside {
        let description = describe(
            member_pending(&mut side.members[index]),
            &mut Vec::new(),
            None,
        );
        context.push(description.comments, &before, Anchor::Before);
        context.push(description.comments, &after, Anchor::After);
        description
            .comments
            .sort_by_key(|attached| attached.span.start);
    }
    for (members, _) in read {
        for index in members.clone() {
            let Some(read) = read_member[index] else {
                continue;
            };
            let Placed {
                inside,
                before,
                after,
            } = std::mem::take(&mut placed_in_read[read]);
            let node = member_pending(&mut side.members[index]);
            if inside.is_empty() {
                let description = describe(node, &mut Vec::new(), None);
                context.push(description.comments, &before, Anchor::Before);
                context.push(description.comments, &after, Anchor::After);
                continue;
            }
            let member_context = Context {
                tokens: &kept,
                entries: Some(&entries[read]),
                comments,
                source,
            };
            let root = Expansion {
                node,
                index: 0,
                extent: entries[read][0].extent(),
                inside,
                before,
                after,
            };
            descend_from(root, &member_context, &mut work);
        }
    }
}

/// A member as a node still to describe.
fn member_pending(member: &mut Member) -> Pending<'_> {
    match member {
        Member::Class(class) => Pending::Class(class),
        Member::LazySlot(slot) => Pending::Slot(slot),
        Member::Method(method) => Pending::Method(method),
    }
}

/// A member as a node to read.
fn member_node(member: &Member) -> Node<'_> {
    match member {
        Member::Class(class) => Node::Class(class),
        Member::LazySlot(slot) => Node::Slot(slot),
        Member::Method(method) => Node::Method(method),
    }
}

/// Every node's comments, by the node's pre-order index, for the debug
/// comparison of the two paths: the attachment changes nothing else, and
/// comparing two modules with `==` would recurse along a chain of
/// messages, so the walk takes the nodes from an explicit stack.
#[cfg(debug_assertions)]
fn attached_by_node(module: &mut Module) -> Vec<(usize, Vec<AttachedComment>)> {
    let mut found = Vec::new();
    let mut stack = vec![Pending::Module(module)];
    let mut children = Vec::new();
    let mut index = 0;
    while let Some(node) = stack.pop() {
        let description = describe(node, &mut children, None);
        if !description.comments.is_empty() {
            found.push((index, description.comments.clone()));
        }
        index += 1;
        stack.append(&mut children);
    }
    found
}

/// [`attach_clean_comments`] without the debug comparison, answering the
/// work it did, as [`attach`] does.
fn attach_clean(
    module: &mut Module,
    tokens: &[Token],
    comments: &[Comment],
    source: &str,
    exclusions: &Exclusions,
) -> usize {
    if comments.is_empty() {
        return 0;
    }
    let mut work = 0;
    let changes = Parts::from_exclusions(tokens, comments, exclusions).sorted();
    let kept = Tokens::kept(tokens, &changes);
    let placed = (0..comments.len()).collect();
    let context = Context {
        tokens: &kept,
        entries: None,
        comments,
        source,
    };
    descend(module, &context, placed, &mut work);
    work
}

/// A node's extent read from the node itself, for the clean path. On a
/// parse without an error what an expression, a block, a class, a method,
/// a superclass clause and a class side know of their own tokens starts at
/// their first token and reaches their last but at the right edge, which
/// [`widen_by_the_right_edge`] follows; a statement, a slot, a message and
/// a body know less than they span and merge their children's extents,
/// each read the same way. An expression asks no child but along its
/// right edge, which follows messages and arguments, never a receiver, so
/// no chain of messages is followed and the recursion is at most a body, a
/// statement or slot, and an expression deep. The debug comparison in
/// [`attach_clean_comments`], not this argument, is what holds it.
fn local_extent(node: Node<'_>, tokens: &Tokens, work: &mut usize) -> Option<(usize, usize)> {
    *work += 1;
    let (mut known, shape) = known_and_shape(node);
    widen_by_the_right_edge(&mut known, node, work);
    let children = match node {
        Node::Statement(statement) => {
            let (StatementKind::Return(expression) | StatementKind::Expression(expression)) =
                &statement.kind;
            local_extent(Node::Expression(expression), tokens, work)
        }
        Node::Slot(slot) => slot
            .initializer
            .as_ref()
            .and_then(|initializer| local_extent(Node::Expression(initializer), tokens, work)),
        Node::Message(message) => {
            merged_local_extents(message.arguments.iter().map(Node::Expression), tokens, work)
        }
        Node::Body(body) => {
            // Its children stand in source order, temporaries first: the
            // first and the last are its extent's ends.
            let first = body
                .temporaries
                .first()
                .map(Node::Slot)
                .or_else(|| body.statements.first().map(Node::Statement));
            let last = body
                .statements
                .last()
                .map(Node::Statement)
                .or_else(|| body.temporaries.last().map(Node::Slot));
            merged_local_extents(first.into_iter().chain(last), tokens, work)
        }
        _ => None,
    };
    extent_of(tokens, &mut Cursors::default(), known, shape, children)
}

/// Widens `node`'s `known` by what its descendants know at its right
/// edge, from its last child to that child's last child and on -- an
/// iteration, never a recursion. A node's spans can fall short of its
/// subtree there: a primary's or a unary message's type arguments stand
/// past the span of the send, the assignment or the superclass clause
/// they end (`x foo[E] bar`'s receiver ends at `foo`, `x:: y[E]` at `y`).
/// It stops at a node that closes itself -- parentheses, a block, a
/// method's body, a class side -- whose closer is the subtree's last
/// token. The walk needs none of this: it merges every child's extent.
fn widen_by_the_right_edge(known: &mut Option<Span>, node: Node<'_>, work: &mut usize) {
    let mut current = node;
    while let Some(child) = last_child(current) {
        *work += 1;
        if let (Some(span), _) = known_and_shape(child) {
            widen(known, span);
        }
        if closes_itself(child) {
            return;
        }
        current = child;
    }
}

/// The child [`describe`] appends last: on a parse without an error, the
/// child that ends last.
fn last_child(node: Node<'_>) -> Option<Node<'_>> {
    match node {
        Node::Module(module) => Some(Node::Class(&module.root_class)),
        Node::Class(class) => Some(Node::Side(
            class.class_side.as_ref().unwrap_or(&class.instance_side),
        )),
        Node::Side(side) => side
            .members
            .last()
            .map(|member| match member {
                Member::Class(class) => Node::Class(class),
                Member::LazySlot(slot) => Node::Slot(slot),
                Member::Method(method) => Node::Method(method),
            })
            .or_else(|| side.initializer_expressions.last().map(Node::Statement))
            .or_else(|| side.header_slots.last().map(Node::Slot)),
        Node::Superclass(clause) => clause
            .messages
            .last()
            .map(Node::Message)
            .or_else(|| last_argument(&clause.receiver_type_arguments))
            .or(match &clause.receiver {
                SuperclassReceiver::Parenthesized { expression, .. } => {
                    Some(Node::Expression(expression))
                }
                SuperclassReceiver::Name { .. } => None,
            }),
        Node::Slot(slot) => slot.initializer.as_ref().map(Node::Expression).or_else(|| {
            slot.type_annotation
                .as_ref()
                .map(|annotation| Node::Type(&annotation.expression))
        }),
        Node::Method(method) => Some(Node::Body(&method.body)),
        Node::Body(body) => body
            .statements
            .last()
            .map(Node::Statement)
            .or_else(|| body.temporaries.last().map(Node::Slot)),
        Node::Statement(statement) => {
            let (StatementKind::Return(expression) | StatementKind::Expression(expression)) =
                &statement.kind;
            Some(Node::Expression(expression))
        }
        Node::Expression(expression) if expression.synthesized => None,
        Node::Expression(expression) => match &expression.kind {
            ExpressionKind::Literal(Literal::Pattern(pattern)) => Some(Node::Pattern(pattern)),
            ExpressionKind::Identifier(_) | ExpressionKind::Literal(_) => {
                last_argument(&expression.type_arguments)
            }
            ExpressionKind::Send(send) => Some(Node::Message(&send.message)),
            ExpressionKind::Cascade(cascade) => {
                Some(Node::Message(cascade.rest.last().unwrap_or(&cascade.first)))
            }
            ExpressionKind::Assign { value, .. } => Some(Node::Expression(value)),
            ExpressionKind::Block(block) => Some(Node::Block(block)),
            ExpressionKind::DynamicArray { elements, .. } => elements.last().map(Node::Expression),
            ExpressionKind::Interpolation(interpolation) => interpolation
                .parts
                .iter()
                .rev()
                .find_map(|part| match part {
                    InterpolationPart::Expression(expression) => Some(Node::Expression(expression)),
                    InterpolationPart::Text { .. } => None,
                }),
            ExpressionKind::ObjectLiteral(literal) => Some(Node::Side(
                literal.class_side.as_ref().unwrap_or(&literal.body),
            )),
        },
        Node::Message(message) => message
            .arguments
            .last()
            .map(Node::Expression)
            .or_else(|| last_argument(&message.type_arguments)),
        Node::Block(block) => Some(Node::Body(&block.body)),
        Node::Type(expression) => match &expression.kind {
            TypeExpressionKind::Primary(primary) => last_argument(&primary.arguments),
            TypeExpressionKind::Term { factor, operators } => operators
                .iter()
                .rev()
                .find_map(|operator| last_argument(&operator.arguments))
                .or(Some(Node::Type(factor))),
            TypeExpressionKind::Combined { operands, .. } => operands.last().map(Node::Type),
            TypeExpressionKind::Block {
                parameters, result, ..
            } => result.as_deref().or(parameters.last()).map(Node::Type),
            TypeExpressionKind::Tuple(elements) => elements.last().map(Node::Type),
            TypeExpressionKind::Parenthesized(inner) => Some(Node::Type(inner)),
        },
        Node::Pattern(pattern) => last_pattern_child(pattern),
    }
}

/// The last of a node's type arguments, its last child.
fn last_argument(arguments: &Option<TypeArguments>) -> Option<Node<'_>> {
    arguments
        .as_ref()
        .and_then(|arguments| arguments.arguments.last())
        .map(Node::Type)
}

/// Whether `node` knows its own closer, the last token of its subtree, so
/// that nothing below it can stand further right.
fn closes_itself(node: Node<'_>) -> bool {
    match node {
        Node::Expression(expression) => !expression.parentheses.is_empty(),
        Node::Block(_) | Node::Method(_) | Node::Side(_) => true,
        // A type's and a pattern's span, which each knows, reach its last
        // token.
        Node::Type(_) | Node::Pattern(_) => true,
        _ => false,
    }
}

/// The merged [`local_extent`]s of `nodes`.
fn merged_local_extents<'tree>(
    nodes: impl Iterator<Item = Node<'tree>>,
    tokens: &Tokens,
    work: &mut usize,
) -> Option<(usize, usize)> {
    nodes
        .filter_map(|node| local_extent(node, tokens, work))
        .reduce(merge)
}

/// A commentable node not yet described: the module or one of the nodes
/// the module documentation lists.
enum Pending<'tree> {
    Module(&'tree mut Module),
    Class(&'tree mut ClassDeclaration),
    Side(&'tree mut ClassBody),
    Superclass(&'tree mut SuperclassClause),
    Slot(&'tree mut SlotDeclaration),
    Method(&'tree mut MethodDeclaration),
    Body(&'tree mut CodeBody),
    Statement(&'tree mut Statement),
    Expression(&'tree mut Expression),
    Message(&'tree mut MessageSend),
    Block(&'tree mut BlockExpression),
    Type(&'tree mut TypeExpression),
    Pattern(&'tree mut Pattern),
}

/// What the extent of a node takes beyond its known span and its
/// children.
#[derive(Clone, Copy)]
enum Shape {
    Module,
    Plain,
    /// A message's selector, whose token the tree does not record.
    Message {
        selector: SelectorShape,
        eventual: bool,
        end: u32,
    },
    /// The implicit receiver, which no token spells.
    Empty,
}

#[derive(Clone, Copy)]
enum SelectorShape {
    Unary,
    Binary,
    Keyword,
}

/// A node as [`describe`] answers it.
struct Description<'tree> {
    comments: &'tree mut Vec<AttachedComment>,
    shape: Shape,
    /// The bytes some of the node's own tokens are known to span.
    known: Option<Span>,
}

/// What the prepass collects besides counting: what decides which tokens
/// a comment is counted among, and which comments no node holds.
struct Parts<'input> {
    tokens: &'input [Token],
    comments: &'input [Comment],
    /// The delimiters of the empty parts, each holding the tokens it
    /// spans: a simultaneous section's spans its two bars.
    dropped: Vec<Span>,
    /// The spans of the selectors joined from several tokens.
    joined: Vec<Span>,
}

/// What the attachment changes in the parser's tokens before it places a
/// comment among them: the tokens it drops and the runs it joins into
/// one, each by start.
#[derive(Debug, PartialEq)]
struct Changes {
    dropped: Vec<Span>,
    joined: Vec<Span>,
}

impl<'input> Parts<'input> {
    fn new(tokens: &'input [Token], comments: &'input [Comment]) -> Parts<'input> {
        Parts {
            tokens,
            comments,
            dropped: Vec::new(),
            joined: Vec::new(),
        }
    }

    /// The dropped tokens and the joined selectors, by start.
    fn sorted(self) -> Changes {
        let mut dropped = self.dropped;
        dropped.sort_by_key(|span| span.start);
        let mut joined = self.joined;
        joined.sort_by_key(|span| span.start);
        Changes { dropped, joined }
    }

    /// Records the selector `name` at `span` as one token when it is one
    /// the parser joined from several (`is_joined_selector`).
    fn join(&mut self, name: &str, span: Span) {
        if is_joined_selector(name) {
            self.joined.push(span);
        }
    }

    /// Records the joined selectors of a message pattern and of the
    /// inference expressions of the where clause after it.
    fn join_pattern(&mut self, pattern: &MessagePattern, where_clause: Option<&WhereClause>) {
        if let MessagePattern::Binary { selector, .. } = pattern {
            self.join(&selector.name, selector.span);
        }
        for entry in where_clause.into_iter().flat_map(|clause| &clause.entries) {
            for (selector, span) in inference_selectors(&entry.inference) {
                self.join(selector, span);
            }
        }
    }

    /// Drops the tokens of an empty part's `delimiters` when no comment
    /// stands between them, and answers whether it did. A part never
    /// closed is the recovery's, and kept.
    fn drop_if_empty(&mut self, delimiters: Option<Delimiters>) -> bool {
        let Some(Delimiters {
            open,
            close: Some(close),
        }) = delimiters
        else {
            return false;
        };
        // A comment inside a delimiter -- between a simultaneous
        // section's two bars -- is one between them too.
        let first_after_open = self
            .comments
            .partition_point(|comment| comment.span.start < open.start);
        let holds_a_comment = self
            .comments
            .get(first_after_open)
            .is_some_and(|comment| comment.span.end <= close.end);
        if holds_a_comment {
            return false;
        }
        self.dropped.push(open);
        self.dropped.push(close);
        true
    }

    /// Drops the tokens of a class side without a member, `delimiters` its
    /// `( )`, when no comment stands between them -- its `:` included.
    fn drop_empty_class_side(&mut self, delimiters: Option<Delimiters>) {
        if !self.drop_if_empty(delimiters) {
            return;
        }
        // The `:` before the side's `(`.
        if let Some(Delimiters { open, .. }) = delimiters {
            let open_index = self
                .tokens
                .partition_point(|token| token.span.start < open.start);
            if let Some(colon) = open_index.checked_sub(1).map(|index| self.tokens[index])
                && colon.kind == TokenKind::Colon
            {
                self.dropped.push(colon.span);
            }
        }
    }

    /// The parts of a parse without an error, from what the parser
    /// recorded: each empty part dropped by the test the prepass applies.
    fn from_exclusions(
        tokens: &'input [Token],
        comments: &'input [Comment],
        exclusions: &Exclusions,
    ) -> Parts<'input> {
        let mut parts = Parts::new(tokens, comments);
        parts.joined.clone_from(&exclusions.joined_selectors);
        for delimiters in &exclusions.empty_bars {
            parts.drop_if_empty(Some(*delimiters));
        }
        for delimiters in &exclusions.empty_class_sides {
            parts.drop_empty_class_side(Some(*delimiters));
        }
        parts
    }
}

/// What the parser records for the attachment of a parse without an error,
/// which the walk's prepass otherwise collects: the slot sections and
/// temporaries without a declaration and the class sides without a
/// member, each in the order parsed.
/// Whether an empty part's tokens are dropped still depends on the
/// comments (`Parts::drop_if_empty`).
#[derive(Debug, Default)]
pub(crate) struct Exclusions {
    pub(crate) empty_bars: Vec<Delimiters>,
    pub(crate) empty_class_sides: Vec<Delimiters>,
    /// The spans of the binary selectors joined from several tokens,
    /// `|||` or `||>` (`r[syntax.double-bar-selector]`).
    pub(crate) joined_selectors: Vec<Span>,
}

/// Whether the binary selector `name` is one the parser joins from
/// several tokens: `||` and the special characters after it, which the
/// lexer reads apart and the printer writes as one token
/// (`r[syntax.double-bar-selector]`). The attachment counts it as one
/// token, as the printer writes it.
pub(crate) fn is_joined_selector(name: &str) -> bool {
    name.len() > 2 && name.starts_with("||")
}

/// The binary selectors of an inference expression's message forms, each
/// with its span, the expression walked along its one argument chain.
pub(crate) fn inference_selectors(
    mut expression: &InferenceExpression,
) -> impl Iterator<Item = (&str, Span)> {
    let mut found = Vec::new();
    loop {
        match expression {
            InferenceExpression::Message {
                selector,
                selector_spans,
                argument,
                ..
            } => {
                if let (Selector::Binary(name), Some(span)) = (selector, selector_spans.first()) {
                    found.push((name.as_str(), *span));
                }
                expression = argument;
            }
            InferenceExpression::Argument {
                argument: Some(argument),
                ..
            }
            | InferenceExpression::ReturnType { argument, .. } => expression = argument,
            _ => break,
        }
    }
    found.into_iter()
}

/// A commentable node read through a shared reference: what
/// [`known_and_shape`] reads, so that a node can be read without being
/// taken for its comments.
#[derive(Clone, Copy)]
enum Node<'tree> {
    Module(&'tree Module),
    Class(&'tree ClassDeclaration),
    Side(&'tree ClassBody),
    Superclass(&'tree SuperclassClause),
    Slot(&'tree SlotDeclaration),
    Method(&'tree MethodDeclaration),
    Body(&'tree CodeBody),
    Statement(&'tree Statement),
    Expression(&'tree Expression),
    Message(&'tree MessageSend),
    Block(&'tree BlockExpression),
    Type(&'tree TypeExpression),
    Pattern(&'tree Pattern),
}

impl Pending<'_> {
    fn as_node(&self) -> Node<'_> {
        match self {
            Pending::Module(module) => Node::Module(module),
            Pending::Class(class) => Node::Class(class),
            Pending::Side(side) => Node::Side(side),
            Pending::Superclass(clause) => Node::Superclass(clause),
            Pending::Slot(slot) => Node::Slot(slot),
            Pending::Method(method) => Node::Method(method),
            Pending::Body(body) => Node::Body(body),
            Pending::Statement(statement) => Node::Statement(statement),
            Pending::Expression(expression) => Node::Expression(expression),
            Pending::Message(message) => Node::Message(message),
            Pending::Block(block) => Node::Block(block),
            Pending::Type(expression) => Node::Type(expression),
            Pending::Pattern(pattern) => Node::Pattern(pattern),
        }
    }
}

/// The bytes some of `node`'s own tokens are known to span, and what its
/// extent takes beyond them and its children: the one place that says
/// what each kind of node knows of its own tokens.
fn known_and_shape(node: Node<'_>) -> (Option<Span>, Shape) {
    let mut known = None;
    let shape = match node {
        Node::Module(_) => Shape::Module,
        Node::Class(class) => {
            widen(&mut known, class.span);
            Shape::Plain
        }
        Node::Side(side) => {
            widen_delimiters(&mut known, side.delimiters);
            widen_delimiters(&mut known, side.slot_delimiters);
            Shape::Plain
        }
        Node::Superclass(clause) => {
            widen(&mut known, clause.span);
            widen_arguments(&mut known, &clause.receiver_type_arguments);
            Shape::Plain
        }
        Node::Slot(slot) => {
            widen(
                &mut known,
                Span::new(slot.span.start.min(slot.name.span.end), slot.name.span.end),
            );
            widen_annotation(&mut known, &slot.type_annotation);
            Shape::Plain
        }
        Node::Method(method) => {
            widen(&mut known, method.span);
            widen_delimiters(&mut known, method.body_delimiters);
            Shape::Plain
        }
        Node::Body(body) => {
            widen_delimiters(&mut known, body.temporaries_delimiters);
            Shape::Plain
        }
        Node::Statement(statement) => {
            if let StatementKind::Return(_) = statement.kind {
                // The `^` the statement starts at, or NewspeakNext's
                // `return`: its first byte covers the whole token, since an
                // extent is counted in the tokens a span touches
                // (`Tokens::covering`).
                let start = statement.span.start;
                widen(&mut known, Span::new(start, start.saturating_add(1)));
            }
            Shape::Plain
        }
        Node::Expression(expression) => {
            if expression.synthesized {
                Shape::Empty
            } else {
                widen(&mut known, expression.span);
                widen_arguments(&mut known, &expression.type_arguments);
                for parenthesis in expression.parentheses.iter() {
                    widen_delimiters(&mut known, Some(parenthesis.delimiters));
                }
                match &expression.kind {
                    ExpressionKind::Identifier(identifier) => widen(&mut known, identifier.span),
                    ExpressionKind::Literal(literal) => widen(&mut known, literal_span(literal)),
                    ExpressionKind::Assign { target, .. } => widen(&mut known, target.span),
                    ExpressionKind::DynamicArray { span, .. } => widen(&mut known, *span),
                    ExpressionKind::Interpolation(interpolation) => {
                        widen(&mut known, interpolation.span);
                    }
                    ExpressionKind::ObjectLiteral(literal) => widen(&mut known, literal.span),
                    ExpressionKind::Send(_)
                    | ExpressionKind::Cascade(_)
                    | ExpressionKind::Block(_) => {}
                }
                Shape::Plain
            }
        }
        Node::Message(message) => {
            widen_arguments(&mut known, &message.type_arguments);
            widen_generic_keyword(&mut known, message);
            Shape::Message {
                selector: match message.selector {
                    Selector::Unary(_) => SelectorShape::Unary,
                    Selector::Binary(_) => SelectorShape::Binary,
                    Selector::Keyword(_) => SelectorShape::Keyword,
                },
                eventual: message.eventual,
                end: message.span.end,
            }
        }
        Node::Block(block) => {
            widen(&mut known, block.span);
            widen_delimiters(&mut known, block.delimiters);
            Shape::Plain
        }
        Node::Type(expression) => {
            widen(&mut known, expression.span);
            Shape::Plain
        }
        Node::Pattern(pattern) => {
            widen(&mut known, pattern.span);
            widen_delimiters(&mut known, Some(pattern.delimiters));
            Shape::Plain
        }
    };
    (known, shape)
}

/// Describes `node` and appends its children to `children` in the order
/// the prepass numbers them (the last appended is numbered first); given
/// `parts`, records the empty parts and the patterns' tuples the node
/// carries. The one place that says what each kind of node is made of:
/// the prepass and the descent both read it, so that the descent finds a
/// child at the index the prepass gave it.
fn describe<'tree>(
    node: Pending<'tree>,
    children: &mut Vec<Pending<'tree>>,
    parts: Option<&mut Parts<'_>>,
) -> Description<'tree> {
    let (known, shape) = known_and_shape(node.as_node());
    let comments = match node {
        Pending::Module(module) => {
            children.push(Pending::Class(&mut module.root_class));
            &mut module.comments
        }
        Pending::Class(class) => describe_class(class, children, parts),
        Pending::Side(side) => describe_side(side, children, parts),
        Pending::Superclass(clause) => {
            if let SuperclassReceiver::Parenthesized { expression, .. } = &mut clause.receiver {
                children.push(Pending::Expression(expression));
            }
            push_arguments(&mut clause.receiver_type_arguments, children);
            children.extend(clause.messages.iter_mut().map(Pending::Message));
            &mut clause.comments
        }
        Pending::Slot(slot) => {
            push_annotation(&mut slot.type_annotation, children);
            if let Some(initializer) = &mut slot.initializer {
                children.push(Pending::Expression(initializer));
            }
            &mut slot.comments
        }
        Pending::Method(method) => {
            let MethodDeclaration {
                pattern,
                return_type,
                where_clause,
                body,
                comments,
                ..
            } = method;
            if let Some(parts) = parts {
                parts.join_pattern(pattern, where_clause.as_ref());
            }
            push_pattern(pattern, children);
            push_annotation(return_type, children);
            push_where_clause(where_clause, children);
            children.push(Pending::Body(body));
            comments
        }
        Pending::Body(body) => {
            if body.temporaries.is_empty()
                && let Some(parts) = parts
            {
                parts.drop_if_empty(body.temporaries_delimiters);
            }
            children.extend(body.temporaries.iter_mut().map(Pending::Slot));
            children.extend(body.statements.iter_mut().map(Pending::Statement));
            &mut body.comments
        }
        Pending::Statement(statement) => {
            let (StatementKind::Return(expression) | StatementKind::Expression(expression)) =
                &mut statement.kind;
            children.push(Pending::Expression(expression));
            &mut statement.comments
        }
        Pending::Expression(expression) => describe_expression(expression, children),
        Pending::Message(message) => {
            if let (Some(parts), Selector::Binary(name), Some(span)) =
                (parts, &message.selector, message.selector_spans.first())
            {
                parts.join(name, *span);
            }
            push_arguments(&mut message.type_arguments, children);
            children.extend(message.arguments.iter_mut().map(Pending::Expression));
            &mut message.comments
        }
        Pending::Block(block) => {
            for parameter in &mut block.parameters {
                push_annotation(&mut parameter.type_annotation, children);
            }
            children.push(Pending::Body(&mut block.body));
            &mut block.comments
        }
        Pending::Type(expression) => describe_type(expression, children),
        Pending::Pattern(pattern) => describe_pattern(pattern, children),
    };
    Description {
        comments,
        shape,
        known,
    }
}

fn describe_class<'tree>(
    class: &'tree mut ClassDeclaration,
    children: &mut Vec<Pending<'tree>>,
    parts: Option<&mut Parts<'_>>,
) -> &'tree mut Vec<AttachedComment> {
    let ClassDeclaration {
        type_parameters,
        factory,
        factory_return_type,
        factory_where_clause,
        superclass,
        mixin_applications,
        instance_side,
        class_side,
        comments,
        ..
    } = class;
    if let Some(parts) = parts {
        if let Some(pattern) = factory.as_ref() {
            parts.join_pattern(pattern, factory_where_clause.as_ref());
        }
        if let Some(side) = class_side.as_ref()
            && side.members.is_empty()
        {
            parts.drop_empty_class_side(side.delimiters);
        }
    }
    push_type_parameters(type_parameters, children);
    if let Some(pattern) = factory {
        push_pattern(pattern, children);
    }
    push_annotation(factory_return_type, children);
    push_where_clause(factory_where_clause, children);
    if let Some(clause) = superclass {
        children.push(Pending::Superclass(clause));
    }
    children.extend(mixin_applications.iter_mut().map(Pending::Superclass));
    children.push(Pending::Side(instance_side));
    if let Some(side) = class_side {
        children.push(Pending::Side(side));
    }
    comments
}

fn describe_side<'tree>(
    side: &'tree mut ClassBody,
    children: &mut Vec<Pending<'tree>>,
    parts: Option<&mut Parts<'_>>,
) -> &'tree mut Vec<AttachedComment> {
    let ClassBody {
        header_slots,
        initializer_expressions,
        members,
        slot_delimiters,
        comments,
        ..
    } = side;
    if header_slots.is_empty()
        && let Some(parts) = parts
    {
        parts.drop_if_empty(*slot_delimiters);
    }
    children.extend(header_slots.iter_mut().map(Pending::Slot));
    children.extend(initializer_expressions.iter_mut().map(Pending::Statement));
    children.extend(members.iter_mut().map(|member| match member {
        Member::Class(class) => Pending::Class(class),
        Member::LazySlot(slot) => Pending::Slot(slot),
        Member::Method(method) => Pending::Method(method),
    }));
    comments
}

fn describe_expression<'tree>(
    expression: &'tree mut Expression,
    children: &mut Vec<Pending<'tree>>,
) -> &'tree mut Vec<AttachedComment> {
    let Expression {
        kind,
        type_arguments,
        synthesized,
        comments,
        ..
    } = expression;
    if *synthesized {
        return comments;
    }
    // A name's type arguments, after the shape, which has no child then.
    push_arguments(type_arguments, children);
    match kind {
        ExpressionKind::Identifier(_) => {}
        ExpressionKind::Literal(Literal::Pattern(pattern)) => {
            children.push(Pending::Pattern(pattern));
        }
        ExpressionKind::Literal(_) => {}
        ExpressionKind::Send(send) => {
            let Send {
                receiver, message, ..
            } = &mut **send;
            children.push(Pending::Expression(receiver));
            children.push(Pending::Message(message));
        }
        ExpressionKind::Cascade(cascade) => {
            let Cascade {
                receiver,
                first,
                rest,
                ..
            } = &mut **cascade;
            children.push(Pending::Expression(receiver));
            children.push(Pending::Message(first));
            children.extend(rest.iter_mut().map(Pending::Message));
        }
        ExpressionKind::Assign { value, .. } => children.push(Pending::Expression(value)),
        ExpressionKind::Block(block) => children.push(Pending::Block(block)),
        ExpressionKind::DynamicArray { elements, .. } => {
            children.extend(elements.iter_mut().map(Pending::Expression));
        }
        ExpressionKind::Interpolation(interpolation) => {
            children.extend(
                interpolation
                    .parts
                    .iter_mut()
                    .filter_map(|part| match part {
                        InterpolationPart::Expression(expression) => {
                            Some(Pending::Expression(expression))
                        }
                        InterpolationPart::Text { .. } => None,
                    }),
            );
        }
        ExpressionKind::ObjectLiteral(literal) => {
            let ObjectLiteral {
                superclass,
                mixin_applications,
                body,
                class_side,
                ..
            } = &mut **literal;
            children.extend(superclass.as_mut().map(Pending::Superclass));
            children.extend(mixin_applications.iter_mut().map(Pending::Superclass));
            children.push(Pending::Side(body));
            children.extend(class_side.as_mut().map(Pending::Side));
        }
    }
    comments
}

/// A pattern's children, in source order: its nested patterns and its
/// tuples.
fn describe_pattern<'tree>(
    pattern: &'tree mut Pattern,
    children: &mut Vec<Pending<'tree>>,
) -> &'tree mut Vec<AttachedComment> {
    let Pattern { body, comments, .. } = pattern;
    match body {
        PatternBody::Literal(PatternLiteral::Tuple(tuple)) => {
            children.push(Pending::Expression(tuple));
        }
        PatternBody::Wildcard(_) | PatternBody::Literal(_) => {}
        PatternBody::Keywords(keywords) => {
            for keyword in keywords {
                match &mut keyword.value {
                    Some(PatternValue::Literal(PatternLiteral::Tuple(tuple))) => {
                        children.push(Pending::Expression(tuple));
                    }
                    Some(PatternValue::Nested(nested)) => children.push(Pending::Pattern(nested)),
                    Some(
                        PatternValue::Wildcard(_)
                        | PatternValue::Binding(_)
                        | PatternValue::Literal(_),
                    )
                    | None => {}
                }
            }
        }
    }
    comments
}

/// A pattern's last child, the one [`describe_pattern`] appends last.
fn last_pattern_child(pattern: &Pattern) -> Option<Node<'_>> {
    fn child(value: &PatternValue) -> Option<Node<'_>> {
        match value {
            PatternValue::Literal(PatternLiteral::Tuple(tuple)) => Some(Node::Expression(tuple)),
            PatternValue::Nested(nested) => Some(Node::Pattern(nested)),
            _ => None,
        }
    }
    match &pattern.body {
        PatternBody::Literal(PatternLiteral::Tuple(tuple)) => Some(Node::Expression(tuple)),
        PatternBody::Wildcard(_) | PatternBody::Literal(_) => None,
        PatternBody::Keywords(keywords) => keywords
            .iter()
            .rev()
            .find_map(|keyword| keyword.value.as_ref().and_then(child)),
    }
}

/// A type expression's children, in source order.
fn describe_type<'tree>(
    expression: &'tree mut TypeExpression,
    children: &mut Vec<Pending<'tree>>,
) -> &'tree mut Vec<AttachedComment> {
    let TypeExpression { kind, comments, .. } = expression;
    match kind {
        TypeExpressionKind::Primary(primary) => push_arguments(&mut primary.arguments, children),
        TypeExpressionKind::Term { factor, operators } => {
            children.push(Pending::Type(factor));
            for operator in operators {
                push_arguments(&mut operator.arguments, children);
            }
        }
        TypeExpressionKind::Combined { operands, .. } => {
            children.extend(operands.iter_mut().map(Pending::Type));
        }
        TypeExpressionKind::Block {
            parameters, result, ..
        } => {
            children.extend(parameters.iter_mut().map(Pending::Type));
            if let Some(result) = result {
                children.push(Pending::Type(result));
            }
        }
        TypeExpressionKind::Tuple(elements) => {
            children.extend(elements.iter_mut().map(Pending::Type))
        }
        TypeExpressionKind::Parenthesized(inner) => children.push(Pending::Type(inner)),
    }
    comments
}

/// The type expressions of `arguments`, each a child.
fn push_arguments<'tree>(
    arguments: &'tree mut Option<TypeArguments>,
    children: &mut Vec<Pending<'tree>>,
) {
    if let Some(arguments) = arguments {
        children.extend(arguments.arguments.iter_mut().map(Pending::Type));
    }
}

fn push_annotation<'tree>(
    annotation: &'tree mut Option<TypeAnnotation>,
    children: &mut Vec<Pending<'tree>>,
) {
    if let Some(annotation) = annotation {
        children.push(Pending::Type(&mut annotation.expression));
    }
}

/// A message pattern's children: a generic keyword's type arguments, then
/// each parameter's type.
fn push_pattern<'tree>(pattern: &'tree mut MessagePattern, children: &mut Vec<Pending<'tree>>) {
    match pattern {
        MessagePattern::Unary { .. } => {}
        MessagePattern::Binary { parameter, .. } => {
            push_annotation(&mut parameter.type_annotation, children);
        }
        MessagePattern::Keyword {
            parts,
            type_arguments,
        } => {
            push_arguments(type_arguments, children);
            for part in parts {
                push_annotation(&mut part.parameter.type_annotation, children);
            }
        }
    }
}

/// The bounds of a class's type parameters.
fn push_type_parameters<'tree>(
    parameters: &'tree mut Option<TypeParameters>,
    children: &mut Vec<Pending<'tree>>,
) {
    if let Some(parameters) = parameters {
        children.extend(
            parameters
                .parameters
                .iter_mut()
                .filter_map(|parameter| parameter.bound.as_mut().map(Pending::Type)),
        );
    }
}

/// The bounds of a where clause's entries.
fn push_where_clause<'tree>(
    clause: &'tree mut Option<WhereClause>,
    children: &mut Vec<Pending<'tree>>,
) {
    if let Some(clause) = clause {
        children.extend(
            clause
                .entries
                .iter_mut()
                .filter_map(|entry| entry.bound.as_mut().map(Pending::Type)),
        );
    }
}

/// What [`measure`] needs of a commentable node, recorded by the prepass in
/// the order of the entries.
#[derive(Clone, Copy)]
struct Record {
    known: Option<Span>,
    shape: Shape,
    /// The index of the node's parent, [`NO_PARENT`] for the module.
    parent: usize,
}

/// Records every commentable node, and the empty parts and the patterns'
/// tuples. The extents depend on the empty parts, which are known only
/// once the walk is over; the records keep what measuring an extent needs
/// of each node until then.
fn prepass(module: &mut Module, parts: &mut Parts<'_>, work: &mut usize) -> Vec<Record> {
    // A module has about as many commentable nodes as tokens; reserving
    // that spares the records' growth its copies.
    let capacity = parts.tokens.len();
    prepass_from(Pending::Module(module), capacity, parts, work)
}

/// [`prepass`] over the subtree of `root`, `capacity` records reserved.
fn prepass_from(
    root: Pending<'_>,
    capacity: usize,
    parts: &mut Parts<'_>,
    work: &mut usize,
) -> Vec<Record> {
    let mut records = Vec::with_capacity(capacity);
    let mut stack = vec![(root, NO_PARENT)];
    let mut children = Vec::new();
    while let Some((node, parent)) = stack.pop() {
        let index = records.len();
        let Description { shape, known, .. } = describe(node, &mut children, Some(&mut *parts));
        records.push(Record {
            known,
            shape,
            parent,
        });
        stack.extend(children.drain(..).map(|child| (child, index)));
    }
    *work += records.len();
    records
}

/// A commentable node's extent and the size of its subtree, itself
/// included. The entries stand in the order the prepass visits the nodes --
/// a node, then its children's subtrees, the last appended child's first --
/// so that a node's children follow from its index and their sizes.
#[derive(Clone, Copy)]
struct Entry {
    first: u32,
    last: u32,
    size: u32,
}

/// The `first` of a node without a token. No token has this index: a
/// source is at most `u32::MAX` bytes and a kept token at least one.
const NO_TOKEN: u32 = u32::MAX;

/// The parent of the module.
const NO_PARENT: usize = usize::MAX;

impl Entry {
    const EMPTY: Entry = Entry {
        first: NO_TOKEN,
        last: NO_TOKEN,
        size: 0,
    };

    fn extent(self) -> Option<(usize, usize)> {
        (self.first != NO_TOKEN).then_some((self.first as usize, self.last as usize))
    }

    fn widen(&mut self, extent: (usize, usize)) {
        let (first, last) = self.extent().map_or(extent, |known| merge(known, extent));
        self.first = index_word(first);
        self.last = index_word(last);
    }
}

/// `index` as an entry stores it; every token index fits (see
/// [`NO_TOKEN`]).
fn index_word(index: usize) -> u32 {
    debug_assert!(index < NO_TOKEN as usize);
    u32::try_from(index).unwrap_or(NO_TOKEN - 1)
}

/// Every commentable node's extent, by the rules the module documentation
/// gives, from the prepass's `records`: one loop from the last index down.
/// A node's descendants follow it in the entries, so its children are
/// finished when it is reached, each having merged its extent and added its
/// size into the node's entry.
fn measure(records: &[Record], tokens: &Tokens, work: &mut usize) -> Vec<Entry> {
    let mut entries = vec![
        Entry {
            size: 1,
            ..Entry::EMPTY
        };
        records.len()
    ];
    let mut cursors = Cursors::default();
    for (index, record) in records.iter().enumerate().rev() {
        let children_extent = entries[index].extent();
        let mut entry = Entry {
            size: entries[index].size,
            ..Entry::EMPTY
        };
        let extent = extent_of(
            tokens,
            &mut cursors,
            record.known,
            record.shape,
            children_extent,
        );
        if let Some(extent) = extent {
            entry.widen(extent);
        }
        entries[index] = entry;
        if record.parent != NO_PARENT {
            let parent = &mut entries[record.parent];
            parent.size += entry.size;
            if let Some(extent) = extent {
                parent.widen(extent);
            }
        }
    }
    debug_assert_eq!(
        entries.first().map_or(0, |module| module.size as usize),
        records.len()
    );
    *work += entries.len();
    entries
}

/// Where each of [`extent_of`]'s searches found its token last. The loop
/// takes the nodes in roughly descending source order, so the next answer
/// lies near the last one, and a search from there costs the logarithm of
/// the distance rather than of the module's tokens.
#[derive(Default)]
struct Cursors {
    first: usize,
    past: usize,
    lead: usize,
}

/// `slice.partition_point(predicate)`, searched from `from` outwards: by
/// steps of 1, 2, 4, ... towards the answer, then by halves within the last
/// step. Like `partition_point`, it requires `slice` partitioned by
/// `predicate`.
fn partition_point_near<Item>(
    slice: &[Item],
    from: usize,
    predicate: impl Fn(&Item) -> bool,
) -> usize {
    let from = from.min(slice.len());
    let (low, high) = if slice.get(from).is_some_and(&predicate) {
        // The answer lies after `from`.
        let mut low = from + 1;
        let mut step = 1;
        loop {
            let probe = low + step - 1;
            match slice.get(probe) {
                Some(item) if predicate(item) => {
                    low = probe + 1;
                    step *= 2;
                }
                Some(_) => break (low, probe),
                None => break (low, slice.len()),
            }
        }
    } else {
        // The answer lies at `from` or before it.
        let mut high = from;
        let mut step = 1;
        loop {
            let Some(probe) = high.checked_sub(step) else {
                break (0, high);
            };
            if predicate(&slice[probe]) {
                break (probe + 1, high);
            }
            high = probe;
            step *= 2;
        }
    };
    low + slice[low..high].partition_point(predicate)
}

/// A node's extent from its known span, its shape and its children's
/// merged extent.
fn extent_of(
    tokens: &Tokens,
    cursors: &mut Cursors,
    known: Option<Span>,
    shape: Shape,
    children: Option<(usize, usize)>,
) -> Option<(usize, usize)> {
    let mut extent = known
        .and_then(|known| tokens.covering_near(known, cursors))
        .into_iter()
        .chain(children)
        .reduce(merge);
    match shape {
        Shape::Module => extent = tokens.len().checked_sub(1).map(|last| (0, last)),
        Shape::Plain => {}
        Shape::Empty => extent = None,
        Shape::Message {
            selector,
            eventual,
            end,
        } => {
            let lead = match selector {
                SelectorShape::Unary => {
                    cursors.lead =
                        partition_point_near(&tokens.starts, cursors.lead, |start| *start < end);
                    cursors.lead.checked_sub(1)
                }
                SelectorShape::Binary | SelectorShape::Keyword => {
                    children.and_then(|(first, _)| first.checked_sub(1))
                }
            };
            if let Some(lead) = lead {
                let first = if eventual {
                    lead.saturating_sub(1)
                } else {
                    lead
                };
                extent = Some(extent.map_or((first, lead), |extent| merge(extent, (first, lead))));
            }
        }
    }
    extent
}

/// What the descent reads.
struct Context<'input> {
    tokens: &'input Tokens,
    /// The walk's extents, in pre-order; `None` on the clean path, which
    /// reads each child's extent from the child (`local_extent`).
    entries: Option<&'input [Entry]>,
    comments: &'input [Comment],
    source: &'input str,
}

/// A node to expand, the comments inside it, and the comments its parent
/// placed before and after it -- kept with it so that its `comments` end
/// up in source order: before, its own, after.
struct Expansion<'tree> {
    node: Pending<'tree>,
    index: usize,
    /// The node's extent, which its `Inner` counts start from.
    extent: Option<(usize, usize)>,
    inside: Vec<usize>,
    before: Vec<usize>,
    after: Vec<usize>,
}

/// A child with a token, as its parent's expansion sees it: its extent,
/// its entry's index and its position among the children `describe`
/// appended.
#[derive(Clone, Copy)]
struct Child {
    first: usize,
    last: usize,
    index: usize,
    position: usize,
}

/// What a holder's expansion decided for one child.
#[derive(Default)]
struct Placed {
    inside: Vec<usize>,
    before: Vec<usize>,
    after: Vec<usize>,
}

/// Where one comment goes, as its holder's expansion decides it; a slot
/// is a child's index into the holder's sorted children.
enum Target {
    Inside(usize),
    Before(usize),
    After(usize),
    /// Rule 4: `Inner` on the holder, the comment standing before the
    /// token at this index, as [`OwnTokens::before`] counts it.
    Inner(usize),
}

#[derive(Clone, Copy)]
enum Neighbour {
    Child(usize),
    Token(usize),
}

/// Places every comment of `placed` from the module down, expanding a node
/// only when a comment lies inside it.
fn descend(module: &mut Module, context: &Context<'_>, placed: Vec<usize>, work: &mut usize) {
    let root = Expansion {
        node: Pending::Module(module),
        index: 0,
        extent: context.tokens.len().checked_sub(1).map(|last| (0, last)),
        inside: placed,
        before: Vec::new(),
        after: Vec::new(),
    };
    descend_from(root, context, work);
}

/// [`descend`] from `root`, whose `index` names its entry in the context's.
fn descend_from(root: Expansion<'_>, context: &Context<'_>, work: &mut usize) {
    let mut expansions = vec![root];
    // Held across the expansions, so that one allocates only the comment
    // lists it fills for its children.
    let mut declared = Vec::new();
    let mut slots: Vec<Option<Pending<'_>>> = Vec::new();
    let mut indices = Vec::new();
    let mut children = Vec::new();
    let mut decided: Vec<Placed> = Vec::new();
    let mut scratch = Vec::new();
    while let Some(Expansion {
        node,
        index,
        extent,
        inside,
        before,
        after,
    }) = expansions.pop()
    {
        let description = describe(node, &mut declared, None);
        context.children(index, &declared, &mut indices, &mut children, work);
        *work += 1 + declared.len() + inside.len();
        decided.clear();
        decided.resize_with(children.len(), Placed::default);
        let mut own_tokens = None;
        context.push(description.comments, &before, Anchor::Before);
        for comment in inside {
            match context.place(&children, comment) {
                Target::Inside(slot) => decided[slot].inside.push(comment),
                Target::Before(slot) => decided[slot].before.push(comment),
                Target::After(slot) => decided[slot].after.push(comment),
                Target::Inner(gap) => {
                    let first = extent.map_or(0, |(first, _)| first);
                    let own_tokens =
                        own_tokens.get_or_insert_with(|| OwnTokens::new(context, first, &children));
                    let anchor = Anchor::Inner(own_tokens.before(gap));
                    context.push(description.comments, &[comment], anchor);
                }
            }
        }
        context.push(description.comments, &after, Anchor::After);
        slots.clear();
        slots.extend(declared.drain(..).map(Some));
        for (child, decided) in children.iter().zip(decided.drain(..)) {
            let Placed {
                inside,
                before,
                after,
            } = decided;
            if inside.is_empty() && before.is_empty() && after.is_empty() {
                continue;
            }
            let Some(node) = slots[child.position].take() else {
                continue;
            };
            if inside.is_empty() {
                let description = describe(node, &mut scratch, None);
                *work += 1 + scratch.len();
                scratch.clear();
                context.push(description.comments, &before, Anchor::Before);
                context.push(description.comments, &after, Anchor::After);
            } else {
                expansions.push(Expansion {
                    node,
                    index: child.index,
                    extent: Some((child.first, child.last)),
                    inside,
                    before,
                    after,
                });
            }
        }
    }
}

/// Fills `indices` with the entry indices of the `count` children of the
/// node at `index`, in the order `describe` appends them.
fn child_indices(entries: &[Entry], index: usize, count: usize, indices: &mut Vec<usize>) {
    indices.clear();
    indices.resize(count, 0);
    let mut next = index + 1;
    for position in (0..count).rev() {
        indices[position] = next;
        next += entries[next].size as usize;
    }
    debug_assert_eq!(next, index + entries[index].size as usize);
}

impl Context<'_> {
    /// Fills `children` with the `declared` children of the node at
    /// `index` that have a token, by first token, `indices` the buffer for
    /// their entries on the walk. Listed last-appended first before the
    /// stable sort, as the reference lists them, so that children a
    /// recovery made to start at the same token keep the reference's
    /// order.
    fn children(
        &self,
        index: usize,
        declared: &[Pending<'_>],
        indices: &mut Vec<usize>,
        children: &mut Vec<Child>,
        work: &mut usize,
    ) {
        let count = declared.len();
        children.clear();
        match self.entries {
            Some(entries) => {
                child_indices(entries, index, count, indices);
                children.extend((0..count).rev().filter_map(|position| {
                    let index = indices[position];
                    entries[index].extent().map(|(first, last)| Child {
                        first,
                        last,
                        index,
                        position,
                    })
                }));
            }
            None => {
                children.extend((0..count).rev().filter_map(|position| {
                    local_extent(declared[position].as_node(), self.tokens, work).map(
                        |(first, last)| Child {
                            first,
                            last,
                            // The clean path has no entries to index.
                            index: usize::MAX,
                            position,
                        },
                    )
                }));
            }
        }
        children.sort_by_key(|child| child.first);
    }

    /// Where the comment at `comment` goes among a holder's `children`, by
    /// rules 1 to 4.
    fn place(&self, children: &[Child], comment: usize) -> Target {
        let span = self.comments[comment].span;
        let tokens = self.tokens;
        // The comment stands before token `gap`, after token `gap - 1`.
        let gap = tokens.starts.partition_point(|start| *start < span.start);
        let around = children.partition_point(|child| child.first < gap);
        if let Some(slot) = around.checked_sub(1)
            && gap <= children[slot].last
        {
            return Target::Inside(slot);
        }
        let ending_at = |token: usize| {
            children
                .partition_point(|child| child.first <= token)
                .checked_sub(1)
                .filter(|slot| children[*slot].last == token)
        };
        let previous = gap.checked_sub(1).map(|index| match ending_at(index) {
            Some(slot) => Neighbour::Child(slot),
            None if matches!(tokens.kinds[index], TokenKind::Dot | TokenKind::Semicolon) => index
                .checked_sub(1)
                .and_then(ending_at)
                .map_or(Neighbour::Token(index), Neighbour::Child),
            None => Neighbour::Token(index),
        });
        let next = (gap < tokens.len()).then(|| match children.get(around) {
            Some(child) if child.first == gap => Neighbour::Child(around),
            _ => Neighbour::Token(gap),
        });
        let line_break_before = gap.checked_sub(1).is_some_and(|index| {
            self.source
                .get(tokens.ends[index] as usize..span.start as usize)
                .is_some_and(|between| between.contains(['\n', '\r']))
        });
        let next_closes = matches!(
            next,
            Some(Neighbour::Token(index)) if closes(tokens.kinds[index])
        );
        match (previous, next) {
            (Some(Neighbour::Child(slot)), _) if !line_break_before => Target::After(slot),
            (_, Some(Neighbour::Child(slot))) => Target::Before(slot),
            (Some(Neighbour::Child(slot)), _) if !next_closes => Target::After(slot),
            _ => Target::Inner(gap),
        }
    }

    /// Pushes each of `comments` onto `target` at `anchor`.
    fn push(&self, target: &mut Vec<AttachedComment>, comments: &[usize], anchor: Anchor) {
        for comment in comments {
            target.push(attached(
                self.comments[*comment],
                anchor,
                placement(self.comments, *comment, self.source),
                self.source,
            ));
        }
    }
}

/// How many of a holder's own tokens stand before a gap: its tokens from
/// its first on, less each child's that ends before the gap and the `.`
/// after such a child when the `.` too stands before the gap. Built once
/// per holder with an `Inner` comment, so that counting for each of them
/// is two searches, not a walk over every child: a holder of many children
/// with a comment between each two would otherwise cost their product.
struct OwnTokens {
    first: usize,
    /// The children's last tokens, ascending.
    lasts: Vec<usize>,
    /// `tokens[count]`: the tokens of the first `count` children by last.
    tokens: Vec<usize>,
    /// `periods[count]`: how many of the first `count` have a `.` after.
    periods: Vec<usize>,
}

impl OwnTokens {
    fn new(context: &Context<'_>, first: usize, children: &[Child]) -> OwnTokens {
        let mut by_last = children.to_vec();
        by_last.sort_by_key(|child| child.last);
        let mut tokens = vec![0];
        let mut periods = vec![0];
        for child in &by_last {
            let period = context.tokens.kinds.get(child.last + 1) == Some(&TokenKind::Dot);
            tokens.push(tokens[tokens.len() - 1] + child.last - child.first + 1);
            periods.push(periods[periods.len() - 1] + usize::from(period));
        }
        OwnTokens {
            first,
            lasts: by_last.iter().map(|child| child.last).collect(),
            tokens,
            periods,
        }
    }

    fn before(&self, gap: usize) -> u32 {
        let ended = self.lasts.partition_point(|last| *last < gap);
        // A child ending right before the gap has its `.`, if any, at the
        // gap or after it: that `.` is not before the comment.
        let ended_earlier = self.lasts.partition_point(|last| last + 1 < gap);
        let not_counted = self.tokens[ended] + self.periods[ended_earlier];
        let own = gap.saturating_sub(self.first).saturating_sub(not_counted);
        u32::try_from(own).unwrap_or(u32::MAX)
    }
}

/// The tokens a comment is placed among: the parser's, without the end of
/// input and without an empty part's.
struct Tokens {
    starts: Vec<u32>,
    ends: Vec<u32>,
    kinds: Vec<TokenKind>,
}

impl Tokens {
    /// The parser's `tokens` without the end of input and without those
    /// `changes` drops, each run of tokens a joined selector of `changes`
    /// spans one binary selector, as the printer writes it.
    fn kept(tokens: &[Token], changes: &Changes) -> Tokens {
        let mut kept = Tokens {
            starts: Vec::with_capacity(tokens.len()),
            ends: Vec::with_capacity(tokens.len()),
            kinds: Vec::with_capacity(tokens.len()),
        };
        let mut joined_until = 0;
        for token in tokens {
            // The dropped spans lie apart, sorted by start: the last that
            // starts at the token or before it is the one that may hold it.
            let dropped_before = changes
                .dropped
                .partition_point(|span| span.start <= token.span.start);
            let is_dropped = dropped_before
                .checked_sub(1)
                .is_some_and(|index| token.span.end <= changes.dropped[index].end);
            if token.kind == TokenKind::EndOfInput || token.span.start < joined_until || is_dropped
            {
                continue;
            }
            let joined = changes
                .joined
                .binary_search_by_key(&token.span.start, |span| span.start)
                .ok()
                .map(|index| changes.joined[index])
                .filter(|span| span.end > token.span.end);
            match joined {
                Some(span) => {
                    joined_until = span.end;
                    kept.starts.push(span.start);
                    kept.ends.push(span.end);
                    kept.kinds.push(TokenKind::BinarySelector);
                }
                None => {
                    kept.starts.push(token.span.start);
                    kept.ends.push(token.span.end);
                    kept.kinds.push(token.kind);
                }
            }
        }
        kept
    }

    fn len(&self) -> usize {
        self.starts.len()
    }

    /// The first and the last token overlapping `span`, as the reference
    /// measures them.
    #[cfg(test)]
    fn covering(&self, span: Span) -> Option<(usize, usize)> {
        if span.start >= span.end {
            return None;
        }
        let first = self.ends.partition_point(|end| *end <= span.start);
        let past = self.starts.partition_point(|start| *start < span.end);
        (first < past).then(|| (first, past - 1))
    }

    /// [`Tokens::covering`], each search started where `cursors` left it.
    fn covering_near(&self, span: Span, cursors: &mut Cursors) -> Option<(usize, usize)> {
        if span.start >= span.end {
            return None;
        }
        cursors.first = partition_point_near(&self.ends, cursors.first, |end| *end <= span.start);
        cursors.past = partition_point_near(&self.starts, cursors.past, |start| *start < span.end);
        (cursors.first < cursors.past).then(|| (cursors.first, cursors.past - 1))
    }
}

/// Whether a token of this kind closes the node it stands in: what stands
/// before it on its own lines dangles in the node.
fn closes(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::Bar
            | TokenKind::DoubleBar
    )
}

fn merge(first: (usize, usize), second: (usize, usize)) -> (usize, usize) {
    (first.0.min(second.0), first.1.max(second.1))
}

fn widen(known: &mut Option<Span>, span: Span) {
    if span.start < span.end {
        *known = Some(known.map_or(span, |known| known.merge(span)));
    }
}

fn widen_annotation(known: &mut Option<Span>, annotation: &Option<TypeAnnotation>) {
    if let Some(annotation) = annotation {
        widen(known, annotation.span);
    }
}

fn widen_arguments(known: &mut Option<Span>, arguments: &Option<TypeArguments>) {
    if let Some(arguments) = arguments {
        widen(known, arguments.span);
    }
}

/// A generic keyword's name, which stands before the type arguments that
/// are the message's first children: the extent of a keyword message
/// otherwise starts at the token before its first child.
fn widen_generic_keyword(known: &mut Option<Span>, message: &MessageSend) {
    if let (Selector::Keyword(_), Some(_), Some(first)) = (
        &message.selector,
        &message.type_arguments,
        message.selector_spans.first(),
    ) {
        widen(known, *first);
    }
}

fn widen_delimiters(known: &mut Option<Span>, delimiters: Option<Delimiters>) {
    if let Some(delimiters) = delimiters {
        widen(known, delimiters.open);
        if let Some(close) = delimiters.close {
            widen(known, close);
        }
    }
}

fn literal_span(literal: &Literal) -> Span {
    match literal {
        Literal::Integer { span, .. }
        | Literal::Float { span, .. }
        | Literal::String { span, .. }
        | Literal::Symbol { span, .. }
        | Literal::Boolean { span, .. }
        | Literal::Nil { span } => *span,
        Literal::Pattern(pattern) => pattern.span,
    }
}

/// `comment` as the tree keeps it, at `anchor`.
fn attached(
    comment: Comment,
    anchor: Anchor,
    placement: Placement,
    source: &str,
) -> AttachedComment {
    let start = comment.span.start as usize;
    let text = comment.span.text(source);
    let lines = lines(text)
        .map(|line| match comment.kind {
            CommentKind::Line => {
                let line = line.trim_start();
                line.strip_prefix("///")
                    .unwrap_or(line)
                    .trim_end()
                    .to_string()
            }
            CommentKind::Block => line.trim_end().to_string(),
        })
        .collect();
    let line_start = source[..start]
        .rfind(['\n', '\r'])
        .map_or(0, |index| index + 1);
    let column = match comment.kind {
        CommentKind::Line => 0,
        CommentKind::Block => {
            u32::try_from(source[line_start..start].chars().count()).unwrap_or(u32::MAX)
        }
    };
    AttachedComment {
        kind: comment.kind,
        lines,
        column,
        anchor,
        placement,
        span: comment.span,
    }
}

/// Where the comment at `index` of `comments` stands on its line. The
/// comments beside it on the line count as nothing, so that comments
/// written side by side on their own line are all `OwnLine`, and side by
/// side after code all `EndOfLine`.
fn placement(comments: &[Comment], index: usize, source: &str) -> Placement {
    let on_one_line = |gap: &str| !gap.contains(['\n', '\r']) && gap.trim().is_empty();
    let mut run_start = comments[index].span.start as usize;
    for previous in comments[..index].iter().rev() {
        match source.get(previous.span.end as usize..run_start) {
            Some(gap) if on_one_line(gap) => run_start = previous.span.start as usize,
            _ => break,
        }
    }
    let mut run_end = comments[index].span.end as usize;
    for next in &comments[index + 1..] {
        match source.get(run_end..next.span.start as usize) {
            Some(gap) if on_one_line(gap) => run_end = next.span.end as usize,
            _ => break,
        }
    }
    if starts_its_line(source, run_start) {
        Placement::OwnLine
    } else if source[run_end..]
        .chars()
        .take_while(|character| *character != '\n' && *character != '\r')
        .all(char::is_whitespace)
    {
        Placement::EndOfLine
    } else {
        Placement::Inline
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Every `.ns` file under `directory`, at any depth.
    fn sources_under(directory: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources_under(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                found.push(path);
            }
        }
    }

    pub(super) fn every_source() -> Vec<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        for directory in [
            "corpus/modules",
            "goldens",
            "benchmarks",
            "crates/ns-runtime/core-library",
        ] {
            sources_under(&root.join(directory), &mut found);
        }
        found.sort();
        assert!(found.len() > 300, "too few sources: {}", found.len());
        found
    }

    /// `source` lexed and parsed as `parse_for_editor` does, nothing
    /// attached: the module, the parser's tokens, the comments and the
    /// exclusions the parser recorded.
    pub(super) fn unattached(source: &str) -> (Module, Vec<Token>, Vec<Comment>, Exclusions) {
        let dialect = crate::lexer::dialect_of(source);
        let lexed = crate::lexer::Lexer::new(source, dialect).run_keeping_comments();
        let mut parser = crate::parser::Parser::in_dialect(source, lexed.tokens, dialect);
        let module = parser.parse_module();
        let exclusions = parser.take_exclusions();
        let (tokens, _) = parser.into_parts();
        (module, tokens, lexed.comments, exclusions)
    }

    /// The parser records the empty parts and the pattern literals the
    /// prepass collects, so that a parse without an error drops and skips
    /// what the walk does.
    #[test]
    fn the_parser_records_the_exclusions_the_prepass_collects() {
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            let (mut module, tokens, comments, exclusions) = unattached(&source);
            let mut parts = Parts::new(&tokens, &comments);
            let mut work = 0;
            prepass(&mut module, &mut parts, &mut work);
            let expected = parts.sorted();
            let actual = Parts::from_exclusions(&tokens, &comments, &exclusions).sorted();
            assert!(actual == expected, "{}: exclusions differ", path.display());
        }
    }

    /// `source` attached by the clean path and by the reference: equal, or
    /// the name of the source.
    fn attaches_cleanly_as_the_reference(source: &str, name: &str) {
        let (module, tokens, comments, exclusions) = unattached(source);
        let mut expected = module.clone();
        super::reference::attach_comments(&mut expected, &tokens, &comments, source);
        let mut actual = module;
        attach_clean_comments(&mut actual, &tokens, &comments, source, &exclusions);
        assert!(actual == expected, "{name}: attached unlike the reference");
        // The clean path is for a parse without an error only.
        assert!(
            crate::parse_for_editor(source).diagnostics.is_empty(),
            "{name}: parses with an error"
        );
    }

    /// Every whole source parses without an error, so it takes the clean
    /// path: it attaches as the reference attaches it.
    #[test]
    fn the_clean_path_attaches_as_the_reference_over_every_source() {
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            attaches_cleanly_as_the_reference(&source, &path.display().to_string());
        }
    }

    /// A selector that begins with `||` and goes on, which the lexer reads
    /// as several tokens and the printer writes as one, is one token to
    /// the attachment wherever it stands: a send, a cascade, a superclass
    /// clause, a binary pattern, a factory's and a where clause's message
    /// form. The parser records each for the clean path, as the prepass
    /// collects it, and both attach as the reference does.
    // spec: syntax.double-bar-selector
    #[test]
    fn a_joined_selector_is_one_token_to_every_path() {
        let source = indoc::indoc! {"
            class A ||| (* f *) x = S
              (* s *)
              ||| 1 (
              || a = x
                (* h *)
                ||> 2. ||
            ) (
              public ||| (* d *)
              other = (
                self foo;
                  (* c *)
                  ||= other.
                ^other
                  (* e *)
                  ||| 1
              )

              public m: x ^<R> where { R:: (* w *) ||| message of (arg 1) } = (
                ^x
              )
            )
        "};
        let (mut module, tokens, comments, exclusions) = unattached(source);
        let mut parts = Parts::new(&tokens, &comments);
        let mut work = 0;
        prepass(&mut module, &mut parts, &mut work);
        let expected = parts.sorted();
        let actual = Parts::from_exclusions(&tokens, &comments, &exclusions).sorted();
        assert!(actual == expected, "exclusions differ");
        let joined: Vec<&str> = actual.joined.iter().map(|span| span.text(source)).collect();
        assert_eq!(joined, ["|||", "|||", "||>", "|||", "||=", "|||", "|||"]);
        let kept = Tokens::kept(&tokens, &actual);
        assert_eq!(
            kept.len(),
            tokens.len() - 1 - joined.len(),
            "each joined selector of two tokens kept as one"
        );
        attaches_cleanly_as_the_reference(source, "joined selectors");
        attaches_as_the_reference(source, "joined selectors");
    }

    /// A `||` where the grammar expects a `|` is the two bars the printer
    /// writes, to every path: the parser splits it, and the attachment
    /// counts the parser's tokens. An empty section's delimiters drop
    /// every bar they span, a simultaneous one's written `| |` both of
    /// its, and a comment between two bars keeps the section and stands
    /// among its bars.
    // spec: syntax.vertical-bar
    // spec: syntax.slot-section
    #[test]
    fn a_split_double_bar_is_two_tokens_to_every_path() {
        let source = indoc::indoc! {"
            class A = ( (* h *) | | | | x. ) (
              m = ( (* a *) | | ^[:x || (* t *) t | t] )
              n = ( | (* b *) | | | ^[:x ||| x] )
              o = ( || a = 1. | (* c *) | ^a )
            )
        "};
        let (mut module, tokens, comments, exclusions) = unattached(source);
        let mut parts = Parts::new(&tokens, &comments);
        let mut work = 0;
        prepass(&mut module, &mut parts, &mut work);
        let expected = parts.sorted();
        let actual = Parts::from_exclusions(&tokens, &comments, &exclusions).sorted();
        assert!(actual == expected, "exclusions differ");
        let dropped: Vec<&str> = actual
            .dropped
            .iter()
            .map(|span| span.text(source))
            .collect();
        // The header's empty simultaneous section, `m`'s empty sequential
        // one and the second half of `[:x ||| x]`'s `||` with its `|`, an
        // empty sequential one; `n`'s holds a comment.
        assert_eq!(dropped, ["| |", "| |", "|", "|", "|", "|"]);
        let kept = Tokens::kept(&tokens, &actual);
        let bars = |tokens: &[TokenKind]| {
            tokens
                .iter()
                .filter(|kind| matches!(kind, TokenKind::Bar | TokenKind::DoubleBar))
                .count()
        };
        let lexed: Vec<TokenKind> = crate::lex(source)
            .expect("lex")
            .iter()
            .map(|token| token.kind)
            .collect();
        assert!(
            tokens
                .iter()
                .all(|token| token.kind != TokenKind::DoubleBar),
            "every `||` split"
        );
        assert_eq!(bars(&lexed), 17);
        assert_eq!(
            bars(&kept.kinds),
            20 - 8,
            "each `||` two bars, the empty parts' gone"
        );
        attaches_cleanly_as_the_reference(source, "split bars");
        attaches_as_the_reference(source, "split bars");
    }

    /// A body's extent runs from its first child to its last, whichever
    /// of its temporaries and statements they are.
    #[test]
    fn a_body_s_extent_spans_its_first_and_last_child() {
        for source in [
            "class A = () ( m = ( | a | (* c *) ) )",
            "class A = () ( m = ( | a | a (* c *) ) )",
            "class A = () ( m = ( (* c *) a. ^2 ) )",
            "class A = () ( m = ( ^[ :x | | a b | a (* c *). b ] ) )",
            "class A = () ( m = ( | a | ) (* c *) )",
        ] {
            attaches_cleanly_as_the_reference(source, source);
        }
    }

    /// A unary message's type arguments stand past the span of the send
    /// they end when that send is a receiver or an argument: the send's
    /// extent takes them in all the same.
    #[test]
    fn a_send_s_extent_takes_its_last_message_s_type_arguments() {
        for source in [
            "class A = () ( m = ( ^x foo[E (* c *)] (* d *) bar ) )",
            "class A = () ( m = ( ^x at: 1 foo[E (* c *)] (* d *) ) )",
            "class A = () ( m = ( ^x foo; at: y bar[E (* c *)] (* d *) ) )",
        ] {
            attaches_cleanly_as_the_reference(source, source);
        }
    }

    /// Wherever type arguments can stand past the span of what they end --
    /// an assignment's value, a superclass clause's message, a cascade's
    /// last argument, in every place an expression stands -- a comment
    /// after them attaches as the reference attaches it.
    #[test]
    fn the_clean_path_attaches_as_the_reference_at_every_right_edge() {
        for body in [
            "x:: y foo[E] (* c *)",
            "x:: y[E] (* c *)",
            "^x:: y[E] (* c *)",
            "^{ x:: y[E] (* c *) }",
            "x:: z:: y[E] (* c *)",
            "x:: y foo; at: z bar[E] (* c *)",
            "| a = x:: y[E] (* c *) . | ^a",
            "^[ x:: y foo[E] (* c *) ]",
            "^x + y foo[E] (* c *)",
            "^x at: (y foo[E]) (* c *)",
        ] {
            let source = format!("class A = () ( m = ( {body} ) )");
            attaches_cleanly_as_the_reference(&source, &source);
        }
        for source in [
            "class A = () ( lazy a = x:: y[E] (* c *) . )",
            "class A = ( x:: y[E] (* c *) ) ( )",
            "class A = Object foo: x bar[E] (* c *) ( ) ( )",
            "class A = Object + x bar[E] (* c *) ( ) ( )",
            "class A = B <: C foo: x bar[E] (* c *) ( ) ( )",
        ] {
            attaches_cleanly_as_the_reference(source, source);
        }
    }

    /// `last_child` answers the child `describe` appends last, for every
    /// node of every source: the right edge follows the children the walk
    /// merges.
    #[test]
    fn the_last_child_is_the_child_describe_appends_last() {
        fn address(node: Option<Node<'_>>) -> Option<*const ()> {
            node.map(|node| match node {
                Node::Module(module) => std::ptr::from_ref(module).cast(),
                Node::Class(class) => std::ptr::from_ref(class).cast(),
                Node::Side(side) => std::ptr::from_ref(side).cast(),
                Node::Superclass(clause) => std::ptr::from_ref(clause).cast(),
                Node::Slot(slot) => std::ptr::from_ref(slot).cast(),
                Node::Method(method) => std::ptr::from_ref(method).cast(),
                Node::Body(body) => std::ptr::from_ref(body).cast(),
                Node::Statement(statement) => std::ptr::from_ref(statement).cast(),
                Node::Expression(expression) => std::ptr::from_ref(expression).cast(),
                Node::Message(message) => std::ptr::from_ref(message).cast(),
                Node::Block(block) => std::ptr::from_ref(block).cast(),
                Node::Type(expression) => std::ptr::from_ref(expression).cast(),
                Node::Pattern(pattern) => std::ptr::from_ref(pattern).cast(),
            })
        }
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            let (mut module, _, _, _) = unattached(&source);
            let mut stack = vec![Pending::Module(&mut module)];
            let mut children = Vec::new();
            while let Some(node) = stack.pop() {
                let expected = address(last_child(node.as_node()));
                describe(node, &mut children, None);
                let actual = address(children.last().map(Pending::as_node));
                assert!(actual == expected, "{}: another last child", path.display());
                stack.append(&mut children);
            }
        }
    }

    /// A pattern's tuple holds expressions, and with them pattern literals
    /// and blocks, each a node a comment in it is attached to, the empty
    /// parts inside it dropped as anywhere: the parser records what the
    /// prepass collects, and the clean path attaches as the reference.
    #[test]
    fn a_comment_in_a_pattern_s_tuple_is_attached_as_anywhere() {
        for body in [
            "^<{ <a: 1>. (* c *) 2 }>",
            "^<{ <a: 1> (* c *) }>",
            "^<a: { <b: 1>. (* c *) 2 }>",
            "^<a: { <b: { (* c *) 1 }>. 2 } (* d *)>",
            "^<a: (* c *) { 1 } (* d *) b: (* e *) <c: _ (* f *)>>",
            "^(<{ [ | | ] }> (* c *))",
            "^(<{ [ || ] }> (* c *))",
            "^<{ [ | (* c *) | ] }>",
        ] {
            let source = format!("class A = () ( m = ( {body} ) )");
            let (mut module, tokens, comments, exclusions) = unattached(&source);
            let mut parts = Parts::new(&tokens, &comments);
            let mut work = 0;
            prepass(&mut module, &mut parts, &mut work);
            let expected = parts.sorted();
            let actual = Parts::from_exclusions(&tokens, &comments, &exclusions).sorted();
            assert!(actual == expected, "{source}: exclusions differ");
            attaches_cleanly_as_the_reference(&source, &source);
        }
    }

    /// The module `source` parses to, attached by `attach_comments` and by
    /// the reference: equal, or the name of the source and where it was cut.
    fn attaches_as_the_reference(source: &str, name: &str) {
        let (module, tokens, comments, _) = unattached(source);
        let mut expected = module.clone();
        super::reference::attach_comments(&mut expected, &tokens, &comments, source);
        let mut actual = module;
        attach_comments(&mut actual, &tokens, &comments, source);
        assert!(actual == expected, "{name}: attached unlike the reference");
    }

    /// Every module the repository holds attaches as the reference
    /// attaches it.
    #[test]
    fn the_attachment_attaches_as_the_reference_over_every_source() {
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            attaches_as_the_reference(&source, &path.display().to_string());
        }
    }

    /// Every module cut at fifteen points spread over its length, parsed
    /// as an editor parses it: the recovery's unfinished and overlapping
    /// nodes attach as the reference attaches them.
    #[test]
    fn the_attachment_attaches_as_the_reference_over_every_prefix() {
        const CUTS: usize = 16;
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            for part in 1..CUTS {
                let mut cut = source.len() * part / CUTS;
                while !source.is_char_boundary(cut) {
                    cut -= 1;
                }
                let name = format!("{} cut at byte {cut}", path.display());
                attaches_as_the_reference(&source[..cut], &name);
            }
        }
    }

    /// The loop over the records measures the same extents as the
    /// reference's tree, as a multiset: the two number their nodes in
    /// different orders.
    #[test]
    fn the_loop_measures_the_extents_the_reference_measures() {
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            let (mut module, tokens, comments, _) = unattached(&source);
            let mut expected = super::reference::extents(&mut module, &tokens, &comments);
            let mut actual = extents(&mut module, &tokens, &comments);
            expected.sort_unstable();
            actual.sort_unstable();
            assert!(actual == expected, "{}: extents differ", path.display());
        }
    }

    /// Every extent the loop over the records measures, for the test above.
    fn extents(
        module: &mut Module,
        tokens: &[Token],
        comments: &[Comment],
    ) -> Vec<Option<(usize, usize)>> {
        let mut work = 0;
        let mut parts = Parts::new(tokens, comments);
        let records = prepass(module, &mut parts, &mut work);
        let kept = Tokens::kept(tokens, &parts.sorted());
        measure(&records, &kept, &mut work)
            .iter()
            .map(|entry| entry.extent())
            .collect()
    }

    /// The search from a starting point answers what `partition_point`
    /// answers, from every starting point, past the end included, and for
    /// every bound: below, between, at a run of duplicates and above.
    #[test]
    fn the_search_near_a_point_answers_as_partition_point() {
        let slices: [&[u32]; 6] = [
            &[],
            &[5],
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
            &[2, 2, 2, 4, 4, 6, 8, 8, 8, 8, 10],
            &[7, 7, 7, 7, 7],
            &[0, 3, 3, 9, 20, 21, 22, 40, 41, 100],
        ];
        for slice in slices {
            for bound in 0..=101 {
                let predicate = |item: &u32| *item < bound;
                let expected = slice.partition_point(predicate);
                for from in 0..=slice.len() + 2 {
                    assert_eq!(
                        partition_point_near(slice, from, predicate),
                        expected,
                        "{slice:?}, below {bound}, from {from}"
                    );
                }
            }
        }
    }

    /// Over every module the repository holds: in the measured entries, a
    /// node's children lie inside it and apart from each other.
    #[test]
    fn the_walk_measures_a_tree_of_disjoint_extents() {
        for path in every_source() {
            let source = std::fs::read_to_string(&path).expect("read");
            let name = path.display();
            let (mut module, tokens, comments, _) = unattached(&source);
            let mut work = 0;
            let mut parts = Parts::new(&tokens, &comments);
            let records = prepass(&mut module, &mut parts, &mut work);
            let kept = Tokens::kept(&tokens, &parts.sorted());
            let entries = measure(&records, &kept, &mut work);
            let mut stack = vec![(Pending::Module(&mut module), 0)];
            while let Some((node, index)) = stack.pop() {
                let mut declared = Vec::new();
                describe(node, &mut declared, None);
                let mut indices = Vec::new();
                child_indices(&entries, index, declared.len(), &mut indices);
                let mut extents: Vec<(usize, usize)> = indices
                    .iter()
                    .filter_map(|child| entries[*child].extent())
                    .collect();
                extents.sort_unstable();
                let mut previous_last = None;
                for (first, last) in extents {
                    let (outer_first, outer_last) = entries[index].extent().expect("a parent");
                    assert!(
                        outer_first <= first && last <= outer_last,
                        "{name}: a child of node {index} lies outside it"
                    );
                    assert!(
                        previous_last.is_none_or(|previous| previous < first),
                        "{name}: the children of node {index} overlap"
                    );
                    previous_last = Some(last);
                }
                stack.extend(declared.into_iter().zip(indices));
            }
        }
    }

    /// Before a dangling comment the class body's own tokens are `(` --
    /// and the slot section's bars when it has slots -- each child's
    /// tokens and the `.` after it not counted.
    #[test]
    fn inner_counts_the_own_tokens_around_several_children() {
        for (source, expected) in [
            ("class A = ( x. y. z.\n  (* c *)\n) ()", Anchor::Inner(1)),
            (
                "class A = ( | a b | x. y.\n  (* c *)\n) ()",
                Anchor::Inner(3),
            ),
        ] {
            let module = crate::parse(source).expect("parse");
            let side = &module.root_class.instance_side;
            assert_eq!(side.comments[0].anchor, expected, "{source}");
        }
    }

    #[test]
    fn comments_side_by_side_share_their_placement() {
        let source = "class A = () (\n  (* a *) (* b *)\n  m = ( ^1 (* c *) (* d *) )\n)";
        let module = crate::parse(source).expect("parse");
        let method = module.root_class.instance_side.methods().next().expect("m");
        let placements: Vec<Placement> = method
            .comments
            .iter()
            .chain(&method.body.comments)
            .map(|comment| comment.placement)
            .collect();
        assert_eq!(
            placements,
            [
                Placement::OwnLine,
                Placement::OwnLine,
                Placement::Inline,
                Placement::Inline
            ]
        );
    }

    /// The period after an initializer expression goes with it, so a
    /// comment dangling after the last one counts the same with or
    /// without it.
    #[test]
    fn a_period_after_an_element_is_not_counted() {
        for source in [
            "class A = ( x.\n  (* c *)\n) ()",
            "class A = ( x\n  (* c *)\n) ()",
        ] {
            let module = crate::parse(source).expect("parse");
            let side = &module.root_class.instance_side;
            assert_eq!(side.comments[0].anchor, Anchor::Inner(1), "{source}");
        }
    }

    #[test]
    fn a_line_block_keeps_its_text_after_the_markers() {
        let source = "class A = () (\n    ///  two spaces  \n    ///\n    m = ()\n)";
        let module = crate::parse(source).expect("parse");
        let method = module.root_class.instance_side.methods().next().expect("m");
        assert_eq!(method.comments[0].lines, ["  two spaces", ""]);
        assert_eq!(method.comments[0].column, 0);
    }

    #[test]
    fn a_crlf_block_comment_has_no_carriage_return() {
        let source = "class A = () (\r\n  (* one\r\n     two *)\r\n  m = ()\r\n)";
        let module = crate::parse(source).expect("parse");
        let method = module.root_class.instance_side.methods().next().expect("m");
        assert_eq!(method.comments[0].lines, ["(* one", "     two *)"]);
        assert_eq!(method.comments[0].placement, Placement::OwnLine);
    }

    #[test]
    fn a_comment_after_an_empty_class_side_attaches_as_without_it() {
        let written = crate::parse("class A = () () : ( ) (* end *)").expect("parse");
        let printed = crate::parse("class A = () () (* end *)").expect("parse");
        assert_eq!(written.root_class.comments[0].anchor, Anchor::After);
        assert_eq!(written.without_positions(), printed.without_positions());
    }

    #[test]
    fn a_comment_before_empty_bars_attaches_as_without_them() {
        let written = crate::parse("class A = ( (* c *) | | x. ) ()").expect("parse");
        let statement = &written.root_class.instance_side.initializer_expressions[0];
        assert_eq!(statement.comments.len(), 1);
        assert_eq!(statement.comments[0].anchor, Anchor::Before);
    }

    #[test]
    fn a_dangling_comment_in_a_method_body_is_inner_on_the_method() {
        let module = crate::parse("class A = () ( m = ( ^1.\n  (* done *)\n) )").expect("parse");
        let method = module.root_class.instance_side.methods().next().expect("m");
        // `m`, `=` and `(` stand before it, the body between.
        assert_eq!(method.comments[0].anchor, Anchor::Inner(3));
        assert!(method.body.comments.is_empty());
    }

    /// The expression the first method of `source`'s root class returns.
    fn returned(module: &Module) -> &Expression {
        let method = module.root_class.instance_side.methods().next().expect("m");
        let StatementKind::Return(value) = &method.body.statements[0].kind else {
            panic!("a return");
        };
        value
    }

    #[test]
    fn a_comment_between_cascade_messages_leads_the_next() {
        let module = crate::parse(
            "class A = () ( m = ( ^x foo;
  (* then *)
  bar ) )",
        )
        .expect("parse");
        let ExpressionKind::Cascade(cascade) = &returned(&module).kind else {
            panic!("a cascade");
        };
        assert_eq!(cascade.rest[0].comments[0].anchor, Anchor::Before);
    }

    #[test]
    fn a_comment_before_an_eventual_message_trails_the_receiver() {
        let module =
            crate::parse("class A = () ( m = ( ^x (* later *) <-: foo ) )").expect("parse");
        let ExpressionKind::Send(send) = &returned(&module).kind else {
            panic!("a send");
        };
        assert_eq!(send.receiver.comments[0].anchor, Anchor::After);
        assert!(send.message.comments.is_empty());
    }

    #[test]
    fn a_comment_after_the_eventual_operator_is_inner_on_the_message() {
        let module =
            crate::parse("class A = () ( m = ( ^x <-: (* later *) foo ) )").expect("parse");
        let ExpressionKind::Send(send) = &returned(&module).kind else {
            panic!("a send");
        };
        assert_eq!(send.message.comments[0].anchor, Anchor::Inner(1));
    }

    /// The work `attach` does for `source`, the attachment run on a
    /// 256 KiB stack: a walk that recursed along a chain would overflow it.
    fn work_for(source: &str, clean: bool) -> usize {
        const STACK_BYTES: usize = 256 * 1024;
        let (module, tokens, comments, exclusions) = unattached(source);
        let source = source.to_string();
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(move || {
                let mut module = module;
                let work = if clean {
                    attach_clean(&mut module, &tokens, &comments, &source, &exclusions)
                } else {
                    attach(&mut module, &tokens, &comments, &source)
                };
                (work, module)
            })
            .expect("spawn the attaching thread")
            .join()
            .expect("the attachment runs on a small stack")
            .0
    }

    /// `x (* c *) foo foo ...`: the comment lies as deep as the chain is
    /// long.
    fn chain(links: usize) -> String {
        format!(
            "class A = () ( m = ( ^x (* c *){} ) )",
            " foo".repeat(links)
        )
    }

    /// `x foo (* c *) ; bar (* c *) ; bar ...`, a comment before every `;`,
    /// each on a line of its own so that no comment has another beside it.
    fn cascade(messages: usize) -> String {
        format!(
            "class A = () ( m = ( ^x foo{} ) )",
            " (* c *)
  ; bar"
                .repeat(messages)
        )
    }

    fn assert_linear(short: usize, long: usize, what: &str) {
        assert!(long > 0 && short > 0, "{what}: no work counted");
        assert!(
            long <= 2 * short + short / 10,
            "{what}: twice the length took {long} against {short}"
        );
    }

    #[test]
    fn the_work_grows_linearly_along_a_chain() {
        for clean in [false, true] {
            let short = work_for(&chain(50_000), clean);
            let long = work_for(&chain(100_000), clean);
            assert!(short > 50_000, "every link is visited: {short}");
            assert_linear(short, long, "a chain");
        }
    }

    #[test]
    fn the_work_grows_linearly_with_comments_among_many_children() {
        for clean in [false, true] {
            let short = work_for(&cascade(50_000), clean);
            let long = work_for(&cascade(100_000), clean);
            assert_linear(short, long, "a cascade");
        }
    }

    /// A method with a comment before it, one among its pattern's tokens
    /// and one after it: the side's expansion places the first and the
    /// last, the method's own the middle one, and the three stay in
    /// source order.
    #[test]
    fn a_node_keeps_its_comments_in_source_order_across_two_expansions() {
        let source = indoc::indoc! {"
            class A = () (
              (* before *)
              at: index (* inner *) put: value = ( ^index ) (* after *)
            )
        "};
        let module = crate::parse(source).expect("parse");
        let method = module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("at:put:");
        let found: Vec<(&str, Anchor)> = method
            .comments
            .iter()
            .map(|comment| (comment.lines[0].as_str(), comment.anchor))
            .collect();
        assert_eq!(
            found,
            [
                ("(* before *)", Anchor::Before),
                ("(* inner *)", Anchor::Inner(2)),
                ("(* after *)", Anchor::After),
            ]
        );
    }
}
