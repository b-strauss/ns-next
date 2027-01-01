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
use super::{
    ActivationReference, ActivationStack, CalleeArguments, Heap, Word, frame_header, frames,
};
use crate::bytecode::leftovers::{Asked, KeptSets, RegisterSet};
use crate::bytecode::{CodeKind, CompiledCode};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

/// The stretch's outermost frame, whose arguments are its sender's slots:
/// the frame the run loop pushed, or the callee it called.
#[derive(Clone, Copy)]
pub(crate) struct StandingEntry {
    /// The interpreter's last frame before the stretch: that frame, or the
    /// one that called it.
    pub(crate) below: ActivationReference,
    /// Where its register 0 lies.
    pub(crate) registers: StackPosition,
    pub(crate) argument_count: u16,
    /// What the callee runs that the run loop called, for whose frame the
    /// stack has no header; `None` for a frame it pushed, the stack's
    /// innermost.
    pub(crate) called: Option<CodeKind>,
}

/// The frame of the interpreter's a stretch stands below, which its innermost
/// frame waits for (`jit::held`), and whose arguments are that one's slots.
#[derive(Clone, Copy)]
pub(crate) struct FrameAbove {
    /// Where its register 0 lies, and its header.
    pub(crate) registers: StackPosition,
    pub(crate) header: StackPosition,
}

/// The words of a stretch of compiled frames a collection traces.
pub(crate) struct StandingFrames {
    entry: StandingEntry,
    /// The interpreter's frame above; none above the stretch the safepoint
    /// was asked for in.
    above: Option<FrameAbove>,
    /// The tagged words, a bit a word from the entry's register 0. A set,
    /// since a callee's arguments are its sender's slots, and a word must
    /// be handed to a collector that moves objects once.
    tagged: Vec<u64>,
    /// The words a frame has no use for, a bit a word as `tagged`, though
    /// another may have.
    unneeded: Vec<u64>,
    /// The words only blocks may still read of some frame, a bit a word as
    /// `tagged`, though another may need them: every trace but a marking
    /// takes them for tagged (`heap/shared_registers.rs`).
    shared: Vec<u64>,
    /// The frames that have such words, each by where the word lies that
    /// names its object, with their registers' numbers.
    sharing: Vec<(StackPosition, Rc<[Range<u16>]>)>,
    /// The machine registers that hold tagged words: the entry block's word
    /// each was saved in, and what it holds.
    registers: Vec<(usize, u64)>,
    /// What was kept of frames that are to leave their code.
    kept: Vec<Rc<RefCell<KeptOfScopes>>>,
    /// The furthest position one of them reaches once the interpreter's frames
    /// are written in its place (`FrameLayout::room`).
    furthest_rebuilt: usize,
}

/// What is kept of the scopes of a compiled frame that is to leave its code
/// (`jit::leaving`), beside what the frame's words and the code's description
/// say: named by the scopes' numbers in the copy the frame runs, 0 for its own
/// body. Its words are roots while the frame stands.
#[derive(Default)]
pub(crate) struct KeptOfScopes {
    /// The frame objects made of scopes while the frame stood, which its code
    /// neither knows nor ends at its return.
    pub(crate) objects: Vec<(u16, u64)>,
    /// The current classes of the scopes it inlined, kept before what the code
    /// finds them from was replaced (`jit::held::keep_classes`).
    pub(crate) classes: Vec<(u16, u64)>,
    /// The guard and the entered level that the push of a scope it inlined would
    /// have recorded, kept as `classes` is, for one that addresses its own slots.
    /// The copy the frame stands in relied on that application, whose ids a full
    /// collection therefore keeps (`jit::copied_applications`).
    pub(crate) guards: BTreeMap<u16, (super::DispatchId, super::ApplicationIndex)>,
    /// The registers of the frame a reader wrote that its code keeps nowhere
    /// they could be written to, with what each holds now, which names no
    /// object (`jit::held::set_register`).
    pub(crate) written: Vec<(u16, u64)>,
    /// Whether the frame was set apart (`jit::held::set_apart`): each scope has
    /// an object then, its registers lie in the `Array` that one leads to, and
    /// nothing asks what the frame's own words hold.
    pub(crate) is_apart: bool,
    /// The scopes that keep their registers past their return, as the code does
    /// not say: of a frame set apart all that do, and of any other those a block
    /// of the debugger's reaches.
    pub(crate) retain: BTreeSet<u16>,
    /// The scopes that go on interpreted, since a debugger may have written them
    /// (`r[vm.machine.written-frame-goes-on-interpreted]`).
    pub(crate) interpreted: BTreeSet<u16>,
}

