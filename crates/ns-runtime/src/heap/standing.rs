//! The frames of machine code that stand on the activation stack while the
//! run loop's safepoint collects or moves objects (`jit::standing`), as the
//! collector meets them: which of their words are tagged, and which
//! registers the machine code goes on with hold tagged words. Said once a
//! safepoint, before anything moves, and read by every trace of the stack
//! until the frames go on: a collection moves no frame and changes none of
//! what a map says.

#[cfg(debug_assertions)]
use super::kind_tag;
use super::walk::{FromOutermost, PhysicalFrame, RunningScope, Scope, StackPosition};
use super::{
    ActivationReference, ActivationStack, CalleeArguments, FrameFlags, FrameReference, Heap, Word,
    frame_header, frames,
};
use crate::bytecode::leftovers::{Asked, KeptSets};
use crate::bytecode::{CodeKind, CompiledCode};
use std::collections::BTreeMap;
use std::ops::{Bound, Range};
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
    /// The machine registers that hold tagged words: the entry block's word
    /// each was saved in, and what it holds.
    registers: Vec<(usize, u64)>,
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
            registers: Vec::new(),
        }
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

    /// Whether the word at `position` was said to be tagged.
    fn is_marked(&self, position: StackPosition) -> bool {
        let number = self.number_of(position);
        self.tagged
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

    /// Drops each word a frame has no use for and none needs, once all have
    /// said what they need, since a callee's arguments are its sender's slots:
    /// it is written over with the word the collector's pre-pass drops a
    /// register by. The entry's arguments are the frame's below as well, and
    /// those of the frame above that one's, whose needs the trace knows
    /// (`arguments`, `take_arguments_above`).
    fn drop_unneeded(&self, stack: &mut ActivationStack) {
        let first = self.entry.registers.words();
        let arguments = usize::from(self.entry.argument_count);
        let above = self.above.map_or(0..0, |above| {
            self.number_of(above.registers)..self.number_of(above.header)
        });
        for (index, unneeded) in self.unneeded.iter().enumerate() {
            let mut left = unneeded & !self.tagged.get(index).copied().unwrap_or(0);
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
    /// words of this stretch, and one that neither it nor the frame that waits
    /// for it needs is dropped.
    fn take_arguments_above(&mut self, stack: &mut ActivationStack, arguments: &CalleeArguments) {
        let mut needed = vec![true; arguments.words.len()];
        let first = arguments.words.start;
        arguments.for_each_unneeded(arguments.words.clone(), |dead| {
            needed[dead.start - first..dead.end - first].fill(false);
        });
        for (word, needed) in arguments.words.clone().zip(needed) {
            let position = StackPosition::of_words(word);
            if needed {
                self.mark(position);
            } else if !self.is_marked(position) {
                (stack.frames).set_committed_word(word, Word::DEAD_REGISTER_BITS);
            }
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

/// Traces the frames that stand above the interpreter's, and says where the
/// walk begins below them; `None` where none stand.
pub(super) fn trace_standing<T: crate::trace::Tracer>(
    stack: &mut ActivationStack,
    left: &mut usize,
    tracer: &mut T,
) -> Option<BelowTheStretch> {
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
    (stack.caller(offset), stack.continuation(offset).is_none())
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
    let claimed = header..claimed.end.max(stack.window_end(offset));
    BelowTheStretch {
        pushed: Some(offset),
        next: stack.caller(offset),
        claimed,
        arguments,
        raw_area: (pushed_at < start).then_some(pushed_at..start),
        callee: (start, header),
        callee_delivers: stack.continuation(offset).is_none(),
        #[cfg(debug_assertions)]
        callee_kind: stack.flags(offset).kind_tag,
    }
}

/// The frames of a held stretch that are read (`jit::held::make_readable`):
/// what a cursor needs to go from the interpreter's frame above into them, and
/// what it finds there.
#[derive(Default)]
pub(crate) struct ReadStretch {
    /// The topmost; `None` while the frames read begin further down.
    topmost: Option<PhysicalFrame>,
    /// The outermost.
    #[cfg(any(test, debug_assertions))]
    last: Option<PhysicalFrame>,
    /// Whether that is the stretch's outermost.
    #[cfg(debug_assertions)]
    complete: bool,
    /// Those of optimized code. One of baseline code is read as the
    /// interpreter's, whose header it has.
    optimized: BTreeMap<FromOutermost, ReadFrame>,
}

/// A frame of optimized code that is read.
pub(crate) struct ReadFrame {
    /// Its scopes by their numbers in its copy, the innermost first and its own
    /// body's last, each with where its header is written.
    pub(crate) scopes: Vec<(u16, PhysicalFrame)>,
    /// Its activation where the run loop pushed it, whose header says whom it
    /// returns to.
    pub(crate) pushed: Option<ActivationReference>,
}

impl ReadFrame {
    fn header_of(&self, scope: u16) -> Option<PhysicalFrame> {
        let found = self.scopes.iter().find(|(number, _)| *number == scope);
        found.map(|(_, header)| *header)
    }
}

impl<'gc> Heap<'gc> {
    /// Has cursors go on into `frame`, one of the stretch below `above`, the
    /// interpreter's frame: `optimized` says what it is where it runs optimized
    /// code. `is_topmost` and `is_outermost` say where in the stretch it
    /// stands.
    pub(crate) fn cross_into(
        &mut self,
        above: PhysicalFrame,
        frame: PhysicalFrame,
        (is_topmost, is_outermost): (bool, bool),
        optimized: Option<ReadFrame>,
    ) {
        let read = self.stack.read_stretches.entry(above.into()).or_default();
        if is_topmost {
            read.topmost = Some(frame);
        }
        #[cfg(any(test, debug_assertions))]
        {
            read.last = Some(frame);
        }
        #[cfg(debug_assertions)]
        {
            read.complete = is_outermost;
        }
        let _ = is_outermost;
        if let Some(optimized) = optimized {
            read.optimized.insert(frame.into(), optimized);
        }
    }

    /// Forgets that the stretch below `above` was read, if it was.
    pub(crate) fn forget_crossing(&mut self, above: PhysicalFrame) {
        let read = self.stack.read_stretches.remove(&above.into());
        #[cfg(any(test, debug_assertions))]
        if let Some(last) = read.as_ref().and_then(|read| read.last) {
            let its_frames = FromOutermost::from(last)..above.into();
            let scopes: Vec<_> = (self.stack.on_no_object.range(its_frames))
                .copied()
                .collect();
            for scope in scopes {
                self.stack.on_no_object.remove(&scope);
            }
        }
        drop(read);
    }

    /// The frame of optimized code whose own header is `frame`, where it stands
    /// and was read.
    fn read_frame(&self, frame: PhysicalFrame) -> Option<&ReadFrame> {
        let frame = FromOutermost::from(frame);
        self.read_stretch_of(frame)?.optimized.get(&frame)
    }

    /// What was read of the stretch a frame at `frame` is one of, if it is of
    /// any: that below the next frame of the interpreter above it. The frame a
    /// stretch was entered at may be the one another stands below.
    #[inline]
    fn read_stretch_of(&self, frame: FromOutermost) -> Option<&ReadStretch> {
        if self.stack.read_stretches.is_empty() {
            return None;
        }
        let above = (Bound::Excluded(frame), Bound::Unbounded);
        let (_, read) = self.stack.read_stretches.range(above).next()?;
        Some(read)
    }

    /// What a cursor at the scope `running` stands at.
    pub(super) fn standing_scope(&self, running: RunningScope) -> Scope<'gc> {
        if self.read_frame(running.frame()).is_some() {
            return Scope::Compiled(running);
        }
        debug_assert!(
            running.is_own(),
            "internal: whoever keeps the name of an inlined scope is told of its frame's rebuilding"
        );
        Scope::Standing(self.activation_handle(running.frame().offset()))
    }

    /// What a cursor stands at that came to `frame` from its callee.
    pub(super) fn innermost_scope_of(&self, frame: PhysicalFrame) -> Scope<'gc> {
        match self.read_frame(frame).map(|read| read.scopes[0].0) {
            Some(innermost) => Scope::Compiled(RunningScope::inlined(frame, innermost)),
            None => Scope::Standing(self.activation_handle(frame.offset())),
        }
    }

    /// The activation of `running` where the run loop pushed its frame and it
    /// is the frame's own body.
    pub(super) fn pushed_scope(&self, running: RunningScope) -> Option<ActivationReference> {
        let read = self
            .read_frame(running.frame())
            .filter(|_| running.is_own())?;
        read.pushed
    }

    /// What a cursor stands at below `running`, one that machine code sent
    /// from.
    pub(super) fn scope_below(&self, running: RunningScope) -> Scope<'gc> {
        let frame = running.frame();
        let Some(read) = self.read_frame(frame) else {
            unreachable!("internal: a cursor stands at a scope that was read");
        };
        let mut scopes = (read.scopes.iter()).skip_while(|(number, _)| *number != running.number());
        if let Some((number, _)) = scopes.nth(1) {
            return Scope::Compiled(RunningScope::inlined(frame, *number));
        }
        self.check_frame_below_is_read(frame);
        let Some(caller) = self.stack.caller(frame.offset()) else {
            unreachable!("internal: machine code pushed the frame for a caller");
        };
        self.innermost_scope_of(PhysicalFrame::of_header(caller))
    }

    /// The header of `running`, one that was read.
    pub(crate) fn header_of_scope(&self, running: RunningScope) -> ActivationReference {
        let read = self.read_frame(running.frame());
        let Some(header) = read.and_then(|read| read.header_of(running.number())) else {
            unreachable!("internal: a cursor stands at a scope that was read");
        };
        self.machine_activation_at(header)
    }

    /// The scope that `frame`'s activation is, where it is on the stack: of a
    /// frame of optimized code that stands, one that was read.
    pub(crate) fn running_scope(&self, frame: FrameReference<'gc>) -> Option<RunningScope> {
        let header = self.married_physical_frame(frame)?;
        let from = FromOutermost::from(header);
        let inlined = (self.read_stretch_of(from))
            .and_then(|read| read.optimized.range(..=from).next_back())
            .and_then(|(_, read)| {
                let (own, scopes) = read.scopes.split_last()?;
                let (number, _) = scopes.iter().find(|(_, place)| *place == header)?;
                Some(RunningScope::inlined(own.1, *number))
            });
        Some(inlined.unwrap_or(RunningScope::own_of(header)))
    }

    /// Notes that the header of `scope`, one of a stretch that is read, names no
    /// receiver or no block it runs, for `check_runs_on_objects`.
    pub(crate) fn note_runs_on_no_object(&mut self, scope: PhysicalFrame) {
        #[cfg(any(test, debug_assertions))]
        self.stack.on_no_object.insert(scope.into());
        let _ = scope;
    }

    /// What a cursor stands at that came from `activation` to the compiled frame
    /// that called it.
    #[cold]
    #[inline(never)]
    pub(super) fn innermost_standing_below(&self, activation: ActivationReference) -> Scope<'gc> {
        let above = Heap::physical_frame_of(activation);
        let read = self.stack.read_stretches.get(&above.into());
        let Some(topmost) = read.and_then(|read| read.topmost) else {
            unreachable!(
                "internal: whoever walks into compiled frames that stand has them read first"
            );
        };
        self.innermost_scope_of(topmost)
    }

    /// A debug build's check that the frame below `frame`, one that
    /// machine code called, was read where it stands.
    #[inline(always)]
    pub(super) fn check_frame_below_is_read(&self, frame: PhysicalFrame) {
        #[cfg(debug_assertions)]
        {
            let mut above = (self.stack.read_stretches).range(FromOutermost::from(frame)..);
            assert!(
                !(above.next()).is_some_and(|(_, each)| !each.complete && each.last == Some(frame)),
                "internal: whoever walks down compiled frames that stand has the next read first"
            );
        }
        let _ = frame;
    }

    /// Where the header of `frame` holds the object of its scope.
    pub(crate) fn object_word_of(frame: PhysicalFrame) -> StackPosition {
        StackPosition::of_words(frame.offset() as usize + frame_header::REIFIED)
    }

    /// Where the header of `frame` names its current class.
    pub(crate) fn class_word_of(frame: PhysicalFrame) -> StackPosition {
        StackPosition::of_words(frame.offset() as usize + frame_header::CURRENT_CLASS)
    }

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
    /// interpreter, the outermost first, until `forget_standing_below`.
    pub(crate) fn stand_below(&mut self, stretches: Vec<StandingFrames>) {
        for frames in &stretches {
            frames.drop_unneeded(&mut self.stack);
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
        let word = self
            .stack
            .frames
            .committed_word(frame.offset() as usize + frame_header::FLAGS);
        FrameFlags::of_word(Word::from_bits(word)).retains_registers
    }

    /// Whether `frame`, one of a block machine code runs, counts against the
    /// depth limit, as its prologue noted.
    pub(crate) fn walked_counts(&self, frame: PhysicalFrame) -> bool {
        let place = frame.offset() as usize + frame_header::FLAGS;
        FrameFlags::of_word(Word::from_bits(self.stack.frames.committed_word(place))).counted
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
