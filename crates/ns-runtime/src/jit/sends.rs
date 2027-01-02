//! A send in machine code, and what a compiled call enters and leaves
//! through (`docs/design/execution.md`, "Sends in machine code"): the
//! call through a site's cell, the callee's prologue -- its machine entry,
//! the push's checks and the words of its frame the push writes -- and the
//! return by `ret`. Only a body's lean code has a prologue: its twin is
//! entered by a transfer and by a resumption alone
//! (`baseline::BodyCopy`).
//!
//! In baseline code every value stays in its frame register across a send, so
//! its frame's registers are the interpreter's at every send, and the callee
//! lies on the send's argument slots as the interpreter's push lays it.
//! Optimized code has those slots at the end of its frame (`callee_slot`). The
//! callee's arguments are the slots, its header follows them, and the call
//! writes the header's receiver and current class, which nothing can
//! derive later, and the callee's prologue the guard and the entered
//! level of code that addresses its own slots, which its own-slot
//! instructions update. Every other header word is written when an exit
//! materializes the frame (`jit::materialize`).

use ns_assembler::{Condition, Label, Memory, Register, Width};

use crate::Symbol;
use crate::bytecode::{CallSite, CompiledCode, HEADER_REGISTERS};
use crate::heap::machine_words::MachineWord;
use crate::heap::{Heap, Immediate};
use crate::interpreter::inline_cache::cells::{CELL_BYTES, CELL_WORDS, ChainStart};
use crate::interpreter::inline_cache::initializers::{LEVEL_PASSES, LEVEL_STEPS_MASK};
use crate::interpreter::inline_cache::{CacheRule, RULE_TAG_BITS, rule_tag, site_index};
use crate::mixin::DispatchId;
use crate::trace_events::Annotation;

use super::baseline::{BodyAssembler, BodyRole, Lowering, TemplateRegisters, leaf_arguments};
use super::leaves::Leaf;
use super::macro_assembler::{
    KnownLevel, LeafArgument, MacroAssembler, NO_VALUE_IMMEDIATE, Operand, ROW_DECLINED_IMMEDIATE,
    register_count, register_displacement,
};
use super::optimizing::description::FrameSlot;
use super::optimizing::snapshot::{BodyFacts, Callee, SnapshotInstruction};
use super::stubs::{BlockWord, ExitKind};

/// The bytes of a frame register.
pub(super) const REGISTER_BYTES: i32 = 8;

/// A cell's words' displacements from its start (`Cell`'s order).
const CELL_GUARD: i32 = 0;
const CELL_ENTRY: i32 = REGISTER_BYTES;
const CELL_LEVEL: i32 = 2 * REGISTER_BYTES;
const CELL_CHAIN_START: i32 = 3 * REGISTER_BYTES;

const _: () = assert!(CELL_WORDS == 4 && CELL_BYTES == 32);

// A lexical site tests the one bit of its cell's chain start that N's
// sets and no other start's does.
const _: () = assert!(
    ChainStart::LexicalClass as u64 == 1
        && ChainStart::ReceiverClass as u64 & 1 == 0
        && ChainStart::Superclass as u64 & 1 == 0
);

/// The callee's prologue, at its machine entry -- the body's first byte --
/// where a compiled call enters it, the frame register at the callee's
/// register 0 -- on the send's slots, or for a block a closure stub calls
/// past them, where the stub copied a block row's arguments
/// (`targets::ClosureStub`) -- and the call's return address where the call
/// left it, which the frame keeps past its arguments once nothing refuses
/// the call (`MacroAssembler::begin_frame`): the checks the interpreter's push
/// makes, each of which, failing, refuses the call before anything is written,
/// so that the caller re-executes the send and the interpreter decides what the
/// push does -- the depth limit's error, a growth of the activation stack, the
/// safepoint (`Mutator::push_on_slots`); then the count, and the words of the
/// frame the push writes but the header: the named locals nil, the guard and
/// the entered level of code that addresses its own slots (`own_slot_words`) --
/// but, in code that never reifies its frame, no reified word, program
/// counter or flags word of a method's or a factory's frame, which a lean
/// frame never needs and its transfer into the twin writes
/// (`closures::transfer_to_twin`); optimized code that makes a block over its
/// frame writes them (`reifying_frame_words`) -- and in a debug build the dead
/// register's word in the scratch registers and the flags word with the push's
/// generation, the rest of the header the exit's walk's (`jit::materialize`) --
/// but for an initializer's kind, which its code does not say: the prologue
/// adds the tag the initializer leaf handed over to the flags word
/// (`MacroAssembler::record_frame_kind`); and for a block's what
/// `Step::Block`'s push writes besides (`block_frame_words`): its closure, its
/// copied values -- in optimized code, which loads them from the closure, only
/// those in registers blocks share -- and whether it counts, the named locals
/// past the copied values nil; last, the spend of the body's length from its optimization budget
/// (`BodyAssembler::spend_budget`), which the run loop's push, entering past
/// the prologue, does not make. A factory's current class is the class object
/// it runs on, its receiver. The run loop's push writes all of it itself and
/// enters the body past the prologue, at its first instruction; an
/// interpreter's send that calls the body enters at the prologue, through the
/// call stub, as a compiled call does (`jit::called`).
///
/// The depth limit word is a bound, not the limit: at or past it the
/// interpreter decides, as it does while a `doesNotUnderstand:` handler
/// holds the reserve the word does not count (`MachineWord::DepthLimit`).
/// A real safepoint request -- the VM's or the debugger's -- lowers the
/// word to 0, so that the one compare refuses every push while one is
/// pending and the interpreter takes the safepoint at the push
/// (`Heap::synchronize_depth_limit`); a stress
/// mode's hold leaves it, and the frames it lets nest take the hold at
/// their polls.
pub(super) fn prologue(
    body: &mut BodyAssembler,
    facts: &BodyFacts,
    past_checks: Option<Label>,
    entered_level: Option<KnownLevel>,
) {
    let role = body.role;
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let machine_words = roles.idiom_scratch;
    let (depth, scratch, spare) = (roles.depth_count, roles.frame_extent, roles.stack_end);
    let word = |name| MacroAssembler::machine_word(machine_words, name);
    // An exit writes the interpreter's frames in the place of optimized
    // code's, which may take more room than its slots and the arguments of its
    // calls do.
    let layout = macro_assembler.frame_layout();
    let frame_end = register_count(layout.room());
    let deepest_chain = i32::from(body.deepest_chain);
    macro_assembler.load_machine_words(machine_words);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, depth, word(MachineWord::DepthCount));
    assembler.compare_memory(depth, word(MachineWord::DepthLimit));
    macro_assembler.exit_if(
        Condition::AboveOrEqual,
        ExitKind::PushRefused,
        super::stubs::REFUSED_AT_THE_BOUND,
    );
    // Every inlined scope of optimized code is an activation the
    // interpreter would push, which an exit inside it materializes: a
    // frame too deep for its deepest chain is refused, for its body's
    // baseline code to push them one by one and overflow exactly where the
    // interpreter does (`jit::entered`).
    if deepest_chain > 0 {
        let assembler = macro_assembler.assembler();
        assembler.move_register(scratch, depth);
        assembler.add_immediate(scratch, deepest_chain);
        assembler.compare_memory(scratch, word(MachineWord::DepthLimit));
        macro_assembler.exit_if(
            Condition::AboveOrEqual,
            ExitKind::PushRefused,
            super::stubs::REFUSED_WITHIN_THE_INLINED_DEPTH,
        );
    }
    let assembler = macro_assembler.assembler();
    let end = Memory {
        base: roles.frame,
        displacement: register_displacement(frame_end),
    };
    assembler.load_address(scratch, end);
    assembler.compare_memory(scratch, word(MachineWord::OrdinaryStackEnd));
    // Past the ordinary end, at a lower address, the growth leaf makes the
    // room the interpreter's push would, and only a frame the ordinary room cannot
    // hold refuses the call.
    macro_assembler.grow_stack_if(
        Condition::Below,
        Leaf::GrowStack.index(),
        scratch,
        ExitKind::PushRefused,
    );
    let assembler = macro_assembler.assembler();
    assembler.add_immediate(depth, 1);
    assembler.store(Width::Word64, word(MachineWord::DepthCount), depth);
    // Only now, every check passed: the return address, then the receiver
    // and the current class the call handed over. An initializer's call may
    // have been laid on the slots of a level the decision passed on from.
    macro_assembler.begin_frame(facts.argument_count, role == BodyRole::Initializer, scratch);
    let assembler = macro_assembler.assembler();
    let receiver_place = Heap::receiver_register(facts.argument_count);
    assembler.store(
        Width::Word64,
        frame_slot(roles.frame, receiver_place),
        roles.callee_receiver(),
    );
    // Every word past those two is the code's to write before it reads it,
    // which a debug build finds out.
    #[cfg(debug_assertions)]
    if layout.passes_at_the_end {
        poison_words(
            macro_assembler,
            u32::from(receiver_place) + 1..layout.extent,
        );
    }
    let assembler = macro_assembler.assembler();
    // A factory runs on the class object it instantiates, which is its
    // receiver: a cell's hit hands over the receiver's class, its
    // metaclass, as the current class.
    let current_class = match role {
        BodyRole::Factory => roles.callee_receiver(),
        BodyRole::Method | BodyRole::Initializer | BodyRole::Block | BodyRole::EnteredOnly => {
            roles.callee_class()
        }
    };
    if layout.kept.hold_the_class() {
        assembler.store(
            Width::Word64,
            frame_slot(
                roles.frame,
                Heap::current_class_register(facts.argument_count),
            ),
            current_class,
        );
    }
    if facts.addresses_own_slots {
        own_slot_words(
            macro_assembler,
            facts.argument_count,
            scratch,
            spare,
            entered_level,
        );
    }
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    for register in &body.entered_nil {
        let assembler = body.macro_assembler.assembler();
        assembler.store_immediate32(frame_slot(roles.frame, *register), nil);
    }
    #[cfg(debug_assertions)]
    if !layout.passes_at_the_end {
        debug_frame_words(body, facts);
    } else if layout.kept.hold_the_flags() {
        (body.macro_assembler).store_frame_generation(facts.argument_count);
    }
    if body.reifies {
        reifying_frame_words(body, facts);
    }
    // Last, over the flags word a debug build's generation was just
    // written into, and over the dead register's word in a scratch register
    // a copied value goes into.
    match role {
        BodyRole::Initializer => body
            .macro_assembler
            .record_frame_kind(facts.argument_count, scratch),
        BodyRole::Block => {
            let copied = body.copied_into_the_frame.clone();
            block_frame_words(&mut body.macro_assembler, facts, &copied);
        }
        BodyRole::Method | BodyRole::Factory | BodyRole::EnteredOnly => {}
    }
    // After every word of the frame is written, where the call holds
    // nothing in a scratch register that the budget leaf's call could
    // clobber.
    body.spend_budget(
        facts.instruction_count,
        0,
        super::macro_assembler::Spend::Entry,
    );
    // An initializer whose cell's record verified the checks its body
    // opens with -- or whose leaf did -- goes on past them: the kind word
    // the call handed over says so (`Heap::CLAUSES_VERIFIED`), read after
    // the budget leaf, which writes no machine word a call hands over.
    // Every other way into the body -- a push, a resumption -- enters
    // past the prologue, before the checks, and runs them.
    if let Some(past_checks) = past_checks
        && role == BodyRole::Initializer
        && facts.clause_checks > 0
    {
        let macro_assembler = &mut body.macro_assembler;
        let kind = macro_assembler.roles().frame_extent;
        macro_assembler.load_machine_words(machine_words);
        let assembler = macro_assembler.assembler();
        assembler.load(Width::Word64, kind, word(MachineWord::CalleeKind));
        let verified = i32::try_from(Heap::CLAUSES_VERIFIED)
            .expect("internal: the verified bit is a small constant");
        assembler.test_immediate(kind, verified);
        assembler.jump_if(Condition::NotEqual, past_checks);
    }
}

