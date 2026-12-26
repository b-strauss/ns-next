//! The compiled frames that stand through a safepoint
//! (`docs/design/execution.md`, "Standing optimized frames"): where a poll,
//! an allocation or a push finds that the run loop's safepoint is asked for,
//! and all it will do is collect or move objects, every frame of the
//! stretch stays as machine code left it. The collector finds their tagged
//! words by their return addresses and maps (`describe`), the registers in
//! the entry block, where the exit stub saved them, and the frames go on in
//! the same code (`resumed`).
//!
//! `stands` is the one place that decides it, asked by the exit stub before
//! anything is walked or written (`Leaf::Stands`). Every safepoint it
//! refuses takes the full exit, after which each frame is the interpreter's.
//! What is asked for only while the safepoint runs, and needs those frames,
//! takes the full exit from there: the registers are loaded again and the
//! exit stub runs as though the exit were made only then.

use std::rc::Rc;

use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CompiledCode, HEADER_REGISTERS};
use crate::heap::reclaim::StackRoots;
use crate::heap::standing::{StandingEntry, StandingFrames};
use crate::heap::walk::StackPosition;
use crate::heap::{ActivationReference, CodeId, Heap, Word};
use crate::interpreter::Mutator;

use super::macro_assembler::{Abi, Roles};
use super::materialize::return_address_of;
use super::optimizing::description::NotedWord;
#[cfg(debug_assertions)]
use super::optimizing::description::{DescribedPlace, Point, VirtualObject};
use super::stubs::{BlockWord, ExitKind, REFUSED_AT_THE_BOUND, SavedRegisters};
use super::{BodyIndex, Called, OptimizedMetadata, Resumption};
use ns_memory::CodeOffset;

/// How the run loop entered the stretch, which says what its end leaves to
/// do.
#[derive(Clone, Copy)]
pub(super) enum EnteredBy {
    /// Through the entry stub at this frame, the run loop's.
    APush(ActivationReference),
    /// By a call this interpreted frame's send made: of a block whose
    /// activation counts against the depth limit, or of anything else, or
    /// of one that does not.
    ACall {
        sender: ActivationReference,
        counted: bool,
    },
}

/// What asked for the safepoint the frames stand through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AskedBy {
    /// A loop's poll, which the code goes on past.
    Poll,
    /// An allocation that found eden full, which it makes again.
    FullEden,
    /// A callee's prologue, which refused the call before it pushed the
    /// frame, and runs again.
    Push,
}

/// A stretch of compiled frames that stands while the safepoint runs.
pub(crate) struct Standing {
    asked_by: AskedBy,
    /// Where the frame register stood: at the innermost frame's register 0,
    /// or at that of the callee whose push was refused.
    innermost: StackPosition,
    /// The body the exit lies in: the innermost frame's, or that callee's.
    body: BodyIndex,
    /// Where the code goes on, from the body's start.
    resume: u32,
    /// Set once the entry it left is back in Rust; none before.
    entered: Option<EnteredBy>,
    /// What the frames name by number, which a full collection keeps:
    /// gathered with their words (`describe`).
    names: NamedByFrames,
    /// Set for frames that are on their way into the full exit.
    leaving: bool,
}

/// What the frames of a stretch name beside objects.
#[derive(Default)]
struct NamedByFrames {
    /// The bodies they stand in, ascending, each once.
    bodies: Vec<BodyIndex>,
    codes: Vec<CodeId>,
    guards: Vec<crate::mixin::DispatchId>,
    levels: Vec<crate::heap::ApplicationIndex>,
}

/// Whether what is asked of the safepoint, or a mode the run is in, needs
/// every frame to be the interpreter's. These do: an optimizing compile,
/// which reads the frames for its feedback and may switch one; a compaction
/// of the code zone, which moves the code under them; every request of a
/// debugger, and a run that keeps every variable for one, which the maps do
/// not; and a stress mode that suspends, patches, invalidates or compacts
/// there, or that forced this exit. A scavenge and a full collection, with
/// the slide of the feedback sites, and the stress modes that make them or
/// move every object, do not.
fn needs_the_interpreters_frames(mutator: &Mutator<'_>) -> bool {
    let jit = &mutator.jit;
    jit.every_safepoint_exits
        || jit.compaction_requested()
        || !jit.optimization_requests.is_empty()
        || !jit.parked_for_recompilees.is_empty()
        || mutator.heap.debugger_bits() != 0
        || mutator.heap.keeps_every_variable()
        || jit.invalidate_stress
        || jit.deopt_stress
            && jit
                .machine_words
                .get(crate::heap::machine_words::MachineWord::DeoptCountdown)
                == 0
}

