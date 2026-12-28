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
//! Whoever reads one of the frames of a stretch reads it where it stands. Its
//! code uses few of the words the interpreter keeps a frame's header in, so
//! that the header of every scope of it is written there, once a frame, from
//! what the code's description says (`make_readable`,
//! `materialize::write_headers_in_place`), and a `ScopeCursor` walks through
//! the stretch from then on (`Heap::cross_stretch`). A register of a frame of
//! optimized code lies where the description says (`register`). A scope's
//! frame object is named by its header, whose word the frame's record says a
//! collection is to follow, and the frame then leaves its code at its return,
//! as one the interpreter ends (`reified`).
//!
//! A frame is made the interpreter's once it is on top (`uncover`,
//! `returned_into`), and under others where a reader needs an object that the
//! code never made (`make_interpreted`), a switch into optimized code takes it
//! in (`make_all_interpreted_down_to`), or a stop is to read, write and restart
//! any of them (`settle`): one physical frame at a time from the topmost down
//! (`peel`), which then is the frame the others stand below, a step whose cost
//! is that frame's own.
//!
//! A held stretch keeps the records of its frames that are to leave their code
//! (`jit::leaving`), so that a stretch above it has its own alone.

use crate::heap::standing::ReadStretch;
use crate::heap::walk::{PhysicalFrame, ScopeCursor, StackPosition};
use crate::heap::{ActivationReference, FrameReference, Heap, Value};
use crate::interpreter::Mutator;
use ns_memory::CodeOffset;

use super::leaving::{LeavingFrame, LeavingRecords};
use super::macro_assembler::{Abi, Roles};
use super::materialize::{
    Callee, Described, WalkedFrame, caller_of, return_address_of, return_address_place,
    write_headers_in_place,
};
use super::optimizing::description::DescribedPlace;
use super::standing::EnteredBy;
use super::stubs::{BlockWord, SavedRegisters};
use super::{BodyIndex, Passes, Resumption};
use std::collections::HashMap;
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
    /// Whether the code of the frame the run loop entered leaves the end of
    /// its object to the run loop (`Heap::note_entered_object`).
    notes_object: bool,
    /// The records of those of its frames that are to leave their code.
    leaving: LeavingRecords,
    /// Its number among the stretches held so far: those that are held stand
    /// in the order of their numbers.
    number: u64,
    /// The bodies its frames stand in, each once, from the first time
    /// `StoodIn` asked on.
    stood_in: Vec<BodyFrames>,
    /// Those of its frames whose headers are written.
    read: ReadFrames,
}

/// The frames of a held stretch whose headers are written where they stand,
/// from the topmost down, or from one that a reader had met before, as far as
/// a reader came. Forgotten where the words may name what is gone or has moved
/// (`forget_what_was_read`), and with the stretch once it is returned into.
#[derive(Default)]
struct ReadFrames {
    frames: Vec<ReadFrame>,
    /// Whether the first of them is the topmost.
    from_the_topmost: bool,
    /// The last of them as the callee of the next; `None` before the first.
    last: Option<AboveStanding>,
    /// What the code says at each return address met, by it.
    described: HashMap<u64, Rc<Described>>,
}

/// One of them.
struct ReadFrame {
    registers: StackPosition,
    header: PhysicalFrame,
    /// The header of its innermost scope.
    innermost: PhysicalFrame,
    /// Where its callee returns to, whatever word says so now.
    return_address: u64,
    /// The word its callee returns by; `None` for the first, whose is the
    /// stretch's own (`HeldStretch::callee`) or, where that one is not the
    /// topmost, need not be known, since it has a record.
    returned_by: Option<StackPosition>,
    described: Rc<Described>,
}

/// The frames of a held stretch that stand in one body.
struct BodyFrames {
    body: BodyIndex,
    frames: usize,
    /// Whether each of them has a record.
    leaves: bool,
}

