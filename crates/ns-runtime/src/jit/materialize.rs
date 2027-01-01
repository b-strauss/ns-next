//! The exit that materializes (`docs/design/execution.md`, "The exit
//! materializes"): a frame machine code pushed holds only the receiver and
//! the current class its call wrote, and its return address, past its
//! arguments, names the send it was pushed for. Before an exit reaches the run
//! loop, its topmost frame is written, and those that called it stand
//! (`walk_one`, `jit::held`). Where they may not, `walk_exit` steps from the
//! innermost frame to its caller
//! (`caller_of`) down to the stretch's entry frame, the one the run loop
//! entered machine code at or an interpreter's send called, reading each
//! return address where its frame keeps it (`return_address_place`);
//! `materialize_frame` then writes the
//! frames it found, outermost first, and `materialize_innermost` writes the
//! innermost frame, the one the exit left. Each is the stack's as soon as
//! it is written, so that each reads as an interpreted frame word for
//! word.
//!
//! A frame of baseline code is the interpreter's already but for its header
//! (`machine_frame`). A frame of optimized code stands for every scope its
//! code inlines where an address of it lies, with its values where the
//! allocation put them, and is rebuilt from the address's description alone
//! (`optimizing::description`): `rebuild` reads every place the description
//! names, a machine register among them, before it writes any word, then
//! writes the frames the interpreter would have there, boxes and makes what
//! no object was yet, and drops every register no place names.
//!
//! A leaf is handed its operands and reads no frame for them. Two facts it
//! still finds in one: a leaf that decides a send the sender's current class
//! (`current_class_at`), and the divorce of a frame that retains its
//! registers, at its return and in the cut, the registers it copies
//! (`divorce_machine_frame`).
//!
//! Every word written here is derived: a return address names its body and
//! send and where the send placed its callee (`JitState::return_call`), and
//! the address inside the code an exit or a leaf call
//! hands over its body (`JitState::body_of`).

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use crate::Value;

use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CodeKind, CompiledCode, HEADER_REGISTERS};
use crate::debugger::stepping::{self, Holder};
use crate::heap::header_words::HeaderWords;
use crate::heap::standing::KeptOfScopes;
use crate::heap::walk::{PhysicalFrame, RunningScope, StackPosition};
use crate::heap::{
    ActivationReference, ClassReference, CodeId, EndedFrame, FrameReference, Heap, Immediate,
    MachineFrame, MachineKind, NewClosure, ObjectReference, Word,
};
use crate::interpreter::Mutator;
use crate::interpreter::inline_cache::FeedbackBase;
use crate::mixin::MixinMethod;
use crate::types::BuiltinClass;

use super::held::{AboveStanding, step_below};
use super::leaving::LeavingFrame;
use super::optimizing::description::{
    DescribedPlace, FrameSlot, Point, ResultKind, ScopeDescription, VirtualObject,
};
use super::optimizing::graph::{ClassRecipe, ClassStart, OwnClass, SharingState};
use super::stubs::{BlockWord, ExitKind, SavedRegisters};
use super::{
    FrameLayout, InlinedScope, Installed, OptimizedMetadata, Resumption, ReturnCall, RunningCode,
};

/// Where the exit's materialization stands: the next frame to write, unless
/// it is the stretch's entry frame, which the run loop pushed. Rust's
/// alone; machine code never reads it.
#[derive(Default)]
pub(crate) struct Walk {
    callee: Option<Callee>,
}

/// What the exit's walk found (`walk_exit`), Rust's alone: the frames below
/// the innermost, outermost last; and where the innermost lies, or the
/// callee a refused call never pushed.
#[derive(Default)]
pub(crate) struct RawWalk {
    pub(super) frames: Vec<WalkedFrame>,
    innermost_registers: StackPosition,
}

/// A compiled frame the exit's walk stepped to from its callee's.
#[derive(Clone, Copy)]
pub(super) struct WalkedFrame {
    /// Where its register 0 lies.
    pub(super) registers: StackPosition,
    /// The address the call it made returns to, and that call.
    pub(super) return_address: u64,
    pub(super) call: ReturnCall,
}

/// Where register 0 lies of the frame that made `call`, whose callee's lies
/// at `callee`: the one place that finds a compiled frame from its callee's
/// (`docs/design/execution.md`, "The exit materializes"). A callee lies on
/// the slots its call placed its arguments on -- a send's, an
/// initializer invocation's, whatever the level its decision passed on to
/// takes of them, or those above the window (`sends::call_slots`) --, which
/// optimized code has at the end of its frame (`ReturnCall::callee_register`);
/// `past_slots` a block a closure stub laid past them
/// (`targets::ClosureStub`). The callee need not have been pushed: a
/// refused call's is where the frame register stood when it was refused.
#[inline(always)]
pub(crate) fn caller_of(
    callee: StackPosition,
    past_slots: bool,
    call: &ReturnCall,
) -> StackPosition {
    let shift = if past_slots { call.argument_count } else { 0 };
    let register = call.callee_register + u32::from(shift);
    let Some(caller) = callee.base_of_register(register) else {
        unreachable!("internal: a callee lies above its caller's slots");
    };
    caller
}

/// Where the frame whose register 0 lies at `registers` and whose body takes
/// `arguments` arguments keeps its return address while its machine code
/// runs: its header's first word, right past the arguments.
#[inline(always)]
pub(crate) fn return_address_place(registers: StackPosition, arguments: u16) -> StackPosition {
    registers.register(u32::from(arguments))
}

/// A frame of optimized code a trap's exit left: the frame, and
/// the installation of the copy it ran (`jit::mark_trapped_frames`).
pub(crate) struct TrappedOut {
    pub(crate) frame: PhysicalFrame,
    pub(crate) installation: u64,
}

/// Whether the exit is a trap, noting for it `frame`, which it threw out of
/// `installed`, a copy of optimized code: going straight back in would only
/// meet the trap again, so that its marking also ends what is left of an
/// arming of the marked frame's body (`jit::mark_trapped_frames`).
fn note_trap(mutator: &mut Mutator<'_>, installed: &Installed, frame: PhysicalFrame) -> bool {
    if mutator.jit.block.get(BlockWord::ExitKind.index()) != ExitKind::Trap as u64 {
        return false;
    }
    let installation = mutator.jit.bodies[installed.index as usize].installation;
    mutator.jit.trapped_out.push(TrappedOut {
        frame,
        installation,
    });
    true
}

/// Whether the exit says nothing against the optimized code it leaves: made
/// at a poll or with a safepoint requested, by an allocation that found eden
/// full, or at the return into a frame whose code a safepoint before gave up
/// (`jit::leaving`) -- and never a trap, which failed whatever is requested. A
/// send the code left to the interpreter, or a callee's budget, says nothing
/// against it either, but the frame would meet the same send again at once.
/// Asked of what holds at this very exit, the kind the stub wrote into the
/// block before anything else among it.
fn says_nothing_against_the_copy(mutator: &Mutator<'_>) -> bool {
    let kind = mutator.jit.block.get(BlockWord::ExitKind.index());
    kind != ExitKind::Trap as u64
        && (kind == ExitKind::Safepoint as u64
            || kind == ExitKind::EdenFull as u64
            || kind == ExitKind::LeftAtReturn as u64
            || mutator.heap.safepoint_requested())
}

/// Has each scope the frame `physical` stood for at `point`, rebuilt for no
/// fault of its copy, go on interpreted that the copy it has now holds a loop
/// of (`JitState`'s `standing_polls`): its next backward jump tries the switch
/// back into the copy (`jit::at_back_edge`), as no jump of its baseline code
/// does before the body's budget has run out. Any other goes on in baseline
/// code, where it is compiled: no backward jump of it could enter the copy, for
/// want of a loop there or of a loop's head without a block the compile
/// eliminated, and so does every scope of a reified frame the copy cannot take
/// (`JitState::takes_reified_frames`). Asks each scope once, over the polls of
/// one copy.
fn go_on_interpreted_where_the_copy_loops(
    mutator: &mut Mutator<'_>,
    (installed, copy): (&Installed, &OptimizedMetadata),
    point: &Point,
    physical: PhysicalFrame,
) {
    if !mutator.jit.switch_enabled {
        return;
    }
    let base = physical.register_base(installed.code.argument_count);
    let interpreted: Vec<PhysicalFrame> = {
        let heap = &mutator.heap;
        let frame = heap.machine_activation_at(physical);
        let Some((_, body)) = super::copy_of_activation(&mutator.jit, heap, frame) else {
            return;
        };
        if heap.activation_reified(frame).is_some()
            && !body.takes_reified(heap.retains_registers(frame))
        {
            return;
        }
        // The scopes from the outermost in, each with those around it, are
        // chains a poll may stand for, which name the innermost first.
        let frames = (point.scopes.iter())
            .map(|scope| {
                let inlined = copy.inlined_scope(scope.scope);
                let code = inlined.map_or(&installed.code, |inlined| &inlined.code);
                let code_id = heap.minted_code_id(code)?;
                let offset = inlined.map_or(0, |inlined| inlined.offset);
                let registers = base.register(u32::from(offset));
                Some((code_id, registers.header(code.argument_count)))
            })
            .collect::<Option<Vec<(CodeId, PhysicalFrame)>>>();
        let Some(frames) = frames else {
            return;
        };
        let sharing: Vec<SharingState> = (frames.iter())
            .map(|(_, scope)| super::sharing_of(mutator, heap.machine_activation_at(*scope)))
            .collect();
        (frames.iter().enumerate())
            .filter_map(|(index, (code_id, scope))| {
                super::standing_polls(body, *code_id, &sharing[index..]).next()?;
                Some(*scope)
            })
            .collect()
    };
    for scope in interpreted {
        let activation = mutator.heap.machine_activation_at(scope);
        mutator.heap.clear_compiled(activation);
        mutator.jit.statistics.scopes_left_interpreted += 1;
    }
}

/// `Leaf::WalkExit`: the walk of an exit that left with the frame register
/// at `frame_address`: the innermost frame's register 0, or, for a refused
/// call, that of the callee it did not push. Steps from that frame to its
/// caller (`caller_of`) until it stands at the stretch's entry frame. Each
/// frame's return address is read where the frame keeps it, and a refused
/// call's, which no frame keeps, where the stub put it
/// (`BlockWord::RefusedReturnAddress`); a frame that is to leave its code is
/// named by its record in place of either (`jit::leaving`). Answers one past
/// the frames found, which the stub has materialized one by one
/// (`materialize_frame`) before the innermost.
pub(crate) fn walk_exit(mutator: &mut Mutator<'_>, frame_address: u64) -> u64 {
    let Some(innermost) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    #[cfg(test)]
    let lookups_before = mutator.jit.return_lookups.get();
    let mut walk = std::mem::take(&mut mutator.jit.raw_walk);
    walk.frames.clear();
    walk.innermost_registers = innermost;
    walk_one(mutator, innermost, &mut walk);
    mutator.jit.raw_walk = walk;
    #[cfg(test)]
    {
        let entered_by_call = mutator.jit.block.get(BlockWord::EnteredByCall.index()) != 0;
        let walked = mutator.jit.raw_walk.frames.iter();
        let registers = std::iter::once((innermost, None))
            .chain(walked.map(|frame| {
                let address = return_address_of(frame.return_address);
                let layout = (mutator.jit.body_at_code_address(address))
                    .map(|installed| installed.layout)
                    .filter(|layout| layout.passes_at_the_end);
                let end = layout.map(|layout| frame.registers.register(layout.extent));
                (frame.registers, end)
            }))
            .collect();
        super::inlining_tests::record_walk(mutator, registers, entered_by_call, lookups_before);
    }
    mutator.jit.raw_walk.frames.len() as u64 + 1
}

