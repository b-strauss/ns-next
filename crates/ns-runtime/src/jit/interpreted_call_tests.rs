//! Calls from machine code into a callee the interpreter runs
//! (`docs/design/execution.md`, "The interpreter runs above standing
//! frames"): the caller's frame stands, and the callee's return goes back into
//! its code.

use std::rc::Rc;

use indoc::indoc;

use super::Tier;
use super::inlining_tests::UncompiledCalleesLeave;
#[cfg(debug_assertions)]
use super::leaving_tests::SEARCHES_AT_THE_TOP;
use super::standing_tests::{Ran, Subject, a_stress_mode_is_on, expect_ok};
use crate::bytecode::{CompiledCode, Instruction};
use crate::debugger::{Command, Evaluation, Event, LineBreakpoint, ModuleName};
#[cfg(debug_assertions)]
use crate::heap::read_scopes::FollowedRoom;
use crate::interpreter::inline_cache::MethodSide;
use crate::interpreter::method_code;
use crate::mixin::MethodEntry;
use crate::{Lowering, StressMode, Symbol};

/// One caller for each kind of callee: a method, a block, a factory and the
/// handler of a message not understood, each callee too heavy to inline. Each
/// caller holds an object and a `Float` across its calls, and answers what the
/// callee did and whether it found both.
const CALLERS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. |
    ) (
      class Held number: count = Object new (
        | public number = count. |
      ) ()

      heavy: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      makeBlock = (
        ^[:value | | last |
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last]
      )

      doesNotUnderstand: message = (
        ^self heavy: (message arguments at: 1)
      )

      found: raw held: held sum: sum = (
        ^((raw * 1.0e120) > 0.09 and: [held number = 7]) ifTrue: [sum] ifFalse: [0]
      )

      public heldClass = (
        ^Held
      )

      public method: count = (
        | index ::= 0. sum ::= 0. held = Held number: 7. raw ::= 0.1. |
        raw:: raw * tiny.
        [index < count] whileTrue: [
          sum:: sum + (self heavy: 5).
          index:: index + 1.
        ].
        ^self found: raw held: held sum: sum
      )

      public block: count = (
        | index ::= 0. sum ::= 0. held = Held number: 7. raw ::= 0.1. block |
        block:: self makeBlock.
        raw:: raw * tiny.
        [index < count] whileTrue: [
          sum:: sum + (block value: 5).
          index:: index + 1.
        ].
        ^self found: raw held: held sum: sum
      )

      public factory: count = (
        | index ::= 0. sum ::= 0. held = Held number: 7. raw ::= 0.1. |
        raw:: raw * tiny.
        [index < count] whileTrue: [
          sum:: sum + (Held number: 5) number.
          index:: index + 1.
        ].
        ^self found: raw held: held sum: sum
      )

      public unknown: count = (
        | index ::= 0. sum ::= 0. held = Held number: 7. raw ::= 0.1. |
        raw:: raw * tiny.
        [index < count] whileTrue: [
          sum:: sum + (self isUnknown: 5).
          index:: index + 1.
        ].
        ^self found: raw held: held sum: sum
      )
    ) : ()
"};

pub(super) fn body(subject: &mut Subject, selector: &str) -> Rc<CompiledCode> {
    let class = &subject.class;
    subject.interpreter.enter(|mutator| {
        let selector = Symbol::intern(selector);
        method_code(mutator, class, MethodSide::Instance, selector).expect("the method")
    })
}

/// The first block `selector`'s body makes.
fn block_of(subject: &mut Subject, selector: &str) -> Rc<CompiledCode> {
    let made = body(subject, selector)
        .instructions()
        .into_iter()
        .find_map(|instruction| match instruction {
            Instruction::MakeClosure { code, .. } => Some(code),
            _ => None,
        });
    made.expect("a block")
}

/// The factory body of the class `selector` answers.
fn factory_of(subject: &mut Subject, selector: &str) -> Rc<CompiledCode> {
    let answered = subject
        .interpreter
        .send(&subject.instance, Symbol::intern(selector), &[]);
    let class = expect_ok(answered, selector);
    subject.interpreter.enter(|mutator| {
        let class = mutator.fetch(&class).as_object().expect("a class");
        let application = mutator.heap.class_application(class);
        let mixin = Rc::clone(&application.expect("a class").mixin);
        let class_side = mutator.metaclass_mixin(&mixin);
        let factory = class_side.methods.values().find_map(|entry| match entry {
            MethodEntry::Factory(factory) => Some(Rc::clone(&factory.code)),
            _ => None,
        });
        factory.expect("a factory")
    })
}

/// The body each caller of `CALLERS` calls.
fn callee(subject: &mut Subject, caller: &str) -> Rc<CompiledCode> {
    match caller {
        "method:" => body(subject, "heavy:"),
        "block:" => block_of(subject, "makeBlock"),
        "factory:" => factory_of(subject, "heldClass"),
        _ => body(subject, "doesNotUnderstand:"),
    }
}

const KINDS: [&str; 4] = ["method:", "block:", "factory:", "unknown:"];

