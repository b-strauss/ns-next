//! The registers of a frame that only blocks may still read
//! (`docs/design/memory.md`, "What the collector traces";
//! `r[vm.heap.shared-registers-traced-through-closures]`).
//!
//! A block that names registers of the frame it was made in by reference
//! keeps them, not the frame: a register the frame needs no more lives as
//! long as a block that names it is reachable. So a marking leaves such
//! registers where they are and hands them here (`FramesLeft`), each closure
//! it marks that reads by reference traces the ones it names
//! (`Heap::keep_what_blocks_name`), and what no closure traced and nothing
//! else reached holds the word of a dropped register once the marking is over
//! (`Heap::drop_what_no_block_named`).
//!
//! Only a marking decides. A scavenge cannot see that an old closure is dead,
//! so it traces every such register, as every other trace does, which has
//! nothing to decide.
//!
//! A closure traces one frame, the one that made it. That frame's object names
//! the closure it ran, whose body names what the blocks inside it name
//! (`leftovers::NamesOfBlocks`), so the chain outward does the rest.

use std::collections::HashSet;
use std::num::NonZeroU64;
use std::ops::Range;
use std::rc::Rc;

use crate::bytecode::EvaluationPart;
use crate::bytecode::leftovers::NamesOfBlocks;
use crate::hash::IdentityMap;

use super::{
    FrameReference, Heap, Married, ObjectReference, RegisterPlace, Value, Word, frame_field,
    frame_header, mark,
};

/// What one marking knows of the registers only blocks may still read.
pub(super) struct FramesLeft {
    /// Whether the marking leaves such registers to the blocks at all: not
    /// while every variable is kept, for a debugger
    /// (`ActivationStack::drops_no_variable`).
    pub(super) leaves: bool,
    /// Whether one of the closures runs a block that an evaluated expression
    /// made.
    pub(super) found_evaluated_block: bool,
    /// The closures that read by reference, marked and not yet acted on.
    pub(super) closures: Vec<NonZeroU64>,
    /// Every marked frame object that kept registers past its return, which
    /// only blocks may read.
    pub(super) returned: Vec<NonZeroU64>,
    left: RegistersLeft,
}

/// The registers of frames that are left to the blocks, and what the blocks
/// have named of them: one marking's, or one image's (`image::encode`), which
/// keeps what a marking would.
#[derive(Default)]
pub(crate) struct RegistersLeft {
    /// By the frame object, the registers left that no closure has named: a
    /// bit for each, so that a closure costs the words its names span and
    /// each register is met once.
    unnamed: IdentityMap<u64, Box<[u64]>>,
    /// The frames each block's closures were acted on for, so that many
    /// closures of one block over one frame cost what one does.
    acted: HashSet<(u64, usize)>,
    /// What the blocks name of each body's frames that was asked for, by the
    /// body's address, so that a body that keeps no such answer
    /// (`KeptSets::names_of`) is read once and not once for each of its blocks.
    names: IdentityMap<u64, Rc<NamesOfBlocks>>,
}

const REGISTERS_A_WORD: usize = u64::BITS as usize;

/// The words of a bitset `range` meets, with the bits of each that it holds.
fn words_of(range: &Range<u16>) -> impl Iterator<Item = (usize, u64)> + use<> {
    let (start, end) = (usize::from(range.start), usize::from(range.end));
    (start / REGISTERS_A_WORD..end.div_ceil(REGISTERS_A_WORD))
        .filter(move |_| start < end)
        .map(move |index| {
            let first = index * REGISTERS_A_WORD;
            let from = start.max(first) - first;
            let count = end.min(first + REGISTERS_A_WORD) - first - from;
            (index, (u64::MAX >> (REGISTERS_A_WORD - count)) << from)
        })
}

/// The registers `bits` holds, those of the word `index` of a bitset.
fn registers_in(index: usize, mut bits: u64) -> impl Iterator<Item = u16> {
    std::iter::from_fn(move || {
        let bit = (bits != 0).then(|| bits.trailing_zeros() as usize)?;
        bits &= bits - 1;
        let register = u16::try_from(index * REGISTERS_A_WORD + bit);
        Some(register.expect("internal: a register's number is a u16"))
    })
}

impl FramesLeft {
    pub(super) fn new(leaves: bool) -> FramesLeft {
        FramesLeft {
            leaves,
            found_evaluated_block: false,
            closures: Vec::new(),
            returned: Vec::new(),
            left: RegistersLeft::default(),
        }
    }

    /// `RegistersLeft::leave`.
    pub(super) fn leave(&mut self, frame: NonZeroU64, registers: &[Range<u16>]) {
        self.left.leave(frame, registers);
    }
}

