//! The exit that materializes (`docs/design/execution.md`, "The exit
//! materializes"): a frame machine code pushed holds only the receiver and
//! the current class its call wrote, and its return address on the native
//! stack names the send it was pushed for. Before any exit reaches the run
//! loop, the exit stub walks those return addresses, outermost first, and
//! hands each to `materialize_frame`, which writes the header of the frame
//! the address lies in -- the stretch's entry frame, the one the run loop
//! entered machine code at, first -- and works out where the send's callee
//! lies; `materialize_innermost` then writes the innermost frame's, the one
//! the exit left, and makes every frame the stack's, so that each reads as
//! an interpreted frame word for word.
//!
//! A leaf that machine code calls from a frame it pushed reads that frame
//! alone (`leaf_frame`): the frame's header is written as the walk writes
//! it, and the stack lets it read as the innermost for the leaf's length.
//!
//! Every word written here is derived: a return address names its body and
//! send (`JitState::return_site`), the send its callee's place on its
//! argument slots, and the address inside the code an exit or a leaf call
//! hands over its body (`JitState::body_of`).
//!
//! A frame of optimized code stands for every scope its code inlines
//! where an address of it lies (`docs/design/execution.md`, "Inlining"):
//! each inlined scope lies where the interpreter's push would have laid
//! its activation, its registers and its receiver and current class the
//! code's, so the walk writes each scope's other header words in place,
//! outermost first, as it writes a pushed frame's (`materialize_scopes`),
//! and the frame stops at the send its outermost scope is inlined at.
//! Nothing is copied or rebuilt: every scope then reads as an interpreted
//! frame and goes on in its own baseline code or the interpreter. A leaf
//! called inside an inlined scope reads that scope alone.
//!
//! A block the code eliminated is made by the exit that finds it live,
//! in every frame of optimized code the walk passes, the innermost and
//! every one below it, once every frame is the stack's
//! (`materialize_blocks`): one closure per block per exit, its home's
//! activation reified for it, so that the home goes on in its body's twin,
//! and written into every register that holds the block and into the
//! header of the scope that runs it.

use std::rc::Rc;

use crate::Value;
use crate::bytecode::{CodeKind, CompiledCode, HEADER_REGISTERS};
use crate::heap::walk::{PhysicalFrame, StackPosition};
use crate::heap::{
    ActivationReference, ClassReference, CodeId, Heap, KeptForBlock, MachineFrame, MachineKind,
    ObjectReference, StackExtent, Word,
};
use crate::interpreter::Mutator;
use crate::mixin::MixinMethod;

use super::optimizing::allocate::Location;
use super::optimizing::graph::{ClassRecipe, ClassStart};
use super::optimizing::plan::EliminatedId;
use super::stubs::{BlockWord, ExitKind};
use super::{EliminatedBlock, InlinedAt, InlinedScope, Installed, JitState};

/// Where the exit's walk stands: the frame the next return address lies
/// in, which the previous one's send placed, and what the walk has
/// gathered so far. Rust's alone; machine code never reads it.
#[derive(Default)]
pub(crate) struct Walk {
    /// The last frame materialized, and where its register 0 lies.
    last: Option<(PhysicalFrame, StackPosition)>,
    /// Where the last frame's send places its callee.
    callee: Option<Callee>,
    /// The top, at or past every materialized frame's window.
    top: StackPosition,
    /// How many frames above the entry's the walk materialized.
    added: usize,
    /// The last frame materialized when its address lay in an inlined
    /// scope: the physical frame of the optimized copy, whose copy a
    /// refused push counts against (`JitState::exited_physical`).
    last_physical: Option<ActivationReference>,
    /// How many of the frames the walk materialized are inlined scopes'.
    inlined: usize,
    /// Each frame of optimized code the walk materialized at an interrupt
    /// point where a block its code eliminated is live: the frame, and
    /// the point, whose blocks are made once every frame is the stack's
    /// (`materialize_blocks`).
    blocks: Vec<BlocksAt>,
    /// The physical frame the last return address lay in: the frame a
    /// refused push leaves the innermost.
    last_physical_frame: Option<PhysicalFrame>,
}

