//! The representations pass (`docs/design/execution.md`, "The optimizing
//! JIT", "Numbers", decisions 1 to 3): which values of a built graph are
//! held as the raw bits of a double (`Representation::Float64`) rather
//! than as tagged words, and the conversions between the two.
//!
//! A `Float64` comes from a float operation that answers a `Float` or a
//! `Float` constant; a phi is one where every input is, a loop's phi found
//! optimistically and refuted as `Graph::find_phi_kinds` finds kinds, but
//! for the input it takes from before the loop, which a checked conversion
//! on that edge makes a `Float64` (`Node::TaggedToFloat`), so that a loop
//! over floats tags nothing and speculates once, at its entry. A type-case
//! on a `Float64` goes to its `Float` arm, since the value's class is
//! `Float`. Every other use that needs a tagged word -- a send, a store, a
//! return, an integer operation -- converts the value once
//! (`Node::FloatToTagged`), the conversion reused wherever it dominates a
//! later use, as Maglev's `GetTaggedValue` caches its own
//! (`maglev/maglev-reducer-inl.h:1474-1574`). A binding (`Node::Copy`) and
//! a float operation's operand take either representation: a binding
//! emits nothing, and a float operation checks and decodes a tagged
//! operand itself.

use std::collections::HashMap;

use crate::heap::Immediate;

use super::Speculation;
use super::graph::{
    Block, BlockId, End, Graph, Node, Place, Representation, ValueDefinition, ValueId, ValueKind,
};
use super::liveness::block_order;
use super::verify::{SegmentDominators, immediate_dominators};

/// Chooses every value's representation in `graph`, built and not yet
/// allocated: it marks each float operation that answers a `Float` and
/// each `SmallFloat64` constant -- which it makes a `Node::FloatConstant`
/// -- `Float64`; finds the phis' representations; folds each type-case on
/// a `Float64` to its `Float` arm; converts a loop phi's input from before
/// the loop on its edge; and converts a `Float64` before every use that
/// needs a tagged word. Under `Speculation::None`, for a copy that can
/// never trap, no loop entry is converted: such a phi stays tagged.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "emission does not read representations yet, so only the tests run the pass"
    )
)]
pub(crate) fn choose_representations(graph: &mut Graph, speculation: Speculation) {
    represent_floats(graph);
    loop {
        choose_phi_representations(graph, speculation);
        // A fold drops the ways into the arms it leaves, whose inputs may
        // have kept a phi tagged.
        if !fold_float_type_cases(graph) {
            break;
        }
    }
    convert_loop_entries(graph);
    place_values(graph);
    tag_float_uses(graph);
    place_values(graph);
    graph.representations_chosen = true;
}

/// Marks the values float operations and `Float` constants define
/// `Float64`, each `SmallFloat64` constant made a `Node::FloatConstant`.
fn represent_floats(graph: &mut Graph) {
    let mut floats = Vec::new();
    for block in &mut graph.blocks {
        for node in &mut block.nodes {
            match node {
                Node::Constant { value, word } => {
                    if let Some(bits) = Immediate::small_float_bits(*word) {
                        let value = *value;
                        *node = Node::FloatConstant { value, bits };
                        floats.push(value);
                    }
                }
                Node::FloatOperation {
                    operation, value, ..
                } if operation.answers_float() => floats.push(*value),
                Node::FloatConstant { value, .. } => floats.push(*value),
                _ => {}
            }
        }
    }
    for value in floats {
        graph.values[value.index()].representation = Representation::Float64;
    }
}

/// Which blocks block 0 reaches.
fn reachable_blocks(graph: &Graph) -> Vec<bool> {
    immediate_dominators(&successors_of(graph))
        .into_iter()
        .map(|dominator| dominator.is_some())
        .collect()
}

fn successors_of(graph: &Graph) -> Vec<Vec<usize>> {
    graph
        .blocks
        .iter()
        .map(|block| block.successors().into_iter().map(BlockId::index).collect())
        .collect()
}

/// Whether `input`, the input of a phi of the loop head `head` from
/// `predecessor`, is one the edge into the loop converts: a way in from
/// before the loop -- a back edge leads to a block at or before its own
/// -- bringing a value that may be a `Float`. A value known to be a
/// `SmallInteger` or a Boolean would trap at every entry, so its phi
/// stays tagged, and an eliminated block is no value machine code reads.
/// None under `Speculation::None`, whose copy has no trap.
fn converted_at_entry(
    graph: &Graph,
    speculation: Speculation,
    head: usize,
    predecessor: BlockId,
    input: ValueId,
) -> bool {
    speculation == Speculation::Traps
        && graph.blocks[head].loop_head
        && predecessor.index() < head
        && graph.kind(input) == ValueKind::Unknown
        && !matches!(
            graph.defining_node(input),
            Some(Node::EliminatedBlock { .. })
        )
}

/// Each reachable phi's representation: `Float64` where every input is
/// one or, for a loop's phi, is converted on its edge into the loop
/// (`converted_at_entry`), found optimistically -- every phi assumed a
/// `Float64`, refuted by any other input -- and then only where some
/// float operation, constant or conversion reaches it through `Float64`
/// inputs, so that a loop phi whose back edge brings only the phi itself
/// converts nothing on speculation alone.
fn choose_phi_representations(graph: &mut Graph, speculation: Speculation) {
    let reachable = reachable_blocks(graph);
    let mut phis = Vec::new();
    for (index, block) in graph.blocks.iter().enumerate() {
        if reachable[index] {
            phis.extend((0..block.phis.len()).map(|position| (index, position)));
        }
    }
    let phi_values: Vec<(usize, ValueId)> = graph
        .blocks
        .iter()
        .enumerate()
        .flat_map(|(index, block)| block.phis.iter().map(move |phi| (index, phi.value)))
        .collect();
    for (index, value) in phi_values {
        graph.values[value.index()].representation = if reachable[index] {
            Representation::Float64
        } else {
            Representation::Tagged
        };
    }
    loop {
        let mut changed = true;
        while changed {
            changed = false;
            let mut refuted = Vec::new();
            for &(index, position) in &phis {
                let block = &graph.blocks[index];
                let phi = &block.phis[position];
                if !graph.is_float(phi.value) {
                    continue;
                }
                let refutes =
                    phi.inputs
                        .iter()
                        .zip(&block.predecessors)
                        .any(|(input, predecessor)| {
                            !graph.is_float(*input)
                                && !converted_at_entry(
                                    graph,
                                    speculation,
                                    index,
                                    *predecessor,
                                    *input,
                                )
                        });
                if refutes {
                    refuted.push(phi.value);
                }
            }
            for value in refuted {
                graph.values[value.index()].representation = Representation::Tagged;
                changed = true;
            }
        }
        // Grounded: reached from a node's `Float64` through `Float64`
        // inputs.
        let mut grounded = vec![false; graph.values.len()];
        let mut changed = true;
        while changed {
            changed = false;
            for &(index, position) in &phis {
                let phi = &graph.blocks[index].phis[position];
                if !graph.is_float(phi.value) || grounded[phi.value.index()] {
                    continue;
                }
                let grounds = phi.inputs.iter().any(|input| {
                    graph.is_float(*input)
                        && (matches!(graph.values[input.index()].place, Place::Node(_))
                            || grounded[input.index()])
                });
                if grounds {
                    grounded[phi.value.index()] = true;
                    changed = true;
                }
            }
        }
        let ungrounded: Vec<ValueId> = phis
            .iter()
            .map(|&(index, position)| graph.blocks[index].phis[position].value)
            .filter(|value| graph.is_float(*value) && !grounded[value.index()])
            .collect();
        if ungrounded.is_empty() {
            return;
        }
        for value in ungrounded {
            graph.values[value.index()].representation = Representation::Tagged;
        }
    }
}

