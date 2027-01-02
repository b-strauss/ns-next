//! The stubs a send's cell names for a site that holds no entry of its
//! own (`docs/design/execution.md`, "Sends in machine code"): the
//! polymorphic stub, which every send whose guard is not its cell's calls
//! and which scans a polymorphic site's block of four cells, and the
//! megamorphic stub, which probes the global cache's mirror for a
//! megamorphic site. Each continues as the send's hit would -- the
//! callee's current class `level` superclass steps up the chain's start,
//! then a jump to the entry the cell or row found records -- and a miss
//! in either goes to the miss leaf (`stubs::emit_miss`), which decides the
//! send as the interpreter's miss does.
//!
//! A stub is a lowering of `inline_cache::decided_miss`'s first two
//! steps, never a decision of its own: a block cell and a global row copy
//! what their entries record, and the stubs compare the key the
//! interpreter files the send under -- the polymorphic stub the guard the
//! site's cells compare, the megamorphic stub the key `GlobalCache::group`
//! hashes -- so that a hit is an entry the lookup recorded for exactly
//! that key. A stub stores into no frame and calls no leaf before its
//! miss, so that a miss, refused, leaves the sender's registers as they
//! were.
//!
//! Both are entered as the callee is -- the frame register at the
//! callee's register 0 on the send's slots, the send's return address
//! where the call left it, in the callee's frame past the arguments or in
//! the register the architecture's call leaves it in -- and with what the
//! send found in the roles
//! (`jit::sends`): `send_cells` the site's cell's address, `send_guard`
//! the word the send compared with it, `send_key` the selector's index
//! above the rule's tag (`inline_cache::rule_tag`), `callee_receiver` the
//! receiver and `callee_class`, at a `super` site S and at a lexical one
//! N -- `nil` where N does not exist.
//!
//! Beside them lie the stubs a cell names for a target that is no method
//! with code (`assemble_accessor_stubs`): a getter, a setter, a quick
//! method, a method that is a leaf-safe mirror row, and the leaf stub,
//! which runs `act`'s arm through the leaf shim.

use ns_assembler::{Assembled, Condition, Label, Memory, Register, Width};

use super::SHIFTED_SLOTS;
use super::float_operations::FloatOperation;
use super::floats::{self, Declines, FloatRegisters};
use super::integer_operations::{IntegerRowOperation, SmallIntegerOperation};
use super::leaves::Leaf;
use super::macro_assembler::{
    Abi, IntegerRegisters, KnownSmallIntegers, LeafArgument, MacroAssembler, NO_VALUE_IMMEDIATE,
    ROW_DECLINED_IMMEDIATE, Roles, register_displacement,
};
use super::stubs::{BlockWord, ExitKind, emit_miss, finish_stub};
use crate::builtins::primitive::{
    MIRROR, MachineCall, MirrorPrimitive, ROW_STUB_COUNT, RowStub, mirror_entry,
};
use crate::heap::machine_words::MachineWord;
use crate::interpreter::inline_cache::POLYMORPHIC_WIDTH;
use crate::interpreter::inline_cache::cells::{
    BLOCK_BYTES, CELL_BYTES, CELL_WORDS, CHAIN_START_BITS, MAXIMUM_GLOBAL_ROWS, ROW_BYTES,
    ROW_WORDS, VACANT_GUARD,
};
use crate::interpreter::inline_cache::{RULE_TAG_BITS, RULE_TAG_LEXICAL, RULE_TAG_MASK};
use crate::mixin::AccessorKind;
use crate::trace_events::Annotation;
use crate::types::BuiltinClass;

/// The bytes of a word.
const WORD_BYTES: i32 = 8;

/// A cell's words' displacements from its start (`Cell`'s order).
const CELL_GUARD: i32 = 0;
const CELL_ENTRY: i32 = WORD_BYTES;
const CELL_LEVEL: i32 = 2 * WORD_BYTES;
const CELL_CHAIN_START: i32 = 3 * WORD_BYTES;

/// A global row's words' displacements from its start (`GlobalRow`'s
/// order).
const ROW_GUARD: i32 = 0;
const ROW_SELECTOR: i32 = WORD_BYTES;
const ROW_RULE: i32 = 2 * WORD_BYTES;
const ROW_ENTRY: i32 = 3 * WORD_BYTES;
const ROW_LEVEL: i32 = 4 * WORD_BYTES;
const ROW_CHAIN_START: i32 = 5 * WORD_BYTES;

const _: () = assert!(CELL_WORDS == 4 && ROW_WORDS == 8);

/// How far a block's number is shifted to be its cells' offset.
const BLOCK_SHIFT: u8 = 7;

/// How far a group's index is shifted to be its first row's offset: a
/// group is two rows.
const GROUP_SHIFT: u8 = 7;

const _: () = assert!(1 << BLOCK_SHIFT == BLOCK_BYTES && 1 << GROUP_SHIFT == 2 * ROW_BYTES);

/// The bytes of a cell and of a row, as displacements.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a cell is four words, asserted above"
)]
const CELL_STEP: i32 = CELL_BYTES as i32;
#[expect(
    clippy::cast_possible_truncation,
    reason = "a row is eight words, asserted above"
)]
const ROW_STEP: i32 = ROW_BYTES as i32;

/// The cell guard no compared word is, sign-extended from 32 bits.
const VACANT_GUARD_IMMEDIATE: i32 = -1;

const _: () = assert!(VACANT_GUARD == u64::MAX);

/// The bit of a rule's tag set exactly for a private lexical rule's and a
/// `super` rule's, whose chain starts at the class the send found -- N
/// or S, in `callee_class` -- rather than at the receiver's class.
const CHAIN_START_FOUND_BIT: i32 = 2;

/// How far the product is shifted right to bring the bits `GlobalCache`'s
/// hasher rotates down (`hash::FINISH_ROTATION`) to the bottom: the group
/// index takes no more of them than the rotation brings down, so the
/// shift, which fills the top with sign bits instead of the rotation's
/// low bits, answers the same index.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a rotation of a 64-bit word is below 64"
)]
const GROUP_HASH_SHIFT: u8 = (u64::BITS - crate::hash::FINISH_ROTATION) as u8;

const _: () = assert!(MAXIMUM_GLOBAL_ROWS / 2 <= 1 << crate::hash::FINISH_ROTATION);

/// The polymorphic stub (`BlockWord::PolymorphicStub`), which a send whose
/// guard is not its cell's calls -- every send at a site that holds no
/// entry of its own, whose cell's guard no compared word is. A site with
/// an entry of its own missed it, and a vacant one has nothing to find,
/// so both go to the miss; a megamorphic site's cell names the
/// megamorphic stub, which it jumps to; a polymorphic one's names this
/// stub, which scans the four cells of the block the cell's `level`
/// numbers for the send's guard, as `InlineCaches::polymorphic_hit`
/// scans the block's entries, and continues at the first that holds it.
pub(crate) fn assemble_polymorphic_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    let roles = macro_assembler.roles();
    let (cell, guard, entry) = (roles.send_cells, roles.send_guard, roles.send_entry);
    let scratch = roles.idiom_scratch;
    let polymorphic_stub = macro_assembler.block_word(BlockWord::PolymorphicStub);
    let blocks = macro_assembler.block_word(BlockWord::PolymorphicBlocks);
    let word = |displacement: i32| Memory {
        base: cell,
        displacement,
    };
    let assembler = macro_assembler.assembler();
    let (miss, scan, hit) = (assembler.label(), assembler.label(), assembler.label());
    assembler.load(Width::Word64, entry, word(CELL_GUARD));
    assembler.compare_immediate(entry, VACANT_GUARD_IMMEDIATE);
    assembler.jump_if(Condition::NotEqual, miss);
    assembler.load(Width::Word64, entry, word(CELL_ENTRY));
    assembler.compare_immediate(entry, 0);
    assembler.jump_if(Condition::Equal, miss);
    assembler.compare_memory(entry, polymorphic_stub);
    assembler.jump_if(Condition::Equal, scan);
    assembler.jump_register(entry);
    assembler.bind(scan);
    assembler.load(Width::Word64, cell, word(CELL_LEVEL));
    assembler.shift_left(cell, BLOCK_SHIFT);
    assembler.load(Width::Word64, scratch, blocks);
    assembler.add(cell, scratch);
    let found: Vec<Label> = (0..POLYMORPHIC_WIDTH).map(|_| assembler.label()).collect();
    for (slot, label) in (0..).zip(&found) {
        assembler.compare_memory(guard, word(slot * CELL_STEP));
        assembler.jump_if(Condition::Equal, *label);
    }
    assembler.jump(miss);
    for (slot, label) in (0..).zip(&found).skip(1) {
        assembler.bind(*label);
        assembler.add_immediate(cell, slot * CELL_STEP);
        assembler.jump(hit);
    }
    assembler.bind(found[0]);
    assembler.bind(hit);
    split_rule_tag(&mut macro_assembler);
    emit_hit(
        &mut macro_assembler,
        CELL_LEVEL,
        CELL_ENTRY,
        CELL_CHAIN_START,
        miss,
    );
    macro_assembler.assembler().bind(miss);
    emit_miss(&mut macro_assembler);
    finish_stub(macro_assembler)
}