impl RegistersLeft {
    /// Leaves `registers` of the frame object at `frame` to the closures.
    fn leave(&mut self, frame: NonZeroU64, registers: &[Range<u16>]) {
        let Some(last) = registers.last() else {
            return;
        };
        let words = usize::from(last.end).div_ceil(REGISTERS_A_WORD);
        let mut left = vec![0; words].into_boxed_slice();
        for (index, bits) in registers.iter().flat_map(words_of) {
            left[index] |= bits;
        }
        self.unnamed.insert(frame.get(), left);
    }

    /// The registers of `named` that are left of the frame object at `frame`,
    /// none of which is from then on.
    fn take(&mut self, frame: NonZeroU64, named: &[Range<u16>]) -> Vec<u16> {
        let mut taken = Vec::new();
        let Some(left) = self.unnamed.get_mut(&frame.get()) else {
            return taken;
        };
        for (index, bits) in named.iter().flat_map(words_of) {
            #[cfg(test)]
            work::count();
            let Some(word) = left.get_mut(index) else {
                break;
            };
            taken.extend(registers_in(index, *word & bits));
            *word &= !bits;
        }
        taken
    }
}

impl<'gc> Heap<'gc> {
    /// Acts once on each closure the marking found that reads by reference:
    /// marks what the registers it names hold, of those left to the blocks.
    /// Nothing is waited for, so what it answers does not depend on the order
    /// the closures come in.
    pub(super) fn keep_what_blocks_name(&self, marker: &mut mark::Marker) {
        while let Some(closure) = marker.frames_left.closures.pop() {
            let closure = self.object_handle(closure);
            if !marker.frames_left.leaves {
                let part = self
                    .closure_code(closure)
                    .map(|code| code.evaluation_part());
                marker.frames_left.found_evaluated_block |= part == Some(EvaluationPart::Block);
                continue;
            }
            debug_assert!(
                self.closure_code(closure)
                    .is_some_and(|code| code.evaluation_part() != EvaluationPart::Block),
                "internal: every variable is kept while an evaluated expression's block may read one"
            );
            let mut left = std::mem::take(&mut marker.frames_left.left);
            self.take_what_a_block_names(closure, &mut left, |frame, register| {
                #[cfg(test)]
                work::count();
                let place = self.register_place(frame, register);
                if let Some(target) = self.word_left(place.as_ref()).object_offset()
                    && !self.is_marked(target)
                {
                    marker.push(target);
                }
            });
            marker.frames_left.left = left;
        }
    }

