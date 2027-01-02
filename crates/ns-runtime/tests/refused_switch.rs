//! A frame its optimized copy refuses at a loop's head leads to a copy that
//! takes it (`docs/design/execution.md`, "A refused switch leads to a copy that
//! takes the frame"): what each refusal costs in tries and compiles, whose
//! compiles read it, and that the frames of the copy replaced go on.
#![cfg(ns_jit)]

mod support;
#[path = "support/unattended.rs"]
mod unattended;

use std::cell::RefCell;
use std::rc::Rc;

use indoc::{formatdoc, indoc};
use ns_runtime::trace_events::{
    Printing, TraceCategories, TraceCategory, TraceEvent, TraceEventKind, TraceFilter,
    TraceSettings, TraceSink,
};
use ns_runtime::{
    HostResult, HostSignal, Interpreter, JitStatistics, Lowering, Root, SourceOrigin, StressMode,
    Symbol, Value, ValueKind,
};
use unattended::attach_unattended;

/// The budget every body is armed with, in instructions.
const BUDGET: i64 = 5_000;

struct Collector(Rc<RefCell<Vec<TraceEvent>>>);

impl TraceSink for Collector {
    fn event(&mut self, event: &TraceEvent) {
        self.0.borrow_mut().push(event.clone());
    }
}

/// An instance of `source`'s class, every body compiled at its first entry and
/// optimized once it has run `BUDGET` instructions.
struct Subject {
    interpreter: Interpreter,
    instance: Root,
    events: Rc<RefCell<Vec<TraceEvent>>>,
}

impl Subject {
    fn new(source: &str, lowering: Lowering) -> Subject {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = SourceOrigin::File("test.ns".into());
        let resolved = ns_runtime::resolve(module, source.into(), origin).expect("resolve");
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        interpreter.set_jit_enabled(true);
        // Off whatever the environment says: a patched body is neither
        // optimized nor inlined.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
        }
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_optimization_budget(BUDGET);
        let events = Rc::new(RefCell::new(Vec::new()));
        interpreter.set_trace(
            TraceSettings {
                categories: TraceCategories::default().with(TraceCategory::Optimize),
                filter: TraceFilter::everything(),
                printing: Printing::default(),
                print_filter: TraceFilter::everything(),
                describe_bodies: false,
            },
            Box::new(Collector(Rc::clone(&events))),
        );
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        Subject {
            interpreter,
            instance,
            events,
        }
    }

    /// Sends `selector` with `arguments` and answers what it answers as the run
    /// loop's errors describe a value, an `Array`'s elements one by one.
    fn send(&mut self, selector: &str, arguments: &[i64]) -> Vec<String> {
        let arguments: Vec<Root> = arguments
            .iter()
            .map(|argument| self.interpreter.stash(Value::small_integer(*argument)))
            .collect();
        let sent = (self.interpreter).send(&self.instance, Symbol::intern(selector), &arguments);
        let answer = expect_ok(sent, selector);
        self.interpreter.enter(|mutator| {
            let value = mutator.fetch(&answer);
            let heap = mutator.heap();
            let elements = match value.kind() {
                ValueKind::Object(object) => heap.array_elements(object),
                _ => None,
            };
            elements.map_or_else(
                || vec![heap.describe(value)],
                |elements| {
                    (elements.into_iter())
                        .map(|element| heap.describe(element))
                        .collect()
                },
            )
        })
    }

    fn statistics(&self) -> JitStatistics {
        self.interpreter.jit_statistics()
    }

    /// The bytes of each copy of the body named so, in the order they were
    /// compiled.
    fn copies_of(&self, body: &str) -> Vec<usize> {
        (self.events.borrow().iter())
            .filter(|event| event.body.as_ref().is_some_and(|name| name.name == body))
            .filter_map(|event| match event.kind {
                TraceEventKind::Optimized { bytes, .. } => Some(bytes),
                _ => None,
            })
            .collect()
    }
}

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// Whether the counts are pinned here: under the optimized lowering, with no
/// stress mode, each of which changes which copy of a body runs when.
fn pins_the_tiers(lowering: Lowering) -> bool {
    lowering == Lowering::Optimized
        && !std::env::vars()
            .any(|(name, _)| name.starts_with("NS_NEXT_STRESS_") && name != "NS_NEXT_STRESS_SEED")
}