crate::for_each_lowering! {
    /// A callee without machine code is interpreted above its caller, whose
    /// frame stands: the caller leaves its code at no call, in baseline and in
    /// optimized code, and finds what it held after each. The handler of a
    /// message not understood is called so whether it has machine code or not.
    // spec: vm.machine.interpreted-callee
    fn an_uncompiled_callee_leaves_its_caller_standing(lowering) {
        for optimizes in [false, true] {
            for caller in KINDS {
                let mut subject = Subject::new(CALLERS, lowering, optimizes);
                callee(&mut subject, caller).jit.refuse();
                subject.warm(caller, 9, 45);
                let ran = subject.send(caller, 40);
                assert_eq!(ran.answer, 200, "{caller}, {optimizes}");
                // Under the reference lowering every send is an exit.
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let (before, after) = (ran.before, ran.after);
                assert_eq!(after.exits, before.exits, "{caller}, {optimizes}: {after:?}");
                assert_eq!(after.abandoned_bodies, 0, "{caller}, {optimizes}");
                assert!(
                    after.interpreted_calls - before.interpreted_calls >= 40,
                    "{caller}, {optimizes}: {after:?}"
                );
                let tier = if optimizes { Tier::Optimized } else { Tier::Baseline };
                let caller_code = body(&mut subject, caller);
                subject.interpreter.enter(|mutator| {
                    assert!(mutator.jit.held.is_empty());
                    let ran_in = mutator.jit.bodies.iter().any(|body| {
                        body.is_entrant()
                            && body.tier == tier
                            && body.code.upgrade().is_some_and(|each| Rc::ptr_eq(&each, &caller_code))
                    });
                    assert!(ran_in, "{caller} has code of its tier");
                });
            }
        }
    }
}

