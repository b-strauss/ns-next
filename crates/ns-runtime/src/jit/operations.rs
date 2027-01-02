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
//! value, declines or raises before it changed anything, or ends in an unwind, to
//! an activation or out of the run, which the run loop carries on from the
//! frames as they stand (`MachineCall::Unwinding`); so none is run a second time
//! after an effect. A row that runs a block or sends a message
//! (`MachineCall::Pushing`) has the activation pushed above the frames, as a
//! callee without machine code is (`interpreted_calls`).

use std::rc::Rc;

use crate::builtins::message::decide_for_machine_code;
use crate::builtins::primitive::MessagePrimitive;
use crate::builtins::primitive::{
    ActivationPrimitive, MachineCall, MirrorPrimitive, Primitive, mirror_entry,
};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::heap::{Value, Word};
use crate::interpreter::Arguments;
use crate::interpreter::Mutator;
use crate::interpreter::Step;
use crate::interpreter::mirror::{RowUnwind, StandingRowAnswer, run_leaf, run_standing};
use crate::types::NewspeakError;

use super::held::{self, AboveStanding};
use super::interpreted_calls::RowCall;
use super::leaves::{PlacedArguments, mirror_send};
use super::macro_assembler::Abi;
use super::materialize::{caller_of, return_address_of, return_address_place};
use super::standing::EnteredBy;
use super::stubs::{BlockWord, ExitKind};
use super::{Installed, Resumption, ReturnCall};

/// The code a call that returns to `return_address` lies in, an inlined
/// scope's own among them, and the program counter it is made at.
pub(super) fn asked_at(mutator: &Mutator<'_>, return_address: u64) -> (Rc<CompiledCode>, usize) {
    let asked_by = asked_by(mutator, return_address);
    let installed = mutator.jit.returned_into(&asked_by);
    asking(mutator, &asked_by, lent(&installed), return_address)
}

/// The call of a row that returns to `return_address`.
#[inline(always)]
fn asked_by(mutator: &Mutator<'_>, return_address: u64) -> ReturnCall {
    let Some(call) = (mutator.jit).return_call(return_address_of(return_address)) else {
        unreachable!("internal: a row's call returns into an installed body");
    };
    call
}

/// The body a row's call returns into, lent from where the lookup wrote it:
/// moved out, its narrow words would be read back wide, a load no store
/// forwards.
#[inline(always)]
fn lent(installed: &Option<Installed>) -> &Installed {
    let Some(installed) = installed else {
        unreachable!("internal: a row's call returns into a body that lives");
    };
    installed
}

/// `asked_at`, for the call `asked_by`, which lies in `installed`.
#[inline(always)]
fn asking(
    mutator: &Mutator<'_>,
    asked_by: &ReturnCall,
    installed: &Installed,
    return_address: u64,
) -> (Rc<CompiledCode>, usize) {
    let running = (mutator.jit).running_at(installed, return_address_of(return_address));
    (running.code, asked_by.program_counter as usize)
}

/// What a call of the operation leaf runs.
struct Asked<'gc> {
    row: MirrorPrimitive,
    count: u16,
    mirror: Value<'gc>,
    subject: Value<'gc>,
}

/// The row a call that `sent` so many arguments runs on what: that of the
/// `SendMirror` at `program_counter` of `code`, its mirror and its subject
/// handed over in the machine words, or the one `row_and_one` is one more than
/// the number of, whose method the send there calls: its receiver, handed over
/// as any stub's, is the subject, and its arguments are the row's.
fn asked_for<'gc>(
    mutator: &mut Mutator<'gc>,
    sent: u16,
    (code, program_counter): (&CompiledCode, usize),
    row_and_one: u64,
) -> Asked<'gc> {
    let Some(row) = row_of_a_method(row_and_one) else {
        let (row, count) = mirror_send(code, program_counter);
        return Asked {
            row,
            count,
            mirror: mutator.heap.machine_leaf_operand(0),
            subject: mutator.heap.machine_leaf_operand(1),
        };
    };
    Asked {
        row,
        count: sent,
        mirror: mutator.vm_mirror(),
        subject: mutator.heap.machine_callee_receiver(),
    }
}

/// The row whose method a call of the operation leaf that was handed
/// `row_and_one` runs; `None` for a mirror send's.
pub(super) fn row_of_a_method(row_and_one: u64) -> Option<MirrorPrimitive> {
    let row = row_and_one.checked_sub(1)?;
    let Ok(row) = u16::try_from(row) else {
        unreachable!("internal: a mirror row is numbered in 16 bits");
    };
    Some(MirrorPrimitive::from_index(row))
}