/// Which bodies the held frames stand in, kept as the stretches come and go.
/// A body that was given up stays for as long as a frame stands in it, and
/// whoever unlinks another asks about it again: an answer that walked the
/// frames would cost the program's depth each time.
///
/// While it is held, a stretch is walked once to learn its bodies, and once
/// more each time a body some of its frames stand in is given up, to tell
/// those to leave (`leave`); an unlinking that gives up none of its bodies
/// walks nothing. Once it is returned into, its
/// frames run without a step of the runtime's, so that nothing says which of
/// them stand when an exit makes the next stretch of what is left: it is
/// walked afresh. An unlinking therefore costs at most two steps for each
/// frame that stands, of which there are at most `MAX_ACTIVATION_DEPTH`, and
/// the program has paid for each: a copy is unlinked after its body spent
/// `BUDGET_AFTER_CACHE_CHANGE` at least since the last, a baseline body after
/// `EXIT_BUDGET` exits and, abandoned before, `REVIVAL_ENTRIES` entries or two
/// collections, each of which reads the whole stack.
#[derive(Default)]
pub(crate) struct StoodIn {
    bodies: std::collections::BTreeMap<BodyIndex, BodyStretches>,
    /// The number of the first stretch not asked for its bodies yet: none
    /// from there on was.
    unasked_from: u64,
    /// The number of the next stretch.
    next: u64,
    /// How many steps down held stretches were taken so far.
    #[cfg(test)]
    pub(super) steps: std::cell::Cell<u64>,
}

/// The stretches with a frame in one body.
#[derive(Default)]
struct BodyStretches {
    count: usize,
    /// The numbers of those whose frames in the body may lack a record,
    /// ascending.
    untold: Vec<u64>,
}

impl StoodIn {
    /// Forgets that the stretch of `number` has a frame in `body`.
    fn leave(&mut self, number: u64, body: BodyIndex) {
        let Some(stretches) = self.bodies.get_mut(&body) else {
            unreachable!("internal: a body frames stand in is counted");
        };
        stretches.count -= 1;
        if stretches.count == 0 {
            self.bodies.remove(&body);
        } else if let Ok(position) = stretches.untold.binary_search(&number) {
            stretches.untold.remove(position);
        }
    }

    /// Forgets the stretch `held`, which is gone.
    fn forget(&mut self, held: &HeldStretch) {
        for each in &held.stood_in {
            self.leave(held.number, each.body);
        }
    }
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

/// How many words may lie between the frame an exit rebuilds and the frame of
/// the interpreter below the stretch: its caller word holds the distance
/// (`frames::caller_link_word`).
const LONGEST_STRETCH: u32 = 1 << 28;

/// What an exit leaves for the run loop's side to hold, once the frame above
/// is written (`hold`).
pub(crate) struct ToHold {
    callee: AboveStanding,
    entry: StackPosition,
    top: StackPosition,
}

/// Whether an exit that left the frame register at `innermost` may leave the
/// frames below the topmost standing. While a debugger is attached too: the
/// code was compiled to keep every variable then, a collection asks no less of
/// the frames of baseline code (`standing::Description::fill_maps`), and each
/// stop has every frame made the interpreter's (`settle`). Not while a step is
/// in progress, an expression is evaluated or a method breakpoint is set: each
/// follows every frame as it is popped, and who called it.
pub(super) fn may_stand(
    mutator: &Mutator<'_>,
    entry: StackPosition,
    innermost: StackPosition,
) -> bool {
    !crate::interpreter::breakpoint::follows_unwinds(mutator)
        && (entry.register_at(innermost)).is_some_and(|words| words < LONGEST_STRETCH)
}

/// Notes that the exit under way makes `callee` alone the interpreter's, and
/// that the frames below it stand.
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
        return false;
    };
    let notes_object = match entered {
        EnteredBy::APush(_) => mutator.heap.leave_entered_frame_standing(),
        EnteredBy::ACall { .. } => false,
    };
    let above = mutator.heap.machine_activation_at(callee.header);
    mutator.heap.return_into_standing(above);
    let entered_words = ENTERED_WORDS.map(|word| mutator.jit.block.get(word.index()));
    let leaving = std::mem::take(&mut mutator.jit.leaving);
    let number = mutator.jit.stood_in.next;
    mutator.jit.stood_in.next += 1;
    mutator.jit.held.push(HeldStretch {
        callee,
        entry,
        top,
        entered,
        entered_words,
        notes_object,
        leaving,
        number,
        stood_in: Vec::new(),
        read: ReadFrames::default(),
    });
    mutator.jit.statistics.stretches_held += 1;
    true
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
/// The frames above keep their words. They lie past the slots the rebuilt
/// frame's call placed its arguments on, whose words an exit that rebuilds a
/// waiting frame never writes (`materialize::rebuild`).
fn peel(mutator: &mut Mutator<'_>, index: usize, returned: bool) {
    forget_read(mutator, index);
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
        mutator.heap.restore_class_operand(below);
    }
    let record = mutator.jit.held[index].leaving.remove(step.frame.registers);
    debug_assert_eq!(record.is_some(), step.leaves);
    mutator.jit.left_record = record;
    super::materialize::rebuild_standing(mutator, &step.frame, callee);
    mutator.jit.left_record = None;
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
    #[cfg(test)]
    super::inlining_tests::record_step(mutator, step.frame.registers);
    stands_no_more(mutator, index, step.frame.call.body);
    if is_entry {
        mutator.jit.held.remove(index);
        return;
    }
    let outermost = mutator.heap.machine_activation_at(step.next.header);
    mutator.heap.return_into_standing(outermost);
    mutator.jit.held[index].callee = step.next;
}

