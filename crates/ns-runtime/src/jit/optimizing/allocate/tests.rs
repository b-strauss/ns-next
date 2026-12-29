use std::cell::Cell;

use super::{Location, Move, PointKind, RawSpot, SlotPool, Spot, allocate, parallel};
use crate::bytecode::{Instruction, IntegerOperation, Literal};
use crate::jit::macro_assembler::{Abi, Roles};
use crate::jit::optimizing::build::build_speculating as build;
use crate::jit::optimizing::graph::{BlockId, Graph, Node};
use crate::jit::optimizing::liveness::{block_order, intervals};
use crate::jit::optimizing::metadata::{
    Resumes, allocate_and_describe, metadata, replay_with_leaf_calls,
};
use crate::jit::optimizing::snapshot::Snapshot;
use crate::jit::optimizing::verify::VerifyError;
use crate::jit::optimizing::{
    corpus_of_bodies, shipped_bodies, test_send, test_snapshot, unrun_every_site, unrun_site,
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

/// `metadata::verify_allocation` over the intervals knowing the leftover
/// analysis, found afresh: a test may have allocated over others.
fn verify_allocation(
    graph: &Graph,
    allocation: &super::Allocation,
    described: &crate::jit::optimizing::metadata::Metadata,
) -> Result<(), VerifyError> {
    crate::jit::optimizing::metadata::verify_allocation(
        graph,
        allocation,
        described,
        &crate::jit::optimizing::liveness::intervals_knowing(graph, &allocation.positions.order),
    )
}

fn verified(graph: &Graph, allocation: &super::Allocation) -> Result<(), VerifyError> {
    verify_allocation(graph, allocation, &metadata(graph, allocation))
}

/// `r3 := self. r5 := 1. r6 := r3 new: r5. ^r3`
fn a_send_after_two_bindings() -> Snapshot {
    test_snapshot(vec![
        Instruction::LoadSelf { destination: 3 },
        Instruction::LoadLiteral {
            destination: 5,
            literal: Literal::SmallInteger(1),
        },
        test_send(3, 5, 6),
        Instruction::Return { register: 3 },
    ])
}

// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_value_used_across_a_send_is_in_its_frame_word_at_the_send() {
    let snapshot = a_send_after_two_bindings();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let metadata = metadata(&graph, &allocation);
    let send = metadata
        .points
        .iter()
        .find(|point| point.scopes[0].program_counter == 2)
        .expect("the send is an interrupt point");
    assert_eq!(send.scopes[0].resumes, Resumes::Deliver);
    assert!(
        send.scopes[0]
            .locations
            .iter()
            .any(|(register, _)| *register == 3)
    );
    assert!(
        send.scopes[0]
            .locations
            .iter()
            .all(|(_, location)| *location == Location::FrameWord)
    );
    // Both bindings are stored before the send, from their registers.
    let stored: Vec<u16> = allocation.dirty_at[0]
        .stores
        .iter()
        .map(|(register, _, _)| *register)
        .collect();
    assert_eq!(stored, vec![3, 5]);
    assert_eq!(verified(&graph, &allocation), Ok(()));
}

// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_send_without_its_write_back_is_refused() {
    let snapshot = a_send_after_two_bindings();
    let (graph, mut allocation) = allocated(&snapshot, Abi::SystemV);
    allocation.dirty_at[0].stores.remove(0);
    assert_eq!(
        verified(&graph, &allocation),
        Err(VerifyError::NotWrittenBack {
            register: 3,
            program_counter: 2
        })
    );
}

/// `r3 := 0. [r3 := r3 + 1. r3 < 10] whileTrue. ^r3`, each operation's
/// fast path beside its fallback send: the loop's fast path holds no
/// send.
fn counting_loop() -> Snapshot {
    test_snapshot(vec![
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
    ])
}

