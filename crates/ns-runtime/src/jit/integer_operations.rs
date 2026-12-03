//! Which `SmallInteger` operations machine code computes, and what each is:
//! the `IntegerBinary` instruction's, and the rows a `SmallInteger`
//! receiver's bit operations, `\\` and `abs` forward to
//! (`IntegerRowOperation::of_primitive`), the classification the
//! baseline's integer row stub and optimized code's graph, plan and nodes
//! share. It is apart from the macro assembler, which emits the operations
//! (`MacroAssembler::small_integer_operation`), because the optimizing
//! tier's graph and plan are compiled on every target, a target without a
//! JIT included, and name the operations there
//! (`docs/design/execution.md`, "Floats in machine code", which lists
//! every row stub).

use crate::builtins::primitive::{AnyIntegerPrimitive, IntegerPrimitive, Primitive};
use crate::bytecode::IntegerOperation;

/// A row of a `SmallInteger` receiver machine code computes for two
/// `SmallInteger` operands, or for the receiver alone, as its leaf does
/// (`builtins/numbers/integer.rs`), leaving every other case to the leaf.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IntegerRowOperation {
    /// `bitAnd:`.
    BitAnd,
    /// `bitOr:`.
    BitOr,
    /// `bitXor:`.
    BitXor,
    /// `<<` by a count from 0 to 63 whose result stays a `SmallInteger`.
    ShiftLeft,
    /// `>>` by a count of 0 or more, every count past 63 shifting as 63
    /// does.
    ShiftRight,
    /// `\\` by a divisor that is not zero, the remainder taking the
    /// divisor's sign.
    Modulo,
    /// `abs` of every `SmallInteger` but the smallest, whose absolute
    /// value is a `LargeInteger`.
    Absolute,
}

impl IntegerRowOperation {
    /// The operation `primitive`'s row computes, for the rows of a
    /// `SmallInteger` receiver machine code computes; `None` for any other.
    /// `>>`'s row takes an integer of either representation, whose
    /// `LargeInteger` the operation leaves to the leaf.
    pub(crate) fn of_primitive(primitive: Primitive) -> Option<IntegerRowOperation> {
        Some(match primitive {
            Primitive::Integer(IntegerPrimitive::BitAnd) => IntegerRowOperation::BitAnd,
            Primitive::Integer(IntegerPrimitive::BitOr) => IntegerRowOperation::BitOr,
            Primitive::Integer(IntegerPrimitive::BitXor) => IntegerRowOperation::BitXor,
            Primitive::Integer(IntegerPrimitive::ShiftLeft) => IntegerRowOperation::ShiftLeft,
            Primitive::AnyInteger(AnyIntegerPrimitive::ShiftRight) => {
                IntegerRowOperation::ShiftRight
            }
            Primitive::Integer(IntegerPrimitive::Modulo) => IntegerRowOperation::Modulo,
            Primitive::Integer(IntegerPrimitive::Absolute) => IntegerRowOperation::Absolute,
            _ => return None,
        })
    }

    /// How many arguments the operation takes beside its receiver.
    pub(crate) fn argument_count(self) -> usize {
        match self {
            IntegerRowOperation::Absolute => 0,
            IntegerRowOperation::BitAnd
            | IntegerRowOperation::BitOr
            | IntegerRowOperation::BitXor
            | IntegerRowOperation::ShiftLeft
            | IntegerRowOperation::ShiftRight
            | IntegerRowOperation::Modulo => 1,
        }
    }
}

/// A `SmallInteger` operation machine code computes on tagged words
/// (`MacroAssembler::small_integer_operation`): an `IntegerBinary`
/// instruction's, or a row's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SmallIntegerOperation {
    Instruction(IntegerOperation),
    Row(IntegerRowOperation),
}

impl From<IntegerOperation> for SmallIntegerOperation {
    fn from(operation: IntegerOperation) -> SmallIntegerOperation {
        SmallIntegerOperation::Instruction(operation)
    }
}

#[cfg(test)]
mod tests {
    use super::IntegerRowOperation;
    use crate::builtins::primitive::{MIRROR, MachineCall, RowStub};

    /// `IntegerRowOperation::of_primitive` answers an operation for
    /// exactly the rows of a `SmallInteger` receiver's bit operations, `\\`
    /// and `abs`, each taking its row's arguments, and the rows marked
    /// with the integer stub are exactly those.
    #[test]
    fn every_integer_row_has_its_operation_and_its_stub() {
        let mut found: Vec<&str> = MIRROR
            .iter()
            .filter(|entry| IntegerRowOperation::of_primitive(entry.primitive).is_some())
            .map(|entry| entry.selector)
            .collect();
        found.sort_unstable();
        let mut expected = vec![
            "integer:bitAnd:ifFail:",
            "integer:bitOr:ifFail:",
            "integer:bitXor:ifFail:",
            "integer:shiftLeft:ifFail:",
            "integer:shiftRight:ifFail:",
            "integer:modulo:ifFail:",
            "integerAbsolute:ifFail:",
        ];
        expected.sort_unstable();
        assert_eq!(found, expected);
        for entry in MIRROR {
            let operation = IntegerRowOperation::of_primitive(entry.primitive);
            if let Some(operation) = operation {
                assert_eq!(
                    operation.argument_count(),
                    entry.leaf_arity(),
                    "{}",
                    entry.selector
                );
            }
            assert_eq!(
                operation.is_some(),
                entry.machine_call == MachineCall::Stub(RowStub::Integer),
                "{}",
                entry.selector
            );
        }
    }
}
