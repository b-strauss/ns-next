//! The checks every graph `build` makes passes (`docs/design/execution.md`,
//! "One tier, an SSA graph, the macro assembler"): a later pass reads a
//! value only where it is defined, and a phi has an input for each way in.
//! The rules apply to the blocks reachable from block 0; an unreachable
//! block never runs.
use std::collections::{HashMap, HashSet};

use super::graph::{
    Block, BlockId, End, FloatClaim, Graph, HeaderBinding, Node, OwnClass, Place, Representation,
    ScopeId, SharingState, ValueId, ValueKind,
};
use super::snapshot::SnapshotInstruction;
use crate::heap::Immediate;

/// What `verify` refuses in a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VerifyError {
    /// An edge of `block` names a block the graph does not hold.
    MissingBlock { block: BlockId, target: BlockId },
    /// `block`'s predecessors are not the blocks with an edge to it.
    PredecessorsDisagree { block: BlockId },
    /// `block` ends as no node of it lets it: an `End::Frame` or
    /// `End::FrameJump` after anything but a frame node that ends that
    /// way, or a frame node that does not fall through before its block's
    /// last node.
    NoEnd { block: BlockId },
    /// `value` is defined twice, or not where the value table says.
    DefinedTwice { value: ValueId },
    /// `value`, read in `block`, is defined in no block reachable from
    /// block 0.
    Undefined { value: ValueId, block: BlockId },
    /// `value`, read in `block`, is defined where it does not dominate
    /// the read.
    NotDominated { value: ValueId, block: BlockId },
    /// The phi defining `value` in `block` has not one input per
    /// predecessor.
    PhiInputs { block: BlockId, value: ValueId },
    /// `register`, which a description may name at the top of `block`, is
    /// bound to one value there and to another on a way in, or a way brings a
    /// phi of it other than what the register holds on that way: the compile
    /// would describe a value the interpreter does not hold.
    BindingDisagrees { register: u16, block: BlockId },
    /// A use, a move or a store at `position` does not find `value` where
    /// the allocation says it is (`metadata::verify_allocation`).
    Misplaced { value: ValueId, position: u32 },
    /// The interrupt point at `position` names the frame word `slot` to the
    /// collector, which holds no tagged word there the code goes on with:
    /// a `Float64`'s bits, a word an earlier collection left as it was, or
    /// nothing. The collector would take it for a value and trace it.
    NamedWithoutWord { slot: u16, position: u32 },
    /// At `position`, the code reads `register`'s own frame word where it does
    /// not hold the register's value, or stores into it another than the
    /// register's, or into that of a register no block shares.
    StaleFrameWord { register: u16, position: u32 },
    /// The interrupt point at `program_counter` does not find `register`'s
    /// value, or the block the compile eliminated it holds, where its metadata
    /// says.
    Unplaced { register: u16, program_counter: u32 },
    /// The metadata of the interrupt point at `program_counter` is not
    /// what the allocation leaves there.
    MetadataDisagrees { program_counter: u32 },
    /// The description of the interrupt point at `program_counter`, read
    /// back, is not what the frame is there.
    DescriptionDisagrees { program_counter: u32 },
    /// Control from `predecessor` enters `successor` with a value, a
    /// binding or a frame word other than `successor`'s entry assumes.
    EdgeDisagrees {
        predecessor: BlockId,
        successor: BlockId,
    },
    /// `value`, live past the leaf call at `position`, is kept in a
    /// register the call clobbers.
    LeafClobbered { value: ValueId, position: u32 },
    /// A move or a definition at `position` names a register no value may
    /// be allocated to.
    NotAllocatable { position: u32 },
    /// `value` is said to be of a kind (`ValueKind`) its definition does
    /// not guarantee: a test the code leaves out for it would be wrong.
    KindUnfounded { value: ValueId },
    /// `value` is held otherwise than its definition makes it or than a
    /// use of it takes it (`Representation`): raw bits read as a tagged
    /// word, or a tagged word as a double.
    RepresentationDisagrees { value: ValueId },
    /// A frame node of `block` reads or writes other than its own
    /// instruction's registers where its scope lies, or names a scope
    /// other than its block's or none of the graph's: its template, whose
    /// registers are numbered in the scope, would name another register than
    /// the graph bound.
    OutOfScope { block: BlockId },
    /// The graph makes a block of the body's own scope, or one that names
    /// registers by reference, and does not say that it may
    /// (`Graph::reifying`, `Graph::retaining`): its returns would leave an
    /// object married to a frame that is gone, or drop the registers a block
    /// still reads.
    OwnBlockUndeclared,
    /// `value`, a cached word (`Graph::float_words`), may be the word of
    /// another value than its `Float64`, or `nil` though it is said to be the
    /// word on every way, or is a phi of no register and no cached word: a
    /// conversion answering it would answer another value
    /// (`r[vm.machine.float-shadow]`).
    CachedWordAmiss { value: ValueId },
    /// Control from `predecessor` enters `successor`, where `scope` shares its
    /// registers otherwise than what `predecessor` left it with: the way that
    /// shares them has a way back, or began without a making.
    WaysDisagree {
        predecessor: BlockId,
        successor: BlockId,
        scope: ScopeId,
    },
    /// `predecessor` leads to `successor`, whose ways in each owe it what it
    /// assumes, and has no place for that on this way alone
    /// (`Block::may_enter_a_merge`): the moves would be made on another way
    /// too, or left out, and the merge read registers nothing was put in.
    WayWithoutRoom {
        predecessor: BlockId,
        successor: BlockId,
    },
    /// The allocation's positions, blocks or interrupt points are not the
    /// graph's, or not the metadata's.
    Unaligned,
    /// `value` is a `Float64` in a graph said to hold none
    /// (`Graph::float_free`): the liveness and the allocation, which skip
    /// the float register class for such a graph, would hold its raw bits
    /// as a tagged word.
    FloatInFloatFreeGraph { value: ValueId },
}

/// How far `represent::choose_representations` has come with a graph,
/// which decides what `check_representations` holds its values to: each
/// pass of it is verified at the stage it leaves the graph in, so that a
/// pass that breaks a rule is the one refused, not the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// As built: every value is tagged.
    Built,
    /// The float operations and the `Float` constants are `Float64`s, the
    /// phis not chosen yet, or no longer: a fold or the repair changed
    /// their inputs, and they are chosen again next. A use may still read
    /// a `Float64` that needs it tagged.
    PhisPending,
    /// As `PhisPending`, the phis chosen: a `Float64` phi's every input is
    /// one, but on a way into a loop from before it, which its entry
    /// converts, and a tagged phi may take one, tagged on its way later.
    PhisChosen,
    /// Every way into a `Float64` phi brings a `Float64`; a use may still
    /// read one that needs it tagged.
    EntriesConverted,
    /// Every value is held as its definition makes it and as each of its
    /// uses takes it.
    Chosen,
}