/// The megamorphic stub, which a megamorphic site's cell names
/// (`jit::cell_entry`): the key `inline_cache::decided_miss` probes the
/// global cache with -- the guard as a dispatch id, the selector and the
/// rule -- hashed as `GlobalCache::group` hashes it, and the two rows of
/// its group compared with it in the order the cache's `get` compares its
/// entries. A `super` or private lexical send's guard is S's or N's
/// application word, whose dispatch id the application id table answers
/// (`MacroAssembler::load_application_id`); a public lexical send's rule
/// carries N's dispatch id, `NONE` where N does not exist, as
/// `lexical_dispatch_id` finds it. A guard that names no application is
/// `DispatchId::NONE`, under which nothing is filed, and so a miss, as
/// is an application the table does not record.
///
/// Unlike `get`, a hit at the second row does not promote it: the order
/// within a group decides only which key a colliding insert evicts, never
/// what a key finds, and machine code writes no row.
pub(crate) fn assemble_megamorphic_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    let roles = macro_assembler.roles();
    let (cell, guard, key, rule) = (
        roles.send_cells,
        roles.send_guard,
        roles.send_key,
        roles.lookup_rule,
    );
    let (hash, class) = (roles.lookup_hash, roles.callee_class());
    let scratch = roles.idiom_scratch;
    let mask = macro_assembler.block_word(BlockWord::GlobalMask);
    let rows = macro_assembler.block_word(BlockWord::GlobalRows);
    let assembler = macro_assembler.assembler();
    let (miss, hit, guard_found, rule_found, no_lexical_class, second_way) = (
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
    );
    split_rule_tag(&mut macro_assembler);
    let assembler = macro_assembler.assembler();
    assembler.shift_right_arithmetic(key, RULE_TAG_BITS);
    assembler.test_immediate(rule, CHAIN_START_FOUND_BIT);
    assembler.jump_if(Condition::Equal, guard_found);
    macro_assembler.load_application_id(guard, guard, miss, miss);
    let assembler = macro_assembler.assembler();
    assembler.bind(guard_found);
    assembler.compare_immediate(rule, RULE_TAG_LEXICAL);
    assembler.jump_if(Condition::NotEqual, rule_found);
    macro_assembler.jump_unless_object(class, no_lexical_class);
    macro_assembler.load_application_word(rule, class);
    macro_assembler.load_application_id(rule, rule, no_lexical_class, miss);
    let assembler = macro_assembler.assembler();
    assembler.shift_left(rule, RULE_TAG_BITS);
    assembler.or_immediate(rule, RULE_TAG_LEXICAL);
    assembler.jump(rule_found);
    assembler.bind(no_lexical_class);
    assembler.move_immediate(rule, RULE_TAG_LEXICAL.unsigned_abs().into());
    assembler.bind(rule_found);
    emit_group(&mut macro_assembler, mask);
    let assembler = macro_assembler.assembler();
    assembler.shift_left(hash, GROUP_SHIFT);
    assembler.load(Width::Word64, scratch, rows);
    assembler.add(hash, scratch);
    assembler.move_register(cell, hash);
    let row = |displacement: i32| Memory {
        base: cell,
        displacement,
    };
    for (way, missed) in [(0, second_way), (1, miss)] {
        if way == 1 {
            assembler.bind(second_way);
            assembler.add_immediate(cell, ROW_STEP);
        }
        assembler.compare_memory(guard, row(ROW_GUARD));
        assembler.jump_if(Condition::NotEqual, missed);
        assembler.compare_memory(key, row(ROW_SELECTOR));
        assembler.jump_if(Condition::NotEqual, missed);
        assembler.compare_memory(rule, row(ROW_RULE));
        assembler.jump_if(Condition::Equal, hit);
        assembler.jump(missed);
    }
    assembler.bind(hit);
    emit_hit(
        &mut macro_assembler,
        ROW_LEVEL,
        ROW_ENTRY,
        ROW_CHAIN_START,
        miss,
    );
    macro_assembler.assembler().bind(miss);
    emit_miss(&mut macro_assembler);
    finish_stub(macro_assembler)
}

/// The shared tail of every method body's dispatching entry
/// (`emit_dispatching_entry`), which a `super` or private lexical send's
/// cell names once the body has optimized copies (`jit::cell_entry`): such
/// a cell's guard is S's or N's application word, which tells nothing of
/// the receiver, so the cell cannot name the copy customized for it.
/// Entered by the entry's jump with the send's return address where the
/// call left it, in the callee's frame past the arguments or in the
/// register the architecture's call leaves it in, where the prologue it
/// goes on at takes it from; the receiver in `callee_receiver`,
/// the current class the send found in `callee_class`, the body's rows in
/// `Roles::dispatching_rows` and its machine entry in
/// `Roles::dispatching_baseline`: compares the receiver's dispatch id and
/// the current class's application word with each row
/// (`heap/optimized_copies.rs`) -- the key a copy was customized for, as
/// `CustomizationKey::of_activation` reads it off the frame the prologue writes --
/// and goes on in the first copy whose row holds both, or in the body's
/// baseline code when none does. A vacant row's receiver word is no
/// dispatch id, so no row is tested for vacancy.
///
/// The current class's application word is compared, not its instances
/// dispatch id, which the cell's guard compare reads the same way: one
/// load from the class object, where the id would take the application
/// id table's bound check and two loads more.
///
/// The zone holds two: one that, when `counting`, counts each call it
/// enters a copy by (`JitStatistics::dispatched_calls`), which a body
/// compiled while the JIT counts jumps to, and one that counts nothing,
/// so that a body compiled while nobody counts pays nothing for it.
pub(crate) fn assemble_dispatching_stub(abi: Abi, counting: bool) -> Assembled {
    use crate::heap::optimized_copies::{DISPATCHING_ROWS, ROW_BYTES, RowWord};
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    macro_assembler.set_count_back_edges(counting);
    let roles = macro_assembler.roles();
    let (rows, baseline) = (roles.dispatching_rows(), roles.dispatching_baseline());
    let (receiver, class) = (roles.callee_receiver(), roles.callee_class());
    let (guard, word, entry) = (roles.lookup_rule, roles.lookup_hash, roles.send_entry);
    let assembler = macro_assembler.assembler();
    let unmatched = assembler.label();
    macro_assembler.jump_unless_object(class, unmatched);
    macro_assembler.load_guard(guard, receiver);
    macro_assembler.load_application_word(word, class);
    let row_word = |row: i32, word: RowWord| Memory {
        base: rows,
        displacement: row * ROW_BYTES + word.displacement(),
    };
    let rows_count = i32::try_from(DISPATCHING_ROWS).expect("internal: eight rows");
    for row in 0..rows_count {
        let assembler = macro_assembler.assembler();
        let next = assembler.label();
        assembler.compare_memory(guard, row_word(row, RowWord::Receiver));
        assembler.jump_if(Condition::NotEqual, next);
        assembler.compare_memory(word, row_word(row, RowWord::Entered));
        assembler.jump_if(Condition::NotEqual, next);
        macro_assembler.count_dispatched_call();
        let assembler = macro_assembler.assembler();
        assembler.load(Width::Word64, entry, row_word(row, RowWord::Entry));
        assembler.jump_register(entry);
        assembler.bind(next);
    }
    let assembler = macro_assembler.assembler();
    assembler.bind(unmatched);
    assembler.jump_register(baseline);
    finish_stub(macro_assembler)
}

/// A method body's dispatching entry, at `entry`, which `jit::cell_entry`
/// names for a `super` or private lexical site once the body has
/// optimized copies: entered as the body's prologue is, it hands the
/// shared tail
/// (`assemble_dispatching_stub`) the address of the body's dispatching
/// rows from its data word `rows_word` and the body's own machine entry,
/// `start`, and jumps to the tail, whose address is its data word
/// `tail_word`. Both words are the body's own, written through the zone's
/// one writer: the rows' address names the vacant block until the JIT
/// points it at the block of the body's code id, and afresh after every
/// full collection, which may free that id and mint it for another body
/// (`jit::point_budget_word`); the tail lies among the stubs, which never
/// move: the counting tail for a body compiled while the JIT counts. The
/// machine entry is reached relative to the code, which a compaction
/// moves whole.
pub(crate) fn emit_dispatching_entry(
    macro_assembler: &mut MacroAssembler,
    entry: Label,
    start: Label,
    rows_word: usize,
    tail_word: usize,
) {
    let roles = macro_assembler.roles();
    let (rows, baseline, tail) = (
        roles.dispatching_rows(),
        roles.dispatching_baseline(),
        roles.send_entry,
    );
    let assembler = macro_assembler.assembler();
    assembler.bind(entry);
    macro_assembler.load_body_word(rows, rows_word);
    macro_assembler.load_body_word(tail, tail_word);
    macro_assembler
        .assembler()
        .load_label_address(baseline, start, 0);
    macro_assembler.annotate(Annotation::Stub(DISPATCHING_STUB));
    macro_assembler.assembler().jump_register(tail);
}

/// The dispatching stub's name in a listing, which the dispatching entry
/// jumps to through its tail word rather than a block word.
const DISPATCHING_STUB: &str = "dispatching-stub";

/// `lookup_rule :=` the rule's tag, the low bits of `send_key`, which
/// keeps them. Clobbers the flags.
fn split_rule_tag(macro_assembler: &mut MacroAssembler) {
    let roles = macro_assembler.roles();
    let assembler = macro_assembler.assembler();
    assembler.move_register(roles.lookup_rule, roles.send_key);
    assembler.and_immediate(roles.lookup_rule, RULE_TAG_MASK);
}

/// A stub's hit on the cell or row at `send_cells`, as the send's own hit
/// on its cell: the callee's current class `level` superclass steps up
/// from the chain's start -- N or S, already in `callee_class`, for a
/// private lexical or a `super` rule, the receiver's class otherwise
/// (`inline_cache::rule_chain_start`) -- then a jump to the recorded
/// entry, or to `miss` where the chain is shorter, which makes the send a
/// miss as it makes the interpreter's (`inline_cache::materialize`).
/// `lookup_rule`'s low bits are the rule's tag. The callee is entered
/// with `send_cells` moved so that the cell's or row's chain start word,
/// at `chain_start_displacement`, lies where a cell's does: a private or
/// `super` slot accessor's stub reads its recorded guard there.
fn emit_hit(
    macro_assembler: &mut MacroAssembler,
    level_displacement: i32,
    entry_displacement: i32,
    chain_start_displacement: i32,
    miss: Label,
) {
    let roles = macro_assembler.roles();
    let (cell, level, entry) = (roles.send_cells, roles.send_level, roles.send_entry);
    let (receiver, class) = (roles.callee_receiver(), roles.callee_class());
    let word = |displacement: i32| Memory {
        base: cell,
        displacement,
    };
    let assembler = macro_assembler.assembler();
    let start_found = assembler.label();
    assembler.test_immediate(roles.lookup_rule, CHAIN_START_FOUND_BIT);
    assembler.jump_if(Condition::NotEqual, start_found);
    macro_assembler.load_class(class, receiver);
    let assembler = macro_assembler.assembler();
    assembler.bind(start_found);
    assembler.load(Width::Word64, level, word(level_displacement));
    macro_assembler.walk_superclasses(class, level, miss);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, entry, word(entry_displacement));
    if chain_start_displacement != CELL_CHAIN_START {
        assembler.add_immediate(cell, chain_start_displacement - CELL_CHAIN_START);
    }
    assembler.jump_register(entry);
}