/// Whether the operation leaf, which answered no value, left the code with what
/// its row ended in, rather than declined.
pub(super) fn has_left(mutator: &Mutator<'_>) -> bool {
    mutator.jit.unwind.is_some() || super::interpreted_calls::has_pushed(mutator)
}

/// `Leaf::Operation`: runs the row of the `SendMirror` whose call returns to
/// `arguments[1]`, its arguments from the address `arguments[0]` on, its mirror
/// and its subject handed over in the machine words, with the compiled frames
/// standing; or, where `arguments[2]` says one (`asked_for`), the row of the
/// method the call there is of. Answers the row's value, `Word::ROW_DECLINED_BITS` where it
/// declined, and `Word::NO_VALUE_BITS`, nothing changed, where the interpreter
/// runs the send (`is_the_interpreters`).
pub(super) fn operation(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [slots_address, return_address, row_and_one] = arguments;
    let asked_by = asked_by(mutator, return_address);
    let installed = mutator.jit.returned_into(&asked_by);
    let installed = lent(&installed);
    let (code, program_counter) = asking(mutator, &asked_by, installed, return_address);
    let place = (&*code, program_counter);
    let Asked {
        row,
        count,
        mirror,
        subject,
    } = asked_for(mutator, asked_by.argument_count, place, row_and_one);
    debug_assert!(
        mirror_entry(row).machine_call.lies_on_the_slots(),
        "internal: a row is called so that says it is"
    );
    if is_the_interpreters(mutator, row, return_address) {
        return Word::NO_VALUE_BITS;
    }
    if mirror_entry(row).machine_call == MachineCall::Pushing {
        #[cfg(all(test, debug_assertions))]
        COUNTS.with_borrow_mut(|counts| counts.from_optimized += u64::from(installed.optimized));
        return pushing(
            mutator,
            row,
            &asked_by,
            (slots_address, count),
            return_address,
            [mirror, subject],
        );
    }
    #[cfg(all(test, debug_assertions))]
    COUNTS.with_borrow_mut(|counts| counts.from_optimized += u64::from(installed.optimized));
    let searches = matches!(
        mirror_entry(row).primitive,
        Primitive::Activation(ActivationPrimitive::NextHandler)
    );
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
    let answer = run_standing(mutator, row, mirror, subject, given);
    room.release();
    mutator.jit.statistics.operations_called += 1;
    if let StandingRowAnswer::Unwinds(unwind) = answer {
        // The call is refused, which has the exit stub ask what stands.
        mutator.jit.unwind = Some(UnwindOfARow::handed_over(mutator, unwind));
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
        StandingRowAnswer::Value(value) => {
            let answered = mutator.heap.machine_word_of(value);
            if searches && value.as_object().is_some() {
                let asked = mutator.heap.machine_word_of(subject);
                mutator.jit.handlers_found.note(asked, answered);
            }
            answered
        }
        StandingRowAnswer::Failed => {
            // It goes on at the failure block, which the return stub knows
            // nothing of.
            assert!(
                !leaves,
                "internal: a row declines before it has its caller leave its code"
            );
            Word::ROW_DECLINED_BITS
        }
        StandingRowAnswer::Unwinds(_) => {
            unreachable!("internal: an unwind leaves the stretch held, above")
        }
        StandingRowAnswer::Exit => Word::NO_VALUE_BITS,
    }
}

/// `operation` for a row that may push an activation: it reads no frame, so that
/// none is held for it. The activation is pushed above the frames here, which the
/// refused call then leaves for, as it does for one the exit stub asked for
/// (`interpreted_calls::leaves_for_the_pushed`).
#[inline(never)]
fn pushing<'gc>(
    mutator: &mut Mutator<'gc>,
    row: MirrorPrimitive,
    asked_by: &ReturnCall,
    (slots_address, count): (u64, u16),
    return_address: u64,
    [mirror, subject]: [Value<'gc>; 2],
) -> u64 {
    let Some(asking) = RowCall::made_by(mutator, asked_by, return_address, slots_address) else {
        return Word::NO_VALUE_BITS;
    };
    let mut room = PlacedArguments::room();
    let Some(values) = room.read(&mutator.heap, slots_address, count) else {
        unreachable!("internal: a call's slots lie in the activation stack");
    };
    let arguments = Arguments::Values(&values);
    // The step stays where it was written until the push takes it: each move of
    // it would read its narrow tag back wide.
    let decided = if !mutator.is_vm_mirror(mirror) {
        room.release();
        return Word::NO_VALUE_BITS;
    } else if matches!(
        mirror_entry(row).primitive,
        Primitive::Message(MessagePrimitive::SendTo)
    ) {
        match decide_for_machine_code(mutator, subject, arguments) {
            None => None,
            Some(Some(step)) => Some(Ok(step)),
            Some(None) => {
                room.release();
                return Word::NO_VALUE_BITS;
            }
        }
    } else {
        run_leaf(mutator, row, subject, arguments)
    };
    let word = match &decided {
        Some(Ok(Step::Value(value))) => Some(mutator.heap.machine_word_of(*value)),
        None if !mutator.futures_made => Some(Word::ROW_DECLINED_BITS),
        None | Some(Err(_)) => None,
        Some(Ok(_)) => {
            let Some(step) = decided else {
                unreachable!("internal: lent above");
            };
            let pushed = asking.push(mutator, values, step);
            mutator.jit.statistics.operations_pushed += u64::from(pushed);
            pushed.then_some(Word::NO_VALUE_BITS)
        }
    };
    room.release();
    mutator.jit.statistics.operations_called += u64::from(word.is_some());
    word.unwrap_or(Word::NO_VALUE_BITS)
}