/// Takes one frame in `body` off what the stretch at `index` has.
fn stands_no_more(mutator: &mut Mutator<'_>, index: usize, body: BodyIndex) {
    let held = &mut mutator.jit.held[index];
    if let Some(position) = held.stood_in.iter().position(|each| each.body == body) {
        held.stood_in[position].frames -= 1;
        if held.stood_in[position].frames == 0 {
            held.stood_in.swap_remove(position);
            mutator.jit.stood_in.leave(held.number, body);
        }
    }
}

/// Makes every held frame the interpreter's, as an exit that rebuilds every
/// frame would have: what whoever changes the frames, or what they are read by,
/// asks first. Each frame costs what its exit would have.
pub(crate) fn settle(mutator: &mut Mutator<'_>) {
    while let Some(index) = mutator.jit.held.len().checked_sub(1) {
        peel(mutator, index, false);
    }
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

/// Has the headers of `frame`, and of those of its stretch above it, written
/// where it stands in a held one, and with `sender` those of the frame it
/// returns to as well, so that a cursor reads each as any of the
/// interpreter's.
#[inline]
pub(crate) fn make_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    if !mutator.jit.held.is_empty() {
        make_held_readable(mutator, frame, sender);
    }
}

#[cold]
#[inline(never)]
fn make_held_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    if let Some(index) = index_holding(mutator, frame) {
        read_down_to(mutator, index, frame);
        let read = &mutator.jit.held[index].read.frames;
        if sender && read.last().is_some_and(|last| last.header == frame) {
            read_next(mutator, index);
        }
    }
    // The frame a stretch was entered at by its push may itself stand above
    // another.
    if sender && let Some(index) = index_below(mutator, frame) {
        read_the_topmost(mutator, index);
    }
}

/// Reads the topmost frame of the stretch at `index`, unless it was.
fn read_the_topmost(mutator: &mut Mutator<'_>, index: usize) {
    if !mutator.jit.held[index].read.from_the_topmost {
        forget_read(mutator, index);
        read_next(mutator, index);
    }
}

/// Reads the frame of the stretch at `index` a scope of which has the header
/// `frame`: with those above it, unless it has a record, as each has whose
/// object a reader was given. A search that goes on from handler to handler
/// goes on from there, however deep in the stretch that is, although machine
/// code that ran between had what was read forgotten.
fn read_down_to(mutator: &mut Mutator<'_>, index: usize, frame: PhysicalFrame) {
    let read = &mutator.jit.held[index].read.frames;
    if read
        .first()
        .is_none_or(|first| frame.is_above(first.innermost))
    {
        forget_read(mutator, index);
        if read_at_its_record(mutator, index, frame) {
            return;
        }
    }
    while !(mutator.jit.held[index].read.frames.last())
        .is_some_and(|last| !last.header.is_above(frame))
    {
        let read = read_next(mutator, index);
        debug_assert!(read, "internal: the stretch holds the frame");
    }
}

/// Reads the one frame of the stretch at `index`, none of which was read, a
/// scope of which has the header `frame`, where that frame has a record: a
/// step, whatever stands above it. Answers whether it had.
fn read_at_its_record(mutator: &mut Mutator<'_>, index: usize, frame: PhysicalFrame) -> bool {
    let Some(record) = mutator.jit.held[index].leaving.at_or_below(frame) else {
        return false;
    };
    let registers = record.registers;
    let return_address = mutator.jit.zone_address() + u64::from(record.original.0);
    let Some(call) = mutator.jit.return_call(return_address_of(return_address)) else {
        unreachable!("internal: a frame that stands is returned into in an installed body");
    };
    let step = step_of(mutator, registers, return_address, call, true);
    let described = Rc::new(Described::frame_of(mutator, &step.frame));
    // The frame may be another, above the one with the record.
    if described.arguments_of(registers, frame).is_none() {
        return false;
    }
    read_step(mutator, index, step, described);
    true
}

