//! Frames whose code is freed or moved while they stand
//! (`docs/design/execution.md`, "Code is left at the return").

use crate::StressMode;
use std::rc::{Rc, Weak};

use indoc::indoc;

use super::leaving::{AtSafepoint, SEEN, SeenBody};
use super::operations::searching_each_way;
use super::standing::AskedBy;
use super::standing_tests::{A_CALLER, A_LOOP, Ran, Subject, a_stress_mode_is_on, expect_ok};
use super::unattended::attach_unattended;
use super::{BodyState, Tier};
use crate::bytecode::{CompiledCode, Instruction, Literal};
use crate::heap::ClassReference;
use crate::interpreter::inline_cache::MethodSide;
use crate::interpreter::{Mutator, method_code};
use crate::jit::optimizing::graph::OwnClass;
use crate::mixin::MethodEntry;
use crate::trace_events::{
    Printing, RecompileWalkEnd, TraceCategories, TraceCategory, TraceEvent, TraceEventKind,
    TraceFilter, TraceSettings, TraceSink,
};
use crate::{Lowering, Symbol};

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

/// `outer:` of a `Lower` inlines `store:`, which `doctored_stores` has store
/// 99 into the first slot its class declares and 77 into the second. Between the
/// two `change`, which a test keeps from machine code, does what `how` says: 1
/// installs an edit that swaps the two slots, 2 one that changes a method alone,
/// 3 forwards the receiver to an instance of another class with two slots, and 0
/// nothing; all but the last then have the old space collected. `run:` answers the two slots' digits, and 7 before them where the
/// second store was refused.
const OWN_SLOTS_CHANGED_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        mirror ::= nil.
        how ::= 0.
        lower ::= nil.
        refused ::= 0.
      |
    ) (
      class Lower = Object new (
        | public first ::= 1. public second ::= 2. |
      ) (
        public plain = (
          ^1
        )
        store: subject = (
          | stored |
          stored:: 99.
          subject change.
          stored:: 77.
          ^stored
        )
        public outer: subject = (
          ^(self store: subject) + 0
        )
      )

      class Other = Object new (
        | public first ::= 3. public second ::= 4. |
      ) ()

      installSwapped = (
        | builder |
        builder:: (ClassMirror reflecting: Lower) mixin declaration asBuilder.
        builder header source: 'class Lower = Object new (| public second ::= 2. public first ::= 1. |)'.
        builder install.
        ^0
      )

      installMethod = (
        | builder |
        builder:: (ClassMirror reflecting: Lower) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public plain = (^2)'.
        builder install.
        ^0
      )

      forward = (
        mirror
          elementsOf: {lower}
          forwardIdentityToElementsOf: {Other new}
          ifFail: [refused:: 9].
        ^0
      )

      public change = (
        how = 1 ifTrue: [self installSwapped].
        how = 2 ifTrue: [self installMethod].
        how = 3 ifTrue: [self forward].
        how = 0 ifFalse: [self collect].
        ^0
      )

      collect = (
        | index ::= 0. last |
        2 timesRepeat: [
          last:: (Array new: 400000) size.
          index:: 0.
          [index < 20] whileTrue: [
            last:: {index. index}.
            index:: index + 1.
          ].
        ].
        ^last
      )

      public take: handed = (
        mirror:: handed.
        ^0
      )

      public run: what = (
        how:: what.
        refused:: 0.
        lower:: Lower new.
        [lower outer: self] on: Error do: [:error | refused:: 7].
        ^refused * 10000 + (lower first * 100) + lower second
      )
    ) : ()
"};

/// Has `store:` of `OWN_SLOTS_CHANGED_ABOVE`'s `Lower`, whose class `class` is
/// the module's, store what it loads into its own slots, as only an image's code
/// does out of an initializer.
fn doctored_stores<'gc>(mutator: &mut Mutator<'gc>, class: ClassReference<'gc>) {
    let selector = Symbol::intern("store:");
    let application = mutator.heap.class_application(class).expect("a class");
    let (root, superclass) = (application.mixin.clone(), application.superclass.clone());
    let nested = (mutator.heap.nested_mixins(&root).iter())
        .map(|nested| {
            // Each is a declaration of the module made here, not of the one loaded.
            let copy = Rc::new((**nested).clone().with_declared_nested(Vec::new()));
            if nested.name.as_str() != "Lower" {
                return copy;
            }
            let mut method = (**nested.compiled_method(selector).expect("`store:`")).clone();
            let mut instructions = Vec::new();
            for instruction in method.code.instructions() {
                instructions.push(instruction.clone());
                let Instruction::LoadLiteral {
                    destination,
                    literal: Literal::SmallInteger(number @ (99 | 77)),
                } = instruction
                else {
                    continue;
                };
                instructions.push(Instruction::InitializeSlot {
                    source: destination,
                    own_index: u32::from(number == 77),
                });
            }
            let end = instructions.len();
            assert_eq!(end, method.code.instructions().len() + 2, "both stores");
            let mut code = CompiledCode::new(
                method.code.kind,
                instructions,
                method.code.argument_count,
                method.code.register_count,
                method.code.copied_count,
                vec![(0, 0..end)],
                method.code.source,
            );
            code.local_count = method.code.local_count;
            method.code = Rc::new(code);
            let mut lower = Rc::unwrap_or_clone(copy);
            let method = MethodEntry::Compiled(Rc::new(method));
            lower.methods.insert(selector, method);
            Rc::new(lower)
        })
        .collect();
    let doctored = Rc::new((*root).clone().with_declared_nested(nested));
    let application = mutator.apply_mixin(&doctored, superclass.as_ref());
    assert!(mutator.heap.class_set_application(class, application));
}

crate::for_each_lowering! {
    /// An inlined scope that addresses its own slots, whose class's slots are
    /// replaced above its frame while that stands, goes on with the guard and
    /// the level it was entered at: a store into a slot that moved is refused as
    /// the interpreter's is, never made in the other's place, and so where the
    /// frame was set apart before, and where a collection reclaimed ids since.
    // spec: vm.machine.exit-writes-every-scope
    // spec: vm.machine.own-slot-access-guarded
    // spec: vm.dispatch.slot-guard-checked
    fn an_inlined_scope_keeps_the_guard_of_its_own_slots(lowering) {
        let subject = |jit| {
            let source = OWN_SLOTS_CHANGED_ABOVE;
            let mut subject = Subject::doctored(source, lowering, true, doctored_stores);
            subject.interpreter.set_jit_enabled(jit);
            let mirror = subject.interpreter.enter(|mutator| {
                let mirror = mutator.vm_mirror();
                mutator.stash(mirror)
            });
            let instance = &subject.instance;
            let handed = subject.interpreter.send(instance, Symbol::intern("take:"), &[mirror]);
            expect_ok(handed, "take:");
            body(&mut subject, "change").jit.refuse();
            subject.warm("run:", 0, 9977);
            subject
        };
        for (how, expected) in [(1, 79_902), (2, 9_977), (3, 70_304)] {
            for collecting in [false, true] {
                let answered = [false, true].map(|jit| {
                    let mut subject = subject(jit);
                    let mode = StressMode::CollectHeap;
                    if collecting {
                        subject.interpreter.set_stress(mode, true);
                    }
                    let read = subject.send("run:", how);
                    (read.answer, read.before, read.after)
                });
                let [(interpreted, ..), (ran, before, after)] = answered;
                assert_eq!(interpreted, expected, "{how}, {collecting}");
                assert_eq!(ran, expected, "{how}, {collecting}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                assert!(
                    after.inlined_frames_materialized > before.inlined_frames_materialized,
                    "{how}, {collecting}: `store:` was inlined"
                );
                assert!(after.frames_read > before.frames_read, "{how}, {collecting}");
            }
        }
    }
}

/// The kinds of value `NESTED` answers.
const KINDS: [i64; 4] = [1, 2, 3, 4];

pub(super) fn body(subject: &mut Subject, selector: &str) -> Rc<CompiledCode> {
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
        .enter(|mutator| mutator.jit.leaving.is_empty() && super::held::holds_nothing(mutator))
}

