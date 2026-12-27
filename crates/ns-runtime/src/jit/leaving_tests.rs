//! Frames whose code is freed or moved while they stand
//! (`docs/design/execution.md`, "Code is left at the return").

use std::rc::{Rc, Weak};

use indoc::indoc;

use super::leaving::{AtSafepoint, SEEN, SeenBody};
use super::standing::AskedBy;
use super::standing_tests::{A_CALLER, A_LOOP, Subject, a_stress_mode_is_on};
use super::{BodyState, Tier};
use crate::bytecode::CompiledCode;
use crate::interpreter::inline_cache::MethodSide;
use crate::interpreter::method_code;
use crate::{Interpreter, Lowering, Symbol};

/// `nested:kind:` stands several times in recursion, across a call too heavy
/// to inline, with an object, a `Float` it never made an object of and a
/// block nothing lets escape. The innermost calls `disturb:`, which takes
/// the old space past its limit, polls, and answers an object it made since,
/// a `SmallInteger`, a `Float` a word holds or one that is an object, as
/// `kind` says. `run:` answers 100 where that value came back through
/// every frame, and one more for each frame that found what it held.
const NESTED: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. kept ::= 0. |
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

      disturb: kind = (
        | index ::= 0. last |
        2 timesRepeat: [
          last:: (Array new: 400000) size.
          index:: 0.
          [index < 20] whileTrue: [
            last:: {index. index. index. index}.
            index:: index + 1.
          ].
          self weigh: index.
        ].
        kind = 1 ifTrue: [^{index + 57}].
        kind = 2 ifTrue: [^index + 57].
        kind = 3 ifTrue: [^index asFloat / 40.0].
        ^(index asFloat * tiny) * tiny
      )

      nested: depth kind: kind = (
        |
          held = Held number: depth.
          block = [:add | held number + add].
          raw ::= 0.1.
          answer
        |
        raw:: raw * tiny.
        self weigh: depth.
        answer:: depth = 0
          ifTrue: [self disturb: kind]
          ifFalse: [self nested: depth - 1 kind: kind].
        raw:: raw * 1.0e120.
        (raw > 0.09 and: [raw < 0.11]) ifTrue: [
          (block value: 1) = (depth + 1) ifTrue: [kept:: kept + 1].
        ].
        ^answer
      )

      right: answer for: kind = (
        kind = 1 ifTrue: [^(answer at: 1) = 77].
        kind = 2 ifTrue: [^answer = 77].
        kind = 3 ifTrue: [^answer = 0.5].
        ^answer = ((20.0 * tiny) * tiny)
      )

      public run: kind = (
        | answer |
        kept:: 0.
        answer:: self nested: 2 kind: kind.
        ^((self right: answer for: kind) ifTrue: [100] ifFalse: [0]) + kept
      )
    ) : ()
"};

/// The kinds of value `NESTED` answers.
const KINDS: [i64; 4] = [1, 2, 3, 4];

fn body(subject: &mut Subject, selector: &str) -> Rc<CompiledCode> {
    let class = &subject.class;
    subject.interpreter.enter(|mutator| {
        method_code(
            mutator,
            class,
            MethodSide::Instance,
            Symbol::intern(selector),
        )
        .expect("the method")
    })
}

fn weak_body(subject: &mut Subject, selector: &str) -> Weak<CompiledCode> {
    Rc::downgrade(&body(subject, selector))
}

/// `source` with `count` methods besides, `idle0:` and so on.
fn with_idle_methods(source: &str, count: usize) -> String {
    let idle: String = (0..count)
        .map(|index| format!("  public idle{index}: value = (^(value max: {index}) + 1)\n\n"))
        .collect();
    let run = "  public run: ";
    assert_eq!(source.matches(run).count(), 1);
    source.replace(run, &format!("{idle}{run}"))
}