/// The unwind a row ended in, between the row and the run loop, which nothing
/// that moves an object comes between: its frames and values as machine words.
pub(super) enum UnwindOfARow {
    Return {
        target: u64,
        value: u64,
    },
    Restart {
        target: u64,
    },
    /// The run ends, with this error.
    Terminate {
        selector: crate::Symbol,
        receiver: u64,
        subject: u64,
        class: crate::types::ErrorClass,
        message: Box<str>,
    },
}

impl UnwindOfARow {
    fn handed_over<'gc>(mutator: &Mutator<'gc>, unwind: RowUnwind<'gc>) -> UnwindOfARow {
        let heap = &mutator.heap;
        match unwind {
            RowUnwind::Return(target, value) => UnwindOfARow::Return {
                target: heap.frame_word(target),
                value: heap.machine_word_of(value),
            },
            RowUnwind::Restart(target) => UnwindOfARow::Restart {
                target: heap.frame_word(target),
            },
            RowUnwind::Terminate(error) => {
                let NewspeakError {
                    selector,
                    receiver,
                    subject,
                    class,
                    message,
                } = *error;
                UnwindOfARow::Terminate {
                    selector,
                    receiver: heap.machine_word_of(receiver),
                    subject: heap.machine_word_of(subject),
                    class,
                    message,
                }
            }
        }
    }

    fn taken_up<'gc>(self, mutator: &Mutator<'gc>) -> RowUnwind<'gc> {
        let heap = &mutator.heap;
        let frame = |target| {
            let target = heap.machine_value(target).as_object();
            let Some(target) = target.and_then(|object| heap.object_frame(object)) else {
                unreachable!("internal: an unwind's target is a frame");
            };
            target
        };
        match self {
            UnwindOfARow::Return { target, value } => {
                RowUnwind::Return(frame(target), heap.machine_value(value))
            }
            UnwindOfARow::Restart { target } => RowUnwind::Restart(frame(target)),
            UnwindOfARow::Terminate {
                selector,
                receiver,
                subject,
                class,
                message,
            } => RowUnwind::Terminate(Box::new(NewspeakError {
                selector,
                receiver: heap.machine_value(receiver),
                subject: heap.machine_value(subject),
                class,
                message,
            })),
        }
    }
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

/// The unwind `left_for_the_unwind` left. The frame
/// that called the row is on top of the stack, as if what it called had just
/// been popped, from which the unwind goes on (`Mutator::uncover_for_unwind`).
pub(super) fn take_unwind<'gc>(mutator: &mut Mutator<'gc>) -> RowUnwind<'gc> {
    let Some(unwind) = mutator.jit.unwind.take() else {
        unreachable!("internal: a stretch left for an unwind says which");
    };
    unwind.taken_up(mutator)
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
/// (`held::set_register`) and until machine code is left (`enter_block`), which
/// it is before any object moves and before any code or class changes.
///
/// A search goes on from what it found last, so that one that begins anywhere
/// else is another, and takes the place of the last. So they are never more
/// than the handlers one search passes, whether it found one that handles the
/// exception or none and however often a program signals.
#[derive(Default)]
pub(super) struct HandlersFound {
    answers: IdentityMap<u64, u64>,
    /// The last answer, where there is one.
    last: u64,
}

/// The most answers it keeps the room for: clearing a table goes over its room,
/// which a search past many handlers would leave to every later one.
const ROOM_OF_HANDLERS_FOUND: usize = 32;

impl HandlersFound {
    fn note(&mut self, asked: u64, answered: u64) {
        if asked != self.last {
            self.forget();
        }
        self.answers.insert(asked, answered);
        self.last = answered;
        #[cfg(all(test, debug_assertions))]
        COUNTS.with_borrow_mut(|counts| {
            counts.most_handlers = counts.most_handlers.max(self.answers.len());
        });
    }

    #[inline(always)]
    pub(super) fn forget(&mut self) {
        if !self.answers.is_empty() {
            self.empty();
        }
    }