/// Folds every reachable type-case whose receiver is a `Float64` to the
/// arm a `Float`'s guard selects (`Graph::float_guard`), or to its
/// fall-through where it has none, or to the trap it takes for any other
/// receiver where it has neither; the ways into the arms left are dropped,
/// and with them every way from a block no longer reached. Answers whether
/// it folded any.
fn fold_float_type_cases(graph: &mut Graph) -> bool {
    let reachable = reachable_blocks(graph);
    let mut folded = false;
    for index in 0..graph.blocks.len() {
        if !reachable[index] {
            continue;
        }
        let block = &graph.blocks[index];
        let End::TypeCase {
            program_counter,
            scope,
            receiver,
            arms,
            fall_through,
            site,
        } = &block.end
        else {
            continue;
        };
        if !graph.is_float(*receiver) {
            continue;
        }
        let target = graph
            .float_guard
            .and_then(|guard| {
                arms.iter()
                    .find(|(arm_guard, _)| *arm_guard == guard)
                    .map(|(_, arm)| *arm)
            })
            .or(*fall_through);
        let end = match target {
            // An arm is laid out after its type-case: a jump back would be
            // a back edge, which polls.
            Some(target) if target.index() > index => End::Jump(target),
            Some(_) => continue,
            // A trap runs the send of the block's own scope again.
            None if *scope == block.scope => End::Trap {
                program_counter: *program_counter,
                site: *site,
            },
            None => continue,
        };
        let before = block.successors();
        graph.blocks[index].end = end;
        let after = graph.blocks[index].successors();
        for successor in before {
            if !after.contains(&successor) {
                remove_predecessor(graph, successor, BlockId::of_index(index));
            }
        }
        folded = true;
    }
    if folded {
        remove_unreachable_blocks(graph);
    }
    folded
}

/// Removes every block block 0 no longer reaches, and its ways into the
/// blocks it reaches, so that no later pass meets a block that never runs
/// -- the copy's dependencies would name the guards of its type-cases and
/// the scopes of its instructions -- and renumbers the rest in their
/// order, so that a back edge stays one; a head whose back edges were all
/// removed heads no loop. The values the removed blocks defined stay in the
/// value table, read by nothing, their block `BlockId::REMOVED`, so that a
/// lookup of one fails and `verify` refuses a use of one.
fn remove_unreachable_blocks(graph: &mut Graph) {
    let reachable = reachable_blocks(graph);
    for (block, _) in graph
        .blocks
        .iter()
        .zip(&reachable)
        .filter(|(_, reached)| !**reached)
    {
        let defined = block
            .phis
            .iter()
            .map(|phi| phi.value)
            .chain(block.nodes.iter().filter_map(Node::defined));
        for value in defined {
            graph.values[value.index()].block = BlockId::REMOVED;
        }
    }
    for index in 0..graph.blocks.len() {
        if !reachable[index] {
            continue;
        }
        let unreached: Vec<BlockId> = graph.blocks[index]
            .predecessors
            .iter()
            .filter(|predecessor| !reachable[predecessor.index()])
            .copied()
            .collect();
        for predecessor in unreached {
            remove_predecessor(graph, BlockId::of_index(index), predecessor);
        }
    }
    let mut renumbered = Vec::with_capacity(graph.blocks.len());
    let mut next = 0;
    for reached in &reachable {
        renumbered.push(next);
        if *reached {
            next += 1;
        }
    }
    let renumber = |block: &mut BlockId| *block = BlockId::of_index(renumbered[block.index()]);
    let blocks = std::mem::take(&mut graph.blocks);
    graph.blocks = blocks
        .into_iter()
        .zip(&reachable)
        .filter(|(_, reached)| **reached)
        .map(|(mut block, _)| {
            for target in block.end.targets_mut() {
                renumber(target);
            }
            for node in &mut block.nodes {
                if let Node::IntegerBinary {
                    fallback: Some(fallback),
                    ..
                } = node
                {
                    renumber(fallback);
                }
            }
            for predecessor in &mut block.predecessors {
                renumber(predecessor);
            }
            block
        })
        .collect();
    for (index, block) in graph.blocks.iter_mut().enumerate() {
        block.loop_head = block
            .predecessors
            .iter()
            .any(|predecessor| predecessor.index() >= index);
    }
    place_values(graph);
}

/// Drops `predecessor` from `block`'s ways in, and each phi's input from
/// it.
fn remove_predecessor(graph: &mut Graph, block: BlockId, predecessor: BlockId) {
    let block = &mut graph.blocks[block.index()];
    debug_assert!(
        block
            .predecessors
            .iter()
            .filter(|each| **each == predecessor)
            .count()
            <= 1,
        "internal: a block lists each way in once (`Block::predecessors`), as `verify` holds it"
    );
    if let Some(position) = block
        .predecessors
        .iter()
        .position(|each| *each == predecessor)
    {
        block.predecessors.remove(position);
        for phi in &mut block.phis {
            phi.inputs.remove(position);
        }
    }
}

/// A new value, its definition placed by `place_values` once its node
/// lies in its block.
fn new_value(graph: &mut Graph, representation: Representation) -> ValueId {
    let value =
        ValueId(u32::try_from(graph.values.len()).expect("internal: a value id fits a u32"));
    graph.values.push(ValueDefinition {
        block: BlockId(0),
        place: Place::Node(0),
        kind: ValueKind::Unknown,
        representation,
    });
    value
}

/// Records where each phi and node defines its value, after nodes and
/// blocks were inserted.
fn place_values(graph: &mut Graph) {
    for (index, block) in graph.blocks.iter().enumerate() {
        let block_id = BlockId::of_index(index);
        for (position, phi) in block.phis.iter().enumerate() {
            let definition = &mut graph.values[phi.value.index()];
            definition.block = block_id;
            definition.place = Place::Phi(position);
        }
        for (position, node) in block.nodes.iter().enumerate() {
            if let Some(value) = node.defined() {
                let definition = &mut graph.values[value.index()];
                definition.block = block_id;
                definition.place = Place::Node(position);
            }
        }
    }
}