/// What the exit's walk found on the native stack (`walk_exit`), Rust's
/// alone: the frames' return addresses below the innermost, each with
/// where its raw area begins and the call it returns to, found once
/// (`JitState::return_call`), outermost last; the innermost frame's raw
/// area, copied while it is there; and the `Float64`s the frames' raw
/// slots hold, each written boxed into its register once the frames are
/// the stack's (`materialize_floats`; `r[vm.machine.raw-area]`).
#[derive(Default)]
pub(crate) struct RawWalk {
    frames: Vec<(u64, u64, super::ReturnCall)>,
    innermost: Vec<u64>,
    floats: Vec<PendingFloat>,
    /// The frames of the activations of every scope the walk materialized,
    /// which `materialize_floats` clears of marks.
    scopes: Vec<PhysicalFrame>,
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

/// Notes that the exit threw `frame`, which ran `installed`
/// at the point `inlined`, out of its optimized code, where the exit is a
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
    installed: &Installed,
    inlined: Option<&InlinedAt>,
    frame: PhysicalFrame,
) {
    if !installed.optimized {
        return;
    }
    let kind = mutator.jit.block.get(BlockWord::ExitKind.index());
    if kind == ExitKind::Trap as u64 {
        note_trapped_out(mutator, installed, frame);
    } else if kind == ExitKind::EdenFull as u64 || mutator.heap.safepoint_requested() {
        note_out_for_a_collection(mutator, installed, inlined, frame);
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
    installed: &Installed,
    inlined: Option<&InlinedAt>,
    frame: PhysicalFrame,
) {
    let scopes = match inlined {
        Some(inlined) => inlined
            .chain()
            .iter()
            .rev()
            .map(
                |stopped| match &inlined.metadata.scopes[stopped.scope.0 as usize] {
                    Some(scope) => Rc::clone(&scope.code),
                    None => Rc::clone(&installed.code),
                },
            )
            .collect(),
        None => vec![Rc::clone(&installed.code)],
    };
    let thrown_out = ThrownOut { frame, scopes };
    let owed = OwedAfterExit::SwitchBack(thrown_out);
    mutator.jit.owed_after_exit.push(owed);
}

/// A `Float64` a raw slot holds for a register of a scope's activation:
/// the activation's frame, the register and the double's bits.
struct PendingFloat {
    frame: PhysicalFrame,
    register: u16,
    bits: u64,
    /// The physical frame and the raw slot: one value,
    /// however many registers it is bound to, which one word stands for
    /// (`r[vm.machine.float-shadow]`).
    raw_slot: (PhysicalFrame, u16),
    /// Whether the register's frame word holds the value's shadow unless
    /// it holds the mark (`Location::ShadowOrRawSlot`): the box is made
    /// only where it holds the mark.
    unless_shadow: bool,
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
    walk.floats.clear();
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

/// Records the `Float64` every raw slot the point `inlined` describes
/// holds for a register of its chain's scopes, the physical frame
/// `physical` and its register 0 at `register_base`, each double
/// read by `read` from its slot; `optimized` says whether the frame runs
/// optimized code.
fn record_raw_floats(
    mutator: &mut Mutator<'_>,
    (inlined, optimized): (Option<&InlinedAt>, bool),
    (physical, register_base): (PhysicalFrame, StackPosition),
    read: impl Fn(u16) -> u64,
) {
    let Some(inlined) = inlined else {
        // A frame of optimized code whose point no site describes may hold
        // a mark in a register no description names
        // (`Heap::clear_shadow_marks`). One of baseline code holds none in
        // a register it reads before writing it; a mark a popped optimized
        // callee left in its dead registers is nilled by the collector's
        // pre-pass and by a divorce's copy. An exit walks every compiled
        // frame of its stretch, so a baseline frame's registers are not
        // read through.
        if optimized && !mutator.jit.raw_walk.scopes.contains(&physical) {
            mutator.jit.raw_walk.scopes.push(physical);
        }
        return;
    };
    for stopped in inlined.chain() {
        let frame = match &inlined.metadata.scopes[stopped.scope.0 as usize] {
            Some(scope) => register_base
                .register(u32::from(stopped.offset))
                .header(scope.code.argument_count),
            None => physical,
        };
        // Every scope's activation is cleared of the marks no register's
        // description boxes away (`Heap::clear_shadow_marks`).
        if !mutator.jit.raw_walk.scopes.contains(&frame) {
            mutator.jit.raw_walk.scopes.push(frame);
        }
        for (register, location) in &stopped.locations {
            let (slot, unless_shadow) = match location {
                Location::RawSlot(slot) => (*slot, false),
                Location::ShadowOrRawSlot(slot) => (*slot, true),
                _ => continue,
            };
            mutator.jit.raw_walk.floats.push(PendingFloat {
                frame,
                register: *register,
                bits: read(slot),
                raw_slot: (physical, slot),
                unless_shadow,
            });
        }
    }
}

/// Writes every `Float64` the walk recorded into its register, boxed
/// where it is no `SmallFloat64` -- an allocation, as `MakeClosure`'s,
/// that runs no Newspeak code -- through the heap's store, once every
/// frame is the stack's and before any block the exit makes copies a
/// register (`r[vm.machine.raw-area]`).
///
/// One value is one `Float` in every register bound to it
/// (`r[vm.machine.float-shadow]`): the registers a raw slot of one frame
/// stands for take its shadow where a frame word of theirs holds it --
/// the very `Float` the program has seen -- and otherwise share one box.
fn materialize_floats(mutator: &mut Mutator<'_>) {
    let floats = std::mem::take(&mut mutator.jit.raw_walk.floats);
    let base_of = |mutator: &Mutator<'_>, float: &PendingFloat| {
        let activation = mutator.heap.machine_activation_at(float.frame);
        mutator.heap.activation_register_base(activation)
    };
    // Each raw slot's word: the register that holds it, once found.
    let mut words: Vec<((PhysicalFrame, u16), usize)> = Vec::new();
    for (index, float) in floats.iter().enumerate() {
        if float.unless_shadow
            && !words
                .iter()
                .any(|(raw_slot, _)| *raw_slot == float.raw_slot)
        {
            let bits = mutator
                .heap
                .frame_word_bits(base_of(mutator, float), float.register);
            // Nor is a word the pre-pass dropped before the frame went back
            // into its code: another register's may be the `Float`.
            if bits != Word::NO_SHADOW_BITS && bits != Word::DEAD_REGISTER_BITS {
                words.push((float.raw_slot, index));
            }
        }
    }
    let mut cleared: Vec<PhysicalFrame> = Vec::new();
    for (index, float) in floats.iter().enumerate() {
        if !cleared.contains(&float.frame) {
            cleared.push(float.frame);
        }
        let activation = mutator.heap.machine_activation_at(float.frame);
        let value = match words
            .iter()
            .find(|(raw_slot, _)| *raw_slot == float.raw_slot)
        {
            Some((_, holder)) if *holder == index => continue,
            Some((_, holder)) => {
                let holder = &floats[*holder];
                let holder_activation = mutator.heap.machine_activation_at(holder.frame);
                mutator
                    .heap
                    .walked_register(holder_activation, holder.register)
            }
            None => {
                words.push((float.raw_slot, index));
                mutator.new_float(f64::from_bits(float.bits))
            }
        };
        mutator
            .heap
            .set_walked_register(activation, float.register, value);
    }
    for frame in mutator.jit.raw_walk.scopes.drain(..).chain(cleared) {
        let activation = mutator.heap.machine_activation_at(frame);
        mutator.heap.clear_shadow_marks(activation);
    }
    mutator.jit.raw_walk.floats = floats;
    mutator.jit.raw_walk.floats.clear();
}

/// `materialize_floats` for one `Float64` of `bits` that `registers` of
/// `frame` are bound to, each holding its shadow
/// unless it holds the mark, on a stack where no exit runs.
#[cfg(all(test, debug_assertions))]
pub(crate) fn materialize_one_float(
    mutator: &mut Mutator<'_>,
    frame: PhysicalFrame,
    registers: &[u16],
    bits: u64,
) {
    debug_assert!(mutator.jit.raw_walk.floats.is_empty());
    mutator
        .jit
        .raw_walk
        .floats
        .extend(registers.iter().map(|register| PendingFloat {
            frame,
            register: *register,
            bits,
            raw_slot: (frame, 0),
            unless_shadow: true,
        }));
    materialize_floats(mutator);
}

/// A frame of optimized code stopped at an interrupt point that holds
/// blocks its code eliminated: the frame, where its register 0 lies, and
/// the point.
#[derive(Clone)]
pub(crate) struct BlocksAt {
    frame: PhysicalFrame,
    register_base: StackPosition,
    point: InlinedAt,
    /// Whether the frame lies below the innermost the exit leaves: a
    /// frame whose call the walk passed.
    below: bool,
}

impl Walk {
    /// Seeds the walk for a call from an interpreter's send (`jit::called`):
    /// the sender's frame `sender`, whose register 0 lies at
    /// `sender_registers`, stands
    /// as the last frame materialized, its send's callee placed on its
    /// slots from register `argument_base` -- `slots` of them -- the stack's
    /// top at `top`. So the callee is the walk's
    /// first frame, materialized as any compiled callee is, and the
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
        top: StackPosition,
    ) {
        let start = sender_registers.register(u32::from(argument_base));
        *self = Walk {
            last: Some((sender, sender_registers)),
            callee: Some(Callee {
                start,
                slots: u32::from(slots),
                caller: sender,
                top,
                by_machine_code: false,
            }),
            top,
            added: 0,
            last_physical: None,
            inlined: 0,
            blocks: Vec::new(),
            last_physical_frame: None,
        };
    }

    /// Forgets a seed no exit took, which a call that returned leaves
    /// behind (`jit::called`), field by field: assigning `Walk::default()`
    /// copied a partly written temporary, its `Option<Callee>`'s payload
    /// undefined, and read it back wider than it was written -- a
    /// store-forwarding stall on every call an interpreter's send made of
    /// machine code. The destructure names every field, so that a field
    /// added to the walk cannot be left out of the reset and carry one
    /// call's state into the next exit's walk.
    pub(crate) fn clear(&mut self) {
        let Walk {
            last,
            callee,
            top,
            added,
            last_physical,
            inlined,
            blocks,
            last_physical_frame,
        } = self;
        *last = None;
        *callee = None;
        *top = StackPosition::OUTERMOST;
        *added = 0;
        *last_physical = None;
        *inlined = 0;
        blocks.clear();
        *last_physical_frame = None;
    }
}

