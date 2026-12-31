//! The compiled frames that stand below frames of the interpreter, as a walk of
//! the stack reads them (`jit::held`): from what their code's description says
//! and what is kept of them, nothing written into them. A frame of optimized
//! code has scopes that are nowhere else than there.

use super::standing::KeptOfScopes;
use super::walk::{FromOutermost, PhysicalFrame, Place, RunningScope, Scope, StackPosition};
use super::{
    ActivationReference, ApplicationIndex, ClassReference, CodeId, DispatchId, FrameFields,
    FrameReference, Heap, ObjectReference, Value, Word, frame_field, frame_header, frames,
};
use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CodeKind, CompiledCode, UnwindMarker};
use crate::interpreter::inline_cache::FeedbackBase;
use crate::jit::materialize::{Described, ScopeAt};
use crate::jit::optimizing::description::{DescribedPlace, FrameSlot, RawSlot};
use crate::types::{ActivationKind, FrameKind};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::rc::Rc;

/// The frames of a held stretch that are read (`jit::held::make_readable`):
/// what a cursor needs to go from the interpreter's frame above into them, and
/// what it finds there.
#[derive(Default)]
pub(crate) struct ReadStretch {
    /// The topmost; `None` while only frames further down are read.
    topmost: Option<PhysicalFrame>,
    /// Those of baseline code whose caller is not read, so that their caller
    /// word says nothing yet.
    #[cfg(debug_assertions)]
    unlinked: std::collections::BTreeSet<FromOutermost>,
    /// Every one of baseline code.
    #[cfg(debug_assertions)]
    baseline: std::collections::BTreeSet<FromOutermost>,
    /// Those of optimized code. One of baseline code is read as the
    /// interpreter's, whose header it has.
    optimized: BTreeMap<FromOutermost, ReadFrame>,
}

/// A frame of optimized code that is read: nothing is written into it.
pub(crate) struct ReadFrame {
    /// Where its register 0 lies.
    pub(crate) registers: StackPosition,
    /// What its code says of it where it waits.
    pub(crate) described: Rc<Described>,
    /// The current classes of its scopes, by their numbers, as words that are
    /// current until the next collection.
    pub(crate) classes: Vec<(u16, u64)>,
    /// What is kept of it beside that, where it is to leave its code.
    pub(crate) kept: Option<Rc<RefCell<KeptOfScopes>>>,
    /// Its activation where the run loop pushed it, whose header says whom it
    /// returns to.
    pub(crate) pushed: Option<ActivationReference>,
    /// The frame it returns to; `None` until that one is read, and for the
    /// one the run loop pushed.
    pub(crate) below: Option<PhysicalFrame>,
}

impl<'gc> Heap<'gc> {
    /// Has cursors read `frame`, one of the stretch below `above`, the
    /// interpreter's frame: `optimized` says what it is where it runs optimized
    /// code. Whom it returns to is said by `link_read`, unless it is the
    /// outermost.
    pub(crate) fn note_read(
        &mut self,
        above: PhysicalFrame,
        frame: PhysicalFrame,
        is_outermost: bool,
        optimized: Option<ReadFrame>,
    ) {
        let read = self.stack.read_stretches.entry(above.into()).or_default();
        #[cfg(debug_assertions)]
        if optimized.is_none() {
            read.baseline.insert(frame.into());
            if !is_outermost {
                read.unlinked.insert(frame.into());
            }
        }
        let _ = is_outermost;
        if let Some(optimized) = optimized {
            read.optimized.insert(frame.into(), optimized);
        }
    }

    /// Has a cursor go on from `above`, the interpreter's frame, into `topmost`,
    /// one that was read of the stretch below it.
    pub(crate) fn cross_into(&mut self, above: PhysicalFrame, topmost: PhysicalFrame) {
        let read = self.stack.read_stretches.entry(above.into()).or_default();
        read.topmost = Some(topmost);
    }

