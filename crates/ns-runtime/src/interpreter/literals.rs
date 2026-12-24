//! The one object of each literal a body loads, the error a deferred
//! literal raises when the VM executes it, and an integer literal's
//! representation, whose value `crate::number_literal` reads.

use std::rc::Rc;

use crate::bytecode::{BodyLimit, CompiledCode, Literal, Unbuilt};
use crate::types::*;
use crate::{ArbitraryInteger, Symbol};

use super::{Mutator, Signal};

/// Whether `literal`'s value is an object made once for its row of the
/// literal table (`literal_object`): a String, a Symbol, a
/// `LargeInteger` and a `Float`, which `Mutator::new_float` boxes outside
/// the `SmallFloat64` range. Every other literal is a word, made by
/// nothing, or raises.
pub(crate) fn made_once(literal: &Literal) -> bool {
    match literal {
        Literal::String(_) | Literal::Symbol(_) | Literal::LargeInteger(_) | Literal::Float(_) => {
            true
        }
        Literal::Nil
        | Literal::Boolean(_)
        | Literal::SmallInteger(_)
        | Literal::UnresolvedIdentifier(_)
        | Literal::BodyTooLarge(_)
        | Literal::Unbuilt(_) => false,
    }
}

/// The one object of the literal in row `literal_index` of `code`
/// (`EncodedBody::literal_row`), which `made_once` must hold of: the
/// object its row of the heap's literal table holds, made and kept there
/// at the literal's first evaluation (`heap/literal_rows.rs`;
/// `r[bytecode.instruction.load-literal]`). A value object has no
/// identity of its own, so no `==` tells this one object from an object
/// made at every evaluation, which a body the table has no room for gets;
/// only its liveness differs, the row keeping it while the body lives
/// (`r[runtime.memory.weak]`). Never called by a checked evaluation, which makes a literal
/// afresh and fills no row: the table is the program's
/// (`interpreter::checked`). Out of line, so that the run loop's arm,
/// which `vm::load_literal_into` is inlined into, stays a call
/// (`xtask/src/codegen.rs`'s budgets).
#[inline(never)]
pub(crate) fn literal_object<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &Rc<CompiledCode>,
    literal_index: usize,
) -> Value<'gc> {
    let row = mutator.heap.literal_base(code).and_then(|base| {
        u32::try_from(literal_index)
            .ok()
            .and_then(|index| base.checked_add(index))
    });
    if let Some(row) = row
        && let Some(object) = mutator.heap.literal_row(row)
    {
        return object;
    }
    let object = make_literal(mutator, code.body().literal_of_row(literal_index));
    if let Some(row) = row {
        mutator.heap.fill_literal_row(row, object);
    }
    object
}

/// The object of the literal the `LoadLiteral` at `program_counter` of
/// `code` loads, one made once (`made_once`): its row's, or a new one for a
/// body without rows. What the leaf answers machine code (`jit::leaves`),
/// which raises no literal's error and evaluates nothing checked.
#[cfg(ns_jit)]
pub(crate) fn loaded_literal_object<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &Rc<CompiledCode>,
    program_counter: usize,
) -> Value<'gc> {
    if let Some(row) = code.body().literal_row(program_counter) {
        return literal_object(mutator, code, row);
    }
    match code.instruction(program_counter) {
        crate::bytecode::Instruction::LoadLiteral { literal, .. } => {
            make_literal(mutator, &literal)
        }
        other => unreachable!("internal: a literal is loaded by {other:?}"),
    }
}

/// A new object of `literal`, which `made_once` holds of.
pub(crate) fn make_literal<'gc>(mutator: &mut Mutator<'gc>, literal: &Literal) -> Value<'gc> {
    match literal {
        Literal::Float(float) => mutator.new_float(*float),
        Literal::String(string) => Value::object(mutator.new_string(string.clone())),
        Literal::Symbol(symbol) => mutator.new_symbol(*symbol),
        Literal::LargeInteger(integer) => mutator.new_integer(integer.clone()),
        Literal::Nil
        | Literal::Boolean(_)
        | Literal::SmallInteger(_)
        | Literal::UnresolvedIdentifier(_)
        | Literal::BodyTooLarge(_)
        | Literal::Unbuilt(_) => {
            unreachable!("internal: only a literal made once is made as an object")
        }
    }
}

/// The program-level error a bare identifier raises when it has no binding.
/// Only a module root's clause receivers are unbound, and the root rule
/// decides them and they never run; a bare `super`, the other unbound name
/// once, is a syntax error (§5.10, `docs/design/frontend.md`).
///
/// Raised by `vm::make_value` for `bytecode::Literal::UnresolvedIdentifier`.
pub(crate) fn unresolved_identifier_error<'gc>(name: &str, receiver: Value<'gc>) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        Symbol::intern(name),
        receiver,
        format!("internal: unresolved identifier `{name}`"),
    ))
}

/// The program-level error a construct ns-next does not build yet raises
/// when it runs: an asynchronous send, after its receiver and arguments
/// were evaluated, named after its message's selector; a pattern
/// literal, named `pattern`. Each text names the gap and Bracha's
/// section (`docs/spec/language/semantics.md`, `semantics.gap.actors` and
/// `semantics.gap.pattern`).
///
/// Raised by `vm::make_value` for `bytecode::Literal::Unbuilt`.
pub(crate) fn unbuilt_error<'gc>(unbuilt: &Unbuilt, receiver: Value<'gc>) -> Signal<'gc> {
    let (selector, text) = match unbuilt {
        Unbuilt::AsynchronousSend(selector) => (
            *selector,
            format!(
                "asynchronous send of `{selector}` needs actors, which ns-next does not build yet (§5.6)"
            ),
        ),
        Unbuilt::PatternLiteral => (
            Symbol::intern("pattern"),
            "a pattern literal needs pattern matching, which ns-next does not build yet (§5.1.9)"
                .to_string(),
        ),
    };
    Signal::Error(NewspeakError::error(selector, receiver, text))
}

