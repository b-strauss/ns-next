//! Programs whose blocks share a scope's variables with optimized code: the way
//! a frame goes by whether a block names its registers, and what each answers.

use super::baseline::BodyRole;
use super::inlining_tests::Recorder;
use super::leaving_tests::body;
use super::macro_assembler::{Abi, MacroAssembler};
use super::optimizing::build::build_represented;
use super::optimizing::graph::{
    BlockId, Graph, Node, Representation, Retention, ScopeId, SharingState, Split, WayId,
};
use super::optimizing::plan::{Limits, SplitUpTo, plan, plan_with};
use super::optimizing::verify::{VerifyError, verify};
use super::optimizing::{Speculation, compile_tree, tree_of_run, tree_of_run_within};
use super::standing_tests::{Subject, a_stress_mode_is_on};
use super::unattended::attach_unattended;
use crate::bytecode::CompiledCode;
use crate::{Lowering, StressMode};
use indoc::indoc;
use std::rc::Rc;

thread_local! {
    /// The method whose frames `make_a_block` makes a block over.
    static MADE_OVER: std::cell::RefCell<Option<Rc<CompiledCode>>> =
        const { std::cell::RefCell::new(None) };
}

/// Makes a block over the frame of the method `MADE_OVER` names that names its
/// `shared`, as an evaluation in the frame does, once.
fn make_a_block(mutator: &mut crate::interpreter::Mutator<'_>) {
    use crate::debugger::{evaluation, stack::StackFrame};
    use crate::heap::walk::ScopeCursor;
    const TEXT: &str = "[shared:: shared + 1000. shared]";
    let Some(method) = MADE_OVER.take() else {
        return;
    };
    let mut scope = ScopeCursor::innermost(&mutator.heap).expect("it runs");
    while !Rc::ptr_eq(&scope.code(&mutator.heap), &method) {
        super::held::make_sender_readable(mutator, scope);
        scope = scope.below(&mutator.heap).expect("it lies below");
    }
    let frame = StackFrame::of_scope(&mutator.heap, scope);
    let compiled = evaluation::compile_with(mutator, &frame, TEXT, &[], |_, dialect| {
        evaluation::parsed(TEXT, dialect)
    });
    let code = compiled.unwrap_or_else(|refusal| panic!("{refusal}")).code;
    let captured_frame = evaluation::opened_for(mutator, &frame, &code);
    mutator.new_closure(crate::heap::NewClosure {
        code,
        captured_frame,
        copied: Vec::new(),
        feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
    });
}

/// `summing:` signals at its third turn and goes on for many; nothing in it
/// makes a block.
const NOTHING_MADE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      summing: value = (
        | shared ::= value. index ::= 0. |
        [index < 3000] whileTrue: [
          index = 3 ifTrue: [shared:: shared + Exception new signal].
          shared:: shared + index.
          index:: index + 1.
        ].
        ^shared
      )

      public run: value = (
        ^[(self summing: value) + 0] on: Exception do: [:signalled | signalled resume: 5]
      )
    ) : ()
"};

/// The switches of the frames of `method`, each by whether its frame came marked
/// and by how the frames of the way it entered retain their registers.
fn switches_of(subject: &mut Subject, method: &str) -> Vec<(bool, Retention)> {
    let code = subject.code(method);
    subject.interpreter.enter(|mutator| {
        let recorder = mutator.jit.recorder.replace(Recorder::default());
        (recorder.into_iter())
            .flat_map(|recorder| recorder.optimized_switches)
            .filter(|(_, physical, ..)| *physical == code)
            .map(|(.., marked, retention)| (marked, retention))
            .collect()
    })
}

/// A subject over `source` whose loops switch into optimized code at every
/// backward jump, with a debugger attached where a block is to be made over its
/// frames.
fn looping(source: &str, lowering: Lowering) -> Subject {
    let mut subject = Subject::new(source, lowering, true);
    // The frames are looked for on the stack, which a suspension takes apart.
    (subject.interpreter).set_stress(StressMode::SuspendFrames, false);
    (subject.interpreter).set_stress(StressMode::ReenterLoops, true);
    (subject.interpreter).enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
    subject
}

