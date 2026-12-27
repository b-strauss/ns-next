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
//! it. Whoever has to read or pop one of the frames of a stretch has it
//! rebuilt first, one physical frame at a time from the topmost down (`peel`),
//! which then is the frame the others stand below: a step whose cost is that
//! frame's own, and which no frame takes twice between the call that made it
//! and its return. What a safepoint does to the frames of the interpreter it
//! does after every held stretch is the interpreter's (`settle`).
//!
//! A held stretch keeps the records of its frames that are to leave their code
//! (`jit::leaving`), so that a stretch above it has its own alone.

use crate::heap::walk::{PhysicalFrame, ScopeCursor, StackPosition};
use crate::heap::{ActivationReference, FrameReference, Heap};
use crate::interpreter::Mutator;
use ns_memory::CodeOffset;

use super::leaving::LeavingFrame;
use super::macro_assembler::{Abi, Roles};
use super::materialize::{Callee, WalkedFrame, caller_of, return_address_of, return_address_place};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, SavedRegisters};
use super::{BodyIndex, Resumption};

/// The words of the entry block that say how the stretch was entered, which
/// an entry above it writes over.
const ENTERED_WORDS: [BlockWord; 4] = [
    BlockWord::RegisterBase,
    BlockWord::EnteredByCall,
    BlockWord::EnteredStackPointer,
    BlockWord::EnteredReturnAddress,
];

/// The frame an exit rebuilt above others, as the walk found it.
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
    leaving: Vec<LeavingFrame>,
    /// Its number among the stretches held so far: those that are held stand
    /// in the order of their numbers.
    number: u64,
    /// The bodies its frames stand in, each once, from the first time
    /// `StoodIn` asked on.
    stood_in: Vec<BodyFrames>,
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

    pub(super) fn leaving(&self) -> &[LeavingFrame] {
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
/// frames below the topmost standing. Not while a debugger reads every
/// variable of every frame, which the code's maps do not keep.
pub(super) fn may_stand(
    mutator: &Mutator<'_>,
    entry: StackPosition,
    innermost: StackPosition,
) -> bool {
    !mutator.heap.keeps_every_variable()
        && mutator.heap.debugger_bits() == 0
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
    let place = return_address_place(registers, call.frame_arguments);
    Step {
        frame: WalkedFrame {
            registers,
            return_address,
            call,
        },
        leaves: record.is_some(),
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
    let held = &mutator.jit.held[index];
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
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
    super::materialize::rebuild_standing(mutator, &step.frame, callee);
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
    let held = &mut mutator.jit.held[index];
    if let Some(position) =
        (held.stood_in.iter()).position(|each| each.body == step.frame.call.body)
    {
        held.stood_in[position].frames -= 1;
        if held.stood_in[position].frames == 0 {
            held.stood_in.swap_remove(position);
            (mutator.jit.stood_in).leave(held.number, step.frame.call.body);
        }
    }
    if is_entry {
        mutator.jit.held.remove(index);
        return;
    }
    let outermost = mutator.heap.machine_activation_at(step.next.header);
    mutator.heap.return_into_standing(outermost);
    let held = &mut mutator.jit.held[index];
    held.callee = step.next;
    if step.leaves {
        held.leaving.pop();
    }
}

/// Makes every held frame the interpreter's, as an exit that rebuilds every
/// frame would have: what whoever changes the frames, or reads all of them,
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

/// Makes `frame`, and those of its stretch above it, the interpreter's where
/// it stands in a held one, and with `sender` the frame it returns to as well,
/// so that each may be read as any of the interpreter's.
#[inline]
pub(crate) fn make_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    if !mutator.jit.held.is_empty() {
        make_held_readable(mutator, frame, sender);
    }
}

#[cold]
#[inline(never)]
fn make_held_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame, sender: bool) {
    while let Some(index) = index_holding(mutator, frame) {
        peel(mutator, index, false);
    }
    if sender && let Some(index) = index_below(mutator, frame) {
        peel(mutator, index, false);
    }
}

/// Makes the frames of the stretch that a call `frame` made entered the
/// interpreter's, so that the frame above it on the stack is the one it sent
/// to.
pub(crate) fn make_callee_readable(mutator: &mut Mutator<'_>, frame: PhysicalFrame) {
    let below = |held: &HeldStretch| Heap::physical_frame_of(held.below());
    let count = mutator.jit.held.len();
    let index = (mutator.jit.held).partition_point(|held| frame.is_above(below(held)));
    let called = mutator.jit.held.get(index).is_some_and(|held| {
        below(held) == frame && matches!(held.entered, EnteredBy::ACall { .. })
    });
    while called && mutator.jit.held.len() == count {
        peel(mutator, index, false);
    }
}