/// The words of its header that code which may reify its frame reads and an
/// exit keeps (`Heap::write_machine_frame`), as the push writes them: no
/// frame object, the program counter 0, and in a release build the flags
/// word of a method's or a factory's frame, a counted activation that
/// retains no registers -- a debug build has written it with the push's
/// generation, and a block's and an initializer's are written after this.
fn reifying_frame_words(body: &mut BodyAssembler, facts: &BodyFacts) {
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let divorce = Heap::machine_divorce(facts.argument_count);
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    let assembler = macro_assembler.assembler();
    assembler.store_immediate32(frame_slot(roles.frame, divorce.reified_register), nil);
    assembler.store_immediate32(
        frame_slot(roles.frame, divorce.program_counter_register),
        Heap::machine_program_counter_word(0),
    );
    #[cfg(not(debug_assertions))]
    if matches!(body.role, BodyRole::Method | BodyRole::Factory) {
        let flags = roles.idiom_scratch;
        assembler.move_immediate(flags, Heap::machine_flags_word(facts.argument_count));
        assembler.store(
            Width::Word64,
            frame_slot(roles.frame, divorce.flags_register),
            flags,
        );
    }
}

/// What `Step::Block`'s push writes into a block's frame besides what
/// every push writes (`Mutator::push_step`), from what the call handed
/// over: the closure as the frame's operand (`Roles::callee_closure`),
/// read before anything else uses its register; the closure's copied values
/// at the positions `copied` into their registers after the header, as
/// `Heap::fill_copied_values` copies them -- after a debug build's dead
/// register's word, which a copied value past the named locals overwrites as
/// the push's does; and what the call adds to the flags word (`Roles::callee_counted`): the
/// `counted` bit as the call said, which a frame the exit materializes
/// keeps (`Heap::write_machine_frame`), and the slots it shifted the frame
/// by, which the block's return reads (`unshift_block_frame`). Clobbers
/// the flags, `frame_extent`, `stack_end` and the idiom scratch register.
fn block_frame_words(macro_assembler: &mut MacroAssembler, facts: &BodyFacts, copied: &[u16]) {
    let roles = macro_assembler.roles();
    let layout = Heap::machine_layout();
    let (closure, address, value) = (roles.callee_closure(), roles.frame_extent, roles.stack_end);
    let argument_count = facts.argument_count;
    let assembler = macro_assembler.assembler();
    assembler.store(
        Width::Word64,
        frame_slot(roles.frame, Heap::operand_register(argument_count)),
        closure,
    );
    if !copied.is_empty() {
        assembler.move_register(address, closure);
        assembler.add(address, roles.object_space);
        let first = i32::try_from(layout.closure_fixed_fields)
            .ok()
            .and_then(|fields| fields.checked_mul(REGISTER_BYTES))
            .and_then(|bytes| bytes.checked_add(layout.fields_displacement))
            .expect("internal: a closure's fixed fields are few");
        let header_end = argument_count + HEADER_REGISTERS;
        for position in copied.iter().copied() {
            let displacement = i32::from(position)
                .checked_mul(REGISTER_BYTES)
                .and_then(|bytes| bytes.checked_add(first))
                .expect("internal: a closure's copied values lie within 2 GiB of its start");
            assembler.load(
                Width::Word64,
                value,
                Memory {
                    base: address,
                    displacement,
                },
            );
            assembler.store(
                Width::Word64,
                frame_slot(roles.frame, header_end + position),
                value,
            );
        }
    }
    record_counted(macro_assembler, argument_count);
}

/// The flags word of a block's frame taking `argument_count` arguments
/// with what `callee_counted` holds added: the `counted` bit, set or not
/// as the call said, and the slots the call shifted the frame by
/// (`frames::CALL_SHIFT_BITS`) -- over the word a debug build's
/// generation was written into, or a release build's constant flags. Both
/// say counted, so the bit is taken off before the call's is put back: from
/// the constant while this is compiled, so that a block's call pays no
/// operation for it. Clobbers the idiom scratch register.
fn record_counted(macro_assembler: &mut MacroAssembler, argument_count: u16) {
    let roles = macro_assembler.roles();
    let (flags, addend) = (roles.idiom_scratch, roles.callee_counted());
    let place = frame_slot(roles.frame, argument_count + Heap::flags_register());
    let assembler = macro_assembler.assembler();
    #[cfg(debug_assertions)]
    {
        let counted_bit = i32::try_from(Heap::machine_counted_word())
            .expect("internal: the counted bit lies in the flags word's low half");
        assembler.load(Width::Word64, flags, place);
        assembler.add_immediate(flags, -counted_bit);
    }
    #[cfg(not(debug_assertions))]
    assembler.move_immediate(
        flags,
        Heap::machine_flags_word(argument_count) - Heap::machine_counted_word(),
    );
    assembler.add(flags, addend);
    assembler.store(Width::Word64, place, flags);
}

/// The guard and the entered level of a frame whose code addresses its own
/// slots, as the push records them (`Heap::push_activation`): the entered
/// level is the current class's application, the class object's
/// application word -- already the `SmallInteger` the header holds -- or
/// `UNREGISTERED` for a class that names none; the guard is the
/// receiver's when the receiver's chain holds that level -- its own
/// class's application, or the entry of its application's display at
/// the level's depth, as `Heap::receiver_has_level` decides -- and none
/// otherwise, a successor's level included, so that the first own-slot
/// access takes the cold check, which records its guard
/// (`jit::baseline`'s own-slot templates). Written here, once, rather than by the exit's walk, which
/// would throw a recorded guard away (`Heap::write_machine_frame`). A
/// customized copy knows the level it is entered at, `entered_level`,
/// whose word and depth its display check takes as constants.
/// Clobbers the flags, `scratch` and `spare`.
fn own_slot_words(
    macro_assembler: &mut MacroAssembler,
    argument_count: u16,
    scratch: Register,
    spare: Register,
    entered_level: Option<KnownLevel>,
) {
    let roles = macro_assembler.roles();
    let layout = Heap::machine_layout();
    let (guard, entered_word) = Heap::own_slot_registers(argument_count);
    let (guard, entered_word) = (
        frame_slot(roles.frame, guard),
        frame_slot(roles.frame, entered_word),
    );
    let (none_word, _) = Heap::machine_own_slot_words();
    let none_word = i32::try_from(none_word).expect("internal: the guard none is a small word");
    let receiver = roles.callee_receiver();
    macro_assembler.load_level_word(scratch, roles.callee_class());
    let assembler = macro_assembler.assembler();
    let recorded = assembler.label();
    assembler.store(Width::Word64, entered_word, scratch);
    assembler.store_immediate32(guard, none_word);
    macro_assembler.jump_unless_object(receiver, recorded);
    let assembler = macro_assembler.assembler();
    assembler.move_register(spare, receiver);
    assembler.add(spare, roles.object_space);
    assembler.load(
        Width::Word64,
        spare,
        Memory {
            base: spare,
            displacement: layout.class_word_displacement,
        },
    );
    macro_assembler.load_application_word(spare, spare);
    let matched = macro_assembler.assembler().label();
    let assembler = macro_assembler.assembler();
    assembler.compare(spare, scratch);
    assembler.jump_if(Condition::Equal, matched);
    // An inherited level: the receiver's display at the level's depth.
    macro_assembler.jump_unless_display_holds(
        spare,
        scratch,
        entered_word,
        entered_level,
        recorded,
    );
    let assembler = macro_assembler.assembler();
    assembler.bind(matched);
    assembler.move_register(spare, receiver);
    assembler.add(spare, roles.object_space);
    assembler.load(
        Width::Word64,
        spare,
        Memory {
            base: spare,
            displacement: layout.header_displacement,
        },
    );
    // The frame holds the guard as a `SmallInteger`.
    assembler.and_immediate(spare, layout.guard_mask);
    assembler.shift_left(spare, layout.tag_bits);
    assembler.or_immediate(spare, layout.small_integer_tag);
    assembler.store(Width::Word64, guard, spare);
    assembler.bind(recorded);
}

