use std::cell::Cell;

use super::{Location, Move, PointKind, SlotNumbers, SlotPool, SlotSpot, Spot, allocate, parallel};
use crate::bytecode::{Instruction, IntegerOperation, Literal};
use crate::jit::macro_assembler::{Abi, Roles};
use crate::jit::optimizing::build::build_speculating as build;
use crate::jit::optimizing::description::FrameSlot;
use crate::jit::optimizing::graph::{BlockId, Graph, Node};
use crate::jit::optimizing::liveness::{Resumes, block_order, intervals};
use crate::jit::optimizing::metadata::{allocate_and_describe, metadata, replay_with_leaf_calls};
use crate::jit::optimizing::snapshot::Snapshot;
use crate::jit::optimizing::verify::VerifyError;
use crate::jit::optimizing::{
    LOW, corpus_of_bodies, shipped_bodies, test_send, test_snapshot, test_snapshot_with_arguments,
    unrun_every_site, unrun_site,
};

fn allocated(snapshot: &Snapshot, abi: Abi) -> (Graph, super::Allocation) {
    let graph = build(snapshot);
    let allocation = allocate(
        &graph,
        &intervals(&graph, &block_order(&graph)),
        &Roles::of_abi(abi),
    );
    (graph, allocation)
}

/// `metadata::verify_allocation` over the intervals found afresh: a test may
/// have allocated over others.
fn verify_allocation(
    graph: &Graph,
    allocation: &super::Allocation,
    described: &crate::jit::optimizing::metadata::Metadata,
) -> Result<(), VerifyError> {
    crate::jit::optimizing::metadata::verify_allocation(
        graph,
        allocation,
        described,
        &crate::jit::optimizing::liveness::intervals(graph, &allocation.positions.order),
    )
}

fn verified(graph: &Graph, allocation: &super::Allocation) -> Result<(), VerifyError> {
    verify_allocation(graph, allocation, &metadata(graph, allocation))
}

/// `r3 := self. r5 := 1. r6 := r3 new: r5. ^r3`
fn a_send_after_two_bindings() -> Snapshot {
    test_snapshot_with_arguments(
        vec![
            Instruction::LoadSelf { destination: 3 },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            test_send(3, 5, 6),
            Instruction::Return { register: 3 },
        ],
        LOW,
    )
}

/// `r14 := 1. r15 := r14 + r14.`, then `sends` times `r16 := r14 new: r14.`,
/// then `^r15`, the sum's fallback never run: the sum lives across every send.
fn a_sum_across_sends(sends: usize) -> Snapshot {
    let mut instructions = vec![
        Instruction::LoadLiteral {
            destination: 14,
            literal: Literal::SmallInteger(1),
        },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Add,
            destination: 15,
            left: 14,
            right: 14,
            target: 3,
        },
        Instruction::Jump { target: 4 },
        test_send(14, 14, 15),
    ];
    instructions.extend((0..sends).map(|_| test_send(14, 14, 16)));
    instructions.push(Instruction::Return { register: 15 });
    let mut snapshot = test_snapshot(instructions);
    unrun_site(&mut snapshot, 1, 0);
    snapshot
}

/// How often each value is stored into its slot, by the value.
fn stores_by_value(
    allocation: &super::Allocation,
) -> std::collections::BTreeMap<crate::jit::optimizing::graph::ValueId, usize> {
    let mut stores = std::collections::BTreeMap::new();
    for each in allocation.moves.values().flatten() {
        if let Move::StoreWord { value, .. } | Move::StoreRaw { value, .. } = each {
            *stores.entry(*value).or_default() += 1;
        }
    }
    stores
}

/// A value that lives across a call has one slot for its life: it is stored
/// there before the first of two sends, both describe its register by that
/// slot, and the return alone reads it back.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_value_across_two_sends_is_stored_once() {
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (graph, allocation) = allocated(&a_sum_across_sends(2), abi);
        let stores = stores_by_value(&allocation);
        let [(sum, 1)] = stores.into_iter().collect::<Vec<_>>()[..] else {
            panic!("one value, stored once: {:?}", allocation.moves);
        };
        let sends: Vec<&super::PointPlaces> = (allocation.points.iter())
            .filter(|point| matches!(point.kind, PointKind::Frame { .. }))
            .collect();
        assert_eq!(sends.len(), 2);
        let places: Vec<Location> = sends
            .iter()
            .map(|send| {
                let named = send
                    .registers
                    .iter()
                    .find(|(register, _, _)| *register == 15);
                let (_, value, place) = *named.expect("the sum is read after the send");
                assert_eq!(value, sum);
                let Location::Slot(slot) = place else {
                    panic!("the sum lies in a slot: {place:?}");
                };
                assert_eq!(send.word_slots, vec![slot]);
                place
            })
            .collect();
        assert_eq!(places[0], places[1]);
        let loads = (allocation.moves.values().flatten())
            .filter(|each| matches!(each, Move::LoadWord { value, .. } if *value == sum))
            .count();
        assert_eq!(loads, 1);
        assert_eq!(verified(&graph, &allocation), Ok(()));
    }
}

/// A call keeps no machine register: a value it does not find in its slot is
/// lost, and the replay refuses the allocation.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_send_without_a_live_value_s_store_is_refused() {
    let (graph, mut allocation) = allocated(&a_sum_across_sends(1), Abi::SystemV);
    let described = metadata(&graph, &allocation);
    for moves in allocation.moves.values_mut() {
        moves.retain(|each| !matches!(each, Move::StoreWord { .. }));
    }
    let verdict = verify_allocation(&graph, &allocation, &described);
    assert!(
        matches!(verdict, Err(VerifyError::Unplaced { register: 15, .. })),
        "{verdict:?}"
    );
}

/// The collector learns of a slot from the call's map alone: the replay
/// refuses one left out whose value lives on.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn the_replay_refuses_a_tagged_slot_missing_from_the_map() {
    let (graph, mut allocation) = allocated(&a_sum_across_sends(1), Abi::Windows64);
    assert_eq!(verified(&graph, &allocation), Ok(()));
    let mut left_out = false;
    for point in &mut allocation.points {
        left_out |= !std::mem::take(&mut point.word_slots).is_empty();
    }
    assert!(left_out);
    let verdict = verified(&graph, &allocation);
    assert!(
        matches!(verdict, Err(VerifyError::Misplaced { .. })),
        "{verdict:?}"
    );
}

/// A double's bits are no tagged word, so that the replay refuses a map that
/// names a raw slot to the collector.
// spec: vm.machine.raw-area
#[test]
fn the_replay_refuses_a_raw_slot_in_the_map() {
    let graph = floats_across_sends(3, 2);
    let (allocation, described) =
        allocate_and_describe(&graph, &Roles::of_abi(Abi::Windows64)).expect("a small frame");
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let area = u16::try_from(allocation.area).expect("a small frame");
    let mut refused = 0;
    for (index, point) in allocation.points.iter().enumerate() {
        let raw = point
            .registers
            .iter()
            .find_map(|(_, _, place)| match place {
                Location::RawSlot(slot) => Some(FrameSlot(area + slot)),
                _ => None,
            });
        let (PointKind::Frame { .. }, Some(raw)) = (point.kind, raw) else {
            continue;
        };
        let mut named = allocation.clone();
        named.points[index].word_slots.push(raw);
        assert!(matches!(
            verify_allocation(&graph, &named, &metadata(&graph, &named)),
            Err(VerifyError::NamedWithoutWord { .. })
        ));
        refused += 1;
    }
    assert!(refused >= 2, "{refused} calls name a double");
}

/// A cached word is a value no register is bound to. It crosses a send in a
/// slot of its own all the same, stored once however many sends there are, and
/// each send's map names it to the collector.
// spec: vm.machine.float-shadow
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_value_no_register_names_crosses_a_send() {
    use std::collections::BTreeSet;

    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::graph::ValueId;
    use crate::jit::optimizing::plan::plan;

    let source = indoc::indoc! {"
        class Crossing = Object new () (
          public down: count = (
            count = 0 ifTrue: [^count].
            ^self down: count - 1
          )
          public run = (
            | store = Array new: 1. large = 1.0e200 * 1.0e100. index ::= 0. |
            [index < 40] whileTrue: [
              self down: 9.
              self down: 8.
              store at: 1 put: large.
              index:: index + 1.
            ].
            ^store at: 1
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(source, "run");
    let graph = build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps);
    let (allocation, described) =
        allocate_and_describe(&graph, &Roles::of_abi(Abi::Windows64)).expect("a small frame");
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let area = u16::try_from(allocation.area).expect("a small frame");
    let is_a_word =
        |value: ValueId| !graph.is_float(value) && graph.float_words.contains_key(&value);
    let slots: BTreeSet<FrameSlot> = (0..)
        .map(ValueId)
        .zip(&allocation.slot_of)
        .filter(|(value, _)| is_a_word(*value))
        .filter_map(|(_, slot)| Some(FrameSlot(area + (*slot)?)))
        .collect();
    let crossed = |slot: &FrameSlot| {
        (allocation.points.iter())
            .filter(|point| matches!(point.kind, PointKind::Frame { .. }))
            .filter(|point| {
                let named =
                    (point.registers.iter()).any(|(_, _, place)| *place == Location::Slot(*slot));
                point.word_slots.contains(slot) && !named
            })
            .count()
    };
    assert!(slots.iter().any(|slot| crossed(slot) >= 2), "{slots:?}");
    // One that merges is stored on each way in.
    for (value, times) in stores_by_value(&allocation) {
        let merges = graph.defining_node(value).is_none();
        assert!(
            merges || !is_a_word(value) || times == 1,
            "{value:?}: {times} times"
        );
    }
}

/// `r3 := 0. [r3 := r3 + 1. r3 < 10] whileTrue. ^r3`, each operation's
/// fast path beside its fallback send: the loop's fast path holds no
/// send.
fn counting_loop() -> Snapshot {
    test_snapshot_with_arguments(
        vec![
            Instruction::LoadLiteral {
                destination: 3,
                literal: Literal::SmallInteger(0),
            },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination: 6,
                left: 3,
                right: 5,
                target: 4,
            },
            Instruction::Jump { target: 5 },
            test_send(3, 5, 6),
            Instruction::Move {
                destination: 3,
                source: 6,
            },
            Instruction::LoadLiteral {
                destination: 7,
                literal: Literal::SmallInteger(10),
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Less,
                destination: 4,
                left: 3,
                right: 7,
                target: 9,
            },
            Instruction::Jump { target: 10 },
            test_send(3, 7, 4),
            Instruction::BranchIfTrue {
                register: 4,
                target: 1,
            },
            Instruction::Return { register: 3 },
        ],
        LOW,
    )
}

#[test]
fn a_loop_counter_stays_in_a_register_across_the_loop() {
    let mut snapshot = counting_loop();
    unrun_site(&mut snapshot, 2, 0);
    unrun_site(&mut snapshot, 7, 1);
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let head = graph.loop_heads().next().expect("the body loops");
    let counter = &graph.block(head).phis[0];
    assert_eq!(counter.register, Some(3));
    let positions = &allocation.positions;
    assert!(matches!(
        allocation.location_of(counter.value, positions.entry(head)),
        Location::Register(_)
    ));
    // The way back brings the next count in a register too, stores it nowhere,
    // and its poll names it there.
    let (way, back) = graph
        .block(head)
        .predecessors
        .iter()
        .enumerate()
        .find(|(_, predecessor)| **predecessor >= head)
        .expect("a way back");
    let loop_end_position = positions.end_use(*back);
    let next = allocation.location_of(counter.inputs[way], loop_end_position);
    assert!(matches!(next, Location::Register(_)));
    let stored = |each: &Move| {
        matches!(each, Move::StoreWord { value, .. } | Move::CopyWord { value, .. }
            if *value == counter.inputs[way])
    };
    assert!(!allocation.moves.values().flatten().any(stored));
    let poll = allocation
        .points
        .iter()
        .find(|point| point.position == loop_end_position)
        .expect("the way back polls");
    assert!(poll.registers.contains(&(3, counter.inputs[way], next)));
    assert_eq!(verified(&graph, &allocation), Ok(()));
}

/// `r14 := 0. [r15 := r14 new: r14. r14 := r14 + 1. r14 < 10] whileTrue.
/// ^r14`, the operations' fallbacks never run.
fn a_counting_loop_that_sends() -> Snapshot {
    let mut snapshot = test_snapshot(vec![
        Instruction::LoadLiteral {
            destination: 14,
            literal: Literal::SmallInteger(0),
        },
        // 1: the loop's head.
        test_send(14, 14, 15),
        Instruction::LoadLiteral {
            destination: 16,
            literal: Literal::SmallInteger(1),
        },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Add,
            destination: 14,
            left: 14,
            right: 16,
            target: 5,
        },
        Instruction::Jump { target: 6 },
        test_send(14, 16, 14),
        Instruction::LoadLiteral {
            destination: 17,
            literal: Literal::SmallInteger(10),
        },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Less,
            destination: 18,
            left: 14,
            right: 17,
            target: 9,
        },
        Instruction::Jump { target: 10 },
        test_send(14, 17, 18),
        Instruction::BranchIfTrue {
            register: 18,
            target: 1,
        },
        Instruction::Return { register: 14 },
    ]);
    unrun_site(&mut snapshot, 3, 0);
    unrun_site(&mut snapshot, 7, 1);
    snapshot
}