/// One caller for each further way machine code calls a body: by `super`, to a
/// `private` method, at a site that saw six classes, for an initializer and for
/// a future, whose callee is the kernel's `resolve`.
const FURTHER_CALLERS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      class Base = Object new () (
        public heavy: value = (
          | last |
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          ^last
        )
      )
      class Two = Base new () ()
      class Three = Base new () ()
      class Four = Base new () ()
      class Five = Base new () ()
      class Six = Base new () ()

      class Derived = Base new () (
        public heavy: value = (
          ^0
        )

        public run: count = (
          | index ::= 0. sum ::= 0. |
          [index < count] whileTrue: [
            sum:: sum + (super heavy: 5).
            index:: index + 1.
          ].
          ^sum
        )
      )

      class Weighed value: value = Object new (
        | first = value max: 1. second = first max: 2. public weight = second max: value. |
      ) ()

      private hidden: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      public baseClass = (
        ^Base
      )

      public weighedClass = (
        ^Weighed
      )

      public super: count = (
        ^Derived new run: count
      )

      public private: count = (
        | index ::= 0. sum ::= 0. |
        [index < count] whileTrue: [
          sum:: sum + (hidden: 5).
          index:: index + 1.
        ].
        ^sum
      )

      public megamorphic: count = (
        | index ::= 0. sum ::= 0. all = {Base new. Two new. Three new. Four new. Five new. Six new}. |
        [index < count] whileTrue: [
          sum:: sum + ((all at: index \\\\ 6 + 1) heavy: 5).
          index:: index + 1.
        ].
        ^sum
      )

      public initializer: count = (
        | index ::= 0. sum ::= 0. |
        [index < count] whileTrue: [
          sum:: sum + (Weighed value: 5) weight.
          index:: index + 1.
        ].
        ^sum
      )

      public future: count = (
        | index ::= 0. sum ::= 0. |
        [index < count] whileTrue: [
          || weight = index max: 5. ||
          sum:: sum + (weight min: 5).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// The body each caller of `FURTHER_CALLERS` calls.
fn further_callee(subject: &mut Subject, caller: &str) -> Rc<CompiledCode> {
    let class = match caller {
        "private:" => return body(subject, "hidden:"),
        "future:" => {
            return subject.interpreter.enter(|mutator| {
                let class = mutator.builtin_class(crate::BuiltinClass::FutureImplementation);
                let application = mutator.heap.class_application(class).expect("a class");
                let resolve = application.mixin.compiled_method(Symbol::RESOLVE);
                Rc::clone(&resolve.expect("the kernel's").code)
            });
        }
        "initializer:" => "weighedClass",
        _ => "baseClass",
    };
    let answered = (subject.interpreter).send(&subject.instance, Symbol::intern(class), &[]);
    let class = expect_ok(answered, class);
    subject.interpreter.enter(|mutator| {
        if caller != "initializer:" {
            let heavy = Symbol::intern("heavy:");
            return method_code(mutator, &class, MethodSide::Instance, heavy).expect("the method");
        }
        let class = mutator.fetch(&class).as_object().expect("a class");
        let application = mutator.heap.class_application(class).expect("a class");
        let initializer = application.mixin.initializer_code.as_ref();
        Rc::clone(initializer.expect("an initializer"))
    })
}

crate::for_each_lowering! {
    /// Whatever way machine code calls a body without machine code, its frame
    /// stands: through a cell on a `super` or a private chain, through the
    /// megamorphic stub, and through the leaves that call an initializer and
    /// force a future.
    // spec: vm.machine.interpreted-callee
    fn every_way_of_calling_an_interpreted_body_leaves_its_caller_standing(lowering) {
        for optimizes in [false, true] {
            for caller in ["super:", "private:", "megamorphic:", "initializer:", "future:"] {
                let mut subject = Subject::new(FURTHER_CALLERS, lowering, optimizes);
                further_callee(&mut subject, caller).jit.refuse();
                subject.warm(caller, 12, 60);
                let ran = subject.send(caller, 42);
                assert_eq!(ran.answer, 210, "{caller}, {optimizes}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let (before, after) = (ran.before, ran.after);
                assert_eq!(after.exits, before.exits, "{caller}, {optimizes}: {after:?}");
                assert!(
                    after.interpreted_calls - before.interpreted_calls >= 42,
                    "{caller}, {optimizes}: {after:?}"
                );
            }
        }
    }
}

/// Where such a call has to be an exit, more of them than a budget holds
/// abandon neither tier's code of the caller.
// spec: vm.machine.interpreted-callee
#[test]
fn an_exit_for_want_of_the_callee_s_code_is_charged_to_no_caller() {
    if a_stress_mode_is_on() {
        return;
    }
    let _leaving = UncompiledCalleesLeave::at_each_call();
    for optimizes in [false, true] {
        for caller in KINDS {
            let mut subject = Subject::new(CALLERS, Lowering::Optimized, optimizes);
            callee(&mut subject, caller).jit.refuse();
            subject.warm(caller, 9, 45);
            // Its bodies are kept however often they exit.
            subject
                .interpreter
                .set_stress(StressMode::CompileEarly, false);
            let ran = subject.send(caller, 1000);
            assert_eq!(ran.answer, 5000, "{caller}, {optimizes}");
            let (before, after) = (ran.before, ran.after);
            assert!(
                after.exits - before.exits >= 1000,
                "{caller}, {optimizes}: {after:?}"
            );
            assert_eq!(after.abandoned_bodies, 0, "{caller}, {optimizes}");
            assert_eq!(after.abandoned_optimized_bodies, 0, "{caller}, {optimizes}");
        }
    }
}

/// `crosses:` has a callee end past its caller, by a block's `^` (1), by
/// `return:` (2) or by `retry` (3), whose handler's body runs twice; `middle:`
/// has an `ensure:` on the way.
const PAST_THE_CALLER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. ended ::= 0. tries ::= 0. |
    ) (
      heavy: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      leave: value with: block = (
        | last way |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        way:: value.
        way = 1 ifTrue: [block value: 50].
        Error signal: 'left'.
        ^0
      )

      standing: way with: block = (
        | raw ::= 0.1. answer |
        raw:: raw * tiny.
        self heavy: way.
        answer:: self leave: way with: block.
        ended:: ended + 1000.
        ^answer + raw
      )

      middle: way with: block = (
        ^[self standing: way with: block] ensure: [ended:: ended + 1]
      )

      byReturn: way = (
        self middle: way with: [:value | ^value].
        ^0
      )

      byHandler: way = (
        | held ::= {way}. tried ::= 0. answer |
        answer:: [
          tried:: tried + 1.
          (way = 3 and: [tried = 2])
            ifTrue: [50]
            ifFalse: [self middle: way with: held]
        ] on: Error do: [:error |
          way = 3 ifTrue: [error retry].
          error return: 50].
        ^answer + (held at: 1) - way
      )

      public crosses: way = (
        | answer raw ::= 0.1. |
        ended:: 0.
        raw:: raw * tiny.
        answer:: way = 1 ifTrue: [self byReturn: way] ifFalse: [self byHandler: way].
        ^(raw * 1.0e120) > 0.09 ifTrue: [answer * 10 + ended] ifFalse: [0]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A callee the interpreter runs above a standing caller unwinds past it,
    /// by a non-local return, a handler's `return:` and its `retry`: the
    /// caller goes on nowhere, the `ensure:` below it runs once and the frame
    /// the unwind ends at goes on with what it held.
    // spec: vm.machine.interpreted-callee
    // spec: runtime.unwind
    fn a_callee_that_unwinds_past_a_standing_caller(lowering) {
        for optimizes in [false, true] {
            for way in 1..=3 {
                let mut subject = Subject::new(PAST_THE_CALLER, lowering, optimizes);
                body(&mut subject, "leave:with:").jit.refuse();
                subject.warm("crosses:", way, 501);
                let ran = subject.send("crosses:", way);
                assert_eq!(ran.answer, 501, "{way}, {optimizes}");
                subject.interpreter.enter(|mutator| assert!(mutator.jit.held.is_empty()));
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let (before, after) = (ran.before, ran.after);
                assert!(
                    after.interpreted_calls > before.interpreted_calls,
                    "{way}, {optimizes}: {after:?}"
                );
            }
        }
    }
}

/// `makeAgain:` makes a `Thing` from a site of its own, only when its argument
/// is 1.
const MADE_AT_TWO_SITES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      class Thing number: aNumber = Object new (
        | public number = aNumber. |
      ) ()

      public thingClass = (
        ^Thing
      )

      public make: number = (
        ^(Thing number: number) number
      )

      public makeAgain: number = (
        number = 1 ifTrue: [^(Thing number: number) number].
        ^0
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A factory, whose entries from machine code the miss leaf alone counts,
    /// was abandoned, and is revived by such an entry: every cell that refused
    /// its calls is written afresh, not only that of the site that missed.
    // spec: vm.machine.cells-follow-entries
    fn a_revival_by_a_miss_writes_every_cell_afresh(lowering) {
        let mut subject = Subject::new(MADE_AT_TWO_SITES, lowering, false);
        subject.warm("make:", 3, 3);
        subject.warm("makeAgain:", 3, 0);
        let factory = factory_of(&mut subject, "thingClass");
        subject.interpreter.set_jit_revival_entries(1);
        let before = subject.interpreter.jit_statistics();
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            assert_eq!(subject.send("makeAgain:", 1).answer, 1);
            return;
        }
        subject.interpreter.enter(|mutator| {
            for _ in 0..crate::jit::EXIT_BUDGET {
                crate::jit::count_exit(mutator, &factory, None);
            }
            assert!(factory.jit.is_abandoned());
        });
        assert_eq!(subject.interpreter.verify_cells(), Ok(()));
        let revived = subject.send("makeAgain:", 1);
        assert_eq!(revived.answer, 1);
        assert_eq!(revived.after.revived_bodies - before.revived_bodies, 1);
        assert!(revived.after.miss_leaf_calls > revived.before.miss_leaf_calls);
        assert_eq!(subject.interpreter.verify_cells(), Ok(()));
        assert_eq!(subject.send("make:", 4).answer, 4);
    }
}

/// `compiled:last:way:` and `interpreted:last:way:` call each other down to the
/// depth `last`, or, with 0, to the depth limit, whose error `run:` takes; the
/// second has no machine code. At the bottom a collection runs (1), an error is
/// signalled that a handler there resumes (2), one that `run:` takes (3), a
/// block returns from `run:` (4), or errors are taken there `few` or `many`
/// times (5 and 6), many again after one at every second level (7). Each frame
/// holds an object and a `Float` across its call.
const ALTERNATING: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. numbers = {1. 2. 3}. deepest ::= 0. lowest ::= 0. |
    ) (
      heavy: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      interpreted: depth way: way end: end = (
        | held last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        held:: {depth}.
        ^(self compiled: depth + 1 way: way end: end) + 1 + (held at: 1) - depth
      )

      compiled: depth way: way end: end = (
        | raw ::= 0.1. held answer |
        deepest:: depth.
        way = 7 ifTrue: [self taking: 1].
        depth = lowest ifTrue: [^self bottom: way end: end].
        raw:: raw * tiny.
        held:: {depth}.
        self heavy: depth.
        self heavy: depth.
        answer:: self interpreted: depth + 1 way: way end: end.
        ^(raw * 1.0e120) > 0.09
          ifTrue: [answer + 1 + (held at: 1) - depth]
          ifFalse: [0]
      )

      taking: count = (
        | index ::= 0. |
        [index < count] whileTrue: [
          [numbers at: 7] on: Error do: [:error | error return: 1].
          index:: index + 1.
        ].
        ^0
      )

      bottom: way end: end = (
        way = 1 ifTrue: [(Array new: 400000) size. ^self heavy: 0].
        way = 2 ifTrue: [^(Exception signal: 'resumed') - 3].
        way = 3 ifTrue: [^numbers at: 7].
        way = 4 ifTrue: [^end value].
        ^self taking: (way = 5 ifTrue: [10] ifFalse: [200])
      )

      down: way = (
        ^self compiled: 1 way: way end: [^7]
      )

      ask: way = (
        ^[self down: way] on: Exception do: [:error |
          way = 2 ifTrue: [error resume: 3] ifFalse: [error return: 9]]
      )

      public last: depth = (
        lowest:: depth.
        ^depth
      )

      public run: way = (
        | answer |
        deepest:: 0.
        answer:: self ask: way.
        ^answer * 100000 + deepest
      )
    ) : ()
"};

/// What `run:` answers for `way` at the depth `last` of `ALTERNATING`, an odd
/// one.
pub(super) fn alternated(way: i64, last: i64) -> i64 {
    let answer = match way {
        // `heavy:` answers 4 at the least.
        1 => 4 + last - 1,
        3 => 9,
        4 => 7,
        _ => last - 1,
    };
    answer * 100_000 + last
}

/// The thread's stack a debug build's run loop, its leaves and a test's own
/// calls need above the room machine code asks for: far less than one native
/// frame for each level of `ALTERNATING` at the depth limit would take.
const RUN_LOOP_BYTES: usize = 1 << 20;

/// Runs `run` on a thread whose stack has room for the leaves and one run loop.
fn on_a_small_stack(run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(crate::jit::NATIVE_STACK_NEED + RUN_LOOP_BYTES)
        .spawn(run)
        .expect("a thread")
        .join()
        .expect("the run finished");
}

/// `ALTERNATING` in baseline or optimized code, warmed at the depth 21.
pub(super) fn alternating(lowering: Lowering, optimizes: bool) -> Subject {
    let mut subject = Subject::new(ALTERNATING, lowering, optimizes);
    body(&mut subject, "interpreted:way:end:").jit.refuse();
    subject.warm("last:", 21, 21);
    for way in [5, 2, 3, 4] {
        subject.warm("run:", way, alternated(way, 21));
    }
    subject
}

crate::for_each_lowering! {
    /// Machine code and the interpreter call each other down to the depth
    /// limit in one run loop, on a thread with no room for a native frame a
    /// level, and meet the limit where the interpreter alone does; a
    /// collection, the search of a handler, an unwind and a non-local return
    /// go through the thousands of stretches between them.
    // spec: vm.machine.interpreted-callee
    // spec: runtime.depth-limit
    fn machine_code_and_interpreter_alternate_to_the_depth_limit(lowering) {
        on_a_small_stack(move || {
            let mut interpreted = Subject::new(ALTERNATING, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let limited = interpreted.send("run:", 5).answer;
            assert!(limited > 900_000 + 40_000, "{limited}");
            // The reference lowering's sends all leave machine code, slowly.
            let (deep, tiers): (i64, &[bool]) = match lowering {
                Lowering::Reference => (3_001, &[false]),
                Lowering::Optimized => (30_001, &[false, true]),
            };
            for &optimizes in tiers {
                let mut subject = alternating(lowering, optimizes);
                subject.send("last:", deep);
                for way in 1..=5 {
                    let ran = subject.send("run:", way);
                    assert_eq!(ran.answer, alternated(way, deep), "{way}, {optimizes}");
                    subject.interpreter.enter(|mutator| assert!(mutator.jit.held.is_empty()));
                    if a_stress_mode_is_on() || lowering == Lowering::Reference {
                        continue;
                    }
                    let held = ran.after.stretches_held - ran.before.stretches_held;
                    assert!(held >= 15_000, "{way}, {optimizes}: {held} stretches");
                }
                subject.send("last:", 0);
                let ran = subject.send("run:", 5);
                assert_eq!(ran.answer, limited, "{optimizes}");
                subject.interpreter.enter(|mutator| assert!(mutator.jit.held.is_empty()));
            }
        });
    }
}

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// What goes through the held stretches takes steps in proportion to their
    /// number: a collection, a handler's search from the top with the unwind
    /// to it, and a non-local return at ten times the levels take about ten
    /// times the steps, and an exit at the top takes as many at any depth.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.standing-frames
    fn what_goes_through_the_stretches_takes_a_step_a_frame(lowering) {
        for optimizes in [false, true] {
            let mut subject = alternating(lowering, optimizes);
            let mut taken = |last: i64, way: i64| {
                subject.send("last:", last);
                let steps = |subject: &mut Subject| {
                    (subject.interpreter).enter(|mutator| mutator.jit.stood_in.steps.get())
                };
                let before = steps(&mut subject);
                let ran = subject.send("run:", way);
                assert_eq!(ran.answer, alternated(way, last), "{way}, {optimizes}");
                steps(&mut subject) - before
            };
            // The first of each kind may still compile something.
            for way in 1..=6 {
                taken(301, way);
            }
            let [shallow, deep] = [301, 3_001].map(|last| [1, 2, 3, 4, 5, 6].map(|way| taken(last, way)));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            for (way, (shallow, deep)) in shallow.into_iter().zip(deep).enumerate() {
                assert!(deep <= 11 * shallow, "{way}, {optimizes}: {shallow}, {deep}");
            }
            // 190 more errors taken at the top, at either depth.
            assert_eq!(shallow[5] - shallow[4], deep[5] - deep[4], "{optimizes}");
        }
    }
}

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// An error taken above many stretches costs nothing for those it does not
    /// go through: each of them has a row, made once, however many errors are
    /// taken at the top and with one at every second level, so that twice the
    /// levels make twice the rows; and the next error has the list of frames the
    /// last one read. A collection gives back the rows of a peak and the list.
    // spec: vm.machine.standing-frames
    fn an_error_at_the_top_costs_nothing_for_the_stretches_below(lowering) {
        for optimizes in [false, true] {
            let mut subject = alternating(lowering, optimizes);
            subject.warm("run:", 7, alternated(7, 21));
            let mut made = |last: i64, way: i64| {
                subject.send("last:", last);
                let counted = |subject: &mut Subject| {
                    (subject.interpreter).enter(|mutator| {
                        let read = mutator.heap.read_frames();
                        (read.rows.get(), read.lists.get())
                    })
                };
                let before = counted(&mut subject);
                let ran = subject.send("run:", way);
                assert_eq!(ran.answer, alternated(way, last), "{way}, {optimizes}");
                let after = counted(&mut subject);
                (after.0 - before.0, after.1 - before.1)
            };
            let [shallow, deep] = [1_501, 3_001].map(|last| [5, 6, 7].map(|way| made(last, way)));
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                let counted = format!("{optimizes}: {shallow:?}, {deep:?}");
                assert!(deep[0].0 > 0, "{counted}");
                for (levels, made) in [(1_501, shallow), (3_001, deep)] {
                    let [few, many, each] = made.map(|(rows, _)| rows);
                    assert!(few.max(many) <= levels && each <= 2 * levels, "{counted}");
                    let [few, many, _] = made.map(|(_, lists)| lists);
                    assert!(many <= few + 2, "{counted}");
                }
                assert!(deep[2].1 <= 2 * shallow[2].1 + 2, "{counted}");
            }
            subject.interpreter.collect_now();
            let room = (subject.interpreter).enter(|mutator| mutator.heap.read_frames().room());
            assert!(room.0 <= 256 && room.1 == 0, "{room:?}");
        }
    }
}