    fn empty(&mut self) {
        if self.answers.capacity() > ROOM_OF_HANDLERS_FOUND {
            self.answers = IdentityMap::default();
        } else {
            #[cfg(all(test, debug_assertions))]
            COUNTS.with_borrow_mut(|counts| counts.cleared += self.answers.capacity() as u64);
            self.answers.clear();
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }

    /// How many answers it has room for.
    #[cfg(all(test, debug_assertions))]
    pub(super) fn room(&self) -> usize {
        self.answers.capacity()
    }
}

/// What the tests count of the rows alone, apart from the counts of all that
/// machine code does.
#[cfg(all(test, debug_assertions))]
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Counts {
    /// Rows called from optimized code.
    pub(crate) from_optimized: u64,
    /// Rows the stress mode `INTERPRET_CALLEES` had the interpreter run.
    pub(crate) kept: u64,
    /// Exits the stress mode `FORCE_DEOPTS` forced before the call of a row.
    pub(crate) forced_exits: u64,
    /// Polls the stress mode `EXIT_LOOPS` left at in a scope that calls a row.
    pub(crate) polls_left: u64,
    /// The most answers `HandlersFound` held at once.
    pub(crate) most_handlers: usize,
    /// The room it went over to clear them.
    pub(crate) cleared: u64,
    /// The most frames that stood in one optimized copy as a forward began.
    pub(crate) in_one_copy: usize,
}

#[cfg(all(test, debug_assertions))]
thread_local! {
    pub(crate) static COUNTS: std::cell::RefCell<Counts> =
        const { std::cell::RefCell::new(Counts {
            from_optimized: 0,
            kept: 0,
            forced_exits: 0,
            polls_left: 0,
            most_handlers: 0,
            cleared: 0,
            in_one_copy: 0,
        }) };
}

/// Notes how many frames stand in one copy as a forward begins
/// (`Counts::in_one_copy`).
#[cfg(all(test, debug_assertions))]
pub(crate) fn count_standing_at_a_forward(mutator: &mut Mutator<'_>) {
    let (_, most) = held::frames_held(mutator);
    let frames = most.map_or(0, |(_, frames)| frames);
    COUNTS.with_borrow_mut(|counts| counts.in_one_copy = counts.in_one_copy.max(frames));
}

/// Whether the instruction of `code` at `index` calls a row.
#[cfg(all(test, debug_assertions))]
fn calls_a_row(code: &crate::bytecode::CompiledCode, index: usize) -> bool {
    matches!(
        code.instruction(index),
        crate::bytecode::Instruction::SendMirror { primitive, .. }
            if mirror_entry(primitive).machine_call.lies_on_the_slots()
    )
}

/// Counts an exit `FORCE_DEOPTS` forced, if `activation` stands at the call of
/// a row: one anywhere else in the same code says nothing of that call's own
/// countdown.
#[cfg(all(test, debug_assertions))]
pub(super) fn count_forced_at_a_row(
    mutator: &Mutator<'_>,
    activation: crate::heap::ActivationReference,
) {
    let code = mutator.heap.activation_code(activation);
    if calls_a_row(&code, mutator.heap.activation_program_counter(activation)) {
        COUNTS.with_borrow_mut(|counts| counts.forced_exits += 1);
    }
}

/// Counts a poll `EXIT_LOOPS` left at, if `activation` runs code that calls a
/// row, since no poll is at one.
#[cfg(all(test, debug_assertions))]
pub(super) fn count_poll_beside_a_row(
    mutator: &Mutator<'_>,
    activation: crate::heap::ActivationReference,
) {
    let code = mutator.heap.activation_code(activation);
    if (0..code.instruction_count()).any(|index| calls_a_row(&code, index)) {
        COUNTS.with_borrow_mut(|counts| counts.polls_left += 1);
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
    let handler = *mutator.jit.handlers_found.answers.get(&asked)?;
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
        #[cfg(all(test, debug_assertions))]
        COUNTS.with_borrow_mut(|counts| counts.kept += 1);
        return true;
    }
    #[cfg(not(debug_assertions))]
    let _ = return_address;
    false
}

#[cfg(test)]
thread_local! {
    /// What an interpreter made on this thread begins
    /// `JitState::searches_stand` as.
    pub(super) static SEARCHES_STAND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `run` twice: with the searches its hook comes before
/// (`JitState::before_search`) run by the interpreter, above the compiled
/// frames, and as they run without a hook, called by the topmost of those.
#[cfg(all(test, debug_assertions))]
pub(super) fn searching_each_way(run: impl Fn()) {
    for stands in [false, true] {
        SEARCHES_STAND.set(stands);
        run();
    }
    SEARCHES_STAND.set(false);
}
