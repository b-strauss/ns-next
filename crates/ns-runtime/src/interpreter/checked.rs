//! The writes a checked evaluation refuses (`r[vm.activation.evaluation-checked]`;
//! `docs/design/debugger.md`, "Evaluation"). The editor's hover evaluates
//! an expression that must change nothing the program can see, and does so
//! by V8's rule: it writes only what it made itself. Each check is called
//! from the run loop's checked instantiation alone (`vm::run_stretch`'s
//! `vm::Checked`) and from that instantiation's copy of the send path
//! (`Mutator::act`, `Mutator::decide_slot_accessor`), so that the
//! program's own run pays nothing for them.
//!
//! What is judged is always the target of the write, never the value it
//! stores, and never whether the target was merely allocated since the
//! evaluation began: `Heap::made_since` tests allocation order, not
//! provenance, so it decides alone only for an object that only the
//! evaluation's own code can have made. So:
//!
//! - an object one of the heap's canonical tables keeps -- a mixin the
//!   evaluation reified first, a Symbol it made -- is the program's
//!   though made since the marks, since the table hands the program that
//!   same object at its next request (`Heap::is_canonical`): writing it,
//!   its identity hash's first draw included, is refused;
//! - a store into another activation's registers passes only when that
//!   activation lies above the evaluation's base -- one the evaluation
//!   pushed. A program activation's frame object reified during the
//!   evaluation is made since the marks, yet the activation is the
//!   program's, so a frame that is married to a running activation or
//!   suspended is judged by where its activation stands, never by its
//!   frame object; only a frame whose activation has returned is judged by
//!   its object, which, made since the marks, was reified for an
//!   activation that ran and returned within the evaluation, since no
//!   program activation below the base returns while it runs;
//! - a lazy slot's first value, made since the marks, is stored into the
//!   object that holds the slot, which is judged; and a nested class's
//!   object, made lazily by its accessor's first send, is cached in the
//!   enclosing object, which is judged;
//! - a leaf is judged by its row's effect class (`builtins::effect`): a
//!   row that writes its subject, by the subject -- seen through a resolved
//!   future, whose value is what a leaf that declined for the future writes
//!   once its caller sees through it (`future::after_a_failed_leaf`), but
//!   for a future's own rows, which write the future -- and a row that
//!   draws an identity hash by the subject itself, which the leaf hashes.
//!
//! A store into the running activation's own registers (`StoreLocal`,
//! `Move`, a send's destination) needs no check: every activation that
//! runs within the evaluation lies above its base.
//!
//! A refusal ends the evaluation as an abort does: the termination's
//! signal, which no handler takes, runs every `ensure:` block above the
//! base and ends at it (`interpreter::unwind`'s `at_evaluation_base`), and
//! the evaluation answers the error, `SIDE_EFFECT` followed by what it
//! would change.

use std::rc::Rc;

use crate::builtins::effect::{Effect, Written};
use crate::builtins::primitive::{MirrorPrimitive, Primitive, mirror_entry};
use crate::debugger::evaluation::SIDE_EFFECT;
use crate::heap::{ActivationReference, AllocationMarks, FrameReference, ObjectReference};
use crate::interpreter::future::FutureState;
use crate::interpreter::locals::outer_frame_written;
use crate::interpreter::nested::would_make;
use crate::interpreter::unwind::WalkedActivation;
use crate::interpreter::{Mutator, Signal};
use crate::mixin::Mixin;
use crate::types::*;
use crate::{Symbol, Value};

/// What a checked evaluation's refusal says would have written: built
/// into the refusal's text only once a write is refused, so that a write
/// that passes formats nothing.
#[derive(Clone, Copy)]
pub(crate) enum Writer<'a> {
    /// A send of the selector the program sent.
    Send(&'a str),
    /// An assignment to a variable.
    Assignment,
    /// An own-slot instruction's store into its receiver, which only a
    /// lazy slot's first read makes into an object made before the
    /// evaluation.
    SlotInitialization,
}

