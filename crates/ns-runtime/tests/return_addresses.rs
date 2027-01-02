//! The return addresses of machine code's calls, which lie in the frames
//! of the activation stack (`docs/design/execution.md`, "The return
//! addresses lie in the frames"): each program here makes one kind of
//! call or entry leave by every way there is -- a return, an exit, a cut, a
//! refusal -- with collections in between, and answers what the
//! interpreter answers. A debug build checks more on the way: every exit
//! that the stack pointer stood at its frame's extent
//! (`jit::verify_stands_at_extent`), every trace of the stack that it meets
//! no address of machine code (`heap.rs`'s `CodeAddresses`).
#![cfg(ns_jit)]

mod support;
#[cfg(debug_assertions)]
#[path = "support/unattended.rs"]
mod unattended;

use std::cell::RefCell;
use std::rc::Rc;

use indoc::{formatdoc, indoc};
use ns_runtime::trace_events::{DeclinedStub, ProfileKind};
use ns_runtime::{
    HostResult, HostSignal, Interpreter, JitStatistics, Lowering, Printing, Root, SourceOrigin,
    StressMode, Symbol, TraceCategories, TraceCategory, TraceEvent, TraceEventKind, TraceFilter,
    TraceSettings, TraceSink, ValueKind,
};
#[cfg(debug_assertions)]
use unattended::attach_unattended;

/// How often each program is sent `run`: its bodies compiled at the second
/// at the latest.
const RUNS: usize = 4;

/// What makes machine code leave and the collector run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Setting {
    /// Baseline code, each body compiled at its first entry.
    Baseline,
    /// The same, and eden so small that a scavenge comes every few
    /// allocations.
    #[cfg(debug_assertions)]
    BaselineScavenging,
    /// The same, every safepoint taking the exit, as one that does more than
    /// collect does.
    #[cfg(debug_assertions)]
    BaselineExiting,
    /// Every body with feedback optimized at once.
    Optimized,
    /// The same, and a small eden.
    #[cfg(debug_assertions)]
    OptimizedScavenging,
    /// The same, every safepoint taking the exit.
    #[cfg(debug_assertions)]
    OptimizedExiting,
    /// Optimized code left at one interrupt point after another.
    Deoptimizing,
    /// Baseline code, and a full collection at every safepoint.
    #[cfg(debug_assertions)]
    Collecting,
    /// Baseline code, and every live object moved at every safepoint.
    #[cfg(debug_assertions)]
    Moving,
    /// `Collecting` while a debugger is attached: a collection then drops no
    /// register but what a callee left over, and traces every other word.
    #[cfg(debug_assertions)]
    Attached,
}

impl Setting {
    /// Whether optimized code runs under it that nothing but the program
    /// makes leave.
    fn optimizes_and_stays(self) -> bool {
        match self {
            Setting::Optimized => true,
            #[cfg(debug_assertions)]
            Setting::OptimizedScavenging | Setting::OptimizedExiting => true,
            _ => false,
        }
    }
}

const SETTINGS: &[Setting] = &[
    Setting::Baseline,
    #[cfg(debug_assertions)]
    Setting::BaselineScavenging,
    #[cfg(debug_assertions)]
    Setting::BaselineExiting,
    Setting::Optimized,
    #[cfg(debug_assertions)]
    Setting::OptimizedScavenging,
    #[cfg(debug_assertions)]
    Setting::OptimizedExiting,
    Setting::Deoptimizing,
    #[cfg(debug_assertions)]
    Setting::Collecting,
    #[cfg(debug_assertions)]
    Setting::Moving,
    #[cfg(debug_assertions)]
    Setting::Attached,
];

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// The calls refused, by what refused them, one entry a call site.
type Refusals = Rc<RefCell<Vec<DeclinedStub>>>;

/// A trace sink that keeps what refused a call.
struct RefusalSink(Refusals);

impl TraceSink for RefusalSink {
    fn event(&mut self, event: &TraceEvent) {
        if let TraceEventKind::Counted {
            kind: ProfileKind::PushRefused(stub),
            ..
        } = event.kind
        {
            self.0.borrow_mut().push(stub);
        }
    }
}

/// What each of `RUNS` sends of `run`, and of `limited` but where
/// collections come often, each of which walks the whole stack, at the depth
/// limit `limited` runs into, to one instance of `source`'s class answers,
/// a String, under `lowering`: in machine code as `setting` has
/// it, or interpreted without one; and what the JIT counted.
fn answers(
    source: &str,
    lowering: Lowering,
    setting: Option<Setting>,
    selectors: &[&str],
) -> (Vec<String>, JitStatistics) {
    answers_noting(source, lowering, setting, selectors, None)
}

