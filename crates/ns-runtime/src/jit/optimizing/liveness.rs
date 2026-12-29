//! What register allocation reads of a graph (`docs/design/execution.md`,
//! "One tier, an SSA graph, the macro assembler"): an order of its blocks,
//! a linear numbering of their nodes, each value's live ranges over it,
//! and which bytecode register is bound to which value where.
//!
//! **Positions.** Every block, in `block_order`, takes a run of slots: one
//! for its top, where its phis are defined, one per node, and one for its
//! end. A slot is two positions, the use and then the definition: a
//! node's operands are read at its use position, its value written at its
//! definition position. The end's use position reads the end's operand
//! and takes a back edge's poll; its definition position holds the moves
//! that carry the block's values into its successor's.
//!
//! **Bindings.** Which value a bytecode register is bound to says only what
//! an interrupt point -- a frame node, a back edge's poll, a trap -- names
//! for it: each register a description lists there (`unnamed_there`) is a
//! use of its value, wherever the value lies, so that the value lives to the
//! last point that names it and no further. A frame node that calls names
//! some registers where its instruction runs again and some where its callee
//! delivers: a value of the second lives into the call, at the node's
//! definition position, as one the code past the call reads does. A register
//! blocks share (`Graph::shared`) is described by its own word, whatever it
//! is bound to.
//!
//! The builder gives a register a phi wherever a description may name it and
//! the ways differ, so that the bindings at a top are what the ways in from
//! before it agree on: found in one pass over the blocks.
use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::leftovers::SortedRanges;

use super::graph::{BlockId, End, Graph, Node, ScopeId, Standing, ValueId};
use super::tries::{BindingMap, BindingMaps, ValueSet, ValueSets};

/// The blocks reachable from block 0 in reverse postorder: every block
/// after each predecessor it has that is not reached through it, so that
/// a block but a loop's head is reached only after every way into it.
pub(crate) fn block_order(graph: &Graph) -> Vec<BlockId> {
    let count = graph.blocks.len();
    if count == 0 {
        return Vec::new();
    }
    // Every block's successors in one list, each block's from its start
    // on: the order is asked for after every change to the graph.
    let mut successors: Vec<BlockId> = Vec::with_capacity(count * 2);
    let mut starts: Vec<usize> = Vec::with_capacity(count + 1);
    for block in &graph.blocks {
        starts.push(successors.len());
        block.successors_into(&mut successors);
    }
    starts.push(successors.len());
    let mut visited = vec![false; count];
    let mut postorder = Vec::with_capacity(count);
    // Each block on the walk's path with the index of its next successor.
    let mut path: Vec<(usize, usize)> = vec![(0, starts[0])];
    visited[0] = true;
    while let Some(&mut (block, ref mut next)) = path.last_mut() {
        if *next < starts[block + 1] {
            let successor = successors[*next].index();
            *next += 1;
            if !std::mem::replace(&mut visited[successor], true) {
                path.push((successor, starts[successor]));
            }
        } else {
            postorder.push(BlockId::of_index(block));
            path.pop();
        }
    }
    postorder.reverse();
    postorder
}

/// The linear numbering of a graph's nodes in a block order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Positions {
    pub(crate) order: Vec<BlockId>,
    /// Each block's first slot, `u32::MAX` for a block not in the order.
    first_slot: Vec<u32>,
    /// Each block's end slot.
    end_slot: Vec<u32>,
}

impl Positions {
    pub(crate) fn of_graph(graph: &Graph, order: &[BlockId]) -> Positions {
        let mut first_slot = vec![u32::MAX; graph.blocks.len()];
        let mut end_slot = vec![u32::MAX; graph.blocks.len()];
        let mut slot: u32 = 0;
        for block in order {
            first_slot[block.index()] = slot;
            let nodes = u32::try_from(graph.block(*block).nodes.len())
                .expect("internal: a block holds fewer than 2^32 nodes");
            end_slot[block.index()] = slot + 1 + nodes;
            slot = slot
                .checked_add(nodes + 2)
                .expect("internal: a body holds fewer than 2^31 slots");
        }
        assert!(
            slot < u32::MAX / 2,
            "internal: a body's positions fit a u32"
        );
        Positions {
            order: order.to_vec(),
            first_slot,
            end_slot,
        }
    }

    /// Whether a way into `block` comes from it or from a block after it: a
    /// loop's head.
    fn is_reached_again(&self, graph: &Graph, block: BlockId) -> bool {
        let own = self.first_slot[block.index()];
        (graph.block(block).predecessors.iter()).any(|way| self.first_slot[way.index()] >= own)
    }

    /// The use position of `block`'s top, where its live values enter it.
    pub(crate) fn entry(&self, block: BlockId) -> u32 {
        2 * self.first_slot[block.index()]
    }

    /// Where `block`'s phis are defined.
    pub(crate) fn phi_definition(&self, block: BlockId) -> u32 {
        self.entry(block) + 1
    }

    pub(crate) fn node_use(&self, block: BlockId, index: usize) -> u32 {
        let index = u32::try_from(index).expect("internal: a node index fits a u32");
        2 * (self.first_slot[block.index()] + 1 + index)
    }

    pub(crate) fn node_definition(&self, block: BlockId, index: usize) -> u32 {
        self.node_use(block, index) + 1
    }

    pub(crate) fn end_use(&self, block: BlockId) -> u32 {
        2 * self.end_slot[block.index()]
    }

    /// Where the moves into `block`'s successor are made.
    pub(crate) fn end_definition(&self, block: BlockId) -> u32 {
        self.end_use(block) + 1
    }

    /// The position whose state control leaves `block` for `successor`
    /// with: the end's definition, or the use of the fast path whose
    /// fallback it is, taken before the fast path writes its result.
    pub(crate) fn exit(&self, graph: &Graph, block: BlockId, successor: BlockId) -> u32 {
        let leaving = graph
            .block(block)
            .exit_position(successor)
            .expect("internal: an exit to a successor");
        if leaving == graph.block(block).nodes.len() {
            self.end_definition(block)
        } else {
            self.node_use(block, leaving)
        }
    }
}

/// The value each bytecode register is bound to, by its number: `None` for
/// one no description names and for one blocks share.
pub(crate) type Bindings = Vec<Option<ValueId>>;

/// The block a back edge's poll in `block` goes to, if `block` ends in
/// one: a jump to a block at or before its own. The builder gives every
/// other way back a block of its own that ends so.
pub(crate) fn poll_target(graph: &Graph, block: BlockId) -> Option<BlockId> {
    match graph.block(block).end {
        End::Jump(target) if target <= block => Some(target),
        _ => None,
    }
}