/// A loop's counter that lives across a send of the loop, and what the way back
/// brings for it, have one slot, so that the way back moves nothing from slot
/// to slot.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_loop_s_counter_keeps_its_slot_round_the_loop() {
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (graph, allocation) = allocated(&a_counting_loop_that_sends(), abi);
        assert_eq!(verified(&graph, &allocation), Ok(()));
        let head = graph.loop_heads().next().expect("the body loops");
        let counter = (graph.block(head).phis.iter())
            .find(|phi| phi.register == Some(14))
            .expect("the counter");
        let slot = allocation.slot_of[counter.value.index()];
        assert!(slot.is_some(), "the counter lives across the send");
        for input in &counter.inputs {
            assert!(
                matches!(graph.defining_node(*input), Some(Node::Constant { .. }))
                    || [None, slot].contains(&allocation.slot_of[input.index()]),
                "{input:?} in {:?}",
                allocation.slot_of
            );
        }
        let copies = (allocation.moves.values().flatten())
            .filter(|each| matches!(each, Move::CopyWord { .. }))
            .count();
        assert_eq!(copies, 0);
    }
}

/// `r14 := 1.`, ten sums of it into registers of their own, and then each of
/// them read in the same order by a sum more, no fallback ever run: ten values
/// that lie nowhere but where they are kept live at once.
fn ten_live_sums() -> Snapshot {
    let mut instructions = vec![Instruction::LoadLiteral {
        destination: 14,
        literal: Literal::SmallInteger(1),
    }];
    let sum = |destination, left, own: u32| {
        [
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination,
                left,
                right: 14,
                target: own + 2,
            },
            Instruction::Jump { target: own + 3 },
            test_send(left, 14, destination),
        ]
    };
    for index in 0..10_u16 {
        instructions.extend(sum(16 + index, 14, 1 + 3 * u32::from(index)));
    }
    for index in 0..10_u16 {
        instructions.extend(sum(15, 16 + index, 31 + 3 * u32::from(index)));
    }
    instructions.push(Instruction::Return { register: 15 });
    let mut snapshot = test_snapshot(instructions);
    for index in 0..20_u32 {
        unrun_site(&mut snapshot, 1 + 3 * index as usize, index);
    }
    snapshot
}

#[test]
fn more_live_values_than_registers_spill_the_farthest_used() {
    let graph = build(&ten_live_sums());
    let lives = intervals(&graph, &block_order(&graph));
    let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::Windows64));
    assert_eq!(Roles::of_abi(Abi::Windows64).allocatable.len(), 8);
    let mut spilled = 0;
    for (position, moves) in &allocation.moves {
        for each in moves {
            let Move::StoreWord { value, .. } = each else {
                continue;
            };
            spilled += 1;
            let next = lives.next_register_use(*value, *position);
            let held = allocation.registers_held_by_position();
            assert_eq!(held[&(position - 1)].len(), 8, "every register is taken");
            for index in 0..graph.values.len() {
                let other = crate::jit::optimizing::graph::ValueId(
                    u32::try_from(index).expect("a small graph"),
                );
                let in_a_register = allocation.live_at(other, position - 1)
                    && matches!(
                        allocation.location_of(other, position - 1),
                        Location::Register(_)
                    );
                assert!(
                    !in_a_register || lives.next_register_use(other, *position) <= next,
                    "{other:?} is used after {value:?}"
                );
            }
        }
    }
    assert!(spilled >= 2, "{spilled} of ten sums are spilled");
    assert_eq!(verified(&graph, &allocation), Ok(()));
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_use_whose_reload_is_left_out_is_refused() {
    let (graph, mut allocation) = allocated(&ten_live_sums(), Abi::Windows64);
    for moves in allocation.moves.values_mut() {
        moves.retain(|each| !matches!(each, Move::LoadWord { .. }));
    }
    assert!(matches!(
        verified(&graph, &allocation),
        Err(VerifyError::Misplaced { .. })
    ));
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_value_live_across_a_leaf_call_leaves_the_registers_it_clobbers() {
    let graph = build(&ten_live_sums());
    let order = block_order(&graph);
    let plain = intervals(&graph, &order);
    // Pretend the seventh sum calls a leaf: six values live past it.
    let (block, node) = (order.iter())
        .flat_map(|block| {
            let nodes = graph.block(*block).nodes.iter().enumerate();
            nodes.map(move |(index, node)| (*block, index, node))
        })
        .filter(|(_, _, node)| matches!(node, Node::IntegerBinary { .. }))
        .map(|(block, index, _)| (block, index))
        .nth(6)
        .expect("ten sums");
    let leaf = plain.positions.node_use(block, node);
    let mut with_leaf = plain.clone();
    with_leaf.leaf_calls.push(leaf);
    let roles = Roles::of_abi(Abi::SystemV);
    let kept = allocate(&graph, &with_leaf, &roles);
    let described = metadata(&graph, &kept);
    assert_eq!(
        replay_with_leaf_calls(&graph, &kept, &described, &[leaf]),
        Ok(())
    );
    let unkept = allocate(&graph, &plain, &roles);
    let described = metadata(&graph, &unkept);
    assert!(matches!(
        replay_with_leaf_calls(&graph, &unkept, &described, &[leaf]),
        Err(VerifyError::LeafClobbered { .. })
    ));
}

thread_local! {
    /// The values and the ways merges have looked at, the places recorded, the
    /// values that died, those asked for by their next use, the slots taken and
    /// tried, and the moves of edges put in order.
    static STEPS: Cell<usize> = const { Cell::new(0) };
}

/// Counts `steps` looks of the allocator's.
pub(super) fn count_steps(steps: usize) {
    STEPS.set(STEPS.get() + steps);
}

/// `values` sums, each in a register of its own, then eight conditionals whose
/// arms meet, and then each of the sums read by one more, no fallback ever
/// run: `values` values live across every merge.
fn values_live_across_merges(values: u16) -> Snapshot {
    const FIRST: u16 = 17;
    let sum = |destination, left, own: usize| {
        let own = u32::try_from(own).expect("a short body");
        [
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination,
                left,
                right: 14,
                target: own + 2,
            },
            Instruction::Jump { target: own + 3 },
            crate::jit::optimizing::test_send_placed(FIRST + values, left, 14, destination),
        ]
    };
    let mut instructions = vec![
        Instruction::LoadLiteral {
            destination: 14,
            literal: Literal::SmallInteger(1),
        },
        Instruction::LoadSelf { destination: 15 },
    ];
    for register in FIRST..FIRST + values {
        instructions.extend(sum(register, 14, instructions.len()));
    }
    for _ in 0..8 {
        let start = u32::try_from(instructions.len()).expect("a short body");
        instructions.extend([
            Instruction::BranchIfTrue {
                register: 15,
                target: start + 3,
            },
            Instruction::LoadLiteral {
                destination: 16,
                literal: Literal::SmallInteger(1),
            },
            Instruction::Jump { target: start + 4 },
            Instruction::LoadLiteral {
                destination: 16,
                literal: Literal::SmallInteger(2),
            },
        ]);
    }
    for register in FIRST..FIRST + values {
        instructions.extend(sum(16, register, instructions.len()));
    }
    instructions.push(Instruction::Return { register: 16 });
    let sums: Vec<usize> = (instructions.iter().enumerate())
        .filter(|(_, each)| matches!(each, Instruction::IntegerBinary { .. }))
        .map(|(index, _)| index)
        .collect();
    let mut snapshot =
        crate::jit::optimizing::test_snapshot_within(FIRST + values + 2, instructions, 0);
    for (site, index) in (0..).zip(sums) {
        unrun_site(&mut snapshot, index, site);
    }
    snapshot
}

/// A merge places each value live there without a look at the others: twice
/// the values live across a body's merges take twice the steps.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_merge_looks_at_each_live_value_once() {
    let taken = |values: u16| {
        let graph = build(&values_live_across_merges(values));
        let intervals = intervals(&graph, &block_order(&graph));
        let across = (graph.blocks.iter().zip(&intervals.live_in))
            .filter(|(block, live)| {
                let live = intervals.sets.values(**live);
                block.predecessors.len() > 1 && live.len() >= usize::from(values)
            })
            .count();
        assert!(across >= 8, "{across} merges with {values} values live");
        STEPS.set(0);
        allocate(&graph, &intervals, &Roles::of_abi(Abi::Windows64));
        STEPS.get()
    };
    let (few, many) = (taken(40), taken(80));
    assert!(few > 0, "the steps are counted");
    assert!(
        many <= 2 * few + few / 2,
        "{many} steps for twice the values of {few}"
    );
}

/// The places a move reads and writes, as `parallel_moves_hold` follows
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    Machine(Spot),
    Word(SlotSpot<FrameSlot>),
    Float(ns_assembler::FloatRegister),
    Raw(SlotSpot<u16>),
}