/// The walk of an exit that leaves its topmost frame alone to the
/// interpreter, the frames that called it standing (`jit::held`): the frame
/// the exit left, or, where its callee's push was refused or its callee has
/// returned, the one that waits for it, one step down. A frame that waits for
/// another is never written: the interpreter's is as large as its registers
/// and those of the scopes inlined into it, and the frame it calls lies closer.
/// Where the topmost frame is the stretch's outermost, none stands.
fn walk_one(mutator: &mut Mutator<'_>, innermost: StackPosition, walk: &mut RawWalk) {
    let block = &mutator.jit.block;
    let kind = block.get(BlockWord::ExitKind.index());
    let entry = entry_registers(mutator);
    if innermost == entry {
        return;
    }
    let left_at = return_address_of(block.get(BlockWord::ExitCodeAddress.index()));
    let left = mutator.jit.frame_of_the_body_at(left_at);
    let past_slots = left.is_some_and(|(_, is_block)| is_block);
    let refused = kind == ExitKind::PushRefused as u64;
    let topmost = if refused || kind == ExitKind::LeftAtReturn as u64 {
        // Nothing is read of the callee, which has no frame.
        let callee = AboveStanding {
            registers: innermost,
            header: innermost.header(0),
            past_slots,
            return_address: if refused {
                block.get(BlockWord::RefusedReturnAddress.index())
            } else {
                mutator.jit.leaving_frames().return_stub()
            },
        };
        let step = step_below(mutator, &callee, &mut mutator.jit.leaving_frames());
        walk.frames.push(step.frame);
        if step.frame.registers == entry {
            // The stretch's one frame.
            return;
        }
        step.next
    } else {
        let Some((arguments, _)) = left else {
            unreachable!("internal: an exit but a refused call's leaves an installed body");
        };
        let place = return_address_place(innermost, arguments);
        AboveStanding {
            registers: innermost,
            header: innermost.header(arguments),
            past_slots,
            return_address: mutator.heap.walked_word(place),
        }
    };
    let registers = topmost.registers;
    super::held::stand_below(mutator, entry, topmost);
    let Some(caller) = mutator.heap.innermost_frame() else {
        unreachable!("internal: machine code runs above a frame of the interpreter's");
    };
    mutator.jit.walk.callee = Some(Callee { registers, caller });
}

/// What a walk of the compiled frames asks at each return address, and what
/// it does with the frame it finds there.
pub(super) trait WalkCompiled {
    /// The call that returns to `return_address`, found once a frame.
    fn call_returning_to(&mut self, jit: &super::JitState, return_address: usize) -> ReturnCall;
    /// The frame that made it, innermost first.
    fn meet(&mut self, mutator: &Mutator<'_>, frame: WalkedFrame);
}

impl WalkCompiled for RawWalk {
    fn call_returning_to(&mut self, jit: &super::JitState, return_address: usize) -> ReturnCall {
        let Some(call) = jit.return_call(return_address) else {
            unreachable!("internal: a compiled frame's return address lies in an installed body");
        };
        call
    }

    fn meet(&mut self, _mutator: &Mutator<'_>, frame: WalkedFrame) {
        self.frames.push(frame);
    }
}

/// The walk from `innermost` over the frames that stand as machine code left
/// them (`standing::describe`): each but the innermost is met once.
#[inline(always)]
pub(super) fn walk_frames<W: WalkCompiled>(
    mutator: &Mutator<'_>,
    innermost: StackPosition,
    walk: &mut W,
) {
    let block = &mutator.jit.block;
    let kind = block.get(BlockWord::ExitKind.index());
    let refused = kind == ExitKind::PushRefused as u64;
    let mut leaving = mutator.jit.leaving_frames();
    let left_at = return_address_of(block.get(BlockWord::ExitCodeAddress.index()));
    let word = |registers, arguments| {
        mutator
            .heap
            .walked_word(return_address_place(registers, arguments))
    };
    // The body the exit left, `None` for a call a stub refused. A block's
    // prologue refuses a call where the block would lie, a stub on the
    // send's slots: the exit's address tells the two apart.
    let left = mutator.jit.frame_of_the_body_at(left_at);
    let past_slots = left.is_some_and(|(_, is_block)| is_block);
    let return_address = match left {
        // Its callee has returned: the frame register stands at no frame, and
        // the word that named this one is not to be read any more.
        _ if kind == ExitKind::LeftAtReturn as u64 => leaving.return_stub(),
        _ if refused => block.get(BlockWord::RefusedReturnAddress.index()),
        Some((arguments, _)) => word(innermost, arguments),
        None => unreachable!("internal: an exit but a refused call's leaves an installed body"),
    };
    let entry = entry_registers(mutator);
    let callee = (innermost, past_slots, return_address);
    walk_down(mutator, callee, entry, &mut leaving, walk);
}

/// The walk over the frames below a callee, down to the one whose register 0
/// lies at `entry`: from where the callee's register 0 lies, whether it lies
/// past its caller's slots, and the address it returns to. `leaving` holds the
/// records of those of the frames that are to leave their code.
#[inline(always)]
pub(super) fn walk_down<W: WalkCompiled>(
    mutator: &Mutator<'_>,
    (mut registers, mut past_slots, mut return_address): (StackPosition, bool, u64),
    entry: StackPosition,
    leaving: &mut super::leaving::LeavingFrames<'_>,
    walk: &mut W,
) {
    let word = |registers, arguments| {
        mutator
            .heap
            .walked_word(return_address_place(registers, arguments))
    };
    while registers != entry {
        assert!(
            registers.is_above(entry),
            "internal: the walk ends at the stretch's entry frame"
        );
        // A frame that is to leave is named by its record, not by the return
        // stub's address.
        let record = leaving.named_by(return_address);
        if let Some((original, _)) = record {
            return_address = original;
        }
        // The call is found once a frame, here, and handed on: an exit walks
        // every compiled frame of its stretch.
        let call = walk.call_returning_to(&mutator.jit, return_address_of(return_address));
        registers = match record {
            Some((_, frame)) => frame,
            None => caller_of(registers, past_slots, &call),
        };
        past_slots = call.from_a_block;
        let made = return_address;
        return_address = word(registers, call.frame_arguments);
        walk.meet(
            mutator,
            WalkedFrame {
                registers,
                return_address: made,
                call,
            },
        );
    }
}

/// Where register 0 lies of the frame the stretch began at, from the block's
/// words every entry stub loaded the frame register from and the exit
/// stub's test compares it with (`MacroAssembler::branch_on_stretch_entry`):
/// one answer for the stub and the walk.
#[inline]
pub(super) fn entry_registers(mutator: &Mutator<'_>) -> StackPosition {
    let block = &mutator.jit.block;
    let address = block.get(BlockWord::StackOrigin.index())
        - block.get(BlockWord::RegisterBase.index()) * WORD_BYTES;
    let Some(registers) = mutator.heap.position_of_machine_address(address) else {
        unreachable!("internal: the entry's frame lies in the activation stack");
    };
    registers
}

/// The bytes of a word of the activation stack.
const WORD_BYTES: u64 = 8;

/// The copy of optimized code a frame of `installed` runs, and what the
/// frame is at `address` of its code: where the value of the call it made
/// is awaited, or for a `refused` call where the send runs again.
fn description_at(
    mutator: &Mutator<'_>,
    installed: &Installed,
    address: usize,
    refused: bool,
) -> (Rc<OptimizedMetadata>, Point) {
    #[cfg(test)]
    (mutator.jit.points_decoded).set(mutator.jit.points_decoded.get() + 1);
    let Some((copy, offset)) = mutator.jit.copy_and_offset(installed.index, address) else {
        unreachable!("internal: optimized code keeps its metadata while it lives");
    };
    let point = if refused {
        copy.descriptions.refused(offset)
    } else {
        copy.descriptions.point(offset)
    };
    let Some(point) = point else {
        unreachable!("internal: every address optimized code is left at is described");
    };
    (copy, point)
}

/// How the header of a frame of optimized code stands before `rebuild`.
#[derive(Clone, Copy)]
pub(crate) enum FrameHeader {
    /// The run loop pushed or resumed the frame, whose header is written
    /// already, and goes on at it.
    Written,
    /// As `Written`, but another activation is to stand above it, for
    /// which the frame waits stopped in machine code.
    Waiting,
    /// Machine code pushed the frame, for this caller's send: only its
    /// receiver, its current class and what its prologue notes are there.
    Unwritten { caller: PhysicalFrame },
}

/// A frame of optimized code `rebuild` replaces by the frames the
/// interpreter would have.
pub(crate) struct LeftFrame<'left> {
    pub(crate) frame: PhysicalFrame,
    pub(crate) installed: &'left Installed,
    pub(crate) copy: &'left OptimizedMetadata,
    pub(crate) header: FrameHeader,
    /// What was recorded of it while it stood, where it is to leave its code.
    pub(crate) record: Option<&'left LeavingFrame>,
}

/// A value of a frame of optimized code as its place holds it.
#[derive(Clone, Copy)]
enum Held {
    /// A tagged word, or one that is no value: a register's the
    /// collector's pre-pass dropped.
    Word(u64),
    /// The `Float64` of this number among `Doubles`.
    Double(usize),
    /// The point's object of this number.
    Block(u16),
}

/// A value of a frame of optimized code as an interpreter's frame holds
/// it, but for a block no one has made yet.
#[derive(Clone, Copy)]
enum Found {
    Word(u64),
    Block(u16),
}

/// Where the double of a `Float64` lies, by which its value is known among
/// a point's places: one value has one, however many registers are bound
/// to it (`allocate::PointPlaces::registers`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum DoubleAt {
    Slot(u16),
    Register(u8),
}

/// The `Float64`s a point's places name, each with its bits.
#[derive(Default)]
struct Doubles {
    found: Vec<(DoubleAt, u64)>,
}

/// Reads the places of a frame of optimized code. The one function that
/// says where each kind of place is, a machine register in the area the
/// exit stub saved them in (`SavedRegisters`).
struct Places {
    register_base: StackPosition,
    /// Where the frame's raw area begins, past its registers.
    raw_area: StackPosition,
    doubles: Doubles,
}

impl Places {
    fn read(&mut self, mutator: &Mutator<'_>, place: DescribedPlace) -> Held {
        let word = |slot: FrameSlot| {
            let slot = self.register_base.register(u32::from(slot.0));
            mutator.heap.walked_word(slot)
        };
        let raw = |slot: u16| {
            let bits = mutator
                .heap
                .walked_word(self.raw_area.register(u32::from(slot)));
            (DoubleAt::Slot(slot), bits)
        };
        let float_register = |number: u8| {
            let bits = mutator.jit.block.get(SavedRegisters::word_of_float(number));
            (DoubleAt::Register(number), bits)
        };
        let (place, bits) = match place {
            DescribedPlace::Tagged(slot) => return Held::Word(word(slot)),
            DescribedPlace::Constant(bits) => return Held::Word(bits),
            DescribedPlace::Register(number) => {
                let bits = mutator.jit.block.get(SavedRegisters::word_of(number));
                return Held::Word(bits);
            }
            DescribedPlace::Virtual(number) => return Held::Block(number),
            DescribedPlace::Raw(slot) => raw(slot.0),
            DescribedPlace::FloatRegister(number) => float_register(number),
        };
        Held::Double(self.doubles.number_of(place, bits))
    }
}

