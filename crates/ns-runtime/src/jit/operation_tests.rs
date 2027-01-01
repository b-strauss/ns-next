//! Calls of the VM mirror's rows from machine code
//! (`docs/design/execution.md`, "A row called with the frames standing").

use indoc::indoc;

use super::interpreted_call_tests::body;
use super::standing_tests::{Subject, a_stress_mode_is_on};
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