/// Compiles the idle methods of `subject`, before any other of its, so that
/// their code lies below, and answers a compaction for each that frees its
/// code and so moves every body past it.
fn compactions(subject: &mut Subject, count: usize) -> Vec<AtSafepoint> {
    (0..count)
        .map(|index| {
            let selector = format!("idle{index}:");
            subject.send(&selector, 1);
            AtSafepoint::Compact(weak_body(subject, &selector))
        })
        .collect()
}

fn invalidate(code: Weak<CompiledCode>) -> AtSafepoint {
    AtSafepoint::Invalidate(vec![code])
}

/// Has the next safepoints that frames stand through do `actions`.
fn act(subject: &mut Subject, actions: impl IntoIterator<Item = AtSafepoint>) {
    SEEN.take();
    subject.interpreter.enter(|mutator| {
        mutator.jit.at_standing_safepoints = actions.into_iter().collect();
    });
}

/// The installation of the optimized copy of `selector` something may enter
/// now.
fn copy_of(subject: &mut Subject, selector: &str) -> u64 {
    let code = body(subject, selector);
    subject.interpreter.enter(|mutator| {
        let copies: Vec<u64> = mutator
            .jit
            .bodies
            .iter()
            .filter(|body| {
                body.is_entrant()
                    && body.tier == Tier::Optimized
                    && body
                        .code
                        .upgrade()
                        .is_some_and(|each| Rc::ptr_eq(&each, &code))
            })
            .map(|body| body.installation)
            .collect();
        assert_eq!(copies.len(), 1, "{selector}");
        copies[0]
    })
}

fn no_frame_leaves(subject: &mut Subject) -> bool {
    subject
        .interpreter
        .enter(|mutator| mutator.jit.leaving.is_empty())
}

crate::for_each_lowering! {
    /// A frame whose copy is freed under it stands on and leaves once its
    /// callee returns, with that callee's value, whichever kind it is of; the
    /// frames below it, of the same freed copy, leave with it, and each
    /// finds what it held.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    fn a_frame_of_freed_code_leaves_at_its_return(lowering) {
        type Free = fn(Weak<CompiledCode>) -> AtSafepoint;
        for free in [invalidate as Free, AtSafepoint::Retire] {
            for kind in KINDS {
                let mut subject = Subject::new(NESTED, lowering, true);
                for each in KINDS {
                    subject.warm("run:", each, 103);
                }
                let nested = weak_body(&mut subject, "nested:kind:");
                act(&mut subject, [free(nested)]);
                let ran = subject.send("run:", kind);
                assert_eq!(ran.answer, 103, "{kind}");
                assert!(no_frame_leaves(&mut subject));
                // Under the reference lowering no machine code waits for a
                // call.
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let code = subject.code("nested:kind:");
                let twice = ran.stood[0]
                    .iter()
                    .filter(|frame| frame.codes[0] == code && frame.tier == Tier::Optimized)
                    .count();
                assert_eq!(twice, 3, "the caller stands in recursion");
                let (before, after) = (ran.before, ran.after);
                assert_eq!(after.leaving_frames - before.leaving_frames, 3, "{after:?}");
                // One exit for all: the frames below the first leave there.
                assert_eq!(after.exits_at_a_return - before.exits_at_a_return, 1, "{after:?}");
                assert_eq!(after.exits - before.exits, 1, "{after:?}");
            }
        }
    }
}

