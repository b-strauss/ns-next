//! Arithmetic run optimized and interpreted, the printed results
//! compared line for line (`docs/design/execution.md`, "Numbers"): what
//! machine code computes on a number -- unboxed in a float register, kept
//! in the raw area across a send, boxed into an `Array` or a slot, checked
//! at a loop's entry -- is what the interpreter's leaves compute.
#![cfg(ns_jit)]

use indoc::{formatdoc, indoc};
use std::path::PathBuf;
use std::rc::Rc;

use ns_runtime::{HostResult, HostSignal, Interpreter, Root, SourceOrigin, Symbol, ValueKind};

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// The lines `source`'s `run` writes, and how many bodies the optimizing
/// tier compiled meanwhile: optimized under the optimize stress mode where
/// `optimized` says -- each body optimized at its first spend -- and
/// otherwise interpreted.
fn run(source: &str, optimized: bool) -> (Vec<String>, u64) {
    let module = ns_syntax::parse(source).expect("the program parses");
    let resolved = ns_runtime::resolve(
        module,
        Rc::from(source),
        SourceOrigin::File(PathBuf::from("number_differential.ns")),
    )
    .expect("the program resolves");
    let mut interpreter = Interpreter::bootstrap();
    // Whatever the environment says: the stress gate runs the suite once
    // with `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(optimized);
    if optimized {
        interpreter.set_optimize_stress(true);
        // A body the breakpoint or the step stress mode patched is
        // neither optimized nor inlined.
        #[cfg(debug_assertions)]
        interpreter.set_stress_breakpoints(false);
        #[cfg(debug_assertions)]
        interpreter.set_stress_step(false);
    }
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let instance = expect_ok(
        interpreter.instantiate(&class, std::slice::from_ref(&platform)),
        "instantiate",
    );
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let text = interpreter.enter(|mutator| {
        let value = mutator.fetch(&answer);
        match value.kind() {
            ValueKind::Object(object) => mutator
                .heap()
                .str_value(object)
                .expect("run answers a String"),
            _ => panic!("run answers a String"),
        }
    });
    let lines = text.lines().map(str::to_owned).collect();
    (lines, interpreter.jit_statistics().optimized_bodies)
}

/// `body`, the body of `m: a with: b with: c`, sent twenty times with
/// `arguments`, the lines it prints optimized and interpreted compared:
/// programs found wrong once, each kept here.
fn prints_alike(body: &str, arguments: &str) {
    let source = formatdoc! {"
        class Regression usingPlatform: platform = (
          |
            builder = platform kernel StringBuilder new.
          |
        ) (
          class Opaque = () ()

          m: a with: b with: c = (
        {body}
          )

          public run = (
            | turn ::= 0. |
            [turn < 20] whileTrue: [
              builder
                  writeln: ([(self m: {arguments}) printString] on: Error do: [:error | error description]).
              turn:: turn + 1.
            ].
            ^builder asString
          )
        )
    "};
    let (interpreted, _) = run(&source, false);
    let (optimized, _) = run(&source, true);
    assert_eq!(optimized, interpreted, "{source}");
}

// spec: vm.machine.registers-held-between-frame-nodes
// spec: vm.machine.float-rows-as-leaf
#[test]
fn a_loop_whose_back_edge_a_fold_removes_keeps_its_float_accumulator() {
    // The accumulator's type-case folds to its trap, which removes the
    // back edge: the loop's `Float64` phi, whose value reads past the
    // literal's load had taken, stays, converted at the former head.
    prints_alike(
        indoc! {"
            | accumulator ::= b. turn ::= 0. |
            [turn < 1] whileTrue: [
              accumulator:: accumulator / (c ifTrue: [b] ifFalse: [18446744073709551616]).
              turn:: turn + 1.
            ].
            ^accumulator
        "},
        "1 with: 1 with: false",
    );
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_read_past_a_merge_a_fold_left_one_way_in_takes_its_binding() {
    // The `sqrt` folds to a trap, which removes the back edge: the read of
    // the accumulator past the loop, which its frame word held while the
    // head joined two ways, takes the value the one way left brings.
    prints_alike(
        indoc! {"
            | accumulator ::= b. turn ::= 0. |
            [turn < 1] whileTrue: [
              accumulator:: accumulator / ((a / ((-2.0 = accumulator) ifTrue: [c] ifFalse: [1])) sqrt).
              Opaque new.
              turn:: turn + 1.
            ].
            ^accumulator
        "},
        "-1 with: Float nan with: -1152921504606846975",
    );
}

// spec: vm.machine.leaf-contract
// spec: vm.machine.float-rows-as-leaf
#[test]
fn a_float_stored_into_an_array_is_tagged_again_past_the_store() {
    // The accumulator, a `Float64` a mixed phi takes tagged, is stored
    // into the array, whose barrier calls a leaf: its tagging, bound to
    // no register, is made again for the back edge past the call.
    prints_alike(
        indoc! {"
            | store = Array new: 3. accumulator ::= 0. turn ::= 0. |
            [turn < 4] whileTrue: [
              accumulator:: accumulator / b.
              store at: 1 put: accumulator.
              turn:: turn + 1.
            ].
            ^store at: 1
        "},
        "1 with: 0.0 with: false",
    );
}

mod support;
