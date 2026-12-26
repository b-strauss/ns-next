//! Compiled frames that stand through a collection
//! (`docs/design/execution.md`, "Standing optimized frames"): which frames
//! stood, in which body and at what, read where only the crate can read it.

use indoc::indoc;

use super::Tier;
use super::optimizing::description::{DescribedPlace, Point, VirtualObject};
use super::standing::{AskedBy, STOOD, Stood};
use crate::interpreter::inline_cache::MethodSide;
use crate::interpreter::method_code;
use crate::{HostResult, HostSignal, Interpreter, JitStatistics, Lowering, Root, Symbol};

fn expect_ok(result: HostResult, what: &str) -> Root {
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
fn a_stress_mode_is_on() -> bool {
    std::env::vars_os().any(|(name, value)| {
        name.to_string_lossy().starts_with("NS_NEXT_STRESS_") && !value.is_empty() && value != "0"
    })
}

/// A program and what its runs did.
struct Subject {
    lowering: Lowering,
    optimizes: bool,
    interpreter: Interpreter,
    class: Root,
    instance: Root,
}

/// What a run answered, and what the JIT did meanwhile.
struct Ran {
    answer: i64,
    before: JitStatistics,
    after: JitStatistics,
    /// Each stretch that stood, its frames innermost first.
    stood: Vec<Vec<Stood>>,
}

impl Ran {
    /// How many stretches with a frame of `tier` in `subject`'s method
    /// `selector` stood. Nothing left machine code by an exit but where the
    /// reference lowering's sends do, each of which its machine code leaves
    /// to the interpreter.
    fn stood_in(&self, subject: &mut Subject, selector: &str, tier: Tier) -> usize {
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
    fn new(source: &str, lowering: Lowering, optimizes: bool) -> Subject {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = crate::SourceOrigin::File("test.ns".into());
        let resolved = crate::resolve(module, source.into(), origin)
            .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        interpreter.set_stress_caches(false);
        interpreter.set_stress_breakpoints(false);
        interpreter.set_stress_step(false);
        interpreter.set_jit_enabled(true);
        interpreter.set_jit_stress(true);
        // Two mebibytes past what a collection left, so that every array of
        // that size asks for the next.
        interpreter.set_collection_floor(1 << 20);
        interpreter.set_optimization_budget(i64::MAX);
        let class = interpreter.load_module(&resolved);
        let platform = interpreter.platform();
        let instance = expect_ok(
            interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
            "usingPlatform:",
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
    fn code(&mut self, selector: &str) -> crate::CodeId {
        let class = &self.class;
        let selector = Symbol::intern(selector);
        self.interpreter.enter(|mutator| {
            let code = method_code(mutator, class, MethodSide::Instance, selector);
            mutator.heap.code_id(&code.expect("the method"))
        })
    }

    fn send(&mut self, selector: &str, count: i64) -> Ran {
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
            .enter(|mutator| mutator.fetch(&answer).as_small_integer())
            .expect("an integer");
        Ran {
            answer,
            before,
            after: self.interpreter.jit_statistics(),
            stood: STOOD.take(),
        }
    }

    /// Sends `selector` with `count` until every body it runs has its
    /// feedback, and then its copy where the subject optimizes.
    fn warm(&mut self, selector: &str, count: i64, expected: i64) {
        for round in 0..24 {
            if round == 8 && self.optimizes {
                self.interpreter.set_optimize_stress(true);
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
const A_CALLER: &str = indoc! {"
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
          shadowed ::= 0.3.
          sum ::= 0.0.
          index ::= 0.
          answer
        |
        [index < 2] whileTrue: [
          raw:: raw * tiny.
          shadowed:: shadowed * tinier.
          floats at: 1 put: shadowed.
          answer:: self disturb: count.
          raw:: raw * 2.0.
          index:: index + 1.
        ].
        sum:: (raw * 1.0e240) + (shadowed * 1.0e260).
        ^(((answer = count ifTrue: [1] ifFalse: [0])
          + (sum > 0.69 ifTrue: [2] ifFalse: [0]))
          + (sum < 0.71 ifTrue: [4] ifFalse: [0]))
          + (((floats at: 1) == shadowed ifTrue: [8] ifFalse: [0])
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
    /// with what it held: an object, a `Float64` in its raw area, a `Float`
    /// with its shadow, and what a block it never made is made of.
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
        subject.interpreter.set_stress_moves(true);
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
        // `raw`: that of `shadowed`, made an object of, is its frame word.
        assert!(
            has(|place| matches!(
                place,
                DescribedPlace::Raw(_) | DescribedPlace::ShadowOrRaw { .. }
            )),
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

/// A loop that allocates and holds an object, a count and a `Float` it
/// computes, all in machine registers where optimized code runs it.
const A_LOOP: &str = indoc! {"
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
        for optimizes in [false, true] {
            let mut subject = Subject::new(A_DEAD_SLOT, lowering, optimizes);
            subject.warm("run:", 100, 9);
            let ran = subject.send("run:", 100);
            assert_eq!(ran.answer, 9);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            let tier = if optimizes {
                Tier::Optimized
            } else {
                Tier::Baseline
            };
            assert!(ran.stood_in(&mut subject, "caller:", tier) >= 3);
        }
    }
}

crate::for_each_lowering! {
    /// The blocks a frame leaves unmade at a poll are of the bodies they
    /// were, though the safepoint frees the copy that named those by their
    /// ids and then reclaims what nothing names: a block made afterwards by
    /// its id alone ran the body that was given the id next.
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.back-into-optimized-code
    fn a_block_left_unmade_at_a_poll_keeps_its_body(lowering) {
        let mut subject = Subject::new(A_DEAD_SLOT, lowering, true);
        subject.interpreter.set_invalidate_stress(true);
        for _ in 0..200 {
            assert_eq!(subject.send("run:", 100).answer, 9);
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
                remote.pause();
                let stopped = remote.next_event(TIMEOUT);
                assert!(matches!(stopped, Some(Event::Stopped { .. })), "{stopped:?}");
                remote.send(Command::StackTrace);
                let Some(Event::StackTrace(frames)) = remote.next_event(TIMEOUT) else {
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
