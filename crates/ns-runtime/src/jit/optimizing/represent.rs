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

use super::graph::{
    Block, BlockId, End, Graph, Node, Place, Representation, ValueDefinition, ValueId, ValueKind,
};
use super::liveness::block_order;
use super::verify::immediate_dominators;

/// Chooses every value's representation in `graph`, built and not yet
/// allocated: it marks each float operation that answers a `Float` and
/// each `SmallFloat64` constant -- which it makes a `Node::FloatConstant`
/// -- `Float64`; finds the phis' representations; folds each type-case on
/// a `Float64` to its `Float` arm; converts a loop phi's input from before
/// the loop on its edge; and converts a `Float64` before every use that
/// needs a tagged word.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "emission does not read representations yet, so only the tests run the pass"
    )
)]
pub(crate) fn choose_representations(graph: &mut Graph) {
    represent_floats(graph);
    loop {
        choose_phi_representations(graph);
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
/// `SmallInteger` or a Boolean would trap at every entry, and an
/// eliminated block is no value machine code reads.
fn converted_at_entry(graph: &Graph, head: usize, predecessor: BlockId, input: ValueId) -> bool {
    graph.blocks[head].loop_head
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
fn choose_phi_representations(graph: &mut Graph) {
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
                                && !converted_at_entry(graph, index, *predecessor, *input)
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
        let reachable = reachable_blocks(graph);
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
    }
    folded
}

/// Drops `predecessor` from `block`'s ways in, and each phi's input from
/// it.
fn remove_predecessor(graph: &mut Graph, block: BlockId, predecessor: BlockId) {
    let block = &mut graph.blocks[block.index()];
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
/// goes nowhere else and belongs to the head's scope, so that the trap's
/// program counter is its own scope's; otherwise in a block of its own on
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
            let source = &graph.blocks[predecessor.index()];
            if source.scope == graph.blocks[head].scope && source.successors() == vec![head_id] {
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
/// values and the blocks that define them.
struct Conversions {
    made: HashMap<ValueId, Vec<(usize, ValueId)>>,
    /// The bits of each `Float` constant, whose tagged word is a constant
    /// too.
    constants: HashMap<ValueId, u64>,
    dominators: Vec<Option<usize>>,
}

impl Conversions {
    fn dominates(&self, dominator: usize, block: usize) -> bool {
        let mut block = block;
        loop {
            if block == dominator {
                return true;
            }
            match self.dominators[block] {
                Some(parent) if parent != block => block = parent,
                _ => return false,
            }
        }
    }

    /// The tagged value of `float` for a use in `block`, at the end of
    /// `nodes` so far: a conversion that dominates it, or one made there,
    /// whose eden-full exit runs the instruction at `program_counter`
    /// again -- a constant's tagged word is a constant, which exits never.
    fn tagged(
        &mut self,
        graph: &mut Graph,
        nodes: &mut Vec<Node>,
        block: usize,
        float: ValueId,
        program_counter: u32,
    ) -> ValueId {
        if let Some(list) = self.made.get(&float)
            && let Some(&(_, tagged)) = list
                .iter()
                .rev()
                .find(|(defining, _)| self.dominates(*defining, block))
        {
            return tagged;
        }
        let value = new_value(graph, Representation::Tagged);
        nodes.push(match self.constants.get(&float) {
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
        });
        self.made.entry(float).or_default().push((block, value));
        value
    }
}

/// The program counter of the instruction a node lowers, if it lowers one
/// of its own: a frame node's, a fast path's, an inlined callee's check's.
fn node_program_counter(node: &Node) -> Option<u32> {
    match node {
        Node::Frame {
            program_counter, ..
        } => Some(*program_counter),
        _ => node.trap(),
    }
}

/// Converts every `Float64` a use needs tagged: an operand of any node
/// but a float operation, a binding or a conversion; a frame node's read,
/// its register bound to the tagged value for the write-back before it; an
/// end's operand, a return's register bound likewise; and an input of a
/// tagged phi, converted where its way leaves the predecessor. Each
/// conversion is made before its first use and reused by every use it
/// dominates, the blocks walked so that a block's dominators come first.
/// A use's conversion runs its own instruction again at a full eden;
/// one of a use that lowers no instruction of its own, the instruction
/// lowered last before it in its block, or the block's first.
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
        dominators: immediate_dominators(&successors_of(graph)),
    };
    for block_id in order {
        let index = block_id.index();
        let old_nodes = std::mem::take(&mut graph.blocks[index].nodes);
        let mut nodes = Vec::with_capacity(old_nodes.len());
        let mut current = graph.blocks[index].program_counter;
        // Each way out, and where it leaves: an integer fast path's
        // fallback before the fast path, every other past the nodes.
        let exits: Vec<(usize, BlockId)> = {
            let block = &graph.blocks[index];
            let ends = block.end.successors();
            let mut exits: Vec<(usize, BlockId)> = old_nodes
                .iter()
                .enumerate()
                .filter_map(|(position, node)| Some((position, node.fallback()?)))
                .filter(|(_, fallback)| !ends.contains(fallback))
                .collect();
            exits.extend(
                ends.into_iter()
                    .map(|successor| (old_nodes.len(), successor)),
            );
            exits
        };
        for position in 0..=old_nodes.len() {
            let own = old_nodes.get(position).and_then(node_program_counter);
            for &(_, successor) in exits.iter().filter(|(leaving, _)| *leaving == position) {
                let entered = &graph.blocks[successor.index()];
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
                for (phi_index, input) in inputs {
                    let tagged =
                        conversions.tagged(graph, &mut nodes, index, input, own.unwrap_or(current));
                    graph.blocks[successor.index()].phis[phi_index].inputs[way] = tagged;
                }
            }
            let Some(node) = old_nodes.get(position) else {
                break;
            };
            if let Some(program_counter) = own {
                current = program_counter;
            }
            let mut node = node.clone();
            match &mut node {
                Node::FloatOperation { .. } | Node::Copy { .. } | Node::FloatToTagged { .. } => {}
                Node::Frame { reads, .. } => {
                    let mut rebound = Vec::new();
                    for (register, value) in reads.iter_mut() {
                        if graph.is_float(*value) {
                            *value = conversions.tagged(graph, &mut nodes, index, *value, current);
                            rebound.push((*register, *value));
                        }
                    }
                    for (register, tagged) in rebound {
                        nodes.push(Node::Copy {
                            destination_register: register,
                            source: tagged,
                        });
                    }
                }
                other => {
                    for operand in other.uses_mut() {
                        if graph.is_float(*operand) {
                            *operand =
                                conversions.tagged(graph, &mut nodes, index, *operand, current);
                        }
                    }
                }
            }
            nodes.push(node);
        }
        let mut end = graph.blocks[index].end.clone();
        let end_program_counter = match &end {
            End::Branch {
                program_counter, ..
            }
            | End::Trap {
                program_counter, ..
            }
            | End::TypeCase {
                program_counter, ..
            } => *program_counter,
            _ => current,
        };
        if let Some(operand) = end.uses_mut()
            && graph.is_float(*operand)
        {
            *operand = conversions.tagged(graph, &mut nodes, index, *operand, end_program_counter);
            if let End::Return { value, register } = &end {
                nodes.push(Node::Copy {
                    destination_register: *register,
                    source: *value,
                });
            }
        }
        let block = &mut graph.blocks[index];
        block.nodes = nodes;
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
        let plan = plan(tree, Speculation::Traps);
        let graph = build_represented(tree, &plan, Speculation::Traps);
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
        super::choose_representations(&mut graph);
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
            represented(&tree);
        }
    }
}