impl KeptOfScopes {
    /// What `listed` has for the scope `scope`.
    pub(crate) fn found_for(listed: &[(u16, u64)], scope: u16) -> Option<u64> {
        let found = listed.iter().find(|(number, _)| *number == scope);
        found.map(|(_, word)| *word)
    }
}

/// How many words a word of `StandingFrames::tagged` covers.
const WORDS_A_MAP_WORD: usize = 64;

/// Adds to `into` the bits of `map`, its bit 0 at the word `number`.
#[inline(always)]
fn add_words(into: &mut Vec<u64>, number: usize, map: &[u64]) {
    let (first, shift) = (number / WORDS_A_MAP_WORD, number % WORDS_A_MAP_WORD);
    // One more, for what the shift pushes out of the last. The frames are
    // met from the innermost, whose words lie furthest.
    let end = first + map.len() + 1;
    if end > into.len() {
        into.resize(end, 0);
    }
    for (word, bits) in into[first..end].iter_mut().zip(map) {
        *word |= bits << shift;
    }
    if shift != 0 {
        for (word, bits) in into[first + 1..end].iter_mut().zip(map) {
            *word |= bits >> (WORDS_A_MAP_WORD - shift);
        }
    }
}

impl StandingFrames {
    pub(crate) fn new(entry: StandingEntry, above: Option<FrameAbove>) -> StandingFrames {
        StandingFrames {
            entry,
            above,
            tagged: Vec::new(),
            unneeded: Vec::new(),
            shared: Vec::new(),
            sharing: Vec::new(),
            registers: Vec::new(),
            kept: Vec::new(),
            furthest_rebuilt: 0,
        }
    }

    /// Says that the frame whose register 0 lies at `registers` may be replaced
    /// by the interpreter's, which take `room` words from there on.
    #[inline(always)]
    pub(crate) fn may_reach(&mut self, registers: StackPosition, room: u32) {
        let end = registers.register(room).words();
        self.furthest_rebuilt = self.furthest_rebuilt.max(end);
    }

    /// Has a trace find what `kept` names.
    pub(crate) fn add_kept(&mut self, kept: &Rc<RefCell<KeptOfScopes>>) {
        self.kept.push(Rc::clone(kept));
    }

    /// Says that the word at `position` is tagged.
    pub(crate) fn mark(&mut self, position: StackPosition) {
        let number = self.number_of(position);
        add_words(&mut self.tagged, number, &[1]);
    }

    /// Says that each word is tagged of the frame whose register 0 lies at
    /// `registers` that `map` has a bit for, by its register's number.
    #[inline(always)]
    pub(crate) fn mark_words(&mut self, registers: StackPosition, map: &[u64]) {
        let number = self.number_of(registers);
        add_words(&mut self.tagged, number, map);
    }

    /// Says of each such word that the frame has no use for it.
    #[inline(always)]
    pub(crate) fn add_unneeded(&mut self, registers: StackPosition, map: &[u64]) {
        let number = self.number_of(registers);
        add_words(&mut self.unneeded, number, map);
    }

    /// Says that only blocks may still read the registers `numbers` of the
    /// frame whose register 0 lies at `registers`, which `map` has a bit for
    /// each of, and whose object the word at `object` names.
    pub(crate) fn add_shared(
        &mut self,
        registers: StackPosition,
        (map, numbers): (&[u64], &Rc<[Range<u16>]>),
        object: StackPosition,
    ) {
        let number = self.number_of(registers);
        add_words(&mut self.shared, number, map);
        self.sharing.push((object, Rc::clone(numbers)));
    }

