//! The one walk over a run's frames (`docs/design/execution.md`,
//! "Activations"): whoever reads a frame other than the running one
//! reaches it by a `ScopeCursor` -- the frames on the activation stack
//! first, then those suspended into their frame objects -- and asks the
//! cursor what the frame runs, where it stands and where a register lies.
//! Where two frames lie to one another, and to the position a run began
//! at, is decided here and in `heap.rs` alone, so that no reader compares
//! two stack offsets: which way the stack grows is no other file's
//! business (`tests/frame_walk_split.rs` holds that).
//!
//! `ScopeCursor::sender` steps to whom a scope returns to,
//! `ScopeCursor::below` and `Heap::standing_scopes` to what stands below
//! it on the stack. These stay direct, each about frames or words rather
//! than about what runs in them:
//!
//! - the collector's pass over the stack's words (`Heap::trace_stack`)
//!   and the slide of the feedback bases
//!   (`ActivationStack::slide_feedback_bases`);
//! - a frame's push and pop, suspension, resumption, reification and
//!   divorce, in `heap.rs`;
//! - the activations a frame that enters optimized code takes in
//!   (`Heap::fold_inlined_scopes`);
//! - an outer local's access, which goes to the captured frame and walks
//!   nothing (`interpreter/locals.rs`);
//! - the running activation, which the run loop holds
//!   (`Heap::top_activation`).

#[cfg(ns_jit)]
use super::read_scopes::{ReadRegister, ReadScope};
use super::{
    ActivationReference, ClassReference, CodeId, Continuation, FrameReference, Heap, NO_FRAME,
    ObjectReference, StoredRegisters, Suspension, Value, Word,
};
use crate::Symbol;
use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CompiledCode, UnwindMarker};
use crate::interpreter::FeedbackBase;
use crate::interpreter::instantiate::InitializerBody;
#[cfg(ns_jit)]
use crate::mixin::DispatchId;
use crate::types::{ActivationKind, NewspeakError};
use std::collections::HashMap;
use std::rc::Rc;

/// A position on the activation stack, in words from its outermost end:
/// where a frame begins, or the top. It has no order of its own to
/// compare by: `is_above` says which of two lies further from the
/// outermost end, and equality whether the top is back where it was.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct StackPosition(u32);

impl StackPosition {
    /// The outermost end: every frame of every run lies above it.
    pub(crate) const OUTERMOST: StackPosition = StackPosition(0);

    /// The position `words` from the outermost end.
    #[inline(always)]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the stack's reservation is addressed by the 32-bit offsets its handles hold"
    )]
    pub(super) fn of_words(words: usize) -> StackPosition {
        debug_assert!(u32::try_from(words).is_ok());
        StackPosition(words as u32)
    }

    /// How many words lie between the outermost end and the position.
    #[inline(always)]
    pub(super) fn words(self) -> usize {
        self.0 as usize
    }

    /// The position in words from the activation stack's outermost end, as
    /// the entry block hands it to machine code: the one way a position
    /// itself leaves the type as a bare number, `register_at` answering a register's
    /// number, which counts from a frame. Outside `heap` only `jit/mod.rs`
    /// may take it (`tests/frame_walk_split.rs`), and nothing may compare
    /// what it answers with another position's.
    pub(crate) fn as_machine_words(self) -> u64 {
        u64::from(self.0)
    }

    /// The position `as_machine_words` answered as `words`, read back from the
    /// entry block.
    #[cfg(ns_jit)]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the word was written from a position"
    )]
    pub(crate) fn of_machine_words(words: u64) -> StackPosition {
        debug_assert!(u32::try_from(words).is_ok());
        StackPosition(words as u32)
    }

    /// Where register `register` lies of the frame whose register 0 lies
    /// here.
    #[inline(always)]
    pub(crate) fn register(self, register: u32) -> StackPosition {
        StackPosition(self.0 + register)
    }

    /// The number of the register of the frame whose register 0 lies here
    /// that lies at `position`; `None` for one before the frame.
    #[cfg(ns_jit)]
    pub(crate) fn register_at(self, position: StackPosition) -> Option<u32> {
        position.0.checked_sub(self.0)
    }

    /// Where register 0 lies of the frame whose register `register` lies
    /// here; `None` where the stack does not reach that far.
    #[cfg(ns_jit)]
    #[inline(always)]
    pub(crate) fn base_of_register(self, register: u32) -> Option<StackPosition> {
        self.0.checked_sub(register).map(StackPosition)
    }

    /// The frame whose register 0 lies here and whose body takes
    /// `argument_count` arguments: they lie before its header.
    #[cfg(ns_jit)]
    #[inline(always)]
    pub(crate) fn header(self, argument_count: u16) -> PhysicalFrame {
        PhysicalFrame(StackPosition(self.0 + u32::from(argument_count)))
    }

    /// The one of the two that lies further from the outermost end.
    #[cfg(ns_jit)]
    pub(crate) fn furthest(self, other: StackPosition) -> StackPosition {
        if other.is_above(self) { other } else { self }
    }

    /// Whether the position lies further from the outermost end than
    /// `other`.
    #[inline(always)]
    pub(crate) fn is_above(self, other: StackPosition) -> bool {
        self.0 > other.0
    }
}

/// A position as a key: a map of what is known of frames has them in the
/// stack's order, the outermost first.
#[cfg(ns_jit)]
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct FromOutermost(u32);

#[cfg(ns_jit)]
impl FromOutermost {
    /// The outermost end, and past the innermost.
    pub(crate) const OUTERMOST: FromOutermost = FromOutermost(0);
    pub(crate) const INNERMOST: FromOutermost = FromOutermost(u32::MAX);

    /// The next further in.
    pub(crate) fn next(self) -> FromOutermost {
        FromOutermost(self.0 + 1)
    }
}

#[cfg(ns_jit)]
impl From<StackPosition> for FromOutermost {
    fn from(position: StackPosition) -> FromOutermost {
        FromOutermost(position.0)
    }
}

#[cfg(ns_jit)]
impl From<PhysicalFrame> for FromOutermost {
    fn from(frame: PhysicalFrame) -> FromOutermost {
        FromOutermost(frame.0.0)
    }
}

/// A frame on the stack, named by where its header lies: one or more
/// scopes. Unlike an `ActivationReference` it says nothing of the header's
/// words, so that it can name a frame machine code is still pushing, and
/// one that may be gone.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct PhysicalFrame(StackPosition);

impl PhysicalFrame {
    /// The frame whose header lies at the stack offset `header`.
    #[inline(always)]
    pub(super) fn of_header(header: u32) -> PhysicalFrame {
        PhysicalFrame(StackPosition(header))
    }

    /// The stack offset of the frame's header.
    #[inline(always)]
    pub(super) fn offset(self) -> u32 {
        self.0.0
    }

    /// Where the frame's register 0 lies, its body taking `argument_count`
    /// arguments.
    #[inline(always)]
    pub(crate) fn register_base(self, argument_count: u16) -> StackPosition {
        StackPosition(self.0.0 - u32::from(argument_count))
    }

    /// Where the frame's header begins.
    #[cfg(ns_jit)]
    #[inline(always)]
    pub(crate) fn header(self) -> StackPosition {
        self.0
    }