impl Writer<'_> {
    /// The refusal's text after `SIDE_EFFECT`, for a write into an object
    /// made before the evaluation.
    fn writes_an_old_object(self) -> String {
        match self {
            Writer::Send(selector) => format!("`{selector}` writes an object made before it"),
            Writer::Assignment => {
                String::from("an assignment writes a variable of a frame made before it")
            }
            Writer::SlotInitialization => {
                String::from("a slot's initialization writes an object made before it")
            }
        }
    }

    /// The refusal's text after `SIDE_EFFECT`, for a write into an object
    /// the evaluation made that a canonical table keeps for the program.
    fn writes_a_canonical_object(self) -> String {
        let what = match self {
            Writer::Send(selector) => format!("`{selector}` writes"),
            Writer::Assignment => String::from("an assignment writes"),
            Writer::SlotInitialization => String::from("a slot's initialization writes"),
        };
        format!("{what} {GETS_AGAIN}")
    }
}

/// How a refusal names an object a canonical table keeps, which the
/// program gets at its next request for what the object stands for.
const GETS_AGAIN: &str = "an object the program gets again";

/// Whose an object is, to a checked evaluation.
enum Owner {
    /// Made since the marks, and kept by no canonical table.
    Evaluation,
    /// Made before the marks.
    Program,
    /// Made since the marks and kept by a canonical table, which hands it
    /// to the program at its next request (`Heap::is_canonical`).
    Canonical,
}

/// Whose `target` is, the evaluation's marks being `marks`.
fn owner<'gc>(
    mutator: &Mutator<'gc>,
    marks: AllocationMarks,
    target: ObjectReference<'gc>,
) -> Owner {
    let heap = &mutator.heap;
    if !heap.made_since(marks, target) {
        Owner::Program
    } else if heap.is_canonical(target) {
        Owner::Canonical
    } else {
        Owner::Evaluation
    }
}

/// Whether a checked evaluation may store into `target`: only when it is
/// the evaluation's own -- made since its marks and kept by no canonical
/// table. `writer` names the write in the refusal.
#[inline(never)]
pub(crate) fn allows_store<'gc>(
    mutator: &Mutator<'gc>,
    target: ObjectReference<'gc>,
    writer: Writer<'_>,
) -> Result<(), Signal<'gc>> {
    let Some(marks) = mutator.breakpoints.checked_marks() else {
        return Ok(());
    };
    match owner(mutator, marks, target) {
        Owner::Evaluation => Ok(()),
        Owner::Program => Err(refused(mutator, writer.writes_an_old_object())),
        Owner::Canonical => Err(refused(mutator, writer.writes_a_canonical_object())),
    }
}

/// `allows_store` for an own-slot instruction of `activation` --
/// `InitializeSlot`, `InitializeSlotProvisionally` -- which writes its
/// receiver. An initializer's receiver is the instance the evaluation is
/// making; a lazy slot's getter's is the object holding the slot.
#[inline(never)]
pub(crate) fn allows_own_slot_store<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
) -> Result<(), Signal<'gc>> {
    match mutator.heap.activation_receiver(activation).as_object() {
        Some(receiver) => allows_store(mutator, receiver, Writer::SlotInitialization),
        // An immediate has no slots, and the instruction raises its own
        // error.
        None => Ok(()),
    }
}

/// `allows_store` for `StoreVector`'s indirection vector in `vector`,
/// which holds the variables blocks share: one a frame the evaluation
/// pushed made is its own.
#[inline(never)]
pub(crate) fn allows_vector_store<'gc>(
    mutator: &Mutator<'gc>,
    vector: Value<'gc>,
) -> Result<(), Signal<'gc>> {
    match vector.as_object() {
        Some(vector) => allows_store(mutator, vector, Writer::Assignment),
        // A vector not made yet: the instruction raises its own error.
        None => Ok(()),
    }
}

/// Whether a checked evaluation may run `StoreOuterLocal` of `depth` in
/// `activation`: a store into the running activation's own registers
/// passes, and one into another frame's only when that frame's activation
/// lies above the evaluation's base, or -- returned -- its frame object
/// was made since the marks (the module's documentation says why).
#[inline(never)]
pub(crate) fn allows_outer_store<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
    depth: u16,
) -> Result<(), Signal<'gc>> {
    let Some(marks) = mutator.breakpoints.checked_marks() else {
        return Ok(());
    };
    let Some(frame) = outer_frame_written(&mutator.heap, activation, depth) else {
        return Ok(());
    };
    if frame_is_the_evaluations(mutator, marks, frame) {
        Ok(())
    } else {
        Err(refused(mutator, Writer::Assignment.writes_an_old_object()))
    }
}

