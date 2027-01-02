//! The activation leaves `Kernel.ns`'s `Exception` is built on
//! (`docs/design/core-library.md`, "Exceptions"): the running
//! activation as an object, its sender, the registers an `on:do:`
//! activation's marker names, and the three ways out -- a return from an
//! activation, a restart of one, and the termination an unhandled
//! exception ends in. The last three answer a signal, which the one
//! unwinder carries out (`interpreter::unwind`); no leaf here unwinds
//! anything itself. Two more report the search's outcome to an attached
//! debugger, whose exception breakpoints they decide
//! (`debugger::exceptions`).

use crate::interpreter::Arguments;
use std::rc::Rc;

use crate::builtins::primitive::{ActivationPrimitive, Primitive};
use crate::bytecode::UnwindMarker;
use crate::heap::walk::ScopeCursor;
use crate::heap::{ActivationReference, FrameReference};
use crate::interpreter::{Signal, Step, unwind};
use crate::jit::held;
use crate::types::*;
use crate::{Mutator, Symbol};

/// Runs `primitive` on `subject`. `None` -- the kernel method's failure
/// block -- for a subject or an argument of the wrong shape.
pub(crate) fn execute<'gc>(
    mutator: &mut Mutator<'gc>,
    primitive: ActivationPrimitive,
    subject: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Result<Step<'gc>, Signal<'gc>>> {
    match primitive {
        // The top activation is the kernel method making the mirror send:
        // a mirror send runs its leaf without an activation of its own,
        // under both lowerings. Never sent from a forwarder, which has no
        // activation either and would answer its caller's. A host's own
        // send to the mirror runs with no activation at all, and declines.
        ActivationPrimitive::Current => {
            let top = mutator.heap.top_activation()?;
            Some(Ok(Step::Value(activation_object(mutator, top))))
        }
        ActivationPrimitive::InheritsMixinOf => {
            let inherits = inherits_mixin_of(mutator, subject, arguments)?;
            crate::interpreter::future::declines_for_a_future(
                mutator,
                Primitive::Activation(primitive),
                inherits,
                subject,
                arguments,
            )
            .map(|answer| Ok(Step::Value(Value::boolean(answer))))
        }
        // It reads its selector and renders its description, so a future in
        // either would be reported as a future rather than as the value it
        // stands for. Declining -- before the test hook below counts
        // anything -- hands it to its caller's failure path, which sees through
        // it; the failure block never runs, since a future is there. The
        // receiver alone does not make it decline: it is often the very
        // future whose divergent forcing raised the error, and declining for
        // it would raise that error again on every termination, forever.
        // Once the selector or the description is a future, `see_through`
        // walks every operand, the receiver included, so a receiver still
        // being computed then raises the divergent error once -- which,
        // unhandled, ends the run through a termination whose arguments hold
        // no future.
        ActivationPrimitive::Terminate
            if [
                arguments.first(&mutator.heap),
                arguments.try_get(&mutator.heap, 2),
            ]
            .into_iter()
            .flatten()
            .any(|argument| mutator.as_future(argument).is_some()) =>
        {
            None
        }
        // The test hook standing in for the debugger
        // (`Interpreter::resume_unhandled_exceptions`) resumes instead:
        // `defaultAction` answers `nil`, and so does the `signal` that
        // reached it.
        ActivationPrimitive::Terminate if mutator.unhandled_exceptions_to_resume > 0 => {
            mutator.unhandled_exceptions_to_resume -= 1;
            Some(Ok(Step::Value(Value::nil())))
        }
        ActivationPrimitive::Terminate => {
            // The stack is the host's, whose run this ends; an evaluation's
            // error ends the evaluation, and the program's frames below it,
            // however many stand, are read by none.
            if !mutator.breakpoints.evaluating() {
                let topmost = held::read_all(mutator);
                let members = &mutator.debug_metadata.members;
                let lines = mutator.heap.describe_activations(members, topmost);
                mutator.last_unhandled_compiled = (mutator.heap.scopes_from(topmost).zip(&lines))
                    .filter(|(scope, _)| scope.is_compiled(&mutator.heap))
                    .map(|(_, line)| line.clone())
                    .collect();
                mutator.last_unhandled_stack = lines;
            }
            // Within an evaluation the termination ends at the evaluation's
            // base, whose answer is this exception, held here, the one
            // place that knows it.
            crate::debugger::evaluation::exception_unhandled(mutator, subject);
            Some(Err(terminate(mutator, arguments)))
        }
        ActivationPrimitive::Sender => {
            activation_leaf(mutator, SubjectLeaf::Sender, subject, arguments)
        }
        ActivationPrimitive::MethodName => {
            activation_leaf(mutator, SubjectLeaf::MethodName, subject, arguments)
        }
        ActivationPrimitive::NextHandler => {
            activation_leaf(mutator, SubjectLeaf::NextHandler, subject, arguments)
        }
        ActivationPrimitive::HandlerClass => {
            activation_leaf(mutator, SubjectLeaf::HandlerClass, subject, arguments)
        }
        ActivationPrimitive::SetHandlerActive => {
            activation_leaf(mutator, SubjectLeaf::SetHandlerActive, subject, arguments)
        }
        ActivationPrimitive::ReturnValue => {
            activation_leaf(mutator, SubjectLeaf::ReturnValue, subject, arguments)
        }
        ActivationPrimitive::Restart => {
            activation_leaf(mutator, SubjectLeaf::Restart, subject, arguments)
        }
        // The search found no handler: an attached debugger's exception
        // breakpoints decide whether the next poll, `defaultAction`'s
        // push, stops, and answer whether the stop resumes a `Halt`
        // instead (`debugger::exceptions`). Nothing runs and nothing is
        // decided here with no debugger attached.
        ActivationPrimitive::ExceptionUnhandled => Some(Ok(Step::Value(Value::boolean(
            crate::debugger::exceptions::unhandled(mutator, subject),
        )))),
        // The search found the `on:do:` activation the argument is, and
        // is about to run its handler, which this answers, read off the
        // marker's register as `handlerClass` reads its class: the catch
        // is recorded for a step in progress and the caught-exception
        // breakpoint first, the activation and the handler held for the
        // safepoint, which reads them.
        ActivationPrimitive::ExceptionCaught => {
            let activation = arguments.first(&mutator.heap)?;
            let frame = mutator.heap.object_frame(activation.as_object()?)?;
            if let Some(physical) = mutator.heap.physical_frame_of_frame(frame) {
                held::make_readable(mutator, physical, false);
            }
            let handler = handler_block(mutator, frame)?;
            crate::debugger::exceptions::caught(mutator, subject, activation, handler);
            Some(Ok(Step::Value(handler)))
        }
    }
}