    /// Whether the frame lies further from the outermost end than
    /// `other`: it was pushed later, if both are live.
    #[inline(always)]
    pub(crate) fn is_above(self, other: PhysicalFrame) -> bool {
        self.0.is_above(other.0)
    }
}

/// Where a frame's register lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    dead_code,
    reason = "read by the tests alone: whoever reads a register of optimized code asks for its \
              value, not for its place"
)]
pub(crate) enum Place {
    /// In the tagged word at the position.
    Tagged(StackPosition),
    /// In the raw word at the position, a `Float64`'s bits.
    Raw(StackPosition),
    /// Nowhere: its value is always the word of these bits.
    Constant(u64),
    /// In the machine register of this number.
    Register(u8),
    /// In the float register of this number.
    FloatRegister(u8),
    /// Nowhere: its value is the object of this number that optimized code
    /// has not made.
    Virtual(u16),
    /// In the element of this number of the `Array` a row of the side table
    /// names for the activation: every register of a suspended one, and one
    /// that a running activation has apart.
    Field(usize),
    /// Nowhere: the frame needs it no more.
    Dead,
}

/// A scope that runs, named by the physical frame it runs in and its number in
/// the copy that frame runs, 0 for the frame's own body. A position alone names
/// none: the words of a frame of optimized code are its code's, which lays the
/// scopes it inlined as it likes.
///
/// The interpreter's frame of the frame's own body has the same name as the
/// compiled one, which is rebuilt where it stood. A scope it inlined becomes a
/// frame of its own then, whose name is another (`jit::held`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RunningScope {
    frame: PhysicalFrame,
    scope: u16,
}

impl RunningScope {
    /// The number of a frame's own body among its scopes.
    pub(crate) const OWN: u16 = 0;

    /// The scope of `activation`, a frame of the interpreter's.
    #[inline(always)]
    pub(crate) fn of_activation(activation: ActivationReference) -> RunningScope {
        RunningScope::own_of(Heap::physical_frame_of(activation))
    }

    /// The scope of the own body of `frame`.
    #[inline(always)]
    pub(crate) fn own_of(frame: PhysicalFrame) -> RunningScope {
        RunningScope {
            frame,
            scope: RunningScope::OWN,
        }
    }

    /// The scope numbered `scope` in the copy `frame` runs.
    #[cfg(ns_jit)]
    pub(crate) fn inlined(frame: PhysicalFrame, scope: u16) -> RunningScope {
        RunningScope { frame, scope }
    }

    /// The physical frame it runs in.
    #[inline(always)]
    pub(crate) fn frame(self) -> PhysicalFrame {
        self.frame
    }

    /// Its number in the copy the frame runs, greater than that of every scope
    /// it was inlined into.
    pub(crate) fn number(self) -> u16 {
        self.scope
    }

    /// Whether it is the frame's own body.
    pub(crate) fn is_own(self) -> bool {
        self.scope == RunningScope::OWN
    }
}

/// What a cursor stands at.
#[derive(Clone, Copy)]
pub(crate) enum Scope<'gc> {
    /// An activation on the stack: a frame of the interpreter's, or one of
    /// baseline code, which is the interpreter's word for word.
    Standing(ActivationReference),
    /// A scope of a frame of optimized code that stands (`jit::held`).
    #[cfg(ns_jit)]
    Compiled(RunningScope),
    /// An activation suspended into its frame object.
    Suspended(FrameReference<'gc>),
}

/// Where the words are that say what a scope runs and where it stands.
enum Where<'heap, 'gc> {
    /// In the header on the stack.
    Header(ActivationReference),
    /// Nowhere on the stack: its code's description says so.
    #[cfg(ns_jit)]
    Read(ReadScope<'heap, 'gc>),
    /// In the frame object of a suspended one.
    Object(FrameReference<'gc>),
    /// Never: it names the lifetime a build without a JIT has no use for.
    #[cfg(not(ns_jit))]
    #[expect(dead_code, reason = "it is only named")]
    Nowhere(
        std::convert::Infallible,
        std::marker::PhantomData<&'heap ()>,
    ),
}

/// What a scope was activated for: an `ActivationKind`, but of a block that it is
/// one, whose closure the compiled code of a scope that stands may never have
/// made.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ActivatedFor<'gc> {
    Method(Symbol),
    Block,
    TopLevel,
    Initializer(ClassReference<'gc>, InitializerBody),
    SuperclassClause(ClassReference<'gc>),
    Factory(ClassReference<'gc>),
}

/// The scope a block was made in, as whoever reads its variables outward meets
/// it.
#[derive(Clone, Copy)]
pub(crate) enum MadeIn<'gc> {
    /// One that runs or is suspended.
    Running(ScopeCursor<'gc>),
    /// One that has returned: what its frame object still says.
    Returned(FrameReference<'gc>),
}

impl<'gc> MadeIn<'gc> {
    /// The scope that `frame`, the captured frame of a block, is of.
    #[cfg(not(ns_jit))]
    pub(crate) fn of_frame(heap: &Heap<'gc>, frame: FrameReference<'gc>) -> MadeIn<'gc> {
        let running = ScopeCursor::of_running_frame(heap, frame);
        running.map_or(MadeIn::Returned(frame), MadeIn::Running)
    }

    /// The scope, for what a frame object says of one that returned as of one
    /// that runs: its kind and its class.
    pub(crate) fn scope(self) -> ScopeCursor<'gc> {
        match self {
            MadeIn::Running(scope) => scope,
            MadeIn::Returned(frame) => ScopeCursor::in_object(frame),
        }
    }

    /// The scope, while it runs.
    pub(crate) fn running(self) -> Option<ScopeCursor<'gc>> {
        match self {
            MadeIn::Running(scope) => Some(scope),
            MadeIn::Returned(_) => None,
        }
    }

    /// Its body; `None` where its frame object names none.
    pub(crate) fn code(self, heap: &Heap<'gc>) -> Option<Rc<CompiledCode>> {
        match self {
            MadeIn::Running(scope) => Some(scope.code(heap)),
            MadeIn::Returned(frame) => heap.frame_code(frame),
        }
    }

    /// Whether its registers can be read (`Heap::frame_registers_kept`).
    pub(crate) fn keeps_registers(self, heap: &Heap<'gc>) -> bool {
        match self {
            MadeIn::Running(_) => true,
            MadeIn::Returned(frame) => heap.frame_registers_kept(frame),
        }
    }
}

/// A scope of a run -- a method's, a block's, an initializer's activation
/// -- as a walk from the top of the stack towards the run's base meets it:
/// those on the stack first, then, past a frame whose sender is suspended
/// (`Continuation::ReturnToSuspended`), those that live in frame objects,
/// each naming its sender. A cursor reads and reifies nothing until it is
/// asked, and is as short-lived as the handle it holds.
#[derive(Clone, Copy)]
pub(crate) struct ScopeCursor<'gc> {
    scope: Scope<'gc>,
    /// Whether the scope is known to wait for a callee that delivers its
    /// value to it (`Continuation::Deliver`): the walk came from that
    /// callee. False where it did not, which never calls dead what the
    /// scope still needs (`ActivationStack::asks`).
    callee_delivers: bool,
}

