//! What records a program (`ns_memory::reach`; `docs/design/README.md`,
//! "The tests a gate leaves out"): every host run but the core library's
//! boot. Each test asks what its own process recorded, so each needs the
//! process nextest gives it. A build without debug assertions records
//! nothing.
#![cfg(debug_assertions)]

use ns_runtime::reach::{Reach, is_recorded};
use ns_runtime::{Interpreter, Lowering, Symbol, Value};

#[test]
fn a_boot_alone_reaches_no_program() {
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        // An entry runs no Newspeak code.
        let _ = interpreter.enter(|mutator| {
            let array = mutator.new_array(vec![Value::small_integer(1)]);
            mutator.stash(Value::object(array))
        });
    }
    assert!(is_recorded(Reach::Runtime));
    assert!(!is_recorded(Reach::Program));
}

#[test]
fn a_run_reaches_the_program() {
    let mut interpreter = Interpreter::bootstrap();
    let three = interpreter.stash(Value::small_integer(3));
    assert!(!is_recorded(Reach::Program));
    let printed = interpreter.send(&three, Symbol::intern("printString"), &[]);
    assert!(printed.is_ok());
    assert!(is_recorded(Reach::Program));
}

/// A send its decision alone answers starts no activation, and is a program
/// all the same.
#[test]
fn a_send_a_primitive_answers_reaches_the_program() {
    let mut interpreter = Interpreter::bootstrap();
    let three = interpreter.stash(Value::small_integer(3));
    let sum = interpreter.send(&three, Symbol::intern("+"), std::slice::from_ref(&three));
    assert!(sum.is_ok());
    assert!(is_recorded(Reach::Program));
}

mod support;