/// `Leaf::Stands`: whether the frames of the exit `kind` at `code_address`,
/// which left the frame register at `frame_address`, stand through the
/// safepoint it asks for. Reads one body and walks nothing.
pub(crate) fn stands(
    mutator: &mut Mutator<'_>,
    frame_address: u64,
    kind: u64,
    code_address: u64,
) -> bool {
    // Frames that stood and are to leave after all (`resumed`).
    if let Some(standing) = mutator.jit.standing.take() {
        debug_assert!(
            standing.leaving,
            "internal: a stretch asks once whether it stands"
        );
        return false;
    }
    let asked_by = if kind == ExitKind::Safepoint as u64 {
        AskedBy::Poll
    } else if kind == ExitKind::EdenFull as u64 {
        AskedBy::FullEden
    } else {
        AskedBy::Push
    };
    let collects = mutator.heap.collection_requested() || mutator.heap.scavenge_requested();
    let real = mutator.heap.real_safepoint_requested();
    let asks = match asked_by {
        AskedBy::Poll => collects || (mutator.heap.safepoint_requested() && !real),
        // An empty eden that is full holds nothing of this size, and would
        // be asked for again without end.
        AskedBy::FullEden => mutator.heap.eden_holds_objects() && (collects || !real),
        AskedBy::Push => collects,
    };
    if !asks || needs_the_interpreters_frames(mutator) {
        return false;
    }
    let Some(innermost) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    let Some((body, resume)) = goes_on_at(mutator, asked_by, code_address, innermost) else {
        return false;
    };
    if asked_by == AskedBy::FullEden && !collects {
        mutator.heap.request_scavenge(false);
    }
    mutator.jit.statistics.stands += 1;
    mutator.jit.standing = Some(Standing {
        asked_by,
        innermost,
        body,
        resume,
        entered: None,
        names: NamedByFrames::default(),
        leaving: false,
    });
    true
}

/// The body the exit at `code_address` lies in, and where in it the code
/// goes on; `None` for an exit whose frames cannot stand: a push refused for
/// another reason than the request, by a stub, which has no body to run
/// again, or by the prologue of the very body the run loop called, below
/// which no compiled frame stands.
fn goes_on_at(
    mutator: &Mutator<'_>,
    asked_by: AskedBy,
    code_address: u64,
    innermost: StackPosition,
) -> Option<(BodyIndex, u32)> {
    let jit = &mutator.jit;
    let index = jit.installed_index_at(return_address_of(code_address))?;
    let body = &jit.bodies[index as usize];
    let word = jit.block.get(BlockWord::ExitProgramCounter.index());
    if asked_by == AskedBy::Push {
        let refused_for_it = word == u64::from(REFUSED_AT_THE_BOUND)
            && innermost != super::materialize::entry_registers(mutator);
        return refused_for_it.then_some((index, 0));
    }
    if body.tier == super::Tier::Baseline {
        let program_counter = u32::try_from(word).ok()?;
        return Some((index, body.map.machine_offset(program_counter)?));
    }
    let offset = jit.offset_in(body, return_address_of(code_address))?;
    let stands = &body.stands;
    let place = stands
        .binary_search_by_key(&offset, |stand| stand.exit)
        .ok()?;
    Some((index, stands[place].resume))
}

/// Notes how the stretch that stands was entered, and answers where the run
/// loop takes its safepoint: at the frame below it that the interpreter
/// knows, where that frame stands.
pub(super) fn left_standing(mutator: &mut Mutator<'_>, entered: EnteredBy) -> Resumption {
    let activation = match entered {
        EnteredBy::APush(activation)
        | EnteredBy::ACall {
            sender: activation, ..
        } => activation,
    };
    let Some(standing) = &mut mutator.jit.standing else {
        unreachable!("internal: only a stretch that stands is left standing");
    };
    standing.entered = Some(entered);
    let program_counter = u32::try_from(mutator.heap.activation_program_counter(activation))
        .expect("internal: a program counter fits 32 bits");
    Resumption::Safepoint {
        activation,
        program_counter,
    }
}

/// A frame of the stretch as `describe` reads it.
#[derive(Clone, Copy)]
struct Frame {
    /// Where its register 0 lies.
    registers: StackPosition,
    body: BodyIndex,
    /// The address of its code it stands at: a call's return address, or
    /// the exit's.
    address: usize,
    /// The number, among the frame's registers, from which on its words are
    /// its callee's: the callee's header, since its arguments are the
    /// frame's slots, or for a refused push the callee's register 0, on
    /// which a stub may have laid a block's arguments over the frame's
    /// registers; none for the innermost, which has no callee.
    callee_from: Option<u32>,
    waits: Awaits,
}

