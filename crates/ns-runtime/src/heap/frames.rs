//! The stack of running activations as frames of tagged words in one
//! reservation (`docs/design/execution.md`, "Representation"). A word is
//! named by its position, counted from the stack's outermost end, and the
//! stack grows downwards: position 0 lies `ZERO_WORDS` words below the
//! reservation's end, those staying zero, and each next one lies 8 bytes
//! lower. This file alone turns a position into
//! a place (`StackWords`, `FrameStack::address_of`); everywhere else
//! *above* and *below* compare positions. Each frame
//! is its arguments, a header of `frame_header::COUNT` words, then the rest
//! of its registers, innermost highest; a callee a send pushes lies on its
//! sender's argument slots, which are its own arguments, every other frame
//! above its sender's whole window. Every word a frame writes is a valid
//! tagged `Word` -- a number a `SmallInteger`, an absent handle nil -- but
//! its header's first, a raw return address
//! (`frame_header::RETURN_ADDRESS`), and the collector's trace of the
//! stack drops every register no frame reads before it writes it as it
//! walks the frames, before it traces each frame's words
//! (`Heap::trace_stack`), so that the trace takes every other word below
//! the top as a value, with no stack map.

use super::machine_words::{MachineWord, MachineWords};
use super::space::reserve_falling_back;
use super::{Word, out_of_memory};
use ns_memory::{MemoryError, Reservation};
use std::ops::Range;

/// How much address space a heap's frame stack reserves. Reserved space
/// costs nothing until it is committed; this bounds the words of every
/// running register file together, a net beneath the depth limit for
/// frames whose register files the activation count does not bound.
#[cfg(target_pointer_width = "64")]
pub(super) const STACK_RESERVATION: usize = 16 << 30;
#[cfg(not(target_pointer_width = "64"))]
pub(super) const STACK_RESERVATION: usize = 256 << 20;

/// The most words a stack may hold: a frame's offset is stored in 32 bits
/// -- an `ActivationReference`, a `RegisterBase`, a caller word read back
/// -- and `u32::MAX` is the empty stack's `NO_FRAME`, so a larger
/// reservation would truncate an offset into another frame's at exit
/// status 0.
const MAXIMUM_STACK_WORDS: usize = 1 << 31;

const _: () = assert!(
    STACK_RESERVATION / 8 <= MAXIMUM_STACK_WORDS,
    "the stack's reservation must keep every frame offset inside 32 bits"
);

