//! The machine words: every word machine code reads or writes between two
//! leaf calls other than frame registers and object fields, which lie in
//! the activation stack's and the object space's reservations -- today
//! the safepoint request, which a back edge polls, the depth count and
//! limit, the end of the activation stack's ordinary room, the
//! immediates' classes and guards, and what an allocation in machine code
//! writes and counts -- held in place outside the heap
//! (`ns_memory::SharedWords`): in the cage's words page, or apart where
//! there is no cage (`docs/design/execution.md`, "The machine words";
//! `memory.md`, "The cage"). Eden's top and limit, which machine code
//! bumps in place, lie in place too, the reservation's own cursor
//! (`ns_memory::SharedCursor`), for the same reason.
//!
//! # Why apart from the heap
//!
//! Machine code runs while `CodeZone::enter` holds the mutator as its
//! context, a `&mut` protected for the whole entry, and a leaf it calls
//! gets a `&mut Mutator` derived from that one. A word inline in the
//! mutator that machine code read through an address taken before the
//! entry would be a foreign access to the protected reference -- undefined
//! behaviour as soon as a leaf wrote it, though no processor would notice
//! and Miri cannot run machine code to say so. So no such word lies in
//! the mutator's own bytes: the area lies in place, which the heap only
//! points to, so no retag of the mutator, the heap or any reference to
//! them covers it.
//!
//! The words are atomics this module never lends mutably: Rust reads and
//! writes them only through shared references to atomics, and machine
//! code through the address `address` exposes, derived from the memory's
//! own pointer -- the argument is `execution.md`'s, "The machine words".
//! The address does not depend on being asked afresh.
//!
//! Atomics, so that a clone can cross to another thread, which may arm
//! the safepoint request while the mutator runs. The mutator's own
//! accesses are `Relaxed`: on x64 and AArch64 a `Relaxed` load or store
//! is the plain instruction a `Cell`'s would be, so the poll in Rust and
//! the one in machine code are the same instructions as without another
//! thread, and machine code's own plain stores stay correct. Only a
//! change one thread makes to a word another may write at once is a
//! `SeqCst` read-modify-write (`fetch_or`, `fetch_and`), paired with
//! `fence` where an ordering beyond the one word is needed.

use ns_memory::SharedWords;
use std::sync::atomic::Ordering;

use crate::types::BuiltinClass;

/// How many immediates there are: `nil`, `false`, `true`, a `SmallInteger`
/// and a `Float`, the indexes `Value::immediate_index` answers.
pub(crate) const IMMEDIATE_COUNT: usize = 5;

/// Where the first `ImmediateClass` word lies.
const IMMEDIATE_CLASSES: usize = 4;

/// Where the first `ImmediateGuard` word lies.
const IMMEDIATE_GUARDS: usize = IMMEDIATE_CLASSES + IMMEDIATE_COUNT;

/// Where the first `BuiltinClassWord` lies: past every word before it.
const BUILTIN_CLASSES: usize = LEAF_OPERANDS + LEAF_OPERAND_COUNT;

/// How many operands machine code hands a leaf beside the one its call
/// carries: as many as an `InitializeSlot` needs, its receiver and the
/// level its frame was entered at beside the value.
pub(crate) const LEAF_OPERAND_COUNT: usize = 2;

/// Where the first `LeafOperand` lies.
const LEAF_OPERANDS: usize = 38;