impl Doubles {
    fn number_of(&mut self, place: DoubleAt, bits: u64) -> usize {
        if let Some(index) = self.found.iter().position(|(each, _)| *each == place) {
            return index;
        }
        self.found.push((place, bits));
        self.found.len() - 1
    }

    /// The word of each, boxed: an allocation, as `MakeClosure`'s, that runs
    /// no Newspeak code and collects nothing (`r[vm.machine.raw-area]`).
    fn boxed(self, mutator: &mut Mutator<'_>) -> Vec<u64> {
        self.found
            .into_iter()
            .map(|(_, bits)| {
                let float = mutator.new_float(f64::from_bits(bits));
                mutator.heap.machine_word_of(float)
            })
            .collect()
    }
}

/// A scope of a point as `rebuild` lays it out: what it runs, and what its
/// places held.
struct ScopeRead<'left> {
    number: u16,
    program_counter: u32,
    code: &'left Rc<CompiledCode>,
    /// What the copy keeps of it; `None` for the frame's own scope.
    inlined: Option<&'left InlinedScope>,
    /// Its register 0's number in the physical frame.
    offset: u16,
    receiver: Held,
    runs: Option<Held>,
    /// Each register it needs and each that only a block may still read,
    /// numbered in the physical frame, ascending.
    registers: Vec<(u16, Held)>,
    /// Whether the code says that a block names its registers by reference.
    retains: bool,
}

/// What a frame of optimized code holds: its scopes, the innermost first, the
/// values each block of the point no one has made yet is handed, and the doubles
/// among them.
struct FrameRead<'left> {
    scopes: Vec<ScopeRead<'left>>,
    copied: Vec<Vec<Held>>,
    doubles: Doubles,
}

/// Reads every place that `point` names of a frame of `installed`, whose register
/// 0 lies at `register_base`: no word of the frame is needed after it.
fn read_places<'left>(
    mutator: &Mutator<'_>,
    register_base: StackPosition,
    (installed, copy, point): (&'left Installed, &'left OptimizedMetadata, &Point),
) -> FrameRead<'left> {
    let mut places = Places {
        register_base,
        raw_area: register_base.register(installed.layout.raw_start),
        doubles: Doubles::default(),
    };
    let scopes: Vec<ScopeRead<'_>> = point
        .scopes
        .iter()
        .map(|scope| {
            let inlined = copy.inlined_scope(scope.scope);
            let offset = inlined.map_or(0, |inlined| inlined.offset);
            let mut registers: Vec<(u16, Held)> = (scope.registers.iter())
                .map(|(register, place)| (offset + *register, places.read(mutator, *place)))
                .collect();
            if !scope.shared.is_empty() {
                let words = scope.shared.iter().map(|register| {
                    let place = DescribedPlace::Tagged(FrameSlot(*register));
                    (*register, places.read(mutator, place))
                });
                registers.extend(words);
                registers.sort_unstable_by_key(|(register, _)| *register);
            }
            ScopeRead {
                number: scope.scope,
                program_counter: scope.program_counter,
                code: inlined.map_or(&installed.code, |inlined| &inlined.code),
                inlined,
                offset,
                receiver: places.read(mutator, scope.receiver),
                runs: scope.runs.map(|place| places.read(mutator, place)),
                registers,
                retains: scope.retains,
            }
        })
        .collect();
    let copied: Vec<Vec<Held>> = point
        .objects
        .iter()
        .map(|object| {
            let VirtualObject::Block { copied, .. } = object;
            copied
                .iter()
                .map(|(_, place)| places.read(mutator, *place))
                .collect()
        })
        .collect();
    FrameRead {
        scopes,
        copied,
        doubles: places.doubles,
    }
}

/// Sets the frame whose register 0 lies at `register_base` apart, one that
/// stands and was read, and of which `kept` is kept
/// (`docs/design/execution.md`, "A stop leaves the frames standing"): every
/// scope of it gets a frame object, with its registers in an `Array` that one
/// leads to, each block the code never made is made once for all that hold it,
/// and each double is boxed once. Allocates, runs no Newspeak code and collects
/// nothing, and writes no word of the frame.
///
/// The outermost scope comes first, since a block a scope runs or runs on is
/// made over one further out.
pub(super) fn set_apart(
    mutator: &mut Mutator<'_>,
    register_base: StackPosition,
    described: &Described,
    kept: &RefCell<KeptOfScopes>,
) {
    let Some((copy, point)) = &described.optimized else {
        unreachable!("internal: the registers of baseline code lie where the interpreter's do");
    };
    let installed = &described.installed;
    let frame = register_base.header(installed.code.argument_count);
    let FrameRead {
        scopes,
        copied,
        doubles,
    } = read_places(mutator, register_base, (installed, copy, point));
    let boxes = doubles.boxed(mutator);
    let mut making = Making {
        point,
        copied,
        boxes,
        made: vec![None; point.objects.len()],
        objects: Vec::with_capacity(scopes.len()),
        retain: BTreeSet::new(),
    };
    for scope in scopes.iter().rev() {
        let running = RunningScope::inlined(frame, scope.number);
        let receiver = making.value(mutator, described, scope.receiver);
        let closure = scope.runs.map(|runs| {
            let closure = making.value(mutator, described, runs).as_object();
            closure.expect("internal: a scope that runs a block runs a closure")
        });
        let read = mutator.heap.read_scope(running);
        if read.retains() {
            making.retain.insert(scope.number);
        }
        let object = match read.object() {
            Some(object) => object,
            None => (mutator.heap).reify_read_scope(running, receiver, closure),
        };
        making.objects.push((scope.number, object));
    }
    let written = std::mem::take(&mut kept.borrow_mut().written);
    for (scope, (_, object)) in scopes.iter().rev().zip(making.objects.clone()) {
        let mut registers: Vec<(u16, u64)> = Vec::with_capacity(scope.registers.len());
        for (register, held) in &scope.registers {
            let of_scope = register - scope.offset;
            let word = match KeptOfScopes::found_for(&written, *register) {
                Some(word) => word,
                // One only a block may still read may be dropped.
                None if let Held::Word(word) = held => *word,
                None => {
                    let value = making.value(mutator, described, *held);
                    mutator.heap.machine_word_of(value)
                }
            };
            registers.push((of_scope, word));
        }
        // An argument the code needs no more is in the interpreter's frame too.
        let read = mutator
            .heap
            .read_scope(RunningScope::inlined(frame, scope.number));
        for argument in 0..scope.code.argument_count {
            if let Err(place) = registers.binary_search_by_key(&argument, |(each, _)| *each)
                && let Some(word) = read.argument_left(argument)
            {
                registers.insert(place, (argument, word));
            }
        }
        (mutator.heap).keep_scope_apart(object, scope.code, &registers);
    }
    // Every block is made by now. The frame leaves the code at its callee's
    // return, so that what it needs is what the interpreter's frames do.
    let delivers = matches!(point.result, ResultKind::Tagged(_));
    for (index, scope) in scopes.iter().enumerate() {
        if making.retain.contains(&scope.number) {
            let object = (making.objects.iter()).find(|(number, _)| *number == scope.number);
            let (_, object) = object.expect("internal: each scope has its object by now");
            let asked = if index > 0 || delivers {
                Asked::InSend { retaining: true }
            } else {
                Asked::Before { retaining: true }
            };
            (mutator.heap).leave_scope_apart_to_blocks(
                *object,
                scope.code,
                (scope.program_counter, asked),
            );
        }
    }
    let mut kept = kept.borrow_mut();
    kept.objects = (making.objects.iter())
        .map(|(scope, object)| (*scope, mutator.heap.frame_word(*object)))
        .collect();
    kept.classes.clear();
    kept.retain.append(&mut making.retain);
    kept.is_apart = true;
    mutator.jit.statistics.frames_set_apart += 1;
}

/// The objects made of a frame that is set apart (`set_apart`), while it is.
struct Making<'gc, 'point> {
    point: &'point Point,
    copied: Vec<Vec<Held>>,
    /// The doubles, each boxed, as words.
    boxes: Vec<u64>,
    /// The closure made of each block of the point's, once it is.
    made: Vec<Option<ObjectReference<'gc>>>,
    /// The frame object of each scope that has one by now.
    objects: Vec<(u16, FrameReference<'gc>)>,
    /// The scopes of which a block was made that names their registers.
    retain: BTreeSet<u16>,
}

impl<'gc> Making<'gc, '_> {
    /// The value `held` is, a block it stands for made if it was not.
    fn value(
        &mut self,
        mutator: &mut Mutator<'gc>,
        described: &Described,
        held: Held,
    ) -> Value<'gc> {
        match held {
            // A word the collector's pre-pass dropped is no value.
            Held::Word(bits) => mutator.heap.machine_value(bits),
            Held::Double(number) => mutator.heap.machine_value(self.boxes[number]),
            Held::Block(number) => Value::object(self.block(mutator, described, number)),
        }
    }

    /// The closure of the point's block `number`, made on the first call. The
    /// blocks it is handed are made first, as deep as the program's text nests
    /// them in what one copy inlined.
    fn block(
        &mut self,
        mutator: &mut Mutator<'gc>,
        described: &Described,
        number: u16,
    ) -> ObjectReference<'gc> {
        let index = usize::from(number);
        if let Some(made) = self.made[index] {
            return made;
        }
        let VirtualObject::Block { code_id, home, .. } = &self.point.objects[index];
        let copied = std::mem::take(&mut self.copied[index]);
        let copied = (copied.into_iter())
            .map(|held| self.value(mutator, described, held))
            .collect();
        let Some(code) = mutator.heap.code(*code_id) else {
            unreachable!("internal: a copy keeps the bodies of its blocks named");
        };
        let Some((_, captured_frame)) = self.objects.iter().find(|(scope, _)| scope == home) else {
            unreachable!("internal: a block's home lies further out than whoever runs it");
        };
        let captured_frame = *captured_frame;
        let made_in = described.scope(*home);
        if made_in.code().retains_for(&code) {
            self.retain.insert(*home);
        }
        let closure = mutator.new_closure(NewClosure {
            code,
            captured_frame,
            copied,
            feedback_base: made_in.feedback_base(),
        });
        self.made[index] = Some(closure);
        mutator.jit.statistics.materialized_blocks += 1;
        closure
    }
}

