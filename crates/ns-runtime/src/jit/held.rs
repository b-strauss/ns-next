//! The compiled frames that stand below a frame an exit rebuilt
//! (`docs/design/execution.md`, "The interpreter runs above standing
//! frames"). An exit writes the topmost physical frame alone as the
//! interpreter's, with every scope it inlined; the frames that called it stay
//! as machine code left them, a *held stretch*, while the interpreter, and
//! whatever machine code it enters, runs above. When the rebuilt frame
//! returns, the frame that called it is entered again with the value, at the
//! address the call returns to (`returned_into`), in the same code.
//!
//! The rebuilt frame's caller word names the last frame below the stretch that
//! the interpreter knows, and its continuation says that a stretch lies
//! between (`Continuation::IntoStanding`), so that the pops pay nothing for
//! it.
//!
//! Whoever reads one of the frames of a stretch reads it where it stands
//! (`make_readable`): a `ScopeCursor` walks through the stretch, a frame of
//! optimized code answered from what the code's description says of it
//! (`heap::read_scopes`), with nothing written into it, and one of baseline
//! code, whose frame is the interpreter's but for its header, once that is
//! completed. A scope's frame object is kept in the frame's record, which a
//! collection follows, and the frame then leaves its code at its return, as one
//! the interpreter ends (`reified`).
//!
//! A frame is made the interpreter's once it is on top (`uncover`,
//! `returned_into`), and under others where a switch into optimized code takes
//! it in (`make_all_interpreted_down_to`), one of baseline code: one physical
//! frame at a time from the topmost down (`peel`), which then is the frame the
//! others stand below, a step whose cost is that frame's own. The stress mode
//! `SUSPEND_FRAMES` takes each into its object once it is on top (`suspend`). A
//! debugger's stop leaves them standing.
//!
//! A held stretch keeps the records of its frames that are to leave their code
//! (`jit::leaving`), so that a stretch above it has its own alone.

use crate::heap::read_scopes::{ReadFrame as CrossedFrame, ReadRegister};
use crate::heap::standing::KeptOfScopes;
use crate::heap::walk::{
    FromOutermost, MadeIn, PhysicalFrame, RunningScope, ScopeCursor, StackPosition,
};
use crate::heap::{ActivationReference, FrameReference, Heap, ObjectReference, Value};
use crate::interpreter::Mutator;
use ns_memory::CodeOffset;

use super::leaving::{LeavingFrame, LeavingRecords};
use super::macro_assembler::{Abi, Roles};
use super::materialize::{
    Callee, Described, WalkedFrame, caller_of, complete_header, return_address_of,
    return_address_place,
};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, SavedRegisters};
use super::{BodyIndex, Passes, Resumption};
use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::ops::Bound;
use std::rc::Rc;

/// The words of the entry block that say how the stretch was entered, which
/// an entry above it writes over.
const ENTERED_WORDS: [BlockWord; 4] = [
    BlockWord::RegisterBase,
    BlockWord::EnteredByCall,
    BlockWord::EnteredStackPointer,
    BlockWord::EnteredReturnAddress,
];

/// The frame an exit rebuilt above others, as the walk found it.
#[derive(Clone, Copy)]
pub(super) struct AboveStanding {
    /// Where its register 0 lies, and its header.
    pub(super) registers: StackPosition,
    pub(super) header: PhysicalFrame,
    /// Whether it runs a block, whose arguments a closure stub laid past its
    /// caller's slots.
    pub(super) past_slots: bool,
    /// The address its call returns to, or the return stub's where its caller
    /// is to leave its code.
    pub(super) return_address: u64,
}

/// A stretch of compiled frames below a frame that is the interpreter's.
pub(crate) struct HeldStretch {
    /// The rebuilt frame: the callee of the topmost that stands.
    callee: AboveStanding,
    /// Where register 0 lies of the outermost.
    entry: StackPosition,
    /// The stack's top as the interpreter left it below the stretch, which
    /// the frame above gives back when it is popped.
    top: StackPosition,
    entered: EnteredBy,
    entered_words: [u64; ENTERED_WORDS.len()],
    /// The records of those of its frames that are to leave their code.
    leaving: LeavingRecords,
    /// What is known of the bodies its frames stand in.
    known: Known,
    /// Those of its frames that are read.
    read: ReadFrames,
}

/// The frames of a held stretch that are read where they stand: the topmost
/// ones as far down as a reader came, and those from a frame with a record on,
/// which a reader found there with none between read. Forgotten where the words
/// may name what is gone or has moved (`forget_what_was_read`), and with the
/// stretch once it is returned into.
#[derive(Default)]
struct ReadFrames {
    /// Each by where its header lies.
    frames: BTreeMap<FromOutermost, ReadFrame>,
    /// Whether the topmost is among them.
    has_the_topmost: bool,
    /// What the code says at each return address met, by it.
    described: HashMap<u64, Rc<Described>>,
}

/// One of them.
struct ReadFrame {
    /// The frame as the callee of the one it returns to.
    itself: AboveStanding,
    /// Where its callee returns to, whatever word says so now.
    return_address: u64,
    /// The word its callee returns by; `None` for the topmost, whose is the
    /// stretch's own (`HeldStretch::callee`), and while its callee is not read,
    /// when it need not be known, since the frame has a record.
    returned_by: Option<StackPosition>,
    /// Whether the next of them further out is the one it returns to.
    leads_on: bool,
    described: Rc<Described>,
}

impl ReadFrames {
    /// The one whose own header is `frame`, if it is read.
    fn get(&self, frame: PhysicalFrame) -> Option<&ReadFrame> {
        self.frames.get(&frame.into())
    }

    /// The one whose own header is `frame`.
    fn read_at(&self, frame: PhysicalFrame) -> &ReadFrame {
        let Some(read) = self.get(frame) else {
            unreachable!("internal: whoever reads a frame that stands has it read first");
        };
        read
    }

    /// The one that `read`, one of them, returns to, where that is known.
    fn caller_of(&self, read: &ReadFrame) -> Option<&ReadFrame> {
        let below = ..FromOutermost::from(read.itself.header);
        let caller = self.frames.range(below).next_back();
        caller.filter(|_| read.leads_on).map(|(_, caller)| caller)
    }

    /// The next above `frame`.
    fn next_above(&self, frame: PhysicalFrame) -> Option<&ReadFrame> {
        let above = (
            Bound::Excluded(FromOutermost::from(frame)),
            Bound::Unbounded,
        );
        self.frames.range(above).next().map(|(_, read)| read)
    }

    /// The topmost, where it is read.
    fn topmost(&self) -> Option<&ReadFrame> {
        let topmost = self.frames.values().next_back();
        topmost.filter(|_| self.has_the_topmost)
    }
}

/// How many frames stand in each body, of those counted, and in all.
#[derive(Default)]
struct Stood {
    bodies: BTreeMap<BodyIndex, usize>,
    frames: usize,
}

impl Stood {
    fn add(&mut self, body: BodyIndex) {
        *self.bodies.entry(body).or_insert(0) += 1;
        self.frames += 1;
    }

    fn take(&mut self, body: BodyIndex) {
        let Some(frames) = self.bodies.get_mut(&body) else {
            unreachable!("internal: a frame counted stands in a body counted");
        };
        *frames -= 1;
        if *frames == 0 {
            self.bodies.remove(&body);
        }
        self.frames -= 1;
    }

    /// Names the bodies as a compaction did, by what `code_moved` was given.
    fn renumber(&mut self, moved: &[Option<(BodyIndex, u32)>]) {
        self.bodies = std::mem::take(&mut self.bodies)
            .into_iter()
            .map(|(body, frames)| (renumbered(body, moved), frames))
            .collect();
    }
}

fn renumbered(body: BodyIndex, moved: &[Option<(BodyIndex, u32)>]) -> BodyIndex {
    let Some((body, _)) = moved[body as usize] else {
        unreachable!("internal: a body a frame stands in is not reclaimed");
    };
    body
}

/// A frame of a stretch from which on down the bodies are known: HotSpot's
/// watermark (`prior-art/jdk`, `runtime/stackWatermark.hpp`). Whoever asked
/// had walked the stretch, and then it was returned into. Its frames run
/// without a step of the runtime's from there, so that nothing says how many
/// are left when an exit next leaves some standing; but none below this one
/// returns before this one does, whose callee returns into the return stub, as
/// for a frame that is to leave its code (`jit::leaving`). So a walk ends here,
/// and what was given up since is looked for below here only once control
/// comes back (`place_mark`).
pub(crate) struct Mark {
    /// Where its register 0 lies, and its header.
    registers: StackPosition,
    header: PhysicalFrame,
    body: BodyIndex,
    /// The bodies of it and of the frames below it, down to the stretch's
    /// outermost.
    stood: Stood,
}

impl Mark {
    fn renumber(&mut self, moved: &[Option<(BodyIndex, u32)>]) {
        self.body = renumbered(self.body, moved);
        self.stood.renumber(moved);
    }
}

/// What is known of the bodies the frames of a held stretch stand in.
enum Known {
    /// Nothing: no code was given up since a frame of it ran.
    Nothing,
    /// Those from the mark on down.
    Below(Mark),
    /// All of them.
    Everything(Stood),
}

/// How many frames of a stretch known run on past the return into it before
/// control comes back at the mark. One frame in so many leaves its code for
/// it, and an unlinking walks as many again at most.
const FRAMES_ABOVE_A_MARK: usize = 32;

/// Which bodies the held frames stand in, and those below the mark of the
/// stretch that runs, kept as they come and go. A body that was given up stays
/// for as long as a frame stands in it, and whoever unlinks another asks about
/// it again: an answer that walked the frames would cost the program's depth
/// each time.
///
/// A frame is walked once to learn its body, by the first who asks while it
/// stands (`bodies`), and once more as the stretch it is in is returned into,
/// at most `FRAMES_ABOVE_A_MARK` ahead of the return to it, to tell it to leave
/// where its body was given up (`place_mark`). Those that then ran on are
/// walked again by the next who asks. So an unlinking costs a step for each
/// frame pushed since the last, and two for each of the at most twice
/// `FRAMES_ABOVE_A_MARK` known frames that each return into a stretch lets run,
/// however deep the program stands.
#[derive(Default)]
pub(crate) struct StoodIn {
    all: Stood,
    /// How many steps down held stretches were taken so far.
    #[cfg(test)]
    pub(super) steps: std::cell::Cell<u64>,
}

impl HeldStretch {
    pub(super) fn callee(&self) -> &AboveStanding {
        &self.callee
    }

    pub(super) fn entry(&self) -> StackPosition {
        self.entry
    }

