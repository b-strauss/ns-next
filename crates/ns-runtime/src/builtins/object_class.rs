//! `Object`'s native methods. Its default `doesNotUnderstand:`
//! (`newspeak-spec.pdf` §5.5) is Newspeak in `Kernel.ns`, which signals a
//! `MessageNotUnderstood`.

use crate::builtins::primitive::{ObjectPrimitive, Primitive};
use crate::interpreter::Arguments;
use crate::types::*;
use crate::{Heap, Mutator};

pub(crate) fn execute<'gc>(
    mutator: &mut Mutator<'gc>,
    primitive: ObjectPrimitive,
    receiver: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Result<Value<'gc>, NewspeakError<'gc>>> {
    match primitive {
        ObjectPrimitive::Class => Some(Ok(Value::object(mutator.class_of(receiver)))),
        // Identity, and `Object`'s default `=`: declined for a future it
        // would answer `false` to (`interpreter::future::declines_for_a_future`).
        ObjectPrimitive::Identical | ObjectPrimitive::Equal => {
            crate::interpreter::future::declines_for_a_future(
                mutator,
                Primitive::Object(primitive),
                identical(&mutator.heap, receiver, arguments.get(&mutator.heap, 0)),
                receiver,
                arguments,
            )
            .map(|answer| Ok(Value::boolean(answer)))
        }
        ObjectPrimitive::Hash => Some(Ok(Value::small_integer(
            identity_hash_of(mutator, receiver) as i64,
        ))),
        ObjectPrimitive::PrintString => Some(Ok(Value::object(
            mutator.new_string("an Object".to_string()),
        ))),
    }
}

pub(crate) fn identical<'gc>(heap: &Heap<'gc>, first: Value<'gc>, second: Value<'gc>) -> bool {
    match (first.kind(), second.kind()) {
        (ValueKind::Nil, ValueKind::Nil) => true,
        (ValueKind::Boolean(left), ValueKind::Boolean(right)) => left == right,
        (ValueKind::SmallInteger(left), ValueKind::SmallInteger(right)) => left == right,
        (ValueKind::SmallFloat(left), ValueKind::SmallFloat(right)) => {
            left.to_bits() == right.to_bits()
        }
        // A float's identity is its bits: a boxed `Float` is a value
        // (§3.1.1), so two allocations of one float are the same float, as
        // two immediates of it are. Only two distinct handles ask the heap,
        // so `==` on one object, or on immediates, reads nothing; an
        // immediate and a boxed float never share bits.
        (ValueKind::Object(left), ValueKind::Object(right)) => {
            left.same(right)
                || heap.float_value(first).is_some_and(|number| {
                    heap.float_value(second)
                        .is_some_and(|other| other.to_bits() == number.to_bits())
                })
        }
        _ => false,
    }
}

fn identity_hash_of<'gc>(mutator: &mut Mutator<'gc>, value: Value<'gc>) -> u32 {
    match value.kind() {
        // A boxed float hashes as an immediate one does, since `identical`
        // makes it the same float as every other allocation of its bits.
        ValueKind::Object(object) if mutator.heap.is_boxed_float(object) => 0,
        ValueKind::Object(object) => match mutator.heap.object_identity_hash(object) {
            0 => draw_identity_hash(mutator, object),
            stored => stored,
        },
        // Immediates are values and get no distinct identity hash.
        _ => 0,
    }
}

/// The first identity hash `object` is asked for, drawn: from the
/// program's counter, or, in a checked evaluation, which draws only for an
/// object it made itself (`interpreter::checked`'s `allows_row` refuses
/// the others before this leaf runs), from the evaluations' own, so that
/// the program's next hash is the one it draws without the hover. Out of
/// line: only an object's first request reads whether an evaluation is
/// checked.
#[cold]
#[inline(never)]
fn draw_identity_hash<'gc>(mutator: &mut Mutator<'gc>, object: ObjectReference<'gc>) -> u32 {
    if mutator.breakpoints.checked_marks().is_some() {
        mutator.heap.object_ensure_evaluation_identity_hash(object)
    } else {
        mutator.heap.object_ensure_identity_hash(object)
    }
}
