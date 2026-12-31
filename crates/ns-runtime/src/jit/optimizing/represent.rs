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
//! return, an integer operation, the word of a register blocks share --
//! converts the value
//! (`Node::FloatToTagged`), and takes a word made of it before where one
//! may reach the use (`cache_words`), as Maglev's `GetTaggedValue` caches
//! its own (`maglev/maglev-reducer-inl.h:1474-1574`). A binding
//! (`Node::Copy`) and a float operation's operand take either
//! representation: a binding
//! emits nothing, and a float operation checks and decodes a tagged
//! operand itself.

use std::collections::{BTreeMap, HashMap};

use crate::heap::Immediate;
use crate::jit::arrivals::Arrived;

use super::Speculation;
use super::graph::{
    Block, BlockId, End, FloatClaim, FloatWord, Graph, Node, Place, Representation, StepStarts,
    ValueDefinition, ValueId, ValueKind,
};
use super::liveness::block_order;
use super::verify::Stage;

/// Chooses every value's representation in `graph`, built and not yet
/// allocated: it marks each float operation that answers a `Float` and
/// each `SmallFloat64` constant -- which it makes a `Node::FloatConstant`
/// -- `Float64`; finds the phis' representations; folds each type-case on
/// a `Float64` to its `Float` arm; converts a loop phi's input from before
/// the loop on its edge; and converts a `Float64` before every use that
/// needs a tagged word. Under `Speculation::None`, for a copy that can
/// never trap, no loop entry is converted: such a phi stays tagged.
///
/// What a register is bound to is no use of it: a description names a
/// `Float64` where it lies (`r[vm.machine.raw-area]`), and no `Float` is made
/// of it until something reads one. Last,
/// each conversion takes the word an earlier one may have made
/// (`cache_words`).
pub(crate) fn choose_representations(graph: &mut Graph, speculation: Speculation) {
    // A graph the builder made without a node that may define a `Float64`
    // holds none: it is left as built without a walk of its nodes or
    // values, which a copy computing no `Float` would pay for at every
    // compile (`docs/design/execution.md`, "What unboxed floats moved").
    if !graph.float_candidates {
        debug_assert!(
            !holds_float_candidate(graph),
            "internal: the builder made a float candidate it did not record"
        );
        graph.representations_chosen = true;
        graph.float_free = true;
        verified(graph, Stage::Chosen, "a graph without a float candidate");
        return;
    }
    represent_floats(graph);
    verified(graph, Stage::PhisPending, "marking the floats");
    // Every `Float64` begins at a node this marks: a phi is one only where
    // such a node reaches it, and every later pass converts, keeps or
    // folds a `Float64`. A graph without one is left as it was built, so
    // that a copy computing no `Float` pays nothing for the passes' walks
    // of every block and register, which cost as much as building the
    // graph (`docs/design/execution.md`, "What unboxed floats moved").
    if !graph.holds_float64() {
        graph.representations_chosen = true;
        graph.float_free = true;
        verified(graph, Stage::Chosen, "a graph without a float");
        return;
    }
    graph.place_step_starts();
    // Whether a fold has made of a phi's being a `Float64` what holds for no
    // other value.
    let mut relied_on = false;
    loop {
        choose_phi_representations(graph, speculation, relied_on);
        verified(graph, Stage::PhisChosen, "choosing the phis");
        // A fold drops the ways into the arms it leaves, whose inputs may
        // have kept a phi tagged.
        if !fold_float_type_cases(graph) {
            break;
        }
        relied_on = true;
        verified(graph, Stage::PhisPending, "folding the type-cases");
    }
    convert_loop_entries(graph);
    place_values(graph);
    verified(
        graph,
        Stage::EntriesConverted,
        "converting the loop entries",
    );
    tag_float_uses(graph);
    place_values(graph);
    verified(graph, Stage::Chosen, "tagging the uses");
    cache_words(graph);
    place_values(graph);
    graph.representations_chosen = true;
    debug_assert_eq!(
        super::verify::verify(graph),
        Ok(()),
        "internal: the represented graph is refused"
    );
}

/// Refuses `graph`, in a debug build, where it breaks a rule `verify`
/// holds it to at `stage`, right after `pass`, the pass that broke it.
fn verified(graph: &Graph, stage: Stage, pass: &str) {
    debug_assert_eq!(
        super::verify::verify_at(graph, stage),
        Ok(()),
        "internal: the graph is refused after {pass}"
    );
}

/// What each name stands for, of the merges `joined` holds with what their
/// ways bring, and of what those bring: itself, or, for a merge every way
/// into which brings one and the same in the end, that one, which needs no
/// phi.
///
/// `cache_words` asks for a word at every top between a tagging and the
/// value's definition, most of which merge nothing.
///
/// A phi is needed where two different sources reach it, through no matter
/// how many other merges: where, in the graph whose edges lead from what a
/// merge joins to the merge, from a root above every source, the root is its
/// immediate dominator. Every other is the source or the merge right below
/// the root on its way up the dominators, which every way to it passes. That
/// answers for merges that join each other in a cycle at once, whatever the
/// loops they stand at, where dropping one phi after another whose inputs
/// are one value and itself -- Braun et al.'s `tryRemoveTrivialPhi` -- would
/// find only those of loops entered at their heads.
///
/// The dominators (`verify::immediate_dominators`) take a round over the
/// merges for each loop a source comes round, and in each a step up the
/// tree for each merge between two ways: about the number of merges times
/// the depth the loops nest to, and quadratic in that depth where every
/// loop of a nest merges what the one around it does.
fn needed_references<Name: Copy + Eq + Ord + std::hash::Hash>(
    joined: &BTreeMap<Name, Vec<Name>>,
) -> HashMap<Name, Name> {
    if joined.is_empty() {
        return HashMap::new();
    }
    // The root is 0.
    let mut numbers: HashMap<Name, usize> = HashMap::new();
    let mut names: Vec<Option<Name>> = vec![None];
    let mut reached: Vec<Vec<usize>> = vec![Vec::new()];
    let mut number_of = |name: Name, reached: &mut Vec<Vec<usize>>| {
        *numbers.entry(name).or_insert_with(|| {
            let number = names.len();
            names.push(Some(name));
            reached.push(Vec::new());
            if !joined.contains_key(&name) {
                reached[0].push(number);
            }
            number
        })
    };
    for (&merge, inputs) in joined {
        let merge = number_of(merge, &mut reached);
        for input in inputs {
            let input = number_of(*input, &mut reached);
            if input != merge && reached[input].last() != Some(&merge) {
                reached[input].push(merge);
            }
        }
    }
    let dominators = super::verify::immediate_dominators(&reached);
    // The number each is, found once: the way up is kept for all on it.
    let mut found: Vec<Option<usize>> = vec![None; names.len()];
    let mut way = Vec::new();
    for number in 1..names.len() {
        let mut above = number;
        let top = loop {
            if let Some(top) = found[above] {
                break top;
            }
            way.push(above);
            match dominators[above].expect("internal: a source reaches every merge") {
                0 => break above,
                dominator => above = dominator,
            }
        };
        for passed in way.drain(..) {
            found[passed] = Some(top);
        }
    }
    let named = |number: usize| names[number].expect("internal: the root names nothing");
    (1..names.len())
        .map(|number| {
            let top = found[number].expect("internal: every name was found");
            (named(number), named(top))
        })
        .collect()
}

/// Gives each use of a value `replaced` names the one that replaces it --
/// followed through a chain of replacements -- and removes the conversions
/// that defined one, moving each block's step starts with the nodes. A
/// conversion into a `Float64` (`Node::TaggedToFloat`) whose input a
/// replacement made a `Float64` is removed the same way, its uses given its
/// input: the input is a `Float` already, and a conversion reads only a tagged
/// word.
fn replace_values(graph: &mut Graph, replaced: &HashMap<ValueId, ValueId>) {
    let mut replaced = replaced.clone();
    loop {
        replace_once(graph, &replaced);
        let redundant: Vec<(ValueId, ValueId)> = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter_map(|node| match node {
                Node::TaggedToFloat { value, input, .. } if graph.is_float(*input) => {
                    Some((*value, *input))
                }
                _ => None,
            })
            .collect();
        if redundant.is_empty() {
            break;
        }
        replaced.extend(redundant);
    }
    for value in replaced.keys() {
        graph.values[value.index()].block = BlockId::REMOVED;
    }
}

/// `replace_values`'s pass over every block.
fn replace_once(graph: &mut Graph, replaced: &HashMap<ValueId, ValueId>) {
    let resolve = |operand: &mut ValueId| {
        while let Some(next) = replaced.get(operand) {
            *operand = *next;
        }
    };
    for block in &mut graph.blocks {
        for phi in &mut block.phis {
            for input in &mut phi.inputs {
                resolve(input);
            }
        }
        let length = block.nodes.len();
        let mut moved = vec![0; length + 1];
        let mut left = Vec::with_capacity(length);
        for (position, mut node) in std::mem::take(&mut block.nodes).into_iter().enumerate() {
            moved[position] = left.len();
            if let Node::TaggedToFloat { value, .. } | Node::FloatToTagged { value, .. } = node
                && replaced.contains_key(&value)
            {
                continue;
            }
            for operand in node.uses_mut() {
                resolve(operand);
            }
            left.push(node);
        }
        moved[length] = left.len();
        block.nodes = left;
        for (start, _) in &mut block.step_starts {
            *start = moved[*start];
        }
        if let Some(operand) = block.end.uses_mut() {
            resolve(operand);
        }
    }
}

