//! Blocks nothing makes whose captured variable is written while they live
//! (`docs/design/execution.md`, "Blocks with their home"). The compiler gives a
//! variable a block copied no other value while the block lives, so that only
//! an image's code does: each program here has its instructions changed to.

use std::rc::Rc;

use indoc::{formatdoc, indoc};

use super::leaving_tests::body;
use super::optimizing::Speculation;
use super::optimizing::build::build_represented;
use super::optimizing::graph::{BlockId, Graph, Node, Representation, SharingState, Split};
use super::optimizing::plan::{BlockPlan, Limits, plan};
use super::optimizing::tree::SnapshotTree;
use super::optimizing::verify::verify;
use super::standing_tests::Subject;
use crate::bytecode::{CompiledCode, Instruction, Literal};
use crate::heap::ClassReference;
use crate::interpreter::Mutator;
use crate::mixin::MethodEntry;
use crate::{Lowering, StressMode, Symbol};

/// What a program stores where `overwriting` has it write the register the block
/// made last copied its value from.
const OVERWRITES: i64 = 99;

/// Each method makes a block over `kept` and assigns `written` while the block
/// lives, which `overwriting` turns into an assignment of `kept`.
///
/// `straight:` evaluates the block, in which a `count` past 1,000 is met for the
/// first time; `leaving:` meets one while the block waits; `calling:` calls a
/// method too heavy to inline, which fills eden and has the old space collected,
/// meanwhile; `twice:` makes another over the same variable after it; `turning:` makes the block anew at each turn of a loop; `halving:`
/// does so over a `Float` it computed; `nesting:` over a block over a value; and
/// `sharing:` in a loop whose `keeping`, no Boolean, keeps at one turn a block
/// that names `sum`.
const PROGRAMS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        keeping = Keeping new.
        last ::= nil.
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

      weigh: value = (
        | index ::= 0. |
        last:: (Array new: 400000) size.
        [index < 2000] whileTrue: [
          last:: {index. index. index. index}.
          index:: index + 1.
        ].
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
        ^0
      )

      public straight: count = (
        | kept = count + 1. late written |
        late:: [:add | (add > 1000 ifTrue: [add negated] ifFalse: [add]) + kept].
        written:: 99.
        ^late value: count
      )

      public leaving: count = (
        | kept = count + 1. late written |
        late:: [:add | kept + add].
        written:: 99.
        count > 1000 ifTrue: [last:: count negated].
        ^late value: 10
      )

      public calling: count = (
        | kept = {count + 1}. late written |
        late:: [:add | (kept at: 1) + add].
        written:: 99.
        self weigh: count.
        ^late value: 10
      )

      public twice: count = (
        | kept = count + 1. first second written |
        first:: [:add | kept + add].
        written:: 99.
        second:: [:add | (kept + add) + add].
        count > 1000 ifTrue: [last:: count negated].
        ^(first value: 10) + (second value: 10)
      )

      public turning: count = (
        | sum ::= 0. index ::= 0. |
        [index < 50] whileTrue: [
          | kept = index * 2. late written |
          late:: [:add | kept + add].
          written:: 99.
          index = count ifTrue: [last:: count negated].
          sum:: sum + (late value: index).
          index:: index + 1.
        ].
        ^sum
      )

      public halving: count = (
        | sum ::= 0.0. index ::= 0. scale ::= 0.5. |
        [index < 50] whileTrue: [
          | kept = scale * 3.0. late written |
          late:: [:add | kept + add].
          written:: 99.
          index = count ifTrue: [last:: count negated].
          sum:: sum + (late value: scale).
          scale:: scale + 0.5.
          index:: index + 1.
        ].
        ^sum = 2550.0 ifTrue: [1] ifFalse: [0]
      )

      public nesting: count = (
        | kept = count + 1. inner late written |
        inner:: [:add | kept + add].
        late:: [:add | (inner value: add) + 1].
        written:: 99.
        count > 1000 ifTrue: [last:: count negated].
        ^late value: 10
      )

      public sharing: count = (
        | sum ::= 0. index ::= 0. condition |
        [index < 50] whileTrue: [
          | kept = index * 2. late written |
          late:: [:add | kept + add].
          written:: 99.
          condition:: index = 7 ifTrue: [keeping] ifFalse: [index = 2].
          condition ifTrue: [sum:: sum + 1].
          index = count ifTrue: [last:: count negated].
          sum:: sum + (late value: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// The methods of `PROGRAMS`.
const METHODS: [&str; 8] = [
    "straight:",
    "leaving:",
    "calling:",
    "twice:",
    "turning:",
    "halving:",
    "nesting:",
    "sharing:",
];

/// Has each method of the module's class `class` write `OVERWRITES`, wherever it
/// loads it, into the register the block it made last copied its value from.
fn overwriting<'gc>(mutator: &mut Mutator<'gc>, class: ClassReference<'gc>) {
    let application = mutator.heap.class_application(class).expect("a class");
    let superclass = application.superclass.clone();
    let original = application.mixin.clone();
    // Each nested class is declared by the module made here, not by the one
    // loaded.
    let nested = (mutator.heap.nested_mixins(&original).iter())
        .map(|nested| Rc::new((**nested).clone().with_declared_nested(Vec::new())))
        .collect();
    let mut root = (*original).clone().with_declared_nested(nested);
    for selector in METHODS.map(Symbol::intern) {
        let mut method = (**root.compiled_method(selector).expect("the method")).clone();
        let mut instructions = method.code.instructions();
        let mut source = None;
        let mut overwritten = 0;
        for instruction in &mut instructions {
            match instruction {
                Instruction::MakeClosure { copied, .. } if copied.len() == 1 => {
                    source = Some(copied[0]);
                }
                Instruction::LoadLiteral {
                    destination,
                    literal: Literal::SmallInteger(OVERWRITES),
                } => {
                    *destination = source.expect("a block was made");
                    overwritten += 1;
                }
                _ => {}
            }
        }
        assert_eq!(overwritten, 1, "{selector:?}");
        let mut code = CompiledCode::new(
            method.code.kind,
            instructions,
            method.code.argument_count,
            method.code.register_count,
            method.code.copied_count,
            method.code.statement_program_counter.clone(),
            method.code.source,
        );
        code.local_count = method.code.local_count;
        code.inlined_lifetimes = method.code.inlined_lifetimes.clone();
        method.code = Rc::new(code);
        (root.methods).insert(selector, MethodEntry::Compiled(Rc::new(method)));
    }
    let application = mutator.apply_mixin(&Rc::new(root), superclass.as_ref());
    assert!(mutator.heap.class_set_application(class, application));
}

/// The method that sends `selector` in a loop and answers what it answered last:
/// optimized code inlines it there, its blocks with it. A method without a loop
/// that the host sends runs in baseline code for good.
fn repeating(selector: &str) -> String {
    let (first, rest) = selector.split_at(1);
    format!("repeat{}{rest}", first.to_uppercase())
}

fn subject() -> Subject {
    let repeating: String = METHODS
        .map(|selector| {
            formatdoc! {"
                public {name} count = (
                  | index ::= 0. answer |
                  [index < 3] whileTrue: [
                    answer:: self {selector} count.
                    index:: index + 1.
                  ].
                  ^answer
                )
                ", name = repeating(selector)}
        })
        .concat();
    let source = PROGRAMS.replace(") : ()", &format!("{repeating}) : ()"));
    Subject::doctored(&source, Lowering::Optimized, true, overwriting)
}

/// What each method answers for a `count` of 5 and for one that is met for the
/// first time: a `count` past 1,000, or the turn it names.
const ANSWERS: [(&str, i64, [i64; 2]); 8] = [
    ("straight:", 2_000, [11, 1]),
    ("leaving:", 2_000, [16, 2_011]),
    ("calling:", 2_000, [16, 2_011]),
    ("twice:", 2_000, [135, 2_130]),
    ("turning:", 30, [3_675, 3_675]),
    ("halving:", 30, [1, 1]),
    ("nesting:", 2_000, [17, 2_012]),
    ("sharing:", 30, [3_676, 3_676]),
];

/// A block nothing makes answers with what its variable held where it was made,
/// though the variable is assigned before it is evaluated: read by the code it is
/// inlined in, kept across a call and through a collection, made into a closure
/// by an exit in it or while it waits, beside another block over what the
/// variable holds later, over the value of its own turn, over an
/// unboxed `Float`, over another such block, and on both ways of a copy that
/// keeps apart what shares its registers.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_block_made_late_has_the_value_it_captured() {
    for (sent, first, [expected, left]) in ANSWERS {
        let selector = repeating(sent);
        let selector = selector.as_str();
        // Turn 60 is none of any loop's.
        let never = if first == 30 { 60 } else { 5 };
        for mode in [
            None,
            Some(StressMode::ForceDeopts),
            Some(StressMode::LeaveCallers),
            Some(StressMode::MoveObjects),
            Some(StressMode::ReenterLoops),
        ] {
            let mut subject = subject();
            subject.warm(selector, never, expected);
            if let Some(mode) = mode {
                subject.interpreter.set_stress(mode, true);
                for _ in 0..8 {
                    let answer = subject.send(selector, never).answer;
                    assert_eq!(answer, expected, "{selector}, {mode:?}");
                }
            }
            let answer = subject.send(selector, first).answer;
            assert_eq!(answer, left, "{selector}, {mode:?}, left");
        }
    }
}

/// The graph of `selector`, its sites run, and how many blocks its plan
/// eliminates.
fn graph_of(subject: &mut Subject, selector: &str) -> (Graph, usize) {
    let code = body(subject, selector);
    subject.interpreter.enter(|mutator| {
        let base = mutator.caches.known_base(&code).expect("it ran");
        let tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &Limits::STANDARD,
        )
        .expect("a compiled body is snapshotted");
        let plan = plan(&tree, Speculation::Traps);
        let eliminated = (plan.blocks.values())
            .filter(|planned| matches!(planned, BlockPlan::Eliminated(_)))
            .count();
        let graph = build_represented(&tree, &plan, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()));
        (graph, eliminated)
    })
}