/// Makes the frames of baseline code that stand among the `count` below
/// `activation` the interpreter's, down to the first of optimized code that
/// stands: for the walks that decide what to compile or to switch into
/// optimized code, which end there.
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
        if let Some(index) = index_below(mutator, Heap::physical_frame_of(current)) {
            let held = &mutator.jit.held[index];
            let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
            let step = step_below(mutator, &held.callee, &mut leaving);
            if mutator.jit.bodies[step.frame.call.body as usize].tier == super::Tier::Optimized {
                return;
            }
            peel(mutator, index, false);
        }
        match ScopeCursor::standing(current).below(&mutator.heap) {
            Some(below) => current = below.standing_activation(),
            None => return,
        }
    }
}

/// The activation below `activation`'s on the stack; none where that is one
/// of a held frame.
pub(super) fn below_unless_held<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
) -> Option<ScopeCursor<'gc>> {
    if mutator.heap.returns_into_standing(activation) {
        return None;
    }
    ScopeCursor::standing(activation).below(&mutator.heap)
}

/// The scopes of `activation` and of those below it, as far as the
/// interpreter's go: down to the first that a held frame called.
pub(super) fn scopes_until_held<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
) -> impl Iterator<Item = ScopeCursor<'gc>> {
    std::iter::successors(Some(ScopeCursor::standing(activation)), |scope| {
        below_unless_held(mutator, scope.standing_activation())
    })
}

/// The activation `frame` is married to, but for one whose compiled frame
/// stands in a held stretch, whose header says nothing.
pub(super) fn activation_unless_held<'gc>(
    mutator: &Mutator<'gc>,
    frame: FrameReference<'gc>,
) -> Option<ActivationReference> {
    let physical = mutator.heap.physical_frame_of_frame(frame)?;
    match index_holding(mutator, physical) {
        Some(_) => None,
        None => mutator.heap.frame_activation(frame),
    }
}

/// The bodies the frames of `held` stand in, each once: one step a frame.
fn stood_in(mutator: &Mutator<'_>, held: &HeldStretch) -> Vec<BodyFrames> {
    let mut bodies = std::collections::BTreeMap::new();
    let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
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
    mutator: &Mutator<'_>,
) -> (
    usize,
    Option<(std::rc::Rc<crate::bytecode::CompiledCode>, usize)>,
) {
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
        let mut records = Vec::with_capacity(held.leaving.len());
        // Where the word is that the next frame's callee returns by: the
        // stretch's own for the topmost.
        let mut place: Option<StackPosition> = None;
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        let mut swapped = Vec::new();
        loop {
            let frame = &step.frame;
            if step.leaves || is_to_leave(frame.call.body) {
                let Ok(original) = u32::try_from(frame.return_address - zone) else {
                    unreachable!("internal: a frame returns into the code zone");
                };
                records.push(LeavingFrame {
                    registers: frame.registers,
                    original: CodeOffset(original),
                });
                if !step.leaves {
                    swapped.push(place);
                }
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
        records.reverse();
        held.leaving = records;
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
    /// The frame's record, by its number from the innermost's.
    Record(usize),
}

/// Every address of code the held frames are returned into at, a list a
/// stretch: read while each still names its body. One step a frame.
pub(super) fn code_places(mutator: &Mutator<'_>) -> Vec<Vec<CodePlace>> {
    let of_one = |held: &HeldStretch| {
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
        let mut places = Vec::new();
        let (mut records, mut place) = (0, AddressIn::Callee);
        let mut step = step_below(mutator, &held.callee, &mut leaving);
        loop {
            let frame = &step.frame;
            let held_in = if step.leaves {
                records += 1;
                AddressIn::Record(records - 1)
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
                AddressIn::Record(number) => {
                    let last = held.leaving.len() - 1;
                    held.leaving[last - number].original.0 -= delta;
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
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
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
    let Some(held) = mutator.jit.held.pop() else {
        unreachable!("internal: found above");
    };
    mutator.jit.stood_in.forget(&held);
    // A return takes the frame register back to the slots its call placed
    // its arguments on, which a block a closure stub shifted lies past.
    let slots = {
        let mut leaving = mutator.jit.leaving_frames_of(&held.leaving);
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