/// The words of the area. Every word's index is fixed: the fieldless words
/// 0 to 3, the immediates' classes 4 to 8 and their guards 9 to 13, the
/// next generation 14, the callee's receiver and class 15 and 16, the
/// application id table's address and bound 17 and 18, the objects
/// machine code allocated 19, a byte `String`'s header 20, an `Array`'s
/// header 21, the callee's kind 22, a closure's class word and header 23
/// and 24, a frame object's 25 and 26, the code table's epoch 27, the
/// machine entry table's bound 28, the callee closure and whether it
/// counts 29 and 30, a future's class word and header 31 and 32, the
/// unpointed budget 33, the deopt stress mode's countdown 34, a wide
/// `String`'s header 35, a boxed `Float`'s header 36, the native stack's
/// limit 37, a leaf's further operands 38 and 39, and the builtin classes
/// 40 to 77, in `BuiltinClass::ALL`'s
/// order; the rest are free for the later stages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MachineWord {
    /// Not zero while the run loop's next safepoint must take its slow
    /// path (`Heap::safepoint_requested`); machine code's poll compares
    /// it with zero. A set of bits -- the VM's request, a stress mode's
    /// hold, the debugger's pause and commands (`heap::REAL_REQUEST` and
    /// its neighbours) -- each set and cleared by a read-modify-write, so
    /// that no writer erases another's bit.
    SafepointRequested,
    /// How many activations count against the depth limit
    /// (`Heap::counted_depth`), suspended ones included: the heap's push
    /// adds one for a counted activation, its pop takes one away.
    DepthCount,
    /// The count at which a counted push is refused:
    /// `MAX_ACTIVATION_DEPTH` while the depth limit's reserve is free,
    /// `MAX_ACTIVATION_DEPTH + DEPTH_RESERVE` while a VM error's `signal`
    /// holds it (`Mutator::set_depth_reserve`) -- and 0 while a real
    /// safepoint request that lowers it is pending, so that a compiled
    /// callee's one compare refuses its push for the request too
    /// (`Heap::synchronize_depth_limit`).
    DepthLimit,
    /// Where an ordinary push may end without a growth
    /// (`FrameStack::ordinary_end`), as the address of that position: the
    /// lowest one the first position past a frame may have, since the
    /// stack grows downwards, so that a prologue compares its frame's
    /// address less its extent with it.
    OrdinaryStackEnd,
    /// The class object of immediate `index`, as the word a heap object
    /// stores for it: rewritten by the heap after every scavenge,
    /// compaction and move (`Mutator::rewrite_machine_classes`).
    ImmediateClass(usize),
    /// The dispatch id an inline cache guards a send to immediate `index`
    /// on (`Heap::dispatch_id`).
    ImmediateGuard(usize),
    /// In a debug build, the generation the last frame pushed took: the
    /// next push, the heap's or a compiled callee's prologue, takes one
    /// past it (`Heap::peek_next_generation`). Unused in a release build.
    #[cfg_attr(
        all(not(debug_assertions), not(test)),
        expect(dead_code, reason = "only a debug build's generation reads it")
    )]
    NextGeneration,
    /// A compiled call's receiver, as a stored word, handed between
    /// machine code and a leaf: the miss leaf writes the receiver it
    /// decided, which the miss stub hands the callee's machine entry
    /// (`Roles::callee_receiver`), and the miss stub, the leaf stub and the
    /// mirror method stub write the send's, which their leaves read
    /// (`Heap::machine_callee_receiver`). Read only right after it was
    /// written.
    CalleeReceiver,
    /// The current class the miss leaf decided, as `CalleeReceiver` is.
    CalleeClass,
    /// The address of the application id table's row 0
    /// (`heap/application_ids.rs`), fixed for the heap's life.
    ApplicationIds,
    /// How many rows of the application id table are recorded: an
    /// application index at or past it is read nowhere.
    ApplicationIdRows,
    /// How many objects machine code's inline bump placed in eden since
    /// the heap last counted them into its own counts
    /// (`Heap::settle_machine_allocations`): one add per allocation
    /// rather than a call, so that the heap's counts stay the
    /// interpreter's.
    MachineAllocations,
    /// The header word of an `Array` of no words, guarding on its
    /// application's dispatch id: an allocation in machine code adds its
    /// word count (`Heap::machine_word_count_bits`).
    ArrayHeader,
    /// The header word of a byte `String` of no words and no unused
    /// units (`Format::Bytes`), guarding on `String`'s dispatch id: a
    /// concatenation in machine code adds its word count and the unused
    /// units of its last word (`MacroAssembler::concatenate_strings`).
    ByteStringHeader,
    /// The header word of a wide `String` of no words and no unused units
    /// (`Format::ThirtyTwoBit`), as `ByteStringHeader` is a byte one's.
    WideStringHeader,
    /// The kind tag of the frame the initializer leaf decided, shifted to
    /// where a flags word holds it (`Heap::hand_machine_initializer`):
    /// what the callee's prologue adds to its flags word, since an
    /// initializer's code does not say which of its mixin's bodies it runs
    /// as (`jit::sends::prologue`). Read only right after it was written,
    /// as `CalleeReceiver` is.
    CalleeKind,
    /// The kernel's `Closure` class object, as `BuiltinClassWord` holds
    /// a builtin class: the class word of a closure `MakeClosure` makes in
    /// machine code (`jit::closures`).
    ClosureClass,
    /// The header word of a closure of no words, as `ArrayHeader` is an
    /// `Array`'s.
    ClosureHeader,
    /// The kernel-private `Activation` class object, the class word of a
    /// frame object `MakeClosure` reifies in machine code.
    FrameClass,
    /// The header word of a frame object of no words.
    FrameHeader,
    /// The epoch of the heap's code table (`Heap::code_table_epoch`),
    /// renewed whenever a full collection frees a code id: a closure
    /// site's code ids, which machine code stores into the frame objects
    /// and closures it makes, name their bodies only while the site
    /// records this epoch (`jit::closures`).
    CodeTableEpoch,
    /// How many rows of the machine entry table are committed
    /// (`heap/machine_entries.rs`): a code id at or past it is read
    /// nowhere, and its body is called by the interpreter alone.
    MachineEntryRows,
    /// The closure an interpreter's send calls a block's body for, as
    /// `CalleeReceiver` is the receiver: the closure call stub hands it to
    /// the block's prologue (`Roles::callee_closure`), which stores it as
    /// its frame's operand. Read only right after it was written.
    CalleeClosure,
    /// 1 when the closure's activation the interpreter's send calls counts
    /// against the depth limit, 0 when the control flow exempts it
    /// (`Roles::callee_counted`), handed over as `CalleeClosure` is.
    CalleeCounted,
    /// The kernel-private `FutureImplementation` class object, as
    /// `BuiltinClassWord` holds a builtin class: what `ResolveFuture` in
    /// machine code compares a value's class word with, and the class word
    /// of a future `MakeFuture` makes there (`jit::closures`).
    FutureClass,
    /// The header word of a future of no words, as `ArrayHeader` is an
    /// `Array`'s -- or 0 until the heap has made a future
    /// (`Mutator::futures_made`), which only Rust sets, so that machine
    /// code's `MakeFuture` leaves the first one to the generic leaf, which
    /// sets it, and never makes a future the runtime would not look for.
    FutureHeader,
    /// The budget a body's baseline code spends from until the JIT points
    /// its budget word at the body's row (`heap/optimization_budgets.rs`):
    /// always negative (`UNPOINTED_BUDGET`), so that the first spend from
    /// it calls the budget leaf, which points the word and writes this one
    /// back. What every budget word holds at install and wherever its row
    /// is not known, so that the spend needs no test for a word naming
    /// none.
    UnpointedBudget,
    /// Under the deopt stress mode, how many interrupt points optimized
    /// code passes before the next leaves it: each point subtracts one,
    /// and the one that brings it to zero exits there
    /// (`MacroAssembler::count_down_to_deoptimize`); the run loop's
    /// safepoint sets it afresh (`JitState::rotate_deoptimization_countdown`).
    /// Under the invalidate stress mode alone it starts at
    /// `STRESS_INVALIDATION_POINTS` after each of the mode's rounds, and
    /// the point that brings it to zero leaves for the safepoint that runs
    /// the next (`JitState::invalidation_due_for_stress`).
    /// Unread outside the two modes.
    DeoptCountdown,
    /// The whole header word of a boxed `Float` -- guarding on `Float`'s
    /// application, of format `SixtyFourBit`, its class word and one
    /// field after it -- as `Heap::allocate_float` writes it: a boxed
    /// `Float`'s size never varies, so no count is added to it.
    FloatHeader,
    /// The lowest native stack address a frame of optimized code may
    /// reserve its raw area down to: the running thread's lowest usable
    /// address and `jit::NATIVE_STACK_NEED` above it, written at every
    /// entry into machine code, so that every activation the depth limit
    /// allows still finds its return address's room below it
    /// (`jit::sends::prologue`, `r[vm.machine.native-stack-room]`).
    NativeStackLimit,
    /// An operand of an instruction, as a stored word, which machine code
    /// hands the instruction's leaf beside the one the call's own argument
    /// carries (`MacroAssembler::hand_leaf_operand`): a value of the frame
    /// or the level the frame was entered at, so that the leaf reads no
    /// word of the frame. Read only right after it was written, as
    /// `CalleeReceiver` is.
    #[cfg_attr(
        all(not(ns_jit), not(test)),
        expect(dead_code, reason = "only machine code hands a leaf an operand")
    )]
    LeafOperand(usize),
    /// The builtin class object of that kind, as the class word of an
    /// object stores it: rewritten after every scavenge, compaction and
    /// move, as `ImmediateClass` is (`Heap::set_builtin_classes`). What a
    /// builtin class's accessor answers in machine code
    /// (`MacroAssembler::load_builtin_class`), the `Array` class an
    /// allocation of an `Array` writes, and the `Float` class a boxed
    /// `Float`'s. The closure's, the frame object's and the future's class
    /// words stay apart, since what their setters record decides more than
    /// the class (`set_reification_classes`, `set_future_class`).
    BuiltinClassWord(BuiltinClass),
}

