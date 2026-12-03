//! The interpreter's counting points in the trace's `profile` category
//! (`trace_events::profile`): each send the interpreter makes, by how it
//! was decided and run, and each body it pushes, by its state in the JIT.
//! Only the run loop's counting instantiation calls them (`vm::Counting`,
//! `vm::run_counting`), which `vm::run` enters for a whole host run while
//! the category is on, so that the program's instantiation compiles none
//! of them.
//!
//! A send's path notes what it decided as it goes -- the cache's answer,
//! a primitive's, a call into machine code -- each over the one before,
//! and the send is counted once, where the run loop has run it. Like the
//! leaves' counts, these record bodies, instruction indices, dispatch ids
//! and enums alone and name nothing, which the next flush does
//! (`profile::at_flush`); and they read the run's state without changing
//! it, so that the run is the same with and without the category
//! (`r[vm.machine.tracing-changes-nothing]`).

use std::rc::Rc;

use crate::Symbol;
use crate::Value;
use crate::heap::ActivationReference;
use crate::interpreter::resolve::{Chain, Resolved};
use crate::interpreter::{Arguments, FeedbackBase, Mutator, Signal, Step};
use crate::mixin::{DispatchId, MethodFastPath};
use crate::trace_events::profile::{self, ProfileKind, ProfileSite};
use crate::trace_events::{BodyState, SendOutcome};
use crate::vm::Plain;

/// The send the interpreter is about to decide, begun afresh: what an
/// earlier send noted is no part of it.
#[inline(always)]
pub(crate) fn begin_send(mutator: &mut Mutator<'_>) {
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.begin_send();
    }
}

/// The send being made was decided or run as `outcome` so far: noted
/// over whatever its path noted before.
#[inline(always)]
pub(crate) fn note_send_outcome(mutator: &mut Mutator<'_>, outcome: SendOutcome) {
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.note_send_outcome(outcome);
    }
}

/// The send being made acts on `receiver`: its application, by which the
/// send and the push it may make are counted.
#[inline(always)]
pub(crate) fn note_send_receiver<'gc>(mutator: &mut Mutator<'gc>, receiver: Value<'gc>) {
    let application = mutator.heap.dispatch_id(receiver);
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.note_send_receiver(application);
    }
}

/// `Mutator::act_with_base` in the counting instantiation: the receiver
/// noted, and a primitive's answer -- a primitive entry's, or a method's
/// whose fast path is a mirror row and whose leaf answered rather than
/// declined into the method's body -- noted as the send's outcome; the
/// act itself the program's. Out of line, so that the counting copy of
/// the send path adds nothing to the act inlined into every send.
#[inline(never)]
pub(crate) fn act_counted<'gc>(
    mutator: &mut Mutator<'gc>,
    resolved: Resolved<'gc>,
    feedback_base: FeedbackBase,
    receiver: Value<'gc>,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    note_send_receiver(mutator, receiver);
    let handler = matches!(
        resolved.chain(),
        Some(Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand)
    );
    let mut primitive = false;
    let mut mirror_method = None;
    match &resolved {
        Resolved::Primitive { .. } if !handler => primitive = true,
        Resolved::Method { method, .. }
            if !handler && matches!(method.fast_path(), Some(MethodFastPath::Mirror(_))) =>
        {
            mirror_method = Some(Rc::clone(method));
        }
        _ => {}
    }
    let acted =
        mutator.act_with_base::<Plain>(resolved, feedback_base, receiver, selector, arguments);
    if let Some(method) = mirror_method {
        // A leaf that declines activates the method's own body.
        primitive = !matches!(
            &acted,
            Ok(Step::Method { method: activated, .. }) if Rc::ptr_eq(activated, &method)
        );
    }
    if primitive {
        note_send_outcome(mutator, SendOutcome::Primitive);
    }
    acted
}

/// Counts the send just made at `site` by what its path noted: `uncached`
/// where no cache answered it.
#[inline(never)]
pub(crate) fn count_send(mutator: &mut Mutator<'_>, site: ProfileSite) {
    let Some(table) = mutator.jit.profile.as_ref() else {
        return;
    };
    let send = table.interpreted_send();
    count_interpreted_send(
        mutator,
        send.outcome.unwrap_or(SendOutcome::Uncached),
        site,
        send.receiver,
    );
}

/// Counts one send the interpreter made at `site`, decided and run as
/// `outcome`, to a receiver of the application `receiver` where it is
/// known.
pub(crate) fn count_interpreted_send(
    mutator: &mut Mutator<'_>,
    outcome: SendOutcome,
    site: ProfileSite,
    receiver: Option<DispatchId>,
) {
    profile::count(
        mutator,
        ProfileKind::InterpretedSend(outcome),
        Some(site),
        receiver,
    );
}

/// Counts the push of `callee`, which a send decided and the interpreter
/// runs from `program_counter`, by its body's state in the JIT and the
/// send's receiver.
#[inline(never)]
pub(crate) fn count_interpreted_entry(
    mutator: &mut Mutator<'_>,
    callee: ActivationReference,
    program_counter: usize,
) {
    let Some(table) = mutator.jit.profile.as_ref() else {
        return;
    };
    let receiver = table.interpreted_send().receiver;
    let code = mutator.heap.activation_code(callee);
    let state = if mutator.jit.is_enabled() {
        code.jit.profiled_state()
    } else {
        BodyState::JitOff
    };
    profile::count(
        mutator,
        ProfileKind::InterpretedEntry(state),
        Some((code, program_counter)),
        receiver,
    );
}
