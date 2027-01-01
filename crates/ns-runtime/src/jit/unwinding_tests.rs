//! What an unwind does with the compiled frames that stand below the one it
//! pops (`docs/design/execution.md`, "The interpreter runs above standing
//! frames"): which it rebuilds, which it only passes, and that a passed one is
//! left as the pop of an interpreted one leaves it.

use std::cell::RefCell;

use indoc::indoc;

use super::held::{reified, set_register};
use super::interpreted_call_tests::{AtStop, alternated, alternating, stopped_at};
use super::operations::searching_each_way;
use super::standing_tests::{Ran, Subject, a_stress_mode_is_on};
use super::unattended::attach_unattended;

use crate::bytecode::CodeKind;
use crate::debugger::Command;
use crate::heap::Heap;
use crate::heap::walk::{ScopeCursor, StackPosition};
use crate::interpreter::{Mutator, method_code};
use crate::types::ActivationKind;
use crate::{BuiltinClass, Lowering, MethodSide, Root, StressMode, Symbol};

/// `run:`, `signals:` and `handlers:` each raise a signal or return from far
/// above, past `above` frames that an `ensure:` block lies below and `below`
/// more: a `^` out of a block to its home, a `return:` to a handler past frames
/// that hold none, and one past as many handlers of another class, each of which
/// the search asked for. Each frame of `descend:do:` can have an object, since it
/// makes a block where `depth` says so, and has none.
const PAST_ENSURE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | ran ::= 0. above ::= 9. below ::= 10. |
    ) (
      descend: depth do: block = (
        depth = 0 ifTrue: [^block value: 1].
        depth = above ifTrue: [^[descend: depth - 1 do: block] ensure: [ran:: ran + 1]].
        ^(descend: depth - 1 do: block) + 1
      )

      find = (
        descend: above + below do: [:each | ^each].
        ^0
      )

      public setAbove: count = (
        above:: count.
        ^0
      )

      public setBelow: count = (
        below:: count.
        ^0
      )

      public run: turns = (
        | sum ::= 0. |
        1 to: turns do: [:turn | sum:: sum + find].
        ^sum
      )

      raising: depth = (
        depth = 0 ifTrue: [^Error new signal].
        ^(raising: depth - 1) + 1
      )

      public signals: turns = (
        | sum ::= 0. |
        1 to: turns do: [:turn |
          sum:: sum + ([raising: above + below] on: Error do: [:error | error return: 1])
        ].
        ^sum
      )

      nested: depth = (
        depth = 0 ifTrue: [^Exception new signal].
        ^[(nested: depth - 1) + 1] on: Error do: [:error | error return: 0]
      )

      public handlers: turns = (
        | sum ::= 0. |
        1 to: turns do: [:turn |
          sum:: sum + ([nested: above + below] on: Exception do: [:error | error return: 1])
        ].
        ^sum
      )
    ) : ()
"};

/// How many turns each count below is of.
const TURNS: i64 = 20;

/// Runs `selector` past `above` and `below` frames, warm and with room in eden,
/// and answers what it did in `TURNS` turns, and how many points of optimized
/// code it decoded.
fn past(subject: &mut Subject, selector: &str, above: i64, below: i64) -> (Ran, u64) {
    subject.send("setAbove:", above);
    subject.send("setBelow:", below);
    assert_eq!(subject.send(selector, TURNS).answer, TURNS);
    let decoded = |subject: &mut Subject| {
        (subject.interpreter).enter(|mutator| mutator.jit.points_decoded.get())
    };
    let before = decoded(subject);
    let ran = subject.send(selector, TURNS);
    assert_eq!(ran.answer, TURNS);
    let after = decoded(subject);
    (ran, after - before)
}