    /// Whether `words`, one of the sets, has the word at `position`.
    fn holds(&self, words: &[u64], position: StackPosition) -> bool {
        let number = self.number_of(position);
        words
            .get(number / WORDS_A_MAP_WORD)
            .is_some_and(|word| word >> (number % WORDS_A_MAP_WORD) & 1 != 0)
    }

    /// The number of the word at `position`, from the entry's register 0.
    #[inline(always)]
    fn number_of(&self, position: StackPosition) -> usize {
        let Some(number) = self.entry.registers.register_at(position) else {
            unreachable!("internal: a frame of the stretch lies above its entry's register 0");
        };
        number as usize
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
    /// interpreter's: every word marked but the entry's own arguments, every
    /// register, and what was kept of the frames. The words only blocks may
    /// still read are the frames' to every trace but a marking, which leaves
    /// them to the blocks.
    fn trace<T: crate::trace::Tracer>(&mut self, stack: &mut ActivationStack, tracer: &mut T) {
        let code_addresses = stack.code_addresses;
        let first = self.entry.registers.words();
        let arguments = usize::from(self.entry.argument_count);
        for (index, word) in self.tagged.iter().enumerate() {
            let mut left = *word;
            if !T::LEAVES_SHARED_REGISTERS {
                left |= self.shared.get(index).copied().unwrap_or(0);
            }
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
        if T::LEAVES_SHARED_REGISTERS {
            for (object, registers) in &self.sharing {
                let object = Word::from_bits(stack.frames.committed_word(object.words()));
                tracer.leave_shared_registers(object, registers);
            }
        }
        for (_, bits) in &mut self.registers {
            code_addresses.trace_stack_word(bits, tracer);
        }
        for kept in &self.kept {
            let KeptOfScopes {
                objects,
                classes,
                written: _, // names no object
                guards: _,  // ids, which the copy the frame stands in names
                is_apart: _,
                retain: _,
                interpreted: _,
            } = &mut *kept.borrow_mut();
            for (_, bits) in objects.iter_mut().chain(classes) {
                code_addresses.trace_stack_word(bits, tracer);
            }
        }
    }

    /// Drops each word a frame has no use for and none needs, once all have
    /// said what they need, since a callee's arguments are its sender's slots:
    /// it is written over with the word the collector's pre-pass drops a
    /// register by. One a block may still read is the block's. The entry's
    /// arguments are the frame's below as well, and those of the frame above
    /// that one's, whose needs the trace knows (`arguments`,
    /// `take_arguments_above`).
    fn drop_unneeded(&self, stack: &mut ActivationStack) {
        let first = self.entry.registers.words();
        let arguments = usize::from(self.entry.argument_count);
        let above = self.above.map_or(0..0, |above| {
            self.number_of(above.registers)..self.number_of(above.header)
        });
        for (index, unneeded) in self.unneeded.iter().enumerate() {
            let bits_of = |words: &[u64]| words.get(index).copied().unwrap_or(0);
            let mut left = unneeded & !(bits_of(&self.tagged) | bits_of(&self.shared));
            while left != 0 {
                let number = index * WORDS_A_MAP_WORD + left.trailing_zeros() as usize;
                left &= left - 1;
                if number >= arguments && !above.contains(&number) {
                    (stack.frames).set_committed_word(first + number, Word::DEAD_REGISTER_BITS);
                }
            }
        }
    }

    /// Settles the arguments of the frame above, `arguments` as the walk of
    /// the interpreter's frames read them: one it needs is traced with the
    /// words of this stretch, one that only its blocks may read joins the
    /// stretch's own such, and one that neither it nor the frame that waits
    /// for it has any use for is dropped.
    fn take_arguments_above(&mut self, stack: &mut ActivationStack, arguments: &CalleeArguments) {
        let mut needed = vec![true; arguments.words.len()];
        let first = arguments.words.start;
        arguments.for_each_unneeded(arguments.words.clone(), |dead| {
            needed[dead.start - first..dead.end - first].fill(false);
        });
        for word in arguments.shared.iter().cloned().flatten() {
            needed[word - first] = false;
            let number = self.number_of(StackPosition::of_words(word));
            add_words(&mut self.shared, number, &[1]);
        }
        for (word, needed) in arguments.words.clone().zip(needed) {
            let position = StackPosition::of_words(word);
            if needed {
                self.mark(position);
            } else if !self.holds(&self.tagged, position) && !self.holds(&self.shared, position) {
                (stack.frames).set_committed_word(word, Word::DEAD_REGISTER_BITS);
            }
        }
    }

    /// The entry's arguments as the frame below settles them: those no
    /// frame of the stretch needs are dead where that frame needs them no
    /// more either, and those only blocks of the stretch may read are left to
    /// them there too.
    fn arguments(&self) -> CalleeArguments {
        let first = self.entry.registers.words();
        let words = first..first + usize::from(self.entry.argument_count);
        let (shared, dead) = (0..u32::from(self.entry.argument_count))
            .map(|number| self.entry.registers.register(number))
            .filter(|position| !self.holds(&self.tagged, *position))
            .partition::<Vec<_>, _>(|position| self.holds(&self.shared, *position));
        let words_of = |positions: Vec<StackPosition>| {
            (positions.into_iter())
                .map(|position| position.words()..position.words() + 1)
                .collect()
        };
        CalleeArguments {
            words,
            dead: words_of(dead),
            shared: words_of(shared),
        }
    }
}

/// Where `Heap::trace_stack` goes on with its walk of the interpreter's
/// frames below a stretch that stands.
pub(super) struct BelowTheStretch {
    /// The frame the run loop pushed and entered the stretch at, if it did.
    pushed: Option<u32>,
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

/// Refuses a header that waits beside the stack for a frame no stretch was
/// entered at: whoever took it over left without giving it back.
#[cfg(debug_assertions)]
fn check_taken_over_stand(stack: &ActivationStack) {
    let entered: Vec<u32> = (stack.standing.iter().chain(&stack.standing_below))
        .filter(|standing| standing.entry.called.is_none())
        .map(|standing| standing.entry.below.offset)
        .collect();
    assert!(
        (stack.taken_over.iter()).all(|taken| entered.contains(&taken.offset())),
        "internal: a frame whose header waits beside the stack stands"
    );
}

/// Traces the frames that stand above the interpreter's, and says where the
/// walk begins below them; `None` where none stand.
pub(super) fn trace_standing<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    left: &mut usize,
    tracer: &mut T,
) -> Option<BelowTheStretch> {
    #[cfg(debug_assertions)]
    check_taken_over_stand(stack);
    let mut standing = stack.standing.take()?;
    debug_assert_eq!(
        standing.entry.below.offset, stack.innermost,
        "internal: the stretch stands on the interpreter's innermost frame"
    );
    standing.trace(stack, tracer);
    let end = stack.frames.top();
    let below = below_the_stretch(stack, &standing, end);
    stack.standing = Some(standing);
    Some(past_the_next(stack, below, left, tracer))
}

/// `below`, or where the walk goes on past the stretches that stand under it:
/// the frame a stretch was entered at by a push may itself be one that others
/// stand below.
fn past_the_next<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    mut below: BelowTheStretch,
    left: &mut usize,
    tracer: &mut T,
) -> BelowTheStretch {
    while let Some(pushed) = below.pushed
        && let Some(mut next) = trace_next_below(stack, (pushed, &below.arguments), left, tracer)
    {
        next.claimed.end = next.claimed.end.max(below.claimed.end);
        below = next;
    }
    below
}

/// Traces the frames that stand below the interpreter's frame at `offset`,
/// whose arguments are `arguments`, and says where the walk goes on below
/// them; `None` where that frame's caller is the interpreter's. `left` counts
/// the stretches the walk has not passed.
pub(super) fn trace_standing_below<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    (offset, arguments): (u32, &CalleeArguments),
    left: &mut usize,
    tracer: &mut T,
) -> Option<BelowTheStretch> {
    let below = trace_next_below(stack, (offset, arguments), left, tracer)?;
    Some(past_the_next(stack, below, left, tracer))
}