const OPEN: Retention = Retention::Made(SharingState::Open);

/// Whether frames that retain nothing and frames a block may write the registers
/// of went the way each has: on a way that shares nothing, or on one that does,
/// or, in a scope that is not kept apart, on its only one.
fn went_their_ways(switches: &[(bool, Retention)], limit: u32) {
    for (marked, retention) in switches {
        let expected = match (limit, *marked) {
            (0, _) => [Retention::None, Retention::ByRun],
            (_, false) => [Retention::None, Retention::None],
            (_, true) => [OPEN, OPEN],
        };
        assert!(
            expected.contains(retention),
            "{limit}, {marked}: {retention:?}"
        );
    }
}

crate::for_each_lowering! {
    /// A frame a debugger's evaluation left a block over goes on in optimized
    /// code though the copy that stood had no way for it, or none had been
    /// compiled yet: the refusal is feedback, and the next copy lays out a way
    /// that shares the registers, or shares them throughout past the limit. One
    /// that no block names the registers of goes on apart from it.
    // spec: vm.machine.shared-variable-in-its-slot
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.switch-into-optimized-code
    fn a_marked_frame_a_copy_has_no_way_for_gets_one(lowering) {
        let expected = 3 + 5 + (0..3000).sum::<i64>();
        for (limit, warm) in [(2_000, true), (2_000, false), (0, true), (0, false)] {
            let _limit = SplitUpTo::new(limit);
            let mut subject = looping(NOTHING_MADE, lowering);
            let _debugger = attach_unattended(&mut subject.interpreter);
            if warm {
                subject.warm("run:", 3, expected);
            } else {
                (subject.interpreter).set_stress(StressMode::OptimizeEarly, true);
                assert_eq!(subject.send("run:", 3).answer, expected);
            }
            went_their_ways(&switches_of(&mut subject, "summing:"), limit);
            (subject.interpreter)
                .enter(|mutator| mutator.jit.before_search = Some(make_a_block));
            let mut marked = 0;
            for _ in 0..3 {
                // The block is made over each of these frames, and the third
                // finds the copy the first led to.
                let code = body(&mut subject, "summing:");
                MADE_OVER.set(Some(code));
                assert_eq!(subject.send("run:", 3).answer, expected);
                assert!(MADE_OVER.take().is_none(), "the block was made");
                let switches = switches_of(&mut subject, "summing:");
                went_their_ways(&switches, limit);
                marked += switches.iter().filter(|(marked, _)| *marked).count();
            }
            // Without a block, it goes on as it did.
            assert_eq!(subject.send("run:", 3).answer, expected);
            let switches = switches_of(&mut subject, "summing:");
            went_their_ways(&switches, limit);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            assert!(marked > 0, "{limit}, {warm}: a marked frame went on");
        }
    }
}

/// `summing:` keeps a block that names `shared` at the turn `at` and goes on for
/// many; `run:` has it made before the loop is in optimized code, late, and
/// never, and runs the block once `summing:` returned.
const MADE_AT_A_TURN: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | keeping = Keeping new. |
    ) (
      class Keeping = Object new (
        | held ::= nil. |
      ) (
        public ifTrue: action = (
          held:: action.
          ^0
        )
        public value = (
          held isNil ifTrue: [^0].
          ^held value
        )
      )

      summing: value at: turn = (
        | shared ::= value. index ::= 0. |
        [index < 400] whileTrue: [
          (index = turn ifTrue: [keeping] ifFalse: [index = 2]) ifTrue: [shared:: shared + 7. shared].
          shared:: shared + index.
          index:: index + 1.
          index \\\\ 50 = 0 ifTrue: [shared:: shared + keeping value].
        ].
        ^shared
      )

      public run: value = (
        | sum |
        sum:: self summing: value at: 1.
        sum:: sum + (self summing: value at: 300).
        sum:: sum + (self summing: value at: -1).
        ^sum + keeping value
      )
    ) : ()
"};

