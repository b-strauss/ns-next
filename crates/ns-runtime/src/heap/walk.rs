//! The one walk over a run's frames (`docs/design/execution.md`,
//! "Activations"): whoever reads a frame other than the running one
//! reaches it by a `ScopeCursor` -- the frames on the activation stack
//! first, then those suspended into their frame objects -- and asks the
//! cursor what the frame runs, where it stands and where a register lies.
//! Where two frames lie to one another, and to the position a run began
//! at, is decided here and in `heap.rs` alone, so that no reader compares
//! two stack offsets: which way the stack grows is no other file's
//! business (`tests/frame_walk_split.rs` holds that).

use super::{
    ActivationReference, ClassReference, Continuation, FrameReference, Heap, NO_FRAME,
    ObjectReference, Value, Word,
};
use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CompiledCode, UnwindMarker};
use crate::types::{ActivationKind, NewspeakError};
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

/// A frame on the stack, named by where its header lies: one or more
/// scopes. Unlike an `ActivationReference` it says nothing of the header's
/// words, so that it can name a frame machine code is still pushing, and
/// one that may be gone.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct PhysicalFrame(StackPosition);

impl PhysicalFrame {
    /// The frame whose header lies at the stack offset `header`.
    #[inline(always)]
    pub(crate) fn of_header(header: u32) -> PhysicalFrame {
        PhysicalFrame(StackPosition(header))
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
    reason = "every frame that stands is the interpreter's, whose registers are tagged words; the \
              other places are those of a frame of optimized code"
)]
pub(crate) enum Place {
    /// In the tagged word at the position.
    Tagged(StackPosition),
    /// In the raw word at the position, a `Float64`'s bits.
    Raw(StackPosition),
    /// In the tagged word at `tagged` where that holds a value, else in the
    /// raw word at `raw`.
    ShadowOrRaw {
        tagged: StackPosition,
        raw: StackPosition,
    },
    /// Nowhere: its value is always the word of these bits.
    Constant(u64),
    /// In the machine register of this number.
    Register(u8),
    /// In the float register of this number.
    FloatRegister(u8),
    /// Nowhere: its value is the object of this number that optimized code
    /// has not made.
    Virtual(u16),
    /// In the register field of this number of the frame object the frame
    /// is suspended into.
    Field(usize),
    /// Nowhere: the frame needs it no more.
    Dead,
}