    /// Says that `callee`, one read of the stretch below `above`, whose
    /// arguments begin at `start`, returns to `caller`: in the caller word of
    /// one of baseline code, which is read as the interpreter's.
    pub(crate) fn link_read(
        &mut self,
        above: PhysicalFrame,
        (callee, start): (PhysicalFrame, StackPosition),
        caller: PhysicalFrame,
    ) {
        let read = self.stack.read_stretches.get_mut(&above.into());
        let optimized = read.and_then(|read| {
            #[cfg(debug_assertions)]
            read.unlinked.remove(&callee.into());
            read.optimized.get_mut(&callee.into())
        });
        match optimized {
            Some(read) => read.below = Some(caller),
            None => self.link_standing(callee, start, caller),
        }
    }

    /// Has whoever reads `frame`, one read of the stretch below `above`, find
    /// what is `kept` of it.
    pub(crate) fn read_with(
        &mut self,
        above: PhysicalFrame,
        frame: PhysicalFrame,
        kept: &Rc<RefCell<KeptOfScopes>>,
    ) {
        let read = (self.stack.read_stretches.get_mut(&above.into()))
            .and_then(|read| read.optimized.get_mut(&frame.into()));
        if let Some(read) = read {
            read.kept = Some(Rc::clone(kept));
        }
    }

    /// Forgets that the stretch below `above` was read, if it was.
    pub(crate) fn forget_crossing(&mut self, above: PhysicalFrame) {
        self.stack.read_stretches.remove(&above.into());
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
        #[cfg(debug_assertions)]
        self.check_is_read(running.frame());
        Scope::Standing(self.activation_handle(running.frame().offset()))
    }

    /// That `frame` is one of the interpreter's, or one of baseline code that was
    /// read: a frame that machine code called, and nobody read, has only part of a
    /// header, or none.
    #[cfg(debug_assertions)]
    fn check_is_read(&self, frame: PhysicalFrame) {
        let from = FromOutermost::from(frame);
        let place = frame.offset() as usize + frame_header::RETURN_ADDRESS;
        assert!(
            self.stack.frames.committed_word(place) == frame_header::NO_RETURN_ADDRESS
                || (self.read_stretch_of(from)).is_some_and(|read| read.baseline.contains(&from)),
            "internal: whoever keeps the name of a frame that stands has it read again first"
        );
    }

    /// What a cursor stands at that came to `frame` from its callee.
    pub(super) fn innermost_scope_of(&self, frame: PhysicalFrame) -> Scope<'gc> {
        let read = self.read_frame(frame);
        match read.and_then(|read| read.described.scopes().next()) {
            Some(innermost) => Scope::Compiled(RunningScope::inlined(frame, innermost.number())),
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
        let read = self.known_frame(running.frame());
        let mut scopes = read.described.scopes().map(|scope| scope.number());
        let _ = scopes.find(|number| *number == running.number());
        if let Some(caller) = scopes.next() {
            return Scope::Compiled(RunningScope::inlined(running.frame(), caller));
        }
        let Some(caller) = read.below else {
            unreachable!(
                "internal: whoever walks down compiled frames that stand has the next read first"
            );
        };
        self.innermost_scope_of(caller)
    }

    /// Whether `activation`'s header says what it is: not where its frame is one
    /// of optimized code that was read where it stands, but for what the run
    /// loop wrote there of one it pushed.
    #[cfg(debug_assertions)]
    pub(super) fn has_a_header(&self, activation: ActivationReference) -> bool {
        let read = self.read_frame(PhysicalFrame::of_header(activation.offset));
        read.is_none_or(|read| read.pushed.is_some())
    }

    /// `read_frame` of one a cursor stands at.
    fn known_frame(&self, frame: PhysicalFrame) -> &ReadFrame {
        let Some(read) = self.read_frame(frame) else {
            unreachable!("internal: a cursor stands at a scope that was read");
        };
        read
    }

    /// What `running`, a scope of optimized code that was read, is.
    pub(crate) fn read_scope(&self, running: RunningScope) -> ReadScope<'_, 'gc> {
        let frame = self.known_frame(running.frame());
        ReadScope {
            heap: self,
            running,
            frame,
            scope: frame.described.scope(running.number()),
        }
    }

    /// The current classes of the scopes of `frame`, by their numbers; none of
    /// one that is no frame of optimized code that was read.
    pub(crate) fn read_classes(&self, frame: PhysicalFrame) -> Vec<(u16, u64)> {
        (self.read_frame(frame)).map_or_else(Vec::new, |read| read.classes.clone())
    }