crate::for_each_lowering! {
    /// An unwind rebuilds the frames it stops at, and however many it passes
    /// beside, it rebuilds none of those: neither one whose code can make an
    /// object of its frame, nor one that has one, nor an `on:do:`.
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn an_unwind_rebuilds_no_frame_it_passes(lowering) {
        for optimizes in [false, true] {
            for selector in ["run:", "signals:", "handlers:"] {
                let mut subject = Subject::new(PAST_ENSURE, lowering, optimizes);
                subject.warm(selector, TURNS, TURNS);
                let counts = [10, 20, 40].map(|depth| {
                    let (ran, _) = past(&mut subject, selector, depth - 1, depth);
                    let peeled = ran.after.frames_peeled - ran.before.frames_peeled;
                    let passed = ran.after.frames_passed - ran.before.frames_passed;
                    (peeled, passed)
                });
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let [(rebuilt, few), (twice, more), (four, most)] = counts;
                assert!(rebuilt > 0, "{selector}, {optimizes}: {counts:?}");
                assert_eq!((rebuilt, rebuilt), (twice, four), "{selector}, {optimizes}: {counts:?}");
                let turns = TURNS.unsigned_abs();
                assert!(more - few >= 20 * turns, "{selector}, {optimizes}: {counts:?}");
                assert_eq!(most - more, 2 * (more - few), "{selector}, {optimizes}: {counts:?}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// What the code says of a frame at an address is decoded once for everything
    /// that asks: an unwind, a search and an exit that come to addresses some
    /// before them came to decode nothing, however many frames they meet, and
    /// what is kept is of those addresses alone.
    // spec: vm.machine.standing-frames
    fn a_description_is_decoded_once_an_address(lowering) {
        for selector in ["run:", "signals:", "handlers:"] {
            let mut subject = Subject::new(PAST_ENSURE, lowering, true);
            subject.warm(selector, TURNS, TURNS);
            let counts = [10, 20, 40].map(|depth| {
                let (_, decoded) = past(&mut subject, selector, depth - 1, depth);
                let kept = (subject.interpreter).enter(|mutator| {
                    let addresses = mutator.jit.described.keys();
                    addresses
                        .inspect(|address| {
                            let body = mutator.jit.body_of(usize::try_from(**address).unwrap());
                            assert!(body.is_some(), "{selector}: code the zone holds");
                        })
                        .count()
                });
                (decoded, kept)
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let [(_, kept), (_, twice), (_, four)] = counts;
            assert!(kept > 0, "{selector}: {counts:?}");
            assert_eq!([kept, kept], [twice, four], "{selector}: {counts:?}");
            assert!(counts.iter().all(|(decoded, _)| *decoded == 0), "{selector}: {counts:?}");
        }
    }
}

crate::for_each_lowering! {
    /// An unwind leaves a stretch it passes whole, which the interpreter entered
    /// by a call, without a frame of it rebuilt, and goes on in the interpreter's
    /// below, however many such stretches lie on the way.
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn an_unwind_rebuilds_no_frame_of_a_stretch_it_passes(lowering) {
        for optimizes in [false, true] {
            // An error's handler's `return:`, and a `^` out of a block.
            for way in [3, 4] {
                let mut subject = alternating(lowering, optimizes);
                let peeled = [21, 41].map(|last| {
                    subject.send("last:", last);
                    for _ in 0..3 {
                        assert_eq!(subject.send("run:", way).answer, alternated(way, last));
                    }
                    let ran = subject.send("run:", way);
                    assert_eq!(ran.answer, alternated(way, last));
                    let held = ran.after.stretches_held - ran.before.stretches_held;
                    (ran.after.frames_peeled - ran.before.frames_peeled, held)
                });
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let [(few, held), (more, twice)] = peeled;
                assert_eq!(few, more, "{way}, {optimizes}: {peeled:?}");
                assert!(twice >= held + 10, "{way}, {optimizes}: {peeled:?}");
            }
        }
    }
}

/// `find:` returns out of a block called far above it, through as many methods of
/// one name, each of another class, as its copy inlines and more.
const CUT_TO_AN_INLINING_HOME: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      class K0 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K1 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K2 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K3 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K4 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K5 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K6 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      class K7 = Object new () (
        public through: depth with: receivers do: block = (
          depth = 0 ifTrue: [^block value: 1].
          ^(receivers at: 1 + (depth bitAnd: 7)) through: depth - 1 with: receivers do: block
        )
      )

      find: receivers = (
        (receivers at: 1) through: 10 with: receivers do: [:each | ^each].
        ^0
      )

      public run: turns = (
        | sum ::= 0. receivers = {K0 new. K1 new. K2 new. K3 new. K4 new. K5 new. K6 new. K7 new}. |
        1 to: turns do: [:turn | sum:: sum + (find: receivers)].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A frame whose own body is the home of a return out of a block is popped
    /// whole, with every scope its code inlined, where machine code cuts to it:
    /// none is rebuilt and the interpreter runs nothing.
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_home_that_inlined_its_callees_is_popped_whole(lowering) {
        let mut subject = Subject::new(CUT_TO_AN_INLINING_HOME, lowering, true);
        subject.warm("run:", TURNS, TURNS);
        let ran = subject.send("run:", TURNS);
        assert_eq!(ran.answer, TURNS);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let (before, after) = (ran.before, ran.after);
        assert_eq!(after.cuts - before.cuts, TURNS.unsigned_abs());
        assert_eq!(after.exits, before.exits);
        assert_eq!(after.frames_peeled, before.frames_peeled);
        assert_eq!(after.optimized_frames_materialized, before.optimized_frames_materialized);
    }
}

/// `run:` recurses fifteen deep through `through:how:over:`, which copies of its
/// sender inline, and `between:how:over:`, every activation of
/// `down:how:over:` keeping two blocks in the module past its return: one that
/// counts a variable of it up, which the optimized lowering has in a vector the
/// block holds and only the reference lowering in a register kept for it
/// (`KEPT_BY_REFERENCE` has such in both), and one with a `^` of
/// its. At the top it leaves, or does not, in the way the argument says, as in
/// `EVERY_WAY_PAST` of `leaving_tests`. An `ensure:` block on the way counts the
/// variable of the activation above up, which the unwind passed just before, and
/// then has a collection run. Afterwards `run:` counts all of them up, and tries
/// each `^`, whose home has returned. The answer sums all of it in order.
const KEPT_BY_BLOCKS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | counters = Array new: 20. leavers = Array new: 20. log ::= 0. tries ::= 0. |
    ) (
      class Resumable = Exception new () ()

      note: value = (
        log:: (log * 31 + value) \\\\ 1000003.
        ^value
      )

      collect = (
        | last |
        last:: (Array new: 400000) size.
        1 to: 20 do: [:index | last:: {index. index. index}].
        ^last
      )

      top: how over: leave = (
        how = 1 ifTrue: [^Resumable new signal + Resumable new signal].
        how = 2 ifTrue: [Error new signal].
        how = 3 ifTrue: [
          tries:: tries + 1.
          tries = 1 ifTrue: [Error new signal].
          ^tries
        ].
        how = 4 ifTrue: [leave value: 41].
        how = 5 ifTrue: [Error new signal].
        ^5
      )

      between: depth how: how over: leave = (
        depth \\\\ 5 = 2 ifTrue: [
          ^[self down: depth - 1 how: how over: leave] on: Resumable do: [:signalled |
            self note: depth.
            signalled resume: depth
          ]
        ].
        depth \\\\ 5 = 4 ifTrue: [
          ^[self down: depth - 1 how: how over: leave] ensure: [
            self note: (counters at: depth) value.
            self collect.
            self note: (counters at: depth) value
          ]
        ].
        ^(self down: depth - 1 how: how over: leave) + 1
      )

      through: depth how: how over: leave = (
        ^(self between: depth how: how over: leave) + 1
      )

      down: depth how: how over: leave = (
        | count ::= depth. held = {depth}. answer |
        counters at: depth + 1 put: [count:: count + (held at: 1) + 1. count].
        leavers at: depth + 1 put: [:value | ^value].
        answer:: depth = 0
          ifTrue: [self top: how over: leave]
          ifFalse: [self through: depth how: how over: leave].
        count:: count + 1.
        self note: count + (held at: 1).
        ^answer
      )

      leaving: how = (
        ^self down: 15 how: how over: [:value | ^value]
      )

      inner: how = (
        ^[self leaving: how] on: Error do: [:error |
          how = 5 ifTrue: [error pass].
          how = 3 ifTrue: [error retry].
          self note: 99.
          error return: 17
        ]
      )

      public run: how = (
        | answer |
        log:: how.
        tries:: 0.
        answer:: [self inner: how] on: Error do: [:error | self note: 55. 19].
        1 to: 16 do: [:index |
          self note: (counters at: index) value.
          self note: ([(leavers at: index) value: 3. 1] on: Error do: [:error | error return: 2])
        ].
        ^log * 1000 + answer
      )
    ) : ()
"};

fn holds_nothing(subject: &mut Subject) -> bool {
    (subject.interpreter).enter(|mutator| super::held::holds_nothing(mutator))
}

/// Each frame object made while the run stood, by what it runs, and whether that
/// is `leaving:` or stood above it: every unwind but a `resume:`'s goes past
/// those, and to a handler below. None does of what `run:` calls once `leaving:`
/// is over, whose `on:do:` is the handler's own.
type Shown = Vec<(String, bool, Root)>;

thread_local! {
    /// The frame objects `show_every_method` had made, by what they run.
    static SHOWN: RefCell<Shown> = const { RefCell::new(Vec::new()) };
    /// Whether it has every other keep its registers past its return.
    static RETAINS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many of those were of a scope its frame's code inlined.
    static INLINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether `scope` runs the method `selector`. A block's is not asked what it runs
/// on, which its code may not have made.
fn runs_method<'gc>(heap: &Heap<'gc>, scope: ScopeCursor<'gc>, selector: &str) -> bool {
    scope.code(heap).kind == CodeKind::Method
        && matches!(scope.kind(heap), ActivationKind::Method(each) if each.to_string() == selector)
}

/// Has the frame object made of each activation on the stack of `down:how:over:`
/// and of what it calls and is called by, inlined or not, as whoever asks for
/// senders has.
fn show_every_method(mutator: &mut Mutator<'_>) {
    let shown = [
        "down:how:over:",
        "through:how:over:",
        "between:how:over:",
        "top:over:",
        "leaving:",
        "on:do:",
    ];
    super::held::read_all(mutator);
    let mut next = Some(super::held::innermost_running(mutator));
    let mut number = 0;
    let heap = &mutator.heap;
    let mut above_handlers = std::iter::successors(next, |scope| scope.below(heap))
        .any(|scope| runs_method(heap, scope, "leaving:"));
    while let Some(scope) = next {
        if let ActivationKind::Method(selector) = scope.kind(&mutator.heap)
            && shown.contains(&selector.to_string().as_str())
        {
            let frame = reified(mutator, scope);
            number += 1;
            let inlined = scope.name().is_some_and(|name| !name.is_own());
            INLINED.set(INLINED.get() + usize::from(inlined));
            if RETAINS.get() && number % 2 == 0 {
                super::held::retain_registers(mutator, frame);
            }
            let object = mutator.new_activation_object(frame);
            let kept = mutator.stash(crate::Value::object(object));
            SHOWN.with_borrow_mut(|all| all.push((selector.to_string(), above_handlers, kept)));
            above_handlers &= selector.to_string() != "leaving:";
        }
        next = scope.below(&mutator.heap);
    }
}

/// What the object of an activation that is over says.
#[derive(Debug)]
struct Over {
    /// What it ran, whether it keeps its registers, and its integers among those.
    says: String,
    /// The program counter it stored last.
    stood_at: usize,
    /// Whether an unwind ended it, and not its own return.
    passed: bool,
}

/// Holds what the objects of a run say to what the interpreter's say. Where one
/// stood that returned by itself is not compared: no return stores its place, and
/// so it is the last send's, or the return's where a safepoint came before it.
fn assert_over_alike(said: &[Over], interpreted: &[Over], context: &str) {
    assert_eq!(said.len(), interpreted.len(), "{context}");
    for (index, (said, expected)) in said.iter().zip(interpreted).enumerate() {
        assert_eq!(said.says, expected.says, "{context}, {index}");
        if expected.passed {
            assert_eq!(
                said.stood_at, expected.stood_at,
                "{context}, {index}: {said:?}"
            );
        }
    }
}

/// Runs `run:` of `subject` in the way `how`, every method shown at each search,
/// and answers what it answered and what the objects say once all are over.
fn shown_by(subject: &mut Subject, how: i64, retains: bool) -> (i64, Vec<Over>) {
    SHOWN.take();
    RETAINS.set(retains);
    (subject.interpreter).enter(|mutator| mutator.jit.before_search = Some(show_every_method));
    let answer = subject.send("run:", how).answer;
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = None;
        let says = |(selector, above_handlers, object): (String, bool, Root)| {
            let object = mutator.fetch(&object).as_object().expect("an activation");
            let heap = &mutator.heap;
            let frame = heap.object_frame(object).expect("a frame object");
            assert!(!heap.frame_is_running(frame), "{selector} is over");
            assert!(heap.frame_is_uncontinuable(frame), "{selector} is over");
            let keeps = heap.frame_registers_kept(frame);
            let code = heap.frame_code(frame).expect("its code");
            let integers: Vec<Option<i64>> = (0..code.argument_count)
                .filter(|_| keeps)
                .map(|register| heap.frame_held(frame, register)?.as_small_integer())
                .collect();
            let stood_at = heap.frame_stored_program_counter(frame);
            Over {
                says: format!("{selector} keeps {keeps} {integers:?}"),
                stood_at,
                passed: above_handlers && how != 1,
            }
        };
        (answer, SHOWN.take().into_iter().map(says).collect())
    })
}

crate::for_each_lowering! {
    /// The activations an unwind passed are over as the interpreter's pop leaves
    /// them, whatever had an object made of them: a block the program keeps,
    /// whose variables it goes on with, an `ensure:` block on the same unwind and
    /// one past a collection among them, and whose `^` has no home any more; and
    /// under each mode that moves, frees or suspends what they name.
    // spec: vm.activation.divorce-on-pop
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn a_passed_frame_with_an_object_is_over_as_the_interpreters_is(lowering) {
        searching_each_way(|| {
            let mut interpreted = Subject::new(KEPT_BY_BLOCKS, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let answers = (0..6).map(|how| interpreted.send("run:", how).answer);
            let expected: Vec<i64> = answers.collect();
            let modes = [
                None,
                Some(StressMode::CollectNursery),
                Some(StressMode::CollectHeap),
                Some(StressMode::MoveObjects),
                Some(StressMode::LeaveCallers),
                Some(StressMode::InterpretCallees),
                Some(StressMode::SuspendFrames),
                Some(StressMode::ForceDeopts),
            ];
            // The reference lowering's sends all leave machine code, slowly.
            let modes = match lowering {
                Lowering::Optimized => &modes[..],
                Lowering::Reference => &modes[..2],
            };
            for (mode, optimizes, attaches) in modes
                .iter()
                .copied()
                .flat_map(|mode| [(mode, false, false), (mode, true, false), (mode, true, true)])
            {
                let mut subject = Subject::new(KEPT_BY_BLOCKS, lowering, optimizes);
                let _debugger = attaches.then(|| attach_unattended(&mut subject.interpreter));
                subject.warm("run:", 1, expected[1]);
                if let Some(mode) = mode {
                    subject.interpreter.set_stress(mode, true);
                }
                let before = subject.interpreter.jit_statistics();
                for how in [0, 1, 2, 3, 4, 5, 4, 3, 2] {
                    let answer = subject.send("run:", how).answer;
                    let expected = expected[usize::try_from(how).unwrap()];
                    assert_eq!(answer, expected, "{mode:?}, {optimizes}, {attaches}, {how}");
                }
                assert!(holds_nothing(&mut subject));
                let after = subject.interpreter.jit_statistics();
                if !a_stress_mode_is_on() && lowering == Lowering::Optimized && mode.is_none() {
                    let passed = after.frames_passed - before.frames_passed;
                    assert!(passed > 60, "{optimizes}, {attaches}: {passed} {after:?}");
                }
            }
        });
    }
}

/// `keeping:for:` and `taking:for:` call each other down to `depth` 0, each with
/// a variable that a fallback block counts up, and so names by reference: the
/// block is the argument of an `ifTrue:` whose receiver is no Boolean. The
/// first's keeps the block in the module, past the activation's return; the
/// second's runs it, and it is the block that goes on down, so that the copy that
/// inlines both makes none. At the top `run:` is returned to by a `^`, 1, or by
/// an error's handler, 2, past all of them and two `ensure:` blocks, each of
/// which runs the block kept last. Afterwards `run:` runs each of those twice.
const KEPT_BY_REFERENCE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | keeper = Keeper new. taker = Taker new. kept = Array new: 20. filled ::= 0. log ::= 0. |
    ) (
      class Keeper = Object new () (
        public ifTrue: block = (
          keep: block.
          ^self
        )
      )

      class Taker = Object new () (
        public ifTrue: block = (
          ^block value
        )
      )

      keep: block = (
        filled:: filled + 1.
        kept at: filled put: block.
        ^block
      )

      public keptAt: index = (
        ^kept at: index
      )

      note: value = (
        log:: (log * 31 + value) \\\\ 1000003.
        ^value
      )

      top: way for: leave = (
        way = 1 ifTrue: [leave value: 7].
        way = 2 ifTrue: [Error new signal].
        ^0
      )

      past: depth way: way for: leave = (
        depth \\\\ 4 = 0 ifTrue: [
          ^[taking: depth way: way for: leave] ensure: [note: (kept at: filled) value]
        ].
        ^taking: depth way: way for: leave
      )

      keeping: depth way: way for: leave = (
        | count ::= depth. answer |
        keeper ifTrue: [count:: count + 1. count].
        answer:: depth = 0
          ifTrue: [top: way for: leave]
          ifFalse: [past: depth way: way for: leave].
        ^answer + count
      )

      taking: depth way: way for: leave = (
        | count ::= depth. |
        ^taker ifTrue: [
          count:: count + 1.
          (keeping: depth - 1 way: way for: leave) + count
        ]
      )

      leaving: way = (
        ^keeping: 10 way: way for: [:value | ^value]
      )

      public run: way = (
        | answer |
        filled:: 0.
        log:: 0.
        answer:: [leaving: way] on: Error do: [:error | error return: 3].
        1 to: filled do: [:index |
          note: (kept at: index) value.
          note: (kept at: index) value
        ].
        ^log * 1000 + answer
      )
    ) : ()
"};

/// The first variable of a body of `KEPT_BY_REFERENCE`, its `count`.
fn count_of(code: &crate::bytecode::CompiledCode) -> u16 {
    code.argument_count + crate::bytecode::HEADER_REGISTERS
}

/// Each scope on the stack that runs the method `selector`.
fn scopes_of<'gc>(mutator: &mut Mutator<'gc>, selector: &str) -> Vec<ScopeCursor<'gc>> {
    let mut scopes = super::held::scopes_running(mutator);
    scopes.retain(|scope| runs_method(&mutator.heap, *scope, selector));
    scopes
}

/// A subject of `KEPT_BY_REFERENCE` that only interprets, and one warm in the
/// tier given.
fn by_reference(lowering: Lowering, optimizes: bool) -> [Subject; 2] {
    let mut interpreted = Subject::new(KEPT_BY_REFERENCE, lowering, false);
    interpreted.interpreter.set_jit_enabled(false);
    let mut subject = Subject::new(KEPT_BY_REFERENCE, lowering, optimizes);
    let warm = interpreted.send("run:", 0).answer;
    subject.warm("run:", 0, warm);
    [interpreted, subject]
}

crate::for_each_lowering! {
    /// An activation that an unwind passed keeps the registers a block names by
    /// reference, for an `ensure:` block of the same unwind that runs the block
    /// and for whoever runs it later, each finding what the one before left.
    // spec: vm.activation.divorce-on-pop
    // spec: vm.activation.outer-reach
    // spec: semantics.block.closure
    fn a_passed_frame_keeps_the_registers_a_block_names(lowering) {
        for optimizes in [false, true] {
            for way in [1, 2] {
                let [mut interpreted, mut subject] = by_reference(lowering, optimizes);
                let expected = interpreted.send("run:", way).answer;
                for _ in 0..3 {
                    let ran = subject.send("run:", way);
                    assert_eq!(ran.answer, expected, "{way}, {optimizes}");
                    if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                        let passed = ran.after.frames_passed - ran.before.frames_passed;
                        assert!(passed > 10, "{way}, {optimizes}: {passed}");
                    }
                }
                let index = subject.interpreter.stash(crate::Value::small_integer(5));
                let block = subject
                    .interpreter
                    .send(&subject.instance, Symbol::intern("keptAt:"), &[index])
                    .unwrap_or_else(|_| panic!("`keptAt:` answers"));
                subject.interpreter.enter(|mutator| {
                    let block = mutator.fetch(&block).as_object().expect("a block");
                    let home = mutator.heap.closure_captured_frame(block).expect("its home");
                    assert!(mutator.heap.frame_registers_kept(home), "{way}, {optimizes}");
                });
            }
        }
    }
}