#[test]
fn a_loop_counter_stays_in_a_register_across_the_loop() {
    let snapshot = counting_loop();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let head = graph.loop_heads().next().expect("the body loops");
    let counter = &graph.block(head).phis[0];
    assert_eq!(counter.register, Some(3));
    let positions = &allocation.positions;
    assert!(matches!(
        allocation.location_of(counter.value, positions.entry(head)),
        Location::Register(_)
    ));
    // The way back brings the next count in a register too, and stores it
    // only on its poll's cold path.
    let (way, back) = graph
        .block(head)
        .predecessors
        .iter()
        .enumerate()
        .find(|(_, predecessor)| **predecessor >= head)
        .expect("a way back");
    let loop_end_position = positions.end_use(*back);
    assert!(matches!(
        allocation.location_of(counter.inputs[way], loop_end_position),
        Location::Register(_)
    ));
    assert!(
        allocation
            .moves_at(loop_end_position)
            .iter()
            .chain(allocation.moves_at(loop_end_position + 1))
            .all(|each| !matches!(each, Move::Store { register: 3, .. }))
    );
    let poll = allocation
        .dirty_at
        .iter()
        .find(|point| point.position == loop_end_position)
        .expect("the way back polls");
    assert!(poll.stores.iter().any(|(register, _, _)| *register == 3));
    assert_eq!(verified(&graph, &allocation), Ok(()));
}

/// Ten frame reads, each copied into a register of its own, then each
/// copied back: ten values live at once.
fn ten_live_values() -> Snapshot {
    let mut instructions = Vec::new();
    for index in 0..10 {
        instructions.push(Instruction::Move {
            destination: 11 + index,
            source: 1 + index,
        });
    }
    for index in 0..10 {
        instructions.push(Instruction::Move {
            destination: 1 + index,
            source: 11 + index,
        });
    }
    instructions.push(Instruction::Return { register: 1 });
    test_snapshot(instructions)
}

#[test]
fn more_live_values_than_registers_spill_the_farthest_used() {
    let snapshot = ten_live_values();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    assert_eq!(Roles::of_abi(Abi::Windows64).allocatable.len(), 8);
    // The tenth frame read: the first ten reads and copies are nodes 0 to
    // 19.
    let Node::FrameRead { register: 10, .. } = graph.blocks[0].nodes[18] else {
        panic!("the tenth read");
    };
    let peak_position = allocation.positions.node_definition(BlockId(0), 18);
    assert_eq!(allocation.in_frame_word_at(peak_position), 2);
    // The two next used last of those then live: the eighth, then the
    // ninth, whose own copy is behind it by then.
    for node in [14, 16] {
        let Node::FrameRead { value, .. } = graph.blocks[0].nodes[node] else {
            panic!("a read");
        };
        assert_eq!(
            allocation.location_of(value, peak_position),
            Location::FrameWord
        );
    }
    assert_eq!(verified(&graph, &allocation), Ok(()));
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_use_whose_reload_is_left_out_is_refused() {
    let snapshot = ten_live_values();
    let (graph, mut allocation) = allocated(&snapshot, Abi::Windows64);
    for moves in allocation.moves.values_mut() {
        moves.retain(|each| !matches!(each, Move::Load { .. }));
    }
    assert!(matches!(
        verified(&graph, &allocation),
        Err(VerifyError::Misplaced { .. })
    ));
}

// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_value_live_across_a_leaf_call_leaves_the_registers_it_clobbers() {
    let snapshot = ten_live_values();
    let graph = build(&snapshot);
    let order = block_order(&graph);
    let plain = intervals(&graph, &order);
    // Pretend the eighth copy calls a leaf: seven values live past it.
    let leaf = plain.positions.node_use(BlockId(0), 15);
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

/// `r3 := self. r3 ifTrue: [r7 := 5] ifFalse: [r7 := r3]. r6 := r3 new:
/// r3. ^r6` -- r7 is dead where the arms meet, but no arm's binding of it
/// may be left unstored before the send.
fn a_register_dead_where_two_arms_meet() -> Snapshot {
    test_snapshot(vec![
        Instruction::LoadSelf { destination: 3 },
        Instruction::BranchIfTrue {
            register: 3,
            target: 4,
        },
        Instruction::Move {
            destination: 7,
            source: 3,
        },
        Instruction::Jump { target: 5 },
        Instruction::LoadLiteral {
            destination: 7,
            literal: Literal::SmallInteger(5),
        },
        test_send(3, 3, 6),
        Instruction::Return { register: 6 },
    ])
}

thread_local! {
    /// The bindings merges have looked at, each once for every value asked,
    /// the values that died, the raw slots taken and the moves of edges put
    /// in order.
    static STEPS: Cell<usize> = const { Cell::new(0) };
}

/// Counts `steps` looks of the allocator's.
pub(super) fn count_steps(steps: usize) {
    STEPS.set(STEPS.get() + steps);
}

/// `values` registers each given a constant, the first a `Float` if
/// `with_float` says so, then eight conditionals whose arms meet, and then
/// each of the registers read: `values` values live across every merge.
fn values_live_across_merges(values: u16, with_float: bool) -> Snapshot {
    const FIRST: u16 = 10;
    let mut instructions = vec![Instruction::LoadSelf { destination: 3 }];
    for register in FIRST..FIRST + values {
        instructions.push(Instruction::LoadLiteral {
            destination: register,
            literal: if with_float && register == FIRST {
                Literal::Float(0.5)
            } else {
                Literal::SmallInteger(register.into())
            },
        });
    }
    for _ in 0..8 {
        let start = u32::try_from(instructions.len()).expect("a short body");
        instructions.extend([
            Instruction::BranchIfTrue {
                register: 3,
                target: start + 3,
            },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(1),
            },
            Instruction::Jump { target: start + 4 },
            Instruction::LoadLiteral {
                destination: 5,
                literal: Literal::SmallInteger(2),
            },
        ]);
    }
    for register in FIRST..FIRST + values {
        instructions.push(Instruction::Move {
            destination: 5,
            source: register,
        });
    }
    instructions.push(Instruction::Return { register: 5 });
    crate::jit::optimizing::test_snapshot_within(FIRST + values, instructions, 0)
}