    /// Whether `frame`, one that was read, holds the current class of its own
    /// body.
    pub(crate) fn holds_its_class(&self, frame: PhysicalFrame) -> bool {
        (self.read_frame(frame))
            .is_none_or(|read| read.described.installed.layout.kept.hold_the_class())
    }

    /// The guard and the entered level the interpreter's push of `running`, one
    /// that was read, would record (`pushed_header`).
    pub(crate) fn read_guard(&self, running: RunningScope) -> (DispatchId, ApplicationIndex) {
        let read = self.read_scope(running);
        let level = (read.current_class())
            .and_then(|class| self.class_application_index(class))
            .unwrap_or(ApplicationIndex::UNREGISTERED);
        // Nothing the code made no object of has slots.
        let guard = match read.held_receiver() {
            ReadRegister::Value(receiver) if self.receiver_has_level(receiver, level) => {
                self.dispatch_id(receiver)
            }
            _ => DispatchId::NONE,
        };
        (guard, level)
    }

    /// The word that names `frame`.
    pub(crate) fn frame_word(&self, frame: FrameReference<'gc>) -> u64 {
        Word::with_object_offset(frame.offset).bits()
    }

    /// Makes the frame object of `running`, one that was read and has none, whose
    /// receiver is `receiver` and which runs `closure`, if it runs a block: named
    /// from here on by whoever keeps it (`KeptOfScopes`).
    pub(crate) fn reify_read_scope(
        &mut self,
        running: RunningScope,
        receiver: Value<'gc>,
        closure: Option<ObjectReference<'gc>>,
    ) -> FrameReference<'gc> {
        let read = self.read_scope(running);
        let scope = read.scope;
        let code = read.code_id();
        let kind = read.kind_running(closure);
        let home = match kind {
            ActivationKind::Closure(closure) => self.closure_home(closure),
            _ => None,
        };
        // As `reify` counts them.
        let register_count = if read.retains() {
            usize::from(scope.code().argument_count) + scope.code().registers_above_header()
        } else {
            0
        };
        let fields = FrameFields {
            sender: None,
            home,
            receiver,
            current_class: read.current_class(),
            program_counter: read.program_counter() as usize,
            code: Some(code),
            kind: self.frame_kind_of_activation(kind, code),
            uncontinuable: false,
        };
        let start = read.position();
        let distance = if running.is_own() {
            0
        } else {
            let past = running.frame().header().register_at(start);
            past.expect("internal: an inlined scope's registers begin past the own body's")
        };
        let object = self.allocate_frame(fields, &[], register_count);
        self.marry(object, start, distance);
        object
    }

    /// Names the frame object `object` in the header of the frame of its scope,
    /// which was just written and whose register 0 lies at `registers`: from
    /// here on that frame is its activation, as any of the interpreter's.
    pub(crate) fn give_object_back(
        &mut self,
        header: PhysicalFrame,
        registers: StackPosition,
        object: u64,
    ) {
        let object = Word::from_bits(object);
        self.set_walked_word_of_header(header, frame_header::REIFIED, object);
        let Some(object) = object.object_offset() else {
            unreachable!("internal: what is kept of a scope that has an object is the object");
        };
        let object = self.frame_handle(object);
        if self.is_inlined(object) {
            self.marry(object, registers, 0);
        }
    }

    /// Has the scope whose object is `object` and which runs `code` keep its
    /// registers apart: each of `registers`, by its number, with the word it holds.
    pub(crate) fn keep_scope_apart(
        &mut self,
        object: FrameReference<'gc>,
        code: &CompiledCode,
        registers: &[(u16, u64)],
    ) {
        let count = usize::from(code.argument_count) + code.registers_above_header();
        self.keep_registers_apart(object, count, registers);
    }

    /// Leaves to the blocks that name them those registers of the scope kept
    /// apart in `object` that only they may still read where it stands, as a
    /// suspension does.
    pub(crate) fn leave_scope_apart_to_blocks(
        &mut self,
        object: FrameReference<'gc>,
        code: &Rc<CompiledCode>,
        (program_counter, asked): (u32, Asked),
    ) {
        self.keep_registers_asked(code, &[(program_counter, asked)]);
        let shared = (self.registers_answered(code, program_counter, asked).shared).clone();
        let super::Married::Row(row) = self.married(object) else {
            unreachable!("internal: a scope kept apart has a row");
        };
        self.suspensions.leave_to_blocks(row, shared);
    }

    /// What a scope that was set apart runs on and holds, whose object the word
    /// `object` names, and makes it one whose registers lie on the stack
    /// again, where whoever asks writes them.
    pub(crate) fn take_scope_apart(&mut self, object: u64) -> TakenScope {
        let Some(object) = Word::from_bits(object).object_offset() else {
            unreachable!("internal: what is kept of a scope that has an object is the object");
        };
        let object = self.frame_handle(object);
        let word = |value: Value<'gc>| self.store(value).bits();
        let class = self.frame_current_class(object);
        let taken = TakenScope {
            receiver: word(self.frame_receiver(object)),
            class: class.map(|class| word(Value::object(class))),
            closure: match self.frame_kind(object) {
                FrameKind::Closure(closure) => Some(word(Value::object(closure))),
                _ => None,
            },
            registers: self.registers_apart(object),
        };
        self.end_apart(object);
        taken
    }

    /// Marries `frame` to the scope whose register 0 lies at `start`: to the
    /// own body of a frame, or to one inlined, `distance` past the header of
    /// the frame that stands for it (`Married::Standing`).
    pub(crate) fn marry(
        &mut self,
        frame: FrameReference<'gc>,
        start: StackPosition,
        distance: u32,
    ) {
        let word = super::standing_word(frames::stack_offset(start.words()), distance);
        self.frame_words_mut(frame)[frame_field::MARRIED] = word.bits();
    }

    /// The scope that `frame`'s activation is, where it is on the stack: of a
    /// frame of optimized code that stands, one that was read. One the code
    /// inlined is known by its object, which is kept with the frame.
    pub(crate) fn running_scope(&self, frame: FrameReference<'gc>) -> Option<RunningScope> {
        let header = self.physical_frame_of_frame(frame)?;
        let inlined = self.read_frame(header).and_then(|read| {
            let kept = read.kept.as_ref()?.borrow();
            let object = self.frame_word(frame);
            let (number, _) = kept.objects.iter().find(|(_, each)| *each == object)?;
            Some(RunningScope::inlined(header, *number))
        });
        debug_assert!(
            inlined.is_some() || !self.is_inlined(frame),
            "internal: whoever asks which scope an object is of has its frame read first"
        );
        Some(inlined.unwrap_or(RunningScope::own_of(header)))
    }

    /// What a cursor stands at that came from `activation` to the compiled frame
    /// that called it.
    #[cold]
    #[inline(never)]
    pub(super) fn innermost_standing_below(&self, activation: ActivationReference) -> Scope<'gc> {
        self.innermost_read_below(Heap::physical_frame_of(activation))
    }

    /// What a cursor stands at that came from the frame `above` to the compiled
    /// one that called it.
    pub(super) fn innermost_read_below(&self, above: PhysicalFrame) -> Scope<'gc> {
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
            let frame = FromOutermost::from(frame);
            assert!(
                !(self.read_stretch_of(frame)).is_some_and(|read| read.unlinked.contains(&frame)),
                "internal: whoever walks down compiled frames that stand has the next read first"
            );
        }
        let _ = frame;
    }
}