/// Makes `moves`, sequenced by `parallel`, over `start`, checking that
/// each reads the value its place held at the start -- as made at once --
/// and answers what each place holds after them.
fn parallel_moves_hold(
    moves: Vec<Move>,
    start: &[(Held, crate::jit::optimizing::graph::ValueId)],
) -> (
    std::collections::HashMap<Held, crate::jit::optimizing::graph::ValueId>,
    usize,
) {
    use std::collections::HashMap;

    let mut held: HashMap<Held, _> = start.iter().copied().collect();
    let sequenced = parallel(moves);
    let count = sequenced.len();
    for each in sequenced {
        let (value, read, written) = match each {
            Move::StoreWord { value, from, slot } => (
                value,
                Some(Held::Machine(from)),
                Held::Word(SlotSpot::Slot(slot)),
            ),
            Move::LoadWord { value, slot, into } => (
                value,
                Some(Held::Word(SlotSpot::Slot(slot))),
                Held::Machine(Spot::Machine(into)),
            ),
            Move::CopyWord { value, from, into } => {
                (value, Some(Held::Word(from)), Held::Word(into))
            }
            Move::LoadConstant { value, into, .. } => {
                (value, None, Held::Machine(Spot::Machine(into)))
            }
            Move::StoreConstant { value, slot, .. } => {
                (value, None, Held::Word(SlotSpot::Slot(slot)))
            }
            Move::Transfer { value, from, into } => {
                (value, Some(Held::Machine(from)), Held::Machine(into))
            }
            Move::StoreRaw { value, from, slot } => (
                value,
                Some(Held::Float(from)),
                Held::Raw(SlotSpot::Slot(slot)),
            ),
            Move::CopyRaw { value, from, into } => (value, Some(Held::Raw(from)), Held::Raw(into)),
            other => panic!("no edge makes {other:?}"),
        };
        if let Some(read) = read {
            assert_eq!(
                held.get(&read),
                Some(&value),
                "{each:?} reads its place before it is overwritten"
            );
        }
        held.insert(written, value);
    }
    (held, count)
}

#[test]
fn a_cycle_of_moves_goes_through_the_scratch_register() {
    use crate::jit::optimizing::graph::ValueId;
    use ns_assembler::Register;

    let [first, second, third, fourth] = [1, 2, 3, 4].map(|number| Spot::Machine(Register(number)));
    let values = [ValueId(0), ValueId(1), ValueId(2)];
    let transfer = |value, from, into| Move::Transfer { value, from, into };
    let (held, count) = parallel_moves_hold(
        vec![
            transfer(values[0], first, second),
            transfer(values[1], second, third),
            transfer(values[2], third, first),
            transfer(values[0], first, fourth),
        ],
        &[
            (Held::Machine(first), values[0]),
            (Held::Machine(second), values[1]),
            (Held::Machine(third), values[2]),
        ],
    );
    assert_eq!(held[&Held::Machine(second)], values[0]);
    assert_eq!(held[&Held::Machine(third)], values[1]);
    assert_eq!(held[&Held::Machine(first)], values[2]);
    assert_eq!(held[&Held::Machine(fourth)], values[0]);
    assert_eq!(
        count, 5,
        "one move more than the transfers, through the scratch"
    );
}

/// A loop's back edge that swaps two `Float64`s and rotates three, their
/// phis' slots holding the old values the other phis take: the raw
/// copies made at once, each cycle through the raw copies' scratch, and a
/// float register's store into a slot another copy reads made after it.
// spec: vm.machine.raw-area
#[test]
fn a_back_edge_s_raw_copies_are_made_at_once() {
    use crate::jit::optimizing::graph::ValueId;

    let slot = |number| Held::Raw(SlotSpot::Slot(number));
    let copy = |value, from, into| Move::CopyRaw {
        value,
        from: SlotSpot::Slot(from),
        into: SlotSpot::Slot(into),
    };
    let values: Vec<ValueId> = (0..7).map(ValueId).collect();
    let float = ns_assembler::FloatRegister(3);
    let (held, count) = parallel_moves_hold(
        vec![
            // A swap of the slots 0 and 1.
            copy(values[1], 1, 0),
            copy(values[0], 0, 1),
            // A rotation of the slots 2, 3 and 4.
            copy(values[3], 3, 2),
            copy(values[4], 4, 3),
            copy(values[2], 2, 4),
            // The slot 6 takes the old value of 5, which a float
            // register's new value then overwrites.
            Move::StoreRaw {
                value: values[6],
                from: float,
                slot: 5,
            },
            copy(values[5], 5, 6),
        ],
        &[
            (slot(0), values[0]),
            (slot(1), values[1]),
            (slot(2), values[2]),
            (slot(3), values[3]),
            (slot(4), values[4]),
            (slot(5), values[5]),
            (Held::Float(float), values[6]),
        ],
    );
    let expected = [(0, 1), (1, 0), (2, 3), (3, 4), (4, 2), (5, 6), (6, 5)];
    for (number, value) in expected {
        assert_eq!(held[&slot(number)], values[value], "slot {number}");
    }
    assert_eq!(count, 9, "one save through the scratch for each cycle");
}

/// An edge's moves of every kind made at once: a store reads a register before
/// a transfer overwrites it, a load and a constant write a register only after
/// the moves that read it, and a slot is written only after its old word went
/// where another value is asked, a cycle of slots of each class beside it.
// spec: vm.machine.raw-area
#[test]
fn an_edge_s_moves_of_every_kind_are_made_at_once() {
    use crate::jit::optimizing::graph::ValueId;
    use ns_assembler::Register;

    let [first, second, third, fourth] = [1, 2, 3, 4].map(Register);
    let values: Vec<ValueId> = (0..12).map(ValueId).collect();
    let machine = |register| Held::Machine(Spot::Machine(register));
    let word = |number| Held::Word(SlotSpot::Slot(FrameSlot(number)));
    let raw = |number| Held::Raw(SlotSpot::Slot(number));
    let copy_word = |value, from, into| Move::CopyWord {
        value,
        from: SlotSpot::Slot(FrameSlot(from)),
        into: SlotSpot::Slot(FrameSlot(into)),
    };
    let copy_raw = |value, from, into| Move::CopyRaw {
        value,
        from: SlotSpot::Slot(from),
        into: SlotSpot::Slot(into),
    };
    let (held, _) = parallel_moves_hold(
        vec![
            Move::LoadConstant {
                value: values[8],
                word: 9,
                into: third,
            },
            Move::StoreConstant {
                value: values[9],
                word: 17,
                slot: FrameSlot(9),
            },
            copy_word(values[4], 9, 10),
            copy_word(values[5], 11, 12),
            copy_word(values[6], 12, 11),
            copy_raw(values[10], 5, 6),
            copy_raw(values[11], 6, 5),
            Move::LoadWord {
                value: values[3],
                slot: FrameSlot(7),
                into: first,
            },
            Move::Transfer {
                value: values[0],
                from: Spot::Machine(first),
                into: Spot::Machine(second),
            },
            Move::StoreWord {
                value: values[1],
                from: Spot::Machine(second),
                slot: FrameSlot(7),
            },
            Move::Transfer {
                value: values[2],
                from: Spot::Machine(third),
                into: Spot::Machine(fourth),
            },
        ],
        &[
            (machine(first), values[0]),
            (machine(second), values[1]),
            (machine(third), values[2]),
            (word(7), values[3]),
            (word(9), values[4]),
            (word(11), values[5]),
            (word(12), values[6]),
            (raw(5), values[10]),
            (raw(6), values[11]),
        ],
    );
    for (place, value) in [
        (machine(first), 3),
        (machine(second), 0),
        (machine(third), 8),
        (machine(fourth), 2),
        (word(7), 1),
        (word(9), 9),
        (word(10), 4),
        (word(12), 5),
        (word(11), 6),
        (raw(6), 10),
        (raw(5), 11),
    ] {
        assert_eq!(held[&place], values[value], "{place:?}");
    }
}

#[test]
fn every_built_graph_allocates_and_verifies_on_both_abis() {
    let mut spilled = false;
    let mut points = 0;
    for snapshot in corpus_of_bodies().iter().chain(&shipped_bodies()) {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let graph = build(snapshot);
            let (allocation, described) =
                allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
            spilled |= allocation
                .location_at
                .iter()
                .flatten()
                .any(|(_, location)| matches!(location, Location::Slot(_)));
            points += allocation.points.len();
        }
    }
    assert!(spilled, "some value lies in a slot somewhere");
    assert!(points > 0);
}

/// Every body that reads an own slot, built as a customized copy, its
/// reads simple nodes, allocates and verifies on both ABIs.
#[test]
fn every_customized_graph_allocates_and_verifies_on_both_abis() {
    let id = crate::mixin::DispatchId::from_bits(7);
    let customization = crate::jit::optimizing::snapshot::Customization {
        key: crate::jit::CustomizationKey {
            receiver: id,
            entered: id,
        },
        own_slot_base: 3,
        levels_above: 0,
        entered_level: crate::jit::optimizing::snapshot::KnownLevel {
            word: 0x39,
            length: 3,
        },
    };
    let mut loads = 0;
    for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
        snapshot.customization = Some(customization);
        let graph = build(&snapshot);
        let reads = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter(|node| matches!(node, Node::OwnSlotLoad { .. }))
            .count();
        if reads == 0 {
            continue;
        }
        loads += reads;
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let (allocation, described) =
                allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        }
    }
    assert!(loads > 0, "the library's lazy getters read their slots");
}

/// `t := r1. r1 := 0. <nine literals>. r12 := r1. r1 := t. <branch>.
/// ^r1`: r1 is bound to a value of its own and then again to what it held
/// before, across a merge.
fn a_register_bound_again_to_its_earlier_read() -> Snapshot {
    let mut instructions = vec![
        Instruction::Move {
            destination: 20,
            source: 1,
        },
        Instruction::LoadLiteral {
            destination: 1,
            literal: Literal::SmallInteger(0),
        },
    ];
    for index in 0..9 {
        instructions.push(Instruction::LoadLiteral {
            destination: 2 + index,
            literal: Literal::SmallInteger(i64::from(index) + 10),
        });
    }
    for index in 0..9 {
        instructions.push(Instruction::Move {
            destination: 21 + index,
            source: 2 + index,
        });
    }
    instructions.extend([
        Instruction::Move {
            destination: 12,
            source: 1,
        },
        Instruction::Move {
            destination: 1,
            source: 20,
        },
        Instruction::BranchIfTrue {
            register: 12,
            target: 24,
        },
        Instruction::Move {
            destination: 13,
            source: 12,
        },
        Instruction::Return { register: 1 },
    ]);
    test_snapshot_with_arguments(instructions, LOW)
}

#[test]
fn a_register_bound_again_to_its_earlier_read_verifies() {
    let snapshot = a_register_bound_again_to_its_earlier_read();
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (graph, allocation) = allocated(&snapshot, abi);
        assert_eq!(verified(&graph, &allocation), Ok(()), "{abi:?}");
    }
}