/// Replaces the frame `left`, which left its optimized code at `point`, by
/// the frames the interpreter would have there, from the description alone
/// (`docs/design/execution.md`, "The exit that writes the scopes"), and
/// answers where the innermost goes on: at the point's instruction, or,
/// for `result`, the value of the call the point waits for, past it.
///
/// Every place is read before any word is written, since a value's place
/// may be a word another's goes to. Then the headers are written,
/// outermost first, each a callee of the one before, so that an inlined
/// scope's current class is found from words written already; then every
/// register, one no place names as the word the collector's pre-pass drops
/// a register by (`r[vm.activation.dead-registers-nilled]`), since the code
/// stored nothing there; then the blocks no one has made; and the result
/// last. Nothing on the way collects or runs Newspeak code: what eden does
/// not hold is allocated old, born remembered
/// (`r[vm.heap.old-allocations-born-remembered]`).
///
/// The words written may lie past the frame's own end, up to
/// `FrameLayout::rebuilt`: every way into the code made sure of that room, and
/// nothing lies above the frame by now that anything reads.
pub(crate) fn rebuild<'gc>(
    mutator: &mut Mutator<'gc>,
    left: &LeftFrame<'_>,
    point: &Point,
    result: Option<Value<'gc>>,
) -> Resumption {
    let argument_count = left.installed.code.argument_count;
    let register_base = left.frame.register_base(argument_count);
    let mut kept = Kept::said_by(left.record);
    let code = (left.installed, left.copy, point);
    let FrameRead {
        scopes,
        copied,
        doubles,
    } = if kept.0.is_apart {
        kept.take_apart(mutator, code)
    } else {
        read_places(mutator, register_base, code)
    };

    debug_assert!(
        scopes.iter().all(|scope| {
            let end = u32::from(scope.offset) + u32::from(super::sends::window_end(scope.code));
            end <= left.installed.layout.room()
        }),
        "internal: the interpreter's frames reach past the room the code asked for"
    );
    // Every place is read: from here on words are written.
    let boxes = doubles.boxed(mutator);
    let found = |held: Held| match held {
        Held::Word(bits) => Found::Word(bits),
        Held::Double(number) => Found::Word(boxes[number]),
        Held::Block(number) => Found::Block(number),
    };
    let innermost = write_headers(mutator, left, &scopes, &kept.0, found);
    // Before a block is made, whose home's object may be one of them.
    for scope in &scopes {
        let registers = register_base.register(u32::from(scope.offset));
        kept.give_object_back(mutator, scope.number, registers, scope.code);
        let header = registers.header(scope.code.argument_count);
        let activation = mutator.heap.machine_activation_at(header);
        kept.scope_goes_on_as_kept(mutator, scope.number, activation);
    }
    let mut unmade = Unmade::of_point(point);
    let word_of = |held: Held, unmade: &mut Unmade, slot: StackPosition| match found(held) {
        Found::Word(bits) => bits,
        Found::Block(number) => {
            unmade.held_at(number, slot);
            Immediate::NIL.bits()
        }
    };
    let innermost_scope = &scopes[0];
    let waits = matches!(point.result, ResultKind::Tagged(_)) && result.is_none();
    let mut written: Vec<u16> = Vec::new();
    for scope in &scopes {
        let receiver = scope.offset + Heap::receiver_register(scope.code.argument_count);
        let receiver = register_base.register(u32::from(receiver));
        // Its header's word is written; a block goes there once made.
        word_of(scope.receiver, &mut unmade, receiver);
        for (register, held) in &scope.registers {
            let slot = register_base.register(u32::from(*register));
            let bits = word_of(*held, &mut unmade, slot);
            mutator.heap.set_walked_word(slot, bits);
            written.push(*register);
        }
        if let Some(Found::Block(number)) = scope.runs.map(found) {
            let frame = register_base
                .register(u32::from(scope.offset))
                .header(scope.code.argument_count);
            unmade.run_by(number, frame);
        }
    }
    written.extend(kept.write_registers(mutator, register_base));
    written.sort_unstable();
    drop_unwritten_registers(mutator, register_base, &scopes, &written);

    let home_frame = |home: u16| {
        let Some(scope) = scopes.iter().find(|scope| scope.number == home) else {
            unreachable!("internal: a block's home is a scope of its point");
        };
        register_base
            .register(u32::from(scope.offset))
            .header(scope.code.argument_count)
    };
    let blocks = unmade.needed(
        &mutator.heap,
        &copied
            .iter()
            .map(|copied| copied.iter().map(|held| found(*held)).collect())
            .collect::<Vec<_>>(),
        home_frame,
    );
    make_blocks(mutator, &blocks, waits);
    if point.result == ResultKind::Entered {
        mutator.heap.fill_registers_as_pushed(innermost);
    }
    let mut program_counter = innermost_scope.program_counter;
    if let (Some(result), ResultKind::Tagged(register)) = (result, point.result) {
        let slot = register_base.register(u32::from(innermost_scope.offset + register));
        let bits = mutator.heap.machine_word_of(result);
        mutator.heap.set_walked_word(slot, bits);
        program_counter += 1;
    }
    Resumption::Interpreted {
        activation: innermost,
        program_counter,
    }
}

/// What the record of a frame that is to leave its code says of it that the
/// code does not (`LeavingFrame`).
#[derive(Default)]
struct Kept(KeptOfScopes);

impl Kept {
    fn said_by(record: Option<&LeavingFrame>) -> Kept {
        let kept = record.and_then(|record| record.kept.as_ref());
        Kept(kept.map_or_else(KeptOfScopes::default, |kept| kept.take()))
    }

    /// What a frame that was set apart holds, by its scopes' objects: from here
    /// on their registers lie on the stack again, where the caller writes them.
    fn take_apart<'left>(
        &mut self,
        mutator: &mut Mutator<'_>,
        (installed, copy, point): (&'left Installed, &'left OptimizedMetadata, &Point),
    ) -> FrameRead<'left> {
        let kept = &mut self.0;
        let mut classes = Vec::with_capacity(point.scopes.len());
        let scopes = (point.scopes.iter())
            .map(|scope| {
                let Some(object) = KeptOfScopes::found_for(&kept.objects, scope.scope) else {
                    unreachable!("internal: each scope of a frame set apart has an object");
                };
                let taken = mutator.heap.take_scope_apart(object);
                classes.extend(taken.class.map(|class| (scope.scope, class)));
                let inlined = copy.inlined_scope(scope.scope);
                let offset = inlined.map_or(0, |inlined| inlined.offset);
                ScopeRead {
                    number: scope.scope,
                    program_counter: scope.program_counter,
                    code: inlined.map_or(&installed.code, |inlined| &inlined.code),
                    inlined,
                    offset,
                    receiver: Held::Word(taken.receiver),
                    runs: taken.closure.map(Held::Word),
                    registers: (taken.registers.into_iter())
                        .map(|(register, word)| (offset + register, Held::Word(word)))
                        .collect(),
                    retains: false,
                }
            })
            .collect();
        kept.classes = classes;
        FrameRead {
            scopes,
            copied: vec![Vec::new(); point.objects.len()],
            doubles: Doubles::default(),
        }
    }

    /// Has the frame of baseline code just written, the stack's topmost, keep its
    /// registers past its return where a debugger's block reaches it, and go on
    /// interpreted where it may have been written.
    fn go_on_as_kept(&self, mutator: &mut Mutator<'_>) {
        let written = super::innermost_of_the_interpreter(mutator);
        self.scope_goes_on_as_kept(mutator, RunningScope::OWN, written);
    }

    /// `go_on_as_kept` of the scope `scope`, whose frame `activation` is by now.
    fn scope_goes_on_as_kept(
        &self,
        mutator: &mut Mutator<'_>,
        scope: u16,
        activation: ActivationReference,
    ) {
        if self.0.retain.contains(&scope) {
            mutator.heap.retain_registers(activation);
        }
        if self.0.interpreted.contains(&scope) {
            mutator.heap.clear_compiled(activation);
        }
    }

    /// Names the object of the scope `scope`, if it has one, in its header,
    /// which was written as one of a frame that has none: it runs `code`, and
    /// its register 0 lies at `registers`.
    fn give_object_back(
        &self,
        mutator: &mut Mutator<'_>,
        scope: u16,
        registers: StackPosition,
        code: &CompiledCode,
    ) {
        if let Some(object) = KeptOfScopes::found_for(&self.0.objects, scope) {
            let header = registers.header(code.argument_count);
            (mutator.heap).give_object_back(header, registers, object);
        }
    }

    /// Writes the registers a reader wrote while the frame stood over what
    /// the code's description said of them, and answers which.
    fn write_registers(
        self,
        mutator: &mut Mutator<'_>,
        registers: StackPosition,
    ) -> impl Iterator<Item = u16> {
        for (register, bits) in &self.0.written {
            let slot = registers.register(u32::from(*register));
            mutator.heap.set_walked_word(slot, *bits);
        }
        self.0.written.into_iter().map(|(register, _)| register)
    }
}

/// What the code says of a frame at an address: the one a call the frame waits
/// for returns to, or one the frame left the code at by an exit of its own.
pub(crate) struct Described {
    /// The call that returns there, by which the walk steps to the frame; `None`
    /// at an exit.
    call: Option<ReturnCall>,
    /// That address.
    address: usize,
    pub(crate) installed: Installed,
    /// The copy's metadata and what it says of the address, of optimized code;
    /// `None` for baseline code, whose frame is the interpreter's but for its
    /// header.
    pub(super) optimized: Option<(Rc<OptimizedMetadata>, Point)>,
    /// What the copy says of a frame whose call was refused there, whose send
    /// runs again: read by the first exit that asks.
    refused: OnceCell<Point>,
}

impl Described {
    /// Of the frames the code says something of at `address`: those that wait
    /// for `call` to return there, or for none one that left the code there.
    pub(super) fn of_frames_at(
        mutator: &Mutator<'_>,
        address: u64,
        call: Option<ReturnCall>,
    ) -> Described {
        #[cfg(test)]
        (mutator.jit.descriptions_read).set(mutator.jit.descriptions_read.get() + 1);
        #[cfg(debug_assertions)]
        assert!(
            call.is_some() || !mutator.jit.a_call_returns_to(address),
            "internal: a step to a frame that waits there asks for its call"
        );
        let address = return_address_of(address);
        let installed = match &call {
            Some(call) => mutator.jit.returned_into(call),
            None => mutator.jit.body_at_code_address(address),
        };
        let Some(installed) = installed else {
            unreachable!("internal: a compiled frame stands or left in an installed body");
        };
        let optimized = installed
            .optimized
            .then(|| description_at(mutator, &installed, address, false));
        Described {
            call,
            address,
            installed,
            optimized,
            refused: OnceCell::new(),
        }
    }

    /// The call a frame described as one that waits for it does.
    pub(super) fn call(&self) -> &ReturnCall {
        let Some(call) = &self.call else {
            unreachable!("internal: a frame that stands waits for a call");
        };
        call
    }

    /// The copy a frame of optimized code runs, and what the frame is there:
    /// where the value of the call it made is awaited, or for a `refused` call
    /// where the send runs again.
    fn left_as(&self, mutator: &Mutator<'_>, refused: bool) -> (&Rc<OptimizedMetadata>, &Point) {
        let Some((copy, point)) = &self.optimized else {
            unreachable!("internal: only a frame of optimized code is rebuilt from what it says");
        };
        if !refused {
            return (copy, point);
        }
        let decode = || description_at(mutator, &self.installed, self.address, true).1;
        (copy, self.refused.get_or_init(decode))
    }

    /// Whether the frame runs optimized code.
    pub(crate) fn is_optimized(&self) -> bool {
        self.optimized.is_some()
    }

    /// How many activations the frame stands for.
    pub(super) fn activations(&self) -> i64 {
        1 + (self.optimized.as_ref()).map_or(0, |(_, point)| inlined_depth(point))
    }