crate::for_each_lowering! {
    /// A frame whose copy is freed under it stands on and leaves once its
    /// callee returns, with that callee's value, whichever kind it is of; the
    /// frames below it, of the same freed copy, stand until theirs has, and
    /// each finds what it held.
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
                // Each at its own callee's return, the others standing.
                assert_eq!(after.exits_at_a_return - before.exits_at_a_return, 3, "{after:?}");
                assert_eq!(after.exits - before.exits, 3, "{after:?}");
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
        assert_eq!(ran.after.exits_at_a_return - ran.before.exits_at_a_return, 3);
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
            (A_CALLER, 0, 93, &["caller:", "disturb:", "weigh:"], AskedBy::Push),
        ] {
            let source = with_idle_methods(source, 6);
            let mut subject = Subject::new(&source, lowering, true);
            let compacting = compactions(&mut subject, 6);
            subject.warm("run:", 100, expected);
            // With the count of the run too, which else traps, and no compile
            // asked for from then on, which frames stand through as well.
            subject.warm("run:", count, expected);
            subject.interpreter.set_stress(StressMode::OptimizeEarly, false);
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
            let first = &ran.stood[0][0];
            assert_eq!((first.asked_by, first.tier), (asked_by, Tier::Optimized));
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

/// `A_RETURN_PAST`, whose `disturb:then:` a test keeps from machine code, so
/// that the frames below it stand while it has `churn` ask for the collection
/// and runs the block.
fn a_return_past_from_above() -> String {
    let methods = indoc! {"
        churn = (
            | index ::= 0. last |
            last:: (Array new: 400000) size.
            [index < 20] whileTrue: [
              last:: {index. index. index. index}.
              index:: index + 1.
            ].
            ^index
          )

          "};
    let start = A_RETURN_PAST.find("disturb: count").expect("the method");
    let body = A_RETURN_PAST
        .find("last:: (Array new:")
        .expect("its first statement");
    [
        &A_RETURN_PAST[..start],
        methods,
        &A_RETURN_PAST[start..body],
        "self churn.\n    ",
        &A_RETURN_PAST[body..],
    ]
    .concat()
}

crate::for_each_lowering! {
    /// A non-local return the unwinder carries out goes past a frame that
    /// stands and is to leave, returns from one, or into one: the unwinder has
    /// those it pops rebuilt, whose records go with them, and the last leaves
    /// with the value.
    // spec: vm.machine.leaving-frames
    // spec: runtime.unwind
    fn an_unwind_past_a_leaving_frame_drops_its_record(lowering) {
        let source = a_return_past_from_above();
        // A frame whose copy was given up is told to leave as control comes
        // near, those the unwind pops never; told before, the pop drops the
        // record.
        for (freed, told, leaving, exits) in [
            (vec!["middle:then:"], false, 0, 0),
            (vec!["home:"], false, 0, 0),
            (vec!["below:"], false, 1, 1),
            (vec!["middle:then:", "home:", "below:"], false, 1, 1),
            (vec!["middle:then:", "home:", "below:"], true, 3, 1),
        ] {
            let mut subject = Subject::new(&source, lowering, true);
            body(&mut subject, "disturb:then:").jit.refuse();
            subject.warm("run:", 5, 52);
            let codes = freed
                .iter()
                .map(|selector| weak_body(&mut subject, selector))
                .collect();
            let mut actions = vec![AtSafepoint::Invalidate(codes)];
            if told {
                actions.push(AtSafepoint::LeaveHeld);
            }
            act(&mut subject, [AtSafepoint::All(actions)]);
            let ran = subject.send("run:", 5);
            assert_eq!(ran.answer, 52, "{freed:?}");
            assert!(no_frame_leaves(&mut subject));
            subject.interpreter.enter(|mutator| assert!(mutator.jit.held.is_empty()));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert_eq!(after.leaving_frames - before.leaving_frames, leaving, "{freed:?}");
            assert_eq!(after.exits_at_a_return - before.exits_at_a_return, exits, "{freed:?}");
            // The unwind takes those off that it only passes.
            let taken = after.frames_peeled + after.frames_passed;
            let taken = taken - before.frames_peeled - before.frames_passed;
            assert!(taken >= 4, "{freed:?}: {after:?}");
        }
    }
}

/// `keeps:` makes a block that names its variables, runs it itself and has
/// `disturb:` run it above, while its frame stands; `late:` runs it once its
/// frame is gone. The variables hold a `SmallInteger`, an object and a
/// `Float`. Each way answers what the block and its method see of the other's
/// writes.
const A_KEPT_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | kept ::= nil. tiny = 1.0e-60. |
    ) (
      churn: count = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < count] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^index
      )

      disturb: count = (
        | index last |
        index:: self churn: count.
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
        kept value: 10.
        ^[(Array new: 3) at: 7. 0] on: Error do: [:error |
          kept value: 100. error return: index]
      )

      keeps: count = (
        | sum ::= 0. pair ::= {1}. part ::= 1.0. |
        kept:: [:value |
          sum:: sum + value.
          pair:: {(pair at: 1) + value}.
          part:: part * tiny.
          sum].
        kept value: 1.
        self disturb: count.
        sum:: sum + 1000.
        part:: part * 1.0e180.
        ^sum + (pair at: 1) + ((part > 0.9 and: [part < 1.1]) ifTrue: [10000] ifFalse: [0])
      )

      public run: count = (
        ^self keeps: count
      )

      public late: value = (
        ^kept value: value
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A block that names its method's variables shares them with it while the
    /// method's copy is freed and its code moves under the frame that stands,
    /// below machine code or, `disturb:` refused machine code, below the
    /// interpreter, and finds them past the frame's end.
    // spec: vm.machine.leaving-frames
    // spec: vm.machine.compaction-remaps-every-holder
    fn a_kept_block_finds_its_variable_after_its_copy_was_freed_and_moved(lowering) {
        let source = with_idle_methods(A_KEPT_BLOCK, 2);
        let mut leaving_unfreed = 0;
        for (frees, left) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut subject = Subject::new(&source, lowering, true);
            if left {
                body(&mut subject, "disturb:").jit.refuse();
            }
            let compacting = compactions(&mut subject, 2);
            subject.warm("run:", 20, 11_223);
            let keeps = weak_body(&mut subject, "keeps:");
            let mut actions = compacting;
            if frees {
                actions.insert(0, invalidate(keeps));
            }
            act(&mut subject, [AtSafepoint::All(actions)]);
            let ran = subject.send("run:", 20);
            assert_eq!(ran.answer, 11_223, "{frees}, {left}");
            assert_eq!(subject.send("late:", 7).answer, 1_118, "{frees}, {left}");
            assert_eq!(subject.send("late:", 7).answer, 1_125, "{frees}, {left}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert!(after.compactions_under_frames > before.compactions_under_frames);
            assert!(after.stretches_held > before.stretches_held);
            let leaving = after.leaving_frames - before.leaving_frames;
            // The handler search has the frame of `on:do:` leave in every run.
            if frees {
                assert_eq!(leaving, leaving_unfreed + 1, "{after:?}");
            }
            leaving_unfreed = leaving;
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
        let modes = [
            StressMode::LeaveCallers,
            StressMode::CompactCode,
            StressMode::DiscardOptimized,
        ];
        for mode in modes {
            let mut met = (0, 0, 0, 0);
            for (source, counts, expected) in [
                (NESTED, &KINDS[..], 103),
                (A_CALLER, &[100][..], 93),
                (A_RETURN_PAST, &[5][..], 52),
            ] {
                let mut subject = Subject::new(source, lowering, true);
                subject.interpreter.set_stress(StressMode::OptimizeEarly, true);
                subject.interpreter.set_stress(mode, true);
                let before = subject.interpreter.jit_statistics();
                for _ in 0..6 {
                    for count in counts {
                        assert_eq!(subject.send("run:", *count).answer, expected, "{mode:?}");
                    }
                }
                assert!(no_frame_leaves(&mut subject));
                let after = subject.interpreter.jit_statistics();
                met.0 += after.stands - before.stands;
                met.1 += after.leaving_frames - before.leaving_frames;
                met.2 += after.compactions_under_frames - before.compactions_under_frames;
                met.3 += after.copies_freed_under_frames - before.copies_freed_under_frames;
            }
            println!("{mode:?}: {met:?}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(met.0 > 0, "{mode:?} meets standing frames");
            match mode {
                StressMode::LeaveCallers => assert!(met.1 > 0),
                StressMode::CompactCode => assert!(met.2 > 0),
                _ => assert!(met.3 > 0),
            }
        }
    }
}

/// `nested:on:` of a `Worker` stands four frames deep and `free` at the top
/// does what `how` says: 1 installs an edit that gives its receiver another
/// slot, 2 forwards the receiver to another one, by the mirror a test hands
/// over, and 0 nothing. It answers an object, a `SmallInteger` or a `Float`
/// too small for a word of its own, as `kind` says. `run:` takes both as
/// digits, and answers 100 where that value came back through every frame,
/// one more for each frame that found what it held, and a thousand times what
/// they read of their receiver's slot in sum.
const FREED_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        worker ::= nil.
        mirror ::= nil.
        how ::= 0.
        kind ::= 0.
        found ::= 0.
        sum ::= 0.
      |
    ) (
      class Worker number: count = Object new (
        | public number ::= count. |
      ) (
        public nested: depth on: subject = (
          | answer held = {depth}. |
          subject weigh: depth.
          answer:: depth = 0
            ifTrue: [subject free]
            ifFalse: [self nested: depth - 1 on: subject].
          subject weigh: depth.
          subject found: ((held at: 1) = depth ifTrue: [1] ifFalse: [0]) read: number.
          ^answer
        )
      )

      public weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      public found: count read: number = (
        found:: found + count.
        sum:: sum + number.
        ^0
      )

      install = (
        | builder |
        builder:: (ClassMirror reflecting: Worker) mixin declaration asBuilder.
        builder header source: 'class Worker number: count = Object new (| public more ::= 9. public number ::= count. |)'.
        builder install.
        ^0
      )

      forward = (
        mirror
          elementsOf: {worker}
          forwardIdentityToElementsOf: {Worker number: 5}
          ifFail: [sum:: 0 - 100].
        ^0
      )

      public free = (
        how = 1 ifTrue: [self install].
        how = 2 ifTrue: [self forward].
        kind = 1 ifTrue: [^{57}].
        kind = 2 ifTrue: [^57].
        ^57.0 * 1.0e-130
      )

      came: answer = (
        kind = 1 ifTrue: [^(answer at: 1) = 57].
        kind = 2 ifTrue: [^answer = 57].
        ^(answer * 1.0e130) > 56.9 and: [(answer * 1.0e130) < 57.1]
      )

      public take: handed = (
        mirror:: handed.
        ^0
      )

      public run: what = (
        | answer |
        how:: what // 10.
        kind:: what \\\\ 10.
        found:: 0.
        sum:: 0.
        worker:: Worker number: 3.
        answer:: worker nested: 3 on: self.
        ^((self came: answer) ifTrue: [100] ifFalse: [0]) + found + (sum * 1000)
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// What frees the copies of frames that stand below it, an install or a
    /// bulk forward, leaves them standing: each leaves its code with its
    /// callee's value, whichever kind it is of, with what it held, and reads
    /// its receiver as it is by then.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.stale-copies-freed
    // spec: runtime.forward-identity
    fn frames_go_on_after_an_install_and_a_forward_above_them(lowering) {
        for (how, expected) in [(1, 12_104), (2, 20_104)] {
            for kind in 1..=3 {
                let mut subject = Subject::new(FREED_ABOVE, lowering, true);
                let mirror = subject.interpreter.enter(|mutator| {
                    let mirror = mutator.vm_mirror();
                    mutator.stash(mirror)
                });
                let handed = subject.interpreter.send(
                    &subject.instance,
                    Symbol::intern("take:"),
                    &[mirror],
                );
                expect_ok(handed, "take:");
                for each in 1..=3 {
                    subject.warm("run:", each, 12_104);
                }
                let ran = subject.send("run:", how * 10 + kind);
                assert_eq!(ran.answer, expected, "{how}, {kind}");
                subject.interpreter.enter(|mutator| assert!(mutator.jit.held.is_empty()));
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                // Its first caller where the change asked for a collection;
                // the others leave at their callee's return.
                let (before, after) = (ran.before, ran.after);
                let peeled = after.frames_peeled - before.frames_peeled;
                let left = after.exits_at_a_return - before.exits_at_a_return;
                assert!(peeled <= 1, "{how}, {kind}: {peeled}");
                assert!(peeled + left >= 3, "{how}, {kind}: {peeled} {left}");
            }
        }
    }
}

/// `outer:on:` of an `Upper` inlines `middle:on:` and it the `inner:on:` of its
/// superclass, by a `super` send, in whose scope `change`, which a test keeps
/// from machine code, does what `how` says: 1 installs an edit that puts
/// another class between the two, 2 forwards the receiver to an instance of a
/// class of neither, 3 and 4 do the same once a signal was resumed, and 0
/// nothing. The scope goes on with sends that start at
/// the class it was entered at: a `super` send, which finds the root's method,
/// and a private one, which finds its own class's beside those the receiver's
/// class declares by the same name. Each frame of the recursion below holds a
/// `Float` it made no object of.
const CHANGED_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        tiny = 1.0e-120.
        mirror ::= nil.
        how ::= 0.
        upper ::= nil.
        found ::= 0.
      |
    ) (
      class Root = Object new () (
        public named = (
          ^1
        )
      )

      class Lower = Root new () (
        private own = (
          ^10
        )
        public named = (
          ^2
        )
        public inner: value on: subject = (
          | before after |
          before:: super named + self named + own.
          subject change.
          after:: super named + own.
          ^before * 1000 + after + value
        )
      )

      class Between = Lower new () (
        private own = (
          ^50
        )
        public named = (
          ^5
        )
        public inner: value on: subject = (
          ^super inner: value on: subject
        )
      )

      class Upper = Lower new () (
        private own = (
          ^20
        )
        public named = (
          ^3
        )
        public inner: value on: subject = (
          ^0 - 1
        )
        public middle: value on: subject = (
          | answer |
          answer:: super inner: value on: subject.
          ^answer * 100 + super named + own
        )
        public outer: value on: subject = (
          ^(self middle: value on: subject) + 0
        )
      )

      class Other = Object new () (
        private own = (
          ^90
        )
        public named = (
          ^9
        )
      )

      install = (
        | builder |
        builder:: (ClassMirror reflecting: Upper) mixin declaration asBuilder.
        builder header source: 'class Upper = Between new ()'.
        builder install.
        ^0
      )

      forward = (
        mirror
          elementsOf: {upper}
          forwardIdentityToElementsOf: {Other new}
          ifFail: [found:: 0 - 100].
        ^0
      )

      public change = (
        how > 2 ifTrue: [[Exception new signal] on: Exception do: [:signalled | signalled resume: 0]].
        how \\\\ 2 = 1 ifTrue: [self install].
        (how = 2 or: [how = 4]) ifTrue: [self forward].
        ^0
      )

      down: depth = (
        | raw ::= 0.5. answer |
        raw:: raw * tiny.
        answer:: depth = 0
          ifTrue: [upper outer: 0 on: self]
          ifFalse: [self down: depth - 1].
        (raw * 1.0e120) > 0.4 ifTrue: [found:: found + 1].
        ^answer
      )

      public take: handed = (
        mirror:: handed.
        ^0
      )

      public run: what = (
        | answer |
        how:: what.
        found:: 0.
        upper:: Upper new.
        answer:: self down: 3.
        ^answer * 10 + found
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A scope of a frame that stands while its receiver's class or a
    /// superclass is replaced above it goes on in the class it was entered at:
    /// its private and `super` sends find what the interpreter's find, in the
    /// scope whose code sent and in the one that inlined it; and so where the
    /// frame was set apart before.
    // spec: vm.machine.exit-writes-every-scope
    // spec: vm.machine.leaving-frames
    // spec: runtime.forward-identity
    fn a_scope_keeps_its_class_across_an_install_and_a_become(lowering) {
        searching_each_way(|| {
            for how in 1..=4 {
                let answers = [false, true].map(|jit| {
                    let mut subject = Subject::new(CHANGED_ABOVE, lowering, true);
                    subject.interpreter.set_jit_enabled(jit);
                    let mirror = subject.interpreter.enter(|mutator| {
                        let mirror = mutator.vm_mirror();
                        mutator.stash(mirror)
                    });
                    let instance = &subject.instance;
                    let take = Symbol::intern("take:");
                    let handed = subject.interpreter.send(instance, take, &[mirror]);
                    expect_ok(handed, "take:");
                    body(&mut subject, "change").jit.refuse();
                    let plain = subject.send("run:", 0).answer;
                    subject.warm("run:", 0, plain);
                    SET_APART.set(0);
                    (subject.interpreter)
                        .enter(|mutator| mutator.jit.before_search = Some(set_every_frame_apart));
                    let ran = subject.send("run:", how);
                    subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                    (ran, subject.send("run:", 0).answer)
                });
                let [(interpreted, afterwards), (ran, compiled_afterwards)] = answers;
                assert_eq!(ran.answer, interpreted.answer, "{how}");
                assert_eq!(compiled_afterwards, afterwards, "{how}");
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let (before, after) = (ran.before, ran.after);
                assert!(how <= 2 || SET_APART.get() >= 4, "{how}: {}", SET_APART.get());
                // `inner:on:` returns to its caller in the same frame, those of
                // `down:` to theirs; all but the one on top are entered again.
                let inlined = before.inlined_frames_materialized;
                assert!(after.inlined_frames_materialized >= inlined + 2);
                // One where the change asked for a collection, which the next
                // return serves with every frame the interpreter's on top; and
                // each of those set apart above the handler, which a resumption
                // ends.
                let peeled = after.frames_peeled - before.frames_peeled;
                assert!(peeled <= 1 || how > 2, "{how}: {after:?}");
                assert!(after.frames_read - before.frames_read >= 5, "{how}: {after:?}");
            }
        });
    }
}

/// `CHANGED_ABOVE` with an `outer:on:` that calls `alone:on:` of the same
/// class, each of which sends from the class it was entered at once `change`
/// returned, to a method its code has inlined. So the code reads that class
/// nowhere, and the frame holds no word that says which it is.
fn changed_above_frames_without_a_class() -> String {
    let outer = indoc! {"
        public outer: value on: subject = (
          ^(self middle: value on: subject) + 0
        )
    "};
    let alone = indoc! {"
        public outer: value on: subject = (
          ^(self alone: value on: subject) * 10 + own
        )
        public alone: value on: subject = (
          | last |
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
          ^(last + subject change) * 10 + own
        )
    "};
    let indented =
        |text: &str| -> String { (text.lines()).map(|line| format!("    {line}\n")).collect() };
    let changed = CHANGED_ABOVE.replacen(&indented(outer), &indented(alone), 1);
    assert!(changed.contains("alone:"));
    changed
}

crate::for_each_lowering! {
    /// The frame of a copy that holds no word of its current class, its code
    /// never reading one, goes on in the class it was entered at where its
    /// receiver's class or a superclass is replaced above it
    /// (`graph::OwnClass`).
    // spec: vm.machine.optimized-frame-is-interpreters
    // spec: vm.machine.leaving-frames
    // spec: runtime.forward-identity
    fn a_frame_without_a_word_of_its_class_goes_on_in_it(lowering) {
        let source = changed_above_frames_without_a_class();
        for how in 1..=4 {
            let answers = [false, true].map(|jit| {
                let mut subject = Subject::new(&source, lowering, true);
                subject.interpreter.set_jit_enabled(jit);
                let mirror = subject.interpreter.enter(|mutator| {
                    let mirror = mutator.vm_mirror();
                    mutator.stash(mirror)
                });
                let instance = &subject.instance;
                let handed = subject.interpreter.send(instance, Symbol::intern("take:"), &[mirror]);
                expect_ok(handed, "take:");
                body(&mut subject, "change").jit.refuse();
                let plain = subject.send("run:", 0).answer;
                subject.warm("run:", 0, plain);
                if jit && !a_stress_mode_is_on() && lowering == Lowering::Optimized {
                    subject.interpreter.enter(|mutator| {
                        let derives = (mutator.jit.bodies.iter()).any(|body| {
                            body.is_entrant() && body.layout.own_class == OwnClass::Above(0)
                        });
                        assert!(derives);
                    });
                }
                subject.send("run:", how).answer
            });
            assert_eq!(answers[1], answers[0], "{how}");
        }
    }
}

/// `keeping:for:` sends `ifTrue:` to what is no Boolean, whose block writes
/// `counted` by reference and is kept, holds a `Float` and a number no block
/// names across a call, and is taken off the stack by the `^` of the block it
/// was handed.
const KEEPS_FOR_A_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | store = Holder new. |
    ) (
      class Holder = Object new (| public kept ::= nil. |) (
        public ifTrue: block = (
          kept:: block.
          block value.
          ^self
        )
      )
      public kept = (
        ^store kept
      )
      public weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )
      public keeping: value for: block = (
        | counted ::= value. beside ::= value + 1. raw ::= 2.5e-130. |
        raw:: raw * 3.0.
        store ifTrue: [counted:: counted + 1].
        self weigh: counted.
        block value: counted.
        ^beside + (raw * 1.0e130) asInteger
      )
      public run: value = (
        self keeping: value for: [:answer | ^answer].
        ^0
      )
    ) : ()
"};

/// A frame of a copy compiled before a debugger had every variable kept holds
/// those blocks name and no other. Where the cut takes it off the stack
/// afterwards, its object keeps those: every other register is one the frame
/// needs no more, and none is a word that was another thing in the copy's
/// frame.
// spec: vm.machine.optimized-frame-is-interpreters
// spec: vm.activation.divorce-on-pop
#[test]
fn a_frame_cut_after_a_debugger_came_keeps_what_its_code_held() {
    let mut subject = Subject::new(KEEPS_FOR_A_BLOCK, Lowering::Optimized, true);
    subject.warm("run:", 3, 4);
    (subject.interpreter).enter(|mutator| mutator.heap.set_keeps_every_variable(true));
    let ran = subject.send("run:", 5);
    assert_eq!(ran.answer, 6);
    assert!(
        a_stress_mode_is_on() || ran.after.cuts > ran.before.cuts,
        "{:?}",
        ran.after
    );
    let kept = subject
        .interpreter
        .send(&subject.instance, Symbol::intern("kept"), &[]);
    let kept = expect_ok(kept, "kept");
    subject.interpreter.enter(|mutator| {
        let block = mutator.fetch(&kept).as_object().expect("a block");
        let home = mutator
            .heap
            .closure_captured_frame(block)
            .expect("its home");
        let code = mutator.heap.frame_code(home).expect("it lives");
        let first = code.argument_count + crate::bytecode::HEADER_REGISTERS;
        let found: Vec<Option<i64>> = (first..code.local_count)
            .filter_map(|register| mutator.heap.frame_held(home, register))
            .map(|value| value.as_small_integer())
            .collect();
        assert!(a_stress_mode_is_on() || found == [Some(6)], "{found:?}");
    });
}

/// `outer:` inlines `middle:`, which inlines `inner:`, where `signalling:`,
/// which a test keeps from machine code, signals twice an exception that a
/// handler far below resumes. Each frame of the recursion below holds a
/// `Float` it made no object of. `run:` answers what the handler resumed with
/// in sum and one for each frame that found what it held.
const SIGNALS_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. found ::= 0. |
    ) (
      signalling: value = (
        | first |
        first:: Exception new signal.
        ^first + Exception new signal + value
      )

      inner: value = (
        ^(self signalling: value) + 1
      )

      middle: value = (
        ^(self inner: value) + 1
      )

      outer: value = (
        | raw ::= 0.5. answer |
        raw:: raw * tiny.
        answer:: self middle: value.
        (raw * 1.0e120) > 0.4 ifTrue: [found:: found + 1].
        ^answer + 1
      )

      down: depth = (
        | raw ::= 0.5. answer |
        raw:: raw * tiny.
        answer:: depth = 0 ifTrue: [self outer: 0] ifFalse: [self down: depth - 1].
        (raw * 1.0e120) > 0.4 ifTrue: [found:: found + 1].
        ^answer
      )

      public run: depth = (
        | answer |
        found:: 0.
        answer:: [self down: depth] on: Exception do: [:exception | exception resume: 7].
        ^answer * 100 + found
      )
    ) : ()
"};

/// The object of a scope of each method, by its name.
type NamedScopes = Vec<(String, crate::Root)>;

thread_local! {
    /// What `see_the_senders` saw at each search: the object of the scope of
    /// each method, and how many frames were rebuilt until then.
    static SENDERS: std::cell::RefCell<Vec<(NamedScopes, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// The most scopes `see_the_senders` met that a frame of another inlined.
    static INLINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Holds every scope on the stack to its name: no two share one, a cursor made
/// from it stands at the scope, and an object of the scope leads back to it.
/// Answers how many run in a frame that another of them runs in.
fn hold_scopes_to_their_names(mutator: &mut crate::interpreter::Mutator<'_>) -> usize {
    use crate::heap::walk::ScopeCursor;
    let scopes = super::held::scopes_running(mutator);
    let names: Vec<_> = (scopes.iter())
        .map(|scope| scope.name().expect("it is on the stack"))
        .collect();
    let mut inlined = 0;
    for (number, (scope, name)) in scopes.iter().zip(&names).enumerate() {
        assert!(!names[..number].contains(name), "a name is one scope's");
        let named = ScopeCursor::running(&mutator.heap, *name);
        assert!(named.is_at(*scope));
        assert!(Rc::ptr_eq(
            &named.code(&mutator.heap),
            &scope.code(&mutator.heap)
        ));
        let below = scope.below(&mutator.heap);
        assert_eq!(
            below.and_then(ScopeCursor::name),
            names.get(number + 1).copied()
        );
        if !name.is_own() {
            assert_eq!(names[number + 1].frame(), name.frame());
            inlined += 1;
        }
    }
    inlined
}

/// Has the object made of the scopes of `inner:`, `middle:` and `outer:`, and
/// of the first of `down:`, each asked for twice, as a mirror asks for a
/// sender's.
fn see_the_senders(mutator: &mut crate::interpreter::Mutator<'_>) {
    let mut seen = Vec::new();
    let mut scope = super::held::innermost_running(mutator);
    while seen.len() < 4 {
        super::held::make_sender_readable(mutator, scope);
        scope = scope
            .below(&mutator.heap)
            .expect("the recursion lies below");
        let crate::types::ActivationKind::Method(selector) = scope.kind(&mutator.heap) else {
            continue;
        };
        if !["inner:", "middle:", "outer:", "down:"].contains(&selector.to_string().as_str()) {
            continue;
        }
        let first = super::held::reified(mutator, scope);
        let object = mutator.new_activation_object(first);
        let again = super::held::reified(mutator, scope);
        assert!(first.same(again), "one object a scope");
        let kept = mutator.stash(crate::Value::object(object));
        seen.push((selector.to_string(), kept));
    }
    let inlined = hold_scopes_to_their_names(mutator);
    INLINED.with(|most| most.set(most.get().max(inlined)));
    for (_, object) in &seen {
        let object = mutator.fetch(object).as_object().expect("an object");
        let frame = mutator.heap.object_frame(object).expect("a frame's");
        let name = mutator.heap.running_scope(frame).expect("it runs");
        let named = crate::heap::walk::ScopeCursor::running(&mutator.heap, name);
        assert!(named.is_scope_of(&mutator.heap, frame));
    }
    let peeled = mutator.jit.statistics.frames_peeled;
    SENDERS.with_borrow_mut(|all| all.push((seen, peeled)));
}

crate::for_each_lowering! {
    /// The search for a handler walks through compiled frames that stand and
    /// rebuilds none, and a scope one of them inlined has one frame object,
    /// however often it is asked for and whether its frame stands still or
    /// was rebuilt meanwhile, which ends with the scope's return. Each scope
    /// has a name of its own meanwhile, the frame's and its number there.
    // spec: vm.machine.standing-frames
    // spec: vm.activation.reify-once
    fn the_handler_search_and_sender_name_an_inlined_scope(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(SIGNALS_ABOVE, lowering, true);
            // The senders are looked for on the stack, which a suspension takes
            // apart.
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            body(&mut subject, "signalling:").jit.refuse();
            subject.warm("run:", 6, 1_708);
            SENDERS.take();
            let rebuilt = subject.interpreter.jit_statistics().frames_peeled;
            subject.interpreter.enter(|mutator| mutator.jit.before_search = Some(see_the_senders));
            let ran = subject.send("run:", 6);
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            assert_eq!(ran.answer, 1_708);
            assert!(no_frame_leaves(&mut subject));
            let seen = SENDERS.take();
            assert_eq!(
                seen.len(),
                4,
                "each signal finds its handler and then the handlers up to it"
            );
            subject.interpreter.enter(|mutator| {
                let pairs = (seen.windows(2)).flat_map(|pair| pair[0].0.iter().zip(&pair[1].0));
                for ((selector, first), (again, second)) in pairs {
                    assert_eq!(selector, again);
                    let first = mutator.fetch(first).as_object().expect("an activation");
                    let second = mutator.fetch(second).as_object().expect("an activation");
                    assert!(first.same(second), "{selector}: one object while it runs");
                    let frame = mutator.heap.object_frame(first).expect("a frame object");
                    assert!(!mutator.heap.frame_is_running(frame), "{selector} returned");
                    assert!(mutator.heap.frame_is_uncontinuable(frame), "{selector}");
                }
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            // Under a mode the frames may have been rebuilt, or never compiled.
            assert!(INLINED.get() > 0, "a scope that was inlined was met");
            // What a resumption takes off the stack in between is rebuilt.
            assert_eq!([seen[0].1, seen[1].1], [rebuilt; 2], "a search rebuilds no frame");
            assert_eq!(seen[2].1, seen[3].1, "nor the second");
            let read = ran.after.frames_read - ran.before.frames_read;
            assert!(read >= 8, "{read} frames were read where they stood");
            assert!(ran.after.exits_at_a_return > ran.before.exits_at_a_return);
        });
    }
}

crate::for_each_lowering! {
    /// An unwind past compiled frames that stand takes them off the stack as
    /// they are, but for one a `sender` was asked for, whose object it ends:
    /// asked afterwards, that one says its activation is over.
    // spec: vm.activation.divorce-on-pop
    // spec: runtime.unwind
    fn an_unwind_ends_the_object_of_a_frame_that_was_shown(lowering) {
        searching_each_way(|| {
            let source = SIGNALS_ABOVE.replace("exception resume: 7", "exception return: 7");
            let mut subject = Subject::new(&source, lowering, true);
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            body(&mut subject, "signalling:").jit.refuse();
            subject.warm("run:", 6, 700);
            SENDERS.take();
            subject.interpreter.enter(|mutator| mutator.jit.before_search = Some(see_the_senders));
            let ran = subject.send("run:", 6);
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            assert_eq!(ran.answer, 700);
            assert!(no_frame_leaves(&mut subject));
            let seen = SENDERS.take();
            assert!(!seen.is_empty(), "the signal looks for its handler");
            subject.interpreter.enter(|mutator| {
                for (selector, shown) in seen.iter().flat_map(|(scopes, _)| scopes) {
                    let shown = mutator.fetch(shown).as_object().expect("an activation");
                    let frame = mutator.heap.object_frame(shown).expect("a frame object");
                    assert!(!mutator.heap.frame_is_running(frame), "{selector} is over");
                    assert!(mutator.heap.frame_is_uncontinuable(frame), "{selector}");
                }
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert!(ran.after.frames_passed > ran.before.frames_passed, "others are passed");
        });
    }
}

/// `holding:` keeps an array, an integer and a `Float` it makes no object of
/// across a call that raises an error above it, whose handler is its own and
/// whose `ensure:` block writes all three and then fills the old space, so that
/// a collection runs before the frame reads them.
const WRITTEN_BY_AN_UNWIND: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-200. raises ::= 0. |
    ) (
      raising: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        raises = 1 ifTrue: [Error new signal].
        ^last
      )

      down: depth = (
        depth = 0 ifTrue: [^self raising: 1].
        ^(self down: depth - 1) + 0
      )

      collect = (
        | index ::= 0. last |
        2 timesRepeat: [
          last:: (Array new: 400000) size.
          index:: 0.
          [index < 20] whileTrue: [
            last:: {index. index. index. index}.
            index:: index + 1.
          ].
        ].
        ^last
      )

      holding: value = (
        | held ::= {value}. number ::= value. raw ::= 0.5. |
        raw:: raw * 2.0.
        [
          [self down: 3] ensure: [
            raises = 1 ifTrue: [
              held:: {number + 40}.
              number:: 30.
              raw:: tiny * 2.0.
              self collect.
            ]
          ]
        ] on: Error do: [:error | error return: 0].
        raw = 1.0 ifTrue: [^(held at: 1) + number].
        raw = (tiny * 2.0) ifTrue: [^(held at: 1) * 100 + number].
        ^0 - 1
      )

      public run: how = (
        raises:: how.
        ^(self holding: 7) + 0
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// An unwind stops at the frame of an `ensure:` that stands, though it goes
    /// further, and runs its block, which writes variables of the frame below:
    /// an object, a `SmallInteger` and a `Float`. Collections run above it, and
    /// that frame goes on with what was written.
    // spec: vm.machine.leaving-frames
    // spec: runtime.unwind
    fn an_unwind_stops_at_a_standing_ensure(lowering) {
        let mut subject = Subject::new(WRITTEN_BY_AN_UNWIND, lowering, true);
        subject.warm("run:", 0, 14);
        let collections = subject.interpreter.collector_statistics().collections;
        for _ in 0..2 {
            let ran = subject.send("run:", 1);
            assert_eq!(ran.answer, 4_730);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(ran.after.stretches_held > ran.before.stretches_held);
            assert!(ran.after.frames_read > ran.before.frames_read);
        }
        assert!(subject.interpreter.collector_statistics().collections > collections);
    }
}

/// `holding:` has `twice:` run a block, both inlined, so that its code never
/// makes the block. The block waits for a signal that a handler far below
/// resumes with 7, and then writes three variables of `holding:`, an integer, a
/// `Float` it makes no object of and an array, which `holding:` answers.
/// `signalling:` is kept from machine code by a test.
const SIGNALS_IN_A_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      signalling: value = (
        ^Exception new signal + value
      )

      collect = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < 20] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^last
      )

      twice: block = (
        block value: 1.
        ^block value: 2
      )

      holding: value = (
        | held ::= {value}. number ::= value. raw ::= 0.5. |
        self twice: [:each |
          number:: (self signalling: each) + number.
          raw:: raw * 2.0.
          held:: {number}.
          self collect.
        ].
        raw = 2.0 ifTrue: [^(held at: 1) * 100 + number].
        ^0 - 1
      )

      public run: value = (
        ^[(self holding: value) + 0] on: Exception do: [:signalled | signalled resume: 7]
      )
    ) : ()
"};

thread_local! {
    /// The closures of the blocks `see_the_block` found under `signalling:`,
    /// and whether each search had a frame set apart for it.
    static BLOCKS: std::cell::RefCell<Vec<(crate::Root, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Has the object made of the sender of `signalling:`, as a mirror asks for a
/// sender's.
fn see_the_block(mutator: &mut crate::interpreter::Mutator<'_>) {
    let mut scope = super::held::innermost_running(mutator);
    let mut found = false;
    while !found {
        let signalling = Symbol::intern("signalling:");
        found = matches!(
            scope.kind(&mutator.heap),
            crate::types::ActivationKind::Method(selector) if selector == signalling
        );
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("the sender lies below");
    }
    let before = mutator.jit.statistics;
    let shown = super::held::reified(mutator, scope);
    let after = mutator.jit.statistics;
    assert_eq!(after.frames_peeled, before.frames_peeled);
    let set_apart = after.frames_set_apart > before.frames_set_apart;
    let running = crate::heap::walk::ScopeCursor::of_running_frame(&mutator.heap, shown);
    let running = running.expect("it runs");
    let closure = running.closure(&mutator.heap).expect("a block's");
    // `twice:`, whose argument the block is. It runs it a second time by its last
    // read of it, so that from then on a collection may have dropped it.
    super::held::make_sender_readable(mutator, running);
    let twice = running
        .below(&mutator.heap)
        .expect("it sent the block `value:`");
    match twice.held(&mutator.heap, 0) {
        Some(handed) => assert!(handed.as_object().expect("a block").same(closure)),
        None => assert!(!BLOCKS.with_borrow(Vec::is_empty), "it runs it once more"),
    }
    let closure = mutator.stash(crate::Value::object(closure));
    BLOCKS.with_borrow_mut(|blocks| blocks.push((closure, set_apart)));
}

crate::for_each_lowering! {
    /// A block the code of a frame that stands never made is made over the frame
    /// once its activation is asked for, the frame set apart for it, once for the
    /// scope that runs it and the one that holds it, and shares the frame's
    /// variables: what it writes from then on, collections run in between, the
    /// frame answers.
    // spec: vm.machine.observers-after-exit
    // spec: vm.machine.eliminated-block-made-once
    fn a_block_made_over_a_standing_frame_shares_its_variables(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(SIGNALS_IN_A_BLOCK, lowering, true);
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            body(&mut subject, "signalling:").jit.refuse();
            subject.warm("run:", 7, 2_424);
            BLOCKS.take();
            subject.interpreter.enter(|mutator| mutator.jit.before_search = Some(see_the_block));
            let ran = subject.send("run:", 7);
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            assert_eq!(ran.answer, 2_424);
            let blocks = BLOCKS.take();
            subject.interpreter.enter(|mutator| {
                let closures: Vec<_> = (blocks.iter())
                    .map(|(closure, _)| mutator.fetch(closure).as_object().expect("a closure"))
                    .collect();
                assert!(closures.windows(2).all(|pair| pair[0].same(pair[1])), "one block");
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert!(blocks[0].1, "the frame stood, and its block was not made");
            assert!(!blocks[1].1, "one that was set apart is not again");
        });
    }
}

/// `run:` recurses fifteen deep through `step:how:`, which its copies inline,
/// every frame holding an object, a `Float` it made no object of and a block,
/// some under a handler that takes nothing and an `ensure:`, and at the top
/// leaves, or does not, in the way its argument says: 0 returns, 1 is resumed,
/// twice, 2 and 3 go on past a handler far below that answers or retries once,
/// 4 returns past every frame, 5 passes to an outer handler, and 6 has an error
/// taken by an `on:do:` halfway. The answer sums what every frame found that
/// went on, in order.
const EVERY_WAY_PAST: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | tiny = 1.0e-120. log ::= 0. tries ::= 0. |
    ) (
      class Resumable = Exception new () ()

      note: value = (
        log:: (log * 31 + value) \\\\ 1000003.
        ^value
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
        how = 6 ifTrue: [^{1. 2} at: 9].
        ^5
      )

      step: depth how: how over: leave = (
        depth \\\\ 5 = 2 ifTrue: [
          ^[self down: depth - 1 how: how over: leave] on: Resumable do: [:signalled |
            self note: depth.
            signalled resume: depth
          ]
        ].
        depth \\\\ 5 = 4 ifTrue: [
          ^[self down: depth - 1 how: how over: leave] ensure: [self note: depth * 7]
        ].
        (depth = 6 and: [how = 6]) ifTrue: [
          ^[self down: depth - 1 how: how over: leave] on: Error do: [:error | self note: 77. 13]
        ].
        ^(self down: depth - 1 how: how over: leave) + 1
      )

      down: depth how: how over: leave = (
        | raw ::= 0.5. held = {depth}. answer add |
        raw:: raw * tiny.
        add:: [:value | value + (held at: 1)].
        answer:: depth = 0
          ifTrue: [self top: how over: leave]
          ifFalse: [self step: depth how: how over: leave].
        (raw * 1.0e120) > 0.4 ifTrue: [self note: (add value: 3)].
        (raw * 1.0e120) < 0.6 ifTrue: [self note: (add value: 5)].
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
        ^log * 1000 + answer
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// Whatever way control takes past frames that stand -- a resumption into
    /// them, a handler's answer, a retry, a `^` out of a block, an unwind that
    /// runs blocks on its way --, the frames that go on hold what they held,
    /// and the ones passed run nothing more: as the interpreter has it, under
    /// each mode that moves or frees what the frames name or run.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    // spec: runtime.unwind
    fn every_way_past_standing_frames_is_the_interpreters(lowering) {
        let mut interpreted = Subject::new(EVERY_WAY_PAST, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected: Vec<i64> = (0..7).map(|how| interpreted.send("run:", how).answer).collect();
        let modes = [
            None,
            Some(StressMode::CollectNursery),
            Some(StressMode::CollectHeap),
            Some(StressMode::MoveObjects),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
            Some(StressMode::CompactCode),
            Some(StressMode::DiscardOptimized),
            Some(StressMode::ForceDeopts),
        ];
        for mode in modes {
            for first in [0, 1] {
                let mut subject = Subject::new(EVERY_WAY_PAST, lowering, true);
                subject.warm("run:", first, expected[usize::try_from(first).unwrap()]);
                if let Some(mode) = mode {
                    subject.interpreter.set_stress(mode, true);
                }
                let before = subject.interpreter.jit_statistics();
                for _ in 0..4 {
                    for how in 0..7 {
                        let answer = subject.send("run:", how).answer;
                        let expected = expected[usize::try_from(how).unwrap()];
                        assert_eq!(answer, expected, "{mode:?}, {how}");
                    }
                }
                assert!(no_frame_leaves(&mut subject));
                let after = subject.interpreter.jit_statistics();
                if a_stress_mode_is_on() || lowering == Lowering::Reference || mode.is_some() {
                    continue;
                }
                assert!(after.frames_read > before.frames_read, "{after:?}");
                assert!(after.frames_passed > before.frames_passed, "{after:?}");
            }
        }
    }
}

/// What a reader finds of a scope: where it is, what it runs and on what, and
/// what each register holds that holds an object.
#[derive(Debug, PartialEq)]
struct ReadOfAScope {
    position: Option<crate::heap::walk::StackPosition>,
    code: crate::heap::CodeId,
    program_counter: u32,
    feedback_base: crate::interpreter::FeedbackBase,
    class: Option<u64>,
    /// What a send to its receiver is guarded by, an object or not.
    receiver_guard: crate::DispatchId,
    /// The receiver, the closure and the kind; `None` where one is no object
    /// yet.
    runs_on: Option<(u64, Option<u64>, String)>,
    /// `Ok` a value, `Err` one the code made no object of. The interpreter's
    /// has whatever its callee left in one it needs no more.
    registers: Vec<(u16, Result<u64, ()>)>,
    is_optimized: bool,
}

/// What a reader finds of every scope on the stack, each in optimized code where
/// it stands, and how many of them are in it.
fn read_every_scope(mutator: &mut crate::interpreter::Mutator<'_>) -> (Vec<ReadOfAScope>, usize) {
    let scopes = super::held::scopes_running(mutator);
    read_scopes(mutator, &scopes)
}

/// `read_every_scope`, the scopes given.
fn read_scopes<'gc>(
    mutator: &crate::interpreter::Mutator<'gc>,
    scopes: &[crate::heap::walk::ScopeCursor<'gc>],
) -> (Vec<ReadOfAScope>, usize) {
    use crate::heap::read_scopes::ReadRegister;
    let heap = &mutator.heap;
    let word = |value| heap.machine_word_of(value);
    let mut compiled = 0;
    let read = (scopes.iter().copied())
        .map(|scope| {
            let code = scope.code(heap);
            let standing = scope.compiled().map(|running| heap.read_scope(running));
            compiled += usize::from(standing.is_some());
            let header =
                code.argument_count..code.argument_count + crate::bytecode::HEADER_REGISTERS;
            let past = usize::from(header.end) + code.registers_above_header();
            let registers = (0..u16::try_from(past).unwrap())
                .filter(|register| !header.contains(register))
                .filter_map(|register| {
                    let held = match standing {
                        Some(standing) => match standing.held(register)? {
                            ReadRegister::Value(value) => Ok(word(value)),
                            ReadRegister::Double(_) | ReadRegister::Block => Err(()),
                        },
                        None => Ok(word(scope.held(heap, register)?)),
                    };
                    let object = scope.held_object(heap, register);
                    if let Some(object) = object.map(crate::Value::object) {
                        assert_eq!(held, Ok(word(object)));
                    }
                    Some((register, held))
                });
            let made = standing.is_none_or(|standing| standing.runs_on_objects());
            ReadOfAScope {
                position: scope.position(heap),
                code: scope.code_id(heap),
                program_counter: scope.program_counter(heap),
                feedback_base: scope.feedback_base(heap),
                class: (scope.current_class(heap)).map(|class| word(crate::Value::object(class))),
                receiver_guard: scope.receiver_dispatch_id(heap),
                runs_on: made.then(|| {
                    let closure = scope.closure(heap);
                    let closure = closure.map(|closure| word(crate::Value::object(closure)));
                    let kind = format!("{:?}", scope.kind(heap));
                    (word(scope.receiver(heap)), closure, kind)
                }),
                registers: registers.collect(),
                is_optimized: standing.is_some(),
            }
        })
        .collect();
    (read, compiled)
}

thread_local! {
    /// How many scopes of optimized code `hold_what_is_read` read.
    static READ_SCOPES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

thread_local! {
    /// What `rebuild_what_is_read` read of every scope while the innermost
    /// stood.
    static READ_AT_A_RETURN: std::cell::RefCell<Vec<ReadOfAScope>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Has the frame control comes back to rebuilt, and holds what was read of
/// every scope while it stood to what is read once its scopes are the
/// interpreter's.
fn rebuild_what_is_read(
    mutator: &mut crate::interpreter::Mutator<'_>,
    moment: super::held::AtReturn,
) -> bool {
    let scopes = super::held::scopes_at_a_return(mutator, moment);
    let (read, _) = read_scopes(mutator, &scopes);
    if moment == super::held::AtReturn::Stands {
        READ_AT_A_RETURN.set(read);
    } else {
        assert!(!read[0].is_optimized);
        hold_to_the_same(&READ_AT_A_RETURN.take(), &read);
    }
    true
}

/// Reads every scope on the stack where it stands, and holds the words of every
/// frame of optimized code to what they were.
fn hold_what_is_read(mutator: &mut crate::interpreter::Mutator<'_>) {
    let top = mutator.heap.activation_stack_top();
    let words = |mutator: &crate::interpreter::Mutator<'_>| -> Vec<u64> {
        let bottom = crate::heap::walk::StackPosition::OUTERMOST;
        let count = bottom.register_at(top).expect("it lies above");
        (0..count)
            .map(|word| mutator.heap.walked_word(bottom.register(word)))
            .collect()
    };
    let before = words(mutator);
    let (_, compiled) = read_every_scope(mutator);
    let after = words(mutator);
    for range in super::held::words_of_optimized(mutator) {
        assert_eq!(before[range.clone()], after[range], "a read writes no word");
    }
    READ_SCOPES.set(READ_SCOPES.get() + compiled);
}

/// Holds what was read of every scope that was in optimized code to what is read
/// of it later, once each has all its objects.
fn hold_to_the_same(read: &[ReadOfAScope], rebuilt: &[ReadOfAScope]) {
    assert_eq!(read.len(), rebuilt.len());
    for (read, rebuilt) in read.iter().zip(rebuilt) {
        assert_eq!(
            (read.position, read.code, read.program_counter),
            (rebuilt.position, rebuilt.code, rebuilt.program_counter)
        );
        assert_eq!(
            (read.feedback_base, read.class),
            (rebuilt.feedback_base, rebuilt.class)
        );
        if read.runs_on.is_some() {
            assert_eq!(read.runs_on, rebuilt.runs_on);
        }
        for (register, held) in (read.registers.iter()).filter(|_| read.is_optimized) {
            let found = rebuilt.registers.iter().find(|(each, _)| each == register);
            let (_, found) = found.expect("the interpreter's holds it too");
            assert!(
                held.is_err() || held == found,
                "r{register}: {held:?}, {found:?}"
            );
        }
    }
}

/// What a debugger says of the stack: its frames, and the variables of each.
type Shown = (
    Vec<crate::debugger::FrameDescription>,
    Vec<Vec<crate::debugger::Variable>>,
);

thread_local! {
    /// How many scopes of optimized code `show_as_a_debugger` showed, how many
    /// of them ran a block no one had made, and how many shipped ones it was
    /// refused an evaluation in.
    static SHOWN: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
    /// What it said each time.
    static SAID: std::cell::RefCell<Vec<Shown>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What a debugger shows of one variable: its name and, where the frame still
/// needs it, its value's label, class and count of children.
type NameAndValue<'a> = (&'a str, Option<(&'a str, &'a str, usize)>);

/// Each variable's name and what is shown of its value: `None` of one the frame
/// needs no more, which a collection may have dropped in one run and in the
/// other not.
fn each_shown(variables: &[crate::debugger::Variable]) -> Vec<NameAndValue<'_>> {
    use crate::debugger::VariableValue;
    (variables.iter())
        .map(|variable| {
            let value = match &variable.value {
                VariableValue::Shown(value) => Some((
                    value.label.as_str(),
                    value.class_name.as_str(),
                    value.child_count,
                )),
                _ => None,
            };
            (variable.name.as_str(), value)
        })
        .collect()
}

/// Shows every frame on the stack and its variables as a debugger does, where
/// it stands.
fn show_as_a_debugger(mutator: &mut crate::interpreter::Mutator<'_>) {
    use crate::debugger::{evaluation, stack, values::StopValues};
    use crate::heap::read_scopes::ReadRegister;
    use crate::heap::walk::StackPosition;
    let every_frame = |mutator: &mut crate::interpreter::Mutator<'_>| {
        let mut walked = stack::RunFrames::above(StackPosition::OUTERMOST);
        let mut frames = Vec::new();
        while let Some(frame) = walked.get(mutator, frames.len()) {
            frames.push(frame.clone());
        }
        frames
    };
    super::held::read_all(mutator);
    let frames = every_frame(mutator);
    let [mut shown, mut unmade, mut refused] = SHOWN.get();
    // Those whose receiver is a block no one made, which a debugger hands out.
    let mut on_blocks = 0;
    for frame in &frames {
        let Some(running) = frame.read(&mutator.heap).compiled() else {
            continue;
        };
        let read = mutator.heap.read_scope(running);
        shown += 1;
        unmade += usize::from(read.maker_of_unmade().is_some());
        on_blocks += u64::from(matches!(read.held_receiver(), ReadRegister::Block));
        if stack::is_shipped(mutator, frame) {
            let before = mutator.jit.statistics;
            let answer = evaluation::compile_with(mutator, frame, "1", &[], |_, dialect| {
                evaluation::parsed("1", dialect)
            });
            assert_eq!(answer.err().as_deref(), Some(evaluation::SHIPPED_FRAME));
            assert_eq!(
                mutator.jit.statistics, before,
                "it is refused before all else"
            );
            refused += 1;
        }
    }
    SHOWN.set([shown, unmade, refused]);
    let show = |mutator: &mut crate::interpreter::Mutator<'_>, frames: &[stack::StackFrame]| {
        let mut values = StopValues::starting_at(0, Vec::new());
        let apart = mutator.jit.statistics.frames_set_apart;
        let trace = stack::stack_trace(
            mutator,
            &mut stack::RunFrames::above(StackPosition::OUTERMOST),
            (0, usize::MAX),
            0..0,
            false,
            &mut values,
        );
        let apart = mutator.jit.statistics.frames_set_apart - apart;
        let variables: Vec<_> = frames
            .iter()
            .map(|frame| stack::variables(mutator, frame, &mut values))
            .collect();
        (trace, variables, apart)
    };
    let (trace, variables, apart) = show(mutator, &frames);
    assert!(
        apart <= on_blocks,
        "a list of frames sets none apart: {apart}"
    );
    SAID.with_borrow_mut(|said| said.push((trace, variables)));
}

crate::for_each_lowering! {
    /// A debugger names every frame that stands and shows its variables as
    /// where the program is interpreted, those of a block no one made among
    /// them, whose variables further out are its home's; the list of them sets
    /// no frame apart; and an evaluation in a shipped one is refused before
    /// anything is kept of it.
    // spec: vm.machine.observers-after-exit
    // spec: vm.machine.standing-frames
    fn a_debugger_shows_a_frame_that_stands_as_the_interpreters(lowering) {
        for ((source, first, last), attaches) in
            [(EVERY_WAY_PAST, 0, 6), (SIGNALS_IN_A_BLOCK, 7, 9)]
                .into_iter()
                .flat_map(|run| [(run, false), (run, true)])
        {
            let mut interpreted = Subject::new(source, lowering, false);
            interpreted.interpreter.set_stress(StressMode::SuspendFrames, false);
            interpreted.interpreter.set_jit_enabled(false);
            let _debugger = attaches.then(|| attach_unattended(&mut interpreted.interpreter));
            (interpreted.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(show_as_a_debugger));
            SAID.take();
            let expected: Vec<(i64, i64)> = (first..=last)
                .map(|value| (value, interpreted.send("run:", value).answer))
                .collect();
            let expected_said = SAID.take();
            {
                let mut subject = Subject::new(source, lowering, true);
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                let _debugger = attaches.then(|| attach_unattended(&mut subject.interpreter));
                if source == SIGNALS_IN_A_BLOCK {
                    body(&mut subject, "signalling:").jit.refuse();
                }
                for (value, answer) in &expected[..2] {
                    subject.warm("run:", *value, *answer);
                }
                SHOWN.set([0; 3]);
                (subject.interpreter)
                    .enter(|mutator| mutator.jit.before_search = Some(show_as_a_debugger));
                for (value, answer) in &expected {
                    assert_eq!(subject.send("run:", *value).answer, *answer, "{value}");
                }
                subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                let said = SAID.take();
                assert_eq!(said.len(), expected_said.len());
                for ((trace, variables), (interpreted, expected)) in said.iter().zip(&expected_said)
                {
                    assert_eq!(trace, interpreted);
                    for ((frame, shown), expected) in trace.iter().zip(variables).zip(expected) {
                        let (shown, expected) = (each_shown(shown), each_shown(expected));
                        assert_eq!(shown.len(), expected.len(), "{}", frame.name);
                        for (shown, expected) in shown.into_iter().zip(expected) {
                            assert_eq!(shown.0, expected.0, "{}", frame.name);
                            let both = shown.1.is_some() && expected.1.is_some();
                            assert!(!both || shown.1 == expected.1, "{shown:?}, {expected:?}");
                        }
                    }
                }
                assert!(no_frame_leaves(&mut subject));
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                let [shown, unmade, refused] = SHOWN.get();
                assert!(shown >= 4 && refused > 0, "{:?}", SHOWN.get());
                assert_eq!(unmade > 0, source == SIGNALS_IN_A_BLOCK);
            }
        }
    }
}

crate::for_each_lowering! {
    /// What a reader finds of the scopes of frames that stand is what it finds
    /// once each is rebuilt as the interpreter's, and it changes no word of
    /// theirs, whatever the frames hold: doubles and blocks no object was made
    /// of, registers a block shares, and handlers and unwind blocks between.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.observers-after-exit
    fn a_scope_that_stands_is_read_as_the_interpreters(lowering) {
        searching_each_way(|| {
            let mut interpreted = Subject::new(EVERY_WAY_PAST, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let answers = (0..7).map(|how| interpreted.send("run:", how).answer);
            let expected: Vec<i64> = answers.collect();
            let mut subject = Subject::new(EVERY_WAY_PAST, lowering, true);
            subject.warm("run:", 0, expected[0]);
            subject.warm("run:", 1, expected[1]);
            READ_SCOPES.set(0);
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(hold_what_is_read));
            (subject.interpreter)
                .enter(|mutator| mutator.jit.rebuild_at_return = Some(rebuild_what_is_read));
            for how in 0..7 {
                let answer = subject.send("run:", how).answer;
                assert_eq!(answer, expected[usize::try_from(how).unwrap()], "{how}");
            }
            subject.interpreter.enter(|mutator| {
                mutator.jit.before_search = None;
                mutator.jit.rebuild_at_return = None;
            });
            assert!(no_frame_leaves(&mut subject));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert!(READ_SCOPES.get() > 40, "{}", READ_SCOPES.get());
        });
    }
}

thread_local! {
    /// How many frames `set_every_frame_apart` found to set apart.
    static SET_APART: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Sets every frame of optimized code that stands apart, and holds what is read
/// of each scope from then on to what was read of it before.
fn set_every_frame_apart(mutator: &mut crate::interpreter::Mutator<'_>) {
    let (before, _) = read_every_scope(mutator);
    let set_apart = mutator.jit.statistics.frames_set_apart;
    let scopes: Vec<_> = (super::held::scopes_running(mutator).into_iter())
        .filter_map(crate::heap::walk::ScopeCursor::compiled)
        .collect();
    for scope in &scopes {
        super::held::set_apart(mutator, *scope);
    }
    let set_apart = mutator.jit.statistics.frames_set_apart - set_apart;
    SET_APART.set(SET_APART.get() + set_apart);
    let (after, _) = read_every_scope(mutator);
    hold_to_the_same(&before, &after);
    for scope in &after {
        assert!(scope.runs_on.is_some());
        assert!((scope.registers.iter()).all(|(_, held)| held.is_ok()));
    }
}

crate::for_each_lowering! {
    /// A frame that is set apart holds what it held, in every scope, and goes on
    /// from there as the interpreter's: whether it is rebuilt at once or at its
    /// callee's return, whatever way control takes into it or past it, and
    /// whatever moved or freed what it names meanwhile, under each mode that
    /// does.
    // spec: vm.activation.registers-apart
    // spec: vm.machine.leaving-frames
    // spec: vm.heap.roots-complete
    fn a_frame_set_apart_goes_on_from_there(lowering) {
        searching_each_way(|| {
            let mut interpreted = Subject::new(EVERY_WAY_PAST, lowering, false);
            interpreted.interpreter.set_jit_enabled(false);
            let answers = (0..7).map(|how| interpreted.send("run:", how).answer);
            let expected: Vec<i64> = answers.collect();
            let modes = [
                None,
                Some(StressMode::CollectNursery),
                Some(StressMode::CollectHeap),
                Some(StressMode::MoveObjects),
                Some(StressMode::LeaveCallers),
                Some(StressMode::CompactCode),
            ];
            let rebuilds: [Option<crate::jit::held::RebuildAtReturn>; 2] =
                [None, Some(rebuild_what_is_read)];
            let each_way = |mode| rebuilds.map(|rebuild| (mode, rebuild));
            for (mode, rebuild) in modes.into_iter().flat_map(each_way) {
                let mut subject = Subject::new(EVERY_WAY_PAST, lowering, true);
                subject.warm("run:", 0, expected[0]);
                subject.warm("run:", 1, expected[1]);
                if let Some(mode) = mode {
                    subject.interpreter.set_stress(mode, true);
                }
                SET_APART.set(0);
                subject.interpreter.enter(|mutator| {
                    mutator.jit.before_search = Some(set_every_frame_apart);
                    mutator.jit.rebuild_at_return = rebuild;
                });
                for how in 0..7 {
                    let answer = subject.send("run:", how).answer;
                    assert_eq!(answer, expected[usize::try_from(how).unwrap()], "{mode:?}, {how}");
                }
                subject.interpreter.enter(|mutator| {
                    mutator.jit.before_search = None;
                    mutator.jit.rebuild_at_return = None;
                });
                assert!(no_frame_leaves(&mut subject));
                if a_stress_mode_is_on() || lowering == Lowering::Reference || mode.is_some() {
                    continue;
                }
                assert!(SET_APART.get() > 20, "{}", SET_APART.get());
            }
        });
    }
}

/// `holding:` holds an array only a `WeakArray` names beside it and an integer,
/// both of which a test writes while a handler is searched for; it answers
/// whether the array it held was gone by a collection the handler had run above
/// it, and what it holds then.
const WRITTEN_FROM_ABOVE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | weak = platform kernel WeakArray new: 1. |
    ) (
      collect = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < 20] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^last
      )

      holding: value = (
        | held ::= {value}. count ::= value + 330. gone |
        weak at: 1 put: held.
        gone:: Exception new signal.
        ^gone * 10000 + ((held at: 1) * 1000) + count
      )

      public run: value = (
        ^[(self holding: value) + 0] on: Exception do: [:signalled |
          self collect.
          signalled resume: ((weak at: 1) = nil ifTrue: [1] ifFalse: [0])
        ]
      )
    ) : ()
