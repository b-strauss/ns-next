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
//! A frame is made the interpreter's once it is on top, where an unwind goes on in
//! it (`uncover`) or a return may not go on in its code (`returned_into`), and
//! under others where a switch into optimized code takes
//! it in (`make_all_interpreted_down_to`), one of baseline code: one physical
//! frame at a time from the topmost down (`peel`), which then is the frame the
//! others stand below, a step whose cost is that frame's own. The stress mode
//! `SUSPEND_FRAMES` takes each into its object once it is on top (`suspend`). A
//! debugger's stop leaves them standing. One that an unwind only passes, or
//! whose own body it ends in with a value, is never made the interpreter's, and is
//! popped where it lies (`pop_standing`).
//!
//! A held stretch keeps the records of its frames that are to leave their code
//! (`jit::leaving`), so that a stretch above it has its own alone.

use crate::bytecode::{CodeKind, UnwindMarker};
use crate::heap::read_scopes::{ReadAt, ReadFrame, ReadRegister, ReturnsTo, StretchPlace};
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
    Callee, Described, WalkedFrame, caller_of, complete_header, divorce_machine_frame,
    return_address_of, return_address_place,
};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, SavedRegisters};
use super::{ArrivedAbove, BodyIndex, Passes, Resumption, ReturnCall};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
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
pub(crate) struct AboveStanding {
    /// Where its register 0 lies, and its header.
    pub(crate) registers: StackPosition,
    pub(crate) header: PhysicalFrame,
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
    /// Where the call that returns into the topmost placed its arguments, which
    /// its return takes the frame register back to: known where that call was
    /// refused (`interpreted_calls`), and read off the code otherwise.
    slots: Option<StackPosition>,
    /// How the run loop came into it: `None` only while the exit that left it is
    /// under way (`hold_below_a_call`).
    entered: Option<EnteredBy>,
    entered_words: [u64; ENTERED_WORDS.len()],
    /// The records of those of its frames that are to leave their code.
    leaving: LeavingRecords,
    /// What is known of the bodies its frames stand in.
    known: Known,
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

/// What is known of the bodies the frames of a held stretch stand in: nothing
/// but where code was given up, so that a stretch's record stays small.
enum Known {
    /// Nothing: no code was given up since a frame of it ran.
    Nothing,
    /// Those from the mark on down.
    Below(Box<Mark>),
    /// All of them.
    Everything(Box<Stood>),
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
        let Some(entered) = self.entered else {
            unreachable!("internal: no exit that leaves a stretch standing is under way");
        };
        entered
    }

    pub(super) fn leaving(&self) -> &LeavingRecords {
        &self.leaving
    }

    /// Its topmost frame is gone, which was `callee`, whose own caller is now.
    fn now_below(&mut self, callee: AboveStanding) {
        self.callee = callee;
        self.slots = None;
    }

    /// The frame below the stretch that the interpreter knows, or that it
    /// pushed and entered the stretch by.
    fn below(&self) -> ActivationReference {
        match self.entered() {
            EnteredBy::APush(activation)
            | EnteredBy::ACall {
                sender: activation, ..
            } => activation,
        }
    }

    /// Has the stack end below the stretch, with the top it was entered at: what
    /// whoever pops the frame above it does, since that one's caller word cannot
    /// say how far down the stretch reaches where that is too far
    /// (`frames::far_caller_link_word`), and whoever writes a frame of it first.
    fn view_below(&self, heap: &mut Heap<'_>) {
        heap.view_frames_below(Heap::physical_frame_of(self.below()), self.top);
    }

    /// Whether `frame` is one of the stretch's: each lies above the frame
    /// below, which is one itself where the run loop entered the stretch by
    /// its push, and below the rebuilt frame.
    fn holds(&self, frame: PhysicalFrame) -> bool {
        let below = Heap::physical_frame_of(self.below());
        let first = match self.entered() {
            EnteredBy::APush(_) => frame == below,
            EnteredBy::ACall { .. } => false,
        };
        (first || frame.is_above(below)) && self.callee.header.is_above(frame)
    }