/// A merge asks which registers are bound to each value live there, and
/// finds them without a look at every binding for each value: twice the
/// values live across a body's merges take twice the steps. With a
/// `Float64` in the graph it asks of every value, without one of those no
/// register is left for.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_merge_looks_at_each_live_value_once() {
    for with_float in [false, true] {
        let taken = |values: u16| {
            let mut graph = build(&values_live_across_merges(values, with_float));
            crate::jit::optimizing::represent::choose_representations(
                &mut graph,
                crate::jit::optimizing::Speculation::Traps,
            );
            assert_eq!(graph.holds_float64(), with_float);
            let intervals = intervals(&graph, &block_order(&graph));
            let across = (graph.blocks.iter().zip(&intervals.live_in))
                .filter(|(block, live)| {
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
            "{many} steps for twice the values of {few}, with a float: {with_float}"
        );
    }
}

// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_binding_a_merge_does_not_carry_is_stored_on_its_way_in() {
    let snapshot = a_register_dead_where_two_arms_meet();
    let (graph, allocation) = allocated(&snapshot, Abi::Aapcs64);
    let merge = graph
        .blocks
        .iter()
        .position(|block| block.predecessors.len() == 2)
        .map(BlockId::of_index)
        .expect("the arms meet");
    for predecessor in &graph.block(merge).predecessors {
        let position = allocation.positions.end_definition(*predecessor);
        assert!(
            allocation
                .moves_at(position)
                .iter()
                .any(|each| matches!(each, Move::Store { register: 7, .. })),
            "each arm stores r7 on its way in"
        );
    }
    assert_eq!(verified(&graph, &allocation), Ok(()));

    let mut unstored = allocation.clone();
    let position = unstored
        .positions
        .end_definition(graph.block(merge).predecessors[0]);
    unstored
        .moves
        .get_mut(&position)
        .expect("the arm's moves")
        .retain(|each| !matches!(each, Move::Store { register: 7, .. }));
    assert!(matches!(
        verified(&graph, &unstored),
        Err(VerifyError::EdgeDisagrees { .. })
    ));
}