/// The callee a send places on its argument slots: where its first slot
/// lies, how many slots the send placed, its caller,
/// the top its push stood at, and whether a compiled send called it
/// rather than an interpreter's (`Walk::seed_call`). Its header lies past
/// as many arguments as its own code takes (`Callee::frame`) -- an
/// initializer a passed level decided takes none, whatever its invocation
/// placed -- but for a block's: a block an interpreter's send called lies
/// on the slots, its arguments the send's, and one a compiled send called
/// lies past them, where its closure stub placed it
/// (`targets::ClosureStub`), its arguments after the slots.
#[derive(Clone, Copy)]
struct Callee {
    start: StackPosition,
    slots: u32,
    caller: PhysicalFrame,
    top: StackPosition,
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
    caller: Option<(PhysicalFrame, StackPosition)>,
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
        caller,
    }
}

/// The header of `frame`, that of the inlined scope `scope` runs,
/// stopped at `program_counter`, whose caller is `caller`: a method's
/// frame, or a block's, as the interpreter's push of its method or its
/// closure would lay it -- the closure of a block the compile eliminated
/// made later, by the exit (`materialize_blocks`).
fn scope_frame(
    heap: &mut Heap<'_>,
    frame: PhysicalFrame,
    scope: &InlinedScope,
    program_counter: u32,
    caller: Option<(PhysicalFrame, StackPosition)>,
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
        caller,
    }
}