/// What `MachineWord::UnpointedBudget` holds: negative, and far enough
/// from `i64::MIN` that no run of spends between two of the budget leaf's
/// calls, which writes it back, wraps it.
pub(crate) const UNPOINTED_BUDGET: i64 = -(1 << 62);

impl MachineWord {
    /// The word's index in the area.
    #[inline(always)]
    pub(crate) const fn index(self) -> usize {
        match self {
            MachineWord::SafepointRequested => 0,
            MachineWord::DepthCount => 1,
            MachineWord::DepthLimit => 2,
            MachineWord::OrdinaryStackEnd => 3,
            MachineWord::ImmediateClass(index) => {
                assert!(index < IMMEDIATE_COUNT);
                IMMEDIATE_CLASSES + index
            }
            MachineWord::ImmediateGuard(index) => {
                assert!(index < IMMEDIATE_COUNT);
                IMMEDIATE_GUARDS + index
            }
            MachineWord::NextGeneration => IMMEDIATE_GUARDS + IMMEDIATE_COUNT,
            MachineWord::CalleeReceiver => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 1,
            MachineWord::CalleeClass => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 2,
            MachineWord::ApplicationIds => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 3,
            MachineWord::ApplicationIdRows => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 4,
            MachineWord::MachineAllocations => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 5,
            MachineWord::ByteStringHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 6,
            MachineWord::ArrayHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 7,
            MachineWord::CalleeKind => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 8,
            MachineWord::ClosureClass => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 9,
            MachineWord::ClosureHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 10,
            MachineWord::FrameClass => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 11,
            MachineWord::FrameHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 12,
            MachineWord::CodeTableEpoch => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 13,
            MachineWord::MachineEntryRows => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 14,
            MachineWord::CalleeClosure => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 15,
            MachineWord::CalleeCounted => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 16,
            MachineWord::FutureClass => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 17,
            MachineWord::FutureHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 18,
            MachineWord::UnpointedBudget => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 19,
            MachineWord::DeoptCountdown => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 20,
            MachineWord::WideStringHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 21,
            MachineWord::FloatHeader => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 22,
            MachineWord::NativeStackLimit => IMMEDIATE_GUARDS + IMMEDIATE_COUNT + 23,
            MachineWord::LeafOperand(index) => {
                assert!(index < LEAF_OPERAND_COUNT);
                LEAF_OPERANDS + index
            }
            MachineWord::BuiltinClassWord(class) => BUILTIN_CLASSES + class as usize,
        }
    }
}