/// `trace_standing_below` of one stretch.
fn trace_next_below<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    (offset, arguments): (u32, &CalleeArguments),
    left: &mut usize,
    tracer: &mut T,
) -> Option<BelowTheStretch> {
    let index = held_below(stack, offset, *left)?;
    *left = index;
    let mut held = std::mem::take(&mut stack.standing_below);
    let standing = &mut held[index];
    standing.take_arguments_above(stack, arguments);
    standing.trace(stack, tracer);
    let below = below_the_stretch(stack, standing, offset as usize);
    stack.standing_below = held;
    Some(below)
}

/// The index of the stretch that stands below the interpreter's frame at
/// `offset`, the innermost of the first `left` if any does: every other of
/// them lies further down.
fn held_below(stack: &ActivationStack, offset: u32, left: usize) -> Option<usize> {
    let index = left.checked_sub(1)?;
    let above = stack.standing_below[index].above?;
    (above.header.words() == offset as usize).then_some(index)
}

/// The interpreter's frame a walk goes on at below the one at `offset`, past
/// the stretch that stands between them if one does (`left` as
/// `trace_standing_below` has it), and whether what called that one takes the
/// value of its callee.
pub(super) fn next_past_the_standing(
    stack: &ActivationStack,
    mut offset: u32,
    left: &mut usize,
) -> (Option<u32>, bool) {
    while let Some(index) = held_below(stack, offset, *left) {
        *left = index;
        let entry = stack.standing_below[index].entry;
        if entry.called.is_some() {
            return (Some(entry.below.offset), true);
        }
        // The frame it was entered at, which others may stand below.
        offset = entry.below.offset;
    }
    (
        stack.walked_caller(offset),
        stack.walked_continuation(offset).is_none(),
    )
}