/// How many bytecode registers a graph names: one past the highest.
pub(crate) fn named_registers(graph: &Graph) -> usize {
    let mut highest = 0;
    let mut note = |register: u16| highest = highest.max(usize::from(register) + 1);
    for block in &graph.blocks {
        for phi in &block.phis {
            if let Some(register) = phi.register {
                note(register);
            }
        }
        for node in &block.nodes {
            match node {
                Node::FrameRead { register, .. } | Node::StoreShared { register, .. } => {
                    note(*register);
                }
                Node::Copy {
                    destination_register,
                    ..
                }
                | Node::IntegerBinary {
                    destination_register,
                    ..
                }
                | Node::FloatOperation {
                    destination_register,
                    ..
                }
                | Node::NewArray {
                    destination_register,
                    ..
                } => note(*destination_register),
                Node::Frame { reads, written, .. } => {
                    for (register, _) in reads {
                        note(*register);
                    }
                    if let Some((register, _)) = written {
                        note(*register);
                    }
                }
                Node::Constant { .. }
                | Node::Receiver { .. }
                | Node::OwnSlotLoad { .. }
                | Node::CurrentClass { .. }
                | Node::EnterOwnSlotLevel { .. }
                | Node::NoteRetained { .. }
                | Node::StoreProgramCounter { .. }
                | Node::FieldLoad { .. }
                | Node::FieldStore { .. }
                | Node::IdentityCompare { .. }
                | Node::ClassOf { .. }
                | Node::BuiltinClass { .. }
                | Node::IndexedLoad { .. }
                | Node::IndexedSize { .. }
                | Node::IndexedStore { .. }
                | Node::TrapIfNil { .. }
                | Node::FloatToTagged { .. }
                | Node::TaggedToFloat { .. }
                | Node::FloatConstant { .. }
                | Node::EliminatedBlock { .. } => {}
            }
        }
    }
    highest
}

/// What `node` does to the bindings, past its code. A frame node leaves every
/// register its value but the one it writes and those `shared`, which what it
/// ran may have written.
pub(crate) fn bind(bindings: &mut [Option<ValueId>], node: &Node, shared: &SortedRanges) {
    if let Node::Frame { .. } = node {
        unbind(bindings, shared);
    }
    if let Some((register, value)) = bound_by(node) {
        bindings[usize::from(register)] = Some(value);
    }
}

/// The register `node` binds past its code, and to which value.
fn bound_by(node: &Node) -> Option<(u16, ValueId)> {
    match node {
        Node::FrameRead { register, value } => Some((*register, *value)),
        Node::Copy {
            destination_register,
            source,
        } => Some((*destination_register, *source)),
        Node::IntegerBinary {
            destination_register,
            value,
            ..
        }
        | Node::FloatOperation {
            destination_register,
            value,
            ..
        }
        | Node::NewArray {
            destination_register,
            value,
            ..
        } => Some((*destination_register, *value)),
        Node::Frame { written, .. } => *written,
        Node::Constant { .. }
        | Node::Receiver { .. }
        | Node::StoreShared { .. }
        | Node::OwnSlotLoad { .. }
        | Node::CurrentClass { .. }
        | Node::EnterOwnSlotLevel { .. }
        | Node::NoteRetained { .. }
        | Node::StoreProgramCounter { .. }
        | Node::FieldLoad { .. }
        | Node::FieldStore { .. }
        | Node::IdentityCompare { .. }
        | Node::ClassOf { .. }
        | Node::BuiltinClass { .. }
        | Node::IndexedLoad { .. }
        | Node::IndexedSize { .. }
        | Node::IndexedStore { .. }
        | Node::TrapIfNil { .. }
        | Node::FloatToTagged { .. }
        | Node::TaggedToFloat { .. }
        | Node::FloatConstant { .. }
        | Node::EliminatedBlock { .. } => None,
    }
}

fn unbind(bindings: &mut [Option<ValueId>], registers: &SortedRanges) {
    for range in registers.iter() {
        let end = usize::from(range.end).min(bindings.len());
        let start = usize::from(range.start).min(end);
        bindings[start..end].fill(None);
    }
}

/// The bindings at each block's top, kept so that a block costs what its top
/// binds otherwise than another does (`BindingMaps`), and not every register.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntryBindings {
    maps: BindingMaps,
    /// Each block's, `None` for a block not in the order.
    tops: Vec<Option<BindingMap>>,
    register_count: usize,
}

impl EntryBindings {
    /// What `register` is bound to at the top of `block`, if anything.
    pub(crate) fn value_at(&self, block: BlockId, register: u16) -> Option<ValueId> {
        if usize::from(register) >= self.register_count {
            return None;
        }
        self.maps.get(self.tops[block.index()]?, register)
    }

    /// Every register's binding at the top of `block`, `None` for a block not
    /// in the order.
    pub(crate) fn all_at(&self, block: BlockId) -> Option<Bindings> {
        let map = self.tops[block.index()]?;
        let mut bindings = vec![None; self.register_count];
        self.maps
            .changes(BindingMap::default(), map, |register, value| {
                if let Some(value) = value {
                    bindings[usize::from(register)] = Some(value);
                }
            });
        Some(bindings)
    }
}

/// The bindings where a walk over the blocks stands: each register's by its
/// number, brought from one block's top to the next's by what the two bind
/// apart. A register blocks share is bound to nothing.
pub(crate) struct BoundRegisters {
    values: Bindings,
    /// The map `values` was last brought to, and the registers written since.
    map: BindingMap,
    written: Vec<u16>,
}

impl BoundRegisters {
    /// Before the first block, nothing bound.
    pub(crate) fn new(register_count: usize) -> BoundRegisters {
        BoundRegisters {
            values: vec![None; register_count],
            map: BindingMap::default(),
            written: Vec::new(),
        }
    }

    /// The bindings at the top of `block`.
    pub(crate) fn enter(&mut self, entries: &EntryBindings, block: BlockId) {
        let map = entries.tops[block.index()].expect("internal: a block in the order has bindings");
        self.bring_to(&entries.maps, map);
    }

    fn bring_to(&mut self, maps: &BindingMaps, map: BindingMap) {
        for register in self.written.drain(..) {
            self.values[usize::from(register)] = maps.get(self.map, register);
        }
        let values = &mut self.values;
        maps.changes(self.map, map, |register, value| {
            if let Some(bound) = values.get_mut(usize::from(register)) {
                *bound = value;
            }
        });
        self.map = map;
    }

    /// What `node` binds, past its code.
    pub(crate) fn bind(&mut self, node: &Node, shared: &SortedRanges) {
        if let Some((register, value)) = bound_by(node)
            && !shared.contains(register)
        {
            self.values[usize::from(register)] = Some(value);
            self.written.push(register);
        }
    }

    pub(crate) fn get(&self, register: u16) -> Option<ValueId> {
        self.values[usize::from(register)]
    }

    /// The map of what is bound here.
    fn settled(&mut self, maps: &mut BindingMaps) -> BindingMap {
        for register in self.written.drain(..) {
            maps.set(&mut self.map, register, self.values[usize::from(register)]);
        }
        self.map
    }
}

