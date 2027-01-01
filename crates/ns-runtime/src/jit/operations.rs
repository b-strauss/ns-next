//! The mirror rows machine code calls with its frames standing
//! (`MachineCall::Standing`; `docs/design/execution.md`, "A row called with
//! the frames standing"): what an exception's search asks of the activations
//! it passes. HotSpot enters its runtime so (`JRT_ENTRY`,
//! `prior-art/jdk/src/hotspot/share/runtime/interfaceSupport.inline.hpp`) and
//! V8 a runtime function (`CEntry`,
//! `prior-art/v8/src/builtins/x64/builtins-x64.cc`): the code calls, its frame
//! described at the call, and goes on behind it.
//!
//! The sender waits for the row as it waits for any callee, by the return
//! address on its argument slots, and every compiled frame below as its own
//! call left it. While the row runs they are a held stretch (`jit::held`)
//! whose callee is the call, so that it reads each as the interpreter's rows
//! do, where it stands and only when it is asked for. So a row costs what it
//! reads, however many frames stand below that.
//!
//! No row run here runs Newspeak code, pushes or collects, and each answers a
//! value, declines before it changed anything, or ends in an unwind, which the
//! run loop carries on from the frames as they stand
//! (`MachineCall::Unwinding`); so none is run a second time after an effect.

use std::rc::Rc;

use crate::builtins::primitive::{ActivationPrimitive, MirrorPrimitive, Primitive, mirror_entry};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::heap::{Value, Word};
use crate::interpreter::Arguments;
use crate::interpreter::mirror::{MachineMirrorAnswer, send_inlined_for_machine_code};
use crate::interpreter::{Mutator, Signal};

use super::held::{self, AboveStanding};
use super::leaves::{PlacedArguments, mirror_send};
use super::macro_assembler::Abi;
use super::materialize::{caller_of, return_address_of, return_address_place};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, ExitKind};
use super::{Installed, Resumption, ReturnCall};

/// The code a call that returns to `return_address` lies in, an inlined
/// scope's own among them, and the program counter it is made at.
pub(super) fn asked_at(mutator: &Mutator<'_>, return_address: u64) -> (Rc<CompiledCode>, usize) {
    let (_, _, asked) = asking(mutator, return_address);
    asked
}

/// The call that returns to `return_address`, the body it lies in, and
/// `asked_at`.
fn asking(
    mutator: &Mutator<'_>,
    return_address: u64,
) -> (ReturnCall, Installed, (Rc<CompiledCode>, usize)) {
    let address = return_address_of(return_address);
    let Some(call) = mutator.jit.return_call(address) else {
        unreachable!("internal: a row's call returns into an installed body");
    };
    let Some(installed) = mutator.jit.returned_into(&call) else {
        unreachable!("internal: a row's call returns into a body that lives");
    };
    let running = mutator.jit.running_at(&installed, address);
    (
        call,
        installed,
        (running.code, call.program_counter as usize),
    )
}