/// What a frame waits for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Awaits {
    /// Its callee's value.
    Value,
    /// Its callee's value, whose push was refused, so that it may run
    /// its send again.
    RefusedCallee,
    /// It is the innermost, at an instruction.
    Nothing,
}

/// A question to a body's analysis, and the frames of the body that ask it.
type AskingFrames = std::collections::BTreeMap<(BodyIndex, u32, Asked), Vec<Frame>>;

/// Hands the heap the tagged words of the stretch that stands, and keeps
/// what its frames name by number: one walk, before the safepoint does
/// anything, whatever it then does. A register no frame needs is dropped
/// here (`r[vm.activation.dead-registers-nilled]`). It reads each word of
/// the frames a bounded number of times: a frame of optimized code by its
/// map, one of baseline code by the analysis of its body, whose answers are
/// filled body by body, a pass for every room-full of them.
pub(crate) fn describe(mutator: &mut Mutator<'_>) {
    let Some(standing) = &mutator.jit.standing else {
        unreachable!("internal: a stretch is described while it stands");
    };
    let (asked_by, innermost, body) = (standing.asked_by, standing.innermost, standing.body);
    let Some(entered) = standing.entered else {
        unreachable!("internal: a stretch is described once the run loop has it");
    };
    let frames = frames_of_the_stretch(mutator, asked_by, innermost, body);
    #[cfg(all(test, debug_assertions))]
    record_stood(mutator, &frames, asked_by);
    let Some(outermost) = frames.last() else {
        unreachable!("internal: a stretch has a frame");
    };
    let entry = &mutator.jit.bodies[outermost.body as usize];
    let argument_count = entry.argument_count;
    let entry_registers = outermost.registers;
    let called = match entered {
        EnteredBy::APush(_) => None,
        EnteredBy::ACall { .. } => Some(
            entry
                .code
                .upgrade()
                .expect("internal: a frame's body lives")
                .kind,
        ),
    };
    let mut standing_frames = StandingFrames::new(StandingEntry {
        registers: entry_registers,
        argument_count,
        called,
    });
    if let EnteredBy::APush(activation) = entered {
        // The interpreter's push wrote this header, and optimized code keeps
        // the current class alone of a word that repeats it.
        mutator.heap.restore_class_operand(activation);
        for word in 1..u32::from(HEADER_REGISTERS) {
            standing_frames.mark(entry_registers.register(u32::from(argument_count) + word));
        }
    }
    match asked_by {
        AskedBy::Push => mark_refused_callee(mutator, &mut standing_frames, body, innermost),
        AskedBy::Poll | AskedBy::FullEden => {
            mark_beyond_the_map(mutator, &mut standing_frames, &frames[0]);
        }
    }
    let mut names = NamedByFrames::default();
    let mut asking = AskingFrames::new();
    let mut unneeded: Vec<StackPosition> = Vec::new();
    for frame in &frames {
        note_names(mutator, &mut names, frame);
        if frame.waits == Awaits::RefusedCallee {
            mark_refused_slots(mutator, &mut standing_frames, frame);
        }
        if mutator.jit.bodies[frame.body as usize].tier == super::Tier::Optimized {
            mark_optimized(mutator, &mut standing_frames, &mut unneeded, frame);
        } else {
            mark_baseline_header(mutator, &mut standing_frames, frame);
            let was_pushed =
                matches!(entered, EnteredBy::APush(_)) && frame.registers == entry_registers;
            ask_of(mutator, &mut asking, frame, was_pushed);
        }
    }
    mark_baseline_registers(mutator, &mut standing_frames, &mut unneeded, &asking);
    // Once every frame has said what it needs: a callee's arguments are its
    // sender's slots.
    for position in unneeded {
        let argument = entry_registers
            .register_at(position)
            .is_some_and(|number| number < u32::from(argument_count));
        // The entry's arguments are the frame's below as well, whose needs
        // the trace knows (`StandingFrames::arguments`).
        if !argument && !standing_frames.is_marked(position) {
            mutator.heap.drop_standing_word(position);
        }
    }
    #[cfg(debug_assertions)]
    for frame in &frames {
        poison(mutator, &standing_frames, frame);
    }
    names.bodies.sort_unstable();
    names.bodies.dedup();
    if let Some(standing) = &mut mutator.jit.standing {
        standing.names = names;
    }
    mutator.heap.stand(standing_frames);
}