/// The program-level error a body past one of the compiler's limits raises
/// when it runs: the compiler replaces such a body with one that loads
/// `bytecode::Literal::BodyTooLarge` first (`docs/design/compiler.md`,
/// "Compilation cannot fail", "Limits"), so only a body that runs fails.
/// Named after the kind of body the activation runs, with a method's own
/// selector and a block's `value`, as `recursion_too_deep_error` names
/// them, and after the limit, `limit`, it passed.
///
/// Raised by `vm::make_value` for `bytecode::Literal::BodyTooLarge`.
pub(crate) fn body_too_large_error<'gc>(
    kind: ActivationKind<'gc>,
    receiver: Value<'gc>,
    limit: BodyLimit,
) -> Signal<'gc> {
    body_too_large_error_named(body_named(kind), receiver, limit)
}

/// The selector and the body a body too large to compile is named after,
/// for an activation of `kind` (`body_too_large_error`).
pub(crate) fn body_named(kind: ActivationKind<'_>) -> (Symbol, &'static str) {
    match kind {
        ActivationKind::Method(selector) => (selector, "method"),
        ActivationKind::Closure(_) => BLOCK_BODY,
        ActivationKind::Initializer(..) | ActivationKind::TopLevel => (Symbol::NEW, "initializer"),
        ActivationKind::Factory(_) => (Symbol::NEW, "factory"),
        ActivationKind::SuperclassClause(_) => (Symbol::NEW, "superclass clause"),
    }
}

/// What a block's body too large to compile is named after, whatever its
/// closure: the activation of an inlined block a leaf reads names no
/// closure yet (`Heap::activation_runs_a_block`).
pub(crate) const BLOCK_BODY: (Symbol, &str) = (Symbol::VALUE, "block");

/// `body_too_large_error` for a body named `(selector, body)`
/// (`body_named`).
pub(crate) fn body_too_large_error_named<'gc>(
    (selector, body): (Symbol, &'static str),
    receiver: Value<'gc>,
    limit: BodyLimit,
) -> Signal<'gc> {
    let reason = match limit {
        BodyLimit::Registers => format!("it needs more than {} registers", u16::MAX),
        BodyLimit::Arguments => format!(
            "it takes or sends more than {} arguments",
            crate::bytecode::ARGUMENT_LIMIT
        ),
        BodyLimit::Instructions => format!(
            "it needs more than {} instructions",
            crate::bytecode::INSTRUCTION_LIMIT
        ),
    };
    Signal::Error(NewspeakError::error(
        selector,
        receiver,
        format!("{body} too large: {reason}"),
    ))
}

/// An integer literal's value: `Small` whenever it fits a `SmallInteger`'s
/// 61 bits, so an integer keeps its one representation from the literal on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IntegerLiteral {
    Small(i64),
    Large(ArbitraryInteger),
}

/// An integer literal's value, `read_number_literal`'s
/// (`crate::number_literal`), as the literal the compiler stores: `Small`
/// whenever it fits a `SmallInteger`'s 61 bits. §5.1.1 bounds no integer,
/// "integers are not limited in size", so a literal beyond them is a
/// `Large` one, never a failure.
pub(crate) fn integer_literal(value: ArbitraryInteger) -> IntegerLiteral {
    match value.to_i64().filter(|number| fits_small_integer(*number)) {
        Some(small) => IntegerLiteral::Small(small),
        None => IntegerLiteral::Large(value),
    }
}

#[cfg(test)]
mod tests {
    use super::{IntegerLiteral, integer_literal};
    use crate::number_literal::{NumberLiteral, read_number_literal};

    fn literal(text: &str) -> IntegerLiteral {
        match read_number_literal(text) {
            Ok(NumberLiteral::Integer(value)) => integer_literal(value),
            other => panic!("{text} read as {other:?}"),
        }
    }

    /// A literal that fits a `SmallInteger` is `Small`, and one step past
    /// either 61-bit edge is `Large`, as are the `i64` edges, which lie
    /// beyond them.
    // spec: semantics.literal.integer
    #[test]
    fn a_literal_at_a_small_integer_edge_is_small_and_one_past_it_is_large() {
        assert_eq!(literal("42"), IntegerLiteral::Small(42));
        assert_eq!(literal("-16rFF"), IntegerLiteral::Small(-255));
        assert_eq!(
            literal("1152921504606846975"),
            IntegerLiteral::Small(1_152_921_504_606_846_975)
        );
        assert_eq!(
            literal("-1152921504606846976"),
            IntegerLiteral::Small(-1_152_921_504_606_846_976)
        );
        assert_eq!(
            literal("-16r1000000000000000"),
            IntegerLiteral::Small(-1_152_921_504_606_846_976)
        );
        for text in [
            "1152921504606846976",
            "-1152921504606846977",
            "16r1000000000000000",
            "9223372036854775807",
            "-9223372036854775808",
            "-16r8000000000000000",
            "9223372036854775808",
            "-9223372036854775809",
            "99999999999999999999",
        ] {
            assert!(matches!(literal(text), IntegerLiteral::Large(_)), "{text}");
        }
    }
}
