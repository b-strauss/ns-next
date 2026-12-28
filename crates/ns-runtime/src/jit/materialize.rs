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

use std::rc::Rc;

use crate::Value;

use crate::bytecode::{CodeKind, CompiledCode, HEADER_REGISTERS};
use crate::heap::walk::{PhysicalFrame, StackPosition};
use crate::heap::{
    ActivationReference, ClassReference, CodeId, Heap, Immediate, KeptForBlock, MachineFrame,
    MachineKind, NewClosure, Word,
};
use crate::interpreter::Mutator;
use crate::mixin::MixinMethod;
use crate::types::BuiltinClass;

use super::held::{AboveStanding, step_below};
use super::optimizing::description::{DescribedPlace, FrameSlot, Point, ResultKind, VirtualObject};
use super::optimizing::graph::{ClassRecipe, ClassStart};
use super::stubs::{BlockWord, ExitKind, SavedRegisters};
use super::{InlinedScope, Installed, OptimizedMetadata, Resumption, ReturnCall, RunningCode};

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
/// takes of them, or those above the window (`sends::call_slots`) --, or
/// past the caller's raw area (`ReturnCall::callee_register`);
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

/// A frame of optimized code a collection's exit left: the frame, and the
/// body of each scope it stood for, its own first
/// (`jit::arm_for_switch_back`).
pub(crate) struct ThrownOut {
    pub(crate) frame: PhysicalFrame,
    pub(crate) scopes: Vec<Rc<CompiledCode>>,
}

/// What an exit has to do once its own work is done, noted while machine
/// code runs and while the exit walks its frames
/// (`jit::settle_after_exit`): one list, so that an exit asks once whether
/// there is anything.
pub(crate) enum OwedAfterExit {
    /// A frame a collection's exit threw out is to go back into its copy.
    SwitchBack(ThrownOut),
    /// This frame, the stretch's entry, withheld an arming until the
    /// stretch ends (`jit::budget_spent`).
    Arming { frame: PhysicalFrame },
}

/// A frame of optimized code a trap's exit left: the frame, and
/// the installation of the copy it ran (`jit::mark_trapped_frames`).
pub(crate) struct TrappedOut {
    pub(crate) frame: PhysicalFrame,
    pub(crate) installation: u64,
}

/// Notes that the exit threw `frame`, which ran `installed`, a copy of
/// optimized code, at `point`, out of its optimized code, where the exit is a
/// trap or a collection's: made with a safepoint requested, or by an
/// allocation that found eden full, which requests one as it runs again, or
/// at the return into a frame whose code a safepoint before gave up
/// (`jit::leaving`), and never a trap, which failed whether a collection is
/// due or not. A collection's says nothing against the code, so that the frame
/// is sent back at once. Any other sends it nowhere. After a trap, going straight
/// back in would only meet the trap again, so that its marking also ends
/// what is left of an arming of the marked frame's body
/// (`jit::mark_trapped_frames`); after an exit that says nothing against
/// the code either, a callee's budget exit for one, an arming made before
/// it stands: it is spent by a single run-out, so that what is left of it
/// sends a frame back once at most. Asked of what holds at this very exit
/// -- the kind the stub wrote into the block before anything else, and the
/// request -- since no other step runs at every exit: a frame that exits
/// with nothing above it is walked by none (`walk_exit`).
#[inline]
fn note_thrown_out(
    mutator: &mut Mutator<'_>,
    (installed, copy): (&Installed, &OptimizedMetadata),
    point: &Point,
    frame: PhysicalFrame,
) {
    let kind = mutator.jit.block.get(BlockWord::ExitKind.index());
    if kind == ExitKind::Trap as u64 {
        note_trapped_out(mutator, installed, frame);
    } else if kind == ExitKind::EdenFull as u64
        || kind == ExitKind::LeftAtReturn as u64
        || mutator.heap.safepoint_requested()
    {
        note_out_for_a_collection(mutator, (installed, copy), point, frame);
    }
}

/// `note_thrown_out` for a trap.
#[cold]
fn note_trapped_out(mutator: &mut Mutator<'_>, installed: &Installed, frame: PhysicalFrame) {
    let installation = mutator.jit.bodies[installed.index as usize].installation;
    mutator.jit.trapped_out.push(TrappedOut {
        frame,
        installation,
    });
}

/// `note_thrown_out` for a collection's exit.
#[cold]
fn note_out_for_a_collection(
    mutator: &mut Mutator<'_>,
    (installed, copy): (&Installed, &OptimizedMetadata),
    point: &Point,
    frame: PhysicalFrame,
) {
    let scopes = point
        .scopes
        .iter()
        .rev()
        .map(|scope| match copy.inlined_scope(scope.scope) {
            Some(inlined) => Rc::clone(&inlined.code),
            None => Rc::clone(&installed.code),
        })
        .collect();
    let thrown_out = ThrownOut { frame, scopes };
    let owed = OwedAfterExit::SwitchBack(thrown_out);
    mutator.jit.owed_after_exit.push(owed);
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
    if !walk_one(mutator, innermost, &mut walk) {
        walk_frames(mutator, innermost, &mut walk);
    }
    mutator.jit.raw_walk = walk;
    #[cfg(test)]
    {
        let entered_by_call = mutator.jit.block.get(BlockWord::EnteredByCall.index()) != 0;
        let walked = mutator.jit.raw_walk.frames.iter();
        let registers = std::iter::once(innermost)
            .chain(walked.map(|frame| frame.registers))
            .collect();
        super::inlining_tests::record_walk(mutator, registers, entered_by_call, lookups_before);
    }
    mutator.jit.raw_walk.frames.len() as u64 + 1
}

