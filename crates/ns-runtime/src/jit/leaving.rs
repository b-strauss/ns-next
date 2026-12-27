//! Frames that leave their code once their callee returns
//! (`docs/design/execution.md`, "Code is left at the return").
//!
//! A frame that stood through a safepoint (`jit::standing`) while its copy was
//! made not entrant, for its traps or because what it relied on changed, is
//! not to go on in it. Nothing is written into the frame there: the word its
//! callee returns by is swapped for the address of the return stub
//! (`stubs::assemble_return_stub`), and what stood in it is recorded
//! (`LeavingFrame`). When the callee returns, the stub makes an exit: that
//! frame is written as the interpreter's (`materialize::walk_exit`), those
//! below it stand on (`jit::held`), and the run loop hands its send the value.
//!
//! The records are in the order of their frames, the innermost last, so that
//! whoever steps through the frames from the innermost down meets the records
//! from the end (`LeavingFrames`) and searches none. They live exactly as long
//! as their frames stand in machine code: the cut drops those of the frames it
//! pops (`jit::cut`), an exit that writes a frame that frame's, and what it
//! leaves standing takes the rest along (`HeldStretch::leaving`). An unwind, an
//! abandoned run and the host's end have a frame written before they pop it.

use ns_memory::CodeOffset;

#[cfg(all(test, debug_assertions))]
use std::rc::Weak;

#[cfg(all(test, debug_assertions))]
use crate::bytecode::CompiledCode;
use crate::heap::walk::StackPosition;
#[cfg(all(test, debug_assertions))]
use crate::interpreter::Mutator;

/// A frame that leaves its code once its callee returns. It holds no word of
/// the program's: the frame keeps its own, where its code's description says,
/// and the collections find them there.
pub(crate) struct LeavingFrame {
    /// Where its register 0 lies.
    pub(super) registers: StackPosition,
    /// Where its callee would have returned to, from the zone's start.
    pub(super) original: CodeOffset,
}

/// The records of the frames a walk from the innermost down has yet to meet.
pub(super) struct LeavingFrames<'records> {
    return_stub: u64,
    /// The address of the zone's start.
    zone: u64,
    left: std::slice::Iter<'records, LeavingFrame>,
}

impl LeavingFrames<'_> {
    /// The address a frame's callee returns to that is to leave its code.
    pub(super) fn return_stub(&self) -> u64 {
        self.return_stub
    }

    /// For the return stub's address, met in the place of the next frame's:
    /// the address its record keeps, and where that frame's register 0 lies.
    /// `None` for any other address.
    #[inline(always)]
    pub(super) fn named_by(&mut self, return_address: u64) -> Option<(u64, StackPosition)> {
        if return_address != self.return_stub {
            return None;
        }
        let Some(record) = self.left.next_back() else {
            unreachable!("internal: a frame that returns into the return stub has a record");
        };
        Some((self.zone + u64::from(record.original.0), record.registers))
    }

    /// How many records no walk has met yet, which only the checks of a debug
    /// build ask.
    #[cfg(debug_assertions)]
    pub(super) fn len(&self) -> usize {
        self.left.len()
    }
}

impl super::JitState {
    /// The records, for a walk from the innermost frame down.
    pub(super) fn leaving_frames(&self) -> LeavingFrames<'_> {
        self.leaving_frames_but(0)
    }

    /// `leaving_frames` past the `met` innermost, for a walk that goes on a
    /// step at a time.
    pub(super) fn leaving_frames_but(&self, met: usize) -> LeavingFrames<'_> {
        self.leaving_frames_of(&self.leaving[..self.leaving.len() - met])
    }

    /// `leaving_frames` of the stretch whose records are `records`.
    pub(super) fn leaving_frames_of<'records>(
        &self,
        records: &'records [LeavingFrame],
    ) -> LeavingFrames<'records> {
        let return_stub = self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.return_stub) as u64
        });
        LeavingFrames {
            return_stub,
            zone: self.zone_address(),
            left: records.iter(),
        }
    }

    /// The address of the code zone's start; 0 without a zone.
    pub(super) fn zone_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(CodeOffset(0)) as u64
        })
    }

    /// Drops every record: the stretch their frames stood in has ended.
    #[inline(always)]
    pub(super) fn forget_leaving_frames(&mut self) {
        if !self.leaving.is_empty() {
            self.leaving.clear();
        }
    }
}

