//! The frames of machine code that stand on the activation stack while the
//! run loop's safepoint collects or moves objects (`jit::standing`), as the
//! collector meets them: which of their words are tagged, and which
//! registers the machine code goes on with hold tagged words. Said once a
//! safepoint, before anything moves, and read by every trace of the stack
//! until the frames go on: a collection moves no frame and changes none of
//! what a map says.

#[cfg(debug_assertions)]
use super::kind_tag;
use super::walk::{PhysicalFrame, StackPosition};
use super::{ActivationStack, CalleeArguments, FrameFlags, Heap, Word, frame_header, frames};
use crate::bytecode::leftovers::{Asked, KeptSets};
use crate::bytecode::{CodeKind, CompiledCode};
use std::ops::Range;
use std::rc::Rc;

/// The stretch's outermost frame, whose arguments are its sender's slots:
/// the frame the run loop pushed, or the callee it called.
#[derive(Clone, Copy)]
pub(crate) struct StandingEntry {
    /// Where its register 0 lies.
    pub(crate) registers: StackPosition,
    pub(crate) argument_count: u16,
    /// What the callee runs that the run loop called, for whose frame the
    /// stack has no header; `None` for a frame it pushed, the stack's
    /// innermost.
    pub(crate) called: Option<CodeKind>,
}

/// The words of a stretch of compiled frames a collection traces.
pub(crate) struct StandingFrames {
    entry: StandingEntry,
    /// The tagged words, a bit a word from the entry's register 0. A set,
    /// since a callee's arguments are its sender's slots, and a word must
    /// be handed to a collector that moves objects once.
    tagged: Vec<u64>,
    /// The machine registers that hold tagged words: the entry block's word
    /// each was saved in, and what it holds.
    registers: Vec<(usize, u64)>,
}

/// How many words a word of `StandingFrames::tagged` covers.
const WORDS_A_MAP_WORD: usize = 64;

impl StandingFrames {
    pub(crate) fn new(entry: StandingEntry) -> StandingFrames {
        StandingFrames {
            entry,
            tagged: Vec::new(),
            registers: Vec::new(),
        }
    }

    /// Says that the word at `position` is tagged.
    pub(crate) fn mark(&mut self, position: StackPosition) {
        let (index, bit) = self.place_of(position);
        if index >= self.tagged.len() {
            self.tagged.resize(index + 1, 0);
        }
        self.tagged[index] |= bit;
    }

    /// Whether the word at `position` was said to be tagged.
    pub(crate) fn is_marked(&self, position: StackPosition) -> bool {
        let (index, bit) = self.place_of(position);
        self.tagged.get(index).is_some_and(|word| word & bit != 0)
    }

    fn place_of(&self, position: StackPosition) -> (usize, u64) {
        let Some(number) = self.entry.registers.register_at(position) else {
            unreachable!("internal: a frame of the stretch lies above its entry's register 0");
        };
        let number = number as usize;
        (number / WORDS_A_MAP_WORD, 1 << (number % WORDS_A_MAP_WORD))
    }

    /// Says that the machine register saved in word `word` of the entry
    /// block holds the tagged word `bits`.
    pub(crate) fn add_register(&mut self, word: usize, bits: u64) {
        self.registers.push((word, bits));
    }

    /// The machine registers, each with what it holds now.
    pub(crate) fn registers(&self) -> &[(usize, u64)] {
        &self.registers
    }

    /// Traces what `Heap::trace_stack` finds in no frame of the
    /// interpreter's: every word marked but the entry's own arguments, and
    /// every register.
    fn trace<T: crate::trace::Tracer>(&mut self, stack: &mut ActivationStack, tracer: &mut T) {
        let code_addresses = stack.code_addresses;
        let first = self.entry.registers.words();
        let arguments = usize::from(self.entry.argument_count);
        for (index, word) in self.tagged.iter().enumerate() {
            let mut left = *word;
            while left != 0 {
                let number = index * WORDS_A_MAP_WORD + left.trailing_zeros() as usize;
                left &= left - 1;
                if number >= arguments {
                    let mut bits = stack.frames.committed_word(first + number);
                    code_addresses.trace_stack_word(&mut bits, tracer);
                    stack.frames.set_committed_word(first + number, bits);
                }
            }
        }
        for (_, bits) in &mut self.registers {
            code_addresses.trace_stack_word(bits, tracer);
        }
    }

    /// The entry's arguments as the frame below settles them: those no
    /// frame of the stretch needs are dead where that frame needs them no
    /// more either.
    fn arguments(&self) -> CalleeArguments {
        let first = self.entry.registers.words();
        let words = first..first + usize::from(self.entry.argument_count);
        let dead = (0..u32::from(self.entry.argument_count))
            .map(|number| self.entry.registers.register(number))
            .filter(|position| !self.is_marked(*position))
            .map(|position| position.words()..position.words() + 1)
            .collect();
        CalleeArguments { words, dead }
    }
}

/// Where `Heap::trace_stack` begins its walk of the interpreter's frames
/// below a stretch that stands.
pub(super) struct BelowTheStretch {
    /// The frame below the stretch's entry; `None` at the bottom.
    pub(super) next: Option<u32>,
    /// The words from the entry's header up, which the stretch settled.
    pub(super) claimed: Range<usize>,
    pub(super) arguments: CalleeArguments,
    pub(super) raw_area: Option<Range<usize>>,
    /// The start and the header of the entry's frame.
    pub(super) callee: (usize, usize),
    pub(super) callee_delivers: bool,
    #[cfg(debug_assertions)]
    pub(super) callee_kind: u8,
}