/// The words the area holds: `MachineWord`'s, and room for the words the
/// later stages put here, so that adding one moves none. The builtin
/// classes lie last, so every word past them is free.
pub(super) const WORD_COUNT: usize = 80;

const _: () = assert!(MachineWord::NativeStackLimit.index() < LEAF_OPERANDS);
const _: () = assert!(BUILTIN_CLASSES + BuiltinClass::ALL.len() <= WORD_COUNT);

/// The area. One per heap, created with it and never replaced; a clone
/// is another handle to the same words, which the activation stack keeps
/// to write its end, and which may cross to another thread.
#[derive(Clone)]
pub(crate) struct MachineWords {
    words: SharedWords<WORD_COUNT>,
}

impl MachineWords {
    /// Words of their own: a test's, or the JIT's until the heap shares
    /// its own (`JitState::share_machine_words`).
    pub(crate) fn new() -> MachineWords {
        MachineWords::with(SharedWords::new())
    }

    /// The area, in `layout`'s words page when it has one
    /// (docs/design/memory.md, "The cage").
    pub(crate) fn new_in(layout: &super::layout::Layout) -> MachineWords {
        MachineWords::with(layout.machine_words())
    }

    fn with(words: SharedWords<WORD_COUNT>) -> MachineWords {
        let words = MachineWords { words };
        words.set(
            MachineWord::UnpointedBudget,
            UNPOINTED_BUDGET.cast_unsigned(),
        );
        words
    }