/// `r14 := 1. r15 := self. r16 := r14 + r14. ^r16`, the sum's fallback
/// never run: the trap names the register the send that runs again reads, where
/// its value is, not the one nothing reads any more, and stores nothing.
// spec: vm.machine.exit-writes-every-scope
#[test]
fn a_trap_names_what_the_frame_needs_where_it_is() {
    for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
        unrun_every_site(&mut snapshot);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let graph = build(&snapshot);
            let (allocation, described) =
                allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        }
    }
    let mut snapshot = test_snapshot(vec![
        Instruction::LoadLiteral {
            destination: 14,
            literal: Literal::SmallInteger(1),
        },
        Instruction::LoadSelf { destination: 15 },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Add,
            destination: 16,
            left: 14,
            right: 14,
            target: 4,
        },
        Instruction::Return { register: 16 },
        test_send(14, 14, 16),
        Instruction::Return { register: 16 },
    ]);
    unrun_site(&mut snapshot, 2, 0);
    let graph = build(&snapshot);
    let (allocation, described) =
        allocate_and_describe(&graph, &Roles::of_abi(Abi::host())).expect("a small frame");
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let traps: Vec<usize> = (allocation.points.iter().enumerate())
        .filter(|(_, point)| matches!(point.kind, PointKind::Trap { node: Some(_) }))
        .map(|(index, _)| index)
        .collect();
    let [trap] = traps[..] else {
        panic!("one trap: {traps:?}");
    };
    let named: Vec<u16> = (allocation.points[trap].registers.iter())
        .map(|(register, _, _)| *register)
        .collect();
    assert_eq!(named, vec![14]);
    assert!(stores_by_value(&allocation).is_empty());
    let point = &described.points[trap];
    assert_eq!(
        (point.scopes[0].program_counter, point.scopes[0].resumes),
        (2, Resumes::Reexecute)
    );
}

/// Every interrupt point of an inlined graph names its chain of scopes,
/// innermost first: the callee's frame node its own scope at its own
/// instruction, its registers from its own register 0 -- its argument,
/// receiver and current class, and none of the header words the exit
/// writes -- then the root at the send it is inlined at, delivering, its
/// registers below the send's slots alone, and of those the ones it reads
/// after the send alone: `r14`, the receiver, where it answers it.
#[test]
fn every_interrupt_point_names_its_chain_of_scopes() {
    for answered in [14, 15] {
        every_interrupt_point_names_its_chain(answered);
    }
}

fn every_interrupt_point_names_its_chain(answered: u16) {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::build::inlining_tests::a_callee_with_a_frame_node_answering;
    use crate::jit::optimizing::graph::ScopeId;
    use crate::jit::optimizing::plan::plan;

    let tree = a_callee_with_a_frame_node_answering(answered);
    let plan = plan(&tree, Speculation::Traps);
    let graph = build_inlined(&tree, &plan, Speculation::Traps);
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (allocation, described) =
            allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        for point in &described.points {
            let chain: Vec<ScopeId> = point.scopes.iter().map(|scope| scope.scope).collect();
            assert_eq!(chain, graph.chain(point.scopes[0].scope));
            for (inner, outer) in point.scopes.iter().zip(&point.scopes[1..]) {
                assert_eq!(
                    graph.scope(inner.scope).parent,
                    Some((outer.scope, outer.program_counter))
                );
                assert_eq!(outer.resumes, Resumes::Deliver);
            }
        }
        let inside = described
            .points
            .iter()
            .find(|point| point.scopes[0].scope == ScopeId(1))
            .expect("the callee's frame node");
        let [callee, root] = &inside.scopes[..] else {
            panic!("two scopes: {inside:?}");
        };
        assert_eq!(
            callee.code_id,
            tree.callees.keys().copied().next().expect("a callee")
        );
        assert_eq!(
            (callee.program_counter, callee.resumes, callee.offset),
            (0, Resumes::Reexecute, 21)
        );
        let registers: Vec<u16> = callee
            .locations
            .iter()
            .map(|(register, _)| *register)
            .collect();
        // Its argument and its receiver; its current class, which its
        // frame node computes, is the exit's to write.
        assert!(registers.starts_with(&[0, 2]), "{registers:?}");
        assert!(
            registers[2..]
                .iter()
                .all(|register| !(1..15).contains(register))
        );
        assert_eq!(
            (root.scope, root.program_counter, root.resumes, root.offset),
            (ScopeId::ROOT, 2, Resumes::Deliver, 0)
        );
        assert!(root.locations.iter().all(|(register, _)| *register < 21));
        assert_eq!(
            root.locations.iter().any(|(register, _)| *register == 14),
            answered == 14
        );
        assert!(
            inside
                .scopes
                .iter()
                .flat_map(|scope| &scope.locations)
                .all(|(_, location)| matches!(location, Location::Slot(_) | Location::Constant(_)))
        );
    }
}

/// Every graph the inlining corpus's trees plan, speculating and not,
/// allocates and verifies on every ABI: every scope's registers found at every
/// interrupt point inside it, and the metadata naming each point's chain.
#[test]
fn every_inlined_allocation_verifies() {
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::plan::plan_with;
    use crate::jit::optimizing::{SWEEP_LIMITS, Speculation, inlining_corpus};

    let mut chained = 0;
    for tree in inlining_corpus() {
        for speculation in [Speculation::Traps, Speculation::None] {
            let plan = plan_with(&tree, &SWEEP_LIMITS, speculation);
            let graph = build_inlined(&tree, &plan, speculation);
            for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
                let order = block_order(&graph);
                let allocation = allocate(
                    &graph,
                    &crate::jit::optimizing::liveness::intervals(&graph, &order),
                    &Roles::of_abi(abi),
                );
                let described = metadata(&graph, &allocation);
                if let Err(error) = verify_allocation(&graph, &allocation, &described) {
                    panic!("{error:?} on {abi:?} in {plan:#?}\n{graph:#?}\n{allocation:#?}");
                }
                chained += described
                    .points
                    .iter()
                    .filter(|point| point.scopes.len() > 1)
                    .count();
            }
        }
    }
    assert!(chained > 0);
}

/// The poll on the back edge to a loop's head that is an unguarded
/// inlined scope's entry names the sender alone, at the send, running it
/// again: that pass has not laid the callee's frame yet.
#[test]
fn a_poll_into_an_unguarded_entry_names_its_sender_at_the_send() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::build::inlining_tests::a_loop_headed_by_an_unguarded_send;
    use crate::jit::optimizing::graph::ScopeId;
    use crate::jit::optimizing::plan::plan;

    let tree = a_loop_headed_by_an_unguarded_send();
    let plan = plan(&tree, Speculation::Traps);
    let graph = build_inlined(&tree, &plan, Speculation::Traps);
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (allocation, described) =
            allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        let polls: Vec<_> = allocation
            .points
            .iter()
            .zip(&described.points)
            .filter(|(point, _)| point.kind == PointKind::Poll)
            .map(|(_, described)| described)
            .collect();
        let [poll] = polls[..] else {
            panic!("one poll: {polls:?}");
        };
        let [root] = &poll.scopes[..] else {
            panic!("the sender alone: {poll:?}");
        };
        assert_eq!(
            (root.scope, root.program_counter, root.resumes),
            (ScopeId::ROOT, 1, Resumes::Reexecute)
        );
    }
}

/// An unguarded inlined scope's entry where two ways meet, one through a
/// block of its own, allocates and verifies: the builder, liveness and
/// the replay read one leftover analysis at its top, its sender's.
#[test]
fn an_unguarded_entry_where_two_ways_meet_allocates_and_verifies() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::build::inlining_tests::an_unguarded_send_where_two_ways_meet;
    use crate::jit::optimizing::plan::plan;

    let tree = an_unguarded_send_where_two_ways_meet();
    for speculation in [Speculation::Traps, Speculation::None] {
        let plan = plan(&tree, speculation);
        let graph = build_inlined(&tree, &plan, speculation);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let order = block_order(&graph);
            let allocation = allocate(
                &graph,
                &crate::jit::optimizing::liveness::intervals(&graph, &order),
                &Roles::of_abi(abi),
            );
            let described = metadata(&graph, &allocation);
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        }
    }
}

/// `r21 := self new: 0. r14 := r21.` then a counting loop over `r14`
/// whose fallbacks never ran, the send's result held in `r21`, a scratch
/// register the frame needs no more at the loop's head.
fn a_send_result_kept_in_a_dead_register() -> Snapshot {
    let mut snapshot = test_snapshot(vec![
        Instruction::LoadSelf { destination: 19 },
        Instruction::LoadLiteral {
            destination: 20,
            literal: Literal::SmallInteger(0),
        },
        test_send(19, 20, 21),
        Instruction::Move {
            destination: 14,
            source: 21,
        },
        Instruction::LoadLiteral {
            destination: 16,
            literal: Literal::SmallInteger(1),
        },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Add,
            destination: 17,
            left: 14,
            right: 16,
            target: 7,
        },
        Instruction::Jump { target: 8 },
        test_send(14, 16, 17),
        Instruction::Move {
            destination: 14,
            source: 17,
        },
        Instruction::LoadLiteral {
            destination: 18,
            literal: Literal::SmallInteger(10),
        },
        Instruction::IntegerBinary {
            operation: IntegerOperation::Less,
            destination: 15,
            left: 14,
            right: 18,
            target: 12,
        },
        Instruction::Jump { target: 13 },
        test_send(14, 18, 15),
        Instruction::BranchIfTrue {
            register: 15,
            target: 4,
        },
        Instruction::Return { register: 14 },
    ]);
    // The loop's fallbacks never ran: its addition and comparison trap,
    // and nothing in it writes `r21`.
    unrun_site(&mut snapshot, 5, 1);
    unrun_site(&mut snapshot, 10, 2);
    let count = u32::try_from(snapshot.instructions.len()).expect("a short body");
    let sets = std::sync::Arc::make_mut(&mut snapshot.dead);
    for program_counter in 4..count {
        let mut dead = sets.before(program_counter).to_vec();
        if !dead.iter().any(|range| range.contains(&21)) {
            dead.push(21..22);
            sets.set_before(program_counter, dead);
        }
    }
    snapshot
}

/// A frame that enters its code at a loop's head may hold a register dropped
/// that it needs no more there, as the collector's pre-pass leaves it: the
/// head binds it to nothing, and the entry brings nothing from it.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_head_s_entry_leaves_a_dead_register_as_it_stands() {
    use crate::jit::optimizing::metadata::{HeadSource, verify_head_entry_with};

    let snapshot = a_send_result_kept_in_a_dead_register();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let head = graph.loop_heads().next().expect("the body loops");
    assert_eq!(allocation.bindings_at.value_at(head, 21), None);
    assert_eq!(verified(&graph, &allocation), Ok(()));
    let mut brought = Vec::new();
    let checked = verify_head_entry_with(
        &graph,
        &allocation,
        &metadata(&graph, &allocation),
        |restores| brought.clone_from(restores),
    );
    assert_eq!(checked, Ok(()));
    assert!(!brought.is_empty());
    assert!(
        brought
            .iter()
            .all(|restore| restore.source != HeadSource::Frame(21)),
        "{brought:?}"
    );
}

/// What a loop head's entry brings is held to what the head takes: a value left
/// out, one read from another's word and one brought to another place are each
/// refused.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_head_s_entry_that_brings_a_value_wrong_is_refused() {
    use crate::jit::optimizing::metadata::{HeadRestore, HeadSource, verify_head_entry_with};

    let snapshot = a_send_result_kept_in_a_dead_register();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let described = metadata(&graph, &allocation);
    let refused = |change: fn(&mut Vec<HeadRestore>)| {
        let checked = verify_head_entry_with(&graph, &allocation, &described, change);
        assert!(
            matches!(checked, Err(VerifyError::Misplaced { .. })),
            "{checked:?}"
        );
    };
    refused(|restores| {
        restores.remove(0);
    });
    refused(|restores| {
        let HeadSource::Frame(register) = &mut restores[0].source else {
            panic!("a frame's word: {restores:?}");
        };
        *register += 1;
    });
    refused(|restores| {
        restores[0].register = None;
        restores[0].slot = None;
    });
}