/// `run:` goes down `levels` levels, each of them compiled frames below one of
/// `between:`, which has no machine code and takes errors that it resumes: one
/// signalled above a recursion of `depth` frames (`far`), whose handler lies below
/// that, and one of its own, whose handler the level below has: the frames of that
/// one stay read while it stands. The far one is the first (1) or the last (2), or
/// the levels take turns with them (3).
#[cfg(debug_assertions)]
const FAR_AND_NEAR: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | recursion ::= 20. order ::= 1. |
    ) (
      between: left = (
        order = 1 ifTrue: [self far. Exception new signal].
        order = 2 ifTrue: [Exception new signal. self far].
        order = 3 ifTrue: [
          left \\\\ 2 = 0 ifTrue: [self far] ifFalse: [Exception new signal]
        ].
        ^self level: left
      )

      down: left = (
        left = 0 ifTrue: [^self signalled].
        ^(self down: left - 1) + 1
      )

      far = (
        ^[self down: recursion] on: Exception do: [:error | error resume: 0]
      )

      level: left = (
        left = 0 ifTrue: [^0].
        ^([self between: left - 1] on: Exception do: [:error | error resume: 0]) + 1
      )

      signalled = (
        ^Exception new signal
      )

      public takes: way = (
        order:: way.
        ^way
      )

      public reaches: depth = (
        recursion:: depth.
        ^depth
      )

      public run: levels = (
        ^self level: levels
      )
    ) : ()