    #[inline(always)]
    pub(crate) fn get(&self, word: MachineWord) -> u64 {
        self.words.words()[word.index()].load(Ordering::Relaxed)
    }

    #[inline(always)]
    pub(crate) fn set(&self, word: MachineWord, value: u64) {
        self.words.words()[word.index()].store(value, Ordering::Relaxed);
    }

    /// Sets the bits of `bits` in `word` and answers its previous value:
    /// one indivisible step, so that a bit another thread sets meanwhile
    /// is never lost to this change, nor this one to its.
    pub(crate) fn fetch_or(&self, word: MachineWord, bits: u64) -> u64 {
        self.words.words()[word.index()].fetch_or(bits, Ordering::SeqCst)
    }

    /// Clears the bits of `word` that `mask` does not hold and answers its
    /// previous value, indivisibly, as `fetch_or` sets them.
    pub(crate) fn fetch_and(&self, word: MachineWord, mask: u64) -> u64 {
        self.words.words()[word.index()].fetch_and(mask, Ordering::SeqCst)
    }

    /// Stores `value` into `word`, sequentially consistent: the debugger's
    /// agent stores 0 into the depth limit word this way after its
    /// `fetch_or` of a request bit, so that the VM's fenced re-read of the
    /// request word orders against both (`Heap::synchronize_depth_limit`).
    pub(crate) fn set_sequentially_consistent(&self, word: MachineWord, value: u64) {
        self.words.words()[word.index()].store(value, Ordering::SeqCst);
    }

    /// A sequentially consistent fence, for one pairing: the VM's store
    /// of the depth limit word, this fence, and its re-read of the
    /// request word, against the debugger's agent's `fetch_or` of a
    /// request bit and its store of 0 into the depth limit word -- a
    /// store-buffering pattern, in which without the fence the VM's read
    /// could miss the bit while its store lands after the agent's 0
    /// (`Heap::synchronize_depth_limit`).
    pub(crate) fn fence() {
        std::sync::atomic::fence(Ordering::SeqCst);
    }

    /// The area's address, exposed, which machine code reads its words
    /// at (`jit::stubs::BlockWord::MachineWords`).
    #[cfg(ns_jit)]
    pub(crate) fn address(&self) -> usize {
        self.words.address()
    }