/// The named locals of a body lowered as `role` that a push writes `nil` into:
/// those past the values a block's closure copied, which follow its header and
/// which its call fills.
pub(super) fn named_past_copied(facts: &BodyFacts, role: BodyRole) -> std::ops::Range<u16> {
    let header_end = facts.argument_count + HEADER_REGISTERS;
    let copied = if role == BodyRole::Block {
        facts.copied_count
    } else {
        0
    };
    header_end.saturating_add(copied)..facts.local_count.max(header_end)
}

/// Writes the dead register's word into `words` of a frame just begun, those
/// optimized code holds past its receiver.
#[cfg(debug_assertions)]
fn poison_words(macro_assembler: &mut MacroAssembler, words: std::ops::Range<u32>) {
    let roles = macro_assembler.roles();
    let assembler = macro_assembler.assembler();
    assembler.move_immediate(roles.poison, crate::heap::Word::DEAD_REGISTER_BITS);
    for word in words {
        let place = frame_slot(roles.frame, crate::heap::register_number(word as usize));
        assembler.store(Width::Word64, place, roles.poison);
    }
}

/// A debug build's words of a pushed frame the interpreter's push writes
/// and the walk does not: the dead register's word in every scratch
/// register (`heap.rs`'s `fill_temporaries`), and the flags word with the
/// generation the push takes from the machine words, so that a handle to
/// a frame since returned and pushed again is refused; and the reified
/// word nil, which a release build's lean frame leaves as the stack held
/// it, so that a transfer can hold the frame to being unreified
/// (`closures::transfer_to_twin`); and the register count, by which every
/// access to the frame from Rust checks its register
/// (`Heap::register_slot`).
#[cfg(debug_assertions)]
fn debug_frame_words(body: &mut BodyAssembler, facts: &BodyFacts) {
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let header_end = facts.argument_count + HEADER_REGISTERS;
    let first_scratch = facts.local_count.max(header_end);
    let register_count = u16::try_from(facts.registers_above_header()).unwrap_or(u16::MAX);
    let window_end = header_end + register_count;
    let poison = roles.poison;
    let assembler = macro_assembler.assembler();
    assembler.move_immediate(poison, crate::heap::Word::DEAD_REGISTER_BITS);
    for register in first_scratch..window_end {
        assembler.store(Width::Word64, frame_slot(roles.frame, register), poison);
    }
    let reified = Heap::machine_divorce(facts.argument_count).reified_register;
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    assembler.store_immediate32(frame_slot(roles.frame, reified), nil);
    assembler.store_immediate32(
        frame_slot(
            roles.frame,
            facts.argument_count + Heap::register_count_register(),
        ),
        Heap::machine_register_count_word(register_count),
    );
    macro_assembler.store_frame_generation(facts.argument_count);
}

/// Where the call machine code makes at an instruction lays its callee,
/// and the selector the leaves a callee calls read of it
/// (`JitState::call_site`).
#[derive(Clone, Copy)]
pub(crate) struct CallSlots {
    /// The first slot: the callee's register 0.
    pub(crate) argument_base: u16,
    /// How many arguments the instruction places there.
    pub(crate) argument_count: u16,
    pub(crate) selector: Symbol,
}

/// Where the instruction of `code` at `program_counter` lays the callee
/// its call enters: a cached send's and an initializer invocation's on
/// its argument slots, `InitializeInstance`'s above the factory's window,
/// where `Mutator::push_above` pushes it, with the factory's own
/// arguments copied there, and `ResolveFuture`'s, a future's `resolve`,
/// above the window with no argument, where the interpreter's push of it
/// lays it. `None` for an instruction that calls nothing.
pub(crate) fn call_slots(code: &CompiledCode, program_counter: u32) -> Option<CallSlots> {
    // A cached send is read off its slot without decoding the
    // instruction, which would build its argument list.
    if let Some(send) = code.cached_send(program_counter as usize) {
        return Some(CallSlots {
            argument_base: send.argument_base,
            argument_count: crate::heap::register_number(send.argument_count),
            selector: send.selector,
        });
    }
    // A closure's creation calls nothing, so the form that needs no heap
    // answers for every instruction that might.
    let instruction =
        SnapshotInstruction::of_unclosed(&code.instruction(program_counter as usize))?;
    call_slots_of(&BodyFacts::of_code(code), &instruction)
}

/// `call_slots` from the snapshot form of the instruction.
pub(crate) fn call_slots_of(
    facts: &BodyFacts,
    instruction: &SnapshotInstruction,
) -> Option<CallSlots> {
    match instruction.callee() {
        Callee::OnSlots { selector } => {
            let (argument_base, sources) = instruction.argument_slots()?;
            Some(CallSlots {
                argument_base,
                argument_count: crate::heap::register_number(sources.len()),
                selector,
            })
        }
        Callee::AboveWindow {
            selector,
            takes_own_arguments,
        } => Some(CallSlots {
            argument_base: facts.window_end(),
            argument_count: if takes_own_arguments {
                facts.argument_count
            } else {
                0
            },
            selector,
        }),
        Callee::Interpreters | Callee::None => None,
    }
}

/// One past the last register of a frame running `code`: its window's
/// end, above which a callee no send lays on the slots is pushed
/// (`InitializeInstance`'s, as `Mutator::push_above` pushes it).
pub(crate) fn window_end(code: &CompiledCode) -> u16 {
    BodyFacts::of_code(code).window_end()
}

/// How far an index into the machine words is shifted to be a byte
/// offset.
const WORD_SHIFT: u8 = 3;

/// The frame's register `register`.
pub(super) fn frame_slot(frame: Register, register: u16) -> Memory {
    Memory {
        base: frame,
        displacement: register_displacement(i32::from(register)),
    }
}

/// `Return` and `ImplicitReturn`: the value in `operand` into the value
/// register, the count taken back, and `ret` to the caller's send, which
/// stores the value -- or to the entry stub, for the frame the run loop
/// entered, whose pop the run loop makes (`stubs::assemble_entry_stub`),
/// or to the call stub, for a callee an interpreter's send called, which
/// the send's destination takes the value of (`stubs::assemble_call_stub`).
/// A frame pushed by compiled code since the last exit delivers its value,
/// so the return tests no continuation. A frame running a body's lean
/// code is never reified -- its `MakeClosure` transfers it into the twin
/// first, and a frame the interpreter reified goes on in baseline code only
/// in the twin (`jit::resumed`) -- nor is one running optimized code that
/// makes no block over it; so only the twin, and optimized code that makes
/// one, tests the reified word, and divorces a reified frame first, as the
/// pop does (`divorce_if_reified`). Optimized code that makes none takes a
/// reified frame in at a loop's head and tests for it nowhere: such a frame
/// is the stretch's entry, and the run loop ends its object once the code
/// returned (`Heap::end_taken_over`).
pub(super) fn return_from(body: &mut BodyAssembler, operand: Operand) -> Lowering {
    if body.reifies {
        divorce_if_reified(body);
    }
    let leaf_result = body.macro_assembler.roles().leaf_result;
    body.macro_assembler.load_operand(leaf_result, operand);
    return_loaded(body);
    Lowering::Transfer
}

/// A jump to `reified` when the frame of a body taking `argument_count`
/// arguments is reified: its reified word is not nil. Clobbers the flags
/// and the idiom scratch register.
pub(super) fn exit_if_reified(
    macro_assembler: &mut MacroAssembler,
    argument_count: u16,
    reified: Label,
) {
    let divorce = Heap::machine_divorce(argument_count);
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    let roles = macro_assembler.roles();
    let word = roles.idiom_scratch;
    let assembler = macro_assembler.assembler();
    assembler.load(
        Width::Word64,
        word,
        frame_slot(roles.frame, divorce.reified_register),
    );
    assembler.compare_immediate(word, nil);
    assembler.jump_if(Condition::NotEqual, reified);
}

/// The divorce `return_from` makes before it loads its value, for a
/// return of optimized code that holds its value elsewhere first: an
/// inlined block's `^` from the body's own frame (`optimizing::emit`).
/// Nothing for code that does not reify its frame.
pub(super) fn divorce_at_return(body: &mut BodyAssembler) {
    if body.reifies {
        divorce_if_reified(body);
    }
}