/// `r14 := self. r14 ifTrue: [r15 := 5] ifFalse: [r21 := r14]. r17 :=
/// r14 new: r14. ^r17` -- r21 is dead where the arms meet: nothing
/// reads it any more.
fn a_dead_register_where_two_arms_meet() -> Snapshot {
    test_snapshot(vec![
        Instruction::LoadSelf { destination: 14 },
        Instruction::BranchIfTrue {
            register: 14,
            target: 4,
        },
        Instruction::Move {
            destination: 21,
            source: 14,
        },
        Instruction::Jump { target: 5 },
        Instruction::LoadLiteral {
            destination: 15,
            literal: Literal::SmallInteger(5),
        },
        test_send(14, 14, 17),
        Instruction::Return { register: 17 },
    ])
}

#[test]
fn a_binding_of_a_register_dead_at_a_merge_is_not_stored() {
    let snapshot = a_dead_register_where_two_arms_meet();
    assert!(
        snapshot
            .dead
            .before(5)
            .iter()
            .any(|range| range.contains(&21))
    );
    let graph = build(&snapshot);
    let stores_of_r21 = |allocation: &super::Allocation| {
        allocation
            .moves
            .values()
            .flatten()
            .filter(|each| matches!(each, Move::Store { register: 21, .. }))
            .count()
    };
    let (knowing, described) = allocate_and_describe(&graph, &Roles::of_abi(Abi::Windows64));
    assert_eq!(stores_of_r21(&knowing), 0);
    assert_eq!(verify_allocation(&graph, &knowing, &described), Ok(()));
    let (_, unknowing) = allocated(&snapshot, Abi::Windows64);
    assert_eq!(stores_of_r21(&unknowing), 1);
    assert_eq!(verified(&graph, &unknowing), Ok(()));
}

/// The places a move reads and writes, as `parallel_moves_hold` follows
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    Machine(Spot),
    Word(u16),
    Float(ns_assembler::FloatRegister),
    Raw(RawSpot),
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
            Move::Store {
                value,
                from,
                register,
            } => (
                value,
                Some(Held::Machine(Spot::Machine(from))),
                Held::Word(register),
            ),
            Move::Load {
                value,
                register,
                into,
            } => (
                value,
                Some(Held::Word(register)),
                Held::Machine(Spot::Machine(into)),
            ),
            Move::Transfer { value, from, into } => {
                (value, Some(Held::Machine(from)), Held::Machine(into))
            }
            Move::StoreRaw { value, from, slot } => (
                value,
                Some(Held::Float(from)),
                Held::Raw(RawSpot::Slot(slot)),
            ),
            Move::CopyRaw { value, from, into } => (value, Some(Held::Raw(from)), Held::Raw(into)),
            Move::StoreWordRaw { value, from, slot } => (
                value,
                Some(Held::Machine(from)),
                Held::Raw(RawSpot::Slot(slot)),
            ),
            Move::CopyWordRaw {
                value,
                register,
                slot,
            } => (
                value,
                Some(Held::Word(register)),
                Held::Raw(RawSpot::Slot(slot)),
            ),
            Move::LoadWordRaw { value, slot, into } => (
                value,
                Some(Held::Raw(RawSpot::Slot(slot))),
                Held::Machine(Spot::Machine(into)),
            ),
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

    let slot = |number| Held::Raw(RawSpot::Slot(number));
    let copy = |value, from, into| Move::CopyRaw {
        value,
        from: RawSpot::Slot(from),
        into: RawSpot::Slot(into),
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

/// An edge's moves of every kind made at once: a store reads a register
/// before a transfer overwrites it, a load writes a register only after
/// the transfer that reads it, a value bound to no register goes into
/// its raw slot before a register it was in is overwritten, and a frame
/// word goes into a raw slot only after the slot's old word went where
/// another value is asked, a cycle of slots beside it.
// spec: vm.machine.raw-area
#[test]
fn an_edge_s_moves_of_every_kind_are_made_at_once() {
    use crate::jit::optimizing::graph::ValueId;
    use ns_assembler::Register;

    let [first, second, third] = [1, 2, 3].map(Register);
    let values: Vec<ValueId> = (0..8).map(ValueId).collect();
    let slot = |number| Held::Raw(RawSpot::Slot(number));
    let copy = |value, from, into| Move::CopyRaw {
        value,
        from: RawSpot::Slot(from),
        into: RawSpot::Slot(into),
    };
    let (held, _) = parallel_moves_hold(
        vec![
            Move::CopyWordRaw {
                value: values[4],
                register: 8,
                slot: 3,
            },
            copy(values[5], 3, 4),
            copy(values[6], 5, 6),
            copy(values[7], 6, 5),
            Move::Load {
                value: values[3],
                register: 7,
                into: first,
            },
            Move::Transfer {
                value: values[0],
                from: Spot::Machine(first),
                into: Spot::Machine(second),
            },
            Move::StoreWordRaw {
                value: values[1],
                from: Spot::Machine(second),
                slot: 2,
            },
            Move::Store {
                value: values[2],
                from: third,
                register: 5,
            },
            Move::Transfer {
                value: values[2],
                from: Spot::Machine(third),
                into: Spot::Machine(Register(4)),
            },
        ],
        &[
            (Held::Machine(Spot::Machine(first)), values[0]),
            (Held::Machine(Spot::Machine(second)), values[1]),
            (Held::Machine(Spot::Machine(third)), values[2]),
            (Held::Word(7), values[3]),
            (Held::Word(8), values[4]),
            (slot(3), values[5]),
            (slot(5), values[6]),
            (slot(6), values[7]),
        ],
    );
    assert_eq!(held[&slot(3)], values[4]);
    assert_eq!(held[&slot(4)], values[5]);
    assert_eq!(held[&slot(6)], values[6]);
    assert_eq!(held[&slot(5)], values[7]);
    assert_eq!(held[&Held::Machine(Spot::Machine(first))], values[3]);
    assert_eq!(held[&Held::Machine(Spot::Machine(second))], values[0]);
    assert_eq!(held[&Held::Raw(RawSpot::Slot(2))], values[1]);
    assert_eq!(held[&Held::Word(5)], values[2]);
    assert_eq!(held[&Held::Machine(Spot::Machine(Register(4)))], values[2]);
}

#[test]
fn every_built_graph_allocates_and_verifies_on_both_abis() {
    let mut spilled = false;
    let mut points = 0;
    for snapshot in corpus_of_bodies().iter().chain(&shipped_bodies()) {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let graph = build(snapshot);
            let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
            // Knowing nothing of the leftover analysis stores more, and
            // holds as well.
            let (graph, unknowing) = allocated(snapshot, abi);
            assert_eq!(verified(&graph, &unknowing), Ok(()));
            spilled |= allocation
                .location_at
                .iter()
                .flatten()
                .any(|(_, location)| *location == Location::FrameWord);
            points += allocation.dirty_at.len();
        }
    }
    assert!(spilled, "some value is in its frame word somewhere");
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
            let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        }
    }
    assert!(loads > 0, "the library's lazy getters read their slots");
}

