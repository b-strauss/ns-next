//! `Float` operations in machine code, written once against the macro
//! assembler's idioms for the baseline's row stubs and optimized code's
//! nodes alike: the rows that compute a `Float` operation in one
//! instruction or a few -- `Float`'s arithmetic, orderings and `=`, its
//! square root, sign, class tests, roundings and `asInteger`, and the
//! mixed rows of a `SmallInteger` receiver with a `Float` argument and
//! `SmallInteger>>asFloat` (`docs/design/execution.md`, "Floats in machine
//! code").
//!
//! Every operation answers bit for bit what its row's leaf answers
//! (`builtins/numbers/float.rs`, `integer.rs`, `tower.rs`) or declines
//! before it has written anything but its own result and spare registers,
//! leaving the case to the leaf: a receiver or an argument the operation
//! does not take, an `=` of two `Float`s that compare unordered (a NaN
//! equals a NaN, which IEEE's comparison does not say), an `asInteger`
//! past the `SmallInteger` range or not finite, and a result to box with
//! eden full. The libm functions, `hash` and printing stay leaves.
//!
//! Each operation loads its operands and then computes: `emit_with` takes
//! an operand as a value's word, loaded and checked, or as a `Float`'s
//! double already in a float register, which it takes as it is, and
//! leaves a `Float` answer tagged or as the raw double; `emit` is the
//! case of words in and a word out, which the row stubs emit.
//!
//! Which rows these are, and what each computes, is
//! `float_operations`', which compiles without a JIT too, since
//! optimized code's graph and plan name it.

use ns_assembler::{Condition, FloatArithmetic, FloatRegister, Label, Register, Rounding};

use super::float_operations::{FloatComparison, FloatOperation, FloatReceiver};
use super::macro_assembler::{FloatOperand, MacroAssembler};
use crate::heap::{Heap, Immediate, SMALL_INTEGER_MIN};

/// The registers `emit` works in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FloatRegisters {
    /// The receiver's word; kept.
    pub(crate) receiver: Register,
    /// The argument's word, of a binary operation; kept. It may be the
    /// receiver's register.
    pub(crate) argument: Register,
    /// Where the answer is left.
    pub(crate) result: Register,
    /// A register the operation clobbers.
    pub(crate) spare: Register,
}

/// An operand of `emit_with`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FloatInput {
    /// A value's word, in a general register: whatever the row's leaf
    /// may be sent, checked and loaded as `emit` checks and loads it.
    Tagged(Register),
    /// A `Float`'s double, raw, in one of `Roles::float_allocatable`:
    /// known a `Float`, so nothing is checked.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only tests hand an operation a raw double until optimized code holds \
                      Float64 values in float registers"
        )
    )]
    Raw(FloatRegister),
}

/// Where `emit_with` leaves its answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FloatAnswer {
    /// The answer's word, in a general register: a `Float` as
    /// `MacroAssembler::float_result` makes it -- tagged, else boxed in
    /// eden --, a Boolean or a `SmallInteger` as it is.
    Tagged(Register),
    /// A `Float` answer's double, raw, in one of
    /// `Roles::float_allocatable`; never boxed, so a full eden never
    /// declines it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only tests take a raw double from an operation until optimized code \
                      holds Float64 values in float registers"
        )
    )]
    Raw(FloatRegister),
}

/// Where `emit` goes for the cases the row's leaf decides instead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Declines {
    /// Every case but a full eden: an operand the operation does not
    /// take, or an answer it does not compute.
    pub(crate) operand: Label,
    /// A result to box with eden without room under its limit: the
    /// operand's decline again for a row's stub, the exit that is no
    /// trap for optimized code's node (`stubs::ExitKind::EdenFull`).
    pub(crate) eden_full: Label,
}

impl Declines {
    /// Every case to `label`, as a row's stub declines every case to its
    /// leaf.
    pub(crate) fn all_to(label: Label) -> Self {
        Declines {
            operand: label,
            eden_full: label,
        }
    }
}

/// Emits `operation`: reads `registers.receiver` and, for a binary
/// operation, `registers.argument`, both kept, and leaves the answer in
/// `registers.result`; or jumps to one of `declines` for every case the
/// row's leaf decides instead, having written nothing -- eden's top
/// included -- but `registers.result` and `registers.spare`. Clobbers
/// `registers.spare`, the float scratch registers
/// (`Roles::float_scratch`), the idiom scratch register and the flags.
/// It is `emit_with` with both operands and the answer words.
pub(crate) fn emit(
    macro_assembler: &mut MacroAssembler,
    operation: FloatOperation,
    registers: FloatRegisters,
    declines: Declines,
) {
    emit_with(
        macro_assembler,
        operation,
        FloatInput::Tagged(registers.receiver),
        FloatInput::Tagged(registers.argument),
        FloatAnswer::Tagged(registers.result),
        registers.spare,
        declines,
    );
}

/// Emits `operation` of `receiver` and, for a binary operation,
/// `argument` -- ignored for a unary one --, leaving the answer in
/// `answer`; or jumps to one of `declines` for every case the row's leaf
/// decides instead, having written nothing -- eden's top included -- but
/// a `FloatAnswer::Tagged` register and `spare`.
///
/// A `FloatInput::Tagged` operand is checked and loaded as `emit` does:
/// a `Float`, or a `SmallInteger` where the row takes one, converted
/// exactly as the leaf converts it. A `FloatInput::Raw` one is a `Float`'s
/// double, taken as it is, never written; it is the `Float` side of an
/// operation only -- a `SmallInteger` receiver and `asFloat`'s are
/// words. Every case the leaf decides of two `Float`s declines with raw
/// operands as with words: an `=` of two that compare unordered, an
/// `asInteger` past the `SmallInteger` range or not finite.
///
/// A `Float` answer is left tagged or boxed in a `FloatAnswer::Tagged`
/// register, declining to `declines.eden_full` when eden has no room, or
/// raw in a `FloatAnswer::Raw` register, never boxed, so that it never
/// declines for a full eden. Every other answer -- a Boolean, a
/// `SmallInteger` -- is `FloatAnswer::Tagged`. A raw answer's register
/// may be a raw operand's: every operand is read before the answer is
/// written, and nothing declines after it. Raw operands and a raw answer
/// lie in `Roles::float_allocatable`, never in a float scratch register
/// the operation computes in.
///
/// Clobbers `spare`, the float scratch registers (`Roles::float_scratch`),
/// the idiom scratch register and the flags.
pub(crate) fn emit_with(
    macro_assembler: &mut MacroAssembler,
    operation: FloatOperation,
    receiver: FloatInput,
    argument: FloatInput,
    answer: FloatAnswer,
    spare: Register,
    declines: Declines,
) {
    let decline = declines.operand;
    let roles = macro_assembler.roles();
    let spare = macro_assembler.temporary(spare);
    debug_assert!(
        {
            let mut written = vec![spare, roles.idiom_scratch];
            if let FloatAnswer::Tagged(result) = answer {
                written.push(result);
            }
            let mut inputs = vec![receiver];
            if operation.argument_count() != 0 {
                inputs.push(argument);
            }
            let read: Vec<Register> = inputs
                .iter()
                .filter_map(|input| match input {
                    FloatInput::Tagged(register) => Some(*register),
                    FloatInput::Raw(_) => None,
                })
                .collect();
            let distinct = written
                .iter()
                .enumerate()
                .all(|(position, register)| !written[position + 1..].contains(register));
            distinct && read.iter().all(|register| !written.contains(register))
        },
        "internal: a float operation writes registers of its own, which hold none of its operands"
    );
    debug_assert!(
        {
            let mut raw = Vec::new();
            for input in [receiver, argument] {
                if let FloatInput::Raw(register) = input {
                    raw.push(register);
                }
            }
            if let FloatAnswer::Raw(register) = answer {
                raw.push(register);
            }
            raw.iter()
                .all(|register| roles.float_allocatable.contains(register))
        },
        "internal: a raw double lies in an allocatable float register, which no operation computes in"
    );
    debug_assert!(
        matches!(answer, FloatAnswer::Tagged(_)) || operation.answers_float(),
        "internal: only a Float answer is left raw"
    );
    match operation {
        FloatOperation::Arithmetic {
            operation,
            receiver: receiver_class,
        } => arithmetic(
            macro_assembler,
            (operation, receiver_class),
            (receiver, argument),
            answer,
            spare,
            declines,
        ),
        FloatOperation::Compare {
            comparison,
            receiver: receiver_class,
        } => compare(
            macro_assembler,
            (comparison, receiver_class),
            (receiver, argument),
            tagged(answer),
            spare,
            decline,
        ),
        FloatOperation::SquareRoot => unary(
            macro_assembler,
            receiver,
            answer,
            spare,
            declines,
            |assembler, target, value| {
                assembler.float_square_root(target, value);
            },
        ),
        FloatOperation::Floor => round(
            macro_assembler,
            Rounding::TowardNegative,
            (receiver, answer, spare),
            declines,
        ),
        FloatOperation::Ceiling => round(
            macro_assembler,
            Rounding::TowardPositive,
            (receiver, answer, spare),
            declines,
        ),
        FloatOperation::Truncated => round(
            macro_assembler,
            Rounding::TowardZero,
            (receiver, answer, spare),
            declines,
        ),
        FloatOperation::Rounded => rounded(macro_assembler, receiver, answer, spare, declines),
        FloatOperation::Negated => sign(
            macro_assembler,
            Sign::Flip,
            (receiver, answer, spare),
            declines,
        ),
        FloatOperation::Absolute => sign(
            macro_assembler,
            Sign::Clear,
            (receiver, answer, spare),
            declines,
        ),
        FloatOperation::IsNaN => classify(
            macro_assembler,
            Class::NaN,
            (receiver, tagged(answer), spare),
            decline,
        ),
        FloatOperation::IsFinite => classify(
            macro_assembler,
            Class::Finite,
            (receiver, tagged(answer), spare),
            decline,
        ),
        FloatOperation::IsInfinite => classify(
            macro_assembler,
            Class::Infinite,
            (receiver, tagged(answer), spare),
            decline,
        ),
        FloatOperation::AsInteger => {
            as_integer(macro_assembler, receiver, tagged(answer), spare, decline)
        }
        FloatOperation::IntegerAsFloat => {
            let [scratch, ..] = roles.float_scratch;
            let target = match answer {
                FloatAnswer::Raw(target) => target,
                FloatAnswer::Tagged(_) => scratch,
            };
            small_integer_to_float(macro_assembler, word(receiver), target, spare, decline);
            if let FloatAnswer::Tagged(result) = answer {
                macro_assembler.float_result(scratch, result, spare, declines.eden_full);
            }
        }
    }
}