/// Where the walk goes on below `standing`, whose words, from its entry's
/// header up to the stack offset `end`, are settled, and with them those of
/// the window of a frame the run loop pushed: a small frame called on its
/// slots may end below that one's, whose words past it nothing needs.
fn below_the_stretch(
    stack: &ActivationStack,
    standing: &StandingFrames,
    end: usize,
) -> BelowTheStretch {
    let entry = standing.entry;
    let start = entry.registers.words();
    let header = start + usize::from(entry.argument_count);
    let arguments = standing.arguments();
    let claimed = header..end.max(header);
    let offset = entry.below.offset;
    if entry.called.is_some() {
        return BelowTheStretch {
            pushed: None,
            next: Some(offset),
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
        };
    }
    debug_assert_eq!(
        offset as usize, header,
        "internal: a stretch entered at a push stands on the frame pushed"
    );
    let pushed_at = stack.top_when_pushed(offset, entry.argument_count);
    let claimed = header..claimed.end.max(stack.walked_window_end(offset));
    BelowTheStretch {
        pushed: Some(offset),
        next: stack.walked_caller(offset),
        claimed,
        arguments,
        raw_area: (pushed_at < start).then_some(pushed_at..start),
        callee: (start, header),
        callee_delivers: stack.walked_continuation(offset).is_none(),
        #[cfg(debug_assertions)]
        callee_kind: stack.walked_flags_at(offset).kind_tag,
    }
}