/// `r5 := 1. r6 := r3 new: r5. [r3 := r3 new: r5. r3 < r5] whileTrue.
/// ^r3`: every way into the loop's head, and into the merge of the
/// comparison's fast path and its fallback, brings r3 as its frame word,
/// so r3 is never reloaded on a way in nor stored back -- only the literal
/// and the comparison's result, which the branch reads, are.
fn a_loop_that_writes_a_register_only_by_a_send() -> Snapshot {
    test_snapshot(vec![
        Instruction::LoadLiteral {
            destination: 5,
            literal: Literal::SmallInteger(1),
        },
        test_send(3, 5, 6),
        // 2: the loop's head.
        test_send(3, 5, 3),
        Instruction::IntegerBinary {
            operation: IntegerOperation::Less,
            destination: 4,
            left: 3,
            right: 5,
            target: 5,
        },
        Instruction::Jump { target: 6 },
        test_send(3, 5, 4),
        Instruction::BranchIfTrue {
            register: 4,
            target: 2,
        },
        Instruction::Return { register: 3 },
    ])
}

#[test]
fn a_register_every_way_brings_as_its_frame_word_is_neither_reloaded_nor_stored() {
    let snapshot = a_loop_that_writes_a_register_only_by_a_send();
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (graph, allocation) = allocated(&snapshot, abi);
        assert_eq!(verified(&graph, &allocation), Ok(()));
        let moves = || allocation.moves.values().flatten();
        assert!(
            moves().all(|each| !matches!(each, Move::Load { register: 3, .. })),
            "no way in reloads r3"
        );
        let stored: Vec<u16> = allocation
            .dirty_at
            .iter()
            .flat_map(|point| point.stores.iter().map(|(register, _, _)| *register))
            .chain(moves().filter_map(|each| match each {
                Move::Store { register, .. } => Some(*register),
                _ => None,
            }))
            .collect();
        assert!(stored.contains(&5), "the literal is written back");
        assert!(!stored.contains(&3), "r3 is never stored: {stored:?}");
    }
}