/// Has the headers of every held frame written, for whoever walks the whole
/// stack.
pub(crate) fn read_all(mutator: &mut Mutator<'_>) {
    for index in 0..mutator.jit.held.len() {
        read_the_topmost(mutator, index);
        while read_next(mutator, index) {}
    }
}

/// Has every held frame keep the current classes of the scopes it inlined: what
/// whoever changes the class of an object or a superclass does first. The code
/// finds them from both, and would find others afterwards, where a scope of the
/// interpreter's runs on in the class it was entered at. Such a frame leaves
/// its code at its callee's return. Costs what `read_all` does.
///
/// A scope that addresses its own slots also keeps the guard its push recorded,
/// which no frame that stands does for one it inlined: all are made the
/// interpreter's then. No program compiled from source has one, only an image
/// may.
pub(crate) fn keep_classes(mutator: &mut Mutator<'_>) {
    read_all(mutator);
    let addresses_own_slots = (mutator.jit.held.iter())
        .flat_map(|held| &held.read.frames)
        .any(|read| (read.described.inlined_headers(read.registers)).any(|(_, own)| own));
    if addresses_own_slots {
        settle(mutator);
        return;
    }
    for index in 0..mutator.jit.held.len() {
        for number in 0..mutator.jit.held[index].read.frames.len() {
            let read = &mutator.jit.held[index].read.frames[number];
            let registers = read.registers;
            let classes: Vec<u16> = (read.described.inlined_headers(registers))
                .map(|(header, _)| register_of(registers, Heap::class_word_of(header)))
                .collect();
            if !classes.is_empty() {
                record_of_read(mutator, index, number).classes = classes;
            }
        }
    }
}

/// The number `word` of a scope's header has among the registers of its frame,
/// whose register 0 lies at `registers`.
fn register_of(registers: StackPosition, word: StackPosition) -> u16 {
    let register = registers.register_at(word);
    let Some(register) = register.and_then(|register| u16::try_from(register).ok()) else {
        unreachable!("internal: a scope's header lies among its frame's registers");
    };
    register
}

/// Writes the headers of the next frame of the stretch at `index` where it
/// stands, and has cursors go on into it; answers whether there was one. Costs
/// what the one frame does, what its code says of its return address found once
/// for all that stand there.
fn read_next(mutator: &mut Mutator<'_>, index: usize) -> bool {
    let held = &mutator.jit.held[index];
    let last = held.read.frames.last();
    if last.is_some_and(|last| last.registers == held.entry) {
        return false;
    }
    let callee = held.read.last.unwrap_or(held.callee);
    let mut leaving = (mutator.jit).leaving_frames_of(&held.leaving, Some(callee.registers));
    let step = step_below(mutator, &callee, &mut leaving);
    let described = match held.read.described.get(&step.frame.return_address) {
        Some(described) => Rc::clone(described),
        None => Rc::new(Described::frame_of(mutator, &step.frame)),
    };
    if held.read.frames.is_empty() {
        mutator.jit.held[index].read.from_the_topmost = true;
    }
    read_step(mutator, index, step, described);
    true
}

