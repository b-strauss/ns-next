//! Compiled frames that stand through a collection
//! (`docs/design/execution.md`, "Standing optimized frames"): which frames
//! stood, in which body and at what, read where only the crate can read it.

use crate::StressMode;
use indoc::indoc;

use super::Tier;
use super::optimizing::description::{DescribedPlace, Point, VirtualObject};
use super::standing::{AskedBy, READ, SPOILED, STOOD, Stood};
use crate::heap::ClassReference;
use crate::interpreter::inline_cache::MethodSide;
use crate::interpreter::{Mutator, method_code};
use crate::{HostResult, HostSignal, Interpreter, JitStatistics, Lowering, Root, Symbol};

pub(super) fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// Whether the environment turns a stress mode on, each of which changes
/// which code runs or which safepoints collect: a test then holds the
/// program's answer alone.
pub(super) fn a_stress_mode_is_on() -> bool {
    StressMode::any_is_on_in_environment()
}

/// A program and what its runs did.
pub(super) struct Subject {
    pub(super) lowering: Lowering,
    optimizes: bool,
    pub(super) interpreter: Interpreter,
    pub(super) class: Root,
    pub(super) instance: Root,
}

/// What a run answered, and what the JIT did meanwhile.
pub(super) struct Ran {
    pub(super) answer: i64,
    pub(super) before: JitStatistics,
    pub(super) after: JitStatistics,
    /// Each stretch that stood, its frames innermost first.
    pub(super) stood: Vec<Vec<Stood>>,
}

impl Ran {
    /// How many stretches with a frame of `tier` in `subject`'s method
    /// `selector` stood. Nothing left machine code by an exit but where the
    /// reference lowering's sends do, each of which its machine code leaves
    /// to the interpreter.
    pub(super) fn stood_in(&self, subject: &mut Subject, selector: &str, tier: Tier) -> usize {
        if subject.lowering == Lowering::Optimized {
            assert_eq!(self.after.exits, self.before.exits, "{:?}", self.after);
        }
        let code = subject.code(selector);
        let stood = self
            .stood
            .iter()
            .filter(|stretch| {
                stretch
                    .iter()
                    .any(|frame| frame.codes.contains(&code) && frame.tier == tier)
            })
            .count();
        let left = self.after.stands - self.before.stands;
        assert_eq!(left, self.stood.len() as u64, "each was described once");
        stood
    }
}

impl Subject {
    /// `source`'s, each body compiled at its first entry and, where
    /// `optimizes`, optimized once `warm` ran them for their feedback.
    pub(super) fn new(source: &str, lowering: Lowering, optimizes: bool) -> Subject {
        Subject::doctored(source, lowering, optimizes, |_, _| {})
    }

    /// `new` with the module's class handed to `doctor` before it is
    /// instantiated.
    pub(super) fn doctored(
        source: &str,
        lowering: Lowering,
        optimizes: bool,
        doctor: impl for<'gc> FnOnce(&mut Mutator<'gc>, ClassReference<'gc>),
    ) -> Subject {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = crate::SourceOrigin::File("test.ns".into());
        let resolved = crate::resolve(module, source.into(), origin)
            .unwrap_or_else(|_| panic!("the module resolves"));
        Subject::of_module(&resolved, lowering, optimizes, doctor, |interpreter| {
            ("usingPlatform:", vec![interpreter.platform()])
        })
    }

    /// `new` of a module whose sends to its `vmMirror`, which it is
    /// instantiated with, go to the mirror as the kernel's do: no program's
    /// module has any.
    pub(super) fn on_the_mirror(source: &str, lowering: Lowering, optimizes: bool) -> Subject {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = crate::SourceOrigin::File("test.ns".into());
        let resolved = crate::resolver::resolve_kernel(module, source.into(), origin)
            .unwrap_or_else(|_| panic!("the module resolves"));
        Subject::of_module(
            &resolved,
            lowering,
            optimizes,
            |_, _| {},
            |interpreter| {
                let mirror = interpreter.enter(|mutator| {
                    let mirror = mutator.vm_mirror();
                    mutator.stash(mirror)
                });
                (
                    "usingPlatform:vmMirror:",
                    vec![interpreter.platform(), mirror],
                )
            },
        )
    }