impl<'gc> ScopeCursor<'gc> {
    /// The scope on top of the stack; `None` when nothing runs.
    pub(crate) fn innermost(heap: &Heap<'gc>) -> Option<ScopeCursor<'gc>> {
        heap.top_activation().map(ScopeCursor::standing)
    }

    /// The scope of `activation`.
    #[inline(always)]
    pub(crate) fn standing(activation: ActivationReference) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope: Scope::Standing(activation),
            callee_delivers: false,
        }
    }

    /// The scope `frame` holds, which is married to no activation: it is
    /// suspended, or has returned and answers what its frame object still
    /// says.
    #[inline(always)]
    pub(crate) fn in_object(frame: FrameReference<'gc>) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope: Scope::Suspended(frame),
            callee_delivers: false,
        }
    }

    /// The running scope of `frame`: the activation it is married to, or
    /// the frame itself while it is suspended. `None` once its activation
    /// has returned.
    pub(crate) fn of_running_frame(
        heap: &Heap<'gc>,
        frame: FrameReference<'gc>,
    ) -> Option<ScopeCursor<'gc>> {
        match heap.running_scope(frame) {
            Some(running) => Some(ScopeCursor::running(heap, running)),
            None => heap
                .frame_is_suspended(frame)
                .then(|| ScopeCursor::in_object(frame)),
        }
    }

    /// The innermost scope of `frame`, a compiled one that stands on top of the
    /// stack and was read (`jit::held::with_those_on_top`): its header says
    /// nothing where it is of optimized code.
    #[cfg(ns_jit)]
    pub(crate) fn innermost_of(heap: &Heap<'gc>, frame: PhysicalFrame) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope: heap.innermost_scope_of(frame),
            callee_delivers: false,
        }
    }

    /// The innermost scope of the frame that machine code called `above` from,
    /// which was read and whose activation may have ended.
    #[cfg(all(test, ns_jit, debug_assertions))]
    pub(crate) fn innermost_below(heap: &Heap<'gc>, above: PhysicalFrame) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope: heap.innermost_read_below(above),
            callee_delivers: true,
        }
    }

    /// The scope `running` names, which runs.
    pub(crate) fn running(heap: &Heap<'gc>, running: RunningScope) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope: heap.standing_scope(running),
            callee_delivers: false,
        }
    }

    /// The name of the scope the cursor stands at; `None` for a suspended one.
    #[inline(always)]
    pub(crate) fn name(self) -> Option<RunningScope> {
        self.named().ok()
    }

    /// The name of the scope the cursor stands at, or, of a suspended one, the
    /// frame object it lives in.
    #[inline(always)]
    pub(crate) fn named(self) -> Result<RunningScope, FrameReference<'gc>> {
        match self.scope {
            Scope::Standing(activation) => Ok(RunningScope::of_activation(activation)),
            #[cfg(ns_jit)]
            Scope::Compiled(running) => Ok(running),
            Scope::Suspended(frame) => Err(frame),
        }
    }

    /// A cursor at `scope`, which machine code sent from: nothing but a send's
    /// value comes back to that.
    #[cfg(ns_jit)]
    #[inline(always)]
    fn awaiting(scope: Scope<'gc>) -> ScopeCursor<'gc> {
        ScopeCursor {
            scope,
            callee_delivers: true,
        }
    }

    /// Where what the scope runs is read.
    #[inline(always)]
    fn found_at<'heap>(self, heap: &'heap Heap<'gc>) -> Where<'heap, 'gc> {
        #[cfg(not(ns_jit))]
        let _ = heap;
        match self.scope {
            Scope::Standing(activation) => Where::Header(activation),
            #[cfg(ns_jit)]
            Scope::Compiled(running) => Where::Read(heap.read_scope(running)),
            Scope::Suspended(frame) => Where::Object(frame),
        }
    }

    /// What the cursor stands at.
    #[inline(always)]
    pub(crate) fn scope(self) -> Scope<'gc> {
        self.scope
    }

    /// The activation the cursor stands at; `None` for a suspended one, and
    /// for a scope of optimized code that stands, which is none the
    /// interpreter could go on with.
    #[inline(always)]
    pub(crate) fn activation(self) -> Option<ActivationReference> {
        match self.scope {
            Scope::Standing(activation) => Some(activation),
            #[cfg(ns_jit)]
            Scope::Compiled(_) => None,
            Scope::Suspended(_) => None,
        }
    }

    /// The scope this one returns to: the suspended sender of a standing
    /// one that has one, else the one below it on the stack; a suspended
    /// one's sender frame. `None` for the run's base when it is suspended,
    /// and at the bottom of the stack.
    ///
    /// Inline into every walk: out of line, it answered the next step
    /// through memory, written as a tag and a word and read back as one
    /// wide load, a store-forwarding stall on every step of a handler's
    /// search (`builtins::activation`'s `next_active_handler`).
    #[inline(always)]
    pub(crate) fn sender(self, heap: &Heap<'gc>) -> Option<ScopeCursor<'gc>> {
        let activation = match self.scope {
            Scope::Standing(activation) => activation,
            #[cfg(ns_jit)]
            Scope::Compiled(running) => match heap.scope_below(running) {
                Ok(scope) => return Some(ScopeCursor::awaiting(scope)),
                Err(pushed) => pushed,
            },
            Scope::Suspended(frame) => {
                return heap.frame_sender(frame).map(|sender| ScopeCursor {
                    scope: Scope::Suspended(sender),
                    callee_delivers: matches!(
                        heap.frame_suspended_continuation(frame),
                        Some(Continuation::Deliver)
                    ),
                });
            }
        };
        match heap.activation_suspended_sender(activation) {
            Some(sender) => Some(ScopeCursor {
                scope: Scope::Suspended(sender),
                callee_delivers: heap.delivers_to_suspended(activation),
            }),
            None => ScopeCursor::standing(activation).below(heap),
        }
    }

    /// The scope below this one on the stack, whether or not this one
    /// returns to it: a resumed activation whose sender is suspended stands
    /// above the activations below the suspending run's floor, which
    /// `sender` never meets from it. The sender for every other, since a
    /// callee -- a method, a block a leaf activated, an `ensure:` block the
    /// unwinder runs -- is always pushed above the activation it answers
    /// to. `None` at the bottom of the stack, and for a suspended scope,
    /// which lies nowhere on it.
    #[inline(always)]
    pub(crate) fn below(self, heap: &Heap<'gc>) -> Option<ScopeCursor<'gc>> {
        let activation = match self.scope {
            Scope::Standing(activation) => activation,
            #[cfg(ns_jit)]
            Scope::Compiled(running) => match heap.scope_below(running) {
                Ok(scope) => return Some(ScopeCursor::awaiting(scope)),
                Err(pushed) => pushed,
            },
            Scope::Suspended(_) => return None,
        };
        heap.check_activation(activation);
        #[cfg(ns_jit)]
        if heap.returns_into_standing(activation) {
            return Some(ScopeCursor::awaiting(
                heap.innermost_standing_below(activation),
            ));
        }
        #[cfg(ns_jit)]
        heap.check_frame_below_is_read(Heap::physical_frame_of(activation));
        let below = heap.stack.walked_caller(activation.offset)?;
        Some(ScopeCursor {
            scope: heap.innermost_scope_of(PhysicalFrame::of_header(below)),
            // As the pre-pass decides it: no continuation at all, one that
            // is withheld included, and none that names a suspended sender.
            callee_delivers: (heap.stack)
                .walked_continuation(activation.offset)
                .is_none(),
        })
    }

    /// The activation of a scope a walk over the standing ones met
    /// (`Heap::standing_scopes`, `below`), for a reader that means the
    /// activation and not what the cursor answers of it.
    #[inline(always)]
    pub(crate) fn standing_activation(self) -> ActivationReference {
        self.activation().unwrap_or_else(|| {
            unreachable!("internal: a walk over the standing scopes meets no suspended one")
        })
    }

    /// Whether the scope stands at `floor` or above it on the stack
    /// (`Heap::lies_above`), which a suspended one does not.
    pub(crate) fn lies_above(self, heap: &Heap<'gc>, floor: StackPosition) -> bool {
        match self.scope {
            Scope::Standing(activation) => heap.lies_above(activation, floor),
            // No frame but one of the run's has its header past the floor.
            #[cfg(ns_jit)]
            Scope::Compiled(running) => !floor.is_above(running.frame.0),
            Scope::Suspended(_) => false,
        }
    }

    /// Its name, where it is a scope of optimized code that stands.
    #[cfg(ns_jit)]
    pub(crate) fn compiled(self) -> Option<RunningScope> {
        match self.scope {
            Scope::Compiled(running) => Some(running),
            _ => None,
        }
    }

    /// Where the scope begins on the stack (`Heap::position_of`), or would as
    /// the interpreter's frame; `None` for a suspended one.
    #[cfg(test)]
    pub(crate) fn position(self, heap: &Heap<'gc>) -> Option<StackPosition> {
        match self.found_at(heap) {
            Where::Header(activation) => Some(heap.position_of(activation)),
            #[cfg(ns_jit)]
            Where::Read(scope) => Some(scope.position()),
            Where::Object(_) => None,
        }
    }

    /// Whether the two stand at the same scope. A cursor held while its
    /// activation returned names none (`ActivationReference::names`).
    pub(crate) fn is_at(self, other: ScopeCursor<'gc>) -> bool {
        match (self.scope, other.scope) {
            (Scope::Standing(first), Scope::Standing(second)) => first.names(second),
            #[cfg(ns_jit)]
            (Scope::Compiled(first), Scope::Compiled(second)) => first == second,
            (Scope::Suspended(first), Scope::Suspended(second)) => first.same(second),
            _ => false,
        }
    }

    /// Whether this is the running scope of `frame`.
    pub(crate) fn is_scope_of(self, heap: &Heap<'gc>, frame: FrameReference<'gc>) -> bool {
        match self.scope {
            // `frame` may be one that stands in machine code, which has no
            // activation to compare with.
            Scope::Standing(activation) => heap.is_married_to(frame, activation),
            #[cfg(ns_jit)]
            Scope::Compiled(running) => heap.running_scope(frame) == Some(running),
            Scope::Suspended(suspended) => suspended.same(frame),
        }
    }

    /// The body the scope runs.
    pub(crate) fn code(self, heap: &Heap<'gc>) -> Rc<CompiledCode> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_code(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.code(),
            Where::Object(frame) => heap.frame_code(frame).unwrap_or_else(|| {
                unreachable!("internal: a suspended frame names its code, as its resumption needs")
            }),
        }
    }

    /// The instruction the scope stands at: the one it fetches next, or the
    /// send it waits on.
    pub(crate) fn program_counter(self, heap: &Heap<'gc>) -> u32 {
        let program_counter = match self.found_at(heap) {
            Where::Header(activation) => heap.activation_program_counter(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => return scope.program_counter(),
            Where::Object(frame) => heap.frame_stored_program_counter(frame),
        };
        u32::try_from(program_counter).expect("internal: a program counter fits its frame word")
    }

    /// The id of the body the scope runs.
    pub(crate) fn code_id(self, heap: &Heap<'gc>) -> CodeId {
        match self.found_at(heap) {
            Where::Header(activation) => heap.walked_code_id(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.code_id(),
            Where::Object(frame) => heap.frame_code_id_field(frame).unwrap_or_else(|| {
                unreachable!("internal: a suspended frame names its code, as its resumption needs")
            }),
        }
    }

    /// Where the scope's feedback begins; not assigned for a suspended one,
    /// whose resumption derives it again.
    pub(crate) fn feedback_base(self, heap: &Heap<'gc>) -> FeedbackBase {
        match self.found_at(heap) {
            Where::Header(activation) => heap.walked_feedback_base(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.feedback_base(),
            Where::Object(_) => FeedbackBase::NOT_ASSIGNED,
        }
    }

    /// The scope's receiver.
    pub(crate) fn receiver(self, heap: &Heap<'gc>) -> Value<'gc> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_receiver(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.receiver(),
            Where::Object(frame) => heap.frame_receiver(frame),
        }
    }

    /// The dispatch id of the scope's receiver, also where the code made no
    /// object of it.
    #[cfg(ns_jit)]
    pub(crate) fn receiver_dispatch_id(self, heap: &Heap<'gc>) -> DispatchId {
        let held = match self.found_at(heap) {
            Where::Read(scope) => scope.held_receiver(),
            _ => ReadRegister::Value(self.receiver(heap)),
        };
        match held {
            ReadRegister::Value(receiver) => heap.dispatch_id(receiver),
            ReadRegister::Double(_) => heap.float_dispatch_id(),
            ReadRegister::Block => {
                let closure = heap.builtin_class(crate::BuiltinClass::Closure);
                heap.class_dispatch_ids(closure).instances
            }
        }
    }

    /// What the scope was activated for.
    pub(crate) fn kind(self, heap: &Heap<'gc>) -> ActivationKind<'gc> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_kind(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.kind(),
            Where::Object(frame) => heap.frame_kind(frame).activation_kind(),
        }
    }

    /// What the scope's method was sent as, of one that runs a method.
    pub(crate) fn sent_selector(self, heap: &Heap<'gc>) -> Option<Symbol> {
        match self.activated_for(heap) {
            ActivatedFor::Method(selector) => Some(selector),
            _ => None,
        }
    }

    /// `kind`, but for the closure a block's scope runs: unlike `kind`, it may
    /// be asked of a scope whose block its compiled code never made
    /// (`jit::held::make_readable`).
    pub(crate) fn activated_for(self, heap: &Heap<'gc>) -> ActivatedFor<'gc> {
        if self.runs_a_block(heap) {
            return ActivatedFor::Block;
        }
        match self.kind(heap) {
            ActivationKind::Method(selector) => ActivatedFor::Method(selector),
            ActivationKind::Closure(_) => ActivatedFor::Block,
            ActivationKind::TopLevel => ActivatedFor::TopLevel,
            ActivationKind::Initializer(class, body) => ActivatedFor::Initializer(class, body),
            ActivationKind::SuperclassClause(class) => ActivatedFor::SuperclassClause(class),
            ActivationKind::Factory(class) => ActivatedFor::Factory(class),
        }
    }

    /// Whether the scope runs a block, whether or not that one is an object.
    pub(crate) fn runs_a_block(self, heap: &Heap<'gc>) -> bool {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_runs_a_block(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.runs_a_block(),
            Where::Object(_) => matches!(self.kind(heap), ActivationKind::Closure(_)),
        }
    }

    /// Whether the depth limit counts the scope: every one does but a block
    /// that runs above its maker as the control flow it stands for.
    pub(crate) fn is_counted(self, heap: &Heap<'gc>) -> bool {
        if !heap.may_hold_uncounted() {
            return true;
        }
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_is_counted(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.is_counted(),
            Where::Object(frame) => heap.suspended_is_counted(frame),
        }
    }

    /// Whether machine code stands at the scope or left it there.
    pub(crate) fn is_compiled(self, heap: &Heap<'gc>) -> bool {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_is_compiled(activation),
            #[cfg(ns_jit)]
            Where::Read(_) => true,
            Where::Object(_) => false,
        }
    }

    /// The class whose code the scope runs, if any.
    pub(crate) fn current_class(self, heap: &Heap<'gc>) -> Option<ClassReference<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_current_class(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.current_class(),
            Where::Object(frame) => heap.frame_current_class(frame),
        }
    }

    /// The frame the closure the scope runs captured; `None` for a scope
    /// that runs no closure.
    pub(crate) fn captured(self, heap: &Heap<'gc>) -> Option<FrameReference<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_captured(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => {
                (scope.closure()).and_then(|closure| heap.closure_captured_frame(closure))
            }
            Where::Object(frame) => heap.frame_captured(frame),
        }
    }

    /// The closure the scope runs; `None` for a scope that runs none.
    pub(crate) fn closure(self, heap: &Heap<'gc>) -> Option<ObjectReference<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_closure(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.closure(),
            Where::Object(frame) => heap.frame_closure(frame),
        }
    }

    /// The scope's frame object, if it has one.
    pub(crate) fn object(self, heap: &Heap<'gc>) -> Option<FrameReference<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_reified(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.object(),
            Where::Object(frame) => Some(frame),
        }
    }

    /// The scope's frame object: a standing one is reified on the first
    /// call and answers the same object on every later one, a suspended one
    /// lives in it.
    pub(crate) fn reified(self, heap: &mut Heap<'gc>) -> FrameReference<'gc> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.reify(activation),
            #[cfg(ns_jit)]
            Where::Read(_) => {
                unreachable!("internal: whoever has an object made of it keeps that one")
            }
            Where::Object(frame) => frame,
        }
    }

    /// Where `register` lies, `Place::Dead` for one the scope needs no more
    /// where it stands -- what the collector's pre-pass drops
    /// (`Heap::trace_stack`), whether it has yet or not.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "whoever reads a register of optimized code asks for its value, not for its \
                      place"
        )
    )]
    pub(crate) fn place(self, heap: &Heap<'gc>, register: u16) -> Place {
        let retaining = match self.found_at(heap) {
            Where::Header(activation) => {
                heap.stack.own(activation.offset).flags().retains_registers
            }
            #[cfg(ns_jit)]
            Where::Read(scope) => return scope.place(register),
            Where::Object(frame) => heap.suspended_retains_registers(frame),
        };
        let asked = heap.stack.asks(retaining, self.callee_delivers);
        if self.is_dead(heap, register, asked) {
            return Place::Dead;
        }
        match self.found_at(heap) {
            Where::Header(activation) => match heap.apart_place(activation, register) {
                Some((_, field)) => Place::Field(field),
                None => Place::Tagged(StackPosition::of_words(
                    heap.register_slot(activation.offset, register),
                )),
            },
            #[cfg(ns_jit)]
            Where::Read(_) => unreachable!("internal: it has answered already"),
            // A register the `Array` has no element for reads as nil
            // (`Heap::frame_local`).
            Where::Object(frame) => heap
                .register_field(frame, register)
                .map_or(Place::Constant(Word::NIL.bits()), Place::Field),
        }
    }

    /// Whether `asked` calls `register` dead where the scope stands.
    fn is_dead(self, heap: &Heap<'gc>, register: u16, asked: Asked) -> bool {
        heap.registers_needed_no_more(&self.code(heap), self.program_counter(heap), asked)
            .iter()
            .any(|range| range.contains(&register))
    }

    /// Register `register` of the scope, which the caller knows to hold a
    /// value.
    pub(crate) fn register(self, heap: &Heap<'gc>, register: u16) -> Value<'gc> {
        match self.found_at(heap) {
            Where::Header(activation) => heap
                .apart_local(activation, register)
                .unwrap_or_else(|| heap.activation_local(activation, register)),
            #[cfg(ns_jit)]
            Where::Read(scope) => match scope.held(register) {
                Some(held) => held.made(),
                None => unreachable!("internal: r{register} is read of a scope that dropped it"),
            },
            Where::Object(frame) => heap.frame_local(frame, register),
        }
    }

    /// Stores `value` in register `register` of the scope.
    pub(crate) fn set_register(self, heap: &mut Heap<'gc>, register: u16, value: Value<'gc>) {
        match self.found_at(heap) {
            Where::Header(activation) => {
                if !heap.set_apart_local(activation, register, value) {
                    heap.activation_set_local(activation, register, value);
                }
            }
            #[cfg(ns_jit)]
            Where::Read(_) => unreachable!("internal: what is written into it is kept beside it"),
            Where::Object(frame) => heap.frame_set_local(frame, register, value),
        }
    }

    /// Register `register` of the scope, `None` once it was dropped after
    /// its last read (`Heap::activation_held`, `Heap::frame_held`). A
    /// tainted one is the caller's to leave out, as `shown` does.
    pub(crate) fn held(self, heap: &Heap<'gc>, register: u16) -> Option<Value<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_held(activation, register),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.held(register).map(ReadRegister::made),
            Where::Object(frame) => heap.frame_held(frame, register),
        }
    }

    /// The object register `register` holds; `None` for an immediate, for one
    /// that was dropped, and where the code made no object of what it holds.
    #[cfg(ns_jit)]
    pub(crate) fn held_object(
        self,
        heap: &Heap<'gc>,
        register: u16,
    ) -> Option<ObjectReference<'gc>> {
        let held = match self.found_at(heap) {
            Where::Read(scope) => match scope.held(register)? {
                ReadRegister::Value(value) => value,
                ReadRegister::Double(_) | ReadRegister::Block => return None,
            },
            _ => self.held(heap, register)?,
        };
        held.as_object()
    }

    /// `held`, and `None` as well where the leftover analysis finds the
    /// register tainted, where the scope keeps nothing in it: what a
    /// debugger shows of a frame, every variable it wrote and never a word
    /// a callee or a popped frame left (`Heap::tainted_before`).
    pub(crate) fn shown(self, heap: &Heap<'gc>, register: u16) -> Option<Value<'gc>> {
        if self.is_dead(heap, register, Asked::Tainted) {
            return None;
        }
        self.held(heap, register)
    }

    /// Whether `shown` has something to answer, also where the code made no
    /// object of what the register holds.
    pub(crate) fn shows(self, heap: &Heap<'gc>, register: u16) -> bool {
        !self.is_dead(heap, register, Asked::Tainted) && self.holds(heap, register)
    }

    /// Whether `held` has something to answer, also where the code made no
    /// object of what the register holds.
    pub(crate) fn holds(self, heap: &Heap<'gc>, register: u16) -> bool {
        match self.found_at(heap) {
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.held(register).is_some(),
            _ => self.held(heap, register).is_some(),
        }
    }

    /// The unwind marker of the code the scope runs, if it carries one.
    /// Inline: the search for a handler and an unwind ask it of every scope
    /// they pass.
    #[inline(always)]
    pub(crate) fn unwind_marker(self, heap: &Heap<'gc>) -> Option<UnwindMarker> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_unwind_marker(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => scope.unwind_marker(),
            Where::Object(frame) => heap.frame_unwind_marker(frame),
        }
    }

    /// The VM error the scope is the `signal` of, if the unwinder pushed it
    /// to signal one (`Continuation::VmErrorSignalled`).
    pub(crate) fn signalled_vm_error(self, heap: &Heap<'gc>) -> Option<NewspeakError<'gc>> {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_signalled_vm_error(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => heap.activation_signalled_vm_error(scope.pushed()?),
            Where::Object(frame) => heap.frame_signalled_vm_error(frame),
        }
    }

    /// `signalled_vm_error` without cloning the error of a standing scope.
    pub(crate) fn signals_a_vm_error(self, heap: &Heap<'gc>) -> bool {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_signals_a_vm_error(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => {
                (scope.pushed()).is_some_and(|pushed| heap.activation_signals_a_vm_error(pushed))
            }
            Where::Object(frame) => heap.frame_signalled_vm_error(frame).is_some(),
        }
    }

    /// Whether the scope is the base of an expression the debugger
    /// evaluates (`Continuation::Evaluated`).
    pub(crate) fn is_evaluation_base(self, heap: &Heap<'gc>) -> bool {
        match self.found_at(heap) {
            Where::Header(activation) => heap.activation_is_evaluation_base(activation),
            #[cfg(ns_jit)]
            Where::Read(scope) => {
                (scope.pushed()).is_some_and(|pushed| heap.activation_is_evaluation_base(pushed))
            }
            Where::Object(frame) => heap.frame_is_evaluation_base(frame),
        }
    }
}

