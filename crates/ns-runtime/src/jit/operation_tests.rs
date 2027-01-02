//! Calls of the VM mirror's rows from machine code
//! (`docs/design/execution.md`, "A row called with the frames standing").

use indoc::indoc;

use super::interpreted_call_tests::{AtStop, body, stopped_at};
use super::operations::{COUNTS, Counts};
use super::optimizing::plan::INLINES_THE_HANDLER_SEARCH;
use super::standing_tests::{Ran, Subject, a_stress_mode_is_on};
use super::unattended::attach_unattended;
use crate::debugger::Command;
use crate::interpreter::child_running;
use crate::{Lowering, StressMode};

/// `shows:`, a loop whose send's callee is a method that only makes a mirror
/// send machine code leaves for.
const LEAVING: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | transcript = platform transcript. |
    ) (
      public shows: count = (
        | index ::= 0. |
        [index < count] whileTrue: [
          transcript show: ''.
          index:: index + 1.
        ].
        ^index
      )
    ) : ()
"};

/// `compares:`, a loop that has the kernel compare two values by mirror sends
/// of its own, since a slot of theirs defines its `=` itself: `Value>>=` only
/// makes a mirror send, whose row declines, for which machine code is left, and
/// those the method makes once it runs are leaves.
const COMPARING: &str = indoc! {"
    class Subject usingPlatform: platform = Value () (
      class Own = Value () (
        public = other = (
          ^true
        )

        public hash = (
          ^1
        )
      )

      class Held own: value = Value (
        | public own = value. |
      ) ()

      public compares: count = (
        | index ::= 0. equal ::= 0. left right |
        left:: Held own: Own new.
        right:: Held own: Own new.
        [index < count] whileTrue: [
          left = right ifTrue: [equal:: equal + 1].
          index:: index + 1.
        ].
        ^equal
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A call of a builtin operation counts against no exit budget, where
    /// machine code leaves for it -- for a row that declined, whose method the
    /// interpreter then runs -- as where the operation is called: the caller
    /// keeps its code however often it makes it.
    fn a_call_of_a_builtin_operation_is_charged_to_no_caller(lowering) {
        let calls = i64::from(crate::jit::EXIT_BUDGET) + 10;
        for (program, selector, leaves) in
            [(LEAVING, "shows:", false), (COMPARING, "compares:", true)]
        {
            let mut subject = Subject::new(program, lowering, false);
            // Under it no exit counts.
            (subject.interpreter).set_stress(StressMode::CompileEarly, false);
            subject.send(selector, 2);
            let ran = subject.send(selector, calls);
            assert_eq!(ran.answer, calls);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let exits = ran.after.exits - ran.before.exits;
            let expected = if leaves { calls.unsigned_abs() } else { 0 };
            assert_eq!(exits, expected, "{selector}");
            assert!(!body(&mut subject, selector).jit.is_abandoned());
            assert_eq!(ran.after.abandoned_bodies, 0, "{selector}");
        }
    }
}

/// Each row that answers a value and reads no activation, sent to the mirror:
/// `reads:` asks each about a subject it has an answer for and then about 3,
/// for which most decline, `raises:` has the two that raise do so, and
/// `tells:` has futures made and the clock read. What they answer is made a
/// number of names, sizes and Booleans, never of an identity.
const PLAIN: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        private Array = vmMirror objectClass: {1} ifFail: [nil].
        private String = vmMirror objectClass: 'text' ifFail: [nil].
        private Symbol = vmMirror objectClass: #text ifFail: [nil].
        private Error = platform kernel Error.
        private Future = platform kernel Future.
        private pair = Pair first: 3 second: 4.
      |
    ) (
      class Pair first: one second: other = Object new (
        |
          public first = one.
          public second = other.
          lazy third = 5.
        |
      ) (
        protected class Inner = () ()

        public sum = (
          ^first + second
        )

        private difference = (
          ^first - second
        )
      ) : (
        public unit = (
          ^self first: 1 second: 1
        )
      )

      add: answer to: sum = (
        ^(sum * 31 + (told: answer)) \\\\ 1000003
      )

      told: answer = (
        | sum ::= 1. class |
        answer isNil ifTrue: [^2].
        class:: vmMirror objectClass: answer ifFail: [nil].
        class == Array ifTrue: [
          answer do: [:each | sum:: add: each to: sum].
          ^sum
        ].
        class == String ifTrue: [^answer hash \\\\ 1000003].
        class == Symbol ifTrue: [^answer hash \\\\ 1000003].
        answer == true ifTrue: [^3].
        answer == false ifTrue: [^4].
        answer == 3 ifTrue: [^5].
        answer == 4 ifTrue: [^6].
        answer == 5 ifTrue: [^7].
        ^told: (vmMirror reflectionMixinName: answer ifFail: [#other])
      )

      instance: subject = (
        | sum ::= 7. |
        sum:: add: (vmMirror valueSlotCount: subject asking: #hash of: self ifFail: [#none]) to: sum.
        sum:: add: (vmMirror value: subject slotAt: 2 asking: #= of: self ifFail: [#none]) to: sum.
        sum:: add: (vmMirror valueHashUnfolds: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionSlotNamesOf: subject ifFail: [#none]) to: sum.
        ^add: (vmMirror reflectionSlotOf: subject named: #second ifFail: [#none]) to: sum
      )

      ofClass: subject = (
        | sum ::= 7. |
        sum:: add: (vmMirror reflectionMixinOf: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionIsMetaclass: subject ifFail: [#none]) to: sum.
        ^add: (vmMirror reflectionEnclosingObjectOf: subject ifFail: [#none]) to: sum
      )

      mixin: subject = (
        | sum ::= 7. |
        sum:: add: (vmMirror reflectionMixinName: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinIsMeta: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinEnclosing: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinInstanceSide: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinClassSide: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinSlots: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinMethods: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinNested: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinAccess: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixin: subject methodSource: #sum ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionMixinSource: subject ifFail: [#none]) to: sum.
        ^add: (vmMirror reflectionMixinIsShipped: subject ifFail: [#none]) to: sum
      )

      named: subject = (
        | sum ::= 7. |
        sum:: add: (vmMirror reflectionSymbolText: subject ifFail: [#none]) to: sum.
        sum:: add: (vmMirror reflectionObject: subject identicalTo: #Pair ifFail: [#none]) to: sum.
        sum:: add: (vmMirror moduleInstanceNamed: subject ifFail: [#none]) isNil to: sum.
        ^add: (vmMirror recordShippedModule: subject ifFail: [#none]) to: sum
      )

      public reads: count = (
        | sum declared |
        count timesRepeat: [
          declared:: vmMirror reflectionMixinOf: Pair ifFail: [nil].
          sum:: (instance: pair) + (instance: 3) + (ofClass: Pair) + (ofClass: 3).
          sum:: sum + (mixin: declared) + (mixin: 3) + (named: #Kernel) + (named: 3)
        ].
        ^sum
      )

      raising: index = (
        ^vmMirror value: pair slotAt: index asking: #hash of: self ifFail: [0]
      )

      public raises: count = (
        | sum ::= 0. |
        count timesRepeat: [
          sum:: sum + ([raising: 9] on: Error do: [:each | each return: each messageText size])
        ].
        ^sum
      )

      public tells: count = (
        | sum ::= 0. before after |
        count timesRepeat: [
          before:: vmMirror clockMonotonicNanoseconds: self ifFail: [nil].
          sum:: sum + (Future computing: [1]).
          after:: vmMirror clockMonotonicNanoseconds: self ifFail: [nil].
          before <= after ifTrue: [sum:: sum + 1]
        ].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A row that answers a value and reads no activation is a leaf's call: it
    /// answers machine code what it answers the interpreter, where it has a
    /// value, where it declines and where it raises, and no caller leaves its
    /// code for one but where it raises.
    // spec: vm.machine.leaf-contract
    // spec: vm.dispatch.declining-leaf-changes-nothing
    fn a_row_that_reads_no_activation_answers_machine_code_alike(lowering) {
        // With the exits each may make: a signal's own ways out, and a sum's
        // that sees a future through.
        let asked = [("reads:", 2, 0), ("raises:", 3, 12), ("tells:", 3, 3)];
        let expected = asked.map(|(selector, count, most)| {
            let mut subject = Subject::on_the_mirror(PLAIN, lowering, false);
            subject.interpreter.set_jit_enabled(false);
            (selector, count, most, subject.send(selector, count).answer)
        });
        let modes = [
            None,
            Some(StressMode::MoveObjects),
            Some(StressMode::CollectHeap),
            Some(StressMode::CollectNursery),
            Some(StressMode::SuspendFrames),
            Some(StressMode::CompactCode),
            Some(StressMode::ForceDeopts),
        ];
        for (mode, optimizes) in modes
            .into_iter()
            .flat_map(|mode| [(mode, false), (mode, true)])
        {
            for (selector, count, most, answer) in &expected {
                // Each of its own: once a program has made a future, a decline
                // is the interpreter's, which sees through one.
                let mut subject = Subject::on_the_mirror(PLAIN, lowering, optimizes);
                subject.warm(selector, *count, *answer);
                if let Some(mode) = mode {
                    subject.interpreter.set_stress(mode, true);
                }
                let ran = subject.send(selector, *count);
                assert_eq!(ran.answer, *answer, "{selector} {mode:?} {optimizes}");
                if mode.is_some() || a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let exits = ran.after.exits - ran.before.exits;
                assert!(exits <= *most, "{selector} {optimizes}: {exits} exits");
            }
        }
    }
}

/// Each row that reads frames, sent to the mirror as the kernel sends it, from
/// `depth` calls deep: `names:` walks the senders out and answers a number made
/// of their names, `declines:` has each row asked about what is no activation,
/// about one that is over and about one that runs no `on:do:`, `handles:` goes
/// through what a signal does to an `on:do:` that runs, and `ends:` has no
/// activation, one that is over and one that runs return a value. `own` is more
/// than a send to the mirror, or it would be that row and have no activation.
const ROWS: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        Exception = platform kernel Exception.
        Error = platform kernel Error.
        kept ::= nil.
      |
    ) (
      own = (
        | mine |
        mine:: vmMirror currentActivation: self ifFail: [nil].
        ^mine
      )

      number: name into: sum = (
        ^(name isNil ifTrue: [sum * 31 + 5] ifFalse: [sum * 31 + name hash]) \\\\ 1000003
      )

      named: start = (
        | walked sum ::= 7. |
        walked:: start.
        [walked isNil] whileFalse: [
          sum:: number: (vmMirror activationMethodName: walked ifFail: ['declined']) into: sum.
          walked:: vmMirror activationSender: walked ifFail: [nil].
        ].
        ^sum
      )

      up: depth = (
        depth = 0 ifTrue: [^named: (vmMirror currentActivation: self ifFail: [nil])].
        ^(up: depth - 1) + 1
      )

      public names: depth = (
        ^up: depth
      )

      asked: subject = (
        | sum ::= 0. |
        (vmMirror activationSender: subject ifFail: [#none]) = #none ifTrue: [sum:: sum + 1].
        (vmMirror activationMethodName: subject ifFail: [#none]) = #none ifTrue: [sum:: sum + 2].
        (vmMirror activationNextHandler: subject ifFail: [#none]) = #none ifTrue: [sum:: sum + 4].
        (vmMirror activationHandlerClass: subject ifFail: [#none]) = #none ifTrue: [sum:: sum + 8].
        (vmMirror activation: subject handlerActive: true ifFail: [#none]) = #none ifTrue: [sum:: sum + 16].
        (vmMirror exceptionCaught: self at: subject ifFail: [#none]) = #none ifTrue: [sum:: sum + 32].
        ^sum
      )

      public declines: depth = (
        kept:: own.
        ^((asked: 3) * 64 + (asked: kept)) * 64 + (asked: (vmMirror currentActivation: self ifFail: [nil]))
      )

      inside: depth = (
        | handler inner sum ::= 0. |
        depth = 0 ifFalse: [^inside: depth - 1].
        handler:: vmMirror activationNextHandler: (vmMirror currentActivation: self ifFail: [nil]) ifFail: [nil].
        (vmMirror activationHandlerClass: handler ifFail: [nil]) == Exception ifTrue: [sum:: 1].
        (vmMirror activation: handler handlerActive: false ifFail: [nil]) == handler ifTrue: [sum:: sum + 2].
        inner:: vmMirror activationNextHandler: (vmMirror currentActivation: self ifFail: [nil]) ifFail: [nil].
        (inner == handler) ifFalse: [sum:: sum + 4].
        vmMirror activation: handler handlerActive: true ifFail: [nil].
        inner:: vmMirror activationNextHandler: (vmMirror currentActivation: self ifFail: [nil]) ifFail: [nil].
        (inner == handler) ifTrue: [sum:: sum + 8].
        ^sum + ((vmMirror exceptionCaught: self at: handler ifFail: [nil]) cull: 16)
      )

      public handles: depth = (
        ^([inside: depth] on: Exception do: [:value | value + 32]) + 64
      )

      answers: value to: target = (
        vmMirror activation: target returnValue: value ifFail: [^value + 1].
        ^0
      )

      below: depth from: target = (
        depth = 0 ifTrue: [^answers: 500 to: target].
        ^(below: depth - 1 from: target) + 1
      )

      answered: depth = (
        ^(below: depth from: (vmMirror currentActivation: self ifFail: [nil])) + 1
      )

      public ends: depth = (
        | sum |
        kept:: own.
        sum:: answers: 20 to: 3.
        sum:: sum + ([answers: 1 to: kept] on: Error do: [:each | each return: 100]).
        ^sum + (answered: depth)
      )
    ) : ()
"};

/// What each method of `ROWS` answers, interpreted.
fn rows_interpreted(lowering: Lowering) -> Vec<(&'static str, i64, i64)> {
    let mut subject = Subject::on_the_mirror(ROWS, lowering, false);
    subject.interpreter.set_jit_enabled(false);
    [
        ("names:", 0),
        ("names:", 9),
        ("declines:", 0),
        ("handles:", 0),
        ("handles:", 7),
        ("ends:", 0),
        ("ends:", 7),
    ]
    .map(|(selector, depth)| (selector, depth, subject.send(selector, depth).answer))
    .to_vec()
}

fn called(ran: &Ran) -> u64 {
    ran.after.operations_called - ran.before.operations_called
}

crate::for_each_lowering! {
    /// A row that reads frames answers its caller in machine code what it
    /// answers the interpreter, where it has a value and where it declines,
    /// whether the caller runs baseline code, a twin or optimized code, and
    /// whether its scope is the frame's own or one that was inlined; and under
    /// each mode that moves, frees or leaves what it runs on.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaf-contract
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn a_row_that_reads_frames_answers_machine_code_alike(lowering) {
        let expected = rows_interpreted(lowering);
        let declined = (63 * 64 + 56) * 64 + 56;
        assert_eq!(expected[2].2, declined, "each declines but for what answers nil");
        assert_eq!(expected[3].2, 1 + 2 + 4 + 8 + 48 + 64);
        assert_eq!(expected[5..].iter().map(|ends| ends.2).collect::<Vec<_>>(), [621, 621]);
        let modes = [
            None,
            Some(StressMode::MoveObjects),
            Some(StressMode::CollectHeap),
            Some(StressMode::CollectNursery),
            Some(StressMode::SuspendFrames),
            Some(StressMode::CompactCode),
            Some(StressMode::ForceDeopts),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
        ];
        for (mode, optimizes, inlines) in modes
            .into_iter()
            .flat_map(|mode| [(mode, false, false), (mode, true, false), (mode, true, true)])
        {
            INLINES_THE_HANDLER_SEARCH.set(inlines);
            let mut subject = Subject::on_the_mirror(ROWS, lowering, optimizes);
            // Only a copy compiled under it counts down to its forced exit.
            let compiled_under = mode == Some(StressMode::ForceDeopts);
            if compiled_under {
                subject.interpreter.set_stress(StressMode::ForceDeopts, true);
            }
            for (selector, depth, answer) in &expected {
                subject.warm(selector, *depth, *answer);
            }
            if let Some(mode) = mode.filter(|_| !compiled_under) {
                subject.interpreter.set_stress(mode, true);
            }
            let mut rows = 0;
            COUNTS.take();
            // Some act at one point of many.
            for _ in 0..if mode.is_some() { 20 } else { 3 } {
                for (selector, depth, answer) in &expected {
                    let ran = subject.send(selector, *depth);
                    assert_eq!(
                        ran.answer, *answer,
                        "{selector} {depth} {mode:?} {optimizes} {inlines}"
                    );
                    rows += called(&ran);
                }
            }
            INLINES_THE_HANDLER_SEARCH.set(false);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            match mode {
                None => assert!(rows >= 3 * 50, "{optimizes} {inlines}: {rows}"),
                Some(StressMode::SuspendFrames) => {}
                Some(mode) => {
                    assert!(rows > 0, "{mode:?} {optimizes} {inlines}");
                    let acted = subject.interpreter.stress_count(mode);
                    assert!(acted > 0 || !optimizes, "{mode:?} {inlines}");
                    let counts = COUNTS.take();
                    let beside_rows = match mode {
                        StressMode::InterpretCallees => counts.kept,
                        // In code compiled under it.
                        StressMode::ForceDeopts => counts.from_optimized.min(counts.forced_exits),
                        _ => continue,
                    };
                    assert!(beside_rows > 0 || !optimizes, "{mode:?} {inlines} {counts:?}");
                }
            }
        }
    }
}

/// `near:` and `far:` signal `count` times and return from the handler, above
/// it and 200 calls deep; `resumes:` resumes into the code below.
const SIGNALS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | Exception = platform kernel Exception. |
    ) (
      deep: depth = (
        depth = 0 ifTrue: [^Exception new signal].
        ^(deep: depth - 1) + 1
      )

      public near: count = (
        | sum ::= 0. |
        count timesRepeat: [sum:: sum + ([Exception new signal. 0] on: Exception do: [:each | each return: 1])].
        ^sum
      )

      public far: count = (
        | sum ::= 0. |
        count timesRepeat: [sum:: sum + ([deep: 200] on: Exception do: [:each | each return: 1])].
        ^sum
      )

      guarded = (
        ^[(Exception new signal) + 1] on: Exception do: [:each | each resume: 1]
      )

      public resumes: count = (
        | sum ::= 0. |
        count timesRepeat: [sum:: sum + guarded].
        ^sum
      )
    ) : ()
"};

/// `wrongs:` has a block run with a list of two arguments, which takes one, and
/// answers how many of its sends raised.
const WRONG_LIST: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Error = platform kernel Error.
        block = [:each | each].
      |
    ) (
      wrong: number = (
        ^block valueWithArguments: {number. number}
      )

      public wrongs: count = (
        | raised ::= 0. |
        1 to: count do: [:index |
          [wrong: index] on: Error do: [:error |
            raised:: raised + 1.
            error return: nil
          ]
        ].
        ^raised
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A list of a wrong length is an argument of `valueWithArguments:`, which is
    /// left to the interpreter to raise: no caller is charged for it, where one is
    /// for a `value` of a wrong count, which the push of its block refuses and not
    /// the operation
    /// (`a_call_of_a_block_with_a_wrong_count_counts_against_its_caller`).
    fn a_block_run_with_a_wrong_list_is_charged_to_no_caller(lowering) {
        let calls = i64::from(crate::jit::EXIT_BUDGET) + 10;
        let mut subject = Subject::new(WRONG_LIST, lowering, false);
        // Under it no exit counts.
        (subject.interpreter).set_stress(StressMode::CompileEarly, false);
        subject.send("wrongs:", 2);
        let ran = subject.send("wrongs:", calls);
        assert_eq!(ran.answer, calls);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let exits = ran.after.exits - ran.before.exits;
        assert!(exits > u64::from(crate::jit::EXIT_BUDGET), "{exits} exits");
        assert!(!body(&mut subject, "wrong:").jit.is_abandoned());
    }
}

crate::for_each_lowering! {
    /// The search for an exception's handler runs in machine code from the
    /// signal to the handler: none of its rows leaves it, and no body of it is
    /// given up, however many signals there are.
    // spec: vm.machine.standing-frames
    fn a_search_for_a_handler_stays_in_machine_code(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(SIGNALS, lowering, optimizes);
            for (selector, each) in [("near:", 1), ("far:", 1), ("resumes:", 2)] {
                subject.warm(selector, 3, 3 * each);
                let ran = subject.send(selector, 400);
                assert_eq!(ran.answer, 400 * each, "{selector} {optimizes}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let rows = called(&ran);
                assert!(rows >= 400 * 6, "{selector} {optimizes}: {rows} rows");
                // The way out of the handler, and what it takes off.
                let exits = ran.after.exits - ran.before.exits;
                assert!(exits <= 400 * 3, "{selector} {optimizes}: {exits} exits");
                assert_eq!(ran.after.abandoned_bodies, 0, "{selector} {optimizes}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// A frame that the interpreter called, which a row called above it gave an
    /// object, leaves its code when its callee returns to it and hands the
    /// value on as the callee's.
    // spec: vm.machine.leaving-frames
    fn a_handlers_frame_the_interpreter_called_returns(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::on_the_mirror(ROWS, lowering, optimizes);
            body(&mut subject, "handles:").jit.refuse();
            subject.warm("handles:", 2, 127);
            let left = subject.interpreter.jit_statistics().exits_at_a_return;
            assert_eq!(subject.send("handles:", 2).answer, 127, "{optimizes}");
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                let now = subject.interpreter.jit_statistics().exits_at_a_return;
                assert_eq!(now - left, 1, "{optimizes}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// With a debugger attached the catch of an exception is the interpreter's
    /// to report, whose next safepoint stops, and every other row is called all
    /// the same.
    // spec: vm.dispatch.exception-reports-change-nothing
    fn the_report_of_a_catch_leaves_for_a_debugger(lowering) {
        let mut subject = Subject::new(SIGNALS, lowering, false);
        subject.warm("near:", 3, 3);
        let each = |subject: &mut Subject| {
            let ran = subject.send("near:", 100);
            assert_eq!(ran.answer, 100);
            called(&ran)
        };
        let alone = each(&mut subject);
        let _debugger = attach_unattended(&mut subject.interpreter);
        each(&mut subject);
        let attached = each(&mut subject);
        if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
            assert_eq!(alone - attached, 100, "{alone}, {attached}");
        }
    }
}

/// `passes:` signals once below as many `on:do:` as it says, each `lies:` calls
/// from the next, none of which handles it but the outermost.
const NESTED: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Exception = platform kernel Exception.
        Error = platform kernel Error.
      |
    ) (
      through: count = (
        count = 0 ifTrue: [^Exception new signal].
        ^[(through: count - 1) + 1] on: Error do: [:each | 0]
      )

      public passes: count = (
        ^[through: count] on: Exception do: [:each | each return: count]
      )
    ) : ()
"};

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// A search that passes twice as many handlers, each a few calls from the
    /// next, takes about twice the steps down the stack: a row finds the
    /// activation it goes on from by its record, whatever stands above it.
    // spec: vm.machine.standing-frames
    fn a_search_past_handlers_takes_steps_in_proportion(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(NESTED, lowering, optimizes);
            subject.warm("passes:", 3, 3);
            let mut taken = |count: i64| {
                let steps = |subject: &mut Subject| {
                    (subject.interpreter).enter(|mutator| mutator.jit.stood_in.steps.get())
                };
                subject.send("passes:", count);
                let before = steps(&mut subject);
                let ran = subject.send("passes:", count);
                assert_eq!(ran.answer, count);
                (steps(&mut subject) - before, called(&ran))
            };
            let (few, many) = (taken(100), taken(200));
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                assert!(few.0 > 0 && few.1 > 100, "{optimizes}: {few:?}");
                assert!(10 * many.0 <= 22 * few.0, "{optimizes}: {few:?}, {many:?}");
            }
        }
    }
}

#[cfg(debug_assertions)]
crate::for_each_lowering! {
    /// The second of the two searches of a signal goes over no frame again that
    /// the first passed.
    // spec: vm.machine.standing-frames
    fn a_signal_passes_each_frame_once(lowering) {
        let mut subject = Subject::new(SIGNALS, lowering, false);
        subject.warm("far:", 3, 3);
        let steps = |subject: &mut Subject| {
            (subject.interpreter).enter(|mutator| mutator.jit.stood_in.steps.get())
        };
        let before = steps(&mut subject);
        assert_eq!(subject.send("far:", 100).answer, 100);
        let taken = steps(&mut subject) - before;
        if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
            // 200 frames and a few, and those again that the return takes off.
            assert!((200 * 100..2 * 250 * 100).contains(&taken), "{taken} steps");
        }
    }
}

/// What a handler does with an exception signalled `depth` calls below it, each
/// call in an `ensure:` or an `ifCurtailed:` of its own where `guards:` says
/// so, and with one signalled while another is handled.
const OUTCOMES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Exception = platform kernel Exception.
        Error = platform kernel Error.
        left ::= 0.
        tries ::= 0.
        kept ::= nil.
      |
    ) (
      down: depth = (
        depth = 0 ifTrue: [^(Exception new signal) + 1].
        ^(down: depth - 1) + 1
      )

      guarded: depth = (
        depth = 0 ifTrue: [^(Exception new signal) + 1].
        depth \\\\ 2 = 0 ifTrue: [^[(guarded: depth - 1) + 1] ensure: [left:: left + 1]].
        ^[(guarded: depth - 1) + 1] ifCurtailed: [left:: left + 100]
      )

      public returns: depth = (
        ^([down: depth] on: Exception do: [:each | each return: 7]) + 1000
      )

      public falls: depth = (
        ^([down: depth] on: Exception do: [:each | 9]) + 1000
      )

      public resumes: depth = (
        ^([down: depth] on: Exception do: [:each | each resume: 20]) + 1000
      )

      public leaves: depth = (
        [down: depth] on: Exception do: [:each | ^depth + 5].
        ^0
      )

      public retries: depth = (
        tries:: 0.
        ^[
          tries:: tries + 1.
          tries < 4 ifTrue: [down: depth] ifFalse: [tries]
        ] on: Exception do: [:each | each retry]
      )

      public guards: depth = (
        | value |
        left:: 0.
        value:: [guarded: depth] on: Exception do: [:each | each return: 3].
        ^left * 1000 + value
      )

      public passes: depth = (
        ^[
          [down: depth] on: Exception do: [:inner | inner pass. 0]
        ] on: Exception do: [:outermost | outermost return: 11]
      )

      public nests: depth = (
        ^[
          [down: depth] on: Exception do: [:each | (Error new signal) + 1]
        ] on: Error do: [:each | each return: 40]
      )

      public late: depth = (
        [down: depth] on: Exception do: [:each | kept:: each. each return: 1].
        ^[kept return: 5. 0] on: Error do: [:each | each return: 77]
      )
    ) : ()
"};

const SELECTORS: [&str; 9] = [
    "returns:", "falls:", "resumes:", "leaves:", "retries:", "guards:", "passes:", "nests:",
    "late:",
];

crate::for_each_lowering! {
    /// An unwind a row asks for that machine code calls goes on from the frames
    /// as they stand: each that it passes runs its blocks and is popped once,
    /// and the program goes on where the interpreter's would, under each mode
    /// that moves, frees or leaves what it runs on, with a debugger attached
    /// too.
    // spec: runtime.unwind
    // spec: semantics.exception.handler
    // spec: vm.machine.standing-frames
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn an_unwind_of_a_row_goes_on_from_the_frames_that_stand(lowering) {
        let cases = || {
            let each = |selector: &'static &'static str| [0, 1, 6].map(|depth| (*selector, depth));
            SELECTORS.iter().flat_map(each)
        };
        let mut interpreted = Subject::new(OUTCOMES, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected: Vec<i64> = cases()
            .map(|(selector, depth)| interpreted.send(selector, depth).answer)
            .collect();
        assert_eq!(expected[..3], [1007, 1007, 1007]);
        assert_eq!(expected[6..9], [1021, 1022, 1027]);
        let modes = [
            None,
            Some(StressMode::MoveObjects),
            Some(StressMode::CollectHeap),
            Some(StressMode::CollectNursery),
            Some(StressMode::SuspendFrames),
            Some(StressMode::CompactCode),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
        ];
        for (mode, optimizes, attached) in modes
            .into_iter()
            .flat_map(|mode| [(mode, false, false), (mode, true, false), (mode, true, true)])
        {
            let mut subject = Subject::new(OUTCOMES, lowering, optimizes);
            for ((selector, depth), answer) in cases().zip(&expected) {
                subject.warm(selector, depth, *answer);
            }
            let _debugger = attached.then(|| attach_unattended(&mut subject.interpreter));
            if let Some(mode) = mode {
                subject.interpreter.set_stress(mode, true);
            }
            let mut unwound = 0;
            COUNTS.take();
            for _ in 0..4 {
                for ((selector, depth), answer) in cases().zip(&expected) {
                    let ran = subject.send(selector, depth);
                    assert_eq!(
                        ran.answer, *answer,
                        "{selector} {depth} {mode:?} {optimizes} {attached}"
                    );
                    unwound += ran.after.operations_unwound - ran.before.operations_unwound;
                }
            }
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            match mode {
                Some(StressMode::SuspendFrames) => {}
                // It keeps the rows from optimized code.
                Some(StressMode::InterpretCallees) if optimizes => {
                    assert!(COUNTS.take().kept > 0, "{attached}");
                }
                _ => assert!(unwound > 0, "{mode:?} {optimizes} {attached}"),
            }
        }
    }
}

crate::for_each_lowering! {
    /// A handler's return takes the frames between it and the signal off where
    /// they lie, and makes none of them the interpreter's: no exit of the code
    /// that asks for it, and as many frames rebuilt for a deep signal as for
    /// one at the handler.
    // spec: vm.machine.standing-frames
    fn a_handlers_return_rebuilds_as_little_from_far_as_from_near(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(SIGNALS, lowering, optimizes);
            let mut rebuilt = |selector: &str| {
                subject.warm(selector, 3, 3);
                let ran = subject.send(selector, 200);
                assert_eq!(ran.answer, 200);
                let unwound = ran.after.operations_unwound - ran.before.operations_unwound;
                let exits = ran.after.exits - ran.before.exits;
                (unwound, exits, ran.after.frames_peeled - ran.before.frames_peeled)
            };
            let (near, far) = (rebuilt("near:"), rebuilt("far:"));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert_eq!((near.0, far.0), (200, 200), "{optimizes}");
            assert_eq!((near.1, far.1), (0, 0), "{optimizes}");
            assert_eq!(near.2, far.2, "{optimizes}");
        }
    }
}

/// Loops that send each row that pushes to the mirror themselves, so that the
/// code that polls is the code that calls.
const PUSHING_IN_A_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        private Message = platform kernel Message.
      |
    ) (
      public add: number = (
        ^number + 1
      )

      public runs: count = (
        | sum ::= 0. index ::= 1. block = [:one | one + 1]. |
        [index <= count] whileTrue: [
          sum:: sum + (vmMirror block: block value: index ifFail: [0]).
          sum:: sum + (vmMirror block: block valueWithArguments: {index} ifFail: [0]).
          index:: index + 1
        ].
        ^sum
      )

      public sends: count = (
        | sum ::= 0. index ::= 1. message = Message selector: #add: arguments: {4}. |
        [index <= count] whileTrue: [
          sum:: sum + (vmMirror message: message sendTo: self ifFail: [0]) + index.
          index:: index + 1
        ].
        ^sum
      )
    ) : ()
"};

/// Holds `subject`, run as `expected` says under `EXIT_LOOPS`, to those answers,
/// and to having called rows and left at polls of the code that calls them.
fn leaves_at_polls_beside_rows(
    subject: &mut Subject,
    expected: &[(&str, i64, i64)],
    lowering: Lowering,
    optimizes: bool,
) {
    for (selector, depth, answer) in expected {
        subject.warm(selector, *depth, *answer);
    }
    COUNTS.take();
    let mut rows = 0;
    for (selector, depth, answer) in expected {
        let ran = subject.send(selector, *depth);
        assert_eq!(ran.answer, *answer, "{selector} {depth} {optimizes}");
        rows += called(&ran);
    }
    let counts = COUNTS.take();
    if lowering == Lowering::Optimized {
        assert!(
            rows > 0 && counts.polls_left > 0,
            "{optimizes} {rows} {counts:?}"
        );
        assert_eq!(counts.from_optimized > 0, optimizes, "{counts:?}");
    }
}

/// Set in the process that runs under the stress mode `EXIT_LOOPS`, which is
/// decided once for a process.
const EXITS_LOOPS: &str = "NS_NEXT_TEST_EXITS_LOOPS_BESIDE_ROWS";

/// Code compiled under the stress mode `EXIT_LOOPS` calls the rows, and leaves
/// at the polls of the loops that call them, baseline and optimized code alike.
// spec: vm.machine.standing-frames
#[test]
fn a_loop_that_calls_rows_leaves_at_its_polls() {
    if std::env::var_os(EXITS_LOOPS).is_none() {
        let path = "jit::operation_tests::a_loop_that_calls_rows_leaves_at_its_polls";
        let variable = StressMode::ExitLoops.variable();
        let output = child_running(path, &[(variable, "1"), (EXITS_LOOPS, "1")])
            .output()
            .expect("a child");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let expected = rows_interpreted(lowering);
        for optimizes in [false, true] {
            let mut subject = Subject::on_the_mirror(ROWS, lowering, optimizes);
            leaves_at_polls_beside_rows(&mut subject, &expected, lowering, optimizes);
            let mut interpreted = Subject::on_the_mirror(PUSHING_IN_A_LOOP, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let pushing = ["runs:", "sends:"]
                .map(|selector| (selector, 50, interpreted.send(selector, 50).answer));
            let mut subject = Subject::on_the_mirror(PUSHING_IN_A_LOOP, lowering, optimizes);
            leaves_at_polls_beside_rows(&mut subject, &pushing, lowering, optimizes);
        }
    }
}

/// Signals that end in every way, `count` of them from below `depth` `on:do:`
/// that handle none: of `quiet:` each finds no handler, so that no search is
/// followed by a handler's run. `signals:` and `depth:` say which of the two
/// the argument is, the other being a few.
const ENDINGS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Exception = platform kernel Exception.
        Error = platform kernel Error.
      |
    ) (
      class Notice = Exception new () (
        public defaultAction = (
          ^1
        )
      )

      endings = (
        | sum |
        sum:: Notice new signal.
        sum:: sum + ([Exception new signal. 0] on: Exception do: [:each | each return: 1]).
        sum:: sum + ([Exception new signal] on: Exception do: [:each | each resume: 1]).
        sum:: sum + ([[Exception new signal. 0] on: Exception do: [:each | each pass]] on: Exception do: [:each | each return: 1]).
        sum:: sum + ([[Exception new signal. 0] on: Exception do: [:each | Notice new signal]] on: Error do: [:each | 0]).
        ^sum + ([[Notice new signal] on: Notice do: [:each | each pass]] on: Error do: [:each | 0])
      )

      below: depth times: count = (
        | index ::= 0. sum ::= 0. |
        depth = 0 ifFalse: [^[below: depth - 1 times: count] on: Error do: [:each | 0]].
        [index < count] whileTrue: [
          sum:: sum + endings.
          index:: index + 1.
        ].
        ^sum
      )

      unhandled: count = (
        | index ::= 0. sum ::= 0. |
        [index < count] whileTrue: [
          sum:: sum + Notice new signal.
          index:: index + 1.
        ].
        ^sum
      )

      public unhandled: depth times: count = (
        depth = 0 ifTrue: [^unhandled: count].
        ^[unhandled: depth - 1 times: count] on: Error do: [:each | 0]
      )

      public quiet: count = (
        ^unhandled: 2 times: count
      )

      public signals: count = (
        ^below: 2 times: count
      )

      public depth: depth = (
        ^below: depth times: 30
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// What a search for a handler found is kept until the next begins, in
    /// whatever way the signal ends: twice as many signals hold no more, twice
    /// as many handlers twice as much, clearing it costs what it holds, and no
    /// room for a great many stays. Where nothing is counted, a few signals
    /// compare the answers as well as thousands.
    fn what_a_search_found_is_held_for_one_search(lowering) {
        let mut interpreted = Subject::new(ENDINGS, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let mut answers = |selector: &str, count: i64| interpreted.send(selector, count).answer;
        for optimizes in [false, true] {
            let mut subject = Subject::new(ENDINGS, lowering, optimizes);
            subject.warm("signals:", 3, answers("signals:", 3));
            subject.warm("quiet:", 3, 3);
            let mut held = |selector: &str, count: i64| {
                let expected = answers(selector, count);
                COUNTS.take();
                let ran = subject.send(selector, count);
                assert_eq!(ran.answer, expected);
                let room = (subject.interpreter).enter(|mutator| mutator.jit.handlers_found.room());
                (COUNTS.take(), room)
            };
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                for (selector, count) in [("signals:", 10), ("quiet:", 10), ("depth:", 5)] {
                    held(selector, count);
                }
                continue;
            }
            let (few, many) = (held("signals:", 1000), held("signals:", 2000));
            let (silent, quiet) = (held("quiet:", 1000), held("quiet:", 2000));
            let (low, high) = (held("depth:", 200), held("depth:", 400));
            let after = held("signals:", 1000);
            let most = |(counts, _): &(Counts, usize)| counts.most_handlers;
            assert_eq!((most(&silent), most(&quiet)), (2, 2), "{optimizes}");
            assert!(most(&few) > 0 && most(&few) <= 6, "{few:?}");
            assert_eq!(most(&few), most(&many), "{optimizes}");
            assert!(most(&low) >= 200 && most(&low) <= 206, "{low:?}");
            assert!(most(&high) >= 400 && most(&high) <= 406, "{high:?}");
            for (_, room) in [silent, quiet, few, many, low, high, after] {
                assert!(room <= 32, "{room}");
            }
            let cleared = |(counts, _): &(Counts, usize)| counts.cleared;
            assert!(10 * cleared(&quiet) <= 22 * cleared(&silent), "{silent:?} {quiet:?}");
            assert!(10 * cleared(&many) <= 22 * cleared(&few), "{few:?} {many:?}");
            assert!(10 * cleared(&high) <= 25 * cleared(&low), "{low:?} {high:?}");
            assert!(10 * cleared(&after) <= 11 * cleared(&few), "{few:?} {after:?}");
        }
    }
}

/// What ends the run from `depth` calls down, each call in an `ensure:` of its
/// own: `writes:` writes to the transcript, by the mirror and by the
/// platform's own method, and `fails:` signals what nothing handles. The
/// `ensure:` blocks write too. `ended:` answers what they counted.
const RUN_ENDS: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        private transcript = platform transcript.
        private Error = platform kernel Error.
        private ensured ::= 0.
      |
    ) (
      write = (
        ^(vmMirror transcript: self show: '' ifFail: [nil]) == self
      )

      line = (
        ^(vmMirror transcriptNewLine: self ifFail: [nil]) == self
      )

      public writes: depth = (
        | answer |
        depth = 0 ifTrue: [^write ifTrue: [1] ifFalse: [0]].
        [answer:: (writes: depth - 1) + 1] ensure: [
          ensured:: ensured + (write ifTrue: [1] ifFalse: [100])
        ].
        ^answer
      )

      public lines: depth = (
        | answer |
        depth = 0 ifTrue: [^line ifTrue: [1] ifFalse: [0]].
        [answer:: (lines: depth - 1) + 1] ensure: [
          ensured:: ensured + (line ifTrue: [1] ifFalse: [100])
        ].
        ^answer
      )

      public shows: depth = (
        | answer |
        depth = 0 ifTrue: [transcript show: ''. ^1].
        [answer:: (shows: depth - 1) + 1] ensure: [
          transcript show: ''.
          ensured:: ensured + 1
        ].
        ^answer
      )

      public fails: depth = (
        | answer |
        depth = 0 ifTrue: [Error signal: 'ended'. ^1].
        [answer:: (fails: depth - 1) + 1] ensure: [ensured:: ensured + 1].
        ^answer
      )

      public ended: zero = (
        | counted |
        counted:: ensured.
        ensured:: 0.
        ^counted
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A row that ends the run ends it once from machine code, where it is
    /// called and with the frames standing: a closed output by the first write
    /// that finds it so, whose message and whose `ensure:` blocks are the
    /// interpreter's, and an exception nothing handles by the kernel's
    /// termination, whose stack is.
    // spec: runtime.unwind
    // spec: vm.machine.standing-frames
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn a_row_that_ends_the_run_ends_it_once(lowering) {
        use crate::platform::tests::{STANDARD_OUTPUT_CLOSED_FOR_TESTING, forget_closed_output};

        let ended = |subject: &mut Subject, selector: &str, depth: i64| {
            let depth = subject.interpreter.stash(crate::Value::small_integer(depth));
            let before = subject.interpreter.jit_statistics();
            let writes = selector != "fails:";
            STANDARD_OUTPUT_CLOSED_FOR_TESTING.set(writes);
            let (instance, selector) = (&subject.instance, crate::Symbol::intern(selector));
            let result = subject.interpreter.send(instance, selector, &[depth]);
            STANDARD_OUTPUT_CLOSED_FOR_TESTING.set(false);
            assert_eq!(forget_closed_output(), writes, "{selector}");
            let after = subject.interpreter.jit_statistics();
            let Err(crate::HostSignal::Error(error)) = result else {
                panic!("{selector} ends the run");
            };
            let stack = subject.interpreter.stack_trace();
            let ensured = subject.send("ended:", 0).answer;
            let unwound = after.operations_unwound - before.operations_unwound;
            let exits = after.exits - before.exits;
            ((error.message.to_string(), stack, ensured), unwound, exits)
        };
        for selector in ["writes:", "lines:", "shows:", "fails:"] {
            let depths = [0, 1, 6, 12];
            let mut interpreted = Subject::on_the_mirror(RUN_ENDS, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let expected = depths.map(|depth| ended(&mut interpreted, selector, depth).0);
            assert_eq!(expected.each_ref().map(|(.., ensured)| *ensured), depths);
            for optimizes in [false, true] {
                let mut subject = Subject::on_the_mirror(RUN_ENDS, lowering, optimizes);
                if selector == "fails:" {
                    for round in 0..24 {
                        if round == 8 && optimizes {
                            (subject.interpreter).set_stress(StressMode::OptimizeEarly, true);
                        }
                        ended(&mut subject, selector, 2);
                    }
                } else {
                    subject.warm(selector, 2, 3);
                    subject.send("ended:", 0);
                }
                for (depth, expected) in depths.iter().zip(&expected) {
                    let (left, unwound, _) = ended(&mut subject, selector, *depth);
                    assert_eq!(left, *expected, "{selector} {depth} {optimizes}");
                    if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                        assert_eq!(unwound, 1, "{selector} {depth} {optimizes}");
                    }
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// A handler's `retry` leaves machine code for the unwind alone, not for
    /// the row that asks for it, however deep the signal.
    // spec: vm.machine.standing-frames
    fn a_restart_is_an_unwind_of_the_frames_that_stand(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(OUTCOMES, lowering, optimizes);
            subject.warm("retries:", 3, 4);
            let ran = [10, 20].map(|depth| {
                let ran = subject.send("retries:", depth);
                assert_eq!(ran.answer, 4);
                (
                    ran.after.operations_unwound - ran.before.operations_unwound,
                    ran.after.exits - ran.before.exits,
                    ran.after.frames_peeled - ran.before.frames_peeled,
                )
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert_eq!(ran[0], ran[1], "{optimizes}");
            assert_eq!((ran[0].0, ran[0].1), (3, 0), "{optimizes}");
        }
    }
}

/// Each row that runs a block or sends a message, sent to the mirror: `blocks:`
/// has each answer a value and decline for what is no block, `ways:` has the
/// block return from its home, fail, be run again, resume and be unwound
/// through, and take another count than it is given, `messages:` sends what each
/// kind of member answers and what none does, and `nests:` runs each block
/// inside the last, as deep as it is asked.
const PUSHING: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        private Error = platform kernel Error.
        private Exception = platform kernel Exception.
        private Message = platform kernel Message.
        public held ::= 3.
        private left ::= 0.
      |
    ) (
      public class Made number: count = Object new (
        | public number = count. |
      ) ()

      run: block = (
        ^vmMirror blockValue: block ifFail: [1000]
      )

      run: block with: one = (
        ^vmMirror block: block value: one ifFail: [2000]
      )

      run: block with: one with: two = (
        ^vmMirror block: block value: one value: two ifFail: [3000]
      )

      run: block with: one with: two with: three = (
        ^vmMirror block: block value: one value: two value: three ifFail: [4000]
      )

      run: block list: list = (
        ^vmMirror block: block valueWithArguments: list ifFail: [5000]
      )

      send: message to: receiver = (
        ^vmMirror message: message sendTo: receiver ifFail: [6000]
      )

      public blocks: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          sum:: sum + (run: [index + 1]) + (run: [:one | one + index] with: 2).
          sum:: sum + (run: [:one :two | one * two + index] with: 3 with: 4).
          sum:: sum + (run: [:one :two :three | one * two * three + index] with: 3 with: 4 with: 5).
          sum:: sum + (run: [:one :two :three :four | one + two + three + four + index] list: {1. 2. 3. 4}).
          sum:: sum + (run: [index] list: {}).
          sum:: sum + (run: 3) + (run: 3 with: 4) + (run: 3 with: 4 with: 5) + (run: 3 with: 4 with: 5 with: 6).
          sum:: sum + (run: 3 list: {}) + (run: [:one | one] list: 3)
        ].
        ^sum
      )

      leaves: index = (
        run: [:one | one \\\\ 2 = 0 ifTrue: [^50]. 1] with: index.
        ^60
      )

      raised: block = (
        ^[block value] on: Error do: [:each | each return: each messageText size]
      )

      public ways: count = (
        | sum ::= 0. tries |
        1 to: count do: [:index |
          sum:: sum + (leaves: index).
          sum:: sum + ([run: [(Exception new signal) + index]] on: Exception do: [:each | each return: 5]).
          sum:: sum + ([run: [(Exception new signal) + index]] on: Exception do: [:each | each resume: 7]).
          tries:: 0.
          sum:: sum + ([
            run: [tries:: tries + 1. tries < 3 ifTrue: [Exception new signal]. tries]
          ] on: Exception do: [:each | each retry]).
          sum:: sum + ([
            run: [[Exception new signal. 1] ensure: [left:: left + 1]]
          ] on: Exception do: [:each | each return: left]).
          sum:: sum + (raised: [run: [:one | one]]).
          sum:: sum + (raised: [run: [1] with: 2]).
          sum:: sum + (raised: [run: [:one | one] list: {1. 2}])
        ].
        left:: 0.
        ^sum
      )

      public triple: number = (
        ^number * 3
      )

      hidden = (
        ^1
      )

      sent: selector with: list to: receiver = (
        ^send: (Message selector: selector arguments: list) to: receiver
      )

      public messages: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          sum:: sum + (sent: #triple: with: {index} to: self).
          sent: #held: with: {index} to: self.
          sum:: sum + (sent: #held with: {} to: self).
          sum:: sum + (sent: #+ with: {index} to: 40).
          sum:: sum + (sent: #size with: {} to: 'text').
          sum:: sum + (sent: #value: with: {index} to: [:one | one + 1]).
          sum:: sum + (sent: #valueWithArguments: with: {{index. 2}} to: [:one :two | one * two]).
          sum:: sum + (sent: #number: with: {index} to: Made) number.
          sum:: sum + (sent: #sendTo: with: {4} to: (Message selector: #+ arguments: {index})).
          sum:: sum + (sent: #new: with: {index} to: Array) size.
          sum:: sum + (raised: [sent: #hidden with: {} to: self]).
          sum:: sum + (raised: [sent: #frobnicate: with: {index} to: self]).
          sum:: sum + (raised: [sent: #triple: with: {} to: self]).
          sum:: sum + (raised: [sent: #// with: {0} to: index]).
          sum:: sum + (send: 3 to: 4)
        ].
        ^sum
      )

      nested: depth = (
        depth = 0 ifTrue: [^0].
        ^(run: [:one | (nested: one) + 1] with: depth - 1) + 1
      )

      public nests: depth = (
        ^nested: depth
      )

      overrun: depth = (
        held:: depth.
        ^(run: [:one | (overrun: one) + 1] with: depth + 1) + 1
      )

      sunk: depth = (
        held:: depth.
        ^(sent: #sinks: with: {depth + 1} to: self) + 1
      )

      public sinks: depth = (
        ^sunk: depth
      )

      public limits: zero = (
        | sum |
        sum:: [overrun: 0] on: Error do: [:each | each return: held * 1000 + each messageText size].
        ^sum * 100000 + ([sunk: 0] on: Error do: [:each | each return: held * 100 + each messageText size])
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A row that runs a block or sends a message pushes the activation above the
    /// compiled frames and returns into the code that called it: what it answers
    /// and however the block ends is the interpreter's, under each mode that
    /// moves, frees or leaves what it runs on and with a debugger attached, and
    /// no call of one leaves machine code.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.leaf-contract
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn a_row_that_pushes_returns_into_its_caller(lowering) {
        // With the exits each may make a turn: for a wrong count of arguments, an
        // exception resumed, and what a message does that only the interpreter
        // does.
        let asked = [("blocks:", 3, 0), ("ways:", 3, 5), ("messages:", 3, 5)];
        let expected = asked.map(|(selector, count, most)| {
            let mut subject = Subject::on_the_mirror(PUSHING, lowering, false);
            subject.interpreter.set_jit_enabled(false);
            (selector, count, most, subject.send(selector, count).answer)
        });
        let modes = [
            None,
            Some(StressMode::MoveObjects),
            Some(StressMode::CollectHeap),
            Some(StressMode::CollectNursery),
            Some(StressMode::SuspendFrames),
            Some(StressMode::CompactCode),
            Some(StressMode::ForceDeopts),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
        ];
        for (mode, optimizes, attached) in modes
            .into_iter()
            .flat_map(|mode| [(mode, false, false), (mode, true, false), (mode, true, true)])
        {
            for (selector, count, most, answer) in &expected {
                let mut subject = Subject::on_the_mirror(PUSHING, lowering, optimizes);
                // Only a copy compiled under it counts down to its forced exit.
                let compiled_under = mode == Some(StressMode::ForceDeopts);
                if compiled_under {
                    subject.interpreter.set_stress(StressMode::ForceDeopts, true);
                }
                subject.warm(selector, *count, *answer);
                let _debugger = attached.then(|| attach_unattended(&mut subject.interpreter));
                if let Some(mode) = mode.filter(|_| !compiled_under) {
                    subject.interpreter.set_stress(mode, true);
                }
                COUNTS.take();
                // A forced exit acts at one point of many.
                for _ in 0..if compiled_under { 20 } else { 0 } {
                    assert_eq!(subject.send(selector, *count).answer, *answer, "{selector}");
                }
                let ran = subject.send(selector, *count);
                assert_eq!(ran.answer, *answer, "{selector} {mode:?} {optimizes} {attached}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let pushed = ran.after.operations_pushed - ran.before.operations_pushed;
                let exits = ran.after.exits - ran.before.exits;
                match mode {
                    None => {
                        assert!(pushed > 0, "{selector} {optimizes} {attached}");
                        // A debugger has the exceptions decided elsewhere.
                        let most = most * count.cast_unsigned();
                        assert!(
                            attached || exits <= most,
                            "{selector} {optimizes}: {exits} exits"
                        );
                    }
                    Some(StressMode::InterpretCallees) if optimizes => {
                        assert!(COUNTS.take().kept > 0, "{selector} {attached}");
                    }
                    Some(StressMode::ForceDeopts) if optimizes => {
                        let counts = COUNTS.take();
                        let beside_rows = counts.from_optimized.min(counts.forced_exits);
                        assert!(beside_rows > 0, "{selector} {attached} {counts:?}");
                    }
                    _ => {}
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// Blocks run each inside the last by rows push one frame each and rebuild
    /// none, however deep they stand, and meet the depth limit where the
    /// interpreter does.
    // spec: runtime.depth-limit
    // spec: vm.machine.interpreted-callee
    fn rows_that_push_stand_as_deep_as_any_call(lowering) {
        let mut interpreted = Subject::on_the_mirror(PUSHING, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let limit = interpreted.send("limits:", 0).answer;
        for optimizes in [false, true] {
            let mut subject = Subject::on_the_mirror(PUSHING, lowering, optimizes);
            subject.warm("nests:", 5, 10);
            let ran = [200, 400].map(|depth| {
                let ran = subject.send("nests:", depth);
                assert_eq!(ran.answer, depth * 2);
                let rebuilt = ran.after.frames_peeled - ran.before.frames_peeled
                    + ran.after.materialized_frames
                    - ran.before.materialized_frames;
                (ran.after.operations_pushed - ran.before.operations_pushed, rebuilt)
            });
            assert_eq!(subject.send("limits:", 0).answer, limit, "{optimizes}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert_eq!(ran, [(200, 0), (400, 0)], "{optimizes}");
        }
    }
}

/// What `forwards:` of `BY_THE_LOOP` has become another, and what it becomes: of
/// a program's modules, since no shipped one's object may be forwarded. Each
/// call down holds the old one as its receiver and in a register, and asks both
/// for their number on the way back.
const NUMBERED: [&str; 2] = [
    indoc! {"
        class Numbered = Object new () (
          public number = (
            ^1
          )

          public down: depth by: subject from: old to: new = (
            | declined |
            depth = 0 ifTrue: [
              declined:: subject forward: old to: new.
              ^declined + self number + old number
            ].
            declined:: self down: depth - 1 by: subject from: old to: new.
            ^declined + self number + old number
          )
        ) : ()
    "},
    indoc! {"
        class Becomes = Object new (
          | public more ::= 50. public number ::= 100. |
        ) () : ()
    "},
];

/// Each row the run loop runs, sent to the mirror from as many calls deep as its
/// method is asked.
const BY_THE_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        private WeakArray = platform kernel WeakArray.
        public Numbered ::= nil.
        public Becomes ::= nil.
        private forwarding ::= true.
      |
    ) (
      public holds: number = (
        forwarding:: number = 0.
        ^number
      )

      public forward: old to: new = (
        | declined ::= 0. |
        forwarding ifFalse: [^11].
        vmMirror elementsOf: {old} forwardIdentityToElementsOf: {new} ifFail: [declined:: 1].
        vmMirror elementsOf: 3 forwardIdentityToElementsOf: {new} ifFail: [declined:: declined + 10].
        ^declined
      )

      public forwards: depth = (
        | old new |
        old:: Numbered new.
        new:: Becomes new.
        ^(old down: depth by: self from: old to: new) + (old == new ifTrue: [1000000] ifFalse: [0])
      )

      collect = (
        ^(vmMirror garbageCollect: self ifFail: [nil]) == self ifTrue: [1] ifFalse: [0]
      )

      collected: depth = (
        | weak answer |
        depth = 0 ifTrue: [^0].
        weak:: WeakArray new: 1.
        weak at: 1 put: Object new.
        answer:: collect.
        (weak at: 1) isNil ifTrue: [answer:: answer + 10].
        ^(collected: depth - 1) + answer
      )

      public collects: depth = (
        ^collected: depth
      )

      public asks: count = (
        | sum ::= 0. prepared |
        count timesRepeat: [
          (vmMirror shippedModuleClassNamed: #TimeFactory ifFail: [nil]) isNil ifFalse: [sum:: sum + 1].
          (vmMirror shippedModuleClassNamed: #Nothing ifFail: [nil]) isNil ifTrue: [sum:: sum + 10].
          sum:: sum + (vmMirror reflectionMixin: 3 checkEdit: {} ifFail: [100]).
          prepared:: vmMirror reflectionPrepareInstall: {{nil. 'class Made = () ()'}} ifFail: [{}].
          sum:: sum + prepared size.
          sum:: sum + (vmMirror reflectionPrepareInstall: 3 ifFail: [1000]).
          sum:: sum + (vmMirror reflectionInstall: 3 evaluateClause: 1 epoch: 1 ifFail: [10000]).
          sum:: sum + (vmMirror reflectionInstall: 3 commitEpoch: 1 superclasses: {} ifFail: [100000])
        ].
        ^sum
      )
    ) : ()
"};

/// `BY_THE_LOOP`'s, given the classes of `NUMBERED`.
fn numbering(lowering: Lowering, optimizes: bool) -> Subject {
    let mut subject = Subject::on_the_mirror(BY_THE_LOOP, lowering, optimizes);
    for (setter, source) in ["Numbered:", "Becomes:"].into_iter().zip(NUMBERED) {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = crate::SourceOrigin::File(format!("{setter}ns").into());
        let resolved = crate::resolve(module, source.into(), origin)
            .unwrap_or_else(|_| panic!("the module resolves"));
        let class = subject.interpreter.load_module(&resolved);
        let setter = crate::Symbol::intern(setter);
        if (subject
            .interpreter
            .send(&subject.instance, setter, &[class]))
        .is_err()
        {
            panic!("the class is taken");
        }
    }
    subject
}

crate::for_each_lowering! {
    /// A row the run loop runs answers what it answers the interpreter, for the
    /// frames that stand below it as well: each finds the object another became,
    /// in its receiver and its registers, and a collection asked for has run
    /// when the method that asked returns. The frame that sent it goes on in its
    /// machine code, but where that collection is due first.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.observers-after-exit
    // spec: runtime.forward-identity
    // spec: runtime.memory.weak
    fn a_row_the_loop_runs_goes_on_in_machine_code(lowering) {
        let asked = [("forwards:", 0), ("forwards:", 9), ("collects:", 4), ("asks:", 2)];
        let expected = asked.map(|(selector, count)| {
            let mut subject = numbering(lowering, false);
            subject.interpreter.set_jit_enabled(false);
            (selector, count, subject.send(selector, count).answer)
        });
        assert_eq!(expected[1].2, 1_000_000 + 10 + 10 * 200);
        let modes = [
            None,
            Some(StressMode::MoveObjects),
            Some(StressMode::CollectHeap),
            Some(StressMode::SuspendFrames),
            Some(StressMode::CompactCode),
            Some(StressMode::ForceDeopts),
            Some(StressMode::InterpretCallees),
        ];
        for (mode, optimizes) in modes
            .into_iter()
            .flat_map(|mode| [(mode, false), (mode, true)])
        {
            for (selector, count, answer) in expected {
                let mut subject = numbering(lowering, optimizes);
                subject.warm(selector, count, answer);
                if let Some(mode) = mode {
                    subject.interpreter.set_stress(mode, true);
                }
                let ran = subject.send(selector, count);
                assert_eq!(ran.answer, answer, "{selector} {mode:?} {optimizes}");
                if mode.is_some() || a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let rows = ran.after.operations_by_the_loop - ran.before.operations_by_the_loop;
                let resumed = ran.after.resumed_entries - ran.before.resumed_entries;
                assert!(rows > 0, "{selector} {optimizes}");
                // A frame a requested safepoint stops behind its send goes on
                // interpreted, whatever the send called: for the collection, and
                // for the copies the forward freed to be compiled again.
                let stopped = selector == "collects:" || optimizes && selector == "forwards:";
                if !stopped {
                    assert!(resumed >= rows, "{selector} {optimizes}: {resumed} of {rows}");
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// A receiver becomes another object while calls stand in the copies
    /// customized for it: no run before has forwarded one, which would have
    /// freed them, and each call finds the other behind its sends.
    // spec: runtime.forward-identity
    // spec: vm.machine.stale-copies-freed
    // spec: vm.machine.observers-after-exit
    fn a_forward_finds_the_receivers_copies_standing(lowering) {
        let mut interpreted = numbering(lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        interpreted.send("holds:", 1);
        let kept = interpreted.send("forwards:", 9).answer;
        interpreted.send("holds:", 0);
        let forwarded = interpreted.send("forwards:", 9).answer;
        assert_eq!(forwarded - kept, 1_000_000 - 1 + 10 * (200 - 2));
        for optimizes in [false, true] {
            let mut subject = numbering(lowering, optimizes);
            subject.send("holds:", 1);
            subject.warm("forwards:", 9, kept);
            subject.send("holds:", 0);
            COUNTS.take();
            assert_eq!(subject.send("forwards:", 9).answer, forwarded, "{optimizes}");
            let stood = COUNTS.take().in_one_copy;
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                // `down:by:from:to:` inlines itself once.
                let least = if optimizes { 4 } else { 0 };
                assert!(stood >= least && (stood > 0) == optimizes, "{optimizes}: {stood}");
            }
            // The copies compiled since are of what it became.
            assert_eq!(subject.send("forwards:", 9).answer, forwarded, "{optimizes}");
        }
    }
}

/// What a program reaches the rows that push by: `sends:` by `sendTo:`, from a
/// method's, a slot's, a block's and a class's message to one nothing
/// understands, `lists:` by `valueWithArguments:`, whose block the refused call
/// pushes without the row, and `sinks:` by each inside the last, as deep as it
/// is asked.
const BY_A_METHOD: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        private Message = platform kernel Message.
        private Error = platform kernel Error.
        public held = 3.
        block = [:one :two | one * 10 + two].
      |
    ) (
      class Made number: count = Object new (
        | public number = count. |
      ) ()

      public triple: number = (
        ^number * 3
      )

      public sends: count = (
        | sum ::= 0. index ::= 1. |
        [index <= count] whileTrue: [
          sum:: sum + ((Message selector: #triple: arguments: {index}) sendTo: self).
          sum:: sum + ((Message selector: #held arguments: {}) sendTo: self).
          sum:: sum + ((Message selector: #value:value: arguments: {1. 2}) sendTo: block).
          sum:: sum + ((Message selector: #number: arguments: {index}) sendTo: Made) number.
          index:: index + 1
        ].
        ^sum
      )

      refused: message = (
        ^[message sendTo: self] on: Error do: [:each | each return: each messageText size]
      )

      public refuses: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          sum:: sum + (refused: (Message selector: #nothing arguments: {})).
          sum:: sum + (refused: (Message selector: #triple: arguments: {})).
          sum:: sum + (refused: (Message selector: 3 arguments: {}))
        ].
        ^sum
      )

      public lists: count = (
        | sum ::= 0. index ::= 1. |
        [index <= count] whileTrue: [
          sum:: sum + (block valueWithArguments: {index. 1}).
          sum:: sum + ([index] valueWithArguments: {}).
          index:: index + 1
        ].
        ^sum
      )

      public sinks: depth = (
        depth = 0 ifTrue: [^0].
        ^([:one | (Message selector: #sinks: arguments: {one}) sendTo: self]
            valueWithArguments: {depth - 1}) + 1
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A send whose callee is the method of a row that pushes runs the row where
    /// it stands, as a mirror send of it does, and leaves no frame to rebuild,
    /// however deep: what each answers is the interpreter's.
    // spec: runtime.message-send
    // spec: vm.machine.stub-acts-as-interpreter
    // spec: vm.machine.interpreted-callee
    fn the_method_of_a_row_that_pushes_is_called(lowering) {
        let asked = [("sends:", 4), ("refuses:", 1), ("lists:", 0), ("sinks:", 1)];
        for (selector, each) in asked {
            let mut interpreted = Subject::new(BY_A_METHOD, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let counts = [4, 100, 200];
            let expected = counts.map(|count| interpreted.send(selector, count).answer);
            for optimizes in [false, true] {
                let mut subject = Subject::new(BY_A_METHOD, lowering, optimizes);
                subject.warm(selector, counts[0], expected[0]);
                for (count, answer) in counts.iter().zip(expected).skip(1) {
                    let ran = subject.send(selector, *count);
                    assert_eq!(ran.answer, answer, "{selector} {count} {optimizes}");
                    if a_stress_mode_is_on() || lowering == Lowering::Reference {
                        continue;
                    }
                    let called = ran.after.operations_called - ran.before.operations_called;
                    assert!(called >= each * count.cast_unsigned(), "{selector} {count}: {called}");
                    let exits = ran.after.exits - ran.before.exits;
                    if selector != "refuses:" {
                        assert_eq!(exits, 0, "{selector} {count} {optimizes}");
                    }
                }
                let kept = StressMode::InterpretCallees;
                for mode in [kept, StressMode::MoveObjects, StressMode::SuspendFrames] {
                    let mut subject = Subject::new(BY_A_METHOD, lowering, optimizes);
                    subject.warm(selector, counts[0], expected[0]);
                    subject.interpreter.set_stress(mode, true);
                    COUNTS.take();
                    let ran = subject.send(selector, counts[1]);
                    assert_eq!(ran.answer, expected[1], "{selector} {mode:?} {optimizes}");
                    // Only what optimized code calls is kept: `refuses:` has a
                    // method send that the mode keeps itself, and `sinks:` makes
                    // a closure, so that its twin sends.
                    let counted = mode == kept
                        && optimizes
                        && lowering == Lowering::Optimized
                        && selector == "sends:";
                    if counted && !a_stress_mode_is_on() {
                        assert!(COUNTS.take().kept > 0, "{selector}");
                    }
                }
            }
        }
    }
}

/// `edits:` calls itself as deep as it is asked and there installs a `step:` and
/// an `edits:` of other text, through the rows the run loop runs, so that each
/// call above goes on in the text it was begun in and sends the new `step:`. The
/// new `edits:` adds the version it was installed as, by which its answers
/// differ from those of every other.
const EDITED: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        private mirrors = platform mirrors.
        private version ::= 0.
      |
    ) (
      public step: number = (
        ^number + 1
      )

      install = (
        | builder |
        version:: version + 1.
        builder:: (mirrors ClassMirror reflecting: self class) mixin declaration asBuilder.
        builder
          instanceSide
          methods addFromSource: 'public step: number = ( ^number + ', version printString, ' )'.
        builder
          instanceSide
          methods
            addFromSource:
              'public edits: depth = ( | before | depth = 0 ifTrue: [install. ^step: 0]. before:: step: depth. ^(edits: depth - 1) * 2 + (step: depth) - before + ', (version * 1000000000) printString, ' )'.
        builder install
      )

      public edits: depth = (
        | before |
        depth = 0 ifTrue: [
          install.
          ^step: 0
        ].
        before:: step: depth.
        ^(edits: depth - 1) * 2 + (step: depth) - before
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An install made by the rows the run loop runs, above calls that stand in
    /// machine code, which replaces the method they run as well as one they
    /// send: each goes on in the text it was begun in with what its frame holds,
    /// and what it sends then is the method the install made.
    // spec: vm.machine.observers-after-exit
    // spec: runtime.install
    fn an_install_above_compiled_calls_is_seen_by_each(lowering) {
        for optimizes in [false, true] {
            let mut interpreted = Subject::new(EDITED, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let mut subject = Subject::new(EDITED, lowering, optimizes);
            for (installed, depth) in (0..).zip([0, 3, 3, 3, 9, 9, 18]) {
                let answer = interpreted.send("edits:", depth).answer;
                // Each call begun adds what the text it was begun in does, the
                // one that stands `above` calls up doubled as often.
                let doubled: i64 = (0..depth).map(|above| 1 << above).sum();
                let of_the_texts = (answer - installed * 1_000_000_000 * doubled).abs();
                assert!(of_the_texts < 1_000_000_000, "{depth}: {answer}");
                let ran = subject.send("edits:", depth);
                assert_eq!(ran.answer, answer, "{depth} {optimizes}");
                let rows = ran.after.operations_by_the_loop - ran.before.operations_by_the_loop;
                if depth > 3 && lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                    assert!(rows > 0, "{depth} {optimizes}");
                }
            }
        }
    }
}

/// Calls of 80 arguments whose callee's frame is pushed above the caller's by a
/// leaf: a block a row runs, one `valueWithArguments:` runs, and a method without
/// machine code. What `NAMES` and `SUM` stand for `wide` writes.
const WIDE: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      | private vmMirror = theMirror. |
    ) (
      summed: list = (
        ^vmMirror block: [NAMES | SUM] valueWithArguments: list ifFail: [0]
      )

      called: list = (
        ^[NAMES | SUM] valueWithArguments: list
      )

      METHOD = (
        ^SUM
      )

      sent: one = (
        ^SEND
      )

      public runs: count = (
        | sum ::= 0. index ::= 1. list |
        [index <= count] whileTrue: [
          list:: {LIST}.
          sum:: sum + (summed: list) + ((called: list) * 3) + (sent: index).
          index:: index + 1
        ].
        ^sum
      )
    ) : ()
"};

/// `WIDE` with its 80 arguments, the first `index` and each one more, and a sum
/// in which each counts by its place.
fn wide() -> String {
    let each = |written: &dyn Fn(usize) -> String, between: &str| {
        (0..80).map(written).collect::<Vec<_>>().join(between)
    };
    WIDE.replace("NAMES", &each(&|place| format!(":part{place}"), " "))
        .replace(
            "SUM",
            &each(&|place| format!("(part{place} * {place})"), " + "),
        )
        .replace("LIST", &each(&|place| format!("index + {place}"), ". "))
        .replace(
            "METHOD",
            &each(&|place| format!("take{place}: part{place}"), " "),
        )
        .replace(
            "SEND",
            &each(&|place| format!("take{place}: one + {place}"), " "),
        )
}

crate::for_each_lowering! {
    /// Every word of a frame a leaf pushes above machine code is there when the
    /// run loop runs it, whatever the operating system wrote below the stack
    /// pointer until then, which a debug build's check does: what lies furthest
    /// from the call is among the 80 arguments summed.
    // spec: vm.machine.no-frame-below-stack-pointer
    // spec: vm.machine.interpreted-callee
    fn a_frame_pushed_above_machine_code_is_whole(lowering) {
        let source = wide();
        let mut interpreted = Subject::on_the_mirror(&source, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected = [3, 40].map(|count| interpreted.send("runs:", count).answer);
        let method: String = (0..80).map(|place| format!("take{place}:")).collect();
        for optimizes in [false, true] {
            let mut subject = Subject::on_the_mirror(&source, lowering, optimizes);
            body(&mut subject, &method).jit.refuse();
            subject.warm("runs:", 3, expected[0]);
            let ran = subject.send("runs:", 40);
            assert_eq!(ran.answer, expected[1], "{optimizes}");
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                let rows = ran.after.operations_pushed - ran.before.operations_pushed;
                let calls = ran.after.interpreted_calls - ran.before.interpreted_calls;
                assert!(rows >= 40 && calls >= 80 + rows, "{optimizes}: {rows} {calls}");
            }
        }
    }
}

/// `caller:` has an activation pushed above it in the way that stands for `CALL`,
/// in which the debugger stops at the statement that adds to `reached`.
const STOPPED_IN_A_ROW: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        private Message = platform kernel Message.
        reached ::= 0.
      |
    ) (
      public adds: value = (
        | last |
        last:: value + 1.
        reached:: reached + last.
        last:: last * 2.
        ^last + reached
      )

      caller: given = (
        | held answer |
        held:: {given}.
        answer:: CALL.
        answer:: answer * 10 + (held at: 1).
        ^answer
      )

      public run: value = (
        | answer |
        reached:: 0.
        answer:: (caller: value) + (caller: value).
        ^answer * 1000 + reached
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A debugger that stops in the activation a row pushed above machine code
    /// does and shows what it does where the interpreter ran it: it goes on,
    /// steps in it and out of it into the caller that stands, evaluates in either,
    /// sets a variable of each, restarts either, and has either return.
    // spec: vm.machine.interpreted-callee
    // spec: vm.machine.observers-after-exit
    fn a_debugger_stops_in_what_a_row_pushed(lowering) {
        use AtStop::{Evaluates, GoesOn, Returns, Sets};

        const STATEMENT: &str = "reached:: reached + last";
        const BLOCK: &str = "[:value | | last | last:: value + 1. reached:: reached + last. last:: last * 2. last + reached]";
        let step_out = || Command::StepOut;
        let step_over = || Command::StepOver;
        let scripts: [&[AtStop]; 10] = [
            &[],
            &[GoesOn(step_out)],
            &[GoesOn(step_out), GoesOn(step_over), GoesOn(step_over)],
            &[GoesOn(step_over), GoesOn(step_over), GoesOn(step_over), GoesOn(step_over)],
            &[Evaluates(1, "(held at: 1) + given"), Evaluates(0, "self caller: 3")],
            &[Returns(0, "42")],
            &[Returns(1, "43")],
            &[Sets(1, "held", "{7}"), Sets(0, "last", "9")],
            &[GoesOn(|| Command::RestartFrame { frame: 0 })],
            &[GoesOn(|| Command::RestartFrame { frame: 1 })],
        ];
        // The second has the refused call push its block, not the row.
        let ways = [
            (
                "(Message selector: #adds: arguments: {given}) sendTo: self".to_owned(),
                true,
            ),
            (format!("{BLOCK} valueWithArguments: {{given}}"), false),
        ];
        for (way, by_a_row) in &ways {
            // It stops at the first in the source, the method's: in the block where
            // that one runs, the method's then reads otherwise.
            let source = STOPPED_IN_A_ROW.replace("CALL", way);
            let source = if way.contains(BLOCK) {
                source.replacen("reached:: reached + last.", "reached:: last + reached.", 1)
            } else {
                source
            };
            for (optimizes, script) in
                [false, true].into_iter().flat_map(|tier| scripts.map(|script| (tier, script)))
            {
                let told = format!("{way}, {script:?}, {optimizes}");
                let mut interpreted = Subject::new(&source, lowering, false);
                interpreted.interpreter.set_jit_enabled(false);
                let warm = interpreted.send("run:", 5).answer;
                let expected = stopped_at(interpreted, (&source, STATEMENT), script);
                assert!(expected.0.len() > 6, "{told}: {:?}", expected.0);
                let mut subject = Subject::new(&source, lowering, optimizes);
                subject.warm("run:", 5, warm);
                let heard = stopped_at(subject, (&source, STATEMENT), script);
                assert_eq!(heard.0, expected.0, "{told}");
                assert_eq!(heard.1.answer, expected.1.answer, "{told}");
                if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                    let (before, after) = (heard.1.before, heard.1.after);
                    let rows = after.operations_pushed - before.operations_pushed;
                    assert_eq!(rows > 0, *by_a_row, "{told}: {rows} rows");
                    assert!(after.interpreted_calls > before.interpreted_calls, "{told}");
                }
            }
        }
    }
}