    /// `resolved`'s, its class handed to `doctor` and then sent what `factory`
    /// says.
    fn of_module(
        resolved: &crate::ResolvedModule,
        lowering: Lowering,
        optimizes: bool,
        doctor: impl for<'gc> FnOnce(&mut Mutator<'gc>, ClassReference<'gc>),
        factory: impl FnOnce(&mut Interpreter) -> (&'static str, Vec<Root>),
    ) -> Subject {
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        interpreter.set_stress(StressMode::ClearCaches, false);
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
        interpreter.set_jit_enabled(true);
        interpreter.set_stress(StressMode::CompileEarly, true);
        // Two mebibytes past what a collection left, so that every array of
        // that size asks for the next.
        interpreter.set_collection_floor(1 << 20);
        interpreter.set_optimization_budget(i64::MAX);
        let class = interpreter.load_module(resolved);
        interpreter.enter(|mutator| {
            let class = mutator.fetch(&class).as_object().expect("the class");
            doctor(mutator, class);
        });
        let (selector, arguments) = factory(&mut interpreter);
        let instance = expect_ok(
            interpreter.send(&class, Symbol::intern(selector), &arguments),
            selector,
        );
        Subject {
            lowering,
            optimizes,
            interpreter,
            class,
            instance,
        }
    }

    /// The id of the body of the method `selector`.
    pub(super) fn code(&mut self, selector: &str) -> crate::CodeId {
        let class = &self.class;
        let selector = Symbol::intern(selector);
        self.interpreter.enter(|mutator| {
            let code = method_code(mutator, class, MethodSide::Instance, selector);
            mutator.heap.code_id(&code.expect("the method"))
        })
    }

    pub(super) fn send(&mut self, selector: &str, count: i64) -> Ran {
        let argument = self.interpreter.stash(crate::Value::small_integer(count));
        STOOD.take();
        let before = self.interpreter.jit_statistics();
        let answer = expect_ok(
            self.interpreter
                .send(&self.instance, Symbol::intern(selector), &[argument]),
            selector,
        );
        let answer = self
            .interpreter
            .enter(|mutator| {
                let answer = mutator.fetch(&answer);
                (answer.as_small_integer()).ok_or_else(|| mutator.heap.describe(answer))
            })
            .unwrap_or_else(|answer| panic!("{selector} answers an integer, not {answer}"));
        Ran {
            answer,
            before,
            after: self.interpreter.jit_statistics(),
            stood: STOOD.take(),
        }
    }

    /// Sends `selector` with `count` until every body it runs has its
    /// feedback, and then its copy where the subject optimizes.
    pub(super) fn warm(&mut self, selector: &str, count: i64, expected: i64) {
        for round in 0..24 {
            if round == 8 && self.optimizes {
                self.interpreter.set_stress(StressMode::OptimizeEarly, true);
            }
            assert_eq!(self.send(selector, count).answer, expected);
        }
    }
}

/// `caller:` holds, across the call of a method too heavy to inline, an
/// object, a `Float` it computed and never made an object of, one it put
/// into an array too, and a block nothing lets escape. `disturb:` takes the
/// old space past its limit, unless `collect:` said otherwise, and fills
/// eden. What `caller:` answers is a sum of one power of two a value that is
/// what it was.
pub(super) const A_CALLER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        tiny = 1.0e-120.
        tinier = 1.0e-130.
        floats = {nil}.
        collects ::= true.
      |
    ) (
      class Held number: count = Object new (
        | public number = count. |
      ) ()

      weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      disturb: count = (
        | index ::= 0. last |
        collects ifTrue: [last:: (Array new: 400000) size].
        [index < count] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        self weigh: index.
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        ^index
      )

      public collect: flag = (
        collects:: flag = 1.
        ^0
      )

      public caller: count = (
        |
          held = Held number: count.
          block = [:add | held number + add].
          raw ::= 0.1.
          stored ::= 0.3.
          sum ::= 0.0.
          index ::= 0.
          answer
        |
        [index < 2] whileTrue: [
          raw:: raw * tiny.
          stored:: stored * tinier.
          floats at: 1 put: stored.
          answer:: self disturb: count.
          raw:: raw * 2.0.
          index:: index + 1.
        ].
        sum:: (raw * 1.0e240) + (stored * 1.0e260).
        ^(((answer = count ifTrue: [1] ifFalse: [0])
          + (sum > 0.69 ifTrue: [2] ifFalse: [0]))
          + (sum < 0.71 ifTrue: [4] ifFalse: [0]))
          + (((floats at: 1) == stored ifTrue: [8] ifFalse: [0])
          + ((block value: 1) = (count + 1) ifTrue: [16] ifFalse: [0]))
      )

      public run: count = (
        | sum ::= 0. |
        1 to: 3 do: [:round | sum:: sum + (self caller: count)].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A frame of optimized code stands under its callee's scavenges, a full
    /// collection and a move of every object, and goes on in the same copy
    /// with what it held: an object, a `Float64` in its raw area, the word
    /// one was stored as, and what a block it never made is made of.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.raw-area
    // spec: vm.machine.float-shadow
    fn an_optimized_caller_stands_through_a_scavenge_a_full_collection_and_a_move(lowering) {
        let mut subject = Subject::new(A_CALLER, lowering, true);
        subject.warm("run:", 100, 93);
        // Each way alone: a full collection, a scavenge, a move.
        let full = subject.send("run:", 100);
        assert_eq!(full.answer, 93);
        subject.send("collect:", 0);
        subject.interpreter.set_scavenge_threshold(16 * 1024);
        let scavenging = subject.send("run:", 5_000);
        assert_eq!(scavenging.answer, 93);
        subject.interpreter.set_scavenge_threshold(1 << 30);
        subject.interpreter.set_stress(StressMode::MoveObjects, true);
        let moving = subject.send("run:", 100);
        assert_eq!(moving.answer, 93);
        // Under the reference lowering no machine code waits for a call.
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert!(full.stood_in(&mut subject, "caller:", Tier::Optimized) >= 3);
        assert!(scavenging.stood_in(&mut subject, "caller:", Tier::Optimized) >= 3);
        assert!(moving.stood_in(&mut subject, "caller:", Tier::Optimized) >= 3);
        // The frame held each kind of value.
        let points: Vec<&Point> = full
            .stood
            .iter()
            .flatten()
            .filter_map(|frame| frame.point.as_ref())
            .collect();
        let places: Vec<DescribedPlace> = points
            .iter()
            .flat_map(|point| &point.scopes)
            .flat_map(|scope| scope.registers.iter().map(|(_, place)| *place))
            .collect();
        let has = |held: fn(&DescribedPlace) -> bool| places.iter().any(held);
        assert!(
            has(|place| matches!(place, DescribedPlace::Raw(_))),
            "{places:?}"
        );
        assert!(has(|place| matches!(place, DescribedPlace::Virtual(_))), "{places:?}");
        assert!(points.iter().any(|point| {
            point.objects.iter().any(|object| {
                let VirtualObject::Block { copied, .. } = object;
                copied
                    .iter()
                    .any(|(_, place)| matches!(place, DescribedPlace::Tagged(_)))
            })
        }));
    }
}

/// `caller:` makes three objects for a method too heavy to inline and keeps
/// none: they are held by the words the call hands them over in, and by them
/// alone, while the method collects twice before it reads them.
const HANDED_OVER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      take: first and: second and: third = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < 100] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        self weigh: index.
        last:: (Array new: 400000) size.
        self weigh: last.
        ^((first at: 1) * 100) + ((second at: 1) * 10) + (third at: 1)
      )

      caller: count = (
        ^(self take: {count} and: {count + 1} and: {count + 2}) + 1
      )

      public run: count = (
        ^(self caller: count) + (self caller: count)
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// The objects a call hands its callee at the end of its frame, which the
    /// sender keeps nowhere, stay through collections and moves under the
    /// callee, whose arguments they are.
    // spec: vm.machine.raw-area
    // spec: vm.machine.standing-frames
    fn what_a_call_hands_over_stands_through_a_collection(lowering) {
        let mut subject = Subject::new(HANDED_OVER, lowering, true);
        subject.warm("run:", 1, 248);
        let collecting = subject.send("run:", 1);
        assert_eq!(collecting.answer, 248);
        subject.interpreter.set_stress(StressMode::MoveObjects, true);
        assert_eq!(subject.send("run:", 1).answer, 248);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert!(collecting.stood_in(&mut subject, "caller:", Tier::Optimized) >= 2);
    }
}