/// What a cursor stands at.
#[derive(Clone, Copy)]
pub(crate) enum Scope<'gc> {
    /// An activation on the stack.
    Standing(ActivationReference),
    /// An activation suspended into its frame object.
    Suspended(FrameReference<'gc>),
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
        match heap.frame_activation(frame) {
            Some(activation) => Some(ScopeCursor::standing(activation)),
            None => heap
                .frame_is_suspended(frame)
                .then(|| ScopeCursor::in_object(frame)),
        }
    }

    /// What the cursor stands at.
    #[inline(always)]
    pub(crate) fn scope(self) -> Scope<'gc> {
        self.scope
    }

    /// The activation the cursor stands at; `None` for a suspended one.
    #[inline(always)]
    pub(crate) fn activation(self) -> Option<ActivationReference> {
        match self.scope {
            Scope::Standing(activation) => Some(activation),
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
        match self.scope {
            Scope::Standing(activation) => match heap.activation_suspended_sender(activation) {
                Some(sender) => Some(ScopeCursor {
                    scope: Scope::Suspended(sender),
                    callee_delivers: heap.delivers_to_suspended(activation),
                }),
                None => heap.activation_below(activation).map(|sender| ScopeCursor {
                    scope: Scope::Standing(sender),
                    // As the pre-pass decides it: no continuation at
                    // all, one that is withheld included.
                    callee_delivers: heap.stack.continuation(activation.offset).is_none(),
                }),
            },
            Scope::Suspended(frame) => heap.frame_sender(frame).map(|sender| ScopeCursor {
                scope: Scope::Suspended(sender),
                callee_delivers: matches!(
                    heap.frame_suspended_continuation(frame),
                    Some(Continuation::Deliver)
                ),
            }),
        }
    }

    /// Whether the two stand at the same scope. A cursor held while its
    /// activation returned names none (`ActivationReference::names`).
    pub(crate) fn is_at(self, other: ScopeCursor<'gc>) -> bool {
        match (self.scope, other.scope) {
            (Scope::Standing(first), Scope::Standing(second)) => first.names(second),
            (Scope::Suspended(first), Scope::Suspended(second)) => first.same(second),
            _ => false,
        }
    }

    /// Whether this is the running scope of `frame`.
    pub(crate) fn is_scope_of(self, heap: &Heap<'gc>, frame: FrameReference<'gc>) -> bool {
        match self.scope {
            Scope::Standing(activation) => heap
                .frame_activation(frame)
                .is_some_and(|married| married.same(activation)),
            Scope::Suspended(suspended) => suspended.same(frame),
        }
    }

    /// The body the scope runs.
    pub(crate) fn code(self, heap: &Heap<'gc>) -> Rc<CompiledCode> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_code(activation),
            Scope::Suspended(frame) => heap.frame_code(frame).unwrap_or_else(|| {
                unreachable!("internal: a suspended frame names its code, as its resumption needs")
            }),
        }
    }

    /// The instruction the scope stands at: the one it fetches next, or the
    /// send it waits on.
    pub(crate) fn program_counter(self, heap: &Heap<'gc>) -> u32 {
        let program_counter = match self.scope {
            Scope::Standing(activation) => heap.activation_program_counter(activation),
            Scope::Suspended(frame) => heap.frame_stored_program_counter(frame),
        };
        u32::try_from(program_counter).expect("internal: a program counter fits its frame word")
    }

    /// The scope's receiver.
    pub(crate) fn receiver(self, heap: &Heap<'gc>) -> Value<'gc> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_receiver(activation),
            Scope::Suspended(frame) => heap.frame_receiver(frame),
        }
    }

    /// What the scope was activated for.
    pub(crate) fn kind(self, heap: &Heap<'gc>) -> ActivationKind<'gc> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_kind(activation),
            Scope::Suspended(frame) => heap.frame_kind(frame).activation_kind(),
        }
    }

    /// The class whose code the scope runs, if any.
    pub(crate) fn current_class(self, heap: &Heap<'gc>) -> Option<ClassReference<'gc>> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_current_class(activation),
            Scope::Suspended(frame) => heap.frame_current_class(frame),
        }
    }

    /// The frame the closure the scope runs captured; `None` for a scope
    /// that runs no closure.
    pub(crate) fn captured(self, heap: &Heap<'gc>) -> Option<FrameReference<'gc>> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_captured(activation),
            Scope::Suspended(frame) => heap.frame_captured(frame),
        }
    }

    /// The closure the scope runs; `None` for a scope that runs none.
    pub(crate) fn closure(self, heap: &Heap<'gc>) -> Option<ObjectReference<'gc>> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_closure(activation),
            Scope::Suspended(frame) => heap.frame_closure(frame),
        }
    }

    /// The scope's frame object: a standing one is reified on the first
    /// call and answers the same object on every later one, a suspended one
    /// lives in it.
    pub(crate) fn reified(self, heap: &mut Heap<'gc>) -> FrameReference<'gc> {
        match self.scope {
            Scope::Standing(activation) => heap.reify(activation),
            Scope::Suspended(frame) => frame,
        }
    }

    /// Where `register` lies, `Place::Dead` for one the scope needs no more
    /// where it stands -- what the collector's pre-pass drops
    /// (`Heap::trace_stack`), whether it has yet or not.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "asked by whoever reads a scope that holds registers elsewhere than in \
                      tagged words, which no frame that stands does"
        )
    )]
    pub(crate) fn place(self, heap: &Heap<'gc>, register: u16) -> Place {
        let retaining = match self.scope {
            Scope::Standing(activation) => heap.stack.flags(activation.offset).retains_registers,
            Scope::Suspended(frame) => heap.suspended_retains_registers(frame),
        };
        let asked = heap.stack.asks(retaining, self.callee_delivers);
        if self.is_dead(heap, register, asked) && !self.is_kept_for_a_block(heap, register) {
            return Place::Dead;
        }
        match self.scope {
            Scope::Standing(activation) => Place::Tagged(StackPosition::of_words(
                heap.register_slot(activation.offset, register),
            )),
            // A register the frame object has no field for reads as nil
            // (`Heap::frame_local`).
            Scope::Suspended(frame) => heap
                .dead_frame_field(frame, register)
                .map_or(Place::Constant(Word::NIL.bits()), Place::Field),
        }
    }

    /// Whether `asked` calls `register` dead where the scope stands.
    fn is_dead(self, heap: &Heap<'gc>, register: u16, asked: Asked) -> bool {
        heap.registers_needed_no_more(&self.code(heap), self.program_counter(heap), asked)
            .iter()
            .any(|range| range.contains(&register))
    }

    /// Whether a block that is no object yet was handed `register`, which
    /// is kept for it whatever the scope's body says
    /// (`Heap::keep_for_blocks`).
    fn is_kept_for_a_block(self, heap: &Heap<'gc>, register: u16) -> bool {
        #[cfg(ns_jit)]
        if let Scope::Standing(activation) = self.scope {
            return heap
                .stack
                .kept_for_blocks
                .iter()
                .any(|kept| kept.home == activation.offset && kept.registers.contains(&register));
        }
        let _ = (heap, register);
        false
    }

    /// Register `register` of the scope, which the caller knows to hold a
    /// value.
    pub(crate) fn register(self, heap: &Heap<'gc>, register: u16) -> Value<'gc> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_local(activation, register),
            Scope::Suspended(frame) => heap.frame_local(frame, register),
        }
    }

    /// Stores `value` in register `register` of the scope.
    pub(crate) fn set_register(self, heap: &mut Heap<'gc>, register: u16, value: Value<'gc>) {
        match self.scope {
            Scope::Standing(activation) => heap.activation_set_local(activation, register, value),
            Scope::Suspended(frame) => heap.frame_set_local(frame, register, value),
        }
    }

    /// Register `register` of the scope, `None` once it was dropped after
    /// its last read (`Heap::activation_held`, `Heap::frame_held`). A
    /// tainted one is the caller's to leave out, as `shown` does.
    pub(crate) fn held(self, heap: &Heap<'gc>, register: u16) -> Option<Value<'gc>> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_held(activation, register),
            Scope::Suspended(frame) => heap.frame_held(frame, register),
        }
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

    /// The unwind marker of the code the scope runs, if it carries one.
    pub(crate) fn unwind_marker(self, heap: &Heap<'gc>) -> Option<UnwindMarker> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_unwind_marker(activation),
            Scope::Suspended(frame) => heap.frame_unwind_marker(frame),
        }
    }

    /// The VM error the scope is the `signal` of, if the unwinder pushed it
    /// to signal one (`Continuation::VmErrorSignalled`).
    pub(crate) fn signalled_vm_error(self, heap: &Heap<'gc>) -> Option<NewspeakError<'gc>> {
        match self.scope {
            Scope::Standing(activation) => heap.activation_signalled_vm_error(activation),
            Scope::Suspended(frame) => heap.frame_signalled_vm_error(frame),
        }
    }

    /// `signalled_vm_error` without cloning the error of a standing scope.
    pub(crate) fn signals_a_vm_error(self, heap: &Heap<'gc>) -> bool {
        match self.scope {
            Scope::Standing(activation) => heap.activation_signals_a_vm_error(activation),
            Scope::Suspended(frame) => heap.frame_signalled_vm_error(frame).is_some(),
        }
    }

    /// Whether the scope is the base of an expression the debugger
    /// evaluates (`Continuation::Evaluated`).
    pub(crate) fn is_evaluation_base(self, heap: &Heap<'gc>) -> bool {
        match self.scope {
            Scope::Standing(activation) => heap.activation_is_evaluation_base(activation),
            Scope::Suspended(frame) => heap.frame_is_evaluation_base(frame),
        }
    }
}

