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
use crate::interpreter::inline_cache::interpreted_step_at;
use crate::interpreter::{
    Arguments, DEPTH_RESERVE, MAX_ACTIVATION_DEPTH, Mutator, Step, StepArguments,
};
use crate::mixin::DispatchId;
use crate::trace_events::{DeclinedStub, ProfileKind};

use super::held::{self, AboveStanding};
use super::leaves::{InitializerDecision, decide_initializer, unrecorded_send};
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
///   arity that is refused;
/// - a debugger follows every frame as it is popped (`held::may_stand`).
///
/// Costs the decision of one send and the push of one frame, however many
/// frames stand.
#[cold]
#[inline(never)]
pub(super) fn call(mutator: &mut Mutator<'_>, frame_address: u64) -> bool {
    let block = &mutator.jit.block;
    let return_address = block.get(BlockWord::RefusedReturnAddress.index());
    let address = return_address_of(return_address);
    // The call stub's, whose caller is the interpreter's.
    let Some(call) = mutator.jit.return_call(address) else {
        return false;
    };
    let Some(slots) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let Some(installed) = mutator.jit.returned_into(&call) else {
        unreachable!("internal: a call returns into a body that lives");
    };
    let running = mutator.jit.running_at(&installed, address);
    let arguments: Option<Vec<Value<'_>>> = (0..call.argument_count)
        .map(|position| mutator.heap.machine_frame_value(frame_address, position))
        .collect();
    let Some(arguments) = arguments else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let Some(step) = decided(
        mutator,
        (frame_address, slots),
        return_address,
        (&call, &running),
        &arguments,
    ) else {
        return false;
    };
    let Some(callee) = Callee::pushed_by(mutator, &step, &arguments) else {
        return false;
    };
    // The callee is what the code failed to call, whatever comes of it.
    mutator.jit.refused_for_an_uncompiled_callee = true;
    let entry = entry_registers(mutator);
    let shift = if callee.past_slots {
        call.argument_count
    } else {
        0
    };
    let registers = slots.register(u32::from(shift));
    #[cfg(test)]
    if super::inlining_tests::every_frame_is_rebuilt() {
        return false;
    }
    if mutator.heap.counted_depth() >= MAX_ACTIVATION_DEPTH
        || !mutator.heap.has_ordinary_room_at(registers, &callee.code)
        || !held::may_stand(mutator, entry, registers)
    {
        return false;
    }
    let for_stress = mutator.jit.runs_for_stress(address, &callee.code);
    let above = AboveStanding {
        registers,
        header: registers.header(callee.code.argument_count),
        past_slots: callee.past_slots,
        return_address,
    };
    let Some(activation) = push(mutator, above, entry, step, &arguments) else {
        return false;
    };
    mutator.jit.refused_for_an_uncompiled_callee = false;
    mutator.jit.interpreted_callee = Some(InterpretedCallee {
        activation,
        // A push that counts one may enter the machine code there is.
        counts_entry: callee.counts_entry && !for_stress,
    });
    #[cfg(debug_assertions)]
    if for_stress {
        mutator.stress.interpret_callees.act();
    }
    mutator.jit.statistics.interpreted_calls += 1;
    if mutator.jit.profile.is_some() {
        let site = (Rc::clone(&running.code), call.program_counter as usize);
        count_in_the_profile(mutator, site, &callee);
    }
    (mutator.jit.block).set(
        BlockWord::ExitKind.index(),
        ExitKind::CallInterpreted as u64,
    );
    true
}

/// What the call that `call` describes, of the code `running`, its callee's
/// register 0 at `slots`, has the interpreter push; `None` where that is not
/// all it does.
fn decided<'gc>(
    mutator: &mut Mutator<'gc>,
    (frame_address, slots): (u64, StackPosition),
    return_address: u64,
    (call, running): (&ReturnCall, &RunningCode),
    arguments: &[Value<'gc>],
) -> Option<Step<'gc>> {
    let program_counter = call.program_counter;
    if running.code.cached_send(program_counter as usize).is_some() {
        let facts = unrecorded_send(mutator, frame_address, return_address);
        let near_the_limit = mutator.heap.counted_depth() + DEPTH_RESERVE >= MAX_ACTIVATION_DEPTH
            || (mutator.heap).is_within_the_reserve_of_the_limit_at(slots);
        return interpreted_step_at(
            mutator,
            &facts,
            Arguments::Values(&arguments),
            near_the_limit,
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
                decide_initializer(mutator, running, program_counter);
            decided.ok()
        }
    }
    .filter(|step| !matches!(step, Step::Value(_)))
}