crate::for_each_lowering! {
    /// A frame goes the way its registers are shared: one that kept a block
    /// before it came into the copy goes the way that shares them, one that
    /// kept none the other, which leads into the first at the turn the block is
    /// made; and each answers what the interpreter does, whatever the limit.
    // spec: vm.machine.shared-variable-in-its-slot
    // spec: vm.machine.switch-into-optimized-code
    fn a_marked_frame_enters_the_way_that_shares(lowering) {
        let mut subject = Subject::new(MADE_AT_A_TURN, lowering, false);
        subject.interpreter.set_jit_enabled(false);
        // The block the last run kept is the next one's too.
        subject.send("run:", 3);
        let expected = subject.send("run:", 3).answer;
        assert_eq!(subject.send("run:", 3).answer, expected, "it settles");
        for limit in [2_000, 0] {
            let _limit = SplitUpTo::new(limit);
            let mut subject = looping(MADE_AT_A_TURN, lowering);
            subject.send("run:", 3);
            subject.warm("run:", 3, expected);
            let switches = switches_of(&mut subject, "summing:at:");
            went_their_ways(&switches, limit);
            if a_stress_mode_is_on() || lowering == Lowering::Reference {
                continue;
            }
            for came in [false, true] {
                let went = switches.iter().filter(|(marked, _)| *marked == came);
                assert!(went.count() > 0, "{limit}, marked: {came}");
            }
        }
    }
}

/// `holding:at:` holds an array only a `WeakArray` names beside it, reads it no
/// more past the block a condition that is no Boolean at the turn `turn` is
/// handed, which reads it, and has a collection run right after that turn and
/// at the loop's end; it answers whether the array was gone at each.
fn watched(kept: bool) -> String {
    const SOURCE: &str = indoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            weak = platform kernel WeakArray new: 1.
            keeping = Keeping new.
            passing = Passing new.
            total ::= 0.
          |
        ) (
          class Keeping = Object new (
            | held ::= nil. |
          ) (
            public ifTrue: action = (
              held:: action.
              ^0
            )
            public forget = (
              held:: nil.
            )
          )

          class Passing = Object new () (
            public ifTrue: action = (
              ^action value
            )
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

          gone = (
            self collect.
            ^(weak at: 1) isNil ifTrue: [1] ifFalse: [0]
          )

          holding: value at: turn = (
            | held ::= {value}. index ::= 0. seen ::= 0. |
            weak at: 1 put: held.
            [index < 12] whileTrue: [
              (index = turn ifTrue: [CONDITION] ifFalse: [index = 2]) ifTrue: [total:: total + (held at: 1)].
              index = 4 ifTrue: [seen:: seen + self gone].
              index:: index + 1.
              index > 5 ifTrue: [
                (index = 9) ifTrue: [seen:: seen * 10 + self gone].
              ].
            ].
            ^seen * 10 + self gone
          )

          afterwards: value at: turn = (
            | held ::= {value}. index ::= 0. seen ::= 0. |
            weak at: 1 put: held.
            (turn = 1 ifTrue: [CONDITION] ifFalse: [turn = 2]) ifTrue: [total:: total + (held at: 1)].
            [index < 12] whileTrue: [
              index = 4 ifTrue: [seen:: seen + self gone].
              index:: index + 1.
            ].
            ^seen * 10 + self gone
          )

          public run: value = (
            | seen |
            seen:: self holding: value at: 1.
            seen:: seen * 1000 + (self holding: value at: 7).
            seen:: seen * 1000 + (self holding: value at: 100).
            seen:: seen * 100 + (self afterwards: value at: 1).
            seen:: seen * 100 + (self afterwards: value at: 2).
            seen:: seen * 100 + (self afterwards: value at: 3).
            keeping forget.
            ^seen
          )
        ) : ()
    "};
    SOURCE.replace("CONDITION", if kept { "keeping" } else { "passing" })
}