impl<'gc> Heap<'gc> {
    /// Every activation on the stack, innermost first, whatever run it
    /// belongs to and whether or not the one above returns to it: a
    /// resumed activation whose sender is suspended stands above the
    /// activations below the suspending run's floor
    /// (`ScopeCursor::sender` follows whom a scope returns to).
    pub(crate) fn standing_activations(&self) -> impl Iterator<Item = ActivationReference> {
        std::iter::successors(self.top_activation(), |activation| {
            self.activation_below(*activation)
        })
    }

    /// `standing_activations` from `activation` down, it first.
    pub(crate) fn standing_from(
        &self,
        activation: ActivationReference,
    ) -> impl Iterator<Item = ActivationReference> {
        std::iter::successors(Some(activation), |activation| {
            self.activation_below(*activation)
        })
    }

    /// The activation below `activation` on the stack: the one it returns
    /// to unless its sender is suspended, since a callee -- a method, a
    /// block a leaf activated, an `ensure:` block the unwinder runs -- is
    /// always pushed above the activation it answers to. `None` for the
    /// bottom of the stack.
    #[inline]
    pub(crate) fn activation_below(
        &self,
        activation: ActivationReference,
    ) -> Option<ActivationReference> {
        self.check_activation(activation);
        self.stack
            .caller(activation.offset)
            .map(|caller| self.activation_handle(caller))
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
        self.suspension_row(frame)
            .and_then(|row| self.suspensions.rows.get(row)?.as_ref())
            .is_some_and(|suspension| suspension.retains_registers)
    }