"};

/// `holding:` hands a block that names its array to a `Keeper`, no Boolean,
/// which holds it, or forgets it at once where `forgets`; and signals. The
/// handler collects, and `run:` answers whether the array was gone.
const HELD_BY_A_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        weak = kernel WeakArray new: 1.
        keeper = Keeper new.
      |
    ) (
      class Keeper = Object new (| last |) (
        public ifTrue: action = (
          last:: action.
          ^nil
        )
        public forget = (last:: nil)
      )

      holding: value forgets: forgets = (
        | held ::= {value}. |
        weak at: 1 put: held.
        keeper ifTrue: [held:: held].
        forgets ifTrue: [keeper forget].
        ^Exception new signal + value
      )

      public run: value = (
        ^[(self holding: value forgets: value = 1) + 0] on: Exception do: [:signalled |
          kernel garbageCollect.
          signalled resume: ((weak at: 1) isNil ifTrue: [1] ifFalse: [0]) * 10
        ]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A frame that is set apart leaves to the blocks what the interpreter's
    /// would: a variable it needs no more lives as long as a block that names it.
    // spec: vm.activation.registers-apart
    // spec: vm.heap.shared-registers-traced-through-closures
    // spec: runtime.memory.variable-lifetime
    fn a_frame_set_apart_keeps_for_no_block_that_is_gone(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(HELD_BY_A_BLOCK, lowering, true);
            subject.warm("run:", 0, 0);
            subject.warm("run:", 1, 11);
            SET_APART.set(0);
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(set_every_frame_apart));
            for (value, answer) in [(0, 0), (1, 11), (0, 0)] {
                assert_eq!(subject.send("run:", value).answer, answer, "{value}");
            }
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            assert!(no_frame_leaves(&mut subject));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert!(SET_APART.get() >= 3, "{}", SET_APART.get());
        });
    }
}