crate::for_each_lowering! {
    /// What a collection takes of what a frame held is the same in the
    /// interpreter, in baseline code, on either way of a copy and in one whose
    /// scopes are not kept apart: a variable a block may still read keeps its
    /// object though the copy never made the block, and one that none reads lets
    /// go of it.
    // spec: vm.machine.shared-variable-in-its-slot
    // spec: runtime.memory.variable-lifetime
    fn what_a_weak_array_shows_does_not_depend_on_the_split(lowering) {
        for kept in [true, false] {
            let source = watched(kept);
            let mut subject = Subject::new(&source, lowering, false);
            subject.interpreter.set_jit_enabled(false);
            let expected = subject.send("run:", 3).answer;
            assert!(lowering == Lowering::Reference || expected != 0, "some are gone");
            // Optimized code keeps what the frame's blocks may read as long as
            // the frame stands.
            if lowering == Lowering::Optimized {
                continue;
            }
            let mut subject = Subject::new(&source, lowering, false);
            assert_eq!(subject.send("run:", 3).answer, expected, "{kept}: baseline code");
            subject.warm("run:", 3, expected);
            for limit in [2_000, 0] {
                for reenters in [false, true] {
                    let _limit = SplitUpTo::new(limit);
                    let mut subject = looping(&source, lowering);
                    (subject.interpreter).set_stress(StressMode::ReenterLoops, reenters);
                    subject.warm("run:", 3, expected);
                    let ran = subject.send("run:", 3);
                    assert_eq!(ran.answer, expected, "{kept}, {limit}, {reenters}");
                }
            }
        }
    }
}