/// The frames of the stretch, innermost first, the callee of a refused push
/// not among them: it was never pushed. The walk is the exit's
/// (`materialize::walk_frames`), and ends where that one does, at the frame
/// the run loop entered or called: below it lies the interpreter's.
fn frames_of_the_stretch(
    mutator: &mut Mutator<'_>,
    asked_by: AskedBy,
    innermost: StackPosition,
    body: BodyIndex,
) -> Vec<Frame> {
    super::materialize::walk_frames(mutator, innermost);
    let mut frames = Vec::with_capacity(mutator.jit.raw_walk.frames.len() + 1);
    let mut callee = (innermost, mutator.jit.bodies[body as usize].argument_count);
    if asked_by != AskedBy::Push {
        frames.push(Frame {
            registers: innermost,
            body,
            address: return_address_of(mutator.jit.block.get(BlockWord::ExitCodeAddress.index())),
            callee_from: None,
            waits: Awaits::Nothing,
        });
    }
    for walked in std::mem::take(&mut mutator.jit.raw_walk.frames) {
        let (callee_registers, callee_arguments) = callee;
        let Some(start) = walked.registers.register_at(callee_registers) else {
            unreachable!("internal: a callee lies above its caller's register 0");
        };
        let refused = frames.is_empty();
        let arguments = if refused { 0 } else { callee_arguments };
        frames.push(Frame {
            registers: walked.registers,
            body: walked.call.body,
            address: return_address_of(walked.return_address),
            callee_from: Some(start + u32::from(arguments)),
            waits: if refused {
                Awaits::RefusedCallee
            } else {
                Awaits::Value
            },
        });
        callee = (walked.registers, walked.call.frame_arguments);
    }
    frames
}

/// Marks what a refused call handed its callee, whose prologue runs again:
/// the arguments, and the registers the convention hands the receiver, the
/// current class and, for a block, the closure and the argument the call
/// places itself, `cull:`'s receiver, over.
fn mark_refused_callee(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    body: BodyIndex,
    registers: StackPosition,
) {
    let (argument_count, is_block) = {
        let body = &mutator.jit.bodies[body as usize];
        (body.argument_count, body.is_block)
    };
    let roles = Roles::of_abi(Abi::host());
    let block = &mutator.jit.block;
    let mut add = |register: ns_assembler::Register| -> u64 {
        let word = SavedRegisters::word_of(register.0);
        let bits = block.get(word);
        standing.add_register(word, bits);
        bits
    };
    add(roles.callee_receiver());
    add(roles.callee_class());
    if is_block {
        add(roles.callee_closure());
        // The one argument lies in its slot only where the register says
        // that it holds no value.
        if argument_count == 1 && add(roles.callee_argument()) != Word::NO_VALUE_BITS {
            return;
        }
    }
    for number in 0..u32::from(argument_count) {
        standing.mark(registers.register(number));
    }
}

/// Marks the slots a refused send of `frame` placed its arguments on, which
/// the send takes them from if it runs again
/// (`materialize::give_back_the_sources`): a block's callee lies past them.
fn mark_refused_slots(mutator: &Mutator<'_>, standing: &mut StandingFrames, frame: &Frame) {
    let Some(slots) = super::materialize::argument_slots_of(mutator, frame.body, frame.address)
    else {
        return;
    };
    for number in slots {
        standing.mark(frame.registers.register(number));
    }
}

/// Marks what the code of the innermost frame goes on reading that no
/// description lists: words of its frame, and machine registers.
fn mark_beyond_the_map(mutator: &Mutator<'_>, standing: &mut StandingFrames, frame: &Frame) {
    let body = &mutator.jit.bodies[frame.body as usize];
    if body.tier == super::Tier::Baseline {
        return;
    }
    let stand = mutator
        .jit
        .offset_in(body, frame.address)
        .and_then(|offset| {
            let place = body
                .stands
                .binary_search_by_key(&offset, |stand| stand.exit)
                .ok()?;
            Some(&body.stands[place])
        });
    let Some(stand) = stand else {
        unreachable!("internal: a frame of optimized code stands at an exit that says how");
    };
    for number in &stand.words {
        standing.mark(frame.registers.register(*number));
    }
    let mut left = stand.registers;
    while left != 0 {
        let number = u8::try_from(left.trailing_zeros())
            .expect("internal: a register's number is a bit of 32");
        left &= left - 1;
        let word = SavedRegisters::word_of(number);
        standing.add_register(word, mutator.jit.block.get(word));
    }
}