/// The rest of `return_from` once the value is in the value register
/// (`Roles::leaf_result`): the count taken back, a block's frame register
/// moved back and `ret` to the address the frame keeps -- also
/// `ReturnSlotIfFilled`'s return of a filled lazy slot (`jit::baseline`).
/// Optimized code returns a value it holds in a machine register through it.
pub(super) fn return_loaded(body: &mut BodyAssembler) {
    let argument_count = body.argument_count;
    let block = body.role == BodyRole::Block;
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let machine_words = roles.idiom_scratch;
    macro_assembler.load_machine_words(machine_words);
    let depth = MacroAssembler::machine_word(machine_words, MachineWord::DepthCount);
    let assembler = macro_assembler.assembler();
    assembler.subtract_from_memory(depth, 1);
    // Every word of the frame is read before its return address is taken
    // out: on an architecture whose calls push, the stack pointer stands at
    // that word from there on and past it after the return, so that the
    // operating system may write over the header's other words at once and
    // over all of them after the return. Nothing reads them again, here or
    // in Rust (`r[vm.machine.returned-frame-never-read]`).
    let shift = roles.stack_end;
    if block {
        load_call_shift(macro_assembler, argument_count, shift);
    }
    #[cfg(debug_assertions)]
    if macro_assembler.frame_layout().kept.hold_the_object() {
        trap_if_reified(macro_assembler, argument_count);
    }
    macro_assembler.restore_return_address(argument_count);
    let assembler = macro_assembler.assembler();
    if block {
        assembler.add(roles.frame, shift);
    }
    assembler.return_();
}

/// A trap where a frame about to return is still reified: every return
/// divorces its frame before (`divorce_if_reified`), and nothing may look at
/// it afterwards, so a debug build holds each to it here whose frame names its
/// object; the run loop ends that of any other. Clobbers the flags and the
/// idiom scratch register.
#[cfg(debug_assertions)]
fn trap_if_reified(macro_assembler: &mut MacroAssembler, argument_count: u16) {
    let divorce = Heap::machine_divorce(argument_count);
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    let roles = macro_assembler.roles();
    let word = roles.idiom_scratch;
    let unreified = macro_assembler.assembler().label();
    let assembler = macro_assembler.assembler();
    assembler.load(
        Width::Word64,
        word,
        frame_slot(roles.frame, divorce.reified_register),
    );
    assembler.compare_immediate(word, nil);
    assembler.jump_if(Condition::Equal, unreified);
    assembler.trap();
    assembler.bind(unreified);
}

/// `shift :=` the bytes the call of a block's frame taking
/// `argument_count` arguments shifted the frame register on by, its slots'
/// (`frames::CALL_SHIFT_BITS`, 0 for a call that shifted nothing, and for
/// a frame the run loop pushed), which its return takes off, so that the
/// send it returns to finds its own frame where it left it. Clobbers the
/// flags.
fn load_call_shift(macro_assembler: &mut MacroAssembler, argument_count: u16, shift: Register) {
    let roles = macro_assembler.roles();
    let place = frame_slot(roles.frame, argument_count + Heap::flags_register());
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, shift, place);
    // The slots lie in the word's top bits. Below them a debug build keeps
    // the generation, which the way down to bit 0 and back up drops; a
    // release build keeps nothing there, and one shift leaves the bytes.
    #[cfg(debug_assertions)]
    {
        assembler.shift_right_logical(shift, Heap::machine_call_shift_shift());
        assembler.shift_left(shift, WORD_SHIFT);
    }
    #[cfg(not(debug_assertions))]
    assembler.shift_right_logical(shift, Heap::machine_call_shift_shift() - WORD_SHIFT);
}

/// The divorce of a reified frame at its return, as the pop divorces it
/// (`Heap::pop_activation`), for code that reifies its frame: nothing for
/// a frame whose reified word is nil; for one that retains its registers,
/// the divorce leaf, which copies them and remembers the frame object as
/// `Heap::divorce` does (`Leaf::Divorce`); otherwise, inline, the frame
/// object's program counter the one its header holds, its sender nil,
/// `uncontinuable` true and married nil. Then the reified word is nil,
/// which a debug build checks before the return; the pop after it reads no
/// word of the frame (`Heap::pop_returned`). Every word stored into the
/// frame object is an immediate, which the write barrier passes over at its
/// first early out, so none takes it. Clobbers the flags and every scratch
/// register.
fn divorce_if_reified(body: &mut BodyAssembler) {
    let program_counter = body.program_counter;
    let divorce = Heap::machine_divorce(body.argument_count);
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let nil = i32::try_from(Immediate::NIL.bits()).expect("internal: nil is a small word");
    // Two of the scratch registers, which the return is free to use.
    let (frame_object, word) = (roles.scratch[0], roles.scratch[1]);
    let field = |displacement: i32| Memory {
        base: frame_object,
        displacement,
    };
    let assembler = macro_assembler.assembler();
    let (unreified, retained) = (assembler.label(), assembler.label());
    assembler.load(
        Width::Word64,
        frame_object,
        frame_slot(roles.frame, divorce.reified_register),
    );
    assembler.compare_immediate(frame_object, nil);
    assembler.jump_if(Condition::Equal, unreified);
    assembler.load(
        Width::Word64,
        word,
        frame_slot(roles.frame, divorce.flags_register),
    );
    assembler.test_immediate(word, divorce.retains_registers_bit);
    assembler.jump_if(Condition::NotEqual, retained);
    assembler.add(frame_object, roles.object_space);
    assembler.load(
        Width::Word64,
        word,
        frame_slot(roles.frame, divorce.program_counter_register),
    );
    assembler.store(
        Width::Word64,
        field(divorce.program_counter_displacement),
        word,
    );
    assembler.store_immediate32(field(divorce.sender_displacement), nil);
    assembler.store_immediate32(field(divorce.uncontinuable_displacement), divorce.true_word);
    assembler.store_immediate32(field(divorce.married_displacement), nil);
    assembler.store_immediate32(frame_slot(roles.frame, divorce.reified_register), nil);
    assembler.bind(unreified);
    // The leaf divorces and clears the reified word itself
    // (`Heap::divorce_at_machine_return`).
    macro_assembler.call_leaf_out_of_line(
        retained,
        Leaf::Divorce.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Immediate(u64::from(program_counter)),
            LeafArgument::CodeAddress,
        ],
        roles.leaf_result,
        unreified,
    );
}

/// For code that may reify its frame, the program counter of the
/// instruction being lowered stored into the frame's header, as the
/// interpreter stores it at the send that instruction is (`vm::send`,
/// `vm::send_mirror`) and at a `MakeClosure` (`vm::make_closure_into`),
/// so that the frame's divorce records the one the interpreter's would:
/// after every exit of the instruction, as every store a template makes
/// into its frame -- right before the call of a send through its cell, on
/// the paths that go on past an initializer invocation's leaf or a
/// mirror send's, neither of which reads it, and first in a
/// `MakeClosure`, which has no exit. Lean code stores nothing: no divorce
/// reads a lean frame's.
pub(super) fn store_program_counter(body: &mut BodyAssembler) {
    if !body.reifies {
        return;
    }
    let register = Heap::machine_divorce(body.argument_count).program_counter_register;
    let word = Heap::machine_program_counter_word(body.program_counter);
    let frame = body.macro_assembler.roles().frame;
    body.macro_assembler
        .assembler()
        .store_immediate32(frame_slot(frame, register), word);
}

/// The argument placement of a send whose sources are not all its slots:
/// each source moved into its slot.
struct Placement {
    /// Each source with the word of the frame it goes into.
    moves: Vec<(Operand, FrameSlot)>,
    /// Whether more sources lie in slots than the placement has registers
    /// to hold and a move writes one another move reads, so that the moves
    /// can be made neither at once nor one after another.
    impossible: bool,
}

impl Placement {
    /// The moves of the registers `sources` of the code `body` lowers from
    /// where their values lie into the words from `first` on, where their
    /// callee takes them (`callee_slot`). A source that lies in its word needs
    /// none.
    fn of_arguments(body: &BodyAssembler, first: FrameSlot, sources: &[u16]) -> Placement {
        let moves: Vec<(Operand, FrameSlot)> = (first.0..)
            .map(FrameSlot)
            .zip(sources)
            .map(|(slot, source)| (body.operand(*source), slot))
            .filter(|(source, slot)| *source != Operand::Slot(*slot))
            .collect();
        let slots = |(source, _): &&(Operand, FrameSlot)| matches!(source, Operand::Slot(_));
        let in_slots = moves.iter().filter(slots).count();
        let overlaps = moves.iter().any(|(_, slot)| {
            let written = Operand::Slot(*slot);
            moves
                .iter()
                .any(|(source, other_slot)| *source == written && other_slot != slot)
        });
        let impossible = in_slots > body.macro_assembler.roles().placement.len() && overlaps;
        Placement { moves, impossible }
    }
}