/// A loop whose variables, declared by `variables`, `turn` changes at the
/// 5,000th of `limit` turns, `run` answering what `answer` lists.
fn a_loop_that_turns(variables: &str, turn: &str, step: &str, answer: &str) -> String {
    formatdoc! {"
        class Subject = Object new () (
          make: index = (
            ^index printString
          )
          one: value = (
            ^value + 1
          )
          sumTo: limit with: given = (
            |
              {variables}
              sum ::= 0.
              index ::= 1.
            |
            [index <= limit] whileTrue: [
              index = 5000 ifTrue: [ {turn} ].
              {step}
              index:: index + 1.
            ].
            ^{{{answer}}}
          )
          public run = (
            ^self sumTo: 100000 with: 'given'
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// Each kind of refusal: a `Float` or a `LargeInteger` where the copy took a
    /// `SmallInteger`, another value where it took a constant, in a loop that
    /// inlines much and in one that does not, and a value of its own where it
    /// took another register's. The turn is one no compile had seen, so the
    /// frame leaves the copy there and is refused at the loop's head: once, for
    /// one compile, whose copy takes it.
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.switch-into-optimized-code
    fn a_refused_frame_goes_on_in_the_copy_that_replaces_the_one_that_refused(lowering) {
        let sum = "sum:: sum + 1.";
        let much = "sum:: (self one: (self one: sum)) - (self one: 0).";
        let programs = [
            ("", "sum:: 0.5.", sum, "sum", vec!["95001.5"]),
            ("large ::= 1152921504600000000.", "large:: large + 6846976.",
                "large:: large + 1. sum:: sum + 1.", "large. sum",
                vec!["1152921504606946976", "100000"]),
            ("found ::= nil.", "found:: self make: index.", sum, "found. sum",
                vec!["the String \"5000\"", "100000"]),
            ("found ::= nil.", "found:: self make: index.", much, "found. sum",
                vec!["the String \"5000\"", "100000"]),
            ("first ::= given. second ::= first.", "second:: self make: index.", sum,
                "first. second. sum", vec!["the String \"given\"", "the String \"5000\"", "100000"]),
        ];
        for (variables, turn, step, answer, expected) in programs {
            let source = a_loop_that_turns(variables, turn, step, answer);
            let mut subject = Subject::new(&source, lowering);
            assert_eq!(subject.send("run", &[]), expected, "{turn}");
            let statistics = subject.statistics();
            if pins_the_tiers(lowering) {
                assert_eq!(statistics.optimized_switch_refusals, 1, "{turn} {statistics:?}");
                assert_eq!(statistics.replaced_copies, 1, "{turn} {statistics:?}");
                assert_eq!(statistics.optimized_switches, 2, "{turn} {statistics:?}");
                assert_eq!(subject.copies_of("Subject>>sumTo:with:").len(), 2);
            }
        }
    }
}

/// `count:` runs its loop past a send in front of it that the copy was compiled
/// without: nothing had run it, so that the copy ends there and has no poll at
/// the loop's head.
const A_LOOP_BEHIND_A_SEND_THAT_NEVER_RAN: &str = indoc! {"
    class Subject = Object new () (
      class Base = (
        |
          doesNotUnderstand ::= nil.
        |
      ) ()
      class Counter = Base () (
        public count: limit = (
          |
            sum ::= 0.
          |
          super zork.
          [sum < limit] whileTrue: [ sum:: sum + 1. ].
          ^sum.
        )
      )
      public run = (
        ^Counter new count: 200000
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame at the head of a loop its copy lays out no way around is refused
    /// once, and what stands before the loop is compiled as run.
    // spec: vm.machine.refusal-is-feedback
    fn a_loop_reached_past_a_site_no_cache_saw_run_gets_its_poll(lowering) {
        let mut subject = Subject::new(A_LOOP_BEHIND_A_SEND_THAT_NEVER_RAN, lowering);
        assert_eq!(subject.send("run", &[]), ["200000"]);
        let statistics = subject.statistics();
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_switch_refusals, 1, "{statistics:?}");
            assert_eq!(statistics.replaced_copies, 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switches, 1, "{statistics:?}");
        }
    }
}

/// A loop of `limit` turns, each `apart` turns of which another of four
/// variables stops being `nil`.
const A_LOOP_WHOSE_VARIABLES_KEEP_TURNING: &str = indoc! {"
    class Subject = Object new () (
      make: number = (
        ^number + 1
      )
      sumTo: limit apart: apart = (
        |
          first ::= nil.
          second ::= nil.
          third ::= nil.
          fourth ::= nil.
          sum ::= 0.
          index ::= 1.
        |
        [index <= limit] whileTrue: [
          index = apart ifTrue: [ first:: self make: 1. ].
          index = (apart * 2) ifTrue: [ second:: self make: 2. ].
          index = (apart * 3) ifTrue: [ third:: self make: 3. ].
          index = (apart * 4) ifTrue: [ fourth:: self make: 4. ].
          sum:: sum + 1.
          index:: index + 1.
        ].
        ^{first. second. third. fourth. sum}
      )
      public limit: limit = (
        ^self sumTo: limit apart: 100000
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A loop that keeps turning costs two replacing compiles and no more. The
    /// first waits four times the copy's own wait after the refusal, the second
    /// four times that; the frame refused after them goes on in baseline code.
    // spec: vm.machine.refusal-is-feedback
    fn a_loop_s_head_asks_for_two_replacing_compiles_each_four_waits_later(lowering) {
        let mut subject = Subject::new(A_LOOP_WHOSE_VARIABLES_KEEP_TURNING, lowering);
        assert_eq!(subject.send("limit:", &[500_000]), ["2", "3", "4", "5", "500000"]);
        if !pins_the_tiers(lowering) {
            return;
        }
        let statistics = subject.statistics();
        assert_eq!(statistics.replaced_copies, 2, "{statistics:?}");
        assert!(statistics.optimized_switch_refusals >= 3, "{statistics:?}");
        assert_eq!(statistics.made_not_entrant, 0, "{statistics:?}");
        // The turn after which `counted` first reaches `count`, the loop run
        // afresh to each limit asked about.
        let turn_of = |counted: fn(&JitStatistics) -> u64, count: u64| {
            let (mut below, mut reached) = (0, 500_000);
            while reached - below > 1 {
                let limit = i64::midpoint(below, reached);
                let mut subject = Subject::new(A_LOOP_WHOSE_VARIABLES_KEEP_TURNING, lowering);
                subject.send("limit:", &[limit]);
                if counted(&subject.statistics()) >= count {
                    reached = limit;
                } else {
                    below = limit;
                }
            }
            reached
        };
        let wait = |count| {
            turn_of(|statistics| statistics.replaced_copies, count)
                - turn_of(|statistics| statistics.optimized_switch_refusals, count)
        };
        let (first, second) = (wait(1), wait(2));
        assert!((first * 7 / 2..=first * 9 / 2).contains(&second), "{first}, then {second}");
        // The plain wait, which a frame refused for good goes on trying at.
        let tried = turn_of(|statistics| statistics.optimized_switch_refusals, 4)
            - turn_of(|statistics| statistics.optimized_switch_refusals, 3);
        assert!((tried * 7 / 2..=tried * 9 / 2).contains(&first), "{tried}, then {first}");
    }
}

/// `count` loops of 30,000 turns one after another in one method, each with a
/// variable, `nil` before it, set at its 3,000th.
fn loops_that_turn(count: usize) -> String {
    let loops: String = (0..count)
        .map(|_| {
            "found:: nil. index:: 1. [index <= 30000] whileTrue: [ \
             index = 3000 ifTrue: [ found:: index printString. ]. \
             sum:: sum + 1. index:: index + 1. ]. sum:: sum + found size. "
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
          public run = (
            |
              found
              sum ::= 0.
              index ::= 1.
            |
            {loops}
            ^sum
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// The replacing compiles of a body grow with its loops and no faster: two a
    /// loop at most, here one for the loop the copy lays out no way around,
    /// since nothing had run what stands before it, and one for its variable;
    /// the first loop is there from the start.
    // spec: vm.machine.refusal-is-feedback
    fn a_body_is_replaced_twice_a_loop_at_most(lowering) {
        let compiles = [1, 2, 4, 8].map(|count| {
            let mut subject = Subject::new(&loops_that_turn(count), lowering);
            assert_eq!(subject.send("run", &[]), [(count * 30_004).to_string()]);
            subject.statistics().replaced_copies
        });
        if pins_the_tiers(lowering) {
            assert_eq!(compiles, [1, 3, 7, 15]);
        }
    }
}

/// `callTo:times:` inlines `sumTo:turningAt:`, refused before in a frame of
/// `First`'s at `turn`.
const A_LOOP_OF_TWO_CLASSES_AND_A_CALLER: &str = indoc! {"
    class Subject = Object new () (
      class Base = () (
        stepAt: index turningAt: turn = (
          ^index = turn ifTrue: [0.5] ifFalse: [1]
        )
        public sumTo: limit turningAt: turn = (
          |
            sum ::= 0.
            index ::= 1.
          |
          [index <= limit] whileTrue: [
            sum:: sum + (self stepAt: index turningAt: turn).
            index:: index + 1.
          ].
          ^sum
        )
        public callTo: limit times: times = (
          |
            last ::= 0.
            index ::= 1.
          |
          [index <= times] whileTrue: [
            last:: self sumTo: limit turningAt: 0.
            index:: index + 1.
          ].
          ^last
        )
      )
      class First = Base () () : ()
      class Second = Base () () : ()
      public turning: turn = (
        ^First new sumTo: 100000 turningAt: turn
      )
      public caller = (
        ^Second new callTo: 50 times: 2000
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// What a copy refused belongs to that copy: another class's, of a caller
    /// that inlines the loop, is compiled as if nothing had been refused there,
    /// byte for byte.
    // spec: vm.machine.refusal-is-feedback
    fn a_refusal_changes_no_copy_but_the_one_that_refused(lowering) {
        // At the last turn but one the frame ends before it could be refused.
        let caller = |turn: i64| {
            let mut subject = Subject::new(A_LOOP_OF_TWO_CLASSES_AND_A_CALLER, lowering);
            assert_eq!(subject.send("turning:", &[turn]), ["99999.5"]);
            let replaced = subject.statistics().replaced_copies;
            assert_eq!(subject.send("caller", &[]), ["50"]);
            (replaced, subject.copies_of("Subject/Base>>callTo:times:"))
        };
        let (replaced, bytes) = caller(5_000);
        let (unreplaced, plain) = caller(99_999);
        if pins_the_tiers(lowering) {
            assert_eq!((replaced, unreplaced), (1, 0));
            assert_eq!(bytes.len(), 1);
            assert_eq!(bytes, plain);
        }
    }
}

/// `count` variables declared as one value and turned together, by a send the
/// site records nothing of, since a slot named `doesNotUnderstand` answers it:
/// nothing but the refused frame says that they turned. Two classes run the
/// loop, each in a copy of its own.
fn a_loop_of_shared_variables(count: usize) -> String {
    let names: Vec<String> = (0..count).map(|index| format!("shared{index}")).collect();
    let pairs = || names.iter().zip(&names[1..]);
    let declared: String = pairs()
        .map(|(source, name)| format!("{name} ::= {source}. "))
        .collect();
    let turned: String = pairs()
        .map(|(source, name)| format!("{name}:: {source}. "))
        .collect();
    let (first, answered) = (&names[0], names.join(". "));
    formatdoc! {"
        class Subject = Object new () (
          class Base = (
            |
              doesNotUnderstand ::= nil.
            |
          ) ()
          class Counter = Base () (
            public loop: limit = (
              |
                {first} ::= 1 = 2.
                {declared}
                sum ::= 0.
                index ::= 1.
              |
              [index <= limit] whileTrue: [
                index = 2 ifTrue: [ {first}:: super zork. {turned} ].
                sum:: sum + 1.
                index:: index + 1.
              ].
              ^{{{answered}. sum}}
            )
          )
          class First = Counter () () : ()
          class Second = Counter () () : ()
          public first = (
            ^First new loop: 200000
          )
          public second = (
            ^Second new loop: 200000
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// Every register that turned is recorded at one refusal, those the copy
    /// holds to the first one's word among them, whose word still is that one's:
    /// however many share the value, one compile takes the frame.
    // spec: vm.machine.refusal-is-feedback
    fn registers_that_share_a_value_and_turn_together_cost_one_compile(lowering) {
        for count in [1, 3, 6] {
            let mut subject = Subject::new(&a_loop_of_shared_variables(count), lowering);
            let mut expected = vec!["an instance of First"; count];
            expected.push("200000");
            assert_eq!(subject.send("first", &[]), expected);
            if pins_the_tiers(lowering) {
                let statistics = subject.statistics();
                assert_eq!(statistics.optimized_switch_refusals, 1, "{count} {statistics:?}");
                assert_eq!(statistics.replaced_copies, 1, "{count} {statistics:?}");
                assert_eq!(statistics.optimized_switches, 1, "{count} {statistics:?}");
            }
        }
    }
}

ns_runtime::for_each_lowering! {
    /// What one class's copy refused is no feedback for another's: where the
    /// sites say nothing of the turn, the second copy is compiled as the first
    /// was, and refuses its own frame.
    // spec: vm.machine.refusal-is-feedback
    fn another_key_s_copy_is_compiled_as_if_nothing_was_refused(lowering) {
        let mut subject = Subject::new(&a_loop_of_shared_variables(1), lowering);
        let mut done = Vec::new();
        for (selector, turned) in [("first", "an instance of First"), ("second", "an instance of Second")] {
            assert_eq!(subject.send(selector, &[]), [turned, "200000"]);
            let statistics = subject.statistics();
            done.push((statistics.optimized_switch_refusals, statistics.replaced_copies));
        }
        if pins_the_tiers(lowering) {
            assert_eq!(done, [(1, 1), (2, 2)]);
        }
    }
}

/// `turning:deep:to:` calls itself in its loop, so that frames of one copy stand
/// one below another, and the innermost turns its variable; each goes on in its
/// loop once the one below has returned.
const A_RECURSION_WHOSE_INNERMOST_TURNS: &str = indoc! {"
    class Subject = Object new () (
      turning: turn deep: depth to: limit = (
        |
          kept ::= 0.
          sum ::= 0.
          index ::= 1.
        |
        [index <= limit] whileTrue: [
          depth = 0 ifTrue: [
            index = turn ifTrue: [ kept:: 0.5. ].
          ].
          index = 1 ifTrue: [
            depth > 0 ifTrue: [ sum:: sum + (self turning: turn deep: depth - 1 to: limit). ].
          ].
          sum:: sum + (Array new: 2) size.
          kept:: kept + 1.
          index:: index + 1.
        ].
        ^sum + (kept - limit) floor asInteger
      )
      public run = (
        | total ::= 0. index ::= 1. |
        [index <= 20] whileTrue: [
          total:: total + (self turning: 0 deep: 3 to: index * index).
          index:: index + 1.
        ].
        ^total + (self turning: 500 deep: 3 to: 3000)
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The copy is replaced while frames stand in it, each of which returns
    /// into it and goes on: the answer holds, and does under each stress mode
    /// that moves, collects, compacts, frees or steps meanwhile.
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.no-return-address-at-safepoint
    fn a_copy_is_replaced_while_frames_stand_in_it(lowering) {
        // The innermost ends with 2501.5 in `kept`, 498.5 below its limit.
        let expected = (4 * 2 * (2_870 + 3_000) - 499).to_string();
        let mut subject = Subject::new(A_RECURSION_WHOSE_INNERMOST_TURNS, lowering);
        assert_eq!(subject.send("run", &[]), [expected.as_str()]);
        let statistics = subject.statistics();
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.replaced_copies, 1, "{statistics:?}");
            assert!(statistics.stretches_held >= 1, "{statistics:?}");
        }
        // A debugger attached keeps every variable and is asked at each stop.
        let mut subject = Subject::new(A_RECURSION_WHOSE_INNERMOST_TURNS, lowering);
        let _remote = attach_unattended(&mut subject.interpreter);
        assert_eq!(subject.send("run", &[]), [expected.as_str()], "a debugger");
        #[cfg(debug_assertions)]
        for mode in [
            StressMode::MoveObjects,
            StressMode::CollectNursery,
            StressMode::CompactCode,
            StressMode::LeaveCallers,
            StressMode::InterpretCallees,
            StressMode::DiscardOptimized,
            StressMode::SuspendFrames,
            StressMode::StepDebugger,
        ] {
            let mut subject = Subject::new(A_RECURSION_WHOSE_INNERMOST_TURNS, lowering);
            subject.interpreter.set_stress(mode, true);
            assert_eq!(subject.send("run", &[]), [expected.as_str()], "{mode:?}");
        }
    }
}

/// An outer loop that sets `found` at its tenth turn and runs an inner loop
/// that does not touch it.
const NESTED_LOOPS: &str = indoc! {"
    class Subject = Object new () (
      public found = (
        |
          found ::= nil.
          index ::= 1.
          inner ::= 1.
          sum ::= 0.
        |
        [index <= 40] whileTrue: [
          index = 10 ifTrue: [ found:: 2.5. ].
          inner:: 1.
          [inner <= 3000] whileTrue: [
            sum:: sum + 1.
            inner:: inner + 1.
          ].
          index:: index + 1.
        ].
        ^{found. sum}
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// What a frame brought at an inner loop's head changes there for the
    /// loops around it as well: each head of them has its phi, and the value
    /// its place on every way round.
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.registers-held-between-frame-nodes
    fn a_refusal_at_an_inner_loop_s_head_changes_the_loops_around_it(lowering) {
        let mut subject = Subject::new(NESTED_LOOPS, lowering);
        assert_eq!(subject.send("found", &[]), ["2.5", "120000"]);
        let statistics = subject.statistics();
        if pins_the_tiers(lowering) {
            assert!(statistics.replaced_copies >= 1, "{statistics:?}");
        }
    }
}

/// `kept:by:warming:` takes a sum over in one loop and keeps it over the next,
/// which calls nothing, inside a loop that does. The first frame's is an
/// integer, and it stands in baseline code while the frames it starts, whose
/// sums are `Float`s, bring the copy about.
const A_SUM_KEPT_OVER_A_LOOP: &str = indoc! {"
    class Subject = Object new () (
      kept: start by: step warming: warming = (
        |
          source ::= start + step.
          kept ::= nil.
          round ::= 1.
          index ::= 1.
        |
        warming ifTrue: [
          1 to: 5 do: [:each | self kept: 0.5 by: 1.5 warming: false].
        ].
        [round <= 3] whileTrue: [
          index:: 1.
          [index <= 2] whileTrue: [
            kept:: source.
            index:: index + 1.
          ].
          index:: round printString size.
          [index <= 50000] whileTrue: [ index:: index + 1. ].
          round:: round + 1.
        ].
        ^kept
      )
      public run = (
        ^{self kept: 3 by: 4 warming: true. self kept: 0.5 by: 1.5 warming: false}
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A register a refused frame brought something in and that no way changes
    /// is its frame word from the head on, though every way in keeps the same
    /// `Float64` in it: the frame that switches in brings another.
    // spec: vm.machine.refusal-is-feedback
    fn a_register_a_refused_frame_brought_is_read_from_the_frame(lowering) {
        let mut subject = Subject::new(A_SUM_KEPT_OVER_A_LOOP, lowering);
        assert_eq!(subject.send("run", &[]), ["7", "2.0"]);
        let statistics = subject.statistics();
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.replaced_copies, 1, "{statistics:?}");
        }
    }
}

/// `from:to:at:`, short, sent by a loop whose frame stands in compiled code: a
/// call of it takes the safepoint the compile its loop asked for is served at.
#[cfg(debug_assertions)]
const A_SHORT_LOOP_SENT_BY_A_LOOP: &str = indoc! {"
    class Subject = Object new () (
      from: start to: limit at: turn = (
        |
          sum ::= 0.
          kept ::= nil.
          index ::= 1.
        |
        [index <= limit] whileTrue: [
          index = turn ifTrue: [ sum:: start. kept:: index. ].
          sum:: sum + 1.
          index:: index + 1.
        ].
        ^sum
      )
      public run = (
        |
          total ::= 0.
          index ::= 1.
        |
        self from: 3.25 to: 4 at: 2.
        [index <= 33] whileTrue: [
          total:: total + (self from: 1 to: 9 at: 8).
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// The compile that replaces a copy is served under compiled frames that
    /// stand, which are read before it: one that stands in the copy keeps its
    /// code, and goes on there.
    // spec: vm.machine.refusal-is-feedback
    fn a_copy_is_replaced_at_a_safepoint_compiled_frames_stand_through(lowering) {
        let mut subject = Subject::new(A_SHORT_LOOP_SENT_BY_A_LOOP, lowering);
        subject.interpreter.set_stress(StressMode::OptimizeEarly, true);
        assert_eq!(subject.send("run", &[]), ["99"]);
        if pins_the_tiers(lowering) {
            let statistics = subject.statistics();
            assert!(statistics.replaced_copies >= 1, "{statistics:?}");
        }
    }
}

/// `with:turns:` keeps `first` only for a block of a conditional it goes past.
/// Its last send leaves the optimized code at `note`, which no send before ran,
/// and so drops `first`; the block it makes then names `second` alone, and the
/// loop goes back into the code, which takes `first` for `FIRST`.
const A_BLOCK_MADE_AFTER_A_VARIABLE_WAS_DROPPED: &str = indoc! {"
    class Subject = Object new (
      |
        runner = Runner new.
        holder = Holder new.
        mixed ::= true.
      |
    ) (
      class Runner = Object new () (
        public ifTrue: block = (
          ^block value
        )
      )
      class Holder = Object new (
        |
          held ::= nil.
        |
      ) (
        public ifTrue: block = (
          held:: block
        )
      )
      note = ()
      with: rare turns: turns = (
        |
          first ::= 0.
          second ::= 2.
          index ::= 0.
          last ::= 0.
          copy ::= 0.
        |
        FIRST
        (second < 4) ifFalse: [runner ifTrue: [first:: first + 1]].
        rare ifTrue: [self note].
        mixed ifTrue: [second:: second + 3].
        [index < turns] whileTrue: [index:: index + 1].
        holder ifTrue: [last:: last + 1].
        ^second + index + copy
      )
      public warm = (
        1 to: 400 do: [:round |
          mixed:: round \\\\ 2 = 0 ifTrue: [runner] ifFalse: [true].
          self with: false turns: 20.
        ].
        mixed:: runner.
        ^0
      )
      public run = (
        ^self with: true turns: 100000
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame marked as one whose block reads its registers may hold no word
    /// in one of them: a block it could still make when it was marked never
    /// names it. The frame is refused for no such word, whatever the code takes
    /// it for, a constant or another register's value: the first copy refuses it
    /// once, having no way for a frame whose block may run, and the one that has
    /// takes it.
    // spec: vm.machine.switch-into-optimized-code
    // spec: runtime.memory.variable-lifetime
    fn a_frame_enters_without_a_word_dropped_before_it_made_a_block(lowering) {
        for (first, answer) in [
            ("", "100005"),
            ("first:: turns + 1. copy:: first.", "200006"),
        ] {
            let source = A_BLOCK_MADE_AFTER_A_VARIABLE_WAS_DROPPED.replace("FIRST", first);
            let mut subject = Subject::new(&source, lowering);
            subject.send("warm", &[]);
            let before = subject.statistics();
            assert_eq!(subject.send("run", &[]), [answer], "{first}");
            let after = subject.statistics();
            if pins_the_tiers(lowering) {
                let refused = after.optimized_switch_refusals - before.optimized_switch_refusals;
                let entered = after.optimized_switches - before.optimized_switches;
                let replaced = after.replaced_copies - before.replaced_copies;
                // `warm` may have met that one refusal already.
                assert!(refused <= 1, "{first}: {after:?}");
                assert_eq!((replaced, entered), (1, 1), "{first}: {after:?}");
            }
        }
    }
}