/// Writes 555 over the 333 that `holding:` holds, and an array of 9 over its
/// array.
fn write_what_is_held(mutator: &mut crate::interpreter::Mutator<'_>) {
    let mut scope = super::held::innermost_running(mutator);
    let holding = Symbol::intern("holding:");
    while !matches!(
        scope.kind(&mutator.heap),
        crate::types::ActivationKind::Method(selector) if selector == holding
    ) {
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("it lies below");
    }
    let code = scope.code(&mutator.heap);
    let header = code.argument_count..code.argument_count + crate::bytecode::HEADER_REGISTERS;
    let past = usize::from(header.end) + code.registers_above_header();
    let needed: Vec<u16> = (header.end..u16::try_from(past).unwrap())
        .filter(|register| scope.place(&mutator.heap, *register) != crate::heap::walk::Place::Dead)
        .collect();
    let held: Vec<(u16, crate::Value<'_>)> = (needed.into_iter())
        .map(|register| (register, super::held::register(mutator, scope, register)))
        .collect();
    let number = (held.iter()).find(|(_, value)| value.as_small_integer() == Some(333));
    // Written already: a signal is searched for more than once.
    let Some((number, _)) = number else { return };
    let array = (held.iter()).find(|(_, value)| value.as_object().is_some());
    let written = crate::Value::small_integer(555);
    super::held::set_register(mutator, scope, *number, written);
    let class = mutator.builtin_class(crate::BuiltinClass::Array);
    let array_of_nine = (mutator.heap).allocate_array(class, &[crate::Value::small_integer(9)]);
    let written = crate::Value::object(array_of_nine);
    super::held::set_register(mutator, scope, array.expect("it holds one").0, written);
}

crate::for_each_lowering! {
    /// A variable written while its frame stands is what the frame goes on with,
    /// and what it held before is held no more: the frame's own words, which name
    /// it still, keep nothing.
    // spec: vm.activation.registers-apart
    // spec: runtime.memory.variable-lifetime
    fn a_variable_written_from_above_lets_go_of_what_it_held(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(WRITTEN_FROM_ABOVE, lowering, true);
            // The frame is looked for on the stack, which a suspension takes
            // apart.
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            subject.warm("run:", 3, 3_333);
            let before = subject.interpreter.jit_statistics().frames_set_apart;
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(write_what_is_held));
            let ran = subject.send("run:", 3);
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            assert_eq!(ran.answer, 19_555);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                return;
            }
            assert_eq!(ran.after.frames_set_apart, before + 1, "it stood");
        });
    }
}