/// The walk of an exit that leaves its topmost frame alone to the
/// interpreter, the frames that called it standing (`jit::held`): the frame
/// the exit left, or, where its callee's push was refused or its callee has
/// returned, the one that waits for it, one step down. Answers whether it is
/// one. A poll's safepoint is for every frame, and what an exit refuses for a
/// dead register ends the run; and where the topmost frame is the stretch's
/// outermost, none stands.
fn walk_one(mutator: &mut Mutator<'_>, innermost: StackPosition, walk: &mut RawWalk) -> bool {
    // The last exit's is done with.
    mutator.jit.left_record = None;
    let block = &mutator.jit.block;
    let kind = block.get(BlockWord::ExitKind.index());
    if kind == ExitKind::Safepoint as u64 || kind == ExitKind::DeadRegister as u64 {
        return false;
    }
    let entry = entry_registers(mutator);
    if innermost == entry || !super::held::may_stand(mutator, entry, innermost) {
        return false;
    }
    let left_at = return_address_of(block.get(BlockWord::ExitCodeAddress.index()));
    let left = mutator.jit.frame_of_the_body_at(left_at);
    let past_slots = left.is_some_and(|(_, is_block)| is_block);
    let refused = kind == ExitKind::PushRefused as u64;
    let (topmost, leaves) = if refused || kind == ExitKind::LeftAtReturn as u64 {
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
            return true;
        }
        (step.next, step.leaves)
    } else {
        let Some((arguments, _)) = left else {
            unreachable!("internal: an exit but a refused call's leaves an installed body");
        };
        let place = return_address_place(innermost, arguments);
        let next = AboveStanding {
            registers: innermost,
            header: innermost.header(arguments),
            past_slots,
            return_address: mutator.heap.walked_word(place),
        };
        (next, false)
    };
    let registers = topmost.registers;
    super::held::stand_below(mutator, entry, topmost);
    if leaves {
        mutator.jit.left_record = mutator.jit.leaving.remove(registers);
    }
    let Some(below) = mutator.heap.top_activation() else {
        unreachable!("internal: machine code runs above a frame of the interpreter's");
    };
    mutator.jit.walk.callee = Some(Callee {
        registers,
        caller: Heap::physical_frame_of(below),
    });
    true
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

/// The walk from `innermost` over the frames as machine code left them,
/// whether they are to be materialized (`walk_exit`) or stand
/// (`standing::describe`): each but the innermost is met once.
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
    /// Whether the blocks its code did not make stay unmade, because the
    /// frame may go back into the code (`JitState::deferred_blocks`).
    pub(crate) defers_blocks: bool,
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
/// to it (`allocate::DirtyPoint::raw_registers`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum DoubleAt {
    Slot(u16),
    Register(u8),
}

/// The `Float64`s a point's places name, each with its bits and the word
/// of the `Float` it is already, if a frame word of a register bound to it
/// holds one: the very object the program has seen
/// (`r[vm.machine.float-shadow]`).
#[derive(Default)]
struct Doubles {
    found: Vec<(DoubleAt, u64, Option<u64>)>,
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
        let (double, shadow) = match place {
            DescribedPlace::Tagged(slot) => return Held::Word(word(slot)),
            DescribedPlace::Constant(bits) => return Held::Word(bits),
            DescribedPlace::Register(number) => {
                let bits = mutator.jit.block.get(SavedRegisters::word_of(number));
                return Held::Word(bits);
            }
            DescribedPlace::Virtual(number) => return Held::Block(number),
            DescribedPlace::Raw(slot) => (raw(slot.0), None),
            DescribedPlace::FloatRegister(number) => (float_register(number), None),
            DescribedPlace::ShadowOrRaw { tagged, raw: slot } => (raw(slot.0), Some(word(tagged))),
            DescribedPlace::ShadowOrFloatRegister { tagged, register } => {
                (float_register(register), Some(word(tagged)))
            }
        };
        // A word the pre-pass dropped before the frame went back into its
        // code is no shadow either: another register's may be the `Float`.
        let shadow = shadow
            .filter(|bits| *bits != Word::NO_SHADOW_BITS && *bits != Word::DEAD_REGISTER_BITS);
        Held::Double(self.doubles.number_of(double, shadow))
    }
}

impl Doubles {
    fn number_of(&mut self, (place, bits): (DoubleAt, u64), shadow: Option<u64>) -> usize {
        if let Some(index) = self.found.iter().position(|(each, _, _)| *each == place) {
            let (_, _, known) = &mut self.found[index];
            *known = known.or(shadow);
            return index;
        }
        self.found.push((place, bits, shadow));
        self.found.len() - 1
    }