/// Each such block is eliminated, and what it captured is a value of its own: a
/// raw double where the variable held one, and on each way of a graph that keeps
/// two, one a making.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_block_is_eliminated_though_its_captured_variable_is_written() {
    let mut subject = subject();
    for (selector, first, [expected, _]) in ANSWERS {
        let never = if first == 30 { 60 } else { 5 };
        for _ in 0..4 {
            assert_eq!(subject.send(selector, never).answer, expected);
        }
        let (graph, blocks) = graph_of(&mut subject, selector);
        assert_eq!(
            blocks,
            1 + usize::from(["nesting:", "twice:"].contains(&selector)),
            "{selector}"
        );
        assert_eq!(graph.captured_registers().len(), blocks, "{selector}");
        let captured = graph.captured_registers();
        let copies: Vec<_> = (0..graph.blocks.len())
            .flat_map(|block| {
                let id = BlockId::of_index(block);
                let state = graph.state_in(id);
                (graph.blocks[block].nodes.iter()).map(move |node| (state, node))
            })
            .filter_map(|(state, node)| match node {
                Node::Copy {
                    destination_register,
                    source,
                } if captured.contains(destination_register) => {
                    Some((state, graph.representation(*source)))
                }
                _ => None,
            })
            .collect();
        let raw = Representation::Float64;
        assert!(
            (copies.iter()).all(|(_, held)| (*held == raw) == (selector == "halving:")),
            "{selector}: {copies:?}"
        );
        if selector == "sharing:" {
            assert_eq!(graph.split, Split::Ways, "{selector}");
            for asked in [SharingState::Free, SharingState::Open] {
                assert!(copies.iter().any(|(state, _)| *state == Some(asked)));
            }
        }
    }
}