/// Writes the header of every inlined scope of the chain `inlined`
/// names, outermost first, above the physical frame `frame`, whose
/// register 0 is at `register_base` and which runs `physical`:
/// each the callee of the one below it, at the send it is inlined at, the
/// innermost at the point's own program counter, each with its current
/// class, which optimized code computes only before a frame node of the
/// scope. Answers the innermost's frame, its register 0 and its
/// body -- the physical frame's own for a point of its own scope, there
/// for the blocks it holds -- and records the point for its blocks, if it
/// holds any.
fn materialize_scopes(
    mutator: &mut Mutator<'_>,
    inlined: &InlinedAt,
    (register_base, frame, physical): (StackPosition, PhysicalFrame, &Rc<CompiledCode>),
    below: bool,
    walk: &mut Walk,
) -> (PhysicalFrame, StackPosition, Rc<CompiledCode>) {
    if inlined.holds_eliminated_blocks() {
        walk.blocks.push(BlocksAt {
            frame,
            register_base,
            point: inlined.clone(),
            below,
        });
    }
    let chain = inlined.chain();
    let mut caller = frame;
    let mut innermost = (frame, register_base, Rc::clone(physical));
    // Each scope's frame, by its `ScopeId`, the physical frame's
    // first, whose current class its call wrote.
    let mut headers: Vec<Option<PhysicalFrame>> = vec![None; inlined.metadata.scopes.len()];
    headers[0] = Some(frame);
    for stopped in chain.iter().rev().skip(1) {
        let scope = inlined.scope(stopped.scope);
        let scope_base = register_base.register(u32::from(stopped.offset));
        let scope_header = scope_base.header(scope.code.argument_count);
        // The class first: the header's guard and entered level, which the
        // frame's write records for a scope addressing its own slots, are
        // the current class's.
        headers[stopped.scope.0 as usize] = Some(scope_header);
        let class = scope_class(
            mutator,
            (scope_header, scope.code.argument_count),
            scope.class,
            &headers,
        );
        mutator.heap.set_walked_current_class(scope_header, class);
        let frame = scope_frame(
            &mut mutator.heap,
            scope_header,
            scope,
            stopped.program_counter,
            Some((caller, walk.top)),
        );
        let _ = mutator.heap.write_machine_frame(&frame);
        // The frame's write recorded the entered level of the class it
        // found in the header: the class written above, never one a
        // callee that ran on these slots left. No program compiled from
        // source inlines a scope addressing its own slots, so only this
        // says the order holds for an image's.
        #[cfg(debug_assertions)]
        if scope.code.addresses_own_slots {
            debug_assert_eq!(
                mutator.heap.walked_entered_level(scope_header),
                mutator
                    .heap
                    .class_application_index(class)
                    .unwrap_or(crate::heap::ApplicationIndex::UNREGISTERED),
                "internal: an inlined scope's entered level is its current class's"
            );
        }
        walk.top = walk.top.furthest(frame.window_end());
        walk.added += 1;
        walk.inlined += 1;
        caller = scope_header;
        innermost = (scope_header, scope_base, Rc::clone(&scope.code));
    }
    innermost
}

/// Drops every register of a scope of the chain `inlined` names that its
/// point does not list, in the frame of `physical` whose register 0 is at
/// `register_base`, `callee` where the frame of the callee it called
/// begins, if it called one: the code stored nothing there, so that the
/// word is whatever lay in it -- of a frame that ran on those slots before,
/// or a value the collector no longer kept current -- and becomes the word
/// the collector's pre-pass drops a register by, which every reader of the
/// frame knows (`Heap::activation_held`).
///
/// A register two scopes share is dropped where neither needs it: an
/// inlined scope's arguments lie on its sender's slots, and the point lists
/// one for the scope where either does. The body's own arguments are its
/// sender's slots likewise and stay as they are: the sender stored them,
/// and whether it still needs one this point does not say. A point no site
/// describes needs none of this: its frame is the body's own, whose words
/// its push and its own stores wrote.
fn drop_unlisted_registers(
    mutator: &mut Mutator<'_>,
    inlined: &InlinedAt,
    (register_base, physical): (StackPosition, &Rc<CompiledCode>),
    callee: Option<StackPosition>,
) {
    let mut above = callee;
    for stopped in inlined.chain() {
        let (code, inlined_scope) = match &inlined.metadata.scopes[stopped.scope.0 as usize] {
            Some(scope) => (&scope.code, true),
            None => (physical, false),
        };
        let base = register_base.register(u32::from(stopped.offset));
        let header = u32::from(code.argument_count);
        let first_above = header + u32::from(HEADER_REGISTERS);
        let count = u32::try_from(code.registers_above_header())
            .expect("internal: a body's registers are numbered in 16 bits");
        let arguments = 0..if inlined_scope { header } else { 0 };
        let end = base.registers_before(first_above + count, above);
        debug_assert!(
            stopped
                .locations
                .is_sorted_by_key(|(register, _)| *register),
            "internal: a point lists a scope's registers in their order"
        );
        let mut listed = stopped
            .locations
            .iter()
            .map(|(register, _)| u32::from(*register))
            .peekable();
        for register in arguments.chain(first_above..end) {
            while listed.next_if(|each| *each < register).is_some() {}
            if listed.next_if_eq(&register).is_none() {
                mutator.heap.drop_walked_register(base.register(register));
            }
        }
        above = Some(base);
    }
}

/// The current class of the inlined scope whose header the walk wrote in
/// `frame`, which takes `argument_count` arguments, as `recipe`
/// finds it -- as optimized code computes it before the scope's frame
/// nodes -- from its receiver or from the current class of a scope further
/// out, whose header `headers` holds by its `ScopeId`, written already.
///
/// A receiver that is a `Float64` the walk found in a raw slot is a
/// `Float`, whose box `materialize_floats` writes only once every frame is
/// the stack's: until then its word holds the mark or a word of no value
/// (`r[vm.machine.float-shadow]`), which no class is read from.
fn scope_class<'gc>(
    mutator: &Mutator<'gc>,
    (frame, argument_count): (PhysicalFrame, u16),
    recipe: ClassRecipe,
    headers: &[Option<PhysicalFrame>],
) -> ClassReference<'gc> {
    let receiver = Heap::receiver_register(argument_count);
    let start = match recipe.from {
        None if mutator
            .jit
            .raw_walk
            .floats
            .iter()
            .any(|float| float.frame == frame && float.register == receiver) =>
        {
            // Any `Float` has the class it has.
            Value::small_float(0.0)
        }
        None => mutator.heap.walked_receiver_and_current_class(frame).0,
        Some(source) => {
            let Some(source) = headers[source.0 as usize] else {
                unreachable!("internal: a scope's class source lies further out on its chain")
            };
            let (_, class) = mutator.heap.walked_receiver_and_current_class(source);
            let Some(class) = class else {
                unreachable!("internal: a scope further out has its current class")
            };
            Value::object(class)
        }
    };
    let mut class = match recipe.start {
        ClassStart::ClassOf => mutator.class_of(start),
        ClassStart::Class => start
            .as_object()
            .expect("internal: a class start is a class"),
    };
    for _ in 0..recipe.steps {
        class = mutator
            .heap
            .class_superclass(class)
            .expect("internal: the steps a send's lookup took lie within the chain");
    }
    class
}

