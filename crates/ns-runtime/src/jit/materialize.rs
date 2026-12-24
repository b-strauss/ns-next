//! The exit that materializes (`docs/design/execution.md`, "The exit
//! materializes"): a frame machine code pushed holds only the receiver and
//! the current class its call wrote, and its return address on the native
//! stack names the send it was pushed for. Before any exit reaches the run
//! loop, the exit stub walks those return addresses, outermost first, and
//! hands each to `materialize_frame`, which writes the frame the address
//! lies in -- the stretch's entry frame, the one the run loop entered
//! machine code at, first -- and works out where the send's callee lies;
//! `materialize_innermost` then writes the innermost frame, the one the
//! exit left. Each is the stack's as soon as it is written, so that each
//! reads as an interpreted frame word for word.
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
//! A leaf that runs in a frame machine code pushed reads that frame
//! alone (`leaf_frame`): the frame's header is written as the walk writes
//! it, and the stack lets it read as the innermost for the leaf's length.
//! Inside an inlined scope it reads that scope alone. Most leaves run in
//! none and are handed their values; the one fact a leaf that decides a
//! send still finds in the sender's frame is its current class
//! (`current_class_at`).
//!
//! Every word written here is derived: a return address names its body and
//! send (`JitState::return_site`), the send its callee's place on its
//! argument slots, and the address inside the code an exit or a leaf call
//! hands over its body (`JitState::body_of`).

use std::rc::Rc;

use crate::Value;

use crate::bytecode::{CodeKind, CompiledCode, HEADER_REGISTERS};
use crate::heap::walk::{PhysicalFrame, StackPosition};
use crate::heap::{
    ActivationReference, ClassReference, CodeId, Heap, Immediate, KeptForBlock, MachineFrame,
    MachineKind, NewClosure, StackExtent, Word,
};
use crate::interpreter::Mutator;
use crate::mixin::MixinMethod;
use crate::types::BuiltinClass;

use super::optimizing::description::{DescribedPlace, FrameSlot, Point, ResultKind, VirtualObject};
use super::optimizing::graph::{ClassRecipe, ClassStart};
use super::stubs::{BlockWord, ExitKind, SavedRegisters};
use super::{InlinedAt, InlinedScope, Installed, OptimizedMetadata, Resumption, RunningCode};

/// Where the exit's walk stands: where the last frame's send placed its
/// callee, in which the next return address lies. Rust's alone; machine
/// code never reads it.
#[derive(Default)]
pub(crate) struct Walk {
    callee: Option<Callee>,
}

/// What the exit's walk found on the native stack (`walk_exit`), Rust's
/// alone: the frames' return addresses below the innermost, each with
/// where its raw area begins and the call it returns to, found once
/// (`JitState::return_call`), outermost last; and the innermost frame's
/// raw area, copied while it is there (`r[vm.machine.raw-area]`).
#[derive(Default)]
pub(crate) struct RawWalk {
    frames: Vec<(u64, u64, super::ReturnCall)>,
    innermost: Vec<u64>,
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
/// the installation of the copy it ran, an optimized twin's its copy's
/// (`jit::mark_trapped_frames`).
pub(crate) struct TrappedOut {
    pub(crate) frame: PhysicalFrame,
    pub(crate) installation: u64,
}

/// Notes that the exit threw `frame`, which ran `installed`, a copy of
/// optimized code, at `point`, out of its optimized code, where the exit is a
/// trap or a collection's: made with a safepoint requested, or by an
/// allocation that found eden full, which requests one as it runs again,
/// and never a trap, which failed whether a collection is due or not. A
/// collection's says nothing against the code, so that the frame is sent
/// back at once. Any other sends it nowhere. After a trap, going straight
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
    } else if kind == ExitKind::EdenFull as u64 || mutator.heap.safepoint_requested() {
        note_out_for_a_collection(mutator, (installed, copy), point, frame);
    }
}