/// `Leaf::Operation`: runs the row of the `SendMirror` whose call returns to
/// `arguments[1]`, its arguments from the address `arguments[0]` on, its mirror
/// and its subject handed over in the machine words, with the compiled frames
/// standing. Answers the row's value, `Word::ROW_DECLINED_BITS` where it
/// declined, and `Word::NO_VALUE_BITS`, nothing changed, where the interpreter
/// runs the send (`is_the_interpreters`).
pub(super) fn operation(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [slots_address, return_address, _] = arguments;
    let (asked_by, installed, (code, program_counter)) = asking(mutator, return_address);
    let (row, count) = mirror_send(&code, program_counter);
    debug_assert!(
        mirror_entry(row).machine_call.lies_on_the_slots(),
        "internal: a row is called so that says it is"
    );
    if is_the_interpreters(mutator, row, return_address) {
        return Word::NO_VALUE_BITS;
    }
    let searches = matches!(
        mirror_entry(row).primitive,
        Primitive::Activation(ActivationPrimitive::NextHandler)
    );
    let subject = mutator.heap.machine_leaf_operand(1);
    if searches && let Some(handler) = found_before(mutator, subject) {
        mutator.jit.statistics.operations_called += 1;
        return handler;
    }
    let Some(slots) = mutator.heap.position_of_machine_address(slots_address) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let mut room = PlacedArguments::room();
    let Some(values) = room.read(&mutator.heap, slots_address, count) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let mirror = mutator.heap.machine_leaf_operand(0);
    let call = AboveStanding {
        registers: slots,
        header: slots.header(count),
        past_slots: false,
        return_address,
    };
    let window = caller_of(slots, false, &asked_by);
    let window_end = window.register(installed.layout.extent);
    held::hold_while_asked(mutator, call, window_end);
    let given = Arguments::Values(&values);
    let answer = send_inlined_for_machine_code(mutator, row, mirror, subject, given);
    room.release();
    mutator.jit.statistics.operations_called += 1;
    if let MachineMirrorAnswer::Returns(target, value) = answer {
        // The call is refused, which has the exit stub ask what stands.
        mutator.jit.unwind = Some(UnwindOfARow {
            target: mutator.heap.frame_word(target),
            value: mutator.heap.machine_word_of(value),
        });
        return Word::NO_VALUE_BITS;
    }
    let returns_to = held::goes_on(mutator);
    let leaves = returns_to != return_address;
    if leaves {
        // The sender itself is to leave its code at the return: its value
        // goes through the return stub.
        if Abi::host().calls_push() {
            let place = return_address_place(slots, count);
            mutator.heap.set_walked_word(place, returns_to);
        } else {
            let word = BlockWord::StubReturnAddress.index();
            mutator.jit.block.set(word, returns_to);
        }
    }
    match answer {
        MachineMirrorAnswer::Value(value) => {
            let answered = mutator.heap.machine_word_of(value);
            if searches && value.as_object().is_some() {
                let asked = mutator.heap.machine_word_of(subject);
                mutator.jit.handlers_found.0.insert(asked, answered);
            }
            answered
        }
        // It goes on at the failure block, which the return stub knows
        // nothing of: the send runs again, as a row that declined may.
        MachineMirrorAnswer::Failed if leaves => Word::NO_VALUE_BITS,
        MachineMirrorAnswer::Failed => Word::ROW_DECLINED_BITS,
        MachineMirrorAnswer::Returns(..) => {
            unreachable!("internal: an unwind leaves the stretch held, above")
        }
        MachineMirrorAnswer::Exit => Word::NO_VALUE_BITS,
    }
}

/// The unwind a row ended in, between the row and the run loop, which nothing
/// that moves an object comes between.
pub(super) struct UnwindOfARow {
    /// The word of the frame it ends at, and of the value that one returns.
    target: u64,
    value: u64,
}

/// Whether the call just refused is that of a row that ended in an unwind: then
/// its frames stand as the row left them, held, nothing of the exit is left to
/// do, and its kind is `ExitKind::Unwinds`. The row has run and is not run
/// again.
#[inline(always)]
pub(super) fn leaves_for_the_unwind(mutator: &mut Mutator<'_>) -> bool {
    if mutator.jit.unwind.is_none() {
        return false;
    }
    let kind = BlockWord::ExitKind.index();
    mutator.jit.block.set(kind, ExitKind::Unwinds as u64);
    true
}

/// Where the run loop goes on once machine code it came into by `entered` left
/// for a row's unwind: in that.
pub(super) fn left_for_the_unwind(mutator: &mut Mutator<'_>, entered: EnteredBy) -> Resumption {
    held::stays_held(mutator, entered);
    mutator.jit.statistics.operations_unwound += 1;
    if mutator.jit.withheld_by.is_some() {
        super::settle_after_exit(mutator);
    }
    Resumption::Unwinds
}