    /// The activation directly above `activation` on the stack, if any:
    /// the one it sent to, while it waits for it.
    pub(crate) fn activation_above(
        &self,
        activation: ActivationReference,
    ) -> Option<ActivationReference> {
        self.check_activation(activation);
        // Walked down from the innermost: a callee that lies on its
        // sender's slots starts inside the sender's window, so the frame
        // above is not where the window ends. Only the depth limit's
        // reserve and the debugger ask.
        self.standing_activations()
            .take_while(|above| !above.same(activation))
            .last()
    }

    /// Every activation on the stack, innermost first, as a line naming
    /// what it runs and where it stands: a method's selector, or its kind,
    /// and its stored program counter. What `Interpreter::stack_trace`
    /// answers.
    pub(crate) fn describe_activations(&self) -> Vec<String> {
        self.standing_activations()
            .map(|activation| {
                let program_counter = self.activation_program_counter(activation);
                let what = match self.activation_kind(activation) {
                    ActivationKind::Method(selector) => selector.to_string(),
                    ActivationKind::Closure(_) => "block".to_owned(),
                    ActivationKind::TopLevel => "top level".to_owned(),
                    ActivationKind::Initializer(..) => "initializer".to_owned(),
                    ActivationKind::SuperclassClause(_) => "superclass clause".to_owned(),
                    ActivationKind::Factory(_) => "factory".to_owned(),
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
            .standing_activations()
            .map(|activation| self.activation_code(activation))
            .collect();
        for suspension in self.suspensions.rows.iter().flatten() {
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
        StackPosition::of_words(self.stack.frame_start(activation.offset))
    }

    /// Whether `frame` lies above `floor`, one that begins at `floor`
    /// included: a run's floor is where its base begins, so the
    /// activations above it are the run's own and all others its callers'.
    pub(crate) fn lies_above(&self, frame: ActivationReference, floor: StackPosition) -> bool {
        !floor.is_above(self.position_of(frame))
    }

    /// Whether `activation`, which may have returned, lies above the
    /// innermost one: it was popped, and nothing pushed since has taken its
    /// place. Reads nothing of a frame that may be gone: a step holds
    /// handles of activations an unwind pops (`debugger::stepping::popped`).
    pub(crate) fn lies_above_the_top(&self, activation: ActivationReference) -> bool {
        let innermost = self.stack.innermost;
        innermost == NO_FRAME
            || PhysicalFrame::of_header(activation.offset)
                .is_above(PhysicalFrame::of_header(innermost))
    }

    /// The one of `activations` that lies nearest the outermost end.
    #[cfg(ns_jit)]
    pub(crate) fn outermost_of(
        &self,
        activations: impl Iterator<Item = ActivationReference>,
    ) -> Option<ActivationReference> {
        activations.reduce(|outermost, activation| {
            if self.lies_above(activation, self.position_of(outermost)) {
                outermost
            } else {
                activation
            }
        })
    }

    /// The stack frame `frame` is married to, as `frame_activation` finds
    /// it, without minting a handle: the frame may be one machine code
    /// pushed, whose header its call has not written whole, which no handle
    /// may name before an exit or a leaf writes it (`write_machine_frame`).
    /// The cut looks for it among the compiled frames it walks
    /// (`jit::cut`).
    #[cfg(ns_jit)]
    pub(crate) fn married_physical_frame(
        &self,
        frame: FrameReference<'gc>,
    ) -> Option<PhysicalFrame> {
        self.married_offset(self.frame_words(frame))
            .map(PhysicalFrame::of_header)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{frame_heap, named_class, suspendable_header};
    use super::super::{ActivationHeader, Arguments, FeedbackBase};
    use super::*;
    use crate::Symbol;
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

        let standing: Vec<u32> = heap
            .standing_activations()
            .map(|activation| activation.offset)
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
            let outermost = heap.outermost_of([above, below, base].into_iter());
            assert!(outermost.is_some_and(|outermost| outermost.same(below)));
            let frame = heap.reify(base);
            let base_frame = PhysicalFrame::of_header(base.offset);
            assert_eq!(heap.married_physical_frame(frame), Some(base_frame));
            assert!(PhysicalFrame::of_header(above.offset).is_above(base_frame));
            assert!(!PhysicalFrame::of_header(below.offset).is_above(base_frame));
        }

        assert!(!heap.lies_above_the_top(above));
        heap.pop_activation(above);
        assert!(heap.lies_above_the_top(above));
        assert!(!heap.lies_above_the_top(base));
        heap.pop_activation(base);
        assert_eq!(heap.activation_stack_top(), floor);
        assert!(!heap.activation_stack_top().is_above(floor));
        heap.pop_activation(below);
        assert!(heap.lies_above_the_top(below));
    }
}