    pub(super) fn entered(&self) -> EnteredBy {
        self.entered
    }

    pub(super) fn leaving(&self) -> &LeavingRecords {
        &self.leaving
    }

    /// The frame below the stretch that the interpreter knows, or that it
    /// pushed and entered the stretch by.
    fn below(&self) -> ActivationReference {
        match self.entered {
            EnteredBy::APush(activation)
            | EnteredBy::ACall {
                sender: activation, ..
            } => activation,
        }
    }

    /// Whether `frame` is one of the stretch's: each lies above the frame
    /// below, which is one itself where the run loop entered the stretch by
    /// its push, and below the rebuilt frame.
    fn holds(&self, frame: PhysicalFrame) -> bool {
        let below = Heap::physical_frame_of(self.below());
        let first = match self.entered {
            EnteredBy::APush(_) => frame == below,
            EnteredBy::ACall { .. } => false,
        };
        (first || frame.is_above(below)) && self.callee.header.is_above(frame)
    }
}

/// What an exit leaves for the run loop's side to hold, once the frame above
/// is written (`hold`).
pub(crate) struct ToHold {
    callee: AboveStanding,
    entry: StackPosition,
    top: StackPosition,
}

/// Notes that the exit under way makes `callee` alone the interpreter's, and
/// that the frames below it stand. While a debugger is attached and stops too:
/// the code was compiled to keep every variable then, a collection asks no less
/// of the frames of baseline code (`standing::Description::fill_maps`), whoever
/// follows the frames an unwind pops has the unwinder pop them (`jit::cut`),
/// and a stop reads each where it stands.
pub(super) fn stand_below(mutator: &mut Mutator<'_>, entry: StackPosition, callee: AboveStanding) {
    mutator.jit.to_hold = Some(ToHold {
        callee,
        entry,
        top: mutator.heap.activation_stack_top(),
    });
}

/// Forgets what `stand_below` noted: the callee was not written after all.
pub(super) fn stand_below_none(mutator: &mut Mutator<'_>) {
    mutator.jit.to_hold = None;
}

/// Holds the frames the exit just taken left standing, if it did, and says
/// whether: `entered` is how the run loop came into the stretch. The frame
/// above them returns into them from here on.
pub(super) fn hold(mutator: &mut Mutator<'_>, entered: EnteredBy) -> bool {
    let Some(ToHold { callee, entry, top }) = mutator.jit.to_hold.take() else {
        forget_mark(mutator);
        return false;
    };
    if let EnteredBy::APush(_) = entered {
        mutator.heap.forget_entered_frame();
    }
    let above = mutator.heap.machine_activation_at(callee.header);
    mutator.heap.return_into_standing(above);
    let entered_words = ENTERED_WORDS.map(|word| mutator.jit.block.get(word.index()));
    let leaving = std::mem::take(&mut mutator.jit.leaving);
    let known = match mutator.jit.mark.take() {
        None => Known::Nothing,
        // The callee of the mark's frame returned, and it is the one written.
        Some(mark) if mark.registers == callee.registers => {
            let mut stood = mark.stood;
            stood.take(mark.body);
            mutator.jit.stood_in.all.take(mark.body);
            Known::Everything(stood)
        }
        Some(mark) => Known::Below(mark),
    };
    mutator.jit.held.push(HeldStretch {
        callee,
        entry,
        top,
        entered,
        entered_words,
        leaving,
        known,
        read: ReadFrames::default(),
    });
    mutator.jit.statistics.stretches_held += 1;
    true
}

/// Whether no frame is held, and none counted: what a test asks between runs.
#[cfg(all(test, debug_assertions))]
pub(super) fn holds_nothing(mutator: &Mutator<'_>) -> bool {
    let jit = &mutator.jit;
    jit.held.is_empty() && jit.mark.is_none() && jit.stood_in.all.frames == 0
}

/// Forgets the mark of the stretch that ran, whose frames are gone.
pub(super) fn forget_mark(mutator: &mut Mutator<'_>) {
    if let Some(mark) = mutator.jit.mark.take() {
        forget_stood(&mut mutator.jit.stood_in.all, &mark.stood);
    }
}

fn forget_stood(all: &mut Stood, stood: &Stood) {
    for (body, frames) in &stood.bodies {
        for _ in 0..*frames {
            all.take(*body);
        }
    }
}

/// One step down a held stretch: the frame `callee` returns into, and that
/// one as the callee of the next.
pub(super) struct Step {
    pub(super) frame: WalkedFrame,
    /// Whether the frame's record named it, the innermost not met yet.
    pub(super) leaves: bool,
    pub(super) next: AboveStanding,
}

/// The step from `callee`, whose caller `record` names where it is to leave.
pub(super) fn step_below(
    mutator: &Mutator<'_>,
    callee: &AboveStanding,
    leaving: &mut super::leaving::LeavingFrames<'_>,
) -> Step {
    #[cfg(test)]
    (mutator.jit.stood_in.steps).set(mutator.jit.stood_in.steps.get() + 1);
    let record = leaving.named_by(callee.return_address);
    let return_address = record.map_or(callee.return_address, |(original, _)| original);
    let Some(call) = mutator.jit.return_call(return_address_of(return_address)) else {
        unreachable!("internal: a frame that stands is returned into in an installed body");
    };
    let registers = match record {
        Some((_, registers)) => registers,
        None => caller_of(callee.registers, callee.past_slots, &call),
    };
    step_of(mutator, registers, return_address, call, record.is_some())
}

/// The step to the frame whose register 0 lies at `registers`, which waits for
/// `call` to return to `return_address`.
fn step_of(
    mutator: &Mutator<'_>,
    registers: StackPosition,
    return_address: u64,
    call: super::ReturnCall,
    leaves: bool,
) -> Step {
    let place = return_address_place(registers, call.frame_arguments);
    Step {
        frame: WalkedFrame {
            registers,
            return_address,
            call,
        },
        leaves,
        next: AboveStanding {
            registers,
            header: registers.header(call.frame_arguments),
            past_slots: call.from_a_block,
            return_address: mutator.heap.walked_word(place),
        },
    }
}

/// Makes the topmost frame of the held stretch at `index` the interpreter's,
/// with every scope it inlined, stopped at the call it waits for: the frame
/// above returns to it, unless that one was popped, `returned`. The others
/// stand below it from here on, or none are left and the stretch is gone.
/// Costs what the one frame does.
///
/// The frames above keep their words: a frame with one above it runs baseline
/// code, and an exit that rebuilds a waiting frame never writes the words of the
/// slots its call placed its arguments on (`materialize::rebuild`). One that was
/// popped leaves its return address in a register of the rebuilt frame, which a
/// trace for a debugger may read as a variable's where the send never ended: an
/// unwind ran an `ensure:` block above it instead.
fn peel(mutator: &mut Mutator<'_>, index: usize, returned: bool) -> bool {
    forget_read(mutator, index);
    if returned {
        let popped = mutator.jit.held[index].callee.header;
        mutator.heap.forget_popped_return_address(popped);
    }
    let held = &mutator.jit.held[index];
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
    let step = step_below(mutator, &held.callee, &mut leaving);
    let is_entry = step.frame.registers == held.entry;
    let (entered, below, top) = (held.entered, held.below(), held.top);
    let extent = mutator.heap.stack_extent();
    let exited_physical = mutator.jit.exited_physical.take();
    mutator.heap.view_frames_below(below, top);
    let callee = match (entered, is_entry) {
        (EnteredBy::APush(_), true) => None,
        _ => Some(Callee {
            registers: step.frame.registers,
            caller: Heap::physical_frame_of(below),
        }),
    };
    if callee.is_none() {
        mutator.heap.clear_return_address(below);
    }
    let record = mutator.jit.held[index].leaving.remove(step.frame.registers);
    debug_assert_eq!(record.is_some(), step.leaves);
    let was_optimized =
        super::materialize::rebuild_standing(mutator, &step.frame, callee, record.as_ref());
    let Some(innermost) = mutator.heap.top_activation() else {
        unreachable!("internal: the frame just written is the stack's");
    };
    if !returned {
        let left_at = mutator.heap.activation_stack_top();
        mutator.heap.restore_stack_above(extent);
        let above = mutator
            .heap
            .machine_activation_at(mutator.jit.held[index].callee.header);
        mutator.heap.return_to_rebuilt(above, innermost, left_at);
    }
    mutator.jit.exited_physical = exited_physical;
    mutator.jit.statistics.frames_peeled += 1;
    stands_no_more(mutator, index, &step.frame);
    if is_entry {
        mutator.jit.held.remove(index);
        return was_optimized;
    }
    let outermost = mutator.heap.machine_activation_at(step.next.header);
    mutator.heap.return_into_standing(outermost);
    mutator.jit.held[index].callee = step.next;
    was_optimized
}

/// Takes `frame`, the topmost, off what is known of the stretch at `index`.
fn stands_no_more(mutator: &mut Mutator<'_>, index: usize, frame: &WalkedFrame) {
    let held = &mut mutator.jit.held[index];
    let body = frame.call.body;
    let mut stood = match std::mem::replace(&mut held.known, Known::Nothing) {
        Known::Everything(stood) => stood,
        Known::Below(mark) if mark.registers == frame.registers => mark.stood,
        other => {
            held.known = other;
            return;
        }
    };
    stood.take(body);
    held.known = Known::Everything(stood);
    mutator.jit.stood_in.all.take(body);
}

/// Suspends every activation of the run at `floor` or above into its frame
/// object, and answers the topmost's (`Heap::suspend_activations`): those of the
/// interpreter's above the innermost held stretch, then the topmost of that one,
/// made the interpreter's once nothing lies above it, and so on, so that no frame
/// is rebuilt below another. Each costs what its exit and its suspension would.
#[cfg_attr(
    not(debug_assertions),
    expect(
        dead_code,
        reason = "only the stress mode SUSPEND_FRAMES suspends a run"
    )
)]
pub(crate) fn suspend<'gc>(
    mutator: &mut Mutator<'gc>,
    floor: StackPosition,
) -> Option<FrameReference<'gc>> {
    let mut suspended = None;
    loop {
        let index = (mutator.jit.held.len().checked_sub(1))
            .filter(|index| !floor.is_above(mutator.jit.held[*index].entry));
        let until = index.map_or(floor, |index| mutator.jit.held[index].callee.registers);
        #[cfg(debug_assertions)]
        crate::debugger::stepping::suspending(mutator, until);
        suspended = mutator.heap.suspend_next(until, suspended);
        let Some(index) = index else {
            return Some(suspended?.top);
        };
        let was_optimized = peel(mutator, index, true);
        if was_optimized && let Some(suspended) = &mut suspended {
            suspended.above_a_rebuilt_frame();
        }
    }
}