/// Converts, on each way into a loop from before it, every input a
/// `Float64` phi of the loop's head takes tagged (`converted_at_entry`):
/// a `Node::TaggedToFloat` trapping at the head's first instruction for
/// anything but a `Float`, at the end of the way's block where that block
/// belongs to the head's scope and ends in a jump to the head alone, so
/// that the trap's program counter is its own scope's and the block's
/// steps are done; otherwise in a block of its own on
/// the edge, laid out right before the head, so that its jump to the head
/// is no back edge.
fn convert_loop_entries(graph: &mut Graph) {
    let reachable = reachable_blocks(graph);
    let heads: Vec<usize> = (0..graph.blocks.len())
        .filter(|index| reachable[*index] && graph.blocks[*index].loop_head)
        .collect();
    // From the last head back, so that the blocks a split inserts move
    // only heads already converted.
    for &head in heads.iter().rev() {
        let head_id = BlockId::of_index(head);
        let mut splits: Vec<(usize, BlockId, Vec<Node>)> = Vec::new();
        let predecessors = graph.blocks[head].predecessors.clone();
        for (position, predecessor) in predecessors.iter().enumerate() {
            if predecessor.index() >= head {
                continue;
            }
            let conversions: Vec<(usize, ValueId)> = graph.blocks[head]
                .phis
                .iter()
                .enumerate()
                .filter(|(_, phi)| {
                    graph.is_float(phi.value) && !graph.is_float(phi.inputs[position])
                })
                .map(|(index, phi)| (index, phi.inputs[position]))
                .collect();
            if conversions.is_empty() {
                continue;
            }
            let program_counter = graph.blocks[head].program_counter;
            let mut nodes = Vec::with_capacity(conversions.len());
            for (phi_index, input) in conversions {
                let value = new_value(graph, Representation::Float64);
                graph.blocks[head].phis[phi_index].inputs[position] = value;
                nodes.push(Node::TaggedToFloat {
                    program_counter,
                    value,
                    input,
                });
            }
            // In place only where the way's block ends in a jump to the
            // head alone -- a jump step, or the fall past a step that is
            // done -- so that an exit there runs the head's first
            // instruction with nothing of the block left undone: a lazy
            // slot's return or a fast path's fallback to the head would
            // leave before the conversion, or run on past a test not made.
            let source = &graph.blocks[predecessor.index()];
            if source.scope == graph.blocks[head].scope
                && source.end == End::Jump(head_id)
                && source.nodes.iter().all(|node| node.fallback().is_none())
            {
                graph.blocks[predecessor.index()].nodes.extend(nodes);
            } else {
                splits.push((position, *predecessor, nodes));
            }
        }
        if splits.is_empty() {
            continue;
        }
        let count = splits.len();
        shift_blocks(graph, head, count);
        let moved_head = BlockId::of_index(head + count);
        let (scope, program_counter, taint_point) = {
            let block = &graph.blocks[head];
            (block.scope, block.program_counter, block.taint_point)
        };
        let mut inserted = Vec::with_capacity(count);
        for (offset, (position, predecessor, nodes)) in splits.into_iter().enumerate() {
            let split = BlockId::of_index(head + offset);
            retarget(&mut graph.blocks[predecessor.index()], moved_head, split);
            inserted.push((position, split));
            graph.blocks.insert(
                head + offset,
                Block {
                    scope,
                    program_counter,
                    taint_point,
                    phis: Vec::new(),
                    nodes,
                    end: End::Jump(moved_head),
                    predecessors: vec![predecessor],
                    loop_head: false,
                    step_starts: Vec::new(),
                    end_is_step: false,
                },
            );
        }
        for (position, split) in inserted {
            graph.blocks[moved_head.index()].predecessors[position] = split;
        }
    }
}

/// Moves every block from `from` on `count` places later in every edge
/// and every list of ways in, before `count` blocks are inserted at
/// `from`.
fn shift_blocks(graph: &mut Graph, from: usize, count: usize) {
    let shifted = |block: &mut BlockId| {
        if block.index() >= from {
            *block = BlockId::of_index(block.index() + count);
        }
    };
    for block in &mut graph.blocks {
        for target in block.end.targets_mut() {
            shifted(target);
        }
        for node in &mut block.nodes {
            if let Node::IntegerBinary {
                fallback: Some(fallback),
                ..
            } = node
            {
                shifted(fallback);
            }
        }
        for predecessor in &mut block.predecessors {
            shifted(predecessor);
        }
    }
}

/// Makes every edge of `block` to `from` an edge to `to`.
fn retarget(block: &mut Block, from: BlockId, into: BlockId) {
    for target in block.end.targets_mut() {
        if *target == from {
            *target = into;
        }
    }
    for node in &mut block.nodes {
        if let Node::IntegerBinary {
            fallback: Some(fallback),
            ..
        } = node
            && *fallback == from
        {
            *fallback = into;
        }
    }
}

/// The conversions made so far: for each `Float64` value, its tagged
/// values, each with the block that defines it and the segment of that
/// block it lies in (`SegmentDominators`), by the positions the block had
/// before this pass.
struct Conversions {
    made: HashMap<ValueId, Vec<(usize, usize, ValueId)>>,
    /// The bits of each `Float` constant, whose tagged word is a constant
    /// too.
    constants: HashMap<ValueId, u64>,
    /// The graph's segments before this pass, which inserts nodes but
    /// neither cuts nor joins a block.
    segments: SegmentDominators,
}

/// A conversion one block makes: placed before its old node `before`
/// (past every node for the block's length), defining `value` of `float`.
struct Planned {
    before: usize,
    node: Node,
}

/// Where an exit at a point of `block` runs on, and where a conversion
/// for a use there goes: the step the point lies in -- the instruction
/// its leftover analysis holds before, which the step has not done yet,
/// and the step's first node, before which the conversion is placed so
/// that no part of the step is done when its exit is taken
/// (`Block::step_starts`). A block made by hand or by a pass is one step,
/// its first instruction's, beginning at its first node.
///
/// No point lies before a block's first step of its own scope but in an
/// inlined scope's entry, whose taint point is its sender's send: no
/// instruction of the block's scope runs there, its frame not laid yet.
/// Nothing the entry lowers -- frame reads, constants, its bindings, which
/// take a `Float64` as it is, and the overlay -- takes a value tagged, so
/// no conversion is ever placed there.
fn step_at(block: &Block, position: usize) -> (usize, u32) {
    if let Some(found) = block
        .step_starts
        .iter()
        .rev()
        .find(|(start, _)| *start <= position)
    {
        return *found;
    }
    assert!(
        block.step_starts.is_empty() && block.taint_point.0 == block.scope,
        "internal: no conversion is placed in an inlined scope's entry, before its frame is laid"
    );
    (0, block.program_counter)
}

/// Where an exit at the end of `block` runs on, for a way out to
/// `successor`, and where a conversion for it goes: the end's own step
/// where the end is a step's -- a jump, a branch, a return, a type-case,
/// none of which has done anything before control leaves -- and
/// otherwise, past every node, the next instruction, the successor's
/// first in the block's scope: the step the block ends with is done.
///
/// A block of no step of its own -- an inlined scope's entry alone, an
/// edge block, a block made by a pass -- falls into its successor in its
/// own scope, whose first instruction runs with the block's nodes done.
fn exit_at_end(graph: &Graph, block: &Block, successor: Option<BlockId>) -> (usize, u32) {
    let length = block.nodes.len();
    if block.end_is_step {
        return step_at(block, length);
    }
    match successor.map(|successor| graph.block(successor).taint_point) {
        Some((scope, program_counter)) if scope == block.scope => (length, program_counter),
        // A block falls into another scope's only where an inlined scope
        // returns: its last step is the return, which has done nothing
        // before control leaves.
        _ => step_at(block, length),
    }
}