/// `lookup_hash :=` the index of the group `GlobalCache::group` answers
/// the first slot of for the key -- `send_guard` the guard's dispatch id,
/// `send_key` the selector's index, `lookup_rule` the rule's word -- with
/// the group mask at `mask`: the hasher's sum and multiply per word of
/// the key, in the order the derived `Hash` writes them -- the guard, the
/// selector, the rule's discriminant, which is its tag, and a lexical
/// rule's N -- then the rotation's bits, masked. Clobbers the flags, the
/// idiom scratch register and `send_entry`.
pub(super) fn emit_group(macro_assembler: &mut MacroAssembler, mask: Memory) {
    let roles = macro_assembler.roles();
    let (hash, multiplier, scratch) = (roles.lookup_hash, roles.send_entry, roles.idiom_scratch);
    let assembler = macro_assembler.assembler();
    let done = assembler.label();
    assembler.move_immediate(multiplier, crate::hash::MULTIPLIER);
    assembler.move_register(hash, roles.send_guard);
    assembler.multiply_checked(hash, multiplier);
    assembler.add(hash, roles.send_key);
    assembler.multiply_checked(hash, multiplier);
    assembler.move_register(scratch, roles.lookup_rule);
    assembler.and_immediate(scratch, RULE_TAG_MASK);
    assembler.add(hash, scratch);
    assembler.multiply_checked(hash, multiplier);
    assembler.compare_immediate(scratch, RULE_TAG_LEXICAL);
    assembler.jump_if(Condition::NotEqual, done);
    assembler.move_register(scratch, roles.lookup_rule);
    assembler.shift_right_arithmetic(scratch, RULE_TAG_BITS);
    assembler.add(hash, scratch);
    assembler.multiply_checked(hash, multiplier);
    assembler.bind(done);
    assembler.shift_right_arithmetic(hash, GROUP_HASH_SHIFT);
    assembler.load(Width::Word64, scratch, mask);
    assembler.and(hash, scratch);
}

/// How many fields have a getter stub of their own: a getter of a field
/// past them runs through the leaf stub, as `act` runs it.
pub(crate) const GETTER_STUBS: u32 = 64;

/// How many fields have a setter stub of their own: a setter of a field
/// past them runs through the leaf stub, as `act` runs it.
pub(crate) const SETTER_STUBS: u32 = 64;

/// How many hidden slots have a nested class accessor's stub of their
/// own, and a guarded one for a private or `super` chain: an accessor
/// whose slot lies past them runs through the leaf stub.
pub(crate) const NESTED_CLASS_STUBS: u32 = 64;

/// How many parameter positions have a stub of their own: a quick
/// method answering a parameter past them runs through the leaf stub.
pub(crate) const PARAMETER_STUBS: u8 = 16;

/// How many arities have a closure stub of their own: `value` to
/// `value:value:value:`, the arities of the mirror rows that activate a
/// block (`BlockPrimitive::Value`).
pub(crate) const CLOSURE_VALUE_ARITIES: u8 = 4;

/// A closure stub (`emit_closure_stub_entry`): what a method whose fast path
/// activates a block does, as `Mutator::act_with_base` does it, the
/// block's frame laid past the send's slots.
///
/// No send writes its slots: a setter send's slot is the assignment's
/// value, read after the send (`compiler::lower`'s `lower_setter_assign`),
/// and the interpreter lays a block that takes anything but the send's
/// own arguments -- `cull:`'s, the receiver -- above its sender's window.
/// So the stub shifts the frame register on past the slots before it
/// enters the block, the block's prologue records the shift in its flags
/// word (`frames::CALL_SHIFT_BITS`), and its return shifts the frame
/// register back before it returns to the send. The block's arguments lie
/// right past the slots, its header past them, which the collector's
/// trace checks of every frame on the stack (`Heap::trace_stack`) and the
/// exit's walk derives from a call (`materialize::caller_of`):
/// a block row's, the send's own arguments, copied there from the slots;
/// `cull:`'s one, the receiver, which the stub stores there; none for
/// `^<parameter> value`'s and `cull:`'s of none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ClosureStub {
    /// A method whose fast path is a mirror row that activates its
    /// receiver, a closure, with the send's `arity` arguments
    /// (`MethodFastPath::Mirror` of a `BlockPrimitive::Value` row).
    ClosureValue { arity: u8 },
    /// A quick method `^<parameter> value` of `slots` arguments: the
    /// closure at `position`, activated with none
    /// (`MethodFastPath::ValueOfParameter`).
    ValueOfParameter { position: u8, slots: u8 },
    /// A quick method `^<parameter> cull: self` of `slots` arguments: the
    /// closure at `position`, activated with the receiver when it takes
    /// one and with none when it takes none
    /// (`MethodFastPath::CullParameter`).
    CullParameter { position: u8, slots: u8 },
}

/// Where each entry of the accessor stubs lies in their code, as offsets
/// from its start (`assemble_accessor_stubs`).
pub(crate) struct AccessorEntries {
    /// The getter of field `index`, by index.
    pub(crate) getters: Vec<u32>,
    /// The setter of field `index`, by index.
    pub(crate) setters: Vec<u32>,
    /// The quick method answering parameter `position`, by position.
    pub(crate) parameters: Vec<u32>,
    /// The method whose fast path is mirror row `index`, by index.
    pub(crate) mirror_methods: Vec<u32>,
    /// The method whose fast path is a row with a stub of its own, by
    /// the stub's index (`builtins::primitive::row_stub_index`).
    pub(crate) row_stubs: Vec<u32>,
    /// The quick methods answering `nil`, `true` and `false`.
    pub(crate) nil: u32,
    pub(crate) true_constant: u32,
    pub(crate) false_constant: u32,
    /// The quick method answering its receiver.
    pub(crate) receiver: u32,
    /// The leaf stub (`Leaf::Act`).
    pub(crate) act: u32,
    /// The getter of a private or `super` chain of field `index`, by
    /// index.
    pub(crate) guarded_getters: Vec<u32>,
    /// The setter of a private or `super` chain of field `index`, by
    /// index.
    pub(crate) guarded_setters: Vec<u32>,
    /// The nested class accessor whose class is cached in hidden slot
    /// `index`, by index.
    pub(crate) nested_classes: Vec<u32>,
    /// The nested class accessor of a private or `super` chain whose
    /// class is cached in hidden slot `index`, by index.
    pub(crate) guarded_nested_classes: Vec<u32>,
    /// The closure stub of a block row of each arity, by arity.
    pub(crate) closure_values: Vec<u32>,
    /// The closure stub of `^<parameter> value`, by
    /// `parameter_stub_index`.
    pub(crate) values_of_parameters: Vec<u32>,
    /// The closure stub of `^<parameter> cull: self`, by
    /// `parameter_stub_index`.
    pub(crate) culls: Vec<u32>,
    /// The accessor of each builtin class, by `BuiltinClass as usize`.
    pub(crate) builtin_classes: Vec<u32>,
}