/// The register of an answer that is a word: a Boolean's or a
/// `SmallInteger`'s, never raw.
fn tagged(answer: FloatAnswer) -> Register {
    match answer {
        FloatAnswer::Tagged(result) => result,
        FloatAnswer::Raw(_) => {
            unreachable!("internal: a Boolean or SmallInteger answer is a word, never raw")
        }
    }
}

/// The register of an operand that is a word: a `SmallInteger`
/// receiver's, never raw.
fn word(input: FloatInput) -> Register {
    match input {
        FloatInput::Tagged(register) => register,
        FloatInput::Raw(_) => {
            unreachable!("internal: a SmallInteger operand is a word, never a raw double")
        }
    }
}

/// The float register `input`'s double is in: a raw one's own, or
/// `scratch` with a word loaded into it as `accepted` says
/// (`MacroAssembler::load_float`), declining to `decline` for anything
/// else. Clobbers, for a word, `spare`, the idiom scratch register and the
/// flags.
fn double_of(
    macro_assembler: &mut MacroAssembler,
    input: FloatInput,
    scratch: FloatRegister,
    spare: Register,
    accepted: FloatOperand,
    decline: Label,
) -> FloatRegister {
    match input {
        FloatInput::Raw(register) => register,
        FloatInput::Tagged(value) => {
            macro_assembler.load_float(value, scratch, spare, accepted, decline);
            scratch
        }
    }
}

/// Leaves the `Float` answer `source` holds in `answer`: moved into a raw
/// answer's register, or tagged or boxed into a word's by
/// `MacroAssembler::float_result`, declining to `eden_full` when eden has
/// no room.
fn float_answer(
    macro_assembler: &mut MacroAssembler,
    source: FloatRegister,
    answer: FloatAnswer,
    spare: Register,
    eden_full: Label,
) {
    match answer {
        FloatAnswer::Raw(target) => macro_assembler.move_float(target, source),
        FloatAnswer::Tagged(result) => {
            macro_assembler.float_result(source, result, spare, eden_full);
        }
    }
}

/// `target :=` the `SmallInteger` in `value` converted to the nearest
/// double, ties to even, as `integer as f64` converts it, `scratch :=`
/// the integer; or a jump to `decline` for anything else. Clobbers the
/// flags.
fn small_integer_to_float(
    macro_assembler: &mut MacroAssembler,
    value: Register,
    target: FloatRegister,
    scratch: Register,
    decline: Label,
) {
    let layout = Heap::machine_layout();
    let assembler = macro_assembler.assembler();
    assembler.test_immediate(value, layout.small_integer_tag);
    assembler.jump_if(Condition::Equal, decline);
    assembler.move_register(scratch, value);
    assembler.shift_right_arithmetic(scratch, layout.tag_bits);
    assembler.integer_to_float(target, scratch);
}

/// `+ - * /`: `tower::arithmetic_double`'s operands -- a `Float`
/// receiver's argument a `Float` or a `SmallInteger`, a `SmallInteger`
/// receiver's a `Float` -- in IEEE 754's arithmetic, the receiver on the
/// left, as `float::arithmetic` and `tower::float_compute` compute it.
/// Both operands are loaded before anything is computed; the arithmetic
/// writes its left side, so it runs in a raw answer's register unless
/// that holds the right side, else in the first float scratch register.
fn arithmetic(
    macro_assembler: &mut MacroAssembler,
    (operation, receiver_class): (FloatArithmetic, FloatReceiver),
    (receiver, argument): (FloatInput, FloatInput),
    answer: FloatAnswer,
    spare: Register,
    declines: Declines,
) {
    let decline = declines.operand;
    let [left_scratch, right_scratch, _] = macro_assembler.roles().float_scratch;
    let (left, right) = match receiver_class {
        FloatReceiver::Float => {
            let left = double_of(
                macro_assembler,
                receiver,
                left_scratch,
                spare,
                FloatOperand::Float,
                decline,
            );
            let right = double_of(
                macro_assembler,
                argument,
                right_scratch,
                spare,
                FloatOperand::FloatOrSmallInteger,
                decline,
            );
            (left, right)
        }
        FloatReceiver::SmallInteger => {
            small_integer_to_float(
                macro_assembler,
                word(receiver),
                left_scratch,
                spare,
                decline,
            );
            let right = double_of(
                macro_assembler,
                argument,
                right_scratch,
                spare,
                FloatOperand::Float,
                decline,
            );
            (left_scratch, right)
        }
    };
    let working = match answer {
        FloatAnswer::Raw(target) if target != right => target,
        FloatAnswer::Raw(_) | FloatAnswer::Tagged(_) => left_scratch,
    };
    macro_assembler.move_float(working, left);
    macro_assembler
        .assembler()
        .float_arithmetic(operation, working, right);
    float_answer(macro_assembler, working, answer, spare, declines.eden_full);
}