crate::for_each_lowering! {
    /// What was written from above into a register of an activation is what a
    /// block naming it finds after an unwind passed the activation, whose code
    /// had an object of its own made already.
    // spec: vm.activation.registers-apart
    // spec: vm.activation.divorce-on-pop
    fn a_register_written_in_a_passed_frame_is_what_its_block_finds(lowering) {
        searching_each_way(|| {
            for optimizes in [false, true] {
                let [interpreted, subject] = by_reference(lowering, optimizes);
                let [(unwritten, expected), (_, said)] = [interpreted, subject].map(|mut subject| {
                    subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                    let unwritten = subject.send("run:", 2).answer;
                    subject.interpreter.enter(|mutator| {
                        mutator.jit.before_search = Some(|mutator| {
                            for scope in scopes_of(mutator, "keeping:way:for:") {
                                let count = count_of(&scope.code(&mutator.heap));
                                let written = crate::Value::small_integer(700);
                                set_register(mutator, scope, count, written);
                            }
                        });
                    });
                    let answer = subject.send("run:", 2).answer;
                    subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                    (unwritten, answer)
                });
                assert_ne!(unwritten, expected);
                assert_eq!(said, expected, "{optimizes}");
            }
        });
    }
}

crate::for_each_lowering! {
    /// An activation shown while its code holds a block it never made, which
    /// names a register of it, keeps that register past the unwind that passes
    /// it, as the interpreter's, which made the block.
    // spec: vm.activation.divorce-on-pop
    // spec: vm.machine.leaving-frames
    fn a_shown_home_of_an_unmade_block_keeps_what_the_block_names(lowering) {
        searching_each_way(|| {
            for optimizes in [false, true] {
                let [expected, said] = by_reference(lowering, optimizes).map(|mut subject| {
                    subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                    SHOWN.take();
                    subject.interpreter.enter(|mutator| {
                        mutator.jit.before_search = Some(|mutator| {
                            for scope in scopes_of(mutator, "taking:way:for:") {
                                let frame = reified(mutator, scope);
                                let object = mutator.new_activation_object(frame);
                                let object = mutator.stash(crate::Value::object(object));
                                let shown = (String::new(), true, object);
                                SHOWN.with_borrow_mut(|all| all.push(shown));
                            }
                        });
                    });
                    subject.send("run:", 2);
                    subject.interpreter.enter(|mutator| {
                        mutator.jit.before_search = None;
                        let count = |(_, _, object): (String, bool, Root)| {
                            let object = mutator.fetch(&object).as_object().expect("an activation");
                            let frame = mutator.heap.object_frame(object).expect("a frame object");
                            let code = mutator.heap.frame_code(frame).expect("its code");
                            assert!(mutator.heap.frame_registers_kept(frame), "{optimizes}");
                            mutator.heap.frame_held(frame, count_of(&code))?.as_small_integer()
                        };
                        SHOWN.take().into_iter().map(count).collect::<Vec<_>>()
                    })
                });
                // Each is shown at both searches of the one signal.
                assert!(expected.len() >= 10, "{expected:?}");
                assert_eq!(said, expected, "{optimizes}");
            }
        });
    }
}