/// The stubs a cell names for a target that is no method with code
/// (`jit::cell_entry`), each what `Mutator::act_with_base` does for it and
/// nothing more, entered as a callee is -- the frame register at the
/// callee's register 0 on the send's slots, its arguments there, the
/// receiver in `callee_receiver` -- and answering the send's value by
/// `ret`, as a compiled callee's return does, having pushed nothing:
///
/// - a getter of a public or protected chain, whose cell's guard is the
///   receiver's own dispatch id, so that the receiver's layout is the
///   one the lookup found the field in: the receiver's field, once the
///   receiver is checked to be an instance holding it, as
///   `Heap::instance_field` checks it;
/// - a setter of a public or protected chain, whose cell's guard is the
///   receiver's dispatch id as a getter's is: once the receiver is
///   checked as the getter checks it, the send's one argument stored into
///   the field through the inline write barrier
///   (`MacroAssembler::store_with_barrier_at`), and the receiver;
/// - a quick method's constant, its receiver or its parameter
///   (`MethodFastPath::Constant`, `Receiver`, `Parameter`);
/// - a builtin class's accessor (`MethodFastPath::BuiltinClass`): the
///   class's `BuiltinClassWord`, which the step state rewrites after
///   every mover, as `act` answers the class from its table;
/// - a method whose fast path is a leaf-safe mirror row
///   (`MethodFastPath::Mirror`): the mirror method leaf
///   (`Leaf::MirrorMethod`) runs the row's leaf on the receiver, handed
///   over in the machine words, and the send's arguments in its slots, as
///   `Mutator::act_for_machine_code` runs it;
/// - a method whose fast path is a row called with the compiled frames
///   standing (`MachineCall::lies_on_the_slots`): the leaf its mirror send
///   calls (`Leaf::Operation`), which may push the activation the row
///   answers or leave with the unwind it ends in;
/// - a method whose fast path is a row with a stub of its own
///   (`MachineCall::Stub`): an Array's or a ByteArray's `at:` and
///   `at:put:`, which read or write the element an index in range names
///   as the row's leaf does -- an Array's store through the inline write
///   barrier, a byte's without one, since a byte names no object -- and
///   a `Float` row's operation on operands it takes, its result boxed
///   inline (`floats::emit`); each continues at the row's mirror method
///   stub for every other case, so that the row's failures stay its
///   leaf's;
/// - a nested class's accessor on a public or protected chain, whose
///   cell's guard is the receiver's dispatch id, so that the hidden slot
///   the entry recorded is the receiver's (`nested::nested_class`'s hit):
///   the getter's checks and load of that slot, and the class it holds;
///   a slot that holds none yet -- nil, or a creation underway -- declines,
///   so that the interpreter makes the class;
/// - a getter or a setter of a private or `super` chain, whose field the
///   lookup decided from N's or S's chain, never the receiver's: the
///   receiver's guard compared with the one the entry recorded, which the
///   cell carries above its chain start, as `Mutator::slot_level_holds`
///   compares it first, then the public stubs' access; any other
///   receiver goes on to the leaf stub, which makes the rest of the check;
/// - a nested class's accessor on a private or `super` chain, whose
///   hidden slot the entry decided from N's or S's application: the
///   receiver's guard compared with the one the entry recorded -- N's
///   application's, or the running class's instances' -- as `act`'s
///   materialization compares it, then the public nested-class stub's
///   checks and load; any other receiver goes on to the leaf stub;
/// - the leaf stub, for every other target machine code runs this way --
///   a private or `super` slot accessor or nested class accessor whose
///   guard differs from the recorded one, one whose field is past the
///   stubs' and any nested class accessor whose slot is, a setter past
///   `SETTER_STUBS`, a primitive that is a mirror send of a leaf-safe row:
///   the leaf runs `act`'s arm through the shim (`Leaf::Act`) and answers
///   its value, or the word no value is when the arm would answer
///   anything else, before it changed anything.
///
/// Every decline -- a receiver the getter's or the setter's check
/// refuses, the word no value is from the mirror method leaf or the leaf
/// stub's -- refuses the call before anything is written, so that the
/// caller re-executes the send and the interpreter runs it.
pub(crate) fn assemble_accessor_stubs(abi: Abi) -> (Assembled, AccessorEntries) {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    let roles = macro_assembler.roles();
    let layout = crate::heap::Heap::machine_layout();
    let (field, answer, address) = (roles.accessor_field, roles.leaf_result, roles.idiom_scratch);
    let receiver = roles.callee_receiver();
    let assembler = macro_assembler.assembler();
    // Beside the getter's, the registers the setter and the row stubs
    // hold an index, an element's address and a scratch word in, and one
    // more a concatenation's stub takes: none the receiver, the field, the
    // answer or the send's cells are in.
    let free: Vec<Register> = roles
        .scratch
        .iter()
        .copied()
        .filter(|register| ![receiver, field, answer, roles.send_cells].contains(register))
        .collect();
    let (index, element, spare) = (free[0], free[1], free[2]);
    let (decline, getter, setter, mirror_method, act) = (
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
    );
    let operation = assembler.label();
    let (guarded_getter, guarded_setter, guarded_nested_class) =
        (assembler.label(), assembler.label(), assembler.label());
    let getters: Vec<Label> = (0..GETTER_STUBS)
        .map(|index| {
            let entry = assembler.label();
            assembler.bind(entry);
            assembler.move_immediate(field, u64::from(index));
            assembler.jump(getter);
            entry
        })
        .collect();
    let setters: Vec<Label> = (0..SETTER_STUBS)
        .map(|index| {
            let entry = assembler.label();
            assembler.bind(entry);
            assembler.move_immediate(field, u64::from(index));
            assembler.jump(setter);
            entry
        })
        .collect();
    let mut guarded = |count: u32, target: Label| -> Vec<Label> {
        (0..count)
            .map(|index| {
                let entry = assembler.label();
                assembler.bind(entry);
                assembler.move_immediate(field, u64::from(index));
                assembler.jump(target);
                entry
            })
            .collect()
    };
    let guarded_getters = guarded(GETTER_STUBS, guarded_getter);
    let guarded_setters = guarded(SETTER_STUBS, guarded_setter);
    let guarded_nested_classes = guarded(NESTED_CLASS_STUBS, guarded_nested_class);
    let nested_class = assembler.label();
    let nested_classes: Vec<Label> = (0..NESTED_CLASS_STUBS)
        .map(|index| {
            let entry = assembler.label();
            assembler.bind(entry);
            assembler.move_immediate(field, u64::from(index));
            assembler.jump(nested_class);
            entry
        })
        .collect();
    let rows = u16::try_from(crate::builtins::primitive::MIRROR.len())
        .expect("internal: the mirror rows are numbered in 16 bits");
    let mirror_methods: Vec<Label> = (0..rows)
        .map(|row| {
            let entry = assembler.label();
            assembler.bind(entry);
            assembler.move_immediate(field, u64::from(row));
            let runs_it = mirror_entry(MirrorPrimitive::from_index(row)).machine_call;
            assembler.jump(if runs_it.lies_on_the_slots() {
                operation
            } else {
                mirror_method
            });
            entry
        })
        .collect();
    let parameters: Vec<Label> = (0..PARAMETER_STUBS)
        .map(|position| {
            let entry = assembler.label();
            assembler.bind(entry);
            assembler.load(
                Width::Word64,
                answer,
                Memory {
                    base: roles.frame,
                    displacement: register_displacement(i32::from(position)),
                },
            );
            assembler.return_();
            entry
        })
        .collect();
    let mut constant = |word: u64| {
        let entry = assembler.label();
        assembler.bind(entry);
        assembler.move_immediate(answer, word);
        assembler.return_();
        entry
    };
    let nil = constant(crate::heap::Immediate::NIL.bits());
    let true_constant = constant(crate::heap::Immediate::boolean(true).bits());
    let false_constant = constant(crate::heap::Immediate::boolean(false).bits());
    let receiver_entry = assembler.label();
    assembler.bind(receiver_entry);
    assembler.move_register(answer, receiver);
    assembler.return_();
    let builtin_classes: Vec<Label> = BuiltinClass::ALL
        .into_iter()
        .map(|class| {
            let assembler = macro_assembler.assembler();
            let entry = assembler.label();
            assembler.bind(entry);
            macro_assembler.load_builtin_class(answer, class);
            macro_assembler.assembler().return_();
            entry
        })
        .collect();
    // The getter: `instance_field`'s checks, then the load; and a nested
    // class's accessor: the getter's, then whether the slot holds the
    // class, an object -- not nil, and not the `SmallInteger` of a
    // creation underway (`nested::is_creation_in_progress`).
    for (entry, holds_class) in [(getter, false), (nested_class, true)] {
        let assembler = macro_assembler.assembler();
        assembler.bind(entry);
        macro_assembler.jump_unless_object(receiver, decline);
        let assembler = macro_assembler.assembler();
        assembler.move_register(address, receiver);
        assembler.add(address, roles.object_space);
        assembler.load(
            Width::Word64,
            answer,
            Memory {
                base: address,
                displacement: layout.header_displacement,
            },
        );
        assembler.test_immediate(answer, layout.instance_format_bits);
        assembler.jump_if(Condition::NotEqual, decline);
        // The count of the words after the header, the class word first:
        // the fields are one fewer. The header's eight-bit count reads 255
        // for an object of 255 words or more, whose true count the heap
        // keeps in an overflow word; the stub takes 255 as it is, so such
        // an object has at least 254 fields here, more than any getter
        // stub's field (`GETTER_STUBS`, asserted below), and no field a
        // stub names is refused for it.
        assembler.shift_right_arithmetic(answer, layout.word_count_shift);
        assembler.and_immediate(answer, WORD_COUNT_FIELD_MASK);
        assembler.add_immediate(answer, -1);
        assembler.compare(answer, field);
        assembler.jump_if(Condition::BelowOrEqual, decline);
        assembler.shift_left(field, WORD_SHIFT);
        assembler.add(address, field);
        assembler.load(
            Width::Word64,
            answer,
            Memory {
                base: address,
                displacement: layout.fields_displacement,
            },
        );
        if holds_class {
            assembler.test_immediate(answer, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, decline);
        }
        assembler.return_();
    }
    let assembler = macro_assembler.assembler();
    // The setter: the getter's checks, then the send's argument, in its
    // slot 0, stored through the barrier, which keeps the receiver on
    // both its paths: the setter answers it.
    assembler.bind(setter);
    macro_assembler.jump_unless_object(receiver, decline);
    let assembler = macro_assembler.assembler();
    assembler.move_register(element, receiver);
    assembler.add(element, roles.object_space);
    assembler.load(
        Width::Word64,
        spare,
        Memory {
            base: element,
            displacement: layout.header_displacement,
        },
    );
    assembler.test_immediate(spare, layout.instance_format_bits);
    assembler.jump_if(Condition::NotEqual, decline);
    // The count as the getter takes it: a setter stub's field is below
    // every count the header's mark stands for (`SETTER_STUBS`).
    assembler.shift_right_arithmetic(spare, layout.word_count_shift);
    assembler.and_immediate(spare, WORD_COUNT_FIELD_MASK);
    assembler.add_immediate(spare, -1);
    assembler.compare(spare, field);
    assembler.jump_if(Condition::BelowOrEqual, decline);
    assembler.shift_left(field, WORD_SHIFT);
    assembler.add(element, field);
    assembler.load(Width::Word64, answer, argument_slot(roles, 0));
    macro_assembler.store_with_barrier_at(
        receiver,
        Memory {
            base: element,
            displacement: layout.fields_displacement,
        },
        answer,
        spare,
    );
    let assembler = macro_assembler.assembler();
    assembler.move_register(answer, receiver);
    assembler.return_();
    for (kind, label) in [
        (AccessorKind::Getter, guarded_getter),
        (AccessorKind::Setter, guarded_setter),
    ] {
        macro_assembler.assembler().bind(label);
        emit_guarded_accessor(
            &mut macro_assembler,
            kind,
            [index, element, spare],
            decline,
            act,
        );
    }
    macro_assembler.assembler().bind(guarded_nested_class);
    emit_guarded_nested_class(&mut macro_assembler, [index, element, spare], decline, act);
    let closure_body = macro_assembler.assembler().label();
    let closure_values: Vec<Label> = (0..CLOSURE_VALUE_ARITIES)
        .map(|arity| {
            emit_closure_stub_entry(
                &mut macro_assembler,
                ClosureStub::ClosureValue { arity },
                closure_body,
            )
        })
        .collect();
    let mut parameter_stubs = |stub: fn(u8, u8) -> ClosureStub| -> Vec<Label> {
        (1..=SHIFTED_SLOTS)
            .flat_map(|slots| (0..slots).map(move |position| (position, slots)))
            .map(|(position, slots)| {
                emit_closure_stub_entry(&mut macro_assembler, stub(position, slots), closure_body)
            })
            .collect()
    };
    let values_of_parameters =
        parameter_stubs(|position, slots| ClosureStub::ValueOfParameter { position, slots });
    let culls = parameter_stubs(|position, slots| ClosureStub::CullParameter { position, slots });
    emit_closure_stub_body(&mut macro_assembler, closure_body, decline);
    // One stub per row marked with one, in row order, as
    // `row_stub_index` numbers them.
    let row_stubs: Vec<Label> = MIRROR
        .iter()
        .enumerate()
        .filter_map(|(row, entry)| match entry.machine_call {
            MachineCall::Stub(stub) => Some(emit_row_stub(
                &mut macro_assembler,
                (row, stub),
                // A row stub goes on at the mirror method's, which asks
                // for no cell.
                [index, element, spare, free[3], roles.send_cells],
                mirror_method,
            )),
            MachineCall::Leaf
            | MachineCall::Standing
            | MachineCall::Unwinding
            | MachineCall::Pushing
            | MachineCall::OwnActivation
            | MachineCall::ByTheLoop => None,
        })
        .collect();
    debug_assert_eq!(row_stubs.len(), ROW_STUB_COUNT);
    let assembler = macro_assembler.assembler();
    // The mirror method: the receiver handed over in the machine words,
    // the row in the field's role, the send found by its return address.
    assembler.bind(mirror_method);
    macro_assembler.load_machine_words(address);
    let handed = MacroAssembler::machine_word(address, MachineWord::CalleeReceiver);
    let assembler = macro_assembler.assembler();
    assembler.store(Width::Word64, handed, receiver);
    macro_assembler.load_return_address(roles.return_address);
    macro_assembler.call_leaf(
        Leaf::MirrorMethod.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(field),
            LeafArgument::Register(roles.return_address),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, NO_VALUE_IMMEDIATE);
    assembler.jump_if(Condition::Equal, decline);
    assembler.return_();
    // The method of a row called with the compiled frames standing: handed
    // over as the mirror method's, and run by the leaf a mirror send of the row
    // calls, told the row by one more than its number. A row that declined has
    // the method run, and so the interpreter make the send.
    assembler.bind(operation);
    macro_assembler.load_machine_words(address);
    let handed = MacroAssembler::machine_word(address, MachineWord::CalleeReceiver);
    let assembler = macro_assembler.assembler();
    assembler.store(Width::Word64, handed, receiver);
    assembler.add_immediate(field, 1);
    macro_assembler.load_return_address(roles.return_address);
    macro_assembler.call_leaf(
        Leaf::Operation.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(roles.return_address),
            LeafArgument::Register(field),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, NO_VALUE_IMMEDIATE);
    assembler.jump_if(Condition::Equal, decline);
    assembler.compare_immediate(answer, ROW_DECLINED_IMMEDIATE);
    assembler.jump_if(Condition::Equal, decline);
    assembler.return_();
    // The leaf stub: the receiver handed over in the machine words, the
    // cell the send hit in `send_cells` -- its site's own on a direct hit,
    // a block's cell or a global row from a stub, 0 after the miss leaf.
    assembler.bind(act);
    macro_assembler.load_machine_words(address);
    let handed = MacroAssembler::machine_word(address, MachineWord::CalleeReceiver);
    let assembler = macro_assembler.assembler();
    assembler.store(Width::Word64, handed, receiver);
    macro_assembler.load_return_address(roles.return_address);
    macro_assembler.call_leaf(
        Leaf::Act.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(roles.return_address),
            LeafArgument::Register(roles.send_cells),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, NO_VALUE_IMMEDIATE);
    assembler.jump_if(Condition::Equal, decline);
    assembler.return_();
    assembler.bind(decline);
    macro_assembler.exit(ExitKind::PushRefused, 0);
    let assembled = finish_stub(macro_assembler);
    let offset = |label: Label| match assembled.label_offsets[label.index()] {
        Some(offset) => offset,
        None => unreachable!("internal: every accessor entry is bound"),
    };
    let entries = AccessorEntries {
        getters: getters.into_iter().map(offset).collect(),
        setters: setters.into_iter().map(offset).collect(),
        parameters: parameters.into_iter().map(offset).collect(),
        mirror_methods: mirror_methods.into_iter().map(offset).collect(),
        row_stubs: row_stubs.into_iter().map(offset).collect(),
        nil: offset(nil),
        true_constant: offset(true_constant),
        false_constant: offset(false_constant),
        receiver: offset(receiver_entry),
        act: offset(act),
        guarded_getters: guarded_getters.into_iter().map(offset).collect(),
        guarded_setters: guarded_setters.into_iter().map(offset).collect(),
        nested_classes: nested_classes.into_iter().map(offset).collect(),
        guarded_nested_classes: guarded_nested_classes.into_iter().map(offset).collect(),
        closure_values: closure_values.into_iter().map(offset).collect(),
        values_of_parameters: values_of_parameters.into_iter().map(offset).collect(),
        culls: culls.into_iter().map(offset).collect(),
        builtin_classes: builtin_classes.into_iter().map(offset).collect(),
    };
    (assembled, entries)
}