crate::for_each_lowering! {
    /// A copy freed under a frame keeps its bytes and the ids of what it
    /// inlined through a full collection and a compaction, until the frame
    /// has left; then its bytes are stops.
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.stale-copies-freed
    // spec: vm.machine.leaving-frames
    fn a_freed_copy_keeps_its_ids_until_its_last_frame_returns(lowering) {
        let mut subject = Subject::new(&with_idle_methods(NESTED, 1), lowering, true);
        let compaction = compactions(&mut subject, 1);
        subject.warm("run:", 2, 103);
        let nested = weak_body(&mut subject, "nested:kind:");
        let copy = (lowering == Lowering::Optimized && !a_stress_mode_is_on())
            .then(|| copy_of(&mut subject, "nested:kind:"));
        act(&mut subject, std::iter::once(invalidate(nested)).chain(compaction));
        // The compaction moves the copy; the collection is the second array's.
        let collections = subject.interpreter.collector_statistics().collections;
        let ran = subject.send("run:", 2);
        assert_eq!(ran.answer, 103);
        let Some(copy) = copy else {
            return;
        };
        assert!(subject.interpreter.collector_statistics().collections - collections >= 2);
        let seen = SEEN.take();
        assert_eq!(seen.len(), 2, "both safepoints found frames standing");
        let places: Vec<SeenBody> = seen
            .iter()
            .map(|bodies| {
                let found = bodies.iter().find(|body| body.installation == copy);
                found.expect("the copy is there").clone()
            })
            .collect();
        for place in &places {
            assert_eq!(place.state, BodyState::NotEntrant);
            assert!(!place.inlined.is_empty(), "it inlined something");
            assert!(place.inlined.iter().all(|(_, names_one)| *names_one), "{place:?}");
        }
        assert!(places[1].start < places[0].start, "the compaction moved it");
        assert_eq!(ran.after.exits_at_a_return - ran.before.exits_at_a_return, 1);
        subject.interpreter.collect_now();
        let left = &places[1];
        subject.interpreter.enter(|mutator| {
            let body = mutator
                .jit
                .bodies
                .iter()
                .find(|body| body.installation == copy)
                .expect("no compaction since");
            assert!(body.is_reclaimed());
            assert_eq!((body.start, body.end), (left.start, left.end));
            let zone = mutator.jit.zone.as_ref().expect("a zone");
            let bytes = zone
                .writer
                .bytes(left.start..left.end)
                .expect("committed bytes");
            let stops = crate::jit::macro_assembler::stop_bytes(
                crate::jit::macro_assembler::Abi::host(),
                bytes.len(),
            );
            assert_eq!(bytes, stops);
        });
    }
}

crate::for_each_lowering! {
    /// A compaction of the code zone moves the code of the frames that stand,
    /// optimized and baseline, and they go on where it lies now, without an
    /// exit: those that wait for a call, the one that polls, the one whose
    /// call was refused and the one that found eden full.
    // spec: vm.machine.zone-compacted-at-safepoint
    // spec: vm.machine.compaction-remaps-every-holder
    // spec: vm.machine.standing-frames
    fn a_compaction_moves_the_code_of_standing_frames(lowering) {
        let a_loop = A_LOOP.replace("SIZE", "30");
        for optimizes in [false, true] {
            for (source, count, expected) in [(A_CALLER, 1_000, 93), (&a_loop, 5_000, 7)] {
                let source = with_idle_methods(source, 40);
                let mut subject = Subject::new(&source, lowering, optimizes);
                let compacting = compactions(&mut subject, 40);
                subject.warm("run:", 100, expected);
                // Every few arrays a scavenge.
                subject.interpreter.set_scavenge_threshold(2 * 1024);
                act(&mut subject, compacting);
                let compactions = subject.interpreter.jit_statistics().zone_compactions;
                let ran = subject.send("run:", count);
                assert_eq!(ran.answer, expected);
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let seen = SEEN.take();
                assert_eq!(seen.len(), 40);
                assert!(ran.after.zone_compactions - compactions >= 40);
                assert_eq!(ran.after.exits, ran.before.exits, "{:?}", ran.after);
                let below = |bodies: &[SeenBody]| bodies.iter().map(|body| body.end).max();
                for pair in seen.windows(2) {
                    assert!(below(&pair[1]) < below(&pair[0]), "each moved the last body");
                }
            }
        }
    }
}