/// Adds what `frame` names by number: its body, the id its code runs under,
/// and the guard and the level its header records.
fn note_names(mutator: &mut Mutator<'_>, names: &mut NamedByFrames, frame: &Frame) {
    let body = &mutator.jit.bodies[frame.body as usize];
    let Some(code) = body.code.upgrade() else {
        unreachable!("internal: the body of a frame that stands lives");
    };
    let method = body.method.as_ref().and_then(std::rc::Weak::upgrade);
    let argument_count = body.argument_count;
    names.bodies.push(frame.body);
    if code.addresses_own_slots {
        let header = frame.registers.header(argument_count);
        let (guard, level) = mutator.heap.walked_own_slot_ids(header);
        names.guards.push(guard);
        names.levels.push(level);
    }
    let code_id = super::materialize::code_id(&mut mutator.heap, &code, method.as_ref());
    names.codes.push(code_id);
}

/// Marks the words the maps of a frame of optimized code list, and adds its
/// own arguments, which are its sender's slots, to `unneeded`: what neither
/// lists goes. No other word of it does, since whoever writes the
/// interpreter's frame from it writes every register
/// (`materialize::rebuild`).
fn mark_optimized(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    unneeded: &mut Vec<StackPosition>,
    frame: &Frame,
) {
    let (copy, offset) = copy_and_offset(mutator, frame);
    let argument_count = mutator.jit.bodies[frame.body as usize].argument_count;
    let holds = |noted: NotedWord| {
        let slot = noted
            .slot
            .position(frame.registers.header(argument_count), argument_count);
        mutator.heap.walked_word(slot) >> noted.bit & 1 == 1
    };
    let Some(tagged) = copy.descriptions.tagged_slots(offset) else {
        unreachable!("internal: every address optimized code is left at is described");
    };
    for slot in tagged.always.slots() {
        standing.mark(frame.registers.register(u32::from(slot.0)));
    }
    for (noted, slots) in tagged.retained() {
        if holds(noted) {
            for slot in slots.slots() {
                standing.mark(frame.registers.register(u32::from(slot.0)));
            }
        }
    }
    if frame.waits == Awaits::RefusedCallee {
        let Some(point) = copy.descriptions.refused(offset) else {
            unreachable!("internal: a call that can be refused is described for it");
        };
        // One the call wrote over, the send takes back from a slot
        // (`mark_refused_slots`).
        point.each_tagged_word(holds, |slot| {
            let number = u32::from(slot.0);
            if frame.callee_from.is_none_or(|callee| number < callee) {
                standing.mark(frame.registers.register(number));
            }
        });
    }
    unneeded.extend((0..u32::from(argument_count)).map(|number| frame.registers.register(number)));
}

/// A frame of a stretch that stood, for a test to read.
#[cfg(all(test, debug_assertions))]
#[derive(Debug, Clone)]
pub(super) struct Stood {
    /// The body's, and those of the scopes it stood in that its copy
    /// inlined.
    pub(super) codes: Vec<CodeId>,
    pub(super) tier: super::Tier,
    pub(super) asked_by: AskedBy,
    /// What a frame of optimized code held there.
    pub(super) point: Option<super::optimizing::description::Point>,
}

#[cfg(all(test, debug_assertions))]
thread_local! {
    /// The frames of each stretch described since a test took them,
    /// innermost first.
    pub(super) static STOOD: std::cell::RefCell<Vec<Vec<Stood>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(all(test, debug_assertions))]
fn record_stood(mutator: &mut Mutator<'_>, frames: &[Frame], asked_by: AskedBy) {
    let stood = frames
        .iter()
        .map(|frame| {
            let body = &mutator.jit.bodies[frame.body as usize];
            let (tier, code) = (body.tier, body.code.upgrade().expect("it lives"));
            let method = body.method.as_ref().and_then(std::rc::Weak::upgrade);
            let mut bodies = vec![(code, method)];
            let mut point = None;
            if tier == super::Tier::Optimized {
                let (copy, offset) = copy_and_offset(mutator, frame);
                point = copy.descriptions.point(offset);
                bodies.extend(
                    point
                        .iter()
                        .flat_map(|point| &point.scopes)
                        .filter_map(|scope| copy.inlined_scope(scope.scope))
                        .map(|scope| (Rc::clone(&scope.code), scope.method.clone())),
                );
            }
            let codes = bodies
                .iter()
                .map(|(code, method)| {
                    super::materialize::code_id(&mut mutator.heap, code, method.as_ref())
                })
                .collect();
            Stood {
                codes,
                tier,
                asked_by,
                point,
            }
        })
        .collect();
    STOOD.with_borrow_mut(|all| all.push(stood));
}