/// What a closure stub's entry asks of the block's parameter count, in
/// the bits above the slot count it hands the shared body: as many as the
/// send's slots, none, or none or one, the receiver (`ClosureStub`).
const TAKES_THE_SLOTS: u64 = 0;
const TAKES_NONE: u64 = 1;
const TAKES_THE_RECEIVER: u64 = 2;

/// How far the entry's demand lies above the slot count.
const DEMAND_SHIFT: u8 = 8;

/// The slot count's bits.
const SLOTS_MASK: i32 = 0xFF;

/// The entry of the closure stub `stub`, which loads the closure -- the
/// receiver, or the argument at the stub's position -- and the send's
/// slot count with what the block must take above it (`TAKES_THE_SLOTS`
/// and its kin), then goes on at `shared`, the body every closure stub
/// shares (`emit_closure_stub_body`), at the label it answers.
fn emit_closure_stub_entry(
    macro_assembler: &mut MacroAssembler,
    stub: ClosureStub,
    shared: Label,
) -> Label {
    let roles = macro_assembler.roles();
    // The demand rides in the register that hands the prologue its flags,
    // which the shared body writes last.
    let (closure, demand) = (roles.callee_closure(), roles.callee_counted());
    let assembler = macro_assembler.assembler();
    let start = assembler.label();
    assembler.bind(start);
    let (slots, takes) = match stub {
        ClosureStub::ClosureValue { arity } => {
            assembler.move_register(closure, roles.callee_receiver());
            (arity, TAKES_THE_SLOTS)
        }
        ClosureStub::ValueOfParameter { position, slots }
        | ClosureStub::CullParameter { position, slots } => {
            assembler.load(
                Width::Word64,
                closure,
                argument_slot(roles, i32::from(position)),
            );
            let takes = if matches!(stub, ClosureStub::CullParameter { .. }) {
                TAKES_THE_RECEIVER
            } else {
                TAKES_NONE
            };
            (slots, takes)
        }
    };
    assembler.move_immediate(demand, u64::from(slots) | (takes << DEMAND_SHIFT));
    assembler.jump(shared);
    start
}