    /// The scopes of a frame of optimized code, the innermost first and its own
    /// body's last.
    pub(crate) fn scopes(&self) -> impl Iterator<Item = ScopeAt<'_>> {
        self.optimized.iter().flat_map(|(copy, point)| {
            point.scopes.iter().map(|said| ScopeAt {
                installed: &self.installed,
                inlined: copy.inlined_scope(said.scope),
                said,
            })
        })
    }

    /// The one of them that the copy numbers `number`.
    pub(crate) fn scope(&self, number: u16) -> ScopeAt<'_> {
        let Some(scope) = self.scopes().find(|scope| scope.number() == number) else {
            unreachable!("internal: whoever names a scope of a frame had it from its description");
        };
        scope
    }

    /// The number of the scope whose `MakeClosure` makes the point's block
    /// `number`.
    pub(crate) fn maker_of(&self, number: u16) -> u16 {
        let objects = (self.optimized.as_ref()).map_or(&[][..], |(_, point)| &point.objects);
        let VirtualObject::Block { home, .. } = &objects[usize::from(number)];
        *home
    }

    /// The current classes of the scopes of a frame of optimized code whose
    /// register 0 lies at `registers`, by their numbers, the outermost first:
    /// each as `kept` has it, or else its own body's as `own_class` finds it and
    /// an inlined scope's as the code does.
    pub(crate) fn classes<'gc>(
        &self,
        heap: &Heap<'gc>,
        registers: StackPosition,
        kept: &[(u16, u64)],
    ) -> Vec<(u16, ClassReference<'gc>)> {
        let scopes: Vec<ScopeAt<'_>> = self.scopes().collect();
        let mut classes: Vec<(u16, ClassReference<'_>)> = Vec::with_capacity(scopes.len());
        for scope in scopes.iter().rev() {
            let class = self.class_at(heap, registers, kept, *scope, |source| {
                among(&classes, source)
            });
            classes.extend(class.map(|class| (scope.number(), class)));
        }
        classes
    }

    /// The one of `classes` that is of the scope numbered `number`, no other
    /// found but those it follows from.
    pub(crate) fn class_of<'gc>(
        &self,
        heap: &Heap<'gc>,
        registers: StackPosition,
        kept: &[(u16, u64)],
        number: u16,
    ) -> Option<ClassReference<'gc>> {
        self.class_at(heap, registers, kept, self.scope(number), |source| {
            self.class_of(heap, registers, kept, source)
        })
    }

    /// The current class of `scope`, `source` finding that of a scope further
    /// out.
    fn class_at<'gc>(
        &self,
        heap: &Heap<'gc>,
        registers: StackPosition,
        kept: &[(u16, u64)],
        scope: ScopeAt<'_>,
        source: impl FnOnce(u16) -> Option<ClassReference<'gc>>,
    ) -> Option<ClassReference<'gc>> {
        if let Some(class) = kept_class(heap, scope.number(), kept) {
            return Some(class);
        }
        let Some(inlined) = scope.inlined else {
            let frame = registers.header(self.installed.code.argument_count);
            return own_class(heap, self.installed.layout, frame);
        };
        let receiver = classed_receiver(heap, registers, scope.said.receiver);
        Some(scope_class(heap, receiver, inlined.class, source))
    }

    /// Has each body the scopes run named by an id (`code_id`).
    pub(super) fn name_codes(&self, heap: &mut Heap<'_>) {
        code_id(heap, &self.installed.code, self.installed.method.as_ref());
        for scope in self.scopes() {
            code_id(heap, scope.code(), scope.method());
        }
    }
}

/// A scope of a frame of optimized code that waits, as the code describes it.
#[derive(Clone, Copy)]
pub(crate) struct ScopeAt<'described> {
    installed: &'described Installed,
    /// What the copy keeps of it; `None` for the frame's own body.
    inlined: Option<&'described InlinedScope>,
    pub(crate) said: &'described ScopeDescription,
}

impl<'described> ScopeAt<'described> {
    /// Its number in the copy.
    pub(crate) fn number(self) -> u16 {
        self.said.scope
    }

    /// Its register 0's number in the frame.
    pub(crate) fn offset(self) -> u16 {
        self.inlined.map_or(0, |inlined| inlined.offset)
    }

    pub(crate) fn code(self) -> &'described Rc<CompiledCode> {
        (self.inlined).map_or(&self.installed.code, |inlined| &inlined.code)
    }

    /// The method whose body it runs, if it runs one's.
    pub(crate) fn method(self) -> Option<&'described Rc<MixinMethod>> {
        let own = &self.installed.method;
        (self.inlined.map_or(own, |inlined| &inlined.method)).as_ref()
    }

    pub(crate) fn feedback_base(self) -> FeedbackBase {
        (self.inlined).map_or(self.installed.feedback_base, |inlined| {
            inlined.feedback_base.get()
        })
    }

    /// Whether the frame's code inlined it and it addresses its own slots.
    pub(super) fn is_inlined_with_own_slots(self) -> bool {
        self.inlined.is_some() && self.code().addresses_own_slots
    }
}

/// Completes the header of `walked`, a frame of baseline code that stands and
/// waits for its callee, as the interpreter's would be: its frame is the
/// interpreter's otherwise, and is read as one from here on. `pushed` is its
/// activation where the run loop pushed it, whose header is written but for
/// where it stopped, and `object` what is kept of the object it was given while
/// it stood. The code goes on past its return as if nothing had been written.
pub(super) fn complete_header(
    mutator: &mut Mutator<'_>,
    walked: &WalkedFrame,
    installed: &Installed,
    pushed: Option<ActivationReference>,
    object: Option<u64>,
) {
    let program_counter = walked.call.program_counter;
    let heap = &mut mutator.heap;
    let frame = walked.registers.header(installed.code.argument_count);
    match pushed {
        Some(activation) => {
            heap.mark_stopped_in_machine_code(activation, program_counter);
        }
        None => {
            let header = machine_frame(heap, frame, installed, program_counter, None);
            heap.write_machine_frame(&header);
        }
    }
    if let Some(object) = object {
        heap.give_object_back(frame, walked.registers, object);
    }
}