/// `read_next` of the frame `step` came to, which `described` describes.
fn read_step(mutator: &mut Mutator<'_>, index: usize, step: Step, described: Rc<Described>) {
    let held = &mutator.jit.held[index];
    let walked = step.frame;
    let returned_by = held.read.frames.last().map(|last| {
        let arguments = last.described.installed.code.argument_count;
        return_address_place(last.registers, arguments)
    });
    let is_entry = walked.registers == held.entry;
    let pushed = match held.entered {
        EnteredBy::APush(activation) if is_entry => Some(activation),
        _ => None,
    };
    let (above, below) = (held.callee.header, held.below());
    let record = held.leaving.get(walked.registers);
    let (objects, classes): (Vec<StackPosition>, Vec<StackPosition>) = match record {
        Some(record) => (
            record.object_words().collect(),
            record.class_words().collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let kept = (objects.as_slice(), classes.as_slice());
    let innermost = write_headers_in_place(mutator, &walked, &described, pushed, kept);
    if let Some(callee) = mutator.jit.held[index].read.last {
        (mutator.heap).link_standing(callee.header, callee.registers, innermost);
    }
    if is_entry && pushed.is_none() {
        let sender = Heap::physical_frame_of(below);
        (mutator.heap).link_standing(step.next.header, walked.registers, sender);
    }
    let read = &mut mutator.jit.held[index].read;
    (read.described).insert(walked.return_address, Rc::clone(&described));
    read.frames.push(ReadFrame {
        registers: walked.registers,
        header: step.next.header,
        innermost,
        return_address: walked.return_address,
        returned_by,
        described,
    });
    read.last = Some(step.next);
    let topmost = read.from_the_topmost.then(|| read.frames[0].innermost);
    mutator.heap.cross_stretch(
        above,
        ReadStretch {
            innermost: topmost,
            last: step.next.header,
            complete: is_entry,
        },
    );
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

/// Forgets which held frames were read: what their headers name is no root, so
/// that whoever moves or reclaims objects, or moves code, says so first.
pub(super) fn forget_what_was_read(mutator: &mut Mutator<'_>) {
    for index in 0..mutator.jit.held.len() {
        forget_read(mutator, index);
    }
}

/// Makes `frame`, one that was read, and those of its stretch above it, the
/// interpreter's.
#[cold]
fn make_interpreted(mutator: &mut Mutator<'_>, frame: PhysicalFrame) {
    while let Some(index) = index_holding(mutator, frame) {
        peel(mutator, index, false);
    }
}

/// Makes `frame`, and every frame above it on the stack, the interpreter's, for
/// whoever takes them all into one.
pub(super) fn make_all_interpreted_down_to(mutator: &mut Mutator<'_>, frame: PhysicalFrame) {
    while let Some(index) = mutator.jit.held.len().checked_sub(1)
        && mutator.jit.held[index].callee.header.is_above(frame)
    {
        peel(mutator, index, false);
    }
}

/// The held stretch `scope` stands in, which was read as far, and the number of
/// its frame there.
fn read_frame_of(mutator: &Mutator<'_>, frame: PhysicalFrame) -> Option<(usize, usize)> {
    if mutator.jit.held.is_empty() {
        return None;
    }
    let index = index_holding(mutator, frame)?;
    let Some(number) = read_number(&mutator.jit.held[index], frame) else {
        unreachable!("internal: whoever reads a frame that stands has it read first");
    };
    Some((index, number))
}

/// The record of the frame `number` of those read of the stretch at `index`,
/// made where it has none: the frame leaves its code at its callee's return.
fn record_of_read<'mutator>(
    mutator: &'mutator mut Mutator<'_>,
    index: usize,
    number: usize,
) -> &'mutator mut LeavingFrame {
    let return_stub = mutator.jit.leaving_frames().return_stub();
    let zone = mutator.jit.zone_address();
    let held = &mut mutator.jit.held[index];
    let frame = &held.read.frames[number];
    let registers = frame.registers;
    if held.leaving.get(registers).is_none() {
        let Ok(original) = u32::try_from(frame.return_address - zone) else {
            unreachable!("internal: a frame returns into the code zone");
        };
        match frame.returned_by {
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
    record
}

/// The frame object of `scope`, made on the first call and the same on every
/// later one. One of a scope that stands is named by the scope's header, which
/// the frame's record has every collection follow and every rebuilding keep;
/// the frame's code neither knows it nor ends it, so that the frame leaves the
/// code at its return. A scope that runs on what is no object yet, a block its
/// code never made or a raw `Float64`, is made the interpreter's first, whose
/// frame object names it.
pub(crate) fn reified<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> FrameReference<'gc> {
    let Some(activation) = scope.activation() else {
        return scope.reified(&mut mutator.heap);
    };
    let frame = Heap::physical_frame_of(activation);
    let Some((index, number)) = read_frame_of(mutator, frame) else {
        return scope.reified(&mut mutator.heap);
    };
    let read = &mutator.jit.held[index].read.frames[number];
    let registers = read.registers;
    if !read.described.runs_on_objects(registers, frame) {
        make_interpreted(mutator, frame);
        let activation = mutator.heap.machine_activation_at(frame);
        return mutator.heap.reify(activation);
    }
    let object = mutator.heap.reify(activation);
    let word = register_of(registers, Heap::object_word_of(frame));
    let objects = &mut record_of_read(mutator, index, number).objects;
    if !objects.contains(&word) {
        objects.push(word);
    }
    object
}

/// The number in its frame of the register `register` of the scope whose header
/// is `frame`, the frame `number` of those read of the stretch at `index`, and
/// where it lies; `None` for one of baseline code, whose registers are the
/// interpreter's.
fn place_of(
    mutator: &Mutator<'_>,
    (index, number): (usize, usize),
    frame: PhysicalFrame,
    register: u16,
) -> Option<(u16, Option<DescribedPlace>)> {
    let read = &mutator.jit.held[index].read.frames[number];
    read.described.place_of(read.registers, frame, register)
}

/// Register `register` of `scope`, which the caller knows to hold a value: of a
/// frame of optimized code that stands from where the code's description says.
/// A value the code made no object of has its frame made the interpreter's.
pub(crate) fn register<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    register: u16,
) -> Value<'gc> {
    let Some(activation) = scope.activation() else {
        return scope.register(&mutator.heap, register);
    };
    let frame = Heap::physical_frame_of(activation);
    let Some(found) = read_frame_of(mutator, frame) else {
        return scope.register(&mutator.heap, register);
    };
    let Some((word, place)) = place_of(mutator, found, frame, register) else {
        return scope.register(&mutator.heap, register);
    };
    let held = &mutator.jit.held[found.0];
    let registers = held.read.frames[found.1].registers;
    let mut written = (held.leaving.get(registers).into_iter()).flat_map(|record| &record.written);
    if let Some((_, bits)) = written.find(|(written, _)| *written == word) {
        return mutator.heap.machine_value(*bits);
    }
    match place {
        Some(DescribedPlace::Tagged(slot)) => {
            let slot = registers.register(u32::from(slot.0));
            mutator.heap.machine_value(mutator.heap.walked_word(slot))
        }
        Some(DescribedPlace::Constant(bits)) => mutator.heap.machine_value(bits),
        _ => {
            make_interpreted(mutator, frame);
            let activation = mutator.heap.machine_activation_at(frame);
            ScopeCursor::standing(activation).register(&mutator.heap, register)
        }
    }
}