/// The program counter a physical frame stops at, for an address at
/// `program_counter` of the innermost scope `inlined` names: the send its
/// outermost inlined scope is inlined at, or the address's own.
fn physical_program_counter(inlined: Option<&InlinedAt>, program_counter: u32) -> u32 {
    match inlined {
        Some(inlined) => {
            let Some(physical) = inlined.chain().last() else {
                unreachable!("internal: a point's chain ends at the body's own scope");
            };
            physical.program_counter
        }
        None => program_counter,
    }
}

/// How many inlined scopes the chain `inlined` names holds.
fn inlined_depth(inlined: &InlinedAt) -> i64 {
    i64::try_from(inlined.chain().len() - 1)
        .expect("internal: a chain is bounded by the plan's limits")
}

/// Where the call at `program_counter` of `code` places its callee's
/// first argument, the calling frame's register 0 at `register_base` --
/// on its argument slots, or above the window (`sends::call_slots`) --
/// and how many it places.
fn callee_of_call(
    code: &CompiledCode,
    program_counter: u32,
    register_base: StackPosition,
) -> (StackPosition, u32) {
    let Some(slots) = super::sends::call_slots(code, program_counter) else {
        unreachable!("internal: a compiled call's return address names a send or an initializer's");
    };
    (
        register_base.register(u32::from(slots.argument_base)),
        u32::from(slots.argument_count),
    )
}

/// `Leaf::MaterializeFrame`: the frame the return address
/// `return_address` lies in, stopped at the send whose call returns there,
/// written -- for the stretch's entry frame, which the run loop pushed or
/// resumed, its program counter and compiled bit alone; a called callee,
/// the first frame of a seeded walk (`Walk::seed_call`), whole -- and its
/// send's callee placed for the next.
pub(crate) fn materialize_frame(mutator: &mut Mutator<'_>) {
    let Some((return_address, raw_area, call)) = mutator.jit.raw_walk.frames.pop() else {
        unreachable!("internal: the stub materializes the frames its walk found");
    };
    let mut walk = std::mem::take(&mut mutator.jit.walk);
    let Some((installed, program_counter)) = mutator.jit.returned_into(call) else {
        unreachable!("internal: a compiled frame's return address lies in an installed body");
    };
    if installed.optimized {
        mutator.jit.statistics.optimized_frames_materialized += 1;
    }
    // The last frame's, which a refused push leaves the innermost.
    mutator.jit.walked_optimized = installed.optimized;
    let code = &installed.code;
    let inlined = inlined_at(mutator, &installed, return_address);
    let physical_counter = physical_program_counter(inlined.as_ref(), program_counter);
    let (frame, register_base, physical) = match walk.callee {
        None => {
            let Some(entry) = mutator.heap.top_activation() else {
                unreachable!("internal: machine code runs above its entry's frame");
            };
            mutator
                .heap
                .mark_stopped_in_machine_code(entry, physical_counter);
            walk.top = mutator.heap.activation_stack_top();
            let register_base =
                Heap::register_base_position(mutator.heap.activation_register_base(entry));
            (Heap::physical_frame_of(entry), register_base, entry)
        }
        Some(callee) => {
            let frame = callee.frame(code);
            let header = machine_frame(
                &mut mutator.heap,
                frame,
                &installed,
                physical_counter,
                Some((callee.caller, callee.top)),
            );
            let physical = mutator.heap.write_machine_frame(&header);
            walk.top = walk.top.furthest(header.window_end());
            walk.added += 1;
            (frame, frame.register_base(code.argument_count), physical)
        }
    };
    walk.last_physical_frame = Some(Heap::physical_frame_of(physical));
    note_thrown_out(
        mutator,
        &installed,
        inlined.as_ref(),
        Heap::physical_frame_of(physical),
    );
    record_raw_floats(
        mutator,
        (inlined.as_ref(), installed.optimized),
        (Heap::physical_frame_of(physical), register_base),
        |slot| {
            let address = raw_area + u64::from(slot) * WORD_BYTES;
            let Some(bits) = ns_memory::native_stack::machine_word(address) else {
                unreachable!("internal: a raw area lies on the native stack");
            };
            bits
        },
    );
    // A call made inside an inlined scope: its callee lies on that scope's
    // slots, and the call counted the scopes already (`BodyAssembler::call_send`).
    let (frame, register_base, code) = match &inlined {
        Some(inlined) => {
            walk.last_physical = inlined.inlines().then_some(physical);
            materialize_scopes(
                mutator,
                inlined,
                (register_base, frame, code),
                true,
                &mut walk,
            )
        }
        None => {
            walk.last_physical = None;
            (frame, register_base, Rc::clone(code))
        }
    };
    let (start, slots) = callee_of_call(&code, program_counter, register_base);
    if let Some(inlined) = &inlined {
        let physical =
            Heap::physical_frame_of(physical).register_base(installed.code.argument_count);
        drop_unlisted_registers(mutator, inlined, (physical, &installed.code), Some(start));
    }
    walk.last = Some((frame, register_base));
    walk.callee = Some(Callee {
        start,
        slots,
        caller: frame,
        top: walk.top,
        by_machine_code: true,
    });
    mutator.jit.walk = walk;
}