/// Writes the header of each of `scopes`, outermost first, above that of the
/// frame `left` itself, each at the program counter it stopped at and with its
/// receiver and the closure it runs as `found` says, an inlined one's current
/// class found, which optimized code computes only before a frame node of the
/// scope, but for those `kept` has, as it may the guard; and makes each the
/// stack's.
/// Answers the innermost.
fn write_headers(
    mutator: &mut Mutator<'_>,
    left: &LeftFrame<'_>,
    scopes: &[ScopeRead<'_>],
    kept: &KeptOfScopes,
    found: impl Fn(Held) -> Found,
) -> ActivationReference {
    // A block's word holds `nil` until it is made.
    let word_of = |held: Held| match found(held) {
        Found::Word(bits) => bits,
        Found::Block(_) => Immediate::NIL.bits(),
    };
    let register_base = left.frame.register_base(left.installed.code.argument_count);
    let mut classes: Vec<(u16, ClassReference<'_>)> = Vec::with_capacity(scopes.len());
    let mut caller = left.frame;
    for scope in scopes.iter().rev() {
        let argument_count = scope.code.argument_count;
        let base = register_base.register(u32::from(scope.offset));
        let frame = base.header(argument_count);
        let receiver = base.register(u32::from(Heap::receiver_register(argument_count)));
        let operand = base.register(u32::from(Heap::operand_register(argument_count)));
        mutator
            .heap
            .set_walked_word(receiver, word_of(scope.receiver));
        let Some(inlined) = scope.inlined else {
            // Before the header is written, where the frame may hold neither
            // this word nor the next.
            let layout = left.installed.layout;
            let class = kept_class(&mutator.heap, RunningScope::OWN, &kept.classes);
            mutator.heap.give_header_back(frame);
            if let Some(runs) = scope.runs {
                mutator.heap.set_walked_word(operand, word_of(runs));
            }
            if let Some(class) = class.or_else(|| own_class(&mutator.heap, layout, frame)) {
                mutator.heap.set_walked_current_class(frame, class);
                classes.push((scope.number, class));
            }
            match left.header {
                FrameHeader::Written => {}
                FrameHeader::Waiting => stop_the_entry(mutator, scope.program_counter),
                FrameHeader::Unwritten { caller } => {
                    let header = machine_frame(
                        &mut mutator.heap,
                        frame,
                        left.installed,
                        scope.program_counter,
                        Some(caller),
                    );
                    write_and_adopt(mutator, &header);
                }
            }
            if scope.retains {
                let activation = mutator.heap.machine_activation_at(frame);
                mutator.heap.retain_registers(activation);
            }
            continue;
        };
        // The class first: the header's guard and entered level, which the
        // frame's write records for a scope addressing its own slots, are
        // the current class's.
        let classed = match found(scope.receiver) {
            Found::Word(bits) => ClassedReceiver::Word(bits),
            Found::Block(_) => ClassedReceiver::Instance(BuiltinClass::Closure),
        };
        let class = kept_class(&mutator.heap, scope.number, &kept.classes).unwrap_or_else(|| {
            scope_class(&mutator.heap, classed, inlined.class, |source| {
                among(&classes, source)
            })
        });
        classes.push((scope.number, class));
        mutator.heap.set_walked_current_class(frame, class);
        let header = scope_frame(
            &mut mutator.heap,
            frame,
            inlined,
            scope.program_counter,
            caller,
        );
        let activation = write_and_adopt(mutator, &header);
        if mutator.stepping.is_some() {
            let stood = RunningScope::inlined(left.frame, scope.number);
            stepping::rename(mutator, Holder::Running(stood), Holder::running(activation));
        }
        // One made while the frame was set apart; any other is made once every
        // frame is the stack's.
        if let Some(Found::Word(closure)) = scope.runs.map(&found) {
            mutator.heap.set_walked_word(operand, closure);
        }
        if scope.retains {
            mutator.heap.retain_registers(activation);
        }
        let guard = kept.guards.get(&scope.number);
        if let Some((guard, level)) = guard {
            mutator
                .heap
                .record_guard_and_level(activation, *guard, *level);
        }
        // The frame's write recorded the entered level of the class it
        // found in the header: the class written above, never one a
        // callee that ran on these slots left. No program compiled from
        // source inlines a scope addressing its own slots, so only this
        // says the order holds for an image's.
        #[cfg(debug_assertions)]
        if scope.code.addresses_own_slots && guard.is_none() {
            debug_assert_eq!(
                mutator.heap.walked_entered_level(frame),
                mutator
                    .heap
                    .class_application_index(class)
                    .unwrap_or(crate::heap::ApplicationIndex::UNREGISTERED),
                "internal: an inlined scope's entered level is its current class's"
            );
        }
        caller = frame;
    }
    mutator.heap.machine_activation_at(caller)
}

/// Writes the header `frame` describes and makes the frame the stack's,
/// the innermost.
fn write_and_adopt(mutator: &mut Mutator<'_>, frame: &MachineFrame) -> ActivationReference {
    let activation = mutator.heap.write_machine_frame(frame);
    let top = mutator.heap.activation_stack_top();
    mutator
        .heap
        .adopt_machine_frames(frame.header, top.furthest(frame.window_end()), 1);
    mutator.jit.statistics.materialized_frames += 1;
    if frame.inlined {
        mutator.jit.statistics.inlined_frames_materialized += 1;
    }
    activation
}

/// The frame the run loop entered machine code at stopped at
/// `program_counter`, another activation above it.
fn stop_the_entry(mutator: &mut Mutator<'_>, program_counter: u32) {
    let entry = super::innermost_of_the_interpreter(mutator);
    mutator
        .heap
        .mark_stopped_in_machine_code(entry, program_counter);
}

/// Drops every register of `scopes`, the innermost first, in the frame
/// whose register 0 is at `register_base`, that is not among `written`, all
/// numbered in that frame: the code stored nothing there, so that the word
/// is whatever lay in it -- of a frame that ran on those slots before, or a
/// value the collector no longer kept current -- and becomes the word the
/// collector's pre-pass drops a register by, which every reader of the
/// frame knows (`Heap::activation_held`).
///
/// A register two scopes share is dropped where neither needs it: an
/// inlined scope's arguments lie on its sender's slots. The body's own
/// arguments are its sender's slots likewise and stay as they are: the
/// sender stored them, and whether it still needs one this point does not
/// say. So do the words of an outer scope past where the next begins.
fn drop_unwritten_registers(
    mutator: &mut Mutator<'_>,
    register_base: StackPosition,
    scopes: &[ScopeRead<'_>],
    written: &[u16],
) {
    let mut above: Option<u32> = None;
    for scope in scopes {
        let offset = u32::from(scope.offset);
        let header = offset + u32::from(scope.code.argument_count);
        let first_above = header + u32::from(HEADER_REGISTERS);
        let count = u32::try_from(scope.code.registers_above_header())
            .expect("internal: a body's registers are numbered in 16 bits");
        for register in (offset..header).chain(first_above..first_above + count) {
            if u16::try_from(register).is_ok_and(|each| written.binary_search(&each).is_ok()) {
                continue;
            }
            let slot = register_base.register(register);
            let another_s = above.is_some_and(|above| register >= above)
                || (scope.inlined.is_none() && register < header);
            if !another_s {
                mutator.heap.set_walked_word(slot, Word::DEAD_REGISTER_BITS);
            }
        }
        above = Some(offset);
    }
}

/// A block optimized code eliminated that an exit found live, with
/// everything it is made from (`make_blocks`).
struct UnmadeBlock {
    code: Rc<CompiledCode>,
    /// The frame of its home's activation.
    home: PhysicalFrame,
    /// Each value it is handed.
    copied: Vec<Copied>,
    /// The words that hold it, which are `nil` until it is made.
    holders: Vec<StackPosition>,
    /// The frames whose activations run it.
    runs: Vec<PhysicalFrame>,
}

/// A value an `UnmadeBlock` is handed.
#[derive(Clone, Copy)]
enum Copied {
    /// This word: nothing collects before the block is made.
    Word(u64),
    /// The block of this number in the same list.
    Block(usize),
}

/// The blocks a point's places name, while its frames are written.
struct Unmade {
    blocks: Vec<UnmadeAt>,
}

/// One of them: its body, its home's scope and where it is held and run.
struct UnmadeAt {
    code_id: CodeId,
    home: u16,
    holders: Vec<StackPosition>,
    runs: Vec<PhysicalFrame>,
}

impl Unmade {
    fn of_point(point: &Point) -> Unmade {
        let blocks = point
            .objects
            .iter()
            .map(|object| {
                let VirtualObject::Block { code_id, home, .. } = object;
                UnmadeAt {
                    code_id: *code_id,
                    home: *home,
                    holders: Vec::new(),
                    runs: Vec::new(),
                }
            })
            .collect();
        Unmade { blocks }
    }

    fn held_at(&mut self, number: u16, slot: StackPosition) {
        self.blocks[usize::from(number)].holders.push(slot);
    }

    fn run_by(&mut self, number: u16, frame: PhysicalFrame) {
        self.blocks[usize::from(number)].runs.push(frame);
    }

    /// Those a frame holds or runs and those they are handed, `copied`
    /// each one's values and `home_frame` a scope's frame, its body found by
    /// the id the copy keeps in `heap`. A block only a
    /// register its frame does not keep would hold is not among them: no
    /// one could ever reach it.
    fn needed(
        self,
        heap: &Heap<'_>,
        copied: &[Vec<Found>],
        home_frame: impl Fn(u16) -> PhysicalFrame,
    ) -> Vec<UnmadeBlock> {
        let mut needed: Vec<usize> = (0..self.blocks.len())
            .filter(|number| {
                let block = &self.blocks[*number];
                !(block.holders.is_empty() && block.runs.is_empty())
            })
            .collect();
        let mut next = 0;
        while let Some(number) = needed.get(next).copied() {
            next += 1;
            for value in &copied[number] {
                if let Found::Block(other) = value
                    && !needed.contains(&usize::from(*other))
                {
                    needed.push(usize::from(*other));
                }
            }
        }
        let index_of = |number: u16| {
            let index = needed.iter().position(|each| *each == usize::from(number));
            index.expect("internal: a block's copied blocks are needed with it")
        };
        needed
            .iter()
            .map(|number| {
                let block = &self.blocks[*number];
                let Some(code) = heap.code(block.code_id) else {
                    unreachable!("internal: a copy keeps the bodies of its blocks named");
                };
                UnmadeBlock {
                    code,
                    home: home_frame(block.home),
                    copied: copied[*number]
                        .iter()
                        .map(|value| match value {
                            Found::Word(bits) => Copied::Word(*bits),
                            Found::Block(other) => Copied::Block(index_of(*other)),
                        })
                        .collect(),
                    holders: block.holders.clone(),
                    runs: block.runs.clone(),
                }
            })
            .collect()
    }
}

/// Makes `blocks` (`docs/design/execution.md`, "Closures, frames and
/// non-local return in inlined scopes"), once every frame they name is the
/// stack's: for each one closure, over its home's activation -- reified,
/// and so married to the activation in place, which goes on in its body's
/// twin -- with the values it is handed; then that one closure written into
/// every register that holds the block, in every scope, and made the
/// activation's closure where a scope runs the block, so that every place
/// that holds the block holds one object, as the interpreter's would. A
/// block is made after any block its home's activation runs, whose closure
/// that activation's frame names, and any it is handed. Allocates, as
/// `MakeClosure` does, and runs no Newspeak code. `below` says whether
/// their frame waits for a callee, which only a test asks.
fn make_blocks(mutator: &mut Mutator<'_>, blocks: &[UnmadeBlock], below: bool) {
    let mut made: Vec<Option<crate::heap::ObjectReference<'_>>> = vec![None; blocks.len()];
    for _ in blocks {
        let next = (0..blocks.len()).find(|index| {
            let home_waits = blocks.iter().zip(&made).any(|(other, closure)| {
                closure.is_none() && other.runs.contains(&blocks[*index].home)
            });
            let value_waits = blocks[*index]
                .copied
                .iter()
                .any(|value| matches!(value, Copied::Block(other) if made[*other].is_none()));
            made[*index].is_none() && !home_waits && !value_waits
        });
        let Some(index) = next else {
            unreachable!("internal: an eliminated block's home and values are made first");
        };
        let block = &blocks[index];
        let home = mutator.heap.machine_activation_at(block.home);
        let copied = block
            .copied
            .iter()
            .map(|value| match value {
                Copied::Word(bits) => mutator.heap.machine_value(*bits),
                Copied::Block(other) => {
                    Value::object(made[*other].expect("internal: found made above"))
                }
            })
            .collect();
        let code = Rc::clone(&block.code);
        // Marked before reifying, as the interpreter's `MakeClosure` does.
        if code.outer_reach > 0 {
            mutator.heap.retain_registers_for(home, &code);
        }
        let captured_frame = mutator.heap.reify(home);
        let feedback_base = mutator.heap.activation_feedback_base(home);
        let closure = mutator.new_closure(NewClosure {
            code,
            captured_frame,
            copied,
            feedback_base,
        });
        made[index] = Some(closure);
        let bits = mutator.heap.machine_word_of(Value::object(closure));
        for slot in &block.holders {
            mutator.heap.set_walked_word(*slot, bits);
        }
        for frame in &block.runs {
            let activation = mutator.heap.machine_activation_at(*frame);
            mutator
                .heap
                .set_closure_of_inlined_scope(activation, closure);
        }
        mutator.jit.statistics.materialized_blocks += 1;
        #[cfg(test)]
        super::inlining_tests::record_block(
            mutator,
            (&block.holders, &block.runs),
            closure,
            home,
            below,
        );
    }
    #[cfg(not(test))]
    let _ = below;
}

impl Walk {
    /// Seeds the walk for a call from an interpreter's send (`jit::called`):
    /// the sender's frame `sender`, and where its callee's register 0
    /// lies, on the send's slots. So the callee is the
    /// walk's first frame, materialized as any compiled callee is, and the
    /// sender, interpreted and stopped at its send already, its caller; a
    /// refused call leaves the sender the innermost frame, with nothing
    /// added. An entry at a push leaves the walk unseeded, starting at the
    /// entry's frame.
    pub(crate) fn seed_call(&mut self, sender: PhysicalFrame, registers: StackPosition) {
        self.callee = Some(Callee {
            registers,
            caller: sender,
        });
    }

    /// Forgets a seed no exit took, which a call that returned leaves
    /// behind (`jit::called`), by the discriminant alone: assigning
    /// `Walk::default()` copied a partly written temporary, its payload
    /// undefined, and read it back wider than it was written -- a
    /// store-forwarding stall on every call an interpreter's send made of
    /// machine code. The destructure names every field, so that a field
    /// added to the walk cannot be left out of the reset and carry one
    /// call's state into the next exit's walk.
    pub(crate) fn clear(&mut self) {
        let Walk { callee } = self;
        *callee = None;
    }
}

/// A frame machine code pushed, to be written as the interpreter's push
/// would have: where its register 0 lies, and its caller. Its header lies
/// past as many arguments as its own code takes.
#[derive(Clone, Copy)]
pub(super) struct Callee {
    pub(super) registers: StackPosition,
    pub(super) caller: PhysicalFrame,
}

/// The id of `code` in `heap`, registered with `method` when it is one's
/// body: a method's frame finds its method through its code's row
/// (`Heap::reify`).
pub(super) fn code_id(
    heap: &mut Heap<'_>,
    code: &Rc<CompiledCode>,
    method: Option<&Rc<MixinMethod>>,
) -> CodeId {
    match method {
        Some(method) => heap.code_id_of_method(method),
        None => heap.code_id(code),
    }
}

/// The header of `frame`, running the installed body
/// `installed`, stopped at `program_counter`, whose caller is `caller`:
/// a method's frame for a method's body, and for a body that is no
/// method's the kind its code's kind says -- a factory's, an
/// initializer's or a closure's, which machine code calls
/// (`baseline::BodyRole`), and a superclass clause's, which only the run
/// loop pushes, so that its frame is never one machine code pushed, and is
/// named here so that every frame's kind is.
pub(crate) fn machine_frame(
    heap: &mut Heap<'_>,
    frame: PhysicalFrame,
    installed: &Installed,
    program_counter: u32,
    caller: Option<PhysicalFrame>,
) -> MachineFrame {
    let Installed {
        code,
        method,
        feedback_base,
        reifies,
        optimized: _,
        index: _,
        described: _,
        layout,
    } = installed;
    let kind = match (method, code.kind) {
        (Some(method), _) => MachineKind::method(method.selector),
        (None, CodeKind::Method) => MachineKind::factory(),
        (None, CodeKind::Initializer) => MachineKind::initializer(),
        (None, CodeKind::Block) => MachineKind::closure(),
        (None, CodeKind::SuperclassClause) => MachineKind::superclass_clause(),
    };
    MachineFrame {
        header: frame,
        argument_count: code.argument_count,
        code: code_id(heap, code, method.as_ref()),
        kind,
        program_counter,
        feedback_base: *feedback_base,
        register_count: code.registers_above_header(),
        addresses_own_slots: code.addresses_own_slots,
        reifies: *reifies,
        inlined: false,
        kept: layout.kept,
        caller: pushed_by(heap, caller),
    }
}

/// `caller` and the top it pushed at: the stack's as it is, each frame
/// being the stack's once it is written (`write_and_adopt`).
fn pushed_by(
    heap: &Heap<'_>,
    caller: Option<PhysicalFrame>,
) -> Option<(PhysicalFrame, StackPosition)> {
    caller.map(|caller| (caller, heap.activation_stack_top()))
}

/// The header of `frame`, that of the inlined scope `scope` runs,
/// stopped at `program_counter`, whose caller is `caller`: a method's
/// frame, or a block's, as the interpreter's push of its method or its
/// closure would lay it -- the closure of a block the compile eliminated
/// made later, by the exit (`make_blocks`).
fn scope_frame(
    heap: &mut Heap<'_>,
    frame: PhysicalFrame,
    scope: &InlinedScope,
    program_counter: u32,
    caller: PhysicalFrame,
) -> MachineFrame {
    let kind = match &scope.method {
        Some(method) => MachineKind::method(method.selector),
        None => MachineKind::inlined_closure(),
    };
    MachineFrame {
        header: frame,
        argument_count: scope.code.argument_count,
        code: code_id(heap, &scope.code, scope.method.as_ref()),
        kind,
        program_counter,
        feedback_base: scope.feedback_base.get(),
        register_count: scope.code.registers_above_header(),
        addresses_own_slots: scope.code.addresses_own_slots,
        reifies: false,
        inlined: true,
        kept: HeaderWords::ALL,
        caller: pushed_by(heap, Some(caller)),
    }
}

/// An inlined scope's receiver as its current class is found from it.
#[derive(Clone, Copy)]
enum ClassedReceiver {
    /// Its word.
    Word(u64),
    /// No object yet: an instance of this class.
    Instance(BuiltinClass),
}

/// The current class of the code `running` of the body `installed`, which
/// machine code runs at `return_address`, the return address of a call it
/// is making, the frame's register 0 at `register_base`: what the decision of a
/// lexical or a `super` send starts from. A frame's own code finds it in
/// its header, where its call or the run loop's push wrote it, since code that
/// makes such a send keeps the word (`graph::OwnClass`). An inlined
/// scope's is found as the exit finds it (`scope_class`), from the
/// receivers the address's description names, and
/// not from the scope's header, which holds a class only where the
/// scope's code wrote it for an instruction that reads it there. Makes no
/// object and writes nothing into the frame.
#[cold]
pub(crate) fn current_class_at<'gc>(
    mutator: &mut Mutator<'gc>,
    (installed, running): (&Installed, &RunningCode),
    return_address: usize,
    register_base: StackPosition,
) -> Option<ClassReference<'gc>> {
    if running.inlined.is_none() {
        let header = register_base.header(running.code.argument_count);
        return own_class(&mutator.heap, installed.layout, header);
    }
    let described = super::held::described_at(mutator, return_address as u64, None);
    let innermost = described.left_as(mutator, false).1.scopes[0].scope;
    described.class_of(&mutator.heap, register_base, &[], innermost)
}

/// The receiver at `place` of a frame waiting for a call, whose registers
/// start at `register_base`, as its scope's class is found from it: a
/// `Float64` is a `Float` whatever holds it, so that none is boxed.
fn classed_receiver(
    heap: &Heap<'_>,
    register_base: StackPosition,
    place: DescribedPlace,
) -> ClassedReceiver {
    match place {
        DescribedPlace::Tagged(slot) => {
            let slot = register_base.register(u32::from(slot.0));
            ClassedReceiver::Word(heap.walked_word(slot))
        }
        DescribedPlace::Constant(bits) => ClassedReceiver::Word(bits),
        DescribedPlace::Virtual(_) => ClassedReceiver::Instance(BuiltinClass::Closure),
        DescribedPlace::Raw(_) | DescribedPlace::FloatRegister(_) => {
            ClassedReceiver::Instance(BuiltinClass::Float)
        }
        DescribedPlace::Register(_) => {
            unreachable!("internal: no value waits for a call in a machine register")
        }
    }
}

/// The class `kept` has of the inlined scope `scope`, if it has one.
fn kept_class<'gc>(
    heap: &Heap<'gc>,
    scope: u16,
    kept: &[(u16, u64)],
) -> Option<ClassReference<'gc>> {
    let class = heap.machine_value(KeptOfScopes::found_for(kept, scope)?);
    debug_assert!(class.as_object().is_some(), "internal: a kept class is one");
    class.as_object()
}