/// An inlined scope's current class, which its frame node's template
/// reads, is found where the node says: read from another word, the allocation
/// is refused.
// spec: vm.machine.inlined-scope-current-class
#[test]
fn a_frame_node_s_current_class_read_elsewhere_is_refused() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::graph::{HeaderBinding, ScopeId};
    use crate::jit::optimizing::plan::plan;

    // The implicit receiver of `grow:` is found from the current class.
    let source = indoc::indoc! {"
        class Inlining = Object new () (
          grow: count = (
            ^count = 0 ifTrue: [0] ifFalse: [(self grow: count - 1) + 1]
          )
          callee: count = (
            ^(grow: count) + (grow: count)
          )
          public run = (
            ^(self callee: 3) + 1
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(source, "run");
    let plan = plan(&tree, Speculation::Traps);
    let graph = build_inlined(&tree, &plan, Speculation::Traps);
    let order = block_order(&graph);
    let mut allocation = allocate(
        &graph,
        &crate::jit::optimizing::liveness::intervals(&graph, &order),
        &Roles::of_abi(Abi::Windows64),
    );
    let described = metadata(&graph, &allocation);
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let operand = (allocation.points.iter_mut())
        .find_map(|point| {
            let scope = graph.block(point.block).scope;
            let class = graph
                .scope(scope)
                .header_register(HeaderBinding::CurrentClass);
            (point.operands.iter_mut())
                .filter(|_| scope != ScopeId::ROOT)
                .find(|(register, _)| *register == class)
        })
        .expect("a template of the callee reads the class");
    operand.1 = Location::Slot(FrameSlot(0));
    assert!(verify_allocation(&graph, &allocation, &described).is_err());
}

/// The registers held at every position, found in one sweep, are those
/// asking each value at each position finds, in the same order, over
/// every graph the JIT's and the shipped modules' bodies and the inlining
/// corpus's trees build.
// The sweep is the debug build's check of the held registers alone.
#[cfg(debug_assertions)]
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn the_held_registers_are_those_each_position_finds() {
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::plan::plan_with;
    use crate::jit::optimizing::{SWEEP_LIMITS, Speculation, inlining_corpus};

    let mut graphs = vec![];
    for snapshot in corpus_of_bodies().iter().chain(&shipped_bodies()) {
        graphs.push(build(snapshot));
    }
    for tree in inlining_corpus() {
        for speculation in [Speculation::Traps, Speculation::None] {
            let plan = plan_with(&tree, &SWEEP_LIMITS, speculation);
            graphs.push(build_inlined(&tree, &plan, speculation));
        }
    }
    let mut positions = 0usize;
    for graph in &graphs {
        let order = block_order(graph);
        // System V's three survivors of a leaf call move values the most.
        let allocation = allocate(
            graph,
            &crate::jit::optimizing::liveness::intervals(graph, &order),
            &Roles::of_abi(Abi::SystemV),
        );
        let held = allocation.held_registers();
        let expected = allocation.registers_held_by_position();
        let last = allocation
            .positions
            .end_definition(*allocation.positions.order.last().expect("a block"));
        for position in 0..last + 3 {
            assert_eq!(
                held.held_at(position),
                expected.get(&position).map_or(&[][..], Vec::as_slice),
                "at {position}"
            );
            positions += 1;
        }
    }
    assert!(positions > 10_000, "{positions} positions compared");
}

/// The registers held at `position` asked of every value, as the emitter
/// once asked at every node: the literal query `registers_held_by_position`
/// reorganises by value.
fn registers_held_at(allocation: &super::Allocation, position: u32) -> Vec<ns_assembler::Register> {
    allocation
        .ranges
        .iter()
        .enumerate()
        .filter(|(_, ranges)| {
            ranges
                .iter()
                .any(|(start, end)| *start <= position && position < *end)
        })
        .filter_map(|(index, _)| {
            let value = crate::jit::optimizing::graph::ValueId(
                u32::try_from(index).expect("internal: a value id fits a u32"),
            );
            match allocation.location_of(value, position) {
                Location::Register(register) => Some(register),
                Location::Slot(_)
                | Location::Constant(_)
                | Location::EliminatedBlock(_)
                | Location::FloatRegister(_)
                | Location::RawSlot(_) => None,
            }
        })
        .collect()
}

/// The oracle of the held registers, which asks each value at every
/// position of its ranges, answers at every position what asking every
/// value there answers, over the JIT's bodies on every ABI.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn the_held_registers_by_position_are_those_every_value_asked_finds() {
    let mut held = 0usize;
    for snapshot in corpus_of_bodies() {
        let graph = build(&snapshot);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let order = block_order(&graph);
            let allocation = allocate(
                &graph,
                &crate::jit::optimizing::liveness::intervals(&graph, &order),
                &Roles::of_abi(abi),
            );
            let by_position = allocation.registers_held_by_position();
            let last = allocation
                .positions
                .end_definition(*allocation.positions.order.last().expect("a block"));
            for position in 0..last + 3 {
                let asked = registers_held_at(&allocation, position);
                held += asked.len();
                assert_eq!(
                    by_position.get(&position).map_or(&[][..], Vec::as_slice),
                    asked.as_slice(),
                    "at {position}"
                );
            }
        }
    }
    assert!(held > 0, "some register holds a value");
}

/// A nest of loops that stores more unchanged `Float`s than the general
/// registers hold: the phi of each cached word at each head, and the word the
/// innermost loop goes on with, lie in one slot, so that no way into a head
/// copies a word from slot to slot.
// spec: vm.machine.float-shadow
// spec: vm.machine.raw-area
#[test]
fn a_cached_word_keeps_its_slot_through_a_nest_of_loops() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::plan;

    let each = |write: &dyn Fn(usize) -> String| -> String {
        (1..=16).map(write).collect::<Vec<_>>().join(" ")
    };
    let declared = each(&|index| format!("float{index} = start * {index}.0e200."));
    let stored = each(&|index| format!("store at: {index} put: float{index}."));
    let source = indoc::formatdoc! {"
        class Nest = Object new (| store = Array new: 16. |) (
          nest: start = (
            | {declared} first ::= 0. second ::= 0. third ::= 0. |
            [first < 3] whileTrue: [
              second:: 0.
              [second < 3] whileTrue: [
                third:: 0.
                [third < 3] whileTrue: [
                  {stored}
                  third:: third + 1.
                ].
                second:: second + 1.
              ].
              first:: first + 1.
            ].
            ^store at: 1
          )
          public run = (
            ^nest: 1.0e100
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(&source, "nest:");
    let graph = build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps);
    assert!(graph.float_words.len() >= 48, "a phi a word and a head");
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (allocation, described) =
            allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        let copies = (allocation.moves.values().flatten())
            .filter(|each| matches!(each, Move::CopyWord { .. } | Move::CopyRaw { .. }))
            .count();
        assert_eq!(copies, 0, "under {abi:?}");
    }
}