/// Stores `value`, which is no object, in register `register` of `scope`. A
/// frame of optimized code that stands has it in its record, since its code may
/// keep one word for several registers and none for a constant, and leaves the
/// code at its return, as one the interpreter goes on with.
pub(crate) fn set_register<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    register: u16,
    value: Value<'gc>,
) {
    let place = scope.activation().and_then(|activation| {
        let frame = Heap::physical_frame_of(activation);
        let found = read_frame_of(mutator, frame)?;
        let (word, _) = place_of(mutator, found, frame, register)?;
        Some((found, word))
    });
    let Some(((index, number), word)) = place else {
        return scope.set_register(&mut mutator.heap, register, value);
    };
    debug_assert!(
        value.as_object().is_none(),
        "internal: a record names no object of the program's"
    );
    let bits = mutator.heap.machine_word_of(value);
    let written = &mut record_of_read(mutator, index, number).written;
    match written.iter_mut().find(|(each, _)| *each == word) {
        Some((_, before)) => *before = bits,
        None => written.push((word, bits)),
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
        let activation = mutator.heap.frame_activation(frame)?;
        return ScopeCursor::standing(activation).above(&mutator.heap);
    }
    if let Some(index) = index_holding(mutator, physical) {
        read_the_topmost(mutator, index);
        read_down_to(mutator, index, physical);
        let above = mutator.jit.held[index].callee.header;
        let above = ScopeCursor::standing(mutator.heap.machine_activation_at(above));
        return std::iter::successors(Some(above), |scope| scope.below(&mutator.heap))
            .take_while(|scope| Heap::physical_frame_of(scope.standing_activation()) != physical)
            .last();
    }
    let below = |held: &HeldStretch| Heap::physical_frame_of(held.below());
    let index = (mutator.jit.held).partition_point(|held| physical.is_above(below(held)));
    let called = mutator.jit.held.get(index).is_some_and(|held| {
        below(held) == physical && matches!(held.entered, EnteredBy::ACall { .. })
    });
    if called {
        while read_next(mutator, index) {}
        let outermost = mutator.jit.held[index].read.frames.last()?.header;
        let outermost = mutator.heap.machine_activation_at(outermost);
        return Some(ScopeCursor::standing(outermost));
    }
    let activation = mutator.heap.frame_activation(frame)?;
    ScopeCursor::standing(activation).above(&mutator.heap)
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
            .is_some_and(|record| !(record.objects.is_empty() && record.written.is_empty()));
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
        stands_no_more(mutator, index, frame.call.body);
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
        let index = match index_below(mutator, frame) {
            Some(index) => {
                if !mutator.jit.held[index].read.from_the_topmost {
                    forget_read(mutator, index);
                }
                Some(index)
            }
            None => index_holding(mutator, frame),
        };
        if below_unless_held(mutator, current).is_none()
            && let Some(index) = index
        {
            if next_is_optimized(mutator, index) {
                return;
            }
            read_next(mutator, index);
        }
        match below_unless_held(mutator, current) {
            Some(below) => current = below.standing_activation(),
            None => return,
        }
    }
}