/// The current class of the own body of `frame`, whose code lays it out as
/// `layout` says: the one its call wrote, or, where the frame holds none, the
/// one that follows from what it runs on.
fn own_class<'gc>(
    heap: &Heap<'gc>,
    layout: FrameLayout,
    frame: PhysicalFrame,
) -> Option<ClassReference<'gc>> {
    match layout.own_class {
        OwnClass::Held => heap.walked_current_class(frame),
        OwnClass::Receiver => heap.walked_receiver(frame).as_object(),
        OwnClass::Above(levels) => {
            let class = heap.class_of(heap.walked_receiver(frame));
            Some(superclass_after(heap, class, levels))
        }
        OwnClass::OfClosure => heap.walked_captured_class(frame),
    }
}

/// The current class of an inlined scope whose receiver is `receiver`, as
/// `recipe` finds it -- as optimized code computes it before the scope's
/// frame nodes -- from its receiver or from the current class of a scope
/// further out, which `source` finds by its number.
fn scope_class<'gc>(
    heap: &Heap<'gc>,
    receiver: ClassedReceiver,
    recipe: ClassRecipe,
    source: impl FnOnce(u16) -> Option<ClassReference<'gc>>,
) -> ClassReference<'gc> {
    let start = match (recipe.from, receiver) {
        (None, ClassedReceiver::Word(bits)) => heap.machine_value(bits),
        (None, ClassedReceiver::Instance(class)) => {
            debug_assert!(
                recipe.start == ClassStart::ClassOf,
                "internal: a block and a float are no class"
            );
            return superclass_after(heap, heap.builtin_class(class), recipe.steps);
        }
        (Some(from), _) => {
            let found = u16::try_from(from.0).ok().and_then(source);
            let Some(class) = found else {
                unreachable!("internal: a scope's class source lies further out on its chain")
            };
            Value::object(class)
        }
    };
    let class = match recipe.start {
        ClassStart::ClassOf => heap.class_of(start),
        ClassStart::Class => start
            .as_object()
            .expect("internal: a class start is a class"),
    };
    superclass_after(heap, class, recipe.steps)
}

/// The class of the scope numbered `scope` among `classes`, those found already.
fn among<'gc>(classes: &[(u16, ClassReference<'gc>)], scope: u16) -> Option<ClassReference<'gc>> {
    let mut found = classes.iter().filter(|(number, _)| *number == scope);
    found.next().map(|(_, class)| *class)
}

/// The class `steps` superclasses above `class`.
fn superclass_after<'gc>(
    heap: &Heap<'gc>,
    mut class: ClassReference<'gc>,
    steps: u16,
) -> ClassReference<'gc> {
    for _ in 0..steps {
        class = heap
            .class_superclass(class)
            .expect("internal: the steps a send's lookup took lie within the chain");
    }
    class
}

/// How many scopes `point` stands for beside its frame's own.
fn inlined_depth(point: &Point) -> i64 {
    i64::try_from(point.scopes.len() - 1)
        .expect("internal: a chain is bounded by the plan's limits")
}

/// The registers that hold the arguments of the call at `program_counter` of
/// `code`, a scope whose register 0 is `offset` of its frame: its argument
/// slots or those above the window (`sends::call_slots`). A callee's frame
/// may lie from the first on, its header right after the last.
pub(super) fn callee_of_call(code: &CompiledCode, program_counter: u32, offset: u16) -> Range<u16> {
    let Some(slots) = super::sends::call_slots(code, program_counter) else {
        unreachable!("internal: a compiled call's return address names a send or an initializer's");
    };
    let callee = offset + slots.argument_base;
    callee..callee + slots.argument_count
}

/// `Leaf::MaterializeFrame`: the outermost frame the walk found and none
/// has written yet, stopped at the send its return address names, written
/// -- for the stretch's entry frame, which the run loop pushed or
/// resumed, its program counter and compiled bit alone; a called callee,
/// the first frame of a seeded walk (`Walk::seed_call`), whole; and
/// one of optimized code rebuilt (`rebuild`) -- and the next one's caller
/// taken from the stack it leaves. The last frame of a walk whose exit is
/// a refused push, whose callee was never pushed, runs its send again: it
/// is the innermost, and `materialize_innermost` finds nothing above it.
pub(crate) fn materialize_frame(mutator: &mut Mutator<'_>) {
    let Some(walked) = mutator.jit.raw_walk.frames.pop() else {
        unreachable!("internal: the stub materializes the frames its walk found");
    };
    let WalkedFrame {
        registers,
        return_address,
        call,
    } = walked;
    let Some(installed) = mutator.jit.returned_into(&call) else {
        unreachable!("internal: a compiled frame's return address lies in an installed body");
    };
    // The last frame's, which a refused push leaves the innermost.
    mutator.jit.walked_in = Some(installed.index);
    let refused = mutator.jit.raw_walk.frames.is_empty()
        && mutator.jit.block.get(BlockWord::ExitKind.index()) == ExitKind::PushRefused as u64;
    if refused && !installed.optimized {
        give_back_the_sources(mutator, &installed, &call, registers);
    }
    if installed.layout.raw_words > 0 {
        mutator.jit.statistics.raw_area_frames_materialized += 1;
        mutator.jit.statistics.raw_area_frames_refused += u64::from(refused);
    }
    let callee = mutator.jit.walk.callee.take();
    let record = mutator.jit.take_record(registers, return_address);
    if installed.optimized {
        rebuild_walked(
            mutator,
            (return_address, Some(call)),
            callee,
            record.as_ref(),
            WalkedFor {
                refused,
                exits: true,
            },
        );
    } else {
        let record = record.as_ref();
        write_baseline_frame(mutator, &installed, call.program_counter, callee, record);
    }
    if refused {
        return;
    }
    let Some(caller) = mutator.heap.innermost_frame() else {
        unreachable!("internal: the frame just written is the stack's");
    };
    let walk = &mutator.jit.raw_walk;
    let registers = match walk.frames.last() {
        Some(next) => next.registers,
        None => walk.innermost_registers,
    };
    mutator.jit.walk.callee = Some(Callee { registers, caller });
}

/// Writes `walked`, a frame that stands and waits for its callee, as the
/// interpreter's, once no exit walks it any more: with every scope it inlined,
/// above `callee`'s caller, or, for the frame the run loop pushed, where it is
/// (`jit::held`). `record` is the frame's, where it has one.
pub(super) fn rebuild_standing(
    mutator: &mut Mutator<'_>,
    walked: &WalkedFrame,
    callee: Option<Callee>,
    record: Option<&LeavingFrame>,
) -> bool {
    let Some(installed) = mutator.jit.returned_into(&walked.call) else {
        unreachable!("internal: a compiled frame's return address lies in an installed body");
    };
    if installed.layout.raw_words > 0 {
        mutator.jit.statistics.raw_area_frames_materialized += 1;
    }
    if installed.optimized {
        rebuild_walked(
            mutator,
            (walked.return_address, Some(walked.call)),
            callee,
            record,
            WalkedFor {
                refused: false,
                exits: false,
            },
        );
    } else {
        let program_counter = walked.call.program_counter;
        write_baseline_frame(mutator, &installed, program_counter, callee, record);
    }
    installed.optimized
}