crate::for_each_lowering! {
    /// One safepoint gives up the copy the innermost frame stopped in and then
    /// moves its code: the frame takes the full exit from where the code lies
    /// now, whether it polled, found eden full or had its call refused, and
    /// every frame below goes on with what it held.
    // spec: vm.machine.compaction-remaps-every-holder
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    fn an_innermost_frame_leaves_code_the_same_safepoint_moved(lowering) {
        let [polls, fills_eden] = ["300", "30"].map(|size| A_LOOP.replace("SIZE", size));
        for (source, count, expected, selectors, asked_by) in [
            (&*polls, 1_000, 7, &["run:"][..], AskedBy::Poll),
            (&fills_eden, 5_000, 7, &["run:"], AskedBy::FullEden),
            (A_CALLER, 1, 93, &["caller:", "disturb:", "weigh:"], AskedBy::Push),
        ] {
            let source = with_idle_methods(source, 6);
            let mut subject = Subject::new(&source, lowering, true);
            let compacting = compactions(&mut subject, 6);
            subject.warm("run:", 100, expected);
            subject.interpreter.set_scavenge_threshold(2 * 1024);
            let codes: Vec<_> = selectors
                .iter()
                .map(|selector| weak_body(&mut subject, selector))
                .collect();
            act(
                &mut subject,
                compacting.into_iter().map(|compaction| {
                    AtSafepoint::All(vec![AtSafepoint::Invalidate(codes.clone()), compaction])
                }),
            );
            let ran = subject.send("run:", count);
            assert_eq!(ran.answer, expected, "{asked_by:?}");
            assert!(no_frame_leaves(&mut subject));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert_eq!(ran.stood[0][0].asked_by, asked_by);
            assert!(after.copies_freed_under_frames > before.copies_freed_under_frames);
            assert!(after.compactions_under_frames > before.compactions_under_frames);
            assert!(after.exits > before.exits, "{asked_by:?}: {after:?}");
        }
    }
}

/// `disturb:then:` asks for a full collection, polls and runs the block it is
/// handed, which returns from `home:`, past `middle:then:`.
const A_RETURN_PAST: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      disturb: count then: block = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < 20] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        block value: index.
        ^0
      )

      middle: count then: block = (
        | last |
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        self disturb: count then: block.
        ^0
      )

      home: count = (
        | last |
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        self middle: count then: [:value | ^value + count].
        ^0
      )

      below: count = (
        | answer last |
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        answer:: self home: count.
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        ^answer + 1
      )

      public run: count = (
        ^(self below: count) + (self below: count)
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A non-local return machine code carries out itself goes past a frame
    /// that is to leave, whose record goes with it, or returns from one, or
    /// into one, which then leaves with the value.
    // spec: vm.machine.cut-pops-as-returns-pop
    // spec: vm.machine.leaving-frames
    fn a_non_local_return_past_a_leaving_frame_drops_its_record(lowering) {
        for (freed, leaving, exits) in [
            (vec!["middle:then:"], 1, 0),
            (vec!["home:"], 1, 0),
            (vec!["below:"], 1, 1),
            (vec!["middle:then:", "home:", "below:"], 3, 1),
        ] {
            let mut subject = Subject::new(A_RETURN_PAST, lowering, true);
            subject.warm("run:", 5, 52);
            let codes = freed
                .iter()
                .map(|selector| weak_body(&mut subject, selector))
                .collect();
            act(&mut subject, [AtSafepoint::Invalidate(codes)]);
            let ran = subject.send("run:", 5);
            assert_eq!(ran.answer, 52, "{freed:?}");
            assert!(no_frame_leaves(&mut subject));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert_eq!(after.leaving_frames - before.leaving_frames, leaving, "{freed:?}");
            assert_eq!(after.exits_at_a_return - before.exits_at_a_return, exits, "{freed:?}");
            assert!(after.cuts > before.cuts, "{freed:?}: {after:?}");
        }
    }
}