/// The orderings and `=`. Two `Float`s compare as IEEE 754 doubles, the
/// orderings by the two conditions false when unordered, the operands
/// swapped for `<` and `<=`, so that a NaN answers `false`; an `=` of two
/// that compare unordered declines, since the leaf's NaN equals a NaN. A
/// `Float` and a `SmallInteger` compare exactly, as `tower::float_order`
/// does, by `compare_mixed`. The Boolean is left in `result`.
fn compare(
    macro_assembler: &mut MacroAssembler,
    (comparison, receiver_class): (FloatComparison, FloatReceiver),
    (receiver, argument): (FloatInput, FloatInput),
    result: Register,
    spare: Register,
    decline: Label,
) {
    let layout = Heap::machine_layout();
    let [float_scratch, other_scratch, _] = macro_assembler.roles().float_scratch;
    match receiver_class {
        FloatReceiver::Float => {
            let float = double_of(
                macro_assembler,
                receiver,
                float_scratch,
                spare,
                FloatOperand::Float,
                decline,
            );
            match argument {
                FloatInput::Raw(other) => {
                    compare_floats(
                        macro_assembler,
                        comparison,
                        (float, other),
                        result,
                        spare,
                        decline,
                    );
                }
                FloatInput::Tagged(argument) => {
                    let assembler = macro_assembler.assembler();
                    let (mixed, done) = (assembler.label(), assembler.label());
                    assembler.test_immediate(argument, layout.small_integer_tag);
                    assembler.jump_if(Condition::NotEqual, mixed);
                    macro_assembler.load_float(
                        argument,
                        other_scratch,
                        spare,
                        FloatOperand::Float,
                        decline,
                    );
                    compare_floats(
                        macro_assembler,
                        comparison,
                        (float, other_scratch),
                        result,
                        spare,
                        decline,
                    );
                    macro_assembler.assembler().jump(done);
                    macro_assembler.assembler().bind(mixed);
                    compare_mixed(
                        macro_assembler,
                        comparison,
                        (float, argument),
                        true,
                        (result, spare),
                    );
                    macro_assembler.assembler().bind(done);
                }
            }
        }
        FloatReceiver::SmallInteger => {
            let receiver = word(receiver);
            let assembler = macro_assembler.assembler();
            assembler.test_immediate(receiver, layout.small_integer_tag);
            assembler.jump_if(Condition::Equal, decline);
            let float = double_of(
                macro_assembler,
                argument,
                float_scratch,
                spare,
                FloatOperand::Float,
                decline,
            );
            compare_mixed(
                macro_assembler,
                comparison,
                (float, receiver),
                false,
                (result, spare),
            );
        }
    }
}

/// Two `Float`s' doubles in `left` and `right` compared by `comparison`,
/// the Boolean left in `result`; an `=` of two that compare unordered
/// declines to `decline`. Clobbers `spare` and the flags.
fn compare_floats(
    macro_assembler: &mut MacroAssembler,
    comparison: FloatComparison,
    (left, right): (FloatRegister, FloatRegister),
    result: Register,
    spare: Register,
    decline: Label,
) {
    let assembler = macro_assembler.assembler();
    let condition = float_compare(assembler, comparison, left, right);
    if comparison == FloatComparison::Equal {
        assembler.jump_if(Condition::Unordered, decline);
    }
    answer(macro_assembler, condition, result, spare);
}

/// Sets the float conditions to compare `left` with `right` by
/// `comparison`, answering the condition that holds when the comparison
/// does: `FloatGreater` and `FloatGreaterOrEqual`, never true unordered,
/// with the operands swapped for `<` and `<=`; `Equal` for `=`, defined
/// only once `Unordered` was tested false.
fn float_compare(
    assembler: &mut ns_assembler::Assembler<super::macro_assembler::Encoding>,
    comparison: FloatComparison,
    left: FloatRegister,
    right: FloatRegister,
) -> Condition {
    match comparison {
        FloatComparison::Less => {
            assembler.float_compare(right, left);
            Condition::FloatGreater
        }
        FloatComparison::LessOrEqual => {
            assembler.float_compare(right, left);
            Condition::FloatGreaterOrEqual
        }
        FloatComparison::Greater => {
            assembler.float_compare(left, right);
            Condition::FloatGreater
        }
        FloatComparison::GreaterOrEqual => {
            assembler.float_compare(left, right);
            Condition::FloatGreaterOrEqual
        }
        FloatComparison::Equal => {
            assembler.float_compare(left, right);
            Condition::Equal
        }
    }
}

/// The integer condition of `comparison`, signed.
fn integer_condition(comparison: FloatComparison) -> Condition {
    match comparison {
        FloatComparison::Less => Condition::Less,
        FloatComparison::Greater => Condition::Greater,
        FloatComparison::LessOrEqual => Condition::LessOrEqual,
        FloatComparison::GreaterOrEqual => Condition::GreaterOrEqual,
        FloatComparison::Equal => Condition::Equal,
    }
}

/// `result :=` the Boolean of `condition` on the flags as they are. Keeps
/// the flags; clobbers `spare`.
fn answer(
    macro_assembler: &mut MacroAssembler,
    condition: Condition,
    result: Register,
    spare: Register,
) {
    let assembler = macro_assembler.assembler();
    assembler.move_immediate(result, Immediate::boolean(false).bits());
    assembler.move_immediate(spare, Immediate::boolean(true).bits());
    assembler.move_if(condition, result, spare);
}

/// A `Float` and a `SmallInteger` compared exactly, as
/// `tower::float_order` and `tower::equal` compare them, for every
/// `SmallInteger`, by Cog's sequence: the `Float` in `float` against the
/// integer in `integer`'s word converted to the nearest double. A NaN
/// answers `false`. Unless the two doubles are equal, they decide: the
/// conversion is monotonic, so a `Float` below the converted integer lies
/// below the integer, and one that equals the integer converts to itself.
/// Equal, the `Float` is integral and within the `SmallInteger` range, so
/// its truncation is exactly it, and the integers decide. `float_is_left`
/// says which side of the comparison the `Float` is on. The Boolean is
/// left in `result`; `float` is kept, `spare` clobbered.
fn compare_mixed(
    macro_assembler: &mut MacroAssembler,
    comparison: FloatComparison,
    (float, integer): (FloatRegister, Register),
    float_is_left: bool,
    (result, spare): (Register, Register),
) {
    let roles = macro_assembler.roles();
    let [_, _, converted] = roles.float_scratch;
    let (untagged, truncated) = (spare, roles.idiom_scratch);
    let (false_word, true_word) = (
        Immediate::boolean(false).bits(),
        Immediate::boolean(true).bits(),
    );
    let layout = Heap::machine_layout();
    let assembler = macro_assembler.assembler();
    let (exact, done) = (assembler.label(), assembler.label());
    assembler.move_register(untagged, integer);
    assembler.shift_right_arithmetic(untagged, layout.tag_bits);
    assembler.integer_to_float(converted, untagged);
    let (left, right) = if float_is_left {
        (float, converted)
    } else {
        (converted, float)
    };
    let condition = float_compare(assembler, comparison, left, right);
    assembler.move_immediate(result, false_word);
    assembler.jump_if(Condition::Unordered, done);
    assembler.jump_if(Condition::Equal, exact);
    // Unequal doubles: they decide, and an `=` is false.
    if comparison != FloatComparison::Equal {
        assembler.move_immediate(truncated, true_word);
        assembler.move_if(condition, result, truncated);
    }
    assembler.jump(done);
    assembler.bind(exact);
    assembler.float_to_integer_truncated(truncated, float);
    if float_is_left {
        assembler.compare(truncated, untagged);
    } else {
        assembler.compare(untagged, truncated);
    }
    assembler.move_immediate(untagged, true_word);
    assembler.move_if(integer_condition(comparison), result, untagged);
    assembler.bind(done);
}

/// A unary operation on a `Float` receiver answering a `Float`:
/// `operation` emitted with its target -- a raw answer's register, else
/// the first float scratch register -- and the receiver's double, which
/// it reads and does not write but as its target.
fn unary(
    macro_assembler: &mut MacroAssembler,
    receiver: FloatInput,
    answer: FloatAnswer,
    spare: Register,
    declines: Declines,
    operation: impl FnOnce(
        &mut ns_assembler::Assembler<super::macro_assembler::Encoding>,
        FloatRegister,
        FloatRegister,
    ),
) {
    let [scratch, ..] = macro_assembler.roles().float_scratch;
    let value = double_of(
        macro_assembler,
        receiver,
        scratch,
        spare,
        FloatOperand::Float,
        declines.operand,
    );
    let target = match answer {
        FloatAnswer::Raw(target) => target,
        FloatAnswer::Tagged(_) => scratch,
    };
    operation(macro_assembler.assembler(), target, value);
    float_answer(macro_assembler, target, answer, spare, declines.eden_full);
}

/// `floor`, `ceiling` and `truncated`: the receiver rounded to an
/// integral `Float` in `rounding`'s direction, as `f64::floor`, `ceil`
/// and `trunc` round it, a NaN and an infinity themselves.
fn round(
    macro_assembler: &mut MacroAssembler,
    rounding: Rounding,
    (receiver, answer, spare): (FloatInput, FloatAnswer, Register),
    declines: Declines,
) {
    unary(
        macro_assembler,
        receiver,
        answer,
        spare,
        declines,
        |assembler, target, value| {
            assembler.float_round(rounding, target, value);
        },
    );
}

