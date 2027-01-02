//! A call machine code makes of a callee that has no machine code
//! (`docs/design/execution.md`, "The interpreter runs above standing
//! frames"): the caller's frame stays as it is, the callee's is pushed for the
//! interpreter where the call placed its arguments, and the one run loop runs
//! it above the frames that stand. Its return goes back into the caller's code,
//! as that of a frame an exit rebuilt does (`held::returned_into`).
//!
//! The call reaches the exit stub through the refusing stub, the miss stub or a
//! closure stub, which name no exit of the caller's
//! (`stubs::REFUSED_WITHOUT_MACHINE_CODE`), and the leaf that asks there whether
//! the frames stand makes the decision and the push. Where the interpreter has
//! to run the send from its start instead, the call is refused as at the depth
//! limit, and the caller leaves its code (`call`).

use std::rc::Rc;

use crate::bytecode::{CompiledCode, Instruction};
use crate::heap::walk::StackPosition;
use crate::heap::{ActivationReference, Value};
#[cfg(debug_assertions)]
use crate::interpreter::inline_cache::verify_found_by_cell;
use crate::interpreter::inline_cache::{
    Found, found_by_cell, interpreted_step_at, push_what_a_cell_names,
};
use crate::interpreter::{
    Arguments, DEPTH_RESERVE, MAX_ACTIVATION_DEPTH, Mutator, Place, Signal, Step, StepArguments,
};
use crate::mixin::DispatchId;
use crate::trace_events::{DeclinedStub, ProfileKind};

use super::held::{self, AboveStanding};
use super::leaves::{InitializerDecision, PlacedArguments, decide_initializer, unrecorded_send};
use super::materialize::{entry_registers, return_address_of};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, ExitKind};
use super::{Resumption, ReturnCall, RunningCode};

/// The callee just pushed above the frames that called it, until the run
/// loop's side of the entry holds them (`pushed`).
pub(super) struct InterpretedCallee {
    activation: ActivationReference,
    /// Whether the push is yet to be counted as an entry of its body, which
    /// may compile it: a factory's was, by the miss leaf.
    counts_entry: bool,
}

/// Pushes the callee the call that was just refused asks for, whose register 0
/// was to lie at `frame_address`, for the interpreter, and answers whether it
/// did: then the exit is one of kind `ExitKind::CallInterpreted`, and nothing
/// else of it is left to do. Answers `false`, nothing changed, where the
/// interpreter runs the instruction from its start:
///
/// - the depth limit or the stack's ordinary end is reached, whose errors it
///   raises, and a `doesNotUnderstand:` close to either, which takes their
///   reserve;
/// - the call pushes no activation, or not that alone: a mirror's row machine
///   code does not run, a handler that is a slot, a send nothing answers, an
///   arity that is refused.
///
/// A send that a cell named the callee of is not decided again: the callee is
/// that cell's entry's (`BlockWord::RefusedCell`), and only what no cache
/// records is read of it. Costs the push of one frame besides, however many
/// frames and stretches stand.
#[cold]
#[inline(never)]
pub(super) fn call(mutator: &mut Mutator<'_>, frame_address: u64) -> bool {
    let return_address = (mutator.jit.block).get(BlockWord::RefusedReturnAddress.index());
    push_named(mutator, frame_address, return_address)
        || call_by_a_step(mutator, frame_address, return_address)
}

/// `call` where the cell names no body the frame can be pushed from: the send's
/// step is made and its activation pushed. Out of line, since what it keeps on
/// the stack would be made room for at every call.
#[inline(never)]
fn call_by_a_step(mutator: &mut Mutator<'_>, frame_address: u64, return_address: u64) -> bool {
    // The call stub's, whose caller is the interpreter's.
    let Some(call) = mutator.jit.return_call(return_address_of(return_address)) else {
        return false;
    };
    let mut room = PlacedArguments::room();
    let Some(arguments) = room.read(&mutator.heap, frame_address, call.argument_count) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let Some(slots) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let refused = Refused {
        call: &call,
        return_address,
        slots,
        frame_address,
    };
    let pushed = refused.push_callee(mutator, arguments);
    room.release();
    pushed
}