#[cfg(test)]
thread_local! {
    /// The reservation, in bytes, the next `ActivationStack` of this thread
    /// takes instead of `STACK_RESERVATION`: how a test gets a stack small
    /// enough to fill (`with_stack_reservation`).
    static STACK_RESERVATION_OVERRIDE: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

/// Runs `body` with every stack this thread builds reserving `bytes`, for a
/// test of the stack's bound. The override ends with `body`, a panic in it
/// included, so that no later test on the thread inherits the small stack.
#[cfg(test)]
pub(crate) fn with_stack_reservation<T>(bytes: usize, body: impl FnOnce() -> T) -> T {
    STACK_RESERVATION_OVERRIDE.set(Some(bytes));
    let _reset = core::mem::DropGuard::new((), |()| STACK_RESERVATION_OVERRIDE.set(None));
    body()
}

#[cfg(all(test, ns_jit))]
thread_local! {
    /// The distance `far_caller_link_word` says at most on this thread, where a
    /// test lowers it (`with_longest_distance`).
    static LONGEST_DISTANCE_OVERRIDE: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

/// Runs `body` with the caller word of every frame above a stretch of machine
/// code's frames saying at most `words`: how a test has a stretch reach further
/// down than the word can say, which takes gibibytes of stack otherwise. Ends
/// with `body`, as `with_stack_reservation` does.
#[cfg(all(test, ns_jit, debug_assertions))]
pub(crate) fn with_longest_distance<T>(words: usize, body: impl FnOnce() -> T) -> T {
    LONGEST_DISTANCE_OVERRIDE.set(Some(words));
    let _reset = core::mem::DropGuard::new((), |()| LONGEST_DISTANCE_OVERRIDE.set(None));
    body()
}

/// How far below a frame's start `far_caller_link_word` says the top at most.
#[cfg(any(test, ns_jit))]
fn longest_distance() -> usize {
    #[cfg(all(test, ns_jit))]
    if let Some(words) = LONGEST_DISTANCE_OVERRIDE.get() {
        return words;
    }
    LONGEST_DISTANCE
}

/// The reservation a new stack takes.
pub(super) fn stack_reservation() -> usize {
    #[cfg(test)]
    if let Some(bytes) = STACK_RESERVATION_OVERRIDE.get() {
        return bytes;
    }
    STACK_RESERVATION
}

/// How much of a reservation only the depth limit's reserve may use, as a
/// fraction of it: 1 in this many words. An ordinary push is refused once
/// it would end in the last 1/16th, as one counted push is refused at
/// `MAX_ACTIVATION_DEPTH`; a push made while the depth reserve is held
/// (`Mutator::push`) may use all of it, so that the `signal` of the
/// overflow, its handler search and its handler have room to run.
const RESERVE_FRACTION: usize = 16;

/// The least a growth commits beyond what is committed, in bytes, so that
/// a shallow program commits once.
const MINIMUM_GROWTH: usize = 64 << 10;

/// The most a growth commits beyond what is committed, in bytes, unless
/// the push needs more: growth doubles the committed range up to this
/// step, so that a deep recursion makes one system call per doubling
/// rather than one per page, and a very deep one commits little past what
/// it uses.
const MAXIMUM_GROWTH: usize = 16 << 20;

/// The word offsets of a frame's header from the header's start, which a
/// frame's arguments precede and the rest of its registers follow from
/// `COUNT` on. Every word but the first, `RETURN_ADDRESS`, holds a tagged
/// value (`docs/design/execution.md`, the table of header words).
pub(super) mod frame_header {
    /// The word for the address the frame returns to, directly past its
    /// last argument, where x64's `call` writes one: the one word of a
    /// frame that is raw, a value to nobody, whatever it holds. A frame
    /// whose caller is interpreted holds `NO_RETURN_ADDRESS`.
    pub const RETURN_ADDRESS: usize = 0;
    /// The receiver, a value.
    pub const RECEIVER: usize = 1;
    /// The class object, or nil for a top-level activation.
    pub const CURRENT_CLASS: usize = 2;
    /// The closure object of a block frame, the class of a class-carrying
    /// kind, its current class again
    /// (`kind_tag::runs_for_its_current_class`), the selector as a
    /// `SmallInteger` of a method frame, nil otherwise.
    pub const OPERAND: usize = 3;
    /// The married frame object, or nil.
    pub const REIFIED: usize = 4;
    /// The `FrameFlags`, a `SmallInteger`.
    pub const FLAGS: usize = 5;
    /// The `CodeId` of the body the frame runs, a `SmallInteger`.
    pub const CODE: usize = 6;
    /// The program counter, a `SmallInteger`, stored at the observable
    /// points only.
    pub const PROGRAM_COUNTER: usize = 7;
    /// The feedback base, a `SmallInteger`.
    pub const FEEDBACK_BASE: usize = 8;
    /// The word offset of the frame below and how far the top stood
    /// above this frame's start when it was pushed -- the caller's window
    /// end, which its pop gives back -- packed into one `SmallInteger`
    /// (`caller_link_word`); nil in the bottom frame.
    pub const CALLER: usize = 9;
    /// Nil for `Deliver`, otherwise the continuation's row in the heap's
    /// side table, a `SmallInteger`.
    pub const CONTINUATION: usize = 10;
    /// The recorded guard, a `SmallInteger`.
    pub const GUARD: usize = 11;
    /// The entered level, a `SmallInteger`.
    pub const ENTERED_LEVEL: usize = 12;
    /// How many registers follow the header, a `SmallInteger`: the frame's
    /// window less its arguments, which lie below the header -- copied
    /// values, temporaries and scratch -- so that the window ends at
    /// `offset + COUNT + REGISTER_COUNT`. A word of its own, since a body's
    /// registers can pass the 16 bits the flags give the argument count.
    pub const REGISTER_COUNT: usize = 13;
    /// The header's size, and how many register numbers it takes between a
    /// frame's arguments and the rest of its registers
    /// (`bytecode::HEADER_REGISTERS`). The same in every build, a debug
    /// build's generation riding in the flags word, so that the register
    /// numbering the compiler decides around the header holds in both.
    pub const COUNT: usize = 14;

    /// The return word of a frame whose caller is interpreted.
    pub const NO_RETURN_ADDRESS: u64 = 0;

    /// The first header word that holds a value: the return address is
    /// the one before it, so that whoever reads a frame's words by
    /// position skips it by starting here.
    pub const FIRST_TAGGED: usize = RETURN_ADDRESS + 1;
}

/// The kind of activation a frame runs, as `FrameFlags` records it: one
/// tag for each `ActivationKind`, an initializer's once for each
/// `InitializerBody`, so that the flags and the operand word together
/// rebuild the kind. A numbering of this module's own, never written to
/// an image: the image's wire tags are another, pinned namespace.
pub(super) mod kind_tag {
    /// `ActivationKind::Method`; the operand holds the selector.
    pub const METHOD: u8 = 0;
    /// `ActivationKind::Closure`; the operand holds the closure.
    pub const CLOSURE: u8 = 1;
    /// `ActivationKind::TopLevel`; the operand is nil.
    pub const TOP_LEVEL: u8 = 2;
    /// `ActivationKind::Initializer` with `InitializerBody::Full`; the
    /// operand holds the class.
    pub const INITIALIZER_FULL: u8 = 3;
    /// `ActivationKind::Initializer` with `InitializerBody::OwnPart`; the
    /// operand holds the class.
    pub const INITIALIZER_OWN_PART: u8 = 4;
    /// `ActivationKind::Initializer` with `InitializerBody::Standalone`;
    /// the operand holds the class.
    pub const INITIALIZER_STANDALONE: u8 = 5;
    /// `ActivationKind::SuperclassClause`; the operand holds the class.
    pub const SUPERCLASS_CLAUSE: u8 = 6;
    /// `ActivationKind::Factory`; the operand holds the class.
    pub const FACTORY: u8 = 7;

    /// Whether a frame of the kind `tag` runs an initializer's body.
    #[cfg(debug_assertions)]
    pub const fn is_initializer(tag: u8) -> bool {
        matches!(
            tag,
            INITIALIZER_FULL | INITIALIZER_OWN_PART | INITIALIZER_STANDALONE
        )
    }

    /// Whether the operand of a frame of the kind `tag` is the class it
    /// runs for, which every push hands it as its current class too, and
    /// which nothing changes in the one word alone: whoever asks reads the
    /// current class, the one of the two a frame of optimized code keeps
    /// (`jit/optimizing/description.rs`).
    pub const fn runs_for_its_current_class(tag: u8) -> bool {
        matches!(
            tag,
            INITIALIZER_FULL
                | INITIALIZER_OWN_PART
                | INITIALIZER_STANDALONE
                | SUPERCLASS_CLAUSE
                | FACTORY
        )
    }
}

/// Where each field of `FrameFlags` sits in the flags word's
/// `SmallInteger`: the kind tag in bits 0-7, the argument count in bits
/// 8-23, `counted` at 24, `retains_registers` at 25, `compiled` at 26,
/// `trapped` at 27 and, in a debug build, the 30-bit generation in bits
/// 28-57, and a compiled block's call shift in bits 58-59
/// (`CALL_SHIFT_BITS`); 60 bits, inside 61.
pub(crate) const KIND_TAG_MASK: u64 = 0xFF;
pub(crate) const ARGUMENT_COUNT_SHIFT: u32 = 8;
pub(crate) const ARGUMENT_COUNT_MASK: u64 = 0xFFFF;
pub(crate) const COUNTED_BIT: u64 = 1 << 24;
pub(crate) const RETAINS_REGISTERS_BIT: u64 = 1 << 25;
pub(crate) const COMPILED_BIT: u64 = 1 << 26;
const TRAPPED_BIT: u64 = 1 << 27;
/// Past every field of `FrameFlags`, which reads none of them: the slots a
/// compiled call shifted a block's frame on by, so that the block writes
/// none of the send's slots (`jit::targets`'s closure stubs). Written by the
/// block's prologue, kept by the divorce of a frame that
/// retains its registers (`Heap::write_machine_frame`) and read by its
/// machine code's return, which shifts the frame register back before it
/// returns to the send.
#[cfg(ns_jit)]
pub(crate) const CALL_SHIFT_BITS: u64 = 0b11 << 58;
/// A release build's return brings the call shift down to bytes in one
/// shift of the flags word (`jit::sends::load_call_shift`), which leaves
/// the three bits below it in the result: no field may reach them, or a
/// block's return lands in another frame.
#[cfg(all(ns_jit, not(debug_assertions)))]
const _: () = assert!(
    (KIND_TAG_MASK
        | (ARGUMENT_COUNT_MASK << ARGUMENT_COUNT_SHIFT)
        | COUNTED_BIT
        | RETAINS_REGISTERS_BIT
        | COMPILED_BIT
        | TRAPPED_BIT)
        < 1 << (CALL_SHIFT_BITS.trailing_zeros() - size_of::<Word>().trailing_zeros()),
    "a field of the flags word reaches the bits a block's return takes for its shift"
);
#[cfg(debug_assertions)]
pub(crate) const GENERATION_SHIFT: u32 = 28;
#[cfg(debug_assertions)]
const GENERATION_MASK: u64 = 0x3FFF_FFFF;
/// The bits below a `SmallInteger`'s payload.
pub(crate) const SMALL_INTEGER_TAG_BITS: u32 = 3;
/// A `SmallInteger`'s tag.
const SMALL_INTEGER_TAG: u64 = 0b001;

/// What a frame's flags word holds, packed into one `SmallInteger` as
/// Cog's and Primordial Soup's frame flags are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrameFlags {
    /// One of `kind_tag`'s constants.
    pub(super) kind_tag: u8,
    /// The arguments copied into the first registers: at most the
    /// register ceiling, `u16::MAX`, since every argument is a register.
    pub(super) argument_count: u16,
    /// Whether the activation counts against the depth limit.
    pub(super) counted: bool,
    /// Whether a frame object married to the activation keeps its
    /// registers when the activation returns.
    pub(super) retains_registers: bool,
    /// Whether the frame stopped in machine code: its body's machine code
    /// called the frame above it, which an exit materialized
    /// (`jit::materialize`), so that the run loop resumes it in machine
    /// code when it is returned to (`vm::resume_caller`). Cleared whenever
    /// the frame goes on interpreted instead: the innermost frame an exit
    /// leaves, and one the loop does not resume in machine code. A baseline
    /// frame's words are the interpreter's, so clearing the bit is the
    /// whole conversion to an interpreted frame.
    pub(super) compiled: bool,
    /// Whether a trap threw the frame out of an optimized copy, which the
    /// stack's `TrappedFrames` names. Every push writes the flags word
    /// whole, so that no later activation at the same offset holds the
    /// bit, and only a frame the run loop runs or enters machine code at
    /// has it: machine code writes no such frame's flags word.
    pub(super) trapped: bool,
    /// The activation's generation, which a debug build checks every
    /// `ActivationReference` against; 30 bits.
    #[cfg(debug_assertions)]
    pub(super) generation: u32,
}

impl FrameFlags {
    /// The flags of an activation of kind `kind_tag` handed
    /// `argument_count` arguments; a debug build's generation is 0 until
    /// `with_generation` names it.
    #[inline(always)]
    pub(super) fn new(
        kind_tag: u8,
        argument_count: u16,
        counted: bool,
        retains_registers: bool,
    ) -> FrameFlags {
        FrameFlags {
            kind_tag,
            argument_count,
            counted,
            retains_registers,
            compiled: false,
            trapped: false,
            #[cfg(debug_assertions)]
            generation: 0,
        }
    }

    /// These flags with the generation `generation`, which must fit 30
    /// bits.
    #[cfg(debug_assertions)]
    #[inline(always)]
    pub(super) fn with_generation(self, generation: u32) -> FrameFlags {
        debug_assert!(
            u64::from(generation) <= GENERATION_MASK,
            "internal: a generation fits 30 bits"
        );
        FrameFlags { generation, ..self }
    }

    /// The flags as the `SmallInteger` word the header stores.
    #[inline(always)]
    pub(super) fn word(self) -> Word {
        let mut payload =
            u64::from(self.kind_tag) | (u64::from(self.argument_count) << ARGUMENT_COUNT_SHIFT);
        if self.counted {
            payload |= COUNTED_BIT;
        }
        if self.retains_registers {
            payload |= RETAINS_REGISTERS_BIT;
        }
        if self.compiled {
            payload |= COMPILED_BIT;
        }
        if self.trapped {
            payload |= TRAPPED_BIT;
        }
        #[cfg(debug_assertions)]
        {
            payload |= (u64::from(self.generation) & GENERATION_MASK) << GENERATION_SHIFT;
        }
        number_word(payload)
    }

    /// The flags a header's flags word holds; `word` must be one `word`
    /// answered.
    #[inline(always)]
    pub(super) fn of_word(word: Word) -> FrameFlags {
        let payload = number_of(word);
        FrameFlags {
            kind_tag: (payload & KIND_TAG_MASK) as u8,
            argument_count: ((payload >> ARGUMENT_COUNT_SHIFT) & ARGUMENT_COUNT_MASK) as u16,
            counted: payload & COUNTED_BIT != 0,
            retains_registers: payload & RETAINS_REGISTERS_BIT != 0,
            compiled: payload & COMPILED_BIT != 0,
            trapped: payload & TRAPPED_BIT != 0,
            #[cfg(debug_assertions)]
            generation: ((payload >> GENERATION_SHIFT) & GENERATION_MASK) as u32,
        }
    }
}

/// A header word's number -- a code id, a program counter, an offset, a
/// row, a guard -- as the `SmallInteger` the word holds. Every one a frame
/// stores is far inside 61 bits, so the encoding is exact and needs none
/// of `count_word`'s saturation, which the push would pay for.
#[inline(always)]
pub(super) fn number_word(number: u64) -> Word {
    debug_assert!(
        number < 1 << 60,
        "internal: a frame's number fits a SmallInteger"
    );
    Word::from_bits((number << SMALL_INTEGER_TAG_BITS) | SMALL_INTEGER_TAG)
}

/// The bits of a caller word (`frame_header::CALLER`) that hold the
/// caller's offset: every offset is below `MAXIMUM_STACK_WORDS`, 2^31.
const CALLER_OFFSET_BITS: u32 = 31;

/// The bits above the caller's offset, which hold how far the top the
/// frame was pushed at -- its caller's window end or past it -- lies above
/// the frame's start, a signed number: 30, so that the word is a
/// `SmallInteger`. A frame is pushed at the top, so that the distance is
/// 0; on its caller's slots, so that it is more; or, by optimized code, on
/// the arguments past the slots its values lie in and so past the top
/// (`r[vm.machine.raw-area]`), so that it is less than 0. Each frame of a
/// chain laid on slots starts inside the window of every frame below it in
/// the chain, and the top stands at the end of one of those windows, so
/// the distance is at most the largest window in the chain, whose registers
/// are numbered in 16 bits, as every word of an optimized frame is:
/// either way far inside 2^29. The one frame it may be longer for is one above
/// a stretch of machine code's frames that stands, whose caller lies below all
/// of them: the word holds `LONGEST_DISTANCE` then, and whoever pops the frame
/// has the top from what is kept of the stretch (`jit::held`).
const CALLER_TOP_BITS: u32 = 61 - CALLER_OFFSET_BITS;

/// How far below a frame's start its caller word can say that the top it was
/// pushed at lies.
#[cfg(any(test, ns_jit))]
const LONGEST_DISTANCE: usize = (1 << (CALLER_TOP_BITS - 1)) - 1;

const _: () = assert!(MAXIMUM_STACK_WORDS <= 1 << CALLER_OFFSET_BITS);

/// The caller word of a frame pushed on `caller` from stack word `start`,
/// its first argument, while the top stood at `top`: its caller's window
/// end or past it, which the frame's pop restores without reading the
/// caller's header.
#[inline(always)]
pub(super) fn caller_link_word(caller: u32, start: usize, top: usize) -> Word {
    let above = (top as i64) - (start as i64);
    debug_assert!(
        above.unsigned_abs() < 1 << (CALLER_TOP_BITS - 1)
            && u64::from(caller) < 1 << CALLER_OFFSET_BITS,
        "internal: a caller word's offset and distance fit their bits"
    );
    let distance = above.cast_unsigned() << (CALLER_OFFSET_BITS + SMALL_INTEGER_TAG_BITS);
    Word::from_bits(distance | number_word(u64::from(caller)).bits())
}

/// `caller_link_word` of a frame whose caller may lie below a stretch of
/// machine code's frames that stands: a top further below than the word can say
/// stands as `LONGEST_DISTANCE`. Apart from it, since the interpreter's push,
/// whose caller is the frame right below, has no use for the compare.
#[cfg(any(test, ns_jit))]
pub(super) fn far_caller_link_word(caller: u32, start: usize, top: usize) -> Word {
    let nearest = start.saturating_sub(longest_distance());
    caller_link_word(caller, start, top.max(nearest))
}

/// The caller's offset a caller word holds.
#[inline(always)]
pub(super) fn caller_offset_of(word: Word) -> u32 {
    debug_assert!(
        word.is_small_integer(),
        "internal: a caller word is a SmallInteger"
    );
    ((word.bits() >> SMALL_INTEGER_TAG_BITS) & ((1 << CALLER_OFFSET_BITS) - 1)) as u32
}

/// The top at which the frame that starts at stack word `start` was
/// pushed, which its caller word holds as a distance.
#[inline(always)]
pub(super) fn caller_top_of(word: Word, start: usize) -> usize {
    let distance = word.bits().cast_signed() >> (CALLER_OFFSET_BITS + SMALL_INTEGER_TAG_BITS);
    start.wrapping_add_signed(distance as isize)
}

/// The number `number_word` stored; `word` must be one it answered.
#[inline(always)]
pub(super) fn number_of(word: Word) -> u64 {
    debug_assert!(
        word.is_non_negative_small_integer(),
        "internal: a frame's number word is a SmallInteger of 0 or more"
    );
    word.bits() >> SMALL_INTEGER_TAG_BITS
}

/// The number of a header word that holds a 32-bit id, index or count --
/// a code id, a feedback base, a continuation row, an entered level, a
/// guard, a selector's index -- which `number_word`
/// stored from that `u32`. A helper rather than `u32::try_from`, whose
/// check the push and the run loop would pay on every read.
#[inline(always)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the word was stored from a u32, so the number fits one"
)]
pub(super) fn number_as_u32(word: Word) -> u32 {
    let number = number_of(word);
    debug_assert!(
        number <= u64::from(u32::MAX),
        "internal: a frame's 32-bit number word holds a u32"
    );
    number as u32
}