/// `run:with:flag:seed:` of a class that keeps `count` `SmallInteger`s live
/// beside a `Float` one of two ways into a merge brings, up to a loop that
/// stores it and computes the next.
fn a_float_at_a_merge_beside(count: usize) -> Graph {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::plan;

    let written = |write: &dyn Fn(usize) -> String| -> String {
        (0..count).map(write).collect::<Vec<_>>().join(" ")
    };
    let declared = written(&|index| format!("local{index} ::= 0."));
    let computed = written(&|index| format!("local{index}:: seed + {index}."));
    let summed = written(&|index| format!("sum:: sum + local{index}."));
    let source = indoc::formatdoc! {"
        class Pressed = Object new (| store = Array new: 1. |) (
          run: first with: second flag: flag seed: seed = (
            | value ::= first. sum ::= 0. turn ::= 0. {declared} |
            {computed}
            flag ifTrue: [value:: second].
            {summed}
            [turn < 5] whileTrue: [
              store at: 1 put: value.
              value:: value + 0.5.
              turn:: turn + 1.
            ].
            ^sum
          )
          public run = (
            run: 1.5 with: 1.0e290 flag: true seed: 1.
            ^run: 1.5 with: 1.0e290 flag: false seed: 1
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(&source, "run:with:flag:seed:");
    build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps)
}

/// A merge every machine register is taken at asks some of its values in
/// slots, whatever the count of values beside the `Float` and its cached word
/// and the convention's registers: the replay refuses the allocation without
/// any one of the moves that write a slot on a way in.
// spec: vm.machine.float-shadow
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_way_into_a_merge_without_a_slot_s_word_is_refused() {
    let conventions = [Abi::Windows64, Abi::SystemV, Abi::Aapcs64];
    let mut written = [0; 3];
    for count in 0..=20 {
        let graph = a_float_at_a_merge_beside(count);
        let ways: Vec<BlockId> = (0..graph.blocks.len())
            .map(BlockId::of_index)
            .filter(|block| {
                let successors = graph.block(*block).successors();
                (successors.iter()).any(|into| graph.block(*into).predecessors.len() > 1)
            })
            .collect();
        for (abi, written) in conventions.into_iter().zip(&mut written) {
            let roles = Roles::of_abi(abi);
            let (allocation, described) =
                allocate_and_describe(&graph, &roles).expect("a small frame");
            assert_eq!(
                verify_allocation(&graph, &allocation, &described),
                Ok(()),
                "{count} values under {abi:?}"
            );
            for way in &ways {
                let position = allocation.positions.end_definition(*way);
                for (index, each) in allocation.moves_at(position).iter().enumerate() {
                    let into_a_slot = matches!(
                        each,
                        Move::StoreWord { .. }
                            | Move::StoreConstant { .. }
                            | Move::StoreRaw { .. }
                            | Move::CopyWord {
                                into: SlotSpot::Slot(_),
                                ..
                            }
                            | Move::CopyRaw {
                                into: SlotSpot::Slot(_),
                                ..
                            }
                    );
                    if !into_a_slot {
                        continue;
                    }
                    *written += 1;
                    let mut without = allocation.clone();
                    let moves = without.moves.get_mut(&position).expect("the way's moves");
                    moves.remove(index);
                    assert!(
                        verify_allocation(&graph, &without, &described).is_err(),
                        "{each:?} left out"
                    );
                }
            }
        }
    }
    assert!(written.iter().all(|count| *count > 0), "{written:?}");
}

/// A graph without a `Float64` is allocated over no float register --
/// no value in one or in a raw slot, and no raw area -- so that a copy
/// computing no `Float` pays nothing for the float register class; one
/// with a `Float64` is allocated over the convention's float registers.
// spec: vm.machine.float-free-graph
#[test]
fn a_graph_without_a_float_is_allocated_over_no_float_register() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::plan;

    let (mut without, mut with) = (0, 0);
    let mut trees = crate::jit::optimizing::inlining_corpus();
    trees.push(crate::jit::optimizing::tree_of_run(
        indoc::indoc! {"
            class Sum = () (
              public run = (
                | sum ::= 0.0. index ::= 1. |
                [index <= 10] whileTrue: [
                  sum:: sum + 0.5.
                  index:: index + 1.
                ].
                ^sum
              )
            )
        "},
        "run",
    ));
    for tree in trees {
        let graph = build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let (allocation, described) =
                allocate_and_describe(&graph, &roles).expect("a small frame");
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
            if graph.holds_float64() {
                assert_eq!(allocation.float_allocatable, roles.float_allocatable);
                with += 1;
                continue;
            }
            assert!(allocation.float_allocatable.is_empty());
            assert!(
                allocation
                    .location_at
                    .iter()
                    .flatten()
                    .all(|(_, location)| !matches!(
                        location,
                        Location::FloatRegister(_) | Location::RawSlot(_)
                    ))
            );
            without += 1;
        }
    }
    assert!(
        without > 0 && with > 0,
        "{without} graphs without a float, {with} with one"
    );
}

/// The replay the compile runs where `internal_failures::replays_allocation`
/// says panics at metadata that do not describe the allocation, and runs
/// nothing where it is off.
// spec: vm.machine.internal-failure-refuses
#[test]
fn the_allocation_s_replay_panics_at_metadata_it_refuses() {
    let (graph, allocation) = allocated(&a_send_after_two_bindings(), Abi::Windows64);
    let lives = crate::jit::optimizing::liveness::intervals(&graph, &allocation.positions.order);
    let wrong = crate::jit::optimizing::metadata::Metadata::default();
    crate::jit::optimizing::metadata::replayed(&graph, (&allocation, &wrong), &lives, false);
    let replayed = std::panic::catch_unwind(|| {
        crate::jit::optimizing::metadata::replayed(&graph, (&allocation, &wrong), &lives, true);
    });
    assert!(
        replayed.is_err(),
        "the replay refuses metadata without the send's point"
    );
}

/// The graph of `run:turns:` whose variables are `count` `Float`s: each
/// computed, all of them live across `sends` sends, one after another, and
/// round a loop that hands each on to the next variable, and then read.
fn floats_across_sends(count: usize, sends: usize) -> Graph {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::plan;

    let written = |count: usize, write: &dyn Fn(usize) -> String| -> String {
        (0..count).map(write).collect::<Vec<_>>().join(" ")
    };
    let declared = written(count, &|index| format!("local{index} ::= 0.5."));
    let computed = written(count, &|index| format!("local{index}:: seed + {index}.5."));
    let sent = written(sends, &|_| "store add: turn.".to_string());
    let handed = written(count - 1, &|index| {
        format!("local{index}:: local{}.", index + 1)
    });
    let summed = written(count, &|index| format!("sum:: sum + local{index}."));
    let source = indoc::formatdoc! {"
        class Crossing = Object new (| store = Holder new. |) (
          class Holder = Object new (| last ::= 0. |) (
            public add: value = ( last:: value. {heavy} ^self )
          )
          run: seed turns: turns = (
            | sum ::= 0.5. turn ::= 0. first ::= 0.5. {declared} |
            {computed}
            {sent}
            [turn < turns] whileTrue: [
              store add: turn.
              first:: local0.
              {handed}
              local{last}:: first.
              turn:: turn + 1.
            ].
            {summed}
            ^sum
          )
          public run = (
            run: 1.5 turns: 3.
            ^run: 1.5 turns: 3
          )
        )
    ", heavy = "0. ".repeat(60), last = count - 1};
    let tree = crate::jit::optimizing::tree_of_run(&source, "run:turns:");
    build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps)
}

/// The graph of `run:turns:` whose `count` `Float`s live round `depth` loops,
/// one in another, the innermost of which sends and changes them all.
fn floats_round_nested_loops(count: usize, depth: usize) -> Graph {
    let written = |count: usize, write: &dyn Fn(usize) -> String| -> String {
        (0..count).map(write).collect::<Vec<_>>().join(" ")
    };
    let source = indoc::formatdoc! {"
        class Nesting = Object new (| store = Holder new. |) (
          class Holder = Object new (| last ::= 0. |) (
            public add: value = ( last:: value. {heavy} ^self )
          )
          run: seed turns: turns = (
            | sum ::= 0.5. {declared} {counters} |
            {opened}
            store add: seed.
            {changed}
            {closed}
            {summed}
            ^sum
          )
          public run = (
            run: 1.5 turns: 2.
            ^run: 1.5 turns: 2
          )
        )
    ",
        heavy = "0. ".repeat(60),
        declared = written(count, &|index| format!("local{index} ::= seed + {index}.5.")),
        counters = written(depth, &|level| format!("turn{level} ::= 0.")),
        opened = written(depth, &|level| {
            format!("turn{level}:: 0. [turn{level} < turns] whileTrue: [")
        }),
        changed = written(count, &|index| format!("local{index}:: local{index} * 0.5.")),
        closed = written(depth, &|level| {
            let level = depth - 1 - level;
            format!("turn{level}:: turn{level} + 1 ].")
        }),
        summed = written(count, &|index| format!("sum:: sum + local{index}.")),
    };
    graph_of_run(&source, "run:turns:")
}

/// A value finds its raw slot, and an edge the order of its moves, without a
/// look at the values beside it, and a node looks at the values that die at
/// it alone: twice the values live across the sends take twice the steps, and
/// so do twice the sends, and twice the loops the values live round. What is
/// recorded of where the values lie grows no faster.
// spec: vm.machine.raw-area
#[test]
fn a_raw_slot_is_found_without_a_look_at_every_live_value() {
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let taken = |graph: Graph| {
            let order = block_order(&graph);
            let intervals = crate::jit::optimizing::liveness::intervals(&graph, &order);
            STEPS.set(0);
            let allocation = allocate(&graph, &intervals, &Roles::of_abi(abi));
            let recorded: usize = allocation.location_at.iter().map(Vec::len).sum();
            [STEPS.get(), recorded]
        };
        let straight = |count, sends| taken(floats_across_sends(count, sends));
        let nested = |count, depth| taken(floats_round_nested_loops(count, depth));
        for (few, many) in [
            (straight(20, 2), straight(40, 2)),
            (straight(40, 2), straight(80, 2)),
            (straight(10, 40), straight(10, 80)),
            (nested(20, 3), nested(40, 3)),
            (nested(10, 4), nested(10, 8)),
        ] {
            for (few, many) in few.into_iter().zip(many) {
                assert!(few > 0, "the steps are counted");
                assert!(
                    many <= 2 * few + few / 2,
                    "{many} for twice the size of {few} under {abi:?}"
                );
            }
        }
    }
}

/// A slot is a value's over its ranges alone: another value takes it over a
/// hole between them, one whose ranges reach into the next takes another
/// slot, and one asked for is taken before a lower one.
// spec: vm.machine.raw-area
#[test]
fn a_slot_is_shared_over_the_holes_of_a_value() {
    let (mut slots, mut count) = (SlotPool::default(), SlotNumbers::of_area(0, &[]));
    let mut take = |position, ranges: &[(u32, u32)], wanted: &[u16]| {
        slots.take(position, ranges, wanted, &mut count)
    };
    assert_eq!(take(0, &[(0, 10), (30, 40)], &[]), 0);
    assert_eq!(take(10, &[(10, 30)], &[]), 0, "the hole is free");
    assert_eq!(take(12, &[(2, 6), (12, 20)], &[]), 1);
    assert_eq!(take(20, &[(20, 35)], &[]), 1);
    assert_eq!(take(40, &[(40, 50)], &[1]), 1, "the one asked for");
    assert_eq!(take(40, &[(40, 50)], &[1]), 0, "taken a moment ago");
    assert_eq!(count.next, 2);

    let (mut slots, mut count) = (SlotPool::default(), SlotNumbers::of_area(0, &[]));
    slots.take(0, &[(0, 10), (20, 40)], &[], &mut count);
    let reaching = slots.take(10, &[(10, 21)], &[], &mut count);
    assert_eq!(reaching, 1, "its range reaches into the first value's next");
}

/// A value looks at so many free slots and no more: past `SLOTS_TRIED` slots
/// free where it is stored and taken again within its life, it is given a new
/// one, however many more are free, and the steps that takes stay the same.
// spec: vm.machine.raw-area
#[test]
fn a_value_tries_so_many_slots_and_no_more() {
    let taken = |blocked: u32| {
        let (mut slots, mut count) = (SlotPool::default(), SlotNumbers::of_area(0, &[]));
        for _ in 0..blocked {
            slots.take(0, &[(0, 10), (30, 40)], &[], &mut count);
        }
        // Free from 10 on, and never taken again.
        let free = slots.take(0, &[(0, 10)], &[], &mut count);
        // Brings the pool to 10, at which every slot comes free.
        let passing = slots.take(10, &[(10, 11)], &[], &mut count);
        assert_eq!(passing, 0);
        STEPS.set(0);
        let slot = slots.take(12, &[(12, 35)], &[], &mut count);
        (slot, free, count.next, STEPS.get())
    };
    let tried = u32::try_from(super::SLOTS_TRIED).expect("a small limit");
    let (slot, free, _, _) = taken(tried - 1);
    assert_eq!(slot, free, "the last one tried is free over its life");
    let (slot, free, count, steps) = taken(tried);
    assert_ne!(slot, free);
    assert_eq!(slot + 1, count, "a new one");
    let (_, _, _, more) = taken(4 * tried);
    assert!(
        more <= steps + 1,
        "{more} steps with more free slots, {steps}"
    );
}

/// The represented graph of `selector`, taken after one run of `source`'s
/// `run`.
fn graph_of_run(source: &str, selector: &str) -> Graph {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::plan;

    let tree = crate::jit::optimizing::tree_of_run(source, selector);
    build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps)
}