/// When a test looks at the frame control comes back to.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AtReturn {
    Stands,
    Rebuilt,
}

/// What `JitState::rebuild_at_return` runs; its answer counts while the frame
/// stands.
#[cfg(test)]
pub(crate) type RebuildAtReturn = fn(&mut Mutator<'_>, AtReturn) -> bool;

/// Every scope on the stack where control comes back to one, innermost first,
/// each read where it stands.
#[cfg(all(test, debug_assertions))]
pub(super) fn scopes_at_a_return<'gc>(
    mutator: &mut Mutator<'gc>,
    moment: AtReturn,
) -> Vec<ScopeCursor<'gc>> {
    read_all(mutator);
    let heap = &mutator.heap;
    let innermost = match moment {
        AtReturn::Stands => {
            let above = mutator.jit.held.last().expect("a frame stands");
            ScopeCursor::innermost_below(heap, above.callee.header)
        }
        AtReturn::Rebuilt => ScopeCursor::innermost(heap).expect("it was rebuilt"),
    };
    std::iter::successors(Some(innermost), |scope| scope.below(heap)).collect()
}

/// The callee of the innermost held stretch and the frames that stand below it,
/// innermost first, each read there: where each lies, and where the frame of
/// one that runs optimized code ends.
#[cfg(test)]
pub(super) fn innermost_stretch(
    mutator: &mut Mutator<'_>,
) -> Option<Vec<(StackPosition, Option<StackPosition>)>> {
    let index = mutator.jit.held.len().checked_sub(1)?;
    read_all_down_to(mutator, index, None);
    let held = &mutator.jit.held[index];
    let below = held.read.frames.values().rev().map(|read| {
        let registers = read.itself.registers;
        let layout = read.described.installed.layout;
        let end = (layout.passes_at_the_end).then(|| registers.register(layout.extent));
        (registers, end)
    });
    Some(
        std::iter::once((held.callee.registers, None))
            .chain(below)
            .collect(),
    )
}

/// Which words of the stack lie in a frame of optimized code that stands and was
/// read.
#[cfg(all(test, debug_assertions))]
pub(super) fn words_of_optimized(mutator: &Mutator<'_>) -> Vec<std::ops::Range<usize>> {
    let number = |position: StackPosition| {
        let number = StackPosition::OUTERMOST.register_at(position);
        number.expect("nothing lies below the outermost end") as usize
    };
    let mut words = Vec::new();
    for held in &mutator.jit.held {
        // Where the callee begins, unless it was not read.
        let mut end = held.read.has_the_topmost.then_some(held.callee.registers);
        for read in held.read.frames.values().rev() {
            if read.described.optimized.is_some()
                && let Some(end) = end
            {
                words.push(number(read.itself.registers)..number(end));
            }
            end = read.leads_on.then_some(read.itself.registers);
        }
    }
    words
}

/// The held stretch `frame` stands in, found by a binary search: the
/// stretches lie above one another, in their order.
fn index_holding(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<usize> {
    let held = &mutator.jit.held;
    let index = held.partition_point(|held| !held.callee.header.is_above(frame));
    held.get(index)?.holds(frame).then_some(index)
}

/// The held stretch `frame`, one of the interpreter's, returns into.
fn index_below(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<usize> {
    let held = &mutator.jit.held;
    let index = held.partition_point(|held| frame.is_above(held.callee.header));
    (held.get(index)?.callee.header == frame).then_some(index)
}

/// Has the frame with its header at `frame` read, and those of its stretch
/// above it, where it stands in a held one, and with `sender` the frame it
/// returns to as well, so that a cursor reads each as any of the interpreter's.
#[inline]
pub(crate) fn make_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    if !mutator.jit.held.is_empty() {
        make_held_readable(mutator, frame, sender);
    }
}

/// Has the frame read that `scope`, one that was, returns to, where another
/// frame than its own does.
#[inline]
pub(crate) fn make_sender_readable<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) {
    if let Some(name) = scope.name()
        && name.is_own()
    {
        make_readable(mutator, name.frame(), true);
    }
}

/// The scope that `scope`, one that was read, returns to, read where it stands
/// (`ScopeCursor::sender`).
#[inline]
pub(crate) fn sender<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<ScopeCursor<'gc>> {
    #[cfg(debug_assertions)]
    mutator.breakpoints.count_sender_asked();
    make_sender_readable(mutator, scope);
    scope.sender(&mutator.heap)
}

/// The scope `running` names, read again where it stands: a collection, or a
/// slot patched meanwhile, forgot what was read of it.
pub(crate) fn running<'gc>(mutator: &mut Mutator<'gc>, running: RunningScope) -> ScopeCursor<'gc> {
    make_readable(mutator, running.frame(), false);
    ScopeCursor::running(&mutator.heap, running)
}

#[cold]
#[inline(never)]
fn make_held_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    if let Some(index) = index_holding(mutator, frame) {
        read_down_to(mutator, index, frame);
        if sender
            && mutator.jit.held[index]
                .read
                .frames
                .contains_key(&frame.into())
        {
            read_caller_of(mutator, index, Some(frame));
        }
    }
    // The frame a stretch was entered at by its push may itself stand above
    // another.
    if sender && let Some(index) = index_below(mutator, frame) {
        read_caller_of(mutator, index, None);
    }
}

/// Reads the frame of the stretch at `index` with its header at
/// `frame`: with those between it and the next one read above, unless it has a
/// record, as each has whose object a reader was given. A search that goes on
/// from handler to handler goes on from there, however deep in the stretch that
/// is, although a collection between had what was read forgotten.
fn read_down_to(mutator: &mut Mutator<'_>, index: usize, frame: PhysicalFrame) {
    let read = &mutator.jit.held[index].read;
    if read.get(frame).is_some() || read_at_its_record(mutator, index, frame) {
        return;
    }
    let above = mutator.jit.held[index].read.next_above(frame);
    let mut last = above.map(|read| read.itself.header);
    while last.is_none_or(|last| last.is_above(frame)) {
        last = read_caller_of(mutator, index, last);
        debug_assert!(last.is_some(), "internal: the stretch holds the frame");
    }
}

/// Reads every frame of the stretch at `index` from the topmost down to the one
/// with its header at `frame`, or to the outermost for none, so that a cursor
/// walks down to it.
fn read_all_down_to(mutator: &mut Mutator<'_>, index: usize, frame: Option<PhysicalFrame>) {
    let mut last = read_caller_of(mutator, index, None);
    while let Some(read) = last
        && frame.is_none_or(|frame| read.is_above(frame))
    {
        last = read_caller_of(mutator, index, Some(read));
    }
}

/// Reads the one frame of the stretch at `index` with its header at
/// `frame`, where that frame has a record: a step, whatever stands above
/// it. Answers whether it had.
fn read_at_its_record(mutator: &mut Mutator<'_>, index: usize, frame: PhysicalFrame) -> bool {
    let Some(record) = mutator.jit.held[index].leaving.at_or_below(frame) else {
        return false;
    };
    let registers = record.registers;
    let step = step_to_record(mutator, record);
    let described = described_at(mutator, index, &step.frame);
    // The frame may be another, above the one with the record.
    if registers.header(described.installed.code.argument_count) != frame {
        return false;
    }
    read_step(mutator, index, step, described);
    true
}

/// The step that comes to the frame `record` is of.
fn step_to_record(mutator: &Mutator<'_>, record: &LeavingFrame) -> Step {
    let return_address = mutator.jit.zone_address() + u64::from(record.original.0);
    let Some(call) = mutator.jit.return_call(return_address_of(return_address)) else {
        unreachable!("internal: a frame that stands is returned into in an installed body");
    };
    step_of(mutator, record.registers, return_address, call, true)
}

/// Reads the frame of the stretch at `index` that `step`, one to its record,
/// comes to, unless it is read; answers where it lies.
fn read_with_record(mutator: &mut Mutator<'_>, index: usize, step: Step) -> PhysicalFrame {
    let header = step.next.header;
    let read = &mutator.jit.held[index].read;
    if !read.frames.contains_key(&header.into()) {
        let described = described_at(mutator, index, &step.frame);
        read_step(mutator, index, step, described);
    }
    header
}

/// Reads the outermost frame of the stretch at `index`, at its record where it
/// has one; answers where it lies.
fn read_outermost(mutator: &mut Mutator<'_>, index: usize) -> PhysicalFrame {
    let held = &mutator.jit.held[index];
    if let Some(record) = held.leaving.get(held.entry) {
        let step = step_to_record(mutator, record);
        return read_with_record(mutator, index, step);
    }
    read_all_down_to(mutator, index, None);
    let Some((_, outermost)) = mutator.jit.held[index].read.frames.first_key_value() else {
        unreachable!("internal: a stretch has a frame");
    };
    outermost.itself.header
}

/// How many stretches are held, and the interpreter's frame above the innermost.
pub(crate) fn innermost_held(mutator: &Mutator<'_>) -> Option<(usize, PhysicalFrame)> {
    let held = &mutator.jit.held;
    Some((held.len(), held.last()?.callee.header))
}

/// Reads every held frame where it stands, for whoever walks the whole stack.
pub(crate) fn read_all(mutator: &mut Mutator<'_>) {
    for index in 0..mutator.jit.held.len() {
        read_all_down_to(mutator, index, None);
    }
}

/// Has every held frame keep the current classes of the scopes it inlined, and
/// of its own body where no word of it holds that one: what whoever changes the
/// class of an object or a superclass does first. The code finds them from
/// both, and would find others afterwards, where a scope of the interpreter's
/// runs on in the class it was entered at. Such a frame leaves its code at its
/// callee's return. Costs what `read_all` does.
///
/// An inlined scope that addresses its own slots keeps the guard and the entered
/// level its push would have recorded as well, by which the interpreter goes on.
/// No program compiled from source has one, only an image may.
pub(crate) fn keep_classes(mutator: &mut Mutator<'_>) {
    read_all(mutator);
    for index in 0..mutator.jit.held.len() {
        keep_guards(mutator, index);
        let held = &mutator.jit.held[index];
        // The objects of one set apart have them.
        let frames: Vec<PhysicalFrame> = (held.read.frames.values())
            .map(|read| read.itself)
            .filter(|frame| {
                !(held.leaving.get(frame.registers)).is_some_and(LeavingFrame::is_apart)
            })
            .map(|frame| frame.header)
            .collect();
        for frame in frames {
            let mut classes = mutator.heap.read_classes(frame);
            if mutator.heap.holds_its_class(frame) {
                classes.retain(|(scope, _)| *scope != RunningScope::OWN);
            }
            if !classes.is_empty() {
                kept_of_read(mutator, index, frame).borrow_mut().classes = classes;
            }
        }
    }
}