/// The leaves whose subject is an activation object, the ones
/// `activation_leaf` runs: a type of their own, so that it has no arm for a
/// leaf that takes no activation.
#[derive(Clone, Copy)]
enum SubjectLeaf {
    Sender,
    MethodName,
    NextHandler,
    HandlerClass,
    SetHandlerActive,
    ReturnValue,
    Restart,
}

/// A leaf whose subject is an activation object: the object names a frame,
/// whose activation is running while the frame is married to a stack
/// frame or suspended into it (`Heap::frame_is_running`), and has returned
/// otherwise. Each leaf reads and writes through the frame, so that a
/// suspended activation answers as a married one does. A subject that is
/// no activation object declines.
fn activation_leaf<'gc>(
    mutator: &mut Mutator<'gc>,
    leaf: SubjectLeaf,
    subject: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Result<Step<'gc>, Signal<'gc>>> {
    // Before anything is read, which the hook may have forgotten.
    #[cfg(all(test, ns_jit))]
    if matches!(leaf, SubjectLeaf::NextHandler)
        && let Some(hook) = mutator.jit.before_search
    {
        hook(mutator);
    }
    let object = subject.as_object()?;
    let frame = mutator.heap.object_frame(object)?;
    // Of a frame that stands in machine code nothing is read, nor of the one
    // it returns to, before its headers are written.
    if let Some(physical) = mutator.heap.physical_frame_of_frame(frame) {
        let sender = matches!(leaf, SubjectLeaf::Sender);
        held::make_readable(mutator, physical, sender);
    }
    // None for an activation that has returned.
    let scope = ScopeCursor::of_running_frame(&mutator.heap, frame);
    let running = scope.is_some();
    let answer = match leaf {
        SubjectLeaf::Sender => match scope.and_then(|scope| scope.sender(&mutator.heap)) {
            Some(sender) => {
                let sender = held::reified(mutator, sender);
                Value::object(mutator.new_activation_object(sender))
            }
            None => Value::nil(),
        },
        SubjectLeaf::MethodName => match running.then(|| method_name(mutator, frame)).flatten() {
            Some(name) => Value::object(mutator.new_string(name)),
            None => Value::nil(),
        },
        SubjectLeaf::NextHandler => {
            match scope.and_then(|start| next_active_handler(mutator, frame, start)) {
                Some(handler) => Value::object(mutator.new_activation_object(handler)),
                None => Value::nil(),
            }
        }
        SubjectLeaf::HandlerClass => {
            let scope = scope?;
            let (class_register, _, _) = handler_registers(mutator, scope)?;
            held::register(mutator, scope, class_register)
        }
        SubjectLeaf::SetHandlerActive => {
            let scope = scope?;
            let (_, _, active_register) = handler_registers(mutator, scope)?;
            let active = arguments
                .first(&mutator.heap)
                .and_then(|value| value.as_boolean())?;
            held::set_register(mutator, scope, active_register, Value::boolean(active));
            subject
        }
        // Both name the frame rather than the activation, as every unwind
        // target does, so a suspended one is unwound to as a married one
        // is; a returned one is §7.2's `cannotReturn`, raised here, as
        // `raise_return` raises it for a block's `^`.
        SubjectLeaf::ReturnValue => {
            let value = arguments.first(&mutator.heap)?;
            return Some(Err(if running {
                Signal::Return(frame, value)
            } else {
                Signal::Error(unwind::dead_activation_error(
                    Symbol::intern("returnValue:"),
                    value,
                ))
            }));
        }
        SubjectLeaf::Restart => {
            return Some(Err(if running {
                Signal::Restart(frame)
            } else {
                Signal::Error(unwind::dead_activation_error(
                    Symbol::intern("restart"),
                    Value::nil(),
                ))
            }));
        }
    };
    Some(Ok(Step::Value(answer)))
}