"};

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// The lists of the frames read have room for no more than a few times those
    /// frames, and for what one list had that was emptied: in whichever order the
    /// walks of a deep stretch and of a shallow one come, at twice the levels and
    /// at twice the recursion. And each frame is copied a few times at most.
    // spec: vm.machine.standing-frames
    fn the_lists_of_read_frames_have_room_for_a_few_times_those(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(FAR_AND_NEAR, lowering, optimizes);
            body(&mut subject, "between:").jit.refuse();
            body(&mut subject, "signalled").jit.refuse();
            for order in [3, 2, 1] {
                subject.warm("takes:", order, order);
                subject.warm("run:", 20, 20);
            }
            for order in [1, 2, 3] {
                subject.send("takes:", order);
                let mut room = |levels: i64, depth: i64| {
                    subject.send("reaches:", depth);
                    subject.interpreter.collect_now();
                    subject.interpreter.enter(|mutator| {
                        mutator.heap.read_frames_mut().followed = Some(FollowedRoom::default());
                    });
                    assert_eq!(subject.send("run:", levels).answer, levels);
                    let followed = (subject.interpreter)
                        .enter(|mutator| mutator.heap.read_frames_mut().followed.take());
                    followed.expect("it is followed")
                };
                let rooms = [(100, 500), (200, 500), (200, 1_000)]
                    .map(|(levels, depth)| room(levels, depth));
                let counted = format!("{order}, {optimizes}: {rooms:?}");
                for room in rooms {
                    assert!(room.beyond <= room.largest, "{counted}");
                    assert!(room.copied <= 5 * room.added, "{counted}");
                }
                if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                    for (room, depth) in rooms.into_iter().zip([500, 500, 1_000]) {
                        // A body may be inlined into itself once.
                        assert!(room.read >= depth / 2, "{counted}");
                        assert!(room.largest <= 4 * (depth + 100), "{counted}");
                    }
                }
            }
        }
    }
}

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// A search past the handlers of one deep stretch goes on from the one it
    /// stands at and reads no frame above that one again, although a collection
    /// between any two has what was read forgotten: the frame has a record,
    /// since the search made an object of it.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.standing-frames
    fn a_search_through_one_stretch_reads_no_frame_above_its_handler_again(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(SEARCHES_AT_THE_TOP, lowering, optimizes);
            subject.warm("past:", 50, 150);
            // Each handler's object fills it.
            subject.interpreter.set_scavenge_threshold(8);
            let mut read = |depth: i64| {
                let before = subject.interpreter.collector_statistics().scavenges;
                let ran = subject.send("past:", depth);
                assert_eq!(ran.answer, depth + 100);
                (
                    ran.after.frames_read - ran.before.frames_read,
                    subject.interpreter.collector_statistics().scavenges - before,
                )
            };
            read(100);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let [(shallow, _), (deep, scavenges)] = [100, 1_000].map(&mut read);
            assert!(scavenges >= 1_000, "{optimizes}: {scavenges} collections");
            assert!(deep <= 11 * shallow, "{optimizes}: {shallow}, {deep}");
        }
    }
}