/// The bindings at each block's top: a phi's register its phi, any other what
/// the ways in from before the block agree on. A way back that brings another
/// value would have made the builder give the register a phi, which `verify`
/// holds it to.
pub(crate) fn entry_bindings(
    graph: &Graph,
    positions: &Positions,
    register_count: usize,
) -> EntryBindings {
    let mut maps = BindingMaps::over(register_count);
    let mut entries: Vec<Option<BindingMap>> = vec![None; graph.blocks.len()];
    // What each block left the successors not yet reached with.
    let mut left: Vec<Option<BindingMap>> = vec![None; graph.blocks.len()];
    let mut bindings = BoundRegisters::new(register_count);
    for block in &positions.order {
        let mut entry = left[block.index()].take().unwrap_or_default();
        // A register no description names at a loop's head holds what no one
        // reads: a way back may bring it another value than the ways before.
        // Elsewhere one stays bound, and no point names it.
        if positions.is_reached_again(graph, *block) {
            let (scope, program_counter) = graph.block(*block).stands_at;
            let unnamed = graph.unnamed_at(scope, program_counter, Standing::Before);
            entry = maps.without(entry, &unnamed);
        }
        for phi in &graph.block(*block).phis {
            if let Some(register) = phi.register {
                debug_assert!(
                    !graph.shared.contains(register),
                    "internal: a register blocks share has no phi"
                );
                maps.set(&mut entry, register, Some(phi.value));
            }
        }
        entries[block.index()] = Some(entry);
        bindings.bring_to(&maps, entry);
        let mut leave = |successor: BlockId, bindings: &mut BoundRegisters| {
            if entries[successor.index()].is_some() {
                return;
            }
            let brought = bindings.settled(&mut maps);
            let met = left[successor.index()].map_or(brought, |met| maps.agreed(met, brought));
            left[successor.index()] = Some(met);
        };
        for (index, node) in graph.block(*block).nodes.iter().enumerate() {
            if let Some(fallback) = node.fallback()
                && graph.block(*block).exit_position(fallback) == Some(index)
            {
                leave(fallback, &mut bindings);
            }
            bindings.bind(node, &graph.shared);
        }
        for successor in graph.block(*block).end.successors() {
            leave(successor, &mut bindings);
        }
    }
    EntryBindings {
        maps,
        tops: entries,
        register_count,
    }
}

/// How a position reads a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// In a machine register: an operand of a simple node or of an end.
    Register,
    /// Wherever it is: what a description names, and what a frame node's
    /// template reads.
    Anywhere,
    /// Wherever it is, by a description that names it for a block alone, one
    /// naming registers by reference that the frame may have made.
    Retained,
    /// Wherever it is, by a way that brings it to this phi.
    Phi(ValueId),
}

/// Each value's live ranges and uses, and the positions register
/// allocation must know of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Intervals {
    pub(crate) positions: Positions,
    /// For each value, the half-open ranges of positions it is live in,
    /// sorted and apart: from its definition, or a block's top, to just
    /// past the last position that reads it there.
    pub(crate) ranges: Vec<Vec<(u32, u32)>>,
    /// The ranges without what only a description's retained registers name
    /// (`Need::Retained`), and phis nothing else reads: where a value is held
    /// for the code or for the frame, and not for a block the frame may never
    /// have made. `None` where the two are the same.
    pub(super) needed: Option<Vec<Vec<(u32, u32)>>>,
    /// What each interrupt point leaves unnamed, in the order of the
    /// positions.
    pub(crate) unnamed: Vec<Rc<UnnamedThere>>,
    /// For each value, the positions that read it in a machine register,
    /// ascending.
    pub(crate) register_uses: Vec<Vec<u32>>,
    /// The use position of every frame node.
    pub(crate) frames: Vec<u32>,
    /// The use position of every simple node that calls a leaf
    /// (`Node::calls_leaf`).
    pub(crate) leaf_calls: Vec<u32>,
    /// The end's use position of every block that polls.
    pub(crate) polls: Vec<u32>,
    /// For each block in the order, the values live at its top that it
    /// does not define, one of `sets`: those its predecessors hand it, its
    /// phis apart.
    pub(crate) live_in: Vec<ValueSet>,
    /// What keeps `live_in`, what two blocks share once.
    pub(crate) sets: ValueSets,
    /// The bindings at each block's top (`entry_bindings`).
    pub(crate) entry_bindings: Rc<EntryBindings>,
    /// How many bytecode registers the graph binds (`named_registers`).
    pub(crate) register_count: usize,
}

impl Intervals {
    /// Whether `value` is live at `position`.
    pub(crate) fn live_at(&self, value: ValueId, position: u32) -> bool {
        self.range_end(value, position).is_some()
    }

    /// Whether `value`, live at `position`, is so for the code or the frame,
    /// and not for a block alone that the frame may never have made: what the
    /// collector traces whatever the frame did
    /// (`r[runtime.memory.variable-lifetime]`).
    pub(crate) fn needed_at(&self, value: ValueId, position: u32) -> bool {
        let ranges = self.needed.as_ref().unwrap_or(&self.ranges);
        range_end(&ranges[value.index()], position).is_some()
    }

    /// Whether any value lives for a block alone somewhere.
    pub(crate) fn holds_retained(&self) -> bool {
        self.needed.is_some()
    }

    /// Where the range of `value` that holds `position` ends, if one does.
    pub(crate) fn range_end(&self, value: ValueId, position: u32) -> Option<u32> {
        range_end(&self.ranges[value.index()], position)
    }

    /// The first position at or after `position` that reads `value` in a
    /// machine register, `u32::MAX` if none does.
    pub(crate) fn next_register_use(&self, value: ValueId, position: u32) -> u32 {
        let uses = &self.register_uses[value.index()];
        uses.get(uses.partition_point(|used| *used < position))
            .copied()
            .unwrap_or(u32::MAX)
    }
}

/// Where the one of `ranges` that holds `position` ends, if one does.
pub(super) fn range_end(ranges: &[(u32, u32)], position: u32) -> Option<u32> {
    let after = ranges.partition_point(|(start, _)| *start <= position);
    let (_, end) = *ranges.get(after.checked_sub(1)?)?;
    (position < end).then_some(end)
}

/// The registers an interrupt point's description leaves out at one of the
/// two ways a frame goes on from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unnamed {
    /// Those it names no value of at all (`Graph::unnamed_at`).
    pub(crate) entirely: SortedRanges,
    /// Those the frame needs no more, whether or not a block naming
    /// registers by reference may still read them where it made one: every
    /// one of `entirely` and, in a scope whose run decides whether it made
    /// one, those its description lists apart (`RetainedRegisters`).
    pub(crate) unless_retained: SortedRanges,
}

/// Which interrupt point of a block one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointKind {
    /// The frame node at this index of the block's nodes.
    Frame { node: usize },
    /// The poll of the block's back edge.
    Poll,
    /// A trap: the failure of the integer fast path at this index of
    /// the block's nodes, or, for `None`, of the block's end
    /// (`Graph::end_trap`).
    Trap { node: Option<usize> },
}

/// How a frame stopped at an interrupt point goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resumes {
    /// The value of the send at the point is delivered to its
    /// destination: the resumption of a frame below its callee. It is not
    /// the only one at a send: a template that exits before its call --
    /// a call refused, a stub that hands the send to the interpreter --
    /// leaves the frame to re-execute the instruction at the same program
    /// counter, where what the point names is still where it says. Every
    /// scope an interrupt point's scope is inlined into resumes so, at the
    /// send it is inlined at.
    Deliver,
    /// The instruction at the point runs again: a poll's loop head, a
    /// trap's instruction, and every other frame node, whose template
    /// hands its instruction to the interpreter when it exits.
    Reexecute,
}