/// `call` where the cell the call went through names the body to run itself, a
/// method's or a factory's: nothing of the call is looked up, since the frame
/// lies on its slots and the cell is that of a send machine code made. Answers
/// `false`, nothing done, for every other call, and while the profile counts the
/// calls by their sends.
#[inline(always)]
fn push_named(mutator: &mut Mutator<'_>, frame_address: u64, return_address: u64) -> bool {
    let cell = mutator.jit.block.get(BlockWord::RefusedCell.index());
    if cell == 0 || mutator.jit.profile.is_some() {
        return false;
    }
    #[cfg(test)]
    if super::inlining_tests::uncompiled_callees_leave() {
        return false;
    }
    let Some(slots) = mutator.heap.position_of_machine_address(frame_address) else {
        return false;
    };
    #[cfg(debug_assertions)]
    let for_stress = named_as_decided(mutator, cell, frame_address, return_address);
    #[cfg(not(debug_assertions))]
    let for_stress = false;
    if mutator.heap.counted_depth() >= MAX_ACTIVATION_DEPTH {
        return false;
    }
    let top = mutator.heap.activation_stack_top();
    // Without room nothing is pushed, by a step no more than here.
    let Some(Ok(pushed)) = push_what_a_cell_names(mutator, cell, slots) else {
        return false;
    };
    let above = AboveStanding {
        registers: slots,
        header: slots.header(pushed.argument_count),
        past_slots: false,
        return_address,
    };
    let entry = entry_registers(mutator);
    held::hold_below_a_call(mutator, (entry, top), above, slots);
    // A factory's entry the miss leaf counted.
    left_for(mutator, pushed.activation, !pushed.is_factory, for_stress);
    mutator.jit.statistics.callees_from_cells += 1;
    true
}

/// What the run loop finds once machine code has left for `activation`, the
/// callee just pushed.
#[inline(always)]
fn left_for(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    counts_entry: bool,
    for_stress: bool,
) {
    #[cfg(debug_assertions)]
    if for_stress {
        mutator.stress.interpret_callees.act();
    }
    mutator.jit.interpreted_callee = Some(InterpretedCallee {
        activation,
        // A push that counts one may enter the machine code there is.
        counts_entry: counts_entry && !for_stress,
    });
    mutator.jit.statistics.interpreted_calls += 1;
    (mutator.jit.block).set(
        BlockWord::ExitKind.index(),
        ExitKind::CallInterpreted as u64,
    );
}

/// Holds what the cell names to what the send is decided to, and says whether
/// the callee has machine code the stress mode `INTERPRET_CALLEES` keeps the
/// call from.
#[cfg(debug_assertions)]
fn named_as_decided(
    mutator: &mut Mutator<'_>,
    cell: u64,
    frame_address: u64,
    return_address: u64,
) -> bool {
    #[cfg(test)]
    let counted = mutator.jit.counted_lookups();
    let receiver = mutator.heap.machine_callee_receiver();
    let found = found_by_cell(mutator, cell, receiver, |heap| heap.machine_callee_class());
    let for_stress = found.is_some_and(|found| {
        let address = return_address_of(return_address);
        let Some(call) = mutator.jit.return_call(address) else {
            unreachable!("internal: a send with a cell is made by an installed body");
        };
        let facts = unrecorded_send(mutator, frame_address, return_address);
        verify_found_by_cell(
            mutator,
            &found,
            &facts,
            (call.selector, call.argument_count),
        );
        mutator.jit.runs_for_stress(address, found.code())
    });
    #[cfg(test)]
    mutator.jit.count_lookups(counted);
    for_stress
}

/// A call refused for a callee without machine code.
struct Refused<'call> {
    call: &'call ReturnCall,
    return_address: u64,
    /// Where it placed its arguments, and that place's address.
    slots: StackPosition,
    frame_address: u64,
}