/// Checks that every value is defined once, every use is dominated by its
/// definition, every way into a block brings each register the value the
/// block's top binds it to, every phi has one input per predecessor and every
/// block reachable from block 0 ends as its nodes allow, its edges naming
/// blocks that exist and its predecessors those with an edge to it.
pub(crate) fn verify(graph: &Graph) -> Result<(), VerifyError> {
    let stage = if graph.representations_chosen {
        Stage::Chosen
    } else {
        Stage::Built
    };
    verify_at(graph, stage)
}

/// `verify`, the representations held to what `stage` makes them.
pub(crate) fn verify_at(graph: &Graph, stage: Stage) -> Result<(), VerifyError> {
    let block_count = graph.blocks.len();
    if block_count == 0 {
        return Ok(());
    }
    // Every edge names a block, so that what follows may index by it.
    for (index, block) in graph.blocks.iter().enumerate() {
        for target in block.successors() {
            if target.index() >= block_count {
                return Err(VerifyError::MissingBlock {
                    block: BlockId::of_index(index),
                    target,
                });
            }
        }
    }
    let successors: Vec<Vec<usize>> = graph
        .blocks
        .iter()
        .map(|block| block.successors().into_iter().map(BlockId::index).collect())
        .collect();
    let dominators = immediate_dominators(&successors);
    let reachable = |index: usize| dominators[index].is_some();
    check_predecessors(graph, &successors, &reachable)?;
    for (index, block) in graph.blocks.iter().enumerate() {
        if reachable(index) {
            check_end(block, BlockId::of_index(index))?;
        }
    }
    check_definitions(graph, &reachable)?;
    let segments = SegmentDominators::of_graph(graph);
    // Whether `value` may be read in `block` before its node at
    // `position`: a phi of the block precedes every node, and a value of
    // another block is read only where every way there passed its
    // definition -- not through a fallback that left its block before it
    // (`SegmentDominators`). A value of a removed block
    // (`BlockId::REMOVED`) is defined nowhere.
    let available = |value: ValueId, block: usize, position: usize| -> Result<(), VerifyError> {
        let block_id = BlockId::of_index(block);
        let undefined = VerifyError::Undefined {
            value,
            block: block_id,
        };
        let Some(definition) = graph.values.get(value.index()) else {
            return Err(undefined);
        };
        let defining = definition.block.index();
        if defining >= block_count || !reachable(defining) {
            return Err(undefined);
        }
        let before = match definition.place {
            Place::Phi(_) => true,
            Place::Node(index) => index < position,
        };
        let dominated = if defining == block {
            before
        } else {
            segments.dominates(
                segments.defined_at(defining, definition.place),
                segments.read_at(block, position),
            )
        };
        if dominated {
            Ok(())
        } else {
            Err(VerifyError::NotDominated {
                value,
                block: block_id,
            })
        }
    };
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        let block_id = BlockId::of_index(index);
        for phi in &block.phis {
            if phi.inputs.len() != block.predecessors.len() {
                return Err(VerifyError::PhiInputs {
                    block: block_id,
                    value: phi.value,
                });
            }
            // An input is read where control leaves its predecessor for
            // this block.
            for (input, predecessor) in phi.inputs.iter().zip(&block.predecessors) {
                let leaving = graph
                    .block(*predecessor)
                    .exit_position(block_id)
                    .expect("internal: the predecessors were checked against the edges");
                available(*input, predecessor.index(), leaving)?;
            }
        }
        for (position, node) in block.nodes.iter().enumerate() {
            for value in node.uses() {
                available(value, index, position)?;
            }
        }
        if let Some(value) = block.end.uses() {
            available(value, index, block.nodes.len())?;
        }
    }
    check_kinds(graph, &reachable)?;
    check_representations(graph, &reachable, stage)?;
    let float_words = FloatWords::of_graph(graph);
    check_float_words(graph, &float_words)?;
    check_scopes(graph, &reachable)?;
    check_ways(graph, &reachable)?;
    check_room(graph, &reachable)?;
    check_bindings(graph, &float_words)
}

/// Every way into a block, a way back into a loop's head among them, brings
/// each register the value the block's top binds it to
/// (`liveness::entry_bindings`), a phi's register the phi's input, or the
/// `Float64` that input is the word of: what every description from there on
/// names of the register.
fn check_bindings(graph: &Graph, float_words: &FloatWords<'_>) -> Result<(), VerifyError> {
    let order = super::liveness::block_order(graph);
    let positions = super::liveness::Positions::of_graph(graph, &order);
    let register_count = super::liveness::named_registers(graph);
    let entries = super::liveness::entry_bindings(graph, &positions, register_count);
    let enters = |bindings: &super::liveness::Bindings, from: BlockId, into: BlockId| {
        let block = graph.block(into);
        let Some(way) = (block.predecessors.iter()).position(|each| *each == from) else {
            return Err(VerifyError::PredecessorsDisagree { block: into });
        };
        let inputs: HashMap<ValueId, ValueId> = (block.phis.iter())
            .map(|phi| (phi.value, phi.inputs[way]))
            .collect();
        let entry = entries.all_at(into).unwrap_or_default();
        for (register, (assumed, brought)) in (0..).zip(entry.into_iter().zip(bindings)) {
            let expected = assumed.map(|value| inputs.get(&value).copied().unwrap_or(value));
            let agrees = match (expected, *brought) {
                (None, _) => true,
                (Some(expected), Some(brought)) => {
                    brought == expected || float_words.is_word_of(expected, brought)
                }
                (Some(_), None) => false,
            };
            if !agrees {
                return Err(VerifyError::BindingDisagrees {
                    register,
                    block: into,
                });
            }
        }
        Ok(())
    };
    for id in &order {
        let Some(mut bindings) = entries.all_at(*id) else {
            continue;
        };
        let block = graph.block(*id);
        for (position, node) in block.nodes.iter().enumerate() {
            if let Some(fallback) = node.fallback()
                && block.exit_position(fallback) == Some(position)
            {
                enters(&bindings, *id, fallback)?;
            }
            super::liveness::bind(&mut bindings, node, graph.shared_in(*id));
        }
        for successor in block.end.successors() {
            enters(&bindings, *id, successor)?;
        }
    }
    Ok(())
}