/// The scope an interrupt point stops in, the program counter it stores
/// and how it resumes.
pub(crate) fn point_of(graph: &Graph, block: BlockId, kind: PointKind) -> (ScopeId, u32, Resumes) {
    let scope = graph.block(block).scope;
    match kind {
        PointKind::Frame { node } => {
            let Node::Frame {
                scope,
                program_counter,
                instruction,
                ..
            } = &graph.block(block).nodes[node]
            else {
                panic!("internal: a frame point is a frame node");
            };
            let resumes = if instruction.argument_slots().is_some() {
                Resumes::Deliver
            } else {
                Resumes::Reexecute
            };
            (*scope, *program_counter, resumes)
        }
        // The loop's head runs again: where its block begins an inlined
        // scope's entry, the send that scope is inlined at, whose frame
        // the poll's exit leaves before the callee's is laid.
        PointKind::Poll => {
            let head = graph
                .block(poll_target(graph, block).expect("internal: a poll's block jumps back"));
            let (scope, program_counter) = head.stands_at;
            (scope, program_counter, Resumes::Reexecute)
        }
        // A trap runs its instruction again in the interpreter.
        PointKind::Trap { node: Some(node) } => {
            let program_counter = graph.block(block).nodes[node]
                .trap()
                .expect("internal: a trap point's node traps");
            (scope, program_counter, Resumes::Reexecute)
        }
        PointKind::Trap { node: None } => {
            let program_counter = graph
                .end_trap(block)
                .expect("internal: a trap point's end traps");
            (scope, program_counter, Resumes::Reexecute)
        }
    }
}

/// What an interrupt point leaves out where its instruction runs again and,
/// for a frame node that calls, where its callee delivers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnnamedThere {
    pub(crate) before: Unnamed,
    pub(crate) in_send: Option<Unnamed>,
}

impl UnnamedThere {
    /// The registers the point names a value of on neither of its ways.
    pub(crate) fn on_every_way(&self) -> SortedRanges {
        match &self.in_send {
            Some(in_send) => self.before.entirely.within(&in_send.entirely),
            None => self.before.entirely.clone(),
        }
    }
}

/// What the interrupt point `kind` of `block` leaves unnamed: what the
/// liveness keeps no value for and the descriptions list none of.
pub(crate) fn unnamed_there(graph: &Graph, block: BlockId, kind: PointKind) -> UnnamedThere {
    let (scope, program_counter, _) = point_of(graph, block, kind);
    let calls = match kind {
        PointKind::Frame { node } => match &graph.block(block).nodes[node] {
            Node::Frame { instruction, .. } => instruction.calls(),
            _ => false,
        },
        PointKind::Poll | PointKind::Trap { .. } => false,
    };
    let unnamed = |standing| Unnamed {
        entirely: graph.unnamed_at(scope, program_counter, standing),
        unless_retained: graph.unneeded_at(scope, program_counter, standing, None),
    };
    UnnamedThere {
        before: unnamed(Standing::Before),
        in_send: calls.then(|| unnamed(Standing::InSend)),
    }
}

/// The live ranges of `graph`'s values over its blocks in `order`, which
/// `block_order` gives.
pub(crate) fn intervals(graph: &Graph, order: &[BlockId]) -> Intervals {
    let positions = Positions::of_graph(graph, order);
    let register_count = named_registers(graph);
    let entry_bindings = Rc::new(entry_bindings(graph, &positions, register_count));
    let value_count = graph.values.len();
    let end = u16::try_from(register_count).unwrap_or(u16::MAX);

    // Every read of a value in each block, and the definitions. What the
    // descriptions name of a value is one read a block, at the last point
    // that does.
    let mut reads: Vec<Vec<Read>> = vec![Vec::new(); graph.blocks.len()];
    let mut last_named: Vec<(u32, u32)> = vec![(0, 0); value_count];
    let mut named: Vec<ValueId> = Vec::new();
    let mut unnamed: Vec<Rc<UnnamedThere>> = Vec::new();
    let mut retained = false;
    let mut frames = Vec::new();
    let mut leaf_calls = Vec::new();
    let mut polls = Vec::new();
    let mut bindings = BoundRegisters::new(register_count);
    for block in order {
        bindings.enter(&entry_bindings, *block);
        let reads = &mut reads[block.index()];
        let mut name = |bindings: &BoundRegisters, there: UnnamedThere, position: u32| {
            let ways = std::iter::once((&there.before, position))
                .chain((there.in_send.as_ref()).map(|in_send| (in_send, position + 1)));
            for (way, position) in ways {
                for register in way.entirely.outside(0..end) {
                    let Some(value) = bindings.get(register) else {
                        continue;
                    };
                    if graph.shared.contains(register) {
                        continue;
                    }
                    let (needed, last) = &mut last_named[value.index()];
                    if *last == 0 {
                        named.push(value);
                    }
                    *last = position;
                    if way.unless_retained.contains(register) {
                        retained = true;
                    } else {
                        *needed = position;
                    }
                }
            }
            unnamed.push(Rc::new(there));
        };
        let nodes = &graph.block(*block).nodes;
        for (index, node) in nodes.iter().enumerate() {
            let position = positions.node_use(*block, index);
            // A simple node reads each of its operands in a machine
            // register, a frame node's template wherever it lies. A `Copy`
            // says which value a register is bound to and reads nothing.
            match node {
                Node::Frame { reads: read, .. } => {
                    frames.push(position);
                    reads.extend(
                        read.iter()
                            .map(|(_, value)| (position, *value, Need::Anywhere)),
                    );
                    let kind = PointKind::Frame { node: index };
                    name(&bindings, unnamed_there(graph, *block, kind), position);
                }
                Node::Copy { .. } => {}
                _ => {
                    for operand in node.uses() {
                        reads.push((position, operand, Need::Register));
                    }
                }
            }
            if node.trap().is_some() {
                let kind = PointKind::Trap { node: Some(index) };
                name(&bindings, unnamed_there(graph, *block, kind), position);
            }
            if node.calls_leaf() {
                leaf_calls.push(position);
            }
            bindings.bind(node, &graph.shared);
        }
        let end_use = positions.end_use(*block);
        if let Some(value) = graph.block(*block).end.uses() {
            reads.push((end_use, value, Need::Register));
        }
        if poll_target(graph, *block).is_some() {
            polls.push(end_use);
            let there = unnamed_there(graph, *block, PointKind::Poll);
            name(&bindings, there, end_use);
        }
        if graph.end_trap(*block).is_some() {
            let there = unnamed_there(graph, *block, PointKind::Trap { node: None });
            name(&bindings, there, end_use);
        }
        for value in named.drain(..) {
            let (needed, last) = std::mem::take(&mut last_named[value.index()]);
            if needed > 0 {
                reads.push((needed, value, Need::Anywhere));
            }
            if last > needed {
                reads.push((last, value, Need::Retained));
            }
        }
        // A merge's way in reads the phis' inputs.
        let end_definition = positions.end_definition(*block);
        for successor in graph.block(*block).end.successors() {
            let target = graph.block(successor);
            if target.phis.is_empty() {
                continue;
            }
            let way = target
                .predecessors
                .iter()
                .position(|predecessor| predecessor == block)
                .expect("internal: a block is its successor's predecessor");
            for phi in &target.phis {
                reads.push((end_definition, phi.inputs[way], Need::Phi(phi.value)));
            }
        }
    }

    // Where each value is defined.
    let mut definition = vec![(BlockId(u32::MAX), 0u32); value_count];
    for block in order {
        for phi in &graph.block(*block).phis {
            definition[phi.value.index()] = (*block, positions.phi_definition(*block));
        }
        for (index, node) in graph.block(*block).nodes.iter().enumerate() {
            if let Some(value) = node.defined() {
                definition[value.index()] = (*block, positions.node_definition(*block, index));
            }
        }
    }

    let mut register_uses: Vec<Vec<u32>> = vec![Vec::new(); value_count];
    for (position, value, need) in reads.iter().flatten() {
        if *need == Need::Register {
            register_uses[value.index()].push(*position);
        }
    }
    for uses in &mut register_uses {
        uses.sort_unstable();
        uses.dedup();
    }
    let mut sets = ValueSets::over(value_count);
    let (live_in, ranges) = live_ranges(graph, &positions, &reads, &definition, &mut sets, true);
    let needed = retained.then(|| {
        keep_needed(graph, &mut reads);
        // Of these the ranges alone are kept.
        let mut sets = ValueSets::over(value_count);
        live_ranges(graph, &positions, &reads, &definition, &mut sets, false).1
    });

    Intervals {
        positions,
        ranges,
        needed,
        unnamed,
        register_uses,
        frames,
        leaf_calls,
        polls,
        live_in,
        sets,
        entry_bindings,
        register_count,
    }
}