    /// Where its frames lie, as `holds` decides it.
    fn place(&self) -> StretchPlace {
        let below = FromOutermost::from(Heap::physical_frame_of(self.below()));
        StretchPlace {
            above: self.callee.header,
            first: match self.entered() {
                EnteredBy::APush(_) => below,
                EnteredBy::ACall { .. } => below.next(),
            },
        }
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

/// Holds the frames the exit just taken left standing, if it did, and says
/// whether: `entered` is how the run loop came into the stretch. The frame
/// above them returns into them from here on.
pub(super) fn hold(mutator: &mut Mutator<'_>, entered: EnteredBy) -> bool {
    let Some(ToHold { callee, entry, top }) = mutator.jit.to_hold.take() else {
        forget_mark(mutator);
        return false;
    };
    let above = mutator.heap.machine_activation_at(callee.header);
    mutator.heap.return_into_standing(above);
    hold_below(mutator, (entry, top), callee, None, Some(entered));
    mutator.jit.statistics.stretches_held += 1;
    left_by_the_run_loop(mutator, entered);
    true
}

/// Holds the frames below `callee`, which a leaf pushed for a call it refused
/// and whose push says what it returns into, that call's arguments placed at
/// `slots`: the outermost's register 0 lies at `entry`, and the stack's top below
/// was at `top`. Who entered the stretch the run loop alone knows
/// (`entered_by`), once the leaf has answered and machine code has left. A
/// function of its own: inlined into the leaf, the record is made aside and
/// copied into the list, which costs a sixth of a call in stalled loads.
#[inline(never)]
pub(super) fn hold_below_a_call(
    mutator: &mut Mutator<'_>,
    bounds: (StackPosition, StackPosition),
    callee: AboveStanding,
    slots: StackPosition,
) {
    hold_below(mutator, bounds, callee, Some(slots), None);
    mutator.jit.statistics.stretches_held += 1;
}

/// Holds the frames that stand below a call machine code made of a leaf, while
/// the leaf reads them (`jit::operations`): `callee` is where that call's
/// callee would lie. The stretch is the one that runs, and goes on once the
/// leaf has answered (`goes_on`). So the stack reads as reaching past the call
/// meanwhile, and to `window_end`, where the registers of the frame that made
/// it end, as it does past an interpreted callee's frame.
pub(super) fn hold_while_asked(
    mutator: &mut Mutator<'_>,
    callee: AboveStanding,
    window_end: StackPosition,
) {
    let entry = super::materialize::entry_registers(mutator);
    let top = mutator.heap.activation_stack_top();
    let Some(innermost) = mutator.heap.innermost_frame() else {
        unreachable!("internal: machine code runs above its entry's frame");
    };
    let innermost_activation = mutator.heap.entered_activation_at(innermost);
    let by_call = mutator.jit.block.get(BlockWord::EnteredByCall.index()) != 0;
    let entered = if by_call {
        EnteredBy::ACall {
            sender: innermost_activation,
            // Read by whoever makes the exit's frames, which this is none.
            counted: true,
        }
    } else {
        EnteredBy::APush(innermost_activation)
    };
    hold_below(mutator, (entry, top), callee, None, Some(entered));
    let past_the_call = callee.header.header().register(1);
    let further = |one: StackPosition, other| if one.is_above(other) { one } else { other };
    let end = further(further(top, past_the_call), window_end);
    mutator.heap.view_frames_below(innermost, end);
}

/// What `asks` answers of the compiled frames that an unwind left on top of the
/// stack, having popped the one above them. The stack ends below such frames,
/// so that none of them could be named: it reaches past the innermost stretch
/// meanwhile, as it does while a leaf reads one.
pub(crate) fn with_those_on_top<'gc, Answer>(
    mutator: &mut Mutator<'gc>,
    asks: impl FnOnce(&mut Mutator<'gc>) -> Answer,
) -> Answer {
    let Some(held) = mutator.jit.held.last() else {
        unreachable!("internal: an unwind that ends in a stretch leaves it held");
    };
    let below = Heap::physical_frame_of(held.below());
    let (top, popped) = (held.top, held.callee.header);
    mutator.heap.view_headers_below(below, top, popped);
    let answer = asks(mutator);
    let Some(held) = mutator.jit.held.last() else {
        unreachable!("internal: whoever asks of frames takes none off");
    };
    held.view_below(&mut mutator.heap);
    answer
}

/// Ends `hold_while_asked`: the stretch runs again as it did, with the records
/// of the frames the leaf gave objects. Answers the address the call returns
/// to, the return stub's where that is so of the frame that made it.
pub(super) fn goes_on(mutator: &mut Mutator<'_>) -> u64 {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: the stretch a leaf reads is held");
    };
    forget_read(mutator, index);
    mutator.jit.held[index].view_below(&mut mutator.heap);
    let Some(held) = mutator.jit.held.pop() else {
        unreachable!("internal: there is one at `index`");
    };
    mutator.jit.leaving = held.leaving;
    mutator.jit.mark = match held.known {
        Known::Nothing => None,
        Known::Below(mark) => Some(mark),
        Known::Everything(_) => {
            unreachable!("internal: no frame of a stretch that runs is the call's callee")
        }
    };
    held.callee.return_address
}

/// Leaves the stretch `hold_while_asked` held as one below a callee that is
/// gone, which `entered` is how the run loop came into: the row ended in an
/// unwind, which takes its frames off from the topmost down (`uncover`).
pub(super) fn stays_held(mutator: &mut Mutator<'_>, entered: EnteredBy) {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: the stretch a leaf reads is held");
    };
    mutator.jit.held[index].view_below(&mut mutator.heap);
    mutator.jit.held[index].entered = Some(entered);
    mutator.jit.statistics.stretches_held += 1;
    left_by_the_run_loop(mutator, entered);
}

/// Says how the run loop came into the stretch `hold_below_a_call` held.
pub(super) fn entered_by(mutator: &mut Mutator<'_>, entered: EnteredBy) {
    let Some(held) = mutator.jit.held.last_mut() else {
        unreachable!("internal: an interpreted call's caller stands below it");
    };
    debug_assert!(
        held.entered.is_none(),
        "internal: the stretch a call left is the innermost"
    );
    held.entered = Some(entered);
    left_by_the_run_loop(mutator, entered);
}

/// The frame the run loop pushed stands, if it entered by one: nothing pops it
/// by what was taken of its header.
#[inline(always)]
fn left_by_the_run_loop(mutator: &mut Mutator<'_>, entered: EnteredBy) {
    if let EnteredBy::APush(_) = entered {
        mutator.heap.forget_entered_frame();
    }
}

/// Adds the record of a stretch, with what is kept of the frames that ran.
#[inline(always)]
fn hold_below(
    mutator: &mut Mutator<'_>,
    (entry, top): (StackPosition, StackPosition),
    callee: AboveStanding,
    slots: Option<StackPosition>,
    entered: Option<EnteredBy>,
) {
    let entered_words = ENTERED_WORDS.map(|word| mutator.jit.block.get(word.index()));
    let leaving = std::mem::take(&mut mutator.jit.leaving);
    let known = match mutator.jit.mark.take() {
        None => Known::Nothing,
        Some(mark) => known_from_the_mark(mutator, mark, &callee),
    };
    // The list has room before the record is made, so that it is made in its
    // place: made aside, over the call that grows the list, it would be copied,
    // its narrow words read back wide, a load no store forwards.
    let held = &mut mutator.jit.held;
    if held.len() == held.capacity() {
        held.reserve(1);
    }
    assert!(held.len() < held.capacity(), "internal: reserved above");
    held.push(HeldStretch {
        callee,
        entry,
        top,
        slots,
        entered,
        entered_words,
        leaving,
        known,
    });
}