/// Puts back what a refused call wrote over in the frame of baseline code whose
/// register 0 lies at `registers`, before the interpreter runs the send again: the call
/// itself wrote its return address past the send's slots, and a closure stub
/// the block's arguments, where an argument the send copies from -- a value
/// a setter's argument left there -- may lie. Every argument is in its slot,
/// which no other argument is copied from
/// (`r[bytecode.register.argument-window]`), so that each source takes its
/// value back from there; every other register past the slots is dead
/// (`r[vm.compiler.argument-slots-top-live-registers]`), and the send's
/// receiver never lies there (`sends::send_public`).
fn give_back_the_sources(
    mutator: &mut Mutator<'_>,
    installed: &Installed,
    call: &ReturnCall,
    registers: StackPosition,
) {
    let instruction = installed.code.instruction(call.program_counter as usize);
    let Some((argument_base, sources)) = instruction.argument_slots() else {
        return;
    };
    let past = usize::from(argument_base) + sources.len();
    for (slot, source) in (argument_base..).zip(sources) {
        if usize::from(*source) >= past {
            let bits = mutator
                .heap
                .walked_word(registers.register(u32::from(slot)));
            mutator
                .heap
                .set_walked_word(registers.register(u32::from(*source)), bits);
        }
    }
}

/// The registers of a frame of the baseline code installed at `body` that the
/// send at `program_counter` placed its arguments on; `None` for a call that
/// places none on slots of its own.
pub(super) fn argument_slots_of(
    mutator: &Mutator<'_>,
    body: super::BodyIndex,
    program_counter: u32,
) -> Option<Range<u32>> {
    let installed = super::upgraded(mutator.jit.kept_body(body)?, body)?;
    let instruction = installed.code.instruction(program_counter as usize);
    let (argument_base, sources) = instruction.argument_slots()?;
    let first = u32::from(argument_base);
    let count = u32::try_from(sources.len()).ok()?;
    Some(first..first + count)
}

/// The frame of baseline code a walk met, stopped at `program_counter`: the
/// one `callee` says machine code pushed, or the stretch's entry frame, whose
/// words are the interpreter's already. `record` is the frame's, where it has
/// one.
fn write_baseline_frame(
    mutator: &mut Mutator<'_>,
    installed: &Installed,
    program_counter: u32,
    callee: Option<Callee>,
    record: Option<&LeavingFrame>,
) {
    let kept = Kept::said_by(record);
    let Some(callee) = callee else {
        stop_the_entry(mutator, program_counter);
        kept.go_on_as_kept(mutator);
        go_on_interpreted_if_given_up(mutator, installed);
        return;
    };
    let header = machine_frame(
        &mut mutator.heap,
        callee.registers.header(installed.code.argument_count),
        installed,
        program_counter,
        Some(callee.caller),
    );
    write_and_adopt(mutator, &header);
    kept.give_object_back(
        mutator,
        RunningScope::OWN,
        callee.registers,
        &installed.code,
    );
    kept.go_on_as_kept(mutator);
    let _ = kept.write_registers(mutator, callee.registers);
    go_on_interpreted_if_given_up(mutator, installed);
}

/// Has the frame of baseline code just written, the stack's topmost, go on
/// interpreted where its code was given up for a breakpoint
/// (`super::give_up_for_patches`).
fn go_on_interpreted_if_given_up(mutator: &mut Mutator<'_>, installed: &Installed) {
    if mutator.jit.bodies[installed.index as usize].given_up {
        let written = super::innermost_of_the_interpreter(mutator);
        mutator.heap.clear_compiled(written);
    }
}

/// What a frame of optimized code is rebuilt for.
#[derive(Clone, Copy)]
struct WalkedFor {
    /// Whether it runs a send again whose push was refused.
    refused: bool,
    /// Whether by an exit, whose kind may say that the copy failed it, rather
    /// than for what the interpreter does with it above.
    exits: bool,
}

/// The frame of optimized code a walk met at `address`, waiting for `call`, or
/// that left it there, rebuilt: the one `callee` says machine code pushed, or
/// the stretch's entry frame. `record` is the frame's, where it has one.
/// Answers how many inlined scopes the frame stood for (`inlined_depth`), which
/// the depth count lacks unless a call inside one of them counted them.
fn rebuild_walked(
    mutator: &mut Mutator<'_>,
    (address, call): (u64, Option<ReturnCall>),
    callee: Option<Callee>,
    record: Option<&LeavingFrame>,
    WalkedFor { refused, exits }: WalkedFor,
) -> i64 {
    mutator.jit.statistics.optimized_frames_materialized += 1;
    let described = super::held::described_by(mutator, address, call);
    let installed = &described.installed;
    let (copy, point) = described.left_as(mutator, refused);
    let (frame, header) = match callee {
        None => {
            let Some(entry) = mutator.heap.innermost_frame() else {
                unreachable!("internal: machine code runs above its entry's frame");
            };
            (entry, FrameHeader::Waiting)
        }
        Some(callee) => (
            callee.registers.header(installed.code.argument_count),
            FrameHeader::Unwritten {
                caller: callee.caller,
            },
        ),
    };
    let trapped = exits && note_trap(mutator, installed, frame);
    let left = LeftFrame {
        frame,
        installed,
        copy,
        header,
        record,
    };
    let _ = rebuild(mutator, &left, point, None);
    if !trapped && (!exits || says_nothing_against_the_copy(mutator)) {
        go_on_interpreted_where_the_copy_loops(mutator, (installed, copy), point, frame);
    }
    let inlined = inlined_depth(point);
    #[cfg(test)]
    if exits {
        let address = return_address_of(address);
        super::inlining_tests::note_left_at_poll(mutator, (installed, address), copy, frame);
    }
    // A refused push counts against the copy, as any exit inside one of its
    // scopes does.
    let innermost = refused || !matches!(point.result, ResultKind::Tagged(_));
    if innermost && inlined > 0 {
        mutator.jit.exited_physical = Some(mutator.heap.machine_activation_at(frame));
    }
    inlined
}

/// `Leaf::MaterializeInnermost`: the frame the exit left, the callee of
/// the last frame's send, written at `program_counter` running the body
/// `code_address` lies in -- unless the last frame is the innermost: after a
/// refused push, whose callee was never pushed, so that it re-executes its
/// send, and after the return of the callee of a frame that leaves its code
/// (`ExitKind::LeftAtReturn`), whose send takes the value. The innermost
/// frame's handle waits for the run loop in `JitState::take_walked`.
pub(crate) fn materialize_innermost(
    mutator: &mut Mutator<'_>,
    code_address: u64,
    kind: u64,
    program_counter: u64,
) {
    let callee = mutator.jit.walk.callee.take();
    let nothing_above =
        kind == ExitKind::PushRefused as u64 || kind == ExitKind::LeftAtReturn as u64;
    if !nothing_above {
        let Some(callee) = callee else {
            unreachable!("internal: the innermost frame of a walk lies above a materialized one");
        };
        let address = return_address_of(code_address);
        let Some(installed) = mutator.jit.body_at_code_address(address) else {
            unreachable!("internal: an exit inside a compiled frame leaves an installed body");
        };
        let Ok(program_counter) = u32::try_from(program_counter) else {
            unreachable!("internal: an exit's program counter fits 32 bits");
        };
        mutator.jit.walked_in = Some(installed.index);
        // Only a frame that waits for a callee is told to leave its code.
        debug_assert!(
            mutator.jit.leaving.get(callee.registers).is_none(),
            "internal: the frame an exit left has no record"
        );
        if installed.optimized {
            let inlined = rebuild_walked(
                mutator,
                (code_address, None),
                Some(callee),
                None,
                WalkedFor {
                    refused: false,
                    exits: true,
                },
            );
            // Its scopes are activations from here on, counted as the
            // interpreter's pushes count them. A call inside one counted
            // them already (`BodyAssembler::call_send`).
            mutator.heap.adjust_counted_depth(inlined);
        } else {
            write_baseline_frame(mutator, &installed, program_counter, Some(callee), None);
        }
    }
    mutator.jit.walked = Some(super::innermost_of_the_interpreter(mutator));
    #[cfg(test)]
    super::inlining_tests::record_walk_end(mutator);
}

/// The stretch's entry frame `entry`, when its own optimized code exited
/// with no compiled frame above it, which the exit stub walks none of:
/// rebuilt from the description of the address the block names. Answers the
/// innermost of the activations it stood for, which the run loop goes on
/// at; `None` where it stood for its own alone, and for every other exit.
pub(crate) fn materialize_at_entry(
    mutator: &mut Mutator<'_>,
    entry: ActivationReference,
    kind: u64,
) -> Option<ActivationReference> {
    if kind == ExitKind::PushRefused as u64 {
        return None;
    }
    let code_address = mutator.jit.block.get(BlockWord::ExitCodeAddress.index());
    let address = return_address_of(code_address);
    let installed = mutator.jit.body_of(address)?;
    if !installed.optimized {
        return None;
    }
    let described = super::held::described_by(mutator, code_address, None);
    let (copy, point) = described.left_as(mutator, false);
    let frame = Heap::physical_frame_of(entry);
    // Only a frame that waits for a callee is told to leave its code.
    debug_assert!(
        (mutator.jit.leaving)
            .get(frame.register_base(installed.code.argument_count))
            .is_none(),
        "internal: the entry frame an exit left has no record"
    );
    let trapped = note_trap(mutator, &installed, frame);
    let inlined = inlined_depth(point);
    let left = LeftFrame {
        frame,
        installed: &installed,
        copy,
        header: if inlined > 0 {
            FrameHeader::Waiting
        } else {
            FrameHeader::Written
        },
        record: None,
    };
    let _ = rebuild(mutator, &left, point, None);
    if !trapped && says_nothing_against_the_copy(mutator) {
        go_on_interpreted_where_the_copy_loops(mutator, (&installed, copy), point, frame);
    }
    #[cfg(test)]
    super::inlining_tests::note_left_at_poll(mutator, (&installed, address), copy, frame);
    if inlined == 0 {
        return None;
    }
    mutator.heap.adjust_counted_depth(inlined);
    mutator.jit.statistics.optimized_frames_materialized += 1;
    mutator.jit.exited_physical = Some(entry);
    Some(super::innermost_of_the_interpreter(mutator))
}

/// A word machine code handed over as an address.
pub(super) fn return_address_of(word: u64) -> usize {
    let Ok(address) = usize::try_from(word) else {
        unreachable!("internal: machine code's addresses fit the pointer width");
    };
    address
}

/// The divorce of `frame`, running `installed`, code that reifies its frame,
/// when the frame is reified, as the pop of an interpreted one divorces it: at
/// the return of one that retains its registers (`leaves::divorce`), whose
/// header names the program counter of the last instruction that stored it,
/// and where the cut pops one, which stopped at `stopped_at` before it stored
/// any (`jit::cut`).
pub(crate) fn divorce_machine_frame(
    heap: &mut Heap<'_>,
    frame: PhysicalFrame,
    installed: &Installed,
    stopped_at: Option<u32>,
) {
    debug_assert!(
        installed.reifies,
        "internal: only code that reifies its frame has one to divorce"
    );
    let ended = EndedFrame {
        header: frame,
        argument_count: installed.code.argument_count,
        code: code_id(heap, &installed.code, installed.method.as_ref()),
        register_count: installed.code.registers_above_header(),
        holds_every_variable: installed.layout.holds_every_variable,
        stopped_at,
    };
    heap.divorce_compiled(&ended);
}