/// A read of a value in a block: its position, the value and how.
type Read = (u32, ValueId, Need);

/// Takes from `reads` what a description names for a block alone, and what
/// ways bring to phis nothing else reads: the phis read are found from the
/// values read otherwise, each looked at once.
fn keep_needed(graph: &Graph, reads: &mut [Vec<Read>]) {
    let mut inputs: HashMap<ValueId, &[ValueId]> = HashMap::new();
    for phi in graph.blocks.iter().flat_map(|block| &block.phis) {
        inputs.insert(phi.value, &phi.inputs);
    }
    let mut read = vec![false; graph.values.len()];
    let mut pending: Vec<ValueId> = (reads.iter().flatten())
        .filter(|(_, _, need)| matches!(need, Need::Register | Need::Anywhere))
        .map(|(_, value, _)| *value)
        .collect();
    while let Some(value) = pending.pop() {
        if !std::mem::replace(&mut read[value.index()], true)
            && let Some(inputs) = inputs.get(&value)
        {
            pending.extend_from_slice(inputs);
        }
    }
    for reads in reads {
        reads.retain(|(_, _, need)| match need {
            Need::Register | Need::Anywhere => true,
            Need::Retained => false,
            Need::Phi(phi) => read[phi.index()],
        });
    }
}

/// The positions a value lives at, as ranges ascending and apart.
type Ranges = Vec<(u32, u32)>;

/// The values live at each block's top (`live_into_blocks`) and each value's
/// ranges, as `reads` need them and `definition` places them. A value nothing
/// reads lives where it is made if `made_lives` says so: its maker writes it.
/// Of the ranges that say what is needed it has none, or a phi that a block
/// alone may keep would pass for needed at its definition.
///
/// One walk over the blocks opens a range where a value comes to live and
/// closes it where the value does no more: one that lives through a block and
/// into the next in the order is not looked at there.
fn live_ranges(
    graph: &Graph,
    positions: &Positions,
    reads: &[Vec<Read>],
    definition: &[(BlockId, u32)],
    sets: &mut ValueSets,
    made_lives: bool,
) -> (Vec<ValueSet>, Vec<Ranges>) {
    let mut defined: Vec<Vec<(ValueId, u32)>> = vec![Vec::new(); graph.blocks.len()];
    for (index, (block, position)) in definition.iter().enumerate() {
        if let Some(defined) = defined.get_mut(block.index()) {
            let value = ValueId(u32::try_from(index).expect("internal: a value id fits a u32"));
            defined.push((value, *position));
        }
    }
    let live_in = live_into_blocks(graph, positions, reads, definition, &defined, sets);
    let mut ranges: Vec<Ranges> = vec![Vec::new(); definition.len()];
    // Where each value's range that has not ended began, and the last
    // position of the block at hand that needs each value.
    let mut began = vec![0u32; definition.len()];
    let mut last: Vec<Option<u32>> = vec![None; definition.len()];
    // The values that live to the very end of the block before in the order,
    // the last position of which touches the next block's top.
    let mut reaching = ValueSet::default();
    let mut end = 0;
    for block in &positions.order {
        let entry = positions.entry(*block);
        let live = live_in[block.index()];
        for value in sets.beyond(reaching, live) {
            ranges[value.index()].push((began[value.index()], entry));
        }
        for value in sets.beyond(live, reaching) {
            began[value.index()] = entry;
        }
        let end_definition = positions.end_definition(*block);
        end = end_definition + 1;
        reaching = ValueSet::default();
        let data = graph.block(*block);
        // The ways that leave the block before its end.
        let mut beside: Vec<(BlockId, u32)> = Vec::new();
        for successor in data.successors() {
            let exit = positions.exit(graph, *block, successor);
            if exit == end_definition {
                reaching = sets.union(reaching, live_in[successor.index()]);
            } else {
                beside.push((successor, exit));
            }
        }
        // What nothing needs past its definition lives there.
        for (value, position) in &defined[block.index()] {
            began[value.index()] = *position;
            last[value.index()] = made_lives.then_some(*position);
        }
        let mut need = |value: ValueId, position: u32| {
            let last = &mut last[value.index()];
            *last = (*last).max(Some(position));
        };
        for (position, value, _) in &reads[block.index()] {
            need(*value, *position);
            if *position == end_definition {
                sets.insert(&mut reaching, *value);
            }
        }
        for (successor, exit) in beside {
            for value in sets.beyond(live_in[successor.index()], reaching) {
                need(value, exit);
            }
        }
        let ending = sets.beyond(live, reaching);
        let made = (defined[block.index()].iter())
            .map(|(value, _)| *value)
            .filter(|value| !sets.contains(reaching, *value));
        for value in ending.into_iter().chain(made) {
            if let Some(last) = last[value.index()].take() {
                ranges[value.index()].push((began[value.index()], last + 1));
            }
        }
        for (_, value, _) in &reads[block.index()] {
            last[value.index()] = None;
        }
    }
    for value in sets.values(reaching) {
        ranges[value.index()].push((began[value.index()], end));
    }
    (live_in, ranges)
}