/// The number of a header word that holds an index or a count of the
/// target's width -- a code table's row, a register count, a program
/// counter, a `usize` bounded by `INSTRUCTION_LIMIT` -- which `number_word` stored from a `usize` or narrower. A
/// helper rather than `usize::try_from`, whose check a 32-bit target's
/// run loop would pay on every read.
#[inline(always)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the word was stored from a usize or narrower, so the number fits the target's width"
)]
pub(super) fn number_as_usize(word: Word) -> usize {
    let number = number_of(word);
    debug_assert!(
        usize::try_from(number).is_ok(),
        "internal: a frame's index or count fits the target's width"
    );
    number as usize
}

/// A word offset on the stack as the 32 bits a frame's offset is stored
/// in -- an `ActivationReference`, a `RegisterBase`, a caller word. Every
/// offset is below the reservation's words, which `MAXIMUM_STACK_WORDS`
/// bounds to 2^31.
#[inline(always)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a stack offset is below MAXIMUM_STACK_WORDS, 2^31, which the reservation's assertion keeps"
)]
pub(super) fn stack_offset(offset: usize) -> u32 {
    debug_assert!(
        offset < MAXIMUM_STACK_WORDS,
        "internal: a stack offset lies inside the reservation"
    );
    offset as u32
}

/// A push the reservation cannot hold, which the caller raises as the
/// depth limit's `stack overflow: recursion too deep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ReservationExhausted;

/// Consecutive words of the stack, numbered by position from the first of
/// them: the one place, with `StackWordsMut` and `FrameHeader`, that knows
/// that a higher position lies at a lower address, so that whoever copies,
/// fills or traces words names registers and never an address. The slice is
/// in address order, the first position last.
#[derive(Clone, Copy)]
pub(super) struct StackWords<'stack>(&'stack [u64]);

impl<'stack> StackWords<'stack> {
    /// How many words these are.
    #[cfg(test)]
    pub(super) fn len(self) -> usize {
        self.0.len()
    }

    /// The word at `position`, which must be one of these.
    #[inline(always)]
    pub(super) fn word(self, position: usize) -> u64 {
        self.0[place(self.0.len(), position)]
    }

    /// The words at `positions`.
    #[inline(always)]
    pub(super) fn window(self, positions: Range<usize>) -> StackWords<'stack> {
        StackWords(&self.0[places(self.0.len(), positions)])
    }

    /// The frame header that starts at `position`, `None` where it does not
    /// lie in these words.
    #[cfg(debug_assertions)]
    pub(super) fn header(self, position: usize) -> Option<FrameHeader<'stack>> {
        let end = position.checked_add(frame_header::COUNT)?;
        let from = self.0.len().checked_sub(end)?;
        let words = self.0.get(from..from + frame_header::COUNT)?;
        words.try_into().ok().map(FrameHeader)
    }

    /// The words by position.
    #[cfg(test)]
    pub(super) fn iter(self) -> impl ExactSizeIterator<Item = &'stack u64> {
        self.0.iter().rev()
    }
}

/// `StackWords`, to write.
pub(super) struct StackWordsMut<'stack>(&'stack mut [u64]);

impl<'stack> StackWordsMut<'stack> {
    /// How many words these are.
    #[inline(always)]
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    /// Writes the word at `position`, which must be one of these.
    #[inline(always)]
    pub(super) fn set(&mut self, position: usize, bits: u64) {
        let place = place(self.0.len(), position);
        self.0[place] = bits;
    }

    /// The words below `position` and those from it on.
    #[inline(always)]
    pub(super) fn split_at(
        self,
        position: usize,
    ) -> (StackWordsMut<'stack>, StackWordsMut<'stack>) {
        let place = self.0.len().wrapping_sub(position);
        let (from, below) = self.0.split_at_mut(place);
        (StackWordsMut(below), StackWordsMut(from))
    }

    /// The words at `positions`.
    #[inline(always)]
    pub(super) fn window(&mut self, positions: Range<usize>) -> StackWordsMut<'_> {
        let places = places(self.0.len(), positions);
        StackWordsMut(&mut self.0[places])
    }

    /// Writes `bits` into every one of these words.
    #[inline(always)]
    pub(super) fn fill(&mut self, bits: u64) {
        self.0.fill(bits);
    }

    /// Copies `words`, as many as these, each to the position it has among
    /// them. A loop the compiler keeps inline: `copy_from_slice` would call
    /// out of line on every push.
    #[inline(always)]
    pub(super) fn copy_words(&mut self, words: StackWords<'_>) {
        for (word, copied) in self.0.iter_mut().zip(words.0) {
            *word = *copied;
        }
    }

    /// The words by position, to write.
    #[inline(always)]
    pub(super) fn iter_mut(self) -> impl ExactSizeIterator<Item = &'stack mut u64> {
        self.0.iter_mut().rev()
    }

    /// These words as a frame's header, to write. Panics where they are not
    /// `frame_header::COUNT`.
    #[inline(always)]
    pub(super) fn into_header(self) -> HeaderMut<'stack> {
        match self.0.try_into() {
            Ok(header) => HeaderMut(header),
            Err(_) => unreachable!("internal: a frame's header is written whole"),
        }
    }
}