/// The block `holding:` hands `twice:` signals, and so does `counting:`, which
/// makes no block, twice; each frame has variables no block of the program names.
/// A test puts blocks a debugger made over the frames in `made` meanwhile, at 1
/// one over `counting:`, at 2 over the block: each answers a block, which adds 10
/// to a variable each time it runs, the second to one of `holding:`, whose `Float`
/// it writes as well. The program
/// runs it once while the frame goes on, and `run:` once more after it returned.
/// The handler collects before it resumes.
const EVALUATED_BELOW: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | made ::= nil. kept = Array new: 2. |
    ) (
      collect = (
        | index ::= 0. last |
        last:: (Array new: 400000) size.
        [index < 20] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^last
      )

      askFor: index = (
        (made at: index) isNil ifTrue: [^0].
        kept at: index put: (made at: index) value.
        ^(kept at: index) value
      )

      again: index = (
        (kept at: index) isNil ifTrue: [^0].
        ^(kept at: index) value
      )

      twice: block = (
        block value: 1.
        ^block value: 2
      )

      counting: value = (
        | count ::= value + 330. |
        value > 0 ifTrue: [
          | gone |
          gone:: {value}.
          count:: count + (gone at: 1) - value.
        ].
        Exception new signal.
        self askFor: 1.
        Exception new signal.
        ^count
      )

      holding: value = (
        | held ::= {value}. raw ::= 0.5. other ::= value + 440. |
        raw:: raw * 1.0e-120.
        self twice: [:each |
          | mine ::= each. |
          Exception new signal.
          each = 1 ifTrue: [self askFor: 2].
          mine:: mine + each.
          mine
        ].
        (raw * 1.0e120) > 1.4 ifTrue: [other:: other + 1].
        ^((self counting: value) * 1000 + other) * 10 + (held at: 1)
      )

      public take: handed = (
        made:: handed.
        ^0
      )

      public run: value = (
        | answer |
        kept at: 1 put: nil.
        kept at: 2 put: nil.
        answer:: [(self holding: value) + 0] on: Exception do: [:signalled |
          self collect.
          signalled resume: 7
        ].
        ^(answer * 1000 + (self again: 1)) * 1000 + (self again: 2)
      )
    ) : ()
"};

/// What `evaluate_below` works with and found.
struct Made {
    /// The array `run:` takes the blocks from.
    blocks: crate::Root,
    holding: Rc<CompiledCode>,
    counting: Rc<CompiledCode>,
    /// Where each of the two frames stood then.
    opened_at: [u32; 2],
    /// Whether `counting:` was seen interpreted later on.
    went_on: bool,
    /// How many of the frames it made a block over stood in optimized code.
    stood: usize,
    /// How many of their registers held nothing, an ended temporary's.
    ended: usize,
}

thread_local! {
    static MADE: std::cell::RefCell<Option<Made>> = const { std::cell::RefCell::new(None) };
}

/// Makes a block over the innermost scope of `counting:`, or of the block
/// `holding:` hands on, as an evaluation in the frame does. Where it was made
/// already, the frame goes on interpreted since.
fn evaluate_below(mutator: &mut crate::interpreter::Mutator<'_>) {
    use crate::bytecode::HEADER_REGISTERS;
    use crate::bytecode::leftovers::Asked;
    use crate::debugger::{evaluation, stack::StackFrame};
    let mut made = MADE.take().expect("the test put it there");
    let mut scope = super::held::innermost_running(mutator);
    let (index, text) = loop {
        let code = scope.code(&mutator.heap);
        if Rc::ptr_eq(&code, &made.counting) {
            break (0, "[count:: count + 10. count]");
        }
        // The block it hands on, and not the handler `run:` has.
        if (made.holding.body().created_blocks())
            .any(|block| code.argument_count == 1 && Rc::ptr_eq(block.code, &code))
        {
            break (
                1,
                "[other:: other + 10. raw:: raw * 3.0. mine:: mine + 0. other]",
            );
        }
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("it lies below");
    };
    let blocks = mutator.fetch(&made.blocks).as_object().expect("an array");
    let there = mutator
        .heap
        .array_element(blocks, index)
        .expect("it has two");
    if there.as_object().is_none() {
        made.stood += usize::from(scope.compiled().is_some());
        let frame = StackFrame::of_scope(&mutator.heap, scope);
        let compiled = evaluation::compile_with(mutator, &frame, text, &[], |_, dialect| {
            evaluation::parsed(text, dialect)
        });
        let code = compiled.unwrap_or_else(|refusal| panic!("{refusal}")).code;
        let captured_frame = evaluation::opened_for(mutator, &frame, &code);
        let stopped = scope.code(&mutator.heap);
        let program_counter = scope.program_counter(&mutator.heap);
        let named = stopped.argument_count + HEADER_REGISTERS..stopped.local_count;
        let tainted = (mutator.heap)
            .registers_needed_no_more(&stopped, program_counter, Asked::Tainted)
            .to_vec();
        for register in tainted.into_iter().flatten() {
            if named.contains(&register) {
                assert!(mutator.heap.frame_local(captured_frame, register).is_nil());
                made.ended += 1;
            }
        }
        let closure = mutator.new_closure(crate::heap::NewClosure {
            code,
            captured_frame,
            copied: Vec::new(),
            feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
        });
        let blocks = mutator.fetch(&made.blocks).as_object().expect("an array");
        let closure = crate::Value::object(closure);
        assert!(mutator.heap.array_set_element(blocks, index, closure));
        made.opened_at[index] = program_counter;
    } else if scope.program_counter(&mutator.heap) != made.opened_at[index] && index == 0 {
        assert!(!scope.is_compiled(&mutator.heap), "it goes on interpreted");
        made.went_on = true;
    }
    MADE.set(Some(made));
}

crate::for_each_lowering! {
    /// A block made over a frame that stands, as an evaluation in it makes one,
    /// shares the frame's variables, and those of the frame that one's closure
    /// was made in: what it writes the frame goes on with, whether optimized code
    /// or baseline code held it, collections run in between, and once the frame
    /// returned the block still has them.
    // spec: vm.activation.registers-apart
    // spec: vm.activation.evaluation-retains-reached-frames
    // spec: vm.machine.written-frame-goes-on-interpreted
    fn a_block_a_debugger_made_shares_a_standing_frame_s_variables(lowering) {
        searching_each_way(|| {
            // What the frames go on with, and what the blocks answer
            // afterwards.
            let expected = ((343 * 1000 + 454) * 10 + 3) * 1_000_000 + 353 * 1_000 + 464;
            for (jit, optimizes, is_inlined) in [
                (false, false, true),
                (true, false, true),
                (true, true, true),
                (true, true, false),
            ] {
                for mode in [None, Some(StressMode::MoveObjects), Some(StressMode::CollectHeap)] {
                    // `twice:` is too heavy to inline, or not.
                    let more = "self yourself. ".repeat(if is_inlined { 0 } else { 40 });
                    assert_eq!(EVALUATED_BELOW.matches("block value: 1.").count(), 1);
                    let source = EVALUATED_BELOW
                        .replace("block value: 1.", &format!("{more}block value: 1."));
                    let mut subject = Subject::new(&source, lowering, optimizes);
                    // The frames are looked for on the stack, which a
                    // suspension takes apart.
                    subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                    // Under one, every variable is kept.
                    let _debugger = attach_unattended(&mut subject.interpreter);
                    subject.interpreter.set_jit_enabled(jit);
                    let made = subject.interpreter.enter(|mutator| {
                        let class = mutator.builtin_class(crate::BuiltinClass::Array);
                        let nil = crate::Value::nil();
                        let made = mutator.heap.allocate_array(class, &[nil, nil]);
                        mutator.stash(crate::Value::object(made))
                    });
                    let taken = subject.interpreter.send(
                        &subject.instance,
                        Symbol::intern("take:"),
                        std::slice::from_ref(&made),
                    );
                    expect_ok(taken, "take:");
                    let plain = ((333 * 1000 + 443) * 10 + 3) * 1_000_000;
                    if optimizes {
                        subject.warm("run:", 3, plain);
                    } else {
                        assert_eq!(subject.send("run:", 3).answer, plain);
                        assert_eq!(subject.send("run:", 3).answer, plain);
                    }
                    if let Some(mode) = mode {
                        subject.interpreter.set_stress(mode, true);
                    }
                    MADE.set(Some(Made {
                        blocks: made,
                        holding: body(&mut subject, "holding:"),
                        counting: body(&mut subject, "counting:"),
                        opened_at: [0; 2],
                        went_on: false,
                        stood: 0,
                        ended: 0,
                    }));
                    (subject.interpreter)
                        .enter(|mutator| mutator.jit.before_search = Some(evaluate_below));
                    let ran = subject.send("run:", 3);
                    subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                    let context = format!("{jit}, {optimizes}, {is_inlined}, {mode:?}");
                    assert_eq!(ran.answer, expected, "{context}");
                    assert!(no_frame_leaves(&mut subject));
                    let made = MADE.take().expect("it is there");
                    assert!(made.went_on, "{context}");
                    assert_eq!(made.ended > 0, lowering == Lowering::Optimized, "{context}");
                    if a_stress_mode_is_on() || lowering == Lowering::Reference || !optimizes {
                        continue;
                    }
                    assert_eq!(made.stood, 2, "{context}");
                }
            }
        });
    }
}

/// `under:` hands a block that keeps a variable of `under:`'s as many frames down
/// as its argument says, where the block signals.
const A_HOME_FAR_BELOW: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      down: depth over: block = (
        depth = 0 ifTrue: [^block value: 1].
        ^(self down: depth - 1 over: block) + 1
      )

      under: depth = (
        | mine ::= 5. |
        ^(self down: depth over: [:each | | own ::= each. | Exception new signal. mine:: mine + own. mine])
          * 1000 + mine
      )

      public run: depth = (
        ^[(self under: depth) + 0] on: Exception do: [:signalled | signalled resume: 0]
      )
    ) : ()
"};

thread_local! {
    /// The frames read by each evaluation `evaluate_far_above_the_home` made.
    static READ_BY_EACH: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Evaluates four times in the innermost block of the program's, what was read
/// forgotten before each, as a collection between two has it.
fn evaluate_far_above_the_home(mutator: &mut crate::interpreter::Mutator<'_>) {
    use crate::debugger::{evaluation, stack::StackFrame};
    const TEXT: &str = "mine:: mine + own. mine";
    let mut scope = super::held::innermost_running(mutator);
    while !(scope.runs_a_block(&mutator.heap)
        && scope.code(&mutator.heap).argument_count == 1
        && scope.captured(&mutator.heap).is_some())
    {
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("it lies below");
    }
    let named = scope.name().expect("it stands");
    let mut read = Vec::new();
    for _ in 0..4 {
        super::held::forget_what_was_read(mutator);
        let before = mutator.jit.statistics.frames_read;
        super::held::make_readable(mutator, named.frame(), false);
        let program_counter = scope.program_counter(&mutator.heap);
        let frame = StackFrame::of_scope(&mutator.heap, scope);
        let compiled = evaluation::compile_with(mutator, &frame, TEXT, &[], |_, dialect| {
            evaluation::parsed(TEXT, dialect)
        });
        let code = compiled.unwrap_or_else(|refusal| panic!("{refusal}")).code;
        let apart = mutator.jit.statistics.frames_set_apart;
        evaluation::opened_for(mutator, &frame, &code);
        // The block's own frame, where that stands, and the home's.
        assert!(mutator.jit.statistics.frames_set_apart - apart <= 2);
        assert_eq!(scope.program_counter(&mutator.heap), program_counter);
        read.push(mutator.jit.statistics.frames_read - before);
    }
    READ_BY_EACH.with_borrow_mut(|all| all.extend(read));
}

crate::for_each_lowering! {
    /// The first evaluation in a block whose home stands thousands of frames
    /// further down reads the frames down to it, and each later one the block's
    /// frame and the home alone, at their records; and none sets another frame
    /// apart than those two.
    // spec: vm.machine.standing-frames
    fn a_home_far_below_is_walked_to_once(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(A_HOME_FAR_BELOW, lowering, true);
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            let _debugger = attach_unattended(&mut subject.interpreter);
            let answer = |depth: i64| (6 + depth) * 1000 + 6;
            subject.warm("run:", 50, answer(50));
            for depth in [50, 10_000] {
                (subject.interpreter)
                    .enter(|mutator| mutator.jit.before_search = Some(evaluate_far_above_the_home));
                let ran = subject.send("run:", depth);
                subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                assert_eq!(ran.answer, answer(depth));
                assert!(no_frame_leaves(&mut subject));
                let read = READ_BY_EACH.take();
                assert!(read.len() >= 4);
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                assert!(read[0] >= depth.cast_unsigned() / 20, "{read:?}");
                assert!(read[1..].iter().all(|each| *each <= 3), "{read:?}");
            }
        });
    }
}

/// `under:` hands a block to `over:` that signals the first time it is run and
/// returns from `under:` the second; it never names `other`.
const A_HOME_LEFT_BY_ITS_BLOCK: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (| blocks |) (
      over: block = (
        block value: 1.
        ^(block value: 2) + 1
      )

      under: depth = (
        | other ::= depth + 40. |
        self over: [:each | each = 1 ifTrue: [Exception new signal] ifFalse: [^each]].
        ^other
      )

      public take: made = (blocks:: made. ^0)
      public run: depth = (
        ^[(self under: depth) + 0] on: Exception do: [:signalled | signalled resume: 0]
      )
      public after: ignored = (
        ^[(blocks at: 1) value value] on: Error do: [:signalled | signalled return: 0]
      )
    ) : ()
"};

thread_local! {
    static KEPT_BLOCK: std::cell::RefCell<Option<crate::Root>> =
        const { std::cell::RefCell::new(None) };
}

/// Keeps a block made in the innermost block of the program's, as an evaluation
/// there makes one, over a variable of its home that no block of the program names.
fn keep_a_block_over_the_home(mutator: &mut crate::interpreter::Mutator<'_>) {
    keep_a_block_over(mutator, |mutator, scope| {
        scope.runs_a_block(&mutator.heap) && scope.code(&mutator.heap).argument_count == 1
    });
}

/// Keeps a block made in the innermost method of two arguments, as an evaluation
/// there makes one.
fn keep_a_block_over_the_caller(mutator: &mut crate::interpreter::Mutator<'_>) {
    keep_a_block_over(mutator, |mutator, scope| {
        !scope.runs_a_block(&mutator.heap) && scope.code(&mutator.heap).argument_count == 2
    });
}

/// Puts a block that adds ten to `other` and answers it, made in the innermost
/// scope that `is_meant`, into the array the test holds.
fn keep_a_block_over(
    mutator: &mut crate::interpreter::Mutator<'_>,
    is_meant: impl for<'gc> Fn(
        &crate::interpreter::Mutator<'gc>,
        crate::heap::walk::ScopeCursor<'gc>,
    ) -> bool,
) {
    use crate::debugger::{evaluation, stack::StackFrame};
    const TEXT: &str = "[other:: other + 10. other]";
    let blocks = KEPT_BLOCK.take().expect("the test put it there");
    let mut scope = super::held::innermost_running(mutator);
    while !is_meant(mutator, scope) {
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("it lies below");
    }
    let frame = StackFrame::of_scope(&mutator.heap, scope);
    let compiled = evaluation::compile_with(mutator, &frame, TEXT, &[], |_, dialect| {
        evaluation::parsed(TEXT, dialect)
    });
    let code = compiled.unwrap_or_else(|refusal| panic!("{refusal}")).code;
    let captured_frame = evaluation::opened_for(mutator, &frame, &code);
    let closure = mutator.new_closure(crate::heap::NewClosure {
        code,
        captured_frame,
        copied: Vec::new(),
        feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
    });
    let array = mutator.fetch(&blocks).as_object().expect("an array");
    let closure = crate::Value::object(closure);
    assert!(mutator.heap.array_set_element(array, 0, closure));
    KEPT_BLOCK.set(Some(blocks));
}