/// `SendMirror` of a leaf-safe row: the mirror leaf's call, which runs the
/// row's leaf as `vm::send_mirror` does (`leaves::mirror`), then the leaf's
/// value into the result and on at the next instruction; on at `failure`,
/// nothing written, when the row's leaf declined; and an exit that
/// re-executes the send, nothing written but its argument slots, for
/// anything else. The mirror and the subject, `operands`, are handed over in
/// the machine words, before the placement may write a register they are
/// loaded into; of the arguments, the leaf is handed the address they start
/// at: where they lie, if that is in order in consecutive words of the
/// frame, as one argument in a slot always does, and otherwise where a callee
/// would take them, into which they are placed as any send's are.
pub(super) fn send_mirror(
    body: &mut BodyAssembler,
    operands: [u16; 2],
    (argument_base, argument_sources): (u16, &[u16]),
    destination: u16,
    failure: u32,
) -> Lowering {
    let sources: Vec<Operand> = argument_sources
        .iter()
        .map(|source| body.operand(*source))
        .collect();
    let (start, placement) = match consecutive_slots(&sources) {
        Some(first) => (first, None),
        None => {
            let count = crate::heap::register_number(argument_sources.len());
            let first = callee_slot(&body.macro_assembler, argument_base, count);
            let placement = Placement::of_arguments(body, first, argument_sources);
            (first, Some(placement))
        }
    };
    if placement
        .as_ref()
        .is_some_and(|placement| placement.impossible)
    {
        return Lowering::Exit;
    }
    let program_counter = body.program_counter;
    let [mirror, subject] = operands.map(|operand| body.operand(operand));
    let destination = body.result_operand(destination);
    let TemplateRegisters { first, second, .. } = body.registers();
    let macro_assembler = &mut body.macro_assembler;
    let handed = [
        macro_assembler.operand_in_register(mirror, first),
        macro_assembler.operand_in_register(subject, second),
    ];
    macro_assembler.hand_leaf_operands(handed);
    if let Some(placement) = &placement {
        place(macro_assembler, placement);
    }
    let arguments = if sources.is_empty() {
        LeafArgument::Immediate(0)
    } else {
        macro_assembler.load_slot_address(first, start);
        LeafArgument::Register(first)
    };
    macro_assembler.call_leaf(
        Leaf::Mirror.index(),
        leaf_arguments(arguments, program_counter),
    );
    let answer = macro_assembler.roles().leaf_result;
    // The program counter, which the interpreter stores before the
    // row's leaf decides, is stored on both paths that go on, after the
    // exit: no leaf-safe row reads it.
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, ROW_DECLINED_IMMEDIATE);
    let declined = if body.reifies {
        let assembler = body.macro_assembler.assembler();
        let declined = assembler.label();
        assembler.jump_if(Condition::Equal, declined);
        Some(declined)
    } else {
        body.jump_to_if(Condition::Equal, failure);
        None
    };
    let macro_assembler = &mut body.macro_assembler;
    macro_assembler
        .assembler()
        .compare_immediate(answer, NO_VALUE_IMMEDIATE);
    macro_assembler.exit_if(Condition::Equal, ExitKind::Reexecute, program_counter);
    store_program_counter(body);
    body.macro_assembler.store_operand(destination, answer);
    if let Some(declined) = declined {
        let assembler = body.macro_assembler.assembler();
        let ran = assembler.label();
        assembler.jump(ran);
        assembler.bind(declined);
        store_program_counter(body);
        body.jump_to(failure);
        body.macro_assembler.assembler().bind(ran);
    }
    Lowering::Transfer
}

/// `SendMirror` of a row that reads frames (`MachineCall::Standing`): a call
/// as any send's is, of the stub that has Rust run the row
/// (`stubs::assemble_operation_stub`), its arguments on the instruction's
/// slots and the mirror and the subject handed over in the machine words. So
/// the frame waits as for a callee, every value that lives past the call where
/// its description says, and every frame below as its own call left it. The
/// row's value is the send's; a declined row goes on at `failure`, nothing
/// written; and one that did not run refuses the call, after which the
/// interpreter runs the send.
pub(super) fn call_operation(
    body: &mut BodyAssembler,
    operands: [u16; 2],
    (argument_base, argument_sources): (u16, &[u16]),
    destination: u16,
    failure: u32,
) -> Lowering {
    let count = crate::heap::register_number(argument_sources.len());
    let first_slot = callee_slot(&body.macro_assembler, argument_base, count);
    let placement = Placement::of_arguments(body, first_slot, argument_sources);
    if placement.impossible {
        return Lowering::Exit;
    }
    let [mirror, subject] = operands.map(|operand| body.operand(operand));
    let destination = body.result_operand(destination);
    let TemplateRegisters { first, second, .. } = body.registers();
    let macro_assembler = &mut body.macro_assembler;
    let handed = [
        macro_assembler.operand_in_register(mirror, first),
        macro_assembler.operand_in_register(subject, second),
    ];
    macro_assembler.hand_leaf_operands(handed);
    place(macro_assembler, &placement);
    let roles = macro_assembler.roles();
    let stub = macro_assembler.block_word(BlockWord::OperationStub);
    macro_assembler
        .assembler()
        .load(Width::Word64, roles.send_entry, stub);
    store_program_counter(body);
    call_on_slots(
        body,
        (argument_base, count),
        roles.send_entry,
        Annotation::Stub(BlockWord::OperationStub.name()),
    );
    let answer = roles.leaf_result;
    body.macro_assembler
        .assembler()
        .compare_immediate(answer, ROW_DECLINED_IMMEDIATE);
    body.jump_to_if(Condition::Equal, failure);
    body.macro_assembler.store_operand(destination, answer);
    Lowering::Transfer
}

/// The first of `operands` when each lies in the frame's word after the
/// one before it; any, when there is none.
fn consecutive_slots(operands: &[Operand]) -> Option<FrameSlot> {
    let Some(Operand::Slot(first)) = operands.first() else {
        return operands.is_empty().then_some(FrameSlot(0));
    };
    (first.0..)
        .zip(operands)
        .all(|(slot, operand)| *operand == Operand::Slot(FrameSlot(slot)))
        .then_some(*first)
}

/// Whom a send through its site's cell sends to, which decides how its
/// receiver is found and what its guard compares.
#[derive(Clone, Copy)]
enum Receiver {
    /// `SendPublic`'s, an operand: its guard compared.
    Operand(Operand),
    /// `SendLexical`'s, the enclosing object at the lexical depth: its
    /// guard compared at a site its cell says is not private, N's
    /// application word at a private one (`ChainStart::LexicalClass`). It
    /// is found from the receiver and the current class of the code.
    Lexical {
        depth: u16,
        receiver: Operand,
        current_class: Operand,
    },
    /// `SendSuper`'s, the code's own `receiver`: S's application word
    /// compared, S the superclass of its current class.
    Super {
        receiver: Operand,
        current_class: Operand,
    },
}

/// `SendPublic` through its site's cell
/// (`docs/design/execution.md`, "Sends in machine code"): the receiver's
/// guard compared with the cell's; on a match the callee's current class,
/// `level` superclass steps up the receiver's class, then a call of the
/// cell's entry address; otherwise a call of the polymorphic stub
/// (`BlockWord::PolymorphicStub`), which finds the site's entry for the
/// guard in its block or the global cache's mirror, or has the miss leaf
/// decide the send (`jit::targets`). The
/// frame register moves to the callee's register 0 on the send's slots
/// for the call and back after it, the receiver and the current class
/// travelling in the roles' `callee_receiver` and `callee_class`, and the
/// value the callee returns is stored into the place of `destination`. A
/// send whose site is uncached -- the reference lowering's, or past its
/// family's range -- exits, and so does one whose arguments cannot be
/// placed without a register to spare, and one a placement of whose
/// arguments, or whose call past them, writes the receiver's register, which
/// the interpreter reads again after a refused call. No send compiled from
/// source has its receiver there
/// (`r[vm.compiler.argument-slots-top-live-registers]`).
pub(super) fn send_public(
    body: &mut BodyAssembler,
    selector: Symbol,
    receiver_register: u16,
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
    call_site: CallSite,
) -> Lowering {
    // Optimized code's calls write no word a value lies in.
    if !body.macro_assembler.frame_layout().passes_at_the_end {
        let writes_the_receiver = (argument_base..)
            .zip(argument_sources)
            .any(|(slot, source)| slot == receiver_register && *source != slot);
        let past_the_slots =
            usize::from(receiver_register) >= usize::from(argument_base) + argument_sources.len();
        if writes_the_receiver || past_the_slots {
            return Lowering::Exit;
        }
    }
    let receiver = Receiver::Operand(body.operand(receiver_register));
    send_through_cell(
        body,
        selector,
        receiver,
        argument_base,
        argument_sources,
        destination,
        call_site,
    )
}

/// `SendLexical` through its site's cell, as `inline_cache::send_lexical`
/// sends it (§5.7-§5.9): the receiver the enclosing object at `depth`
/// (`MacroAssembler::load_enclosing_object`), and the guard the cell's
/// `chain_start` chooses -- N's application word at a private site, N
/// found by `MacroAssembler::load_lexical_class`, and the enclosing
/// object's guard at every other, a vacant one included, whose guard
/// nothing matches, so that the miss leaf decides its first send as
/// `send_lexical_first` does. On a match the callee's current class is
/// `level` steps up from N, or from the enclosing object's class. A
/// body-less declaration's own code walks out from its declaration's
/// scope and runs its lexical sends uncached, so they exit, as does an
/// uncached site.
pub(super) fn send_lexical(
    body: &mut BodyAssembler,
    selector: Symbol,
    depth: u16,
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
    call_site: CallSite,
) -> Lowering {
    if body.declaration_code {
        return Lowering::Exit;
    }
    let receiver = Receiver::Lexical {
        depth,
        receiver: body.receiver_operand(),
        current_class: body.current_class_operand(),
    };
    send_through_cell(
        body,
        selector,
        receiver,
        argument_base,
        argument_sources,
        destination,
        call_site,
    )
}