/// A loop that allocates and holds an object, a count and a `Float` it
/// computes, all in machine registers where optimized code runs it.
pub(super) const A_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      public run: count = (
        |
          held ::= Array new: SIZE.
          index ::= 0.
          sum ::= 0.0.
          last
        |
        [index < count] whileTrue: [
          last:: Array new: SIZE.
          sum:: sum + 0.5.
          index:: index + held size - SIZE + 1.
          held:: last.
        ].
        ^(sum + sum) = index ifTrue: [held size - SIZE + 7] ifFalse: [0]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A loop's poll that finds a scavenge asked for, and an allocation that
    /// finds eden full, leave the frame where it is: what it held in machine
    /// registers, tagged and raw, is there again when it goes on.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.standing-registers-traced
    fn a_loop_stands_at_its_own_poll(lowering) {
        // Optimized code allocates an Array of 30 itself, and has the leaf
        // make one of 300, which asks for the scavenge the next poll finds.
        for (optimizes, size, asked_by) in [
            (false, "30", AskedBy::Poll),
            (true, "300", AskedBy::Poll),
            (true, "30", AskedBy::FullEden),
        ] {
            let mut subject = Subject::new(&A_LOOP.replace("SIZE", size), lowering, optimizes);
            subject.warm("run:", 100, 7);
            subject.interpreter.set_scavenge_threshold(64 * 1024);
            let scavenges = subject.interpreter.collector_statistics().scavenges;
            let ran = subject.send("run:", 5_000);
            assert_eq!(ran.answer, 7);
            let scavenges = subject.interpreter.collector_statistics().scavenges - scavenges;
            // Machine code of the reference lowering reaches no poll here: it
            // leaves at every send.
            if a_stress_mode_is_on() {
                continue;
            }
            assert!(scavenges > 10, "{scavenges} scavenges");
            if lowering == Lowering::Reference {
                continue;
            }
            let tier = if optimizes { Tier::Optimized } else { Tier::Baseline };
            assert_eq!(ran.stood_in(&mut subject, "run:", tier), scavenges);
            assert!(ran.stood.iter().all(|stretch| stretch[0].asked_by == asked_by));
        }
    }
}