impl Refused<'_> {
    /// `call`, the call placed `arguments`.
    #[inline(always)]
    fn push_callee<'gc>(&self, mutator: &mut Mutator<'gc>, arguments: &[Value<'gc>]) -> bool {
        let Some(found) = self.found_by_its_cell(mutator) else {
            return self.push_decided(mutator, arguments);
        };
        let receiver = mutator.heap.machine_callee_receiver();
        let sent = Arguments::Values(&arguments);
        if !found.pushes_alone(mutator, receiver, sent, |mutator| {
            self.is_near_the_limit(mutator)
        }) {
            return false;
        }
        let step = found.act(mutator, (receiver, self.call.selector), sent);
        self.push(mutator, arguments, step, FoundBy::ACell)
    }

    /// `push_callee` for a call whose callee no cell named.
    #[cold]
    #[inline(never)]
    fn push_decided<'gc>(&self, mutator: &mut Mutator<'gc>, arguments: &[Value<'gc>]) -> bool {
        match self.decided(mutator, arguments) {
            Some(step) => self.push(mutator, arguments, Ok(step), FoundBy::TheSend),
            None => false,
        }
    }

    /// Pushes `step`'s activation, if it is one and the push raises nothing, and
    /// notes what stands below it. The step is lent until then and moved once,
    /// into the push.
    #[inline(always)]
    fn push<'gc>(
        &self,
        mutator: &mut Mutator<'gc>,
        arguments: &[Value<'gc>],
        step: Result<Step<'gc>, Signal<'gc>>,
        found_by: FoundBy,
    ) -> bool {
        let Ok(lent) = &step else {
            return false;
        };
        let mut block = None;
        let Some(callee) = Callee::pushed_by(mutator, lent, arguments.len(), &mut block) else {
            return false;
        };
        // The callee is what the code failed to call, whatever comes of it.
        mutator.jit.refused_for_an_uncompiled_callee = true;
        #[cfg(test)]
        if super::inlining_tests::uncompiled_callees_leave() {
            return false;
        }
        let Callee {
            code,
            past_slots,
            counts_entry,
        } = callee;
        let shift = if past_slots {
            self.call.argument_count
        } else {
            0
        };
        let registers = self.slots.register(u32::from(shift));
        if mutator.heap.counted_depth() >= MAX_ACTIVATION_DEPTH {
            return false;
        }
        let address = return_address_of(self.return_address);
        let for_stress = mutator.jit.runs_for_stress(address, code);
        let above = AboveStanding {
            registers,
            header: registers.header(code.argument_count),
            past_slots,
            return_address: self.return_address,
        };
        let top = mutator.heap.activation_stack_top();
        let counted = if mutator.jit.profile.is_some() {
            Counted::of_step(mutator, lent)
        } else {
            None
        };
        let place = Place::AboveStanding {
            registers,
            placed: !past_slots,
        };
        let Ok(step) = step else {
            unreachable!("internal: lent above");
        };
        let pushed =
            mutator.push_step_placed(step, Arguments::Values(&arguments), None, false, place);
        // Refused for want of room, which the push alone asks, with nothing
        // written.
        let Ok(activation) = pushed else {
            return false;
        };
        let entry = entry_registers(mutator);
        held::hold_below_a_call(mutator, (entry, top), above, self.slots);
        mutator.jit.refused_for_an_uncompiled_callee = false;
        left_for(mutator, activation, counts_entry, for_stress);
        mutator.jit.statistics.callees_from_cells += u64::from(found_by == FoundBy::ACell);
        if let Some(counted) = counted {
            // The call of a row is counted as the row's.
            if found_by != FoundBy::ARow {
                self.count_in_the_profile(mutator, &counted);
            }
            counted.count_entry(mutator);
        }
        true
    }

    /// What the cell the call went through names; `None` where none did, or one
    /// whose target pushes no activation.
    #[inline(always)]
    fn found_by_its_cell<'gc>(&self, mutator: &mut Mutator<'gc>) -> Option<Found<'gc>> {
        let cell = mutator.jit.block.get(BlockWord::RefusedCell.index());
        let receiver = mutator.heap.machine_callee_receiver();
        let found = found_by_cell(mutator, cell, receiver, |heap| heap.machine_callee_class())?;
        #[cfg(debug_assertions)]
        {
            #[cfg(test)]
            let counted = mutator.jit.counted_lookups();
            let facts = unrecorded_send(mutator, self.frame_address, self.return_address);
            let sent = (self.call.selector, self.call.argument_count);
            verify_found_by_cell(mutator, &found, &facts, sent);
            #[cfg(test)]
            mutator.jit.count_lookups(counted);
        }
        Some(found)
    }

    /// Whether an activation above the call is within the depth limit's reserve.
    fn is_near_the_limit(&self, mutator: &Mutator<'_>) -> bool {
        mutator.heap.counted_depth() + DEPTH_RESERVE >= MAX_ACTIVATION_DEPTH
            || (mutator.heap).is_within_the_reserve_of_the_limit_at(self.slots)
    }

    /// What the call has the interpreter push, decided as the interpreter
    /// decides it: for a send no cell named the callee of -- the miss leaf
    /// refused it --, a future's forcing and an initializer. `None` where that
    /// is not all it does.
    #[cold]
    #[inline(never)]
    fn decided<'gc>(
        &self,
        mutator: &mut Mutator<'gc>,
        arguments: &[Value<'gc>],
    ) -> Option<Step<'gc>> {
        let (running, program_counter) = self.running(mutator);
        if running.code.cached_send(program_counter as usize).is_some() {
            let facts = unrecorded_send(mutator, self.frame_address, self.return_address);
            return interpreted_step_at(
                mutator,
                &facts,
                Arguments::Values(&arguments),
                |mutator| self.is_near_the_limit(mutator),
            );
        }
        match running.code.instruction(program_counter as usize) {
            Instruction::ResolveFuture { .. } => {
                let operand = mutator.heap.machine_callee_receiver();
                let future = mutator.as_future(operand)?;
                Some(mutator.forcing(future))
            }
            _ => {
                let InitializerDecision { decided, .. } =
                    decide_initializer(mutator, &running, program_counter);
                decided.ok()
            }
        }
        .filter(|step| !matches!(step, Step::Value(_)))
    }

    /// The code the call lies in, and where.
    fn running(&self, mutator: &Mutator<'_>) -> (RunningCode, u32) {
        let Some(installed) = mutator.jit.returned_into(self.call) else {
            unreachable!("internal: a call returns into a body that lives");
        };
        let address = return_address_of(self.return_address);
        let running = mutator.jit.running_at(&installed, address);
        (running, self.call.program_counter)
    }

    /// Counts the call in the profile, by what found its callee without machine
    /// code.
    #[cold]
    #[inline(never)]
    fn count_in_the_profile(&self, mutator: &mut Mutator<'_>, callee: &Counted) {
        use crate::trace_events::profile::{Noted, count};

        let (running, program_counter) = self.running(mutator);
        let site = (Rc::clone(&running.code), program_counter as usize);
        let noted =
            (mutator.jit.profile.as_mut()).and_then(|profile| profile.take_noted(Some(&site)));
        let stub = match noted {
            _ if callee.is_block => DeclinedStub::Closure,
            Some(Noted::Declined(stub)) => stub,
            _ => DeclinedStub::Refusing,
        };
        let receiver = Some(callee.receiver);
        count(
            mutator,
            ProfileKind::CallInterpreted(stub),
            Some(site),
            receiver,
        );
    }
}

