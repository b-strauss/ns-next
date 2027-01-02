//! `Message>>sendTo:`'s leaf (`docs/design/core-library.md`, "Exceptions"):
//! a message sent to a receiver as an ordinary explicit-receiver send,
//! decided by `Mutator::decide_send` -- §5.5's lookupPublic, then
//! `doesNotUnderstand:` -- so that a message a program built reaches no
//! protected or private method. It answers the step the send decided,
//! which the run loop runs as any send's; it runs nothing itself. Within
//! a checked evaluation the send is decided by that evaluation's own copy
//! of the send path (`Mutator::decide_send_where_it_runs`), so that a
//! leaf or a setter the message reaches is checked as a send the
//! evaluation made itself (`interpreter::checked`).
//!
//! A message whose arguments are not as many as its selector takes is not
//! understood, whatever its receiver has: no method takes that selector
//! with that many arguments, and only the activation of a method written
//! in Newspeak counts them, so a leaf or a slot accessor would otherwise
//! read an argument that is not there or drop one that is, at exit status
//! 0.

use crate::Mutator;
use crate::builtins::primitive::MessagePrimitive;
use crate::interpreter::Arguments;
use crate::interpreter::{Signal, Step, StepArguments};
use crate::types::*;

/// Runs `primitive` on `subject`, a `Message`. `None` -- the kernel
/// method's failure block, which raises an `Error` -- for a subject that is
/// no `Message`, a selector that is no Symbol or arguments that are no
/// Array.
pub(crate) fn execute<'gc>(
    mutator: &mut Mutator<'gc>,
    primitive: MessagePrimitive,
    subject: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Result<Step<'gc>, Signal<'gc>>> {
    match primitive {
        MessagePrimitive::SendTo => {
            let receiver = arguments.first(&mutator.heap)?;
            let (selector, message_arguments) = message_parts(mutator, subject)?;
            let delivered = Arguments::Values(&message_arguments.as_slice());
            let decided = match mutator.heap.symbol_value(selector) {
                Some(interned) if interned.arity() == message_arguments.len() => {
                    mutator.decide_send_where_it_runs(receiver, interned, delivered)
                }
                // An interned selector given another number of arguments
                // than it takes: no method takes it with that many.
                Some(_) => mutator.decide_not_understood_send(receiver, selector, delivered),
                // A program-made symbol whose text nothing has interned:
                // no method, slot or class has that name, since every one
                // is interned, so nothing public answers it.
                None => mutator.decide_not_understood_send(receiver, selector, delivered),
            };
            Some(decided.map(|step| owning_the_message_arguments(step, message_arguments)))
        }
    }
}

/// `execute`'s step for a `sendTo:` machine code calls, its frames standing:
/// what the send decides, as long as that is an activation to push or a value
/// some leaf machine code calls answers. `Some(None)`, nothing changed, for a
/// send that does anything else, an error's included, which the interpreter
/// makes again from its start: a message may name a method that is a row the run
/// loop alone may run. The caller has made sure that the depth limit is not
/// near, whose reserve a `doesNotUnderstand:` takes.
#[cfg(ns_jit)]
pub(crate) fn decide_for_machine_code<'gc>(
    mutator: &mut Mutator<'gc>,
    subject: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Option<Step<'gc>>> {
    let receiver = arguments.first(&mutator.heap)?;
    let (selector, message_arguments) = message_parts(mutator, subject)?;
    let delivered = Arguments::Values(&message_arguments.as_slice());
    let decided = match mutator.heap.symbol_value(selector) {
        Some(interned) if interned.arity() == message_arguments.len() => {
            crate::interpreter::inline_cache::decide_public_for_machine_code(
                mutator, receiver, interned, delivered,
            )
        }
        _ => (mutator.decide_not_understood_send(receiver, selector, delivered)).ok(),
    };
    Some(decided.map(|step| owning_the_message_arguments(step, message_arguments)))
}

/// The selector, a Symbol, and the arguments `subject` holds, read from
/// the slots of the kernel's `Message` level of its class, a subclass's
/// instance included.
fn message_parts<'gc>(
    mutator: &Mutator<'gc>,
    subject: Value<'gc>,
) -> Option<(ObjectReference<'gc>, Vec<Value<'gc>>)> {
    let object = subject.as_object()?;
    let field = |name: &str| mutator.kernel_slot(object, BuiltinClass::Message, name);
    let selector = field("selector")?
        .as_object()
        .filter(|selector| mutator.heap.is_symbol(*selector))?;
    // `Message`'s factory holds nil and every other Collection as an
    // Array, so what is no Array here was given as no Collection.
    let message_arguments = mutator
        .heap
        .array_elements(field("arguments")?.as_object()?)?;
    Some((selector, message_arguments))
}

/// A step that activates something "with the send's own arguments" means
/// the message's here, not the arguments of the `sendTo:` send the run loop
/// delivers the step for.
fn owning_the_message_arguments<'gc>(
    mut step: Step<'gc>,
    message_arguments: Vec<Value<'gc>>,
) -> Step<'gc> {
    let arguments = match &mut step {
        Step::Method { arguments, .. }
        | Step::Block { arguments, .. }
        | Step::Factory { arguments, .. }
        | Step::Initializer { arguments, .. } => arguments,
        // These hold what they are activated with, and take none of a send's.
        Step::Value(_)
        | Step::SuperclassClause(_)
        | Step::ClauseEvaluation(_)
        | Step::MethodThen(_) => return step,
    };
    if matches!(arguments, StepArguments::Send) {
        *arguments = StepArguments::Owned(message_arguments);
    }
    step
}