/// Whether `frame` belongs to the evaluation: its activation, running or
/// suspended, lies above the evaluation's base, or it returned and its
/// object was made since `marks`.
fn frame_is_the_evaluations<'gc>(
    mutator: &Mutator<'gc>,
    marks: AllocationMarks,
    frame: FrameReference<'gc>,
) -> bool {
    let heap = &mutator.heap;
    if heap.frame_is_running(frame) {
        lies_above_the_base(mutator, frame)
    } else {
        heap.made_since(marks, heap.frame_object(frame))
    }
}

/// Whether the activation of `frame`, running or suspended, is the
/// evaluation's base or one of the activations above it: met on the walk
/// from the top of the stack down to the base.
///
/// Exact in both directions, however the frame is reached -- a block
/// whose home is suspended included: the running activations of a run,
/// live and suspended alike, form one chain of senders from the top
/// (`WalkedActivation::sender`). A resumed activation returns to its
/// suspended sender, and each suspended frame names the frame it returns
/// to, down to the run's floor (`Heap::suspend_activations`), which lies
/// below the evaluation's base, since the evaluation runs within the run
/// it stopped. No activation runs off that chain -- there are no
/// processes -- so a running frame above the base is met before it, and
/// one not met lies below it: the program's, its frame object reified
/// during the evaluation or not.
///
/// Bounded by the evaluation's own depth: the walk ends at the base, so
/// that a refused store into a program frame below it never walks the
/// program's stack.
fn lies_above_the_base<'gc>(mutator: &Mutator<'gc>, frame: FrameReference<'gc>) -> bool {
    let heap = &mutator.heap;
    let mut walked = heap.top_activation().map(WalkedActivation::Live);
    while let Some(activation) = walked {
        if activation.is_activation_of(heap, frame) {
            return true;
        }
        if activation.is_evaluation_base(heap) {
            return false;
        }
        walked = activation.sender(heap);
    }
    false
}

/// Whether a checked evaluation may run the leaf of `primitive` on
/// `subject`, the leaf's receiver -- a mirror send's subject, a primitive
/// method's receiver: a row that reads, controls or takes input passes; a
/// row that writes passes when it writes only what it allocates or a
/// subject made since the marks, and a row that draws an identity hash
/// when the subject has one already or is the evaluation's own
/// (`allows_identity_hash`); a row that sends output, changes the program
/// by reflection or changes the VM's resources is refused. `reported` is
/// the selector the refusal names, the program's.
#[inline(never)]
pub(crate) fn allows_row<'gc>(
    mutator: &Mutator<'gc>,
    primitive: Primitive,
    subject: Value<'gc>,
    reported: &str,
) -> Result<(), Signal<'gc>> {
    let Some(marks) = mutator.breakpoints.checked_marks() else {
        return Ok(());
    };
    match primitive.effect() {
        Effect::Pure | Effect::HeapRead | Effect::Control | Effect::Input => Ok(()),
        Effect::HeapWrite => match primitive.written() {
            Some(written @ (Written::Subject | Written::IdentityHash)) => {
                match written_target(mutator, primitive, written, subject) {
                    Some(target) if written == Written::Subject => {
                        allows_store(mutator, target, Writer::Send(reported))
                    }
                    Some(target) => allows_identity_hash(mutator, marks, target, reported),
                    // An immediate subject: a writing leaf declines, writing
                    // nothing, and a hash is a value's, drawing nothing.
                    None => Ok(()),
                }
            }
            Some(Written::NewObjects) => Ok(()),
            // `Primitive::written` answers `Some` for every `HeapWrite`
            // leaf; were one ever without it, what it writes is unknown, and
            // it is refused rather than let through.
            None => {
                debug_assert!(
                    primitive.written().is_some(),
                    "internal: a HeapWrite leaf says what it writes"
                );
                Err(refused(
                    mutator,
                    Writer::Send(reported).writes_an_old_object(),
                ))
            }
        },
        Effect::Output => Err(refused(mutator, format!("`{reported}` writes output"))),
        Effect::Reflective => Err(refused(
            mutator,
            format!("`{reported}` changes the program by reflection"),
        )),
        Effect::Resource => Err(refused(
            mutator,
            format!("`{reported}` changes the VM's resources"),
        )),
    }
}