/// What a step's activation is laid by.
struct Callee<'step> {
    code: &'step CompiledCode,
    /// Whether it lies past the call's slots, as one that takes other
    /// arguments than the call placed does.
    past_slots: bool,
    counts_entry: bool,
}

impl Callee<'_> {
    /// `step`'s, for a call that placed `placed` arguments; `None` where the
    /// push would raise. A block's code is kept in `block`, since its step names
    /// the closure alone.
    ///
    /// The push counts the arguments again, for the interpreter's sends. Here the
    /// count says first whether missing machine code is what refused the call: a
    /// call of a wrong count is refused whatever the callee has, and its exit
    /// counts against the caller, as one for an uncompiled callee does not
    /// (`JitState::refused_for_an_uncompiled_callee`). A wrong list handed to
    /// `valueWithArguments:` comes here too and counts against none, since the
    /// list is the operation's argument, which is then left to the interpreter
    /// (`inline_cache::calls_a_row_at`).
    #[inline(always)]
    fn pushed_by<'step, 'gc>(
        mutator: &Mutator<'gc>,
        step: &'step Step<'gc>,
        placed: usize,
        block: &'step mut Option<Rc<CompiledCode>>,
    ) -> Option<Callee<'step>> {
        let (code, given) = match step {
            Step::Method {
                method, arguments, ..
            } => (&*method.code, arguments),
            Step::Block {
                closure, arguments, ..
            } => {
                let code = mutator.heap.closure_code(*closure)?;
                (&**block.insert(code), arguments)
            }
            Step::Factory {
                code, arguments, ..
            }
            | Step::Initializer {
                code, arguments, ..
            } => (&**code, arguments),
            _ => return None,
        };
        let (count, own) = match given {
            StepArguments::Send => (placed, true),
            StepArguments::ControlFlow => (0, false),
            StepArguments::Owned(values) => (values.len(), false),
        };
        (count == usize::from(code.argument_count)).then_some(Callee {
            code,
            // A level whose initializer takes nothing lies on the slots, as
            // its compiled body does (`leaves::initializer`).
            past_slots: !own && !(count == 0 && matches!(step, Step::Initializer { .. })),
            counts_entry: !matches!(step, Step::Factory { .. }),
        })
    }
}

/// What the profile counts of a callee, kept past the push that takes its step.
struct Counted {
    code: Rc<CompiledCode>,
    is_block: bool,
    receiver: DispatchId,
}