/// `keep_classes` for the guards of the stretch at `index`, each kept as it was
/// before the first change.
fn keep_guards(mutator: &mut Mutator<'_>, index: usize) {
    let scopes: Vec<(PhysicalFrame, u16)> = (mutator.jit.held[index].read.frames.values())
        .flat_map(|read| {
            let inlined =
                (read.described.scopes()).filter(|scope| scope.is_inlined_with_own_slots());
            inlined.map(|scope| (read.itself.header, scope.number()))
        })
        .collect();
    for (frame, scope) in scopes {
        let guard = mutator.heap.read_guard(RunningScope::inlined(frame, scope));
        let kept = kept_of_read(mutator, index, frame);
        if let Entry::Vacant(first) = kept.borrow_mut().guards.entry(scope) {
            #[cfg(debug_assertions)]
            assert!(
                relies_on(mutator, index, frame, guard.0),
                "internal: a copy relies on the application a scope it inlined runs on"
            );
            first.insert(guard);
        }
    }
}

/// Whether the copy that the frame `frame`, one read of the stretch at `index`,
/// stands in relied on the application that `guard` is of, so that a full
/// collection keeps its ids (`super::copied_applications`).
#[cfg(debug_assertions)]
fn relies_on(
    mutator: &Mutator<'_>,
    index: usize,
    frame: PhysicalFrame,
    guard: crate::mixin::DispatchId,
) -> bool {
    let read = mutator.jit.held[index].read.read_at(frame);
    let call = (mutator.jit).return_call(return_address_of(read.return_address));
    call.is_some_and(|call| {
        let body = &mutator.jit.bodies[call.body as usize];
        body.depended_on_guards().contains(&guard)
    })
}

/// Reads where it stands the frame of the stretch at `index` that the one read
/// at `callee` returns to, for none the topmost, and has cursors go on from there
/// into it; answers where it lies, `None` past the outermost. Costs what the one
/// frame does, and nothing where it was read, what its code says of its return
/// address found once for all that stand there.
fn read_caller_of(
    mutator: &mut Mutator<'_>,
    index: usize,
    callee: Option<PhysicalFrame>,
) -> Option<PhysicalFrame> {
    let held = &mutator.jit.held[index];
    let above = match callee {
        None => {
            if let Some(topmost) = held.read.topmost() {
                return Some(topmost.itself.header);
            }
            held.callee
        }
        Some(callee) => {
            let read = held.read.read_at(callee);
            if read.itself.registers == held.entry {
                return None;
            }
            if let Some(caller) = held.read.caller_of(read) {
                return Some(caller.itself.header);
            }
            read.itself
        }
    };
    let met = callee.map(|_| above.registers);
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, met);
    let step = step_below(mutator, &above, &mut leaving);
    let header = step.next.header;
    if !held.read.frames.contains_key(&header.into()) {
        let described = described_at(mutator, index, &step.frame);
        read_step(mutator, index, step, described);
    }
    let held = &mut mutator.jit.held[index];
    let interpreters = held.callee.header;
    let returned_by = callee.map(|callee| {
        let Some(read) = held.read.frames.get_mut(&callee.into()) else {
            unreachable!("internal: it was read");
        };
        read.leads_on = true;
        let arguments = read.described.installed.code.argument_count;
        return_address_place(read.itself.registers, arguments)
    });
    let Some(read) = held.read.frames.get_mut(&header.into()) else {
        unreachable!("internal: it is read");
    };
    read.returned_by = returned_by;
    match callee {
        None => {
            held.read.has_the_topmost = true;
            mutator.heap.cross_into(interpreters, header);
        }
        Some(callee) => {
            let callee = (callee, above.registers);
            mutator.heap.link_read(interpreters, callee, header);
        }
    }
    Some(header)
}

/// What the code of `frame`, one of the stretch at `index`, says of it where it
/// waits.
fn described_at(mutator: &Mutator<'_>, index: usize, frame: &WalkedFrame) -> Rc<Described> {
    let known = &mutator.jit.held[index].read.described;
    match known.get(&frame.return_address) {
        Some(described) => Rc::clone(described),
        None => Rc::new(Described::frame_of(mutator, frame)),
    }
}

/// Reads the frame `step` came to, which `described` describes.
fn read_step(mutator: &mut Mutator<'_>, index: usize, step: Step, described: Rc<Described>) {
    let held = &mutator.jit.held[index];
    let walked = step.frame;
    let is_entry = walked.registers == held.entry;
    let pushed = match held.entered {
        EnteredBy::APush(activation) if is_entry => Some(activation),
        _ => None,
    };
    let (above, below) = (held.callee.header, held.below());
    let kept = (held.leaving.get(walked.registers)).and_then(|record| record.kept.clone());
    let header = step.next.header;
    let crossed = if described.optimized.is_some() {
        let classes = {
            let kept = kept.as_ref().map(|kept| kept.borrow());
            // The objects of one set apart have them.
            if kept.as_ref().is_some_and(|kept| kept.is_apart) {
                Vec::new()
            } else {
                let kept = kept.as_ref().map_or(&[][..], |kept| &kept.classes);
                described.classes(mutator, walked.registers, kept)
            }
        };
        described.name_codes(&mut mutator.heap);
        Some(CrossedFrame {
            registers: walked.registers,
            described: Rc::clone(&described),
            classes,
            kept,
            pushed,
            below: None,
        })
    } else {
        let object = kept.and_then(|kept| KeptOfScopes::found_for(&kept.borrow().objects, 0));
        complete_header(mutator, &walked, &described.installed, pushed, object);
        None
    };
    let read = &mut mutator.jit.held[index].read;
    (read.described).insert(walked.return_address, Rc::clone(&described));
    let frame = ReadFrame {
        itself: step.next,
        return_address: walked.return_address,
        returned_by: None,
        leads_on: false,
        described,
    };
    read.frames.insert(header.into(), frame);
    (mutator.heap).note_read(above, header, is_entry, crossed);
    if is_entry && pushed.is_none() {
        let sender = Heap::physical_frame_of(below);
        (mutator.heap).link_read(above, (header, walked.registers), sender);
    }
    mutator.jit.statistics.frames_read += 1;
}

/// Forgets which frames of the stretch at `index` were read: what whoever
/// changes a word its frames return by does first.
fn forget_read(mutator: &mut Mutator<'_>, index: usize) {
    let held = &mut mutator.jit.held[index];
    if !held.read.frames.is_empty() {
        held.read = ReadFrames::default();
        let above = held.callee.header;
        mutator.heap.forget_crossing(above);
    }
}

/// Forgets which held frames were read: what was read of them is no root, so that
/// whoever moves or reclaims objects, or moves code, says so first.
pub(super) fn forget_what_was_read(mutator: &mut Mutator<'_>) {
    for index in 0..mutator.jit.held.len() {
        forget_read(mutator, index);
    }
}

/// Sets the whole frame of `running`, a scope of optimized code that was read,
/// apart, unless it is: each scope's registers go into an `Array` its frame
/// object leads to, which from here on is all there is of them, and the frame
/// leaves its code at its callee's return. One that runs on what its code made
/// no object of has one from here on.
#[cold]
pub(crate) fn set_apart(mutator: &mut Mutator<'_>, running: RunningScope) {
    let Some((index, frame)) = read_frame_of(mutator, running.frame()) else {
        unreachable!("internal: a frame of optimized code that is read stands in a stretch");
    };
    let kept = kept_of_read(mutator, index, frame);
    if kept.borrow().is_apart {
        return;
    }
    let read = mutator.jit.held[index].read.read_at(frame);
    let (registers, described) = (read.itself.registers, Rc::clone(&read.described));
    super::materialize::set_apart(mutator, registers, &described, &kept);
}

/// The frame object of `scope`, which a debugger is about to write or to make a
/// block over: it goes on interpreted, and a register it holds nothing in reads
/// nil by reference, never what a callee left there. A frame of optimized code
/// that stands is set apart, and one of baseline code, whose registers are the
/// interpreter's, leaves its code at its callee's return as well.
pub(crate) fn opened<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> FrameReference<'gc> {
    let Some((index, frame)) = standing_place(mutator, scope) else {
        if let Some(activation) = scope.activation() {
            mutator.heap.nil_tainted_registers(activation);
            mutator.heap.clear_compiled(activation);
        }
        return scope.reified(&mut mutator.heap);
    };
    if let Some(running) = scope.compiled() {
        set_apart(mutator, running);
    }
    let object = reified(mutator, scope);
    let own = number_in_copy(scope);
    let kept = kept_of_read(mutator, index, frame);
    kept.borrow_mut().interpreted.insert(own);
    let code = scope.code(&mutator.heap);
    let program_counter = scope.program_counter(&mutator.heap);
    // Where the scope it inlined begins, or the callee it waits for.
    let described = &mutator.jit.held[index].read.read_at(frame).described;
    let until = inlined_by(described, own)
        .map(|(_, further_in)| further_in)
        .unwrap_or_else(|| super::materialize::callee_of_call(&code, program_counter, 0).start);
    (mutator.heap).nil_tainted_of_standing(object, &code, program_counter, until);
    object
}

/// The number of the scope the one numbered `own` inlined at the call where
/// `described` has it stand, and how far its registers lie above that one's;
/// `None` where that call entered a frame.
fn inlined_by(described: &Described, own: u16) -> Option<(u16, u16)> {
    let mut above = None;
    for each in described.scopes() {
        if each.number() == own {
            return above.map(|(number, offset): (u16, u16)| (number, offset - each.offset()));
        }
        above = Some((each.number(), each.offset()));
    }
    None
}

/// The scopes the block of `scope`, one that was read, was made in: that one, the
/// one whose block it runs was made in, and so on (`maker`). At most as many as
/// blocks nest.
pub(crate) fn makers<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) -> Vec<MadeIn<'gc>> {
    let mut makers = Vec::new();
    let mut inner = MadeIn::Running(scope);
    while let Some(maker) = maker(mutator, inner) {
        makers.push(maker);
        inner = maker;
    }
    makers
}