/// The handler block of the `on:do:` activation `frame` names; `None` for
/// a returned activation or one that runs no `on:do:`.
fn handler_block<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: FrameReference<'gc>,
) -> Option<Value<'gc>> {
    let scope = ScopeCursor::of_running_frame(&mutator.heap, frame)?;
    let (_, block_register, _) = handler_registers(mutator, scope)?;
    Some(held::register(mutator, scope, block_register))
}

/// The object for `activation`: its frame object, reified on the first
/// call and the same object on every later one while it runs.
fn activation_object<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
) -> Value<'gc> {
    let frame = mutator.heap.reify(activation);
    Value::object(mutator.new_activation_object(frame))
}

/// `"{class}>>{selector}"` for the running activation of `frame` when it
/// runs a method: the class that declares it, named as `Class>>name` and
/// `Metaclass>>name` answer, and the selector the version of its mixin that
/// holds the method's code holds it under, an install having replaced or
/// removed the method since or not, as the debugger names the frame
/// (`debugger::stack::method_running`). A factory's activation is named as
/// its entry's method on the metaclass, `Foo class>>new`. `None` for an
/// activation running a block, an initializer or a clause, which have no
/// selector to report. Read off the frame, which records the kind, code and
/// class its stack frame had, so a suspended activation is named as a married
/// one is.
fn method_name<'gc>(mutator: &Mutator<'gc>, frame: FrameReference<'gc>) -> Option<String> {
    let kind = mutator.heap.frame_kind(frame);
    if let FrameKind::Factory(class) = kind {
        // Read through the metaclass (`Heap::class_factory`): a body-less
        // declaration's class object applies its last clause's mixin and
        // has its declaration's factory.
        let factory = mutator.heap.class_factory(class)?;
        return Some(format!(
            "{} class>>{}",
            mutator.heap.class_display_name(class),
            factory.selector
        ));
    }
    let FrameKind::Method(method) = kind else {
        return None;
    };
    let class = mutator.heap.frame_current_class(frame)?;
    let (_, selector) = crate::debugger::stack::method_running(
        &mutator.heap,
        &mutator.debug_metadata.members,
        class,
        method.selector,
        &method.code,
    )?;
    Some(format!(
        "{}>>{selector}",
        mutator.heap.class_display_name(class)
    ))
}