impl Heap<'_> {
    /// Has every trace of the stack find `frames` above the frames of the
    /// interpreter, until `take_standing`, the words none of them needs
    /// dropped (`StandingFrames::drop_unneeded`).
    pub(crate) fn stand(&mut self, frames: StandingFrames) {
        debug_assert!(
            self.stack.standing.is_none(),
            "internal: one stretch stands on the interpreter's innermost frame"
        );
        frames.drop_unneeded(&mut self.stack);
        self.stack.standing = Some(frames);
    }

    /// `stand` for the stretches that stand between frames of the
    /// interpreter, the outermost first, until `forget_standing_below`; none
    /// where none stands. How far they reach is known past that, for the
    /// collection's last step (`shrink_reservations`).
    pub(crate) fn stand_below(&mut self, stretches: Vec<StandingFrames>) {
        self.stack.furthest_rebuilt = 0;
        for frames in &stretches {
            frames.drop_unneeded(&mut self.stack);
            let furthest = self.stack.furthest_rebuilt.max(frames.furthest_rebuilt);
            self.stack.furthest_rebuilt = furthest;
        }
        self.stack.standing_below = stretches;
    }

    /// Forgets what `stand_below` handed over: what they hold may change.
    pub(crate) fn forget_standing_below(&mut self) {
        self.stack.standing_below.clear();
    }

    /// Takes what `stand` handed over, its registers as the collections
    /// since left them.
    pub(crate) fn take_standing(&mut self) -> Option<StandingFrames> {
        self.stack.standing.take()
    }

    /// Whether the flags word of `frame`, one that machine code runs and
    /// that notes it there, says that it keeps its registers for a block.
    pub(crate) fn walked_retains(&self, frame: PhysicalFrame) -> bool {
        self.walked_flags(frame).retains_registers
    }

    /// The word that names the object of `frame`, one of a compiled frame whose
    /// code notes it there, if one was made.
    pub(crate) fn walked_object_of(&self, frame: PhysicalFrame) -> Option<u64> {
        let word = self.walked_word_of_header(frame, frame_header::REIFIED);
        word.object_offset().map(|_| word.bits())
    }

    /// Ends the frame object `object` names, one a reader had made of a scope
    /// that stood at `stood_at` and keeps no register past its return, as the
    /// scope's pop would.
    pub(crate) fn end_read_object(&mut self, object: u64, stood_at: u32) {
        let Some(frame) = Word::from_bits(object).object_offset() else {
            unreachable!("internal: what is kept of a scope that has an object is the object");
        };
        debug_assert!(
            matches!(
                self.married(self.frame_handle(frame)),
                super::Married::Standing { .. }
            ),
            "internal: a scope whose registers lie apart is ended by the interpreter's pop"
        );
        let stood_at = frames::number_word(u64::from(stood_at)).bits();
        self.end_frame_object(frame, Word::NIL, stood_at);
    }

    /// Whether `frame`, one of a block machine code runs, counts against the
    /// depth limit, as its prologue noted.
    pub(crate) fn walked_counts(&self, frame: PhysicalFrame) -> bool {
        self.walked_flags(frame).counted
    }

    /// Whether the word `bits` names an object of the nursery.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn names_a_young_object(&self, bits: u64) -> bool {
        let object = Word::from_bits(bits).object_offset();
        object.is_some_and(super::space::is_young)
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
    /// way, those kept already apart, for `registers_answered` to look up.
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
    /// as `asked` asks, those of the header among them, and beside them
    /// those only blocks may still read.
    pub(crate) fn registers_answered<'code>(
        &self,
        code: &'code Rc<CompiledCode>,
        program_counter: u32,
        asked: Asked,
    ) -> std::cell::Ref<'code, RegisterSet> {
        self.tables.kept_sets.set_at(code, program_counter, asked)
    }

    /// The recorded guard and the entered level of `frame`, one of machine
    /// code that addresses its own slots, for the ids they name.
    pub(crate) fn walked_own_slot_ids(
        &self,
        frame: PhysicalFrame,
    ) -> (super::DispatchId, super::ApplicationIndex) {
        let number = |field: usize| frames::number_as_u32(self.walked_word_of_header(frame, field));
        (
            super::DispatchId::from_bits(number(frame_header::GUARD)),
            super::ApplicationIndex::from_raw(number(frame_header::ENTERED_LEVEL)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame's map lands on the frame's words wherever the frame begins,
    /// a bit past the last word of the map's and of the stretch's included.
    // spec: vm.machine.standing-frames
    #[test]
    fn a_map_is_laid_over_the_words_from_its_frame_on() {
        for map in [vec![1u64 << 63 | 1], vec![1 << 63 | 5, 1 << 63 | 2]] {
            for number in 0..130 {
                let mut into = vec![1u64];
                add_words(&mut into, number, &map);
                let is_set = |words: &[u64], bit: usize| {
                    words
                        .get(bit / WORDS_A_MAP_WORD)
                        .is_some_and(|word| word >> (bit % WORDS_A_MAP_WORD) & 1 == 1)
                };
                for bit in 0..into.len() * WORDS_A_MAP_WORD {
                    let expected = bit == 0 || bit >= number && is_set(&map, bit - number);
                    assert_eq!(is_set(&into, bit), expected, "{bit} of a map at {number}");
                }
                assert!(into.len() * WORDS_A_MAP_WORD >= number + map.len() * WORDS_A_MAP_WORD);
            }
        }
    }
}