/// `rounded`, half away from zero as `f64::round`: `t` the receiver
/// truncated, then `t + 1` where the receiver lies half or more above
/// `t`, `t - 1` where half or more below, else `t` -- exact, since the
/// receiver less its truncation is its fraction, and `t + 1` and `t - 1`
/// arise only below 2^52, where they are doubles. `-0.4` answers `-0.0`,
/// `t`'s sign, as `f64::round` does. The fraction is computed in the
/// first float scratch register, a raw receiver copied there first; `t`
/// in a raw answer's register, else in the second.
fn rounded(
    macro_assembler: &mut MacroAssembler,
    receiver: FloatInput,
    answer: FloatAnswer,
    spare: Register,
    declines: Declines,
) {
    let [value, truncated_scratch, constant] = macro_assembler.roles().float_scratch;
    let loaded = double_of(
        macro_assembler,
        receiver,
        value,
        spare,
        FloatOperand::Float,
        declines.operand,
    );
    macro_assembler.move_float(value, loaded);
    let truncated = match answer {
        FloatAnswer::Raw(target) => target,
        FloatAnswer::Tagged(_) => truncated_scratch,
    };
    let assembler = macro_assembler.assembler();
    let (round_up, round_down, result) = (assembler.label(), assembler.label(), assembler.label());
    let load_constant = |assembler: &mut ns_assembler::Assembler<_>, double: f64| {
        assembler.move_immediate(spare, double.to_bits());
        assembler.move_to_float(constant, spare);
    };
    assembler.float_round(Rounding::TowardZero, truncated, value);
    // The fraction, its sign the receiver's.
    assembler.float_arithmetic(FloatArithmetic::Subtract, value, truncated);
    load_constant(assembler, 0.5);
    assembler.float_compare(value, constant);
    assembler.jump_if(Condition::FloatGreaterOrEqual, round_up);
    load_constant(assembler, -0.5);
    assembler.float_compare(constant, value);
    assembler.jump_if(Condition::FloatGreaterOrEqual, round_down);
    assembler.jump(result);
    assembler.bind(round_up);
    load_constant(assembler, 1.0);
    assembler.float_arithmetic(FloatArithmetic::Add, truncated, constant);
    assembler.jump(result);
    assembler.bind(round_down);
    load_constant(assembler, 1.0);
    assembler.float_arithmetic(FloatArithmetic::Subtract, truncated, constant);
    assembler.bind(result);
    float_answer(
        macro_assembler,
        truncated,
        answer,
        spare,
        declines.eden_full,
    );
}

/// What `negated` and `abs` do to the sign bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sign {
    Flip,
    Clear,
}

/// `negated` and `abs`: the sign bit flipped or cleared, nothing else
/// changed, a NaN's payload kept, as `-x` and `f64::abs` do. A word in, a
/// word out: a `SmallFloat64` keeps its sign in the word's lowest bit
/// above the tag, so its word changes there and stays a `SmallFloat64`,
/// the range being symmetric; a boxed `Float`'s bits, rotated left by one
/// to bring the sign to bit 0, change there, and stay outside the range,
/// so the answer is boxed. A raw double in or out: its bits change so,
/// and a word answer is tagged or boxed as its double says.
fn sign(
    macro_assembler: &mut MacroAssembler,
    change: Sign,
    (receiver, answer, spare): (FloatInput, FloatAnswer, Register),
    declines: Declines,
) {
    let layout = Heap::machine_layout();
    let [value, ..] = macro_assembler.roles().float_scratch;
    let flip_sign = |assembler: &mut ns_assembler::Assembler<_>, bits: Register| {
        assembler.rotate_left(bits, 1);
        match change {
            Sign::Flip => assembler.xor_immediate(bits, 1),
            Sign::Clear => assembler.and_immediate(bits, !1),
        }
        assembler.rotate_right(bits, 1);
    };
    let (FloatInput::Tagged(receiver), FloatAnswer::Tagged(result)) = (receiver, answer) else {
        let double = double_of(
            macro_assembler,
            receiver,
            value,
            spare,
            FloatOperand::Float,
            declines.operand,
        );
        let target = match answer {
            FloatAnswer::Raw(target) => target,
            FloatAnswer::Tagged(_) => value,
        };
        let assembler = macro_assembler.assembler();
        assembler.move_from_float(spare, double);
        flip_sign(assembler, spare);
        assembler.move_to_float(target, spare);
        float_answer(macro_assembler, target, answer, spare, declines.eden_full);
        return;
    };
    let sign_bit = 1_i32 << layout.tag_bits;
    let assembler = macro_assembler.assembler();
    let (small, done) = (assembler.label(), assembler.label());
    assembler.test_immediate(receiver, layout.small_float_tag);
    assembler.jump_if(Condition::NotEqual, small);
    macro_assembler.load_float(
        receiver,
        value,
        spare,
        FloatOperand::Float,
        declines.operand,
    );
    let assembler = macro_assembler.assembler();
    assembler.move_from_float(spare, value);
    flip_sign(assembler, spare);
    assembler.move_to_float(value, spare);
    macro_assembler.box_float(value, result, spare, declines.eden_full);
    let assembler = macro_assembler.assembler();
    assembler.jump(done);
    assembler.bind(small);
    assembler.move_register(result, receiver);
    match change {
        Sign::Flip => assembler.xor_immediate(result, sign_bit),
        Sign::Clear => assembler.and_immediate(result, !sign_bit),
    }
    assembler.bind(done);
}

/// What `isNaN`, `isFinite` and `isInfinite` ask.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    NaN,
    Finite,
    Infinite,
}

/// The bits of an infinity shifted left by one, the sign shifted out:
/// the exponent all ones and no mantissa. Every double's bits so shifted
/// lie below it when it is finite, above it when it is a NaN.
const INFINITY_SHIFTED: u64 = f64::INFINITY.to_bits() << 1;

/// `isNaN`, `isFinite` and `isInfinite`, the Boolean left in `result`. A
/// `SmallFloat64` word is finite and no NaN: its answer is a constant. A
/// boxed `Float`'s bits, and a raw double's, the sign shifted out,
/// compared with an infinity's (`INFINITY_SHIFTED`).
fn classify(
    macro_assembler: &mut MacroAssembler,
    class: Class,
    (receiver, result, spare): (FloatInput, Register, Register),
    decline: Label,
) {
    let layout = Heap::machine_layout();
    let roles = macro_assembler.roles();
    let [value, ..] = roles.float_scratch;
    let infinity = roles.idiom_scratch;
    let (condition, small_answer) = match class {
        Class::NaN => (Condition::Above, false),
        Class::Finite => (Condition::Below, true),
        Class::Infinite => (Condition::Equal, false),
    };
    let classify_bits = |macro_assembler: &mut MacroAssembler, double: FloatRegister| {
        let assembler = macro_assembler.assembler();
        assembler.move_from_float(spare, double);
        assembler.shift_left(spare, 1);
        assembler.move_immediate(infinity, INFINITY_SHIFTED);
        assembler.compare(spare, infinity);
        answer(macro_assembler, condition, result, spare);
    };
    let receiver = match receiver {
        FloatInput::Raw(double) => {
            classify_bits(macro_assembler, double);
            return;
        }
        FloatInput::Tagged(receiver) => receiver,
    };
    let assembler = macro_assembler.assembler();
    let (small, done) = (assembler.label(), assembler.label());
    assembler.test_immediate(receiver, layout.small_float_tag);
    assembler.jump_if(Condition::NotEqual, small);
    macro_assembler.load_float(receiver, value, spare, FloatOperand::Float, decline);
    classify_bits(macro_assembler, value);
    let assembler = macro_assembler.assembler();
    assembler.jump(done);
    assembler.bind(small);
    assembler.move_immediate(result, Immediate::boolean(small_answer).bits());
    assembler.bind(done);
}

/// The bits of 2^60, one past the largest `SmallInteger`, shifted left by
/// one, the sign shifted out: a double whose bits so shifted lie below it
/// is finite and of a magnitude below 2^60, so its truncation is a
/// `SmallInteger`. `-2^60`, the one other double that truncates to one,
/// is left to the leaf.
const SMALL_INTEGER_BOUND_SHIFTED: u64 = {
    #[expect(
        clippy::cast_precision_loss,
        reason = "-2^60 converts exactly: a power of two"
    )]
    let bound = -(SMALL_INTEGER_MIN as f64);
    bound.to_bits() << 1
};