/// The metadata of the copy `frame` runs, and where in its code it stands.
fn copy_and_offset(mutator: &Mutator<'_>, frame: &Frame) -> (Rc<OptimizedMetadata>, u32) {
    let Some(found) = mutator.jit.copy_and_offset(frame.body, frame.address) else {
        unreachable!("internal: optimized code keeps its metadata while a frame stands in it");
    };
    found
}

/// Marks the words of its header that a frame of baseline code goes on
/// reading: the receiver, the current class, the closure a block runs for,
/// and the object of a frame that may have one.
fn mark_baseline_header(mutator: &Mutator<'_>, standing: &mut StandingFrames, frame: &Frame) {
    let body = &mutator.jit.bodies[frame.body as usize];
    let argument_count = body.argument_count;
    standing.mark(
        frame
            .registers
            .register(u32::from(Heap::receiver_register(argument_count))),
    );
    standing.mark(
        frame
            .registers
            .register(u32::from(Heap::current_class_register(argument_count))),
    );
    if body.is_block {
        standing.mark(
            frame
                .registers
                .register(u32::from(Heap::operand_register(argument_count))),
        );
    }
    if body.reifies {
        standing.mark(
            frame
                .registers
                .register(u32::from(Heap::reified_register(argument_count))),
        );
    }
}

/// Adds `frame`, of baseline code, to the frames that ask what it asks of
/// its body: what the interpreter's frame would (`ActivationStack::asks`).
/// A frame whose callee's push was refused asks what it needs to run its
/// send again, which is no less than what it needs past it. Its flags word
/// says whether it keeps its registers for a block where one was written:
/// by code that makes blocks, or by the interpreter, which `was_pushed`
/// says pushed it, and whose frame may have made the block before, in a copy
/// that noted it.
fn ask_of(mutator: &Mutator<'_>, asking: &mut AskingFrames, frame: &Frame, was_pushed: bool) {
    let body = &mutator.jit.bodies[frame.body as usize];
    let retaining = (body.reifies || was_pushed)
        && mutator
            .heap
            .walked_retains(frame.registers.header(body.argument_count));
    let (program_counter, asked) = match frame.waits {
        Awaits::Nothing => (
            u32::try_from(mutator.jit.block.get(BlockWord::ExitProgramCounter.index()))
                .expect("internal: an exit's program counter fits 32 bits"),
            Asked::Before { retaining },
        ),
        Awaits::Value | Awaits::RefusedCallee => {
            let Some(call) = mutator.jit.return_call(frame.address) else {
                unreachable!("internal: a frame waits at a call's return address");
            };
            let asked = if frame.waits == Awaits::Value {
                Asked::InSend { retaining }
            } else {
                Asked::Before { retaining }
            };
            (call.program_counter, asked)
        }
    };
    asking
        .entry((frame.body, program_counter, asked))
        .or_default()
        .push(*frame);
}

/// Marks each register a frame of baseline code still needs, and adds each
/// other to `unneeded`. The questions of one body are answered together, as
/// many at a time as there is room for, and used before the next are.
fn mark_baseline_registers(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    unneeded: &mut Vec<StackPosition>,
    asking: &AskingFrames,
) {
    let questions: Vec<_> = asking.iter().collect();
    for of_one_body in questions.chunk_by(|first, second| first.0.0 == second.0.0) {
        let body = &mutator.jit.bodies[of_one_body[0].0.0 as usize];
        let Some(code) = body.code.upgrade() else {
            unreachable!("internal: the body of a frame that stands lives");
        };
        for at_once in of_one_body.chunks(mutator.heap.answers_at_once(&code)) {
            let asks: Vec<(u32, Asked)> = at_once
                .iter()
                .map(|((_, program_counter, asked), _)| (*program_counter, *asked))
                .collect();
            mutator.heap.keep_registers_asked(&code, &asks);
            for ((_, program_counter, asked), frames) in at_once {
                let dead = mutator
                    .heap
                    .unneeded_registers(&code, *program_counter, *asked);
                for frame in *frames {
                    mark_needed(standing, unneeded, (&code, &dead), frame);
                }
            }
        }
    }
}