/// The unwind `left_for_the_unwind` left, as the signal the interpreter's row
/// raises. The frame that called the row is on top of the stack, as if what it
/// called had just been popped, and the unwind takes off what it only passes
/// (`Mutator::uncover_for_unwind`).
pub(super) fn take_unwind<'gc>(mutator: &mut Mutator<'gc>) -> Signal<'gc> {
    let Some(UnwindOfARow { target, value }) = mutator.jit.unwind.take() else {
        unreachable!("internal: a stretch left for an unwind says which");
    };
    let value = mutator.heap.machine_value(value);
    let target = mutator.heap.machine_value(target).as_object();
    let Some(target) = target.and_then(|object| mutator.heap.object_frame(object)) else {
        unreachable!("internal: an unwind's target is a frame");
    };
    mutator.uncover_for_unwind(target);
    Signal::Return(target, value)
}

/// The `on:do:` activations that searches for a handler answered, each by the
/// activation the search began at, as machine words.
///
/// A signal searches the same stretch of the stack twice: to find the handler,
/// and, once one is found, for the array of those it passed. The interpreter's
/// second walk goes over frames that are read already; a row called with the
/// frames standing forgets them, since what called it goes on and returns.
///
/// What lies below an activation that still runs waits for it, so only what is
/// written from outside changes what its search finds: whether an `on:do:` is
/// enabled. So an answer holds until a register of a waiting frame is written
/// (`held::set_register`), until machine code is left, and until words may name
/// what has moved (`held::forget_what_was_read`). A handler's invocation
/// disables what its search passed, so that no more are kept than one search
/// finds.
#[derive(Default)]
pub(super) struct HandlersFound(IdentityMap<u64, u64>);

impl HandlersFound {
    #[inline(always)]
    pub(super) fn forget(&mut self) {
        if !self.0.is_empty() {
            self.0.clear();
        }
    }
}

/// The word of the handler the search from the activation `subject` found last,
/// if it still does.
fn found_before<'gc>(mutator: &Mutator<'gc>, subject: Value<'gc>) -> Option<u64> {
    // A test's hook runs before each search.
    #[cfg(test)]
    if mutator.jit.before_search.is_some() {
        return None;
    }
    let asked = mutator.heap.machine_word_of(subject);
    let handler = *mutator.jit.handlers_found.0.get(&asked)?;
    let frame = mutator.heap.object_frame(subject.as_object()?)?;
    mutator.heap.physical_frame_of_frame(frame)?;
    Some(handler)
}

/// Whether the interpreter runs `row`, which the call that returns to
/// `return_address` asks for: while the debugger evaluates an expression, whose
/// rows a checked evaluation holds to their effects; the report of a caught
/// exception to a debugger, whose stop is due at the send's own safepoint; and
/// for a call from optimized code under the stress mode `INTERPRET_CALLEES`,
/// as for a callee it keeps from its machine code.
fn is_the_interpreters(
    mutator: &mut Mutator<'_>,
    row: MirrorPrimitive,
    return_address: u64,
) -> bool {
    let reports = matches!(
        mirror_entry(row).primitive,
        Primitive::Activation(ActivationPrimitive::ExceptionCaught)
    );
    if mutator.breakpoints.evaluating() || reports && mutator.breakpoints.attached() {
        return true;
    }
    #[cfg(test)]
    if mutator.jit.before_search.is_some() && !mutator.jit.searches_stand {
        return true;
    }
    #[cfg(debug_assertions)]
    if mutator
        .jit
        .keeps_an_operation(return_address_of(return_address))
    {
        mutator.stress.interpret_callees.act();
        return true;
    }
    #[cfg(not(debug_assertions))]
    let _ = return_address;
    false
}

#[cfg(test)]
thread_local! {
    /// What an interpreter made on this thread begins `JitState::searches_stand`
    /// as.
    pub(super) static SEARCHES_STAND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `run` twice: with the searches its hook comes before
/// (`JitState::before_search`) run by the interpreter, above the compiled frames,
/// and as they run without a hook, called by the topmost of those.
#[cfg(all(test, debug_assertions))]
pub(super) fn searching_each_way(run: impl Fn()) {
    for stands in [false, true] {
        SEARCHES_STAND.set(stands);
        run();
    }
    SEARCHES_STAND.set(false);
}