impl Counted {
    /// `step`'s, a step `Callee::pushed_by` has an answer for.
    #[cold]
    #[inline(never)]
    fn of_step<'gc>(mutator: &Mutator<'gc>, step: &Step<'gc>) -> Option<Counted> {
        let (code, receiver) = match step {
            Step::Method {
                method, receiver, ..
            } => (Rc::clone(&method.code), *receiver),
            Step::Block { closure, .. } => (
                mutator.heap.closure_code(*closure)?,
                Value::object(*closure),
            ),
            Step::Factory { class, code, .. } => (Rc::clone(code), Value::object(*class)),
            Step::Initializer { receiver, code, .. } => (Rc::clone(code), *receiver),
            _ => return None,
        };
        Some(Counted {
            code,
            is_block: matches!(step, Step::Block { .. }),
            receiver: mutator.heap.dispatch_id(receiver),
        })
    }
}

impl Counted {
    /// Counts the entry of the callee in the profile.
    #[cold]
    #[inline(never)]
    fn count_entry(self, mutator: &mut Mutator<'_>) {
        let entered = ProfileKind::InterpretedEntry(self.code.jit.profiled_state());
        let site = Some((self.code, 0));
        crate::trace_events::profile::count(mutator, entered, site, Some(self.receiver));
    }
}

/// What named the callee a push is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FoundBy {
    ACell,
    TheSend,
    /// A row machine code called (`RowCall`).
    ARow,
}

/// The call of a row that may push an activation (`MachineCall::Pushing`).
pub(super) struct RowCall<'call>(Refused<'call>);

impl<'call> RowCall<'call> {
    /// The call that returns to `return_address`, its arguments at
    /// `slots_address`; `None` where the depth limit or its reserve is near,
    /// whose error or termination is the interpreter's to raise.
    pub(super) fn made_by(
        mutator: &Mutator<'_>,
        call: &'call ReturnCall,
        return_address: u64,
        slots_address: u64,
    ) -> Option<RowCall<'call>> {
        let Some(slots) = mutator.heap.position_of_machine_address(slots_address) else {
            unreachable!("internal: a call's slots lie in the activation stack");
        };
        let asking = Refused {
            call,
            return_address,
            slots,
            frame_address: slots_address,
        };
        (!asking.is_near_the_limit(mutator)).then_some(RowCall(asking))
    }

    /// Pushes the activation `step` is, the row's answer to `arguments`, and says
    /// whether it did. Where a call pushes its return address, that lies in the
    /// word past the call's slots, which the frame pushed here takes: it stays
    /// there until the exit stub has taken it, and the frame's word is kept
    /// aside, where no collection comes between (`has_pushed`).
    pub(super) fn push<'gc>(
        &self,
        mutator: &mut Mutator<'gc>,
        arguments: &[Value<'gc>],
        step: Result<Step<'gc>, Signal<'gc>>,
    ) -> bool {
        let RowCall(refused) = self;
        let pushed = refused.push(mutator, arguments, step, FoundBy::ARow);
        if pushed {
            let position = (refused.slots).register(u32::from(refused.call.argument_count));
            let word = (mutator.heap).exchange_stack_word(position, refused.return_address);
            mutator.jit.under_the_return_address = Some((position, word));
        }
        pushed
    }
}

/// Whether a row pushed an activation for which the code has still to leave.
pub(super) fn waits_for_its_word(mutator: &Mutator<'_>) -> bool {
    mutator.jit.under_the_return_address.is_some()
}

/// Whether the call just refused is that of a row that pushed an activation:
/// then the exit is of kind `ExitKind::CallInterpreted`, and nothing else of it
/// is left to do once the frame has the word the return address lay in.
#[inline(always)]
pub(super) fn has_pushed(mutator: &mut Mutator<'_>) -> bool {
    let Some((position, word)) = mutator.jit.under_the_return_address.take() else {
        return false;
    };
    mutator.heap.exchange_stack_word(position, word);
    let kind = BlockWord::ExitKind.index();
    mutator
        .jit
        .block
        .set(kind, ExitKind::CallInterpreted as u64);
    true
}

/// Where the run loop goes on, the frames that called it held since `call`,
/// which it came into by `entered`: in the callee `call` pushed, at its first instruction.
pub(super) fn pushed(mutator: &mut Mutator<'_>, entered: EnteredBy) -> Resumption {
    held::entered_by(mutator, entered);
    let Some(callee) = mutator.jit.interpreted_callee.take() else {
        unreachable!("internal: an interpreted call pushed its callee");
    };
    let InterpretedCallee {
        activation,
        counts_entry,
    } = callee;
    if mutator.jit.withheld_by.is_some() {
        super::settle_after_exit(mutator);
    }
    Resumption::Pushed {
        activation,
        counts_entry,
    }
}
