//! What a block that reads or writes a variable of the method that made it
//! keeps of that method's activation: the variables it names, for as long as
//! the block is reachable, and no other (`docs/design/memory.md`, "What the
//! collector traces"; `r[runtime.memory.variable-lifetime]`).

use indoc::indoc;
use ns_runtime::{
    HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol, ValueKind,
};

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// How the bodies of a test run.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tier {
    Interpreted,
    Baseline,
}

const TIERS: [Tier; 2] = [Tier::Interpreted, Tier::Baseline];

/// A `Keeper` is no Boolean, so that a conditional hands it its block, which
/// names the variables it assigns by reference under both lowerings, and holds
/// it until it forgets it. `watch:at:` has a `WeakArray` alone hold an object
/// once the method that watches it lets it go. Each question answers what is
/// left of its objects after a collection: 1 for each that is gone, a digit
/// each.
const QUESTIONS: &str = indoc! {"
    class Questions usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        weak = kernel WeakArray new: 4.
        keeper = Keeper new.
        second = Keeper new.
      |
    ) (
      class Keeper = Object new (| public last ::= nil. |) (
        public ifTrue: action = (
          last:: action.
          ^nil
        )
        public run = (^last value)
        public take = (
          | taken = last. |
          last:: nil.
          ^taken
        )
        public forget = (last:: nil)
      )

      new: number at: index = (
        | made = {number}. |
        weak at: index put: made.
        ^made
      )

      collect = (
        kernel garbageCollect.
        kernel garbageCollect.
      )

      gone: count = (
        | answer ::= 0. index ::= 0. |
        collect.
        [index < count] whileTrue: [
          index:: index + 1.
          answer:: answer * 10 + ((weak at: index) isNil ifTrue: [1] ifFalse: [0]).
        ].
        ^answer
      )

      public forget = (
        keeper forget.
        second forget.
      )

      public standing = (
        | object ::= new: 5 at: 1. |
        keeper ifTrue: [object:: object].
        ^gone: 1
      )

      public standingForgotten = (
        | object ::= new: 5 at: 1. |
        keeper ifTrue: [object:: object].
        keeper forget.
        ^gone: 1
      )

      makeTwo = (
        | first ::= new: 5 at: 1. other ::= new: 6 at: 2. neither ::= new: 7 at: 3. |
        keeper ifTrue: [first:: first. first at: 1].
        second ifTrue: [other:: other. other at: 1].
        ^neither size
      )

      public returned = (
        | answer |
        makeTwo.
        answer:: (gone: 3) * 100 + keeper run * 10 + second run.
        keeper forget.
        answer:: answer * 1000 + (gone: 3).
        second forget.
        ^answer * 1000 + (gone: 3)
      )

      makeCycle = (
        | kept ::= nil. object ::= new: 5 at: 1. |
        keeper ifTrue: [
          kept:: kept.
          object:: object.
          object at: 1
        ].
        kept:: keeper last.
        ^0
      )

      public cycle = (
        | kept ::= nil. object ::= new: 5 at: 1. answer |
        keeper ifTrue: [
          kept:: kept.
          object:: object.
        ].
        kept:: keeper last.
        answer:: gone: 1.
        keeper forget.
        answer:: answer * 10 + (gone: 1).
        makeCycle.
        answer:: answer * 10 + (gone: 1).
        answer:: answer * 10 + keeper run.
        keeper forget.
        ^answer * 10 + (gone: 1)
      )

      makeEachOther = (
        | one ::= nil. two ::= nil. first ::= new: 5 at: 1. other ::= new: 6 at: 2. |
        keeper ifTrue: [
          two:: two.
          first:: first.
          two
        ].
        second ifTrue: [
          one:: one.
          other:: other.
          other at: 1
        ].
        one:: keeper last.
        two:: second last.
        ^0
      )

      public eachOther = (
        | answer |
        makeEachOther.
        second forget.
        answer:: (gone: 2) * 10 + keeper run value.
        keeper forget.
        ^answer * 100 + (gone: 2)
      )

      makeChain: named = (
        | object ::= new: 5 at: 1. |
        second ifTrue: [
          | between ::= new: 6 at: 2. |
          named ifTrue: [
            keeper ifTrue: [object:: object. object at: 1]
          ] ifFalse: [
            keeper ifTrue: [between:: between. between at: 1]
          ].
          object size + between size
        ].
        second run.
        second forget.
        ^0
      )

      public chain = (
        | answer |
        makeChain: true.
        answer:: (gone: 2) * 10 + keeper run.
        makeChain: false.
        answer:: answer * 1000 + (gone: 2) * 10 + keeper run.
        keeper forget.
        ^answer * 100 + (gone: 2)
      )

      public running = (
        | object ::= new: 5 at: 1. |
        keeper ifTrue: [
          | seen = gone: 1. |
          object:: object.
          seen * 10 + (object at: 1)
        ].
        ^keeper take value * 10 + (gone: 1)
      )

      public writing = (
        | object ::= new: 5 at: 1. answer |
        keeper ifTrue: [object:: new: 8 at: 2. 0].
        answer:: gone: 1.
        second ifTrue: [object:: object. object at: 1].
        keeper run.
        answer:: answer * 100 + (gone: 2).
        ^answer * 10 + second run
      )

      public writingAlone = (
        | object ::= new: 5 at: 1. answer |
        keeper ifTrue: [object:: new: 8 at: 2. 0].
        object:: nil.
        collect.
        keeper run.
        answer:: gone: 2.
        keeper forget.
        ^answer * 100 + (gone: 2)
      )

      public retrying = (
        | object ::= new: 5 at: 1. tries ::= 0. |
        ^[
          keeper ifTrue: [object:: object. object at: 1].
          tries:: tries + 1.
          collect.
          tries < 3 ifTrue: [Error signal: 'again'].
          keeper take value * 10 + tries
        ] on: Error do: [:error | error retry]
      )

      naming: object = (
        | own ::= object. |
        keeper ifTrue: [own:: own. own at: 1].
        ^gone: 1
      )

      public argument = (
        | answer held |
        answer:: naming: (new: 5 at: 1).
        keeper forget.
        answer:: answer * 10 + (gone: 1).
        held:: new: 6 at: 1.
        naming: held.
        keeper forget.
        answer:: answer * 10 + (gone: 1).
        ^answer * 10 + (held at: 1)
      )

      public oldBlock = (
        | object ::= {1}. answer ::= 0. index ::= 0. |
        keeper ifTrue: [object:: object. object at: 1].
        collect.
        [index < 5] whileTrue: [
          index:: index + 1.
          object:: {index}.
          churn.
          answer:: answer * 10 + keeper run.
        ].
        ^answer
      )

      churn = (
        | index ::= 0. last |
        [index < 3000] whileTrue: [
          last:: Array new: 200.
          index:: index + 1.
        ].
        ^last size
      )
    )