/// `FrameHeader`, to write.
pub(super) struct HeaderMut<'stack>(&'stack mut [u64; frame_header::COUNT]);

impl HeaderMut<'_> {
    /// Writes header word `field`, one of `frame_header`'s.
    #[inline(always)]
    pub(super) fn set(&mut self, field: usize, word: Word) {
        self.0[header_place(field)] = word.bits();
    }
}

/// Where the word at `position` of `count` words lies in their slice, which
/// is in address order; past the slice for a position that is none of them,
/// so that the slice's own check refuses it.
#[inline(always)]
fn place(count: usize, position: usize) -> usize {
    count.wrapping_sub(position).wrapping_sub(1)
}

/// `place` of a range of positions.
#[inline(always)]
fn places(count: usize, positions: Range<usize>) -> Range<usize> {
    count.wrapping_sub(positions.end)..count.wrapping_sub(positions.start)
}

/// Where header word `field` lies among a header's words in address order.
#[inline(always)]
const fn header_place(field: usize) -> usize {
    frame_header::COUNT - 1 - field
}

/// The header of a frame on the stack, read by field.
#[derive(Clone, Copy)]
pub(super) struct FrameHeader<'stack>(&'stack [u64; frame_header::COUNT]);

impl FrameHeader<'_> {
    /// Header word `field`, one of `frame_header`'s.
    #[inline(always)]
    pub(super) fn word(self, field: usize) -> Word {
        Word::from_bits(self.0[header_place(field)])
    }
}

/// The frames of the running activations: one reservation of words,
/// committed from its high end down as the stack deepens, and given back
/// above its top after a full collection once enough lies unused there
/// (`shrink`). Every number here is a position, but where it says bytes.
/// Everything it lends is `[0, top)`. The caller of a push
/// writes the header and the registers the frame reads before it writes
/// them, and no other: a scratch register keeps whatever the stack last
/// held there, and so does a register a pop gives back, until the
/// collector's pre-pass drops it before a trace (`Heap::trace_stack`).
/// The top never stands below the innermost frame's window end, nor below
/// the window end of a frame a callee lies on the slots of.
pub(super) struct FrameStack {
    /// Its last `ZERO_WORDS` words belong to no position
    /// (`Reservation::keep_past_suffix`).
    reservation: Reservation,
    /// The first word past the innermost frame.
    top: usize,
    /// The end of the committed range, as a position: the words before it
    /// and the zero words fill a whole number of pages (`committed_bytes`).
    /// Never below `top`.
    committed: usize,
    /// `fault_room` in words.
    fault_room: usize,
    /// The reservation's low end, as a position: no frame ends past it.
    limit: usize,
    /// Where an ordinary frame must end by, in words: `limit` less the
    /// reserve. Only a reserved push (`push_reserved`) ends past it.
    ordinary_limit: usize,
    /// Where an ordinary push may end without a growth: the committed end
    /// less the fault room or `ordinary_limit`, whichever is lower, so that
    /// the one comparison of the hot path also refuses a frame that would
    /// use the reserve, though a reserved push has committed past it, and
    /// so that a frame machine code runs on always has the fault room
    /// committed past its end (`fault_room`).
    ordinary_end: usize,
    /// The machine words, whose `OrdinaryStackEnd` is the address of
    /// `ordinary_end` for machine code (`set_ordinary_end`).
    machine_words: MachineWords,
    /// How far the next shrink goes (`shrink`).
    damping: super::limits::ShrinkDamping,
    /// Whether a push went past the ordinary end since the last shrink --
    /// past what was committed, or past the end a collection's band would
    /// keep (`shrink`): demand, which keeps the next collection from
    /// shrinking the stack. Written in the cold growth path only.
    grew: bool,
    /// Whether every push seats `ordinary_end` at the new top, for a test
    /// that puts a frame's window end exactly at the ordinary end.
    #[cfg(test)]
    seat_ordinary_end_at_top: bool,
    /// Where the seat last wrote `SEAT_SENTINEL` into the words above the
    /// seated end and the word right past it, which nothing may write
    /// before Rust next pushes or pops, and how many times one was found
    /// disturbed. The word right past an end is no frame's yet, but a call
    /// whose slots end there may push its return address into it, of a
    /// callee its prologue then refuses.
    #[cfg(test)]
    seat_sentinel: Option<usize>,
    #[cfg(test)]
    seat_disturbances: u64,
    /// Whether `has_fault_room` answers no, for a test of what an entry into
    /// machine code does then.
    #[cfg(test)]
    pub(super) withholds_fault_room: bool,
}

/// The word a seat writes into the words right above a seated ordinary
/// end, and how many of them: a store machine code makes past the end
/// overwrites one.
#[cfg(test)]
const SEAT_SENTINEL: u64 = 0x5EA7_5EA7_5EA7_5EA7;
#[cfg(test)]
const SEAT_SENTINEL_WORDS: usize = 4;

/// How many words lie between position 0 and the reservation's end, which
/// are committed with the first frame's and stay zero
/// (`r[vm.machine.zero-words-above-outermost-frame]`): where a sampling
/// profiler that takes the words of the stack for return addresses, one after
/// another, ends, rather than read past the reservation. A multiple of the
/// 64 bytes of a cache line, so that position 0 is aligned as the
/// reservation's end is.
const ZERO_WORDS: usize = 8;

/// What `FrameStack::overwrite_past` writes: a word with neither a number's
/// tag nor an object's, and no address of machine code.
#[cfg(all(ns_jit, debug_assertions))]
pub(super) const OVERWRITTEN: u64 = 0x5A5A_5A5A_5A5A_5A5A;

impl FrameStack {
    /// The bytes committed: the words before the committed end and the zero
    /// words above position 0, or none where nothing is.
    pub(super) fn committed_bytes(&self) -> usize {
        match self.committed {
            0 => 0,
            end => Self::bytes_down_to(end),
        }
    }

    /// The bytes from the reservation's end down to the position `end`.
    fn bytes_down_to(end: usize) -> usize {
        (end + ZERO_WORDS) * 8
    }

    /// The position `bytes` bytes below the reservation's end, the inverse of
    /// `bytes_down_to` for as many as the zero words fill.
    fn position_below(bytes: usize) -> usize {
        (bytes / 8).saturating_sub(ZERO_WORDS)
    }

    /// The words above the outermost frame, zero and no position's; none
    /// before the first frame's page is committed.
    pub(super) fn zero_words(&self) -> &[u64] {
        self.reservation.words_past_suffix()
    }

    /// Reserves `reservation_bytes` of address space -- less when the
    /// operating system refuses that much, falling back as the object
    /// space does -- committing none of it.
    pub(super) fn new(
        layout: &super::layout::Layout,
        reservation_bytes: usize,
        machine_words: MachineWords,
    ) -> Result<FrameStack, MemoryError> {
        let mut reservation = layout.reserve(
            super::layout::Region::ActivationStack,
            reservation_bytes,
            |bytes| reserve_falling_back(bytes, Reservation::reserve),
        )?;
        reservation.keep_past_suffix(ZERO_WORDS);
        let limit = reservation.size() / 8 - ZERO_WORDS;
        debug_assert!(
            limit <= MAXIMUM_STACK_WORDS,
            "internal: a stack's reservation keeps every frame offset inside 32 bits"
        );
        let mut stack = FrameStack {
            reservation,
            top: 0,
            committed: 0,
            fault_room: Self::fault_room() / 8,
            limit,
            ordinary_limit: limit - limit / RESERVE_FRACTION,
            ordinary_end: 0,
            machine_words,
            damping: super::limits::ShrinkDamping::default(),
            grew: false,
            #[cfg(test)]
            seat_ordinary_end_at_top: false,
            #[cfg(test)]
            seat_sentinel: None,
            #[cfg(test)]
            seat_disturbances: 0,
            #[cfg(test)]
            withholds_fault_room: false,
        };
        stack.set_ordinary_end(0);
        Ok(stack)
    }

    /// The bytes that stay committed past every frame machine code runs on,
    /// where the stack pointer of an architecture whose calls push lies
    /// (`r[vm.machine.native-stack-room]`): what the operating system may
    /// write below it at any instruction of machine code -- a fault's
    /// record before a handler sees it, a signal's frame, with the red
    /// zone it steps over and what its handler takes -- and one return
    /// address. 64 KiB, or what the processor's own state makes a signal's
    /// frame larger by (`ns_memory::native_stack::signal_frame_bytes`).
    pub(super) fn fault_room() -> usize {
        /// The bytes the System V convention lets a function use below its
        /// stack pointer, which a signal's frame is laid past.
        const RED_ZONE_BYTES: usize = 128;
        /// What a signal's handler may take past its frame.
        const HANDLER_BYTES: usize = 16 << 10;
        (ns_memory::native_stack::signal_frame_bytes() + RED_ZONE_BYTES + HANDLER_BYTES)
            .max(64 << 10)
    }