/// The body every closure stub shares, at `shared`: what
/// `Mutator::act_with_base` and `Step::Block`'s push decide before the
/// push of a block, then a jump to the block's machine entry, as Cog's
/// `genPrimitiveFullClosureValue` jumps into a full block. The closure its
/// entry loaded must be a closure whose code id names a row of the machine
/// entry table (`BlockWord::MachineEntries`) with a machine entry,
/// compiled against the closure's feedback base, whose parameter count is
/// what its entry demands -- the send's, none, or for `cull:` none or one,
/// the receiver, which is stored at the block's register 0, past the send's
/// slots (`emit_culled_argument`). Then the block's prologue is handed the
/// receiver and the current class of the frame the closure captured, the
/// closure, and what its flags word adds (`Roles::callee_counted`): that
/// its activation counts, which every activation a compiled send pushes
/// does -- only a `SendInlinable` decides an exempt one, and machine code
/// runs none -- and the send's slots, past which the frame register is
/// shifted, a block row's arguments copied after them (`ClosureStub`).
/// Anything else -- no
/// closure, a body without machine code here, an arity the interpreter
/// refuses, a closure an image decoded, whose feedback base is assigned at
/// its first activation -- is a callee without machine code
/// (`stubs::emit_refusal_without_machine_code`), refused with the return
/// address where the send's call left it, right past the send's slots or in
/// the register the architecture's call leaves it in, so that the interpreter
/// runs it above the caller. Copies without room for them decline at `decline`
/// with the address moved past the block's arguments, where calls push it, and
/// the caller re-executes the send, whose push the interpreter decides. No
/// argument is copied either way, and the exit takes the address out wherever
/// it lies and, where the caller leaves its code, gives the send's sources
/// their values back (`materialize::give_back_the_sources`).
fn emit_closure_stub_body(macro_assembler: &mut MacroAssembler, shared: Label, decline: Label) {
    let roles = macro_assembler.roles();
    let layout = crate::heap::Heap::machine_layout();
    let rows = crate::heap::Heap::machine_entry_layout();
    let (closure, counted) = (roles.callee_closure(), roles.callee_counted());
    let (receiver, class) = (roles.callee_receiver(), roles.callee_class());
    // The cell the send went through, which a refusal hands over: free once
    // nothing is refused any more.
    let word = roles.send_cells;
    // The scratch registers none of the roles the block's prologue is
    // handed are in.
    let free: Vec<Register> = roles
        .scratch
        .iter()
        .copied()
        .filter(|register| ![receiver, class, closure, counted, word].contains(register))
        .collect();
    let (address, row, entry) = (free[0], free[1], free[2]);
    let field = |base: Register, displacement: i32| Memory { base, displacement };
    let entries = macro_assembler.block_word(BlockWord::MachineEntries);
    let counted_word = i32::try_from(crate::heap::Heap::machine_counted_word())
        .expect("internal: the counted bit lies in the flags word's low half");
    let uncompiled = macro_assembler.assembler().label();
    macro_assembler.assembler().bind(shared);
    macro_assembler.jump_unless_object(closure, uncompiled);
    let assembler = macro_assembler.assembler();
    assembler.move_register(address, closure);
    assembler.add(address, roles.object_space);
    assembler.load(
        Width::Word64,
        row,
        field(address, layout.header_displacement),
    );
    assembler.and_immediate(row, layout.instance_format_bits);
    assembler.compare_immediate(row, layout.closure_format);
    assembler.jump_if(Condition::NotEqual, uncompiled);
    // The code id's row, within the rows committed.
    assembler.load(
        Width::Word64,
        row,
        field(address, layout.closure_code_id_displacement),
    );
    assembler.shift_right_logical(row, layout.tag_bits);
    macro_assembler.load_machine_words(roles.idiom_scratch);
    let assembler = macro_assembler.assembler();
    assembler.compare_memory(
        row,
        MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::MachineEntryRows),
    );
    assembler.jump_if(Condition::AboveOrEqual, uncompiled);
    assembler.shift_left(row, rows.row_shift);
    assembler.load(Width::Word64, entry, entries);
    assembler.add(row, entry);
    assembler.load(Width::Word64, entry, field(row, rows.entry_displacement));
    assembler.compare_immediate(entry, 0);
    assembler.jump_if(Condition::Equal, uncompiled);
    assembler.load(
        Width::Word64,
        roles.idiom_scratch,
        field(address, layout.closure_feedback_base_displacement),
    );
    assembler.compare_memory(
        roles.idiom_scratch,
        field(row, rows.feedback_base_displacement),
    );
    assembler.jump_if(Condition::NotEqual, uncompiled);
    let count = row;
    assembler.load(
        Width::Word64,
        count,
        field(row, rows.parameters_displacement),
    );
    // A block that takes the send's slots takes as many as there are, with no
    // demand above their count; every other is asked at `demanded`.
    let (demanded, placed) = (assembler.label(), assembler.label());
    assembler.compare_immediate(counted, demand_word(TAKES_NONE));
    assembler.jump_if(Condition::AboveOrEqual, demanded);
    assembler.compare(count, counted);
    assembler.jump_if(Condition::NotEqual, uncompiled);
    assembler.bind(placed);
    // The receiver and the current class of the frame the closure
    // captured, as `Heap::closure_activation` reads them.
    let frame = roles.idiom_scratch;
    assembler.load(
        Width::Word64,
        frame,
        field(address, layout.closure_captured_frame_displacement),
    );
    macro_assembler.jump_unless_object(frame, uncompiled);
    // Nothing is refused past here.
    let assembler = macro_assembler.assembler();
    assembler.move_register(word, count);
    assembler.add(frame, roles.object_space);
    assembler.load(
        Width::Word64,
        receiver,
        field(frame, layout.frame_receiver_displacement),
    );
    assembler.load(
        Width::Word64,
        class,
        field(frame, layout.frame_current_class_displacement),
    );
    // The frame register past the send's slots, which the flags word
    // records beside `counted`, so that the block writes none of them
    // (`ClosureStub`).
    let (copied, copy) = (assembler.label(), assembler.label());
    assembler.move_register(row, counted);
    assembler.shift_left(row, WORD_SHIFT);
    assembler.move_register(address, roles.frame);
    assembler.subtract(address, row);
    // A block that takes the send's own arguments takes copies of them. The
    // return address the send's call left past the send's slots, at the
    // block's register 0, goes past the block's arguments with them.
    assembler.compare_immediate(word, 0);
    assembler.jump_if(Condition::Equal, copied);
    assembler.move_register(roles.idiom_scratch, word);
    assembler.shift_left(roles.idiom_scratch, WORD_SHIFT);
    assembler.move_register(row, address);
    assembler.subtract(row, roles.idiom_scratch);
    macro_assembler.move_return_address(row, roles.idiom_scratch);
    // The copies lie past the sender's window, where nothing has made sure
    // the stack is committed: only the block's prologue checks its frame's
    // room. So they are made only where they end within the ordinary
    // end, which never lies past the committed end -- the fault room beyond
    // it takes the return address --, and the call declines
    // otherwise, with no argument copied, so that the interpreter's
    // push grows the stack.
    macro_assembler.load_machine_words(roles.idiom_scratch);
    let assembler = macro_assembler.assembler();
    assembler.compare_memory(
        row,
        MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::OrdinaryStackEnd),
    );
    assembler.jump_if(Condition::AboveOrEqual, copy);
    assembler.jump(decline);
    // Nothing declines past here.
    assembler.bind(copy);
    for position in 0..i32::from(CLOSURE_VALUE_ARITIES) - 1 {
        assembler.compare_immediate(word, position);
        assembler.jump_if(Condition::LessOrEqual, copied);
        assembler.load(Width::Word64, row, argument_slot(roles, position));
        assembler.store(
            Width::Word64,
            field(address, register_displacement(position)),
            row,
        );
    }
    assembler.bind(copied);
    assembler.move_register(roles.frame, address);
    assembler.shift_left(counted, crate::heap::Heap::machine_call_shift_shift());
    assembler.add_immediate(counted, counted_word);
    assembler.jump_register(entry);
    assembler.bind(demanded);
    let culled = assembler.label();
    assembler.compare_immediate(count, 0);
    assembler.jump_if(Condition::NotEqual, culled);
    assembler.and_immediate(counted, SLOTS_MASK);
    assembler.jump(placed);
    assembler.bind(culled);
    emit_culled_argument(
        macro_assembler,
        [address, count, word],
        (placed, uncompiled, decline),
    );
    // The receiver, its class and the cell are the send's still wherever this
    // is jumped to.
    macro_assembler.assembler().bind(uncompiled);
    super::stubs::emit_refusal_without_machine_code(macro_assembler);
}

/// The part of `emit_closure_stub_body` for a block that takes arguments and
/// was not demanded to take the send's: only `cull:` takes one of one
/// parameter, whose argument is the receiver. No slot of the send holds it, so
/// it is stored where the block finds it, at its register 0 past the send's
/// slots, where the send's call left the return address, which goes past it.
/// Nothing the send reads is written, so that it can still be refused or
/// decline. Then goes on at `placed` with no argument left to copy, or at
/// `uncompiled` for a block the interpreter activates, before anything moved,
/// or at `decline` where the stack holds no room, as for the copies.
/// `address` holds the closure's address, as `placed` finds it again; `count`
/// the block's parameter count, 0 at `placed`; `word` is written only where the
/// call is not refused any more.
fn emit_culled_argument(
    macro_assembler: &mut MacroAssembler,
    [address, count, word]: [Register; 3],
    (placed, uncompiled, decline): (Label, Label, Label),
) {
    let roles = macro_assembler.roles();
    let layout = crate::heap::Heap::machine_layout();
    let counted = roles.callee_counted();
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(counted, demand_word(TAKES_THE_RECEIVER));
    assembler.jump_if(Condition::Below, uncompiled);
    assembler.compare_immediate(count, 1);
    assembler.jump_if(Condition::NotEqual, uncompiled);
    // `placed` refuses a closure without a captured frame, which it may only
    // do before the return address moved.
    assembler.load(
        Width::Word64,
        roles.idiom_scratch,
        Memory {
            base: address,
            displacement: layout.closure_captured_frame_displacement,
        },
    );
    macro_assembler.jump_unless_object(roles.idiom_scratch, uncompiled);
    let place = count;
    let assembler = macro_assembler.assembler();
    assembler.and_immediate(counted, SLOTS_MASK);
    assembler.move_register(word, counted);
    assembler.shift_left(word, WORD_SHIFT);
    assembler.move_register(place, roles.frame);
    assembler.subtract(place, word);
    assembler.add_immediate(place, register_displacement(1));
    macro_assembler.move_return_address(place, roles.idiom_scratch);
    macro_assembler.load_machine_words(roles.idiom_scratch);
    let assembler = macro_assembler.assembler();
    assembler.compare_memory(
        place,
        MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::OrdinaryStackEnd),
    );
    assembler.jump_if(Condition::Below, decline);
    assembler.store(
        Width::Word64,
        Memory {
            base: place,
            displacement: -register_displacement(1),
        },
        roles.callee_receiver(),
    );
    assembler.move_immediate(count, 0);
    assembler.jump(placed);
}

/// The least word that hands `demand` over, any slot count below it.
fn demand_word(demand: u64) -> i32 {
    i32::try_from(demand << DEMAND_SHIFT).expect("internal: a demand is a small constant")
}

// A frame shifted by a stub's slots -- the most a quick method's send or a
// block row's places -- fits its flags word's bits.
const _: () = assert!(
    SHIFTED_SLOTS as u64 <= crate::heap::MAXIMUM_CALL_SHIFT
        && (CLOSURE_VALUE_ARITIES - 1) as u64 <= crate::heap::MAXIMUM_CALL_SHIFT
        && CLOSURE_VALUE_ARITIES as u64 <= 1 << DEMAND_SHIFT
);

/// The shared part of a getter's or a setter's stub of a private or
/// `super` chain, the field in the field's role: `act`'s guard check made
/// inline -- `Mutator::slot_level_holds`'s first compare, the receiver's
/// guard against the one its entry recorded, which the cell's chain start
/// word holds above the start (`cells::Cell`) -- then the read or the
/// write as the public stubs make it. A receiver that is no object, a
/// guard that differs, a cell that recorded none and a send that came
/// from the miss leaf, whose `send_cells` is 0, go on to the leaf stub
/// at `act`, which makes the check the interpreter makes -- the verified
/// pair, the walk -- and the access; a receiver with the guard but not
/// the field declines, as `act` would. `registers` are three registers
/// it may clobber: none is the receiver's, the field's, the answer's or
/// `send_cells`'.
fn emit_guarded_accessor(
    macro_assembler: &mut MacroAssembler,
    kind: AccessorKind,
    registers: [Register; 3],
    decline: Label,
    act: Label,
) {
    let access = match kind {
        AccessorKind::Getter => GuardedAccess::Getter,
        AccessorKind::Setter => GuardedAccess::Setter,
    };
    emit_guarded_access(macro_assembler, access, registers, decline, act);
}

/// The shared part of a nested class accessor's stub of a private or
/// `super` chain, the hidden slot in the field's role: the guarded
/// getter's compare of the receiver's guard with the one the entry
/// recorded -- N's application's, or the running class's instances',
/// which `act`'s materialization lets take the slot -- and its checks and
/// load, then the public nested-class stub's check that the slot holds a
/// made class. A slot that holds none -- nil, or a creation underway --
/// declines, so that the interpreter makes the class or raises; every
/// receiver the guard does not admit goes on to the leaf stub at `act`,
/// which answers a class already made and declines anything else.
/// `registers` are as `emit_guarded_accessor`'s.
fn emit_guarded_nested_class(
    macro_assembler: &mut MacroAssembler,
    registers: [Register; 3],
    decline: Label,
    act: Label,
) {
    emit_guarded_access(
        macro_assembler,
        GuardedAccess::NestedClass,
        registers,
        decline,
        act,
    );
}