"};

/// Each question with what is left of its objects by
/// `r[runtime.memory.variable-lifetime]`.
const ANSWERS: [(&str, i64); 12] = [
    ("standing", 0),
    ("standingForgotten", 1),
    // The third object goes with the activation, each other with its block.
    ("returned", 1_056_101_111),
    // A block its own variable names is kept by neither.
    ("cycle", 1051),
    ("eachOther", 611),
    // A block inside another keeps what it names of either's variables, and
    // the outer one with it, whose other blocks name the method's.
    ("chain", 15_000_611),
    ("running", 51),
    ("writing", 108),
    ("writingAlone", 1011),
    ("retrying", 53),
    ("argument", 106),
    ("oldBlock", 12_345),
];

fn load(source: &str, lowering: Lowering, tier: Tier) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let origin = SourceOrigin::File("test.ns".into());
    let resolved = ns_runtime::resolve(module, source.into(), origin).expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    interpreter.set_jit_enabled(tier != Tier::Interpreted);
    #[cfg(debug_assertions)]
    if tier == Tier::Baseline {
        interpreter.set_stress(ns_runtime::StressMode::CompileEarly, true);
    }
    interpreter.set_optimization_budget(i64::MAX);
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    (interpreter, subject)
}

fn ask(interpreter: &mut Interpreter, subject: &Root, selector: &str) -> i64 {
    let answer = expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &[]),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// Which objects a program's blocks keep is what the blocks name, however
    /// they are held and wherever the activation that made them is.
    // spec: runtime.memory.variable-lifetime
    // spec: vm.heap.shared-registers-traced-through-closures
    fn a_block_keeps_the_variables_it_names_and_no_other(lowering) {
        for tier in TIERS {
            for (question, expected) in ANSWERS {
                let (mut interpreter, subject) = load(QUESTIONS, lowering, tier);
                for turn in 0..3 {
                    assert_eq!(
                        ask(&mut interpreter, &subject, question),
                        expected,
                        "{question}, {tier:?}, turn {turn}"
                    );
                    expect_ok(
                        interpreter.send(&subject, Symbol::intern("forget"), &[]),
                        "forget",
                    );
                }
            }
        }
    }
}

mod support;