/// `turning:` hands an inlined method a block over an object nothing else
/// reaches, and the method makes a block of its own at every seventh turn.
/// `reading:with:odd:watched:` reads the given one before that alone,
/// `parting:with:odd:watched:` past it on one of two ways that both make one and
/// come together. `turning: 1` answers whether the object is gone at such a turn
/// once a collection ran.
const READ_BEFORE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        passing = Passing new.
        reader = Reader new.
        weak = platform kernel WeakArray new: 1.
      |
    ) (
      class Passing = Object new () (
        public ifTrue: action = (
          ^action value
        )
      )

      class Reader = Object new () (
        public reading: block with: condition odd: odd watched: watched = (
          | own ::= 1. |
          condition = 7 ifTrue: [^block value].
          condition ifTrue: [own:: own + 1].
          ^own + (gone: watched)
        )

        public parting: block with: condition odd: odd watched: watched = (
          | own ::= 1. |
          condition = 7 ifTrue: [^block value].
          odd ifTrue: [
            condition ifTrue: [own:: own + 1].
          ] ifFalse: [
            condition ifTrue: [own:: own + 1].
            own:: own + block value.
          ].
          ^own + (gone: watched)
        )
      )

      gone: watched = (
        | index ::= 0. last |
        watched ifFalse: [^0].
        last:: (Array new: 400000) size.
        [index < 20] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        ^(weak at: 1) isNil ifTrue: [1000] ifFalse: [0]
      )

      watch: held = (
        weak at: 1 put: held.
        ^held
      )

      public turning: value = (
        | index ::= 0. answer ::= 0. |
        [index < 500] whileTrue: [
          | held condition |
          index:: index + 1.
          held:: watch: {index}.
          condition:: index \\\\ 7 = 3 ifTrue: [passing] ifFalse: [index \\\\ 2 = 0].
          answer:: answer + ((reader CALLED: [held at: 1] with: condition odd: index \\\\ 2 = 1 watched: index = (493 * value)) // 1000).
        ].
        ^answer
      )
    ) : ()
"};

/// A block the compile eliminated goes with the variable that held it: past the
/// making of another block, which found it read for the last time, no
/// description names it on whichever way a frame came, so that a collection
/// takes what it copied.
// spec: runtime.memory.variable-lifetime
// spec: vm.machine.shared-variable-in-its-slot
#[test]
fn a_block_read_before_another_is_made_keeps_nothing() {
    for called in ["reading", "parting"] {
        let source = READ_BEFORE.replace("CALLED", called);
        let mut subject = Subject::new(&source, Lowering::Optimized, true);
        // Once a frame made a block, the interpreter keeps every register one of
        // its body names, and so the block given: what is asked of optimized code
        // is asked of a frame no mode hands to the interpreter.
        for mode in [
            StressMode::InterpretCallees,
            StressMode::LeaveCallers,
            StressMode::ForceDeopts,
            StressMode::DiscardOptimized,
        ] {
            subject.interpreter.set_stress(mode, false);
        }
        subject.warm("turning:", 0, 0);
        assert_eq!(subject.send("turning:", 1).answer, 1, "{called}");
    }
}

crate::for_each_lowering! {
    /// One step more or less decides whether a scope's ways are kept apart, and
    /// nothing a program answers.
    // spec: vm.machine.shared-variable-in-its-slot
    fn a_scope_past_the_split_limit_keeps_its_slots_from_its_entry(lowering) {
        let mut subject = Subject::new(MADE_AT_A_TURN, lowering, false);
        subject.interpreter.set_jit_enabled(false);
        subject.send("run:", 3);
        let expected = subject.send("run:", 3).answer;
        // Whether the copies of the method have a way of their own for frames
        // that share their registers.
        let is_apart = |limit: u32| {
            let _limit = SplitUpTo::new(limit);
            let mut subject = Subject::new(MADE_AT_A_TURN, lowering, true);
            subject.send("run:", 3);
            subject.warm("run:", 3, expected);
            let code = body(&mut subject, "summing:at:");
            subject.interpreter.enter(|mutator| {
                (mutator.jit.bodies.iter())
                    .filter(|copy| {
                        copy.is_entrant() && std::ptr::eq(copy.code.as_ptr(), Rc::as_ptr(&code))
                    })
                    .flat_map(|copy| &copy.polls)
                    .any(|poll| {
                        let scopes = &poll.facts.scopes;
                        scopes.len() == 1 && scopes[0].retention == OPEN
                    })
            })
        };
        if a_stress_mode_is_on() || lowering == Lowering::Reference {
            is_apart(0);
            is_apart(2_000);
            return;
        }
        let (mut below, mut enough) = (0, 2_000);
        assert!(!is_apart(below) && is_apart(enough));
        while enough - below > 1 {
            let middle = below.midpoint(enough);
            if is_apart(middle) {
                enough = middle;
            } else {
                below = middle;
            }
        }
        assert!(enough > 20, "{enough} steps");
    }
}

/// A `Float` summed in a loop inside `loops - 1` others, which a condition that
/// is no Boolean at one turn hands a block that adds to it: to a method that
/// keeps it (`keeping`) or evaluates it (`passing`); `outside:` sends `adding:`,
/// which does so too, from a loop of its own.
fn floats(receiver: &str, loops: usize) -> String {
    const SOURCE: &str = indoc! {"
        class Floats = Object new (
          |
            keeping = Keeping new.
            passing = Passing new.
          |
        ) (
          class Keeping = Object new (
            | held ::= nil. |
          ) (
            public ifTrue: action = (
              held:: action.
              ^0
            )
          )

          class Passing = Object new () (
            public ifTrue: action = (
              ^action value
            )
          )

          public summing: start = (
            | sum index |
            sum:: start * 2.0.
            index:: 0.
            OPENED[index \\\\ 10 < 9] whileTrue: [
              sum:: sum * 1.5.
              (index = 7 ifTrue: [RECEIVER] ifFalse: [index = 2]) ifTrue: [sum:: sum + 1.0].
              index:: index + 1.
            ].CLOSED
            ^sum
          )

          adding: condition = (
            | sum ::= 1. |
            condition ifTrue: [sum:: sum + 1].
            ^sum
          )

          public outside: start = (
            | sum index |
            sum:: start.
            index:: 0.
            [index < 4] whileTrue: [
              sum:: sum + (self adding: (index = 2 ifTrue: [RECEIVER] ifFalse: [index = 1])).
              index:: index + 1.
            ].
            ^sum
          )

          public run = (
            ^(self outside: 1.5) + (self summing: 1.5)
          )
        ) : ()
    "};
    SOURCE
        .replace("RECEIVER", receiver)
        .replace("OPENED", &"[index < 30] whileTrue: [".repeat(loops - 1))
        .replace("CLOSED", &" index:: index + 1. ].".repeat(loops - 1))
}

/// The graph of `selector`'s copy once `source` ran.
fn graph_of(source: &str, selector: &str) -> Graph {
    let tree = tree_of_run(source, selector);
    let plan = plan(&tree, Speculation::Traps);
    let graph = build_represented(&tree, &plan, Speculation::Traps);
    assert_eq!(verify(&graph), Ok(()));
    graph
}

/// Every node of `graph` in a block of a way `asked` says yes to, with its
/// block's number.
fn nodes_where(
    graph: &Graph,
    asked: impl Fn(Option<SharingState>) -> bool,
) -> Vec<(BlockId, &Node)> {
    (0..graph.blocks.len())
        .map(BlockId::of_index)
        .filter(|block| asked(graph.state_in(*block, ScopeId::ROOT)))
        .flat_map(|block| {
            graph.blocks[block.index()]
                .nodes
                .iter()
                .map(move |node| (block, node))
        })
        .collect()
}

/// Whether the code reads or writes a shared register's word.
fn reaches_a_word(graph: &Graph, node: &Node) -> bool {
    match node {
        Node::StoreShared { .. } => true,
        Node::FrameRead { register, .. } => graph.shared.contains(*register),
        _ => false,
    }
}

/// A variable a block names lies in a register, a raw double among them, until
/// the block is made, and from there on in its word: no way reads or writes the
/// word before, every head of a loop there holds the `Float` unboxed, and past
/// it the value is stored. Past the limit it lies in the word from the entry on.
// spec: vm.machine.shared-variable-in-its-slot
#[test]
fn a_variable_stays_in_a_register_until_a_block_shares_it() {
    let source = floats("keeping", 1);
    let free = |state| state == Some(SharingState::Free);
    let holds_a_double = |graph: &Graph, asked: &dyn Fn(Option<SharingState>) -> bool| {
        (0..graph.blocks.len()).map(BlockId::of_index).any(|block| {
            let phis = &graph.blocks[block.index()].phis;
            asked(graph.state_in(block, ScopeId::ROOT))
                && (phis.iter()).any(|phi| {
                    phi.register.is_some()
                        && graph.representation(phi.value) == Representation::Float64
                })
        })
    };
    let graph = graph_of(&source, "summing:");
    let before = nodes_where(&graph, free);
    assert!(!before.is_empty());
    let makes = |block: BlockId| {
        let mut nodes = graph.blocks[block.index()].nodes.iter();
        nodes.any(|node| matches!(node, Node::Frame { instruction, .. } if instruction.retains()))
    };
    for (block, node) in before {
        assert!(
            !reaches_a_word(&graph, node) || makes(block),
            "{block:?}: {node:?}"
        );
    }
    assert!(holds_a_double(&graph, &free));
    let open = |state| state == Some(SharingState::Open);
    let past = nodes_where(&graph, open);
    assert!(
        past.iter()
            .any(|(_, node)| matches!(node, Node::StoreShared { .. }))
    );
    assert!(!holds_a_double(&graph, &open));
    let _limit = SplitUpTo::new(0);
    let graph = graph_of(&source, "summing:");
    assert_eq!(graph.ways.len(), 1);
    let stored = nodes_where(&graph, |_| true);
    assert!(
        stored
            .iter()
            .any(|(_, node)| matches!(node, Node::StoreShared { .. }))
    );
    assert!(!holds_a_double(&graph, &|_| true));
}

/// A block the copy evaluates itself has no word to find a variable in: nothing
/// is stored, and the way past it, not a word of the frame, says that the frame
/// keeps what the block names.
// spec: vm.machine.shared-variable-in-its-slot
// spec: vm.machine.eliminated-block-made-once
#[test]
fn an_inlined_fallback_block_leaves_its_variable_in_a_register() {
    let source = floats("passing", 1);
    let graph = graph_of(&source, "summing:");
    let notes = |graph: &Graph| {
        nodes_where(graph, |_| true)
            .iter()
            .any(|(_, node)| matches!(node, Node::NoteRetained { .. }))
    };
    assert!(!nodes_where(&graph, |state| state == Some(SharingState::Noted)).is_empty());
    for (block, node) in nodes_where(&graph, |_| true) {
        assert!(!reaches_a_word(&graph, node), "{block:?}: {node:?}");
    }
    assert!(!notes(&graph));
    let _limit = SplitUpTo::new(0);
    assert!(notes(&graph_of(&source, "summing:")));
}

/// A way past a block's making leads to no way before it, with the making in one
/// loop, in two and in three: a frame leaves its loop in the middle of a turn
/// and goes around the loop of its own way. A graph with a way back is refused.
// spec: vm.machine.shared-variable-in-its-slot
#[test]
fn no_graph_leads_back_from_a_way_that_shares() {
    for receiver in ["keeping", "passing"] {
        for loops in 1..=3 {
            let mut graph = graph_of(&floats(receiver, loops), "summing:");
            let shared = |state: Option<SharingState>| state > Some(SharingState::Free);
            let heads = |graph: &Graph, shares: bool| {
                (0..graph.blocks.len())
                    .map(BlockId::of_index)
                    .filter(|block| graph.blocks[block.index()].loop_head)
                    .filter(|block| shared(graph.state_in(*block, ScopeId::ROOT)) == shares)
                    .count()
            };
            // A turn left in a loop's middle is finished apart from the turns
            // that come in at the head of the loop around it.
            let past = loops * (loops + 1) / 2;
            assert_eq!((heads(&graph, false), heads(&graph, true)), (loops, past));
            let past = (0..graph.blocks.len())
                .map(BlockId::of_index)
                .find(|block| {
                    let block = &graph.blocks[block.index()];
                    block.loop_head
                        && shared(
                            graph.ways[block.stands_at.way().0 as usize].state_of(ScopeId::ROOT),
                        )
                })
                .expect("a head past the making");
            let free = (graph.ways.iter())
                .position(|way| way.state_of(ScopeId::ROOT) == Some(SharingState::Free))
                .expect("a way before it");
            let head = &mut graph.blocks[past.index()];
            head.stands_at =
                (head.stands_at).doctored(WayId(u32::try_from(free).expect("few ways")));
            let verdict = verify(&graph);
            assert!(
                matches!(verdict, Err(VerifyError::WaysDisagree { .. })),
                "{receiver}, {loops}: {verdict:?}"
            );
        }
    }
}

/// A callee whose ways are kept apart ends them where it returns: the scope it
/// is inlined into goes on on the one way it came.
// spec: vm.machine.shared-variable-in-its-slot
#[test]
fn a_split_callee_does_not_split_its_caller() {
    let source = floats("passing", 1);
    let count = |limit: u32| {
        let _limit = SplitUpTo::new(limit);
        let graph = graph_of(&source, "outside:");
        assert_eq!(graph.ways.len() > 1, limit > 0);
        assert_eq!(graph.scope(ScopeId::ROOT).split, Split::Never);
        let stands = (graph.blocks.iter())
            .filter(|block| block.stands_at.scope() == ScopeId::ROOT)
            .count();
        (stands, graph.blocks.len())
    };
    let ((own, all), (once, once_all)) = (count(2_000), count(0));
    assert!(own <= once, "{own} blocks of the caller, {once} on one way");
    assert!(all > once_all);
}

/// `run:` loops over `statements`, `condition` true at a turn, none at others
/// and no Boolean, one that evaluates the block it is handed, at one; beside it
/// `methods`.
fn growing(statements: &str, methods: &str) -> String {
    const SOURCE: &str = indoc! {"
        class Growing = Object new (
          | passing = Passing new. |
        ) (
          class Passing = Object new () (
            public ifTrue: action = (
              ^action value
            )
          )
        METHODS
          run: start = (
            | sum index condition |
            sum:: start.
            index:: 0.
            [index < 9] whileTrue: [
              condition:: index = 7 ifTrue: [passing] ifFalse: [index = 2].
              STATEMENTS
              index:: index + 1.
            ].
            ^sum
          )

          public run = (
            ^self run: 1.5
          )
        ) : ()
    "};
    SOURCE
        .replace("STATEMENTS", statements)
        .replace("METHODS", methods)
}

/// The nodes of the graph of `selector` once `source` ran, planned with room for
/// whatever it sends, and the bytes of the code a compile makes of it.
fn size_of(source: &str, selector: &str) -> [usize; 2] {
    let limits = Limits {
        method: 10_000,
        compile: 1_000_000,
        recursion: 1_000,
        ..Limits::STANDARD
    };
    let tree = tree_of_run_within(source, selector, &limits);
    let plan = plan_with(&tree, &limits, Speculation::Traps);
    let graph = build_represented(&tree, &plan, Speculation::Traps);
    assert_eq!(verify(&graph), Ok(()));
    let nodes = graph.blocks.iter().map(|block| block.nodes.len()).sum();
    let compiled = compile_tree(
        &tree_of_run(source, selector),
        MacroAssembler::new(Abi::host()),
        BodyRole::Method,
        false,
        Speculation::Traps,
    );
    let compiled = compiled.unwrap_or_else(|_| panic!("the copy is compiled"));
    [nodes, compiled.code.bytes.len()]
}

/// Twice the makings beside one another, in one scope or in one inlined for each,
/// add twice the nodes and twice the code; twice the loops in one another around
/// a making at most four times, a turn left being laid out once more a loop; and
/// scopes in one another, each with two, whose ways multiply, never add more than
/// the limit's steps, a step at most two nodes.
// spec: vm.machine.shared-variable-in-its-slot
#[test]
fn a_copy_grows_with_its_makings_and_no_further_than_the_limit() {
    let site = "condition ifTrue: [sum:: sum + 1.0]. ";
    let sites = |count: usize| growing(&site.repeat(count), "");
    let scopes = |count: usize| {
        growing(
            &"sum:: sum + (self adding: condition). ".repeat(count),
            "adding: condition = (| own ::= 1.0. | condition ifTrue: [own:: own + 1.0]. ^own)",
        )
    };
    let loops = |count: usize| floats("passing", count);
    let nested = |count: usize| {
        let method = |number: usize| {
            let called = if number + 1 < count {
                format!("own:: own + (self adding{}: condition). ", number + 1)
            } else {
                String::new()
            };
            format!(
                "adding{number}: condition = (| own ::= 1.0. | \
                 condition ifTrue: [own:: own + 1.0]. {called}\
                 condition ifTrue: [own:: own + 1.0]. ^own) "
            )
        };
        growing(
            "sum:: sum + (self adding0: condition).",
            &(0..count).map(method).collect::<String>(),
        )
    };
    type Source<'shape> = &'shape dyn Fn(usize) -> String;
    let shapes: [(&str, &str, Source<'_>, Option<usize>); 4] = [
        ("sites", "run:", &sites, Some(2)),
        ("scopes", "run:", &scopes, Some(2)),
        ("loops", "summing:", &loops, Some(4)),
        ("nested", "run:", &nested, None),
    ];
    for (name, selector, shape, times) in shapes {
        let sizes = [1, 2, 4, 8, 16].map(|count| {
            let source = shape(count);
            let split = size_of(&source, selector);
            let _limit = SplitUpTo::new(0);
            let once = size_of(&source, selector);
            let most = once[0] + 2 * Limits::STANDARD.split as usize;
            assert!(split[0] <= most, "{name}, {count}: {split:?}, {once:?}");
            split
        });
        let Some(times) = times else {
            continue;
        };
        for measure in 0..2 {
            // What a body has beside its makings stays as it is, but for the
            // lengths of jumps and the padding.
            for three in sizes.windows(3) {
                let added = three[1][measure].saturating_sub(three[0][measure]);
                let next = three[2][measure].saturating_sub(three[1][measure]);
                assert!(next <= times * added + 32, "{name}: {sizes:?}");
            }
        }
    }
}
