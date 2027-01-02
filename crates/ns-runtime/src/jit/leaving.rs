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
//! The records are kept by where their frames begin (`LeavingRecords`), so that
//! whoever steps through the frames from the innermost down has the next one at
//! hand (`LeavingFrames`), and a frame in their midst that a reader gives an
//! object or writes a register of (`held::reified`, `held::set_register`) gets
//! its own without a step over the others. They live exactly as long
//! as their frames stand in machine code: the cut drops those of the frames it
//! pops (`jit::cut`), an exit that writes a frame takes that frame's out and
//! hands it to whoever writes it (`JitState::take_record`), and what it leaves
//! standing takes the rest along (`HeldStretch::leaving`). An unwind drops those
//! of the frames it passes, and ends the objects they keep
//! (`held::end_objects`); one a debugger follows, an abandoned run and the
//! host's end have a frame written before they pop it.

use ns_memory::CodeOffset;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::rc::Rc;
#[cfg(all(test, debug_assertions))]
use std::rc::Weak;

#[cfg(all(test, debug_assertions))]
use crate::bytecode::CompiledCode;
use crate::heap::standing::KeptOfScopes;
use crate::heap::walk::{FromOutermost, PhysicalFrame, StackPosition};
#[cfg(all(test, debug_assertions))]
use crate::interpreter::Mutator;

/// A frame that leaves its code once its callee returns. It names no object: the
/// frame keeps its own words, where its code's description says or this one
/// does, and the collections find them there.
pub(crate) struct LeavingFrame {
    /// Where its register 0 lies.
    pub(super) registers: StackPosition,
    /// Where its callee would have returned to, from the zone's start.
    pub(super) original: CodeOffset,
    /// What is kept of its scopes that its code does not know, once there is
    /// something: shared with who reads the frame where it stands
    /// (`heap::read_scopes`).
    pub(super) kept: Option<Rc<RefCell<KeptOfScopes>>>,
}

impl LeavingFrame {
    pub(super) fn new(registers: StackPosition, original: CodeOffset) -> LeavingFrame {
        LeavingFrame {
            registers,
            original,
            kept: None,
        }
    }

    /// Whether it was set apart, so that its own words hold nothing any more.
    pub(super) fn is_apart(&self) -> bool {
        (self.kept.as_ref()).is_some_and(|kept| kept.borrow().is_apart)
    }

    /// Whether a debugger was to write a scope of it or to make a block over one
    /// (`held::opened`).
    pub(super) fn was_opened(&self) -> bool {
        (self.kept.as_ref()).is_some_and(|kept| !kept.borrow().interpreted.is_empty())
    }

    /// Whether whoever pops it must know what is kept here: an object given to a
    /// scope of it, which its code neither knows nor ends at its return, or that
    /// a scope keeps its registers past it, which its header does not say.
    pub(super) fn is_popped_by_the_unwinder(&self) -> bool {
        self.kept.as_ref().is_some_and(|kept| {
            let kept = kept.borrow();
            !(kept.objects.is_empty() && kept.retain.is_empty())
        })
    }
}

/// The records of the frames of a stretch that are to leave their code, by
/// where each frame's register 0 lies: found, added and taken out in the
/// logarithm of their number, wherever in the stretch the frame stands.
///
/// Most stretches have none, which is `None`: one word to hand on, and nothing
/// to drop.
#[derive(Default)]
#[expect(
    clippy::box_collection,
    reason = "a stretch's record holds it, which every call that leaves one writes"
)]
pub(crate) struct LeavingRecords(Option<Box<BTreeMap<FromOutermost, LeavingFrame>>>);

impl LeavingRecords {
    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub(super) fn insert(&mut self, record: LeavingFrame) {
        (self.0.get_or_insert_default()).insert(record.registers.into(), record);
    }

    pub(super) fn remove(&mut self, registers: StackPosition) -> Option<LeavingFrame> {
        let record = self.0.as_mut()?.remove(&registers.into());
        self.forget_if_empty();
        record
    }

    fn forget_if_empty(&mut self) {
        if self.0.as_ref().is_some_and(|records| records.is_empty()) {
            self.0 = None;
        }
    }

    pub(super) fn get(&self, registers: StackPosition) -> Option<&LeavingFrame> {
        self.0.as_ref()?.get(&registers.into())
    }

    pub(super) fn get_mut(&mut self, registers: StackPosition) -> Option<&mut LeavingFrame> {
        self.0.as_mut()?.get_mut(&registers.into())
    }

    /// The record of the innermost frame there is one of that begins no
    /// further from the outermost end than `frame`'s header.
    pub(super) fn at_or_below(&self, frame: PhysicalFrame) -> Option<&LeavingFrame> {
        let mut below = self.0.as_ref()?.range(..=FromOutermost::from(frame));
        below.next_back().map(|(_, record)| record)
    }