crate::for_each_lowering! {
    /// A block a debugger made has the variables of the home of the block it was
    /// made in where a later run of that one leaves its home by a `^`, whose
    /// frames machine code pops itself: the program kept none of the variables.
    // spec: vm.activation.evaluation-retains-reached-frames
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_home_left_by_its_block_keeps_what_a_debugger_s_block_reaches(lowering) {
        searching_each_way(|| {
            for (jit, optimizes) in [(false, false), (true, false), (true, true)] {
                let mut subject = Subject::new(A_HOME_LEFT_BY_ITS_BLOCK, lowering, optimizes);
                // The frames are looked for on the stack, which a suspension
                // takes apart.
                subject.interpreter.set_stress(StressMode::SuspendFrames, false);
                // Under one, every variable is kept.
                let _debugger = attach_unattended(&mut subject.interpreter);
                subject.interpreter.set_jit_enabled(jit);
                let blocks = subject.interpreter.enter(|mutator| {
                    let class = mutator.builtin_class(crate::BuiltinClass::Array);
                    let made = mutator.heap.allocate_array(class, &[crate::Value::nil()]);
                    mutator.stash(crate::Value::object(made))
                });
                let taken = subject.interpreter.send(
                    &subject.instance,
                    Symbol::intern("take:"),
                    std::slice::from_ref(&blocks),
                );
                expect_ok(taken, "take:");
                subject.warm("run:", 3, 2);
                KEPT_BLOCK.set(Some(blocks));
                (subject.interpreter)
                    .enter(|mutator| mutator.jit.before_search = Some(keep_a_block_over_the_home));
                let ran = subject.send("run:", 3);
                subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
                KEPT_BLOCK.take();
                assert_eq!(ran.answer, 2, "{jit}, {optimizes}");
                assert_eq!(subject.send("after:", 0).answer, 53, "{jit}, {optimizes}");
            }
        });
    }
}

/// `under:from:` has `turn:from:in:` turn a loop, whose first turn, where `first`
/// is 0, signals and then runs `under:from:` until it has its copy.
const A_CALLER_OF_A_LOOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (| blocks |) (
      signal = (
        | round ::= 0. |
        Exception new signal.
        [round < 9] whileTrue: [self under: 9 from: 1. round:: round + 1]
      )

      turn: limit from: first in: unused = (
        | index ::= first. |
        [index < limit] whileTrue: [
          index = 0 ifTrue: [self signal].
          index:: index + 1
        ].
        ^index
      )

      under: limit from: first = (
        | other ::= limit + 40. turned |
        turned:: self turn: limit from: first in: nil.
        ^turned + other
      )

      public take: made = (blocks:: made. ^0)
      public warm: limit = (^self under: limit from: 1)
      public run: limit = (
        ^[self under: limit from: 0] on: Exception do: [:signalled | signalled resume: 0]
      )
      public after: ignored = (
        ^[(blocks at: 1) value value] on: Error do: [:signalled | signalled return: 0]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A method that stands in baseline code while a debugger makes a block in it
    /// keeps its variables for the block, though a loop of its callee's runs on
    /// into the method's copy, which inlines the loop: the copy keeps nothing for
    /// a block it does not make, and does not take the frame.
    // spec: vm.activation.evaluation-retains-reached-frames
    // spec: vm.machine.switch-into-optimized-code
    fn a_caller_a_debugger_made_a_block_in_enters_no_copy_that_keeps_nothing(lowering) {
        searching_each_way(|| {
            let mut subject = Subject::new(A_CALLER_OF_A_LOOP, lowering, false);
            // The frames are looked for on the stack, which a suspension takes
            // apart.
            subject.interpreter.set_stress(StressMode::SuspendFrames, false);
            let _debugger = attach_unattended(&mut subject.interpreter);
            let blocks = subject.interpreter.enter(|mutator| {
                let class = mutator.builtin_class(crate::BuiltinClass::Array);
                let made = mutator.heap.allocate_array(class, &[crate::Value::nil()]);
                mutator.stash(crate::Value::object(made))
            });
            let taken = subject.interpreter.send(
                &subject.instance,
                Symbol::intern("take:"),
                std::slice::from_ref(&blocks),
            );
            expect_ok(taken, "take:");
            subject.warm("warm:", 9, 58);
            subject.interpreter.set_stress(StressMode::OptimizeEarly, true);
            KEPT_BLOCK.set(Some(blocks));
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(keep_a_block_over_the_caller));
            let ran = subject.send("run:", 50);
            subject.interpreter.enter(|mutator| mutator.jit.before_search = None);
            KEPT_BLOCK.take();
            assert_eq!(ran.answer, 140);
            assert_eq!(subject.send("after:", 0).answer, 100);
        });
    }
}