/// `mark_baseline_registers` for one frame, running `code`, of which `dead`
/// are the registers it needs no more.
fn mark_needed(
    standing: &mut StandingFrames,
    unneeded: &mut Vec<StackPosition>,
    (code, dead): (&CompiledCode, &[std::ops::Range<u16>]),
    frame: &Frame,
) {
    let arguments = u32::from(code.argument_count);
    let first_above = arguments + u32::from(HEADER_REGISTERS);
    let above = u32::try_from(code.registers_above_header())
        .expect("internal: a body's registers are numbered in 16 bits");
    let mut dead = dead.iter().peekable();
    for number in (0..arguments).chain(first_above..first_above + above) {
        if frame.callee_from.is_some_and(|callee| number >= callee) {
            break;
        }
        while dead
            .next_if(|range| u32::from(range.end) <= number)
            .is_some()
        {}
        let is_dead = dead
            .peek()
            .is_some_and(|range| u32::from(range.start) <= number);
        let position = frame.registers.register(number);
        if is_dead {
            unneeded.push(position);
        } else {
            standing.mark(position);
        }
    }
}

/// Writes the word of a dead register into every word of a frame of
/// optimized code that holds a tagged word at times and that no map lists
/// here, so that code which reads one all the same finds no stale handle:
/// everything before the raw area but the words of a header that are none,
/// the words of the callee, and those of a block the code did not make. Such
/// a word is described as the block and not as tagged, and the code may go on
/// reading it, to hand the block on to a scope it inlined: it holds `nil`,
/// which names no object, on every way there (`Node::EliminatedBlock`), which
/// is checked here, so that no collection has to know it.
#[cfg(debug_assertions)]
fn poison(mutator: &mut Mutator<'_>, standing: &StandingFrames, frame: &Frame) {
    let body = &mutator.jit.bodies[frame.body as usize];
    if body.tier != super::Tier::Optimized {
        return;
    }
    let (raw_start, argument_count) = (body.layout.raw_start, u32::from(body.argument_count));
    let (copy, offset) = copy_and_offset(mutator, frame);
    let Some(point) = copy.descriptions.point(offset) else {
        unreachable!("internal: every address optimized code is left at is described");
    };
    let mut kept: Vec<u32> = Vec::new();
    for scope in &point.scopes {
        let Some(inlined) = copy.inlined_scope(scope.scope) else {
            kept.extend(argument_count..argument_count + u32::from(HEADER_REGISTERS));
            continue;
        };
        let arguments = inlined.code.argument_count;
        let header = inlined.offset + arguments;
        let tagged = [
            Heap::receiver_register(arguments),
            Heap::current_class_register(arguments),
            Heap::operand_register(arguments),
        ]
        .map(|register| inlined.offset + register);
        kept.extend(
            (header..header + HEADER_REGISTERS)
                .filter(|word| !tagged.contains(word))
                .map(u32::from),
        );
    }
    for number in unmade_words(&copy, &point) {
        assert_eq!(
            mutator.heap.walked_word(frame.registers.register(number)),
            crate::heap::Immediate::NIL.bits(),
            "internal: the word of a block that was not made holds nil"
        );
        kept.push(number);
    }
    kept.sort_unstable();
    let end = frame
        .callee_from
        .map_or(raw_start, |callee| callee.min(raw_start));
    for number in argument_count..end {
        let position = frame.registers.register(number);
        if kept.binary_search(&number).is_err() && !standing.is_marked(position) {
            mutator.heap.drop_standing_word(position);
        }
    }
}

/// The registers of the frame that stand at `point` for a block the code has
/// not made, those among them a block of its scope would copy.
#[cfg(debug_assertions)]
fn unmade_words(copy: &OptimizedMetadata, point: &Point) -> Vec<u32> {
    let mut words = Vec::new();
    let mut add = |scope: u16, places: &[(u16, DescribedPlace)]| {
        let offset = copy.inlined_scope(scope).map_or(0, |scope| scope.offset);
        let unmade = places
            .iter()
            .filter(|(_, place)| matches!(place, DescribedPlace::Virtual(_)));
        words.extend(unmade.map(|(register, _)| u32::from(offset + register)));
    };
    for scope in &point.scopes {
        add(scope.scope, &scope.registers);
        if let Some(retained) = &scope.retained {
            add(scope.scope, &retained.registers);
        }
    }
    for VirtualObject::Block { home, copied, .. } in &point.objects {
        add(*home, copied);
    }
    words
}

/// How many words of the activation stack the stretch that stands lies on,
/// past those of the frames below it: a collection reads it as it reads
/// them, though the stack's top lies below it.
#[cfg(debug_assertions)]
pub(crate) fn words(mutator: &Mutator<'_>) -> usize {
    let below = mutator.heap.activation_stack_top();
    let innermost = mutator
        .jit
        .standing
        .as_ref()
        .and_then(|standing| below.register_at(standing.innermost));
    innermost.map_or(0, |words| words as usize)
}