/// `run:turns:` counts in `shared`, which the block of a conditional whose
/// receiver was no Boolean in the first run writes by reference, and keeps
/// `beside`, which no block names, in the register before it. `keep:` is too
/// long to be inlined.
const A_VARIABLE_A_BLOCK_WRITES: &str = indoc::indoc! {"
    class Sharing = Object new (| store = Holder new. |) (
      class Holder = Object new (| kept ::= nil. |) (
        public ifTrue: block = (kept:: block. block value. ^self)
        public keep: value = (0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. ^value)
      )
      run: seed turns: turns = (
        | beside ::= seed + 1. shared ::= seed. turn ::= 0. |
        [turn < turns] whileTrue: [
          (turn = 1 ifTrue: [store] ifFalse: [true]) ifTrue: [shared:: shared + 1].
          store keep: turn.
          store keep: beside.
          shared:: shared + turn.
          turn:: turn + 1.
        ].
        ^shared + beside
      )
      public run = (
        run: 1 turns: 3.
        ^run: 1 turns: 3
      )
    )
"};

/// The register `shared` has in `A_VARIABLE_A_BLOCK_WRITES`, that of
/// `beside`, and that of `turn`, which the loop writes last.
const SHARED: u16 = 17;
const BESIDE: u16 = 16;
const TURN: u16 = 18;

/// The calls and polls of `A_VARIABLE_A_BLOCK_WRITES`' loop, by their
/// numbers: the points whose innermost sender still counts turns.
fn points_of_the_loop(allocation: &super::Allocation) -> Vec<usize> {
    (0..allocation.points.len())
        .filter(|number| {
            let point = &allocation.points[*number];
            let turns = (point.registers.iter()).any(|(register, _, _)| *register == TURN);
            turns && !matches!(point.kind, PointKind::Trap { .. })
        })
        .collect()
}

/// A register a block names by reference has one place from the block's making
/// on, its own word of the frame: every call and every poll describes it
/// there and names the word to the collector. The register beside it, which no
/// block names, is a value's: it lies in a slot of the area, and its own word
/// holds nothing.
// spec: vm.machine.registers-held-between-frame-nodes
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_shared_variable_keeps_its_fixed_slot() {
    use crate::jit::optimizing::description::Way;

    let graph = graph_of_run(A_VARIABLE_A_BLOCK_WRITES, "run:turns:");
    assert!(graph.shared.contains(SHARED), "{:?}", graph.shared);
    assert!(!graph.shared.contains(BESIDE), "{:?}", graph.shared);
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (allocation, described) =
            allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
        let mut points = points_of_the_loop(&allocation);
        points.retain(|number| !graph.shared_in(allocation.points[*number].block).is_empty());
        let polls = (points.iter())
            .filter(|number| matches!(allocation.points[**number].kind, PointKind::Poll))
            .count();
        assert!(polls == 1 && points.len() >= 4, "{points:?}");
        let mut maps = 0;
        for number in points {
            let point = &described.points[number];
            let body = point.scopes.last().expect("the body's scope");
            let place = |wanted: u16| {
                let named = body.locations.iter().find(|(own, _)| *own == wanted);
                named.expect("the loop reads it again").1
            };
            assert_eq!(place(SHARED), Location::Slot(FrameSlot(SHARED)));
            let is_a_call = matches!(allocation.points[number].kind, PointKind::Frame { .. });
            let Location::Slot(FrameSlot(beside)) = place(BESIDE) else {
                assert!(!is_a_call, "a call finds every value in a slot");
                continue;
            };
            assert!(u32::from(beside) >= allocation.area, "{beside}");
            // An instruction that makes no call has no map.
            if let Some(named) = (described.descriptions).tagged_slots(number, Way::Delivered) {
                maps += 1;
                let named: Vec<FrameSlot> = named.always.slots().collect();
                assert!(named.contains(&FrameSlot(SHARED)), "{named:?}");
                assert!(!named.contains(&FrameSlot(BESIDE)), "{named:?}");
            }
        }
        assert!(maps >= 2, "{maps} calls");
        let left_empty = (allocation.location_at.iter().flatten())
            .all(|(_, location)| *location != Location::Slot(FrameSlot(BESIDE)));
        assert!(
            left_empty,
            "no value lies in the word beside the shared one"
        );
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    }
}

/// What a call ran may have written a variable a block names by reference, so
/// that no value of it is kept across one: the replay refuses a description
/// that finds the variable anywhere but in its own word, and code that stores
/// an assignment to it nowhere.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn the_replay_refuses_a_shared_variable_kept_across_a_call() {
    let graph = graph_of_run(A_VARIABLE_A_BLOCK_WRITES, "run:turns:");
    let roles = Roles::of_abi(Abi::Windows64);
    let (allocation, described) = allocate_and_describe(&graph, &roles).expect("a small frame");
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let points = points_of_the_loop(&allocation);
    let calls = (points.into_iter())
        .filter(|number| matches!(allocation.points[*number].kind, PointKind::Frame { .. }));
    let mut refused = 0;
    for number in calls {
        let mut kept = described.clone();
        let body = kept.points[number].scopes.last_mut().expect("the body's");
        let place = |wanted: u16| {
            (body.locations.iter())
                .position(|(own, _)| *own == wanted)
                .expect("the loop reads it again")
        };
        let (shared, beside) = (place(SHARED), place(BESIDE));
        body.locations[shared].1 = body.locations[beside].1;
        let verdict = verify_allocation(&graph, &allocation, &kept);
        assert!(verdict.is_err(), "{number}: {verdict:?}");
        refused += 1;
    }
    assert!(refused >= 3, "{refused} calls");

    let mut unstored = graph.clone();
    for node in unstored
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.nodes)
    {
        if let Node::StoreShared { register, source } = *node {
            *node = Node::Copy {
                destination_register: register,
                source,
            };
        }
    }
    let allocation = allocate(
        &unstored,
        &intervals(&unstored, &block_order(&unstored)),
        &roles,
    );
    let verdict = verified(&unstored, &allocation);
    assert!(verdict.is_err(), "{verdict:?}");
}

/// A value has no slot in a word the code finds by the interpreter's number, a
/// header's that a leaf reads or a register blocks share: the replay refuses a
/// store there.
// spec: vm.machine.raw-area
#[test]
fn the_replay_refuses_a_slot_in_a_word_found_by_its_number() {
    let graph = graph_of_run(A_VARIABLE_A_BLOCK_WRITES, "run:turns:");
    let roles = Roles::of_abi(Abi::Windows64);
    let (allocation, _) = allocate_and_describe(&graph, &roles).expect("a small frame");
    assert_eq!(verified(&graph, &allocation), Ok(()));
    let header = (graph.fixed.words().iter().copied()).find(|word| !graph.shared.contains(*word));
    for number in [header.expect("the frame's object has a word"), SHARED] {
        let mut moved = allocation.clone();
        let stored = (moved.moves.values_mut().flatten()).find_map(|each| match each {
            Move::StoreWord { slot, .. } => Some(slot),
            _ => None,
        });
        *stored.expect("a value lives past a call") = FrameSlot(number);
        let verdict = verified(&graph, &moved);
        assert!(verdict.is_err(), "{number}: {verdict:?}");
    }
}

/// `run:` sends to its lexical receiver from the class it runs for, with an
/// answer no compile knows a way for.
const A_LEXICAL_SEND: &str = indoc::indoc! {"
    class Lexical = Object new () (
      class Inner = Object new () (
        public run: value = (^outer Lexical answer: value)
      )
      answer: value = (0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. 0. ^value)
      run: value = (^answer: value)
      public run = (^run: 1)
    )
"};

/// A frame holds its current class where an instruction of its own reads it: a
/// graph that says it is found otherwise and reads it is refused.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_node_that_reads_a_class_no_word_holds_is_refused() {
    use crate::jit::optimizing::graph::OwnClass;
    use crate::jit::optimizing::verify::{Stage, verify_at};

    let graph = graph_of_run(A_LEXICAL_SEND, "run:");
    assert_eq!(graph.own_class, OwnClass::Held, "`run:` sends lexically");
    assert_eq!(verify_at(&graph, Stage::Chosen), Ok(()));
    for elsewhere in [OwnClass::Receiver, OwnClass::Above(1), OwnClass::OfClosure] {
        let mut graph = graph.clone();
        graph.own_class = elsewhere;
        let verdict = verify_at(&graph, Stage::Chosen);
        assert!(
            matches!(verdict, Err(VerifyError::OutOfScope { .. })),
            "{verdict:?}"
        );
    }
}

/// `run:turns:` hands two `Float`s on round its loop, each across a call,
/// through the phi where the ways of an inlined `raised:` meet, across another
/// call and into the head's phi; the one of the second register is computed
/// first, and so placed first.
const TWO_FLOATS_THROUGH_TWO_MERGES: &str = indoc::indoc! {"
    class Turning = Object new (| store = Holder new. |) (
      class Holder = Object new () (
        public keep: value = (^{value})
      )
      raised: value = (
        value > 1.0 ifTrue: [^value].
        ^value + 0.25
      )
      run: seed turns: turns = (
        | first ::= seed + 0.5. second ::= seed + 1.5. turn ::= 0. |
        [turn < turns] whileTrue: [
          | next other |
          store keep: turn.
          other:: second * 0.75.
          next:: first * 0.75.
          store keep: turn.
          other:: raised: other.
          next:: raised: next.
          store keep: turn.
          first:: next.
          second:: other.
          turn:: turn + 1.
        ].
        ^first + second
      )
      public run = (
        run: 0.25 turns: 9.
        ^run: 0.25 turns: 9
      )
    )
"};

/// A value a loop hands on through several phis takes the slot of the last of
/// them, so that no turn moves it on its back edge from one slot into another.
// spec: vm.machine.raw-area
#[test]
fn a_loop_s_back_edge_moves_no_value_between_slots() {
    let graph = graph_of_run(TWO_FLOATS_THROUGH_TWO_MERGES, "run:turns:");
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (allocation, _) =
            allocate_and_describe(&graph, &Roles::of_abi(abi)).expect("a small frame");
        assert!(allocation.slots >= 2, "both `Float`s cross a call");
        let moved: Vec<&Move> = (allocation.moves.values().flatten())
            .filter(|each| matches!(each, Move::CopyWord { .. } | Move::CopyRaw { .. }))
            .collect();
        assert!(moved.is_empty(), "{moved:?}");
    }
}

/// The graph of a body of `count` conditionals in a row, the one numbered
/// `n` over a variable of its own, `local<n>`: `conditional` writes it, given
/// its number, and both its arms run before the graph is taken.
fn conditionals_over_variables(count: usize, conditional: &dyn Fn(usize) -> String) -> Graph {
    let written = |write: &dyn Fn(usize) -> String| -> String {
        (0..count).map(write).collect::<Vec<_>>().join(" ")
    };
    let source = indoc::formatdoc! {"
        class Branching = Object new (| store = Holder new. kept ::= nil. |) (
          class Holder = Object new (| kept ::= nil. |) (
            public ifTrue: first ifFalse: second = (
              kept:: first. first value. second value. ^self
            )
          )
          run: flag = (
            | {declared} |
            {conditionals}
            ^{{{read}}}
          )
          public run = (
            run: true. run: false. run: store.
            run: true. ^run: false
          )
        )
    ",
        declared = written(&|index| format!("local{index} ::= {index}.")),
        conditionals = written(conditional),
        read = written(&|index| format!("local{index}.")),
    };
    graph_of_run(&source, "run:")
}

/// A merge makes a value for what its ways bring apart and for nothing else,
/// so that twice the conditionals over twice the variables make twice the
/// values: where one arm calls, over variables no block names, and where a
/// block of each conditional names its variable by reference, whose register
/// is read again only where the code reads it.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_body_s_values_grow_with_its_length_alone() {
    let calling = |index: usize| {
        format!(
            "local{index}:: (flag == true) \
             ifTrue: [kept:: {{flag}}. local{index} + 1] ifFalse: [local{index} + 2]."
        )
    };
    let by_reference = |index: usize| {
        format!(
            "flag ifTrue: [local{index}:: local{index} + 1] \
             ifFalse: [local{index}:: local{index} + 2]."
        )
    };
    let shapes: [(&dyn Fn(usize) -> String, bool); 2] = [(&calling, false), (&by_reference, true)];
    let limits = [0, u32::MAX];
    for ((conditional, shares), limit) in
        (shapes.into_iter()).flat_map(|shape| limits.map(|limit| (shape, limit)))
    {
        let _limit = crate::jit::optimizing::plan::SplitUpTo::new(limit);
        let counted: Vec<usize> = [10, 20, 40, 80]
            .into_iter()
            .map(|count| {
                let graph = conditionals_over_variables(count, conditional);
                let shared: usize = graph.shared.iter().map(|range| range.len()).sum();
                assert_eq!(shared, if shares { count } else { 0 });
                graph.values.len()
            })
            .collect();
        // What a body has beside its conditionals stays as it is.
        for sizes in counted.windows(3) {
            let (added, next) = (sizes[1] - sizes[0], sizes[2] - sizes[1]);
            assert!(next <= 2 * added, "{counted:?}, shares: {shares}, {limit}");
        }
    }
}