/// `note_thrown_out` for a trap.
#[cold]
fn note_trapped_out(mutator: &mut Mutator<'_>, installed: &Installed, frame: PhysicalFrame) {
    let body = &mutator.jit.bodies[installed.index as usize];
    let copy = match body.twin_of_copy {
        Some(copy) => &mutator.jit.bodies[copy as usize],
        None => body,
    };
    let installation = copy.installation;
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

/// `Leaf::WalkExit`: the walk of an exit that left at `stack_pointer` --
/// the exiting frame's raw area, if it has one, begins there -- with
/// `kind_word`, the exit's kind and above it the raw area's words
/// (`macro_assembler::exit_kind_word`), which the stub wrote without them
/// into the block. Copies the innermost raw area, and finds, from the
/// innermost frame's return address down to the frame the entry stub
/// called, each frame's return address and where its raw area begins, the
/// next one up lying above it. Answers 0 when the entry stub's frame
/// exited with nothing above it, which the run loop pushed and so is the
/// interpreter's already; otherwise one past the frames found, which the
/// stub has materialized one by one (`materialize_frame`) before the
/// innermost.
pub(crate) fn walk_exit(mutator: &mut Mutator<'_>, stack_pointer: u64, kind_word: u64) -> u64 {
    let raw_words = kind_word >> super::macro_assembler::RAW_WORDS_SHIFT;
    let block = &mutator.jit.block;
    let saved = block.get(BlockWord::SavedStackPointer.index());
    let entered_by_call = block.get(BlockWord::EnteredByCall.index()) != 0;
    let word = |address: u64| {
        let Some(word) = ns_memory::native_stack::machine_word(address) else {
            unreachable!("internal: a compiled frame's words lie on the native stack");
        };
        word
    };
    let walk = &mut mutator.jit.raw_walk;
    walk.frames.clear();
    walk.innermost = (0..raw_words)
        .map(|slot| word(stack_pointer + slot * WORD_BYTES))
        .collect();
    let slot_bytes = return_address_bytes();
    let mut cursor = stack_pointer + raw_words * WORD_BYTES;
    while cursor + slot_bytes != saved {
        assert!(
            cursor + slot_bytes < saved,
            "internal: the walk stays below the entry's return address"
        );
        let return_address = word(cursor);
        // The call is found once a frame, here, and handed on to its
        // materialization: an exit walks every compiled frame of its
        // stretch.
        let Some((call, caller_raw_words)) =
            mutator.jit.return_call(return_address_of(return_address))
        else {
            unreachable!("internal: a compiled frame's return address lies in an installed body");
        };
        let raw_area = cursor + slot_bytes;
        mutator
            .jit
            .raw_walk
            .frames
            .push((return_address, raw_area, call));
        cursor = raw_area + u64::from(caller_raw_words) * WORD_BYTES;
    }
    let frames = mutator.jit.raw_walk.frames.len() as u64;
    if frames == 0 && !entered_by_call {
        return 0;
    }
    frames + 1
}

/// The bytes of a word of a raw area.
const WORD_BYTES: u64 = 8;

/// The bytes of a return address on the native stack, the host
/// convention's stack slot.
fn return_address_bytes() -> u64 {
    crate::reach::record(crate::reach::Reach::Platform);
    u64::from(
        super::macro_assembler::Abi::host()
            .stack_slot_bytes()
            .unsigned_abs(),
    )
}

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
    /// The words of its raw area, the first slot's first.
    pub(crate) raw_area: &'left [u64],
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
struct Places<'left> {
    register_base: StackPosition,
    raw_area: &'left [u64],
    doubles: Doubles,
}