crate::for_each_lowering! {
    /// Of the registers the exit saved, a debug build writes over every one
    /// the code goes on without, whatever it holds -- the loop's array, a
    /// young object the scavenge moves, among them --, so that a read of one
    /// no description names goes wrong at once.
    #[cfg(debug_assertions)]
    // spec: vm.machine.standing-registers-traced
    fn a_register_nothing_describes_is_written_over_where_its_frame_stands(lowering) {
        // The reference lowering's machine code leaves at every send.
        if lowering == Lowering::Reference {
            return;
        }
        let mut subject = Subject::new(&A_LOOP.replace("SIZE", "300"), lowering, false);
        subject.warm("run:", 100, 7);
        subject.interpreter.set_scavenge_threshold(64 * 1024);
        SPOILED.take();
        assert_eq!(subject.send("run:", 5_000).answer, 7);
        if a_stress_mode_is_on() {
            return;
        }
        let spoiled = SPOILED.take();
        let named_objects = spoiled
            .iter()
            .filter(|bits| subject.interpreter.enter(|mutator| mutator.heap.names_a_young_object(**bits)))
            .count();
        assert!(named_objects > 10, "{named_objects} of {} named an object", spoiled.len());
    }
}

/// `caller:` makes an object, has it named weakly, reads it for the last
/// time and calls a method that takes the old space past its limit, holding
/// another that it reads after the call.
const A_DEAD_SLOT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | kernel = platform kernel. weak = kernel WeakArray new: 2. |
    ) (
      class Held number: count = Object new (
        | public number = count. |
      ) ()

      collect: count = (
        | last |
        last:: (Array new: 400000) size.
        1 to: 3 do: [:turn | last:: turn].
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        ^(weak at: 1) isNil ifTrue: [1] ifFalse: [0]
      )

      caller: count = (
        |
          dead = Held number: count.
          kept = Held number: count + 1.
          number = dead number.
          gone
        |
        weak at: 1 put: dead.
        weak at: 2 put: kept.
        gone:: self collect: number.
        ^gone + ((weak at: 2) == kept ifTrue: [2] ifFalse: [0])
      )

      public run: count = (
        | sum ::= 0. |
        1 to: 3 do: [:round | sum:: sum + (self caller: count)].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A variable past its last read keeps nothing alive under a call,
    /// though its frame stands in machine code and the word that held it
    /// was never written again.
    // spec: vm.machine.standing-frames
    // spec: runtime.memory.variable-lifetime
    // spec: vm.activation.dead-registers-nilled
    fn a_dead_slot_keeps_nothing_alive(lowering) {
        assert_a_dead_slot_keeps_nothing_alive(lowering, false);
    }
}

crate::for_each_lowering! {
    /// So it does where optimized code left it in the frame: the map of the
    /// call names it no more, and the word is not written either.
    // spec: vm.machine.standing-frames
    // spec: runtime.memory.variable-lifetime
    fn a_dead_slot_of_optimized_code_keeps_nothing_alive(lowering) {
        assert_a_dead_slot_keeps_nothing_alive(lowering, true);
    }
}

fn assert_a_dead_slot_keeps_nothing_alive(lowering: Lowering, optimizes: bool) {
    let mut subject = Subject::new(A_DEAD_SLOT, lowering, optimizes);
    subject.warm("run:", 100, 9);
    let ran = subject.send("run:", 100);
    assert_eq!(ran.answer, 9);
    if a_stress_mode_is_on() || lowering == Lowering::Reference {
        return;
    }
    let tier = if optimizes {
        Tier::Optimized
    } else {
        Tier::Baseline
    };
    assert!(ran.stood_in(&mut subject, "caller:", tier) >= 3);
}

/// A loop that asks for a full collection at each of its polls once `size`
/// is large, where it holds a block that optimized code never makes, and
/// nothing names the block's body but the copy that runs.
const AN_UNMADE_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      public run: size = (
        | index ::= 0. sum ::= 0. step = 2. add last |
        add:: [:value | value + step].
        [index < 30] whileTrue: [
          last:: Array new: size.
          sum:: add value: sum.
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// The blocks unmade in a frame that stands at a poll are of the bodies
    /// they were, though the safepoint frees the copy that names those by
    /// their ids and then reclaims what nothing names: the exit that makes
    /// them afterwards would else make one of whatever body had been given
    /// the id, or of none.
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.leaving-frames
    fn a_block_unmade_in_a_standing_frame_keeps_its_body(lowering) {
        let mut subject = Subject::new(AN_UNMADE_BLOCK, lowering, true);
        // Of a size the leaf makes, as the run's is: optimized code makes a
        // smaller one itself, and traps where it is larger.
        subject.warm("run:", 300, 60);
        subject.interpreter.enter(|mutator| mutator.jit.copies_freed_at_safepoints = true);
        let ran = subject.send("run:", 400_000);
        assert_eq!(ran.answer, 60);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let (before, after) = (ran.before, ran.after);
        assert!(after.invalidated_copies > before.invalidated_copies, "{after:?}");
        let made = after.materialized_blocks - before.materialized_blocks;
        assert!(made > 0, "the block was made where the copy was gone: {after:?}");
    }
}

/// `two:` sends a block that is never made on into the loop of `do:`, which
/// the copy inlines with it, and `nested:` one that would copy another:
/// optimized code reads the words of both again past each allocation.
const UNMADE_BLOCKS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      public two: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          sum:: sum + ({index. 7} inject: 0 into: [:left :right |
            (left + right) + (Array new: 5) size]).
        ].
        ^sum
      )

      public nested: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          | adder twice |
          adder:: [:value | value + index].
          twice:: [:value | adder value: (adder value: value)].
          sum:: sum + ({index. 7} inject: 0 into: [:left :right |
            (twice value: left + right) + (Array new: 5) size]).
          {1. 2} do: [:each | sum:: sum + (twice value: each) + (Array new: 3) size].
        ].
        ^sum
      )
    ) : ()