/// The scope the block that `inner` runs was made in, read where it stands;
/// `None` of one that runs no block. A block the code never made was made in a
/// scope of the same frame, which the code says, so that nothing is made for it.
pub(crate) fn maker<'gc>(mutator: &mut Mutator<'gc>, inner: MadeIn<'gc>) -> Option<MadeIn<'gc>> {
    let unmade = inner
        .running()
        .and_then(|scope| maker_of_unmade(mutator, scope));
    if let Some(maker) = unmade {
        return Some(MadeIn::Running(maker));
    }
    let captured = match inner {
        MadeIn::Running(scope) => scope.captured(&mutator.heap),
        MadeIn::Returned(frame) => mutator.heap.frame_captured(frame),
    };
    captured.map(|frame| made_in(mutator, frame))
}

/// The scope the block that `scope`, one that was read, runs was made in, where
/// its code never made the block: one of the same frame.
pub(crate) fn maker_of_unmade<'gc>(
    mutator: &Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<ScopeCursor<'gc>> {
    let maker = (mutator.heap.read_scope(scope.compiled()?)).maker_of_unmade()?;
    Some(ScopeCursor::running(&mutator.heap, maker))
}

fn made_in<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) -> MadeIn<'gc> {
    scope_of(mutator, frame).map_or(MadeIn::Returned(frame), MadeIn::Running)
}

/// Has each scope that the block of `scope` was made in (`makers`) keep a record
/// where it stands, so that the next who asks for it from a frame as deep finds
/// it without the frames between, however many stand there.
pub(crate) fn keep_makers_found<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) {
    for maker in makers(mutator, scope) {
        if let Some(scope) = maker.running() {
            keep_found(mutator, scope);
        }
    }
}

/// `keep_makers_found` of one scope, `scope` itself.
pub(crate) fn keep_found<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) {
    if let Some((index, frame)) = standing_place(mutator, scope) {
        kept_of_read(mutator, index, frame);
    }
}

/// The scope that `waiting`, one that waits at a call, called, within which
/// `inner` runs: `inner` itself, or the one of those it returns to in turn that
/// returns to `waiting`. `None` where none does.
///
/// A stretch that `waiting` does not stand in is passed at once. The frame
/// found keeps a record, as those a block was made in do (`keep_makers_found`),
/// so that whoever asks again while `waiting` waits at that call walks nothing,
/// however many frames stand between.
pub(crate) fn called_by<'gc>(
    mutator: &mut Mutator<'gc>,
    waiting: ScopeCursor<'gc>,
    inner: ScopeCursor<'gc>,
) -> Option<ScopeCursor<'gc>> {
    let place = standing_place(mutator, waiting);
    let mut above = inner;
    let mut stands_in = (above.name()).and_then(|name| index_holding(mutator, name.frame()));
    // The stretch whose outermost frame, which the run loop pushed, `above` is:
    // its header says what it returns to.
    let mut pushed = None;
    loop {
        if let Some(index) = stands_in {
            if let Some((_, frame)) = place.filter(|(holding, _)| *holding == index) {
                if let Some(pushed) = pushed {
                    above = keep_outermost(mutator, pushed);
                }
                return called_in_stretch(mutator, (index, frame), waiting, above);
            }
            let held = &mutator.jit.held[index];
            above = ScopeCursor::standing(held.below());
            pushed = matches!(held.entered, EnteredBy::APush(_)).then_some(index);
            if pushed.is_none() && above.is_at(waiting) {
                return Some(keep_outermost(mutator, index));
            }
        }
        stands_in = (above.name()).and_then(|name| index_below(mutator, name.frame()));
        if stands_in.is_none() {
            let sender = above.sender(&mutator.heap)?;
            if sender.is_at(waiting) {
                return Some(pushed.map_or(above, |index| keep_outermost(mutator, index)));
            }
            above = sender;
            pushed = None;
        }
    }
}

/// `called_by` for `waiting` in the frame at `frame` of the stretch at `index`,
/// which `inner` stands in as well, or right above.
fn called_in_stretch<'gc>(
    mutator: &mut Mutator<'gc>,
    (index, frame): (usize, PhysicalFrame),
    waiting: ScopeCursor<'gc>,
    inner: ScopeCursor<'gc>,
) -> Option<ScopeCursor<'gc>> {
    let read = mutator.jit.held[index].read.read_at(frame);
    let registers = read.itself.registers;
    if let Some((number, _)) = inlined_by(&read.described, number_in_copy(waiting)) {
        let inlined = RunningScope::inlined(frame, number);
        return Some(ScopeCursor::running(&mutator.heap, inlined));
    }
    // The next above with a record is the one called, if that one was asked for
    // before.
    let next = (mutator.jit.held[index].leaving.from(registers))
        .find(|record| record.registers != registers)
        .map(|record| step_to_record(mutator, record));
    if let Some(step) = next {
        let next = read_with_record(mutator, index, step);
        if read_caller_of(mutator, index, Some(next)) == Some(frame) {
            let next = RunningScope::own_of(next);
            return Some(ScopeCursor::running(&mutator.heap, next));
        }
    }
    let mut above = inner;
    while let Some(sender) = sender(mutator, above) {
        if sender.is_at(waiting) {
            if let Some((index, frame)) = standing_place(mutator, above) {
                kept_of_read(mutator, index, frame);
            }
            return Some(above);
        }
        above = sender;
    }
    None
}

/// The own scope of the outermost frame of the stretch at `index`, which keeps a
/// record from here on.
fn keep_outermost<'gc>(mutator: &mut Mutator<'gc>, index: usize) -> ScopeCursor<'gc> {
    let outermost = read_outermost(mutator, index);
    kept_of_read(mutator, index, outermost);
    ScopeCursor::running(&mutator.heap, RunningScope::own_of(outermost))
}

/// Has the running scope of `frame`, where it stands in optimized code, set
/// apart, so that its registers lie where a block of a debugger's that names them
/// by reference finds them: the code keeps wherever it likes those that no block
/// of the program names.
pub(crate) fn make_reachable<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) {
    let scope = scope_of(mutator, frame);
    if let Some(running) = scope.and_then(ScopeCursor::compiled) {
        set_apart(mutator, running);
    }
}

/// Has the activation of `frame` keep its registers past its return, wherever it
/// runs: a block a debugger made reads them.
pub(crate) fn retain_registers<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) {
    let scope = scope_of(mutator, frame);
    let place = scope.and_then(|scope| Some((scope, standing_place(mutator, scope)?)));
    let Some((scope, (index, frame))) = place else {
        return mutator.heap.frame_retain_registers(frame);
    };
    let kept = kept_of_read(mutator, index, frame);
    kept.borrow_mut().retain.insert(number_in_copy(scope));
}

/// Whether the activation `activation` keeps its registers past its return: by
/// its header, or, of a frame of baseline code that stands, by what is kept of it
/// until it leaves its code (`retain_registers`), whose header does not say so.
pub(super) fn keeps_registers(mutator: &Mutator<'_>, activation: ActivationReference) -> bool {
    if mutator.heap.retains_registers(activation) {
        return true;
    }
    let frame = Heap::physical_frame_of(activation);
    let kept = index_holding(mutator, frame).and_then(|index| {
        let held = &mutator.jit.held[index];
        let read = held.read.get(frame)?;
        held.leaving.get(read.itself.registers)?.kept.as_ref()
    });
    kept.is_some_and(|kept| kept.borrow().retain.contains(&RunningScope::OWN))
}

/// The body the frame `frame` of optimized code, one that was read, stands in and
/// goes on in once its callee returned, and how far from the body's start; `None`
/// where it is to leave the code then.
pub(super) fn stays_in(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<(BodyIndex, u32)> {
    let (index, frame) = read_frame_of(mutator, frame)?;
    let held = &mutator.jit.held[index];
    let read = held.read.read_at(frame);
    let address = return_address_of(read.return_address);
    let body = mutator.jit.return_call(address)?.body;
    let installed = &mutator.jit.bodies[body as usize];
    if held.leaving.get(read.itself.registers).is_some() || installed.given_up {
        return None;
    }
    let offset = u32::try_from(read.return_address - mutator.jit.zone_address()).ok()?;
    Some((body, offset - installed.start))
}

/// The scope `frame` runs as, read where it stands in a held stretch, or in its
/// object while it is suspended; `None` of one that has returned.
fn scope_of<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: FrameReference<'gc>,
) -> Option<ScopeCursor<'gc>> {
    // One that is suspended stands nowhere, and is read in its object.
    if let Some(physical) = mutator.heap.physical_frame_of_frame(frame) {
        make_readable(mutator, physical, false);
    }
    ScopeCursor::of_running_frame(&mutator.heap, frame)
}

/// The held stretch the frame of `scope` stands in and where that one lies, read if
/// it was not; `None` for one of the interpreter's.
fn standing_place<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<(usize, PhysicalFrame)> {
    let frame = scope.name()?.frame();
    make_readable(mutator, frame, false);
    read_frame_of(mutator, frame)
}

/// The number of `scope` in the copy it runs in, that of a frame's own body where
/// it is one.
fn number_in_copy(scope: ScopeCursor<'_>) -> u16 {
    scope
        .compiled()
        .map_or(RunningScope::OWN, RunningScope::number)
}

/// Makes `frame`, and every frame above it on the stack, the interpreter's, for
/// whoever takes them all into one: frames of baseline code, which are as large
/// as the interpreter's and rebuilt where they stand, below others.
pub(super) fn make_all_interpreted_down_to(mutator: &mut Mutator<'_>, frame: PhysicalFrame) {
    while let Some(index) = mutator.jit.held.len().checked_sub(1)
        && mutator.jit.held[index].callee.header.is_above(frame)
    {
        #[cfg(debug_assertions)]
        assert!(
            !topmost_is_optimized(mutator, index),
            "internal: a frame of optimized code is rebuilt on top alone"
        );
        peel(mutator, index, false);
    }
}

/// Whether the topmost frame of the stretch at `index` runs optimized code.
#[cfg(debug_assertions)]
fn topmost_is_optimized(mutator: &Mutator<'_>, index: usize) -> bool {
    let held = &mutator.jit.held[index];
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
    let step = step_below(mutator, &held.callee, &mut leaving);
    Described::frame_of(mutator, &step.frame)
        .optimized
        .is_some()
}