impl Places<'_> {
    fn read(&mut self, mutator: &Mutator<'_>, place: DescribedPlace) -> Held {
        let word = |slot: FrameSlot| {
            let slot = self.register_base.register(u32::from(slot.0));
            mutator.heap.walked_word(slot)
        };
        let raw = |slot: u16| {
            let Some(bits) = self.raw_area.get(usize::from(slot)) else {
                unreachable!("internal: a raw slot lies in its frame's raw area");
            };
            (DoubleAt::Slot(slot), *bits)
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
/// laid from the call's arguments on, whose frame no word is written into.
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
        raw_area: left.raw_area,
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
    let found = |held: Held| match held {
        Held::Word(bits) => Found::Word(bits),
        Held::Double(number) => Found::Word(boxes[number]),
        Held::Block(number) => Found::Block(number),
    };
    let innermost = write_headers(mutator, left, &scopes, found);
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
    written.sort_unstable();
    let innermost_scope = &scopes[0];
    let callee_from = (point.result != ResultKind::None && result.is_none()).then(|| {
        let (start, _) = callee_of_call(
            innermost_scope.code,
            innermost_scope.program_counter,
            innermost_scope.offset,
        );
        start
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
        make_blocks(mutator, &blocks, callee_from.is_some());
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

/// Writes the header of each of `scopes`, outermost first, above that of
/// the frame `left` itself, each at the program counter it stopped at and
/// with its receiver and the closure it runs as `found` says, an inlined
/// one's current class found, which optimized code computes only before a
/// frame node of the scope; and makes each the stack's. Answers the
/// innermost.
fn write_headers(
    mutator: &mut Mutator<'_>,
    left: &LeftFrame<'_>,
    scopes: &[ScopeRead<'_>],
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
        let class = scope_class(mutator, classed, inlined.class, &classes);
        classes.push((scope.number, class));
        mutator.heap.set_walked_current_class(frame, class);
        let header = MachineFrame {
            // The description says which word notes it, read before any was
            // written.
            notes_retained: false,
            ..scope_frame(
                &mut mutator.heap,
                frame,
                inlined,
                scope.program_counter,
                Some(caller),
            )
        };
        let activation = write_and_adopt(mutator, &header);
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
    code_id: CodeId,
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
    /// each one's values and `home_frame` a scope's frame. A block only a
    /// register its frame does not keep would hold is not among them: no
    /// one could ever reach it.
    fn needed(
        self,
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
                UnmadeBlock {
                    code_id: block.code_id,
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
        let Some(code) = mutator.heap.code(block.code_id) else {
            unreachable!("internal: a copy keeps the bodies of its blocks named");
        };
        let captured_frame = mutator.heap.reify(home);
        if code.outer_reach > 0 {
            mutator.heap.retain_registers(home);
        }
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
    /// the sender's frame `sender`, whose register 0 lies at
    /// `sender_registers`, its send's callee placed on its slots from
    /// register `argument_base` -- `slots` of them. So the callee is the
    /// walk's first frame, materialized as any compiled callee is, and the
    /// sender, interpreted and stopped at its send already, its caller; a
    /// refused call leaves the sender the innermost frame, with nothing
    /// added. An entry at a push leaves the walk unseeded, starting at the
    /// entry's frame.
    pub(crate) fn seed_call(
        &mut self,
        sender: PhysicalFrame,
        sender_registers: StackPosition,
        argument_base: u16,
        slots: u16,
    ) {
        self.callee = Some(Callee {
            start: sender_registers.register(u32::from(argument_base)),
            slots: u32::from(slots),
            caller: sender,
            by_machine_code: false,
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

/// The callee a send places on its argument slots: where its first slot
/// lies, how many slots the send placed, its caller, and whether a
/// compiled send called it rather than an interpreter's (`Walk::seed_call`).
/// Its header lies past as many arguments as its own code takes
/// (`Callee::frame`) -- an initializer a passed level decided takes none,
/// whatever its invocation placed -- but for a block's: a block an
/// interpreter's send called lies on the slots, its arguments the send's, and
/// one a compiled send called lies past them, where its closure stub placed it
/// (`targets::ClosureStub`), its arguments after the slots.
#[derive(Clone, Copy)]
struct Callee {
    start: StackPosition,
    slots: u32,
    caller: PhysicalFrame,
    by_machine_code: bool,
}

impl Callee {
    /// Its frame, for a callee running `code`.
    fn frame(self, code: &CompiledCode) -> PhysicalFrame {
        match code.kind {
            CodeKind::Block if self.by_machine_code => {
                self.start.register(self.slots).header(code.argument_count)
            }
            CodeKind::Block => self.start.register(self.slots).header(0),
            _ => self.start.header(code.argument_count),
        }
    }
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
        raw_words: _,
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
    caller: Option<PhysicalFrame>,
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
        feedback_base: scope.feedback_base,
        register_count: scope.code.registers_above_header(),
        addresses_own_slots: scope.code.addresses_own_slots,
        reifies: false,
        inlined: true,
        notes_retained: scope.notes_retained,
        caller: pushed_by(heap, caller),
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
/// is making, its register 0 at `register_zero`: what the decision of a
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
    return_address: u64,
    register_zero: u64,
) -> Option<ClassReference<'gc>> {
    let Some(register_zero) = mutator.heap.position_of_machine_address(register_zero) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    let Some(inlined) = &running.inlined else {
        let header = register_zero.header(running.code.argument_count);
        return mutator.heap.walked_current_class(header);
    };
    let offset = u32::from(inlined.scope().offset);
    let Some(register_base) = register_zero.base_of_register(offset) else {
        unreachable!("internal: a scope's registers lie in its physical frame");
    };
    let (copy, point) =
        description_at(mutator, installed, return_address_of(return_address), false);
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

/// The register of the calling frame the call at `program_counter` of
/// `code` places its callee's first argument at, counted from `offset`, the
/// number of that frame's register 0 -- on its argument slots, or above the
/// window (`sends::call_slots`) -- and how many it places.
fn callee_of_call(code: &CompiledCode, program_counter: u32, offset: u16) -> (u16, u32) {
    let Some(slots) = super::sends::call_slots(code, program_counter) else {
        unreachable!("internal: a compiled call's return address names a send or an initializer's");
    };
    (
        offset + slots.argument_base,
        u32::from(slots.argument_count),
    )
}

/// `Leaf::MaterializeFrame`: the frame the return address
/// `return_address` lies in, stopped at the send whose call returns there,
/// written -- for the stretch's entry frame, which the run loop pushed or
/// resumed, its program counter and compiled bit alone; a called callee,
/// the first frame of a seeded walk (`Walk::seed_call`), whole; and
/// one of optimized code rebuilt (`rebuild`) -- and its send's callee placed
/// for the next. The last frame of a walk whose exit is a refused push,
/// whose callee was never pushed, runs its send again: it is the
/// innermost, and `materialize_innermost` finds nothing above it.
pub(crate) fn materialize_frame(mutator: &mut Mutator<'_>) {
    let Some((return_address, raw_area, call)) = mutator.jit.raw_walk.frames.pop() else {
        unreachable!("internal: the stub materializes the frames its walk found");
    };
    let Some((installed, program_counter)) = mutator.jit.returned_into(call) else {
        unreachable!("internal: a compiled frame's return address lies in an installed body");
    };
    // The last frame's, which a refused push leaves the innermost.
    mutator.jit.walked_optimized = installed.optimized;
    let refused = mutator.jit.raw_walk.frames.is_empty()
        && mutator.jit.block.get(BlockWord::ExitKind.index()) == ExitKind::PushRefused as u64;
    let callee = mutator.jit.walk.callee.take();
    if installed.optimized {
        let raw_area: Vec<u64> = (0..u64::from(installed.raw_words))
            .map(|slot| {
                let address = raw_area + slot * WORD_BYTES;
                let Some(bits) = ns_memory::native_stack::machine_word(address) else {
                    unreachable!("internal: a raw area lies on the native stack");
                };
                bits
            })
            .collect();
        rebuild_walked(
            mutator,
            (&installed, return_address_of(return_address)),
            callee,
            &raw_area,
            (refused, false),
        );
    } else {
        write_baseline_frame(mutator, &installed, program_counter, callee);
    }
    if refused {
        return;
    }
    let Some(sender) = mutator.heap.top_activation() else {
        unreachable!("internal: the frame just written is the stack's");
    };
    let code = mutator.heap.activation_code(sender);
    let (start, slots) = callee_of_call(&code, program_counter, 0);
    let register_base = Heap::register_base_position(mutator.heap.activation_register_base(sender));
    mutator.jit.walk.callee = Some(Callee {
        start: register_base.register(u32::from(start)),
        slots,
        caller: Heap::physical_frame_of(sender),
        by_machine_code: true,
    });
}

/// The frame of baseline code a walk met, stopped at `program_counter`: the
/// callee `callee` places, or the stretch's entry frame.
fn write_baseline_frame(
    mutator: &mut Mutator<'_>,
    installed: &Installed,
    program_counter: u32,
    callee: Option<Callee>,
) {
    let Some(callee) = callee else {
        stop_the_entry(mutator, program_counter);
        return;
    };
    let header = machine_frame(
        &mut mutator.heap,
        callee.frame(&installed.code),
        installed,
        program_counter,
        Some(callee.caller),
    );
    write_and_adopt(mutator, &header);
}

/// The frame of the copy of optimized code `installed` a walk met at
/// `address`, rebuilt, its raw area `raw_area`: the callee `callee` places,
/// or the stretch's entry frame. `refused` says whether it runs a send again
/// whose push was refused, `defers_blocks` whether the blocks it holds stay
/// unmade. Answers how many inlined scopes the frame stood for
/// (`inlined_depth`), which the depth count lacks unless a call inside one
/// of them counted them.
fn rebuild_walked(
    mutator: &mut Mutator<'_>,
    (installed, address): (&Installed, usize),
    callee: Option<Callee>,
    raw_area: &[u64],
    (refused, defers_blocks): (bool, bool),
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
            callee.frame(&installed.code),
            FrameHeader::Unwritten {
                caller: callee.caller,
            },
        ),
    };
    note_thrown_out(mutator, (installed, &copy), &point, frame);
    let left = LeftFrame {
        frame,
        installed,
        copy: &copy,
        header,
        raw_area,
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
/// `code_address` lies in -- unless the exit is a refused push, whose
/// callee was never pushed, so that the last frame is the innermost and
/// re-executes its send. The innermost frame's handle waits for the run
/// loop in `JitState::take_walked`.
pub(crate) fn materialize_innermost(
    mutator: &mut Mutator<'_>,
    code_address: u64,
    kind: u64,
    program_counter: u64,
) {
    let callee = mutator.jit.walk.callee.take();
    if kind != ExitKind::PushRefused as u64 {
        let Some(callee) = callee else {
            unreachable!("internal: the innermost frame of a walk lies above a materialized one");
        };
        let address = return_address_of(code_address);
        let Some(installed) = mutator.jit.body_of(address) else {
            unreachable!("internal: an exit inside a compiled frame leaves an installed body");
        };
        let Ok(program_counter) = u32::try_from(program_counter) else {
            unreachable!("internal: an exit's program counter fits 32 bits");
        };
        mutator.jit.walked_optimized = installed.optimized;
        if installed.optimized {
            let raw_area = std::mem::take(&mut mutator.jit.raw_walk.innermost);
            let defers_blocks = defers_the_poll_s_blocks(mutator, kind, address);
            let inlined = rebuild_walked(
                mutator,
                (&installed, address),
                Some(callee),
                &raw_area,
                (false, defers_blocks),
            );
            // Its scopes are activations from here on, counted as the
            // interpreter's pushes count them. A call inside one counted
            // them already (`BodyAssembler::call_send`).
            mutator.heap.adjust_counted_depth(inlined);
            mutator.jit.raw_walk.innermost = raw_area;
        } else {
            write_baseline_frame(mutator, &installed, program_counter, Some(callee));
        }
    }
    let Some(activation) = mutator.heap.top_activation() else {
        unreachable!("internal: a walk leaves its innermost frame on the stack");
    };
    mutator.jit.walked = Some(activation);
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
    let raw_area = std::mem::take(&mut mutator.jit.raw_walk.innermost);
    let left = LeftFrame {
        frame,
        installed: &installed,
        copy: &copy,
        header: if inlined > 0 {
            FrameHeader::Waiting
        } else {
            FrameHeader::Written
        },
        raw_area: &raw_area,
        defers_blocks: defers_the_poll_s_blocks(mutator, kind, address),
    };
    let _ = rebuild(mutator, &left, &point, None);
    mutator.jit.raw_walk.innermost = raw_area;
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

/// The frame a leaf runs in, and how the stack is to be put back after it.
pub(crate) struct LeafFrame {
    pub(crate) activation: ActivationReference,
    /// The stack's top and innermost frame while machine code ran, when the
    /// frame is one machine code pushed, which reads as the innermost only
    /// for the leaf's length.
    restore: Option<StackExtent>,
    /// Whether the frame is one machine code pushed that runs its body's
    /// lean code, which no leaf may reify (`release_leaf_frame`).
    #[cfg(debug_assertions)]
    unreified: bool,
}

/// The frame whose register 0 machine code holds at `frame_address`,
/// running the body `code_address` lies in -- an address a leaf call's
/// `LeafArgument::CodeAddress` handed over (`JitState::body_at_code_address`)
/// -- stopped at `program_counter`, as a leaf it calls reads it: the
/// stretch's entry frame as it is, a frame machine code pushed with its
/// header written as the walk writes it, its caller left out, which no
/// leaf reads -- a callee an interpreter's send called among them, whose
/// sender, the innermost frame of the stack, runs no machine code.
/// `release_leaf_frame` puts the stack back.
pub(crate) fn leaf_frame(
    mutator: &mut Mutator<'_>,
    frame_address: u64,
    code_address: u64,
    program_counter: u32,
) -> LeafFrame {
    let Some(entry) = mutator.heap.top_activation() else {
        unreachable!("internal: machine code runs above its entry's frame");
    };
    let entry_base = Heap::register_base_position(mutator.heap.activation_register_base(entry));
    let Some(register_base) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    if register_base == entry_base {
        return LeafFrame {
            activation: entry,
            restore: None,
            #[cfg(debug_assertions)]
            unreified: false,
        };
    }
    let Some(installed) = mutator
        .jit
        .body_at_code_address(return_address_of(code_address))
    else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    // Inside an inlined scope the frame register stands at the scope's
    // register 0: the leaf runs in the scope's frame.
    let inlined = if installed.described {
        inlined_leaf_frame(
            mutator,
            installed.index,
            code_address,
            register_base,
            program_counter,
        )
    } else {
        None
    };
    let frame = match inlined {
        Some(frame) => frame,
        None => machine_frame(
            &mut mutator.heap,
            register_base.header(installed.code.argument_count),
            &installed,
            program_counter,
            None,
        ),
    };
    let activation = mutator.heap.write_machine_frame(&frame);
    let restore = Some(mutator.heap.stack_extent());
    mutator.heap.view_machine_frame(activation);
    LeafFrame {
        activation,
        restore,
        #[cfg(debug_assertions)]
        unreified: !frame.reifies,
    }
}

/// The header of the frame of the innermost scope of optimized code the
/// address `code_address` lies in, whose register 0 is at
/// `register_base`, as a leaf called there reads it, looked up in the
/// metadata of the installed body at `body`; `None` for an
/// address in the body's own scope. Out of line: only optimized code
/// calls it.
#[inline(never)]
fn inlined_leaf_frame(
    mutator: &mut Mutator<'_>,
    body: u32,
    code_address: u64,
    register_base: StackPosition,
    program_counter: u32,
) -> Option<MachineFrame> {
    let inlined = mutator
        .jit
        .inlined_in(body, return_address_of(code_address))
        .filter(InlinedAt::inlines)?;
    let scope = inlined.scope();
    Some(scope_frame(
        &mut mutator.heap,
        register_base.header(scope.code.argument_count),
        scope,
        program_counter,
        None,
    ))
}

/// Puts the stack back after a leaf ran in `frame`. A debug build first
/// holds the leaf to having reified no frame machine code pushed that runs
/// its body's lean code: a lean body's frame is never reified, since its
/// code keeps no reified word and its return divorces nothing
/// (`MachineFrame::reifies`), so its frame object would stay married to an
/// offset popped under it.
pub(crate) fn release_leaf_frame(mutator: &mut Mutator<'_>, frame: LeafFrame) {
    #[cfg(debug_assertions)]
    assert!(
        !frame.unreified || mutator.heap.activation_reified(frame.activation).is_none(),
        "internal: a leaf reified a frame running lean code"
    );
    if let Some(extent) = frame.restore {
        mutator.heap.restore_stack_extent(extent);
    }
}