"};

/// What `two:` answers.
fn sum_of_two(count: i64) -> i64 {
    (1..=count).map(|index| index + 7 + 10).sum()
}

/// What `nested:` answers.
fn sum_of_nested(count: i64) -> i64 {
    (1..=count)
        .map(|index| {
            let injected = (index + 2 * index + 5) + 7 + 2 * index + 5;
            injected + (1 + 2 * index + 3) + (2 + 2 * index + 3)
        })
        .sum()
}

crate::for_each_lowering! {
    /// The word that stands for a block the code never made is read again
    /// after a collection the frame stood through, though no map calls it
    /// tagged: it holds `nil` before and after.
    // spec: vm.machine.standing-frames
    fn a_block_never_made_is_handed_on_past_a_collection(lowering) {
        let mut subject = Subject::new(UNMADE_BLOCKS, lowering, true);
        subject.warm("two:", 40, sum_of_two(40));
        subject.warm("nested:", 40, sum_of_nested(40));
        subject.interpreter.set_scavenge_threshold(16 * 1024);
        for (selector, expected) in [("two:", sum_of_two(2_000)), ("nested:", sum_of_nested(2_000))] {
            let ran = subject.send(selector, 2_000);
            assert_eq!(ran.answer, expected, "{selector}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let held = ran.stood.iter().flatten().any(|frame| {
                frame.point.as_ref().is_some_and(|point| {
                    point.scopes.iter().any(|scope| {
                        scope
                            .registers
                            .iter()
                            .any(|(_, place)| matches!(place, DescribedPlace::Virtual(_)))
                    })
                })
            });
            assert!(held, "a frame stood holding a block it never made: {selector}");
        }
    }
}