    /// Whether the fault room is committed past the top, as it is past
    /// every frame that ends before the ordinary end: one a reserved push
    /// laid at the reservation's end may lack it.
    pub(super) fn has_fault_room(&self) -> bool {
        #[cfg(test)]
        if self.withholds_fault_room {
            return false;
        }
        self.top + self.fault_room <= self.committed
    }

    /// The ordinary end what is committed now allows.
    fn committed_ordinary_end(&self) -> usize {
        self.committed
            .saturating_sub(self.fault_room)
            .min(self.ordinary_limit)
    }

    /// Sets `ordinary_end` and the machine word that holds its address: the
    /// one writer of both, so that machine code compares an end the hot path
    /// of Rust also sees.
    fn set_ordinary_end(&mut self, end: usize) {
        self.ordinary_end = end;
        self.machine_words
            .set(MachineWord::OrdinaryStackEnd, self.address_of(end));
    }

    /// Makes every push from now on seat the ordinary end at the new top
    /// (`true`), or leave it at the committed end, for a test. A push past
    /// a seated end takes the growth path as any push past the ordinary
    /// end does, which commits nothing while it lies inside the committed
    /// stack.
    #[cfg(test)]
    pub(super) fn set_seat_ordinary_end_at_top(&mut self, seat: bool) {
        self.seat_ordinary_end_at_top = seat;
    }

    /// The test's seat of the ordinary end at the top after a push, with
    /// the sentinel written into the words right above it, where the
    /// committed stack holds them; a seat without that room is not made.
    #[cfg(test)]
    fn seat_if_asked(&mut self) {
        if !self.seat_ordinary_end_at_top || self.top + 1 + SEAT_SENTINEL_WORDS > self.committed {
            return;
        }
        self.set_ordinary_end(self.top);
        let start = self.top + 1;
        self.lent_mut(start + SEAT_SENTINEL_WORDS)
            .window(start..start + SEAT_SENTINEL_WORDS)
            .fill(SEAT_SENTINEL);
        self.seat_sentinel = Some(start);
    }

    /// Counts the last seat's sentinel disturbed, if it is, and forgets
    /// it: called before Rust writes the stack again -- a push or a pop
    /// -- so that only what machine code stored since the seat is found.
    #[cfg(test)]
    fn check_seat_sentinel(&mut self) {
        if let Some(start) = self.seat_sentinel.take() {
            let end = start + SEAT_SENTINEL_WORDS;
            let words = self.lent(end).window(start..end);
            if words.iter().any(|word| *word != SEAT_SENTINEL) {
                self.seat_disturbances += 1;
            }
        }
    }

    /// How many seats' sentinels were found disturbed, the last one
    /// checked first.
    #[cfg(test)]
    pub(super) fn seat_disturbances(&mut self) -> u64 {
        self.check_seat_sentinel();
        self.seat_disturbances
    }

    /// `ordinary_end`, for a test that holds it to its machine word.
    #[cfg(test)]
    pub(super) fn ordinary_end(&self) -> usize {
        self.ordinary_end
    }

    /// The first word past the innermost frame.
    pub(super) fn top(&self) -> usize {
        self.top
    }

    /// The end of the committed range, in words: no frame's window reaches
    /// past it. Only a debug build's stale-handle check reads it.
    #[cfg(debug_assertions)]
    pub(super) fn committed(&self) -> usize {
        self.committed
    }

    /// The most words the stack can ever hold.
    #[cfg(test)]
    pub(super) fn limit(&self) -> usize {
        self.limit
    }

    /// Pushes a frame of `words` words and answers its word offset, the
    /// words of every frame below it, which a send's arguments are copied
    /// from, and its own words; `ReservationExhausted`, the top untouched,
    /// when the reservation cannot hold it. The frame's words are whatever
    /// the stack last held there -- a popped frame's, or zero where nothing
    /// was yet -- so the caller writes every one its frame reads before it
    /// writes it, and the collector's pre-pass drops the rest before a
    /// trace: a word a popped frame left could name an object since moved
    /// or reclaimed. One comparison against the committed end and the
    /// slices' own, with nothing written twice; committing more is the
    /// cold path's.
    #[inline(always)]
    pub(super) fn push(
        &mut self,
        words: usize,
    ) -> Result<(usize, StackWords<'_>, StackWordsMut<'_>), ReservationExhausted> {
        #[cfg(test)]
        self.check_seat_sentinel();
        let start = self.top;
        let end = start + words;
        if end > self.ordinary_end {
            self.grow(words, self.ordinary_limit)?;
        }
        self.top = end;
        #[cfg(test)]
        self.seat_if_asked();
        let (below, frame) = self.lent_mut(end).split_at(start);
        Ok((start, StackWords(below.0), frame))
    }

    /// Pushes a header and `temporaries` words from `start`, which must not
    /// lie above the top -- a callee's header laid on its sender's argument
    /// slots, over the sender's registers above them, which are dead -- and
    /// answers the two;
    /// `ReservationExhausted`, the top untouched, when the reservation's
    /// ordinary room cannot hold them. The top becomes their end where that
    /// lies above it, and stays where it is otherwise: the sender's
    /// registers past a shorter callee's window stay below the top, traced
    /// once the pre-pass has dropped them (`Heap::trace_stack`), so that
    /// no word comes below the top again that a collection never saw. One
    /// comparison against the committed end, as `push` makes.
    #[inline(always)]
    pub(super) fn push_from(
        &mut self,
        start: usize,
        temporaries: usize,
    ) -> Result<(HeaderMut<'_>, StackWordsMut<'_>), ReservationExhausted> {
        debug_assert!(
            start <= self.top,
            "internal: a frame laid on its sender's slots starts below the top"
        );
        #[cfg(test)]
        self.check_seat_sentinel();
        let end = start + frame_header::COUNT + temporaries;
        if end > self.ordinary_end {
            self.grow_to(end, self.ordinary_limit)?;
        }
        self.top = self.top.max(end);
        #[cfg(test)]
        self.seat_if_asked();
        match self.reservation.suffix_split_mut(start, end) {
            Some((header, temporaries)) => Ok((HeaderMut(header), StackWordsMut(temporaries))),
            None => past_the_committed_end(end),
        }
    }

    /// `Heap::lay_past_the_top`. The word is committed, a part of the fault room
    /// (`committed_ordinary_end`), for a frame no reserved push laid.
    #[cfg(ns_jit)]
    pub(super) fn lay_past_the_top(&mut self, word: u64) -> u64 {
        self.reservation.set_suffix_word(self.top, word);
        self.address_of(self.top)
    }

    /// Writes a word that is no value over every word from position `start`
    /// on, as far as the fault room past it reaches, whatever the top
    /// (`Heap::overwrite_returned_frame`).
    #[cfg(all(ns_jit, debug_assertions))]
    pub(super) fn overwrite_past(&mut self, start: usize) {
        self.overwrite(start, self.fault_room);
    }

    /// `overwrite_past` for the `count` words from position `start` on.
    #[cfg(all(ns_jit, debug_assertions))]
    pub(super) fn overwrite(&mut self, start: usize, count: usize) {
        // What machine code stored is judged first, and the sentinel, no
        // word of a frame, stands again afterwards.
        #[cfg(test)]
        let seated = self.seat_sentinel;
        #[cfg(test)]
        self.check_seat_sentinel();
        let end = (start + count).min(self.committed);
        self.lent_mut(end).window(start..end).fill(OVERWRITTEN);
        #[cfg(test)]
        if let Some(sentinel) = seated {
            self.lent_mut(sentinel + SEAT_SENTINEL_WORDS)
                .window(sentinel..sentinel + SEAT_SENTINEL_WORDS)
                .fill(SEAT_SENTINEL);
            self.seat_sentinel = seated;
        }
    }

    /// Lowers the top to `top`, which must not lie above it: a pop, which
    /// gives back the top its frame was pushed at. The words above the new
    /// top keep whatever they held, and so do the words below it a callee
    /// laid on its sender's slots gives back: nothing reads either before
    /// a write, and the pre-pass drops the second before a trace.
    #[inline(always)]
    pub(super) fn lower_top(&mut self, top: usize) {
        debug_assert!(top <= self.top, "internal: a pop never raises the top here");
        #[cfg(test)]
        self.check_seat_sentinel();
        self.top = top;
    }