/// Whether the frame of the stretch at `index` that is read next runs
/// optimized code, or there is none.
fn next_is_optimized(mutator: &Mutator<'_>, index: usize) -> bool {
    let held = &mutator.jit.held[index];
    if (held.read.frames.last()).is_some_and(|last| last.registers == held.entry) {
        return true;
    }
    let callee = held.read.last.unwrap_or(held.callee);
    let mut leaving = (mutator.jit).leaving_frames_of(&held.leaving, Some(callee.registers));
    let step = step_below(mutator, &callee, &mut leaving);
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
        let read = &mutator.jit.held[index].read;
        Some(read.frames.first().filter(|_| read.from_the_topmost)?)
    } else if let Some(index) = index_holding(mutator, frame) {
        let held = &mutator.jit.held[index];
        let number = read_number(held, frame)?;
        let next = held.read.frames.get(number + 1);
        if next.is_none() && held.read.frames[number].registers != held.entry {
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

/// The number among the frames read of `held` of the one a scope of which has
/// the header `frame`.
fn read_number(held: &HeldStretch, frame: PhysicalFrame) -> Option<usize> {
    let read = &held.read.frames;
    if frame.is_above(read.first()?.innermost) {
        return None;
    }
    let number = read.partition_point(|each| each.header.is_above(frame));
    (number < read.len()).then_some(number)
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
        let held = &mutator.jit.held[index];
        let read = &held.read.frames[read_number(held, physical)?];
        if read.described.optimized.is_some() {
            return None;
        }
    }
    mutator.heap.frame_activation(frame)
}

/// The bodies the frames of `held` stand in, each once: one step a frame.
fn stood_in(mutator: &Mutator<'_>, held: &HeldStretch) -> Vec<BodyFrames> {
    let mut bodies = std::collections::BTreeMap::new();
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
    let mut step = step_below(mutator, &held.callee, &mut leaving);
    loop {
        *bodies.entry(step.frame.call.body).or_insert(0) += 1;
        if step.frame.registers == held.entry {
            break;
        }
        step = step_below(mutator, &step.next, &mut leaving);
    }
    (bodies.into_iter())
        .map(|(body, frames)| BodyFrames {
            body,
            frames,
            leaves: false,
        })
        .collect()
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
    let mut frames = std::collections::BTreeMap::new();
    for each in (mutator.jit.held.iter()).flat_map(|held| stood_in(mutator, held)) {
        *frames.entry(each.body).or_insert(0) += each.frames;
    }
    mutator.jit.stood_in.steps.set(steps);
    let most = (frames.iter())
        .map(|(body, frames)| (&mutator.jit.bodies[*body as usize], *frames))
        .filter(|(installed, _)| installed.tier == super::Tier::Optimized)
        .max_by_key(|(_, frames)| *frames)
        .and_then(|(installed, frames)| Some((installed.code.upgrade()?, frames)));
    (frames.values().sum(), most)
}

/// The held stretch of `number`, unless it is gone.
fn index_of_number(held: &[HeldStretch], number: u64) -> Option<usize> {
    held.binary_search_by_key(&number, |held| held.number).ok()
}

/// The bodies the held frames stand in, ascending, each once: a step for
/// each, and one for each frame of the stretches not asked before.
pub(crate) fn bodies(mutator: &mut Mutator<'_>) -> Vec<BodyIndex> {
    let unasked_from = mutator.jit.stood_in.unasked_from;
    mutator.jit.stood_in.unasked_from = mutator.jit.stood_in.next;
    let first = (mutator.jit.held).partition_point(|held| held.number < unasked_from);
    for index in first..mutator.jit.held.len() {
        forget_read(mutator, index);
        let number = mutator.jit.held[index].number;
        let bodies = stood_in(mutator, &mutator.jit.held[index]);
        for each in &bodies {
            let stretches = mutator.jit.stood_in.bodies.entry(each.body).or_default();
            stretches.count += 1;
            stretches.untold.push(number);
        }
        mutator.jit.held[index].stood_in = bodies;
    }
    mutator.jit.stood_in.bodies.keys().copied().collect()
}

/// Has every held frame in a copy given up since it was compiled leave it once
/// its callee returns, but for those that are to leave already
/// (`standing::leave`): what whoever unlinks code asks last, once `bodies`
/// answered.
pub(crate) fn leave_given_up(mutator: &mut Mutator<'_>) {
    leave(mutator, false);
}

/// Has every held frame in a copy given up leave it once its callee returns,
/// or `all` of optimized code, as the stress mode `LEAVE_CALLERS` asks. One
/// walk over the frames of each stretch some of which are still to be told so,
/// and a step for each body a held frame stands in.
pub(crate) fn leave(mutator: &mut Mutator<'_>, all: bool) {
    let standing_in = bodies(mutator);
    let mut untold = Vec::new();
    for body in standing_in {
        let installed = &mutator.jit.bodies[body as usize];
        if (installed.given_up || all && installed.tier == super::Tier::Optimized)
            && let Some(stretches) = mutator.jit.stood_in.bodies.get_mut(&body)
        {
            untold.append(&mut stretches.untold);
        }
    }
    untold.sort_unstable();
    untold.dedup();
    if untold.is_empty() {
        return;
    }
    for number in &untold {
        if let Some(index) = index_of_number(&mutator.jit.held, *number) {
            forget_read(mutator, index);
        }
    }
    let return_stub = mutator.jit.leaving_frames().return_stub();
    let zone = mutator.jit.zone_address();
    let mut stretches = std::mem::take(&mut mutator.jit.held);
    for number in untold {
        let Some(index) = index_of_number(&stretches, number) else {
            continue;
        };
        let held = &mut stretches[index];
        let is_to_leave = |body: BodyIndex| {
            let body = &mutator.jit.bodies[body as usize];
            body.given_up || all && body.tier == super::Tier::Optimized
        };
        if !(held.stood_in.iter()).any(|each| !each.leaves && is_to_leave(each.body)) {
            continue;
        }
        for each in &mut held.stood_in {
            each.leaves |= is_to_leave(each.body);
        }
        let mut records = Vec::new();
        // Where the word is that the next frame's callee returns by: the
        // stretch's own for the topmost.
        let mut place: Option<StackPosition> = None;
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving, None);
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        let mut swapped = Vec::new();
        loop {
            let frame = &step.frame;
            if !step.leaves && is_to_leave(frame.call.body) {
                let Ok(original) = u32::try_from(frame.return_address - zone) else {
                    unreachable!("internal: a frame returns into the code zone");
                };
                records.push(LeavingFrame::new(frame.registers, CodeOffset(original)));
                swapped.push(place);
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
        for place in swapped {
            match place {
                Some(place) => mutator.heap.set_walked_word(place, return_stub),
                None => held.callee.return_address = return_stub,
            }
            mutator.jit.statistics.leaving_frames += 1;
        }
        for record in records {
            held.leaving.insert(record);
        }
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
    // The bodies have other numbers now: every stretch is asked afresh.
    mutator.jit.stood_in.bodies.clear();
    mutator.jit.stood_in.unasked_from = 0;
    let mut all = std::mem::take(&mut mutator.jit.held);
    for (held, places) in all.iter_mut().zip(places) {
        held.stood_in.clear();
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
}

/// The rebuilt frame above the innermost held stretch returned `value`'s word
/// and was popped: enters the frame that called it again, in the code its call
/// returns to -- in the return stub where it is to leave that code --, as the
/// callee's own return would have. Where the run loop is to take a safepoint
/// before anything runs on, or a stack has no room for the entry, the frame is
/// made the interpreter's instead, whose send takes the value.
#[cold]
#[inline(never)]
pub(crate) fn returned_into(mutator: &mut Mutator<'_>, value: u64) -> Resumption {
    let Some(index) = mutator.jit.held.len().checked_sub(1) else {
        unreachable!("internal: a frame returns into a stretch that is held");
    };
    debug_assert!(
        mutator.heap.activation_stack_top() == mutator.jit.held[index].top,
        "internal: the frame above the innermost held stretch is the one popped"
    );
    #[cfg(test)]
    if let Some(hook) = mutator.jit.before_resumption {
        hook(mutator);
    }
    if mutator.heap.real_safepoint_requested()
        || !super::has_room_to_enter(mutator, |counts| &mut counts.after_standing)
    {
        peel(mutator, index, true);
        let Some(sender) = mutator.heap.top_activation() else {
            unreachable!("internal: the frame just written is the stack's");
        };
        return Resumption::ReturnedToSend { sender, value };
    }
    forget_read(mutator, index);
    let Some(held) = mutator.jit.held.pop() else {
        unreachable!("internal: found above");
    };
    mutator.jit.stood_in.forget(&held);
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
            if held.notes_object {
                mutator.heap.note_entered_object(activation);
            }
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
