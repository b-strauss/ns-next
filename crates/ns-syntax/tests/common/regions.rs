//! The regions of a module's sides, as the region entry
//! (`parse_members_for_editor`) reads them: one computation for every
//! integration test that reads a region. `parser/repair/tests.rs`, a unit
//! test, cannot reach this module and keeps its own.

use ns_syntax::ast::{ClassBody, ClassDeclaration, Member, SidePlace};
use ns_syntax::{Module, Span, Token, TokenKind};

/// A side of a class at any depth: where it stands, how deep its class
/// is nested, its members and the offset its closer starts at, `None`
/// where the text writes no closer.
pub struct Side {
    pub place: SidePlace,
    pub depth: u32,
    pub members: Vec<Member>,
    pub closer: Option<u32>,
}

/// Every side of every class of `module`, nested classes at every depth
/// included; the module's class's instance side first.
pub fn sides(module: &Module) -> Vec<Side> {
    let mut found = Vec::new();
    let mut pending: Vec<(&ClassDeclaration, u32)> = vec![(&module.root_class, 0)];
    while let Some((class, depth)) = pending.pop() {
        let mut take = |place: SidePlace, side: &ClassBody, closer: Option<Span>| {
            found.push(Side {
                place,
                depth,
                members: side.members.clone(),
                // A closer the editor's recovery wrote is no text's.
                closer: closer
                    .filter(|closer| closer.start < closer.end)
                    .map(|closer| closer.start),
            });
        };
        let instance = &class.instance_side;
        take(
            SidePlace::Instance,
            instance,
            instance
                .members_delimiters
                .and_then(|delimiters| delimiters.close),
        );
        if let Some(class_side) = &class.class_side {
            take(
                SidePlace::Class,
                class_side,
                class_side
                    .delimiters
                    .and_then(|delimiters| delimiters.close),
            );
        }
        for side in std::iter::once(instance).chain(class.class_side.as_ref()) {
            for member in &side.members {
                if let Member::Class(nested) = member {
                    pending.push((nested, depth + 1));
                }
            }
        }
    }
    found
}

pub fn member_span(member: &Member) -> Span {
    match member {
        Member::Class(class) => class.span,
        Member::LazySlot(slot) => slot.span,
        Member::Method(method) => method.span,
    }
}

/// The region of a side's members: from its first member's first token
/// to the end of the last token before its closer, a lazy slot's `.`
/// included, or before the text's end where the text writes no closer.
/// `None` for a side without a member.
pub fn region_of(side: &Side, tokens: &[Token]) -> Option<Span> {
    let start = member_span(side.members.first()?).start;
    let closer = side.closer.unwrap_or(u32::MAX);
    let end = tokens
        .iter()
        .filter(|token| {
            token.kind != TokenKind::EndOfInput
                && token.span.start >= start
                && token.span.end <= closer
        })
        .map(|token| token.span.end)
        .max()?;
    Some(Span::new(start, end))
}