/// Marks the values float operations and `Float` constants define
/// `Float64`, each `SmallFloat64` constant made a `Node::FloatConstant`.
/// Whether a node of `graph` may define a `Float64`, as
/// `represent_floats` marks them: what `Graph::float_candidates` records
/// as the builder makes them, checked in a debug build.
fn holds_float_candidate(graph: &Graph) -> bool {
    graph
        .blocks
        .iter()
        .flat_map(|block| &block.nodes)
        .any(|node| match node {
            Node::Constant { word, .. } => Immediate::small_float_bits(*word).is_some(),
            Node::FloatOperation { operation, .. } => operation.answers_float(),
            Node::FloatConstant { .. } => true,
            _ => false,
        })
}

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

/// Which blocks block 0 reaches: those in the block order, a walk that
/// is linear in the blocks and ways, where the dominators the passes once
/// computed for it were not, every pass over a large graph asking
/// (`docs/design/execution.md`, "What unboxed floats moved").
fn reachable_blocks(graph: &Graph) -> Vec<bool> {
    let mut reachable = vec![false; graph.blocks.len()];
    for block in block_order(graph) {
        reachable[block.index()] = true;
    }
    reachable
}

/// Whether `input`, the input of a phi of the loop head `head` from
/// `predecessor`, is one the edge into the loop converts: a way in from
/// before the loop -- a back edge leads to a block at or before its own
/// -- bringing a value that may be a `Float`. A value known to be a
/// `SmallInteger` or a Boolean would trap at every entry, so its phi
/// stays tagged, and an eliminated block is no value machine code reads.
/// None under `Speculation::None`, whose copy has no trap, nor into a
/// loop whose entry check trapped in an earlier copy
/// (`GraphScope::entries_trapped`): its entry brings what is no `Float`
/// at times, so its phis stay tagged and the copy is not retired again
/// for it.
fn converted_at_entry(
    graph: &Graph,
    speculation: Speculation,
    head: usize,
    predecessor: BlockId,
    input: ValueId,
) -> bool {
    let block = &graph.blocks[head];
    let trapped_before = graph
        .scopes
        .get(block.stands_at.0.0 as usize)
        .is_some_and(|scope| scope.entries_trapped.contains(&block.stands_at.1));
    speculation == Speculation::Traps
        && block.loop_head
        && !trapped_before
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
///
/// Once a fold has `relied_on` the choice, a phi that is a `Float64` stays
/// one, reached by such a node or not: the fold took a type-case on it for a
/// `Float`'s without a test, which is not undone. The next fold may drop the
/// way back that brought the phi its one `Float64` -- behind a type-case whose
/// `Float` arm no execution took, folded to its trap -- and the phi made
/// tagged then would be no `Float` for certain. No input makes such a phi
/// tagged either: a fold leaves fewer of them.
///
/// A conversion into a `Float64` whose input a phi's choice made one -- a loop
/// a fold took the way back of converts its entry in place, and an enclosing
/// loop's phi joins the result -- is removed, its uses given its input.
fn choose_phi_representations(graph: &mut Graph, speculation: Speculation, relied_on: bool) {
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
    let mut stays = vec![false; graph.values.len()];
    for (index, value) in phi_values {
        stays[value.index()] = relied_on && reachable[index] && graph.is_float(value);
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
                // A frame a copy refused brings no `Float` there.
                let refutes =
                    phi.arrives.is_some_and(|each| each != Arrived::Float)
                        || phi.inputs.iter().zip(&block.predecessors).any(
                            |(input, predecessor)| {
                                !graph.is_float(*input)
                                    && !converted_at_entry(
                                        graph,
                                        speculation,
                                        index,
                                        *predecessor,
                                        *input,
                                    )
                            },
                        );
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
        // inputs, or relied on already.
        let mut grounded = stays.clone();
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
            break;
        }
        for value in ungrounded {
            graph.values[value.index()].representation = Representation::Tagged;
        }
    }
    let decodes_a_float =
        |node: &Node| matches!(node, Node::TaggedToFloat { input, .. } if graph.is_float(*input));
    // Only a fold makes a conversion this early.
    if relied_on
        && graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .any(decodes_a_float)
    {
        replace_values(graph, &HashMap::new());
        place_values(graph);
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
/// removed heads no loop, its ways in converting what a `Float64` phi of
/// it takes tagged as a loop's entry would; a block left one way in loses
/// its phis, each use reading the value the way brings. The values the removed
/// blocks
/// defined stay in the value table, read by nothing, their block
/// `BlockId::REMOVED`, so that a lookup of one fails and `verify` refuses
/// a use of one.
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
    let mut former_heads = Vec::new();
    for (index, block) in graph.blocks.iter_mut().enumerate() {
        let was_head = block.loop_head;
        block.loop_head = block
            .predecessors
            .iter()
            .any(|predecessor| predecessor.index() >= index);
        if was_head && !block.loop_head {
            former_heads.push(index);
        }
    }
    place_values(graph);
    // A `Float64` phi of a loop whose back edges went took its tagged inputs
    // from before the loop to the entry's conversion, which
    // `convert_loop_entries` makes only at a loop's head. So its ways in
    // convert those inputs now, as they would have into the loop, however many
    // ways there are -- a conditional's arms both may lead to the head -- each
    // trapping at the head's instruction as the entry's would. From the last
    // back, so that a split moves only heads already converted.
    for &head in former_heads.iter().rev() {
        convert_entries_of(graph, head);
    }
    place_values(graph);
    // A block left one way in -- not its own -- needs no phi: each phi
    // is the value that way brings, which every use reads instead, as a
    // block of one way in is allocated.
    let mut joined_no_more: HashMap<ValueId, ValueId> = HashMap::new();
    for (index, block) in graph.blocks.iter_mut().enumerate() {
        if block.predecessors.len() != 1 || block.predecessors[0].index() == index {
            continue;
        }
        for phi in block.phis.drain(..) {
            joined_no_more.insert(phi.value, phi.inputs[0]);
        }
    }
    if !joined_no_more.is_empty() {
        replace_values(graph, &joined_no_more);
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
    for index in 0..graph.blocks.len() {
        place_block_values(graph, index);
    }
}

/// Records where each phi and node of the block at `index` defines its
/// value: run by a pass that lays blocks one after another the moment it
/// lays one again, so that a reader of a later block's -- the definition
/// of a value the laid block defines -- finds its node and not the one
/// that now stands at its old place.
fn place_block_values(graph: &mut Graph, index: usize) {
    let block_id = BlockId::of_index(index);
    let block = &graph.blocks[index];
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

/// Converts, on each way into a loop from before it, every input a
/// `Float64` phi of the loop's head takes tagged (`converted_at_entry`):
/// a `Node::TaggedToFloat` trapping at the instruction a frame at the head
/// stands at (`Block::stands_at`) for
/// anything but a `Float`, at the end of the way's block where that block
/// belongs to that instruction's scope and ends in a jump to the head alone, so
/// that the trap's program counter is its own scope's and the block's
/// steps are done; otherwise in a block of its own on
/// the edge, laid out right before the head, so that its jump to the head
/// is no back edge. The phi's register is bound to the conversion after
/// it, as the head assumes the way brings it.
fn convert_loop_entries(graph: &mut Graph) {
    let reachable = reachable_blocks(graph);
    let heads: Vec<usize> = (0..graph.blocks.len())
        .filter(|index| reachable[*index] && graph.blocks[*index].loop_head)
        .collect();
    // From the last head back, so that the blocks a split inserts move
    // only heads already converted.
    for &head in heads.iter().rev() {
        convert_entries_of(graph, head);
    }
}

/// `convert_loop_entries`'s work for the head at `head`: every way in
/// from before it, a block laid out earlier, converts the tagged inputs
/// its `Float64` phis take, the blocks a split inserts laid out right
/// before it.
fn convert_entries_of(graph: &mut Graph, head: usize) {
    let head_id = BlockId::of_index(head);
    let mut splits: Vec<(usize, BlockId, Vec<Node>)> = Vec::new();
    let predecessors = graph.blocks[head].predecessors.clone();
    for (position, predecessor) in predecessors.iter().enumerate() {
        if predecessor.index() >= head {
            continue;
        }
        let conversions: Vec<(usize, u16, ValueId)> = graph.blocks[head]
            .phis
            .iter()
            .enumerate()
            .filter(|(_, phi)| graph.is_float(phi.value) && !graph.is_float(phi.inputs[position]))
            .filter_map(|(index, phi)| Some((index, phi.register?, phi.inputs[position])))
            .collect();
        if conversions.is_empty() {
            continue;
        }
        let (stands_in, program_counter) = graph.blocks[head].stands_at;
        let mut nodes = Vec::with_capacity(conversions.len());
        for (phi_index, register, input) in conversions {
            let value = new_value(graph, Representation::Float64);
            graph.blocks[head].phis[phi_index].inputs[position] = value;
            nodes.push(Node::TaggedToFloat {
                program_counter,
                value,
                input,
            });
            // The phi's register goes into the loop bound to the input
            // the phi takes, as the head assumes.
            nodes.push(Node::Copy {
                destination_register: register,
                source: value,
            });
        }
        // In place only where the way's block ends in a jump to the
        // head alone -- a jump step, or the fall past a step that is
        // done -- so that an exit there runs the head's first
        // instruction with nothing of the block left undone: a lazy
        // slot's return or a fast path's fallback to the head would
        // leave before the conversion, or run on past a test not made. Nor
        // where the block's last step made a block that names the scope's
        // registers: what an exit past it retains is what the head's way says.
        let source = &graph.blocks[predecessor.index()];
        if source.scope == stands_in
            && source.way == graph.blocks[head].way
            && source.end == End::Jump(head_id)
            && source.nodes.iter().all(|node| node.fallback().is_none())
        {
            graph.blocks[predecessor.index()].nodes.extend(nodes);
        } else {
            splits.push((position, *predecessor, nodes));
        }
    }
    if splits.is_empty() {
        return;
    }
    let count = splits.len();
    shift_blocks(graph, head, count);
    let moved_head = BlockId::of_index(head + count);
    // On the way into an inlined scope's entry a block still is its sender's.
    let (stands_at, way) = (graph.blocks[head].stands_at, graph.blocks[head].way);
    let mut inserted = Vec::with_capacity(count);
    for (offset, (position, predecessor, nodes)) in splits.into_iter().enumerate() {
        let split = BlockId::of_index(head + offset);
        retarget(&mut graph.blocks[predecessor.index()], moved_head, split);
        inserted.push((position, split));
        graph.blocks.insert(
            head + offset,
            Block {
                scope: stands_at.0,
                stands_at,
                way,
                phis: Vec::new(),
                nodes,
                end: End::Jump(moved_head),
                predecessors: vec![predecessor],
                loop_head: false,
                step_starts: StepStarts::default(),
                end_is_step: false,
            },
        );
    }
    for (position, split) in inserted {
        graph.blocks[moved_head.index()].predecessors[position] = split;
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

/// Whether `tag_float_uses` changes the block `block`: whether a node of
/// it reads a `Float64` it must read tagged -- a frame node's read, or
/// an operand of any node but a float operation, a `Copy` or a tagging
/// -- its end reads one, or a way out brings one to a tagged phi.
fn takes_tagged_float(graph: &Graph, block_id: BlockId) -> bool {
    let block = graph.block(block_id);
    let reads_one = block.nodes.iter().any(|node| match node {
        Node::FloatOperation { .. } | Node::Copy { .. } | Node::FloatToTagged { .. } => false,
        Node::Frame { reads, .. } => reads.iter().any(|(_, value)| graph.is_float(*value)),
        other => other
            .uses()
            .into_iter()
            .any(|operand| graph.is_float(operand)),
    });
    if reads_one
        || block
            .end
            .uses()
            .is_some_and(|operand| graph.is_float(operand))
    {
        return true;
    }
    block.successors().into_iter().any(|successor| {
        let entered = graph.block(successor);
        entered
            .predecessors
            .iter()
            .position(|predecessor| *predecessor == block_id)
            .is_some_and(|way| {
                entered
                    .phis
                    .iter()
                    .any(|phi| !graph.is_float(phi.value) && graph.is_float(phi.inputs[way]))
            })
    })
}

/// The word of the `Float` constant `float` is, if it is one's: a
/// `SmallFloat64`'s, which is made of nothing.
fn constant_word(graph: &Graph, float: ValueId) -> Option<u64> {
    match graph.defining_node(float) {
        Some(Node::FloatConstant { bits, .. }) => Some(
            Immediate::small_float(f64::from_bits(*bits))
                .expect("internal: a Float constant is a SmallFloat64's")
                .bits(),
        ),
        _ => None,
    }
}

/// The node that defines `value` as the tagged word of `float`.
fn word_of(graph: &Graph, value: ValueId, float: ValueId, program_counter: u32) -> Node {
    match constant_word(graph, float) {
        Some(word) => Node::Constant { value, word },
        None => Node::FloatToTagged {
            program_counter,
            value,
            input: float,
            cached: None,
        },
    }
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
/// inlined scope's entry, whose standing point is its sender's send: no
/// instruction of the block's scope runs there, its frame not laid yet.
/// Nothing the entry lowers -- constants, and its bindings, which take a
/// `Float64` as it is -- takes a value tagged, so no conversion is ever placed
/// there.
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
        block.step_starts.is_empty() && block.stands_at.0 == block.scope,
        "internal: no conversion is placed in an inlined scope's entry, before its frame is laid"
    );
    (0, block.stands_at.1)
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
    match successor.map(|successor| graph.block(successor).stands_at) {
        Some((scope, program_counter)) if scope == block.scope => (length, program_counter),
        // A block falls into another scope's only where an inlined scope
        // returns: its last step is the return, which has done nothing
        // before control leaves.
        _ => step_at(block, length),
    }
}

/// Converts every `Float64` a use needs tagged: an operand of any node but a
/// float operation, a binding or a conversion, a frame node's reads and the
/// word of a register blocks share among them; an end's operand; and an input
/// of a tagged phi, converted where its way leaves the predecessor. What a
/// register is bound to stays the `Float64`, which a description names in its
/// slot. Each conversion is made at the start of its use's step (`step_at`) --
/// or past the value's definition, where the step defines it -- whose
/// instruction its eden-full exit runs again, never one already done; every
/// use has its own, of which `cache_words` leaves those that make a word.
fn tag_float_uses(graph: &mut Graph) {
    for block_id in block_order(graph) {
        let index = block_id.index();
        // A block that reads no `Float64` tagged and brings none to a
        // tagged phi changes not at all: it is passed over rather than
        // copied and laid again.
        if !takes_tagged_float(graph, block_id) {
            continue;
        }
        let block = graph.block(block_id).clone();
        let length = block.nodes.len();
        let mut planned: Vec<Planned> = Vec::new();
        // The tagged value for a use of `float`, whose step begins at `start`
        // and runs `program_counter` again.
        let tagged = |graph: &mut Graph,
                      planned: &mut Vec<Planned>,
                      float: ValueId,
                      (start, program_counter): (usize, u32)|
         -> ValueId {
            let definition = graph.values[float.index()];
            let before = match definition.place {
                Place::Node(defined) if definition.block == block_id => start.max(defined + 1),
                Place::Node(_) | Place::Phi(_) => start,
            };
            let value = new_value(graph, Representation::Tagged);
            let node = word_of(graph, value, float, program_counter);
            planned.push(Planned { before, node });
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
        for (position, successor) in exits {
            let entered = graph.block(successor);
            let Some(way) = (entered.predecessors.iter()).position(|each| *each == block_id) else {
                continue;
            };
            let inputs: Vec<(usize, ValueId)> = entered
                .phis
                .iter()
                .enumerate()
                .filter(|(_, phi)| !graph.is_float(phi.value) && graph.is_float(phi.inputs[way]))
                .map(|(phi_index, phi)| (phi_index, phi.inputs[way]))
                .collect();
            // The step whose instruction an exit on the way runs again.
            let step = if position == length {
                exit_at_end(graph, &block, Some(successor))
            } else {
                step_at(&block, position)
            };
            for (phi_index, input) in inputs {
                let value = tagged(graph, &mut planned, input, step);
                graph.blocks[successor.index()].phis[phi_index].inputs[way] = value;
            }
        }
        let mut nodes = block.nodes.clone();
        for (position, node) in nodes.iter_mut().enumerate() {
            if matches!(
                node,
                Node::FloatOperation { .. } | Node::Copy { .. } | Node::FloatToTagged { .. }
            ) {
                continue;
            }
            // One word for a value the node reads twice.
            let mut words: Vec<(ValueId, ValueId)> = Vec::new();
            for operand in node.uses_mut() {
                if !graph.is_float(*operand) {
                    continue;
                }
                let float = *operand;
                let made = (words.iter()).find(|(each, _)| *each == float);
                *operand = match made {
                    Some((_, word)) => *word,
                    None => {
                        let step = step_at(&block, position);
                        let word = tagged(graph, &mut planned, float, step);
                        words.push((float, word));
                        word
                    }
                };
            }
        }
        let mut end = block.end.clone();
        if let Some(operand) = end.uses_mut()
            && graph.is_float(*operand)
        {
            let step = exit_at_end(graph, &block, None);
            *operand = tagged(graph, &mut planned, *operand, step);
        }
        // The nodes with the conversions before the old nodes they were
        // placed at, in the order they were planned at each, and the steps'
        // starts moved with them.
        planned.sort_by_key(|each| each.before);
        let mut laid = Vec::with_capacity(length + planned.len());
        let mut moved = vec![0; length + 1];
        let mut planned = planned.into_iter().peekable();
        let mut nodes = nodes.into_iter();
        for (position, slot) in moved.iter_mut().enumerate() {
            *slot = laid.len();
            while let Some(each) = planned.next_if(|each| each.before == position) {
                laid.push(each.node);
            }
            laid.extend(nodes.next());
        }
        let block = &mut graph.blocks[index];
        for (start, _) in &mut block.step_starts {
            *start = moved[*start];
        }
        block.nodes = laid;
        block.end = end;
        place_block_values(graph, index);
    }
}

/// What is known of the tagged word of a `Float64` at a point of the graph,
/// going back from it to the last node that made or read one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum KnownWord {
    /// None was made: the value was computed since.
    Nil,
    /// A `Float` constant's.
    Constant(u64),
    /// The word a tagging answered or a conversion read.
    Value(ValueId),
    /// Whatever the ways into a block bring of the word of a `Float64`
    /// there: the value, and the block's index.
    Top(ValueId, usize),
    /// The word a frame that switches in at a loop's head brings of a `Float64`
    /// there: that of a `Float` of its own.
    Entry(ValueId, usize),
}

/// Has each conversion of a `Float64` take the word an earlier one made
/// (`r[vm.machine.float-shadow]`). A word made on every way to it
/// stands for the conversion, which goes; one made on some ways alone is
/// joined with `nil` from the others, and the conversion answers it where it
/// is not `nil` (`Node::FloatToTagged`'s `cached`). A `Float64` phi's word is
/// a phi of its inputs' words, so that a loop that stores the value it found
/// last makes a word for each value it finds and none for each turn.
///
/// A frame may switch in at any loop's head with a `Float` no way of the graph
/// brings (`metadata::head_restores`), so the entry is one more way into a
/// head, and a word that lives across one is a phi there even where every way
/// of the graph brings the same. The entry fills it from the frame's own word,
/// so that nothing past the loop tests or makes one. Where the ways bring no
/// word the entry brings none either, and no phi stands for `nil`; and a
/// `Float` constant's is the constant, which the entry checks the frame for
/// (`metadata::entry_facts`).
///
/// The words are the graph's own tagged values: a phi of one is bound to no
/// register, no description names one, and one no conversion reads any more
/// is dead. A word is asked for at the tops between a conversion and its
/// value's definition alone, where the value lives, so the blocks asked
/// after are no more than the liveness walks for it.
fn cache_words(graph: &mut Graph) {
    // Where each `Float64`'s word is known, in the order of the blocks and
    // their nodes, and the conversions.
    let mut known: HashMap<ValueId, Vec<(usize, usize, KnownWord)>> = HashMap::new();
    let mut conversions: Vec<(usize, usize, ValueId, ValueId)> = Vec::new();
    // A `Float64` each word is the word of.
    let mut floats: HashMap<ValueId, ValueId> = HashMap::new();
    for (index, block) in graph.blocks.iter().enumerate() {
        for (position, node) in block.nodes.iter().enumerate() {
            let (float, word) = match node {
                Node::FloatToTagged { value, input, .. } => {
                    conversions.push((index, position, *value, *input));
                    (*input, KnownWord::Value(*value))
                }
                Node::TaggedToFloat { value, input, .. } => (*value, KnownWord::Value(*input)),
                Node::FloatConstant { value, .. } => {
                    let word = constant_word(graph, *value)
                        .expect("internal: a Float constant's node has its word");
                    (*value, KnownWord::Constant(word))
                }
                _ => match node.defined().filter(|value| graph.is_float(*value)) {
                    Some(value) => (value, KnownWord::Nil),
                    None => continue,
                },
            };
            if let KnownWord::Value(value) = word {
                floats.entry(value).or_insert(float);
            }
            known
                .entry(float)
                .or_default()
                .push((index, position, word));
        }
    }
    if conversions.is_empty() {
        return;
    }
    let before = |float: ValueId, block: usize, position: usize| {
        let nodes = known.get(&float).map_or(&[][..], Vec::as_slice);
        let past = nodes.partition_point(|(there, node, _)| (*there, *node) < (block, position));
        match past.checked_sub(1).map(|last| nodes[last]) {
            Some((there, _, word)) if there == block => word,
            _ => KnownWord::Top(float, block),
        }
    };
    // What the ways into each block asked after bring.
    let asked: Vec<KnownWord> = conversions
        .iter()
        .map(|(block, position, _, input)| before(*input, *block, *position))
        .collect();
    let mut joined: BTreeMap<KnownWord, Vec<KnownWord>> = BTreeMap::new();
    let mut pending = asked.clone();
    while let Some(word) = pending.pop() {
        let KnownWord::Top(float, index) = word else {
            continue;
        };
        if joined.contains_key(&word) {
            continue;
        }
        let block = &graph.blocks[index];
        let phi = block.phis.iter().find(|phi| phi.value == float);
        let inputs: Vec<KnownWord> = block
            .predecessors
            .iter()
            .enumerate()
            .map(|(way, predecessor)| {
                let from = graph.block(*predecessor);
                let leaves = from
                    .exit_position(BlockId::of_index(index))
                    .unwrap_or(from.nodes.len());
                let brought = phi.map_or(float, |phi| phi.inputs[way]);
                before(brought, predecessor.index(), leaves)
            })
            .collect();
        assert!(
            !inputs.is_empty(),
            "internal: a Float64 is defined on every way to its uses"
        );
        pending.extend_from_slice(&inputs);
        joined.insert(word, inputs);
    }
    let mut needed = needed_references(&joined);
    let mut entered = false;
    for (word, inputs) in &mut joined {
        if let KnownWord::Top(float, index) = *word
            && graph.blocks[index].loop_head
            && needed[word] != KnownWord::Nil
            && !matches!(graph.defining_node(float), Some(Node::FloatConstant { .. }))
        {
            inputs.push(KnownWord::Entry(float, index));
            entered = true;
        }
    }
    if entered {
        needed = needed_references(&joined);
    }
    let resolve = |word: KnownWord| needed.get(&word).copied().unwrap_or(word);
    // The merges the conversions read, through each other: each a phi.
    let mut phis: BTreeMap<KnownWord, Vec<KnownWord>> = BTreeMap::new();
    let mut pending: Vec<KnownWord> = asked.iter().map(|word| resolve(*word)).collect();
    while let Some(word) = pending.pop() {
        if !matches!(word, KnownWord::Top(..)) || phis.contains_key(&word) {
            continue;
        }
        let inputs: Vec<KnownWord> = (joined[&word].iter())
            .filter(|input| !matches!(input, KnownWord::Entry(..)))
            .map(|input| resolve(*input))
            .collect();
        pending.extend_from_slice(&inputs);
        phis.insert(word, inputs);
    }
    // The words that may be `nil`: `nil` itself, and what joins one that may
    // be.
    let mut readers: HashMap<KnownWord, Vec<KnownWord>> = HashMap::new();
    for (phi, inputs) in &phis {
        for input in inputs {
            readers.entry(*input).or_default().push(*phi);
        }
    }
    let mut uncertain = std::collections::HashSet::from([KnownWord::Nil]);
    let mut pending = vec![KnownWord::Nil];
    while let Some(word) = pending.pop() {
        for reader in readers.get(&word).into_iter().flatten() {
            if uncertain.insert(*reader) {
                pending.push(*reader);
            }
        }
    }
    let values: BTreeMap<KnownWord, ValueId> = phis
        .keys()
        .map(|phi| (*phi, new_value(graph, Representation::Tagged)))
        .collect();
    // Each conversion a word stands for, and the one that word is, found
    // along the conversions before it: a block's come in its order, and a
    // word made in another block is looked up once that is known.
    let mut replaced: HashMap<ValueId, ValueId> = HashMap::new();
    let mut claims: Vec<(usize, ValueId, ValueId)> = Vec::new();
    for ((block, position, value, input), word) in conversions.iter().zip(&asked) {
        let word = resolve(*word);
        let node = &mut graph.blocks[*block].nodes[*position];
        match word {
            KnownWord::Nil => {}
            KnownWord::Constant(word) => {
                *node = Node::Constant {
                    value: *value,
                    word,
                };
                claims.push((*block, *value, *input));
            }
            KnownWord::Entry(..) => {
                unreachable!("internal: a loop is entered from before it too")
            }
            KnownWord::Value(_) | KnownWord::Top(..) => {
                let other = match word {
                    KnownWord::Value(other) => other,
                    _ => values[&word],
                };
                if !uncertain.contains(&word) {
                    replaced.insert(*value, other);
                    claims.push((*block, *value, *input));
                } else if let Node::FloatToTagged { cached, .. } = node {
                    *cached = Some(other);
                }
            }
        }
    }
    shorten(&mut replaced);
    let word_of = |word: KnownWord, value: ValueId| FloatWord {
        float: floats[&value],
        certain: !uncertain.contains(&word),
    };
    let named = |value: ValueId| replaced.get(&value).copied().unwrap_or(value);
    // The phis, `nil` and the constants they join each made once at the end
    // of the way that brings them.
    let mut constants: HashMap<(usize, u64), ValueId> = HashMap::new();
    for (phi, inputs) in &phis {
        let KnownWord::Top(float, index) = *phi else {
            unreachable!("internal: a word's phi stands at a block's top");
        };
        let ways = graph.blocks[index].predecessors.clone();
        let inputs = inputs
            .iter()
            .zip(ways)
            .map(|(input, way)| {
                let word = match *input {
                    KnownWord::Value(value) => {
                        let word = named(value);
                        graph
                            .float_words
                            .entry(word)
                            .or_insert(word_of(*input, value));
                        return word;
                    }
                    KnownWord::Top(..) => return values[input],
                    KnownWord::Constant(word) => word,
                    KnownWord::Nil => Immediate::NIL.bits(),
                    KnownWord::Entry(..) => {
                        unreachable!("internal: no way of the graph brings a frame's own word")
                    }
                };
                *constants.entry((way.index(), word)).or_insert_with(|| {
                    debug_assert_eq!(
                        graph.block(way).successors().len(),
                        1,
                        "internal: a way into a merge leaves its block with that way alone"
                    );
                    let value = new_value(graph, Representation::Tagged);
                    let node = Node::Constant { value, word };
                    graph.blocks[way.index()].nodes.push(node);
                    value
                })
            })
            .collect();
        graph.blocks[index].phis.push(super::graph::Phi {
            register: None,
            value: values[phi],
            inputs,
            arrives: None,
        });
        graph.float_words.insert(
            values[phi],
            FloatWord {
                float,
                certain: !uncertain.contains(phi),
            },
        );
    }
    for word in &asked {
        let word = resolve(*word);
        if let KnownWord::Value(value) = word {
            graph
                .float_words
                .entry(named(value))
                .or_insert(word_of(word, value));
        }
    }
    if cfg!(any(test, debug_assertions)) {
        let claims = claims.into_iter().map(|(block, value, float)| FloatClaim {
            block: BlockId::of_index(block),
            word: named(value),
            float,
        });
        graph.float_claims = claims.collect();
    }
    replace_values(graph, &replaced);
}

/// Has each key of `replaced` name what the chain from it ends at, in as
/// many steps as there are keys.
fn shorten(replaced: &mut HashMap<ValueId, ValueId>) {
    let keys: Vec<ValueId> = replaced.keys().copied().collect();
    let mut way = Vec::new();
    for key in keys {
        let mut last = key;
        while let Some(next) = replaced.get(&last).copied() {
            way.push(last);
            last = next;
        }
        for passed in way.drain(..) {
            replaced.insert(passed, last);
        }
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::super::snapshot::SnapshotInstruction;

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
            .find(|phi| phi.register == Some(register))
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

    /// A loop that stores a `Float64` it never changes makes its word once: the
    /// word is a phi of the loop's head, `nil` before the first turn, which the
    /// one tagging in the loop answers; and past two ways that both made it,
    /// it is the word, with no tagging of its own.
    // spec: vm.machine.float-shadow
    #[test]
    fn a_word_made_before_is_taken_again() {
        let graph = represented(&tree_of_run(
            indoc! {"
                class Stored = Object new () (
                  public run = (
                    | store = Array new: 2. large = 1.0e200 * 1.0e100. index ::= 0. |
                    [index < 40] whileTrue: [
                      index > 20
                        ifTrue: [store at: 1 put: large]
                        ifFalse: [store at: 2 put: large].
                      store at: 1 put: large.
                      index:: index + 1.
                    ].
                    ^store at: 1
                  )
                )
            "},
            "run",
        ));
        let (head, body) = the_loop(&graph);
        let taggings: Vec<Option<ValueId>> = nodes(&graph)
            .filter(|(index, _)| body.contains(index))
            .filter_map(|(_, node)| match node {
                Node::FloatToTagged { cached, .. } => Some(*cached),
                _ => None,
            })
            .collect();
        let word = graph.blocks[head]
            .phis
            .iter()
            .find(|phi| phi.register.is_none())
            .expect("the word's phi")
            .value;
        assert_eq!(taggings, vec![Some(word); 2], "{graph:#?}");
        assert!(!graph.float_words[&word].certain, "{graph:#?}");
        let certain = graph.float_words.values().filter(|word| word.certain);
        assert!(certain.count() > 0, "{graph:#?}");
    }

    /// The word of a `Float64` a loop leaves alone is a phi of its head though
    /// every way of the graph brings one constant, since a frame that switches
    /// in there brings its own: present on every way, brought round the loop
    /// by itself, and answered past it with nothing tested or made.
    // spec: vm.machine.float-shadow
    #[test]
    fn a_word_across_a_loop_a_frame_may_enter_is_the_head_s_own() {
        let graph = represented(&tree_of_run(
            indoc! {"
                class Kept = Object new () (
                  public run = (
                    | value ::= 0.5. index ::= 0. |
                    index = 0 ifTrue: [value:: 0.5].
                    [index < 40] whileTrue: [index:: index + 1].
                    ^value
                  )
                )
            "},
            "run",
        ));
        let (head, _) = the_loop(&graph);
        let block = &graph.blocks[head];
        let words: Vec<&crate::jit::optimizing::graph::Phi> = (block.phis.iter())
            .filter(|phi| phi.register.is_none())
            .collect();
        let [word] = words[..] else {
            panic!("one word: {graph:#?}");
        };
        assert!(graph.float_words[&word.value].certain, "{graph:#?}");
        for (input, way) in word.inputs.iter().zip(&block.predecessors) {
            assert_eq!(
                *input == word.value,
                way.index() >= head,
                "the way back alone brings the word itself: {graph:#?}"
            );
        }
        assert!(float_to_tagged(&graph).is_empty(), "{graph:#?}");
        let answered = graph.blocks.iter().filter_map(|block| match block.end {
            End::Return { value, .. } => Some(value),
            _ => None,
        });
        assert_eq!(answered.collect::<Vec<_>>(), [word.value], "{graph:#?}");
    }

    /// A frame whose area may reach past the number a point's map names a
    /// word by is refused: around that bound a frame either names every slot,
    /// and is allocated as the replay asks, or is not compiled.
    #[cfg(ns_jit)]
    // spec: vm.machine.raw-area
    #[test]
    fn a_frame_too_wide_for_a_map_to_name_a_word_is_refused() {
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::build::build_inlined;
        use crate::jit::optimizing::liveness::intervals;
        use crate::jit::optimizing::metadata::{allocate_and_describe, verify_allocation};

        let tree = tree_of_run(
            indoc! {"
                class Stored = Object new () (
                  public run = (
                    | store = Array new: 1. large ::= 1.0e200 * 1.0e100. index ::= 0. |
                    [index < 40] whileTrue: [
                      store at: 1 put: large.
                      (index \\\\ 2) = 0 ifTrue: [large:: large + 1.0e299].
                      store at: 1 put: large.
                      index:: index + 1.
                    ].
                    ^store at: 1
                  )
                )
            "},
            "run",
        );
        let plan = plan(&tree, Speculation::Traps);
        let mut widths = [0; 2];
        for raw_start in (u32::from(u16::MAX) - 200)..=u32::from(u16::MAX) {
            let mut graph = build_inlined(&tree, &plan, Speculation::Traps);
            graph.raw_start = raw_start;
            super::choose_representations(&mut graph, Speculation::Traps);
            assert_eq!(verify(&graph), Ok(()));
            let roles = Roles::of_abi(Abi::host());
            let allocated = allocate_and_describe(&graph, &roles);
            widths[usize::from(allocated.is_some())] += 1;
            let Some((allocation, described)) = allocated else {
                continue;
            };
            assert!(raw_start + u32::from(allocation.slots) <= u32::from(u16::MAX));
            let lives = intervals(&graph, &allocation.positions.order);
            assert_eq!(
                verify_allocation(&graph, &allocation, &described, &lives),
                Ok(())
            );
        }
        assert!(widths.iter().all(|count| *count > 0), "{widths:?}");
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
    /// both argument registers are bound to that one tagged word.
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
    fn a_way_into_a_loop_that_returns_elsewhere_converts_in_a_block_of_its_own() {
        use crate::jit::float_operations::{FloatOperation, FloatReceiver};
        use crate::jit::optimizing::graph::{Block, Phi, ScopeId};
        use ns_assembler::FloatArithmetic;
        let block = |nodes: Vec<Node>, end: End, predecessors: Vec<u32>| Block {
            scope: ScopeId::ROOT,
            stands_at: (ScopeId::ROOT, 0),
            way: crate::jit::optimizing::graph::WayId::default(),
            phis: Vec::new(),
            nodes,
            end,
            predecessors: predecessors.into_iter().map(BlockId).collect(),
            loop_head: false,
            step_starts: crate::jit::optimizing::graph::StepStarts::default(),
            end_is_step: false,
        };
        let mut head = block(vec![], End::Jump(BlockId(2)), vec![0, 2]);
        head.loop_head = true;
        head.stands_at.1 = 1;
        head.phis.push(Phi {
            register: Some(1),
            value: ValueId(2),
            inputs: vec![ValueId(0), ValueId(3)],
            arrives: None,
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
                End::ReturnUnlessNil {
                    value: ValueId(1),
                    next: BlockId(1),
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
        ]);
        assert_eq!(verify(&graph), Ok(()));
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        assert!(graph.is_float(ValueId(2)), "{graph:#?}");
        let split = &graph.blocks[1];
        // The conversion, and the phi's register bound to it, as the head
        // assumes.
        assert!(
            matches!(
                split.nodes[..],
                [
                    Node::TaggedToFloat {
                        program_counter: 1,
                        input: ValueId(0),
                        value,
                    },
                    Node::Copy {
                        destination_register: 1,
                        source,
                    },
                ] if source == value
            ),
            "{graph:#?}"
        );
        assert_eq!(split.end, End::Jump(BlockId(2)));
        assert_eq!(split.predecessors, vec![BlockId(0)]);
        assert!(matches!(
            graph.blocks[0].end,
            End::ReturnUnlessNil {
                next: BlockId(1),
                ..
            }
        ));
        assert!(graph.blocks[2].loop_head);
        assert_eq!(graph.blocks[2].predecessors, vec![BlockId(1), BlockId(3)]);
        assert_eq!(graph.blocks[3].end, End::Jump(BlockId(2)));
    }

    /// A graph that computes no `Float` is left as it was built: every
    /// later pass converts, keeps or folds a `Float64`, and a copy
    /// computing none pays nothing for their walks
    /// (`docs/design/execution.md`, "What unboxed floats moved"); one the
    /// builder made without a float candidate is not even walked to find
    /// out, and every graph that holds a `Float64` had one.
    // spec: vm.machine.float-free-graph
    #[test]
    fn a_graph_without_a_float_is_left_as_built() {
        let mut unchanged = 0;
        let mut without_candidates = 0;
        for tree in inlining_corpus() {
            for speculation in [Speculation::Traps, Speculation::None] {
                let plan = plan(&tree, speculation);
                let built = crate::jit::optimizing::build::build_inlined(&tree, &plan, speculation);
                let mut represented = built.clone();
                super::choose_representations(&mut represented, speculation);
                if represented.holds_float64() {
                    assert!(built.float_candidates, "{built:#?}");
                    continue;
                }
                without_candidates += usize::from(!built.float_candidates);
                let mut expected = built;
                expected.representations_chosen = true;
                expected.float_free = true;
                assert_eq!(represented, expected);
                unchanged += 1;
            }
        }
        assert!(unchanged > 0, "the corpus holds a graph without a float");
        assert!(
            without_candidates > 0,
            "the corpus holds a graph built without a float candidate"
        );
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

    /// Two inner loops in a loop that sends: `kept` is a `Float` taken over in
    /// the first, only kept over the second, which sends nothing, and read before
    /// the next send; `found` is `nil` throughout.
    #[cfg(ns_jit)]
    const KEPT_OVER_LOOPS: &str = indoc! {"
        class Floats = () (
          public run = (
            ^{self kept: 1.5. self kept: 2.5}
          )
          kept: start = (
            |
              source ::= start + 0.5.
              kept ::= nil.
              found ::= nil.
              read ::= nil.
              round ::= 1.
              index ::= 1.
            |
            [round <= 4] whileTrue: [
              index:: 1.
              [index <= 2] whileTrue: [
                kept:: source.
                index:: index + 1.
              ].
              index:: round printString size.
              [index <= 5] whileTrue: [ index:: index + 1. ].
              read:: kept.
              round:: round + 1.
            ].
            ^{kept. found. read}
          )
        )
    "};

    /// The heads of the loops of `tree`'s root, ascending.
    #[cfg(ns_jit)]
    fn heads_of(tree: &SnapshotTree) -> Vec<u32> {
        let mut heads: Vec<u32> = (0..)
            .zip(&tree.root.instructions)
            .filter_map(|(index, instruction)| {
                instruction.jump_target().filter(|target| *target <= index)
            })
            .collect();
        heads.sort_unstable();
        heads.dedup();
        heads
    }

    /// The graph and the allocation hold where refused frames brought something
    /// in at the root's loop heads: every value has its place on every way into
    /// and round each loop, and every register read from the frame holds what
    /// the interpreter's would. Over the corpus each head's record holds every
    /// third of the registers, so that a loop meets some at its own head, some
    /// at an inner one's and some at neither; over loops that keep a `Float`
    /// for one another, each register at each head alone.
    #[cfg(ns_jit)]
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn every_graph_with_arrivals_verifies() {
        use crate::bytecode::HEADER_REGISTERS;
        use crate::jit::arrivals::{Arrived, LoopArrivals};
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::allocate::allocate;
        use crate::jit::optimizing::graph::SharingState;
        use crate::jit::optimizing::liveness::{block_order, intervals};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};

        const KINDS: [Arrived; 4] = [
            Arrived::Any,
            Arrived::SmallInteger,
            Arrived::Float,
            Arrived::Boolean,
        ];
        let holds = |tree: &SnapshotTree| {
            let graph = represented(tree);
            let lives = intervals(&graph, &block_order(&graph));
            let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::Windows64));
            let described = metadata(&graph, &allocation);
            assert_eq!(
                verify_allocation(&graph, &allocation, &described, &lives),
                Ok(()),
                "{:?} {graph:#?}",
                tree.root.arrivals
            );
        };
        let registers_of = |tree: &SnapshotTree| {
            HEADER_REGISTERS..u16::try_from(tree.root.register_count()).expect("a frame")
        };
        let states = [SharingState::Free, SharingState::Noted, SharingState::Open];
        let arrivals = |head: u32, registers, sharing| LoopArrivals {
            head,
            reached: false,
            registers,
            sharing,
        };
        let mut built = 0;
        for mut tree in inlining_corpus() {
            let heads = heads_of(&tree);
            for turn in (0..3_usize).filter(|_| !heads.is_empty()) {
                tree.root.arrivals = (heads.iter().enumerate())
                    .map(|(place, head)| {
                        let registers = registers_of(&tree)
                            .skip((turn + place) % 3)
                            .step_by(3)
                            .map(|register| {
                                let kind = (usize::from(register) + turn) % KINDS.len();
                                (register, KINDS[kind])
                            });
                        arrivals(*head, registers.collect(), states[(turn + place) % 3])
                    })
                    .collect();
                holds(&tree);
                built += 1;
            }
        }
        assert!(built > 100, "{built} graphs");
        let mut tree = tree_of_run(KEPT_OVER_LOOPS, "kept:");
        let heads = heads_of(&tree);
        assert_eq!(heads.len(), 3, "{heads:?}");
        for head in heads {
            for register in registers_of(&tree) {
                for (kind, sharing) in KINDS.into_iter().zip(states.into_iter().cycle()) {
                    tree.root.arrivals = vec![arrivals(head, vec![(register, kind)], sharing)];
                    holds(&tree);
                }
            }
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

    /// A loop whose entry check trapped in an earlier copy, which the
    /// body records (`JitSlot::entries_trapped`), is entered tagged: its
    /// phi stays tagged and nothing converts at its entry, so the next
    /// copy is not retired for it again.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_loop_whose_entry_trapped_keeps_its_phi_tagged() {
        let mut tree = tree_of_run(SLOT_STARTED, "run");
        let speculating = represented(&tree);
        let program_counters: Vec<u32> = nodes(&speculating)
            .filter_map(|(_, node)| match node {
                Node::TaggedToFloat {
                    program_counter, ..
                } => Some(*program_counter),
                _ => None,
            })
            .collect();
        assert!(!program_counters.is_empty(), "{speculating:#?}");
        tree.root.entries_trapped = program_counters;
        let graph = represented(&tree);
        let (head, _) = the_loop(&graph);
        assert!(!graph.is_float(returned_phi(&graph, head)), "{graph:#?}");
        assert!(tagged_to_float(&graph).is_empty(), "{graph:#?}");
    }

    /// A loop whose condition is a callee inlined at its head: the frame there
    /// stands at the send, in the body's own scope, for whatever is asked of it
    /// -- the check of what comes in, whether one trapped, what a frame brought.
    #[cfg(ns_jit)]
    // spec: vm.machine.float-rows-as-leaf
    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn a_loop_headed_by_an_inlined_callee_is_entered_at_its_send() {
        use crate::bytecode::HEADER_REGISTERS;
        use crate::jit::arrivals::{Arrived, LoopArrivals};
        use crate::jit::optimizing::graph::{ScopeId, SharingState};

        let source = SLOT_STARTED
            .replace("[index <= 100]", "[self goes: index]")
            .replace(
                "public run = (",
                "private goes: index = (^index <= 100) public run = (",
            );
        // A copy for the receiver that ran it takes a private send without a test.
        let mut tree = tree_of_run(&source, "run");
        let receivers = tree.sites.values().flat_map(|site| &site.arms);
        let receiver = (receivers.map(|(receiver, _)| receiver))
            .find(|receiver| !receiver.small_integer && !receiver.float)
            .cloned();
        assert!(receiver.is_some());
        tree.root_receiver.clone_from(&receiver);
        tree.root_entered = receiver;
        let speculating = represented(&tree);
        let (head, _) = the_loop(&speculating);
        assert_ne!(speculating.blocks[head].scope, ScopeId::ROOT);
        let (scope, send) = speculating.blocks[head].stands_at;
        assert_eq!(scope, ScopeId::ROOT);
        assert!(speculating.is_float(returned_phi(&speculating, head)));
        let checks = nodes(&speculating).filter_map(|(_, node)| match node {
            Node::TaggedToFloat {
                program_counter, ..
            } => Some(*program_counter),
            _ => None,
        });
        assert_eq!(checks.collect::<Vec<_>>(), [send], "{speculating:#?}");

        let is_tagged = |tree: &SnapshotTree| {
            let graph = represented(tree);
            let (head, _) = the_loop(&graph);
            !graph.is_float(returned_phi(&graph, head)) && tagged_to_float(&graph).is_empty()
        };
        tree.root.entries_trapped = vec![send];
        assert!(is_tagged(&tree));
        tree.root.entries_trapped.clear();
        let registers = u16::try_from(tree.root.register_count()).expect("a frame");
        tree.root.arrivals = vec![LoopArrivals {
            head: send,
            reached: false,
            registers: (HEADER_REGISTERS..registers)
                .map(|register| (register, Arrived::Any))
                .collect(),
            sharing: SharingState::Free,
        }];
        assert!(is_tagged(&tree));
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
            program_counter,
            graph.blocks[block].first_instruction(),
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
            stands_at: (
                ScopeId::ROOT,
                step_starts.first().map_or(0, |(_, counter)| *counter),
            ),
            way: crate::jit::optimizing::graph::WayId::default(),
            phis: Vec::new(),
            nodes,
            end,
            predecessors: predecessors.into_iter().map(BlockId).collect(),
            loop_head: false,
            step_starts: step_starts.into(),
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
                    reads: Box::new([]),
                    written: Some((3, ValueId(0))),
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
            vec![(0, 0), (1, 1), (3, 2), (6, 3)],
        )]);
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        let (_, position, program_counter) = the_tagging(&graph);
        assert_eq!((position, program_counter), (6, 3), "{graph:#?}");
        assert_eq!(
            *graph.blocks[0].step_starts,
            [(0, 0), (1, 1), (3, 2), (6, 3)]
        );
        let End::Return { value, .. } = graph.blocks[0].end else {
            panic!("a return: {graph:#?}");
        };
        assert!(
            matches!(
                graph.blocks[0].nodes[6],
                Node::FloatToTagged { value: tagged, .. } if tagged == value
            ),
            "{graph:#?}"
        );
    }

    /// Block 0 computes a `Float64`, then makes an integer fast path that
    /// falls back to block 1 and past which it reads the `Float64` tagged, on
    /// to block 3 through block 2; block 3's tagged phi takes the `Float64`;
    /// block 1 reads the `Float64` tagged too.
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
                Node::Copy {
                    destination_register: 6,
                    source: ValueId(1),
                },
                Node::ClassOf {
                    value: ValueId(7),
                    object: ValueId(1),
                },
            ],
            End::Jump(BlockId(2)),
            vec![],
            vec![(0, 1), (3, 2), (7, 3)],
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
                Node::Copy {
                    destination_register: 6,
                    source: ValueId(4),
                },
            ],
            End::Jump(BlockId(3)),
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
            vec![2, 1],
            vec![(0, 3)],
        );
        join.phis = vec![Phi {
            register: Some(6),
            value: ValueId(5),
            inputs: vec![ValueId(1), ValueId(4)],
            arrives: None,
        }];
        join.stands_at = (crate::jit::optimizing::graph::ScopeId::ROOT, 3);
        let mut way_on = stepped(vec![], End::Jump(BlockId(3)), vec![0], vec![(0, 3)]);
        way_on.end_is_step = false;
        let graph = Graph::from_blocks(vec![fast_path, fallback, way_on, join]);
        assert_eq!(verify(&graph), Ok(()));
        graph
    }

    /// The tagging block 0 makes past its fast path is not made on the way the
    /// fallback leaves by: block 1, though block 0 dominates it, makes its own.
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

    /// A type-case on a `Float64` whose arms meet again leaves the merge
    /// one way in once it folds: the merge's phi goes, its uses reading
    /// the value the way brings, and the graph allocates.
    #[cfg(ns_jit)]
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_merge_a_fold_leaves_one_way_in_keeps_no_phi() {
        use crate::jit::optimizing::graph::{Phi, ScopeId};
        use crate::mixin::DispatchId;
        let float = DispatchId::from_counter(DispatchId::FIRST_MINTED + 1);
        let word = crate::heap::Immediate::small_float(0.5)
            .expect("a SmallFloat64")
            .bits();
        let arm = |defined: u32| {
            stepped(
                vec![
                    Node::Constant {
                        value: ValueId(defined),
                        word: 1,
                    },
                    Node::Copy {
                        destination_register: 4,
                        source: ValueId(defined),
                    },
                ],
                End::Jump(BlockId(3)),
                vec![0],
                vec![(0, 1)],
            )
        };
        let mut merge = stepped(
            vec![],
            End::Return {
                value: ValueId(3),
                register: 4,
            },
            vec![1, 2],
            vec![(0, 2)],
        );
        merge.phis.push(Phi {
            register: Some(4),
            value: ValueId(3),
            inputs: vec![ValueId(1), ValueId(2)],
            arrives: None,
        });
        let mut graph = Graph::from_blocks(vec![
            stepped(
                vec![Node::Constant {
                    value: ValueId(0),
                    word,
                }],
                End::TypeCase {
                    program_counter: 0,
                    scope: ScopeId::ROOT,
                    receiver: ValueId(0),
                    arms: vec![(float, BlockId(1))],
                    fall_through: Some(BlockId(2)),
                    site: 0,
                },
                vec![],
                vec![(0, 0)],
            ),
            arm(1),
            arm(2),
            merge,
        ]);
        graph.float_guard = Some(float);
        assert_eq!(verify(&graph), Ok(()));
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        assert_eq!(graph.blocks.len(), 3, "{graph:#?}");
        assert!(graph.blocks[2].phis.is_empty(), "{graph:#?}");
        assert_eq!(
            graph.blocks[2].end,
            End::Return {
                value: ValueId(1),
                register: 4,
            }
        );
        let roles =
            crate::jit::macro_assembler::Roles::of_abi(crate::jit::macro_assembler::Abi::host());
        graph.scopes = vec![crate::jit::optimizing::graph::GraphScope::alone(20)];
        super::super::metadata::allocate_and_describe(&graph, &roles);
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
        let returned = End::Return {
            value: ValueId(0),
            register: 3,
        };
        let type_case = stepped(
            vec![Node::Constant {
                value: ValueId(0),
                word,
            }],
            End::TypeCase {
                program_counter: 1,
                scope: ScopeId::ROOT,
                receiver: ValueId(0),
                arms: vec![(float, BlockId(1))],
                fall_through: Some(BlockId(3)),
                site: 0,
            },
            vec![0],
            vec![(0, 1)],
        );
        let mut arm = stepped(vec![], returned.clone(), vec![2], vec![(0, 3)]);
        arm.loop_head = true;
        let mut graph = Graph::from_blocks(vec![
            stepped(vec![], End::Jump(BlockId(2)), vec![], vec![(0, 0)]),
            arm,
            type_case,
            stepped(vec![], returned, vec![2], vec![(0, 2)]),
        ]);
        graph.float_guard = Some(float);
        assert_eq!(verify(&graph), Ok(()));
        super::choose_representations(&mut graph, Speculation::Traps);
        assert_eq!(verify(&graph), Ok(()), "{graph:#?}");
        let End::TypeCase { receiver, .. } = graph.blocks[2].end else {
            panic!("the type-case stays: {graph:#?}");
        };
        assert!(!graph.is_float(receiver), "{graph:#?}");
    }
    const ACROSS_A_SEND: &str = indoc! {"
        class Floats = () (
          public run = (
            ^self accumulate: 100
          )
          public add: left to: right = (
            ^left + right
          )
          public accumulate: count = (
            | sum index x |
            sum:: 0.5.
            index:: 0.
            [index < count] whileTrue: [
              x:: sum * 2.0.
              sum:: x + x sin.
              sum:: self add: x to: sum.
              index:: index + 1].
            ^sum
          )
        )
    "};

    /// An accumulator's `Float64` computed before a `sin` send and read after
    /// it stays one value across the send: nothing past the body's entry reads
    /// a register's frame word, the addition takes the value itself, and the
    /// graph verifies.
    // spec: vm.machine.raw-area
    #[test]
    fn an_accumulator_across_a_send_stays_one_float64() {
        let graph = represented(&tree_of_run(ACROSS_A_SEND, "accumulate:"));
        assert!(
            nodes(&graph)
                .all(|(index, node)| index == 0 || !matches!(node, Node::FrameRead { .. })),
            "{graph:#?}"
        );
        let added_floats = nodes(&graph).any(|(_, node)| {
            matches!(
                node,
                Node::FloatOperation { receiver, argument: Some(argument), .. }
                    if graph.is_float(*receiver) && !graph.is_float(*argument)
            )
        });
        assert!(added_floats, "`x + x sin` adds the kept x: {graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
    }

    /// A `Float64` local live across the making of a block that escapes
    /// into a slot, and so is made, and that reaches no local.
    const ESCAPING: &str = indoc! {"
        class Floats = (
          |
            public saved
          |
        ) (
          public run = (
            ^self capture: 1.5
          )
          public capture: start = (
            | x |
            x:: start * 2.0.
            saved:: [self].
            ^x + 1.0
          )
        )
    "};

    /// `ESCAPING` with a block that writes `x` by reference, made for a
    /// receiver that is no Boolean and stored by it.
    const SHARING: &str = indoc! {"
        class Floats = (
          | keeper = Keeper new. |
        ) (
          class Keeper = (
            | kept |
          ) (
            public ifTrue: aBlock = (
              kept:: aBlock
            )
          )
          public run = (
            ^self capture: 1.5
          )
          public capture: start = (
            | x |
            x:: start * 2.0.
            keeper ifTrue: [x:: x + 1.0].
            ^x + 1.0
          )
        )
    "};

    fn makes_a_block(node: &Node) -> bool {
        matches!(
            node,
            Node::Frame {
                instruction: SnapshotInstruction::MakeClosure { .. },
                ..
            }
        )
    }

    /// How many blocks `graph` makes, and whether an operation after `x`'s
    /// product reads the product itself.
    fn closures_and_reuse(graph: &Graph) -> (usize, bool) {
        let closures = nodes(graph).filter(|(_, node)| makes_a_block(node)).count();
        let operations: Vec<(ValueId, Vec<ValueId>)> = nodes(graph)
            .filter_map(|(_, node)| match node {
                Node::FloatOperation { value, .. } => Some((*value, node.uses())),
                _ => None,
            })
            .collect();
        assert_eq!(operations.len(), 2, "{graph:#?}");
        let (product, _) = operations[0];
        let reused = operations.iter().any(|(_, uses)| uses.contains(&product));
        (closures, reused)
    }

    /// A graph that makes a block of the body's own scope and does not say
    /// that it may is refused, as is one that says so of the block but not
    /// that it names registers by reference; one that says so and makes none
    /// is taken, since a fold may have cut the block off.
    #[cfg(ns_jit)]
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn the_replay_refuses_a_block_the_graph_does_not_say_it_makes() {
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::allocate::allocate;
        use crate::jit::optimizing::liveness::{block_order, intervals};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};
        use crate::jit::optimizing::verify::VerifyError;

        let replayed_saying = |source: &str, said: (bool, bool)| {
            let mut graph = represented(&tree_of_run(source, "capture:"));
            let made = graph.makes_own_block();
            assert_eq!((graph.reifying, graph.retaining), made);
            (graph.reifying, graph.retaining) = said;
            let lives = intervals(&graph, &block_order(&graph));
            let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::Windows64));
            let described = metadata(&graph, &allocation);
            let verdict = verify_allocation(&graph, &allocation, &described, &lives);
            (made, verdict)
        };
        let undeclared = Err(VerifyError::OwnBlockUndeclared);
        for (source, made) in [(ESCAPING, (true, false)), (SHARING, (true, true))] {
            assert_eq!(replayed_saying(source, made), (made, Ok(())));
            assert_eq!(
                replayed_saying(source, (false, false)),
                (made, undeclared.clone())
            );
        }
        assert_eq!(
            replayed_saying(SHARING, (true, false)),
            ((true, true), undeclared)
        );
        let without = ESCAPING.replace("saved:: [self]", "saved:: self");
        assert_eq!(
            replayed_saying(&without, (true, false)),
            ((false, false), Ok(()))
        );
    }

    /// What the float operations read, apart by whether a block
    /// shares the body's registers there.
    fn read_by_float_operations(graph: &Graph) -> [Vec<Vec<ValueId>>; 2] {
        let mut read = [Vec::new(), Vec::new()];
        for (block, node) in nodes(graph) {
            if let Node::FloatOperation { .. } = node {
                let shares = !graph.shared_in(BlockId::of_index(block)).is_empty();
                read[usize::from(shares)].push(node.uses());
            }
        }
        read
    }

    /// The products `graph` computes, in order.
    fn float_results(graph: &Graph) -> Vec<ValueId> {
        nodes(graph)
            .filter_map(|(_, node)| match node {
                Node::FloatOperation { value, .. } => Some(*value),
                _ => None,
            })
            .collect()
    }

    /// A register a block names by reference holds its variable alone once the
    /// block was made: `x + 1.0` then adds what `x`'s frame word holds, which the
    /// block could have written, read there, never the product bound before;
    /// where none was made it reads no word.
    // spec: vm.machine.raw-area
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_register_a_block_shares_keeps_its_frame_read() {
        let graph = represented(&tree_of_run(SHARING, "capture:"));
        let product = float_results(&graph)[0];
        let [before, after] = read_by_float_operations(&graph);
        let ([_, _], [after]) = (&before[..], &after[..]) else {
            panic!("the sum on both ways: {graph:#?}");
        };
        assert!(!after.contains(&product), "{graph:#?}");
        let reads: Vec<bool> = nodes(&graph)
            .filter(|(_, node)| {
                matches!(node, Node::FrameRead { register, .. } if graph.shared.contains(*register))
            })
            .map(|(block, _)| !graph.shared_in(BlockId::of_index(block)).is_empty())
            .collect();
        assert!(!reads.is_empty());
        assert!(reads.iter().all(|past| *past), "{graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
        let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
        let graph = represented(&tree_of_run(SHARING, "capture:"));
        assert_eq!(closures_and_reuse(&graph), (1, false), "{graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
    }

    /// Beside a register a block shares, one no block names stays unboxed
    /// across the block's making.
    // spec: vm.machine.raw-area
    #[test]
    fn a_register_beside_a_shared_one_is_kept() {
        let source = SHARING
            .replace("| x |", "| x y |")
            .replace("x:: start * 2.0.", "x:: start * 2.0. y:: start * 3.0.")
            .replace("^x + 1.0", "^x + y");
        let graph = represented(&tree_of_run(&source, "capture:"));
        assert!(!graph.shared.is_empty(), "{graph:#?}");
        let results = float_results(&graph);
        let (shared, beside) = (results[0], results[1]);
        let [_, after] = read_by_float_operations(&graph);
        let [read] = &after[..] else {
            panic!("one sum past the block: {graph:#?}");
        };
        assert!(
            read.contains(&beside) && !read.contains(&shared),
            "{graph:#?}"
        );
        assert_eq!(verify(&graph), Ok(()));
    }

    /// A register no block names stays unboxed across the making of one, as
    /// in a method that makes none.
    // spec: vm.machine.raw-area
    #[test]
    fn a_register_no_block_names_is_kept_where_a_block_is_made() {
        let graph = represented(&tree_of_run(ESCAPING, "capture:"));
        assert!(graph.shared.is_empty());
        assert_eq!(closures_and_reuse(&graph), (1, true), "{graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
    }

    /// Of the merges a word is asked for at, one word reaches some and two
    /// reach the others: a phi that joins one with itself, phis
    /// that join it with each other, and one behind them are that one; a phi
    /// that joins two is needed, as are phis in a cycle two come into, and
    /// what joins only a needed phi is that phi.
    #[test]
    fn a_phi_is_needed_where_two_words_reach_it() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        enum Name {
            Word(u32),
            Merge(u32),
        }
        let value = Name::Word;
        let phi = Name::Merge;
        let joined = std::collections::BTreeMap::from([
            // One word around a loop.
            (phi(1), vec![value(0), phi(1)]),
            // Two phis that join each other, each entered with it.
            (phi(2), vec![phi(1), phi(3)]),
            (phi(3), vec![value(0), phi(2)]),
            (phi(4), vec![phi(3), phi(2), phi(4)]),
            // Two in a cycle, one word coming into each.
            (phi(5), vec![value(0), phi(6)]),
            (phi(6), vec![value(1), phi(5)]),
            // Behind a needed one.
            (phi(8), vec![phi(6), phi(9)]),
            (phi(9), vec![phi(8), phi(9)]),
            (phi(10), vec![phi(6), phi(5)]),
        ]);
        let needed = super::needed_references(&joined);
        for (block, expected) in [
            (1, value(0)),
            (2, value(0)),
            (3, value(0)),
            (4, value(0)),
            (5, phi(5)),
            (6, phi(6)),
            (8, phi(6)),
            (9, phi(6)),
            (10, phi(10)),
        ] {
            assert_eq!(needed[&phi(block)], expected, "the phi of block {block}");
        }
    }

    /// A loop's phi whose one way back brings it itself is a `Float64` for
    /// nothing but speculation, and tagged, until a pass has relied on its
    /// being one: from then on it stays one.
    // spec: vm.machine.relied-on-float-stays
    #[test]
    fn a_phi_a_pass_relied_on_stays_a_float() {
        use crate::jit::optimizing::graph::Phi;
        let entry = stepped(
            vec![Node::FrameRead {
                register: 3,
                value: ValueId(0),
            }],
            End::Jump(BlockId(1)),
            vec![],
            vec![(0, 0)],
        );
        let mut head = stepped(vec![], End::Jump(BlockId(1)), vec![0, 1], vec![(0, 1)]);
        head.loop_head = true;
        head.phis.push(Phi {
            register: Some(3),
            value: ValueId(1),
            inputs: vec![ValueId(0), ValueId(1)],
            arrives: None,
        });
        let mut graph = Graph::from_blocks(vec![entry, head]);
        super::choose_phi_representations(&mut graph, Speculation::Traps, false);
        assert!(!graph.is_float(ValueId(1)), "{graph:#?}");
        graph.values[1].representation = Representation::Float64;
        super::choose_phi_representations(&mut graph, Speculation::Traps, true);
        assert!(graph.is_float(ValueId(1)), "{graph:#?}");
    }

    /// A conversion a fold placed whose input a later choice made a `Float64`
    /// goes, its uses reading the input.
    // spec: vm.machine.relied-on-float-stays
    #[test]
    fn a_conversion_of_a_float_goes() {
        let mut graph = Graph::from_blocks(vec![stepped(
            vec![
                Node::FloatConstant {
                    value: ValueId(0),
                    bits: 0.5_f64.to_bits(),
                },
                Node::TaggedToFloat {
                    program_counter: 0,
                    value: ValueId(1),
                    input: ValueId(0),
                },
                Node::Copy {
                    destination_register: 4,
                    source: ValueId(1),
                },
            ],
            End::Return {
                value: ValueId(1),
                register: 4,
            },
            vec![],
            vec![(0, 0), (3, 1)],
        )]);
        for value in &mut graph.values {
            value.representation = Representation::Float64;
        }
        super::choose_phi_representations(&mut graph, Speculation::Traps, true);
        assert!(tagged_to_float(&graph).is_empty(), "{graph:#?}");
        let End::Return { value, .. } = graph.blocks[0].end else {
            panic!("a return: {graph:#?}");
        };
        assert_eq!(value, ValueId(0), "{graph:#?}");
    }
}