#[test]
fn the_frame_word_rule_leaves_a_write_back_left_out_refused() {
    let snapshot = a_loop_that_writes_a_register_only_by_a_send();
    let (graph, mut allocation) = allocated(&snapshot, Abi::SystemV);
    let first = allocation
        .dirty_at
        .iter_mut()
        .find(|point| !point.stores.is_empty())
        .expect("the literal's write-back");
    first.stores.retain(|(register, _, _)| *register != 5);
    assert_eq!(
        verified(&graph, &allocation),
        Err(VerifyError::NotWrittenBack {
            register: 5,
            program_counter: 1
        })
    );
}

/// `t := r1. r1 := 0. <nine literals>. r12 := r1. r1 := t. <branch>.
/// ^r1`: under the pressure of the literals the `0` is spilled into r1's
/// frame word, and r1 is then bound again to the read of its frame word
/// made before; where the branch's ways meet, both bring that read, which
/// no longer is what the frame word holds.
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
    test_snapshot(instructions)
}

#[test]
fn a_register_bound_again_to_its_earlier_read_is_written_back() {
    let snapshot = a_register_bound_again_to_its_earlier_read();
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let (graph, allocation) = allocated(&snapshot, abi);
        assert_eq!(verified(&graph, &allocation), Ok(()), "{abi:?}");
    }
}

/// `r14 := 1. r15 := self. r16 := r14 + r14. ^r16`, the sum's fallback
/// never run: the trap owes the frame both bindings the code holds dirty
/// there, on its cold path alone.
#[test]
fn a_trap_writes_back_every_dirty_binding() {
    for mut snapshot in corpus_of_bodies().into_iter().chain(shipped_bodies()) {
        unrun_every_site(&mut snapshot);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let graph = build(&snapshot);
            let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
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
    let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(Abi::host()));
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let traps: Vec<&super::DirtyPoint> = allocation
        .dirty_at
        .iter()
        .filter(|point| matches!(point.kind, PointKind::Trap { node: Some(_) }))
        .collect();
    assert_eq!(traps.len(), 1);
    let mut stored: Vec<u16> = traps[0]
        .stores
        .iter()
        .map(|(register, _, _)| *register)
        .collect();
    stored.sort_unstable();
    assert_eq!(stored, vec![14, 15]);
    let point = described
        .points
        .iter()
        .zip(&allocation.dirty_at)
        .find(|(_, dirty)| matches!(dirty.kind, PointKind::Trap { .. }))
        .map(|(point, _)| point)
        .expect("the trap is described");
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
        let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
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
                .all(|(_, location)| *location == Location::FrameWord)
        );
    }
}

/// Every graph the inlining corpus's trees plan, speculating and not,
/// allocates and verifies on every ABI: every scope's registers, its
/// receiver and current class among them, written back at every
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
                    &crate::jit::optimizing::liveness::intervals_knowing(&graph, &order),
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
        let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        let polls: Vec<_> = allocation
            .dirty_at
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
                &crate::jit::optimizing::liveness::intervals_knowing(&graph, &order),
                &Roles::of_abi(abi),
            );
            let described = metadata(&graph, &allocation);
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        }
    }
}

/// `r21 := self new: 0. r14 := r21.` then a counting loop over `r14`
/// whose fallbacks never ran, the send's result held in `r21`, a scratch
/// register the frame needs no more at the loop's head: the head
/// keeps `r21` bound clean to the send's result, a value no code past the
/// head reads.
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
/// head's clean binding of it asks for nothing, since no one reads the value it
/// names from there on.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_head_s_entry_leaves_a_dead_register_as_it_stands() {
    use crate::jit::optimizing::metadata::verify_head_entry_with;

    let snapshot = a_send_result_kept_in_a_dead_register();
    let (graph, allocation) = allocated(&snapshot, Abi::Windows64);
    let head = graph.loop_heads().next().expect("the body loops");
    let entry = allocation.entries[head.index()]
        .as_ref()
        .expect("the head is in the order");
    let kept = entry.bindings[21];
    assert!(kept.clean && kept.value.is_some(), "{kept:?}");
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
            .all(|restore| Some(restore.value) != kept.value),
        "{brought:?}"
    );
}