crate::for_each_lowering! {
    /// Every body compiled at its first entry and optimized as soon as it has
    /// feedback answers the same where a stress mode frees or moves code
    /// under its frames: the modes the gates set one at a time, set together.
    /// Each meets frames that stand.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    fn optimized_code_answers_alike_where_its_frames_leave_and_move(lowering) {
        type SetMode = fn(&mut Interpreter);
        let modes: [(&str, SetMode); 3] = [
            ("LEAVE", |interpreter| interpreter.set_stress_leave(true)),
            ("ZONE", |interpreter| interpreter.set_stress_zone(true)),
            ("INVALIDATE", |interpreter| interpreter.set_invalidate_stress(true)),
        ];
        for (mode, set) in modes {
            let mut met = (0, 0, 0, 0);
            for (source, counts, expected) in [
                (NESTED, &KINDS[..], 103),
                (A_CALLER, &[100][..], 93),
                (A_RETURN_PAST, &[5][..], 52),
            ] {
                let mut subject = Subject::new(source, lowering, true);
                subject.interpreter.set_optimize_stress(true);
                set(&mut subject.interpreter);
                let before = subject.interpreter.jit_statistics();
                for _ in 0..6 {
                    for count in counts {
                        assert_eq!(subject.send("run:", *count).answer, expected, "{mode}");
                    }
                }
                assert!(no_frame_leaves(&mut subject));
                let after = subject.interpreter.jit_statistics();
                met.0 += after.stands - before.stands;
                met.1 += after.leaving_frames - before.leaving_frames;
                met.2 += after.compactions_under_frames - before.compactions_under_frames;
                met.3 += after.copies_freed_under_frames - before.copies_freed_under_frames;
            }
            println!("{mode}: {met:?}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(met.0 > 0, "{mode} meets standing frames");
            match mode {
                "LEAVE" => assert!(met.1 > 0),
                "ZONE" => assert!(met.2 > 0),
                _ => assert!(met.3 > 0),
            }
        }
    }
}

/// `spin:` makes a block that returns from it before its loop, where
/// `escape:` runs it, and keeps it: its frame has an object, for which its
/// copy, compiled where the block was never made, tests nowhere. `late:` runs
/// the block once its frame is gone, and answers 2 where that is found.
const A_REIFIED_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | escaped escapes ::= false. |
    ) (
      class Escaping block: action = Object new (
        | public block = action. |
      ) ()

      spin: count = (
        | sum ::= 0. index ::= 0. |
        escapes ifTrue: [escaped:: Escaping block: [:value | ^value]].
        [index < count] whileTrue: [
          sum:: sum + 1.
          index:: index + 1.
        ].
        ^sum
      )

      public run: count = (
        ^self spin: count
      )

      public escape: count = (
        | answer |
        escapes:: true.
        answer:: self spin: count.
        escapes:: false.
        ^answer
      )

      public late: count = (
        ^[escaped block value: 3. 1] on: Error do: [:error | 2]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A frame with an object goes into a copy that tests for none, and its
    /// object ends with it, after a collection it stood through too: a return
    /// from it afterwards finds it gone, and not the frame that lies there
    /// then.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.activation.divorce-on-pop
    fn a_reified_frame_ends_its_object_after_a_copy_that_tests_for_none(lowering) {
        for moves in [false, true] {
            let mut subject = Subject::new(A_REIFIED_LOOP, lowering, false);
            subject.interpreter.set_optimization_budget(1_000);
            assert_eq!(subject.send("run:", 20_000).answer, 20_000);
            assert_eq!(subject.send("run:", 20_000).answer, 20_000);
            subject.interpreter.set_stress_moves(moves);
            let ran = subject.send("escape:", 20_000);
            assert_eq!(ran.answer, 20_000);
            assert_eq!(subject.send("late:", 0).answer, 2);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert_eq!(
                after.optimized_switches_reified - before.optimized_switches_reified,
                1,
                "{after:?}"
            );
            let code = body(&mut subject, "spin:");
            subject.interpreter.enter(|mutator| {
                let copy = mutator.jit.bodies.iter().find(|body| {
                    body.is_entrant()
                        && body.tier == Tier::Optimized
                        && body.code.upgrade().is_some_and(|each| Rc::ptr_eq(&each, &code))
                });
                assert!(!copy.expect("a copy").reifies, "it tests for no object");
            });
            assert!(!moves || !ran.stood.is_empty());
        }
    }
}
