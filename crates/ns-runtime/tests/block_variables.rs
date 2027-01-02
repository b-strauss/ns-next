//! What a block that reads or writes a variable of the method that made it
//! keeps of that method's activation: the variables it names, for as long as
//! the block is reachable, and no other (`docs/design/memory.md`, "What the
//! collector traces"; `r[runtime.memory.variable-lifetime]`).

use indoc::indoc;
use ns_runtime::{
    HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol, Value, ValueKind,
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
    /// Where each frame that asks for a collection goes on interpreted, the
    /// compiled frames that called it standing below it.
    BaselineLeft,
    /// Once each body has run a few times.
    Optimized,
}

const TIERS: [Tier; 4] = [
    Tier::Interpreted,
    Tier::Baseline,
    Tier::BaselineLeft,
    Tier::Optimized,
];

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
        ephemeron = kernel Ephemeron new.
        ClassMirror = platform mirrors ClassMirror.
        layouts ::= 0.
      |
    ) (
      class Cell with: number = Object new (| public content = number. |) ()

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

      keeps: object = (
        keeper ifTrue: [object at: 1].
        kernel garbageCollect.
        kernel garbageCollect.
        ^(weak at: 1) isNil ifTrue: [1] ifFalse: [0]
      )

      lets: object = (
        keeper ifTrue: [object at: 1].
        keeper forget.
        kernel garbageCollect.
        kernel garbageCollect.
        ^(weak at: 1) isNil ifTrue: [1] ifFalse: [0]
      )

      public argumentItself = (
        | answer held |
        answer:: (keeps: (new: 5 at: 1)) * 10 + keeper run.
        answer:: answer * 10 + (lets: (new: 6 at: 1)).
        held:: new: 7 at: 1.
        answer:: answer * 10 + (lets: held).
        ^answer * 10 + (held at: 1)
      )

      ephemeron: answered = (
        ^answered * 100
          + (ephemeron key isNil ifTrue: [10] ifFalse: [0])
          + (ephemeron value isNil ifTrue: [1] ifFalse: [0])
      )

      makeValueNamingItsKey = (
        | object ::= new: 5 at: 1. |
        keeper ifTrue: [object:: object. object at: 1].
        ephemeron key: object.
        ephemeron value: keeper last.
        ^0
      )

      public ephemeronValue = (
        | answer |
        makeValueNamingItsKey.
        answer:: ephemeron: (gone: 1) * 10 + keeper run.
        keeper forget.
        ^answer * 1000 + (ephemeron: (gone: 1))
      )

      public ephemeronValueStanding = (
        | object ::= new: 5 at: 1. answer |
        keeper ifTrue: [object:: object. object at: 1].
        ephemeron key: object.
        ephemeron value: keeper last.
        answer:: ephemeron: (gone: 1) * 10 + keeper run.
        keeper forget.
        ^answer * 1000 + (ephemeron: (gone: 1))
      )

      makeKeyNaming = (
        | object ::= new: 5 at: 1. other ::= new: 6 at: 2. |
        keeper ifTrue: [object:: object. object at: 1].
        ephemeron key: keeper last.
        ephemeron value: other.
        ^0
      )

      public ephemeronKey = (
        | answer |
        makeKeyNaming.
        answer:: ephemeron: (gone: 2) * 10 + keeper run.
        keeper forget.
        ^answer * 10000 + (ephemeron: (gone: 2))
      )

      layOutAnew = (
        | builder = (ClassMirror reflecting: Cell) mixin declaration asBuilder. |
        layouts:: layouts + 1.
        builder header source:
          'class Cell with: number = Object new (| public added' , layouts printString
            , ' = 7. public content = number. |)'.
        builder install.
      )

      watched: number = (
        | made = Cell with: number. |
        weak at: 1 put: made.
        ^made
      )

      forwarded = (
        | answer |
        layOutAnew.
        answer:: keeper run content * 10
          + (keeper run == (weak at: 1) ifTrue: [1] ifFalse: [0]).
        answer:: answer * 10 + (gone: 1).
        ^answer * 10 + keeper run content
      )

      makeCell = (
        | cell ::= watched: 5. |
        keeper ifTrue: [cell:: cell. cell].
        ^0
      )

      public forwardedReturned = (
        | answer |
        makeCell.
        answer:: forwarded.
        keeper forget.
        ^answer * 10 + (gone: 1)
      )

      public forwardedStanding = (
        | cell ::= watched: 5. answer |
        keeper ifTrue: [cell:: cell. cell].
        answer:: forwarded.
        keeper forget.
        ^answer * 10 + (gone: 1)
      )

      public forwardedAndWritten = (
        | cell ::= watched: 5. own answer |
        keeper ifTrue: [cell:: cell. cell].
        second ifTrue: [cell:: Cell with: 8. 0].
        own:: cell.
        answer:: forwarded.
        second run.
        ^(answer * 10 + keeper run content) * 100
          + (cell content * 10) + own content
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
const ANSWERS: [(&str, i64); 19] = [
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
    // An argument is a word of the sender's too, which needs it here no more.
    ("argumentItself", 5107),
    ("oldBlock", 12_345),
    // An `Ephemeron` whose value is a block that names the key keeps neither.
    ("ephemeronValue", 500_111),
    ("ephemeronValueStanding", 500_111),
    // One keyed by a block keeps its value as long as the block is held.
    ("ephemeronKey", 5_001_111),
    // An install that lays a class out anew puts a new object in the place of
    // each instance, in the variables blocks keep too.
    ("forwardedReturned", 51_051),
    ("forwardedStanding", 51_051),
    ("forwardedAndWritten", 5_105_885),
];

/// What each method answers at the last of many turns, whose object alone it
/// watches: 1000 more for each time it was gone after a collection. A turn in
/// seven passes a `Passing` for the condition, which is handed the block of the
/// conditional and holds it, and so does the last; every other passes a
/// Boolean, for which no block is made.
const LIVES: &str = indoc! {"
    class Lives usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        passing = Passing new.
        holding = Holding new.
        subject = Subject new.
        weak = kernel WeakArray new: 1.
      |
    ) (
      class Passing = Object new (| last |) (
        public ifTrue: action = (
          last:: action.
          ^action value
        )
      )

      class Holding = Object new (| last |) (
        public ifTrue: action = (
          last:: action.
          ^1
        )
      )

      class Subject = Object new () (
        public before: made other: other watched: watched = (
          | kept own |
          own:: 1.
          kept:: watch: watched.
          other ifTrue: [kept:: nil].
          made ifTrue: [own:: own + 1].
          ^own + (gone: watched)
        )

        public between: made other: other watched: watched = (
          | kept own |
          own:: 1.
          kept:: watch: watched.
          made ifTrue: [own:: own + 1].
          other ifTrue: [kept:: nil].
          ^own + (gone: watched)
        )

        public collected: made other: other watched: watched = (
          | kept own |
          own:: 1.
          kept:: watch: watched.
          other ifTrue: [kept:: nil].
          own:: own + (gone: watched).
          made ifTrue: [own:: own + 1].
          ^own + (gone: watched)
        )

        public escaping: made other: other watched: watched = (
          | kept own |
          own:: 1.
          kept:: watch: watched.
          other ifTrue: [kept:: nil].
          made ifTrue: [own:: own + 1].
          ^own
        )

        public itself: made other: other watched: watched = (
          | kept own |
          own:: 1.
          kept:: watch: watched.
          made ifTrue: [
            kept:: kept.
            own:: own + 1.
          ].
          ^own + (gone: watched)
        )

        public parting: block with: condition odd: odd watched: watched = (
          | own local |
          own:: 1.
          local:: block.
          own:: own + local value.
          odd ifTrue: [
            condition ifTrue: [own:: own + 1].
          ] ifFalse: [
            condition ifTrue: [
              local:: nil.
              own:: own + 1.
            ].
          ].
          ^own + (gone: watched)
        )
      )

      gone: watched = (
        watched ifFalse: [^0].
        kernel garbageCollect.
        ^(weak at: 1) isNil ifTrue: [1000] ifFalse: [0]
      )

      watch: watched = (
        | held = {watched}. |
        watched ifTrue: [weak at: 1 put: held].
        ^held
      )

      each: work turns: turns = (
        | index ::= 0. answer ::= 0. |
        [index < turns] whileTrue: [
          | made |
          index:: index + 1.
          made:: index \\\\ 7 = 3 | (index = turns) ifTrue: [passing] ifFalse: [index \\\\ 2 = 0].
          answer:: work value: made value: index = turns.
        ].
        ^answer
      )

      public before: turns = (
        ^each: [:made :watched | subject before: made other: false watched: watched] turns: turns
      )

      public between: turns = (
        ^each: [:made :watched | subject between: made other: false watched: watched] turns: turns
      )

      public collected: turns = (
        ^each: [:made :watched | subject collected: made other: false watched: watched] turns: turns
      )

      public escaping: turns = (
        | own = each: [:made :watched | subject escaping: made other: false watched: watched] turns: turns. |
        ^own + (gone: true)
      )

      public itself: turns = (
        ^each: [:made :watched | subject itself: made other: false watched: watched] turns: turns
      )

      turning: turns odd: watchOdd = (
        | index ::= 0. answer ::= 0. |
        [index < turns] whileTrue: [
          | held condition isLast |
          index:: index + 1.
          held:: {1}.
          isLast:: index = turns.
          isLast ifTrue: [weak at: 1 put: held].
          condition:: index \\\\ 7 = 3 | isLast ifTrue: [holding] ifFalse: [index \\\\ 3 = 0].
          answer:: subject
            parting: (reading: held)
            with: condition
            odd: (isLast ifTrue: [watchOdd] ifFalse: [index \\\\ 2 = 1])
            watched: (isLast ifTrue: [held:: nil. true] ifFalse: [false]).
        ].
        ^answer
      )

      reading: held = (^[held at: 1])

      public partingOdd: turns = (^turning: turns odd: true)
      public partingEven: turns = (^turning: turns odd: false)
    )
"};

/// Each method with what it answers.
const LIVED: [(&str, i64); 7] = [
    // The block that names the watched object is never made.
    ("before:", 1002),
    ("between:", 1002),
    ("collected:", 2002),
    ("escaping:", 1002),
    // The block that names it is made, and held.
    ("itself:", 2),
    // One of two blocks is made, and the ways are one again after it: the
    // block of the odd turns names a counter alone, the other the object.
    ("partingOdd:", 1002),
    ("partingEven:", 2),
];

fn load(source: &str, lowering: Lowering, tier: Tier) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let origin = SourceOrigin::File("test.ns".into());
    let resolved = ns_runtime::resolve(module, source.into(), origin).expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    interpreter.set_jit_enabled(tier != Tier::Interpreted);
    #[cfg(debug_assertions)]
    if tier != Tier::Interpreted {
        interpreter.set_stress(ns_runtime::StressMode::CompileEarly, true);
    }
    interpreter.set_optimization_budget(match tier {
        Tier::Optimized => 100,
        Tier::Interpreted | Tier::Baseline | Tier::BaselineLeft => i64::MAX,
    });
    interpreter.set_every_safepoint_exits(tier == Tier::BaselineLeft);
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    (interpreter, subject)
}

fn ask(interpreter: &mut Interpreter, subject: &Root, selector: &str, turns: Option<i64>) -> i64 {
    let turns: Vec<Root> = turns
        .map(|turns| interpreter.stash(Value::small_integer(turns)))
        .into_iter()
        .collect();
    let answer = expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &turns),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// Which objects a program's blocks keep is what the blocks name, however
    /// they are held -- by an `Ephemeron` whose key they are, or name, too --,
    /// wherever the activation that made them is, and where an install puts
    /// another object in the place of one they keep.
    // spec: runtime.memory.variable-lifetime
    // spec: vm.heap.shared-registers-traced-through-closures
    // spec: runtime.memory.ephemeron
    // spec: runtime.forward-identity
    fn a_block_keeps_the_variables_it_names_and_no_other(lowering) {
        for tier in TIERS {
            for (question, expected) in ANSWERS {
                let (mut interpreter, subject) = load(QUESTIONS, lowering, tier);
                for turn in 0..if tier == Tier::Optimized { 20 } else { 3 } {
                    assert_eq!(
                        ask(&mut interpreter, &subject, question, None),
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

ns_runtime::for_each_lowering! {
    /// A block passed without being made keeps nothing, whichever others of the
    /// activation were made, held or met it, in every tier and wherever a
    /// collection falls.
    // spec: runtime.memory.variable-lifetime
    // spec: vm.heap.shared-registers-traced-through-closures
    fn a_block_never_made_keeps_no_variable(lowering) {
        for tier in TIERS {
            let turns = if tier == Tier::Optimized { 500 } else { 3 };
            for (method, expected) in LIVED {
                let (mut interpreter, subject) = load(LIVES, lowering, tier);
                assert_eq!(
                    ask(&mut interpreter, &subject, method, Some(turns)),
                    expected,
                    "{method} {tier:?}"
                );
            }
        }
    }
}

mod support;