thread_local! {
    /// Where the stack's top stood at each search for a handler.
    static TOPS: RefCell<Vec<StackPosition>> = const { RefCell::new(Vec::new()) };
}

/// Runs each way out of `KEPT_BY_BLOCKS` that unwinds, its `ensure:` blocks
/// signalling too, and answers what each answered and where the stack's top stood
/// at each search, those within an `ensure:` block among them, and how many
/// frames were passed. `ensure:` is interpreted, so that a whole stretch lies on
/// it and its block is the next pushed at the top, on no slots.
fn tops_at_searches(
    lowering: Lowering,
    optimizes: bool,
    mode: Option<StressMode>,
) -> (Vec<i64>, Vec<StackPosition>, u64) {
    let signals = "self collect. [Error new signal] on: Error do: [:error | error return: 1].";
    let source = KEPT_BY_BLOCKS.replace("self collect.", signals);
    let mut subject = Subject::new(&source, lowering, optimizes);
    subject.interpreter.enter(|mutator| {
        let class = mutator.builtin_class(BuiltinClass::Closure);
        let class = mutator.stash(crate::Value::object(class));
        let ensure = Symbol::intern("ensure:");
        let code = method_code(mutator, &class, MethodSide::Instance, ensure);
        code.expect("the method").jit.refuse();
    });
    let warm = subject.send("run:", 1).answer;
    subject.warm("run:", 1, warm);
    if let Some(mode) = mode {
        subject.interpreter.set_stress(mode, true);
    }
    TOPS.take();
    let before = subject.interpreter.jit_statistics().frames_passed;
    subject.interpreter.enter(|mutator| {
        mutator.jit.before_search = Some(|mutator| {
            let top = mutator.heap.activation_stack_top();
            TOPS.with_borrow_mut(|all| all.push(top));
        });
    });
    let answers = [2, 3, 4, 5].map(|how| subject.send("run:", how).answer);
    subject
        .interpreter
        .enter(|mutator| mutator.jit.before_search = None);
    let passed = subject.interpreter.jit_statistics().frames_passed - before;
    (answers.to_vec(), TOPS.take(), passed)
}