/// The values live at each block's top: those it reads, or hands a successor,
/// that it does not define, one of `sets` a block.
///
/// Each block's are found from its successors', from the last block in the
/// order to the first. That lacks what a way back brings, and what lives at a
/// loop's head lives wherever the loop goes: a value read past the head is
/// defined before it. So each head's values are its own and those of the head
/// of the loop around it, and a second walk with these known finds every
/// block's. Only where a loop is entered beside its head may that be too
/// little; it walks again until no way back brings anything more.
fn live_into_blocks(
    graph: &Graph,
    positions: &Positions,
    reads: &[Vec<Read>],
    definition: &[(BlockId, u32)],
    defined: &[Vec<(ValueId, u32)>],
    sets: &mut ValueSets,
) -> Vec<ValueSet> {
    let order = &positions.order;
    let count = graph.blocks.len();
    let mut made = vec![ValueSet::default(); count];
    for block in order {
        for (value, _) in &defined[block.index()] {
            sets.insert(&mut made[block.index()], *value);
        }
    }
    let loops = Loops::of_graph(graph, order);
    let mut successors: Vec<BlockId> = Vec::new();
    // What each head's ways back are taken to bring it, by its block.
    let mut brought = vec![ValueSet::default(); count];
    // Each block's values, found over again from those `known` to live there.
    let mut walk = |known: Option<&[ValueSet]>, brought: &[ValueSet], sets: &mut ValueSets| {
        let mut live = vec![ValueSet::default(); count];
        for block in order.iter().rev() {
            #[cfg(test)]
            tests::count_a_step();
            let mut leaving = ValueSet::default();
            successors.clear();
            graph.block(*block).successors_into(&mut successors);
            for successor in &successors {
                let back = loops.place[successor.index()] <= loops.place[block.index()];
                let into = if back { brought } else { &live[..] };
                leaving = sets.union(leaving, into[successor.index()]);
            }
            let mut entering = sets.difference(leaving, made[block.index()]);
            if let Some(known) = known {
                entering = sets.union(entering, known[block.index()]);
            } else {
                let read = (reads[block.index()].iter().map(|(_, value, _)| *value))
                    .filter(|value| definition[value.index()].0 != *block);
                sets.extend(&mut entering, read);
            }
            live[block.index()] = entering;
        }
        live
    };
    let mut live = walk(None, &brought, sets);
    if loops.heads.is_empty() {
        return live;
    }
    for (head, around) in &loops.heads {
        let around = around.map_or(ValueSet::default(), |around| brought[around.index()]);
        brought[head.index()] = sets.union(live[head.index()], around);
    }
    loop {
        live = walk(Some(&live), &brought, sets);
        let mut more = false;
        for (head, _) in &loops.heads {
            let found = sets.union(brought[head.index()], live[head.index()]);
            more |= found != std::mem::replace(&mut brought[head.index()], found);
        }
        if !more {
            return live;
        }
    }
}

/// The loops of a graph: where its ways back lead.
struct Loops {
    /// Each block's place in the order, `usize::MAX` for one not in it.
    place: Vec<usize>,
    /// Each block a way back leads to, in the order, with the head of the
    /// innermost loop around it, for a loop only its head is entered at.
    heads: Vec<(BlockId, Option<BlockId>)>,
}

impl Loops {
    /// The heads from the last to the first, so that an inner loop is known
    /// before the one around it: the blocks its ways back come from, back to
    /// the head, each inner loop taken as one block, its head
    /// (`docs/design/execution.md`, "One tier, an SSA graph, the macro
    /// assembler"). Every block is walked once for the innermost loop that
    /// holds it.
    fn of_graph(graph: &Graph, order: &[BlockId]) -> Loops {
        let mut place = vec![usize::MAX; graph.blocks.len()];
        for (index, block) in order.iter().enumerate() {
            place[block.index()] = index;
        }
        // Each block's ways in, by places, from blocks the order holds.
        let ways = |index: usize| {
            let predecessors = &graph.block(order[index]).predecessors;
            (predecessors.iter())
                .map(|way| place[way.index()])
                .filter(|way| *way != usize::MAX)
        };
        let mut around: Vec<Option<usize>> = vec![None; order.len()];
        // The block that stands for each, itself or the head of a loop it
        // lies in.
        let mut standing: Vec<usize> = (0..order.len()).collect();
        let mut met: Vec<usize> = vec![usize::MAX; order.len()];
        let mut heads: Vec<usize> = Vec::new();
        for head in (0..order.len()).rev() {
            let mut pending: Vec<usize> = ways(head).filter(|way| *way >= head).collect();
            if pending.is_empty() {
                continue;
            }
            heads.push(head);
            met[head] = head;
            let mut held: Vec<usize> = Vec::new();
            let mut entered_beside = false;
            while let Some(way) = pending.pop() {
                #[cfg(test)]
                tests::count_a_step();
                let block = stands_for(&mut standing, way);
                if std::mem::replace(&mut met[block], head) == head {
                    continue;
                }
                if block < head {
                    entered_beside = true;
                    break;
                }
                held.push(block);
                pending.extend(ways(block));
            }
            if !entered_beside {
                for block in held {
                    standing[block] = head;
                    around[block] = Some(head);
                }
            }
        }
        let heads = (heads.into_iter().rev())
            .map(|head| (order[head], around[head].map(|around| order[around])))
            .collect();
        Loops { place, heads }
    }
}