/// What is known of the stretch below `callee` whose mark was `mark`.
#[cold]
#[inline(never)]
fn known_from_the_mark(
    mutator: &mut Mutator<'_>,
    mark: Box<Mark>,
    callee: &AboveStanding,
) -> Known {
    // The callee of the mark's frame returned, and it is the one written.
    if mark.registers != callee.registers {
        return Known::Below(mark);
    }
    let mut stood = mark.stood;
    stood.take(mark.body);
    mutator.jit.stood_in.all.take(mark.body);
    Known::Everything(Box::new(stood))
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
#[inline(always)]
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
    let (entered, below) = (held.entered(), held.below());
    let below_place = Heap::physical_frame_of(below);
    let extent = mutator.heap.stack_extent();
    let exited_physical = mutator.jit.exited_physical.take();
    held.view_below(&mut mutator.heap);
    let callee = match (entered, is_entry) {
        (EnteredBy::APush(_), true) => None,
        _ => Some(Callee {
            registers: step.frame.registers,
            caller: below_place,
        }),
    };
    if callee.is_none() {
        mutator.heap.clear_return_address(below);
    }
    let record = mutator.jit.held[index].leaving.remove(step.frame.registers);
    debug_assert_eq!(record.is_some(), step.leaves);
    let was_optimized =
        super::materialize::rebuild_standing(mutator, &step.frame, callee, record.as_ref());
    if !returned {
        let innermost = super::innermost_of_the_interpreter(mutator);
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
    mutator.jit.held[index].now_below(step.next);
    was_optimized
}

/// Takes `frame`, the topmost, off what is known of the stretch at `index`.
fn stands_no_more(mutator: &mut Mutator<'_>, index: usize, frame: &WalkedFrame) {
    let held = &mut mutator.jit.held[index];
    let body = frame.call.body;
    let mut stood = match std::mem::replace(&mut held.known, Known::Nothing) {
        Known::Everything(stood) => stood,
        Known::Below(mark) if mark.registers == frame.registers => Box::new(mark.stood),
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

/// The innermost scope of the run, for a test's hook that looks at the stack:
/// the interpreter's own, or that of the frame that waits for the row the hook
/// is run in, which machine code called (`hold_while_asked`), read.
#[cfg(all(test, debug_assertions))]
pub(super) fn innermost_running<'gc>(mutator: &mut Mutator<'gc>) -> ScopeCursor<'gc> {
    let innermost = mutator.heap.innermost_frame().expect("a frame runs");
    let above = (mutator.jit.held.last()).map(|held| held.callee.header);
    let Some(above) = above.filter(|above| above.is_above(innermost)) else {
        return ScopeCursor::innermost(&mutator.heap).expect("a frame runs");
    };
    let index = mutator.jit.held.len() - 1;
    read_caller_of(mutator, index, None);
    ScopeCursor::innermost_below(&mutator.heap, above)
}

/// Every scope on the stack, innermost first, each read, for a test's hook
/// (`innermost_running`).
#[cfg(all(test, debug_assertions))]
pub(super) fn scopes_running<'gc>(mutator: &mut Mutator<'gc>) -> Vec<ScopeCursor<'gc>> {
    read_all(mutator);
    let innermost = innermost_running(mutator);
    let heap = &mutator.heap;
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
    let below = frames_read(mutator, index).map(|read| {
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
    for (index, held) in mutator.jit.held.iter().enumerate() {
        let stretch = mutator.heap.read_frames().stretch(index);
        let has_the_topmost = stretch.is_some_and(|read| read.topmost().is_some());
        // Where the callee begins, unless it was not read.
        let mut end = has_the_topmost.then_some(held.callee.registers);
        for read in frames_read(mutator, index) {
            if read.is_optimized()
                && let Some(end) = end
            {
                words.push(number(read.itself.registers)..number(end));
            }
            let leads_on = matches!(read.returns_to, ReturnsTo::Read(_));
            end = leads_on.then_some(read.itself.registers);
        }
    }
    words
}

/// The outermost of the held stretches whose frame above lies at `frame` or
/// above it: they lie above one another, in their order. Found at once where it
/// is the one answered last or the next further out, as for whoever walks down
/// the stack, and by a binary search otherwise.
fn first_from(mutator: &Mutator<'_>, frame: PhysicalFrame) -> usize {
    let held = &mutator.jit.held;
    let is_further_out = |held: &HeldStretch| frame.is_above(held.callee.header);
    let is_it = |index: usize| {
        let out = index
            .checked_sub(1)
            .is_none_or(|out| is_further_out(&held[out]));
        out && held.get(index).is_none_or(|held| !is_further_out(held))
    };
    let last = mutator.jit.held_found.get().min(held.len());
    let near = [Some(last), last.checked_sub(1)].into_iter().flatten();
    let index = near.into_iter().find(|index| is_it(*index));
    let index = index.unwrap_or_else(|| held.partition_point(is_further_out));
    mutator.jit.held_found.set(index);
    index
}

/// The held stretch `frame` stands in.
fn index_holding(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<usize> {
    let held = &mutator.jit.held;
    let from = first_from(mutator, frame);
    // The frame a stretch stands below may be the outermost of the next.
    let is_above = held.get(from)?.callee.header == frame;
    let index = from + usize::from(is_above);
    held.get(index)?.holds(frame).then_some(index)
}

/// The held stretch `frame`, one of the interpreter's, returns into.
fn index_below(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<usize> {
    let index = first_from(mutator, frame);
    (mutator.jit.held.get(index)?.callee.header == frame).then_some(index)
}

/// Where the frame numbered `frame` of those read of the stretch at `index`
/// is kept.
fn read_at(index: usize, frame: u32) -> ReadAt {
    let stretch = u32::try_from(index).expect("no more stretches than frames");
    ReadAt { stretch, frame }
}

/// The one numbered `frame` of the frames read of the stretch at `index`.
fn frame_read<'read>(mutator: &'read Mutator<'_>, index: usize, frame: u32) -> &'read ReadFrame {
    mutator.heap.read_frames().frame(read_at(index, frame))
}

/// The frame whose own header is `frame`, which was read.
fn known_frame<'read>(mutator: &'read Mutator<'_>, frame: PhysicalFrame) -> &'read ReadFrame {
    let frames = mutator.heap.read_frames();
    let Some(named) = frames.find(frame) else {
        unreachable!("internal: whoever reads a frame that stands has it read first");
    };
    frames.frame(named)
}

/// Every frame read of the stretch at `index`, the topmost first.
fn frames_read<'read>(
    mutator: &'read Mutator<'_>,
    index: usize,
) -> impl Iterator<Item = &'read ReadFrame> {
    let stretch = mutator.heap.read_frames().stretch(index);
    stretch.into_iter().flat_map(|stretch| stretch.frames())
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
    let found = mutator.heap.read_frames().find(frame);
    let holding = match found {
        Some(named) => Some((named.stretch as usize, named.frame)),
        None => {
            index_holding(mutator, frame).map(|index| (index, read_down_to(mutator, index, frame)))
        }
    };
    if !sender {
        return;
    }
    if let Some((index, number)) = holding {
        let read = frame_read(mutator, index, number);
        let was_pushed = read.pushed.is_some();
        if read.returns_to == ReturnsTo::Unread {
            read_caller_of(mutator, index, Some(number));
        }
        // The frame a stretch was entered at by its push may itself stand above
        // another.
        if !was_pushed {
            return;
        }
    }
    if let Some(index) = index_below(mutator, frame) {
        read_caller_of(mutator, index, None);
    }
}

/// Reads the frame of the stretch at `index` with its header at
/// `frame`, which is not read: with those between it and the next one read
/// above, unless it has a record, as each has whose object a reader was given.
/// A search that goes on from handler to handler goes on from there, however
/// deep in the stretch that is, although a collection between had what was read
/// forgotten. Answers its number.
fn read_down_to(mutator: &mut Mutator<'_>, index: usize, frame: PhysicalFrame) -> u32 {
    if let Some(read) = read_at_its_record(mutator, index, frame) {
        return read;
    }
    let mut last = mutator.heap.read_frames().next_above(index, frame);
    loop {
        let Some(next) = read_caller_of(mutator, index, last) else {
            unreachable!("internal: the stretch holds the frame");
        };
        if !(frame_read(mutator, index, next).header()).is_above(frame) {
            return next;
        }
        last = Some(next);
    }
}

/// Reads every frame of the stretch at `index` from the topmost down to the one
/// with its header at `frame`, or to the outermost for none, so that a cursor
/// walks down to it. Answers the last one's number.
fn read_all_down_to(mutator: &mut Mutator<'_>, index: usize, frame: Option<PhysicalFrame>) -> u32 {
    let mut last = None;
    while let Some(next) = read_caller_of(mutator, index, last) {
        last = Some(next);
        let header = frame_read(mutator, index, next).header();
        if frame.is_some_and(|frame| !header.is_above(frame)) {
            break;
        }
    }
    last.expect("internal: a stretch has a frame")
}

/// Reads the one frame of the stretch at `index` with its header at
/// `frame`, where that frame has a record: a step, whatever stands above
/// it. Answers its number, `None` where it has none.
fn read_at_its_record(
    mutator: &mut Mutator<'_>,
    index: usize,
    frame: PhysicalFrame,
) -> Option<u32> {
    let record = mutator.jit.held[index].leaving.at_or_below(frame)?;
    let record = (record.registers, record.original);
    let described = described_at(mutator, original_address(mutator, record.1), None);
    // The frame may be another, above the one with the record.
    if record.0.header(described.installed.code.argument_count) != frame {
        return None;
    }
    let step = step_to_record(mutator, record, &described);
    Some(read_step(mutator, index, step, described, None))
}

/// The address `original` is, in the code zone.
fn original_address(mutator: &Mutator<'_>, original: CodeOffset) -> u64 {
    mutator.jit.zone_address() + u64::from(original.0)
}

/// The step that comes to the frame a record is of, by where its register 0 lies
/// and its callee would have returned to, where `described` describes it.
fn step_to_record(
    mutator: &Mutator<'_>,
    (registers, original): (StackPosition, CodeOffset),
    described: &Described,
) -> Step {
    let return_address = original_address(mutator, original);
    step_of(mutator, registers, return_address, *described.call(), true)
}

/// Reads the frame of the stretch at `index` whose record says `record`, unless
/// it is read; answers its number.
fn read_with_record(
    mutator: &mut Mutator<'_>,
    index: usize,
    record: (StackPosition, CodeOffset),
) -> u32 {
    let described = described_at(mutator, original_address(mutator, record.1), None);
    let header = (record.0).header(described.installed.code.argument_count);
    if let Some(named) = mutator.heap.read_frames().find(header) {
        return named.frame;
    }
    let step = step_to_record(mutator, record, &described);
    read_step(mutator, index, step, described, None)
}

/// Reads the outermost frame of the stretch at `index`, at its record where it
/// has one; answers where it lies.
fn read_outermost(mutator: &mut Mutator<'_>, index: usize) -> PhysicalFrame {
    let held = &mutator.jit.held[index];
    let record = held.leaving.get(held.entry);
    let outermost = match record.map(|record| (record.registers, record.original)) {
        Some(record) => read_with_record(mutator, index, record),
        None => read_all_down_to(mutator, index, None),
    };
    frame_read(mutator, index, outermost).header()
}

/// How many stretches are held, and the interpreter's frame above the innermost.
pub(crate) fn innermost_held(mutator: &Mutator<'_>) -> Option<(usize, PhysicalFrame)> {
    let held = &mutator.jit.held;
    Some((held.len(), held.last()?.callee.header))
}

/// Reads every held frame where it stands, for whoever walks the whole stack,
/// and answers the scope that walk begins at: the topmost of the innermost
/// stretch where that one is on top, as while a row it called runs.
pub(crate) fn read_all<'gc>(mutator: &mut Mutator<'gc>) -> Option<ScopeCursor<'gc>> {
    for index in 0..mutator.jit.held.len() {
        read_all_down_to(mutator, index, None);
    }
    match mutator.jit.held.len().checked_sub(1) {
        Some(index) if is_on_top(mutator, index) => Some(topmost_read(mutator, index)),
        _ => ScopeCursor::innermost(&mutator.heap),
    }
}