/// `allows_row` for a `SendMirror` of `row` on `subject`, the refusal
/// naming the row's reported selector, the kernel's.
#[inline(never)]
pub(crate) fn allows_mirror_send<'gc>(
    mutator: &Mutator<'gc>,
    row: MirrorPrimitive,
    subject: Value<'gc>,
) -> Result<(), Signal<'gc>> {
    allows_row(
        mutator,
        Primitive::Mirror(row),
        subject,
        mirror_entry(row).reported,
    )
}

/// Whether a checked evaluation may ask `target` for its identity hash.
/// One it has already is read, and so is a boxed float's, which hashes as
/// a value. A first request draws the next number of a counter, so a draw
/// for an object the program can reach is a write the program sees: every
/// hash it draws later would be one past the one it draws without the
/// hover. So a draw passes only for an object the evaluation made itself
/// and keeps -- made since `marks` and kept by no canonical table, whose
/// object the program gets again with the hash drawn, or, for a frame
/// object, whose activation is the evaluation's
/// (`frame_is_the_evaluations`), since a program activation reified
/// during the evaluation is made since the marks too -- and draws from the
/// evaluations' own counter (`builtins::object_class`'s
/// `draw_identity_hash`).
fn allows_identity_hash<'gc>(
    mutator: &Mutator<'gc>,
    marks: AllocationMarks,
    target: ObjectReference<'gc>,
    reported: &str,
) -> Result<(), Signal<'gc>> {
    let heap = &mutator.heap;
    if heap.object_identity_hash(target) != 0 || heap.is_boxed_float(target) {
        return Ok(());
    }
    // Defensive: no value a hover can name is a program activation's frame
    // object -- only the kernel's exception machinery holds frames, through
    // the VM mirror, and its handler search ends at the evaluation's base --
    // but `made_since` alone would take one reified during the evaluation
    // for the evaluation's, as `allows_outer_store` says.
    let owner = match heap.object_frame(target) {
        Some(frame) if frame_is_the_evaluations(mutator, marks, frame) => Owner::Evaluation,
        Some(_) => Owner::Program,
        None => owner(mutator, marks, target),
    };
    match owner {
        Owner::Evaluation => Ok(()),
        Owner::Program => Err(refused(
            mutator,
            format!("`{reported}` draws an identity hash for an object made before it"),
        )),
        Owner::Canonical => Err(refused(
            mutator,
            format!("`{reported}` draws an identity hash for {GETS_AGAIN}"),
        )),
    }
}

/// The signal a checked evaluation ends with at a safepoint that would
/// collect or scavenge (`Interpreter::safepoint`): a collection moves
/// objects across the evaluation's marks -- one it made below them, one
/// the program made above them, where `Heap::made_since` would take it
/// for the evaluation's and let it be written -- so the evaluation ends
/// before it, refused as a write is. The text names the usual cause, the
/// evaluation's own allocation past eden's threshold or the old space's
/// limit; it covers the other requests too -- a table beside the space at
/// its growth limit (the symbols, the dispatch ids), the remembered set
/// past its own -- which an evaluation's allocations or stores raise as
/// well.
///
/// The refusal is recorded as one for a collection, which the stop runs
/// once more once the collection was served: the refused run changed
/// nothing, so a second run is the first one, from an emptied eden
/// (`docs/design/debugger.md`, "Evaluation", "Collections").
#[cold]
pub(crate) fn refused_to_collect<'gc>(mutator: &Mutator<'gc>) -> Signal<'gc> {
    refusal(mutator, String::from("it allocates too much"), true)
}

/// The object a `primitive` that writes `written` -- its subject or an
/// identity hash -- writes when run on `subject`. A row is judged by its
/// leaf (`MirrorEntry::primitive`). A hash is drawn for the subject
/// itself, a future included, which the leaf hashes as it is. A subject
/// row writes the subject itself, or, for a resolved future, the value a
/// leaf that declined for it writes once its caller sees through it --
/// but for a future's own rows, which write the future. A future not
/// resolved yet is forced first and the send run again, checked again
/// with its value.
fn written_target<'gc>(
    mutator: &Mutator<'gc>,
    primitive: Primitive,
    written: Written,
    subject: Value<'gc>,
) -> Option<ObjectReference<'gc>> {
    let leaf = match primitive {
        Primitive::Mirror(row) => mirror_entry(row).primitive,
        other => other,
    };
    if written == Written::Subject
        && !matches!(leaf, Primitive::Future(_))
        && let Some(future) = mutator.as_future(subject)
        && let FutureState::Resolved(value) = mutator.future_state(future)
    {
        return value.as_object();
    }
    subject.as_object()
}

