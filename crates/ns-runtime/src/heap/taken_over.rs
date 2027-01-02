//! The headers of the frames the run loop pushed and optimized code took over
//! (`jit::enter_machine_code`). A frame of optimized code holds the words its
//! code uses and no other, so the rest of what the interpreter wrote into the
//! header waits beside the stack while the code runs: for the run loop's pop,
//! for whoever reads the frame while it stands, and for the exit that makes it
//! the interpreter's again.

use super::header_words::{HeaderWords, TAGGED};
use super::walk::PhysicalFrame;
use super::{
    ActivationReference, ActivationStack, CodeAddresses, ContinuationRow, Heap, Word, frame_header,
    frames,
};
#[cfg(debug_assertions)]
use super::{FrameFlags, kind_tag};

/// What a debug build writes into a word of the header the code does not keep:
/// no number and no value, so that whoever reads it there is found.
#[cfg(any(debug_assertions, test))]
pub(super) const NOT_KEPT: u64 = 0x7E57_0FF5_7E57_0FF7;

/// The header of a frame optimized code runs on, as the run loop had it.
pub(super) struct TakenOver {
    offset: u32,
    /// The words the frame holds itself, which its code may write: those here
    /// are what they were at the entry.
    kept: HeaderWords,
    /// `FrameLayout::holds_every_variable` of the code.
    holds_every_variable: bool,
    header: [u64; frame_header::COUNT],
}

impl TakenOver {
    #[cfg(debug_assertions)]
    pub(super) fn offset(&self) -> u32 {
        self.offset
    }

    /// Traces the values the frame does not hold itself.
    pub(super) fn trace<T: crate::trace::Tracer>(
        &mut self,
        code_addresses: CodeAddresses,
        tracer: &mut T,
    ) {
        for field in TAGGED {
            if !self.kept.hold(field) {
                code_addresses.trace_stack_word(&mut self.header[field], tracer);
            }
        }
    }
}

impl ActivationStack {
    /// The index of the header of the frame at `offset`, where one was taken.
    #[inline]
    fn taken_over_at(&self, offset: u32) -> Option<usize> {
        if self.taken_over.is_empty() {
            return None;
        }
        // A deep stack may hold as many as it has stretches, in their order.
        let found = self
            .taken_over
            .binary_search_by_key(&offset, |taken| taken.offset);
        found.ok()
    }

    /// Whether the frame at `offset` runs optimized code that holds no register
    /// in it but those blocks name (`FrameLayout::holds_every_variable`).
    #[inline]
    pub(super) fn holds_shared_alone_at(&self, offset: u32) -> bool {
        self.taken_over_at(offset)
            .is_some_and(|index| !self.taken_over[index].holds_every_variable)
    }

    /// Where header word `field` of the frame at `offset` waits, unless the
    /// frame holds it.
    #[inline]
    fn waiting_word(&self, offset: u32, field: usize) -> Option<usize> {
        self.taken_over_at(offset)
            .filter(|index| !self.taken_over[*index].kept.hold(field))
    }

    /// Header word `field` of the frame at `offset`, one of the interpreter's
    /// or one optimized code took over: what every walk of the stack reads it
    /// by, which may meet either.
    #[inline]
    pub(super) fn walked_header_word(&self, offset: u32, field: usize) -> Word {
        let bits = match self.waiting_word(offset, field) {
            Some(index) => self.taken_over[index].header[field],
            None => self.frames.committed_word(offset as usize + field),
        };
        Word::from_bits(bits)
    }

    /// `walked_header_word` for each of `fields`, the frame looked for once.
    #[inline]
    pub(super) fn walked_header_words<const COUNT: usize>(
        &self,
        offset: u32,
        fields: [usize; COUNT],
    ) -> [Word; COUNT] {
        let own = |field: usize| self.frames.committed_word(offset as usize + field);
        let bits = match self.taken_over_at(offset) {
            None => fields.map(own),
            Some(index) => {
                let taken = &self.taken_over[index];
                fields.map(|field| {
                    if taken.kept.hold(field) {
                        own(field)
                    } else {
                        taken.header[field]
                    }
                })
            }
        };
        bits.map(Word::from_bits)
    }

    /// Writes the word `walked_header_word` reads.
    pub(super) fn set_walked_header_word(&mut self, offset: u32, field: usize, word: Word) {
        match self.waiting_word(offset, field) {
            Some(index) => self.taken_over[index].header[field] = word.bits(),
            None => self
                .frames
                .set_committed_word(offset as usize + field, word.bits()),
        }
    }

    /// `continuation` of a frame a walk meets.
    #[inline]
    pub(super) fn walked_continuation(&self, offset: u32) -> Option<ContinuationRow> {
        let word = self.walked_header_word(offset, frame_header::CONTINUATION);
        word.is_small_integer()
            .then(|| ContinuationRow(frames::number_as_u32(word)))
    }

    /// `set_continuation` of a frame a walk meets.
    pub(super) fn set_walked_continuation(&mut self, offset: u32, row: Option<ContinuationRow>) {
        let word = row.map_or(Word::NIL, |row| frames::number_word(u64::from(row.0)));
        self.set_walked_header_word(offset, frame_header::CONTINUATION, word);
    }