/// Every way into a block keeps what each scope of its way shares, raised by
/// what the block before made and by nothing else, never back: a scope around
/// both stands past its last making on every way there, and one the way enters
/// begins sharing nothing. A frame that arrives, on a way nothing runs, may
/// share what no block of the code made (`End::Arrival`).
fn check_ways(graph: &Graph, reachable: &dyn Fn(usize) -> bool) -> Result<(), VerifyError> {
    if graph.ways.len() == 1 {
        return Ok(());
    }
    let mut arrives = vec![false; graph.blocks.len()];
    for block in &graph.blocks {
        if let End::Arrival { arriving, .. } = block.end {
            arrives[arriving.index()] = true;
        }
    }
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        let id = BlockId::of_index(index);
        let made: Vec<(ScopeId, SharingState)> = (block.nodes.iter())
            .filter_map(|node| match node {
                Node::EliminatedBlock { block: made, .. } => {
                    let retains = (graph.scope(block.scope).makes.iter())
                        .any(|known| known.block == *made && known.retains);
                    retains.then_some((block.scope, SharingState::Noted))
                }
                Node::Frame {
                    scope: ScopeId::ROOT,
                    instruction: instruction @ SnapshotInstruction::MakeClosure { .. },
                    ..
                } => (instruction.retains()).then_some((ScopeId::ROOT, SharingState::Open)),
                _ => None,
            })
            .collect();
        let made = |scope: ScopeId| {
            let own = made.iter().filter(|(maker, _)| *maker == scope);
            own.map(|(_, state)| *state).max().unwrap_or_default()
        };
        for successor in block.successors() {
            let entered = graph.block(successor);
            for (scope, state) in &graph.ways[entered.stands_at.way().0 as usize].states {
                // At an inlined scope's entry its frame is not laid yet.
                let begins = entered.scope == *scope && entered.stands_at.scope() != *scope;
                let left = graph.state_in(id, *scope).filter(|_| !begins);
                let agrees = match left {
                    Some(left) => {
                        *state == left.max(made(*scope)) || arrives[index] && *state >= left
                    }
                    None => *state == SharingState::Free,
                };
                if !agrees {
                    return Err(VerifyError::WaysDisagree {
                        predecessor: id,
                        successor,
                        scope: *scope,
                    });
                }
            }
        }
    }
    Ok(())
}

/// Every frame node of a graph that knows its scopes belongs to its
/// block's scope and reads and writes its own instruction's registers
/// where that scope lies, each within the registers the scope's body
/// names, and, in an inlined scope, whose header nobody writes, the header
/// words its template reads (`SnapshotInstruction::header_read`), of which the
/// body's own scope has the current class where its frame holds it.
fn check_scopes(graph: &Graph, reachable: &dyn Fn(usize) -> bool) -> Result<(), VerifyError> {
    if graph.scopes.is_empty() {
        return Ok(());
    }
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        let out_of_scope = VerifyError::OutOfScope {
            block: BlockId::of_index(index),
        };
        if block.scope.0 as usize >= graph.scopes.len() {
            return Err(out_of_scope);
        }
        for node in &block.nodes {
            let Node::Frame {
                scope,
                instruction,
                reads,
                written,
                ..
            } = node
            else {
                continue;
            };
            if *scope != block.scope {
                return Err(out_of_scope);
            }
            let owner = graph.scope(*scope);
            let physical = |register: u16| {
                register
                    .checked_add(owner.offset)
                    .filter(|physical| *physical < owner.top())
            };
            let mut expected: Option<Vec<u16>> = instruction
                .registers_read()
                .into_iter()
                .map(physical)
                .collect();
            let header = instruction.header_read();
            if *scope == ScopeId::ROOT && header.current_class && graph.own_class != OwnClass::Held
            {
                return Err(out_of_scope);
            }
            if *scope != ScopeId::ROOT
                && let Some(expected) = &mut expected
            {
                let receiver = owner.header_register(HeaderBinding::Receiver);
                expected.extend(header.receiver.then_some(receiver));
                let class = owner.header_register(HeaderBinding::CurrentClass);
                expected.extend(header.current_class.then_some(class));
            }
            let read: Vec<u16> = reads.iter().map(|(register, _)| *register).collect();
            let expected_written = instruction.register_written().map(physical);
            if expected != Some(read)
                || expected_written.flatten() != written.map(|(register, _)| register)
            {
                return Err(out_of_scope);
            }
        }
    }
    Ok(())
}

/// Every value of a known kind is defined by what guarantees it: an
/// integer fast path or a constant of the kind, or a phi whose every input
/// is of it -- since the code tests nothing of such a value.
fn check_kinds(graph: &Graph, reachable: &dyn Fn(usize) -> bool) -> Result<(), VerifyError> {
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        for phi in &block.phis {
            let kind = graph.kind(phi.value);
            let founded = kind == ValueKind::Unknown
                || phi.inputs.iter().all(|input| {
                    graph
                        .values
                        .get(input.index())
                        .is_some_and(|definition| definition.kind == kind)
                });
            if !founded {
                return Err(VerifyError::KindUnfounded { value: phi.value });
            }
        }
        for node in &block.nodes {
            if let Some(value) = node.defined() {
                let kind = graph.kind(value);
                if kind != ValueKind::Unknown && kind != node.kind() {
                    return Err(VerifyError::KindUnfounded { value });
                }
            }
        }
    }
    Ok(())
}

/// Every value is held as its definition makes it and as each of its uses
/// takes it (`docs/design/execution.md`, "Numbers"): before the
/// representations are chosen every value is tagged; after, a float
/// operation's result is a `Float64` exactly where it answers a `Float`.
/// A `Float64` is defined by such an operation, a `Float` constant, the
/// checked conversion at a loop's entry or a phi whose every input is one,
/// and is of no known kind; it is read only by a float operation, which
/// takes either representation, a binding, which emits nothing, the
/// conversion that tags it and a `Float64` phi. Every other value, and
/// every other read, is tagged. A graph the representations pass is still
/// working on is held to what `stage` says of it.
fn check_representations(
    graph: &Graph,
    reachable: &dyn Fn(usize) -> bool,
    stage: Stage,
) -> Result<(), VerifyError> {
    let float = |value: ValueId| {
        graph
            .values
            .get(value.index())
            .is_some_and(|definition| definition.representation == Representation::Float64)
    };
    let disagrees = |value: ValueId| Err(VerifyError::RepresentationDisagrees { value });
    if graph.float_free
        && let Some(index) = graph
            .values
            .iter()
            .position(|definition| definition.representation == Representation::Float64)
    {
        return Err(VerifyError::FloatInFloatFreeGraph {
            value: ValueId(u32::try_from(index).expect("a value id")),
        });
    }
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        for phi in &block.phis {
            let input_disagrees = |(input, predecessor): (&ValueId, &BlockId)| match stage {
                Stage::Built | Stage::Chosen => float(*input) != float(phi.value),
                Stage::PhisPending => false,
                // A tagged phi's `Float64` input is tagged on its way
                // later; a loop phi's tagged input from before the loop
                // converted on its way in.
                Stage::PhisChosen => {
                    float(phi.value)
                        && !float(*input)
                        && !(block.loop_head && predecessor.index() < index)
                }
                Stage::EntriesConverted => float(phi.value) && !float(*input),
            };
            if phi
                .inputs
                .iter()
                .zip(&block.predecessors)
                .any(input_disagrees)
                || (float(phi.value) && graph.kind(phi.value) != ValueKind::Unknown)
            {
                return disagrees(phi.value);
            }
        }
        for node in &block.nodes {
            if let Some(value) = node.defined() {
                let founded = match node {
                    Node::FloatOperation { operation, .. } => {
                        if stage == Stage::Built {
                            !float(value)
                        } else {
                            operation.answers_float() == float(value)
                        }
                    }
                    Node::FloatConstant { .. } | Node::TaggedToFloat { .. } => float(value),
                    _ => !float(value),
                };
                if !founded || (float(value) && graph.kind(value) != ValueKind::Unknown) {
                    return disagrees(value);
                }
            }
            // Until the uses are tagged, any node but the conversion into a
            // `Float64` may read one, which a later pass converts for it.
            let tagged_later = matches!(
                stage,
                Stage::PhisPending | Stage::PhisChosen | Stage::EntriesConverted
            ) && !matches!(node, Node::TaggedToFloat { .. });
            let misread = match node {
                Node::FloatOperation { .. } | Node::Copy { .. } => None,
                Node::FloatToTagged { input, cached, .. } => (!float(*input))
                    .then_some(*input)
                    .or(cached.filter(|cached| float(*cached))),
                _ if tagged_later => None,
                _ => node.uses().into_iter().find(|value| float(*value)),
            };
            if let Some(value) = misread {
                return disagrees(value);
            }
        }
        if matches!(stage, Stage::Built | Stage::Chosen)
            && let Some(value) = block.end.uses()
            && float(value)
        {
            return disagrees(value);
        }
    }
    Ok(())
}