    /// The word of each, one that is no `Float` yet boxed: an allocation,
    /// as `MakeClosure`'s, that runs no Newspeak code and collects nothing
    /// (`r[vm.machine.raw-area]`).
    fn boxed(self, mutator: &mut Mutator<'_>) -> Vec<u64> {
        self.found
            .into_iter()
            .map(|(_, bits, shadow)| {
                shadow.unwrap_or_else(|| {
                    let float = mutator.new_float(f64::from_bits(bits));
                    mutator.heap.machine_word_of(float)
                })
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
    /// Each register it needs, numbered in the physical frame, those only a
    /// block that names them by reference still reads among them where the
    /// scope made one.
    registers: Vec<(u16, Held)>,
    /// Whether it made such a block.
    retains: bool,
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
/// Without a result, a frame that waits for a call's value has its callee
/// laid from the call's arguments on, or past its raw area, whose frame no
/// word is written into.
pub(crate) fn rebuild<'gc>(
    mutator: &mut Mutator<'gc>,
    left: &LeftFrame<'_>,
    point: &Point,
    result: Option<Value<'gc>>,
) -> Resumption {
    let argument_count = left.installed.code.argument_count;
    let register_base = left.frame.register_base(argument_count);
    let mut places = Places {
        register_base,
        raw_area: register_base.register(left.installed.layout.raw_start),
        doubles: Doubles::default(),
    };
    let scopes: Vec<ScopeRead<'_>> = point
        .scopes
        .iter()
        .map(|scope| {
            let inlined = left.copy.inlined_scope(scope.scope);
            let offset = inlined.map_or(0, |inlined| inlined.offset);
            let mut registers: Vec<(u16, Held)> = Vec::with_capacity(scope.registers.len());
            let mut read = |registers: &mut Vec<_>, listed: &[(u16, DescribedPlace)]| {
                for (register, place) in listed {
                    registers.push((offset + *register, places.read(mutator, *place)));
                }
            };
            read(&mut registers, &scope.registers);
            let retained = scope.retained.as_ref().filter(|retained| {
                let slot = retained.noted.slot.position(left.frame, argument_count);
                mutator.heap.walked_word(slot) >> retained.noted.bit & 1 == 1
            });
            if let Some(retained) = retained {
                read(&mut registers, &retained.registers);
            }
            ScopeRead {
                number: scope.scope,
                program_counter: scope.program_counter,
                code: inlined.map_or(&left.installed.code, |inlined| &inlined.code),
                inlined,
                offset,
                receiver: places.read(mutator, scope.receiver),
                runs: scope.runs.map(|place| places.read(mutator, place)),
                registers,
                retains: retained.is_some(),
            }
        })
        .collect();
    let copied: Vec<Vec<(u16, Held)>> = point
        .objects
        .iter()
        .map(|object| {
            let VirtualObject::Block { copied, .. } = object;
            copied
                .iter()
                .map(|(register, place)| (*register, places.read(mutator, *place)))
                .collect()
        })
        .collect();

    // Every place is read: from here on words are written.
    let boxes = places.doubles.boxed(mutator);
    let kept = Kept::by_record_of(mutator, register_base);
    let found = |held: Held| match held {
        Held::Word(bits) => Found::Word(bits),
        Held::Double(number) => Found::Word(boxes[number]),
        Held::Block(number) => Found::Block(number),
    };
    let innermost = write_headers(mutator, left, &scopes, &kept.classes, found);
    // Before a block is made, whose home's object may be one of them.
    kept.give_objects_back(mutator);
    let mut unmade = Unmade::of_point(point);
    let word_of = |held: Held, unmade: &mut Unmade, slot: StackPosition| match found(held) {
        Found::Word(bits) => bits,
        Found::Block(number) => {
            unmade.held_at(number, slot);
            Immediate::NIL.bits()
        }
    };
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
    let innermost_scope = &scopes[0];
    let waits = point.result != ResultKind::None && result.is_none();
    // Past a raw area lies the callee, and nothing but the frame's own words
    // before it: the arguments' slots hold copies the send needs no more.
    let past_the_raw_area = left.installed.layout.callee_past_the_raw_area();
    let callee_from = (waits && past_the_raw_area.is_none()).then(|| {
        callee_of_call(
            innermost_scope.code,
            innermost_scope.program_counter,
            innermost_scope.offset,
        )
    });
    drop_unwritten_registers(mutator, register_base, &scopes, &written, callee_from);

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
            .map(|copied| {
                copied
                    .iter()
                    .map(|(register, held)| (*register, found(*held)))
                    .collect()
            })
            .collect::<Vec<_>>(),
        home_frame,
    );
    if left.defers_blocks {
        defer_blocks(mutator, blocks);
    } else {
        make_blocks(mutator, &blocks, waits);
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
/// code does not (`LeavingFrame`), read before the frame is written.
struct Kept {
    /// The words that name its scopes' objects, with what each holds.
    objects: Vec<(StackPosition, u64)>,
    written: Vec<(u16, u64)>,
    /// The words that name the current classes of its inlined scopes, where
    /// the code finds others by now.
    classes: Vec<StackPosition>,
}

impl Kept {
    fn by_record_of(mutator: &Mutator<'_>, registers: StackPosition) -> Kept {
        let Some(record) = mutator.jit.record_of(registers) else {
            return Kept {
                objects: Vec::new(),
                written: Vec::new(),
                classes: Vec::new(),
            };
        };
        Kept {
            objects: (record.object_words())
                .map(|word| (word, mutator.heap.walked_word(word)))
                .collect(),
            written: record.written.clone(),
            classes: record.class_words().collect(),
        }
    }

    /// Names each scope's object in its header again, which was written as one
    /// of a frame that has none.
    fn give_objects_back(&self, mutator: &mut Mutator<'_>) {
        for (word, object) in &self.objects {
            mutator.heap.set_walked_word(*word, *object);
        }
    }

    /// Writes the registers a reader wrote while the frame stood over what
    /// the code's description said of them, and answers which.
    fn write_registers(
        self,
        mutator: &mut Mutator<'_>,
        registers: StackPosition,
    ) -> impl Iterator<Item = u16> {
        for (register, bits) in &self.written {
            let slot = registers.register(u32::from(*register));
            mutator.heap.set_walked_word(slot, *bits);
        }
        self.written.into_iter().map(|(register, _)| register)
    }
}

/// What the code a frame waits in says of it at its return address.
pub(super) struct Described {
    pub(super) installed: Installed,
    /// The copy's metadata and what it says of the address, of optimized code;
    /// `None` for baseline code, whose frame is the interpreter's but for its
    /// header.
    pub(super) optimized: Option<(Rc<OptimizedMetadata>, Point)>,
}

impl Described {
    pub(super) fn frame_of(mutator: &Mutator<'_>, walked: &WalkedFrame) -> Described {
        let Some(installed) = mutator.jit.returned_into(&walked.call) else {
            unreachable!("internal: a compiled frame's return address lies in an installed body");
        };
        let address = return_address_of(walked.return_address);
        let optimized = installed
            .optimized
            .then(|| description_at(mutator, &installed, address, false));
        Described {
            installed,
            optimized,
        }
    }

    /// How many activations the frame stands for.
    pub(super) fn activations(&self) -> i64 {
        1 + (self.optimized.as_ref()).map_or(0, |(_, point)| inlined_depth(point))
    }

    /// Where the register `register` lies of the scope whose header is
    /// `scope`, of a frame of optimized code whose register 0 lies at
    /// `registers`: its number in the frame, and its place, `None` for one the
    /// scope needs no more.
    pub(super) fn place_of(
        &self,
        registers: StackPosition,
        scope: PhysicalFrame,
        register: u16,
    ) -> Option<(u16, Option<DescribedPlace>)> {
        let (copy, point) = self.optimized.as_ref()?;
        let (offset, described) = point.scopes.iter().find_map(|each| {
            let inlined = copy.inlined_scope(each.scope);
            let offset = inlined.map_or(0, |inlined| inlined.offset);
            let code = inlined.map_or(&self.installed.code, |inlined| &inlined.code);
            let header = registers
                .register(u32::from(offset))
                .header(code.argument_count);
            (header == scope).then_some((offset, each))
        })?;
        let place = (described.registers.iter())
            .find_map(|(number, place)| (*number == register).then_some(*place));
        Some((offset + register, place))
    }

    /// Whether the frame, whose register 0 lies at `registers`, has a scope
    /// whose header is `scope`: the arguments its code takes.
    pub(super) fn arguments_of(
        &self,
        registers: StackPosition,
        scope: PhysicalFrame,
    ) -> Option<u16> {
        let own = self.installed.code.argument_count;
        if registers.header(own) == scope {
            return Some(own);
        }
        let (copy, point) = self.optimized.as_ref()?;
        point.scopes.iter().find_map(|each| {
            let inlined = copy.inlined_scope(each.scope)?;
            let base = registers.register(u32::from(inlined.offset));
            let count = inlined.code.argument_count;
            (base.header(count) == scope).then_some(count)
        })
    }

    /// The headers of the scopes the frame inlined, each with whether its code
    /// addresses its own slots; its register 0 lies at `registers`.
    pub(super) fn inlined_headers(
        &self,
        registers: StackPosition,
    ) -> impl Iterator<Item = (PhysicalFrame, bool)> {
        let scopes = self.optimized.iter().flat_map(|(copy, point)| {
            (point.scopes.iter()).filter_map(|scope| copy.inlined_scope(scope.scope))
        });
        scopes.map(move |inlined| {
            let base = registers.register(u32::from(inlined.offset));
            let header = base.header(inlined.code.argument_count);
            (header, inlined.code.addresses_own_slots)
        })
    }

    /// Whether what the scope whose header is `scope` runs on, its receiver and
    /// the block it runs, are objects: one that its code keeps as a raw
    /// `Float64`, or never made, is not.
    pub(super) fn runs_on_objects(&self, registers: StackPosition, scope: PhysicalFrame) -> bool {
        let Some((copy, point)) = &self.optimized else {
            return true;
        };
        let is_object = |place| {
            matches!(
                place,
                DescribedPlace::Tagged(_) | DescribedPlace::Constant(_)
            )
        };
        point.scopes.iter().any(|each| {
            let inlined = copy.inlined_scope(each.scope);
            let offset = inlined.map_or(0, |inlined| inlined.offset);
            let code = inlined.map_or(&self.installed.code, |inlined| &inlined.code);
            let base = registers.register(u32::from(offset));
            base.header(code.argument_count) == scope
                && is_object(each.receiver)
                && each.runs.is_none_or(is_object)
        })
    }
}

/// Writes the header of every scope of `walked`, a frame that stands and waits
/// for its callee, as the interpreter's would be, in the frame's own words, and
/// answers the innermost: what a cursor reads of it. `pushed` is the frame's
/// activation where the run loop pushed it, whose header is written but for
/// where it stopped, `objects` where its scopes' objects are named, which
/// stay, and `kept_classes` where those current classes are that stay.
///
/// The code goes on past its return as if nothing had been written. The
/// receiver, and the block a scope runs, are values of the code's like those of
/// its registers, whose words they lie in: each is written as it is where it is
/// an object. Where it is none, the receiver's word is left alone, since it then
/// says whether the double beside it was made a `Float`
/// (`DescribedPlace::ShadowOrRaw`), and the word of a block that was not made
/// becomes `nil`, which the code reads nowhere, its description calling the
/// block `Virtual`; whoever reads either asks `Described::runs_on_objects`
/// first. Of the other words the code reads the current class, the object and
/// the noted bit, in a frame that addresses its own slots the guard and the
/// entered level, and in code that reifies the program counter, which are
/// written as they are, and the return address, which is left be. A word that names an object is
/// current until the next collection alone, unless a map of the code's lists
/// it. A debug build holds every word the description names to what it held
/// before.
pub(super) fn write_headers_in_place(
    mutator: &mut Mutator<'_>,
    walked: &WalkedFrame,
    described: &Described,
    pushed: Option<ActivationReference>,
    (objects, kept_classes): (&[StackPosition], &[StackPosition]),
) -> PhysicalFrame {
    let installed = &described.installed;
    let registers = walked.registers;
    let frame = registers.header(installed.code.argument_count);
    let objects: Vec<(StackPosition, u64)> = (objects.iter())
        .map(|word| (*word, mutator.heap.walked_word(*word)))
        .collect();
    let own_program_counter = match &described.optimized {
        None => walked.call.program_counter,
        Some((_, point)) => {
            let own = point.scopes.last();
            own.expect("internal: a point has the frame's own scope")
                .program_counter
        }
    };
    match pushed {
        Some(activation) => {
            mutator.heap.restore_class_operand(activation);
            (mutator.heap).mark_stopped_in_machine_code(activation, own_program_counter);
        }
        None => {
            let heap = &mut mutator.heap;
            let header = machine_frame(heap, frame, installed, own_program_counter, None);
            heap.write_machine_frame(&header);
        }
    }
    let mut innermost = frame;
    if let Some((copy, point)) = &described.optimized {
        #[cfg(debug_assertions)]
        let before = described_words(mutator, registers, point);
        let own = (frame, registers, installed.code.argument_count);
        innermost = write_scopes_in_place(mutator, own, (copy, point), kept_classes);
        #[cfg(debug_assertions)]
        assert_eq!(
            described_words(mutator, registers, point),
            before,
            "internal: a frame read where it stands keeps every value of its code's"
        );
    }
    for (word, object) in objects {
        mutator.heap.set_walked_word(word, object);
    }
    innermost
}

/// Every tagged word of the frame at `registers` that `point` names, and what it
/// holds.
#[cfg(debug_assertions)]
fn described_words(
    mutator: &Mutator<'_>,
    registers: StackPosition,
    point: &Point,
) -> Vec<(FrameSlot, u64)> {
    let word = |slot: FrameSlot| {
        let place = registers.register(u32::from(slot.0));
        mutator.heap.walked_word(place)
    };
    let mut words = Vec::new();
    point.each_tagged_word(
        |noted| word(noted.slot) >> noted.bit & 1 == 1,
        |slot| words.push((slot, word(slot))),
    );
    words
}

/// `write_headers_in_place` of the scopes of `point` past the frame's own, and
/// of that one's receiver.
fn write_scopes_in_place(
    mutator: &mut Mutator<'_>,
    (frame, registers, own_arguments): (PhysicalFrame, StackPosition, u16),
    (copy, point): (&OptimizedMetadata, &Point),
    kept_classes: &[StackPosition],
) -> PhysicalFrame {
    let mut classes: Vec<(u16, ClassReference<'_>)> = Vec::with_capacity(point.scopes.len());
    let mut caller = frame;
    for scope in point.scopes.iter().rev() {
        let inlined = copy.inlined_scope(scope.scope);
        let base = registers.register(u32::from(inlined.map_or(0, |inlined| inlined.offset)));
        // Its bit is read before the flags are written.
        let retains = scope.retained.as_ref().is_some_and(|retained| {
            let slot = registers.register(u32::from(retained.noted.slot.0));
            mutator.heap.walked_word(slot) >> retained.noted.bit & 1 == 1
        });
        // What is no object yet is not written, and whoever needs it has it made
        // (`held::receiver`, `held::reified`).
        let write = |mutator: &mut Mutator<'_>, register: u16, place: DescribedPlace| {
            match classed_receiver(mutator, registers, place) {
                ClassedReceiver::Word(bits) => {
                    let slot = base.register(u32::from(register));
                    mutator.heap.set_walked_word(slot, bits);
                }
                ClassedReceiver::Instance(_) => {
                    let count =
                        inlined.map_or(own_arguments, |inlined| inlined.code.argument_count);
                    mutator.heap.note_runs_on_no_object(base.header(count));
                }
            }
        };
        let Some(inlined) = inlined else {
            let count = own_arguments;
            write(mutator, Heap::receiver_register(count), scope.receiver);
            if let Some(runs) = scope.runs {
                write(mutator, Heap::operand_register(count), runs);
            }
            if let Some(class) = mutator.heap.walked_current_class(frame) {
                classes.push((scope.scope, class));
            }
            continue;
        };
        let count = inlined.code.argument_count;
        let header = base.header(count);
        let receiver = classed_receiver(mutator, registers, scope.receiver);
        let class = kept_class(mutator, header, kept_classes)
            .unwrap_or_else(|| scope_class(mutator, receiver, inlined.class, &classes));
        classes.push((scope.scope, class));
        write(mutator, Heap::receiver_register(count), scope.receiver);
        mutator.heap.set_walked_current_class(header, class);
        let mut written = scope_frame(
            &mut mutator.heap,
            header,
            inlined,
            scope.program_counter,
            caller,
        );
        written.caller = Some((caller, base));
        // The guard is recorded from the receiver, which has to be there.
        written.addresses_own_slots &= matches!(receiver, ClassedReceiver::Word(_));
        let activation = mutator.heap.write_machine_frame(&written);
        if let Some(runs) = scope.runs {
            write(mutator, Heap::operand_register(count), runs);
        }
        if retains {
            mutator.heap.retain_registers(activation);
        }
        caller = header;
    }
    caller
}

/// Writes the header of each of `scopes`, outermost first, above that of
/// the frame `left` itself, each at the program counter it stopped at and
/// with its receiver and the closure it runs as `found` says, an inlined
/// one's current class found, which optimized code computes only before a
/// frame node of the scope, but for one whose word is among `kept_classes`; and
/// makes each the stack's. Answers the innermost.
fn write_headers(
    mutator: &mut Mutator<'_>,
    left: &LeftFrame<'_>,
    scopes: &[ScopeRead<'_>],
    kept_classes: &[StackPosition],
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
            // The class the frame's call wrote.
            if let Some(class) = mutator.heap.walked_current_class(frame) {
                classes.push((scope.number, class));
            }
            if let Some(runs) = scope.runs {
                mutator.heap.set_walked_word(operand, word_of(runs));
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
            continue;
        };
        // The class first: the header's guard and entered level, which the
        // frame's write records for a scope addressing its own slots, are
        // the current class's.
        let classed = match found(scope.receiver) {
            Found::Word(bits) => ClassedReceiver::Word(bits),
            Found::Block(_) => ClassedReceiver::Instance(BuiltinClass::Closure),
        };
        let class = kept_class(mutator, frame, kept_classes)
            .unwrap_or_else(|| scope_class(mutator, classed, inlined.class, &classes));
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
        // The description says which word notes it, read before any was
        // written.
        if scope.retains {
            mutator.heap.retain_registers(activation);
        }
        // The frame's write recorded the entered level of the class it
        // found in the header: the class written above, never one a
        // callee that ran on these slots left. No program compiled from
        // source inlines a scope addressing its own slots, so only this
        // says the order holds for an image's.
        #[cfg(debug_assertions)]
        if scope.code.addresses_own_slots {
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
    let Some(entry) = mutator.heap.top_activation() else {
        unreachable!("internal: machine code runs above its entry's frame");
    };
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
/// say. So do the words from `callee_from` on, where the callee the
/// innermost scope waits for lies, and those of an outer scope past where
/// the next begins. Of such words only a `Float64`'s mark goes, which is no
/// word of theirs and none a reader of the frame knows
/// (`r[vm.machine.float-shadow]`).
fn drop_unwritten_registers(
    mutator: &mut Mutator<'_>,
    register_base: StackPosition,
    scopes: &[ScopeRead<'_>],
    written: &[u16],
    callee_from: Option<u16>,
) {
    let mut above = callee_from.map(u32::from);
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
            if !another_s || mutator.heap.walked_word(slot) == Word::NO_SHADOW_BITS {
                mutator.heap.set_walked_word(slot, Word::DEAD_REGISTER_BITS);
            }
        }
        above = Some(offset);
    }
}

/// A block optimized code eliminated that an exit found live, with
/// everything it is made from (`make_blocks`).
pub(crate) struct UnmadeBlock {
    /// Its body, held and not named by its id: the safepoint a frame left
    /// at a poll waits for with its blocks unmade may free the copy that
    /// keeps the id, and then collect and mint it for another body.
    code: Rc<CompiledCode>,
    /// The frame of its home's activation.
    home: PhysicalFrame,
    /// Each value it is handed, with the register of its home it is copied
    /// from.
    copied: Vec<(u16, Copied)>,
    /// The words that hold it, which are `nil` until it is made.
    holders: Vec<StackPosition>,
    /// The frames whose activations run it.
    runs: Vec<PhysicalFrame>,
}

/// A value an `UnmadeBlock` is handed.
#[derive(Clone, Copy)]
enum Copied {
    /// This word: of a block made before anything can collect.
    Word(u64),
    /// What the register of its home holds, which is kept for it
    /// (`Heap::keep_for_blocks`).
    Register,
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
        copied: &[Vec<(u16, Found)>],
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
            for (_, value) in &copied[number] {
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
                        .map(|(register, value)| {
                            let value = match value {
                                Found::Word(bits) => Copied::Word(*bits),
                                Found::Block(other) => Copied::Block(index_of(*other)),
                            };
                            (*register, value)
                        })
                        .collect(),
                    holders: block.holders.clone(),
                    runs: block.runs.clone(),
                }
            })
            .collect()
    }
}

/// Leaves `blocks` unmade for the run loop, which makes them only if the
/// frame that left at a poll does not go back into its code
/// (`jit::resumed_at_poll`): what each is handed is written into its home's
/// registers, which the collector keeps for it meanwhile
/// (`Heap::keep_for_blocks`), since a word held anywhere else would name
/// an object a collection moved.
fn defer_blocks(mutator: &mut Mutator<'_>, mut blocks: Vec<UnmadeBlock>) {
    debug_assert!(
        mutator.jit.deferred_blocks.is_empty(),
        "internal: the last exit's deferred blocks were taken"
    );
    for block in &mut blocks {
        let code = mutator
            .heap
            .activation_code(mutator.heap.machine_activation_at(block.home));
        let base = block.home.register_base(code.argument_count);
        for (register, value) in &mut block.copied {
            if let Copied::Word(bits) = *value {
                mutator
                    .heap
                    .set_walked_word(base.register(u32::from(*register)), bits);
                *value = Copied::Register;
            }
        }
    }
    mutator.jit.deferred_blocks = blocks;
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
pub(crate) fn make_blocks(mutator: &mut Mutator<'_>, blocks: &[UnmadeBlock], below: bool) {
    let mut made: Vec<Option<crate::heap::ObjectReference<'_>>> = vec![None; blocks.len()];
    for _ in blocks {
        let next = (0..blocks.len()).find(|index| {
            let home_waits = blocks.iter().zip(&made).any(|(other, closure)| {
                closure.is_none() && other.runs.contains(&blocks[*index].home)
            });
            let value_waits = blocks[*index]
                .copied
                .iter()
                .any(|(_, value)| matches!(value, Copied::Block(other) if made[*other].is_none()));
            made[*index].is_none() && !home_waits && !value_waits
        });
        let Some(index) = next else {
            unreachable!("internal: an eliminated block's home and values are made first");
        };
        let block = &blocks[index];
        let home = mutator.heap.machine_activation_at(block.home);
        let base = block
            .home
            .register_base(mutator.heap.activation_code(home).argument_count);
        let copied = block
            .copied
            .iter()
            .map(|(register, value)| match value {
                Copied::Word(bits) => mutator.heap.machine_value(*bits),
                Copied::Register => {
                    let slot = base.register(u32::from(*register));
                    mutator.heap.machine_value(mutator.heap.walked_word(slot))
                }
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

/// The registers `blocks` are handed the values of, of each home's
/// activation, while none of them is made (`Heap::keep_for_blocks`).
pub(crate) fn captured_of_the_homes(blocks: &[UnmadeBlock]) -> Vec<KeptForBlock> {
    blocks
        .iter()
        .map(|block| KeptForBlock {
            home: block.home,
            registers: block.copied.iter().map(|(register, _)| *register).collect(),
        })
        .collect()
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
        layout: _,
        notes_retained,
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
        notes_retained: *notes_retained,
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
        notes_retained: false,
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
/// its header, where its call or the run loop's push wrote it. An inlined
/// scope's is found as the exit finds it (`scope_class`), from the
/// receivers the address's description names, outermost scope first, and
/// not from the scope's header, which holds a class only where the
/// scope's code wrote it for an instruction that reads it there. Makes no
/// object and writes nothing.
#[cold]
pub(crate) fn current_class_at<'gc>(
    mutator: &Mutator<'gc>,
    (installed, running): (&Installed, &RunningCode),
    return_address: usize,
    register_base: StackPosition,
) -> Option<ClassReference<'gc>> {
    if running.inlined.is_none() {
        let header = register_base.header(running.code.argument_count);
        return mutator.heap.walked_current_class(header);
    }
    let (copy, point) = description_at(mutator, installed, return_address, false);
    let mut classes: Vec<(u16, ClassReference<'_>)> = Vec::with_capacity(point.scopes.len());
    for scope in point.scopes.iter().rev() {
        let class = match copy.inlined_scope(scope.scope) {
            None => mutator
                .heap
                .walked_current_class(register_base.header(installed.code.argument_count)),
            Some(inlined) => {
                let receiver = classed_receiver(mutator, register_base, scope.receiver);
                Some(scope_class(mutator, receiver, inlined.class, &classes))
            }
        };
        if let Some(class) = class {
            classes.push((scope.scope, class));
        }
    }
    let innermost = point.scopes[0].scope;
    classes
        .iter()
        .find(|(scope, _)| *scope == innermost)
        .map(|(_, class)| *class)
}

/// The receiver at `place` of a frame waiting for a call, whose registers
/// start at `register_base`, as its scope's class is found from it: a
/// `Float64` is a `Float` whatever holds it, so that none is boxed.
fn classed_receiver(
    mutator: &Mutator<'_>,
    register_base: StackPosition,
    place: DescribedPlace,
) -> ClassedReceiver {
    match place {
        DescribedPlace::Tagged(slot) => {
            let slot = register_base.register(u32::from(slot.0));
            ClassedReceiver::Word(mutator.heap.walked_word(slot))
        }
        DescribedPlace::Constant(bits) => ClassedReceiver::Word(bits),
        DescribedPlace::Virtual(_) => ClassedReceiver::Instance(BuiltinClass::Closure),
        DescribedPlace::Raw(_)
        | DescribedPlace::FloatRegister(_)
        | DescribedPlace::ShadowOrRaw { .. }
        | DescribedPlace::ShadowOrFloatRegister { .. } => {
            ClassedReceiver::Instance(BuiltinClass::Float)
        }
        DescribedPlace::Register(_) => {
            unreachable!("internal: no value waits for a call in a machine register")
        }
    }
}

/// The class the header `frame` of an inlined scope names, where its word is
/// among `kept`.
fn kept_class<'gc>(
    mutator: &Mutator<'gc>,
    frame: PhysicalFrame,
    kept: &[StackPosition],
) -> Option<ClassReference<'gc>> {
    if !kept.contains(&Heap::class_word_of(frame)) {
        return None;
    }
    let class = mutator.heap.walked_current_class(frame);
    debug_assert!(class.is_some(), "internal: a kept class is one");
    class
}

/// The current class of an inlined scope whose receiver is `receiver`, as
/// `recipe` finds it -- as optimized code computes it before the scope's
/// frame nodes -- from its receiver or from the current class of a scope
/// further out, which `classes` holds by its number, found already.
fn scope_class<'gc>(
    mutator: &Mutator<'gc>,
    receiver: ClassedReceiver,
    recipe: ClassRecipe,
    classes: &[(u16, ClassReference<'gc>)],
) -> ClassReference<'gc> {
    let start = match (recipe.from, receiver) {
        (None, ClassedReceiver::Word(bits)) => mutator.heap.machine_value(bits),
        (None, ClassedReceiver::Instance(class)) => {
            debug_assert!(
                recipe.start == ClassStart::ClassOf,
                "internal: a block and a float are no class"
            );
            return superclass_after(mutator, mutator.builtin_class(class), recipe.steps);
        }
        (Some(source), _) => {
            let found = classes
                .iter()
                .find(|(scope, _)| u32::from(*scope) == source.0);
            let Some((_, class)) = found else {
                unreachable!("internal: a scope's class source lies further out on its chain")
            };
            Value::object(*class)
        }
    };
    let class = match recipe.start {
        ClassStart::ClassOf => mutator.class_of(start),
        ClassStart::Class => start
            .as_object()
            .expect("internal: a class start is a class"),
    };
    superclass_after(mutator, class, recipe.steps)
}

/// The class `steps` superclasses above `class`.
fn superclass_after<'gc>(
    mutator: &Mutator<'gc>,
    mut class: ClassReference<'gc>,
    steps: u16,
) -> ClassReference<'gc> {
    for _ in 0..steps {
        class = mutator
            .heap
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

/// The register from which on a callee's frame may lie of the call at
/// `program_counter` of `code`, a scope whose register 0 is `offset` of its
/// frame: where the call places its first argument, on its argument slots or
/// above the window (`sends::call_slots`).
fn callee_of_call(code: &CompiledCode, program_counter: u32, offset: u16) -> u16 {
    let Some(slots) = super::sends::call_slots(code, program_counter) else {
        unreachable!("internal: a compiled call's return address names a send or an initializer's");
    };
    offset + slots.argument_base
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
    if refused {
        let address = return_address_of(return_address);
        give_back_the_sources(mutator, &installed, (address, &call), registers);
    }
    if installed.layout.callee_past_the_raw_area().is_some() {
        mutator.jit.statistics.raw_area_frames_materialized += 1;
        mutator.jit.statistics.raw_area_frames_refused += u64::from(refused);
    }
    let callee = mutator.jit.walk.callee.take();
    if installed.optimized {
        rebuild_walked(
            mutator,
            (&installed, return_address_of(return_address)),
            callee,
            WalkedFor {
                refused,
                defers_blocks: false,
                exits: true,
            },
        );
    } else {
        write_baseline_frame(mutator, &installed, call.program_counter, callee);
    }
    if refused {
        return;
    }
    let Some(sender) = mutator.heap.top_activation() else {
        unreachable!("internal: the frame just written is the stack's");
    };
    let walk = &mutator.jit.raw_walk;
    let registers = match walk.frames.last() {
        Some(next) => next.registers,
        None => walk.innermost_registers,
    };
    mutator.jit.walk.callee = Some(Callee {
        registers,
        caller: Heap::physical_frame_of(sender),
    });
}

/// Writes `walked`, a frame that stands and waits for its callee, as the
/// interpreter's, once no exit walks it any more: with every scope it inlined,
/// above `callee`'s caller, or, for the frame the run loop pushed, where it is
/// (`jit::held`).
pub(super) fn rebuild_standing(
    mutator: &mut Mutator<'_>,
    walked: &WalkedFrame,
    callee: Option<Callee>,
) {
    let Some(installed) = mutator.jit.returned_into(&walked.call) else {
        unreachable!("internal: a compiled frame's return address lies in an installed body");
    };
    if installed.layout.callee_past_the_raw_area().is_some() {
        mutator.jit.statistics.raw_area_frames_materialized += 1;
    }
    if installed.optimized {
        rebuild_walked(
            mutator,
            (&installed, return_address_of(walked.return_address)),
            callee,
            WalkedFor {
                refused: false,
                defers_blocks: false,
                exits: false,
            },
        );
    } else {
        write_baseline_frame(mutator, &installed, walked.call.program_counter, callee);
    }
}

/// Puts back what a refused call wrote over in the frame whose register 0
/// lies at `registers`, before the interpreter runs the send again: the call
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
    (address, call): (usize, &ReturnCall),
    registers: StackPosition,
) {
    let running = mutator.jit.running_at(installed, address);
    let instruction = running.code.instruction(call.program_counter as usize);
    let Some((argument_base, sources)) = instruction.argument_slots() else {
        return;
    };
    let offset = running
        .inlined
        .as_ref()
        .map_or(0, |inlined| inlined.scope().offset);
    let scope = registers.register(u32::from(offset));
    let past = usize::from(argument_base) + sources.len();
    for (slot, source) in (argument_base..).zip(sources) {
        if usize::from(*source) >= past {
            let bits = mutator.heap.walked_word(scope.register(u32::from(slot)));
            mutator
                .heap
                .set_walked_word(scope.register(u32::from(*source)), bits);
        }
    }
}

/// The registers of a frame of the installed body at `body` that the send
/// whose call returns to `address` placed its arguments on; `None` for a
/// call that places none on slots of its own.
pub(super) fn argument_slots_of(
    mutator: &Mutator<'_>,
    body: super::BodyIndex,
    address: usize,
) -> Option<std::ops::Range<u32>> {
    let call = mutator.jit.return_call(address)?;
    let installed = super::upgraded(mutator.jit.kept_body(body)?, body)?;
    let running = mutator.jit.running_at(&installed, address);
    let instruction = running.code.instruction(call.program_counter as usize);
    let (argument_base, sources) = instruction.argument_slots()?;
    let offset = running
        .inlined
        .as_ref()
        .map_or(0, |inlined| inlined.scope().offset);
    let first = u32::from(offset) + u32::from(argument_base);
    let count = u32::try_from(sources.len()).ok()?;
    Some(first..first + count)
}

/// The frame of baseline code a walk met, stopped at `program_counter`: the
/// one `callee` says machine code pushed, or the stretch's entry frame.
fn write_baseline_frame(
    mutator: &mut Mutator<'_>,
    installed: &Installed,
    program_counter: u32,
    callee: Option<Callee>,
) {
    let Some(callee) = callee else {
        stop_the_entry(mutator, program_counter);
        go_on_interpreted_if_given_up(mutator, installed);
        return;
    };
    let kept = Kept::by_record_of(mutator, callee.registers);
    let header = machine_frame(
        &mut mutator.heap,
        callee.registers.header(installed.code.argument_count),
        installed,
        program_counter,
        Some(callee.caller),
    );
    write_and_adopt(mutator, &header);
    kept.give_objects_back(mutator);
    let _ = kept.write_registers(mutator, callee.registers);
    go_on_interpreted_if_given_up(mutator, installed);
}

/// Has the frame of baseline code just written, the stack's topmost, go on
/// interpreted where its code was given up for a breakpoint
/// (`super::give_up_for_patches`).
fn go_on_interpreted_if_given_up(mutator: &mut Mutator<'_>, installed: &Installed) {
    if mutator.jit.bodies[installed.index as usize].given_up
        && let Some(written) = mutator.heap.top_activation()
    {
        mutator.heap.clear_compiled(written);
    }
}

/// What a frame of optimized code is rebuilt for.
#[derive(Clone, Copy)]
struct WalkedFor {
    /// Whether it runs a send again whose push was refused.
    refused: bool,
    /// Whether the blocks it holds stay unmade.
    defers_blocks: bool,
    /// Whether by the exit that ends its stretch, whose kind may send it back
    /// into its code or keep it out (`note_thrown_out`).
    exits: bool,
}

/// The frame of the copy of optimized code `installed` a walk met at
/// `address`, rebuilt: the one `callee` says machine code pushed, or the
/// stretch's entry frame.
/// Answers how many inlined scopes the frame stood for (`inlined_depth`), which
/// the depth count lacks unless a call inside one of them counted them.
fn rebuild_walked(
    mutator: &mut Mutator<'_>,
    (installed, address): (&Installed, usize),
    callee: Option<Callee>,
    WalkedFor {
        refused,
        defers_blocks,
        exits,
    }: WalkedFor,
) -> i64 {
    mutator.jit.statistics.optimized_frames_materialized += 1;
    let (copy, point) = description_at(mutator, installed, address, refused);
    let (frame, header) = match callee {
        None => {
            let Some(entry) = mutator.heap.top_activation() else {
                unreachable!("internal: machine code runs above its entry's frame");
            };
            (Heap::physical_frame_of(entry), FrameHeader::Waiting)
        }
        Some(callee) => (
            callee.registers.header(installed.code.argument_count),
            FrameHeader::Unwritten {
                caller: callee.caller,
            },
        ),
    };
    if exits {
        note_thrown_out(mutator, (installed, &copy), &point, frame);
    }
    let left = LeftFrame {
        frame,
        installed,
        copy: &copy,
        header,
        defers_blocks,
    };
    let _ = rebuild(mutator, &left, &point, None);
    let inlined = inlined_depth(&point);
    // A refused push counts against the copy, as any exit inside one of its
    // scopes does.
    let innermost = refused || point.result == ResultKind::None;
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
        if installed.optimized {
            let defers_blocks = defers_the_poll_s_blocks(mutator, kind, address);
            let inlined = rebuild_walked(
                mutator,
                (&installed, address),
                Some(callee),
                WalkedFor {
                    refused: false,
                    defers_blocks,
                    exits: true,
                },
            );
            // Its scopes are activations from here on, counted as the
            // interpreter's pushes count them. A call inside one counted
            // them already (`BodyAssembler::call_send`).
            mutator.heap.adjust_counted_depth(inlined);
        } else {
            write_baseline_frame(mutator, &installed, program_counter, Some(callee));
        }
    }
    let Some(activation) = mutator.heap.top_activation() else {
        unreachable!("internal: a walk leaves its innermost frame on the stack");
    };
    mutator.jit.walked = Some(activation);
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
    let address = return_address_of(mutator.jit.block.get(BlockWord::ExitCodeAddress.index()));
    let installed = mutator.jit.body_of(address)?;
    if !installed.optimized {
        return None;
    }
    let (copy, point) = description_at(mutator, &installed, address, false);
    let frame = Heap::physical_frame_of(entry);
    note_thrown_out(mutator, (&installed, &copy), &point, frame);
    let inlined = inlined_depth(&point);
    let left = LeftFrame {
        frame,
        installed: &installed,
        copy: &copy,
        header: if inlined > 0 {
            FrameHeader::Waiting
        } else {
            FrameHeader::Written
        },
        defers_blocks: defers_the_poll_s_blocks(mutator, kind, address),
    };
    let _ = rebuild(mutator, &left, &point, None);
    if inlined == 0 {
        return None;
    }
    mutator.heap.adjust_counted_depth(inlined);
    mutator.jit.statistics.optimized_frames_materialized += 1;
    mutator.jit.exited_physical = Some(entry);
    mutator.heap.top_activation()
}

/// Whether the exit `kind` at `address` is the light exit of a poll a
/// frame of optimized code may go back in at (`jit::StoppedAtPoll`): the
/// blocks its code eliminated that are live in the frame that left stay
/// unmade for the run loop, which makes them only if the frame does not go
/// back in (`jit::resumed_at_poll`). Every frame below it goes on in its
/// baseline code whatever the safepoint does, so that its blocks are made
/// at once.
fn defers_the_poll_s_blocks(mutator: &Mutator<'_>, kind: u64, address: usize) -> bool {
    kind == ExitKind::Safepoint as u64 && mutator.jit.poll_goes_back_in(address)
}

/// A word machine code handed over as an address.
pub(super) fn return_address_of(word: u64) -> usize {
    let Ok(address) = usize::try_from(word) else {
        unreachable!("internal: machine code's addresses fit the pointer width");
    };
    address
}

/// The divorce of the frame a compiled call pushed at `frame`, running
/// `installed`, code that reifies its frame, when the frame is reified, as
/// the pop of an interpreted one divorces it: at the return of one that
/// retains its registers (`leaves::divorce`), whose header names the program
/// counter of the last instruction that stored it, and where the cut pops
/// one, `stopped` at `program_counter` before it stored any (`jit::cut`).
/// The header is written as the walk writes it, its caller left out, which
/// no divorce reads, and the frame is read as the innermost meanwhile, since
/// a frame's words are read below the stack's top alone.
pub(crate) fn divorce_machine_frame(
    heap: &mut Heap<'_>,
    frame: PhysicalFrame,
    installed: &Installed,
    program_counter: u32,
    stopped: bool,
) {
    debug_assert!(
        installed.reifies,
        "internal: only code that reifies its frame has one to divorce"
    );
    let written = machine_frame(heap, frame, installed, program_counter, None);
    let activation = heap.write_machine_frame(&written);
    let extent = heap.stack_extent();
    heap.view_machine_frame(activation);
    if heap.activation_reified(activation).is_some() {
        if stopped {
            heap.mark_stopped_in_machine_code(activation, program_counter);
        }
        heap.divorce_at_machine_return(activation);
        // Nothing reads the frame once it is popped, so what a missed
        // divorce leaves is found here.
        debug_assert!(
            heap.activation_reified(activation).is_none(),
            "internal: a divorced frame is unreified"
        );
    }
    heap.restore_stack_extent(extent);
}