/// The frame of the first activation outward of `start`, the scope of
/// `frame` -- not `start` itself -- whose code carries the `on:do:` marker and whose
/// handler is active, reified only once it is found; `None` past the
/// run's base. The walk goes on into suspended frames, as `sender` does.
/// It reifies nothing it passes, so that a signal allocates the same
/// however many activations lie between it and its handler, and a frame a
/// compiled tier ran is not turned back into interpreted ones only for
/// being passed (`docs/design/execution.md`, "The deoptimization
/// contract", "Observers"). While the debugger evaluates an expression the
/// walk ends at the evaluation's base: a handler of the program's below it
/// would catch the expression's error and unwind the program's frames
/// (`docs/design/debugger.md`, "Evaluation", "Its errors"); and a walk
/// that starts below the base -- the search of an exception the program
/// signalled before the stop, which the expression passes or signals
/// again -- finds none either. So no frame of the program's is read, however many
/// stand.
fn next_active_handler<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: FrameReference<'gc>,
    start: ScopeCursor<'gc>,
) -> Option<FrameReference<'gc>> {
    let evaluating = mutator.breakpoints.evaluating();
    if evaluating && !runs_within_the_evaluation(mutator, frame) {
        return None;
    }
    let mut walked = start;
    loop {
        if evaluating && walked.is_evaluation_base(&mutator.heap) {
            return None;
        }
        held::make_sender_readable(mutator, walked);
        walked = walked.sender(&mutator.heap)?;
        if let Some(UnwindMarker::Handler {
            active_register, ..
        }) = walked.unwind_marker(&mutator.heap)
            && held::register(mutator, walked, active_register).as_boolean() == Some(true)
        {
            return Some(held::reified(mutator, walked));
        }
    }
}

/// Whether the scope of `frame`, which runs, runs within the expression the
/// debugger evaluates: whether the walk from the top meets it no later than the
/// evaluation's base, where it ends (`checked::lies_above_the_base` says why it
/// meets each).
fn runs_within_the_evaluation<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) -> bool {
    let mut walked = ScopeCursor::innermost(&mutator.heap);
    while let Some(scope) = walked {
        if scope.is_scope_of(&mutator.heap, frame) {
            return true;
        }
        if scope.is_evaluation_base(&mutator.heap) {
            return false;
        }
        walked = held::sender(mutator, scope);
    }
    false
}

/// The registers of the `on:do:` marker of the code `scope` runs, if it
/// carries one.
fn handler_registers<'gc>(
    mutator: &Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<(u16, u16, u16)> {
    match scope.unwind_marker(&mutator.heap)? {
        UnwindMarker::Handler {
            class_register,
            block_register,
            active_register,
        } => Some((class_register, block_register, active_register)),
        UnwindMarker::Ensure { .. } | UnwindMarker::IfCurtailed { .. } => None,
    }
}