/// `caller:` holds a `Float` and an object across its call of `callee:`, where
/// the debugger stops at the statement that adds to `reached`.
const STOPPED_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. reached ::= 0. |
    ) (
      callee: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        reached:: reached + last.
        ^last + 1
      )

      caller: value = (
        | raw ::= 0.1. held answer |
        raw:: raw * tiny.
        held:: {value}.
        answer:: self callee: value.
        answer:: answer * 10 + (held at: 1).
        ^(raw * 1.0e120) > 0.09 ifTrue: [answer] ifFalse: [0]
      )

      public run: value = (
        | answer |
        reached:: 0.
        answer:: (self caller: value) + (self caller: value).
        ^answer * 1000 + reached
      )
    ) : ()
"};

/// What the debugger does at one stop.
#[derive(Clone, Copy, Debug)]
pub(super) enum AtStop {
    GoesOn(fn() -> Command),
    /// Evaluates the expression in the frame, goes on to the next.
    Evaluates(usize, &'static str),
    /// Evaluates it there and has the frame return its value.
    Returns(usize, &'static str),
    Sets(usize, &'static str, &'static str),
}

/// `stopped_at` for `STOPPED_ABOVE`: what the debugger heard, what `run:`
/// answered and how many calls entered the interpreter.
fn stopped_above(subject: Subject, script: &[AtStop]) -> (Vec<String>, i64, u64) {
    let (heard, ran) = stopped_at(subject, (STOPPED_ABOVE, "reached:: reached +"), script);
    let called = ran.after.interpreted_calls - ran.before.interpreted_calls;
    (heard, ran.answer, called)
}

/// What the debugger heard while `run:` of the subject ran under `script`,
/// stopped at the statement given of the source given, each stop with the frames'
/// names and places, and how it ran.
pub(super) fn stopped_at(
    mut subject: Subject,
    (source, statement): (&str, &str),
    script: &[AtStop],
) -> (Vec<String>, Ran) {
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
    let (control, events) = subject.interpreter.attach_debugger().into_parts();
    let statement = source.find(statement).expect("it");
    control.send(Command::SetBreakpoints {
        module: ModuleName::named("Subject"),
        breakpoints: vec![LineBreakpoint::at_offset(
            u32::try_from(statement).expect("a small source"),
        )],
    });
    let script = script.to_vec();
    let agent = std::thread::spawn(move || {
        let mut script = script.into_iter();
        let mut heard = Vec::new();
        let mut returns = None;
        while let Some(event) = events.next_event(PATIENCE) {
            match event {
                Event::Stopped { reason, .. } => {
                    heard.push(format!("{reason:?}"));
                    control.send(Command::WHOLE_STACK);
                    continue;
                }
                Event::StackTrace { frames, .. } => heard.extend(
                    (frames.iter())
                        .map(|frame| format!("{} {}", frame.name, frame.program_counter)),
                ),
                Event::Evaluated(Evaluation::Value(value)) => {
                    heard.push(value.label);
                    if let Some(frame) = returns.take() {
                        let value = Some(value.id);
                        control.send(Command::ForceReturn { frame, value });
                        continue;
                    }
                }
                Event::VariableSet(variable) => heard.push(variable.name),
                Event::Refused { command, reason } => heard.push(format!("{command}: {reason}")),
                _ => continue,
            }
            let evaluate = |frame, expression: &str| Command::Evaluate {
                frame,
                expression: expression.to_owned(),
                checked: false,
            };
            control.send(match script.next() {
                None => Command::Continue,
                Some(AtStop::GoesOn(command)) => command(),
                Some(AtStop::Evaluates(frame, expression)) => evaluate(frame, expression),
                Some(AtStop::Returns(frame, expression)) => {
                    returns = Some(frame);
                    evaluate(frame, expression)
                }
                Some(AtStop::Sets(frame, name, expression)) => Command::SetVariable {
                    frame,
                    name: name.to_owned(),
                    expression: expression.to_owned(),
                },
            });
        }
        heard
    });
    let ran = subject.send("run:", 5);
    subject
        .interpreter
        .enter(|mutator| assert!(super::held::holds_nothing(mutator)));
    // Which ends the events.
    drop(subject);
    (agent.join().expect("the agent ends"), ran)
}

crate::for_each_lowering! {
    /// A debugger that stops above a caller that stands does and shows what it
    /// does above an interpreted one: it goes on, steps over and out, evaluates
    /// in the caller, sets its variables, and restarts either frame or has it
    /// return.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.observers-after-exit
    fn a_debugger_stops_above_a_standing_caller(lowering) {
        use AtStop::{Evaluates, GoesOn, Returns, Sets};
        let step_out = || Command::StepOut;
        let step_over = || Command::StepOver;
        let scripts: [&[AtStop]; 10] = [
            &[],
            &[GoesOn(step_out)],
            &[GoesOn(step_out), GoesOn(step_over), GoesOn(step_over), GoesOn(step_over)],
            &[GoesOn(step_over), GoesOn(step_over), GoesOn(step_over), GoesOn(step_over)],
            &[Evaluates(1, "(held at: 1) + value"), Evaluates(0, "self caller: 3")],
            &[Returns(0, "42")],
            &[Returns(1, "43")],
            &[Sets(1, "held", "{7}"), Sets(0, "value", "9")],
            &[GoesOn(|| Command::RestartFrame { frame: 0 })],
            &[GoesOn(|| Command::RestartFrame { frame: 1 })],
        ];
        for optimizes in [false, true] {
            for script in scripts {
                let mut interpreted = Subject::new(STOPPED_ABOVE, lowering, false);
                interpreted.interpreter.set_jit_enabled(false);
                let expected = stopped_above(interpreted, script);
                assert!(expected.0.len() > 6, "{script:?}: {expected:?}");
                let mut subject = Subject::new(STOPPED_ABOVE, lowering, optimizes);
                body(&mut subject, "callee:").jit.refuse();
                subject.warm("run:", 5, 130_010);
                let heard = stopped_above(subject, script);
                assert_eq!(heard.0, expected.0, "{script:?}, {optimizes}");
                assert_eq!(heard.1, expected.1, "{script:?}, {optimizes}");
                if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                    assert!(heard.2 > 0, "{script:?}, {optimizes}: {heard:?}");
                }
            }
        }
    }
}

/// `find:` returns out of a block two calls above it, which machine code cuts;
/// the debugger stops before `run:` sends it.
const RETURNS_FROM_A_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | reached ::= 0. |
    ) (
      each: action to: last = (
        action value: last.
        ^last < 1 ifTrue: [0] ifFalse: [self each: action to: last - 1]
      )

      find: value = (
        self each: [:each | each = 2 ifTrue: [^each * value]] to: 6.
        ^0
      )

      finds: value = (
        | first |
        first:: self find: value.
        ^(self find: value) max: first
      )

      public run: value = (
        | found |
        reached:: reached + 1.
        found:: self finds: value.
        reached:: reached + found.
        ^found + 1
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// Machine code leaves a return out of a block to the unwinder while a step
    /// is in progress or an expression is evaluated, which each hear of every
    /// frame popped, and cuts it itself while the program only goes on.
    // spec: vm.machine.cut-pops-as-returns-pop
    fn no_return_is_cut_while_a_debugger_follows_the_frames(lowering) {
        use AtStop::{Evaluates, GoesOn};
        let scripts: [(&[AtStop], bool); 3] = [
            (&[], true),
            (&[GoesOn(|| Command::StepOver), GoesOn(|| Command::StepOver)], false),
            (
                &[Evaluates(0, "self finds: 3"), GoesOn(|| Command::StepOver), GoesOn(|| Command::StepOver)],
                false,
            ),
        ];
        let stops_at = (RETURNS_FROM_A_BLOCK, "reached:: reached + 1");
        for optimizes in [false, true] {
            for (script, cuts) in scripts {
                let mut interpreted = Subject::new(RETURNS_FROM_A_BLOCK, lowering, false);
                interpreted.interpreter.set_jit_enabled(false);
                let (expected, answered) = stopped_at(interpreted, stops_at, script);
                assert_eq!(answered.answer, 11, "{script:?}");
                let mut subject = Subject::new(RETURNS_FROM_A_BLOCK, lowering, optimizes);
                subject.warm("run:", 5, 11);
                let (heard, ran) = stopped_at(subject, stops_at, script);
                assert_eq!(heard, expected, "{script:?}, {optimizes}");
                assert_eq!(ran.answer, 11, "{script:?}, {optimizes}");
                // Optimized code inlines the block, whose return is then a jump.
                if !a_stress_mode_is_on() && lowering == Lowering::Optimized && !optimizes {
                    let cut = ran.after.cuts - ran.before.cuts;
                    assert_eq!(cut > 0, cuts, "{script:?}, {optimizes}: {cut}");
                }
            }
        }
    }
}

/// `calls:` runs `loops:`, which loops for longer than the interpreter goes on
/// without having it compiled, as often as its argument says.
const COMPILED_MEANWHILE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. |
    ) (
      loops: value = (
        | index ::= 0. sum ::= 0. |
        [index < 100] whileTrue: [
          sum:: sum + ((value max: 1) max: (value max: 2)) - ((value max: 1) max: (value max: 2)).
          sum:: sum + ((value max: 1) max: (value max: 2)) - ((value max: 1) max: (value max: 2)).
          sum:: sum + ((value max: 1) max: (value max: 2)) - ((value max: 1) max: (value max: 2)).
          sum:: sum + 1.
          index:: index + 1.
        ].
        ^sum
      )

      public calls: count = (
        | index ::= 0. sum ::= 0. raw ::= 0.1. |
        raw:: raw * tiny.
        [index < count] whileTrue: [
          sum:: sum + (self loops: index).
          index:: index + 1.
        ].
        ^(raw * 1.0e120) > 0.09 ifTrue: [sum] ifFalse: [0]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A callee called without machine code gets some while it runs, at its
    /// loop's head, or by the call after: its caller goes on in its own code
    /// at the return, and enters the callee's from then on, no cell naming the
    /// way into the interpreter any more.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.cells-follow-entries
    fn a_caller_goes_on_in_its_code_after_its_callee_was_compiled(lowering) {
        for (optimizes, never_ran) in [(false, true), (false, false), (true, false)] {
            let mut subject = Subject::new(COMPILED_MEANWHILE, lowering, optimizes);
            subject.warm("calls:", if never_ran { 0 } else { 3 }, if never_ran { 0 } else { 300 });
            subject.interpreter.set_stress(StressMode::CompileEarly, false);
            subject.interpreter.set_jit_revival_entries(1);
            let callee = body(&mut subject, "loops:");
            if !never_ran && callee.jit.is_compiled() {
                subject.interpreter.enter(|mutator| crate::jit::abandon(mutator, &callee));
            }
            assert!(!callee.jit.is_compiled());
            let ran = subject.send("calls:", 50);
            assert_eq!(ran.answer, 5_000, "{never_ran}, {optimizes}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(callee.jit.is_compiled(), "{never_ran}, {optimizes}");
            let (before, after) = (ran.before, ran.after);
            let called = after.interpreted_calls - before.interpreted_calls;
            assert!((1..=2).contains(&called), "{never_ran}, {optimizes}: {called}");
            // The callee's own, which asks for its optimized code.
            let asked = after.budget_exits - before.budget_exits;
            assert_eq!(after.exits - before.exits, asked, "{never_ran}, {optimizes}: {after:?}");
            assert!(after.returns_into_standing - before.returns_into_standing >= called);
            // The calls after it was compiled go through the cell.
            let missed = after.miss_leaf_calls - before.miss_leaf_calls;
            assert!(missed <= 6, "{never_ran}, {optimizes}: {missed} calls missed");
            subject.interpreter.verify_cells().expect("the cells");
        }
    }
}