/// `SendSuper` through its site's cell, as `inline_cache::send_super`
/// sends it (§5.10): S, the superclass of the frame's current class
/// (`interpreter::sends::super_start`), its application word compared
/// with the cell's guard, and on a match the callee's current class
/// `level` steps up from S, the receiver `self`. A frame with no current
/// class, or whose current class has no superclass, exits before
/// anything is written, so that the interpreter raises the error; so does
/// an uncached site.
pub(super) fn send_super(
    body: &mut BodyAssembler,
    selector: Symbol,
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
    call_site: CallSite,
) -> Lowering {
    let receiver = Receiver::Super {
        receiver: body.receiver_operand(),
        current_class: body.current_class_operand(),
    };
    send_through_cell(
        body,
        selector,
        receiver,
        argument_base,
        argument_sources,
        destination,
        call_site,
    )
}

/// An initializer invocation -- `InitializeInstance`, `InitializeSuperclass`
/// or `InitializeAppliedLevel` -- as a compiled call of the body it
/// decides (`docs/design/execution.md`, "Sends in machine code"): its
/// arguments placed where its callee lies -- `slots`, the argument slots
/// and the registers their sources are, or, for `InitializeInstance`,
/// `None`, the factory's own arguments, which baseline code copies above its
/// window, where `Mutator::push_above` pushes the initializer, once the stack
/// is found to have room for them -- then the initializer leaf (`Leaf::Initializer`),
/// which decides the invocation as `vm.rs`'s arm does and answers the callee's
/// machine entry, compiling it at its second entry, with its receiver, its
/// level and its kind handed over in the machine words; or, for a decision
/// that runs no code, the stub answering its receiver, the instance; or 0, at
/// which the invocation exits, nothing written but the argument slots, so that
/// the interpreter decides it again and raises its error or pushes the body.
/// The callee is called as a send's is, and its value stored into the place of
/// `destination`. A placement that needs a register to spare exits.
///
/// The leaf is handed over the instance and the class object the decision
/// starts from (`InitializerStart::operands`) on its own path alone: a hit
/// needs neither in the machine words.
///
/// Before the leaf, an invocation whose start `start` names reads its
/// initializer cell (`docs/design/dispatch.md`, "The initializer cell"):
/// where the start's application word is the guard of the site's cell, or
/// of one of the cells of a site that holds several records, in their
/// order -- a record whose body takes the arguments placed -- every level
/// the record's walk holds reads again as it does, and the cell names an
/// entry, it calls that entry on the level the cell's steps above the
/// start, the kind the cell holds handed over in the machine words as the
/// leaf hands it, and calls no leaf. Every other invocation calls the
/// leaf, which reads the records again in Rust and decides where none
/// stands for the invocation: a record machine code may not take, one
/// whose levels read otherwise, a site of an application it holds no
/// record of, and a megamorphic site.
pub(super) fn initialize(
    body: &mut BodyAssembler,
    start: InitializerStart,
    slots: Option<(u16, &[u16])>,
    destination: u16,
    call_site: CallSite,
) -> Lowering {
    let program_counter = body.program_counter;
    let argument_count = body.argument_count;
    let passes_at_the_end = body.macro_assembler.frame_layout().passes_at_the_end;
    let above_the_window = slots.is_none() && !passes_at_the_end;
    let (argument_base, count) = match slots {
        Some((argument_base, sources)) => {
            let Ok(count) = u16::try_from(sources.len()) else {
                return Lowering::Exit;
            };
            let first = callee_slot(&body.macro_assembler, argument_base, count);
            let placement = Placement::of_arguments(body, first, sources);
            if placement.impossible {
                return Lowering::Exit;
            }
            place(&mut body.macro_assembler, &placement);
            (argument_base, count)
        }
        None if passes_at_the_end => {
            let sources: Vec<u16> = (0..argument_count).collect();
            let first = callee_slot(&body.macro_assembler, body.window_end, argument_count);
            let placement = Placement::of_arguments(body, first, &sources);
            place(&mut body.macro_assembler, &placement);
            (body.window_end, argument_count)
        }
        None => {
            let argument_base = body.window_end;
            if argument_base.checked_add(argument_count).is_none() {
                return Lowering::Exit;
            }
            copy_above_window(body, argument_base);
            (argument_base, argument_count)
        }
    };
    let cell = site_index(body.feedback_base, body.family_size, call_site)
        .and_then(|index| index.checked_mul(CELL_BYTES))
        .and_then(|bytes| u32::try_from(bytes).ok());
    let destination = body.result_operand(destination);
    let handed = start.operands();
    let start = match (start, body.role) {
        // Only a factory's body runs on a class object for certain: a
        // crafted image's `InitializeInstance` elsewhere calls the leaf.
        (InitializerStart::Receiver { .. }, BodyRole::Factory)
        | (InitializerStart::Superclass { .. } | InitializerStart::AppliedLevel { .. }, _) => {
            cell.map(|cell| (start, cell))
        }
        _ => None,
    };
    let leaf = Leaf::Initializer.index();
    let Some((start, cell)) = start else {
        body.macro_assembler
            .call_deciding_leaf(leaf, handed, program_counter);
        call_decided(body, argument_base, count, destination, INITIALIZER_CALLEE);
        return Lowering::Transfer;
    };
    // The hit falls into the call, and the call returns into the code after
    // the instruction: the leaf's call and a pass's store lie out of line.
    let InitializerMisses { missed, passes } = initializer_hit(body, start, cell);
    let macro_assembler = &mut body.macro_assembler;
    let assembler = macro_assembler.assembler();
    let (call, done) = (assembler.label(), assembler.label());
    macro_assembler.call_deciding_leaf_out_of_line(missed, leaf, handed, program_counter, call);
    macro_assembler.assembler().bind(call);
    call_loaded(body, argument_base, count, destination, INITIALIZER_CALLEE);
    let macro_assembler = &mut body.macro_assembler;
    macro_assembler.answer_callee_receiver_out_of_line(passes, destination, above_the_window, done);
    macro_assembler.assembler().bind(done);
    Lowering::Transfer
}

/// The class object an initializer invocation's decision starts at
/// (`Mutator::decide_instance_initializer_cached` and its two siblings),
/// where machine code can find it.
#[derive(Clone, Copy)]
pub(super) enum InitializerStart {
    /// `InitializeInstance`'s: `class`, the factory's receiver;
    /// `instance` the instance it initializes.
    Receiver { instance: Operand, class: Operand },
    /// `InitializeSuperclass`'s: `steps` above `current_class`, the
    /// code's; `instance` its receiver.
    Superclass {
        steps: u16,
        instance: Operand,
        current_class: Operand,
    },
    /// `InitializeAppliedLevel`'s, a level a `<:` clause added: `steps`
    /// above `current_class`, as `Superclass`'s.
    AppliedLevel {
        steps: u16,
        instance: Operand,
        current_class: Operand,
    },
}

impl InitializerStart {
    /// What the initializer leaf is handed over: the instance to
    /// initialize, and the class object the decision starts from.
    fn operands(self) -> [Operand; 2] {
        match self {
            InitializerStart::Receiver { instance, class } => [instance, class],
            InitializerStart::Superclass {
                instance,
                current_class,
                ..
            }
            | InitializerStart::AppliedLevel {
                instance,
                current_class,
                ..
            } => [instance, current_class],
        }
    }
}

/// Where the straight line of an initializer cell's hit leaves it, each a
/// label of code out of line.
struct InitializerMisses {
    /// The cell holds nothing machine code may take: the leaf decides.
    missed: Label,
    /// The record answers the instance and runs no code.
    passes: Label,
}

/// The initializer cell's hit, laid out before the callee's call: the
/// start found, the cell whose guard is its application word selected
/// (`MacroAssembler::select_initializer_cell`), its walk read again, the
/// level found the cell's steps above the start, the cell's entry checked
/// to be one, then the callee's receiver, level and kind set as the leaf
/// sets them, falling through to the call.
fn initializer_hit(
    body: &mut BodyAssembler,
    start: InitializerStart,
    cell: u32,
) -> InitializerMisses {
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let (receiver, class) = (roles.callee_receiver(), roles.callee_class());
    // The selected cell's address lies in `entry` until the entry's load.
    let (guard, cells, level, entry) = (
        roles.send_guard,
        roles.send_cells,
        roles.send_level,
        roles.send_entry,
    );
    let cell_word = |displacement: i32| Memory {
        base: entry,
        displacement,
    };
    let assembler = macro_assembler.assembler();
    let (passes, missed) = (assembler.label(), assembler.label());
    match start {
        InitializerStart::Receiver {
            instance,
            class: factory_class,
        } => {
            macro_assembler.load_operand(class, factory_class);
            macro_assembler.load_operand(receiver, instance);
        }
        InitializerStart::Superclass {
            steps,
            instance,
            current_class,
        }
        | InitializerStart::AppliedLevel {
            steps,
            instance,
            current_class,
        } => {
            let layout = Heap::machine_layout();
            macro_assembler.load_operand(class, current_class);
            let assembler = macro_assembler.assembler();
            assembler.test_immediate(class, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, missed);
            assembler.move_immediate(level, u64::from(steps));
            macro_assembler.walk_superclasses(class, level, missed);
            macro_assembler.load_operand(receiver, instance);
        }
    }
    macro_assembler.load_site_cell(entry, cells, cell);
    macro_assembler.select_initializer_cell([entry, cells, guard, level], class, missed);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, level, cell_word(CELL_LEVEL));
    macro_assembler.compare_initializer_walk(class, level, missed);
    // A record that answers the instance runs no code: stored without a
    // call (`initialize`).
    let assembler = macro_assembler.assembler();
    assembler.test_immediate(level, LEVEL_PASSES);
    assembler.jump_if(Condition::NotEqual, passes);
    assembler.and_immediate(level, LEVEL_STEPS_MASK);
    macro_assembler.walk_superclasses(class, level, missed);
    // The kind the callee's prologue records, as the leaf hands it over
    // (`Heap::hand_machine_initializer`), read before the entry's load
    // takes the cell's register.
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, level, cell_word(CELL_CHAIN_START));
    assembler.load(Width::Word64, entry, cell_word(CELL_ENTRY));
    assembler.compare_immediate(entry, 0);
    assembler.jump_if(Condition::Equal, missed);
    macro_assembler.load_machine_words(guard);
    macro_assembler.assembler().store(
        Width::Word64,
        MacroAssembler::machine_word(guard, MachineWord::CalleeKind),
        level,
    );
    macro_assembler.count_compiled_call();
    InitializerMisses { missed, passes }
}