/// Adds what the frames that stand name by number to the roots a full
/// collection reads off the stack (`Mutator::reclaim_ids`). The feedback
/// bases, those of the bodies and of the scopes they inlined, are read off
/// the bodies at each collection, since one that slides the ranges rewrites
/// them there, and a debug build may make another at the same safepoint.
pub(crate) fn roots_into(mutator: &Mutator<'_>, roots: &mut StackRoots) {
    let Some(standing) = &mutator.jit.standing else {
        return;
    };
    let names = &standing.names;
    roots.codes.extend_from_slice(&names.codes);
    for index in &names.bodies {
        let body = &mutator.jit.bodies[*index as usize];
        roots.feedback_bases.push(body.feedback_base);
        if let Some(metadata) = &body.metadata {
            let scopes = metadata.scopes.iter().flatten();
            roots
                .feedback_bases
                .extend(scopes.map(|scope| scope.feedback_base.get()));
        }
    }
    roots.recorded_guards.extend_from_slice(&names.guards);
    roots.entered_levels.extend_from_slice(&names.levels);
}

/// The bodies the frames that stand stand in, ascending; none where none
/// stand.
pub(crate) fn bodies(jit: &super::JitState) -> &[BodyIndex] {
    jit.standing
        .as_ref()
        .map_or(&[], |standing| &standing.names.bodies)
}

/// Lets the frames that stood go on in their code, the safepoint served --
/// every register loaded with what it held, a tagged one with what the
/// collector left of it --, or, where something the safepoint left asked for
/// needs the interpreter's frames, or a stack has no room for the entry, has
/// them take the full exit. Answers as the entry they left does, that has
/// not come back until now.
#[cold]
#[inline(never)]
pub(crate) fn resumed(mutator: &mut Mutator<'_>) -> Resumption {
    let Some(mut standing) = mutator.jit.standing.take() else {
        unreachable!("internal: frames go on that stood");
    };
    let Some(entered) = standing.entered else {
        unreachable!("internal: a stretch goes on once the run loop had it");
    };
    let block = mutator.jit.block.clone();
    if let Some(frames) = mutator.heap.take_standing() {
        for (word, bits) in frames.registers() {
            block.set(*word, *bits);
        }
    }
    super::refresh_lasting_words(mutator, &block);
    super::reset_counting_words(mutator, &block);
    let abi = Abi::host();
    if standing.asked_by == AskedBy::Push && abi.calls_push() {
        // The refused call's return address lies in the word the stack
        // pointer names, which is no frame's yet and was dropped.
        let stack_pointer = SavedRegisters::word_of(Roles::of_abi(abi).stack_pointer.0);
        let Some(place) = mutator
            .heap
            .position_of_machine_address(block.get(stack_pointer))
        else {
            unreachable!("internal: machine code stands on the activation stack");
        };
        let return_address = block.get(BlockWord::RefusedReturnAddress.index());
        mutator.heap.set_walked_word(place, return_address);
    }
    let leaves = needs_the_interpreters_frames(mutator)
        || !super::has_room_to_enter(mutator, |counts| &mut counts.after_standing);
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: machine code stands in a zone");
    };
    let code = Rc::clone(zone.writer.zone());
    let resume_stub = zone.resume_stub;
    let goes_on = if leaves {
        zone.exit_stub
    } else {
        CodeOffset(mutator.jit.bodies[standing.body as usize].start + standing.resume)
    };
    block.set(
        BlockWord::MachineEntry.index(),
        code.executable_address(goes_on) as u64,
    );
    if leaves {
        standing.leaving = true;
        mutator.jit.standing = Some(standing);
    }
    super::forget_last_exit(mutator);
    let kind = super::enter_block(mutator, &code, resume_stub, &block);
    match entered {
        EnteredBy::APush(activation) => super::left_a_push(mutator, activation, &block, kind),
        EnteredBy::ACall { sender, counted } => {
            match super::left_a_call(mutator, sender, &block, kind, counted) {
                Called::Returned { value } => {
                    if !counted {
                        mutator.heap.adjust_counted_depth(1);
                    }
                    Resumption::ReturnedToSend { sender, value }
                }
                Called::Stopped(resumption) => resumption,
                Called::Refused => {
                    unreachable!("internal: a callee that stood was not refused")
                }
            }
        }
    }
}