/// `many:` recurses as deep as its argument says and signals there a hundred
/// times what a handler up there resumes, `far:` once what one at its foot
/// does, `again:` that a hundred times, and `past:` once past a handler at every
/// depth that takes none.
pub(super) const SEARCHES_AT_THE_TOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | signalled ::= 0. |
    ) (
      signal = (
        ^Exception new signal
      )

      near = (
        | index ::= 0. sum ::= 0. |
        [index < 100] whileTrue: [
          sum:: sum + ([self signal] on: Exception do: [:exception | exception resume: 1]).
          index:: index + 1.
        ].
        ^sum
      )

      down: depth near: isNear = (
        depth = 0 ifTrue: [^isNear ifTrue: [self near] ifFalse: [self signal]].
        ^(self down: depth - 1 near: isNear) + 1
      )

      public near: depth = (
        ^self down: depth near: true
      )

      under: depth = (
        depth = 0 ifTrue: [^self signal].
        ^([self under: depth - 1] on: Error do: [:error | 0]) + 1
      )

      public past: depth = (
        ^[self under: depth] on: Exception do: [:exception | exception resume: 100]
      )

      public far: depth = (
        ^[self down: depth near: false] on: Exception do: [:exception | exception resume: 100]
      )

      hundred = (
        | index ::= 0. sum ::= 0. |
        [index < 100] whileTrue: [
          sum:: sum + self signal.
          index:: index + 1.
        ].
        ^sum
      )

      above: depth = (
        depth = 0 ifTrue: [^self hundred].
        ^(self above: depth - 1) + 1
      )

      public again: depth = (
        ^[self above: depth] on: Exception do: [:exception | exception resume: 1]
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A walk goes from a frame it read to the one that returns to without a
    /// search, and reads what the code says of frames waiting at one address
    /// once: a signal that goes to a recursion's foot searches and reads
    /// descriptions as often at ten thousand frames as at five thousand, and so
    /// do a hundred one after another over the same frames.
    // spec: vm.machine.standing-frames
    fn a_walk_searches_for_no_frame_it_steps_to(lowering) {
        let mut subject = Subject::new(SEARCHES_AT_THE_TOP, lowering, true);
        subject.warm("far:", 50, 150);
        subject.warm("again:", 50, 150);
        let counted = |interpreter: &mut crate::Interpreter| {
            interpreter.enter(|mutator| {
                (
                    mutator.heap.read_frames().searches.get(),
                    mutator.jit.descriptions_read.get(),
                )
            })
        };
        for (selector, signals) in [("far:", 1), ("again:", 100)] {
            let mut counts = |depth: i64| {
                let before = counted(&mut subject.interpreter);
                let ran = subject.send(selector, depth);
                assert_eq!(ran.answer, depth + 100);
                let after = counted(&mut subject.interpreter);
                let frames = ran.after.frames_read - ran.before.frames_read;
                (after.0 - before.0, after.1 - before.1, frames)
            };
            let (few, many) = (counts(5_000), counts(10_000));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(few.2 >= 1_000, "{selector} {few:?}");
            assert!(many.2 <= 2 * few.2 + 100 * signals, "{selector} {few:?} {many:?}");
            assert!(many.0.abs_diff(few.0) <= 10 * signals, "{selector} {few:?} {many:?}");
            assert!(few.0 <= 100 * signals, "{selector} {few:?}");
            assert!(many.1 <= few.1 + 10 && few.1 <= 100, "{selector} {few:?} {many:?}");
        }
    }
}

crate::for_each_lowering! {
    /// A search reads the frames it looks at and none below: a hundred whose
    /// handler is near read as many at five thousand frames as at fifty, and
    /// one that goes to the recursion's foot each frame at most twice, for the
    /// two walks the kernel makes, although the search goes back into machine code
    /// between any two handlers it meets.
    // spec: vm.machine.standing-frames
    fn a_search_reads_the_frames_it_looks_at_and_no_other(lowering) {
        let mut subject = Subject::new(SEARCHES_AT_THE_TOP, lowering, true);
        subject.warm("near:", 50, 150);
        subject.warm("far:", 50, 150);
        subject.warm("past:", 50, 150);
        let mut read = |selector: &str, depth: i64| {
            let ran = subject.send(selector, depth);
            assert_eq!(ran.answer, depth + 100);
            ran.after.frames_read - ran.before.frames_read
        };
        let near = (read("near:", 50), read("near:", 5_000));
        let far = (read("far:", 50), read("far:", 5_000));
        let past = (read("past:", 50), read("past:", 2_000));
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert_eq!(near.0, near.1);
        assert!(far.0 > 0 && far.1 >= 1_000, "{far:?}");
        assert!(far.1 <= 2 * 5_010, "{far:?}");
        // A method, its `on:do:` and its block, which its caller may inline,
        // and what is read again of each handler: where the search goes on
        // from, its class, and to have it disabled and enabled.
        assert!(past.1 >= 4_000 && past.1 <= 2_000 * 12, "{past:?}");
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
            subject.interpreter.set_stress(StressMode::MoveObjects, moves);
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

/// `down:exits:` calls itself through `next:exits:`, which is too heavy to
/// inline, `depth` deep, and there sends what machine code leaves for the
/// interpreter as often as `few:` or `many:` says: an `Array`'s element past
/// its bounds, whose error a handler there takes.
const EXITS_AT_THE_TOP: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | numbers = {1. 2. 3}. |
    ) (
      fails: count = (
        | index ::= 0. caught ::= 0. |
        [index < count] whileTrue: [
          caught:: caught + ([numbers at: 7. 0] on: Error do: [:error | error return: 1]).
          index:: index + 1.
        ].
        ^caught
      )

      next: depth exits: count = (
        | last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        ^self down: depth - 1 exits: count
      )

      down: depth exits: count = (
        depth = 0 ifTrue: [^self fails: count].
        ^(self next: depth exits: count) + 1
      )

      public few: depth = (
        ^self down: depth exits: 10
      )

      public many: depth = (
        ^self down: depth exits: 200
      )
    ) : ()
"};

/// The steps down held stretches, and the stretches held, that `selector` took
/// with `depth`, which answers `answer`.
fn steps(subject: &mut Subject, selector: &str, depth: i64, answer: i64) -> (u64, u64) {
    let taken = |subject: &mut Subject| {
        (subject.interpreter).enter(|mutator| mutator.jit.stood_in.steps.get())
    };
    let before = taken(subject);
    let ran = subject.send(selector, depth);
    assert_eq!(ran.answer, answer);
    let held = ran.after.stretches_held - ran.before.stretches_held;
    (taken(subject) - before, held)
}

crate::for_each_lowering! {
    /// What an exit costs does not grow with what stands below it: two
    /// hundred errors signalled and taken at the top of a recursion take as
    /// many steps down the frames below at ten thousand frames as at forty.
    // spec: vm.machine.standing-frames
    fn an_exit_at_the_top_of_a_deep_recursion_walks_no_frame_below(lowering) {
        let mut subject = Subject::new(EXITS_AT_THE_TOP, lowering, true);
        subject.warm("few:", 20, 30);
        let shallow = steps(&mut subject, "many:", 20, 220);
        let deep = steps(&mut subject, "many:", 5_000, 5_200);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        assert!(deep.1 >= 200, "each error leaves the recursion standing: {deep:?}");
        assert_eq!(deep, shallow);
    }
}

/// `down:with:` calls itself through `next:with:`, which is too heavy to inline,
/// `depth` deep, and there runs the block it was handed, or hands it to
/// `take:at:`, as often as `turns` says: never for `few:`, and for `many:` and
/// `manyTaken:` often enough that a budget runs out, the block's, whose home
/// `many:` is, or that of `take:at:`, whose argument's home `manyTaken:` is.
/// `manyNear:` calls `near` there again and again, the home of a block whose
/// budget runs out two frames above it. Each answers 0.
const A_HOME_BELOW_A_RECURSION: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | turns ::= 0. takes ::= false. nearby ::= false. |
    ) (
      take: block at: index = (
        index < 0 ifTrue: [^block value: index].
        ^(index * 3) + (index * 5) + (index * 7) - (index * 15)
      )

      spin: block = (
        | index ::= 0. sum ::= 0. |
        [index < turns] whileTrue: [
          sum:: sum + (block value: index).
          index:: index + 1.
        ].
        ^sum
      )

      spinTaken: block = (
        | index ::= 0. sum ::= 0. |
        [index < turns] whileTrue: [
          sum:: sum + (self take: block at: index).
          index:: index + 1.
        ].
        ^sum
      )

      near = (
        ^self spin: [:value | (value * 3) - (value * 2) - value]
      )

      callNear = (
        | index ::= 0. sum ::= 0. |
        [index < 60] whileTrue: [
          sum:: sum + self near.
          index:: index + 1.
        ].
        ^sum
      )

      next: depth with: block = (
        | last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        ^self down: depth - 1 with: block
      )

      down: depth with: block = (
        depth = 0 ifTrue: [
          nearby ifTrue: [^self callNear].
          ^takes ifTrue: [self spinTaken: block] ifFalse: [self spin: block]
        ].
        ^self next: depth with: block
      )

      public few: depth = (
        turns:: 0.
        ^self down: depth with: [:value | 0]
      )

      public many: depth = (
        turns:: 3000.
        ^self down: depth with: [:value | (value * 3) - (value * 2) - value]
      )

      public manyTaken: depth = (
        turns:: 3000.
        takes:: true.
        ^self down: depth with: [:value | value]
      )

      public manyNear: depth = (
        turns:: 100.
        nearby:: true.
        ^self down: depth with: [:value | value]
      )
    ) : ()
"};

/// The requests a run made of the optimizing tier: each the body asked for, the
/// one whose budget ran out and why the walk between them ended.
#[derive(Clone, Default)]
struct Requests(Rc<std::cell::RefCell<Vec<(String, String, RecompileWalkEnd)>>>);

impl TraceSink for Requests {
    fn event(&mut self, event: &TraceEvent) {
        if let TraceEventKind::OptimizationRequested {
            spent_by, walk_end, ..
        } = &event.kind
        {
            let asked = event.body.as_ref().expect("a request is for a body");
            let request = (asked.name.clone(), spent_by.name.clone(), *walk_end);
            self.0.borrow_mut().push(request);
        }
    }
}

crate::for_each_lowering! {
    /// What the walk for the recompilee costs does not grow with what stands
    /// below the frame whose budget ran out: a home is looked for among the
    /// next ten frames alone, a block's and that of a block a method was
    /// handed, and a walk that finds one near reads ten frames below it at
    /// most, for a copy that inlined it. A run-out takes as many steps down the frames below at five thousand of
    /// them as at twenty, and the walk ends for the same reason.
    // spec: vm.machine.standing-frames
    fn a_run_out_reads_ten_frames_at_most_for_a_home_far_below(lowering) {
        for selector in ["many:", "manyTaken:", "manyNear:"] {
            let [shallow, deep] = [20, 5_000].map(|depth| {
                let mut subject = Subject::new(A_HOME_BELOW_A_RECURSION, lowering, true);
                subject.warm("few:", 20, 0);
                subject.interpreter.set_stress(StressMode::OptimizeEarly, false);
                subject.interpreter.set_optimization_budget(5_000);
                let requests = Requests::default();
                subject.interpreter.set_trace(
                    TraceSettings {
                        categories: TraceCategories::default().with(TraceCategory::Optimize),
                        filter: TraceFilter::everything(),
                        printing: Printing::default(),
                        print_filter: TraceFilter::everything(),
                        describe_bodies: false,
                    },
                    Box::new(requests.clone()),
                );
                let (steps, _) = steps(&mut subject, selector, depth, 0);
                (steps, requests.0.take())
            });
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert_eq!(deep, shallow, "{selector}");
            let asked = |body: &str, spent_by: &str, ends: &[RecompileWalkEnd]| {
                deep.1.iter().any(|(asked, spent, walk_end)| {
                    asked == body && spent == spent_by && (ends.is_empty() || ends.contains(walk_end))
                })
            };
            let found = match selector {
                "many:" => {
                    let block = "[] in Subject>>many:";
                    asked(block, block, &[RecompileWalkEnd::NoFramesBetween])
                }
                "manyTaken:" => {
                    let taking = "Subject>>take:at:";
                    asked(taking, taking, &[RecompileWalkEnd::NoFramesBetween])
                }
                _ => asked("Subject>>near", "[] in Subject>>near", &[]),
            };
            assert!(found, "{selector}: {deep:?}");
        }
    }
}

/// `down:until:` recurses through `step:until:`, which its copy inlines, and
/// takes an error at every thousandth depth, so that what lies below it stands
/// under a frame the interpreter goes on with; `run:` with 0 never ends it but
/// by the depth limit, whose error it takes, and answers how deep it was.
const TO_THE_LIMIT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | numbers = {1. 2. 3}. deepest ::= 0. |
    ) (
      fails = (
        ^[numbers at: 7. 0] on: Error do: [:error | error return: 1]
      )

      step: depth until: last = (
        ^(self down: depth + 1 until: last) + 1
      )

      down: depth until: last = (
        deepest:: depth.
        depth \\\\ 1000 = 999 ifTrue: [self fails].
        depth = last ifTrue: [^0].
        ^self step: depth until: last
      )

      public run: last = (
        | answer |
        deepest:: 0.
        answer:: [self down: 1 until: last] on: Error do: [:error | error return: 0].
        ^deepest + answer
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// Frames an exit left standing count and take room as the interpreter's
    /// do, each scope they inlined one: a recursion that leaves some standing
    /// again and again meets the depth limit where the interpreter's does,
    /// the search of its handler there needs no room to read them, and those
    /// the unwind rebuilds have theirs.
    // spec: vm.machine.standing-frames
    // spec: runtime.depth-limit
    fn a_rebuilt_frame_fits_at_the_depth_limit(lowering) {
        let mut interpreted = Subject::new(TO_THE_LIMIT, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let deepest = interpreted.send("run:", 0).answer;
        assert!(deepest > 40_000, "{deepest}");
        let mut subject = Subject::new(TO_THE_LIMIT, lowering, true);
        subject.warm("run:", 1_100, 2_199);
        for _ in 0..2 {
            let ran = subject.send("run:", 0);
            assert_eq!(ran.answer, deepest);
            assert!(no_frame_leaves(&mut subject));
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            assert!(after.stretches_held - before.stretches_held >= 40, "{after:?}");
            // The search reads each once, and the unwind takes nearly all off
            // the stack as they stand.
            let read = after.frames_read - before.frames_read;
            assert!(read >= 20_000, "{read}");
            let passed = after.frames_passed - before.frames_passed;
            assert!(passed >= 20_000, "{passed}");
            let peeled = after.frames_peeled - before.frames_peeled;
            assert!((1..=1_000).contains(&peeled), "{peeled}");
        }
    }
}

thread_local! {
    /// Whether `give_up_the_deepest` is still to free copies.
    static TO_GIVE_UP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What `ask_again` took: how many frames were told to leave, and the steps
    /// down held stretches until the copy was given up, and since.
    static ASKED: std::cell::Cell<Option<(u64, u64, u64)>> = const { std::cell::Cell::new(None) };
}

const ASKED_ABOVE: usize = 1_000;

/// Frees the copies of the code whose copy most held frames stand in, once
/// they are `ASKED_ABOVE`, so that it stays unlinked, and says whether it did.
/// Which method's copy that is, is the inliner's to say: of two that call each
/// other one stands for both, and a stress mode's compile may choose the other.
fn give_up_the_deepest(mutator: &mut crate::interpreter::Mutator<'_>) -> bool {
    if !TO_GIVE_UP.get() {
        return false;
    }
    let (_, most) = super::held::frames_held(mutator);
    let Some((code, _)) = most.filter(|(_, frames)| *frames >= ASKED_ABOVE) else {
        return false;
    };
    TO_GIVE_UP.set(false);
    super::leaving::act(mutator, invalidate(Rc::downgrade(&code)));
    assert!(!mutator.jit.unlinked.is_empty(), "frames stand in it");
    true
}

/// Gives up the copy the deepest frames stand in, and then asks a hundred
/// times which unlinked bodies may be reclaimed, as whoever unlinks another
/// does.
fn ask_again(mutator: &mut crate::interpreter::Mutator<'_>) {
    let counts = |mutator: &crate::interpreter::Mutator<'_>| {
        let leaving = mutator.jit.statistics.leaving_frames;
        (leaving, mutator.jit.stood_in.steps.get())
    };
    let before = counts(mutator);
    if !give_up_the_deepest(mutator) {
        return;
    }
    let told = counts(mutator);
    for _ in 0..100 {
        assert!(!mutator.jit.unlinked.is_empty(), "frames stand in it");
        mutator.reclaim_unlinked();
    }
    let since = counts(mutator).1 - told.1;
    ASKED.set(Some((told.0 - before.0, told.1 - before.1, since)));
}

crate::for_each_lowering! {
    /// A copy given up stays for as long as a frame stands in it, and whoever
    /// unlinks another asks about it again: a held stretch is walked once to
    /// learn where its frames stand, however often it is asked, and each frame
    /// is told to leave as control comes near.
    // spec: vm.machine.leaving-frames
    fn a_held_stretch_is_walked_once_however_often_copies_are_unlinked(lowering) {
        let mut subject = Subject::new(EXITS_AT_THE_TOP, lowering, true);
        subject.warm("few:", 20, 30);
        TO_GIVE_UP.set(true);
        ASKED.set(None);
        subject.interpreter.enter(|mutator| mutator.jit.before_resumption = Some(ask_again));
        let ran = subject.send("few:", 5_000);
        assert_eq!(ran.answer, 5_010);
        TO_GIVE_UP.set(false);
        assert!(no_frame_leaves(&mut subject));
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let (leaving, learning, asking) = ASKED.take().expect("the recursion was returned into");
        assert_eq!(leaving, 0, "no frame is told before control comes near");
        assert!((2_000..=10_000).contains(&learning), "{learning}");
        assert_eq!(asking, 0);
        let left = ran.after.exits_at_a_return - ran.before.exits_at_a_return;
        assert!(left >= 4_900, "{left} frames left their code");
    }
}

/// `EXITS_AT_THE_TOP`, each error taken in a method `fails:` calls, so that
/// between two of them the interpreter returns into the frames that stand and
/// the next exit makes a stretch nobody asked about. `fails:` is too heavy to
/// inline, so that its frame goes on in a copy of its own whatever becomes of
/// those below.
fn returns_and_exits() -> String {
    let old = "caught + ([numbers at: 7. 0] on: Error do: [:error | error return: 1]).";
    assert!(EXITS_AT_THE_TOP.contains(old));
    let fail = "fail = (\n    ^[numbers at: 7. 0] on: Error do: [:error | error return: 1]\n  )\n\n  \
                fails: count = (";
    let slots = "| index ::= 0. caught ::= 0. |";
    let line =
        "last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).";
    let heavy = format!(
        "| index ::= 0. caught ::= 0. last |\n    {}",
        [line; 4].join("\n    ")
    );
    (EXITS_AT_THE_TOP.replace(old, "caught + self fail."))
        .replace(slots, &heavy)
        .replace("fails: count = (", fail)
}

thread_local! {
    /// The body `patch_the_deepest` is still to free, as a breakpoint does.
    static TO_PATCH: std::cell::RefCell<Option<Weak<CompiledCode>>> =
        const { std::cell::RefCell::new(None) };
}

/// Frees the baseline code `ASKED_ABOVE` frames stand in as a breakpoint set in
/// its body does, once, compiles it again, and then asks a hundred times which
/// unlinked bodies may be reclaimed.
fn patch_the_deepest(mutator: &mut crate::interpreter::Mutator<'_>) {
    let steps = |mutator: &crate::interpreter::Mutator<'_>| mutator.jit.stood_in.steps.get();
    let (held, _) = super::held::frames_held(mutator);
    if held < ASKED_ABOVE {
        return;
    }
    let Some(code) = TO_PATCH.take().and_then(|code| code.upgrade()) else {
        return;
    };
    let lean = mutator.jit.installed(&code).expect("baseline code");
    let (base, literal_base) = (lean.feedback_base, lean.settings.literal_base);
    let method = lean.method.as_ref().and_then(Weak::upgrade);
    let leaving = mutator.jit.statistics.leaving_frames;
    let before = steps(mutator);
    super::free_for_patch(mutator, &code);
    super::give_up_for_patches(mutator, &[Rc::clone(&code)]);
    mutator.reclaim_unlinked();
    let learning = steps(mutator) - before;
    while !code.jit.is_compiled() {
        super::note_entry(
            &mut mutator.jit,
            &code,
            base,
            literal_base,
            method.as_ref(),
            crate::trace_events::CompileTrigger::Entry,
        );
    }
    super::after_compile_trigger(mutator);
    let before = steps(mutator);
    for _ in 0..100 {
        assert!(!mutator.jit.unlinked.is_empty(), "frames stand in it");
        mutator.reclaim_unlinked();
    }
    let told = mutator.jit.statistics.leaving_frames - leaving;
    ASKED.set(Some((told, learning, steps(mutator) - before)));
}

crate::for_each_lowering! {
    /// Baseline code a breakpoint freed under a deep stack is given up as a
    /// copy is: each frame that stands in it leaves it as control comes near
    /// and goes on interpreted, not in what the body was compiled to since, and
    /// the held stretch is walked once, however often it is asked about.
    // spec: vm.machine.leaving-frames
    // spec: vm.compiler.patched-slot-runs-original-once
    fn frames_of_baseline_code_freed_for_a_patch_go_on_interpreted(lowering) {
        let mut subject = Subject::new(EXITS_AT_THE_TOP, lowering, false);
        subject.warm("few:", 20, 30);
        let code = weak_body(&mut subject, "down:exits:");
        TO_PATCH.replace(Some(code));
        ASKED.set(None);
        (subject.interpreter)
            .enter(|mutator| mutator.jit.before_resumption = Some(patch_the_deepest));
        let ran = subject.send("few:", 5_000);
        assert_eq!(ran.answer, 5_010);
        TO_PATCH.take();
        assert!(no_frame_leaves(&mut subject));
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        let (leaving, learning, asking) = ASKED.take().expect("the recursion was returned into");
        assert_eq!(leaving, 0, "no frame is told before control comes near");
        assert!((5_000..=11_000).contains(&learning), "{learning}");
        assert_eq!(asking, 0);
        let left = ran.after.exits_at_a_return - ran.before.exits_at_a_return;
        assert!(left >= 4_900, "{left} frames left their code");
        let resumed = ran.after.resumed_entries - ran.before.resumed_entries;
        assert!(resumed <= 200, "{resumed} went on in machine code");
    }
}

thread_local! {
    /// What each time of asking in `ask_at_a_return` cost, beside how many
    /// frames were held.
    static ASKED_EACH_TIME: std::cell::RefCell<Vec<(u64, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// How often `ask_at_a_return` asks: every frame of the recursion comes back
/// through it.
const ASKED_AT_MOST: usize = 40;

/// Asks at each entry of a frame again, once the deepest frames were told to
/// leave, as whoever unlinks another body does.
fn ask_at_a_return(mutator: &mut crate::interpreter::Mutator<'_>) {
    give_up_the_deepest(mutator);
    if TO_GIVE_UP.get() || ASKED_EACH_TIME.with_borrow(Vec::len) >= ASKED_AT_MOST {
        return;
    }
    let (held, _) = super::held::frames_held(mutator);
    let before = mutator.jit.stood_in.steps.get();
    mutator.reclaim_unlinked();
    let steps = mutator.jit.stood_in.steps.get() - before;
    ASKED_EACH_TIME.with_borrow_mut(|asked| asked.push((steps, held as u64)));
}

crate::for_each_lowering! {
    /// Between two unlinkings the program may return into the frames that
    /// stand and leave them standing again, a stretch nobody asked about: the
    /// next unlinking walks what ran since, down to the mark the return left,
    /// and nothing below: forty unlinkings take as many steps past the first at
    /// ten thousand frames as at two thousand.
    // spec: vm.machine.leaving-frames
    fn an_unlinking_after_a_return_walks_what_ran_since(lowering) {
        let mut subject = Subject::new(&returns_and_exits(), lowering, true);
        subject.warm("few:", 20, 30);
        (subject.interpreter).enter(|mutator| mutator.jit.before_resumption = Some(ask_at_a_return));
        let mut steps_at = |depth: i64| {
            TO_GIVE_UP.set(true);
            ASKED_EACH_TIME.take();
            let steps = |subject: &mut Subject| {
                (subject.interpreter).enter(|mutator| mutator.jit.stood_in.steps.get())
            };
            let before = steps(&mut subject);
            assert_eq!(subject.send("few:", depth).answer, depth + 10);
            TO_GIVE_UP.set(false);
            assert!(no_frame_leaves(&mut subject));
            let all = steps(&mut subject) - before;
            (ASKED_EACH_TIME.take(), all)
        };
        let (shallow, all_shallow) = steps_at(2_000);
        let (deep, all_deep) = steps_at(10_000);
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            return;
        }
        for asked in [&shallow, &deep] {
            assert_eq!(asked.len(), ASKED_AT_MOST, "{asked:?}");
            for (steps, _) in asked {
                assert!(*steps <= 80, "{asked:?}");
            }
            assert!(asked.iter().any(|(steps, _)| *steps > 10), "{asked:?}");
        }
        assert!(deep[0].1 >= 9_000, "{deep:?}");
        // What a run takes grows with its depth, and with nothing else.
        assert!(all_deep <= 6 * all_shallow, "{all_shallow} and {all_deep}");
    }
}

/// `below:how:` stands as deep as it is told below `home:how:`, and
/// `above:then:how:` two hundred deep above it, at whose top the interpreter
/// takes an error and returns into them all; then it goes past them to
/// `home:how:`, by its block's non-local return for 0 and by an error for 1.
const GOES_FAR_DOWN: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | numbers = {1. 2. 3}. |
    ) (
      fail = (
        ^[numbers at: 7. 0] on: Error do: [:error | error return: 1]
      )

      above: depth then: action how: how = (
        | last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        depth = 0 ifTrue: [
          self fail.
          how = 1 ifTrue: [Error new signal].
          ^action value: 3
        ].
        ^(self above: depth - 1 then: action how: how) + 1
      )

      home: depth how: how = (
        | last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        how = 1 ifTrue: [
          ^[self above: depth then: nil how: how] on: Error do: [:error | error return: 3]
        ].
        self above: depth then: [:value | ^value] how: how.
        ^0
      )

      below: depth how: how = (
        | last |
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        last:: ((depth max: 1) max: (depth max: 2)) max: ((depth max: 3) max: (depth max: 4)).
        depth = 0 ifTrue: [^self home: 200 how: how].
        ^(self below: depth - 1 how: how) + 1
      )

      public cuts: depth = (
        ^self below: depth how: 0
      )

      public unwinds: depth = (
        ^self below: depth how: 1
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A return past the mark, by the cut or by the unwinder, finds the frame
    /// it comes back into, whose copy was given up, and has it and every one
    /// below leave, each at its callee's return.
    // spec: vm.machine.leaving-frames
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_return_past_the_mark_comes_back_into_frames_that_leave(lowering) {
        for selector in ["cuts:", "unwinds:"] {
            let mut subject = Subject::new(GOES_FAR_DOWN, lowering, true);
            subject.warm(selector, 20, 23);
            TO_GIVE_UP.set(true);
            ASKED_EACH_TIME.take();
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_resumption = Some(ask_at_a_return));
            let ran = subject.send(selector, 2_000);
            assert_eq!(ran.answer, 2_003, "{selector}");
            assert!(no_frame_leaves(&mut subject), "{selector}");
            TO_GIVE_UP.set(false);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let (before, after) = (ran.before, ran.after);
            let asked = ASKED_EACH_TIME.take();
            assert!(asked[0].1 > 2_100, "{selector}: {asked:?}");
            assert_eq!(after.cuts > before.cuts, selector == "cuts:", "{after:?}");
            let left = after.exits_at_a_return - before.exits_at_a_return;
            assert!((1_900..=2_300).contains(&left), "{selector}: {left}");
        }
    }
}

/// `deep:do:` stands as deep as it is told, each frame with an object, a
/// `Float` it never made an object of and a block over its own variables, and
/// runs `action` at the top; each frame that finds afterwards what it held
/// counts. Each case has something else happen there, above frames that stand:
/// `run:` answers what it came to.
const ABOVE_STANDING_FRAMES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        numbers = {1. 2. 3}.
        tiny = 1.0e-120.
        found ::= 0.
        unwound ::= 0.
        kept ::= nil.
        worker ::= Worker number: 3.
        installs ::= 0.
      |
    ) (
      class Held number: count = Object new (
        | public number = count. |
      ) ()

      class Base = Object new () (
        public named: count = (^count + 1)
      )

      class Worker number: count = Base new (
        | public number ::= count. |
      ) (
        mine: count = (^count + number)

        public named: count = (^count + 100)

        public stand: depth on: subject do: action = (
          | answer |
          subject weigh: depth.
          answer:: depth = 0
            ifTrue: [action value]
            ifFalse: [self stand: depth - 1 on: subject do: action].
          subject weigh: depth.
          ^answer + (mine: 1) + (super named: depth) + (self named: depth)
        )
      )

      public weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      fill: count = (
        | index ::= 0. last |
        [index < count] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^index
      )

      deep: depth do: action = (
        |
          held = Held number: depth.
          block = [:add | held number + add].
          raw ::= 0.1.
          answer
        |
        raw:: raw * tiny.
        self weigh: depth.
        answer:: depth = 0
          ifTrue: [action value]
          ifFalse: [self deep: depth - 1 do: action].
        raw:: raw * 1.0e120.
        (raw > 0.09 and: [raw < 0.11]) ifTrue: [
          (block value: 1) = (depth + 1) ifTrue: [found:: found + 1].
        ].
        ^answer
      )

      guarded: depth do: action = (
        ^[self weigh: depth.
          depth = 0
            ifTrue: [action value]
            ifFalse: [self guarded: depth - 1 do: action]] ensure: [unwound:: unwound + 1]
      )

      taken = (
        ^self deep: 4 do: [
          ([numbers at: 7. 0] on: Error do: [:error | error return: 5]) + (self fill: 9)]
      )

      passed = (
        ^[self deep: 4 do: [numbers at: 7. 1]] on: Error do: [:error |
          self fill: 9. error return: 11]
      )

      resumed = (
        ^[self deep: 4 do: [(Exception new signal) + 1]] on: Exception do: [:signalled |
          self fill: 9. signalled resume: 20]
      )

      retried = (
        | tries ::= 0. |
        ^[self deep: 4 do: [
            tries:: tries + 1.
            tries < 3 ifTrue: [numbers at: 7].
            tries]] on: Error do: [:error | error retry]
      )

      left = (
        self deep: 4 do: [self fill: 9. ^31].
        ^0
      )

      leftGuarded = (
        self guarded: 4 do: [self deep: 2 do: [numbers at: 2. ^41]].
        ^0
      )

      passedGuarded = (
        ^[self guarded: 4 do: [self deep: 2 do: [numbers at: 7. 1]]]
          on: Error do: [:error | error return: 51 + unwound]
      )

      shared: depth = (
        | sum ::= 1. part ::= 0.5. list ::= nil. add answer |
        add:: [:value |
          sum:: sum + value.
          part:: part * 2.0.
          list:: {sum. part}.
          sum].
        self weigh: depth.
        answer:: self deep: 3 do: [
          add value: 2.
          ([numbers at: 7. 0] on: Error do: [:error | error return: (add value: 3)]) + (self fill: 9)].
        sum:: sum + 1.
        add value: 10.
        kept:: add.
        ^(answer * 1000) + sum + (list at: 1) + ((part = 4.0) ifTrue: [500] ifFalse: [0])
      )

      later = (
        ^self deep: 3 do: [kept value: 1]
      )

      install = (
        | builder |
        builder:: (ClassMirror reflecting: Worker) mixin declaration asBuilder.
        installs:: installs + 1.
        builder header source: (installs \\\\ 2 = 0
          ifTrue: ['class Worker number: count = Base new (| public number ::= count. |)']
          ifFalse: ['class Worker number: count = Base new (| public more ::= 5. public number ::= count. |)']).
        builder install.
        ^self fill: 9
      )

      installed = (
        ^worker stand: 3 on: self do: [self deep: 2 do: [self install]]
      )

      case: number = (
        number = 1 ifTrue: [^self taken].
        number = 2 ifTrue: [^self passed].
        number = 3 ifTrue: [^self resumed].
        number = 4 ifTrue: [^self retried].
        number = 5 ifTrue: [^self left].
        number = 6 ifTrue: [^self leftGuarded].
        number = 7 ifTrue: [^self passedGuarded].
        number = 8 ifTrue: [^self shared: 3].
        number = 9 ifTrue: [^self later].
        ^self installed
      )

      public run: number = (
        | answer |
        found:: 0.
        unwound:: 0.
        answer:: self case: number.
        ^(answer * 10000) + (found * 100) + unwound
      )
    ) : ()