/// Whether the stretch at `index` is on top of the stack: no frame of the
/// interpreter's stands above it, since what its code called is a row that
/// runs, or was just popped.
fn is_on_top(mutator: &Mutator<'_>, index: usize) -> bool {
    let below = mutator.jit.held[index].below();
    index + 1 == mutator.jit.held.len()
        && mutator.heap.innermost_frame() == Some(Heap::physical_frame_of(below))
}

/// The innermost scope of the topmost frame of the stretch at `index`, which is
/// read. Not the frame numbered 0: they are numbered as they are read, and one
/// with a record can be read before those above it.
fn topmost_read<'gc>(mutator: &Mutator<'gc>, index: usize) -> ScopeCursor<'gc> {
    let stretch = mutator.heap.read_frames().stretch(index);
    let topmost = stretch.and_then(|stretch| Some(stretch.frame(stretch.topmost()?)));
    let Some(topmost) = topmost else {
        unreachable!("internal: the stretch was read from its topmost frame down");
    };
    ScopeCursor::innermost_of(&mutator.heap, topmost.header())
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
        let frames: Vec<PhysicalFrame> = frames_read(mutator, index)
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
    let scopes: Vec<(PhysicalFrame, u16)> = frames_read(mutator, index)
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
                relies_on(mutator, frame, guard.0),
                "internal: a copy relies on the application a scope it inlined runs on"
            );
            first.insert(guard);
        }
    }
}