/// The held stretch the frame with a scope at `frame` stands in, which was read,
/// and where that frame's own header lies.
fn read_frame_of(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<(usize, PhysicalFrame)> {
    if mutator.jit.held.is_empty() {
        return None;
    }
    let index = index_holding(mutator, frame)?;
    mutator.jit.held[index].read.read_at(frame);
    Some((index, frame))
}

/// What is kept of the frame `frame`, one read of the stretch at `index`,
/// which leaves its code at its callee's return from here on.
fn kept_of_read(
    mutator: &mut Mutator<'_>,
    index: usize,
    frame: PhysicalFrame,
) -> Rc<RefCell<KeptOfScopes>> {
    let return_stub = mutator.jit.leaving_frames().return_stub();
    let zone = mutator.jit.zone_address();
    let held = &mut mutator.jit.held[index];
    let read = held.read.read_at(frame);
    let registers = read.itself.registers;
    if held.leaving.get(registers).is_none() {
        let Ok(original) = u32::try_from(read.return_address - zone) else {
            unreachable!("internal: a frame returns into the code zone");
        };
        match read.returned_by {
            Some(word) => mutator.heap.set_walked_word(word, return_stub),
            None => held.callee.return_address = return_stub,
        }
        mutator.jit.statistics.leaving_frames += 1;
        let record = LeavingFrame::new(registers, CodeOffset(original));
        held.leaving.insert(record);
    }
    let Some(record) = held.leaving.get_mut(registers) else {
        unreachable!("internal: it has one now");
    };
    let kept = Rc::clone(record.kept.get_or_insert_default());
    (mutator.heap).read_with(held.callee.header, frame, &kept);
    kept
}

/// The frame object of `scope`, made on the first call and the same on every
/// later one. One of a scope that stands is kept in the frame's record, which
/// has every collection follow it and every rebuilding name it in the scope's
/// header; the frame's code neither knows it nor ends it, so that the frame
/// leaves the code at its return. A scope that runs on what is no object yet, a
/// block its code never made or a raw `Float64`, is set apart first, whose frame
/// object names it.
pub(crate) fn reified<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> FrameReference<'gc> {
    let found = scope
        .name()
        .and_then(|name| read_frame_of(mutator, name.frame()));
    let Some((index, frame)) = found else {
        return scope.reified(&mut mutator.heap);
    };
    let (object, scope) = match scope.compiled() {
        None => (scope.reified(&mut mutator.heap), RunningScope::OWN),
        Some(running) => {
            let read = mutator.heap.read_scope(running);
            if let Some(object) = read.object() {
                return object;
            }
            if !read.runs_on_objects() {
                set_apart(mutator, running);
                let object = mutator.heap.read_scope(running).object();
                return object.expect("internal: each scope set apart has one");
            }
            let (receiver, closure) = (read.receiver(), read.closure());
            let object = (mutator.heap).reify_read_scope(running, receiver, closure);
            (object, running.number())
        }
    };
    let word = mutator.heap.frame_word(object);
    let kept = kept_of_read(mutator, index, frame);
    let objects = &mut kept.borrow_mut().objects;
    if !objects.contains(&(scope, word)) {
        objects.push((scope, word));
    }
    object
}

/// The receiver of `scope`, which a frame of optimized code that stands may have
/// made no object of: a double is boxed for the reader, as a number has no
/// identity (`r[semantics.value.identity]`), and for a block the frame is set
/// apart.
pub(crate) fn receiver<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) -> Value<'gc> {
    let Some(running) = scope.compiled() else {
        return scope.receiver(&mutator.heap);
    };
    let held = mutator.heap.read_scope(running).held_receiver();
    made_for_reader(mutator, running, held)
        .unwrap_or_else(|| mutator.heap.read_scope(running).receiver())
}

/// Register `register` of `scope`, which the caller knows to hold a value: of a
/// frame of optimized code that stands from where the code's description says,
/// one it made no object of as `receiver` has it.
pub(crate) fn register<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    register: u16,
) -> Value<'gc> {
    if let Some(running) = scope.compiled()
        && let Some(held) = mutator.heap.read_scope(running).held(register)
        && let Some(value) = made_for_reader(mutator, running, held)
    {
        return value;
    }
    scope.register(&mutator.heap, register)
}

/// The value `held` of `running`, one of a frame of optimized code that stands;
/// `None` for a block no one had made, which there is once the frame is set apart
/// for it.
fn made_for_reader<'gc>(
    mutator: &mut Mutator<'gc>,
    running: RunningScope,
    held: ReadRegister<'gc>,
) -> Option<Value<'gc>> {
    match held {
        ReadRegister::Value(value) => Some(value),
        ReadRegister::Double(bits) => Some(mutator.new_float(f64::from_bits(bits))),
        ReadRegister::Block => {
            set_apart(mutator, running);
            None
        }
    }
}

/// `ScopeCursor::shown` of `register`, also where the code made no object of it.
pub(crate) fn shown<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    register: u16,
) -> Option<Value<'gc>> {
    if scope.compiled().is_none() {
        return scope.shown(&mutator.heap, register);
    }
    let shows = scope.shows(&mutator.heap, register);
    shows.then(|| self::register(mutator, scope, register))
}

/// The closure `scope` runs, if it runs one: a frame of optimized code that never
/// made it is set apart for it.
pub(crate) fn closure<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<ObjectReference<'gc>> {
    if let Some(running) = scope.compiled()
        && (mutator.heap.read_scope(running).maker_of_unmade()).is_some()
    {
        set_apart(mutator, running);
    }
    scope.closure(&mutator.heap)
}

/// Stores `value` in register `register` of `scope`. A frame of optimized code
/// that stands keeps none of its values where it could be written, since its code
/// may keep one word for several registers and none for a constant: it is set apart
/// for an object, and has any other value in its record, which allocates nothing.
/// It leaves the code at its return, as one the interpreter goes on with.
pub(crate) fn set_register<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    register: u16,
    value: Value<'gc>,
) {
    let Some(running) = scope.compiled() else {
        return scope.set_register(&mut mutator.heap, register, value);
    };
    if value.as_object().is_some() {
        set_apart(mutator, running);
    }
    let read = mutator.heap.read_scope(running);
    if let Some(object) = read.object().filter(|_| read.is_apart()) {
        return mutator.heap.frame_set_local(object, register, value);
    }
    let Some((index, frame)) = read_frame_of(mutator, running.frame()) else {
        unreachable!("internal: a frame of optimized code that is read stands in a stretch");
    };
    let register = mutator.heap.read_scope(running).number_in_frame(register);
    let bits = mutator.heap.machine_word_of(value);
    let kept = kept_of_read(mutator, index, frame);
    let written = &mut kept.borrow_mut().written;
    match written.iter_mut().find(|(each, _)| *each == register) {
        Some((_, before)) => *before = bits,
        None => written.push((register, bits)),
    }
}

/// The scope directly above the running one of `frame` on the stack, the one it
/// sent to: in its stretch, the outermost of the one a call of it entered, or
/// the interpreter's next frame. `None` for the innermost.
pub(crate) fn scope_above<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: FrameReference<'gc>,
) -> Option<ScopeCursor<'gc>> {
    let physical = mutator.heap.physical_frame_of_frame(frame)?;
    if mutator.jit.held.is_empty() {
        return ScopeCursor::of_running_frame(&mutator.heap, frame)?
            .interpreted_above(&mutator.heap);
    }
    if let Some(index) = index_holding(mutator, physical) {
        read_all_down_to(mutator, index, Some(physical));
        let above = mutator.jit.held[index].callee.header;
        let above = ScopeCursor::standing(mutator.heap.machine_activation_at(above));
        return std::iter::successors(Some(above), |scope| scope.below(&mutator.heap))
            .take_while(|scope| !scope.is_scope_of(&mutator.heap, frame))
            .last();
    }
    let below = |held: &HeldStretch| Heap::physical_frame_of(held.below());
    let index = (mutator.jit.held).partition_point(|held| physical.is_above(below(held)));
    let called = mutator.jit.held.get(index).is_some_and(|held| {
        below(held) == physical && matches!(held.entered, EnteredBy::ACall { .. })
    });
    if called {
        let outermost = RunningScope::own_of(read_outermost(mutator, index));
        return Some(ScopeCursor::running(&mutator.heap, outermost));
    }
    ScopeCursor::of_running_frame(&mutator.heap, frame)?.interpreted_above(&mutator.heap)
}

/// What an unwind does once it popped the frame above the innermost held
/// stretch: takes off the stack each frame that it only passes -- one that has
/// no object to end, carries no unwind marker and is not the one the run loop
/// pushed --, as its return would have, and makes the next the interpreter's.
#[cold]
#[inline(never)]
pub(crate) fn uncover(mutator: &mut Mutator<'_>, passes: Passes) {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: a frame returns into a stretch that is held");
    };
    forget_read(mutator, index);
    let mut described: HashMap<u64, Rc<Described>> = HashMap::new();
    while let Passes::DownTo(target) = passes {
        let held = &mutator.jit.held[index];
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let step = step_below(mutator, &held.callee, &mut leaving);
        let frame = step.frame;
        let has_object = (held.leaving.get(frame.registers))
            .and_then(|record| record.kept.as_ref())
            .is_some_and(|kept| {
                let kept = kept.borrow();
                !(kept.objects.is_empty() && kept.written.is_empty())
            });
        let header = step.next.header;
        let is_target = target.is_some_and(|target| !header.is_above(target));
        let said = described
            .entry(frame.return_address)
            .or_insert_with(|| Rc::new(Described::frame_of(mutator, &frame)));
        let code = &said.installed.code;
        if frame.registers == held.entry
            || has_object
            || is_target
            || said.installed.reifies
            || code.unwind_marker.is_some()
        {
            break;
        }
        let counted = match code.kind {
            crate::bytecode::CodeKind::Block => mutator.heap.walked_counts(header),
            _ => true,
        };
        let activations = said.activations() - i64::from(!counted);
        mutator.heap.adjust_counted_depth(-activations);
        stands_no_more(mutator, index, &frame);
        let held = &mut mutator.jit.held[index];
        held.callee = step.next;
        if step.leaves {
            held.leaving.remove(frame.registers);
        }
        mutator.jit.statistics.frames_passed += 1;
    }
    peel(mutator, index, true);
}

/// Has the headers of the frames of baseline code that stand among the `count`
/// below `activation` written where they stand, down to the first of optimized
/// code that stands: for the walks that decide what to compile or to switch
/// into optimized code, which end there (`below_unless_held`). Costs a step a
/// frame.
pub(super) fn make_baseline_callers_readable(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    count: usize,
) {
    if mutator.jit.held.is_empty() {
        return;
    }
    let mut current = activation;
    for _ in 0..count {
        let frame = Heap::physical_frame_of(current);
        let next = match index_below(mutator, frame) {
            Some(index) => Some((index, None)),
            None => index_holding(mutator, frame).map(|index| (index, Some(frame))),
        };
        if below_unless_held(mutator, current).is_none()
            && let Some((index, callee)) = next
        {
            if next_is_optimized(mutator, index, callee) {
                return;
            }
            read_caller_of(mutator, index, callee);
        }
        match below_unless_held(mutator, current) {
            Some(below) => current = below.standing_activation(),
            None => return,
        }
    }
}