/// What a guarded stub does once the receiver's guard holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardedAccess {
    /// Answers the field.
    Getter,
    /// Stores the send's argument into the field and answers the receiver.
    Setter,
    /// Answers the hidden slot's class, declining a slot that holds none.
    NestedClass,
}

/// `emit_guarded_accessor`'s and `emit_guarded_nested_class`'s body.
fn emit_guarded_access(
    macro_assembler: &mut MacroAssembler,
    access: GuardedAccess,
    registers: [Register; 3],
    decline: Label,
    act: Label,
) {
    let roles = macro_assembler.roles();
    let layout = crate::heap::Heap::machine_layout();
    let [recorded, element, spare] = registers;
    let (receiver, answer, field, cell) = (
        roles.callee_receiver(),
        roles.leaf_result,
        roles.accessor_field,
        roles.send_cells,
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(cell, 0);
    assembler.jump_if(Condition::Equal, act);
    macro_assembler.jump_unless_object(receiver, act);
    let assembler = macro_assembler.assembler();
    assembler.load(
        Width::Word64,
        recorded,
        Memory {
            base: cell,
            displacement: CELL_CHAIN_START,
        },
    );
    assembler.shift_right_logical(recorded, CHAIN_START_SHIFT);
    // `DispatchId::NONE`, recorded for a receiver without the level, is
    // never a match, whatever guard a header holds.
    assembler.compare_immediate(recorded, 0);
    assembler.jump_if(Condition::Equal, act);
    assembler.move_register(element, receiver);
    assembler.add(element, roles.object_space);
    assembler.load(
        Width::Word64,
        spare,
        Memory {
            base: element,
            displacement: layout.header_displacement,
        },
    );
    assembler.move_register(answer, spare);
    assembler.and_immediate(answer, layout.guard_mask);
    assembler.compare(answer, recorded);
    assembler.jump_if(Condition::NotEqual, act);
    // The guard holds: the public stubs' checks of the field, then the
    // access.
    assembler.test_immediate(spare, layout.instance_format_bits);
    assembler.jump_if(Condition::NotEqual, decline);
    assembler.shift_right_arithmetic(spare, layout.word_count_shift);
    assembler.and_immediate(spare, WORD_COUNT_FIELD_MASK);
    assembler.add_immediate(spare, -1);
    assembler.compare(spare, field);
    assembler.jump_if(Condition::BelowOrEqual, decline);
    assembler.shift_left(field, WORD_SHIFT);
    assembler.add(element, field);
    let slot = Memory {
        base: element,
        displacement: layout.fields_displacement,
    };
    match access {
        GuardedAccess::Getter => assembler.load(Width::Word64, answer, slot),
        GuardedAccess::Setter => {
            assembler.load(Width::Word64, answer, argument_slot(roles, 0));
            macro_assembler.store_with_barrier_at(receiver, slot, answer, spare);
            macro_assembler.assembler().move_register(answer, receiver);
        }
        // Nil and a creation's `SmallInteger` are no object: the public
        // nested-class stub's test.
        GuardedAccess::NestedClass => {
            assembler.load(Width::Word64, answer, slot);
            assembler.test_immediate(answer, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, decline);
        }
    }
    macro_assembler.assembler().return_();
}

/// How far a cell's chain start word is shifted to bring its recorded
/// guard down (`cells::CHAIN_START_BITS`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "the chain start takes two bits"
)]
const CHAIN_START_SHIFT: u8 = CHAIN_START_BITS as u8;

// The guarded stubs test the recorded guard against 0 for `NONE`, and
// `cells::chain_start_word` leaves 0 above the start for an entry that
// recorded none.
const _: () = assert!(crate::mixin::DispatchId::NONE.bits() == 0);

/// The stub of a method whose fast path is mirror row `row`, which `stub`
/// serves (`MachineCall::Stub`), at the label it answers: for an Array's
/// or a ByteArray's row, the element its index, in the send's slot 0,
/// names -- read, or written with the value in slot 1 and the value
/// answered -- once the receiver and the index are checked as the row's
/// leaf checks them; for an Array's and a String's `size`, its element
/// count or its code points, and for a String's `at:`, the code point its
/// index in slot 0 names; for a `Float` row, its operation on the receiver
/// and, for a binary one, the argument in slot 0 (`floats::emit`); for
/// `value:sameAs:ifFail:`, whether a `nil`, `true` or `false` receiver
/// equals the argument in slot 0 (`MacroAssembler::constant_identity`);
/// for a `SmallInteger` row, its operation on the receiver and, but for
/// `abs`, the argument in slot 0 (`MacroAssembler::small_integer_operation`);
/// for `arrayClass:new:ifFail:`, an `Array` of as many `nil`s as the
/// size in slot 0 says (`MacroAssembler::allocate_nil_array`); for
/// `string:concatenate:ifFail:`, a `String` of the receiver's code points
/// and then those of the argument in slot 0
/// (`MacroAssembler::concatenate_strings`).
/// Every other case continues at `mirror_method` with the row's number
/// in the field's role, so that the row's leaf decides it. `registers` are five
/// registers it may clobber: none is the receiver's, the field's, the
/// answer's or the send's cells'.
fn emit_row_stub(
    macro_assembler: &mut MacroAssembler,
    (row, stub): (usize, RowStub),
    registers: [Register; 5],
    mirror_method: Label,
) -> Label {
    let roles = macro_assembler.roles();
    let layout = crate::heap::Heap::machine_layout();
    let [index, element, spare, fourth, fifth] = registers;
    let (receiver, answer) = (roles.callee_receiver(), roles.leaf_result);
    let assembler = macro_assembler.assembler();
    let (entry, fallback) = (assembler.label(), assembler.label());
    assembler.bind(entry);
    // A unary row's send has no slot 0, so its stub reads none.
    let float_operation = FloatOperation::of_primitive(MIRROR[row].primitive);
    if MIRROR[row].leaf_arity() > 0 {
        assembler.load(Width::Word64, index, argument_slot(roles, 0));
    }
    match (stub, float_operation) {
        (RowStub::ArrayAt, _) => {
            macro_assembler.load_element_address(receiver, index, element, fallback);
            let assembler = macro_assembler.assembler();
            assembler.load(Width::Word64, answer, word_at(element));
        }
        (RowStub::ArrayAtPut, _) => {
            macro_assembler.load_element_address(receiver, index, element, fallback);
            macro_assembler
                .assembler()
                .load(Width::Word64, answer, argument_slot(roles, 1));
            macro_assembler.store_with_barrier_at(receiver, word_at(element), answer, spare);
            // The barrier's leaf keeps no scratch register: the value
            // answered is read again.
            macro_assembler
                .assembler()
                .load(Width::Word64, answer, argument_slot(roles, 1));
        }
        // The receiver is the class object `new:` was sent to and the
        // size is in the index's register; a decline writes only the
        // answer's, the element's, the spare's and the idiom scratch
        // register, none of which `mirror_method` reads before it writes
        // it.
        (RowStub::ArrayNew, _) => {
            macro_assembler.allocate_nil_array(
                receiver,
                index,
                answer,
                [element, spare],
                (fallback, fallback),
            );
        }
        // The argument is in the index's register. A decline writes only
        // the answer's, the element's, the spare's, the other two given,
        // the field's and the idiom scratch register, none of which
        // `mirror_method` reads before it writes it: the field's it is
        // handed the row in.
        (RowStub::StringConcatenate, _) => {
            macro_assembler.concatenate_strings(
                (receiver, index, answer),
                [element, spare, fourth, fifth, roles.accessor_field],
                fallback,
            );
        }
        (RowStub::ByteArrayAt, _) => {
            macro_assembler.load_byte_address(receiver, index, element, spare, fallback);
            let assembler = macro_assembler.assembler();
            assembler.load(Width::Byte, answer, word_at(element));
            assembler.shift_left(answer, layout.tag_bits);
            assembler.or_immediate(answer, layout.small_integer_tag);
        }
        (RowStub::ByteArrayAtPut, _) => {
            macro_assembler.load_byte_address(receiver, index, element, spare, fallback);
            let assembler = macro_assembler.assembler();
            assembler.load(Width::Word64, answer, argument_slot(roles, 1));
            // A `SmallInteger` from 0 to 255: tagged, and its word below
            // 256's, unsigned, which a negative one's is not.
            assembler.test_immediate(answer, layout.small_integer_tag);
            assembler.jump_if(Condition::Equal, fallback);
            assembler.compare_immediate(answer, BYTE_LIMIT << layout.tag_bits);
            assembler.jump_if(Condition::AboveOrEqual, fallback);
            assembler.move_register(spare, answer);
            assembler.shift_right_logical(spare, layout.tag_bits);
            assembler.store(Width::Byte, word_at(element), spare);
        }
        (RowStub::CollectionSize, _) => {
            macro_assembler.load_array_size(receiver, answer, fallback);
        }
        (RowStub::StringSize, _) => {
            macro_assembler.load_string_size(receiver, answer, fallback);
        }
        (RowStub::StringAt, _) => {
            macro_assembler.load_code_point(receiver, index, (element, answer), fallback);
        }
        (RowStub::Float, None) => {
            unreachable!("internal: a row with a float stub is a float operation's");
        }
        (RowStub::Float, Some(operation)) => {
            // The answer's register is no operand's, and a decline writes
            // only it, the element's and the idiom scratch register, none
            // of which `mirror_method` reads before it writes it: the
            // idiom scratch register it loads with the machine words.
            let registers = FloatRegisters {
                receiver,
                argument: index,
                result: answer,
                spare: element,
            };
            floats::emit(
                macro_assembler,
                operation,
                registers,
                Declines::all_to(fallback),
            );
        }
        // In the three comparisons the argument is in the index's
        // register; a decline writes only the answer's, the element's and
        // the spare's -- and, for `ConstantIdentity`, the idiom scratch
        // register -- none of which `mirror_method` reads before it writes
        // it.
        (RowStub::ConstantIdentity, _) => {
            macro_assembler.constant_identity(
                (receiver, index, answer),
                (element, spare),
                fallback,
            );
        }
        (RowStub::Identical, _) => {
            macro_assembler.object_identity((receiver, index, answer), (element, spare), fallback);
        }
        (RowStub::SymbolEquals, _) => {
            macro_assembler.symbol_equality((receiver, index, answer), (element, spare), fallback);
        }
        // The receiver is copied into the answer's register, the
        // division's dividend; the argument is in the index's, the shift's
        // count, and the element's is the division's remainder. A decline
        // writes only those, the spare's and the idiom scratch register,
        // none of which `mirror_method` reads before it writes it: it reads
        // the argument from its slot.
        (RowStub::Integer, _) => {
            let operation = IntegerRowOperation::of_primitive(MIRROR[row].primitive)
                .expect("internal: a row with an integer stub is an integer operation's");
            debug_assert_eq!(operation.argument_count(), MIRROR[row].leaf_arity());
            debug_assert!(
                answer == roles.dividend
                    && index == roles.shift_count
                    && element == roles.remainder,
                "internal: the integer stub's registers are where the encoder fixes them"
            );
            let registers = IntegerRegisters {
                left: answer,
                right: index,
                remainder: element,
                first_spare: roles.idiom_scratch,
                second_spare: spare,
            };
            macro_assembler.assembler().move_register(answer, receiver);
            let result = macro_assembler.small_integer_operation(
                SmallIntegerOperation::Row(operation),
                registers,
                KnownSmallIntegers::default(),
                &mut |macro_assembler, condition| {
                    macro_assembler.assembler().jump_if(condition, fallback);
                },
            );
            if result != answer {
                macro_assembler.move_register(answer, result);
            }
        }
    }
    let assembler = macro_assembler.assembler();
    assembler.return_();
    assembler.bind(fallback);
    assembler.move_immediate(roles.accessor_field, row as u64);
    assembler.jump(mirror_method);
    entry
}