/// Whether the copy that the frame `frame`, one that was read, stands in relied
/// on the application that `guard` is of, so that a full collection keeps its
/// ids (`super::copied_applications`).
#[cfg(debug_assertions)]
fn relies_on(mutator: &Mutator<'_>, frame: PhysicalFrame, guard: crate::mixin::DispatchId) -> bool {
    let call = *known_frame(mutator, frame).described.call();
    let body = &mutator.jit.bodies[call.body as usize];
    body.depended_on_guards().contains(&guard)
}

/// Reads where it stands the frame of the stretch at `index` that the one
/// numbered `callee` of those read returns to, for none the topmost, and has
/// cursors go on from there into it; answers its number, `None` past the
/// outermost. Costs what the one frame does, and nothing where it was read, what
/// its code says of its return address found once for all that wait there.
fn read_caller_of(mutator: &mut Mutator<'_>, index: usize, callee: Option<u32>) -> Option<u32> {
    let held = &mutator.jit.held[index];
    let stretch = mutator.heap.read_frames().stretch(index);
    let (above, waits) = match (callee, stretch) {
        (Some(callee), Some(stretch)) => {
            let read = stretch.frame(callee);
            match read.returns_to {
                ReturnsTo::Read(caller) => return Some(caller),
                ReturnsTo::Below(_) => return None,
                ReturnsTo::Unread => (read.itself, Some(read)),
            }
        }
        (None, stretch) => {
            if let Some(topmost) = stretch.and_then(|stretch| stretch.topmost()) {
                return Some(topmost);
            }
            (held.callee, None)
        }
        (Some(_), None) => unreachable!("internal: a frame that is read stands in a stretch"),
    };
    let met = waits.map(|_| above.registers);
    let same = waits.map(|read| (read.return_address, Rc::clone(&read.described)));
    let returns_by = waits.map(|read| {
        let arguments = read.described.installed.code.argument_count;
        return_address_place(above.registers, arguments)
    });
    let (step, described) = step_described(mutator, index, &above, met, same);
    // One with a record may be read already.
    let known = mutator.heap.read_frames();
    let known = known.led_to_by_none(index, step.next.header);
    let number = known.unwrap_or_else(|| read_step(mutator, index, step, described, callee));
    match callee.zip(returns_by) {
        None => mutator.heap.cross_into(index, number),
        Some((callee, returns_by)) => {
            (mutator.heap).link_read(read_at(index, callee), returns_by, number);
        }
    }
    Some(number)
}

/// `step_below` from `callee`, one of the stretch at `index` whose records down
/// to the one at `met` were met, with what the code says of the frame it comes
/// to, which finds that frame too. `same` is the description of a frame met
/// before, by the address it waits for a return to: a recursion waits for the
/// same call all the way down, and then nothing is looked up. Inline, so that a
/// walk keeps the step in registers: written word by word and read back as one
/// wide load, it stalled every step (`ScopeCursor::sender`).
#[inline(always)]
fn step_described(
    mutator: &mut Mutator<'_>,
    index: usize,
    callee: &AboveStanding,
    met: Option<StackPosition>,
    same: Option<(u64, Rc<Described>)>,
) -> (Step, Rc<Described>) {
    #[cfg(test)]
    (mutator.jit.stood_in.steps).set(mutator.jit.stood_in.steps.get() + 1);
    let leaving = &mutator.jit.held[index].leaving;
    let record = (mutator.jit.leaving_frames_of(leaving, met)).named_by(callee.return_address);
    let return_address = record.map_or(callee.return_address, |(original, _)| original);
    let same = same.filter(|(address, _)| *address == return_address);
    let same = same.map(|(_, described)| described);
    let described = described_at(mutator, return_address, same);
    let call = *described.call();
    let registers = match record {
        Some((_, registers)) => registers,
        None => caller_of(callee.registers, callee.past_slots, &call),
    };
    let step = step_of(mutator, registers, return_address, call, record.is_some());
    (step, described)
}

/// What the code says of the frames at `address`, where they wait for a call to
/// return or left it by an exit: `same`, if whoever asks has it, and otherwise as
/// it was found for the first that asked since the last collection
/// (`forget_what_was_read`), with each body their scopes run named by an id. The
/// one place a description is taken from, whoever steps to a frame, reads it or
/// rebuilds it.
pub(super) fn described_at(
    mutator: &mut Mutator<'_>,
    address: u64,
    same: Option<Rc<Described>>,
) -> Rc<Described> {
    if let Some(described) = same.or_else(|| mutator.jit.described.get(&address).cloned()) {
        return described;
    }
    let call = mutator.jit.return_call(return_address_of(address));
    described_by(mutator, address, call)
}

/// `described_at` for whoever has the call that returns to `address`, or knows
/// that none does.
pub(super) fn described_by(
    mutator: &mut Mutator<'_>,
    address: u64,
    call: Option<ReturnCall>,
) -> Rc<Described> {
    if let Some(described) = mutator.jit.described.get(&address) {
        return Rc::clone(described);
    }
    let described = Rc::new(Described::of_frames_at(mutator, address, call));
    described.name_codes(&mut mutator.heap);
    (mutator.jit.described).insert(address, Rc::clone(&described));
    described
}

/// Reads the frame `step` came to, one of the stretch at `index`, which
/// `described` describes and the one numbered `callee` returns to. Answers its
/// number.
fn read_step(
    mutator: &mut Mutator<'_>,
    index: usize,
    step: Step,
    described: Rc<Described>,
    callee: Option<u32>,
) -> u32 {
    let held = &mutator.jit.held[index];
    let walked = step.frame;
    let is_entry = walked.registers == held.entry;
    let (place, sender) = (held.place(), Heap::physical_frame_of(held.below()));
    let pushed = match held.entered() {
        EnteredBy::APush(activation) if is_entry => Some(activation),
        _ => None,
    };
    let record = held.leaving.get(walked.registers);
    let kept = record.and_then(|record| record.kept.clone());
    if !described.is_optimized() {
        let object =
            (kept.as_ref()).and_then(|kept| KeptOfScopes::found_for(&kept.borrow().objects, 0));
        complete_header(mutator, &walked, &described.installed, pushed, object);
        if is_entry && pushed.is_none() {
            (mutator.heap).link_standing(step.next.header, walked.registers, sender);
        }
    }
    let read = ReadFrame {
        itself: step.next,
        return_address: walked.return_address,
        returned_by: None,
        returns_to: if is_entry {
            ReturnsTo::Below(pushed.is_none().then_some(sender))
        } else {
            ReturnsTo::Unread
        },
        described,
        kept,
        pushed,
    };
    mutator.jit.statistics.frames_read += 1;
    (mutator.heap.read_frames_mut()).add(index, place, read, callee)
}