    /// A debug build's pop of a callee that lay on its sender's slots from
    /// `dead`, its header's offset: lowers the top to `top`, the top the
    /// callee was pushed at, and writes `filler`, the dead register word,
    /// into every word from `dead` up to it -- the sender's registers above
    /// its slots, and any of a frame below that the sender lay on, all
    /// dead -- so that an instruction's read of one is refused rather than
    /// answering what the callee left. In whole blocks of four words, up
    /// to three past the top where the committed stack allows: a word
    /// above the top is no frame's.
    ///
    /// `top` may lie above the present one: a frame an exit left standing is
    /// written once frames run above its callee, whose own tops were lower
    /// than its window's end, which the callee's pop goes back to
    /// (`Heap::return_to_rebuilt`).
    #[cfg(debug_assertions)]
    pub(super) fn give_back_dead_registers(&mut self, dead: usize, top: usize, filler: u64) {
        debug_assert!(
            dead <= top && dead < self.top && top <= self.committed,
            "internal: a pop gives back dead registers below the top"
        );
        #[cfg(test)]
        self.check_seat_sentinel();
        self.top = top;
        let end = dead + (top - dead).next_multiple_of(4);
        if end <= self.committed {
            let (_, given_back) = self.lent_mut(end).split_at(dead);
            for block in given_back.0.as_chunks_mut::<4>().0 {
                *block = [filler; 4];
            }
        } else {
            self.lent_mut(top).window(dead..top).fill(filler);
        }
    }

    /// `push`, but a frame may end anywhere in the reservation, the reserve
    /// included: the push of an activation the depth limit's reserve is
    /// held for. The fault room is committed past it as far as the
    /// reservation reaches; past that no machine code runs on the frame
    /// (`has_fault_room`). Cold, since only the unwinding of an overflow
    /// makes it.
    #[cold]
    #[inline(never)]
    pub(super) fn push_reserved(
        &mut self,
        words: usize,
    ) -> Result<(usize, StackWords<'_>, StackWordsMut<'_>), ReservationExhausted> {
        let start = self.top;
        let end = start + words;
        if end + self.fault_room > self.committed {
            self.grow(words, self.limit)?;
        }
        self.top = end;
        let (below, frame) = self.lent_mut(end).split_at(start);
        Ok((start, StackWords(below.0), frame))
    }

    /// Whether the top is within the reserve of the end of the ordinary
    /// frames' room: the stack is as full as an error should find it for
    /// its `signal` to take the depth limit's reserve, as a counted depth
    /// within `DEPTH_RESERVE` of the limit is.
    pub(super) fn within_the_reserve_of_the_limit(&self) -> bool {
        self.within_the_reserve_at(self.top)
    }

    /// `within_the_reserve_of_the_limit` for a stack whose innermost frame
    /// ends at position `end`, wherever the top is.
    pub(super) fn within_the_reserve_at(&self, end: usize) -> bool {
        end + (self.limit - self.ordinary_limit) >= self.ordinary_limit
    }

    /// Commits whole pages from the committed end on, downwards, to at least
    /// `top + words`: double what is committed, at least `MINIMUM_GROWTH`
    /// and at most `MAXIMUM_GROWTH` more, within the reservation, or just
    /// what the push needs when the operating system refuses that much.
    /// Refuses, committing nothing, past `ceiling` words. A commit the
    /// operating system refuses outright is running out of memory, as the
    /// object space's is.
    #[cold]
    #[inline(never)]
    fn grow(&mut self, words: usize, ceiling: usize) -> Result<(), ReservationExhausted> {
        match self.top.checked_add(words) {
            Some(end) => self.grow_to(end, ceiling),
            None => Err(ReservationExhausted),
        }
    }