    /// The records, the outermost frame's first.
    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = &LeavingFrame> {
        self.0.iter().flat_map(|records| records.values())
    }

    /// The records from the frame's at `registers` inwards.
    pub(super) fn from(&self, registers: StackPosition) -> impl Iterator<Item = &LeavingFrame> {
        let first = FromOutermost::from(registers);
        (self.0.iter())
            .flat_map(move |records| records.range(first..))
            .map(|(_, record)| record)
    }

    /// Drops the records from the frame's at `registers` inwards.
    pub(super) fn drop_from(&mut self, registers: StackPosition) {
        if let Some(records) = &mut self.0 {
            records.split_off(&registers.into());
            self.forget_if_empty();
        }
    }
}

/// The records of the frames a walk from the innermost down has yet to meet.
pub(super) struct LeavingFrames<'records> {
    return_stub: u64,
    /// The address of the zone's start.
    zone: u64,
    records: &'records LeavingRecords,
    /// Where the last frame met with a record begins, or the frame the walk
    /// starts below; `None` for a walk of all of them.
    met: Option<StackPosition>,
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
        let Some(record) = self.unmet().next_back() else {
            unreachable!("internal: a frame that returns into the return stub has a record");
        };
        let named = (self.zone + u64::from(record.original.0), record.registers);
        self.met = Some(named.1);
        Some(named)
    }

    fn unmet(&self) -> impl DoubleEndedIterator<Item = &LeavingFrame> {
        let end = match self.met {
            Some(met) => Bound::Excluded(FromOutermost::from(met)),
            None => Bound::Unbounded,
        };
        (self.records.0.iter())
            .flat_map(move |records| records.range((Bound::Unbounded, end)))
            .map(|(_, record)| record)
    }

    /// How many records no walk has met yet, which only the checks of a debug
    /// build ask.
    #[cfg(debug_assertions)]
    pub(super) fn len(&self) -> usize {
        self.unmet().count()
    }
}

impl super::JitState {
    /// The records, for a walk from the innermost frame down.
    pub(super) fn leaving_frames(&self) -> LeavingFrames<'_> {
        self.leaving_frames_below(None)
    }

    /// `leaving_frames` past those down to the frame's at `met`, for a walk
    /// that goes on a step at a time.
    pub(super) fn leaving_frames_below(&self, met: Option<StackPosition>) -> LeavingFrames<'_> {
        self.leaving_frames_of(&self.leaving, met)
    }

    /// `leaving_frames_below` of the stretch whose records are `records`.
    pub(super) fn leaving_frames_of<'records>(
        &self,
        records: &'records LeavingRecords,
        met: Option<StackPosition>,
    ) -> LeavingFrames<'records> {
        let return_stub = self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.return_stub) as u64
        });
        LeavingFrames {
            return_stub,
            zone: self.zone_address(),
            records,
            met,
        }
    }

    /// The record of the frame an exit is about to write, whose register 0 lies
    /// at `registers`, where its callee would have returned to `return_address`:
    /// taken out for good, since another frame may begin at the same place once
    /// this one is gone. `None` for a frame that has none.
    pub(super) fn take_record(
        &mut self,
        registers: StackPosition,
        return_address: u64,
    ) -> Option<LeavingFrame> {
        let record = self.leaving.remove(registers);
        debug_assert!(
            (record.as_ref()).is_none_or(|record| {
                self.zone_address() + u64::from(record.original.0) == return_address
            }),
            "internal: a record is of the frame that stands where it says"
        );
        record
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
            self.leaving = LeavingRecords::default();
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
    /// Every frame of optimized code that stands below the interpreter is told
    /// to leave it.
    LeaveHeld,
    /// A look at the frames as they stopped, before they are read, which drops
    /// the words they have no use for (`look_for_a_test`).
    Look(fn(&mut Mutator<'_>)),
    /// What the safepoint does once the debugger's commands are served, so
    /// that one it sends waits for the next.
    Ask(fn(&mut Mutator<'_>)),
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

/// Has a test look at the frames as they stopped, where it asked to at this
/// safepoint.
#[cfg(all(test, debug_assertions))]
pub(crate) fn look_for_a_test(mutator: &mut Mutator<'_>) {
    let asked = match mutator.jit.at_standing_safepoints.front() {
        Some(AtSafepoint::Look(look)) => Some(*look),
        _ => None,
    };
    if let Some(look) = asked {
        look(mutator);
    }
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
        AtSafepoint::Look(_) => {}
        AtSafepoint::Ask(ask) => ask(mutator),
        AtSafepoint::LeaveHeld => super::held::leave_all(mutator),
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