    /// Hands `visit` each register `closure` names by reference that `left`
    /// has, which has it no more then. A frame that returned has every
    /// register left the first time a closure is met that names one.
    pub(crate) fn take_what_a_block_names(
        &self,
        closure: ObjectReference<'gc>,
        left: &mut RegistersLeft,
        mut visit: impl FnMut(FrameReference<'gc>, u16),
    ) {
        let (Some(block), Some(made_in)) = (
            self.closure_code(closure),
            self.closure_captured_frame(closure),
        ) else {
            unreachable!("internal: a closure runs a body and names a frame");
        };
        let address = Rc::as_ptr(&block).addr();
        if left.acted.insert((made_in.offset.get(), address))
            && let Some(maker) = self.frame_code(made_in)
        {
            let names = Rc::clone(
                (left.names.entry(Rc::as_ptr(&maker).addr() as u64))
                    .or_insert_with(|| self.tables.kept_sets.names_of(&maker)),
            );
            self.take_named(made_in, names.named_by(&block), left, &mut visit);
        }
    }

    fn take_named(
        &self,
        frame: FrameReference<'gc>,
        named: &[Range<u16>],
        left: &mut RegistersLeft,
        visit: &mut impl FnMut(FrameReference<'gc>, u16),
    ) {
        if named.is_empty() {
            return;
        }
        if !left.unnamed.contains_key(&frame.offset.get())
            && matches!(self.married(frame), Married::InObject | Married::Kept(_))
        {
            left.leave(frame.offset, &self.registers_kept_past_the_return(frame));
        }
        for register in left.take(frame.offset, named) {
            visit(frame, register);
        }
    }

    /// Marks what the activations hold that have their registers in an
    /// `Array` though they have not returned, but for those only blocks may
    /// still read, which it leaves to them: the `Array`'s own words are never
    /// traced from it by a marking that does (`pointer_ranges_but_registers`).
    pub(super) fn trace_registers_off_the_stack(&self, marker: &mut mark::Marker) {
        if !marker.frames_left.leaves {
            return;
        }
        for row in self.suspensions.in_use() {
            let (frame, shared) = row.left_to_blocks();
            let mut left = shared.iter().peekable();
            for (field, bits) in self.fields(row.registers()).iter().enumerate() {
                let register = usize::from(self.frame_register_of_field(frame, field));
                while left
                    .next_if(|range| usize::from(range.end) <= register)
                    .is_some()
                {}
                let is_left = left
                    .peek()
                    .is_some_and(|range| usize::from(range.start) <= register);
                if !is_left
                    && let Some(target) = Word::from_bits(*bits).object_offset()
                    && !self.is_marked(target)
                {
                    marker.push(target);
                }
            }
            marker.frames_left.leave(frame.offset, shared);
        }
    }

    /// Every register of `frame`, whose activation returned, that its object
    /// or the `Array` it names has a field for.
    fn registers_kept_past_the_return(&self, frame: FrameReference<'gc>) -> [Range<u16>; 2] {
        let count = |number: usize| {
            u16::try_from(number).expect("internal: a body's registers are numbered in 16 bits")
        };
        let arguments = self.frame_argument_count(frame);
        let fields = self.stored_registers(frame).len();
        let first_above = arguments + frame_header::COUNT;
        [
            0..count(arguments.min(fields)),
            count(first_above)..count(first_above + fields.saturating_sub(arguments)),
        ]
    }

    /// The number of the register whose value `frame_record` lists at
    /// `field`, its arguments first: `frame_field_of_register`'s inverse.
    pub(crate) fn frame_register_of_field(&self, frame: FrameReference<'gc>, field: usize) -> u16 {
        let register = if field < self.frame_argument_count(frame) {
            field
        } else {
            field + frame_header::COUNT
        };
        u16::try_from(register).expect("internal: a body's registers are numbered in 16 bits")
    }

    /// What `register` of `frame`, whose activation returned, holds, nil for
    /// one the frame dropped.
    pub(crate) fn returned_register(
        &self,
        frame: FrameReference<'gc>,
        register: u16,
    ) -> Value<'gc> {
        let word = self.word_at(self.register_place(frame, register).as_ref());
        self.load(if word.is_dead_register() {
            Word::NIL
        } else {
            word
        })
    }

    /// The word at `place`, which on the stack may lie past the top, in a
    /// frame of machine code that stands.
    fn word_left(&self, place: Option<&RegisterPlace>) -> Word {
        match place {
            Some(RegisterPlace::Stack(slot)) => {
                Word::from_bits(self.stack.frames.committed_word(*slot))
            }
            place => self.word_at(place),
        }
    }

    /// Ends what `keep_what_blocks_name` decided, the marking over: every
    /// register left to the blocks that names an unmarked object holds the
    /// word of a dropped one from here on, which nothing reads again. The
    /// collector's own rewrite, which names no young object and so needs no
    /// barrier.
    pub(super) fn drop_what_no_block_named(&mut self, marker: &mut mark::Marker) {
        let left = std::mem::take(&mut marker.frames_left.left);
        for (frame, left) in left.unnamed {
            let frame = NonZeroU64::new(frame).expect("internal: no object lies at 0");
            let frame = self.frame_handle(frame);
            for register in
                (left.iter().enumerate()).flat_map(|(index, bits)| registers_in(index, *bits))
            {
                #[cfg(test)]
                work::count();
                let Some(place) = self.register_place(frame, register) else {
                    continue;
                };
                if !self.names_an_unmarked_object(self.word_left(Some(&place))) {
                    continue;
                }
                match place {
                    RegisterPlace::Stack(slot) => {
                        (self.stack.frames).set_committed_word(slot, Word::DEAD_REGISTER.bits());
                    }
                    RegisterPlace::Field { holder, field } => {
                        let holder = self.object_handle(holder);
                        self.fields_mut(holder)[field] = Word::DEAD_REGISTER.bits();
                    }
                }
            }
        }
        // Those no closure was acted on for are in no map.
        for frame in std::mem::take(&mut marker.frames_left.returned) {
            let frame = self.frame_handle(frame);
            let (holder, first) = match self.register_array_of(frame) {
                Some(registers) => (registers, 0),
                None => (frame.offset, frame_field::COUNT),
            };
            let holder = self.object_handle(holder);
            for field in first..self.fields(holder).len() {
                #[cfg(test)]
                work::count();
                if self.names_an_unmarked_object(Word::from_bits(self.fields(holder)[field])) {
                    self.fields_mut(holder)[field] = Word::DEAD_REGISTER.bits();
                }
            }
        }
    }

    fn names_an_unmarked_object(&self, word: Word) -> bool {
        word.object_offset()
            .is_some_and(|target| !self.is_marked(target))
    }
}

/// How many words of names, registers and fields this thread went over, for
/// the tests of what a marking costs.
#[cfg(test)]
pub(super) mod work {
    use std::cell::Cell;

    thread_local! {
        static STEPS: Cell<u64> = const { Cell::new(0) };
    }

    pub(in crate::heap) fn count() {
        STEPS.set(STEPS.get() + 1);
    }

    pub(in crate::heap) fn take() -> u64 {
        STEPS.replace(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_range_hold_its_registers_and_no_other() {
        for range in [0..0, 0..1, 5..64, 63..65, 64..128, 3..200, 65_500..65_535] {
            let found: Vec<u16> = words_of(&range)
                .flat_map(|(index, bits)| registers_in(index, bits))
                .collect();
            assert_eq!(found, range.clone().collect::<Vec<_>>(), "{range:?}");
        }
    }
}
