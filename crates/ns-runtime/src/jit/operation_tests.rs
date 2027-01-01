//! Calls of the VM mirror's rows from machine code
//! (`docs/design/execution.md`, "A row called with the frames standing").

use indoc::indoc;

use super::interpreted_call_tests::body;
use super::optimizing::plan::INLINES_THE_HANDLER_SEARCH;
use super::standing_tests::{Ran, Subject, a_stress_mode_is_on};
use super::unattended::attach_unattended;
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

/// `compares:`, a loop that has the kernel compare two values by mirror sends of
/// its own, since a slot of theirs defines its `=` itself.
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
    /// A call of a builtin operation that machine code leaves for counts against
    /// no exit budget, whether the body sends to the mirror itself or to a method
    /// that only does: the caller keeps its code however often it makes it.
    fn a_call_of_a_builtin_operation_is_charged_to_no_caller(lowering) {
        let calls = i64::from(crate::jit::EXIT_BUDGET) + 10;
        for (program, selector) in [(LEAVING, "shows:"), (COMPARING, "compares:")] {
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
            assert!(exits > u64::from(crate::jit::EXIT_BUDGET), "{selector} {exits} exits");
            assert!(!body(&mut subject, selector).jit.is_abandoned());
            assert_eq!(ran.after.abandoned_bodies, 0, "{selector}");
        }
    }
}

/// Each row that reads frames, sent to the mirror as the kernel sends it, from
/// `depth` calls deep: `names:` walks the senders out and answers a number made
/// of their names, `declines:` has each row asked about what is no activation,
/// about one that is over and about one that runs no `on:do:`, and `handles:`
/// goes through what a signal does to an `on:do:` that runs.
const ROWS: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        Exception = platform kernel Exception.
        kept ::= nil.
      |
    ) (
      own = (
        ^vmMirror currentActivation: self ifFail: [nil]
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
    ]
    .map(|(selector, depth)| (selector, depth, subject.send(selector, depth).answer))
    .to_vec()
}

fn called(ran: &Ran) -> u64 {
    ran.after.operations_called - ran.before.operations_called
}

crate::for_each_lowering! {
    /// A row that reads frames answers its caller in machine code what it answers
    /// the interpreter, where it has a value and where it declines, whether the
    /// caller runs baseline code, a twin or optimized code, and whether its scope
    /// is the frame's own or one that was inlined; and under each mode that
    /// moves, frees or leaves what it runs on.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaf-contract
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn a_row_that_reads_frames_answers_machine_code_alike(lowering) {
        let expected = rows_interpreted(lowering);
        assert_eq!(expected[2].2, (63 * 64 + 56) * 64 + 56, "each declines but for what answers nil");
        assert_eq!(expected[3].2, 1 + 2 + 4 + 8 + 48 + 64);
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
            // Some act at one point of many.
            for _ in 0..if mode.is_some() { 20 } else { 3 } {
                for (selector, depth, answer) in &expected {
                    let ran = subject.send(selector, *depth);
                    assert_eq!(ran.answer, *answer, "{selector} {depth} {mode:?} {optimizes} {inlines}");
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
                }
            }
        }
    }
}

/// `near:` and `far:` signal `count` times and return from the handler, above it
/// and 200 calls deep; `resumes:` resumes into the code below.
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
    /// object, leaves its code when its callee returns to it and hands the value
    /// on as the callee's.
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
    /// With a debugger attached the catch of an exception is the interpreter's to
    /// report, whose next safepoint stops, and every other row is called all the
    /// same.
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