/// What a loop head's entry brings is held to what the head takes: a value left
/// out, one read from another's word and one brought to another place are each
/// refused.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_head_s_entry_that_brings_a_value_wrong_is_refused() {
    use crate::jit::optimizing::metadata::{
        HeadPlace, HeadRestore, HeadSource, verify_head_entry_with,
    };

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
    refused(|restores| restores[0].place = HeadPlace::Words);
}

/// An inlined scope's current class, which its frame node's template
/// reads, is written back at that node: left out, the allocation is
/// refused, although the word is the exit's to write at every other point.
#[test]
fn a_frame_node_s_current_class_left_unwritten_is_refused() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::build::inlining_tests::a_callee_with_a_frame_node;
    use crate::jit::optimizing::graph::{HeaderBinding, ScopeId};
    use crate::jit::optimizing::plan::plan;

    let tree = a_callee_with_a_frame_node();
    let plan = plan(&tree, Speculation::Traps);
    let graph = build_inlined(&tree, &plan, Speculation::Traps);
    let order = block_order(&graph);
    let mut allocation = allocate(
        &graph,
        &crate::jit::optimizing::liveness::intervals_knowing(&graph, &order),
        &Roles::of_abi(Abi::Windows64),
    );
    let described = metadata(&graph, &allocation);
    assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
    let class = graph
        .scope(ScopeId(1))
        .header_register(HeaderBinding::CurrentClass);
    let point = allocation
        .dirty_at
        .iter_mut()
        .find(|point| {
            matches!(point.kind, PointKind::Frame { .. })
                && graph.block(point.block).scope == ScopeId(1)
        })
        .expect("the callee's frame node");
    let before = point.stores.len();
    point.stores.retain(|(register, _, _)| *register != class);
    assert!(point.stores.len() < before, "the class is stored there");
    assert!(matches!(
        verify_allocation(&graph, &allocation, &described),
        Err(VerifyError::NotWrittenBack { register, .. }) if register == class
    ));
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
            &crate::jit::optimizing::liveness::intervals_knowing(graph, &order),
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
                Location::FrameWord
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
                &crate::jit::optimizing::liveness::intervals_knowing(&graph, &order),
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
/// innermost loop goes on with, lie in one raw slot, so that no way into a head
/// copies a word from slot to slot.
// spec: vm.machine.float-shadow
// spec: vm.machine.raw-area
#[test]
fn a_cached_word_keeps_its_raw_slot_through_a_nest_of_loops() {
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
        let (allocation, described) = allocate_and_describe(&graph, &Roles::of_abi(abi));
        assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
        let copies = (allocation.moves.values().flatten())
            .filter(|each| matches!(each, Move::CopyRaw { .. }))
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

/// A cached word that is a register's value too, at a merge every machine
/// register is taken at: it enters in its raw slot, and a way that holds its
/// input in a frame word alone copies the word there, whatever the count of
/// values beside it and the convention's registers. The replay refuses the
/// allocation without that copy, and one that reads another frame word.
// spec: vm.machine.float-shadow
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn a_frame_word_goes_into_a_cached_word_s_raw_slot_at_a_merge() {
    let conventions = [Abi::Windows64, Abi::SystemV, Abi::Aapcs64];
    let mut copied = [0; 3];
    for count in 0..=20 {
        let graph = a_float_at_a_merge_beside(count);
        for (abi, copied) in conventions.into_iter().zip(&mut copied) {
            let roles = Roles::of_abi(abi);
            let (allocation, described) = allocate_and_describe(&graph, &roles);
            assert_eq!(
                verify_allocation(&graph, &allocation, &described),
                Ok(()),
                "{count} values under {abi:?}"
            );
            let places: Vec<(u32, usize)> = (allocation.moves.iter())
                .flat_map(|(position, moves)| {
                    (0..moves.len())
                        .filter(|index| matches!(moves[*index], Move::CopyWordRaw { .. }))
                        .map(|index| (*position, index))
                })
                .collect();
            for (position, index) in places {
                *copied += 1;
                let mut without = allocation.clone();
                let moves = without.moves.get_mut(&position).expect("the way's moves");
                moves.remove(index);
                assert!(verify_allocation(&graph, &without, &described).is_err());
                let mut elsewhere = allocation.clone();
                let moves = elsewhere.moves.get_mut(&position).expect("the way's moves");
                let Move::CopyWordRaw { register, .. } = &mut moves[index] else {
                    unreachable!("the copy found above");
                };
                *register += 1;
                assert!(matches!(
                    verify_allocation(&graph, &elsewhere, &described),
                    Err(VerifyError::StaleFrameWord { .. })
                ));
            }
        }
    }
    assert!(
        copied.iter().all(|count| *count > 0),
        "each convention runs out of registers: {copied:?}"
    );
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
            let (allocation, described) = allocate_and_describe(&graph, &roles);
            assert_eq!(verify_allocation(&graph, &allocation, &described), Ok(()));
            if graph.holds_float64() {
                assert_eq!(allocation.float_allocatable, roles.float_allocatable);
                with += 1;
                continue;
            }
            assert!(allocation.float_allocatable.is_empty());
            assert_eq!(allocation.raw_slots, 0);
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
    let lives =
        crate::jit::optimizing::liveness::intervals_knowing(&graph, &allocation.positions.order);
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
            public add: value = ( last:: value. ^self )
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
    ", last = count - 1};
    let tree = crate::jit::optimizing::tree_of_run(&source, "run:turns:");
    build_represented(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps)
}

/// A value finds its raw slot, and an edge the order of its moves, without a
/// look at the values beside it, and a node looks at the values that die at
/// it alone: twice the values live across the sends take twice the steps, and
/// so do twice the sends.
// spec: vm.machine.raw-area
#[test]
fn a_raw_slot_is_found_without_a_look_at_every_live_value() {
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let taken = |count: usize, sends: usize| {
            let graph = floats_across_sends(count, sends);
            let order = block_order(&graph);
            let intervals = crate::jit::optimizing::liveness::intervals_knowing(&graph, &order);
            STEPS.set(0);
            let allocation = allocate(&graph, &intervals, &Roles::of_abi(abi));
            assert!(usize::from(allocation.raw_slots) >= count);
            STEPS.get()
        };
        for (few, many) in [
            (taken(20, 2), taken(40, 2)),
            (taken(40, 2), taken(80, 2)),
            (taken(10, 40), taken(10, 80)),
        ] {
            assert!(few > 0, "the steps are counted");
            assert!(
                many <= 2 * few + few / 2,
                "{many} steps for twice the size of {few} under {abi:?}"
            );
        }
    }
}

/// A slot is a value's over its ranges alone: another value takes it over a
/// hole between them, one whose ranges reach into the next takes another
/// slot, and one asked for is taken before a lower one.
// spec: vm.machine.raw-area
#[test]
fn a_slot_is_shared_over_the_holes_of_a_value() {
    let mut slots = SlotPool::default();
    assert_eq!(slots.take(0, &[(0, 10), (30, 40)], &[]), 0);
    assert_eq!(slots.take(10, &[(10, 30)], &[]), 0, "the hole is free");
    assert_eq!(slots.take(12, &[(2, 6), (12, 20)], &[]), 1);
    assert_eq!(slots.take(20, &[(20, 35)], &[]), 1);
    assert_eq!(slots.take(40, &[(40, 50)], &[1]), 1, "the one asked for");
    assert_eq!(slots.take(40, &[(40, 50)], &[1]), 0, "taken a moment ago");
    assert_eq!(slots.count(), 2);

    let mut slots = SlotPool::default();
    slots.take(0, &[(0, 10), (20, 40)], &[]);
    let reaching = slots.take(10, &[(10, 21)], &[]);
    assert_eq!(reaching, 1, "its range reaches into the first value's next");
}