/// Which tagged words are a `Float64`'s: the one a conversion of that value
/// answers or one read, a `Float` constant's, or a phi of such words of what
/// each way brings, `nil` where it brings none.
#[derive(Debug)]
pub(crate) struct FloatWords<'graph> {
    graph: &'graph Graph,
    /// Each block's immediate dominator.
    dominators: Vec<Option<usize>>,
}

impl<'graph> FloatWords<'graph> {
    pub(crate) fn of_graph(graph: &'graph Graph) -> FloatWords<'graph> {
        let successors: Vec<Vec<usize>> = (graph.blocks.iter())
            .map(|block| block.successors().into_iter().map(BlockId::index).collect())
            .collect();
        FloatWords {
            graph,
            dominators: immediate_dominators(&successors),
        }
    }

    fn phi_of(&self, value: ValueId) -> Option<(BlockId, &'graph super::graph::Phi)> {
        let block = self.graph.values[value.index()].block;
        let phis = &self.graph.blocks.get(block.index())?.phis;
        Some((block, phis.iter().find(|phi| phi.value == value)?))
    }

    /// Whether the block `above` is `below` or dominates it.
    fn dominates(&self, above: BlockId, below: BlockId) -> bool {
        let mut block = below.index();
        loop {
            if block == above.index() {
                return true;
            }
            match self.dominators.get(block).copied().flatten() {
                Some(parent) if parent != block => block = parent,
                _ => return false,
            }
        }
    }

    /// Whether `word` is `nil` or the tagged word of the `Float64` `float`.
    pub(crate) fn is_word_of(&self, word: ValueId, float: ValueId) -> bool {
        self.graph.is_float(float) && self.amiss(vec![(word, float)]).is_none()
    }

    /// The first word the claims `pending` name that some way to where it is
    /// taken makes another's: each is followed back to where the word or its
    /// `Float64` was made, and a loop's head on the way is entered besides by
    /// frames that bring a `Float` of their own (`metadata::head_restores`).
    /// Such a frame's is brought into a word no register is bound to, where it
    /// is made of that very `Float64` or is said to be its word; a `Float`
    /// constant's is that constant, which the entry checks. Any other word
    /// holds there what the ways of the graph alone bring.
    fn amiss_on_a_way(&self, mut pending: Vec<FloatClaim>) -> Option<ValueId> {
        let graph = self.graph;
        let mut asked: HashSet<(BlockId, ValueId, ValueId)> = HashSet::new();
        while let Some(FloatClaim { block, word, float }) = pending.pop() {
            let constant = graph.constant_word(word);
            if constant == Some(Immediate::NIL.bits())
                || matches!(graph.defining_node(float), Some(Node::FloatConstant { .. }))
                || !asked.insert((block, word, float))
            {
                continue;
            }
            // A constant is the word wherever it is laid.
            let made_here = |value: ValueId| {
                graph.values[value.index()].block == block && graph.defining_node(value).is_some()
            };
            if made_here(float) || constant.is_none() && made_here(word) {
                if !self.is_word_of(word, float) {
                    return Some(word);
                }
                continue;
            }
            let top = graph.block(block);
            let phi_of = |value: ValueId| top.phis.iter().find(|phi| phi.value == value);
            let words = phi_of(word);
            let is_brought = match words {
                Some(phi) => phi.register.is_none(),
                None => matches!(graph.defining_node(word), Some(Node::FloatToTagged { .. })),
            } && graph
                .float_words
                .get(&word)
                .is_some_and(|known| known.float == float);
            if top.loop_head && !is_brought {
                return Some(word);
            }
            for (way, predecessor) in top.predecessors.iter().enumerate() {
                let brought = |value: ValueId| phi_of(value).map_or(value, |phi| phi.inputs[way]);
                pending.push(FloatClaim {
                    block: *predecessor,
                    word: brought(word),
                    float: brought(float),
                });
            }
        }
        None
    }

    /// The first word of the pairs `pending`, each with the value it is said
    /// to be the word of, that is another's. A pair is asked once, a loop's
    /// phis taken for right until one is refuted.
    fn amiss(&self, mut pending: Vec<(ValueId, ValueId)>) -> Option<ValueId> {
        let graph = self.graph;
        let mut asked: HashSet<(ValueId, ValueId)> = HashSet::new();
        while let Some((word, float)) = pending.pop() {
            if !asked.insert((word, float))
                || graph.constant_word(word) == Some(Immediate::NIL.bits())
            {
                continue;
            }
            let words = self.phi_of(word).filter(|(_, phi)| phi.register.is_none());
            let floats = self.phi_of(float);
            match (words, floats) {
                (Some((block, words)), Some((there, floats))) if block == there => {
                    let floats = floats.inputs.iter().copied();
                    pending.extend(words.inputs.iter().copied().zip(floats));
                }
                (Some((block, words)), _)
                    if self.dominates(graph.values[float.index()].block, block) =>
                {
                    pending.extend(words.inputs.iter().map(|word| (*word, float)));
                }
                (None, _)
                    if matches!(graph.defining_node(word),
                        Some(Node::FloatToTagged { input, .. }) if *input == float) => {}
                (_, Some((_, floats))) => {
                    pending.extend(floats.inputs.iter().map(|float| (word, *float)));
                }
                (_, None) => {
                    let is_its = match graph.defining_node(float) {
                        Some(Node::TaggedToFloat { input, .. }) => *input == word,
                        Some(Node::FloatConstant { bits, .. }) => {
                            let of_constant = Immediate::small_float(f64::from_bits(*bits));
                            graph.constant_word(word) == of_constant.map(Immediate::bits)
                        }
                        _ => false,
                    };
                    if !is_its {
                        return Some(word);
                    }
                }
            }
        }
        None
    }
}

/// Every cached word is its `Float64`'s (`FloatWords`), and the word on every
/// way where it is said to be (`Graph::float_words`).
fn check_float_words(graph: &Graph, float_words: &FloatWords<'_>) -> Result<(), VerifyError> {
    let phi_of = |value: ValueId| float_words.phi_of(value);
    let conversions = graph.blocks.iter().flat_map(|block| &block.nodes);
    let cached = conversions.filter_map(|node| match node {
        Node::FloatToTagged { input, cached, .. } => Some(((*cached)?, *input)),
        _ => None,
    });
    let mut pairs: Vec<(ValueId, ValueId)> = cached.collect();
    pairs.extend(
        graph
            .float_words
            .iter()
            .map(|(word, known)| (*word, known.float)),
    );
    if let Some(value) = float_words.amiss(pairs) {
        return Err(VerifyError::CachedWordAmiss { value });
    }
    let answered = graph.blocks.iter().enumerate().flat_map(|(index, block)| {
        block.nodes.iter().filter_map(move |node| match node {
            Node::FloatToTagged { input, cached, .. } => Some(FloatClaim {
                block: BlockId::of_index(index),
                word: (*cached)?,
                float: *input,
            }),
            _ => None,
        })
    });
    let claims = answered.chain(graph.float_claims.iter().copied()).collect();
    if let Some(value) = float_words.amiss_on_a_way(claims) {
        return Err(VerifyError::CachedWordAmiss { value });
    }
    for (word, known) in graph.float_words.iter().filter(|(_, known)| known.certain) {
        let may_be_absent = |value: &ValueId| match graph.float_words.get(value) {
            Some(known) => !known.certain,
            None => graph
                .constant_word(*value)
                .is_none_or(|word| word == Immediate::NIL.bits()),
        };
        let absent = match phi_of(*word).filter(|(_, phi)| phi.register.is_none()) {
            Some((_, phi)) => phi.inputs.iter().any(may_be_absent),
            None => {
                // A `nil` a loop's entry decodes traps there, so that nothing
                // past the decoding meets it.
                let decoded = matches!(
                    graph.defining_node(known.float),
                    Some(Node::TaggedToFloat { input, .. }) if input == word
                );
                !decoded && graph.constant_word(*word) == Some(Immediate::NIL.bits())
            }
        };
        if absent {
            return Err(VerifyError::CachedWordAmiss { value: *word });
        }
    }
    let unregistered = graph.blocks.iter().flat_map(|block| &block.phis);
    match unregistered
        .filter(|phi| phi.register.is_none())
        .find(|phi| !graph.float_words.contains_key(&phi.value))
    {
        Some(phi) => Err(VerifyError::CachedWordAmiss { value: phi.value }),
        None => Ok(()),
    }
}

/// Each reachable block's predecessors are exactly the reachable blocks
/// with an edge to it, once each.
fn check_predecessors(
    graph: &Graph,
    successors: &[Vec<usize>],
    reachable: &dyn Fn(usize) -> bool,
) -> Result<(), VerifyError> {
    let mut expected: Vec<Vec<usize>> = vec![Vec::new(); graph.blocks.len()];
    for (index, targets) in successors.iter().enumerate() {
        if reachable(index) {
            for target in targets {
                expected[*target].push(index);
            }
        }
    }
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        let mut listed: Vec<usize> = block.predecessors.iter().map(|id| id.index()).collect();
        let count = listed.len();
        listed.sort_unstable();
        listed.dedup();
        let mut wanted = expected[index].clone();
        wanted.sort_unstable();
        if listed.len() != count || listed != wanted {
            return Err(VerifyError::PredecessorsDisagree {
                block: BlockId::of_index(index),
            });
        }
    }
    Ok(())
}