/// What a body grown for the steps' test holds beside its variables.
#[derive(Default)]
struct Grown {
    /// Declarations of variables nothing reads after the body.
    counters: String,
    /// Other methods of its class.
    helper: String,
    /// What the program runs once before, so that no branch the body inlines
    /// is one that never ran.
    warming: String,
    body: String,
}

/// The graph of `run:`, which declares `count` variables beside those of
/// `grown` and reads them all after its body, planned with room for `count`
/// scopes in one another.
fn graph_around(count: usize, grown: &Grown) -> Graph {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::plan::{Limits, plan_with};

    let Grown {
        counters,
        helper,
        warming,
        body,
    } = grown;
    // `keep:` weighs more than a plan inlines, so that its sends stay calls.
    let weight = 100 * u32::try_from(count).expect("a small count");
    let source = indoc::formatdoc! {"
        class Growing = Object new (| store = Holder new. |) (
          class Holder = Object new (| last ::= 0. |) (
            public keep: value = ( last:: value. {heavy} ^self )
          )
          {helper}
          run: flag = (
            | sum ::= 0. {declared} {counters} |
            {body}
            {read}
            ^sum
          )
          public run = (
            {warming} run: 1. run: 1.
            ^run: 1
          )
        )
    ",
        heavy = "0. ".repeat(weight as usize),
        declared = numbered(count, &|index| format!("local{index} ::= flag + {index}.")),
        read = numbered(count, &|index| format!("sum:: sum + local{index}.")),
    };
    let limits = Limits {
        method: weight / 2,
        compile: 1_000_000,
        recursion: 1_000,
        ..Limits::STANDARD
    };
    let tree = crate::jit::optimizing::tree_of_run_within(&source, "run:", &limits);
    let plan = plan_with(&tree, &limits, Speculation::Traps);
    build_represented(&tree, &plan, Speculation::Traps)
}

/// What `write` answers for each number below `count`, one after another.
fn numbered(count: usize, write: &dyn Fn(usize) -> String) -> String {
    (0..count).map(write).collect::<Vec<_>>().join(" ")
}

/// Makes a graph of a size.
type Shape<'shape> = &'shape dyn Fn(usize) -> Graph;

/// How a count may grow with the size of a body.
#[derive(Debug, Clone, Copy)]
enum Growth {
    Linear,
    /// With the length of a path through a tree besides, its logarithm.
    ByAPath,
    /// With the names in the points' descriptions, this many, besides: what a
    /// block reads is most of all what they name, many of them to a word.
    WithNames(usize),
}

/// A block's top costs what changes there, in looks and in what is kept of it:
/// each count of the liveness, the bindings and the allocation, every look at a
/// way and every entry kept among them, is little more than twice as high for
/// twice the loops in a row, twice the loops in one another, twice the ways
/// into a merge, twice the sends and twice the scopes inlined in one another,
/// each beside twice the values living through them all, and for twice the
/// loops entered beside their heads. The names in the points' descriptions,
/// points times values, are not counted, nor the one look-up each takes.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_block_s_top_costs_what_changes_there() {
    use crate::jit::optimizing::liveness::tests as liveness;
    use crate::jit::optimizing::tries::tests as tries;

    let widest = |graph: &Graph| {
        let ways = graph.blocks.iter().map(|block| block.predecessors.len());
        ways.max().expect("a graph has a block")
    };
    let heads = |graph: &Graph| {
        let order = block_order(graph);
        let polls = (order.iter()).filter(|block| {
            crate::jit::optimizing::liveness::poll_target(graph, **block).is_some()
        });
        polls.count()
    };
    let sends = |graph: &Graph| {
        (graph.blocks.iter().flat_map(|block| &block.nodes))
            .filter(|node| matches!(node, Node::Frame { .. }))
            .count()
    };
    let body_of = |body| Grown {
        body,
        ..Grown::default()
    };
    let in_a_row = |count| {
        let written = numbered(count, &|index| {
            format!(
                "local{index}:: 0. [local{index} < flag] whileTrue: \
                 [store keep: flag. local{index}:: local{index} + 1]."
            )
        });
        let graph = graph_around(count, &body_of(written));
        assert!(heads(&graph) >= count);
        graph
    };
    // No call between the loops: every value may stay in a register.
    let without_a_send = |count| {
        let written = numbered(count, &|index| {
            format!(
                "local{index}:: 0. [local{index} < flag] whileTrue: [local{index}:: local{index} + 1]."
            )
        });
        let graph = graph_around(count, &body_of(written));
        assert!(heads(&graph) >= count);
        graph
    };
    let nested = |count| {
        let turns = numbered(count, &|level| format!("turn{level} ::= 0."));
        let opened = numbered(count, &|level| {
            format!("turn{level}:: 0. [turn{level} < flag] whileTrue: [")
        });
        let closed = numbered(count, &|level| {
            let level = count - 1 - level;
            format!("turn{level}:: turn{level} + 1 ].")
        });
        let grown = Grown {
            counters: turns,
            ..body_of(format!("{opened} store keep: flag. {closed}"))
        };
        let graph = graph_around(count, &grown);
        assert!(heads(&graph) >= count, "{}", heads(&graph));
        graph
    };
    let wide = |count| {
        let returned = numbered(count, &|index| {
            format!("key = {index} ifTrue: [^key + {index}].")
        });
        let helper = format!("pick: key = ( {returned} ^0 )");
        let grown = Grown {
            helper,
            warming: numbered(count + 1, &|index| format!("pick: {index}.")),
            ..body_of("sum:: pick: flag. store keep: flag.".into())
        };
        let graph = graph_around(count, &grown);
        assert!(widest(&graph) >= count, "{}", widest(&graph));
        graph
    };
    let across_sends = |count| {
        let written = numbered(count, &|_| "store keep: flag.".into());
        let graph = graph_around(count, &body_of(written));
        assert!(sends(&graph) >= count);
        graph
    };
    let deep = |count| {
        let levels = numbered(count, &|level| {
            format!(
                "level{level}: given = ( | own ::= given + {level}. below ::= level{}: own. | \
                 ^own + below )",
                level + 1
            )
        });
        let helper = format!("{levels} level{count}: given = ( store keep: given. ^given )");
        let grown = Grown {
            helper,
            ..body_of("sum:: level0: flag.".into())
        };
        let graph = graph_around(count, &grown);
        assert!(graph.scopes.len() > count, "{}", graph.scopes.len());
        graph
    };
    // Loops in one another, the innermost entered from before them all; and
    // blocks in a row that each lead to both neighbours, the last reached first.
    let entered_beside = |count: usize| {
        let graph = build(&liveness::loops_entered_beside(count));
        assert!(liveness::enters_a_loop_beside_its_head(&graph));
        graph
    };
    let ladder = |count: usize| {
        let graph = build(&liveness::ladder(count));
        assert!(heads(&graph) >= count - 1, "{}", heads(&graph));
        graph
    };
    // Each count held on its own: in a sum the large ones hide a square.
    let taken = |graph: &Graph, abi: Abi| {
        let order = block_order(graph);
        let _ = (STEPS.take(), liveness::taken_steps());
        let _ = (tries::taken_steps(), tries::taken_look_ups());
        tries::taken_gathered_words();
        let intervals = intervals(graph, &order);
        let in_liveness = tries::taken_steps();
        let allocation = allocate(graph, &intervals, &Roles::of_abi(abi));
        let in_registers = (allocation.entries.iter().flatten())
            .map(|entry| entry.machine.len() + entry.floats.len())
            .sum();
        // Where a point's description finds a value is one of the names.
        let names: usize = (allocation.points.iter())
            .map(|point| point.registers.len())
            .sum();
        let gathered = tries::taken_gathered_words();
        let look_ups = tries::taken_look_ups() - names - gathered;
        [
            ("the look-ups beside the names", look_ups, Growth::Linear),
            (
                "the words what is read lies in",
                gathered,
                Growth::WithNames(names),
            ),
            ("the scan's looks", STEPS.take(), Growth::Linear),
            (
                "the liveness's looks",
                liveness::taken_steps(),
                Growth::Linear,
            ),
            (
                "the ranges",
                intervals.ranges.iter().map(Vec::len).sum(),
                Growth::Linear,
            ),
            (
                "the places recorded",
                allocation.location_at.iter().map(Vec::len).sum(),
                Growth::Linear,
            ),
            ("the registers at the tops", in_registers, Growth::Linear),
            (
                "the liveness's nodes looked at and kept",
                in_liveness,
                Growth::ByAPath,
            ),
            (
                "the scan's nodes looked at and kept",
                tries::taken_steps(),
                Growth::ByAPath,
            ),
        ]
    };
    // The sizes are those at which a square outgrows a path's logarithm; loops
    // nest no deeper than the parser lets them.
    let shapes: [(&str, usize, Shape); 8] = [
        ("loops in a row", 120, &in_a_row),
        ("loops in a row without a send", 120, &without_a_send),
        ("nested loops", 60, &nested),
        ("a wide merge", 120, &wide),
        ("values across sends", 120, &across_sends),
        ("deep inlining", 60, &deep),
        ("loops entered beside their heads", 200, &entered_beside),
        ("a ladder", 200, &ladder),
    ];
    for (shape, count, graph_of) in shapes {
        let (few, many) = (graph_of(count), graph_of(2 * count));
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            for (few, many) in taken(&few, abi).into_iter().zip(taken(&many, abi)) {
                let ((what, few, _), (_, many, growth)) = (few, many);
                assert!(few > 0, "{what} are counted in {shape}");
                let more = match growth {
                    Growth::Linear => few / 10,
                    Growth::ByAPath => few / 2,
                    Growth::WithNames(names) => few / 2 + names / 16,
                };
                assert!(
                    many <= 2 * few + more,
                    "{shape}: {many} for twice the size of {few} under {abi:?}, {what}"
                );
            }
        }
    }
}

/// Every body of `liveness::tests::irregular_bodies` and every ladder is
/// allocated, and the replay finds every value where the allocation says:
/// where loops are entered beside their heads too, and where a loop's head has
/// one way in, a jump back, as a block nothing before it leads to has.
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_body_of_irregular_jumps_is_allocated() {
    use crate::jit::optimizing::liveness::tests as liveness;

    let mut of_one_way = 0;
    let ladders = (2..10).map(liveness::ladder);
    for snapshot in ladders.chain(liveness::irregular_bodies(2_000)) {
        let graph = build(&snapshot);
        of_one_way += (graph.blocks.iter())
            .filter(|block| block.predecessors.len() == 1 && !block.phis.is_empty())
            .count();
        let intervals = intervals(&graph, &block_order(&graph));
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let allocation = allocate(&graph, &intervals, &Roles::of_abi(abi));
            let described = metadata(&graph, &allocation);
            assert_eq!(
                verify_allocation(&graph, &allocation, &described),
                Ok(()),
                "{abi:?} {graph:#?}"
            );
        }
    }
    assert!(of_one_way > 0, "a loop's head has one way in");
}