/// The send's argument slot `position`, where the callee's register 0
/// and on lie: the frame register points at the first.
fn argument_slot(roles: Roles, position: i32) -> Memory {
    Memory {
        base: roles.frame,
        displacement: register_displacement(position),
    }
}

/// The word at `address`.
fn word_at(address: Register) -> Memory {
    Memory {
        base: address,
        displacement: 0,
    }
}

/// One past the largest byte, which `at:put:` on a ByteArray stores.
const BYTE_LIMIT: i32 = 256;

/// The eight bits of the header's word count, once shifted down.
const WORD_COUNT_FIELD_MASK: i32 = 0xFF;

const _: () = assert!((GETTER_STUBS as i32) < WORD_COUNT_FIELD_MASK - 1);
const _: () = assert!((NESTED_CLASS_STUBS as i32) < WORD_COUNT_FIELD_MASK - 1);
const _: () = assert!((SETTER_STUBS as i32) < WORD_COUNT_FIELD_MASK - 1);

/// How far a field's index is shifted to be its byte offset.
const WORD_SHIFT: u8 = 3;

/// These run machine code, on every architecture with an encoder: the
/// registers they name are roles.
#[cfg(all(test, ns_jit))]
mod tests {
    use ns_assembler::Memory;

    use super::emit_group;
    use crate::Symbol;
    use crate::heap::optimized_copies::{DISPATCHING_ROWS, ROW_WORDS, VACANT};
    use crate::interpreter::inline_cache::{CacheRule, GlobalCache, rule_word};
    use crate::jit::macro_assembler::{Abi, register_displacement};
    use crate::jit::stubs::testing::Machine;
    use crate::jit::stubs::{BlockWord, ExitKind, MachineExit};
    use crate::mixin::DispatchId;

    /// The dispatching stub is whole instructions under both encoders:
    /// every method body's dispatching entry jumps into it on x64 and on
    /// AArch64 alike.
    #[test]
    fn the_dispatching_stub_assembles_on_both_architectures() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            for counting in [false, true] {
                let assembled = super::assemble_dispatching_stub(abi, counting);
                assert!(!assembled.bytes.is_empty(), "{abi:?}");
                if abi == Abi::Aapcs64 {
                    assert_eq!(assembled.bytes.len() % 4, 0, "whole instructions");
                }
            }
        }
    }

    /// The dispatching stub enters the copy whose row holds the
    /// receiver's dispatch id and the current class's application word,
    /// and the body's baseline code when no row holds both -- a row with
    /// the receiver's id but another application, a vacant block -- each
    /// of the three fakes exiting at a program counter of its own; its
    /// counting form counts exactly the calls it entered a copy by.
    #[test]
    fn the_dispatching_stub_enters_the_copy_whose_row_matches() {
        let layout = crate::heap::Heap::machine_layout();
        let mut machine = Machine::new();
        let tail = machine.install(&super::assemble_dispatching_stub(Abi::host(), true));
        // A callee entered as a cell's call enters it, exiting at
        // `program_counter`.
        let mut callee = |program_counter: u32| {
            let body = machine.body(|macro_assembler| {
                macro_assembler.begin_called_stub();
                macro_assembler.exit(ExitKind::Reexecute, program_counter);
            });
            machine.executable_address(body)
        };
        let (first_copy, second_copy, baseline_address) = (callee(1), callee(2), callee(3));
        let tail_address = machine.executable_address(tail);
        // An object space of two objects: the receiver, its header's guard
        // 77, and the class, holding application word 0x51.
        let mut space = vec![0u64; 64];
        let word_index = |handle: i64, displacement: i32| {
            usize::try_from((handle + i64::from(displacement)) / 8).expect("inside the space")
        };
        let (receiver, class) = (64i64, 192i64);
        space[word_index(receiver, layout.header_displacement)] = 77;
        space[word_index(class, layout.application_displacement)] = 0x51;
        machine.set_block_word(
            BlockWord::ObjectSpaceBase,
            space.as_mut_ptr().expose_provenance() as u64,
        );
        let block = |rows: &[[u64; ROW_WORDS]]| {
            let mut words = vec![VACANT; DISPATCHING_ROWS * ROW_WORDS];
            for (index, row) in rows.iter().enumerate() {
                words[index * ROW_WORDS..(index + 1) * ROW_WORDS].copy_from_slice(row);
            }
            words
        };
        let cases = [
            (block(&[[77, 0x50, first_copy], [77, 0x51, second_copy]]), 2),
            (block(&[[78, 0x51, first_copy]]), 3),
            (block(&[[77, 0x41, first_copy]]), 3),
            (block(&[]), 3),
        ];
        for (rows, expected) in cases {
            let rows_address = rows.as_ptr().expose_provenance() as u64;
            let entry = machine.body(|macro_assembler| {
                let roles = macro_assembler.roles();
                // Entered by the entry stub's call.
                let assembler = macro_assembler.assembler();
                assembler.move_immediate(roles.callee_receiver(), receiver.cast_unsigned());
                assembler.move_immediate(roles.callee_class(), class.cast_unsigned());
                assembler.move_immediate(roles.dispatching_rows(), rows_address);
                assembler.move_immediate(roles.dispatching_baseline(), baseline_address);
                assembler.move_immediate(roles.send_entry, tail_address);
                assembler.jump_register(roles.send_entry);
            });
            let mut frame = [0u64; 8];
            let (exit, block) = machine.run(entry, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(
                exit,
                MachineExit::Reexecute {
                    program_counter: expected
                }
            );
            // The counting tail counts the calls it enters a copy by, and
            // no other.
            assert_eq!(
                block[BlockWord::DispatchedCalls.index()],
                u64::from(expected == 2),
                "counted as matched"
            );
        }
    }

    /// The megamorphic stub's hash (`emit_group`) is the global cache's
    /// (`GlobalCache::group`), whose hasher's constants it shares
    /// (`hash::MULTIPLIER`, `hash::FINISH_ROTATION`): over every rule,
    /// guards and selectors from the smallest to the widest, and a lexical
    /// rule's N with them, at every group count from the one group of the
    /// contention gate to the most the mirror holds, the group machine
    /// code picks is the one the cache files the key in.
    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_megamorphic_hash_is_the_global_caches() {
        let mut machine = Machine::new();
        // The key in registers 0 to 2, the mask in 3; the group into 4.
        let body = machine.body(|macro_assembler| {
            let roles = macro_assembler.roles();
            macro_assembler.load_frame_register(roles.send_guard, 0);
            macro_assembler.load_frame_register(roles.send_key, 1);
            macro_assembler.load_frame_register(roles.lookup_rule, 2);
            emit_group(
                macro_assembler,
                Memory {
                    base: roles.frame,
                    displacement: register_displacement(3),
                },
            );
            macro_assembler.store_frame_register(4, roles.lookup_hash);
            macro_assembler.exit(ExitKind::Reexecute, 0);
        });
        let span = DispatchId::LIMIT - DispatchId::FIRST_MINTED;
        let guards = (0..40u32)
            .map(|number| DispatchId::FIRST_MINTED + (number * 104_729) % span)
            .chain([DispatchId::FIRST_MINTED, DispatchId::LIMIT - 1]);
        let mut guards: Vec<DispatchId> = guards.map(DispatchId::from_counter).collect();
        guards.push(DispatchId::NONE);
        let selectors = [0u32, 1, 7, 255, 4096, 65_535, 1 << 20, u32::MAX >> 1];
        let mut rules = vec![
            CacheRule::Public,
            CacheRule::LexicalPrivate,
            CacheRule::Super,
        ];
        rules.extend(
            guards
                .iter()
                .take(8)
                .map(|guard| CacheRule::Lexical(*guard)),
        );
        rules.push(CacheRule::Lexical(DispatchId::NONE));
        let mut compared = 0;
        for groups in [1usize, 2, 512, 1 << 19] {
            let cache = GlobalCache::with_groups(groups);
            for guard in &guards {
                for selector in selectors {
                    let selector = Symbol::from_index(selector);
                    for rule in &rules {
                        let mut frame = [
                            u64::from(guard.bits()),
                            selector.index() as u64,
                            rule_word(*rule),
                            groups as u64 - 1,
                            u64::MAX,
                            0,
                            0,
                            0,
                        ];
                        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
                        assert_eq!(exit, MachineExit::Reexecute { program_counter: 0 });
                        let group = cache.group(*guard, selector, *rule);
                        assert_eq!(
                            usize::try_from(frame[4]).expect("a group index") * 2,
                            group,
                            "guard {}, selector {}, rule word {}, {groups} groups",
                            guard.bits(),
                            selector.index(),
                            rule_word(*rule)
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert!(compared > 10_000);
    }
}