/// A block's end agrees with its nodes: only a frame node that does not
/// fall through ends a block as `End::Frame`, only one that also jumps (a
/// mirror send) as `End::FrameJump`, and nothing follows a frame node
/// that does not fall through.
fn check_end(block: &Block, block_id: BlockId) -> Result<(), VerifyError> {
    let stops = |node: &Node| matches!(node, Node::Frame { instruction, .. } if !instruction.falls_through());
    let jumps = |node: &Node| matches!(node, Node::Frame { instruction, .. } if instruction.jump_target().is_some());
    let early_stop = block
        .nodes
        .iter()
        .take(block.nodes.len().saturating_sub(1))
        .any(stops);
    let last = block.nodes.last();
    let agrees = match &block.end {
        End::Frame => last.is_some_and(stops),
        End::FrameJump { .. } => last.is_some_and(jumps),
        End::Jump(_)
        | End::Arrival { .. }
        | End::Branch { .. }
        | End::Return { .. }
        | End::ReturnUnlessNil { .. }
        | End::Trap { .. }
        | End::TypeCase { .. } => !last.is_some_and(stops),
    };
    if agrees && !early_stop {
        Ok(())
    } else {
        Err(VerifyError::NoEnd { block: block_id })
    }
}

/// Every way into a block that merges leaves one with room for what the way
/// owes it, whether the allocation will owe anything there or not.
fn check_room(graph: &Graph, reachable: &dyn Fn(usize) -> bool) -> Result<(), VerifyError> {
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) || !block.merges() {
            continue;
        }
        let without = (block.predecessors.iter())
            .find(|predecessor| !graph.block(**predecessor).may_enter_a_merge());
        if let Some(predecessor) = without {
            return Err(VerifyError::WayWithoutRoom {
                predecessor: *predecessor,
                successor: BlockId::of_index(index),
            });
        }
    }
    Ok(())
}

/// Every value a reachable block defines is defined once, where the value
/// table says.
fn check_definitions(graph: &Graph, reachable: &dyn Fn(usize) -> bool) -> Result<(), VerifyError> {
    let mut seen = vec![false; graph.values.len()];
    for (index, block) in graph.blocks.iter().enumerate() {
        if !reachable(index) {
            continue;
        }
        let block_id = BlockId::of_index(index);
        let phis = block
            .phis
            .iter()
            .enumerate()
            .map(|(position, phi)| (phi.value, Place::Phi(position)));
        let nodes = block
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(position, node)| Some((node.defined()?, Place::Node(position))));
        for (value, place) in phis.chain(nodes) {
            let Some(definition) = graph.values.get(value.index()) else {
                return Err(VerifyError::DefinedTwice { value });
            };
            if seen[value.index()] || definition.block != block_id || definition.place != place {
                return Err(VerifyError::DefinedTwice { value });
            }
            seen[value.index()] = true;
        }
    }
    Ok(())
}