/// `answers`, and into `refusals`, if there are any to fill, what refused
/// calls, as the profile counts it.
fn answers_noting(
    source: &str,
    lowering: Lowering,
    setting: Option<Setting>,
    selectors: &[&str],
    refusals: Option<&Refusals>,
) -> (Vec<String>, JitStatistics) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    interpreter.set_jit_enabled(setting.is_some());
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
    }
    interpreter.set_jit_counting(true);
    match setting {
        None => {}
        Some(Setting::Baseline) => interpreter.set_stress(StressMode::CompileEarly, true),
        #[cfg(debug_assertions)]
        Some(Setting::BaselineScavenging | Setting::BaselineExiting) => {
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_every_safepoint_exits(setting == Some(Setting::BaselineExiting));
            interpreter.set_scavenge_threshold(4 << 10);
        }
        Some(Setting::Optimized) => interpreter.set_stress(StressMode::OptimizeEarly, true),
        #[cfg(debug_assertions)]
        Some(Setting::OptimizedScavenging | Setting::OptimizedExiting) => {
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            interpreter.set_every_safepoint_exits(setting == Some(Setting::OptimizedExiting));
            interpreter.set_scavenge_threshold(4 << 10);
        }
        Some(Setting::Deoptimizing) => {
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            interpreter.set_stress(StressMode::ForceDeopts, true);
        }
        #[cfg(debug_assertions)]
        Some(Setting::Collecting | Setting::Attached) => {
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::CollectHeap, true);
        }
        #[cfg(debug_assertions)]
        Some(Setting::Moving) => {
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::MoveObjects, true);
        }
    }
    #[cfg(debug_assertions)]
    let _attached =
        (setting == Some(Setting::Attached)).then(|| attach_unattended(&mut interpreter));
    if let Some(refusals) = refusals {
        interpreter.set_trace(
            TraceSettings {
                categories: TraceCategories::default().with(TraceCategory::Profile),
                filter: TraceFilter::everything(),
                printing: Printing::default(),
                print_filter: TraceFilter::everything(),
                describe_bodies: false,
            },
            Box::new(RefusalSink(Rc::clone(refusals))),
        );
    }
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let answers = (0..RUNS)
        .flat_map(|_| selectors)
        .map(|selector| {
            let answer = expect_ok(
                interpreter.send(&instance, Symbol::intern(selector), &[]),
                selector,
            );
            interpreter.enter(|mutator| {
                let ValueKind::Object(answer) = mutator.fetch(&answer).kind() else {
                    panic!("run: expected a String");
                };
                mutator.heap().str_value(answer).expect("a String")
            })
        })
        .collect();
    (answers, interpreter.jit_statistics())
}

/// Holds `source`'s answers to the interpreter's under every setting, and
/// hands `check` what the JIT counted under each.
fn answers_as_the_interpreter(
    source: &str,
    lowering: Lowering,
    check: impl Fn(Setting, &JitStatistics),
) {
    for setting in SETTINGS {
        let collects_often = !matches!(
            setting,
            Setting::Baseline | Setting::Optimized | Setting::Deoptimizing
        );
        let selectors: &[&str] = if source.contains("public limited") && !collects_often {
            &["run", "limited"]
        } else {
            &["run"]
        };
        let (expected, _) = answers(source, lowering, None, selectors);
        let (answered, statistics) = answers(source, lowering, Some(*setting), selectors);
        assert_eq!(answered, expected, "{setting:?}");
        if counts_are_the_program_s(lowering) {
            check(*setting, &statistics);
        }
    }
}

/// Whether a run counts what its program does: the reference lowering's
/// sends are uncached and leave machine code, and a stress mode of the
/// environment's moves every count.
fn counts_are_the_program_s(lowering: Lowering) -> bool {
    let stressed = StressMode::any_is_on_in_environment();
    lowering == Lowering::Optimized && !stressed
}