/// Whether a checked evaluation may send the implicit accessor of the
/// nested class `nested` to `receiver`: a send that only reads the class
/// object cached in the receiver passes, and one that would make it and
/// cache it there -- a store into the receiver -- only for a receiver that
/// is the evaluation's own. The refusal says that the class would be made,
/// which is what the program would see: the class object it later gets
/// would be the one the hover made.
#[inline(never)]
pub(crate) fn allows_nested_class<'gc>(
    mutator: &Mutator<'gc>,
    receiver: Value<'gc>,
    nested: &Rc<Mixin>,
) -> Result<(), Signal<'gc>> {
    let Some(marks) = mutator.breakpoints.checked_marks() else {
        return Ok(());
    };
    match receiver.as_object() {
        Some(enclosing)
            if would_make(mutator, receiver, nested)
                && !matches!(owner(mutator, marks, enclosing), Owner::Evaluation) =>
        {
            Err(refused(
                mutator,
                format!(
                    "it makes the class `{}`, which the program has not made yet",
                    nested.name
                ),
            ))
        }
        _ => Ok(()),
    }
}

/// The signal a refused write ends the evaluation with: the termination's,
/// raised in the top activation, which the evaluation's base ends, its
/// text `SIDE_EFFECT` followed by `what`.
#[cold]
fn refused<'gc>(mutator: &Mutator<'gc>, what: String) -> Signal<'gc> {
    refusal(mutator, what, false)
}

/// `refused`, recorded on the running evaluation as the refusal it
/// answers alone (`debugger::evaluation::refused`) -- one for a collection
/// when `for_a_collection` is set.
#[cold]
fn refusal<'gc>(mutator: &Mutator<'gc>, what: String, for_a_collection: bool) -> Signal<'gc> {
    let description = format!("{SIDE_EFFECT}{what}");
    crate::debugger::evaluation::refused(mutator, &description, for_a_collection);
    let receiver = mutator
        .heap
        .top_activation()
        .map_or_else(Value::nil, |top| mutator.heap.activation_receiver(top));
    Signal::Terminate(Box::new(NewspeakError::error(
        Symbol::intern("terminate"),
        receiver,
        description,
    )))
}

#[cfg(test)]
mod tests {
    use super::written_target;
    use crate::builtins::effect::Written;
    use crate::builtins::primitive::{Primitive, mirror_primitive_named};
    use crate::interpreter::future::{COMPUTATION_FIELD, RESOLVED, STATE_FIELD};
    use crate::{BuiltinClass, Interpreter, Value};

    /// A row is judged by its leaf, the mirror row unwrapped: of a resolved
    /// future, a future's own subject rows write the future, every other
    /// subject row the value it resolved to, and a hash row hashes the
    /// future itself.
    // spec: vm.activation.evaluation-checked
    #[test]
    fn a_resolved_future_is_seen_through_only_by_another_rows_write() {
        let mut interpreter = Interpreter::bootstrap();
        interpreter.enter(|mutator| {
            let array_class = mutator.builtin_class(BuiltinClass::Array);
            let value = mutator.heap.allocate_instance(array_class, 0);
            let future_class = mutator.builtin_class(BuiltinClass::FutureImplementation);
            let future = mutator.heap.allocate_instance(future_class, 2);
            assert!(mutator.heap.instance_set_field(
                future,
                COMPUTATION_FIELD,
                Value::object(value)
            ));
            assert!(mutator.heap.instance_set_field(
                future,
                STATE_FIELD,
                Value::small_integer(RESOLVED)
            ));
            let row = |selector: &str| {
                Primitive::Mirror(mirror_primitive_named(selector).expect("a mirror row"))
            };
            let target = |selector: &str, written: Written| {
                written_target(mutator, row(selector), written, Value::object(future))
                    .expect("an object")
            };
            for own in [
                "futureTakeOver:ifFail:",
                "future:resolveTo:ifFail:",
                "futureAbandon:ifFail:",
            ] {
                assert!(target(own, Written::Subject).same(future), "{own}");
            }
            assert!(target("collection:at:put:ifFail:", Written::Subject).same(value));
            assert!(target("objectHash:ifFail:", Written::IdentityHash).same(future));
        });
    }
}