/// `Leaf::MaterializeInnermost`: the frame the exit left, the callee of
/// the last frame's send, written at `program_counter` running the body
/// `code_address` lies in -- unless the exit is a refused push, whose
/// callee was never pushed, so that the last frame is the innermost and
/// re-executes its send -- then every frame the walk wrote made the
/// stack's. The innermost frame's handle waits for the run loop in
/// `JitState::take_walked`.
pub(crate) fn materialize_innermost(
    mutator: &mut Mutator<'_>,
    code_address: u64,
    kind: u64,
    program_counter: u64,
) {
    let mut walk = std::mem::take(&mut mutator.jit.walk);
    let (Some(callee), Some((last, _))) = (walk.callee, walk.last) else {
        unreachable!("internal: the innermost frame of a walk lies above a materialized one");
    };
    let innermost = if kind == ExitKind::PushRefused as u64 {
        mutator.jit.exited_physical = walk.last_physical;
        // The last frame walked re-executes its send: the innermost.
        let last_walked = walk.last_physical_frame;
        if let Some(innermost) = walk
            .blocks
            .iter_mut()
            .find(|walked| Some(walked.frame) == last_walked)
        {
            innermost.below = false;
        }
        last
    } else {
        let Some(installed) = mutator.jit.body_of(return_address_of(code_address)) else {
            unreachable!("internal: an exit inside a compiled frame leaves an installed body");
        };
        let Ok(program_counter) = u32::try_from(program_counter) else {
            unreachable!("internal: an exit's program counter fits 32 bits");
        };
        if installed.optimized {
            mutator.jit.statistics.optimized_frames_materialized += 1;
        }
        mutator.jit.walked_optimized = installed.optimized;
        let inlined = inlined_at(mutator, &installed, code_address);
        let frame = callee.frame(&installed.code);
        let register_base = frame.register_base(installed.code.argument_count);
        let header = machine_frame(
            &mut mutator.heap,
            frame,
            &installed,
            physical_program_counter(inlined.as_ref(), program_counter),
            Some((callee.caller, callee.top)),
        );
        let physical = mutator.heap.write_machine_frame(&header);
        walk.top = walk.top.furthest(header.window_end());
        walk.added += 1;
        note_thrown_out(mutator, &installed, inlined.as_ref(), frame);
        record_innermost_floats(
            mutator,
            (inlined.as_ref(), installed.optimized),
            (frame, register_base),
        );
        match &inlined {
            // An exit inside an inlined scope: its scopes are activations
            // from here on, counted as the interpreter's pushes count them.
            Some(inlined) => {
                drop_unlisted_registers(mutator, inlined, (register_base, &installed.code), None);
                let (innermost, _, _) = materialize_scopes(
                    mutator,
                    inlined,
                    (register_base, frame, &installed.code),
                    false,
                    &mut walk,
                );
                mutator.heap.adjust_counted_depth(inlined_depth(inlined));
                if inlined.inlines() {
                    mutator.jit.exited_physical = Some(physical);
                }
                innermost
            }
            None => frame,
        }
    };
    mutator
        .heap
        .adopt_machine_frames(innermost, walk.top, walk.added);
    mutator.jit.statistics.materialized_frames += walk.added as u64;
    mutator.jit.statistics.inlined_frames_materialized += walk.inlined as u64;
    materialize_floats(mutator);
    // Every frame of optimized code the walk passed goes on in baseline
    // code or the interpreter from here, which read every register: the
    // blocks its code eliminated are made, in every frame, not only the
    // innermost -- but for the innermost's at a poll it may go back in at.
    defer_the_poll_s_blocks(mutator, kind, code_address, &mut walk.blocks);
    materialize_blocks(mutator, &walk.blocks);
    let Some(activation) = mutator.heap.top_activation() else {
        unreachable!("internal: a walk leaves its innermost frame on the stack");
    };
    mutator.jit.walked = Some(activation);
}

/// The inlined scopes the exit `block` describes left `entry`, the
/// stretch's entry frame, standing for, when its own optimized code exited
/// inside one with no compiled frame above it, which the exit stub walks
/// none of: each written as the walk writes it above its physical frame,
/// counted, and made the stack's, the entry stopped at the send its
/// outermost scope is inlined at. Answers the innermost, which the run
/// loop goes on at; `None` for any other exit, writing nothing but the
/// blocks the code eliminated, which an exit in its own scope makes in the
/// entry frame.
pub(crate) fn materialize_at_entry(
    mutator: &mut Mutator<'_>,
    entry: ActivationReference,
    kind: u64,
) -> Option<ActivationReference> {
    if kind == ExitKind::PushRefused as u64 {
        return None;
    }
    let address = mutator.jit.block.get(BlockWord::ExitCodeAddress.index());
    let installed = mutator.jit.body_of(return_address_of(address))?;
    let inlined = inlined_at(mutator, &installed, address);
    note_thrown_out(
        mutator,
        &installed,
        inlined.as_ref(),
        Heap::physical_frame_of(entry),
    );
    let Some(inlined) = inlined else {
        // An exit of optimized code at a point of its own scope that no
        // site describes: no register is boxed, but a mark may lie in a
        // register no description names (`Heap::clear_shadow_marks`).
        if installed.optimized {
            mutator.heap.clear_shadow_marks(entry);
        }
        return None;
    };
    let inlined = &inlined;
    let register_base = Heap::register_base_position(mutator.heap.activation_register_base(entry));
    record_innermost_floats(
        mutator,
        (Some(inlined), installed.optimized),
        (Heap::physical_frame_of(entry), register_base),
    );
    drop_unlisted_registers(mutator, inlined, (register_base, &installed.code), None);
    if !inlined.inlines() {
        materialize_floats(mutator);
        let mut blocks = vec![BlocksAt {
            frame: Heap::physical_frame_of(entry),
            register_base,
            point: inlined.clone(),
            below: false,
        }];
        defer_the_poll_s_blocks(mutator, kind, address, &mut blocks);
        materialize_blocks(mutator, &blocks);
        return None;
    }
    let program_counter = physical_program_counter(Some(inlined), 0);
    mutator
        .heap
        .mark_stopped_in_machine_code(entry, program_counter);
    let mut walk = Walk {
        top: mutator.heap.activation_stack_top(),
        ..Walk::default()
    };
    let (innermost, _, _) = materialize_scopes(
        mutator,
        inlined,
        (
            register_base,
            Heap::physical_frame_of(entry),
            &installed.code,
        ),
        false,
        &mut walk,
    );
    mutator.heap.adjust_counted_depth(inlined_depth(inlined));
    mutator
        .heap
        .adopt_machine_frames(innermost, walk.top, walk.added);
    mutator.jit.statistics.materialized_frames += walk.added as u64;
    mutator.jit.statistics.inlined_frames_materialized += walk.inlined as u64;
    mutator.jit.statistics.optimized_frames_materialized += 1;
    mutator.jit.exited_physical = Some(entry);
    materialize_floats(mutator);
    defer_the_poll_s_blocks(mutator, kind, address, &mut walk.blocks);
    materialize_blocks(mutator, &walk.blocks);
    mutator.heap.top_activation()
}