/// Forgets which frames of the stretch at `index` were read: what whoever
/// changes a word its frames return by does first.
fn forget_read(mutator: &mut Mutator<'_>, index: usize) {
    mutator.heap.read_frames_mut().forget(index);
}

/// Forgets which held frames were read, and what the code says of those that wait
/// at any address: what was read is no root, so that whoever moves or reclaims
/// objects, or moves or frees code, says so first.
pub(super) fn forget_what_was_read(mutator: &mut Mutator<'_>) {
    let held = mutator.jit.held.len();
    mutator.heap.read_frames_mut().forget_all(held);
    mutator.jit.described.clear();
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
    let read = known_frame(mutator, frame);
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
    let described = &known_frame(mutator, frame).described;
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
            pushed = matches!(held.entered(), EnteredBy::APush(_)).then_some(index);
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
    let read = known_frame(mutator, frame);
    let registers = read.itself.registers;
    if let Some((number, _)) = inlined_by(&read.described, number_in_copy(waiting)) {
        let inlined = RunningScope::inlined(frame, number);
        return Some(ScopeCursor::running(&mutator.heap, inlined));
    }
    // The next above with a record is the one called, if that one was asked for
    // before.
    let next = (mutator.jit.held[index].leaving.from(registers))
        .find(|record| record.registers != registers)
        .map(|record| (record.registers, record.original));
    if let Some(record) = next {
        let next = read_with_record(mutator, index, record);
        let caller = read_caller_of(mutator, index, Some(next));
        if caller.is_some_and(|caller| frame_read(mutator, index, caller).header() == frame) {
            let next = RunningScope::own_of(frame_read(mutator, index, next).header());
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
        let frames = mutator.heap.read_frames();
        let read = frames.frame(frames.find(frame)?);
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
    let read = known_frame(mutator, frame);
    let body = read.described.call().body;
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
    mutator.jit.bodies[step.frame.call.body as usize].tier == super::Tier::Optimized
}

/// The held stretch the frame with a scope at `frame` stands in, which was read,
/// and where that frame's own header lies.
fn read_frame_of(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<(usize, PhysicalFrame)> {
    if mutator.jit.held.is_empty() {
        return None;
    }
    if let Some(named) = mutator.heap.read_frames().find(frame) {
        return Some((named.stretch as usize, frame));
    }
    // In every build: taken for one of the interpreter's, it would be read wrong.
    assert!(
        index_holding(mutator, frame).is_none(),
        "internal: whoever reads a frame that stands has it read first"
    );
    None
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
    let Some(named) = mutator.heap.read_frames().find(frame) else {
        unreachable!("internal: whoever reads a frame that stands has it read first");
    };
    let read = mutator.heap.read_frames().frame(named);
    let (registers, returned_by) = (read.itself.registers, read.returned_by);
    let return_address = read.return_address;
    let held = &mut mutator.jit.held[index];
    if held.leaving.get(registers).is_none() {
        let Ok(original) = u32::try_from(return_address - zone) else {
            unreachable!("internal: a frame returns into the code zone");
        };
        match returned_by {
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
    mutator.heap.read_with(named, &kept);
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
    // It may be what says whether an `on:do:` is enabled.
    mutator.jit.handlers_found.forget();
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
    if let Some(index) = index_holding(mutator, physical) {
        read_all_down_to(mutator, index, Some(physical));
        let held = &mutator.jit.held[index];
        let callee = held.callee.header;
        // The frame above may be the entry of the next, whose own header
        // optimized code may have taken over.
        let enters_the_next = (mutator.jit.held.get(index + 1)).is_some_and(|next| {
            matches!(next.entered(), EnteredBy::APush(entry)
                if Heap::physical_frame_of(entry) == callee)
        });
        let above = if is_on_top(mutator, index) {
            topmost_read(mutator, index)
        } else if enters_the_next {
            let entry = read_outermost(mutator, index + 1);
            ScopeCursor::running(&mutator.heap, RunningScope::own_of(entry))
        } else {
            ScopeCursor::standing(mutator.heap.machine_activation_at(callee))
        };
        // No step past the frame itself, whose own caller was not read.
        let mut last = None;
        let mut next = Some(above);
        while let Some(scope) = next.filter(|scope| !scope.is_scope_of(&mutator.heap, frame)) {
            last = Some(scope);
            next = scope.below(&mutator.heap);
        }
        return last;
    }
    let below = |held: &HeldStretch| Heap::physical_frame_of(held.below());
    let held = &mutator.jit.held;
    let index = held.partition_point(|held| physical.is_above(below(held)));
    // The next held stretch's outermost frame lies directly above, where it was
    // called from here or its entry was pushed here, whose own header optimized
    // code may have taken over.
    let next = held.get(index).is_some_and(|held| match held.entered() {
        EnteredBy::ACall { .. } => below(held) == physical,
        EnteredBy::APush(_) => mutator.heap.frame_above(physical) == Some(below(held)),
    });
    let above = if next {
        read_outermost(mutator, index)
    } else {
        mutator.heap.frame_above(physical)?
    };
    Some(ScopeCursor::running(
        &mutator.heap,
        RunningScope::own_of(above),
    ))
}

/// What an unwind does once it popped the frame above the innermost held
/// stretch: takes off the stack each frame that it only passes, as its return
/// would have, and the one whose own body it ends in with a value as well. Then
/// it is over, and the answer says what takes the value. Otherwise it makes the
/// next frame the interpreter's, if there is one, and answers `None`: the unwind
/// goes on there.
#[cold]
#[inline(never)]
pub(crate) fn uncover(mutator: &mut Mutator<'_>, passes: Passes) -> Option<ArrivedAbove> {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: a frame returns into a stretch that is held");
    };
    forget_read(mutator, index);
    let (target, ends_in_it) = match passes {
        Passes::None => {
            peel(mutator, index, true);
            return None;
        }
        Passes::DownTo(target) => (target, false),
        Passes::Through(target) => (Some(target), true),
    };
    match pop_standing(mutator, index, target, ends_in_it) {
        Popped::Stops => {
            peel(mutator, index, true);
            None
        }
        Popped::Stretch => None,
        Popped::Target(above) => Some(above),
    }
}

/// How far `pop_standing` came.
enum Popped {
    /// To a frame the unwind goes on in, or ends in as the interpreter's.
    Stops,
    /// Past the whole stretch: the interpreter's frame below is the topmost.
    Stretch,
    /// Past the target.
    Target(ArrivedAbove),
}

/// Takes the frames an unwind to `target` only passes off the stretch at
/// `index`, the innermost, from the topmost down, until one is left in which it
/// goes on: the target, one with a block to run (`stops_an_unwind`), the one the
/// run loop pushed, whose header and continuation are the interpreter's, or one
/// that `end_objects` leaves to the interpreter's pop.
///
/// A target whose own body the unwind `ends_in_it` with a value is popped as
/// those are, since nothing asks it anything any more, but where the
/// interpreter would not end there either (`catches_a_return`), and where a
/// debugger opened it, which goes on as the interpreter's whatever becomes of
/// it. Its own blocks are not run: an unwind does not leave the frame it ends
/// in.
///
/// Every one costs a step, whatever it can make or had made of it: an object
/// is ended where the frame lies.
fn pop_standing(
    mutator: &mut Mutator<'_>,
    index: usize,
    target: Option<PhysicalFrame>,
    ends_in_it: bool,
) -> Popped {
    let mut said: Option<(u64, Rc<Described>)> = None;
    let mut callee = mutator.jit.held[index].callee;
    loop {
        let (step, described) = step_described(mutator, index, &callee, None, said.take());
        let frame = step.frame;
        let (_, said) = said.insert((frame.return_address, described));
        let held = &mutator.jit.held[index];
        let header = step.next.header;
        let is_entry = frame.registers == held.entry;
        // Asked once a frame, since a passed one pays for it too.
        let arrives = target.is_some_and(|target| !header.is_above(target));
        let stops = if arrives {
            !ends_in_it
                || target != Some(header)
                || !catches_a_return(&said.installed)
                || (held.leaving.get(frame.registers)).is_some_and(LeavingFrame::was_opened)
        } else {
            (said.installed.code.unwind_marker).is_some_and(stops_an_unwind)
        };
        let was_pushed = is_entry && matches!(held.entered(), EnteredBy::APush(_));
        if stops || was_pushed || !end_objects(mutator, index, &step, said) {
            return Popped::Stops;
        }
        let counted = match said.installed.code.kind {
            CodeKind::Block => mutator.heap.walked_counts(header),
            _ => true,
        };
        let activations = said.activations() - i64::from(!counted);
        mutator.heap.adjust_counted_depth(-activations);
        stands_no_more(mutator, index, &frame);
        mutator.jit.statistics.frames_passed += 1;
        if is_entry {
            let held = mutator.jit.held.remove(index);
            mutator.heap.forget_popped_return_address(header);
            debug_assert!(
                mutator.heap.innermost_frame() == Some(Heap::physical_frame_of(held.below())),
                "internal: the pop of the frame above a stretch leaves the one below it on top"
            );
            held.view_below(&mut mutator.heap);
            return if arrives {
                Popped::Target(ArrivedAbove::Interpreted)
            } else {
                Popped::Stretch
            };
        }
        let held = &mut mutator.jit.held[index];
        callee = step.next;
        held.now_below(callee);
        if step.leaves {
            held.leaving.remove(frame.registers);
        }
        if arrives {
            return Popped::Target(ArrivedAbove::Standing);
        }
    }
}

/// `Mutator::catches_return` of a frame that runs `installed`, whose header it
/// has not written: the code says it, as it says it to the cut.
pub(super) fn catches_a_return(installed: &super::Installed) -> bool {
    installed.method.is_some() || installed.code.kind == CodeKind::SuperclassClause
}

/// Whether an unwind may have a block to run in a frame whose code `marker`
/// marks before it pops it. What an `on:do:` marks, the search for a handler
/// alone asks for.
fn stops_an_unwind(marker: UnwindMarker) -> bool {
    match marker {
        UnwindMarker::Ensure { .. } | UnwindMarker::IfCurtailed { .. } => true,
        UnwindMarker::Handler { .. } => false,
    }
}

/// Ends the objects of the frame `step` came to, one of the stretch at `index`
/// that `described` describes, as the pops of its scopes would: that in its
/// header, which its code made, and those its record keeps, which readers had
/// made of it and of the scopes it inlined. Answers `false`, having changed
/// nothing, for a frame that is to be rebuilt for it: one whose registers a
/// reader had kept past its pop, or wrote, or one shown while its code holds a
/// block that it never made and that names them, where its words do not hold
/// what is to be kept. That reader paid for the frame, as the unwind does then.
fn end_objects(
    mutator: &mut Mutator<'_>,
    index: usize,
    step: &Step,
    described: &Described,
) -> bool {
    let installed = &described.installed;
    let header = step.next.header;
    let record = (step.leaves)
        .then(|| mutator.jit.held[index].leaving.get(step.frame.registers))
        .flatten();
    let kept = record.and_then(|record| record.kept.clone());
    let kept = kept.as_ref().map(|kept| kept.borrow());
    let in_header = (installed.reifies)
        .then(|| mutator.heap.walked_object_of(header))
        .flatten();
    if let Some(kept) = &kept {
        let retains = |number| {
            let said = described.scopes().find(|scope| scope.number() == number);
            said.is_some_and(|scope| scope.said.retains)
        };
        // What was written matters to a register that is read past the pop: the
        // code's own object may keep some, and one a reader had made keeps none
        // where its scope does not retain them.
        if kept.is_apart
            || !kept.retain.is_empty()
            || !kept.written.is_empty() && in_header.is_some()
            || (kept.objects.iter()).any(|(number, _)| retains(*number))
        {
            return false;
        }
    }
    let own_program_counter = step.frame.call.own_program_counter;
    if in_header.is_some() {
        divorce_machine_frame(
            &mut mutator.heap,
            header,
            installed,
            Some(own_program_counter),
        );
    }
    let objects = kept.iter().flat_map(|kept| &kept.objects);
    for (number, object) in objects.filter(|(_, object)| in_header != Some(*object)) {
        let scope = described.scopes().find(|scope| scope.number() == *number);
        let stood_at = scope.map_or(own_program_counter, |scope| scope.said.program_counter);
        mutator.heap.end_read_object(*object, stood_at);
    }
    true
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
            None => (mutator.heap.read_frames().find(frame))
                .map(|named| (named.stretch as usize, Some(named.frame))),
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

/// Whether the frame of the stretch at `index` that the one numbered `callee` of
/// those read returns to, for none the topmost, runs optimized code, or there is
/// none.
fn next_is_optimized(mutator: &Mutator<'_>, index: usize, callee: Option<u32>) -> bool {
    let held = &mutator.jit.held[index];
    let above = callee.map_or(held.callee, |callee| {
        frame_read(mutator, index, callee).itself
    });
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
    let frames = mutator.heap.read_frames();
    let next = if let Some(index) = index_below(mutator, frame) {
        let stretch = frames.stretch(index)?;
        Some(stretch.frame(stretch.topmost()?))
    } else if let Some(named) = frames.find(frame) {
        match frames.frame(named).returns_to {
            ReturnsTo::Unread => return None,
            ReturnsTo::Read(frame) => Some(frames.frame(ReadAt { frame, ..named })),
            ReturnsTo::Below(_) => None,
        }
    } else if index_holding(mutator, frame).is_some() {
        return None;
    } else {
        None
    };
    if next.is_some_and(ReadFrame::is_optimized) {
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
    if index_holding(mutator, physical).is_some() {
        let frames = mutator.heap.read_frames();
        if frames.frame(frames.find(physical)?).is_optimized() {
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
            Known::Below(mark) => Box::new(mark.stood),
            _ => Box::default(),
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
) -> Option<Box<Mark>> {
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
    mark.map(|(registers, header, body)| {
        Box::new(Mark {
            registers,
            header,
            body,
            stood,
        })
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
            Known::Everything(stood) => (&**stood, Stood::default()),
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

/// Takes what is known of the stretch at `index`, which is about to run, and
/// places its mark.
#[cold]
#[inline(never)]
fn mark_as_it_runs(mutator: &mut Mutator<'_>, index: usize) {
    let held = &mut mutator.jit.held[index];
    mutator.jit.mark = match std::mem::replace(&mut held.known, Known::Nothing) {
        Known::Nothing => None,
        Known::Below(mark) => Some(mark),
        Known::Everything(stood) => {
            let mut callee = held.callee;
            let mut leaving = std::mem::take(&mut held.leaving);
            let mark = place_mark(mutator, &mut callee, &mut leaving, *stood);
            let held = &mut mutator.jit.held[index];
            held.callee = callee;
            held.leaving = leaving;
            mark
        }
    };
}

/// Where the call that returns into the topmost frame of `held` placed its
/// arguments, read off that frame's code: a step down the stretch.
#[cold]
#[inline(never)]
fn slots_of_the_call_into(mutator: &Mutator<'_>, held: &HeldStretch) -> StackPosition {
    #[cfg(test)]
    let counted = mutator.jit.counted_lookups();
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
    let step = step_below(mutator, &held.callee, &mut leaving);
    #[cfg(test)]
    if held.slots.is_some() {
        // A check of a debug build's.
        mutator.jit.count_lookups(counted);
    }
    (step.frame.registers).register(step.frame.call.callee_register)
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
    let held = &mutator.jit.held[index];
    debug_assert!(
        mutator.heap.innermost_frame() == Some(Heap::physical_frame_of(held.below())),
        "internal: the frame above the innermost held stretch is the one popped"
    );
    held.view_below(&mut mutator.heap);
    #[cfg(test)]
    if let Some(hook) = mutator.jit.before_resumption {
        hook(mutator);
    }
    #[cfg(test)]
    if let Some(hook) = mutator.jit.rebuild_at_return {
        // The frames of the stretch lie past what the stack reaches to here.
        let held = &mutator.jit.held[index];
        let end = held.callee.header.header().register(256);
        let below = Heap::physical_frame_of(held.below());
        mutator.heap.view_frames_below(below, end);
        let rebuilds = hook(mutator, AtReturn::Stands);
        mutator.jit.held[index].view_below(&mut mutator.heap);
        if rebuilds {
            peel(mutator, index, true);
            hook(mutator, AtReturn::Rebuilt);
            let sender = super::innermost_of_the_interpreter(mutator);
            return Resumption::ReturnedToSend { sender, value };
        }
    }
    let waits = mutator.heap.collection_requested()
        || mutator.heap.scavenge_requested()
        || mutator.jit.compaction_requested()
        || crate::debugger::needs_the_interpreters_frames(mutator);
    if waits || !super::has_room_to_enter(mutator, |counts| &mut counts.after_standing) {
        peel(mutator, index, true);
        let sender = super::innermost_of_the_interpreter(mutator);
        return Resumption::ReturnedToSend { sender, value };
    }
    forget_read(mutator, index);
    debug_assert!(
        mutator.jit.mark.is_none(),
        "internal: no stretch above the one returned into is left"
    );
    if !matches!(mutator.jit.held[index].known, Known::Nothing) {
        mark_as_it_runs(mutator, index);
    }
    // A return takes the frame register back to the slots its call placed
    // its arguments on, which a block a closure stub shifted lies past.
    let held = &mutator.jit.held[index];
    let slots = match held.slots {
        Some(slots) => {
            debug_assert!(
                slots == slots_of_the_call_into(mutator, held),
                "internal: the slots of a refused call are those its code names"
            );
            slots
        }
        None => slots_of_the_call_into(mutator, held),
    };
    let block = mutator.jit.block.clone();
    super::refresh_lasting_words(mutator, &block);
    super::reset_counting_words(mutator, &block);
    let held = &mut mutator.jit.held[index];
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
    let (entered, entry) = (held.entered(), held.entry);
    debug_assert!(
        mutator.jit.leaving.is_empty(),
        "internal: no stretch above the one returned into is left"
    );
    if !held.leaving.is_empty() {
        mutator.jit.leaving = std::mem::take(&mut held.leaving);
    }
    // It owns nothing any more, what it knew and its records taken, so that
    // forgetting it is dropping it, without the calls its drop glue makes.
    std::mem::forget(mutator.jit.held.pop());
    match entered {
        EnteredBy::APush(activation) => {
            mutator.heap.note_entered_frame(activation);
        }
        EnteredBy::ACall { sender, .. } => {
            let sender = Heap::physical_frame_of(sender);
            mutator.jit.walk.seed_call(sender, entry);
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
    super::standing::left_again(mutator, entered, &block, kind)
}
