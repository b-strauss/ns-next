//! The places of a body's machine code that name its feedback sites: the
//! displacement of each send's and initializer invocation's cell, and the
//! feedback base each closure is made with. A full collection that slides
//! the site ranges (`InlineCaches::plan_slide`) rewrites them in place
//! (`JitState::rewrite_moved_bases`), so that the code stays installed and
//! every frame in it stands (`docs/design/dispatch.md`, "A moved family
//! keeps its machine code").
//!
//! Each is emitted by one idiom of the macro assembler
//! (`MacroAssembler::load_site_cell`, `MacroAssembler::move_feedback_base`)
//! in an encoding of a length no later value changes, since a slide moves a
//! range only down.

use ns_assembler::{Encoder, Rewritable};

use super::macro_assembler::Abi;
use crate::heap::Heap;
use crate::interpreter::FeedbackBase;
use crate::interpreter::inline_cache::cells::CELL_BYTES;

/// One place of a body's code a slide rewrites.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SitePlace {
    /// Where its instructions start, from the body's start, which a
    /// compaction of the code zone keeps.
    pub(crate) offset: u32,
    pub(crate) kind: SitePlaceKind,
}

/// What a place holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SitePlaceKind {
    /// How many bytes past the site cells a site's cell lies
    /// (`BlockWord::Cells`): of the body's own family, or of the family of a
    /// body it inlines.
    Cell,
    /// The body's own feedback base, as a closure holds it
    /// (`Heap::machine_count_word`): only a body's own scope makes closures
    /// in machine code.
    ClosureBase,
}

impl SitePlaceKind {
    fn rewritable(self) -> Rewritable {
        match self {
            SitePlaceKind::Cell => Rewritable::Add,
            SitePlaceKind::ClosureBase => Rewritable::Move,
        }
    }
}

/// The bytes of a cell, as a place counts them.
const CELL_STRIDE: u32 = {
    assert!(CELL_BYTES == 32);
    32
};

/// The word a closure made with `base` holds it in, where one instruction
/// operand holds it: `None` for `NOT_ASSIGNED`, which no slide moves.
pub(crate) fn closure_base_word(base: FeedbackBase) -> Option<u32> {
    u32::try_from(Heap::machine_count_word(base.raw() as usize)).ok()
}

/// Rewrites every place of `places` in `code`, a body's code from its
/// start: a cell's to that of the site `moved` answers for its site, a
/// closure's base to `base`, the body's own once moved. One pass over the
/// places.
///
/// # Panics
///
/// Where the code holds no such operation at a place, or its length does not
/// hold the new value, which no slide asks.
pub(super) fn rewrite(
    abi: Abi,
    code: &mut [u8],
    places: &[SitePlace],
    moved: impl Fn(u32) -> u32,
    base: FeedbackBase,
) {
    let encoding = abi.encoding();
    for place in places {
        let code = &mut code[place.offset as usize..];
        let rewritable = place.kind.rewritable();
        let value = match place.kind {
            SitePlaceKind::Cell => encoding
                .rewritable_value(rewritable, code)
                .and_then(|cell| moved(cell / CELL_STRIDE).checked_mul(CELL_STRIDE)),
            SitePlaceKind::ClosureBase => closure_base_word(base),
        };
        assert!(
            value.is_some_and(|value| encoding.rewrite(rewritable, code, value)),
            "internal: {place:?} is no place of the body's code a slide rewrites"
        );
    }
}

/// A debug build's check of one body after a slide: every place decoded from
/// its bytes and compared with what the instruction it belongs to asks, and
/// the places searched for in the bytes rather than taken from the list, so
/// that one the list leaves out is found.
#[cfg(debug_assertions)]
pub(super) mod check {
    use std::rc::Rc;

    use ns_assembler::Encoder;

    use super::super::macro_assembler::{Abi, loads_of_the_cells};
    use super::super::{InstalledBody, closures};
    use super::{CELL_STRIDE, SitePlace, SitePlaceKind, closure_base_word};
    use crate::bytecode::CompiledCode;
    use crate::interpreter::FeedbackBase;

    /// Checks `body`, whose instructions are `bytes`, the first at the
    /// body's start:
    ///
    /// - each load of the site cells' address, found by its encoding into
    ///   any register, is followed at once by a place of the list, and each
    ///   cell's place follows such a load;
    /// - each closure's base, found by the two stores around it, is a place
    ///   of the list;
    /// - neither is searched for but where an operation starts, as the
    ///   assembler says and not the list, so that a constant whose bytes
    ///   are an instruction's is none;
    /// - each cell's place names the cell of the instruction whose call
    ///   follows it, at the base of the scope the call is made in, and each
    ///   closure's base is the body's.
    ///
    /// One pass over the operations and one over the places, each a binary
    /// search over the body's returns.
    pub(in crate::jit) fn verify(body: &InstalledBody, bytes: &[u8]) {
        let kept = body.kept.as_ref().map(|(code, _)| Rc::clone(code));
        // A body whose code died is freed by the same collection.
        let Some(code) = kept.or_else(|| body.code.upgrade()) else {
            return;
        };
        let abi = Abi::host();
        let mut found: Vec<SitePlace> = loads_of_the_cells(abi, bytes, &body.operation_starts)
            .into_iter()
            .map(|offset| SitePlace {
                offset,
                kind: SitePlaceKind::Cell,
            })
            .collect();
        if body.feedback_base != FeedbackBase::NOT_ASSIGNED {
            found.extend(
                closures::feedback_base_moves(
                    abi,
                    code.argument_count,
                    bytes,
                    &body.operation_starts,
                )
                .into_iter()
                .map(|offset| SitePlace {
                    offset,
                    kind: SitePlaceKind::ClosureBase,
                }),
            );
        }
        found.sort_unstable_by_key(|place| place.offset);
        assert_eq!(
            *found, *body.site_places,
            "internal: the places of a body's code that name its feedback sites, as its bytes \
             have them, are not those it lists"
        );
        for place in &body.site_places {
            let held = abi
                .encoding()
                .rewritable_value(place.kind.rewritable(), &bytes[place.offset as usize..]);
            let expected = match place.kind {
                SitePlaceKind::Cell => cell_of_the_call_after(body, &code, place.offset),
                SitePlaceKind::ClosureBase => closure_base_word(body.feedback_base),
            };
            assert!(
                held.is_some() && held == expected,
                "internal: {place:?} of a body's code holds {held:?} after a slide, not {expected:?}"
            );
        }
    }

    /// The cell of the send or the initializer invocation whose call is the
    /// first past `offset` in `body`, whose own code is `own`.
    fn cell_of_the_call_after(
        body: &InstalledBody,
        own: &Rc<CompiledCode>,
        offset: u32,
    ) -> Option<u32> {
        let returns = &body.map.returns;
        let call = returns.get(returns.partition_point(|call| call.machine_offset <= offset))?;
        let scope = body.metadata.as_ref().and_then(|metadata| {
            let scope = metadata.by_address.get(&call.machine_offset)?;
            metadata.scopes[scope.0 as usize].as_ref()
        });
        let (code, base) = match scope {
            Some(scope) => (&scope.code, scope.feedback_base.get()),
            None => (own, body.feedback_base),
        };
        let site = code
            .instruction(call.program_counter as usize)
            .feedback_site()?;
        base.raw()
            .checked_add(site.number)?
            .checked_mul(CELL_STRIDE)
    }
}