/// Whether the frame of the stretch at `index` that `callee`, a frame of it that
/// was read, returns to, for none the topmost, runs optimized code, or there is
/// none.
fn next_is_optimized(mutator: &Mutator<'_>, index: usize, callee: Option<PhysicalFrame>) -> bool {
    let held = &mutator.jit.held[index];
    let above = callee.map_or(held.callee, |callee| held.read.read_at(callee).itself);
    if callee.is_some() && above.registers == held.entry {
        return true;
    }
    let met = callee.map(|_| above.registers);
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, met);
    let step = step_below(mutator, &above, &mut leaving);
    mutator.jit.bodies[step.frame.call.body as usize].tier == super::Tier::Optimized
}

/// The activation below `activation`'s on the stack; none where that is one
/// of a held frame that was not read, or runs optimized code.
pub(super) fn below_unless_held<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
) -> Option<ScopeCursor<'gc>> {
    let scope = ScopeCursor::standing(activation);
    if mutator.jit.held.is_empty() {
        return scope.below(&mutator.heap);
    }
    let frame = Heap::physical_frame_of(activation);
    let next = if let Some(index) = index_below(mutator, frame) {
        Some(mutator.jit.held[index].read.topmost()?)
    } else if let Some(index) = index_holding(mutator, frame) {
        let held = &mutator.jit.held[index];
        let read = held.read.get(frame)?;
        let next = held.read.caller_of(read);
        if next.is_none() && read.itself.registers != held.entry {
            return None;
        }
        next
    } else {
        None
    };
    if next.is_some_and(|next| next.described.optimized.is_some()) {
        return None;
    }
    scope.below(&mutator.heap)
}

/// The scopes of `activation` and of those below it, as far as
/// `below_unless_held` goes.
pub(super) fn scopes_until_held<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
) -> impl Iterator<Item = ScopeCursor<'gc>> {
    std::iter::successors(Some(ScopeCursor::standing(activation)), |scope| {
        below_unless_held(mutator, scope.standing_activation())
    })
}

/// The activation `frame` is married to, but for one whose compiled frame
/// stands in a held stretch and was not read, or runs optimized code.
pub(super) fn activation_unless_held<'gc>(
    mutator: &Mutator<'gc>,
    frame: FrameReference<'gc>,
) -> Option<ActivationReference> {
    let physical = mutator.heap.physical_frame_of_frame(frame)?;
    if let Some(index) = index_holding(mutator, physical) {
        let read = mutator.jit.held[index].read.get(physical)?;
        if read.described.optimized.is_some() {
            return None;
        }
    }
    mutator.heap.frame_activation(frame)
}

/// The bodies the frames of `held` stand in from the topmost down, to its
/// outermost or to before the one at `until`: one step a frame.
fn stood_in(mutator: &Mutator<'_>, held: &HeldStretch, until: Option<StackPosition>) -> Stood {
    let mut stood = Stood::default();
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
    let mut step = step_below(mutator, &held.callee, &mut leaving);
    while Some(step.frame.registers) != until {
        stood.add(step.frame.call.body);
        if step.frame.registers == held.entry {
            break;
        }
        step = step_below(mutator, &step.next, &mut leaving);
    }
    stood
}

/// How many frames the held stretches have, and the code whose optimized copy
/// most of them stand in, with their number; the steps are not counted.
#[cfg(all(test, debug_assertions))]
pub(super) fn frames_held(
    mutator: &mut Mutator<'_>,
) -> (
    usize,
    Option<(std::rc::Rc<crate::bytecode::CompiledCode>, usize)>,
) {
    forget_what_was_read(mutator);
    let mutator = &*mutator;
    let steps = mutator.jit.stood_in.steps.get();
    let mut frames = BTreeMap::new();
    for held in &mutator.jit.held {
        for (body, count) in stood_in(mutator, held, None).bodies {
            *frames.entry(body).or_insert(0) += count;
        }
    }
    mutator.jit.stood_in.steps.set(steps);
    let most = (frames.iter())
        .map(|(body, frames)| (&mutator.jit.bodies[*body as usize], *frames))
        .filter(|(installed, _)| installed.tier == super::Tier::Optimized)
        .max_by_key(|(_, frames)| *frames)
        .and_then(|(installed, frames)| Some((installed.code.upgrade()?, frames)));
    (frames.values().sum(), most)
}

/// The bodies the held frames stand in, and those below the mark of the
/// stretch that stopped, ascending, each once: a step for each, for each held
/// stretch, and for each frame not asked about before.
pub(crate) fn bodies(mutator: &mut Mutator<'_>) -> Vec<BodyIndex> {
    // Whoever is returned into is asked about whole, and lies above every
    // stretch that is.
    for index in (0..mutator.jit.held.len()).rev() {
        let until = match &mutator.jit.held[index].known {
            Known::Everything(_) => break,
            Known::Below(mark) => Some(mark.registers),
            Known::Nothing => None,
        };
        forget_read(mutator, index);
        let above = stood_in(mutator, &mutator.jit.held[index], until);
        let held = &mut mutator.jit.held[index];
        let mut stood = match std::mem::replace(&mut held.known, Known::Nothing) {
            Known::Below(mark) => mark.stood,
            _ => Stood::default(),
        };
        for (body, frames) in above.bodies {
            for _ in 0..frames {
                stood.add(body);
                mutator.jit.stood_in.all.add(body);
            }
        }
        held.known = Known::Everything(stood);
    }
    mutator.jit.stood_in.all.bodies.keys().copied().collect()
}

/// Has the topmost frames of `stood` leave their code once their callees return
/// where it was given up since it was compiled, as they are about to run:
/// `callee`, which returns into the topmost, is the one whose own return
/// address this may change. All of them where they are few, and otherwise
/// `FRAMES_ABOVE_A_MARK`, the next being the mark answered. One step a frame.
/// `leaving` holds the records of the stretch.
fn place_mark(
    mutator: &mut Mutator<'_>,
    callee: &mut AboveStanding,
    leaving: &mut LeavingRecords,
    mut stood: Stood,
) -> Option<Mark> {
    let marks = stood.frames > 2 * FRAMES_ABOVE_A_MARK;
    let mut mark = None;
    let mut above = *callee;
    // Where the word is that the next frame's callee returns by: `callee`'s own
    // for the topmost.
    let mut place: Option<StackPosition> = None;
    let mut told = Vec::new();
    let mut walk = mutator.jit.leaving_frames_of(leaving, None);
    let mut passed = 0;
    while stood.frames > 0 {
        let step = step_below(mutator, &above, &mut walk);
        let frame = &step.frame;
        let body = frame.call.body;
        let is_mark = marks && passed == FRAMES_ABOVE_A_MARK;
        if !step.leaves && (is_mark || mutator.jit.bodies[body as usize].given_up) {
            told.push((place, frame.registers, frame.return_address));
        }
        if is_mark {
            mark = Some((frame.registers, step.next.header, body));
            break;
        }
        stood.take(body);
        mutator.jit.stood_in.all.take(body);
        passed += 1;
        place = Some(return_address_place(
            frame.registers,
            frame.call.frame_arguments,
        ));
        above = step.next;
    }
    tell_to_leave(mutator, callee, leaving, told);
    mark.map(|(registers, header, body)| Mark {
        registers,
        header,
        body,
        stood,
    })
}

/// Has each frame `told` names leave its code once its callee returns: by the
/// word that one returns by, `callee`'s own for none, where the frame's
/// register 0 lies, and where it would have been returned into.
fn tell_to_leave(
    mutator: &mut Mutator<'_>,
    callee: &mut AboveStanding,
    leaving: &mut LeavingRecords,
    told: Vec<(Option<StackPosition>, StackPosition, u64)>,
) {
    let return_stub = mutator.jit.leaving_frames().return_stub();
    let zone = mutator.jit.zone_address();
    for (place, registers, return_address) in told {
        let Ok(original) = u32::try_from(return_address - zone) else {
            unreachable!("internal: a frame returns into the code zone");
        };
        leaving.insert(LeavingFrame::new(registers, CodeOffset(original)));
        match place {
            Some(place) => mutator.heap.set_walked_word(place, return_stub),
            None => callee.return_address = return_stub,
        }
        mutator.jit.statistics.leaving_frames += 1;
    }
}

/// Notes that the cut took the frames whose headers and bodies `popped` names
/// off the stretch that runs, the last of them the one whose caller goes on.
/// `last` says where that one's register 0 and its header lay, and `None` that
/// it was the outermost. Where the mark's frame went with them the next is
/// placed, below where code runs from here on. Answers where it does: at
/// `return_address`, the last one's own, unless its caller is to leave its code.
pub(super) fn cut_past(
    mutator: &mut Mutator<'_>,
    popped: impl Iterator<Item = (PhysicalFrame, BodyIndex)>,
    last: Option<(StackPosition, PhysicalFrame)>,
    return_address: u64,
) -> u64 {
    let Some(mark) = mutator.jit.mark.take() else {
        return return_address;
    };
    if mutator.jit.leaving.get(mark.registers).is_some() {
        mutator.jit.mark = Some(mark);
        return return_address;
    }
    let mut stood = mark.stood;
    for (_, body) in popped.filter(|(header, _)| !header.is_above(mark.header)) {
        stood.take(body);
        mutator.jit.stood_in.all.take(body);
    }
    let Some((registers, header)) = last else {
        forget_stood(&mut mutator.jit.stood_in.all, &stood);
        return return_address;
    };
    // No block is the home of a return.
    let mut callee = AboveStanding {
        registers,
        header,
        past_slots: false,
        return_address,
    };
    let mut leaving = std::mem::take(&mut mutator.jit.leaving);
    mutator.jit.mark = place_mark(mutator, &mut callee, &mut leaving, stood);
    mutator.jit.leaving = leaving;
    callee.return_address
}

/// Has every held frame of optimized code, and every one in code given up,
/// leave it once its callee returns, as the stress mode `LEAVE_CALLERS` asks.
/// One step a frame.
pub(crate) fn leave_all(mutator: &mut Mutator<'_>) {
    forget_what_was_read(mutator);
    let mut stretches = std::mem::take(&mut mutator.jit.held);
    for held in &mut stretches {
        let mut told = Vec::new();
        let mut place = None;
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        loop {
            let frame = &step.frame;
            let body = &mutator.jit.bodies[frame.call.body as usize];
            if !step.leaves && (body.given_up || body.tier == super::Tier::Optimized) {
                told.push((place, frame.registers, frame.return_address));
            }
            if frame.registers == held.entry {
                break;
            }
            place = Some(return_address_place(
                frame.registers,
                frame.call.frame_arguments,
            ));
            step = step_below(mutator, &step.next, &mut leaving);
        }
        tell_to_leave(mutator, &mut held.callee, &mut held.leaving, told);
    }
    mutator.jit.held = stretches;
}