/// Converts every `Float64` a use needs tagged: an operand of any node
/// but a float operation, a binding or a conversion; a frame node's read,
/// its register bound to the tagged value for the write-back before it; an
/// end's operand, a return's register bound likewise; and an input of a
/// tagged phi, converted where its way leaves the predecessor. Each
/// conversion is made at the start of its use's step (`step_at`) -- or
/// past the value's definition, where the step defines it -- whose
/// instruction its eden-full exit runs again, never one already done; and
/// it is reused by every later use it dominates, the blocks walked so that
/// a block's dominators come first -- in another block only where its
/// segment dominates the use's (`SegmentDominators`): a conversion past a
/// fast path is not made on the way its fallback leaves by.
fn tag_float_uses(graph: &mut Graph) {
    let order = block_order(graph);
    let mut conversions = Conversions {
        made: HashMap::new(),
        constants: graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter_map(|node| match node {
                Node::FloatConstant { value, bits } => Some((*value, *bits)),
                _ => None,
            })
            .collect(),
        segments: SegmentDominators::of_graph(graph),
    };
    for block_id in order {
        let index = block_id.index();
        let block = graph.block(block_id).clone();
        let length = block.nodes.len();
        let mut planned: Vec<Planned> = Vec::new();
        // The conversions of this block so far, by value: where each goes.
        let mut here: HashMap<ValueId, (usize, ValueId)> = HashMap::new();
        // The tagged value for a use of `float` read before the old node
        // at `reading` -- past every node, for the block's length -- whose
        // step begins at `start` and runs `program_counter` again.
        let mut tagged = |graph: &mut Graph,
                          planned: &mut Vec<Planned>,
                          float: ValueId,
                          reading: usize,
                          (start, program_counter): (usize, u32)|
         -> ValueId {
            if let Some(&(_, value)) = here.get(&float) {
                return value;
            }
            let read_in = conversions.segments.read_at(index, reading);
            if let Some(list) = conversions.made.get(&float)
                && let Some(&(_, _, value)) = list.iter().rev().find(|(defining, segment, _)| {
                    *defining != index && conversions.segments.dominates(*segment, read_in)
                })
            {
                return value;
            }
            let definition = graph.values[float.index()];
            let before = match definition.place {
                Place::Node(defined) if definition.block == block_id => start.max(defined + 1),
                Place::Node(_) | Place::Phi(_) => start,
            };
            let value = new_value(graph, Representation::Tagged);
            let node = match conversions.constants.get(&float) {
                Some(bits) => Node::Constant {
                    value,
                    word: Immediate::small_float(f64::from_bits(*bits))
                        .expect("internal: a Float constant is a SmallFloat64's")
                        .bits(),
                },
                None => Node::FloatToTagged {
                    program_counter,
                    value,
                    input: float,
                },
            };
            planned.push(Planned { before, node });
            here.insert(float, (before, value));
            let segment = conversions.segments.read_at(index, before);
            conversions
                .made
                .entry(float)
                .or_default()
                .push((index, segment, value));
            value
        };
        // The ways out, where each leaves: an integer fast path's fallback
        // before the fast path, every other past the nodes.
        let ends = block.end.successors();
        let mut exits: Vec<(usize, BlockId)> = block
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(position, node)| Some((position, node.fallback()?)))
            .filter(|(_, fallback)| !ends.contains(fallback))
            .collect();
        exits.extend(ends.iter().map(|successor| (length, *successor)));
        let mut nodes = block.nodes.clone();
        // The registers each frame node's reads bind to their tagging.
        let mut rebound: Vec<(usize, u16, ValueId)> = Vec::new();
        for position in 0..=length {
            for &(_, successor) in exits.iter().filter(|(leaving, _)| *leaving == position) {
                let entered = graph.block(successor);
                debug_assert!(
                    entered
                        .predecessors
                        .iter()
                        .filter(|predecessor| **predecessor == block_id)
                        .count()
                        <= 1,
                    "internal: a block lists each way in once (`Block::predecessors`)"
                );
                let Some(way) = entered
                    .predecessors
                    .iter()
                    .position(|predecessor| *predecessor == block_id)
                else {
                    continue;
                };
                let inputs: Vec<(usize, ValueId)> = entered
                    .phis
                    .iter()
                    .enumerate()
                    .filter(|(_, phi)| {
                        !graph.is_float(phi.value) && graph.is_float(phi.inputs[way])
                    })
                    .map(|(phi_index, phi)| (phi_index, phi.inputs[way]))
                    .collect();
                // The step whose instruction an exit on the way runs again.
                let step = if position == length {
                    exit_at_end(graph, &block, Some(successor))
                } else {
                    step_at(&block, position)
                };
                for (phi_index, input) in inputs {
                    let value = tagged(graph, &mut planned, input, position, step);
                    graph.blocks[successor.index()].phis[phi_index].inputs[way] = value;
                }
            }
            let Some(node) = nodes.get_mut(position) else {
                break;
            };
            match node {
                Node::FloatOperation { .. } | Node::Copy { .. } | Node::FloatToTagged { .. } => {}
                Node::Frame { reads, .. } => {
                    for (register, value) in reads.iter_mut() {
                        if graph.is_float(*value) {
                            let step = step_at(&block, position);
                            *value = tagged(graph, &mut planned, *value, position, step);
                            rebound.push((position, *register, *value));
                        }
                    }
                }
                other => {
                    for operand in other.uses_mut() {
                        if graph.is_float(*operand) {
                            let step = step_at(&block, position);
                            *operand = tagged(graph, &mut planned, *operand, position, step);
                        }
                    }
                }
            }
        }
        let mut end = block.end.clone();
        let mut returned = None;
        if let Some(operand) = end.uses_mut()
            && graph.is_float(*operand)
        {
            *operand = tagged(
                graph,
                &mut planned,
                *operand,
                length,
                exit_at_end(graph, &block, None),
            );
            if let End::Return { value, register } = &end {
                returned = Some((*register, *value));
            }
        }
        // The nodes with the conversions before the old nodes they were
        // placed at, each frame node's bindings right before it, and the
        // steps' starts moved with them.
        let mut laid = Vec::with_capacity(length + planned.len());
        let mut moved = vec![0; length + 1];
        for (position, slot) in moved.iter_mut().enumerate() {
            *slot = laid.len();
            for each in planned.iter().filter(|each| each.before == position) {
                laid.push(each.node.clone());
            }
            if let Some(node) = nodes.get(position) {
                for &(_, register, value) in rebound.iter().filter(|each| each.0 == position) {
                    laid.push(Node::Copy {
                        destination_register: register,
                        source: value,
                    });
                }
                laid.push(node.clone());
            }
        }
        if let Some((register, value)) = returned {
            laid.push(Node::Copy {
                destination_register: register,
                source: value,
            });
        }
        let block = &mut graph.blocks[index];
        for (start, _) in &mut block.step_starts {
            *start = moved[*start];
        }
        block.nodes = laid;
        block.end = end;
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::graph::{BlockId, End, Graph, Node, Representation, ValueId};
    use crate::jit::optimizing::plan::plan;
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::jit::optimizing::verify::verify;
    use crate::jit::optimizing::{inlining_corpus, tree_of_run};

    /// The graph of `tree`'s root, speculating, with its representations
    /// chosen; it verifies.
    fn represented(tree: &SnapshotTree) -> Graph {
        represented_under(tree, Speculation::Traps)
    }

    /// `represented` under `speculation`.
    fn represented_under(tree: &SnapshotTree, speculation: Speculation) -> Graph {
        let plan = plan(tree, speculation);
        let graph = build_represented(tree, &plan, speculation);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        graph
    }

    /// The nodes of every block of `graph` with their blocks' indices.
    fn nodes(graph: &Graph) -> impl Iterator<Item = (usize, &Node)> {
        graph
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(index, block)| block.nodes.iter().map(move |node| (index, node)))
    }

    /// The one loop head of `graph` and the blocks of its loop: from the
    /// head to the last block with a back edge to it.
    fn the_loop(graph: &Graph) -> (usize, std::ops::RangeInclusive<usize>) {
        let heads: Vec<usize> = (0..graph.blocks.len())
            .filter(|index| graph.blocks[*index].loop_head)
            .collect();
        let [head] = heads[..] else {
            panic!("one loop: {graph:#?}");
        };
        let last = graph.blocks[head]
            .predecessors
            .iter()
            .map(|predecessor| predecessor.index())
            .filter(|predecessor| *predecessor >= head)
            .max()
            .expect("a back edge");
        (head, head..=last)
    }

    /// The phi of the loop head whose register the root returns.
    fn returned_phi(graph: &Graph, head: usize) -> ValueId {
        let registers: Vec<u16> = graph
            .blocks
            .iter()
            .filter_map(|block| match block.end {
                End::Return { register, .. } => Some(register),
                _ => None,
            })
            .collect();
        let [register] = registers[..] else {
            panic!("one return: {graph:#?}");
        };
        graph.blocks[head]
            .phis
            .iter()
            .find(|phi| phi.register == register)
            .expect("the returned register's phi")
            .value
    }

    fn float_to_tagged(graph: &Graph) -> Vec<usize> {
        nodes(graph)
            .filter(|(_, node)| matches!(node, Node::FloatToTagged { .. }))
            .map(|(index, _)| index)
            .collect()
    }

    fn tagged_to_float(graph: &Graph) -> Vec<usize> {
        nodes(graph)
            .filter(|(_, node)| matches!(node, Node::TaggedToFloat { .. }))
            .map(|(index, _)| index)
            .collect()
    }

    const ACCUMULATOR: &str = indoc! {"
        class Floats = () (
          public run = (
            | sum index |
            sum:: 0.0.
            index:: 1.
            [index <= 100] whileTrue: [
              sum:: sum + 0.5.
              index:: index + 1
            ].
            ^sum
          )
        )
    "};

    /// A loop's accumulator of floats is a `Float64` phi: its constant
    /// start and the float operation its back edge brings are both, so
    /// that the loop tags nothing, its type-case on the phi folds to the
    /// `Float` arm, and the one tagging is the return's, past the loop.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_float_loop_accumulator_is_a_float64_phi() {
        let graph = represented(&tree_of_run(ACCUMULATOR, "run"));
        let (head, body) = the_loop(&graph);
        let sum = returned_phi(&graph, head);
        assert_eq!(graph.representation(sum), Representation::Float64);
        assert!(graph.is_float(sum));
        let taggings = float_to_tagged(&graph);
        assert_eq!(taggings.len(), 1, "{graph:#?}");
        assert!(!body.contains(&taggings[0]), "{graph:#?}");
        assert!(tagged_to_float(&graph).is_empty(), "{graph:#?}");
        assert!(
            graph
                .blocks
                .iter()
                .all(|block| !matches!(block.end, End::TypeCase { .. })),
            "the type-case on the accumulator folds: {graph:#?}"
        );
    }

    const SLOT_STARTED: &str = indoc! {"
        class Floats = (
          | start = 1.5. |
        ) (
          public run = (
            | sum index |
            sum:: start.
            index:: 1.
            [index <= 100] whileTrue: [
              sum:: sum + 0.5.
              index:: index + 1
            ].
            ^sum
          )
        )
    "};

    /// An accumulator started from a slot enters the loop tagged: the
    /// edge into the loop converts it once, checked, and the loop still
    /// tags nothing.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_slot_started_accumulator_converts_once_at_the_loop_entry() {
        let graph = represented(&tree_of_run(SLOT_STARTED, "run"));
        let (head, body) = the_loop(&graph);
        let sum = returned_phi(&graph, head);
        assert!(graph.is_float(sum), "{graph:#?}");
        let conversions = tagged_to_float(&graph);
        assert_eq!(conversions.len(), 1, "{graph:#?}");
        let entry = conversions[0];
        assert!(entry < head, "{graph:#?}");
        assert_eq!(graph.blocks[entry].end, End::Jump(BlockId::of_index(head)));
        assert!(
            graph.blocks[head]
                .predecessors
                .contains(&BlockId::of_index(entry))
        );
        assert!(
            float_to_tagged(&graph)
                .iter()
                .all(|block| !body.contains(block)),
            "{graph:#?}"
        );
    }

    const MIXED_MERGE: &str = indoc! {"
        class Floats = () (
          public run = (
            ^self pick: true with: 2.5
          )
          public pick: flag with: number = (
            | sum |
            sum:: 0.
            flag ifTrue: [sum:: number + 0.5].
            ^sum
          )
        )
    "};

    /// Where a `SmallInteger` and a `Float64` meet, the phi is tagged:
    /// `0` and `0.0` are two objects of two classes, and the float is
    /// tagged on its way in.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_small_integer_input_keeps_a_phi_tagged() {
        let graph = represented(&tree_of_run(MIXED_MERGE, "pick:with:"));
        let returned: Vec<ValueId> = graph
            .blocks
            .iter()
            .filter_map(|block| match block.end {
                End::Return { value, .. } => Some(value),
                _ => None,
            })
            .collect();
        let [returned] = returned[..] else {
            panic!("one return: {graph:#?}");
        };
        let merge = graph
            .blocks
            .iter()
            .flat_map(|block| &block.phis)
            .find(|phi| phi.value == returned)
            .expect("the return reads the merge's phi");
        assert!(!graph.is_float(merge.value), "{graph:#?}");
        assert!(
            merge.inputs.iter().all(|input| !graph.is_float(*input)),
            "{graph:#?}"
        );
        assert_eq!(float_to_tagged(&graph).len(), 1, "{graph:#?}");
    }

    const TAGGED_BACK_EDGE: &str = indoc! {"
        class Floats = (
          | start = 1.5. |
        ) (
          public run = (
            | sum index |
            sum:: 0.0.
            index:: 1.
            [index <= 100] whileTrue: [
              sum:: index < 50 ifTrue: [sum + 0.5] ifFalse: [start].
              index:: index + 1
            ].
            ^sum
          )
        )
    "};

    /// A back edge that may bring a tagged value -- here a slot's --
    /// keeps the loop's phi tagged: nothing is converted at the entry,
    /// and the type-case on the phi stays.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_tagged_back_edge_keeps_a_loop_phi_tagged() {
        let graph = represented(&tree_of_run(TAGGED_BACK_EDGE, "run"));
        let (head, _) = the_loop(&graph);
        let sum = returned_phi(&graph, head);
        assert!(!graph.is_float(sum), "{graph:#?}");
        assert!(tagged_to_float(&graph).is_empty(), "{graph:#?}");
        assert!(
            graph.blocks.iter().any(
                |block| matches!(block.end, End::TypeCase { receiver, .. } if receiver == sum)
            ),
            "{graph:#?}"
        );
    }

    const PAIR: &str = indoc! {"
        class Floats = () (
          class Pair first: a second: b = (
            | public first = a. public second = b. |
          ) ()
          public run = (
            ^self pair: 2.5
          )
          public pair: number = (
            | half |
            ^Pair first: (half:: number + 0.5) second: half
          )
        )
    "};

    /// A float a send takes twice is tagged once, before the send, and
    /// both argument registers are bound to the tagged word the send's
    /// write-back stores.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_float_passed_to_a_send_is_tagged_once() {
        let graph = represented(&tree_of_run(PAIR, "pair:"));
        let tagged: Vec<ValueId> = nodes(&graph)
            .filter_map(|(_, node)| match node {
                Node::FloatToTagged { value, .. } => Some(*value),
                _ => None,
            })
            .collect();
        let [tagged] = tagged[..] else {
            panic!("one tagging: {graph:#?}");
        };
        let reads = nodes(&graph)
            .find_map(|(_, node)| match node {
                Node::Frame { reads, .. }
                    if reads.iter().filter(|(_, value)| *value == tagged).count() == 2 =>
                {
                    Some(reads.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the factory send reads the tagging twice: {graph:#?}"));
        assert!(
            reads.iter().all(|(_, value)| !graph.is_float(*value)),
            "{graph:#?}"
        );
    }

    /// A way into a loop from a block that goes elsewhere too gets a
    /// block of its own for the conversion, laid out right before the
    /// loop's head, so that its jump to the head is no back edge and the
    /// other way converts nothing.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_way_into_a_loop_that_branches_elsewhere_converts_in_a_block_of_its_own() {
        use crate::jit::float_operations::{FloatOperation, FloatReceiver};
        use crate::jit::optimizing::graph::{Block, Phi, ScopeId};
        use ns_assembler::FloatArithmetic;
        let block = |nodes: Vec<Node>, end: End, predecessors: Vec<u32>| Block {
            scope: ScopeId::ROOT,
            program_counter: 0,
            taint_point: (ScopeId::ROOT, 0),
            phis: Vec::new(),
            nodes,
            end,
            predecessors: predecessors.into_iter().map(BlockId).collect(),
            loop_head: false,
            step_starts: Vec::new(),
            end_is_step: false,
        };
        let mut head = block(vec![], End::Jump(BlockId(2)), vec![0, 2]);
        head.loop_head = true;
        head.program_counter = 1;
        head.phis.push(Phi {
            register: 1,
            value: ValueId(2),
            inputs: vec![ValueId(0), ValueId(3)],
        });
        let mut graph = Graph::from_blocks(vec![
            block(
                vec![
                    Node::FrameRead {
                        register: 1,
                        value: ValueId(0),
                    },
                    Node::FrameRead {
                        register: 2,
                        value: ValueId(1),
                    },
                ],
                End::Branch {
                    program_counter: 0,
                    condition: ValueId(1),
                    if_true: BlockId(1),
                    if_false: BlockId(3),
                    not_boolean: Some(BlockId(3)),
                },
                vec![],
            ),
            head,
            block(
                vec![Node::FloatOperation {
                    operation: FloatOperation::Arithmetic {
                        operation: FloatArithmetic::Add,
                        receiver: FloatReceiver::Float,
                    },
                    program_counter: 2,
                    destination_register: 1,
                    value: ValueId(3),
                    receiver: ValueId(2),
                    argument: Some(ValueId(2)),
                }],
                End::Jump(BlockId(1)),
                vec![1],
            ),
            block(
                vec![],
                End::Return {
                    value: ValueId(0),
                    register: 1,
                },
                vec![0],
            ),
        ]);
        assert_eq!(verify(&graph), Ok(()));
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        assert!(graph.is_float(ValueId(2)), "{graph:#?}");
        let split = &graph.blocks[1];
        assert!(
            matches!(
                split.nodes[..],
                [Node::TaggedToFloat {
                    program_counter: 1,
                    input: ValueId(0),
                    ..
                }]
            ),
            "{graph:#?}"
        );
        assert_eq!(split.end, End::Jump(BlockId(2)));
        assert_eq!(split.predecessors, vec![BlockId(0)]);
        assert!(matches!(
            graph.blocks[0].end,
            End::Branch {
                if_true: BlockId(1),
                if_false: BlockId(4),
                not_boolean: Some(BlockId(4)),
                ..
            }
        ));
        assert!(graph.blocks[2].loop_head);
        assert_eq!(graph.blocks[2].predecessors, vec![BlockId(1), BlockId(3)]);
        assert_eq!(graph.blocks[3].end, End::Jump(BlockId(2)));
        assert!(graph.blocks[4].nodes.is_empty(), "{graph:#?}");
    }

    /// Every graph of the inlining corpus verifies with its
    /// representations chosen.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn every_represented_graph_verifies() {
        for tree in inlining_corpus() {
            represented_under(&tree, Speculation::Traps);
            let graph = represented_under(&tree, Speculation::None);
            assert!(
                nodes(&graph).all(|(_, node)| !matches!(node, Node::TaggedToFloat { .. })),
                "a copy that can never trap converts no loop entry: {graph:#?}"
            );
        }
    }

    /// Under `Speculation::None` a copy can never trap, so a loop entered
    /// with a tagged value keeps its phi tagged and converts nothing.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_copy_that_speculates_nothing_converts_no_loop_entry() {
        let graph = represented_under(&tree_of_run(SLOT_STARTED, "run"), Speculation::None);
        let (head, _) = the_loop(&graph);
        assert!(!graph.is_float(returned_phi(&graph, head)), "{graph:#?}");
        assert!(tagged_to_float(&graph).is_empty(), "{graph:#?}");
    }

    const RESTARTS: &str = indoc! {"
        class Floats = (
          | total ::= 0.0. |
        ) (
          public run = (
            self store: 2.5.
            ^self bump: 2.5
          )
          public store: number = (
            total:: number + 0.5
          )
          public bump: number = (
            | count sum |
            count:: 1.
            sum:: number + 0.5.
            count:: count + 1.
            ^sum
          )
        )
    "};

    /// The one tagging of `graph`, its block and its place there.
    fn the_tagging(graph: &Graph) -> (usize, usize, u32) {
        let taggings: Vec<(usize, usize, u32)> = graph
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(index, block)| {
                block
                    .nodes
                    .iter()
                    .enumerate()
                    .filter_map(move |(position, node)| match node {
                        Node::FloatToTagged {
                            program_counter, ..
                        } => Some((index, position, *program_counter)),
                        _ => None,
                    })
            })
            .collect();
        let [tagging] = taggings[..] else {
            panic!("one tagging: {graph:#?}");
        };
        tagging
    }

    /// A tagging before a return runs the return again at a full eden,
    /// not the instruction its block begins with, which is done.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_tagging_before_a_return_restarts_at_the_return() {
        use crate::jit::optimizing::snapshot::SnapshotInstruction;
        let tree = tree_of_run(RESTARTS, "bump:");
        let graph = represented(&tree);
        let returns: Vec<u32> = tree
            .root
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| matches!(instruction, SnapshotInstruction::Return { .. }))
            .map(|(index, _)| u32::try_from(index).expect("a small body"))
            .collect();
        let [ret] = returns[..] else {
            panic!("one return: {:#?}", tree.root.instructions);
        };
        let (block, _, program_counter) = the_tagging(&graph);
        assert_eq!(program_counter, ret, "{graph:#?}");
        assert_ne!(
            program_counter, graph.blocks[block].program_counter,
            "the block's first instruction, a move, is done: {graph:#?}"
        );
    }

    /// A tagging for an inlined setter's store runs the setter's send
    /// again, placed before the send's bindings, none of which is done.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_tagging_for_an_inlined_store_restarts_at_its_send() {
        use crate::Symbol;
        use crate::jit::optimizing::snapshot::SnapshotInstruction;
        let tree = tree_of_run(RESTARTS, "store:");
        let graph = represented(&tree);
        let setters: Vec<u32> = tree
            .root
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| match instruction {
                SnapshotInstruction::SendPublic { selector, .. }
                | SnapshotInstruction::SendLexical { selector, .. } => {
                    *selector == Symbol::intern("total:")
                }
                _ => false,
            })
            .map(|(index, _)| u32::try_from(index).expect("a small body"))
            .collect();
        let [setter] = setters[..] else {
            panic!("one setter send: {:#?}", tree.root.instructions);
        };
        let (block, position, program_counter) = the_tagging(&graph);
        assert_eq!(program_counter, setter, "{graph:#?}");
        let after = &graph.blocks[block].nodes[position..];
        let store = after
            .iter()
            .position(|node| matches!(node, Node::FieldStore { .. }))
            .unwrap_or_else(|| panic!("the store follows the tagging: {graph:#?}"));
        assert!(
            after[..store]
                .iter()
                .any(|node| matches!(node, Node::Copy { .. })),
            "the send's bindings lie between the tagging and the store: {graph:#?}"
        );
    }

    /// One block of the root scope, its steps' starts given.
    fn stepped(
        nodes: Vec<Node>,
        end: End,
        predecessors: Vec<u32>,
        step_starts: Vec<(usize, u32)>,
    ) -> crate::jit::optimizing::graph::Block {
        use crate::jit::optimizing::graph::ScopeId;
        crate::jit::optimizing::graph::Block {
            scope: ScopeId::ROOT,
            program_counter: step_starts.first().map_or(0, |(_, counter)| *counter),
            taint_point: (ScopeId::ROOT, 0),
            phis: Vec::new(),
            nodes,
            end,
            predecessors: predecessors.into_iter().map(BlockId).collect(),
            loop_head: false,
            step_starts,
            end_is_step: true,
        }
    }

    /// A tagging after a frame node, a float operation and an integer
    /// operation in its block runs none of them again: it restarts at its
    /// use's own step, the return, and is placed at that step's start.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_tagging_after_a_frame_node_restarts_at_its_use() {
        use crate::jit::float_operations::FloatOperation;
        use crate::jit::optimizing::graph::ScopeId;
        use crate::jit::optimizing::snapshot::SnapshotInstruction;
        let mut graph = Graph::from_blocks(vec![stepped(
            vec![
                Node::Frame {
                    scope: ScopeId::ROOT,
                    program_counter: 0,
                    instruction: SnapshotInstruction::LoadOwnSlot {
                        destination: 3,
                        own_index: 0,
                    },
                    reads: vec![],
                    written: Some(3),
                },
                Node::FrameRead {
                    register: 3,
                    value: ValueId(0),
                },
                Node::FloatOperation {
                    operation: FloatOperation::Negated,
                    program_counter: 1,
                    destination_register: 4,
                    value: ValueId(1),
                    receiver: ValueId(0),
                    argument: None,
                },
                Node::Copy {
                    destination_register: 4,
                    source: ValueId(1),
                },
                Node::Constant {
                    value: ValueId(2),
                    word: crate::heap::Immediate::small_integer(1)
                        .expect("a SmallInteger")
                        .bits(),
                },
                Node::IntegerBinary {
                    operation: crate::bytecode::IntegerOperation::Add.into(),
                    program_counter: 2,
                    destination_register: 5,
                    value: ValueId(3),
                    left: ValueId(2),
                    right: Some(ValueId(2)),
                    fallback: None,
                    mixed: None,
                },
                Node::Copy {
                    destination_register: 5,
                    source: ValueId(3),
                },
            ],
            End::Return {
                value: ValueId(1),
                register: 4,
            },
            vec![],
            vec![(0, 0), (1, 1), (4, 2), (7, 3)],
        )]);
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        let (_, position, program_counter) = the_tagging(&graph);
        assert_eq!((position, program_counter), (7, 3), "{graph:#?}");
        assert_eq!(
            graph.blocks[0].step_starts,
            vec![(0, 0), (1, 1), (4, 2), (7, 3)]
        );
        let End::Return { value, .. } = graph.blocks[0].end else {
            panic!("a return: {graph:#?}");
        };
        assert!(matches!(
            graph.blocks[0].nodes[8],
            Node::Copy { destination_register: 4, source } if source == value
        ));
    }

    /// Block 0 computes a `Float64`, then makes an integer fast path that
    /// falls back to block 1 and goes on to block 2, whose tagged phi takes
    /// the `Float64` from block 0; block 1 reads the `Float64` tagged.
    fn tagged_past_a_fast_path() -> Graph {
        use crate::jit::float_operations::FloatOperation;
        use crate::jit::optimizing::graph::Phi;
        let small_integer = |value: i64| {
            crate::heap::Immediate::small_integer(value)
                .expect("a SmallInteger")
                .bits()
        };
        let mut fast_path = stepped(
            vec![
                Node::FrameRead {
                    register: 3,
                    value: ValueId(0),
                },
                Node::FloatOperation {
                    operation: FloatOperation::Negated,
                    program_counter: 1,
                    destination_register: 4,
                    value: ValueId(1),
                    receiver: ValueId(0),
                    argument: None,
                },
                Node::Copy {
                    destination_register: 4,
                    source: ValueId(1),
                },
                Node::Constant {
                    value: ValueId(2),
                    word: small_integer(1),
                },
                Node::IntegerBinary {
                    operation: crate::bytecode::IntegerOperation::Add.into(),
                    program_counter: 2,
                    destination_register: 5,
                    value: ValueId(3),
                    left: ValueId(2),
                    right: Some(ValueId(2)),
                    fallback: Some(BlockId(1)),
                    mixed: None,
                },
                Node::Copy {
                    destination_register: 5,
                    source: ValueId(3),
                },
            ],
            End::Jump(BlockId(2)),
            vec![],
            vec![(0, 1), (3, 2)],
        );
        fast_path.end_is_step = false;
        let mut fallback = stepped(
            vec![
                Node::ClassOf {
                    value: ValueId(6),
                    object: ValueId(1),
                },
                Node::Constant {
                    value: ValueId(4),
                    word: small_integer(2),
                },
            ],
            End::Jump(BlockId(2)),
            vec![0],
            vec![(0, 2)],
        );
        fallback.end_is_step = false;
        let mut join = stepped(
            vec![],
            End::Return {
                value: ValueId(5),
                register: 6,
            },
            vec![0, 1],
            vec![(0, 3)],
        );
        join.phis = vec![Phi {
            register: 6,
            value: ValueId(5),
            inputs: vec![ValueId(1), ValueId(4)],
        }];
        join.taint_point = (crate::jit::optimizing::graph::ScopeId::ROOT, 3);
        let graph = Graph::from_blocks(vec![fast_path, fallback, join]);
        assert_eq!(verify(&graph), Ok(()));
        graph
    }

    /// The tagging block 0 makes past its fast path, on its way into
    /// block 2, is not made on the way the fallback leaves by: block 1,
    /// though block 0 dominates it, makes its own.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_tagging_past_a_fast_path_is_not_reused_where_its_fallback_goes() {
        let mut graph = tagged_past_a_fast_path();
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        let taggings = |block: usize| {
            graph.blocks[block]
                .nodes
                .iter()
                .filter(|node| matches!(node, Node::FloatToTagged { .. }))
                .count()
        };
        assert_eq!((taggings(0), taggings(1)), (1, 1), "{graph:#?}");
        let Node::ClassOf { object, .. } = graph.blocks[1].nodes[1] else {
            panic!("the fallback's read, past its tagging: {graph:#?}");
        };
        assert!(
            matches!(graph.blocks[1].nodes[0], Node::FloatToTagged { value, .. } if value == object),
            "{graph:#?}"
        );
    }

    /// A type-case of `guards`' arms -- block 1 the first's -- falling
    /// through to block 2 where `fall_through` says, on a `Float`
    /// constant, every block returning the constant, block 1 and 2 each
    /// after defining a constant of its own, values 1 and 2.
    fn float_type_case(float_guard: Option<crate::mixin::DispatchId>, fall_through: bool) -> Graph {
        use crate::jit::optimizing::graph::ScopeId;
        use crate::mixin::DispatchId;
        let word = crate::heap::Immediate::small_float(0.5)
            .expect("a SmallFloat64")
            .bits();
        let returning = |defined: u32, predecessors: Vec<u32>| {
            stepped(
                vec![Node::Constant {
                    value: ValueId(defined),
                    word: 0,
                }],
                End::Return {
                    value: ValueId(0),
                    register: 3,
                },
                predecessors,
                vec![(0, 1)],
            )
        };
        let mut blocks = vec![
            stepped(
                vec![Node::Constant {
                    value: ValueId(0),
                    word,
                }],
                End::TypeCase {
                    program_counter: 0,
                    scope: ScopeId::ROOT,
                    receiver: ValueId(0),
                    arms: vec![(
                        DispatchId::from_counter(DispatchId::FIRST_MINTED + 1),
                        BlockId(1),
                    )],
                    fall_through: fall_through.then_some(BlockId(2)),
                    site: 0,
                },
                vec![],
                vec![(0, 0)],
            ),
            returning(1, vec![0]),
        ];
        if fall_through {
            blocks.push(returning(2, vec![0]));
        }
        let mut graph = Graph::from_blocks(blocks);
        graph.float_guard = float_guard;
        assert_eq!(verify(&graph), Ok(()));
        graph
    }

    /// A type-case on a `Float64` goes to its `Float` arm where it has
    /// one, to its fall-through where it has none, and traps where it has
    /// neither; the blocks no longer reached are removed.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_type_case_on_a_float64_folds_to_its_float_arm_its_fall_through_or_its_trap() {
        use crate::mixin::DispatchId;
        let float = DispatchId::from_counter(DispatchId::FIRST_MINTED + 1);
        let other = DispatchId::from_counter(DispatchId::FIRST_MINTED + 2);
        // Each case with the value of the block it removes.
        for (float_guard, fall_through, expected, removed) in [
            (Some(float), true, End::Jump(BlockId(1)), 2),
            (Some(other), true, End::Jump(BlockId(1)), 1),
            (
                None,
                false,
                End::Trap {
                    program_counter: 0,
                    site: 0,
                },
                1,
            ),
        ] {
            let mut graph = float_type_case(float_guard, fall_through);
            super::choose_representations(&mut graph, Speculation::Traps);
            assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
            assert_eq!(graph.blocks[0].end, expected, "{graph:#?}");
            let kept = if matches!(expected, End::Trap { .. }) {
                1
            } else {
                2
            };
            assert_eq!(graph.blocks.len(), kept, "{graph:#?}");
            if kept == 2 {
                assert_eq!(graph.blocks[1].predecessors, vec![BlockId(0)]);
            }
            // The removed block's value is unmistakably no block's.
            for value in 1..graph.values.len() {
                let block = graph.values[value].block;
                if value == removed {
                    assert_eq!(block, BlockId::REMOVED, "{graph:#?}");
                } else {
                    assert!(block.index() < kept, "{graph:#?}");
                }
            }
        }
    }

    /// A `Float` arm laid out at or before its type-case would be reached
    /// by a back edge, which polls: the type-case is kept, its receiver
    /// tagged.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_type_case_whose_float_arm_lies_behind_it_is_kept() {
        use crate::jit::optimizing::graph::ScopeId;
        use crate::mixin::DispatchId;
        let float = DispatchId::from_counter(DispatchId::FIRST_MINTED + 1);
        let word = crate::heap::Immediate::small_float(0.5)
            .expect("a SmallFloat64")
            .bits();
        let mut head = stepped(
            vec![Node::Constant {
                value: ValueId(0),
                word,
            }],
            End::TypeCase {
                program_counter: 1,
                scope: ScopeId::ROOT,
                receiver: ValueId(0),
                arms: vec![(float, BlockId(1))],
                fall_through: Some(BlockId(2)),
                site: 0,
            },
            vec![0, 1],
            vec![(0, 1)],
        );
        head.loop_head = true;
        let mut graph = Graph::from_blocks(vec![
            stepped(vec![], End::Jump(BlockId(1)), vec![], vec![(0, 0)]),
            head,
            stepped(
                vec![],
                End::Return {
                    value: ValueId(0),
                    register: 3,
                },
                vec![1],
                vec![(0, 2)],
            ),
        ]);
        graph.float_guard = Some(float);
        assert_eq!(verify(&graph), Ok(()));
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        let End::TypeCase { receiver, .. } = graph.blocks[1].end else {
            panic!("the type-case stays: {graph:#?}");
        };
        assert!(!graph.is_float(receiver), "{graph:#?}");
    }
}