    /// `word`'s byte offset from the area's address.
    #[cfg(any(ns_jit, test))]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "an index lies below `WORD_COUNT`, 80"
    )]
    pub(crate) fn offset(word: MachineWord) -> i32 {
        const BYTES_PER_WORD: i32 = 8;
        word.index() as i32 * BYTES_PER_WORD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_has_its_own_fixed_offset() {
        let mut offsets = vec![
            MachineWords::offset(MachineWord::SafepointRequested),
            MachineWords::offset(MachineWord::DepthCount),
            MachineWords::offset(MachineWord::DepthLimit),
            MachineWords::offset(MachineWord::OrdinaryStackEnd),
        ];
        for index in 0..IMMEDIATE_COUNT {
            offsets.push(MachineWords::offset(MachineWord::ImmediateClass(index)));
            offsets.push(MachineWords::offset(MachineWord::ImmediateGuard(index)));
        }
        assert_eq!(MachineWords::offset(MachineWord::SafepointRequested), 0);
        assert_eq!(MachineWords::offset(MachineWord::DepthCount), 8);
        assert_eq!(MachineWords::offset(MachineWord::ImmediateClass(0)), 32);
        assert_eq!(MachineWords::offset(MachineWord::ImmediateGuard(0)), 72);
        offsets.push(MachineWords::offset(MachineWord::NextGeneration));
        offsets.push(MachineWords::offset(MachineWord::CalleeReceiver));
        offsets.push(MachineWords::offset(MachineWord::CalleeClass));
        offsets.push(MachineWords::offset(MachineWord::ApplicationIds));
        offsets.push(MachineWords::offset(MachineWord::ApplicationIdRows));
        offsets.push(MachineWords::offset(MachineWord::MachineAllocations));
        offsets.push(MachineWords::offset(MachineWord::ArrayHeader));
        offsets.push(MachineWords::offset(MachineWord::ByteStringHeader));
        offsets.push(MachineWords::offset(MachineWord::WideStringHeader));
        offsets.push(MachineWords::offset(MachineWord::CalleeKind));
        offsets.push(MachineWords::offset(MachineWord::ClosureClass));
        offsets.push(MachineWords::offset(MachineWord::ClosureHeader));
        offsets.push(MachineWords::offset(MachineWord::FrameClass));
        offsets.push(MachineWords::offset(MachineWord::FrameHeader));
        offsets.push(MachineWords::offset(MachineWord::CodeTableEpoch));
        offsets.push(MachineWords::offset(MachineWord::MachineEntryRows));
        offsets.push(MachineWords::offset(MachineWord::CalleeClosure));
        offsets.push(MachineWords::offset(MachineWord::CalleeCounted));
        offsets.push(MachineWords::offset(MachineWord::FutureClass));
        offsets.push(MachineWords::offset(MachineWord::FutureHeader));
        offsets.push(MachineWords::offset(MachineWord::UnpointedBudget));
        offsets.push(MachineWords::offset(MachineWord::DeoptCountdown));
        offsets.push(MachineWords::offset(MachineWord::FloatHeader));
        offsets.push(MachineWords::offset(MachineWord::NativeStackLimit));
        for index in 0..LEAF_OPERAND_COUNT {
            offsets.push(MachineWords::offset(MachineWord::LeafOperand(index)));
        }
        // The numbers `MachineWord`'s comment gives.
        assert_eq!(LEAF_OPERANDS..BUILTIN_CLASSES, 38..40);
        assert_eq!(BUILTIN_CLASSES + BuiltinClass::ALL.len(), 78);
        for class in BuiltinClass::ALL {
            offsets.push(MachineWords::offset(MachineWord::BuiltinClassWord(class)));
        }
        offsets.sort_unstable();
        offsets.dedup();
        assert_eq!(
            offsets.len(),
            28 + 2 * IMMEDIATE_COUNT + LEAF_OPERAND_COUNT + BuiltinClass::ALL.len()
        );
    }

    #[test]
    fn a_clone_shares_the_words() {
        let words = MachineWords::new();
        let other = words.clone();
        other.set(MachineWord::DepthCount, 7);
        assert_eq!(words.get(MachineWord::DepthCount), 7);
    }

    #[test]
    fn a_clone_of_the_words_is_shared_across_threads() {
        let words = MachineWords::new();
        let other = words.clone();
        let writer = std::thread::spawn(move || other.set(MachineWord::DepthLimit, 7));
        assert!(writer.join().is_ok());
        assert_eq!(words.get(MachineWord::DepthLimit), 7);
    }

    #[test]
    fn fetch_or_and_fetch_and_change_bits_and_answer_the_previous_value() {
        let words = MachineWords::new();
        let other = words.clone();
        let writer =
            std::thread::spawn(move || other.fetch_or(MachineWord::SafepointRequested, 0b100));
        assert_eq!(
            words.fetch_or(MachineWord::SafepointRequested, 0b001) & 0b001,
            0
        );
        let other_previous = writer.join();
        assert!(other_previous.is_ok_and(|previous| previous & 0b100 == 0));
        MachineWords::fence();
        assert_eq!(words.get(MachineWord::SafepointRequested), 0b101);
        assert_eq!(
            words.fetch_and(MachineWord::SafepointRequested, !0b001),
            0b101
        );
        assert_eq!(words.get(MachineWord::SafepointRequested), 0b100);
    }
}