crate::for_each_lowering! {
    /// An unwind past a whole stretch leaves the stack's top where it stood when
    /// the stretch was entered, though the caller word of the frame above it
    /// cannot say how far down that lies.
    // spec: vm.activation.top-at-window-end
    // spec: vm.machine.standing-frames
    fn a_stretch_passed_whole_gives_its_stack_back_however_far_it_reaches(lowering) {
        for mode in [None, Some(StressMode::InterpretCallees), Some(StressMode::LeaveCallers)] {
            for optimizes in [false, true] {
                let run = || tops_at_searches(lowering, optimizes, mode);
                let (answers, tops, _) = run();
                let (near, nearer, passed) = crate::heap::with_longest_distance(50, run);
                assert_eq!(near, answers, "{mode:?}, {optimizes}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                assert!(passed > 20 && tops.len() > 20, "{mode:?}, {optimizes}: {passed}");
                assert_eq!(nearer, tops, "{mode:?}, {optimizes}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// What a reader had an object made of while it stood, each scope its code
    /// inlined among them, says after the unwind what the interpreter's says:
    /// that it is over, where it stood when the unwind passed it, and what it
    /// holds where it was to keep its registers.
    // spec: vm.activation.divorce-on-pop
    // spec: vm.machine.leaving-frames
    fn a_passed_scope_that_was_shown_ends_as_the_interpreters_does(lowering) {
        for retains in [false, true] {
            for optimizes in [false, true] {
                let mut interpreted = Subject::new(KEPT_BY_BLOCKS, lowering, false);
                // Only under one are registers kept that no block names.
                let _debuggers = retains.then(|| attach_unattended(&mut interpreted.interpreter));
                interpreted.interpreter.set_stress(StressMode::SuspendFrames, false);
                interpreted.interpreter.set_jit_enabled(false);
                let mut subject = Subject::new(KEPT_BY_BLOCKS, lowering, optimizes);
                let _debugger = retains.then(|| attach_unattended(&mut subject.interpreter));
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                let warm = interpreted.send("run:", 1).answer;
                subject.warm("run:", 1, warm);
                INLINED.set(0);
                for how in [2, 3, 5, 1] {
                    let expected = shown_by(&mut interpreted, how, retains);
                    assert!(expected.1.len() > 30, "{expected:?}");
                    let passed = expected.1.iter().filter(|over| over.passed).count();
                    assert!(how == 1 || passed > 30, "{how}: {passed} of {}", expected.1.len());
                    let said = shown_by(&mut subject, how, retains);
                    let context = format!("{retains}, {optimizes}, {how}");
                    assert_eq!(said.0, expected.0, "{context}");
                    assert_over_alike(&said.1, &expected.1, &context);
                }
                if optimizes && lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                    assert!(INLINED.get() > 20, "{retains}: {}", INLINED.get());
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// A step that an unwind takes past activations with an object and without
    /// goes on where it does above the interpreter's: the debugger hears of each
    /// popped, none passed in silence, and one only attached changes nothing.
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn a_step_follows_an_unwind_past_frames_with_objects(lowering) {
        use AtStop::GoesOn;
        let step_over = || Command::StepOver;
        let step_out = || Command::StepOut;
        let scripts: [&[AtStop]; 3] = [
            &[],
            &[GoesOn(step_over), GoesOn(step_over), GoesOn(step_over)],
            &[GoesOn(step_out), GoesOn(step_out), GoesOn(step_over)],
        ];
        for leaves_by in ["Error new signal", "leave value: 41"] {
            let raises = "how = 5 ifTrue: [Error new signal]";
            let source = KEPT_BY_BLOCKS.replace(raises, &format!("how = 5 ifTrue: [{leaves_by}]"));
            let stops_at = (source.as_str(), "how = 5 ifTrue: [");
            for optimizes in [false, true] {
                for script in scripts {
                    let mut interpreted = Subject::new(&source, lowering, false);
                    interpreted.interpreter.set_jit_enabled(false);
                    let warm = interpreted.send("run:", 1).answer;
                    let (expected, answered) = stopped_at(interpreted, stops_at, script);
                    let mut subject = Subject::new(&source, lowering, optimizes);
                    subject.warm("run:", 1, warm);
                    let (heard, ran) = stopped_at(subject, stops_at, script);
                    assert_eq!(heard, expected, "{leaves_by}, {script:?}, {optimizes}");
                    assert_eq!(ran.answer, answered.answer, "{leaves_by}, {script:?}, {optimizes}");
                }
            }
        }
    }
}