/// Without a JIT every scope on the stack is a frame of the interpreter's.
#[cfg(not(ns_jit))]
impl<'gc> Heap<'gc> {
    fn standing_scope(&self, running: RunningScope) -> Scope<'gc> {
        self.innermost_scope_of(running.frame())
    }

    fn innermost_scope_of(&self, frame: PhysicalFrame) -> Scope<'gc> {
        Scope::Standing(self.activation_handle(frame.0.0))
    }

    pub(crate) fn running_scope(&self, frame: FrameReference<'gc>) -> Option<RunningScope> {
        self.physical_frame_of_frame(frame)
            .map(RunningScope::own_of)
    }
}

impl<'gc> Heap<'gc> {
    /// Writes the caller word of `callee`, a compiled frame that stands, whose
    /// arguments begin at `start`: the scope that called it. Nothing takes the
    /// stack's top from the word, since a frame is written again before it is
    /// popped.
    #[cfg(ns_jit)]
    pub(crate) fn link_standing(
        &mut self,
        callee: PhysicalFrame,
        start: StackPosition,
        caller: PhysicalFrame,
    ) {
        let link = super::frames::caller_link_word(caller.offset(), start.words(), start.words());
        let place = callee.offset() as usize + super::frame_header::CALLER;
        self.stack.frames.set_committed_word(place, link.bits());
    }