/// Dominance between the points of a graph's blocks, finer than the
/// blocks': each block cut into segments at every integer fast path whose
/// fallback leaves before the block's end (`Block::exit_position`), the
/// fallback's way leaving the segment that ends before the fast path, the
/// end's ways the last segment. A block a fallback reaches is dominated by
/// the block it left, yet not by what that block does past the fallback:
/// a value or a conversion defined there may be read only where its
/// segment dominates the read's.
pub(crate) struct SegmentDominators {
    /// Each block's first segment.
    first: Vec<usize>,
    /// Each block's cuts: the positions of its fast paths whose fallback
    /// leaves before its end, ascending.
    cuts: Vec<Vec<usize>>,
    dominators: Vec<Option<usize>>,
}

impl SegmentDominators {
    /// The segments of `graph`, whose every edge names a block of it.
    pub(crate) fn of_graph(graph: &Graph) -> SegmentDominators {
        let cuts: Vec<Vec<usize>> = graph
            .blocks
            .iter()
            .map(|block| {
                let ends = block.end.successors();
                block
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| {
                        node.fallback()
                            .is_some_and(|fallback| !ends.contains(&fallback))
                    })
                    .map(|(position, _)| position)
                    .collect()
            })
            .collect();
        let mut first = Vec::with_capacity(cuts.len());
        let mut count = 0;
        for block_cuts in &cuts {
            first.push(count);
            count += block_cuts.len() + 1;
        }
        let mut successors: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (index, block) in graph.blocks.iter().enumerate() {
            for (cut, position) in cuts[index].iter().enumerate() {
                let segment = first[index] + cut;
                let fallback = block.nodes[*position]
                    .fallback()
                    .expect("internal: a cut is a fast path's with a fallback");
                successors[segment].push(first[fallback.index()]);
                successors[segment].push(segment + 1);
            }
            let last = first[index] + cuts[index].len();
            successors[last].extend(
                block
                    .end
                    .successors()
                    .into_iter()
                    .map(|successor| first[successor.index()]),
            );
        }
        SegmentDominators {
            dominators: immediate_dominators(&successors),
            first,
            cuts,
        }
    }

    /// The segment of `block` a read before its node at `position` -- or
    /// past every node, for the block's length -- is made in.
    pub(crate) fn read_at(&self, block: usize, position: usize) -> usize {
        self.first[block]
            + self.cuts[block]
                .iter()
                .filter(|cut| **cut < position)
                .count()
    }

    /// The segment of `block` a value defined at `place` is defined in: a
    /// fast path's own result past the way its fallback leaves by.
    pub(crate) fn defined_at(&self, block: usize, place: Place) -> usize {
        match place {
            Place::Phi(_) => self.first[block],
            Place::Node(index) => {
                self.first[block] + self.cuts[block].iter().filter(|cut| **cut <= index).count()
            }
        }
    }

    /// Whether `dominator` dominates `segment` or is it.
    pub(crate) fn dominates(&self, dominator: usize, segment: usize) -> bool {
        let mut segment = segment;
        loop {
            if segment == dominator {
                return true;
            }
            match self.dominators[segment] {
                Some(parent) if parent != segment => segment = parent,
                _ => return false,
            }
        }
    }
}

/// Each block's immediate dominator by the iterative algorithm of Cooper,
/// Harvey and Kennedy ("A Simple, Fast Dominance Algorithm", 2001), over
/// the blocks in reverse postorder from block 0: block 0 is its own, and
/// an unreachable block has none. `successors` lists each block's.
pub(crate) fn immediate_dominators(successors: &[Vec<usize>]) -> Vec<Option<usize>> {
    let count = successors.len();
    let mut dominators: Vec<Option<usize>> = vec![None; count];
    if count == 0 {
        return dominators;
    }
    // The postorder by an explicit stack, since a body's control flow may
    // nest deeper than the native stack would let a recursion go.
    let mut postorder = Vec::with_capacity(count);
    let mut visited = vec![false; count];
    let mut stack = vec![(0usize, 0usize)];
    visited[0] = true;
    while let Some((block, next)) = stack.last_mut() {
        if let Some(&successor) = successors[*block].get(*next) {
            *next += 1;
            if !visited[successor] {
                visited[successor] = true;
                stack.push((successor, 0));
            }
        } else {
            postorder.push(*block);
            stack.pop();
        }
    }
    let mut postorder_number = vec![usize::MAX; count];
    for (number, block) in postorder.iter().enumerate() {
        postorder_number[*block] = number;
    }
    let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (block, targets) in successors.iter().enumerate() {
        if visited[block] {
            for target in targets {
                predecessors[*target].push(block);
            }
        }
    }
    dominators[0] = Some(0);
    let mut changed = true;
    while changed {
        changed = false;
        for &block in postorder.iter().rev().skip(1) {
            let mut chosen: Option<usize> = None;
            for &predecessor in &predecessors[block] {
                if dominators[predecessor].is_none() {
                    continue;
                }
                chosen = Some(match chosen {
                    None => predecessor,
                    Some(other) => intersect(&dominators, &postorder_number, predecessor, other),
                });
            }
            if chosen.is_some() && dominators[block] != chosen {
                dominators[block] = chosen;
                changed = true;
            }
        }
    }
    dominators
}

