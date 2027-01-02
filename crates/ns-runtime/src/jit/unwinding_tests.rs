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
    /// An unwind rebuilds the frames it goes on in, and however many it passes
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
        // The one way out without a search, which shows them.
        let leaves = "how = 4 ifTrue: [leave value: 41]";
        assert!(KEPT_BY_BLOCKS.contains(leaves));
        let signals = "how = 4 ifTrue: [[Error new signal] on: Error do: [:error | 1]. leave value: 41]";
        let source = KEPT_BY_BLOCKS.replace(leaves, signals);
        for retains in [false, true] {
            for optimizes in [false, true] {
                let mut interpreted = Subject::new(&source, lowering, false);
                // Only under one are registers kept that no block names.
                let _debuggers = retains.then(|| attach_unattended(&mut interpreted.interpreter));
                interpreted.interpreter.set_stress(StressMode::SuspendFrames, false);
                interpreted.interpreter.set_jit_enabled(false);
                let mut subject = Subject::new(&source, lowering, optimizes);
                let _debugger = retains.then(|| attach_unattended(&mut subject.interpreter));
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                let warm = interpreted.send("run:", 1).answer;
                subject.warm("run:", 1, warm);
                INLINED.set(0);
                for how in [2, 3, 4, 5, 1] {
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

/// `run:` has an unwind end in a frame's own body, in the way the last digit of
/// its argument says: 1 in `home:`, by a `^` out of a block it made, and in an
/// `on:do:` by 2 a `return:`, 3 a handler that falls through and 4 another `^` out
/// of a block of `home:`, past an `on:do:`; 5 resumes the signal instead. Three
/// calls above `home:` lies an `ensure:`, whose block does on its way what the
/// digits before say: 1 handles a signal of its own, 2 returns to `home:` itself,
/// 3 returns to `lowest:`, below all of them, 4 has both generations collected, 5
/// installs an edit of the class of an object in use, 6 forwards that object, 7
/// signals to the handler the unwind may be on its way to and 8 returns to a home
/// of its own above, past another `ensure:`.
///
/// `home:` has a variable that a fallback block the module keeps counts up, and so
/// names by reference, which `run:` runs twice once all is over. The answer sums
/// all of it in order.
const ENDS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        mirror ::= nil.
        keeper = Keeper new.
        kept ::= nil.
        lower ::= nil.
        held ::= nil.
        log ::= 0.
        between ::= 0.
      |
    ) (
      class Resumable = Exception new () ()

      class Keeper = Object new () (
        public ifTrue: block = (
          keep: block.
          ^self
        )
      )

      class Held number: count = Object new (
        | public number ::= count. |
      ) ()

      public take: handed = (
        mirror:: handed.
        ^0
      )

      keep: block = (
        kept:: block.
        ^block
      )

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

      install = (
        | builder |
        builder:: (ClassMirror reflecting: Held) mixin declaration asBuilder.
        builder header source: 'class Held number: count = Object new (| public more ::= 9. public number ::= count. |)'.
        builder install.
        ^0
      )

      forward = (
        mirror
          elementsOf: {held}
          forwardIdentityToElementsOf: {Held number: 5}
          ifFail: [self note: 77].
        ^0
      )

      away = (
        [[^21] value] ensure: [self note: 22].
        ^0
      )

      onTheWay: leave = (
        | what = between. |
        between:: 0.
        self note: 80 + what.
        what = 1 ifTrue: [self note: ([Error new signal. 0] on: Error do: [:error | error return: 3])].
        what = 2 ifTrue: [leave value: 50].
        what = 3 ifTrue: [lower value: 60].
        what = 4 ifTrue: [self collect].
        what = 5 ifTrue: [self install. self collect].
        what = 6 ifTrue: [self forward].
        what = 7 ifTrue: [Error new signal].
        what = 8 ifTrue: [self note: self away].
        ^what
      )

      leaves: way for: leave = (
        way = 1 ifTrue: [leave value: 40].
        way = 4 ifTrue: [leave value: 44].
        way = 5 ifTrue: [^(Resumable new signal) + (Resumable new signal)].
        ^Error new signal
      )

      pass: depth way: way for: leave = (
        depth = 0 ifTrue: [^self leaves: way for: leave].
        depth = 2 ifTrue: [^[self pass: 1 way: way for: leave] ensure: [self onTheWay: leave]].
        ^(self pass: depth - 1 way: way for: leave) + 1
      )

      handle: way for: leave = (
        ^([self pass: 3 way: way for: leave] on: Error do: [:error |
          self note: 90.
          way = 3 ifTrue: [41] ifFalse: [error return: 42]
        ]) + 1000
      )

      public home: way = (
        | count ::= 10. answer |
        keeper ifTrue: [count:: count + 1. count].
        count:: count + held number.
        answer:: way = 1
          ifTrue: [self pass: 3 way: way for: [:value | ^value]]
          ifFalse: [self handle: way for: [:value | ^value]].
        count:: count + 100.
        ^answer + held number
      )

      resumed: way = (
        ^[self home: way] on: Resumable do: [:signalled | signalled resume: 4]
      )

      lowest: way = (
        lower:: [:value | ^value].
        ^([self resumed: way] on: Error do: [:error | self note: 95. error return: 70]) + 10000
      )

      public run: what = (
        | answer |
        log:: what.
        between:: what // 10.
        held:: Held number: 3.
        answer:: self lowest: what \\\\ 10.
        self note: kept value.
        self note: kept value.
        self note: held number.
        ^log * 100000 + answer
      )
    ) : ()
"};

/// Each argument of `run:` of `ENDS`.
fn every_end() -> impl Iterator<Item = i64> {
    (0..9).flat_map(|between| (1..6).map(move |way| between * 10 + way))
}

/// A subject of `ENDS`, which forwards by the mirror.
fn ending(lowering: Lowering, optimizes: bool) -> Subject {
    let mut subject = Subject::new(ENDS, lowering, optimizes);
    let mirror = subject.interpreter.enter(|mutator| {
        let mirror = mutator.vm_mirror();
        mutator.stash(mirror)
    });
    let taken = subject
        .interpreter
        .send(&subject.instance, Symbol::intern("take:"), &[mirror]);
    taken.unwrap_or_else(|_| panic!("`take:` answers"));
    subject
}

crate::for_each_lowering! {
    /// An unwind ends in a frame's own body as the interpreter's does, whatever an
    /// `ensure:` block on its way did: the value goes to what called the frame,
    /// each block runs once and in order, and a block that names a register of it
    /// finds there what it held; under each mode that moves, frees or suspends
    /// what it names, and with a debugger attached.
    // spec: runtime.unwind
    // spec: vm.machine.standing-frames
    // spec: vm.activation.divorce-on-pop
    // spec: vm.activation.unwind-target-is-frame
    fn an_unwind_ends_in_a_frame_as_the_interpreters_does(lowering) {
        let mut interpreted = ending(lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected: Vec<(i64, i64)> = every_end()
            .map(|what| (what, interpreted.send("run:", what).answer))
            .collect();
        let modes = [
            None,
            Some(StressMode::CollectNursery),
            Some(StressMode::CollectHeap),
            Some(StressMode::MoveObjects),
            Some(StressMode::CompactCode),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
            Some(StressMode::SuspendFrames),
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
            let mut subject = ending(lowering, optimizes);
            let _debugger = attaches.then(|| attach_unattended(&mut subject.interpreter));
            subject.warm("run:", 5, expected[4].1);
            if let Some(mode) = mode {
                subject.interpreter.set_stress(mode, true);
            }
            for (what, answer) in &expected {
                let ran = subject.send("run:", *what);
                assert_eq!(ran.answer, *answer, "{mode:?}, {optimizes}, {attaches}, {what}");
            }
            assert!(holds_nothing(&mut subject));
        }
    }
}

crate::for_each_lowering! {
    /// A run of the host's that an unwind ends at the frame of is over with the
    /// unwind's value.
    // spec: runtime.unwind
    // spec: vm.activation.run-balanced
    fn a_hosts_run_ends_with_an_unwinds_value(lowering) {
        for optimizes in [false, true] {
            let mut subject = ending(lowering, optimizes);
            let warm = subject.send("run:", 5).answer;
            subject.warm("run:", 5, warm);
            for _ in 0..3 {
                for (way, answer) in [(1, 40), (2, 1045), (3, 1044), (4, 44)] {
                    assert_eq!(subject.send("home:", way).answer, answer, "{way}, {optimizes}");
                }
            }
            assert!(holds_nothing(&mut subject));
        }
    }
}

/// `near:`, `falls:` and `resumes:` signal as often as they say, to a handler that
/// returns, falls through or resumes, and `leaves:` returns out of a block past an
/// `ensure:`; each from `deep` calls above, and each ends in a method that loops,
/// which is inlined nowhere.
const ENDS_ALONE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | deep ::= 0. ran ::= 0. |
    ) (
      class Notice = Exception new () ()

      public setDeep: depth = (
        deep:: depth.
        ^depth
      )

      down: depth = (
        depth = 0 ifTrue: [^Notice new signal].
        ^(down: depth - 1) + 0
      )

      leave: depth by: block = (
        depth = 0 ifTrue: [^block value: 1].
        ^(leave: depth - 1 by: block) + 0
      )

      left = (
        1 to: 2 do: [:each | [leave: deep by: [:value | ^value]] ensure: [ran:: ran + 1]].
        ^0
      )

      public returns: count = (
        | sum ::= 0. |
        1 to: count do: [:each | sum:: sum + ([down: deep. 0] on: Notice do: [:notice | notice return: 1])].
        ^sum
      )

      public falls: count = (
        | sum ::= 0. |
        1 to: count do: [:each | sum:: sum + ([down: deep. 0] on: Notice do: [:notice | 1])].
        ^sum
      )

      public resumes: count = (
        | sum ::= 0. |
        1 to: count do: [:each | sum:: sum + ([down: deep] on: Notice do: [:notice | notice resume: 1])].
        ^sum
      )

      public leaves: count = (
        | sum ::= 0. |
        1 to: count do: [:each | sum:: sum + left].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An unwind that ends with a value in a frame's own body rebuilds neither
    /// that frame nor any other but one with a block to run, which a handler's
    /// `return:` and `resume:` have one of, the kernel's `ensure:` around the
    /// handler, and pops one frame more for each it passes more.
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn an_unwind_rebuilds_no_frame_it_ends_in(lowering) {
        let blocks = [("returns:", 1), ("falls:", 0), ("resumes:", 1), ("leaves:", 1)];
        let tiers = [false, true].into_iter();
        for (optimizes, (selector, blocks)) in tiers.flat_map(|tier| blocks.map(|one| (tier, one))) {
            let mut subject = Subject::new(ENDS_ALONE, lowering, optimizes);
            subject.warm(selector, TURNS, TURNS);
            let counts = [20, 40, 80].map(|deep| {
                subject.send("setDeep:", deep);
                subject.send(selector, TURNS);
                let ran = subject.send(selector, TURNS);
                assert_eq!(ran.answer, TURNS, "{selector}, {optimizes}");
                let peeled = ran.after.frames_peeled - ran.before.frames_peeled;
                let passed = ran.after.frames_passed - ran.before.frames_passed;
                (peeled, passed)
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let turns = TURNS.unsigned_abs();
            let [(_, few), (_, more), (_, most)] = counts;
            assert!(counts.iter().all(|(peeled, _)| *peeled == blocks * turns), "{selector}, {optimizes}: {counts:?}");
            assert_eq!(most - more, 2 * (more - few), "{selector}, {optimizes}: {counts:?}");
            let passes = match selector {
                // What is resumed is the signal, above all of them.
                "resumes:" => 0,
                // `leave:by:` inlines itself once: two calls are one frame.
                "leaves:" if optimizes => 10 * turns,
                _ => 20 * turns,
            };
            assert_eq!(more - few, passes, "{selector}, {optimizes}: {counts:?}");
        }
    }
}

thread_local! {
    /// The body whose code `free_the_target` is to free.
    static TO_FREE: RefCell<Option<std::rc::Weak<crate::bytecode::CompiledCode>>> =
        const { RefCell::new(None) };
}

crate::for_each_lowering! {
    /// The code of the frame an unwind ends in, and of what called it, freed
    /// meanwhile as a breakpoint's patch frees it, changes nothing.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    // spec: vm.machine.stale-copies-freed
    fn an_unwind_ends_in_a_frame_whose_code_was_freed(lowering) {
        for optimizes in [false, true] {
            for freed in ["home:", "resumed:", "lowest:", "handle:for:"] {
                // `1` has the block on the way search for a handler.
                for what in [11, 12, 13, 14] {
                    let mut interpreted = ending(lowering, false);
                    interpreted.interpreter.set_jit_enabled(false);
                    let expected = interpreted.send("run:", what).answer;
                    let mut subject = ending(lowering, optimizes);
                    let warm = interpreted.send("run:", 5).answer;
                    subject.warm("run:", 5, warm);
                    let class = &subject.class;
                    subject.interpreter.enter(|mutator| {
                        let selector = Symbol::intern(freed);
                        let code = method_code(mutator, class, MethodSide::Instance, selector);
                        TO_FREE.replace(code.as_ref().map(std::rc::Rc::downgrade));
                        mutator.jit.before_search = Some(|mutator| {
                            if let Some(code) = TO_FREE.take().and_then(|code| code.upgrade()) {
                                crate::jit::free_for_patch(mutator, &code);
                                crate::jit::give_up_for_patches(mutator, &[code]);
                                mutator.reclaim_unlinked();
                            }
                        });
                    });
                    let answer = subject.send("run:", what).answer;
                    assert!(TO_FREE.take().is_none(), "{freed}, {what}");
                    subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                    assert_eq!(answer, expected, "{freed}, {what}, {optimizes}");
                }
            }
        }
    }
}

thread_local! {
    /// The object of `handle:for:`.
    static HOLDER: RefCell<Option<Root>> = const { RefCell::new(None) };
    /// How often nothing was found above it, and how often a scope was.
    static ABOVE: std::cell::Cell<[u32; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// With the caller of `topmost`, the frame on top of the stack, read first, by
/// its record, and so numbered before it: a walk of the whole stack begins at
/// `topmost` nevertheless, and that is what lies above its caller.
fn asks_from_below<'gc>(mutator: &mut Mutator<'gc>, topmost: crate::heap::FrameReference<'gc>) {
    use super::held::{forget_what_was_read, make_readable, read_all, scope_above, sender};
    let begun = read_all(mutator).expect("a frame stands");
    assert!(begun.is_scope_of(&mutator.heap, topmost));
    let caller = sender(mutator, begun).expect("the topmost frame was called");
    let caller = reified(mutator, caller);
    let place = (mutator.heap.physical_frame_of_frame(caller)).expect("the caller stands");
    for whole_stack in [true, false] {
        forget_what_was_read(mutator);
        make_readable(mutator, place, false);
        let found = if whole_stack {
            read_all(mutator)
        } else {
            scope_above(mutator, caller)
        };
        let found = found.expect("the topmost frame lies above its caller");
        assert!(found.is_scope_of(&mutator.heap, topmost), "{whole_stack}");
    }
}

crate::for_each_lowering! {
    /// Of compiled frames left on top of the stack, the depth limit's reserve
    /// finds above one the scope it called, and above the topmost, in which an
    /// unwind just ended, nothing: not the frame popped, whose words say nothing,
    /// and not by the header of one of optimized code, which has none.
    // spec: vm.activation.depth-reserve-held-by-frame
    // spec: vm.machine.standing-frames
    fn what_lies_above_a_frame_is_asked_of_those_that_stand(lowering) {
        for optimizes in [false, true] {
            let mut subject = ending(lowering, optimizes);
            let expected = subject.send("run:", 2).answer;
            subject.warm("run:", 2, expected);
            ABOVE.set([0; 2]);
            subject.interpreter.enter(|mutator| {
                mutator.jit.before_search = Some(|mutator| {
                    // One that was suspended stands nowhere.
                    let Some(holder) = scopes_of(mutator, "handle:for:").first().copied() else {
                        return;
                    };
                    let holder = reified(mutator, holder);
                    let holder = mutator.new_activation_object(holder);
                    let holder = mutator.stash(crate::Value::object(holder));
                    HOLDER.replace(Some(holder));
                });
                mutator.jit.before_resumption = Some(|mutator| {
                    let Some(holder) = HOLDER.take() else {
                        return;
                    };
                    let object = mutator.fetch(&holder).as_object().expect("an activation");
                    let frame = mutator.heap.object_frame(object).expect("a frame object");
                    // The interpreter goes back into code by it as well, from a frame
                    // of its own on top.
                    let place = mutator.heap.physical_frame_of_frame(frame);
                    if place.is_some() && place != mutator.heap.innermost_frame() {
                        let found = crate::jit::held::with_those_on_top(mutator, |mutator| {
                            let above = crate::jit::held::scope_above(mutator, frame);
                            if let Some(above) = above {
                                crate::jit::held::read_all(mutator);
                                let below = above
                                    .below(&mutator.heap)
                                    .expect("the frame asked about lies below the one found");
                                assert!(below.is_scope_of(&mutator.heap, frame));
                            } else {
                                asks_from_below(mutator, frame);
                            }
                            above.is_some()
                        });
                        let mut counts = ABOVE.get();
                        counts[usize::from(found)] += 1;
                        ABOVE.set(counts);
                    }
                    HOLDER.replace(Some(holder));
                });
            });
            assert_eq!(subject.send("run:", 2).answer, expected);
            subject.interpreter.enter(|mutator| {
                mutator.jit.before_search = None;
                mutator.jit.before_resumption = None;
            });
            HOLDER.take();
            if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                let [nothing, something] = ABOVE.get();
                assert!(nothing == 1 && something > 0, "{optimizes}: {nothing} {something}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// A debugger that stops in an `ensure:` block of an unwind, steps on from
    /// there or writes a variable of the frame the unwind ends in, hears and
    /// changes what it does above the interpreter's frames.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.written-frame-goes-on-interpreted
    // spec: runtime.unwind
    fn a_debugger_stopped_during_an_unwind_sees_it_end(lowering) {
        use AtStop::{GoesOn, Sets};
        let step_over = || Command::StepOver;
        let step_out = || Command::StepOut;
        for way in [1, 2, 3, 4] {
            // `stopped_at` sends 5, by which nothing is unwound.
            let sent = "self lowest: what \\\\ 10";
            assert!(ENDS.contains(sent));
            let source = ENDS.replace(sent, &format!("self lowest: {way}"));
            let stops_at = (source.as_str(), "self note: 80 + what");
            // `home:` stands below the block, `onTheWay:`, `ensure:`, two of
            // `pass:` and, where a handler is, three more.
            let home = if way == 1 { 5 } else { 8 };
            // The reference lowering has a frame for each block of an `ifTrue:`.
            let home = home + if lowering == Lowering::Reference { 2 } else { 0 };
            let scripts: [&[AtStop]; 4] = [
                &[],
                &[GoesOn(step_over); 12],
                &[GoesOn(step_out); 4],
                &[Sets(home, "count", "500")],
            ];
            for optimizes in [false, true] {
                let mut rebuilt = Vec::new();
                for script in scripts {
                    let mut interpreted = Subject::new(&source, lowering, false);
                    interpreted.interpreter.set_jit_enabled(false);
                    let warm = interpreted.send("run:", 5).answer;
                    let (expected, answered) = stopped_at(interpreted, stops_at, script);
                    let mut subject = Subject::new(&source, lowering, optimizes);
                    subject.warm("run:", 5, warm);
                    let writes = matches!(script, [Sets(..)]);
                    assert!(!writes || expected.contains(&"count".to_owned()), "{expected:?}");
                    let (heard, ran) = stopped_at(subject, stops_at, script);
                    assert_eq!(heard, expected, "{way}, {script:?}, {optimizes}");
                    assert_eq!(ran.answer, answered.answer, "{way}, {script:?}, {optimizes}");
                    rebuilt.push(ran.after.frames_peeled - ran.before.frames_peeled);
                }
                // The one written is the one a `^` ends in.
                if way == 1 && lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                    assert!(rebuilt[3] > rebuilt[0], "{rebuilt:?}, {optimizes}");
                }
            }
        }
    }
}

/// `outer:` inlines `inner:`, whose activation a row called far above it, past an
/// `ensure:`, has return a value: no block names that activation, or its method
/// would be inlined nowhere. All that stands far above the frame the host's send
/// pushed, which is rebuilt whatever it inlined.
const ENDS_INLINED: &str = indoc! {"
    class Subject usingPlatform: platform vmMirror: theMirror = Object new (
      |
        private vmMirror = theMirror.
        ran ::= 0.
      |
    ) (
      ends: value = (
        | current |
        current:: vmMirror currentActivation: self ifFail: [nil].
        [(vmMirror activationMethodName: current ifFail: ['']) asString = 'Subject>>inner:'] whileFalse: [
          current isNil ifTrue: [^-1].
          current:: vmMirror activationSender: current ifFail: [nil].
        ].
        vmMirror activation: current returnValue: value ifFail: [ran:: 1000].
        ^0
      )

      through: depth with: value = (
        depth = 0 ifTrue: [^self ends: value].
        depth = 2 ifTrue: [^[self through: 1 with: value] ensure: [ran:: ran + 1]].
        ^(self through: depth - 1 with: value) + 100
      )

      inner: value = (
        self through: 4 with: value.
        ^0
      )

      outer: value = (
        | answer |
        answer:: self inner: value.
        ^answer + 1000 + value
      )

      sum: turns below: depth = (
        | sum ::= 0. |
        depth = 0 ifFalse: [^self sum: turns below: depth - 1].
        1 to: turns do: [:turn | sum:: sum + (self outer: turn)].
        ^sum * 100 + ran
      )

      public run: turns = (
        ran:: 0.
        ^self sum: turns below: 30
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An unwind that ends in a scope a larger frame's code inlined goes on in
    /// the middle of that frame, which is rebuilt for it: the value reaches the
    /// scope's own caller, and no other scope of the frame is left.
    // spec: vm.machine.standing-frames
    // spec: runtime.unwind
    fn an_unwind_that_ends_in_an_inlined_scope_goes_on_in_its_caller(lowering) {
        let mut interpreted = Subject::on_the_mirror(ENDS_INLINED, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected = interpreted.send("run:", TURNS).answer;
        for optimizes in [false, true] {
            let mut subject = Subject::on_the_mirror(ENDS_INLINED, lowering, optimizes);
            subject.warm("run:", TURNS, expected);
            let ran = subject.send("run:", TURNS);
            assert_eq!(ran.answer, expected, "{optimizes}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            // The `ensure:` is rebuilt in either tier.
            let peeled = ran.after.frames_peeled - ran.before.frames_peeled;
            let turns = TURNS.unsigned_abs();
            assert_eq!(peeled, if optimizes { 2 } else { 1 } * turns);
        }
    }
}

/// `run:` makes an object whose initializer runs a block that returns out of it
/// past an `ensure:`.
const ENDS_IN_AN_INITIALIZER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | ran ::= 0. |
    ) (
      class Made leaves: leaves = Object new (
        | public made ::= leaves ifTrue: [past: [^7]] ifFalse: [past: [3]]. |
      ) ()

      past: block = (
        ^[block value] ensure: [ran:: ran + 1]
      )

      make: leaves = (
        ^(Made leaves: leaves) made
      )

      public run: what = (
        | answer |
        what = 2 ifTrue: [^ran].
        answer:: self make: what = 1.
        ^answer
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An unwind does not end in a compiled initializer either, which catches no
    /// return: it goes past it and leaves the run, as the interpreter's does.
    // spec: semantics.block.non-local-return
    // spec: vm.machine.standing-frames
    fn an_unwind_does_not_end_in_a_compiled_initializer(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(ENDS_IN_AN_INITIALIZER, lowering, optimizes);
            subject.warm("run:", 0, 3);
            let before = subject.send("run:", 2).answer;
            let argument = subject.interpreter.stash(crate::Value::small_integer(1));
            let left = subject
                .interpreter
                .send(&subject.instance, Symbol::intern("run:"), &[argument]);
            assert!(left.is_err(), "{optimizes}");
            assert_eq!(subject.send("run:", 2).answer, before + 1, "{optimizes}");
        }
    }
}

thread_local! {
    /// How deep the stack was counted at each search for a handler.
    static DEPTHS: RefCell<std::collections::BTreeSet<usize>> =
        const { RefCell::new(std::collections::BTreeSet::new()) };
}

crate::for_each_lowering! {
    /// The frame an unwind ends in counts in the depth no more, as no other it
    /// popped does: a loop of signals begins each as deep as the first.
    // spec: runtime.depth-limit
    // spec: vm.machine.standing-frames
    fn an_unwind_takes_the_frame_it_ends_in_off_the_depth(lowering) {
        for optimizes in [false, true] {
            for selector in ["returns:", "falls:", "resumes:"] {
                let mut subject = Subject::new(ENDS_ALONE, lowering, optimizes);
                subject.warm(selector, TURNS, TURNS);
                let depths = [1, TURNS].map(|turns| {
                    DEPTHS.take();
                    subject.interpreter.enter(|mutator| {
                        mutator.jit.before_search = Some(|mutator| {
                            let depth = mutator.heap.counted_depth();
                            DEPTHS.with_borrow_mut(|all| all.insert(depth));
                        });
                    });
                    assert_eq!(subject.send(selector, turns).answer, turns);
                    subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                    DEPTHS.take()
                });
                assert!(!depths[0].is_empty());
                assert_eq!(depths[1], depths[0], "{selector}, {optimizes}");
            }
        }
    }
}

/// `near:` has the depth limit's reserve taken for it, far down, by a message it
/// does not understand, which is resumed; what it calls then ends an unwind.
const NEAR_THE_LIMIT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | MessageNotUnderstood = platform kernel MessageNotUnderstood. |
    ) (
      quiet: way = (
        way = 1 ifTrue: [^[Error new signal. 0] on: Error do: [:error | 3]].
        ^[Error new signal. 0] on: Error do: [:error | error return: 4]
      )

      calls: way = (
        ^(quiet: way) + 10
      )

      near: way = (
        | value |
        value:: self missing.
        ^value + (calls: way) + (calls: way)
      )

      descend: depth = (
        depth = 0 ifTrue: [
          ^(([near: 1] on: MessageNotUnderstood do: [:error | error resume: 500]) * 1000) +
            ([near: 2] on: MessageNotUnderstood do: [:error | error resume: 500])
        ].
        ^descend: depth - 1
      )

      public run: depth = (
        ^descend: depth
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// The depth limit's reserve is asked for as an unwind ends, of compiled
    /// frames that stand on top of the stack with none of the interpreter's above.
    // spec: runtime.depth-limit
    // spec: vm.activation.depth-reserve-held-by-frame
    // spec: vm.machine.standing-frames
    fn the_reserve_is_asked_for_as_an_unwind_ends_near_the_limit(lowering) {
        let limit = i64::try_from(crate::interpreter::MAX_ACTIVATION_DEPTH).expect("it fits");
        for optimizes in [false, true] {
            let mut subject = Subject::new(NEAR_THE_LIMIT, lowering, optimizes);
            subject.warm("run:", 2, 526_528);
            for below in [300, 600, 900] {
                let ran = subject.send("run:", limit - below);
                assert_eq!(ran.answer, 526_528, "{below} {optimizes}");
            }
        }
    }
}