/// Whether `subject`'s class, or a superclass of it, is a class of the
/// declaration of the class object that is the first argument
/// (`Heap::class_declaration`).
/// Declarations rather than class objects, as Primordial Soup's
/// `is:interestedIn:` compares mixins: a nested exception class is a class
/// object per enclosing instance, and a handler for one must catch an
/// instance made under another. Each level is a class of its application's
/// mixin and, when it is a body-less declaration's class object
/// (`Heap::class_body_less_declaration`), of that declaration too, or,
/// when a `<:` clause added it for a body-less class, of that class's
/// declaration: so `class M3 = Error <: M1.` is caught by a handler for
/// `M3` or for `M1`, and never by one for another declaration applying
/// `M1`, as a declaration with a body of its own would be.
fn inherits_mixin_of<'gc>(
    mutator: &Mutator<'gc>,
    subject: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<bool> {
    let class = arguments
        .first(&mutator.heap)
        .and_then(|value| value.as_object())?;
    if !mutator.heap.is_class(class) {
        return None;
    }
    let declaration = mutator.heap.class_declaration(class)?;
    Some(inherits_declaration(mutator, subject, &declaration))
}

/// Whether `subject`'s class, or a superclass of it, is a class of
/// `declaration`, any version of it, as `inherits_mixin_of` decides it.
pub(crate) fn inherits_declaration<'gc>(
    mutator: &Mutator<'gc>,
    subject: Value<'gc>,
    declaration: &Rc<crate::Mixin>,
) -> bool {
    let heap = &mutator.heap;
    let id = heap.known_mixin_id(declaration);
    inherits_any(mutator, subject, |candidate| {
        heap.same_mixin(candidate, declaration, id)
    })
}

/// Whether a level of `subject`'s class chain is a class of a declaration
/// `is_declaration` accepts: the mixin its application applies and, for a
/// body-less declaration's class object or a level a `<:` clause added
/// for one, that declaration. Runs no code.
pub(crate) fn inherits_any<'gc>(
    mutator: &Mutator<'gc>,
    subject: Value<'gc>,
    is_declaration: impl Fn(&Rc<crate::Mixin>) -> bool,
) -> bool {
    let heap = &mutator.heap;
    let mut current = Some(mutator.class_of(subject));
    while let Some(level) = current {
        let applied = heap
            .class_application(level)
            .is_some_and(|application| is_declaration(&application.mixin));
        let declared = heap
            .class_body_less_declaration(level)
            .is_some_and(&is_declaration);
        let named = heap
            .class_named(level)
            .and_then(|named| heap.class_body_less_declaration(named))
            .is_some_and(&is_declaration);
        if applied || declared || named {
            return true;
        }
        current = heap.class_superclass(level);
    }
    false
}