/// Where a held frame's address of code lies, and the body it lies in, as a
/// compaction finds them before it slides the bodies (`code_places`).
pub(super) struct CodePlace {
    body: BodyIndex,
    held_in: AddressIn,
}

enum AddressIn {
    /// The stretch's own word: what the rebuilt frame above returns to.
    Callee,
    /// The word the frame's callee, one of machine code, returns by.
    Word(StackPosition),
    /// The record of the frame whose register 0 lies there.
    Record(StackPosition),
}

/// Every address of code the held frames are returned into at, a list a
/// stretch: read while each still names its body. One step a frame.
pub(super) fn code_places(mutator: &mut Mutator<'_>) -> Vec<Vec<CodePlace>> {
    forget_what_was_read(mutator);
    let mutator = &*mutator;
    let of_one = |held: &HeldStretch| {
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let mut places = Vec::new();
        let mut place = AddressIn::Callee;
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        loop {
            let frame = &step.frame;
            let held_in = if step.leaves {
                AddressIn::Record(frame.registers)
            } else {
                place
            };
            places.push(CodePlace {
                body: frame.call.body,
                held_in,
            });
            if frame.registers == held.entry {
                return places;
            }
            let word = return_address_place(frame.registers, frame.call.frame_arguments);
            place = AddressIn::Word(word);
            step = step_below(mutator, &step.next, &mut leaving);
        }
    };
    mutator.jit.held.iter().map(of_one).collect()
}

/// Moves with their code the addresses `places` names, a compaction having
/// slid the bodies (`standing::code_moved`): `moved` answers how far down each
/// old body's bytes went.
pub(super) fn code_moved(
    mutator: &mut Mutator<'_>,
    places: &[Vec<CodePlace>],
    moved: &[Option<(BodyIndex, u32)>],
) {
    mutator.jit.stood_in.all.renumber(moved);
    if let Some(mark) = &mut mutator.jit.mark {
        mark.renumber(moved);
    }
    let mut all = std::mem::take(&mut mutator.jit.held);
    for (held, places) in all.iter_mut().zip(places) {
        match &mut held.known {
            Known::Nothing => {}
            Known::Below(mark) => mark.renumber(moved),
            Known::Everything(stood) => stood.renumber(moved),
        }
        for CodePlace { body, held_in } in places {
            let Some((_, delta)) = moved[*body as usize] else {
                unreachable!("internal: a body a frame stands in is not reclaimed");
            };
            match held_in {
                AddressIn::Callee => held.callee.return_address -= u64::from(delta),
                AddressIn::Word(place) => {
                    let address = mutator.heap.walked_word(*place) - u64::from(delta);
                    mutator.heap.set_walked_word(*place, address);
                }
                AddressIn::Record(registers) => {
                    let Some(record) = held.leaving.get_mut(*registers) else {
                        unreachable!("internal: read off the records");
                    };
                    record.original.0 -= delta;
                }
            }
        }
    }
    mutator.jit.held = all;
}

/// A debug build's check that every held frame is still returned into at a
/// call, `step_below` refusing any other address, and that no record is left
/// once each frame has been met.
#[cfg(debug_assertions)]
pub(super) fn verify_addresses(mutator: &Mutator<'_>) {
    for held in &mutator.jit.held {
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        while step.frame.registers != held.entry {
            step = step_below(mutator, &step.next, &mut leaving);
        }
        assert_eq!(leaving.len(), 0, "internal: a record names a held frame");
    }
    verify_known(mutator);
}

/// That what is known of the bodies the frames stand in is so, and that no
/// more is counted.
#[cfg(debug_assertions)]
fn verify_known(mutator: &Mutator<'_>) {
    let mut all: BTreeMap<BodyIndex, usize> = BTreeMap::new();
    let mut count = |stood: &Stood| {
        for (body, frames) in &stood.bodies {
            *all.entry(*body).or_insert(0) += frames;
        }
    };
    #[cfg(test)]
    let steps = mutator.jit.stood_in.steps.get();
    for held in &mutator.jit.held {
        let (known, above) = match &held.known {
            Known::Nothing => continue,
            Known::Below(mark) => {
                assert!(
                    held.leaving.get(mark.registers).is_some(),
                    "internal: a mark"
                );
                (&mark.stood, stood_in(mutator, held, Some(mark.registers)))
            }
            Known::Everything(stood) => (stood, Stood::default()),
        };
        count(known);
        let mut stood = stood_in(mutator, held, None);
        for (body, frames) in above.bodies {
            for _ in 0..frames {
                stood.take(body);
            }
        }
        assert_eq!(known.frames, stood.frames, "internal: the frames known");
        assert_eq!(known.bodies, stood.bodies, "internal: the bodies known");
    }
    #[cfg(test)]
    mutator.jit.stood_in.steps.set(steps);
    if let Some(mark) = &mutator.jit.mark {
        assert!(
            mutator.jit.leaving.get(mark.registers).is_some(),
            "internal: a mark"
        );
        count(&mark.stood);
    }
    assert_eq!(
        mutator.jit.stood_in.all.bodies, all,
        "internal: all counted"
    );
}

/// The rebuilt frame above the innermost held stretch returned `value`'s word
/// and was popped: enters the frame that called it again, in the code its call
/// returns to -- in the return stub where it is to leave that code --, as the
/// callee's own return would have. The frame is made the interpreter's instead,
/// whose send takes the value, where a stack has no room for the entry and where
/// one of these waits for the run loop's safepoint: a collection, a scavenge or
/// a compaction, which the frame asked for and whose memory may be needed before
/// the stretch polls again; and what a debugger asked for that needs the
/// interpreter's frames, an exception's stop above all, whose handler pushed
/// nothing: it is made here, where the interpreter makes it, and not at the
/// stretch's next poll, a statement later. Anything else asked for meanwhile, a
/// compile or a debugger's command, is served at the stretch's next poll or
/// push, as where machine code returned.
#[cold]
#[inline(never)]
pub(crate) fn returned_into(mutator: &mut Mutator<'_>, value: u64) -> Resumption {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: a frame returns into a stretch that is held");
    };
    // The pop gave back what the frame's caller word says, which cannot say how
    // far down the stretch reaches where that is too far
    // (`frames::far_caller_link_word`).
    let held = &mutator.jit.held[index];
    let (below, top) = (held.below(), held.top);
    debug_assert!(
        (mutator.heap.top_activation()).is_some_and(|innermost| innermost.names(below)),
        "internal: the frame above the innermost held stretch is the one popped"
    );
    mutator.heap.view_frames_below(below, top);
    #[cfg(test)]
    if let Some(hook) = mutator.jit.before_resumption {
        hook(mutator);
    }
    #[cfg(test)]
    if let Some(hook) = mutator.jit.rebuild_at_return {
        // The frames of the stretch lie past what the stack reaches to here.
        let end = mutator.jit.held[index].callee.header.header().register(256);
        mutator.heap.view_frames_below(below, end);
        let rebuilds = hook(mutator, AtReturn::Stands);
        mutator.heap.view_frames_below(below, top);
        if rebuilds {
            peel(mutator, index, true);
            hook(mutator, AtReturn::Rebuilt);
            let sender = mutator.heap.top_activation().expect("it was rebuilt");
            return Resumption::ReturnedToSend { sender, value };
        }
    }
    let waits = mutator.heap.collection_requested()
        || mutator.heap.scavenge_requested()
        || mutator.jit.compaction_requested()
        || super::standing::debugger_needs_the_interpreters_frames(mutator);
    if waits || !super::has_room_to_enter(mutator, |counts| &mut counts.after_standing) {
        peel(mutator, index, true);
        let Some(sender) = mutator.heap.top_activation() else {
            unreachable!("internal: the frame just written is the stack's");
        };
        return Resumption::ReturnedToSend { sender, value };
    }
    forget_read(mutator, index);
    let Some(mut held) = mutator.jit.held.pop() else {
        unreachable!("internal: found above");
    };
    debug_assert!(
        mutator.jit.mark.is_none(),
        "internal: no stretch above the one returned into is left"
    );
    mutator.jit.mark = match held.known {
        Known::Nothing => None,
        Known::Below(mark) => Some(mark),
        Known::Everything(stood) => place_mark(mutator, &mut held.callee, &mut held.leaving, stood),
    };
    // A return takes the frame register back to the slots its call placed
    // its arguments on, which a block a closure stub shifted lies past.
    let slots = {
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let step = step_below(mutator, &held.callee, &mut leaving);
        (step.frame.registers).register(step.frame.call.callee_register)
    };
    let block = mutator.jit.block.clone();
    super::refresh_lasting_words(mutator, &block);
    super::reset_counting_words(mutator, &block);
    for (word, bits) in ENTERED_WORDS.into_iter().zip(held.entered_words) {
        block.set(word.index(), bits);
    }
    // What a return leaves: the frame register at those slots, the value in
    // the leaf result's, and, where calls push, the stack pointer past the
    // word the callee returned by.
    let abi = Abi::host();
    let roles = Roles::of_abi(abi);
    let save = |register: ns_assembler::Register, bits: u64| {
        block.set(SavedRegisters::word_of(register.0), bits);
    };
    save(roles.frame, mutator.heap.machine_address_of(slots));
    save(roles.leaf_result, value);
    if abi.calls_push() {
        let place = return_address_place(held.callee.header.register_base(0), 0);
        save(
            roles.stack_pointer,
            mutator.heap.machine_address_of(place) + 8,
        );
    }
    block.set(BlockWord::MachineEntry.index(), held.callee.return_address);
    debug_assert!(
        mutator.jit.leaving.is_empty(),
        "internal: no stretch above the one returned into is left"
    );
    mutator.jit.leaving = held.leaving;
    match held.entered {
        EnteredBy::APush(activation) => {
            mutator.heap.note_entered_frame(activation);
        }
        EnteredBy::ACall { sender, .. } => {
            let sender = Heap::physical_frame_of(sender);
            mutator.jit.walk.seed_call(sender, held.entry);
        }
    }
    mutator.jit.statistics.returns_into_standing += 1;
    super::forget_last_exit(mutator);
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: machine code stands in a zone");
    };
    let code = std::rc::Rc::clone(zone.writer.zone());
    let resume_stub = zone.resume_stub;
    let kind = super::enter_block(mutator, &code, resume_stub, &block);
    super::standing::left_again(mutator, held.entered, &block, kind)
}