"};

/// What each round of the ten cases answers in turn.
fn answers_above_standing_frames(subject: &mut Subject) -> Vec<i64> {
    (0..12)
        .flat_map(|_| 1..=10)
        .map(|case| subject.send("run:", case).answer)
        .collect()
}

crate::for_each_lowering! {
    /// Whatever runs above frames that stand -- an error taken there or by a
    /// handler below them, one resumed or retried, an `ensure:` on the way, a
    /// return past them, a block over their variables, kept past their end, an
    /// install that gives their receiver other slots --, the program answers
    /// what it answers interpreted, under every stress mode that frees, moves
    /// or leaves code or copies the stack, alone and in pairs.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.leaving-frames
    // spec: vm.machine.observers-after-exit
    fn optimized_code_answers_alike_whatever_runs_above_its_frames(lowering) {
        let modes = [
            None,
            Some(StressMode::ForceDeopts),
            Some(StressMode::LeaveCallers),
            Some(StressMode::InterpretCallees),
            Some(StressMode::DiscardOptimized),
            Some(StressMode::CompactCode),
            Some(StressMode::MoveObjects),
            Some(StressMode::SuspendFrames),
        ];
        let mut interpreted = Subject::new(ABOVE_STANDING_FRAMES, lowering, false);
        interpreted.interpreter.set_jit_enabled(false);
        let expected = answers_above_standing_frames(&mut interpreted);
        // Worked out by hand from the program.
        assert_eq!(
            expected[..10],
            [
                140_500, 110_000, 210_500, 30_500, 310_000, 410_005, 510_005, 155_340_400,
                180_400, 4_410_300,
            ]
        );
        for (first, one) in modes.into_iter().enumerate() {
            for other in &modes[first..] {
                let mut subject = Subject::new(ABOVE_STANDING_FRAMES, lowering, true);
                subject.interpreter.set_stress(StressMode::OptimizeEarly, true);
                for mode in [one, *other].into_iter().flatten() {
                    subject.interpreter.set_stress(mode, true);
                }
                let answered = answers_above_standing_frames(&mut subject);
                for (number, (answer, wanted)) in answered.iter().zip(&expected).enumerate() {
                    let (round, case) = (number / 10, number % 10 + 1);
                    assert_eq!(answer, wanted, "{one:?}, {other:?}: case {case}, round {round}");
                }
                assert!(no_frame_leaves(&mut subject));
                let statistics = subject.interpreter.jit_statistics();
                if a_stress_mode_is_on() || lowering == Lowering::Reference {
                    continue;
                }
                assert!(statistics.stretches_held > 0, "{one:?}, {other:?}");
            }
        }
    }
}

/// `stand:` stands in recursion below the error `top` signals and takes. Each
/// frame, its callee returned, sends `rare:` where `leaving` says so: its
/// optimized code, which never saw it run, traps for it, and its baseline code
/// leaves it to the interpreter, since the setter of the slot
/// `doesNotUnderstand` answers it.
const OLD_CODE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        numbers = {1. 2. 3}.
        leaving ::= 0.
        wanted ::= 0.
        doesNotUnderstand ::= nil.
      |
    ) (
      weigh: value = (
        | last |
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^last
      )

      top = (
        leaving:: wanted.
        ^[numbers at: 7. 0] on: Error do: [:error | error return: 1]
      )

      stand: depth = (
        | answer |
        self weigh: depth.
        answer:: depth = 0 ifTrue: [self top] ifFalse: [self stand: depth - 1].
        leaving = 1 ifTrue: [self rare: depth].
        ^answer + 1
      )

      public run: what = (
        leaving:: 0.
        wanted:: what.
        ^self stand: 30
      )
    ) : ()
"};

thread_local! {
    /// The body `compile_again` gives up and compiles again, once.
    static TO_COMPILE_AGAIN: std::cell::RefCell<Option<Weak<CompiledCode>>> =
        const { std::cell::RefCell::new(None) };
}

/// Abandons the body a test named, as for its exits, revives it and compiles
/// it again, with its optimized code where it had some, while frames stand in
/// what it had.
fn compile_again(mutator: &mut crate::interpreter::Mutator<'_>) {
    let stands = |mutator: &mut crate::interpreter::Mutator<'_>, code: &Rc<CompiledCode>| {
        super::held::bodies(mutator).into_iter().any(|body| {
            let code_of = mutator.jit.bodies[body as usize].code.upgrade();
            code_of.is_some_and(|each| Rc::ptr_eq(&each, code))
        })
    };
    let named = TO_COMPILE_AGAIN.with_borrow(|code| code.as_ref().and_then(Weak::upgrade));
    let Some(code) = named.filter(|code| stands(mutator, code)) else {
        return;
    };
    TO_COMPILE_AGAIN.take();
    let lean = mutator.jit.installed(&code).expect("baseline code");
    let (base, literal_base) = (lean.feedback_base, lean.settings.literal_base);
    let method = lean.method.as_ref().and_then(Weak::upgrade);
    let optimized = mutator.jit.has_optimized_code(&code);
    super::abandon(mutator, &code);
    while !code.jit.is_compiled() {
        super::note_entry(
            &mut mutator.jit,
            &code,
            base,
            literal_base,
            method.as_ref(),
            crate::trace_events::CompileTrigger::Entry,
        );
    }
    super::after_compile_trigger(mutator);
    if optimized {
        let request = super::OptimizationRequest::uncustomized(&code);
        mutator.jit.optimization_requests.push(request);
        super::optimize_requested(mutator);
        assert!(mutator.jit.optimized(&code).is_some());
    }
}

crate::for_each_lowering! {
    /// What a frame does in code that was given up and compiled anew while it
    /// stood says nothing of the new code: neither its exits nor its traps
    /// count against it.
    // spec: vm.machine.standing-frames
    fn a_frame_in_old_code_counts_nothing_against_the_new(lowering) {
        for optimizes in [false, true] {
            let mut subject = Subject::new(OLD_CODE, lowering, optimizes);
            subject.warm("run:", 0, 32);
            // Which counts no exit.
            subject.interpreter.set_stress(StressMode::CompileEarly, false);
            subject.interpreter.set_stress(StressMode::OptimizeEarly, false);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                assert_eq!(subject.send("run:", 1).answer, 32);
                continue;
            }
            let code = body(&mut subject, "stand:");
            TO_COMPILE_AGAIN.replace(Some(Rc::downgrade(&code)));
            subject.interpreter.enter(|mutator| {
                assert_eq!(mutator.jit.has_optimized_code(&code), optimizes);
                mutator.jit.before_resumption = Some(compile_again);
            });
            let ran = subject.send("run:", 1);
            assert_eq!(ran.answer, 32);
            assert!(TO_COMPILE_AGAIN.take().is_none(), "a frame was returned into");
            let (before, after) = (ran.before, ran.after);
            let left = if optimizes {
                after.traps - before.traps
            } else {
                after.pushes_refused - before.pushes_refused
            };
            assert!(left >= 20, "{after:?}");
            subject.interpreter.enter(|mutator| {
                assert!(mutator.jit.installed(&code).is_some(), "compiled again");
                // The few frames the handler's search had rebuilt went on in
                // the new code.
                let counted = u64::from(code.jit.exits.get());
                assert!(optimizes || counted + 20 <= left, "{counted}");
                assert_eq!(code.jit.optimized_traps.get(), 0);
                let copy = mutator.jit.optimized(&code);
                assert_eq!(copy.is_some(), optimizes, "the new copy stays");
                if let Some(copy) = copy {
                    assert_eq!(copy.exits.get(), 0);
                    assert!(copy.trapped_sites.borrow().is_empty());
                }
            });
        }
    }
}

/// Methods that hold, across a call that has a collection run, a `Float`
/// they never made an object of, in a variable that by then only a block
/// naming it by reference reads: one a conditional is handed where its
/// condition is no Boolean. `returns:` holds it until it returns, and the
/// methods `joins` writes until their other way has bound the variable to
/// `nil`. The condition of `boolean:` is a Boolean always, so that its code
/// makes no such block; that of `odd:` is an `Odd` for the kind 1, whose
/// blocks the compile eliminates; and that of `keeper:` a `Keeper`, which
/// keeps the block without running it, so that the frame goes on in its
/// optimized code, `disturb:` reads the variable through the block under the
/// call, and the method reads it so again. Each answers 1 where it found
/// what it held.
fn for_blocks_alone() -> String {
    let joins = |name: &str| {
        indoc! {"
            NAME: kind = (
              | f ::= 2.25. |
              (NAMEs at: kind + 1) ifTrue: [f] ifFalse: [f:: 1.5. f].
              f:: (kind + 3) asFloat * tiny.
              kind = 2 ifTrue: [f:: nil] ifFalse: [self disturb: kind].
              self disturb: kind.
              kept isNil ifTrue: [^1].
              ^(kept value == seen and: [seen = (4.0 * tiny)]) ifTrue: [1] ifFalse: [0]
            )

        "}
        .replace("NAME", name)
        .lines()
        .map(|line| format!("  {line}\n"))
        .collect::<String>()
    };
    indoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            tiny = 1.0e-130.
            seen ::= nil.
            kept ::= nil.
            last ::= nil.
            booleans = {false. true. false}.
            odds = {false. Odd new. false}.
            keepers = {false. Keeper new. false}.
          |
        ) (
          class Odd = Object new () (
            public ifTrue: first ifFalse: second = (
              ^first value
            )
          )

          class Keeper = Object new () (
            public ifTrue: first ifFalse: second = (
              kept:: first.
              ^1
            )
          )

          weigh: value = (
            | last |
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            ^last
          )

          disturb: value = (
            | index ::= 0. last |
            kept isNil ifFalse: [seen:: kept value].
            last:: (Array new: 400000) size.
            [index < 20] whileTrue: [
              last:: {index. index. index. index}.
              index:: index + 1.
            ].
            self weigh: index.
            self weigh: last size.
            ^value
          )

          returns: kind = (
            | f ::= 2.25. block ::= nil. |
            block:: [:value | (self disturb: 4) + kind + value].
            kind = 0
              ifTrue: [f:: f * tiny. f:: f * 1.0e130]
              ifFalse: [last:: block].
            ^(self weigh: (block value: 1)) - kind - 4
          )

        JOINS  public run: count = (
            | sum ::= 0. |
            0 to: 2 do: [:kind |
              sum:: sum + (self returns: kind).
              sum:: sum + (self boolean: kind).
              sum:: sum + (self odd: kind).
              sum:: sum + (self keeper: kind).
              kept:: nil.
            ].
            ^sum
          )
        ) : ()
    "}
    .replace("JOINS", &["boolean", "odd", "keeper"].map(joins).concat())
}

crate::for_each_lowering! {
    /// A register that only a block naming it by reference may still read
    /// keeps no `Float` for a frame that made no such block: the collector
    /// drops its word under the standing frame, and the frame returns and goes
    /// on through merges without it. A frame that made the block keeps the
    /// `Float` there, which the collection moved.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.float-shadow
    fn a_word_only_a_block_reads_is_read_only_where_one_was_made(lowering) {
        for moves in [false, true] {
            let mut subject = Subject::new(&for_blocks_alone(), lowering, true);
            subject.interpreter.set_stress(StressMode::MoveObjects, moves);
            subject.warm("run:", 1, 12);
            let ran = subject.send("run:", 1);
            assert_eq!(ran.answer, 12, "{moves}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(ran.after.stands > ran.before.stands, "{:?}", ran.after);
            for selector in ["returns:", "boolean:", "odd:", "keeper:"] {
                copy_of(&mut subject, selector);
            }
        }
    }
}

/// `help:k:a:b:`, whose two block arguments raise the limit under which it is
/// inlined into the block that sends it, holds a `Float` as the methods of
/// `for_blocks_alone` do: its condition is an `Odd` for the kind 1, whose
/// blocks the compile eliminates, and a Boolean otherwise. Each round answers
/// the sum of the three kinds.
fn for_blocks_alone_inlined() -> String {
    indoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            tiny = 1.0e-130.
            odds = {false. Odd new. true}.
          |
        ) (
          class Odd = Object new () (
            public ifTrue: first ifFalse: second = (
              ^first value
            )
          )

          weigh: value = (
            | last |
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            ^last
          )

          disturb: value = (
            | index ::= 0. last |
            last:: (Array new: 400000) size.
            [index < 20] whileTrue: [
              last:: {index. index. index. index}.
              index:: index + 1.
            ].
            self weigh: index.
            self weigh: last size.
            ^value
          )

          help: x k: k a: one b: two = (
            | f ::= 1.5. |
            (odds at: k + 1) ifTrue: [f] ifFalse: [f:: 1.5. f].
            f:: x * tiny.
            k = 2 ifTrue: [f:: nil] ifFalse: [self disturb: k].
            ^k
          )

          public run: count = (
            | sum ::= 0. y ::= 2.5. |
            0 to: 2 do: [:k |
              sum:: sum + (self help: y k: k a: [k] b: [y]).
            ].
            ^sum
          )
        ) : ()
    "}
    .to_owned()
}

crate::for_each_lowering! {
    /// An inlined scope that evaluated a block naming its variable, which the
    /// compile eliminated, keeps nothing for it past that: its calls' maps list
    /// the variable where its own code still reads it, and there the `Float`
    /// comes through a collection the frame stands through, whether the scope
    /// evaluated the block or not.
    // spec: vm.machine.standing-frames
    // spec: vm.machine.float-shadow
    fn an_inlined_scopes_variable_outlives_the_block_that_named_it(lowering) {
        for moves in [false, true] {
            let mut subject = Subject::new(&for_blocks_alone_inlined(), lowering, true);
            subject.interpreter.set_stress(StressMode::MoveObjects, moves);
            subject.warm("run:", 1, 3);
            let ran = subject.send("run:", 1);
            assert_eq!(ran.answer, 3, "{moves}");
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(ran.after.stands > ran.before.stands, "{:?}", ran.after);
        }
    }
}

/// `guarded:` calls `on:do:`, whose register the search for a handler writes
/// while its frame stands, in a register the block's trap leaves the
/// interpreter above; the frame so leaves its code once the block returns.
/// `after:`, shaped alike, calls `victim:with:` where `on:do:` was called, whose
/// variable `kept` lies in the register that was written, and which traps for
/// 1 with no compiled frame above it.
const A_FRAME_AT_THE_SAME_PLACE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      class Note = Exception new () ()

      public guarded: signals = (
        ^[signals = 1 ifTrue: [Note new signal] ifFalse: [0]] on: Note do: [:note | note resume: 1]
      )

      public after: signals = (
        ^self itself victim: 10 with: signals
      )

      public victim: first with: second = (
        | kept = first + 1. |
        second = 1 ifTrue: [self never: first].
        ^kept + second
      )

      public victim: second = (
        ^(self victim: 10 with: second) + 0
      )

      itself = (
        ^self
      )

      never: value = (
        ^value
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// What was recorded of a frame that left its code goes with it: another
    /// frame that begins at the same place later, and exits with nothing above
    /// it, so that no walk is made, is written as its own code says.
    // spec: vm.machine.leaving-frames
    fn a_record_ends_with_its_frame(lowering) {
        let mut subject = Subject::new(A_FRAME_AT_THE_SAME_PLACE, lowering, true);
        subject.warm("guarded:", 0, 0);
        subject.warm("victim:", 0, 11);
        // `after:` runs interpreted, so that its call begins a stretch.
        subject.interpreter.set_stress(StressMode::OptimizeEarly, false);
        subject.interpreter.set_stress(StressMode::CompileEarly, false);
        let guarded = subject.send("guarded:", 1);
        assert_eq!(guarded.answer, 1);
        // Under the reference lowering no machine code waits for a call.
        let leaves = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        let left = |ran: &Ran| {
            ran.after.exits_at_a_return - ran.before.exits_at_a_return
        };
        if leaves {
            assert_eq!(left(&guarded), 1, "`on:do:` left its code at the block's return");
        }
        let after = subject.send("after:", 1);
        assert_eq!(after.answer, 12);
        if leaves {
            assert_eq!(after.after.exits - after.before.exits, 1, "`victim:with:` trapped");
        }
    }
}