/// `run:` binds a block that is never made to a register whose word holds
/// the last argument of a call, and allocates before anything has written
/// the block's `nil` there: where the allocation finds eden full, only a
/// machine register holds it.
const AN_UNMADE_BLOCK_IN_A_REGISTER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      weigh: value with: other = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      apply: block with: array = (
        ^(block value: 1) + array size
      )

      public run: count = (
        | index ::= 0. sum ::= 0. arrays = Array. |
        [index < count] whileTrue: [
          sum:: sum + (self weigh: index with: index).
          sum:: sum + (self apply: [:value | value + 1] with: (arrays new: (arrays new: 5) size)).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// What its `run:` answers.
fn sum_beside_a_register(count: i64) -> i64 {
    (0..count).map(|index| index.max(4) + 7).sum()
}

/// Whether a stretch of `stood` found eden full in a frame that held a
/// block it never made.
fn found_eden_full_with_an_unmade_block(stood: &[Vec<Stood>]) -> bool {
    stood.iter().any(|stretch| {
        let innermost = &stretch[0];
        innermost.asked_by == AskedBy::FullEden
            && innermost.point.as_ref().is_some_and(|point| {
                point.scopes.iter().any(|scope| {
                    scope
                        .registers
                        .iter()
                        .any(|(_, place)| matches!(place, DescribedPlace::Virtual(_)))
                })
            })
    })
}

crate::for_each_lowering! {
    /// An allocation that finds eden full has written nothing back, so that
    /// the word of a block the code never made still holds what lay there
    /// before: the frame stands, and goes on with the `nil` in its register.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.standing-registers-traced
    fn a_full_eden_finds_the_word_of_an_unmade_block_unwritten(lowering) {
        let mut subject = Subject::new(AN_UNMADE_BLOCK_IN_A_REGISTER, lowering, true);
        subject.warm("run:", 40, sum_beside_a_register(40));
        subject.interpreter.set_scavenge_threshold(16 * 1024);
        let ran = subject.send("run:", 20_000);
        assert_eq!(ran.answer, sum_beside_a_register(20_000));
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert!(found_eden_full_with_an_unmade_block(&ran.stood), "{:?}", ran.after);
    }
}

crate::for_each_lowering! {
    /// Every body compiled at its first entry and optimized as soon as it
    /// has feedback answers the same where a stress mode collects or moves
    /// at the safepoints its frames stand through: the modes the gates set
    /// one at a time, set together. Under each an allocation finds eden full
    /// where the word of a block never made is unwritten.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.standing-registers-traced
    fn optimized_code_answers_alike_under_each_collecting_mode(lowering) {
        type SetMode = fn(&mut Interpreter);
        let modes: [(&str, SetMode); 3] = [
            ("COLLECT_NURSERY", |interpreter| interpreter.set_stress(StressMode::CollectNursery, true)),
            ("MOVE_OBJECTS", |interpreter| interpreter.set_stress(StressMode::MoveObjects, true)),
            ("COLLECT_HEAP", |interpreter| interpreter.set_stress(StressMode::CollectHeap, true)),
        ];
        for (mode, set) in modes {
            for (source, selector, count, expected) in [
                (UNMADE_BLOCKS, "two:", 100, sum_of_two(100)),
                (UNMADE_BLOCKS, "nested:", 100, sum_of_nested(100)),
                (A_CALLER, "run:", 100, 93),
                (A_DEAD_SLOT, "run:", 100, 9),
                (AN_UNMADE_BLOCK_IN_A_REGISTER, "run:", 100, sum_beside_a_register(100)),
            ] {
                let mut subject = Subject::new(source, lowering, true);
                subject.interpreter.set_stress(StressMode::OptimizeEarly, true);
                set(&mut subject.interpreter);
                if source == AN_UNMADE_BLOCK_IN_A_REGISTER {
                    // Room for one of the two arrays a round makes, since
                    // each mode empties eden at every safepoint.
                    subject.interpreter.set_scavenge_threshold(96);
                }
                let mut stood = Vec::new();
                for _ in 0..6 {
                    let ran = subject.send(selector, count);
                    assert_eq!(ran.answer, expected, "{selector}");
                    stood.extend(ran.stood);
                }
                if source == AN_UNMADE_BLOCK_IN_A_REGISTER
                    && lowering == Lowering::Optimized
                    && !a_stress_mode_is_on()
                {
                    println!("{mode}: {} stretches stood", stood.len());
                    assert!(found_eden_full_with_an_unmade_block(&stood), "{mode}");
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// So does a frame of baseline code, whose words the analysis of its
    /// body answers for rather than a map.
    // spec: vm.machine.standing-frames
    // spec: vm.heap.roots-complete
    fn a_baseline_frame_stands_through_a_collection(lowering) {
        let mut subject = Subject::new(A_CALLER, lowering, false);
        subject.warm("run:", 100, 93);
        let full = subject.send("run:", 100);
        assert_eq!(full.answer, 93);
        subject.send("collect:", 0);
        subject.interpreter.set_scavenge_threshold(16 * 1024);
        let scavenging = subject.send("run:", 5_000);
        assert_eq!(scavenging.answer, 93);
        // Under the reference lowering no machine code waits for a call.
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert!(full.stood_in(&mut subject, "caller:", Tier::Baseline) >= 3);
        assert!(scavenging.stood_in(&mut subject, "caller:", Tier::Baseline) >= 3);
    }
}

/// A loop of allocations at the bottom of a recursion.
const A_DEEP_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      down: depth count: count = (
        | index ::= 0. last |
        depth = 0 ifFalse: [^(self down: depth - 1 count: count) + 1].
        [index < count] whileTrue: [
          last:: Array new: 300.
          index:: index + 1.
        ].
        ^0
      )

      public shallow: count = (
        ^self down: 10 count: count
      )

      public deep: count = (
        ^self down: 4000 count: count
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A mode that collects or moves has its turn as much rarer as each
    /// costs more, the frames that stand counted: a loop at the bottom of a
    /// deep recursion does not walk it at every other poll.
    // spec: vm.machine.standing-frames
    fn a_deep_stretch_spaces_the_collecting_modes_out(lowering) {
        let modes = [
            StressMode::CollectHeap,
            StressMode::CollectNursery,
            StressMode::MoveObjects,
        ];
        // Another mode's stops, or every safepoint's exit, are others.
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        for mode in modes {
            let mut subject = Subject::new(A_DEEP_LOOP, lowering, true);
            subject.warm("shallow:", 10, 10);
            assert_eq!(subject.send("deep:", 10).answer, 4_000);
            subject.interpreter.set_stress(mode, true);
            let mut had = |selector, depth| {
                let before = subject.interpreter.stress_count(mode);
                let ran = subject.send(selector, 20_000);
                assert_eq!(ran.answer, depth);
                let stood = ran.stood.iter().map(Vec::len).max();
                assert!(stood.is_some_and(|frames| frames as i64 >= depth), "{stood:?}");
                subject.interpreter.stress_count(mode) - before
            };
            let (shallow, deep) = (had("shallow:", 10), had("deep:", 4_000));
            assert!(deep > 0 && deep * 3 < shallow, "{deep} at depth, {shallow} without");
        }
    }
}

/// A recursion through three bodies, one of them at two sends, with a loop of
/// allocations at its bottom.
const A_MUTUAL_RECURSION: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      fill: count = (
        | index ::= 0. last |
        [index < count] whileTrue: [
          last:: Array new: 300.
          index:: index + 1.
        ].
        ^0
      )

      first: depth count: count = (
        depth = 0 ifTrue: [^self fill: count].
        ^(self second: depth - 1 count: count) + 1
      )

      second: depth count: count = (
        depth = 0 ifTrue: [^self fill: count].
        ^(depth \\\\ 4) = 1
          ifTrue: [(self third: depth - 1 count: count) + 1]
          ifFalse: [1 + (self third: depth - 1 count: count)]
      )

      third: depth count: count = (
        depth = 0 ifTrue: [^self fill: count].
        ^(self first: depth - 1 count: count) + 1
      )

      public shallow: count = (
        ^self first: 12 count: count
      )

      public deep: count = (
        ^self first: 3000 count: count
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// What a return address says of its frame is worked out once for all
    /// that stand there: a deep recursion looks no more up than a shallow
    /// one through the same sends.
    // spec: vm.machine.standing-frames
    fn a_deep_stretch_looks_up_each_address_once(lowering) {
        let mut subject = Subject::new(A_MUTUAL_RECURSION, lowering, true);
        subject.warm("shallow:", 10, 12);
        READ.take();
        assert_eq!(subject.send("deep:", 5_000).answer, 3_000);
        let read = READ.take();
        // Under the reference lowering the bodies run otherwise.
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let deepest = read.iter().max().expect("a stretch stood");
        // Optimized code may have inlined two of the three.
        assert!(deepest.0 >= 1_000, "{deepest:?}");
        // Four sends of the recursion, the one of `fill:`, and those the
        // stretch begins with.
        let most = read.iter().map(|(_, lookups, maps)| (*lookups).max(*maps as u64)).max();
        assert!(most.is_some_and(|most| most < 12), "{read:?}");
    }
}

/// `work:` and `shared:` each call a method that fills eden once they have
/// read their argument for the last time. Its sender passed `work:` one it
/// needs no more; the value of an assignment is what `shared:`'s was passed.
const A_DEAD_ARGUMENT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | endless ::= false. |
    ) (
      public loop: count = (
        endless:: count = 1.
        ^0
      )

      allocate: count = (
        | index ::= 0. last |
        [index < count or: [endless]] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        ^index
      )

      weigh: size = (
        | last count = 5000. |
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        ^(self allocate: last) - count + size
      )

      work: argument = (
        | size = argument size. |
        ^(self weigh: size) + (self weigh: size)
      )

      shared: argument = (
        | size = argument size. |
        ^(self weigh: size) + (self weigh: size)
      )

      public run: count = (
        ^(self work: (Array new: count)) + 1
      )

      public assign: count = (
        ^(shared:: Array new: count) size + 1
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An argument its frame has read for the last time names nothing once a
    /// scavenge ran under the call, and is shown as not available by a
    /// debugger that comes then, before which the frame that stood is made
    /// the interpreter's; one its sender still reads keeps its value.
    // spec: vm.machine.standing-frames
    // spec: vm.activation.dead-registers-nilled
    // spec: vm.activation.debugger-reads-no-dead-register
    fn a_dead_argument_is_dropped_when_its_frame_is_rebuilt(lowering) {
        use crate::{Command, Event, VariableValue};
        const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
        // Under one the scavenge that attaches may never be asked for, and
        // nothing else ends the run.
        if a_stress_mode_is_on() {
            return;
        }

        for (optimizes, selector, callee, answer) in [
            (false, "run:", "work:", 7),
            (true, "run:", "work:", 7),
            (false, "assign:", "shared:", 4),
            (true, "assign:", "shared:", 4),
        ] {
            let mut subject = Subject::new(A_DEAD_ARGUMENT, lowering, optimizes);
            subject.warm(selector, 3, answer);
            subject.send("loop:", 1);
            subject.interpreter.set_scavenge_threshold(64 * 1024);
            subject.interpreter.scavenge_now();
            let (remotes, attached) = std::sync::mpsc::channel();
            subject.interpreter.attach_debugger_after_a_scavenge(remotes);
            let agent = std::thread::spawn(move || {
                let remote = attached.recv_timeout(TIMEOUT).expect("the scavenge attaches");
                let stopped = remote.next_event(TIMEOUT);
                assert!(matches!(stopped, Some(Event::Stopped { .. })), "{stopped:?}");
                remote.send(Command::WHOLE_STACK);
                let Some(Event::StackTrace { frames, .. }) = remote.next_event(TIMEOUT) else {
                    panic!("a stack was expected");
                };
                let frame = frames
                    .iter()
                    .position(|frame| frame.name.ends_with(callee))
                    .expect("it is on the stack");
                remote.send(Command::Variables { frame });
                let Some(Event::Variables(variables)) = remote.next_event(TIMEOUT) else {
                    panic!("its variables were expected");
                };
                remote.send(Command::Terminate);
                variables
            });
            STOOD.take();
            let argument = subject.interpreter.stash(crate::Value::small_integer(3));
            let result =
                subject
                    .interpreter
                    .send(&subject.instance, Symbol::intern(selector), &[argument]);
            assert!(result.is_err(), "the debugger ends the run");
            let stood = STOOD.take();
            let variables = agent.join().expect("the remote's thread");
            let argument = variables.iter().find(|variable| variable.name == "argument");
            let value = &argument.expect("the argument").value;
            if selector == "run:" {
                assert_eq!(*value, VariableValue::Unavailable, "optimizes: {optimizes}");
            } else {
                assert_eq!(value.shown().expect("read on").label, "an Array of 3");
            }
            let tier = if optimizes { Tier::Optimized } else { Tier::Baseline };
            if lowering == Lowering::Optimized {
                let code = subject.code(callee);
                assert!(stood.iter().flatten().any(|frame| {
                    frame.codes.contains(&code) && frame.tier == tier
                }));
            }
        }
    }
}

thread_local! {
    /// How many copies this thread compiled that say they may make a block of
    /// their own scope and make none (`optimizing::graph::Graph::reifying`).
    static BLOCKS_CUT_OFF: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Records the compile of a copy whose blocks a fold cut off.
pub(crate) fn record_blocks_cut_off() {
    BLOCKS_CUT_OFF.set(BLOCKS_CUT_OFF.get() + 1);
}

/// `probe:` divides an integer, sends to the quotient and makes a block it
/// keeps. The graph computes the `/` as a `Float`'s, whose check of the
/// argument leaves the code, so that the send to the quotient, which has only
/// seen integers and fractions, folds to a trap, and the block past it goes.
const A_BLOCK_PAST_A_QUOTIENT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | kept ::= nil. |
    ) (
      take: block = (
        ^block value
      )

      probe: k = (
        | whole |
        k = 0 ifTrue: [^0].
        whole:: (k / 3) isKindOfInteger.
        kept:: [whole ifTrue: [1] ifFalse: [2]].
        ^self take: kept
      )

      public run: count = (
        | sum ::= 0. |
        1 to: count do: [:round | sum:: sum + (self probe: round \\\\ 7)].
        ^sum
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A copy whose blocks a fold cut off after the graph was built compiles,
    /// as one that may make them, and the program answers what it would.
    // spec: vm.machine.reify-only-in-twin
    fn a_copy_whose_blocks_a_fold_cut_off_compiles_as_one_that_may_make_them(lowering) {
        BLOCKS_CUT_OFF.set(0);
        let mut subject = Subject::new(A_BLOCK_PAST_A_QUOTIENT, lowering, true);
        // Two of six quotients are whole.
        subject.warm("run:", 70, 100);
        if !a_stress_mode_is_on() && lowering == Lowering::Optimized {
            assert!(BLOCKS_CUT_OFF.get() > 0, "no copy's blocks were cut off");
        }
    }
}