/// What a test has a safepoint do that frames stand through
/// (`JitState::at_standing_safepoints`).
#[cfg(all(test, debug_assertions))]
pub(crate) enum AtSafepoint {
    /// Every copy of these bodies is freed, as what they relied on having
    /// changed.
    Invalidate(Vec<Weak<CompiledCode>>),
    /// Every copy of it is made not entrant, as for its traps.
    Retire(Weak<CompiledCode>),
    /// The body's machine code, in which no frame stands, is freed and the
    /// code zone compacted, so that every body past it moves.
    Compact(Weak<CompiledCode>),
    /// Each of these, in their order, at the one safepoint.
    All(Vec<AtSafepoint>),
}

/// A body as a test saw it at a safepoint that frames stood through.
#[cfg(all(test, debug_assertions))]
#[derive(Debug, Clone)]
pub(super) struct SeenBody {
    pub(super) installation: u64,
    pub(super) state: super::BodyState,
    pub(super) start: u32,
    pub(super) end: u32,
    /// The ids of the bodies the copy inlined, and whether each still names
    /// one.
    pub(super) inlined: Vec<(crate::heap::CodeId, bool)>,
}

#[cfg(all(test, debug_assertions))]
thread_local! {
    /// The bodies installed at the end of each safepoint a test acted at.
    pub(super) static SEEN: std::cell::RefCell<Vec<Vec<SeenBody>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Does what a test asked of this safepoint, and notes what it found then.
#[cfg(all(test, debug_assertions))]
pub(crate) fn act_for_a_test(mutator: &mut Mutator<'_>) {
    let Some(action) = mutator.jit.at_standing_safepoints.pop_front() else {
        return;
    };
    act(mutator, action);
    note_seen(mutator);
}

#[cfg(all(test, debug_assertions))]
pub(super) fn act(mutator: &mut Mutator<'_>, action: AtSafepoint) {
    match action {
        AtSafepoint::All(actions) => {
            for action in actions {
                act(mutator, action);
            }
        }
        AtSafepoint::Invalidate(codes) => {
            let mut entries = Vec::new();
            for code in codes {
                let code = code.upgrade().expect("the test's body lives");
                super::invalidate_copies_of(
                    mutator,
                    &code,
                    &|_| true,
                    true,
                    crate::trace_events::InvalidationCause::Stress,
                    &mut entries,
                );
            }
            super::refresh_cells_entering(mutator, entries);
            mutator.reclaim_unlinked();
        }
        AtSafepoint::Retire(code) => {
            let code = code.upgrade().expect("the test's body lives");
            let copies = code.jit.copies.borrow();
            let keys: Vec<_> = copies.iter().map(|copy| Some(copy.key)).collect();
            drop(copies);
            for key in keys.into_iter().chain([None]) {
                super::retire_optimized(
                    mutator,
                    &code,
                    key,
                    crate::trace_events::RetireReason::Traps,
                );
            }
        }
        AtSafepoint::Compact(code) => {
            let code = code.upgrade().expect("the test's body lives");
            super::abandon(mutator, &code);
            mutator.compact_code_zone();
        }
    }
}

/// Notes the bodies installed now (`SEEN`).
#[cfg(all(test, debug_assertions))]
fn note_seen(mutator: &Mutator<'_>) {
    let seen = mutator
        .jit
        .bodies
        .iter()
        .map(|body| SeenBody {
            installation: body.installation,
            state: body.state,
            start: body.start,
            end: body.end,
            inlined: body
                .dependencies
                .code_ids
                .iter()
                .map(|id| (*id, mutator.heap.code(*id).is_some()))
                .collect(),
        })
        .collect();
    SEEN.with_borrow_mut(|all| all.push(seen));
}