    /// Refuses whoever reads or writes the header of the frame at `offset` in
    /// the stack where optimized code took the frame over, whichever word it
    /// means: which of them the code holds itself is the code's affair, and
    /// differs from one body to the next.
    #[cfg(debug_assertions)]
    #[inline]
    pub(super) fn check_not_taken_over(&self, offset: u32) {
        assert!(
            self.taken_over_at(offset).is_none(),
            "internal: the header of a frame optimized code took over is read in the stack"
        );
    }
}

impl Heap<'_> {
    /// Takes the header of `activation`, a frame the run loop pushed, before
    /// optimized code runs on it whose frame holds the words `kept` alone.
    pub(crate) fn take_over(
        &mut self,
        activation: ActivationReference,
        kept: HeaderWords,
        holds_every_variable: bool,
    ) {
        self.check_activation(activation);
        let offset = activation.offset;
        debug_assert!(
            (self.stack.taken_over.last()).is_none_or(|last| {
                PhysicalFrame::of_header(offset).is_above(PhysicalFrame::of_header(last.offset))
            }),
            "internal: a frame above this one was left without its header given back"
        );
        let mut header = [0; frame_header::COUNT];
        for (field, word) in header.iter_mut().enumerate() {
            *word = self.stack.own(offset).header_word(field).bits();
        }
        #[cfg(debug_assertions)]
        {
            let word = |field: usize| Word::from_bits(header[field]);
            let flags = FrameFlags::of_word(word(frame_header::FLAGS));
            assert!(
                !kind_tag::runs_for_its_current_class(flags.kind_tag)
                    || header[frame_header::OPERAND] == header[frame_header::CURRENT_CLASS],
                "internal: a frame that runs for a class names another in its operand"
            );
            assert!(
                kept.hold(frame_header::REIFIED)
                    || !flags.retains_registers
                    || word(frame_header::REIFIED).object_offset().is_none(),
                "internal: code that ends no object runs on no frame whose registers a block reads"
            );
            for field in (0..frame_header::COUNT).filter(|field| !kept.hold(*field)) {
                (self.stack.frames).set_committed_word(offset as usize + field, NOT_KEPT);
            }
        }
        self.stack.taken_over.push(TakenOver {
            offset,
            kept,
            holds_every_variable,
            header,
        });
    }

    /// Writes the header words of the frame at `frame` that waited beside the
    /// stack back into it, if any did: the frame is the interpreter's from here
    /// on, and whatever its code had in those words was read.
    pub(crate) fn give_header_back(&mut self, frame: PhysicalFrame) {
        let Some(index) = self.stack.taken_over_at(frame.offset()) else {
            return;
        };
        let taken = self.stack.taken_over.remove(index);
        for (field, bits) in taken.header.into_iter().enumerate() {
            if !taken.kept.hold(field) {
                let place = taken.offset as usize + field;
                self.stack.frames.set_committed_word(place, bits);
            }
        }
    }

    /// Forgets the header of the frame the run loop entered optimized code at,
    /// which returned from it, if one was taken, and ends its object where the
    /// code tests for none: the pop of an interpreter's frame would have.
    pub(crate) fn end_taken_over(&mut self, activation: ActivationReference) {
        let Some(index) = self.stack.taken_over_at(activation.offset) else {
            return;
        };
        debug_assert_eq!(
            index + 1,
            self.stack.taken_over.len(),
            "internal: the frame that returned is the innermost"
        );
        let taken = self.stack.taken_over.remove(index);
        if taken.kept.hold(frame_header::REIFIED) {
            return;
        }
        // Its object ends without registers: code that tests for no object makes
        // no block over its frame. Where it is left with one that it
        // eliminated, which is made then, the frame is the interpreter's from
        // then on (`materialize::make_blocks`), whose pop keeps them by the
        // mark.
        let object = Word::from_bits(taken.header[frame_header::REIFIED]);
        if let Some(frame) = object.object_offset() {
            let program_counter = taken.header[frame_header::PROGRAM_COUNTER];
            self.end_frame_object(frame, Word::NIL, program_counter);
        }
    }

    /// Whether `frame`, one machine code was entered at, holds its object
    /// itself, whose end is its code's and not `end_taken_over`'s.
    pub(crate) fn holds_its_object(&self, frame: PhysicalFrame) -> bool {
        let word = self.walked_word_of_header(frame, frame_header::REIFIED);
        word.object_offset().is_some()
            && (self.stack)
                .waiting_word(frame.offset(), frame_header::REIFIED)
                .is_none()
    }

    /// Header word `field` of `frame`, wherever machine code or the run loop
    /// wrote it.
    pub(super) fn walked_word_of_header(&self, frame: PhysicalFrame, field: usize) -> Word {
        self.stack.walked_header_word(frame.offset(), field)
    }

    /// Writes the word `walked_word_of_header` reads.
    pub(super) fn set_walked_word_of_header(
        &mut self,
        frame: PhysicalFrame,
        field: usize,
        word: Word,
    ) {
        self.stack
            .set_walked_header_word(frame.offset(), field, word);
    }

    /// Whether the header of `activation` waits beside the stack.
    #[cfg(debug_assertions)]
    pub(crate) fn is_taken_over(&self, activation: ActivationReference) -> bool {
        self.stack.taken_over_at(activation.offset).is_some()
    }
}