/// `record_raw_floats` for the frame the exit left, whose raw area the
/// walk copied (`walk_exit`).
fn record_innermost_floats(
    mutator: &mut Mutator<'_>,
    inlined: (Option<&InlinedAt>, bool),
    physical: (PhysicalFrame, StackPosition),
) {
    let innermost = std::mem::take(&mut mutator.jit.raw_walk.innermost);
    record_raw_floats(mutator, inlined, physical, |slot| {
        let Some(bits) = innermost.get(usize::from(slot)) else {
            unreachable!("internal: a raw slot lies in its frame's raw area");
        };
        *bits
    });
    mutator.jit.raw_walk.innermost = innermost;
}

/// The light exit of a poll a frame of optimized code may go back in at
/// (`jit::StoppedAtPoll`): the blocks its code eliminated that are live in
/// the frame that left, the one of `blocks` not below the innermost, are
/// taken out of `blocks` and left for the run loop, which makes them only
/// if the frame does not go back in (`jit::resumed_at_poll`). Every frame
/// below it goes on in its baseline code whatever the safepoint does, so
/// that its blocks are made now. Nothing for any other exit, `kind` and
/// `address` the exit's.
fn defer_the_poll_s_blocks(
    mutator: &mut Mutator<'_>,
    kind: u64,
    address: u64,
    blocks: &mut Vec<BlocksAt>,
) {
    debug_assert!(
        mutator.jit.deferred_blocks.is_none(),
        "internal: the last exit's deferred blocks were taken"
    );
    if kind != ExitKind::Safepoint as u64
        || !mutator.jit.poll_goes_back_in(return_address_of(address))
    {
        return;
    }
    if let Some(index) = blocks.iter().position(|stopped_at| !stopped_at.below) {
        mutator.jit.deferred_blocks = Some(blocks.remove(index));
    }
}