/// The call of the callee a leaf decided and answered in `leaf_result`
/// -- its machine entry, or a stub's -- with its receiver and current
/// class in the machine words, its register 0 at `argument_base`, where
/// `count` arguments lie, and its value stored into `destination`; or, for
/// 0, an exit before anything is written but what the instruction placed
/// for its callee, so that the interpreter decides the instruction again.
/// The tail of a future's forcing (`closures::resolve_future`) and of an
/// initializer invocation without a cell, whose callee a listing names
/// `callee`.
pub(super) fn call_decided(
    body: &mut BodyAssembler,
    argument_base: u16,
    count: u16,
    destination: Operand,
    callee: &'static str,
) {
    body.macro_assembler
        .load_decided_callee(body.program_counter);
    call_loaded(body, argument_base, count, destination, callee);
}

/// `call_decided`'s call, once the callee's entry, receiver and class are in
/// their roles, from the leaf (`MacroAssembler::load_decided_callee`) or from
/// an initializer cell's hit.
fn call_loaded(
    body: &mut BodyAssembler,
    argument_base: u16,
    count: u16,
    destination: Operand,
    callee: &'static str,
) {
    let roles = body.macro_assembler.roles();
    // After the last exit, as every template's store into its frame: the
    // leaf decided without reading it.
    store_program_counter(body);
    // No send's cell named the callee: a stub that refuses it says so.
    body.macro_assembler
        .assembler()
        .move_immediate(roles.send_cells, 0);
    call_on_slots(
        body,
        (argument_base, count),
        roles.send_entry,
        Annotation::Target(callee),
    );
    body.macro_assembler
        .store_operand(destination, roles.leaf_result);
}

/// The call of the callee at the address in `target`, its `count`
/// arguments laid from the register `argument_base` on, or at the end of a
/// frame that passes them there (`callee_slot`): the frame register at the
/// callee's register 0 and the stack pointer where the call pushes the return
/// address into the word past the arguments (`MacroAssembler::stand_at_call`)
/// -- where it stands all along where they end at the frame's extent --, for
/// the call alone; after it both are where they were. `annotation` names the
/// callee in a listing.
fn call_on_slots(
    body: &mut BodyAssembler,
    (argument_base, count): (u16, u16),
    target: Register,
    annotation: Annotation,
) {
    let macro_assembler = &mut body.macro_assembler;
    let callee = callee_slot(macro_assembler, argument_base, count);
    let slots = register_displacement(i32::from(callee.0));
    let frame = macro_assembler.roles().frame;
    macro_assembler.assembler().add_immediate(frame, slots);
    if !macro_assembler.frame_layout().passes_at_the_end {
        macro_assembler.stand_at_call(count);
    }
    body.call_send(target, Some(annotation));
    let macro_assembler = &mut body.macro_assembler;
    macro_assembler.assembler().add_immediate(frame, -slots);
    macro_assembler.stand_at_extent();
    #[cfg(test)]
    macro_assembler.fill_unlisted_words();
    #[cfg(debug_assertions)]
    give_back_dead_registers(body, (argument_base, count));
}

/// The word of the frame register 0 of a callee taking `count` arguments lies
/// at, the first of them if it takes any: that many before the end of a frame
/// that passes them there (`FrameLayout::callee_register`), and otherwise the
/// first of the slots from `argument_base` on.
fn callee_slot(macro_assembler: &MacroAssembler, argument_base: u16, count: u16) -> FrameSlot {
    match macro_assembler.frame_layout().callee_register(count) {
        Some(register) => FrameSlot(
            u16::try_from(register)
                .expect("internal: a frame of optimized code is numbered in 16 bits"),
        ),
        None => macro_assembler.frame_operand_slot(argument_base),
    }
}

/// `InitializeInstance`'s placement: the factory's own arguments, its
/// `argument_count` first registers, copied from where they lie into the
/// registers from `argument_base`, its window's end, once the
/// activation stack's ordinary room is found to reach past them -- the room
/// the callee's prologue checks for its whole frame only after they are
/// written -- and an exit that re-executes the instruction otherwise, nothing
/// written, so that the interpreter's push grows the stack or raises.
fn copy_above_window(body: &mut BodyAssembler, argument_base: u16) {
    let program_counter = body.program_counter;
    let argument_count = body.argument_count;
    let arguments: Vec<Operand> = (0..argument_count)
        .map(|argument| body.operand(argument))
        .collect();
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let value = roles.placement[0];
    let extent = roles.frame_extent;
    let machine_words = roles.idiom_scratch;
    macro_assembler.load_machine_words(machine_words);
    let assembler = macro_assembler.assembler();
    assembler.move_register(extent, roles.frame);
    assembler.add_immediate(
        extent,
        register_displacement(i32::from(argument_base) + i32::from(argument_count)),
    );
    assembler.compare_memory(
        extent,
        MacroAssembler::machine_word(machine_words, MachineWord::OrdinaryStackEnd),
    );
    // Past the ordinary end the growth leaf makes the room; only where the
    // ordinary room cannot hold the arguments does the instruction go to
    // the interpreter, nothing written. No register lives across the call
    // but the pinned ones and an operand's, which a leaf call keeps
    // (`Roles::takes_operand`).
    let grow = macro_assembler.assembler().label();
    let rejoin = macro_assembler.assembler().label();
    macro_assembler.assembler().jump_if(Condition::Below, grow);
    macro_assembler.assembler().bind(rejoin);
    macro_assembler.call_leaf_out_of_line_or_exit(
        grow,
        Leaf::GrowStack.index(),
        [
            LeafArgument::Register(extent),
            LeafArgument::Immediate(0),
            LeafArgument::Immediate(0),
        ],
        program_counter,
        rejoin,
    );
    // Past the frame's extent, so the stack pointer goes past them first; the
    // call's return puts it back, and the way that calls nothing itself
    // (`initialize`).
    macro_assembler.stand_after(i32::from(argument_base) + i32::from(argument_count));
    for (slot, argument) in (argument_base..).zip(arguments) {
        let value = macro_assembler.operand_in_register(argument, value);
        macro_assembler.store_frame_register(slot, value);
    }
}

/// The name a listing gives the callee the initializer leaf decided.
const INITIALIZER_CALLEE: &str = "initializer-callee";

/// The name a listing gives the callee the forcing leaf decided.
pub(super) const FORCING_CALLEE: &str = "forcing-callee";

/// What a send's miss hands the polymorphic stub besides the cell and the
/// guard (`jit::targets`): its key past the guard -- the selector's index
/// above the rule's tag -- in `send_key`, and in `callee_class` N or S.
#[derive(Clone, Copy)]
enum MissBlock {
    /// The key alone: `callee_class` already holds what the stub needs --
    /// S, a private site's N -- or nothing it reads, at a public site.
    Key(u64),
    /// A lexical site that is not private: its key, and N at `depth`,
    /// which the global cache's `Lexical` rule carries and which only the
    /// miss needs, so that a hit never computes it; `nil` where N does
    /// not exist.
    Lexical {
        depth: u16,
        current_class: Operand,
        key: u64,
    },
    /// A private lexical site whose N does not exist: `nil` for the guard,
    /// which no cell holds, and for N, and the key.
    NoLexicalClass(u64),
}