    /// Every scope on the stack, innermost first, whatever run it belongs
    /// to and whether or not the one above returns to it
    /// (`ScopeCursor::below`; `ScopeCursor::sender` follows whom a scope
    /// returns to).
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn standing_scopes(&self) -> impl Iterator<Item = ScopeCursor<'gc>> {
        self.scopes_from(ScopeCursor::innermost(self))
    }

    /// `standing_scopes` from `topmost` on.
    pub(crate) fn scopes_from(
        &self,
        topmost: Option<ScopeCursor<'gc>>,
    ) -> impl Iterator<Item = ScopeCursor<'gc>> {
        std::iter::successors(topmost, |scope| scope.below(self))
    }

    /// The next frame above `frame`, one of these (`interpreters_frames`), on
    /// the stack: the one it sent to only where none that stands lies between
    /// them, which `jit::held::scope_above` decides. `None` for the innermost,
    /// and for one that is none of these.
    pub(crate) fn frame_above(&self, frame: PhysicalFrame) -> Option<PhysicalFrame> {
        // Walked down from the innermost: a callee that lies on its
        // sender's slots starts inside the sender's window, so the frame
        // above is not where the window ends. Only the depth limit's
        // reserve asks.
        let mut above = None;
        for each in self.interpreters_frames() {
            if each == frame {
                return above;
            }
            above = Some(each);
        }
        None
    }

    /// The frames of the interpreter on the stack, innermost first, and each
    /// it entered machine code at, past the frames of machine code that stand
    /// between them (`jit::held`): for a collection and a compaction, which
    /// ask those frames themselves what they name.
    pub(super) fn interpreters_frames(&self) -> impl Iterator<Item = PhysicalFrame> {
        self.stack.offsets().map(PhysicalFrame::of_header)
    }

    /// Whether `activation`, whose sender is suspended, delivers its value
    /// to it once it is resumed.
    fn delivers_to_suspended(&self, activation: ActivationReference) -> bool {
        matches!(
            self.activation_settled_continuation(activation),
            Continuation::ReturnToSuspended(suspended)
                if matches!(suspended.then, Continuation::Deliver)
        )
    }

    /// Whether the activation suspended into `frame` keeps its registers
    /// past its return (`retain_registers`).
    fn suspended_retains_registers(&self, frame: FrameReference<'gc>) -> bool {
        self.suspension_of(frame)
            .is_some_and(|suspension| suspension.retains_registers)
    }

    /// The side table's row of the activation suspended into `frame`.
    fn suspension_of(&self, frame: FrameReference<'gc>) -> Option<&Suspension<'gc>> {
        match self.suspensions.row(self.suspension_row(frame)?) {
            StoredRegisters::Suspended(suspension) => Some(suspension),
            StoredRegisters::Apart(_) => None,
        }
    }

    /// Every activation on the stack from `topmost` on, innermost first, as a
    /// line naming what it runs and where it stands: a method's selector, as
    /// the debugger names its frame (`debugger::stack::method_running`, by
    /// `members`), or its kind, and its stored program counter. What
    /// `Interpreter::stack_trace` answers.
    pub(crate) fn describe_activations(
        &self,
        members: &crate::debugger::stack::MemberIndexes,
        topmost: Option<ScopeCursor<'gc>>,
    ) -> Vec<String> {
        // Looked up once a body and class, so that a deep recursion through a
        // body an install replaced does not search the versions for each frame.
        let mut selectors: HashMap<(usize, usize, Symbol), Symbol> = HashMap::new();
        let mut selector_of = |scope: ScopeCursor<'gc>, sent: Symbol| {
            let Some(class) = scope.current_class(self) else {
                return sent;
            };
            let code = scope.code(self);
            let key = (
                Rc::as_ptr(&code).addr(),
                self.object_identity_key(class),
                sent,
            );
            *selectors.entry(key).or_insert_with(|| {
                crate::debugger::stack::method_running(self, members, class, sent, &code)
                    .map_or(sent, |(_, selector)| selector)
            })
        };
        self.scopes_from(topmost)
            .map(|scope| {
                let program_counter = scope.program_counter(self);
                let what = match scope.activated_for(self) {
                    ActivatedFor::Method(sent) => selector_of(scope, sent).to_string(),
                    ActivatedFor::Block => "block".to_owned(),
                    ActivatedFor::TopLevel => "top level".to_owned(),
                    ActivatedFor::Initializer(..) => "initializer".to_owned(),
                    ActivatedFor::SuperclassClause(_) => "superclass clause".to_owned(),
                    ActivatedFor::Factory(_) => "factory".to_owned(),
                };
                format!("{what} at {program_counter}")
            })
            .collect()
    }

    /// Every body an activation runs, on the activation stack or suspended
    /// into its frame, a body as often as activations run it: what a
    /// compaction of the code zone keeps (`jit::zone`).
    pub(crate) fn active_codes(&self) -> Vec<Rc<CompiledCode>> {
        let mut codes: Vec<Rc<CompiledCode>> = self
            .interpreters_frames()
            .filter_map(|frame| self.code(self.walked_code_id_of(frame)))
            .collect();
        for suspension in self.suspensions.suspended() {
            codes.extend(self.frame_code(suspension.frame));
        }
        codes
    }

    /// The position the next push takes: above every frame on the stack. A
    /// run's floor is the position of its base (`position_of`), so the
    /// stack holds an activation of the run exactly while this lies above
    /// the floor, and the run's base has returned once this is the floor
    /// again.
    #[inline(always)]
    pub(crate) fn activation_stack_top(&self) -> StackPosition {
        StackPosition::of_words(self.stack.frames.top())
    }

    /// How many words the frames on the stack take, which the stress modes
    /// pace their stops by.
    #[cfg(debug_assertions)]
    pub(crate) fn activation_stack_words(&self) -> usize {
        self.stack.frames.top()
    }

    /// Where `activation` begins: its first argument, which lies further
    /// from the outermost end the deeper it is -- a callee on its sender's
    /// slots begins above the sender's header, any other above the sender's
    /// window -- so positions order activations as their depths do, and the
    /// top is back at a frame's position once the frame and everything
    /// above it are gone.
    /// A position is no count: the depth is `activation_depth`.
    pub(crate) fn position_of(&self, activation: ActivationReference) -> StackPosition {
        self.check_activation(activation);
        StackPosition::of_words(self.stack.own(activation.offset).frame_start())
    }

    /// Whether `frame` lies above `floor`, one that begins at `floor`
    /// included: a run's floor is where its base begins, so the
    /// activations above it are the run's own and all others its callers'.
    pub(crate) fn lies_above(&self, frame: ActivationReference, floor: StackPosition) -> bool {
        !floor.is_above(self.position_of(frame))
    }

    /// Whether `scope`, which may have returned, lies above the
    /// innermost one: it was popped, and nothing pushed since has taken its
    /// place. Reads nothing of a frame that may be gone: a step holds
    /// handles of activations an unwind pops (`debugger::stepping::popped`).
    pub(crate) fn lies_above_the_top(&self, scope: RunningScope) -> bool {
        let innermost = self.stack.innermost;
        innermost == NO_FRAME || scope.frame.is_above(PhysicalFrame::of_header(innermost))
    }

    /// The stack frame `frame` is married to, as `frame_activation` finds it,
    /// without minting a handle: the frame may be one machine code pushed,
    /// whose header its call has not written whole, which no handle may name
    /// before an exit or its divorce writes it (`write_machine_frame`). `None`
    /// of a scope a compiled frame inlined, whose frame is another's. The cut
    /// looks for it among the compiled frames it walks (`jit::cut`).
    #[cfg(ns_jit)]
    pub(crate) fn married_physical_frame(
        &self,
        frame: FrameReference<'gc>,
    ) -> Option<PhysicalFrame> {
        self.married_offset(frame)
            .filter(|_| !self.is_inlined(frame))
            .map(PhysicalFrame::of_header)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{frame_heap, named_class, suspendable_header};
    use super::super::{ActivationHeader, Arguments};
    use super::*;
    use crate::bytecode::{CallSite, CodeKind, HEADER_REGISTERS, Instruction, Literal};

    /// The register the body below reads after its send.
    const KEPT: u16 = HEADER_REGISTERS;

    /// The register it sends to, and which the send's value goes into.
    const RECEIVER: u16 = HEADER_REGISTERS + 1;

    /// The send's one argument slot.
    const SLOT: u16 = HEADER_REGISTERS + 2;

    /// Where the body's send stands.
    const SEND: usize = 3;

    /// A body of no arguments and three registers above its header, which
    /// sends once and then returns `KEPT`.
    fn sending_code() -> Rc<CompiledCode> {
        let mut code = CompiledCode::new(
            CodeKind::Method,
            vec![
                Instruction::LoadSelf { destination: KEPT },
                Instruction::LoadSelf {
                    destination: RECEIVER,
                },
                Instruction::LoadLiteral {
                    destination: SLOT,
                    literal: Literal::Nil,
                },
                Instruction::SendPublic {
                    selector: Symbol::intern("m"),
                    receiver_register: RECEIVER,
                    argument_base: SLOT,
                    argument_sources: vec![SLOT],
                    destination: RECEIVER,
                    call_site: CallSite::UNCACHED,
                },
                Instruction::Return { register: KEPT },
            ],
            0,
            SLOT + 1,
            0,
            Vec::new(),
            ns_syntax::Span::new(0, 0),
        );
        code.local_count = HEADER_REGISTERS;
        Rc::new(code)
    }

    /// An activation of `code` standing at its send, `KEPT` holding `kept`
    /// and `RECEIVER` true, above whatever stands.
    fn push_sending<'gc>(
        heap: &mut Heap<'gc>,
        class: ClassReference<'gc>,
        code: &Rc<CompiledCode>,
        kept: i64,
    ) -> ActivationReference {
        let header = ActivationHeader {
            code: Rc::clone(code),
            ..suspendable_header(class, 0, 0)
        };
        let activation = heap
            .push_activation(header, Arguments::NONE, 3)
            .expect("the stack holds the frame");
        heap.activation_set_local(activation, KEPT, Value::small_integer(kept));
        heap.activation_set_local(activation, RECEIVER, Value::boolean(true));
        heap.activation_set_local(activation, SLOT, Value::nil());
        heap.activation_set_program_counter(activation, SEND);
        activation
    }

    /// Every scope a walk from the top meets, by what its `KEPT` holds and
    /// whether it stands on the stack.
    fn walked<'gc>(heap: &Heap<'gc>) -> Vec<(i64, bool)> {
        std::iter::successors(ScopeCursor::innermost(heap), |scope| scope.sender(heap))
            .map(|scope| {
                let kept = scope.register(heap, KEPT).as_small_integer();
                (
                    kept.expect("the register holds a number"),
                    scope.activation().is_some(),
                )
            })
            .collect()
    }

    /// The walk meets every scope from the top down to the bottom of the
    /// stack; and, once the run above the floor is suspended and its top
    /// resumed, goes from the top into the suspended senders, where it
    /// ends, never to the frame that stands below the top.
    // spec: vm.activation.sender-walks-reach-suspended
    #[test]
    fn a_walk_meets_the_senders_innermost_first_across_suspended_frames() {
        let mut heap = frame_heap();
        assert!(ScopeCursor::innermost(&heap).is_none());
        let class = named_class(&mut heap, "Walked");
        let code = sending_code();
        let below = push_sending(&mut heap, class, &code, 1);
        let floor = heap.activation_stack_top();
        for kept in 2..5 {
            push_sending(&mut heap, class, &code, kept);
        }
        assert_eq!(walked(&heap), [(4, true), (3, true), (2, true), (1, true)]);

        let top_frame = heap
            .suspend_activations(floor)
            .expect("three are suspended");
        assert_eq!(walked(&heap), [(1, true)]);
        let top = heap.resume_activation(top_frame, FeedbackBase::NOT_ASSIGNED);
        assert_eq!(walked(&heap), [(4, true), (3, false), (2, false)]);

        // The step to the scope below goes where the sender does not.
        let resumed = ScopeCursor::standing(top);
        assert!(
            resumed
                .sender(&heap)
                .is_some_and(|sender| sender.activation().is_none())
        );
        assert!(
            resumed
                .below(&heap)
                .is_some_and(|scope| scope.is_at(ScopeCursor::standing(below)))
        );
        let suspended = resumed.sender(&heap).expect("a suspended sender");
        assert!(suspended.below(&heap).is_none());
        assert!(!suspended.lies_above(&heap, StackPosition::OUTERMOST));
        let standing: Vec<u32> = heap
            .standing_scopes()
            .map(|scope| scope.standing_activation().offset)
            .collect();
        assert_eq!(standing, [top.offset, below.offset]);
        for scope in
            std::iter::successors(ScopeCursor::innermost(&heap), |scope| scope.sender(&heap))
        {
            assert!(Rc::ptr_eq(&scope.code(&heap), &code));
            assert_eq!(scope.program_counter(&heap) as usize, SEND);
            assert!(scope.unwind_marker(&heap).is_none());
        }
    }

    /// A register lies in its frame's word, or in its field once the frame
    /// is suspended, unless the frame needs it no more: a sender whose
    /// callee has its send's arguments needs the send's receiver no more,
    /// where the frame on top, which runs its send again, does -- and every
    /// one of them does while a debugger keeps every variable, but for one
    /// nothing wrote.
    // spec: vm.activation.dead-registers-nilled
    // spec: vm.activation.debugger-reads-no-dead-register
    #[test]
    fn a_cursor_answers_where_each_register_lies() {
        let mut heap = frame_heap();
        let class = named_class(&mut heap, "Placed");
        let code = sending_code();
        let sender = push_sending(&mut heap, class, &code, 1);
        let callee = push_sending(&mut heap, class, &code, 2);
        let word = |heap: &Heap<'_>, activation, register: u16| {
            let start = heap.position_of(activation).words();
            Place::Tagged(StackPosition::of_words(start + usize::from(register)))
        };
        let innermost = ScopeCursor::innermost(&heap).expect("the callee runs");
        for register in [KEPT, RECEIVER, SLOT] {
            assert_eq!(
                innermost.place(&heap, register),
                word(&heap, callee, register)
            );
        }
        let waiting = innermost.sender(&heap).expect("the callee has a sender");
        assert_eq!(waiting.place(&heap, KEPT), word(&heap, sender, KEPT));
        assert_eq!(waiting.place(&heap, RECEIVER), Place::Dead);
        // Shown all the same while its word still holds what it held.
        assert_eq!(
            waiting
                .shown(&heap, RECEIVER)
                .and_then(|value| value.as_boolean()),
            Some(true)
        );

        heap.set_keeps_every_variable(true);
        assert_eq!(
            waiting.place(&heap, RECEIVER),
            word(&heap, sender, RECEIVER)
        );
        heap.activation_set_program_counter(sender, 1);
        assert_eq!(waiting.place(&heap, RECEIVER), Place::Dead);
        assert!(waiting.shown(&heap, RECEIVER).is_none());
        assert!(waiting.held(&heap, RECEIVER).is_some());
        heap.activation_set_program_counter(sender, SEND);
        heap.set_keeps_every_variable(false);

        let callee_frame = heap
            .suspend_activations(StackPosition::OUTERMOST)
            .expect("both are suspended");
        heap.resume_activation(callee_frame, FeedbackBase::NOT_ASSIGNED);
        let waiting = ScopeCursor::innermost(&heap)
            .and_then(|innermost| innermost.sender(&heap))
            .expect("the callee returns to a suspended sender");
        assert_eq!(waiting.place(&heap, KEPT), Place::Field(0));
        assert_eq!(waiting.place(&heap, RECEIVER), Place::Dead);
        assert!(waiting.held(&heap, RECEIVER).is_none());
        assert_eq!(
            waiting
                .shown(&heap, KEPT)
                .and_then(|value| value.as_small_integer()),
            Some(1)
        );
    }

    /// The frame that begins at a floor and every one pushed after it lie
    /// above it, and none pushed before it does; and a frame that was
    /// popped lies above the top.
    // spec: vm.activation.offset-fixed
    #[test]
    fn a_run_s_frames_lie_above_its_floor() {
        let mut heap = frame_heap();
        let class = named_class(&mut heap, "Floored");
        let code = sending_code();
        let below = push_sending(&mut heap, class, &code, 1);
        let floor = heap.activation_stack_top();
        assert!(!floor.is_above(floor));
        let base = push_sending(&mut heap, class, &code, 2);
        let above = push_sending(&mut heap, class, &code, 3);

        assert_eq!(heap.position_of(base), floor);
        assert!(!heap.lies_above(below, floor));
        assert!(heap.lies_above(base, floor));
        assert!(heap.lies_above(above, floor));
        assert!(heap.lies_above(below, StackPosition::OUTERMOST));
        assert!(heap.activation_stack_top().is_above(floor));
        #[cfg(ns_jit)]
        {
            let frame = heap.reify(base);
            let base_frame = PhysicalFrame::of_header(base.offset);
            assert_eq!(heap.married_physical_frame(frame), Some(base_frame));
            assert!(PhysicalFrame::of_header(above.offset).is_above(base_frame));
            assert!(!PhysicalFrame::of_header(below.offset).is_above(base_frame));
        }

        assert!(!heap.lies_above_the_top(RunningScope::of_activation(above)));
        let place = Heap::physical_frame_of;
        assert!(heap.frame_above(place(above)).is_none());
        for (lower, upper) in [(base, above), (below, base)] {
            assert_eq!(heap.frame_above(place(lower)), Some(place(upper)));
        }
        heap.pop_activation(above);
        // One that is not on the stack has none above it.
        assert!(heap.frame_above(place(above)).is_none());
        assert!(heap.frame_above(place(base)).is_none());
        assert!(heap.lies_above_the_top(RunningScope::of_activation(above)));
        assert!(!heap.lies_above_the_top(RunningScope::of_activation(base)));
        heap.pop_activation(base);
        assert_eq!(heap.activation_stack_top(), floor);
        assert!(!heap.activation_stack_top().is_above(floor));
        heap.pop_activation(below);
        assert!(heap.lies_above_the_top(RunningScope::of_activation(below)));
    }

    /// A register's position and its number in a frame say the same, a
    /// position before the frame none.
    #[cfg(ns_jit)]
    #[test]
    fn a_position_is_the_register_it_was_made_from() {
        let base = StackPosition::of_words(100);
        assert_eq!(base.register_at(base.register(16)), Some(16));
        assert_eq!(base.register(16).register_at(base), None);
        assert_eq!(base.register(16).base_of_register(16), Some(base));
        assert_eq!(base.header(2).register_base(2), base);
    }
}