/// `asInteger`: the receiver truncated toward zero, a `SmallInteger` left
/// in `result`, as `ArbitraryInteger::from_f64_truncated` and
/// `Mutator::new_integer` answer it; declining for a receiver not finite,
/// whose error the leaf raises, or of a magnitude of 2^60 or more, whose
/// integer may be a `LargeInteger` the leaf makes.
fn as_integer(
    macro_assembler: &mut MacroAssembler,
    receiver: FloatInput,
    result: Register,
    spare: Register,
    decline: Label,
) {
    let layout = Heap::machine_layout();
    let roles = macro_assembler.roles();
    let [scratch, ..] = roles.float_scratch;
    let bound = roles.idiom_scratch;
    let value = double_of(
        macro_assembler,
        receiver,
        scratch,
        spare,
        FloatOperand::Float,
        decline,
    );
    let assembler = macro_assembler.assembler();
    assembler.move_from_float(spare, value);
    assembler.shift_left(spare, 1);
    assembler.move_immediate(bound, SMALL_INTEGER_BOUND_SHIFTED);
    assembler.compare(spare, bound);
    assembler.jump_if(Condition::AboveOrEqual, decline);
    assembler.float_to_integer_truncated(result, value);
    assembler.shift_left(result, layout.tag_bits);
    assembler.or_immediate(result, layout.small_integer_tag);
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use ns_assembler::FloatArithmetic;

    use ns_assembler::{FloatRegister, Register};

    use super::{Declines, FloatAnswer, FloatInput, FloatRegisters, emit, emit_with};
    use crate::builtins::numbers::tower::{self, Operand};
    use crate::heap::machine_words::MachineWord;
    use crate::heap::{
        CANONICAL_NAN_BITS, Heap, Immediate, SMALL_INTEGER_MAX, SMALL_INTEGER_MIN,
        is_small_float_bits,
    };
    use crate::jit::float_operations::{FloatComparison, FloatOperation, FloatReceiver};
    use crate::jit::macro_assembler::{Abi, MacroAssembler, Roles};
    use crate::jit::stubs::testing::Machine;
    use crate::jit::stubs::{BlockWord, ExitKind, MachineExit};

    /// The dispatch id the tests' `Float` application guards on.
    const FLOAT_GUARD: u64 = 0x1234;
    /// The tests' `Float` class word, an object's.
    const FLOAT_CLASS: u64 = 0x5670;
    /// What eden held before an operation, so that a test sees which
    /// words it wrote.
    const UNWRITTEN: u64 = 0xDEAD_BEEF;

    /// A boxed `Float`'s header, as `Heap::set_float_header` makes it.
    fn float_header() -> u64 {
        let layout = Heap::machine_layout();
        FLOAT_GUARD
            | u64::from(layout.sixty_four_bit_format.cast_unsigned())
            | (2 << layout.word_count_shift)
    }

    /// An operand: a double, a `SmallInteger`, or a word that is neither.
    #[derive(Clone, Copy, Debug)]
    enum Number {
        Float(f64),
        Integer(i64),
        Other(u64),
    }

    /// What a leaf answers, or the decline machine code takes instead.
    #[derive(Clone, Copy, Debug)]
    enum Expected {
        Float(f64),
        Boolean(bool),
        Integer(i64),
        Decline,
    }

    /// The objects the operands name, kept alive at their addresses,
    /// which are their words, since the tests' object space starts at 0.
    struct Objects {
        #[expect(
            clippy::vec_box,
            reason = "each object keeps its address, which is its word, as the vector grows"
        )]
        objects: Vec<Box<[u64; 3]>>,
    }

    impl Objects {
        fn word(&mut self, number: Number) -> u64 {
            match number {
                Number::Float(double) => match Immediate::small_float(double) {
                    Some(immediate) => immediate.bits(),
                    None => self.object([float_header(), FLOAT_CLASS, double.to_bits()]),
                },
                Number::Integer(integer) => Immediate::small_integer(integer)
                    .expect("a SmallInteger")
                    .bits(),
                Number::Other(word) => word,
            }
        }

        fn object(&mut self, words: [u64; 3]) -> u64 {
            let object = Box::new(words);
            let address = object.as_ptr().expose_provenance() as u64;
            self.objects.push(object);
            address
        }
    }

    /// Doubles at every edge: the zeros, halves and their neighbours,
    /// 2^53 and 2^60 and their neighbours, the `SmallFloat64` range's
    /// ends and the doubles just outside, subnormals, the infinities and
    /// NaN.
    fn doubles() -> Vec<f64> {
        let two_to_the = |exponent: i32| 2f64.powi(exponent);
        let mut doubles = vec![
            0.0,
            1.0,
            0.5,
            0.49999999999999994,
            0.1,
            1.5,
            2.5,
            3.7,
            123_456.789,
            1e20,
            two_to_the(52) + 0.5,
            two_to_the(53),
            two_to_the(53) + 2.0,
            two_to_the(59),
            two_to_the(60),
            two_to_the(60) - 128.0,
            two_to_the(61),
            1e300,
            1e-300,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            f64::MAX,
            f64::INFINITY,
            f64::NAN,
            // The largest `SmallFloat64` and the double past it.
            f64::from_bits((1151 << 52) | ((1 << 52) - 1)),
            f64::from_bits(1152 << 52),
            // The smallest, and the exponent-896 double without a
            // mantissa below it, which is boxed.
            f64::from_bits((896 << 52) | 1),
            f64::from_bits(896 << 52),
            f64::from_bits(897 << 52),
        ];
        let negated: Vec<f64> = doubles.iter().map(|double| -double).collect();
        doubles.extend(negated);
        doubles
    }

    fn integers() -> Vec<i64> {
        let two_to_the = |exponent: u32| 1_i64 << exponent;
        vec![
            0,
            1,
            -1,
            3,
            -7,
            1_000_000_000_000_000,
            two_to_the(53),
            two_to_the(53) + 1,
            -(two_to_the(53) + 1),
            two_to_the(59) + 1,
            -(two_to_the(59) + 1),
            two_to_the(60) - 1,
            SMALL_INTEGER_MAX,
            SMALL_INTEGER_MIN,
        ]
    }

    /// Every operand: the doubles, the integers, and words of neither --
    /// `nil`, `true`, a `LargeInteger`-like object of the same format
    /// under another guard, and a `Float`-guarded object of another
    /// format, as `Float new` is.
    fn operands(objects: &mut Objects) -> Vec<Number> {
        let layout = Heap::machine_layout();
        let other_guard = 0x999;
        let large_header = other_guard
            | u64::from(layout.sixty_four_bit_format.cast_unsigned())
            | (2 << layout.word_count_shift);
        let instance_header = FLOAT_GUARD | (2 << layout.word_count_shift);
        let mut operands: Vec<Number> = doubles().into_iter().map(Number::Float).collect();
        operands.extend(integers().into_iter().map(Number::Integer));
        operands.push(Number::Other(Immediate::NIL.bits()));
        operands.push(Number::Other(Immediate::boolean(true).bits()));
        operands.push(Number::Other(objects.object([large_header, 0x7770, 5])));
        operands.push(Number::Other(objects.object([
            instance_header,
            FLOAT_CLASS,
            0,
        ])));
        operands
    }

    /// The leaf's answer, by the leaves' own arithmetic and the tower's
    /// comparison, or the decline the operation takes.
    fn expected(operation: FloatOperation, receiver: Number, argument: Number) -> Expected {
        let black_box = std::hint::black_box;
        let holds = |comparison: FloatComparison, left: &Operand, right: &Operand| match comparison
        {
            FloatComparison::Equal => tower::equal(left, right),
            _ => tower::order(left, right).is_some_and(|order| match comparison {
                FloatComparison::Less => order == Ordering::Less,
                FloatComparison::Greater => order == Ordering::Greater,
                FloatComparison::LessOrEqual => order != Ordering::Greater,
                FloatComparison::GreaterOrEqual => order != Ordering::Less,
                FloatComparison::Equal => unreachable!(),
            }),
        };
        let compute = |operation: FloatArithmetic, left: f64, right: f64| {
            let (left, right) = (black_box(left), black_box(right));
            match operation {
                FloatArithmetic::Add => left + right,
                FloatArithmetic::Subtract => left - right,
                FloatArithmetic::Multiply => left * right,
                FloatArithmetic::Divide => left / right,
            }
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "the leaves convert a SmallInteger to the nearest double"
        )]
        let to_double = |integer: i64| integer as f64;
        match (operation, receiver, argument) {
            (
                FloatOperation::Arithmetic {
                    operation,
                    receiver: FloatReceiver::Float,
                },
                Number::Float(left),
                Number::Float(right),
            ) => Expected::Float(compute(operation, left, right)),
            (
                FloatOperation::Arithmetic {
                    operation,
                    receiver: FloatReceiver::Float,
                },
                Number::Float(left),
                Number::Integer(right),
            ) => Expected::Float(compute(operation, left, to_double(right))),
            (
                FloatOperation::Arithmetic {
                    operation,
                    receiver: FloatReceiver::SmallInteger,
                },
                Number::Integer(left),
                Number::Float(right),
            ) => Expected::Float(compute(operation, to_double(left), right)),
            (
                FloatOperation::Compare {
                    comparison,
                    receiver: FloatReceiver::Float,
                },
                Number::Float(left),
                Number::Float(right),
            ) => {
                if comparison == FloatComparison::Equal && (left.is_nan() || right.is_nan()) {
                    Expected::Decline
                } else {
                    Expected::Boolean(holds(
                        comparison,
                        &Operand::Float(left),
                        &Operand::Float(right),
                    ))
                }
            }
            (
                FloatOperation::Compare {
                    comparison,
                    receiver: FloatReceiver::Float,
                },
                Number::Float(left),
                Number::Integer(right),
            ) => Expected::Boolean(holds(
                comparison,
                &Operand::Float(left),
                &Operand::Small(right),
            )),
            (
                FloatOperation::Compare {
                    comparison,
                    receiver: FloatReceiver::SmallInteger,
                },
                Number::Integer(left),
                Number::Float(right),
            ) => Expected::Boolean(holds(
                comparison,
                &Operand::Small(left),
                &Operand::Float(right),
            )),
            (FloatOperation::SquareRoot, Number::Float(value), _) => {
                Expected::Float(black_box(value).sqrt())
            }
            (FloatOperation::Negated, Number::Float(value), _) => {
                Expected::Float(-black_box(value))
            }
            (FloatOperation::Absolute, Number::Float(value), _) => {
                Expected::Float(black_box(value).abs())
            }
            (FloatOperation::IsNaN, Number::Float(value), _) => Expected::Boolean(value.is_nan()),
            (FloatOperation::IsFinite, Number::Float(value), _) => {
                Expected::Boolean(value.is_finite())
            }
            (FloatOperation::IsInfinite, Number::Float(value), _) => {
                Expected::Boolean(value.is_infinite())
            }
            (FloatOperation::Floor, Number::Float(value), _) => {
                Expected::Float(black_box(value).floor())
            }
            (FloatOperation::Ceiling, Number::Float(value), _) => {
                Expected::Float(black_box(value).ceil())
            }
            (FloatOperation::Truncated, Number::Float(value), _) => {
                Expected::Float(black_box(value).trunc())
            }
            (FloatOperation::Rounded, Number::Float(value), _) => {
                Expected::Float(black_box(value).round())
            }
            (FloatOperation::AsInteger, Number::Float(value), _) => {
                if value.is_finite() && value.abs() < -to_double(SMALL_INTEGER_MIN) {
                    Expected::Integer(truncated(value))
                } else {
                    Expected::Decline
                }
            }
            (FloatOperation::IntegerAsFloat, Number::Integer(value), _) => {
                Expected::Float(to_double(value))
            }
            _ => Expected::Decline,
        }
    }

    /// `value` truncated, a finite double of a magnitude below 2^60.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a finite double below 2^60 truncates into an i64"
    )]
    fn truncated(value: f64) -> i64 {
        value.trunc() as i64
    }

    /// Which of an operation's operands and answer are raw doubles, and
    /// in which float registers; `None` a word.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Shape {
        receiver: Option<FloatRegister>,
        argument: Option<FloatRegister>,
        answer: Option<FloatRegister>,
    }

    impl Shape {
        /// Words in and a word out: `emit`'s.
        const TAGGED: Shape = Shape {
            receiver: None,
            argument: None,
            answer: None,
        };
    }

    /// One operation's body, run on operand after operand: the receiver
    /// in frame register 0, the argument in 1, the answer stored into 2,
    /// the operands' registers into 3 and 4, and an exit at 1, or an exit
    /// at 2 for an operand's decline and at 3 for a full eden's; eden a few
    /// words, its limit `limit_words` past its start. A raw operand's
    /// double is moved into its float register from frame register 5 or
    /// 6, its bits, before the operation, and stored back into 7 or 8 at
    /// every decline, and where it answered unless it is the answer's
    /// register; a raw answer's bits
    /// are stored into 2. `Shape::TAGGED` emits `emit`, every other
    /// `emit_with`.
    struct Harness {
        machine: Machine,
        body: ns_memory::CodeOffset,
        eden: Vec<u64>,
        cursor: Box<[u64; 2]>,
        limit_words: u64,
    }

    const ANSWERED: MachineExit = MachineExit::Reexecute { program_counter: 1 };
    const DECLINED: MachineExit = MachineExit::Reexecute { program_counter: 2 };
    const EDEN_FULL: MachineExit = MachineExit::Reexecute { program_counter: 3 };

    impl Harness {
        fn new(operation: FloatOperation, limit_words: u64, shape: Shape) -> Harness {
            let roles = Roles::of_abi(Abi::host());
            let [receiver, argument, result, spare] =
                std::array::from_fn(|index| roles.scratch[index]);
            let eden = vec![UNWRITTEN; 8];
            let cursor = Box::new([0, 0]);
            let mut machine = Machine::new();
            machine.set_block_word(
                BlockWord::EdenCursor,
                cursor.as_ptr().expose_provenance() as u64,
            );
            let layout = Heap::machine_layout();
            let guard_index = usize::try_from(layout.small_float_index).expect("small");
            machine.set_machine_word(MachineWord::ImmediateGuard(guard_index), FLOAT_GUARD);
            machine.set_machine_word(MachineWord::FloatHeader, float_header());
            machine.set_machine_word(
                MachineWord::BuiltinClassWord(crate::types::BuiltinClass::Float),
                FLOAT_CLASS,
            );
            // The raw operands, and the frame registers each is stored
            // back into.
            let kept: Vec<(FloatRegister, u16)> = [(shape.receiver, 7), (shape.argument, 8)]
                .into_iter()
                .filter_map(|(raw, index)| raw.map(|register| (register, index)))
                .collect();
            // On a decline every raw operand holds its double, the
            // answer's register included: nothing declines after the
            // answer is written. Once answered, an operand sharing the
            // answer's register holds the answer instead.
            let store_kept = |macro_assembler: &mut MacroAssembler, answered: bool| {
                for (register, index) in &kept {
                    if answered && shape.answer == Some(*register) {
                        continue;
                    }
                    macro_assembler
                        .assembler()
                        .move_from_float(result, *register);
                    macro_assembler.store_frame_register(*index, result);
                }
            };
            let body = machine.body(|macro_assembler| {
                let declines = Declines {
                    operand: macro_assembler.assembler().label(),
                    eden_full: macro_assembler.assembler().label(),
                };
                macro_assembler.load_frame_register(receiver, 0);
                macro_assembler.load_frame_register(argument, 1);
                for (raw, index) in [(shape.receiver, 5), (shape.argument, 6)] {
                    if let Some(register) = raw {
                        macro_assembler.load_frame_register(spare, index);
                        macro_assembler.assembler().move_to_float(register, spare);
                    }
                }
                if shape == Shape::TAGGED {
                    let registers = FloatRegisters {
                        receiver,
                        argument,
                        result,
                        spare,
                    };
                    emit(macro_assembler, operation, registers, declines);
                } else {
                    let input = |raw: Option<FloatRegister>, word: Register| {
                        raw.map_or(FloatInput::Tagged(word), FloatInput::Raw)
                    };
                    emit_with(
                        macro_assembler,
                        operation,
                        input(shape.receiver, receiver),
                        input(shape.argument, argument),
                        shape
                            .answer
                            .map_or(FloatAnswer::Tagged(result), FloatAnswer::Raw),
                        spare,
                        declines,
                    );
                }
                if let Some(register) = shape.answer {
                    macro_assembler
                        .assembler()
                        .move_from_float(result, register);
                }
                macro_assembler.store_frame_register(2, result);
                macro_assembler.store_frame_register(3, receiver);
                macro_assembler.store_frame_register(4, argument);
                store_kept(macro_assembler, true);
                macro_assembler.exit(ExitKind::Reexecute, 1);
                macro_assembler.assembler().bind(declines.operand);
                store_kept(macro_assembler, false);
                macro_assembler.exit(ExitKind::Reexecute, 2);
                macro_assembler.assembler().bind(declines.eden_full);
                store_kept(macro_assembler, false);
                macro_assembler.exit(ExitKind::Reexecute, 3);
            });
            Harness {
                machine,
                body,
                eden,
                cursor,
                limit_words,
            }
        }

        fn start(&self) -> u64 {
            self.eden.as_ptr().expose_provenance() as u64
        }

        /// Runs the body on `receiver` and `argument`, answering the exit
        /// and the answer's word.
        fn run(&mut self, receiver: u64, argument: u64) -> (MachineExit, u64) {
            self.run_raw(receiver, argument, (0, 0))
        }

        /// Runs the body on `receiver` and `argument`, words, and the
        /// bits of the raw operands' doubles, answering the exit and the
        /// answer's word or a raw answer's bits; the raw operands' doubles
        /// are kept but where the answer is left in their register.
        fn run_raw(
            &mut self,
            receiver: u64,
            argument: u64,
            (receiver_bits, argument_bits): (u64, u64),
        ) -> (MachineExit, u64) {
            self.eden.fill(UNWRITTEN);
            let start = self.start();
            *self.cursor = [start, start + 8 * self.limit_words];
            let mut frame = [
                receiver,
                argument,
                UNWRITTEN,
                receiver,
                argument,
                receiver_bits,
                argument_bits,
                receiver_bits,
                argument_bits,
                0,
            ];
            let (exit, _) = self
                .machine
                .run(self.body, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(
                frame[3..5],
                [receiver, argument],
                "the operands' registers are kept"
            );
            assert_eq!(
                frame[7..9],
                [receiver_bits, argument_bits],
                "the raw operands' registers are kept"
            );
            (exit, frame[2])
        }

        /// Whether `word`, an answer, is the value of `double`: its
        /// `SmallFloat64` word in the range, else a boxed `Float` just
        /// placed at eden's start with `FloatHeader`, the `Float` class's
        /// word and its bits -- the canonical NaN's for a NaN, as
        /// `Heap::allocate_float` boxes one --, eden's top moved past it.
        fn holds_double(&self, word: u64, double: f64) -> bool {
            let boxed_bits = if double.is_nan() {
                CANONICAL_NAN_BITS
            } else {
                double.to_bits()
            };
            match Immediate::small_float(double) {
                Some(immediate) => word == immediate.bits() && self.cursor[0] == self.start(),
                None => {
                    !is_small_float_bits(double.to_bits())
                        && word == self.start()
                        && self.eden[..4] == [float_header(), FLOAT_CLASS, boxed_bits, UNWRITTEN]
                        && self.cursor[0] == self.start() + 24
                }
            }
        }
    }

    /// Every float operation.
    fn every_operation() -> Vec<FloatOperation> {
        let mut operations = Vec::new();
        for receiver in [FloatReceiver::Float, FloatReceiver::SmallInteger] {
            for operation in [
                FloatArithmetic::Add,
                FloatArithmetic::Subtract,
                FloatArithmetic::Multiply,
                FloatArithmetic::Divide,
            ] {
                operations.push(FloatOperation::Arithmetic {
                    operation,
                    receiver,
                });
            }
            for comparison in [
                FloatComparison::Less,
                FloatComparison::Greater,
                FloatComparison::LessOrEqual,
                FloatComparison::GreaterOrEqual,
                FloatComparison::Equal,
            ] {
                operations.push(FloatOperation::Compare {
                    comparison,
                    receiver,
                });
            }
        }
        operations.extend([
            FloatOperation::SquareRoot,
            FloatOperation::Negated,
            FloatOperation::Absolute,
            FloatOperation::IsNaN,
            FloatOperation::IsFinite,
            FloatOperation::IsInfinite,
            FloatOperation::Floor,
            FloatOperation::Ceiling,
            FloatOperation::Truncated,
            FloatOperation::Rounded,
            FloatOperation::AsInteger,
            FloatOperation::IntegerAsFloat,
        ]);
        operations
    }

    /// Every operation, binary ones on every pair of operands, answers
    /// what its leaf answers bit for bit -- the `SmallFloat64` word, or a
    /// boxed `Float` in eden -- or declines exactly where the leaf
    /// decides, writing nothing.
    #[test]
    fn every_float_operation_answers_its_leaf_s_value_or_declines() {
        let mut objects = Objects {
            objects: Vec::new(),
        };
        let operands = operands(&mut objects);
        let words: Vec<u64> = operands
            .iter()
            .map(|operand| objects.word(*operand))
            .collect();
        let nil = Immediate::NIL.bits();
        for operation in every_operation() {
            let mut harness = Harness::new(operation, 8, Shape::TAGGED);
            let arguments: Vec<(Number, u64)> = if operation.argument_count() == 0 {
                vec![(Number::Other(nil), nil)]
            } else {
                operands
                    .iter()
                    .copied()
                    .zip(words.iter().copied())
                    .collect()
            };
            for (receiver, receiver_word) in operands.iter().zip(&words) {
                for (argument, argument_word) in &arguments {
                    let (exit, answer) = harness.run(*receiver_word, *argument_word);
                    let case = format!("{operation:?} {receiver:?} {argument:?}");
                    match expected(operation, *receiver, *argument) {
                        Expected::Decline => {
                            assert_eq!(exit, DECLINED, "{case}");
                            assert_eq!(harness.cursor[0], harness.start(), "{case}");
                        }
                        Expected::Float(double) => {
                            assert_eq!(exit, ANSWERED, "{case}");
                            assert!(
                                harness.holds_double(answer, double),
                                "{case}: {answer:#x} for {double:?} ({:#x})",
                                double.to_bits()
                            );
                        }
                        Expected::Boolean(boolean) => {
                            assert_eq!(
                                (exit, answer),
                                (ANSWERED, Immediate::boolean(boolean).bits()),
                                "{case}"
                            );
                        }
                        Expected::Integer(integer) => {
                            let word = Immediate::small_integer(integer).expect("small").bits();
                            assert_eq!((exit, answer), (ANSWERED, word), "{case}");
                        }
                    }
                }
            }
        }
    }

    /// The shapes `operation` takes raw doubles in: every operand on its
    /// `Float` side raw or a word, its `Float` answer raw or a word, and
    /// a raw answer in a register of its own, in a raw operand's, and,
    /// with both operands in one register, in theirs -- words everywhere
    /// left out, which the leaf test covers.
    fn raw_shapes(operation: FloatOperation) -> Vec<Shape> {
        let floats = Roles::of_abi(Abi::host()).float_allocatable;
        let (first, second, third) = (Some(floats[0]), Some(floats[1]), Some(floats[2]));
        let receiver_raw = !matches!(
            operation,
            FloatOperation::Arithmetic {
                receiver: FloatReceiver::SmallInteger,
                ..
            } | FloatOperation::Compare {
                receiver: FloatReceiver::SmallInteger,
                ..
            } | FloatOperation::IntegerAsFloat
        );
        let argument_raw = operation.argument_count() != 0;
        let answer_raw = operation.answers_float();
        let mut shapes = Vec::new();
        for receiver in [None, first] {
            for argument in [None, second, first] {
                for answer in [None, third, first, second] {
                    let shape = Shape {
                        receiver,
                        argument,
                        answer,
                    };
                    let allowed = (receiver.is_none() || receiver_raw)
                        && (argument.is_none() || argument_raw)
                        && (answer.is_none() || answer_raw)
                        // One register holds both operands only when both
                        // are raw.
                        && (argument != first || receiver == first)
                        // A raw answer shares a register only with a raw
                        // operand.
                        && (answer.is_none()
                            || answer == third
                            || answer == receiver
                            || answer == argument);
                    if allowed && shape != Shape::TAGGED && !shapes.contains(&shape) {
                        shapes.push(shape);
                    }
                }
            }
        }
        shapes
    }

    /// `emit_with` on raw doubles answers what `emit` answers on the
    /// words of the same `Float`s, for every operation, every shape of
    /// raw operands and answer and every operand of the leaf test: the
    /// same decline, the same Boolean or `SmallInteger`, the same `Float`
    /// -- bit for bit as a raw double, a NaN for a NaN, whose word `emit`
    /// boxes as the canonical NaN, or as the same word, tagged or boxed --,
    /// a raw answer never boxed, and the raw operands kept.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_float_operation_on_raw_doubles_answers_what_it_answers_on_words() {
        let mut objects = Objects {
            objects: Vec::new(),
        };
        let operands = operands(&mut objects);
        let words: Vec<u64> = operands
            .iter()
            .map(|operand| objects.word(*operand))
            .collect();
        let bits = |operand: Number| match operand {
            Number::Float(double) => Some(double.to_bits()),
            Number::Integer(_) | Number::Other(_) => None,
        };
        let nil = Immediate::NIL.bits();
        for operation in every_operation() {
            let arguments: Vec<usize> = if operation.argument_count() == 0 {
                vec![usize::MAX]
            } else {
                (0..operands.len()).collect()
            };
            let argument_of = |index: usize| {
                if index == usize::MAX {
                    (Number::Other(nil), nil)
                } else {
                    (operands[index], words[index])
                }
            };
            // What `emit` answers on the words, a Float as its double.
            let mut tagged = Harness::new(operation, 8, Shape::TAGGED);
            let mut on_words = std::collections::HashMap::new();
            for (receiver_index, receiver_word) in words.iter().enumerate() {
                for argument_index in &arguments {
                    let (_, argument_word) = argument_of(*argument_index);
                    let (exit, answer) = tagged.run(*receiver_word, argument_word);
                    let double = (exit == ANSWERED && operation.answers_float()).then(|| {
                        Immediate::small_float_bits(answer).unwrap_or_else(|| {
                            assert_eq!(answer, tagged.start(), "{operation:?}");
                            tagged.eden[2]
                        })
                    });
                    on_words.insert((receiver_index, *argument_index), (exit, answer, double));
                }
            }
            for shape in raw_shapes(operation) {
                let mut harness = Harness::new(operation, 8, shape);
                for (receiver_index, receiver) in operands.iter().enumerate() {
                    for argument_index in &arguments {
                        let (argument, argument_word) = argument_of(*argument_index);
                        let receiver_bits = match (shape.receiver, bits(*receiver)) {
                            (None, _) => 0,
                            (Some(_), Some(bits)) => bits,
                            (Some(_), None) => continue,
                        };
                        let argument_bits = match (shape.argument, bits(argument)) {
                            (None, _) => 0,
                            (Some(_), Some(bits)) => bits,
                            (Some(_), None) => continue,
                        };
                        if shape.argument.is_some()
                            && shape.argument == shape.receiver
                            && receiver_bits != argument_bits
                        {
                            continue;
                        }
                        let (exit, answer) = harness.run_raw(
                            words[receiver_index],
                            argument_word,
                            (receiver_bits, argument_bits),
                        );
                        let case = format!("{operation:?} {shape:?} {receiver:?} {argument:?}");
                        let (word_exit, word_answer, word_double) =
                            on_words[&(receiver_index, *argument_index)];
                        assert_eq!(exit, word_exit, "{case}");
                        if exit != ANSWERED {
                            assert_eq!(harness.cursor[0], harness.start(), "{case}");
                            continue;
                        }
                        match (word_double, shape.answer) {
                            (None, _) => assert_eq!(answer, word_answer, "{case}"),
                            (Some(double_bits), Some(_)) => {
                                let double = f64::from_bits(double_bits);
                                let raw = f64::from_bits(answer);
                                assert!(
                                    if double.is_nan() {
                                        raw.is_nan()
                                    } else {
                                        answer == double_bits
                                    },
                                    "{case}: {answer:#x} for {double_bits:#x}"
                                );
                                assert!(
                                    harness.cursor[0] == harness.start()
                                        && harness.eden.iter().all(|word| *word == UNWRITTEN),
                                    "{case}: a raw answer is never boxed"
                                );
                            }
                            (Some(double_bits), None) => assert!(
                                harness.holds_double(answer, f64::from_bits(double_bits)),
                                "{case}: {answer:#x} for {double_bits:#x}"
                            ),
                        }
                    }
                }
            }
        }
    }

    /// A raw answer is never boxed, so a full eden never declines it: the
    /// operations that box with eden full on words answer on raw doubles.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_raw_float_answer_never_declines_for_a_full_eden() {
        let floats = Roles::of_abi(Abi::host()).float_allocatable;
        let mut objects = Objects {
            objects: Vec::new(),
        };
        let huge = objects.word(Number::Float(1e300));
        let small = objects.word(Number::Float(1.5));
        for (operation, expected) in [
            (
                FloatOperation::Arithmetic {
                    operation: FloatArithmetic::Multiply,
                    receiver: FloatReceiver::Float,
                },
                std::hint::black_box(1e300) * 1.5,
            ),
            (FloatOperation::Negated, -1e300),
        ] {
            let shape = Shape {
                receiver: None,
                argument: None,
                answer: Some(floats[0]),
            };
            let mut harness = Harness::new(operation, 0, shape);
            let (exit, answer) = harness.run(huge, small);
            assert_eq!(exit, ANSWERED, "{operation:?}");
            assert_eq!(answer, f64::to_bits(expected), "{operation:?}");
            assert_eq!(harness.cursor[0], harness.start());
        }
    }

    /// A result outside the `SmallFloat64` range with eden full declines
    /// to the full eden's label, not the operands', eden's top and its
    /// words untouched, so that the leaf allocates; one inside it needs no
    /// room.
    #[test]
    fn a_float_boxed_with_eden_full_declines_having_written_nothing() {
        let mut objects = Objects {
            objects: Vec::new(),
        };
        for operation in [
            FloatOperation::Arithmetic {
                operation: FloatArithmetic::Multiply,
                receiver: FloatReceiver::Float,
            },
            FloatOperation::Negated,
        ] {
            let mut harness = Harness::new(operation, 2, Shape::TAGGED);
            let huge = objects.word(Number::Float(1e300));
            let small = objects.word(Number::Float(1.5));
            let (exit, _) = harness.run(huge, small);
            assert_eq!(exit, EDEN_FULL, "{operation:?}");
            assert_eq!(harness.cursor[0], harness.start());
            assert!(harness.eden.iter().all(|word| *word == UNWRITTEN));
            let (exit, answer) = harness.run(small, small);
            assert_eq!(exit, ANSWERED);
            let expected = if operation == FloatOperation::Negated {
                -1.5
            } else {
                2.25
            };
            assert!(harness.holds_double(answer, expected), "{operation:?}");
        }
    }

    /// The tag and the decode are `Value::small_float`'s and
    /// `Value::kind`'s for every double: `+ 0.0`'s answer for a stream of
    /// bit patterns over the whole range, edges included, is the word of
    /// the same double, immediate exactly where `is_small_float_bits`
    /// says.
    #[test]
    fn the_small_float_encoding_is_the_value_s_for_every_double() {
        let mut objects = Objects {
            objects: Vec::new(),
        };
        let mut harness = Harness::new(
            FloatOperation::Arithmetic {
                operation: FloatArithmetic::Add,
                receiver: FloatReceiver::Float,
            },
            8,
            Shape::TAGGED,
        );
        let zero = objects.word(Number::Float(-0.0));
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut patterns: Vec<u64> = (0..20_000)
            .map(|_| {
                // xorshift64: a deterministic spread over every exponent.
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state
            })
            .collect();
        for exponent in [0, 1, 895, 896, 897, 1150, 1151, 1152, 2046, 2047] {
            for mantissa in [0, 1, (1 << 52) - 1] {
                for sign in [0, 1 << 63] {
                    patterns.push(sign | (exponent << 52) | mantissa);
                }
            }
        }
        for bits in patterns {
            let double = f64::from_bits(bits);
            if double.is_nan() {
                continue;
            }
            let word = objects.word(Number::Float(double));
            let (exit, answer) = harness.run(word, zero);
            assert_eq!(exit, ANSWERED, "{bits:#x}");
            assert!(harness.holds_double(answer, double), "{bits:#x}");
        }
    }
}