/// `run` loops: entered at a push, switched into at a loop's head, gone back
/// into there after a scavenge, and after a send whose callee left machine
/// code -- `leaving:` sends a message the setter of the slot
/// `doesNotUnderstand` answers, which machine code leaves for.
const ENTERED_IN_ITS_MIDDLE: &str = indoc! {"
    class Subject = Object new (
      | doesNotUnderstand ::= nil. |
    ) (
      leaving: value = (
        self missing.
        ^value + 3
      )
      staying: value = (
        ^value printString size
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          sum:: sum + (self staying: index).
          index:: index + 1.
        ].
        index:: 0.
        [index < 300] whileTrue: [
          sum:: sum + (self staying: index).
          index \\\\ 16 = 0 ifTrue: [
            sum:: sum + (self leaving: index).
          ].
          index:: index + 1.
        ].
        ^sum printString
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Code entered in its middle -- at a push, at a loop's head, after a
    /// send -- has its stack pointer at its frame's extent
    /// from its first instruction, as code its prologue began has: the
    /// exits that follow each entry check where it stood.
    // spec: vm.machine.return-address-slot
    fn a_body_entered_in_its_middle_stands_at_its_extent(lowering) {
        answers_as_the_interpreter(ENTERED_IN_ITS_MIDDLE, lowering, |setting, statistics| {
            assert!(statistics.machine_entries > 0, "{setting:?}: {statistics:?}");
            match setting {
                Setting::Baseline => {
                    assert!(statistics.returns_into_standing > 0, "{setting:?}: {statistics:?}");
                }
                Setting::Optimized => {
                    assert!(statistics.optimized_switches > 0, "{setting:?}: {statistics:?}");
                    assert!(statistics.stands > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                Setting::BaselineScavenging | Setting::OptimizedScavenging => {
                    assert!(statistics.stands > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                Setting::BaselineExiting => {
                    assert!(statistics.safepoint_resumptions > 0, "{setting:?}: {statistics:?}");
                    assert!(statistics.back_edge_switches > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                Setting::OptimizedExiting => {
                    assert!(statistics.optimized_switches > 0, "{setting:?}: {statistics:?}");
                }
                _ => {}
            }
        });
    }
}

/// A frame machine code was entered at, by each way in, returns from
/// machine code: pushed (`quiet:`), returned to after its callee left
/// machine code (`leaving:`), at the head of a loop that allocates
/// (`allocating:`), at a loop's head in the copy of the loop's
/// sender (`folding:`, whose copy inlines `count:`), and called by an
/// interpreted send, of a method and of a block (`called:`, whose body
/// machine code leaves at `missing`, which the setter of the slot
/// `doesNotUnderstand` answers, before it sends them).
const RETURNED: &str = indoc! {"
    class Subject = Object new (
      | doesNotUnderstand ::= nil. |
    ) (
      quiet: value = (
        ^value + 1
      )
      leaving: value = (
        self missing.
        ^value + 7
      )
      allocating: limit = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          sum:: sum + index printString size.
          index:: index + 1.
        ].
        ^sum
      )
      count: limit = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          total:: total + index.
          index:: index + 1.
        ].
        ^total
      )
      folding: limit = (
        |
          sum ::= 0.
          round ::= 0.
        |
        [round < limit] whileTrue: [
          sum:: sum + (count: 12).
          round:: round + 1.
        ].
        ^sum
      )
      called: block = (
        |
          left = self missing isNil ifTrue: [0] ifFalse: [7].
        |
        ^(quiet: left) + (block value: left) + (quiet: left) + (block value: left)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          block = [:value | value + 2].
        |
        [index < 10] whileTrue: [
          sum:: sum + (quiet: index) + (leaving: index) + (called: block).
          sum:: sum + (allocating: 100) + (folding: 40).
          index:: index + 1.
        ].
        ^sum printString
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The run loop pops a frame machine code has returned from, whichever
    /// way it entered it, and delivers its value to its caller without
    /// reading a word of the frame, which a debug build has written over by
    /// then down to the end of the fault room.
    // spec: vm.machine.returned-frame-never-read
    fn every_way_in_has_its_frame_popped_unread(lowering) {
        answers_as_the_interpreter(RETURNED, lowering, |setting, statistics| {
            let returned = statistics.entries_returned;
            assert!(returned.at_a_push > 0, "{setting:?}: {statistics:?}");
            // A caller whose frame stands goes on in its loop at its callee's
            // return, and needs no entry at the loop's head.
            let in_a_loop = returned.at_a_loop_head + returned.after_standing;
            assert!(in_a_loop > 0, "{setting:?}: {statistics:?}");
            if matches!(setting, Setting::Baseline | Setting::Optimized) {
                assert!(returned.at_a_loop_head > 0, "{setting:?}: {statistics:?}");
            }
            assert!(returned.by_a_call > 0, "{setting:?}: {statistics:?}");
            assert!(returned.by_a_closure_call > 0, "{setting:?}: {statistics:?}");
            match setting {
                Setting::Baseline | Setting::Optimized => {
                    assert!(returned.after_standing > 0, "{setting:?}: {statistics:?}");
                }
                Setting::Deoptimizing => {
                    assert!(statistics.folding_entries_returned > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                Setting::BaselineScavenging | Setting::OptimizedScavenging => {
                    assert!(returned.after_standing > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                Setting::OptimizedExiting => {
                    assert!(returned.at_a_loop_head > 0, "{setting:?}: {statistics:?}");
                }
                #[cfg(debug_assertions)]
                _ => {}
            }
        });
    }
}

/// Sends whose call is refused: `deep:` at the depth limit, by its
/// prologue; `missing:`, which the setter of a slot `doesNotUnderstand`
/// answers, by the miss leaf and the refusing stub; `at:` out of its Array's bounds and `+` of a
/// String, by the mirror method stub; and `value:` of a block that takes two
/// arguments, by the closure stub. An argument a setter was just sent lies
/// where that send left it, past the slots of the send it goes to, where the
/// call pushes the return address, and the interpreter reads it there as it
/// runs the send again.
const REFUSED: &str = indoc! {"
    class Subject = Object new (
      |
        numbers = Array new: 3.
        protected kept ::= 0.
        stranger = Stranger new.
      |
    ) (
      class Stranger = Object new (
        | public doesNotUnderstand ::= nil. |
      ) () : ()
      asked = (
        ^(stranger doesNotUnderstand arguments at: 1) printString
      )
      join: text = (
        ^text , '.'
      )
      join: text to: other = (
        ^other , text
      )
      sizeOf: text = (
        ^[:value | value size] value: text
      )
      deep: depth = (
        ^depth = 0 ifTrue: [0] ifFalse: [1 + (self deep: depth - 1)]
      )
      attempt: block = (
        ^block on: Error do: [:error | 'refused' , error messageText]
      )
      add: first to: second = (
        ^second + first
      )
      two = (
        ^[:first :second | first + second]
      )
      unary = (
        ^kept
      )
      forward: first with: second and: third = (
        ^second value: first value: third
      )
      public run = (
        |
          text ::= ''.
          index ::= 0.
        |
        [index < 6] whileTrue: [
          text:: text , (attempt: [(numbers at: 7) printString]).
          text:: text , (attempt: [(self add: 'a' to: index) printString]).
          text:: text , (attempt: [(two value: index) printString]).
          text:: text , (attempt: [(self forward: index with: two and: 5) printString]).
          text:: text , (attempt: [stranger missing: index. asked]).
          text:: text , (attempt: [(numbers at: (kept:: 7 + index)) printString]).
          text:: text , (attempt: [(two value: (kept:: index printString)) printString]).
          text:: text , (attempt: [stranger missing: (kept:: index printString). asked]).
          text:: text , (join: (kept:: index printString)).
          text:: text , (join: (kept:: index printString) to: 'to').
          text:: text , (sizeOf: (kept:: index printString , 'size')) printString.
          kept:: index printString.
          unary.
          index:: index + 1.
        ].
        ^text
      )
      public limited = (
        ^attempt: [(deep: 1000000) printString]
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A send whose call is refused leaves the address the call pushed in no
    /// word of its caller's frame: every word past the slots, where it was
    /// pushed, holds what the interpreter finds there when it runs the send
    /// again, and the collection that follows traces no address.
    // spec: vm.machine.no-return-address-at-safepoint
    // spec: vm.activation.reexecuted-instruction-wrote-nothing
    fn a_refused_send_leaves_no_code_address_in_a_register(lowering) {
        answers_as_the_interpreter(REFUSED, lowering, |setting, statistics| {
            assert!(statistics.pushes_refused > 0, "{setting:?}: {statistics:?}");
            assert!(statistics.send_exits > 0, "{setting:?}: {statistics:?}");
        });
        // Each of what refuses a call does: the callee's prologue, the miss
        // leaf, the refusing stub, the closure stub, and the mirror method
        // stub a row's stub leaves its case to, for an Array's and a
        // number's.
        for setting in [Setting::Baseline, Setting::Optimized] {
            let selectors = ["run", "limited"];
            let refusals = Refusals::default();
            let (expected, _) = answers(REFUSED, lowering, None, &selectors);
            let (answered, _) =
                answers_noting(REFUSED, lowering, Some(setting), &selectors, Some(&refusals));
            assert_eq!(answered, expected, "{setting:?}");
            if !counts_are_the_program_s(lowering) {
                continue;
            }
            let refusals = refusals.borrow();
            for stub in [
                DeclinedStub::Prologue,
                DeclinedStub::Miss,
                DeclinedStub::Refusing,
                DeclinedStub::Closure,
                DeclinedStub::Row,
                DeclinedStub::Float,
            ] {
                assert!(refusals.contains(&stub), "{setting:?}, {stub:?}: {refusals:?}");
            }
        }
    }
}

/// `Passed` declares nothing to initialize, so that its factory's two
/// arguments are laid for a level the decision passes on to `Middle`'s
/// initializer, which takes none: it returns, leaves machine code at
/// `missing`, and allocates.
const PASSED_LEVEL: &str = indoc! {"
    class Subject = Object new () (
      class Base = Object new (
        |
          text = 'base' , 7 printString.
        |
      ) (
        public answer = (
          ^text
        )
      )
      class Middle = Base new (
        |
          public doesNotUnderstand ::= nil.
          first = self counted.
          second = Array new: 3.
          third = [self missing. 7] value.
        |
      ) (
        counted = (
          ^text size
        )
        public sum = (
          ^first + second size + third
        )
      )
      class Passed one: one two: two = Middle new () (
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          passed
        |
        [index < 60] whileTrue: [
          passed:: Passed one: index two: index printString.
          sum:: sum + passed sum + passed answer size.
          index:: index + 1.
        ].
        ^sum printString
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The initializer a decision passed on to lies on the slots of the
    /// level it passed on from, and takes fewer arguments: its return
    /// address goes into its own frame's word, and it returns, exits and is
    /// collected past from there.
    // spec: vm.machine.return-address-slot
    fn an_initializer_of_a_passed_level_returns_exits_and_collects(lowering) {
        answers_as_the_interpreter(PASSED_LEVEL, lowering, |setting, statistics| {
            assert!(statistics.compiled_calls > 0, "{setting:?}: {statistics:?}");
            assert!(statistics.exits > 0, "{setting:?}: {statistics:?}");
        });
    }
}

/// How a block comes to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ending {
    Returns,
    /// It leaves machine code at `missing`, which the setter of the slot
    /// `doesNotUnderstand` answers.
    Leaves,
    /// It returns non-locally past `apply:`.
    IsCut,
}

/// Each closure stub, by a send of it to `block`, and the parameters of a
/// block it takes: `value` to `value:value:value:`, and `cull:` of a block
/// of none and of one.
const CLOSURE_SENDS: [(&str, &str); 6] = [
    ("value", ""),
    ("value: 2", ":first |"),
    ("value: 2 value: 3", ":first :second |"),
    ("value: 2 value: 3 value: 4", ":first :second :third |"),
    ("cull: 5", ""),
    ("cull: 5", ":first |"),
];

/// A program whose one block, sent by `send` alone, takes `parameters`, reads
/// them and a copied value, and ends as `ending` says.
fn block_program(send: &str, parameters: &str, ending: Ending) -> String {
    let sum = [":first", ":second", ":third"]
        .into_iter()
        .filter(|parameter| parameters.contains(parameter))
        .fold(String::from("copied"), |sum, parameter| {
            sum + " + " + &parameter[1..]
        });
    let body = match ending {
        Ending::Returns => sum,
        Ending::Leaves => format!("self missing. {sum}"),
        Ending::IsCut => format!("^{sum}"),
    };
    formatdoc! {"
        class Subject = Object new (
          | doesNotUnderstand ::= nil. |
        ) (
          apply: block = (
            ^(block {send}) + 1
          )
          sent: index = (
            |
              copied = index + 1.
            |
            ^(apply: [{parameters} {body}]) + 100
          )
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 60] whileTrue: [
              sum:: sum + (sent: index).
              index:: index + 1.
            ].
            ^sum printString
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A block called through each closure stub, whose frame the stub lays
    /// past the closure's slot or on it, finds its return address in its
    /// own frame's word: when it returns, when it leaves machine code, and
    /// when the cut pops it.
    // spec: vm.machine.return-address-slot
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_block_of_none_to_three_arguments_returns_exits_and_is_cut(lowering) {
        for (send, parameters) in CLOSURE_SENDS {
            for ending in [Ending::Returns, Ending::Leaves, Ending::IsCut] {
                let source = block_program(send, parameters, ending);
                answers_as_the_interpreter(&source, lowering, |setting, statistics| {
                    if setting != Setting::Baseline {
                        return;
                    }
                    let what = format!("{send} of [{parameters}] {ending:?}: {statistics:?}");
                    // `sent:`, `apply:` and the block, a turn.
                    let calls = 3 * 60 * (RUNS as u64 - 2);
                    assert!(statistics.compiled_calls >= calls, "{what}");
                    assert_eq!(statistics.cuts > 0, ending == Ending::IsCut, "{what}");
                    assert_eq!(statistics.exits > 60, ending == Ending::Leaves, "{what}");
                });
            }
        }
    }
}

/// `descend` recurses through a block that `ifNotNil:`, `^<parameter> cull:
/// self`, hands its receiver, each block's frame laid past its send's slot.
/// `run` goes deeper than the stack committed at the start; `limited` goes
/// past the depth limit.
const CULLED_ALL_THE_WAY: &str = indoc! {"
    class Subject = Object new () (
      class Step for: number = Object new (
        | public number = number. |
      ) (
        public descend = (
          ^number = 0
            ifTrue: [0]
            ifFalse: [
              (Step for: number - 1) ifNotNil: [:next |
                next descend + next number + number
              ]
            ]
        )
      ) : ()
      public run = (
        |
          sum ::= 0.
        |
        1 to: 10 do: [:index | sum:: sum + (Step for: index) descend].
        ^(sum + (Step for: 700) descend) printString
      )
      public limited = (
        ^[(Step for: 1000000) descend. 'no limit']
          on: Error
          do: [:error | error messageText]
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The receiver a stub hands a block as its argument is written only
    /// where the stack has room for it, past the send's slots: the send
    /// runs again otherwise, with its slot as it was, and the stack grows.
    // spec: vm.machine.block-frame-room
    fn a_culled_block_finds_its_argument_where_the_stack_grows(lowering) {
        answers_as_the_interpreter(CULLED_ALL_THE_WAY, lowering, |setting, statistics| {
            if setting == Setting::Baseline {
                assert!(statistics.compiled_calls > 700, "{statistics:?}");
            }
        });
    }
}

/// `floats:` keeps three doubles across a call of each kind, in optimized
/// code in its raw area, past which its callees' frames lie: one that
/// returns, one that leaves machine code, one the interpreter runs, one that allocates, one a
/// non-local return passes, one whose push is refused, and one that runs
/// into the depth limit.
const RAW_AREA: &str = indoc! {"
    class Subject = Object new (
      |
        doesNotUnderstand ::= nil.
        stranger = Stranger new.
      |
    ) (
      class Stranger = Object new () (
        public doesNotUnderstand: message = (
          ^message selector size
        )
      ) : ()
      quiet: value = (
        ^value printString size
      )
      leaving: value = (
        self missing.
        ^value + 7
      )
      allocating: value = (
        ^(value printString , 'abcdefgh') size
      )
      passed: block = (
        ^(block value: 4) + 1
      )
      cut: value = (
        passed: [:argument | ^argument + value].
        ^0
      )
      deep: depth = (
        ^depth = 0 ifTrue: [0] ifFalse: [1 + (self deep: depth - 1)]
      )
      unbounded: index = (
        ^[deep: 1000000] on: Error do: [:error | index]
      )
      floats: turns limited: isLimited = (
        |
          first ::= 0.1.
          second ::= 1.7.
          third ::= -3.25.
          index ::= 0.
        |
        [index < turns] whileTrue: [
          first:: first * 1.0000001 + third.
          second:: second - first * 0.5.
          third:: third * 0.75 + second * 0.001.
          index:: index + (quiet: index) - (quiet: index).
          first:: first + 0.3.
          index:: index + (leaving: index) - index - 7.
          first:: first + 0.2.
          index:: index + (stranger missing: index) - 8.
          second:: second * 0.999.
          index:: index + (allocating: index) - (allocating: index).
          third:: third - 0.7.
          index:: index + (cut: index) - index - 4.
          first:: first * 0.25.
          index:: index + (numbers at: index \\\\ 5) - (numbers at: index \\\\ 5).
          second:: second + 0.125.
          isLimited ifTrue: [
            index:: unbounded: index.
          ].
          index:: index + 1.
        ].
        ^first printString , ' ' , second printString , ' ' , third printString
      )
      numbers = (
        ^self
      )
      public at: index = (
        ^index = 0 ifTrue: [self missing. 7] ifFalse: [index]
      )
      public run = (
        ^floats: 150 limited: false
      )
      public limited = (
        ^floats: 2 limited: true
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame whose doubles lie in its raw area calls past it, and has them
    /// bit for bit afterwards, whichever way the callee came to an end: the
    /// printed digits name each double.
    // spec: vm.machine.raw-area
    fn a_copy_with_a_raw_area_calls(lowering) {
        answers_as_the_interpreter(RAW_AREA, lowering, |setting, statistics| {
            assert!(statistics.compiled_calls > 0, "{setting:?}: {statistics:?}");
            if setting.optimizes_and_stays() {
                assert!(statistics.optimized_bodies > 0, "{setting:?}: {statistics:?}");
                assert!(statistics.optimized_switches > 0, "{setting:?}: {statistics:?}");
                assert!(statistics.raw_area_frames_materialized > 0, "{setting:?}: {statistics:?}");
            }
        });
    }
}

/// `floats:` keeps three doubles across the one send of its loop, `send`,
/// whose value it adds and takes away again.
fn doubles_across(send: &str) -> String {
    formatdoc! {"
        class Subject = Object new (
          | doesNotUnderstand ::= nil. |
        ) (
          deep: depth = (
            ^depth = 0 ifTrue: [0] ifFalse: [1 + (deep: depth - 1)]
          )
          limited: value = (
            value < 10 ifTrue: [^value].
            ^[deep: 1000000] on: Error do: [:error | value]
          )
          floats: turns = (
            |
              first ::= 0.1.
              second ::= 1.7.
              third ::= -3.25.
              index ::= 0.
              kept ::= 0.
            |
            [index < turns] whileTrue: [
              first:: first * 1.0000001 + third.
              second:: second - first * 0.5.
              third:: third * 0.75 + second * 0.001.
              kept:: {send}.
              index:: index + 1.
            ].
            ^first printString , ' ' , second printString , ' ' , third printString
                , kept printString
          )
          public run = (
            ^floats: 12
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A frame whose doubles lie in its raw area makes a call that is
    /// refused, and one whose callees run into the depth limit, on the last
    /// two turns, once the frame runs optimized code: the exit
    /// reads the doubles from there, or leaves the frame standing with them
    /// where a callee of it left its code, and the printed digits name each.
    // spec: vm.machine.raw-area
    fn doubles_in_a_raw_area_survive_a_refused_call_and_the_depth_limit(lowering) {
        for (send, is_refused) in [("index. self missing: index", true), ("limited: index", false)] {
            let source = doubles_across(send);
            let (expected, _) = answers(&source, lowering, None, &["run"]);
            for setting in [Setting::Baseline, Setting::Optimized, Setting::Deoptimizing] {
                let (answered, statistics) = answers(&source, lowering, Some(setting), &["run"]);
                assert_eq!(answered, expected, "{send}, {setting:?}");
                if setting == Setting::Optimized && counts_are_the_program_s(lowering) {
                    let left = statistics.raw_area_frames_materialized;
                    let refused = statistics.raw_area_frames_refused;
                    let stood = statistics.returns_into_standing;
                    if is_refused {
                        assert!(left > 0 && refused > 0, "{send}: {statistics:?}");
                    } else {
                        assert!(stood > 0, "{send}: {statistics:?}");
                    }
                }
            }
        }
    }
}

/// `counter` answers a block that counts in a variable of `counter`'s
/// frame, which its return divorces, and which goes on in the block's
/// hands; `keep:` hands a block that reads its frame's registers by
/// reference, a conditional's of a receiver that is no Boolean, to one that
/// keeps it, so that its return divorces the frame with its registers. `run`
/// calls both from machine code.
const DIVORCED: &str = indoc! {"
    class Subject = Object new (
      |
        keeper = Keeper new.
      |
    ) (
      class Keeper = Object new (
        |
          public kept
        |
      ) (
        public ifTrue: consequence ifFalse: alternative = (
          kept:: consequence.
          ^7
        )
      )
      keep: value = (
        |
          text = value printString.
          twice = value + value.
        |
        ^(keeper ifTrue: [text size + twice] ifFalse: [0]) + twice
      )
      counter: start = (
        |
          count ::= start.
          text = start printString.
        |
        ^[
          count:: count + 1.
          count + text size
        ]
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          block
        |
        [index < 200] whileTrue: [
          block:: counter: index.
          sum:: sum + block value.
          sum:: sum + index printString size + block value.
          sum:: sum + (keep: index) + keeper kept value.
          index:: index + 1.
        ].
        ^sum printString
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame divorced alone at its return, whose header the divorce
    /// writes, returns through the address in it all the same, and is
    /// collected as an object afterwards.
    // spec: vm.activation.divorce-on-pop
    // spec: vm.machine.return-address-slot
    fn a_frame_divorced_at_its_return_returns_through_its_own_word(lowering) {
        answers_as_the_interpreter(DIVORCED, lowering, |setting, statistics| {
            assert!(statistics.compiled_twins > 0, "{setting:?}: {statistics:?}");
            assert!(statistics.compiled_calls > 0, "{setting:?}: {statistics:?}");
        });
    }
}

/// Runs `action` with about `bytes` of the thread's stack left, the rest
/// taken by frames of its own.
fn with_native_stack_left<T>(bytes: usize, action: &mut dyn FnMut() -> T) -> T {
    const TAKEN: usize = 4 << 10;
    let remaining = ns_memory::native_stack::remaining_bytes().expect("known here");
    if remaining < bytes + 2 * TAKEN {
        return action();
    }
    let taken = std::hint::black_box([0u8; TAKEN]);
    let answer = with_native_stack_left(bytes, action);
    std::hint::black_box(&taken);
    answer
}

/// `run` nests its sends in machine code up to the depth limit, at each
/// level calling leaves, and answers how the error found it.
const TO_THE_DEPTH_LIMIT: &str = indoc! {"
    class Subject = Object new () (
      deep: depth = (
        ^1 + (deep: depth + depth printString size)
      )
      public run = (
        ^[(deep: 1) printString] on: Error do: [:error | error messageText]
      )
    ) : ()
"};

/// `TO_THE_DEPTH_LIMIT` sent `run` three times on a thread of which about
/// `bytes` are left at the third: what that answered, and what the JIT did
/// for it.
fn to_the_depth_limit_with(bytes: usize) -> (String, JitStatistics, JitStatistics) {
    let module = ns_syntax::parse(TO_THE_DEPTH_LIMIT).expect("parse");
    let source = TO_THE_DEPTH_LIMIT.into();
    let resolved =
        ns_runtime::resolve(module, source, SourceOrigin::File("test.ns".into())).expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    interpreter.set_jit_enabled(true);
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
    }
    interpreter.set_jit_counting(true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let mut send = || {
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        )
    };
    send();
    send();
    let before = interpreter.jit_statistics();
    let answer = with_native_stack_left(bytes, &mut || {
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        )
    });
    let after = interpreter.jit_statistics();
    let answer = interpreter.enter(|mutator| {
        let ValueKind::Object(answer) = mutator.fetch(&answer).kind() else {
            panic!("run: expected a String");
        };
        mutator.heap().str_value(answer).expect("a String")
    });
    (answer, before, after)
}

/// `action` on a thread with the stack `ns-next` runs programs on, 8 MiB.
fn on_a_thread_of_its_own<T: Send + 'static>(action: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(action)
        .expect("a thread")
        .join()
        .expect("the run finished")
}

/// The native stack a thread needs left for machine code to be entered
/// (`jit::NATIVE_STACK_NEED`), the entry stub's frame rounded up, and what
/// a run takes of it before the entry asks.
const ENOUGH_FOR_AN_ENTRY: usize = 160 << 10;

/// Machine code nests to the depth limit on the activation stack, however
/// little of the thread's stack is left: what an entry finds there is all
/// its leaves have at every depth, the last one's included.
// spec: vm.machine.native-stack-room
#[test]
fn a_leaf_at_the_depth_limit_has_room_on_a_small_thread() {
    let (answer, before, after) =
        on_a_thread_of_its_own(|| to_the_depth_limit_with(ENOUGH_FOR_AN_ENTRY));
    let (expected, ..) = on_a_thread_of_its_own(|| to_the_depth_limit_with(4 << 20));
    assert_eq!(answer, expected);
    assert!(after.leaf_calls > before.leaf_calls, "{after:?}");
    if StressMode::any_is_on_in_environment() {
        return;
    }
    let calls = after.compiled_calls - before.compiled_calls;
    assert!(calls > 5_000, "{calls} calls nested in machine code");
}