/// The nearest common dominator of two blocks whose dominators are known,
/// found by walking up from whichever is lower in postorder.
fn intersect(
    dominators: &[Option<usize>],
    postorder_number: &[usize],
    first: usize,
    second: usize,
) -> usize {
    let mut first = first;
    let mut second = second;
    while first != second {
        while postorder_number[first] < postorder_number[second] {
            first = dominators[first].expect("internal: a processed block has a dominator");
        }
        while postorder_number[second] < postorder_number[first] {
            second = dominators[second].expect("internal: a processed block has a dominator");
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::{VerifyError, immediate_dominators, verify};
    use crate::jit::optimizing::graph::{
        Block, BlockId, End, Graph, Node, Phi, ValueId, ValueKind,
    };

    fn block(program_counter: u32, nodes: Vec<Node>, end: End, predecessors: Vec<u32>) -> Block {
        Block {
            scope: crate::jit::optimizing::graph::ScopeId::ROOT,
            stands_at: crate::jit::optimizing::graph::StandingPlace::by_hand(program_counter),
            phis: Vec::new(),
            nodes,
            end,
            predecessors: predecessors.into_iter().map(BlockId).collect(),
            loop_head: false,
            step_starts: crate::jit::optimizing::graph::StepStarts::default(),
            end_is_step: false,
        }
    }

    /// A way into a block other ways enter leaves a block with room for what it
    /// owes: not a branch, even one with no other way to go.
    // spec: vm.machine.way-into-merge-has-room
    #[test]
    fn a_branch_into_a_merge_is_refused() {
        let constant = |value: u32| Node::Constant {
            value: ValueId(value),
            word: 0,
        };
        let branch = |if_true: u32, if_false: u32| End::Branch {
            program_counter: 0,
            condition: ValueId(0),
            if_true: BlockId(if_true),
            if_false: BlockId(if_false),
            not_boolean: None,
        };
        let returned = End::Return {
            value: ValueId(0),
            register: 0,
        };
        let graph = |second: End| {
            Graph::from_blocks(vec![
                block(0, vec![constant(0)], branch(1, 2), vec![]),
                block(1, vec![], second, vec![0]),
                block(2, vec![], End::Jump(BlockId(3)), vec![0]),
                block(3, vec![], returned.clone(), vec![1, 2]),
            ])
        };
        assert_eq!(verify(&graph(End::Jump(BlockId(3)))), Ok(()));
        assert_eq!(
            verify(&graph(branch(3, 3))),
            Err(VerifyError::WayWithoutRoom {
                predecessor: BlockId(1),
                successor: BlockId(3),
            })
        );
    }

    #[test]
    fn a_use_before_its_definition_is_refused() {
        // Block 2 returns a value only block 1, one of its two
        // predecessors, defines.
        let graph = Graph::from_blocks(vec![
            block(
                0,
                vec![Node::Constant {
                    value: ValueId(1),
                    word: 0,
                }],
                End::Branch {
                    program_counter: 0,
                    condition: ValueId(1),
                    if_true: BlockId(1),
                    if_false: BlockId(2),
                    not_boolean: Some(BlockId(2)),
                },
                vec![],
            ),
            block(
                1,
                vec![Node::Constant {
                    value: ValueId(0),
                    word: 0,
                }],
                End::Jump(BlockId(2)),
                vec![0],
            ),
            block(
                2,
                vec![],
                End::Return {
                    value: ValueId(0),
                    register: 0,
                },
                vec![0, 1],
            ),
        ]);
        assert!(matches!(
            verify(&graph),
            Err(VerifyError::NotDominated { .. })
        ));
    }

    #[test]
    fn a_phi_takes_one_input_per_predecessor() {
        // Block 1 is entered from block 0 and from itself, but its phi
        // has one input.
        let mut join = block(
            1,
            vec![],
            End::Branch {
                program_counter: 0,
                condition: ValueId(1),
                if_true: BlockId(1),
                if_false: BlockId(1),
                not_boolean: Some(BlockId(1)),
            },
            vec![0, 1],
        );
        join.phis.push(Phi {
            register: Some(3),
            value: ValueId(1),
            inputs: vec![ValueId(0)],
            arrives: None,
        });
        let graph = Graph::from_blocks(vec![
            block(
                0,
                vec![Node::Constant {
                    value: ValueId(0),
                    word: 0,
                }],
                End::Jump(BlockId(1)),
                vec![],
            ),
            join,
        ]);
        assert!(matches!(verify(&graph), Err(VerifyError::PhiInputs { .. })));
    }

    #[test]
    fn predecessors_are_the_blocks_with_an_edge_here() {
        let graph = Graph::from_blocks(vec![
            block(
                0,
                vec![Node::Constant {
                    value: ValueId(0),
                    word: 0,
                }],
                End::Jump(BlockId(1)),
                vec![],
            ),
            block(
                1,
                vec![],
                End::Return {
                    value: ValueId(0),
                    register: 0,
                },
                vec![],
            ),
        ]);
        assert!(matches!(
            verify(&graph),
            Err(VerifyError::PredecessorsDisagree { .. })
        ));
    }

    #[test]
    fn a_loop_s_head_dominates_its_body_and_not_what_follows_its_exit() {
        // 0 -> 1, 4; 1 -> 2, 3; 2 -> 1; 3 -> 4; 5 -> 4, 5 unreachable.
        let successors = vec![vec![1, 4], vec![2, 3], vec![1], vec![4], vec![], vec![4]];
        assert_eq!(
            immediate_dominators(&successors),
            vec![Some(0), Some(0), Some(1), Some(1), Some(0), None]
        );
    }

    #[test]
    fn a_phi_input_defined_after_its_way_out_is_refused() {
        // Block 0's fallback way to block 2 leaves before the fast path,
        // so the fast path's own value is no input for that way.
        let mut join = block(
            2,
            vec![],
            End::Return {
                value: ValueId(3),
                register: 0,
            },
            vec![0, 1],
        );
        join.phis.push(Phi {
            register: Some(3),
            value: ValueId(3),
            inputs: vec![ValueId(2), ValueId(2)],
            arrives: None,
        });
        let graph = Graph::from_blocks(vec![
            block(
                0,
                vec![
                    Node::Constant {
                        value: ValueId(0),
                        word: 0,
                    },
                    Node::Constant {
                        value: ValueId(1),
                        word: 0,
                    },
                    Node::IntegerBinary {
                        operation: crate::bytecode::IntegerOperation::Add.into(),
                        program_counter: 0,
                        destination_register: 3,
                        value: ValueId(2),
                        left: ValueId(0),
                        right: Some(ValueId(1)),
                        fallback: Some(BlockId(2)),
                        mixed: None,
                    },
                ],
                End::Jump(BlockId(1)),
                vec![],
            ),
            block(1, vec![], End::Jump(BlockId(2)), vec![0]),
            join,
        ]);
        assert!(matches!(
            verify(&graph),
            Err(VerifyError::NotDominated { .. })
        ));
    }

    /// Block 1, which block 0's fast path falls back to, is dominated by
    /// block 0 but entered before the fast path: neither the fast path's
    /// value nor anything block 0 defines past it is defined there.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_value_defined_past_a_fast_path_is_undefined_where_its_fallback_goes() {
        for read in [ValueId(2), ValueId(3)] {
            let graph = Graph::from_blocks(vec![
                block(
                    0,
                    vec![
                        Node::Constant {
                            value: ValueId(0),
                            word: 0,
                        },
                        Node::Constant {
                            value: ValueId(1),
                            word: 0,
                        },
                        Node::IntegerBinary {
                            operation: crate::bytecode::IntegerOperation::Add.into(),
                            program_counter: 0,
                            destination_register: 3,
                            value: ValueId(2),
                            left: ValueId(0),
                            right: Some(ValueId(1)),
                            fallback: Some(BlockId(1)),
                            mixed: None,
                        },
                        Node::Constant {
                            value: ValueId(3),
                            word: 0,
                        },
                    ],
                    End::Jump(BlockId(2)),
                    vec![],
                ),
                block(
                    1,
                    vec![],
                    End::Return {
                        value: read,
                        register: 0,
                    },
                    vec![0],
                ),
                block(
                    2,
                    vec![],
                    End::Return {
                        value: read,
                        register: 0,
                    },
                    vec![0],
                ),
            ]);
            assert_eq!(
                verify(&graph),
                Err(VerifyError::NotDominated {
                    value: read,
                    block: BlockId(1),
                })
            );
        }
    }

    /// A value whose defining block a pass removed is defined nowhere.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_value_of_a_removed_block_is_undefined() {
        let mut graph = Graph::from_blocks(vec![block(
            0,
            vec![Node::Constant {
                value: ValueId(0),
                word: 0,
            }],
            End::Return {
                value: ValueId(0),
                register: 0,
            },
            vec![],
        )]);
        assert_eq!(verify(&graph), Ok(()));
        graph.values[0].block = BlockId::REMOVED;
        graph.blocks[0].nodes.clear();
        assert_eq!(
            verify(&graph),
            Err(VerifyError::Undefined {
                value: ValueId(0),
                block: BlockId(0),
            })
        );
    }

    #[test]
    fn a_use_before_its_definition_in_its_block_is_refused() {
        let graph = Graph::from_blocks(vec![block(
            0,
            vec![
                Node::Copy {
                    destination_register: 3,
                    source: ValueId(0),
                },
                Node::Constant {
                    value: ValueId(0),
                    word: 0,
                },
            ],
            End::Return {
                value: ValueId(0),
                register: 0,
            },
            vec![],
        )]);
        assert!(matches!(
            verify(&graph),
            Err(VerifyError::NotDominated { .. })
        ));
    }

    /// A `Float64` a return reads raw is refused, and so is a tagged value
    /// said to be one; read through its tagging, it is accepted.
    // spec: vm.machine.float-rows-as-leaf
    #[test]
    fn a_float64_read_as_a_tagged_word_is_refused() {
        use crate::jit::optimizing::graph::Representation;
        let returning = |nodes: Vec<Node>, returned: ValueId| {
            let mut graph = Graph::from_blocks(vec![block(
                0,
                nodes,
                End::Return {
                    value: returned,
                    register: 0,
                },
                vec![],
            )]);
            graph.values[0].representation = Representation::Float64;
            graph
        };
        let constant = Node::FloatConstant {
            value: ValueId(0),
            bits: 0.5_f64.to_bits(),
        };
        assert_eq!(
            verify(&returning(vec![constant.clone()], ValueId(0))),
            Err(VerifyError::RepresentationDisagrees { value: ValueId(0) })
        );
        let tagged = Node::FloatToTagged {
            stands_at: crate::jit::optimizing::graph::StandingPlace::by_hand(0),
            value: ValueId(1),
            input: ValueId(0),
            cached: None,
        };
        assert_eq!(
            verify(&returning(vec![constant, tagged], ValueId(1))),
            Ok(())
        );
        let word = crate::heap::Immediate::small_float(0.5)
            .expect("a SmallFloat64")
            .bits();
        assert_eq!(
            verify(&returning(
                vec![Node::Constant {
                    value: ValueId(0),
                    word,
                }],
                ValueId(0)
            )),
            Err(VerifyError::RepresentationDisagrees { value: ValueId(0) })
        );
    }

    /// A conversion that answers a word made of another `Float64` is refused,
    /// and so is a word said to be one on every way that is `nil` on some.
    // spec: vm.machine.float-shadow
    #[test]
    fn a_cached_word_of_another_value_is_refused() {
        use crate::jit::optimizing::graph::{FloatWord, Representation};
        let tagging = |value: u32, input: u32, cached| Node::FloatToTagged {
            stands_at: crate::jit::optimizing::graph::StandingPlace::by_hand(0),
            value: ValueId(value),
            input: ValueId(input),
            cached,
        };
        let graph = |second_of: u32, cached: ValueId| {
            let constant = |value: u32, bits: f64| Node::FloatConstant {
                value: ValueId(value),
                bits: bits.to_bits(),
            };
            let mut graph = Graph::from_blocks(vec![block(
                0,
                vec![
                    constant(0, 0.5),
                    constant(1, 0.25),
                    Node::Constant {
                        value: ValueId(2),
                        word: crate::heap::Immediate::NIL.bits(),
                    },
                    tagging(3, 0, None),
                    tagging(4, second_of, Some(cached)),
                ],
                End::Return {
                    value: ValueId(4),
                    register: 0,
                },
                vec![],
            )]);
            graph.representations_chosen = true;
            for value in &mut graph.values[..2] {
                value.representation = Representation::Float64;
            }
            graph
        };
        let amiss = |value: u32| {
            Err(VerifyError::CachedWordAmiss {
                value: ValueId(value),
            })
        };
        assert_eq!(verify(&graph(0, ValueId(3))), Ok(()));
        assert_eq!(verify(&graph(0, ValueId(2))), Ok(()));
        assert_eq!(verify(&graph(1, ValueId(3))), amiss(3));
        let mut absent = graph(0, ValueId(2));
        let word = FloatWord {
            float: ValueId(0),
            certain: true,
        };
        absent.float_words.insert(ValueId(2), word);
        assert_eq!(verify(&absent), amiss(2));
    }

    /// A `Float64` in a graph said to hold none is refused, since the
    /// liveness and the allocation would hold its raw bits as a tagged
    /// word; the same graph not said to be float-free is accepted.
    // spec: vm.machine.float-free-graph
    #[test]
    fn a_float64_in_a_float_free_graph_is_refused() {
        use crate::jit::optimizing::graph::Representation;
        let mut graph = Graph::from_blocks(vec![block(
            0,
            vec![
                Node::FloatConstant {
                    value: ValueId(0),
                    bits: 0.5_f64.to_bits(),
                },
                Node::FloatToTagged {
                    stands_at: crate::jit::optimizing::graph::StandingPlace::by_hand(0),
                    value: ValueId(1),
                    input: ValueId(0),
                    cached: None,
                },
            ],
            End::Return {
                value: ValueId(1),
                register: 0,
            },
            vec![],
        )]);
        graph.values[0].representation = Representation::Float64;
        assert_eq!(verify(&graph), Ok(()));
        graph.float_free = true;
        assert_eq!(
            verify(&graph),
            Err(VerifyError::FloatInFloatFreeGraph { value: ValueId(0) })
        );
    }

    /// A value said to be a `SmallInteger` that its definition does not
    /// make one is refused, since its code would test nothing of it; the
    /// constant's own kind, which the graph finds, is accepted.
    #[test]
    fn a_kind_the_definition_does_not_guarantee_is_refused() {
        let constant = |word: u64| {
            Graph::from_blocks(vec![block(
                0,
                vec![Node::Constant {
                    value: ValueId(0),
                    word,
                }],
                End::Return {
                    value: ValueId(0),
                    register: 0,
                },
                vec![],
            )])
        };
        let one = crate::heap::Immediate::small_integer(1)
            .expect("a SmallInteger")
            .bits();
        let graph = constant(one);
        assert_eq!(graph.kind(ValueId(0)), ValueKind::SmallInteger);
        assert_eq!(verify(&graph), Ok(()));
        let mut graph = constant(crate::heap::Immediate::NIL.bits());
        assert_eq!(graph.kind(ValueId(0)), ValueKind::Unknown);
        graph.values[0].kind = ValueKind::SmallInteger;
        assert_eq!(
            verify(&graph),
            Err(VerifyError::KindUnfounded { value: ValueId(0) })
        );
    }
}