/// The send through its site's cell that `send_public`, `send_lexical`
/// and `send_super` lower: the receiver found -- and for `super` S --
/// before any argument is placed, so that an exit leaves the frame as it
/// was; the arguments placed; the guard `receiver` says compared with the
/// cell's; then the call of the cell's entry on a match whose level
/// exists, of the polymorphic stub otherwise, entered with what it needs
/// to find the send's entry itself (`MissBlock`): the cell's address, the
/// guard compared, the selector and the rule's tag, and N or S. A level
/// that does not exist is the miss of the site's own entry, whose cell
/// holds a guard, so that the stub goes to the miss leaf before it reads
/// anything but the cell.
fn send_through_cell(
    body: &mut BodyAssembler,
    selector: Symbol,
    receiver: Receiver,
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
    call_site: CallSite,
) -> Lowering {
    let Some(index) = site_index(body.feedback_base, body.family_size, call_site) else {
        return Lowering::Exit;
    };
    let Ok(cell) = index
        .checked_mul(CELL_BYTES)
        .map_or(Err(()), |bytes| u32::try_from(bytes).map_err(|_| ()))
    else {
        return Lowering::Exit;
    };
    let Ok(count) = u16::try_from(argument_sources.len()) else {
        return Lowering::Exit;
    };
    let first = callee_slot(&body.macro_assembler, argument_base, count);
    let placement = Placement::of_arguments(body, first, argument_sources);
    if placement.impossible {
        return Lowering::Exit;
    }
    let program_counter = body.program_counter;
    let destination = body.result_operand(destination);
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let (value, class) = (roles.callee_receiver(), roles.callee_class());
    let (guard, cells, level, entry, key) = (
        roles.send_guard,
        roles.send_cells,
        roles.send_level,
        roles.send_entry,
        roles.send_key,
    );
    let key_of = |rule: CacheRule| ((selector.index() as u64) << RULE_TAG_BITS) | rule_tag(rule);
    match receiver {
        Receiver::Operand(operand) => macro_assembler.load_operand(value, operand),
        Receiver::Lexical {
            depth,
            receiver,
            current_class,
        } => macro_assembler.load_enclosing_object(value, receiver, current_class, depth),
        Receiver::Super {
            receiver,
            current_class,
        } => {
            macro_assembler.load_superclass(class, current_class, program_counter);
            macro_assembler.load_operand(value, receiver);
        }
    }
    place(macro_assembler, &placement);
    let polymorphic_stub = macro_assembler.block_word(BlockWord::PolymorphicStub);
    let cell_word = |displacement: i32| Memory {
        base: cells,
        displacement,
    };
    let assembler = macro_assembler.assembler();
    let (call, hit, missed) = (assembler.label(), assembler.label(), assembler.label());
    // The callee is entered with its site's own cell, which the leaf
    // stub's leaf runs a slot accessor straight from, and the polymorphic
    // stub reads it.
    macro_assembler.load_site_cell(cells, cells, cell);
    // The miss blocks, laid out after the hit.
    let mut misses: Vec<(Label, MissBlock)> = Vec::new();
    match receiver {
        Receiver::Operand(_) => {
            let public = macro_assembler.assembler().label();
            misses.push((public, MissBlock::Key(key_of(CacheRule::Public))));
            macro_assembler.compare_receiver_guard(guard, value, cell_word(CELL_GUARD), public);
            macro_assembler.load_class(class, value);
        }
        Receiver::Lexical {
            depth,
            current_class,
            ..
        } => {
            let assembler = macro_assembler.assembler();
            let (private, lexical, private_missed, no_lexical_class) = (
                assembler.label(),
                assembler.label(),
                assembler.label(),
                assembler.label(),
            );
            misses.push((
                lexical,
                MissBlock::Lexical {
                    depth,
                    current_class,
                    key: key_of(CacheRule::Lexical(DispatchId::NONE)),
                },
            ));
            misses.push((
                private_missed,
                MissBlock::Key(key_of(CacheRule::LexicalPrivate)),
            ));
            misses.push((
                no_lexical_class,
                MissBlock::NoLexicalClass(key_of(CacheRule::LexicalPrivate)),
            ));
            // The chain start's bit N's sets: the word holds a private or
            // `super` slot accessor's recorded guard above it.
            assembler.load(Width::Word64, level, cell_word(CELL_CHAIN_START));
            assembler.test_immediate(level, ChainStart::LexicalClass as i32);
            assembler.jump_if(Condition::NotEqual, private);
            macro_assembler.compare_receiver_guard(guard, value, cell_word(CELL_GUARD), lexical);
            macro_assembler.load_class(class, value);
            let assembler = macro_assembler.assembler();
            assembler.jump(hit);
            assembler.bind(private);
            macro_assembler.load_lexical_class(class, current_class, depth, no_lexical_class);
            macro_assembler.compare_application_word(
                guard,
                class,
                cell_word(CELL_GUARD),
                private_missed,
            );
        }
        Receiver::Super { .. } => {
            let superclass = macro_assembler.assembler().label();
            misses.push((superclass, MissBlock::Key(key_of(CacheRule::Super))));
            macro_assembler.compare_application_word(
                guard,
                class,
                cell_word(CELL_GUARD),
                superclass,
            );
        }
    }
    let assembler = macro_assembler.assembler();
    let missed_own = assembler.label();
    assembler.bind(hit);
    assembler.load(Width::Word64, level, cell_word(CELL_LEVEL));
    macro_assembler.walk_superclasses(class, level, missed_own);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, entry, cell_word(CELL_ENTRY));
    macro_assembler.count_compiled_call();
    macro_assembler.assembler().jump(call);
    let nil = Immediate::NIL.bits();
    for (label, block) in misses {
        macro_assembler.assembler().bind(label);
        match block {
            MissBlock::Key(word) => macro_assembler.assembler().move_immediate(key, word),
            MissBlock::Lexical {
                depth,
                current_class,
                key: word,
            } => {
                let (absent, found) = {
                    let assembler = macro_assembler.assembler();
                    (assembler.label(), assembler.label())
                };
                macro_assembler.load_lexical_class(class, current_class, depth, absent);
                let assembler = macro_assembler.assembler();
                assembler.jump(found);
                assembler.bind(absent);
                assembler.move_immediate(class, nil);
                assembler.bind(found);
                assembler.move_immediate(key, word);
            }
            MissBlock::NoLexicalClass(word) => {
                let assembler = macro_assembler.assembler();
                assembler.move_immediate(guard, nil);
                assembler.move_immediate(class, nil);
                assembler.move_immediate(key, word);
            }
        }
        macro_assembler.assembler().jump(missed);
    }
    let assembler = macro_assembler.assembler();
    // A level the chain of the site's own entry lacks: that entry's cell
    // holds a guard, so the stub goes to the miss leaf before it reads
    // the key.
    assembler.bind(missed_own);
    assembler.move_immediate(key, 0);
    assembler.bind(missed);
    macro_assembler.annotate(Annotation::Stub(BlockWord::PolymorphicStub.name()));
    macro_assembler
        .assembler()
        .load(Width::Word64, entry, polymorphic_stub);
    macro_assembler.assembler().bind(call);
    store_program_counter(body);
    call_on_slots(
        body,
        (argument_base, count),
        entry,
        Annotation::Cell {
            site: call_site.number,
        },
    );
    let macro_assembler = &mut body.macro_assembler;
    macro_assembler.store_operand(destination, roles.leaf_result);
    Lowering::Transfer
}

/// A debug build's poison over the registers a callee that lay on the
/// send's slots gives back, its header's register on: the dead register's
/// word, as the interpreter's pop writes it (`Heap::pop_activation`'s
/// `FrameStack::give_back_dead_registers`, from the callee's header to
/// the top it was pushed at), so that a read of one is refused. The
/// sender's own window is what its code can read; past it lie the
/// registers of a frame below, which its own callee's return, compiled
/// or popped by the loop, poisons in turn before that frame runs again.
/// Of a frame that passes its arguments at its end the callee had those
/// words alone. The value register is left alone.
#[cfg(debug_assertions)]
fn give_back_dead_registers(body: &mut BodyAssembler, (argument_base, count): (u16, u16)) {
    let layout = body.macro_assembler.frame_layout();
    let given_back = match layout.callee_register(count) {
        Some(callee) => {
            crate::heap::register_number(callee as usize)
                ..crate::heap::register_number(layout.extent as usize)
        }
        None => argument_base.saturating_add(count)..body.window_end,
    };
    let macro_assembler = &mut body.macro_assembler;
    let roles = macro_assembler.roles();
    let poison = roles.poison;
    let assembler = macro_assembler.assembler();
    assembler.move_immediate(poison, crate::heap::Word::DEAD_REGISTER_BITS);
    for register in given_back {
        assembler.store(Width::Word64, frame_slot(roles.frame, register), poison);
    }
}

/// Moves each source of `placement` into its slot: every source that lies
/// in a slot loaded before any slot is stored when they fit the placement
/// registers, one after another otherwise, which a send does only where no
/// slot written is a source still to be read (`Placement::impossible`). A
/// source in a machine register is stored from there, and no store writes
/// it. The constants come last, when no register is taken any more.
fn place(macro_assembler: &mut MacroAssembler, placement: &Placement) {
    let mut free = macro_assembler.roles().placement.into_iter();
    let in_slots = placement
        .moves
        .iter()
        .filter(|(source, _)| matches!(source, Operand::Slot(_)))
        .count();
    if in_slots <= free.len() {
        let mut held = Vec::with_capacity(placement.moves.len());
        for (source, slot) in &placement.moves {
            let register = match source {
                Operand::Slot(_) => {
                    let through = free
                        .next()
                        .expect("internal: the sources in slots fit the placement registers");
                    macro_assembler.operand_in_register(*source, through)
                }
                Operand::Register(register) => *register,
                Operand::Constant(_) => continue,
            };
            held.push((register, *slot));
        }
        for (register, slot) in held {
            macro_assembler.store_physical_register(slot.0, register);
        }
    } else {
        let [through, ..] = macro_assembler.roles().placement;
        for (source, slot) in &placement.moves {
            if matches!(source, Operand::Constant(_)) {
                continue;
            }
            let register = macro_assembler.operand_in_register(*source, through);
            macro_assembler.store_physical_register(slot.0, register);
        }
    }
    for (source, slot) in &placement.moves {
        if let Operand::Constant(word) = source {
            macro_assembler.store_physical_word(slot.0, *word);
        }
    }
}