/// What a scope that was set apart runs on, and each register it needs, by its
/// number (`Heap::take_scope_apart`): words, current until the next collection.
pub(crate) struct TakenScope {
    pub(crate) receiver: u64,
    pub(crate) class: Option<u64>,
    pub(crate) closure: Option<u64>,
    pub(crate) registers: Vec<(u16, u64)>,
}

/// A scope of a frame of optimized code that stands, as the code's description
/// and what is kept of the frame say it is: what a cursor at it answers.
#[derive(Clone, Copy)]
pub(crate) struct ReadScope<'heap, 'gc> {
    heap: &'heap Heap<'gc>,
    running: RunningScope,
    frame: &'heap ReadFrame,
    scope: ScopeAt<'heap>,
}

impl<'gc> ReadScope<'_, 'gc> {
    /// Where its register 0 would lie of the interpreter's frame of it.
    pub(crate) fn position(self) -> StackPosition {
        (self.frame.registers).register(u32::from(self.scope.offset()))
    }

    /// Whether the depth limit counts it, as its frame's prologue noted for a
    /// block, the one kind of body that may be exempt.
    pub(crate) fn is_counted(self) -> bool {
        !self.running.is_own()
            || !self.runs_a_block()
            || self.heap.walked_counts(self.running.frame())
    }

    /// Its activation where the run loop pushed its frame and it is the frame's
    /// own body.
    pub(crate) fn pushed(self) -> Option<ActivationReference> {
        self.heap.pushed_scope(self.running)
    }

    pub(crate) fn code(self) -> Rc<CompiledCode> {
        Rc::clone(self.scope.code())
    }

    pub(crate) fn code_id(self) -> CodeId {
        let id = self.heap.minted_code_id(self.scope.code());
        id.expect("internal: whoever reads a frame names the bodies its scopes run")
    }

    pub(crate) fn program_counter(self) -> u32 {
        self.scope.said.program_counter
    }

    pub(crate) fn feedback_base(self) -> FeedbackBase {
        self.scope.feedback_base()
    }

    pub(crate) fn unwind_marker(self) -> Option<UnwindMarker> {
        self.scope.code().unwind_marker
    }

    /// What the word of `scope` among those kept of the frame that `listed`
    /// picks is.
    fn kept(self, listed: impl Fn(&KeptOfScopes) -> &Vec<(u16, u64)>) -> Option<u64> {
        let kept = self.frame.kept.as_ref()?.borrow();
        KeptOfScopes::found_for(listed(&kept), self.scope.number())
    }

    /// What lies at `place`. A word that names no value is a register the
    /// collector's pre-pass dropped.
    fn found_at(self, place: DescribedPlace) -> Found {
        match place {
            DescribedPlace::Tagged(slot) => {
                let slot = self.frame.registers.register(u32::from(slot.0));
                Found::Word(Word::from_bits(self.heap.walked_word(slot)))
            }
            DescribedPlace::Constant(bits) => Found::Word(Word::from_bits(bits)),
            DescribedPlace::Raw(slot) => {
                Found::Double(self.heap.walked_word(self.raw_position(slot)))
            }
            DescribedPlace::Virtual(number) => Found::Block(number),
            DescribedPlace::Register(_) | DescribedPlace::FloatRegister(_) => {
                unreachable!("internal: no value waits for a call in a machine register")
            }
        }
    }

    /// Where the raw word `slot` of its frame lies.
    fn raw_position(self, slot: RawSlot) -> StackPosition {
        let raw_area = self.frame.described.installed.layout.raw_start;
        let raw_area = self.frame.registers.register(raw_area);
        raw_area.register(u32::from(slot.0))
    }

    /// The number of `register` among those of its frame.
    pub(crate) fn number_in_frame(self, register: u16) -> u16 {
        self.scope.offset() + register
    }

    /// Whether what it runs on, its receiver and the block it runs, are
    /// objects: one that its code keeps as a raw `Float64`, or never made, is
    /// not, and whoever reads it asks first.
    pub(crate) fn runs_on_objects(self) -> bool {
        let said = self.scope.said;
        let is_object = |place| matches!(self.found_at(place), Found::Word(_));
        self.is_apart() || is_object(said.receiver) && said.runs.is_none_or(is_object)
    }

    fn object_at(self, place: DescribedPlace) -> Value<'gc> {
        let Found::Word(word) = self.found_at(place) else {
            unreachable!(
                "internal: whoever asks what a frame that stands runs on asks first whether it is \
                 made"
            );
        };
        self.heap.load(word)
    }

    /// Whether its frame was set apart: its object and what that one leads to
    /// are all there is of it then.
    pub(crate) fn is_apart(self) -> bool {
        (self.frame.kept.as_ref()).is_some_and(|kept| kept.borrow().is_apart)
    }

    /// Its frame object, where its frame was set apart.
    fn apart(self) -> Option<FrameReference<'gc>> {
        let object = self.is_apart().then(|| self.object())?;
        debug_assert!(object.is_some(), "internal: each scope set apart has one");
        object
    }

    /// Its receiver, or that the code made no object of it.
    pub(crate) fn held_receiver(self) -> ReadRegister<'gc> {
        if self.is_apart() {
            return ReadRegister::Value(self.receiver());
        }
        self.read_as(self.found_at(self.scope.said.receiver))
    }

    fn read_as(self, found: Found) -> ReadRegister<'gc> {
        match found {
            Found::Word(word) => ReadRegister::Value(self.heap.load(word)),
            Found::Double(bits) => ReadRegister::Double(bits),
            Found::Block(_) => ReadRegister::Block,
        }
    }

    /// The scope whose `MakeClosure` would have made the block it runs, where
    /// the code never made that one: one of the same frame.
    pub(crate) fn maker_of_unmade(self) -> Option<RunningScope> {
        if self.is_apart() {
            return None;
        }
        let Found::Block(number) = self.found_at(self.scope.said.runs?) else {
            return None;
        };
        let maker = self.frame.described.maker_of(number);
        Some(RunningScope::inlined(self.running.frame(), maker))
    }

    pub(crate) fn receiver(self) -> Value<'gc> {
        if let Some(object) = self.apart() {
            return self.heap.frame_receiver(object);
        }
        self.object_at(self.scope.said.receiver)
    }

    pub(crate) fn current_class(self) -> Option<ClassReference<'gc>> {
        if let Some(object) = self.apart() {
            return self.heap.frame_current_class(object);
        }
        let word = KeptOfScopes::found_for(&self.frame.classes, self.scope.number())?;
        self.heap.load(Word::from_bits(word)).as_object()
    }

    pub(crate) fn runs_a_block(self) -> bool {
        self.scope.code().kind == CodeKind::Block
    }

    /// The closure it runs, if it runs one.
    pub(crate) fn closure(self) -> Option<ObjectReference<'gc>> {
        if let Some(object) = self.apart() {
            return match self.heap.frame_kind(object) {
                FrameKind::Closure(closure) => Some(closure),
                _ => None,
            };
        }
        let runs = self.scope.said.runs?;
        self.object_at(runs).as_object()
    }

    pub(crate) fn kind(self) -> ActivationKind<'gc> {
        self.kind_running(self.closure())
    }

    /// What it is, which runs `closure` if it runs a block.
    fn kind_running(self, closure: Option<ObjectReference<'gc>>) -> ActivationKind<'gc> {
        if let Some(method) = self.scope.method() {
            return ActivationKind::Method(method.selector);
        }
        if let Some(closure) = closure {
            return ActivationKind::Closure(closure);
        }
        let Some(class) = self.current_class() else {
            unreachable!("internal: a body that is no method's and no block's is a class's");
        };
        match self.scope.code().kind {
            CodeKind::Method => ActivationKind::Factory(class),
            CodeKind::SuperclassClause => ActivationKind::SuperclassClause(class),
            CodeKind::Initializer => {
                // The prologue notes which of the three it is.
                let tag = self.heap.walked_flags(self.running.frame()).kind_tag;
                let Some(body) = super::initializer_body(tag) else {
                    unreachable!("internal: an initializer's frame says which it runs");
                };
                ActivationKind::Initializer(class, body)
            }
            CodeKind::Block => unreachable!("internal: a block's scope says what it runs"),
        }
    }

    /// Whether a block that names its registers by reference was made of it.
    pub(crate) fn retains(self) -> bool {
        if let Some(kept) = &self.frame.kept
            && kept.borrow().is_apart
        {
            return kept.borrow().retain.contains(&self.scope.number());
        }
        if self.running.is_own() {
            let reifies = self.frame.described.installed.reifies;
            return self.scope.said.retains
                || (reifies || self.frame.pushed.is_some())
                    && (self.heap.walked_flags(self.running.frame())).retains_registers;
        }
        self.scope.said.retains
    }

    /// The frame object made of it, if one was: while it stood, or before
    /// machine code took the frame over, which then has it in its header.
    pub(crate) fn object(self) -> Option<FrameReference<'gc>> {
        let in_header = self.running.is_own()
            && (self.frame.pushed.is_some() || self.frame.described.installed.reifies);
        let word = self.kept(|kept| &kept.objects).or_else(|| {
            in_header.then(|| {
                let header = self.running.frame();
                self.heap
                    .walked_word_of_header(header, frame_header::REIFIED)
                    .bits()
            })
        })?;
        let object = Word::from_bits(word).object_offset()?;
        Some(self.heap.frame_handle(object))
    }

    /// Where the code says `register` lies: one the scope needs, or one that a
    /// block it made may still read, in its own word. `None` for any other.
    fn described_place(self, register: u16) -> Option<DescribedPlace> {
        let said = self.scope.said;
        let found = (said.registers).binary_search_by_key(&register, |(number, _)| *number);
        found.ok().map(|index| said.registers[index].1).or_else(|| {
            let is_shared = said.shared.binary_search(&register).is_ok() && self.retains();
            is_shared.then_some(DescribedPlace::Tagged(FrameSlot(register)))
        })
    }

    /// What lies in `register` where the frame's own body needs it no more and
    /// it is an argument: the frame's sender stored it, in a slot of its own,
    /// and the code writes no argument, so that it is there until a collection
    /// drops it, as in the frame once that is the interpreter's
    /// (`jit::materialize`).
    pub(crate) fn argument_left(self, register: u16) -> Option<u64> {
        if !self.running.is_own() || register >= self.scope.code().argument_count {
            return None;
        }
        let slot = self.frame.registers.register(u32::from(register));
        let word = self.heap.walked_word(slot);
        (!Word::from_bits(word).is_dead_register()).then_some(word)
    }

    /// What a reader wrote into `register` while the frame stood.
    fn written(self, register: u16) -> Option<Word> {
        let kept = self.frame.kept.as_ref()?.borrow();
        let register = self.number_in_frame(register);
        KeptOfScopes::found_for(&kept.written, register).map(Word::from_bits)
    }

    /// Where `register` lies.
    pub(crate) fn place(self, register: u16) -> Place {
        if let Some(object) = self.apart() {
            let held = self.heap.frame_held(object, register);
            let field = held.and_then(|_| self.heap.register_field(object, register));
            return field.map_or(Place::Dead, Place::Field);
        }
        if let Some(written) = self.written(register) {
            return Place::Constant(written.bits());
        }
        let position = |slot: u16| self.frame.registers.register(u32::from(slot));
        match self.described_place(register) {
            None => Place::Dead,
            Some(DescribedPlace::Tagged(slot)) => Place::Tagged(position(slot.0)),
            Some(DescribedPlace::Constant(bits)) => Place::Constant(bits),
            Some(DescribedPlace::Virtual(number)) => Place::Virtual(number),
            Some(DescribedPlace::Raw(slot)) => Place::Raw(self.raw_position(slot)),
            Some(DescribedPlace::Register(_) | DescribedPlace::FloatRegister(_)) => {
                unreachable!("internal: no value waits for a call in a machine register")
            }
        }
    }

    /// What `register` holds, `None` for one the scope needs no more: a value,
    /// or that the code made no object of it.
    pub(crate) fn held(self, register: u16) -> Option<ReadRegister<'gc>> {
        if let Some(object) = self.apart() {
            return (self.heap.frame_held(object, register)).map(ReadRegister::Value);
        }
        let found = match self.written(register) {
            Some(written) => Found::Word(written),
            None => match self.described_place(register) {
                Some(place) => self.found_at(place),
                None => Found::Word(Word::from_bits(self.argument_left(register)?)),
            },
        };
        let is_dead = matches!(found, Found::Word(word) if word.is_dead_register());
        (!is_dead).then(|| self.read_as(found))
    }
}

/// What lies at a place of a frame of optimized code that stands.
#[derive(Clone, Copy)]
enum Found {
    Word(Word),
    /// The bits of a `Float64` the code made no object of.
    Double(u64),
    /// The point's block of this number, which the code never made.
    Block(u16),
}

/// What a register of a scope of optimized code that stands holds.
#[derive(Clone, Copy)]
pub(crate) enum ReadRegister<'gc> {
    Value(Value<'gc>),
    /// The bits of a `Float64` the code made no object of.
    Double(u64),
    /// A block the code never made.
    Block,
}

impl<'gc> ReadRegister<'gc> {
    /// The value, for whoever knows that it is one.
    pub(crate) fn made(self) -> Value<'gc> {
        match self {
            ReadRegister::Value(value) => value,
            ReadRegister::Double(_) | ReadRegister::Block => unreachable!(
                "internal: whoever reads a register of a frame that stands asks first whether its \
                 value is made"
            ),
        }
    }
}