/// Makes the blocks optimized code eliminated that each of `points` holds
/// (`docs/design/execution.md`, "Closures, frames and non-local return in
/// inlined scopes"), once every frame the exit leaves is the stack's: for
/// each block live at a point one closure, over its home's activation --
/// reified, and so married to the activation in place, which goes on in
/// its body's twin -- with the values its home's registers hold, which the
/// compile kept unwritten since the block's `MakeClosure`; then that one
/// closure written into every register the point says holds the block, in
/// every scope, and made the activation's closure where a scope runs the
/// block, so that every place that holds the block holds one object, as
/// the interpreter's would. A block is made after any block its home's
/// activation runs, whose closure that activation's frame names, and any
/// its values are copied from. Allocates, as `MakeClosure` does, and
/// runs no Newspeak code.
pub(crate) fn materialize_blocks(mutator: &mut Mutator<'_>, points: &[BlocksAt]) {
    for stopped_at in points {
        let metadata = &stopped_at.point.metadata;
        let chain = stopped_at.point.chain();
        // Each scope of the chain's activation, by its `ScopeId`.
        let mut activations: Vec<Option<ActivationReference>> = vec![None; metadata.scopes.len()];
        for stopped in chain {
            let frame = match &metadata.scopes[stopped.scope.0 as usize] {
                Some(scope) => stopped_at
                    .register_base
                    .register(u32::from(stopped.offset))
                    .header(scope.code.argument_count),
                None => stopped_at.frame,
            };
            activations[stopped.scope.0 as usize] = Some(mutator.heap.machine_activation_at(frame));
        }
        let live = live_blocks(&stopped_at.point);
        let mut made: Vec<(EliminatedId, ObjectReference<'_>)> = Vec::new();
        while made.len() < live.len() {
            let waiting = |block: EliminatedId| {
                live.contains(&block) && !made.iter().any(|(each, _)| *each == block)
            };
            let Some(next) = live.iter().copied().find(|block| {
                let facts = &metadata.blocks[block.0 as usize];
                let home_runs = metadata.scopes[facts.home.0 as usize]
                    .as_ref()
                    .and_then(|scope| scope.block);
                let copied_holds = chain
                    .iter()
                    .filter(|stopped| stopped.scope == facts.home)
                    .flat_map(|stopped| &stopped.locations)
                    .filter(|(register, _)| facts.copied.contains(register))
                    .filter_map(|(_, location)| match location {
                        Location::EliminatedBlock(held) => Some(*held),
                        _ => None,
                    })
                    .any(waiting);
                waiting(*block) && !home_runs.is_some_and(waiting) && !copied_holds
            }) else {
                unreachable!("internal: an eliminated block's home and values are made first");
            };
            let facts = &metadata.blocks[next.0 as usize];
            let Some(home) = activations[facts.home.0 as usize] else {
                unreachable!("internal: a live block's home is a scope of the point's chain");
            };
            let closure = make_block(mutator, home, facts);
            made.push((next, closure));
            for stopped in chain {
                let Some(activation) = activations[stopped.scope.0 as usize] else {
                    continue;
                };
                let base = mutator.heap.activation_register_base(activation);
                for (register, location) in &stopped.locations {
                    if *location == Location::EliminatedBlock(next) {
                        mutator
                            .heap
                            .set_register(base, *register, Value::object(closure));
                    }
                }
                let runs = metadata.scopes[stopped.scope.0 as usize]
                    .as_ref()
                    .and_then(|scope| scope.block);
                if runs == Some(next) {
                    mutator
                        .heap
                        .set_closure_of_inlined_scope(activation, closure);
                }
            }
            mutator.jit.statistics.materialized_blocks += 1;
            #[cfg(test)]
            super::inlining_tests::record_block(
                mutator,
                (chain, &activations),
                (next, closure),
                home,
                stopped_at.below,
            );
        }
    }
}

/// The eliminated blocks live at `point`: held in a register, or run by a
/// scope of its chain.
fn live_blocks(point: &InlinedAt) -> Vec<EliminatedId> {
    let mut live: Vec<EliminatedId> = Vec::new();
    for stopped in point.chain() {
        let run = point.metadata.scopes[stopped.scope.0 as usize]
            .as_ref()
            .and_then(|scope| scope.block);
        let held = stopped
            .locations
            .iter()
            .filter_map(|(_, location)| match location {
                Location::EliminatedBlock(block) => Some(*block),
                _ => None,
            });
        for block in run.into_iter().chain(held) {
            if !live.contains(&block) {
                live.push(block);
            }
        }
    }
    live
}

/// The registers the blocks live at `stopped_at` captured of each home's
/// activation, while the exit has made none of them: the blocks a frame
/// waiting at a poll holds, or runs, hold their values nowhere else
/// (`Heap::keep_for_blocks`).
pub(crate) fn captured_of_the_home(stopped_at: &BlocksAt) -> Vec<KeptForBlock> {
    let metadata = &stopped_at.point.metadata;
    let chain = stopped_at.point.chain();
    live_blocks(&stopped_at.point)
        .into_iter()
        .map(|block| {
            let facts = &metadata.blocks[block.0 as usize];
            let home = match &metadata.scopes[facts.home.0 as usize] {
                Some(scope) => {
                    let Some(stopped) = chain.iter().find(|stopped| stopped.scope == facts.home)
                    else {
                        unreachable!(
                            "internal: a live block's home is a scope of the point's chain"
                        );
                    };
                    stopped_at
                        .register_base
                        .register(u32::from(stopped.offset))
                        .header(scope.code.argument_count)
                }
                None => stopped_at.frame,
            };
            KeptForBlock {
                home,
                registers: facts.copied.clone().into(),
            }
        })
        .collect()
}

/// The closure of the eliminated block `facts` describes, over `home`, the
/// activation of its home scope, as the interpreter's `MakeClosure` makes
/// it there (`vm::make_closure_into`).
fn make_block<'gc>(
    mutator: &mut Mutator<'gc>,
    home: ActivationReference,
    facts: &EliminatedBlock,
) -> ObjectReference<'gc> {
    let captured_frame = mutator.heap.reify(home);
    if facts.code.outer_reach > 0 {
        mutator.heap.retain_registers(home);
    }
    let feedback_base = mutator.heap.activation_feedback_base(home);
    let register_base = mutator.heap.activation_register_base(home);
    mutator.new_closure_from_registers(
        &facts.code,
        captured_frame,
        feedback_base,
        register_base,
        &facts.copied,
    )
}

/// The interrupt point of an inlined scope `address`, inside the body
/// `installed` describes, belongs to (`JitState::inlined_at`): asked of
/// optimized code alone.
fn inlined_at(mutator: &Mutator<'_>, installed: &Installed, address: u64) -> Option<InlinedAt> {
    if !installed.optimized {
        return None;
    }
    mutator.jit.inlined_at(return_address_of(address))
}

/// A word machine code handed over as an address.
fn return_address_of(word: u64) -> usize {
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
/// `Operand::CodeAddress` handed over (`JitState::body_at_code_address`)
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
    leaf_frame_found(
        mutator,
        (frame_address, code_address, program_counter),
        JitState::body_at_code_address,
    )
}

/// `leaf_frame` for the sending frame of the call that returns to
/// `return_address`, whose register 0 is at `sender_address`, stopped at
/// the send at `program_counter`: what a leaf a send's stub calls reads.
pub(crate) fn sender_leaf_frame(
    mutator: &mut Mutator<'_>,
    sender_address: u64,
    return_address: u64,
    program_counter: u32,
) -> LeafFrame {
    leaf_frame_found(
        mutator,
        (sender_address, return_address, program_counter),
        JitState::body_of,
    )
}

/// `leaf_frame` with the body the address lies in found by `body_of`.
/// Inline into both, so that each finds its body its own way without a
/// call through a pointer.
#[inline(always)]
fn leaf_frame_found(
    mutator: &mut Mutator<'_>,
    (frame_address, code_address, program_counter): (u64, u64, u32),
    body_of: fn(&JitState, usize) -> Option<Installed>,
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
    let Some(installed) = body_of(&mutator.jit, return_address_of(code_address)) else {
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
    #[cfg(test)]
    let in_a_scope = inlined.is_some();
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
    #[cfg(test)]
    super::inlining_tests::record_leaf(mutator, activation, in_a_scope);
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
    let scope = inlined.scope(inlined.chain()[0].scope);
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