/// Traces the frames that stand, and says where the walk goes on below
/// them; `None` where none stand.
pub(super) fn trace_standing<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    tracer: &mut T,
) -> Option<BelowTheStretch> {
    let mut standing = stack.standing.take()?;
    standing.trace(stack, tracer);
    let entry = standing.entry;
    let start = entry.registers.words();
    let header = start + usize::from(entry.argument_count);
    let arguments = standing.arguments();
    stack.standing = Some(standing);
    let claimed = header..stack.frames.top().max(header);
    if entry.called.is_some() {
        return Some(BelowTheStretch {
            next: Some(stack.innermost),
            claimed,
            arguments,
            raw_area: None,
            callee: (start, header),
            // Nothing but a send's value comes back from a call.
            callee_delivers: true,
            #[cfg(debug_assertions)]
            callee_kind: match entry.called {
                Some(CodeKind::Block) => kind_tag::CLOSURE,
                Some(CodeKind::Initializer) => kind_tag::INITIALIZER_FULL,
                Some(CodeKind::Method | CodeKind::SuperclassClause) | None => kind_tag::METHOD,
            },
        });
    }
    let offset = stack.innermost;
    debug_assert_eq!(
        offset as usize, header,
        "internal: a stretch entered at a push stands on the innermost frame"
    );
    let pushed_at = stack.top_when_pushed(offset, entry.argument_count);
    Some(BelowTheStretch {
        next: stack.caller(offset),
        claimed,
        arguments,
        raw_area: (pushed_at < start).then_some(pushed_at..start),
        callee: (start, header),
        callee_delivers: stack.continuation(offset).is_none(),
        #[cfg(debug_assertions)]
        callee_kind: stack.flags(offset).kind_tag,
    })
}

impl Heap<'_> {
    /// Has every trace of the stack find `frames` above the frames of the
    /// interpreter, until `take_standing`.
    pub(crate) fn stand(&mut self, frames: StandingFrames) {
        debug_assert!(
            self.stack.standing.is_none(),
            "internal: one stretch stands at a time"
        );
        self.stack.standing = Some(frames);
    }

    /// Takes what `stand` handed over, its registers as the collections
    /// since left them.
    pub(crate) fn take_standing(&mut self) -> Option<StandingFrames> {
        self.stack.standing.take()
    }

    /// Writes the word the collector's pre-pass drops a register by at
    /// `position`: a register no frame of a stretch that stands needs.
    pub(crate) fn drop_standing_word(&mut self, position: StackPosition) {
        self.set_walked_word(position, Word::DEAD_REGISTER_BITS);
    }

    /// Whether the flags word of `frame`, one that machine code runs and
    /// that notes it there, says that it keeps its registers for a block.
    pub(crate) fn walked_retains(&self, frame: PhysicalFrame) -> bool {
        let word = self
            .stack
            .frames
            .committed_word(frame.offset() as usize + frame_header::FLAGS);
        FrameFlags::of_word(Word::from_bits(word)).retains_registers
    }

    /// Whether anything lies in eden.
    pub(crate) fn eden_holds_objects(&self) -> bool {
        let [_, eden, _] = self.space.occupied();
        !eden.is_empty()
    }

    /// How many questions about the registers of `code` are answered at a
    /// time (`keep_registers_asked`): each, for a body whose answers are
    /// kept for good, and as many as there is room for of a crafted one
    /// whose answers share theirs with other bodies'.
    pub(crate) fn answers_at_once(&self, code: &CompiledCode) -> usize {
        let room = KeptSets::shared_room() / KeptSets::room_of_a_set(code);
        usize::try_from(room).unwrap_or(usize::MAX).max(1)
    }

    /// Answers `asks` of `code`, ascending, in one pass over the body each
    /// way, those kept already apart, for `unneeded_registers` to look up.
    pub(crate) fn keep_registers_asked(&self, code: &Rc<CompiledCode>, asks: &[(u32, Asked)]) {
        let missing: Vec<(u32, Asked)> = asks
            .iter()
            .filter(|(program_counter, asked)| {
                code.kept_registers_at(*program_counter, *asked).is_none()
            })
            .copied()
            .collect();
        if !missing.is_empty() && !self.tables.kept_sets.keep_for_good(code, &missing) {
            // Those kept may be dropped for the missing ones' sake.
            self.tables.kept_sets.keep_sharing(&[(code, asks.to_vec())]);
        }
    }

    /// The registers a frame of `code` needs no more at `program_counter`,
    /// as `asked` asks, those of the header among them.
    pub(crate) fn unneeded_registers<'code>(
        &self,
        code: &'code Rc<CompiledCode>,
        program_counter: u32,
        asked: Asked,
    ) -> std::cell::Ref<'code, [Range<u16>]> {
        self.tables
            .kept_sets
            .registers_at(code, program_counter, asked)
    }

    /// The recorded guard and the entered level of `frame`, one of machine
    /// code that addresses its own slots, for the ids they name.
    pub(crate) fn walked_own_slot_ids(
        &self,
        frame: PhysicalFrame,
    ) -> (super::DispatchId, super::ApplicationIndex) {
        let number = |field: usize| {
            let word = self
                .stack
                .frames
                .committed_word(frame.offset() as usize + field);
            frames::number_as_u32(Word::from_bits(word))
        };
        (
            super::DispatchId::from_bits(number(frame_header::GUARD)),
            super::ApplicationIndex::from_raw(number(frame_header::ENTERED_LEVEL)),
        )
    }
}