/// The termination an unhandled exception's `defaultAction` asks for: the
/// error the host will receive, built from the selector, receiver and
/// description the kernel hands over. Total over its arguments, so that no
/// program can make an unhandled exception carry on: a subclass's
/// `description` may answer anything, which is rendered -- a String's or a
/// Symbol's text as it is, anything else as `Heap::describe` names it --
/// and a selector that is no Symbol is reported as `signal`'s. A
/// program-made symbol whose text nothing has interned is reported as
/// `doesNotUnderstand:`'s, as the depth limit's report of the same
/// unhandled message is (`unwind.rs`, `does_not_understand_error`): the
/// host's error names its selector as a `Symbol`, and a run never interns
/// a text a program chose, or a host that keeps one interpreter would grow
/// the interner by one text per failed run; the description carries the
/// text.
fn terminate<'gc>(mutator: &Mutator<'gc>, arguments: Arguments<'_, 'gc>) -> Signal<'gc> {
    let argument = |position: usize| {
        arguments
            .try_get(&mutator.heap, position)
            .unwrap_or(Value::nil())
    };
    let selector = match argument(0).as_object() {
        Some(object) if mutator.heap.is_symbol(object) => mutator
            .heap
            .symbol_value(object)
            .unwrap_or(Symbol::DOES_NOT_UNDERSTAND),
        _ => Symbol::SIGNAL,
    };
    let description = argument(2);
    // A Symbol is a String, so its text is read the same way.
    let message = description
        .as_object()
        .and_then(|object| mutator.heap.str_value(object))
        .unwrap_or_else(|| mutator.heap.describe(description));
    Signal::Terminate(Box::new(NewspeakError::error(
        selector,
        argument(1),
        message,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debugger::metadata::again::Member;
    use crate::debugger::stack::{self, MemberIndexes, StackFrame};
    use crate::debugger::values::StopValues;
    use crate::heap::ActivationHeader;
    use crate::heap::walk::{ScopeCursor, StackPosition};
    use crate::interpreter::inline_cache::FeedbackBase;
    use crate::mixin::{METHOD_TABLES_WALKED, MethodEntry};
    use crate::{Interpreter, SourceOrigin};
    use indoc::indoc;
    use std::path::PathBuf;

    const SOURCE: &str = indoc! {"
        class Outer = Object new () (
          public class Inner = () (
            public answer = ( ^1 )
          )
          public inner = ( ^Inner )
          public fresh = ( ^Inner new )
        )
    "};

    /// Every name of a frame whose body two selectors name, as an image may
    /// write it, takes the first of them by text, whichever was interned first
    /// and whichever the frame was sent under: the activation's text, the
    /// debugger's name and kind, of the frame running and suspended, the member
    /// its blocks are named by, and the host's line, which lists running frames
    /// alone.
    // spec: vm.compiler.boot-path-invisible
    #[test]
    fn every_name_of_a_frame_whose_body_two_methods_share_is_the_same() {
        // Interned in this order, so numbered in it.
        for [declared, added] in [["sharedA", "sharedB"], ["sharedD", "sharedC"]] {
            let source = SOURCE.replace("answer", declared);
            let module = ns_syntax::parse(&source).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(source.as_str()),
                SourceOrigin::File(PathBuf::from("t.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap();
            let outer = interpreter.load_module(&resolved);
            let (declared, added) = (Symbol::intern(declared), Symbol::intern(added));
            let first = declared.as_str().min(added.as_str());
            interpreter.enter(|mutator| {
                let class = mutator.fetch(&outer).as_object().expect("a class");
                let outer_mixin = Rc::clone(
                    &mutator
                        .heap
                        .class_application(class)
                        .expect("a class object")
                        .mixin,
                );
                let outer_id = mutator.heap.known_mixin_id(&outer_mixin);
                let id = mutator.heap.nested_of(outer_id.expect("registered"))[0];
                let mut sharing = (*mutator.heap.mixin(id).expect("a row")).clone();
                let mut second = (**sharing.compiled_method(declared).expect("declared")).clone();
                second.selector = added;
                let second = MethodEntry::Compiled(Rc::new(second));
                sharing.methods.insert(added, second);
                mutator.replace_mixin(id, Rc::new(sharing));
            });
            let instance = interpreter.instantiate(&outer, &[]).ok().expect("an Outer");
            let Ok(inner) = interpreter.send(&instance, Symbol::intern("inner"), &[]) else {
                panic!("inner failed");
            };
            for sent in [declared, added] {
                interpreter.enter(|mutator| {
                    let class = mutator.fetch(&inner).as_object().expect("a class");
                    let mixin = Rc::clone(
                        &mutator
                            .heap
                            .class_application(class)
                            .expect("a class object")
                            .mixin,
                    );
                    let method = Rc::clone(mixin.compiled_method(sent).expect("a method"));
                    let code = Rc::clone(&method.code);
                    assert!(Rc::ptr_eq(
                        &code,
                        &mixin.compiled_method(declared).expect("declared").code
                    ));
                    let activation = push(mutator, class, method);
                    let frame = mutator.heap.reify(activation);
                    let members = &mutator.debug_metadata.members;
                    let topmost = ScopeCursor::innermost(&mutator.heap);
                    let lines = mutator.heap.describe_activations(members, topmost);
                    assert_eq!(lines[0], format!("{first} at 0"), "sent {sent}");
                    let running = StackFrame::running(activation);
                    assert_eq!(names(mutator, frame, &running), [first; 3], "sent {sent}");

                    mutator.heap.suspend_activations(StackPosition::OUTERMOST);
                    let suspended =
                        StackFrame::of_scope(&mutator.heap, ScopeCursor::in_object(frame));
                    assert_eq!(names(mutator, frame, &suspended), [first; 3], "sent {sent}");
                    let resumed = mutator
                        .heap
                        .resume_activation(frame, FeedbackBase::NOT_ASSIGNED);
                    mutator.heap.pop_activation(resumed);

                    let member = MemberIndexes::default().member_holding(&mixin, &code);
                    let Some(Member::Method(named)) = member else {
                        panic!("the debugger names no method: {member:?}");
                    };
                    assert_eq!(named.as_str(), first);
                });
            }
        }
    }

    /// Pushes an activation of `method`, sent to nil, at the level `class`.
    fn push<'gc>(
        mutator: &mut Mutator<'gc>,
        class: ClassReference<'gc>,
        method: Rc<crate::mixin::MixinMethod>,
    ) -> ActivationReference {
        let temporary_count = method.code.local_count - crate::bytecode::HEADER_REGISTERS;
        let header = ActivationHeader {
            receiver: Value::nil(),
            current_class: Some(class),
            kind: ActivationKind::Method(method.selector),
            feedback_base: FeedbackBase::NOT_ASSIGNED,
            code: Rc::clone(&method.code),
            method: Some(method),
            then: Continuation::Deliver,
            counted: true,
        };
        mutator
            .heap
            .push_activation(header, Arguments::NONE, temporary_count.into())
            .expect("the stack holds the frame")
    }

    /// A stack through every method of a class is named in one walk of the
    /// class's methods, by the host's lines, by the origins the debugger asks
    /// and by the activations' texts together: a walk for each frame would cost
    /// the square of the methods.
    #[test]
    fn a_stack_through_every_method_of_a_class_walks_them_once() {
        let methods: String = (0..50)
            .map(|index| format!("public answer{index} = ( ^{index} )\n"))
            .collect();
        let source = SOURCE.replace("public answer = ( ^1 )", &methods);
        let module = ns_syntax::parse(&source).expect("parse");
        let origin = SourceOrigin::File(PathBuf::from("t.ns"));
        let resolved = crate::resolve(module, Rc::from(source.as_str()), origin).expect("resolve");
        let mut interpreter = Interpreter::bootstrap();
        let outer = interpreter.load_module(&resolved);
        let instance = interpreter.instantiate(&outer, &[]).ok().expect("an Outer");
        let Ok(inner) = interpreter.send(&instance, Symbol::intern("inner"), &[]) else {
            panic!("inner failed");
        };
        interpreter.enter(|mutator| {
            let class = mutator.fetch(&inner).as_object().expect("a class");
            let mixin = Rc::clone(
                &mutator
                    .heap
                    .class_application(class)
                    .expect("a class")
                    .mixin,
            );
            let activations: Vec<ActivationReference> = mixin
                .compiled_methods()
                .map(|method| push(mutator, class, Rc::clone(method)))
                .collect();
            assert_eq!(activations.len(), 50);

            let walked = METHOD_TABLES_WALKED.get();
            assert_eq!(
                mutator
                    .heap
                    .describe_activations(
                        &mutator.debug_metadata.members,
                        ScopeCursor::innermost(&mutator.heap)
                    )
                    .len(),
                50
            );
            for activation in &activations {
                let origin = stack::origin(mutator, &StackFrame::running(*activation));
                let method = mutator.heap.activation_method(*activation).expect("one");
                let Some(Member::Method(selector)) = origin.map(|origin| origin.member) else {
                    panic!("no method");
                };
                assert_eq!(selector, method.selector);
                let frame = mutator.heap.reify(*activation);
                let text = method_name(mutator, frame);
                assert_eq!(text, Some(format!("Inner>>{selector}")));
            }
            assert_eq!(METHOD_TABLES_WALKED.get() - walked, 1);
            for activation in activations.into_iter().rev() {
                mutator.heap.pop_activation(activation);
            }
        });
    }

    /// The selectors the activation's text, the debugger's name and its kind of
    /// `frame`, which `stack_frame` names, give it.
    fn names<'gc>(
        mutator: &mut Mutator<'gc>,
        frame: FrameReference<'gc>,
        stack_frame: &StackFrame,
    ) -> [String; 3] {
        let text = method_name(mutator, frame).expect("it runs a method");
        let named = stack::stack_trace(
            mutator,
            &mut stack::RunFrames::only(stack_frame.clone()),
            (0, 1),
            0..0,
            false,
            &mut StopValues::starting_at(0, Vec::new()),
        );
        let crate::debugger::FrameKind::Method { selector } = named[0].kind.clone() else {
            panic!("a method's frame is a {:?}", named[0].kind);
        };
        let selector_in = |name: &str| {
            name.rsplit_once(">>")
                .expect("a method's name")
                .1
                .to_owned()
        };
        [selector_in(&text), selector_in(&named[0].name), selector]
    }

    /// A handler for an exception class catches an instance of the class
    /// as it was before an edit replaced its mixin, and the other way
    /// round: the two versions are one declaration.
    #[test]
    fn inherits_mixin_of_matches_applications_of_one_id() {
        let module = ns_syntax::parse(SOURCE).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(SOURCE),
            SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = Interpreter::bootstrap();
        let outer = interpreter.load_module(&resolved);
        let send = |interpreter: &mut Interpreter, receiver, selector: &str| match interpreter.send(
            receiver,
            Symbol::intern(selector),
            &[],
        ) {
            Ok(root) => root,
            Err(_) => panic!("{selector} failed"),
        };
        let first = interpreter.instantiate(&outer, &[]).ok().expect("an Outer");
        let old_instance = send(&mut interpreter, &first, "fresh");
        let old_class = send(&mut interpreter, &first, "inner");
        interpreter.enter(|mutator| {
            let class = mutator.fetch(&outer).as_object().expect("a class");
            let outer_mixin = mutator
                .heap()
                .class_application(class)
                .expect("a class object")
                .mixin
                .clone();
            let outer_id = mutator
                .heap()
                .known_mixin_id(&outer_mixin)
                .expect("registered");
            let id = mutator.heap().nested_of(outer_id)[0];
            let inner = mutator.heap().mixin(id).expect("a row");
            mutator.replace_mixin(id, Rc::new((*inner).clone()));
        });
        let second = interpreter.instantiate(&outer, &[]).ok().expect("an Outer");
        let new_instance = send(&mut interpreter, &second, "fresh");
        let new_class = send(&mut interpreter, &second, "inner");
        interpreter.enter(|mutator| {
            for (subject, class) in [(&old_instance, &new_class), (&new_instance, &old_class)] {
                let subject = mutator.fetch(subject);
                let arguments = [mutator.fetch(class)];
                assert_eq!(
                    inherits_mixin_of(mutator, subject, Arguments::Values(&arguments.as_slice())),
                    Some(true)
                );
            }
        });
    }
}