    /// `grow`, for a frame that ends at `needed`, the fault room past it
    /// committed too as far as the reservation reaches.
    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, needed: usize, ceiling: usize) -> Result<(), ReservationExhausted> {
        if needed > ceiling {
            return Err(ReservationExhausted);
        }
        // Demand, which the next collection reads (`shrink`).
        self.grew = true;
        let needed = (needed + self.fault_room).min(self.limit);
        if needed <= self.committed {
            // Past an ordinary end below the committed one -- the end a
            // collection's band would keep: the pages are there, and the
            // push only shows that the stack's peak still reaches them.
            self.set_ordinary_end(self.committed_ordinary_end());
            return Ok(());
        }
        let page = Reservation::page_size();
        let size = self.reservation.size();
        let committed_bytes = self.committed_bytes();
        // The reservation's size is a whole number of pages, so rounding an
        // end inside it up to a page stays inside it.
        let needed_bytes = Self::bytes_down_to(needed).div_ceil(page) * page;
        let growth = committed_bytes.clamp(MINIMUM_GROWTH, MAXIMUM_GROWTH);
        let generous = (committed_bytes + growth)
            .min(Self::bytes_down_to(ceiling + self.fault_room))
            .div_ceil(page)
            .saturating_mul(page)
            .min(size);
        let target = needed_bytes.max(generous);
        // Counted from the reservation's end.
        let below = |bytes: usize| size - bytes..size - committed_bytes;
        let end = if self.reservation.commit(below(target)).is_ok() {
            target
        } else if self.reservation.commit(below(needed_bytes)).is_ok() {
            needed_bytes
        } else {
            out_of_memory(needed_bytes - committed_bytes)
        };
        self.committed = self.committed.max(Self::position_below(end));
        self.set_ordinary_end(self.committed_ordinary_end());
        Ok(())
    }

    /// Gives back the committed pages above the top and `shrink`'s
    /// headroom, in which the fault room lies, by the band and the damping
    /// (`limits::Shrink::decide`), unless a push went past the ordinary end
    /// since the last call, and answers how many bytes that was. Run after
    /// a full collection, between entries, so that no frame machine code
    /// pushed lies above the top. The ordinary end -- and the machine word
    /// machine code compares a push with -- is lowered first: to the band's
    /// end while the stack is in its band, whatever the damping gives back,
    /// so that a push past it before the next collection is seen as the peak
    /// it is (`grow_to`), and otherwise to what is committed, less the fault
    /// room.
    pub(super) fn shrink(&mut self, shrink: super::limits::Shrink, damped: bool) -> usize {
        let committed_bytes = self.committed_bytes();
        // The headroom holds the fault room and a page before it at the
        // least, or the next frames would each be refused as past the
        // ordinary end: the stress modes' pair is smaller.
        let least_headroom = self.fault_room * 8 + Reservation::page_size();
        let shrink = super::limits::Shrink {
            headroom: shrink.headroom.max(least_headroom),
            ..shrink
        };
        let decision = shrink.decide(
            &mut self.damping,
            damped,
            std::mem::take(&mut self.grew),
            // The zero words are no use of the stack: the headroom holds them,
            // whose page before the fault room has room for them.
            self.top * 8,
            committed_bytes,
        );
        if let Some(end) = decision.kept_end {
            self.committed = Self::position_below(end);
        }
        let committed_end = self.committed_ordinary_end();
        let ordinary_end = decision.band_end.map_or(committed_end, |end| {
            Self::position_below(end).min(committed_end)
        });
        // Frames of machine code may stand through the collection, whose pushes
        // are held to the end set here from now on, no more to a test's seat.
        #[cfg(test)]
        self.check_seat_sentinel();
        self.set_ordinary_end(ordinary_end);
        let Some(end) = decision.kept_end else {
            return 0;
        };
        let size = self.reservation.size();
        match self
            .reservation
            .decommit(size - committed_bytes..size - end)
        {
            Ok(()) => committed_bytes - end,
            // The pages the system refused to take are still counted
            // inaccessible, and the next growth commits them again.
            Err(_) => 0,
        }
    }

    /// Makes room for a frame machine code pushes, ending at position
    /// `end`, past the ordinary end (the growth leaf,
    /// `jit::leaves::grow_stack`): `grow_to` within the ordinary room, as
    /// the interpreter's push takes it -- the pages committed, or an
    /// ordinary end below the committed one raised -- and false where the
    /// ordinary room, or the reservation with the fault room past it,
    /// cannot hold it. The top stays:
    /// machine code's frames lie above it until an exit materializes them.
    #[cfg(ns_jit)]
    pub(super) fn grow_for_machine_push(&mut self, end: usize) -> bool {
        // A test's seat holds machine code to the seated end until the
        // stack grows, here as at Rust's own push.
        #[cfg(test)]
        self.check_seat_sentinel();
        self.grow_to(end, self.ordinary_limit).is_ok() && end <= self.ordinary_end
    }

    /// The first `count` positions' words: one comparison, of the count
    /// against the committed end.
    #[inline(always)]
    fn lent(&self, count: usize) -> StackWords<'_> {
        match self.reservation.suffix(count) {
            Some(words) => StackWords(words),
            None => past_the_committed_end(count),
        }
    }

    /// As `lent`, mutably.
    #[inline(always)]
    fn lent_mut(&mut self, count: usize) -> StackWordsMut<'_> {
        match self.reservation.suffix_mut(count) {
            Some(words) => StackWordsMut(words),
            None => past_the_committed_end(count),
        }
    }

    /// The words of every frame, `[0, top)`, the top never past the
    /// committed end.
    #[inline(always)]
    pub(super) fn words(&self) -> StackWords<'_> {
        self.lent(self.top)
    }

    /// The words below `end`, which may lie past the top: those of a frame
    /// machine code still runs (`Heap::divorce_compiled`).
    pub(super) fn words_below(&self, end: usize) -> StackWords<'_> {
        debug_assert!(
            end <= self.committed,
            "internal: a frame lies inside the committed stack"
        );
        self.lent(end)
    }

    /// As `words`, mutably.
    #[inline(always)]
    pub(super) fn words_mut(&mut self) -> StackWordsMut<'_> {
        self.lent_mut(self.top)
    }

    /// The address of the word at `position`, exposed: what machine code
    /// holds a frame's register 0 at, and, for the first position past a
    /// frame or past the ordinary end, what it compares the two by. The one
    /// mapping from a position to an address in Rust, whose counterpart in
    /// machine code is `jit::macro_assembler::register_displacement`.
    /// From the reservation's own pointer, never a slice of it, so that
    /// the slices leaves borrow meanwhile leave it valid
    /// (`Reservation::base_address`).
    #[inline(always)]
    pub(super) fn address_of(&self, position: usize) -> u64 {
        // A position past the reservation's low end, which only a comparison
        // with the ordinary end asks for, may lie below it.
        self.reservation
            .high_end_address()
            .saturating_sub((position + 1) * 8) as u64
    }

    /// The position whose word lies at `address`, `None` for an address that
    /// is no word's at or below the stack's highest. It may lie past the
    /// committed end, and past the reservation's: the caller compares.
    #[cfg(ns_jit)]
    #[inline(always)]
    pub(super) fn position_at(&self, address: u64) -> Option<usize> {
        let bytes = self.address_of(0).checked_sub(address)?;
        let position = usize::try_from(bytes / 8).ok()?;
        (bytes % 8 == 0).then_some(position)
    }

    /// Word `index` of a live frame. The register access of the run loop,
    /// so it makes one bounds check, against the committed end (the
    /// reservation's accessible suffix); that
    /// `index` lies below the top -- inside a live frame's window -- is the
    /// caller's, which a debug build checks here and the heap's
    /// `register_slot` against the frame's own window. A release build
    /// that broke it would read a stale word of this stack, never another
    /// object's memory.
    #[inline(always)]
    pub(super) fn word(&self, index: usize) -> u64 {
        debug_assert!(
            index < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.suffix_word(index)
    }

    /// Header word `field` of the live frame at `offset`, as `word` reads a
    /// word: the field stays a displacement (`Reservation::suffix_word_past`).
    #[inline(always)]
    pub(super) fn header_word(&self, offset: usize, field: usize) -> u64 {
        debug_assert!(
            offset + field < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.suffix_word_past(offset, field)
    }

    /// Writes the header word `header_word` reads.
    #[inline(always)]
    pub(super) fn set_header_word(&mut self, offset: usize, field: usize, bits: u64) {
        debug_assert!(
            offset + field < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.set_suffix_word_past(offset, field, bits);
    }

    /// `word` of the word at `place`, the complement of its position
    /// (`Reservation::suffix_word_at`): the register access of the run loop,
    /// whose register base holds the complement of its position so that a
    /// register's place is one subtraction.
    #[inline(always)]
    pub(super) fn word_at_place(&self, place: usize) -> u64 {
        debug_assert!(
            !place < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.suffix_word_at(place)
    }

    /// Writes the word `word_at_place` reads.
    #[inline(always)]
    pub(super) fn set_word_at_place(&mut self, place: usize, bits: u64) {
        debug_assert!(
            !place < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.set_suffix_word_at(place, bits);
    }

    /// The header of the live frame at `offset`: one bounds check, against
    /// the reservation's accessible words -- its committed read-write
    /// suffix, which is `committed` -- for all of its words, as `word`
    /// makes one for a single word. That the frame is live is the
    /// caller's, which a debug build checks here.
    #[inline(always)]
    pub(super) fn header(&self, offset: usize) -> FrameHeader<'_> {
        debug_assert!(
            offset + frame_header::COUNT <= self.top,
            "internal: a frame's header lies below the top"
        );
        match self.reservation.suffix_array(offset) {
            Some(header) => FrameHeader(header),
            None => unreachable!("internal: a live frame's header lies inside the committed stack"),
        }
    }

    /// How many words of the stack are committed.
    pub(super) fn committed_words(&self) -> usize {
        self.committed
    }

    /// Word `index` of the committed stack, whatever the top: a word of a
    /// frame machine code pushed, which the stack's top does not cover
    /// until an exit materializes the frame (`jit::materialize`).
    pub(super) fn committed_word(&self, index: usize) -> u64 {
        self.reservation.suffix_word(index)
    }

    /// Writes word `index` of the committed stack, whatever the top, as
    /// `committed_word` reads it.
    pub(super) fn set_committed_word(&mut self, index: usize, bits: u64) {
        self.reservation.set_suffix_word(index, bits);
    }

    /// Sets the top to `top`, above or below it, inside the committed
    /// stack: an exit's materialization of the frames machine code pushed
    /// past it (`jit::materialize`).
    #[cfg(ns_jit)]
    pub(super) fn set_top(&mut self, top: usize) {
        debug_assert!(
            top <= self.committed,
            "internal: the top lies inside the committed stack"
        );
        self.top = top;
    }

    /// Writes word `index` of a live frame, as `word` reads it.
    #[inline(always)]
    pub(super) fn set_word(&mut self, index: usize, bits: u64) {
        debug_assert!(
            index < self.top,
            "internal: a stack word lies below the top"
        );
        self.reservation.set_suffix_word(index, bits);
    }
}

/// The refusal of `FrameStack::lent`, out of line.
#[cold]
#[inline(never)]
fn past_the_committed_end(count: usize) -> ! {
    panic!("internal: {count} words of the stack pass its committed end")
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's values are small literals and lengths it built"
    )]

    use super::*;

    const ALL_KIND_TAGS: [u8; 8] = [
        kind_tag::METHOD,
        kind_tag::CLOSURE,
        kind_tag::TOP_LEVEL,
        kind_tag::INITIALIZER_FULL,
        kind_tag::INITIALIZER_OWN_PART,
        kind_tag::INITIALIZER_STANDALONE,
        kind_tag::SUPERCLASS_CLAUSE,
        kind_tag::FACTORY,
    ];

    fn assert_all_nil(words: StackWords<'_>) {
        assert!(words.iter().all(|&word| word == Word::NIL.bits()));
    }

    /// The generations a debug build's flags word must carry: the least
    /// and the most the 30-bit counter reaches.
    #[cfg(debug_assertions)]
    const GENERATIONS: [u32; 2] = [0, 0x3FFF_FFFF];
    #[cfg(not(debug_assertions))]
    const GENERATIONS: [u32; 1] = [0];

    #[test]
    fn flags_round_trip_through_a_small_integer_word() {
        for kind_tag in ALL_KIND_TAGS {
            for argument_count in [0, 1, u16::MAX] {
                for counted in [false, true] {
                    for (retains_registers, compiled) in
                        [(false, false), (true, false), (false, true), (true, true)]
                    {
                        for (generation, trapped) in GENERATIONS
                            .into_iter()
                            .flat_map(|generation| [(generation, false), (generation, true)])
                        {
                            let flags = FrameFlags {
                                compiled,
                                trapped,
                                ..FrameFlags::new(
                                    kind_tag,
                                    argument_count,
                                    counted,
                                    retains_registers,
                                )
                            };
                            #[cfg(debug_assertions)]
                            let flags = flags.with_generation(generation);
                            let _ = generation;
                            let word = flags.word();
                            assert!(word.is_non_negative_small_integer());
                            assert_eq!(FrameFlags::of_word(word), flags);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_flags_word_packs_its_fields_where_the_layout_says() {
        let payload = |flags: FrameFlags| number_of(flags.word());
        assert_eq!(
            payload(FrameFlags::new(kind_tag::FACTORY, 0, false, false)),
            7
        );
        assert_eq!(
            payload(FrameFlags::new(kind_tag::METHOD, u16::MAX, false, false)),
            0xFFFF << 8
        );
        assert_eq!(
            payload(FrameFlags::new(kind_tag::METHOD, 0, true, false)),
            1 << 24
        );
        assert_eq!(
            payload(FrameFlags::new(kind_tag::METHOD, 0, false, true)),
            1 << 25
        );
        assert_eq!(
            payload(FrameFlags {
                compiled: true,
                ..FrameFlags::new(kind_tag::METHOD, 0, false, false)
            }),
            1 << 26
        );
        assert_eq!(
            payload(FrameFlags {
                trapped: true,
                ..FrameFlags::new(kind_tag::METHOD, 0, false, false)
            }),
            1 << 27
        );
        #[cfg(debug_assertions)]
        assert_eq!(
            payload(
                FrameFlags::new(kind_tag::METHOD, 0, false, false).with_generation(0x3FFF_FFFF)
            ),
            0x3FFF_FFFF << 28
        );
    }

    #[test]
    fn a_caller_word_holds_the_caller_and_the_top_the_frame_was_pushed_at() {
        // The largest of each: the last offset the reservation allows, and
        // a caller window of every register number a body can have above
        // a frame that starts at the caller's first argument.
        let caller = (MAXIMUM_STACK_WORDS - 1) as u32;
        let start = 1000;
        let top = start + usize::from(u16::MAX) + 1;
        let word = caller_link_word(caller, start, top);
        assert!(word.is_small_integer());
        assert_eq!(caller_offset_of(word), caller);
        assert_eq!(caller_top_of(word, start), top);
        // A frame pushed at the top: nothing above its start.
        let word = caller_link_word(7, start, start);
        assert_eq!(caller_offset_of(word), 7);
        assert_eq!(caller_top_of(word, start), start);
        // A frame past the largest raw area, at the bottom of the stack and
        // at its last offset.
        let raw_area = usize::from(u16::MAX) + 1;
        for top in [0, MAXIMUM_STACK_WORDS - raw_area] {
            let word = caller_link_word(caller, top + raw_area, top);
            assert!(word.is_small_integer());
            assert_eq!(caller_offset_of(word), caller);
            assert_eq!(caller_top_of(word, top + raw_area), top);
        }
        // Above a stretch that covers the whole stack.
        let start = MAXIMUM_STACK_WORDS - 1;
        let word = far_caller_link_word(caller, start, 0);
        assert!(word.is_small_integer());
        assert_eq!(caller_offset_of(word), caller);
        assert!((1..start).contains(&caller_top_of(word, start)));
    }

    // spec: vm.activation.header-one-size
    #[test]
    fn the_header_is_fourteen_words_in_every_build() {
        assert_eq!(frame_header::COUNT, 14);
    }

    #[test]
    fn the_header_words_are_each_offset_below_count_once() {
        let mut offsets = vec![
            frame_header::RETURN_ADDRESS,
            frame_header::RECEIVER,
            frame_header::CURRENT_CLASS,
            frame_header::OPERAND,
            frame_header::REIFIED,
            frame_header::FLAGS,
            frame_header::CODE,
            frame_header::PROGRAM_COUNTER,
            frame_header::FEEDBACK_BASE,
            frame_header::CALLER,
            frame_header::CONTINUATION,
            frame_header::GUARD,
            frame_header::ENTERED_LEVEL,
            frame_header::REGISTER_COUNT,
        ];
        offsets.sort_unstable();
        assert_eq!(offsets, (0..frame_header::COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn the_stack_reservation_is_reserved_and_commits_nothing_until_a_push() {
        let stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            STACK_RESERVATION,
            MachineWords::new(),
        )
        .expect("reserve");
        assert!(stack.limit() > 0);
        assert_eq!(stack.top(), 0);
        assert_eq!(stack.words().len(), 0);
    }

    #[test]
    fn a_push_past_the_committed_end_commits_the_words_it_answers() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            1 << 20,
            MachineWords::new(),
        )
        .expect("reserve");
        let frame_words = usize::from(u16::MAX) + frame_header::COUNT;
        assert!(frame_words * 8 > Reservation::page_size());
        let before = stack.top();
        let (offset, _, _) = stack.push(frame_words).expect("push");
        assert_eq!(offset, before);
        assert_eq!(stack.top(), before + frame_words);
        let frame = offset..stack.top();
        stack
            .words_mut()
            .window(frame.clone())
            .fill(Word::NIL.bits());
        assert_all_nil(stack.words().window(frame));
    }

    // spec: vm.activation.refused-push-changes-nothing
    #[test]
    fn a_push_the_reservation_cannot_hold_is_refused_and_leaves_the_top() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            64 << 10,
            MachineWords::new(),
        )
        .expect("reserve");
        let frame_words = frame_header::COUNT + 100;
        let mut pushed = 0;
        loop {
            let before = stack.top();
            match stack.push(frame_words) {
                Ok((offset, _, frame)) => {
                    assert_eq!(offset, before);
                    assert_eq!(frame.len(), frame_words);
                    pushed += 1;
                }
                Err(ReservationExhausted) => {
                    assert_eq!(stack.top(), before);
                    assert!(before + frame_words > stack.ordinary_limit);
                    break;
                }
            }
        }
        assert!(pushed > 0);
        assert_eq!(stack.words().len(), stack.top());
    }

    /// A shrink leaves the fault room past the top and a page before it, even
    /// with the stress modes' pair, whose headroom of one page is far less:
    /// the next frame within that page is pushed without growing, and
    /// machine code runs on it.
    // spec: vm.machine.native-stack-room
    #[test]
    fn a_shrink_leaves_the_fault_room_and_a_page() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            4 << 20,
            MachineWords::new(),
        )
        .expect("reserve");
        while stack.top() * 8 < 1 << 20 {
            stack.push(frame_header::COUNT).expect("room");
        }
        stack.lower_top(frame_header::COUNT);
        let page = Reservation::page_size();
        let one_page = crate::Shrink {
            threshold: page,
            headroom: page,
        };
        // The first call takes the growth, the second finds none.
        stack.shrink(one_page, false);
        assert!(stack.shrink(one_page, false) > 0, "in the band");
        assert!(stack.has_fault_room());
        assert!(stack.ordinary_end >= stack.top() + page / 8);
        let committed = stack.committed;
        stack.push(page / 8).expect("room");
        assert!(stack.has_fault_room());
        assert_eq!(stack.committed, committed, "within the page");
    }

    /// The words above position 0 are committed with the first frame's page
    /// and read as zero whatever the frames held and however far the stack
    /// grew, shrank and grew again, and position 0 lies right below them.
    // spec: vm.machine.zero-words-above-outermost-frame
    #[test]
    fn the_words_above_the_outermost_frame_stay_zero() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            4 << 20,
            MachineWords::new(),
        )
        .expect("reserve");
        let end = (stack.reservation.base_address() + stack.reservation.size()) as u64;
        assert_eq!(stack.address_of(0), end - 8 * (8 + 1));
        assert_eq!(stack.address_of(0) % 64, 56, "position 0 ends a cache line");
        assert!(stack.zero_words().is_empty(), "nothing is committed");
        let page = Reservation::page_size();
        let one_page = crate::Shrink {
            threshold: page,
            headroom: page,
        };
        let mut most = 0;
        for round in 0..3 {
            while stack.top() * 8 < 2 << 20 {
                let (_, _, mut frame) = stack.push(frame_header::COUNT + 100).expect("room");
                frame.fill(!0);
            }
            assert_eq!(stack.zero_words(), [0; 8], "grown, round {round}");
            assert_eq!(stack.committed_bytes() % page, 0);
            most = stack.committed_bytes().max(most);
            stack.lower_top(0);
            stack.shrink(one_page, false);
            assert!(stack.shrink(one_page, false) > 0, "in the band");
            assert!(stack.committed_bytes() < most, "round {round}");
            assert_eq!(stack.committed_bytes() % page, 0);
            assert_eq!(stack.zero_words(), [0; 8], "shrunk, round {round}");
        }
        // The reservation full, no word of it is left out but these.
        while stack.push_reserved(frame_header::COUNT).is_ok() {}
        assert_eq!(stack.committed_bytes(), stack.reservation.size());
        assert_eq!(stack.zero_words(), [0; 8]);
    }

    /// Past every frame an ordinary push makes, the last one that fits
    /// included, the fault room stays committed; past a reserved push's it
    /// does as far as the reservation reaches, and the stack says where it
    /// does not.
    // spec: vm.machine.native-stack-room
    #[test]
    fn the_fault_room_stays_committed_past_every_ordinary_frame() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            4 << 20,
            MachineWords::new(),
        )
        .expect("reserve");
        let frame_words = frame_header::COUNT + 100;
        while stack.push(frame_words).is_ok() {
            assert!(stack.has_fault_room(), "at {}", stack.top());
        }
        let mut lacking = 0;
        while stack.push_reserved(frame_words).is_ok() {
            let room = stack.limit() - stack.top();
            assert_eq!(stack.has_fault_room(), room >= FrameStack::fault_room() / 8);
            lacking += usize::from(!stack.has_fault_room());
        }
        assert!(lacking > 0, "the last ones reach the reservation's end");
    }

    #[test]
    fn a_reserved_push_may_use_the_room_an_ordinary_push_leaves() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            64 << 10,
            MachineWords::new(),
        )
        .expect("reserve");
        let frame_words = frame_header::COUNT + 100;
        while stack.push(frame_words).is_ok() {}
        let ordinary_top = stack.top();
        assert!(
            stack.limit() - ordinary_top >= frame_words,
            "a reserve is left"
        );
        let mut reserved = 0;
        loop {
            let before = stack.top();
            match stack.push_reserved(frame_words) {
                Ok((offset, _, _)) => {
                    assert_eq!(offset, before);
                    reserved += 1;
                }
                Err(ReservationExhausted) => {
                    assert_eq!(stack.top(), before);
                    assert!(before + frame_words > stack.limit());
                    break;
                }
            }
        }
        assert!(reserved > 0);
        // Back below the ordinary room, an ordinary push is refused only at
        // the ordinary limit again, though the reserve has been committed.
        stack.lower_top(ordinary_top);
        assert!(stack.push(frame_words).is_err());
        stack.lower_top(ordinary_top - frame_words);
        assert!(stack.push(frame_words).is_ok());
    }

    #[test]
    fn lowering_the_top_then_pushing_reuses_the_offset() {
        let mut stack = FrameStack::new(
            &crate::heap::layout::Layout::apart(),
            1 << 20,
            MachineWords::new(),
        )
        .expect("reserve");
        let frame_words = frame_header::COUNT + 4;
        stack.push(frame_words).expect("push");
        let (offset, _, _) = stack.push(frame_words).expect("push");
        let frame = offset..stack.top();
        stack.words_mut().window(frame).fill(number_word(7).bits());
        stack.lower_top(offset);
        assert_eq!(stack.top(), offset);
        assert_eq!(stack.words().len(), offset);
        let (again, _, _) = stack.push(frame_words).expect("push");
        assert_eq!(again, offset);
        assert_eq!(stack.words().len(), offset + frame_words);
    }
}