/// The block that stands for `block` in `standing`, every block on the way to
/// it left one step from the next but one.
fn stands_for(standing: &mut [usize], mut block: usize) -> usize {
    while standing[block] != block {
        standing[block] = standing[standing[block]];
        block = standing[block];
    }
    block
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;

    use super::{block_order, intervals};
    use crate::bytecode::{Instruction, IntegerOperation, Literal};
    use crate::jit::optimizing::build::build_speculating as build;
    use crate::jit::optimizing::graph::{BlockId, Graph, Node};
    use crate::jit::optimizing::tries::tests as tries;
    use crate::jit::optimizing::{LOW, corpus_of_bodies, test_snapshot_with_arguments};

    /// The live ranges computed the plain way, the oracle the computation in
    /// use is held to: what each interrupt point names read there of every
    /// register, and every block's live values built afresh from its reads and
    /// its successors' in every round until nothing changes.
    mod reference {
        use std::collections::{BTreeMap, BTreeSet};

        use super::super::{Bindings, Intervals, Need, Ranges, bind, poll_target, unnamed_there};
        use crate::jit::optimizing::graph::{BlockId, Graph, Node, ValueId};
        use crate::jit::optimizing::liveness::PointKind;

        type Read = (u32, ValueId, Need);

        /// What `intervals` is to answer of the values.
        #[derive(Debug, PartialEq)]
        pub(super) struct Lives {
            pub(super) live_in: BTreeMap<BlockId, Vec<ValueId>>,
            pub(super) ranges: Vec<Vec<(u32, u32)>>,
            pub(super) needed: Vec<Vec<(u32, u32)>>,
            pub(super) register_uses: Vec<Vec<u32>>,
        }

        /// Every value `bindings` has the point `kind` of `block` name, at each
        /// of the ways its frame goes on.
        fn named(
            graph: &Graph,
            (block, kind, position): (BlockId, PointKind, u32),
            bindings: &Bindings,
            reads: &mut Vec<Read>,
        ) {
            let there = unnamed_there(graph, block, kind);
            let ways = [
                (Some(&there.before), position),
                (there.in_send.as_ref(), position + 1),
            ];
            for (way, position) in ways {
                let Some(way) = way else {
                    continue;
                };
                for (register, bound) in (0..).zip(bindings) {
                    if let Some(value) = bound
                        && !way.entirely.contains(register)
                        && !graph.shared.contains(register)
                    {
                        let need = if way.unless_retained.contains(register) {
                            Need::Retained
                        } else {
                            Need::Anywhere
                        };
                        reads.push((position, *value, need));
                    }
                }
            }
        }

        /// Every read of `block`, from `bindings` at its top.
        fn reads_of(graph: &Graph, found: &Intervals, block: BlockId) -> Vec<Read> {
            let positions = &found.positions;
            let mut bindings = (found.entry_bindings.all_at(block))
                .expect("a block in the order has its bindings");
            let mut reads = Vec::new();
            for (index, node) in graph.block(block).nodes.iter().enumerate() {
                let position = positions.node_use(block, index);
                match node {
                    Node::Frame { reads: read, .. } => {
                        let operands = read.iter().map(|(_, value)| *value);
                        reads.extend(operands.map(|value| (position, value, Need::Anywhere)));
                        let point = (block, PointKind::Frame { node: index }, position);
                        named(graph, point, &bindings, &mut reads);
                    }
                    Node::Copy { .. } => {}
                    _ => {
                        let operands = node.uses().into_iter();
                        reads.extend(operands.map(|value| (position, value, Need::Register)));
                    }
                }
                if node.trap().is_some() {
                    let point = (block, PointKind::Trap { node: Some(index) }, position);
                    named(graph, point, &bindings, &mut reads);
                }
                bind(&mut bindings, node, &graph.shared);
            }
            let position = positions.end_use(block);
            reads.extend(
                (graph.block(block).end.uses()).map(|value| (position, value, Need::Register)),
            );
            if poll_target(graph, block).is_some() {
                named(
                    graph,
                    (block, PointKind::Poll, position),
                    &bindings,
                    &mut reads,
                );
            }
            if graph.end_trap(block).is_some() {
                let point = (block, PointKind::Trap { node: None }, position);
                named(graph, point, &bindings, &mut reads);
            }
            for successor in graph.block(block).end.successors() {
                let target = graph.block(successor);
                for (way, predecessor) in target.predecessors.iter().enumerate() {
                    if *predecessor == block {
                        reads.extend(target.phis.iter().map(|phi| {
                            let need = Need::Phi(phi.value);
                            (positions.end_definition(block), phi.inputs[way], need)
                        }));
                    }
                }
            }
            reads
        }

        /// The values live at each block's top and the ranges, by `reads`. A
        /// value nothing reads has its definition's own position where
        /// `made_lives`.
        fn live(
            graph: &Graph,
            found: &Intervals,
            reads: &BTreeMap<BlockId, Vec<Read>>,
            made_lives: bool,
        ) -> (BTreeMap<BlockId, Vec<ValueId>>, Vec<Ranges>) {
            let positions = &found.positions;
            let defined: BTreeMap<BlockId, BTreeMap<ValueId, u32>> = (positions.order.iter())
                .map(|block| {
                    let data = graph.block(*block);
                    let phis = data.phis.iter().map(|phi| phi.value);
                    let phis = phis.map(|value| (value, positions.phi_definition(*block)));
                    let nodes = data.nodes.iter().enumerate().filter_map(|(index, node)| {
                        Some((node.defined()?, positions.node_definition(*block, index)))
                    });
                    (*block, phis.chain(nodes).collect())
                })
                .collect();
            let mut live_in: BTreeMap<BlockId, BTreeSet<ValueId>> = (positions.order.iter())
                .map(|block| (*block, BTreeSet::new()))
                .collect();
            let last_of = |block: BlockId, live_in: &BTreeMap<BlockId, BTreeSet<ValueId>>| {
                let mut last: BTreeMap<ValueId, u32> = BTreeMap::new();
                let read = reads[&block]
                    .iter()
                    .map(|(position, value, _)| (*value, *position));
                let successors = graph.block(block).successors().into_iter();
                let handed = successors.flat_map(|successor| {
                    let exit = positions.exit(graph, block, successor);
                    live_in[&successor].iter().map(move |value| (*value, exit))
                });
                for (value, position) in read.chain(handed) {
                    let last = last.entry(value).or_insert(position);
                    *last = (*last).max(position);
                }
                last
            };
            loop {
                let before = live_in.clone();
                for block in positions.order.iter().rev() {
                    let last = last_of(*block, &live_in);
                    let own = &defined[block];
                    let live = last.into_keys().filter(|value| !own.contains_key(value));
                    live_in.insert(*block, live.collect());
                }
                if live_in == before {
                    break;
                }
            }
            let mut covered: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); graph.values.len()];
            for block in &positions.order {
                let own = &defined[block];
                for (value, last) in last_of(*block, &live_in) {
                    let start = own.get(&value).copied().unwrap_or(positions.entry(*block));
                    covered[value.index()].extend(start..=last);
                }
                if made_lives {
                    for (value, position) in own {
                        covered[value.index()].insert(*position);
                    }
                }
            }
            let ranges = covered.into_iter().map(|covered| {
                let mut ranges: Vec<(u32, u32)> = Vec::new();
                for position in covered {
                    match ranges.last_mut() {
                        Some((_, end)) if *end == position => *end += 1,
                        _ => ranges.push((position, position + 1)),
                    }
                }
                ranges
            });
            let live_in = live_in.into_iter();
            let live_in = live_in.map(|(block, values)| (block, values.into_iter().collect()));
            (live_in.collect(), ranges.collect())
        }

        pub(super) fn lives(graph: &Graph, found: &Intervals) -> Lives {
            let order = &found.positions.order;
            let mut reads: BTreeMap<BlockId, Vec<Read>> = (order.iter())
                .map(|block| (*block, reads_of(graph, found, *block)))
                .collect();
            let (live_in, ranges) = live(graph, found, &reads, true);
            let mut register_uses = vec![BTreeSet::new(); graph.values.len()];
            for (position, value, need) in reads.values().flatten() {
                if *need == Need::Register {
                    register_uses[value.index()].insert(*position);
                }
            }
            // Without what is named for a block alone, and the phis only that
            // reads: one after another, until each left is read.
            for reads in reads.values_mut() {
                reads.retain(|(_, _, need)| *need != Need::Retained);
            }
            let phis = || graph.blocks.iter().flat_map(|block| &block.phis);
            let mut read: BTreeSet<ValueId> = BTreeSet::new();
            loop {
                let before = read.len();
                let by_code = (reads.values().flatten())
                    .filter(|(_, _, need)| !matches!(need, Need::Phi(_)))
                    .map(|(_, value, _)| *value);
                read.extend(by_code);
                for phi in phis() {
                    if read.contains(&phi.value) {
                        read.extend(&phi.inputs);
                    }
                }
                if read.len() == before {
                    break;
                }
            }
            for reads in reads.values_mut() {
                reads.retain(|(_, _, need)| match need {
                    Need::Phi(phi) => read.contains(phi),
                    _ => true,
                });
            }
            let (_, needed) = live(graph, found, &reads, false);
            Lives {
                live_in,
                ranges,
                needed,
                register_uses: (register_uses.into_iter())
                    .map(|uses| uses.into_iter().collect())
                    .collect(),
            }
        }
    }

    /// Over every body the JIT's and the shipped modules' snapshots hold
    /// and every graph the inlining corpus's trees plan, speculating and
    /// not, as built and with its representations chosen, the intervals a
    /// compile allocates over are those the reference computes: every block's
    /// live-in values, in the same ascending order, every range, those held
    /// for a block alone apart, and every use. The represented graphs hold
    /// `Float64`s, and some hold a value for a block alone.
    // spec: runtime.memory.variable-lifetime
    #[test]
    fn the_intervals_are_the_reference_computation_s() {
        use crate::jit::optimizing::build::{build_inlined, build_represented};
        use crate::jit::optimizing::plan::plan_with;
        use crate::jit::optimizing::{SWEEP_LIMITS, Speculation, inlining_corpus, shipped_bodies};

        let mut retained = 0usize;
        let mut compare = |graph: &Graph| {
            let found = intervals(graph, &block_order(graph));
            let expected = reference::lives(graph, &found);
            for (block, live) in &expected.live_in {
                let found = found.sets.values(found.live_in[block.index()]);
                assert_eq!(&found, live, "{block:?} {graph:#?}");
            }
            assert_eq!(found.ranges, expected.ranges, "{graph:#?}");
            assert_eq!(found.register_uses, expected.register_uses, "{graph:#?}");
            if let Some(needed) = &found.needed {
                assert_eq!(needed, &expected.needed, "{graph:#?}");
                retained += 1;
            }
        };
        let mut graphs = 0usize;
        let mut floats = 0usize;
        for snapshot in corpus_of_bodies().iter().chain(&shipped_bodies()) {
            for speculation in [Speculation::Traps, Speculation::None] {
                compare(&crate::jit::optimizing::build::build(snapshot, speculation));
                graphs += 1;
            }
        }
        for tree in inlining_corpus() {
            for speculation in [Speculation::Traps, Speculation::None] {
                let plan = plan_with(&tree, &SWEEP_LIMITS, speculation);
                compare(&build_inlined(&tree, &plan, speculation));
                let represented = build_represented(&tree, &plan, speculation);
                floats += usize::from(represented.holds_float64());
                compare(&represented);
                graphs += 2;
            }
        }
        assert!(graphs > 100, "{graphs} graphs compared");
        assert!(floats > 0, "a represented graph holds a Float64");
        assert!(retained > 0, "a graph holds a value for a block alone");
    }

    thread_local! {
        /// The steps finding the values live at the blocks' tops has taken,
        /// each a look at one block, beside those of the sets (`tries`).
        static STEPS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn count_a_step() {
        STEPS.set(STEPS.get() + 1);
    }

    /// `r3 := 0. r7 := self.`, then `statements` times
    /// `r5 := <a constant>. r3 := r3 + r5`, each addition's fast path beside
    /// its fallback send, then `^r7`: a block and more a statement, every
    /// value but `r7`'s live over a few of them.
    fn a_long_body(statements: u32) -> Graph {
        let mut instructions = vec![
            Instruction::LoadLiteral {
                destination: 3,
                literal: Literal::SmallInteger(0),
            },
            Instruction::LoadSelf { destination: 7 },
        ];
        for statement in 0..statements {
            let start = 2 + 5 * statement;
            instructions.extend([
                Instruction::LoadLiteral {
                    destination: 5,
                    literal: Literal::SmallInteger(statement.into()),
                },
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 6,
                    left: 3,
                    right: 5,
                    target: start + 3,
                },
                Instruction::Jump { target: start + 4 },
                crate::jit::optimizing::test_send(3, 5, 6),
                Instruction::Move {
                    destination: 3,
                    source: 6,
                },
            ]);
        }
        instructions.push(Instruction::Return { register: 7 });
        build(&test_snapshot_with_arguments(instructions, LOW))
    }

    /// What was counted since it was last asked.
    pub(crate) fn taken_steps() -> usize {
        STEPS.take()
    }

    /// Finding the values live at the blocks' tops costs a body in proportion
    /// to its length, never its blocks times its values.
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn the_live_values_of_a_long_body_take_steps_in_proportion_to_it() {
        let taken = |statements: u32| {
            let graph = a_long_body(statements);
            let order = block_order(&graph);
            taken_steps();
            tries::taken_steps();
            intervals(&graph, &order);
            taken_steps() + tries::taken_steps()
        };
        let (short, long) = (taken(500), taken(1_000));
        assert!(short > 0, "the steps are counted");
        assert!(
            long <= 2 * short + short / 4,
            "{long} steps for twice the body of {short}"
        );
    }

    #[test]
    fn the_block_order_puts_every_block_after_its_ways_in_but_a_loop_s_back_edge() {
        for snapshot in corpus_of_bodies() {
            let graph = build(&snapshot);
            let order = block_order(&graph);
            assert_eq!(order[0], BlockId(0));
            assert_eq!(
                order.len(),
                graph.blocks.len(),
                "every built block is reachable"
            );
            let place = |block: BlockId| order.iter().position(|each| *each == block);
            for block in &order {
                for predecessor in &graph.block(*block).predecessors {
                    assert!(
                        place(*predecessor) < place(*block) || graph.block(*block).loop_head,
                        "a way into a block that heads no loop comes before it"
                    );
                }
            }
        }
    }

    #[test]
    fn a_value_lives_from_its_definition_to_its_last_use() {
        // r3 := self. r4 := r3. ^r4
        let graph = build(&test_snapshot_with_arguments(
            vec![
                Instruction::LoadSelf { destination: 3 },
                Instruction::LoadLiteral {
                    destination: 5,
                    literal: Literal::SmallInteger(1),
                },
                Instruction::Move {
                    destination: 4,
                    source: 3,
                },
                Instruction::Return { register: 4 },
            ],
            LOW,
        ));
        let order = block_order(&graph);
        let intervals = intervals(&graph, &order);
        let Node::Receiver { value } = graph.blocks[0].nodes[0] else {
            panic!("the receiver first");
        };
        let positions = &intervals.positions;
        let defined = positions.node_definition(BlockId(0), 0);
        assert_eq!(
            intervals.ranges[value.index()],
            vec![(defined, positions.end_use(BlockId(0)) + 1)]
        );
        assert!(intervals.live_at(value, defined));
        assert!(!intervals.live_at(value, defined - 1));
        assert_eq!(
            intervals.next_register_use(value, defined),
            positions.end_use(BlockId(0)),
            "a binding reads nothing"
        );
    }

    /// A value a description names and no code reads lives into its call and
    /// no further: `r4 := r3` past the call is a binding, which reads nothing.
    // spec: runtime.memory.variable-lifetime
    #[test]
    fn a_value_only_a_description_names_lives_to_its_call_and_no_further() {
        // r3 := self. r6 := r5 foo: r5. r4 := r3. ^r6
        let graph = build(&test_snapshot_with_arguments(
            vec![
                Instruction::LoadSelf { destination: 3 },
                crate::jit::optimizing::test_send(5, 5, 6),
                Instruction::Move {
                    destination: 4,
                    source: 3,
                },
                Instruction::Return { register: 6 },
            ],
            LOW,
        ));
        let intervals = intervals(&graph, &block_order(&graph));
        let Node::Receiver { value } = graph.blocks[0].nodes[0] else {
            panic!("the receiver first");
        };
        let send = intervals.frames[0];
        assert!(intervals.live_at(value, send + 1));
        assert!(!intervals.live_at(value, send + 2));
    }
}