/// What a step's activation is laid by.
struct Callee {
    code: Rc<CompiledCode>,
    /// Whether it lies past the call's slots, as one that takes other
    /// arguments than the call placed does.
    past_slots: bool,
    counts_entry: bool,
    is_block: bool,
    receiver: DispatchId,
}

impl Callee {
    /// `step`'s, for a call that placed `arguments`; `None` where the push
    /// would raise.
    fn pushed_by<'gc>(
        mutator: &Mutator<'gc>,
        step: &Step<'gc>,
        arguments: &[Value<'gc>],
    ) -> Option<Callee> {
        let (code, given, receiver) = match step {
            Step::Method {
                method,
                arguments,
                receiver,
                ..
            } => (Rc::clone(&method.code), arguments, *receiver),
            Step::Block {
                closure, arguments, ..
            } => (
                mutator.heap.closure_code(*closure)?,
                arguments,
                Value::object(*closure),
            ),
            Step::Factory {
                class,
                code,
                arguments,
            } => (Rc::clone(code), arguments, Value::object(*class)),
            Step::Initializer {
                receiver,
                code,
                arguments,
                ..
            } => (Rc::clone(code), arguments, *receiver),
            _ => return None,
        };
        let (count, own) = match given {
            StepArguments::Send => (arguments.len(), true),
            StepArguments::ControlFlow => (0, false),
            StepArguments::Owned(values) => (values.len(), false),
        };
        (count == usize::from(code.argument_count)).then(|| Callee {
            code,
            // A level whose initializer takes nothing lies on the slots, as
            // its compiled body does (`leaves::initializer`).
            past_slots: !own && !(count == 0 && matches!(step, Step::Initializer { .. })),
            counts_entry: !matches!(step, Step::Factory { .. }),
            is_block: matches!(step, Step::Block { .. }),
            receiver: mutator.heap.dispatch_id(receiver),
        })
    }
}

/// Pushes `step`'s activation where `above` lays it, above the stretch of
/// compiled frames whose outermost has its register 0 at `entry`, and notes
/// that they stand below it; `None`, the stack as it was, for a push that
/// raises.
fn push<'gc>(
    mutator: &mut Mutator<'gc>,
    above: AboveStanding,
    entry: StackPosition,
    step: Step<'gc>,
    arguments: &[Value<'gc>],
) -> Option<ActivationReference> {
    let extent = mutator.heap.stack_extent();
    let Some(innermost) = mutator.heap.top_activation() else {
        unreachable!("internal: machine code is entered from a frame");
    };
    held::stand_below(mutator, entry, above);
    mutator.heap.view_frames_below(innermost, above.registers);
    let pushed = mutator.push_step_placed(step, Arguments::Values(&arguments), None, false, None);
    let Ok(activation) = pushed else {
        mutator.heap.restore_stack_extent(extent);
        held::stand_below_none(mutator);
        return None;
    };
    mutator.heap.lay_above_standing(activation, extent);
    Some(activation)
}

/// Where the run loop goes on, the frames that called it held, which it came
/// into by `entered`: in the callee `call` pushed, at its first instruction.
pub(super) fn pushed(mutator: &mut Mutator<'_>, entered: EnteredBy) -> Resumption {
    let held = held::hold(mutator, entered);
    debug_assert!(
        held,
        "internal: an interpreted call's caller stands below it"
    );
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
    if counts_entry {
        Resumption::Pushed { activation }
    } else {
        Resumption::Interpreted {
            activation,
            program_counter: 0,
        }
    }
}

/// Counts in the profile the call `site` makes of a callee the interpreter
/// runs, by what found it without machine code, and the entry of `callee`.
#[cold]
#[inline(never)]
fn count_in_the_profile(
    mutator: &mut Mutator<'_>,
    site: (Rc<CompiledCode>, usize),
    callee: &Callee,
) {
    use crate::trace_events::profile::{Noted, count};

    let noted = (mutator.jit.profile.as_mut()).and_then(|profile| profile.take_noted(Some(&site)));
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
    let entered = ProfileKind::InterpretedEntry(callee.code.jit.profiled_state());
    let site = (Rc::clone(&callee.code), 0);
    count(mutator, entered, Some(site), receiver);
}
