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
//! **Bindings.** A value is bound to a bytecode register by a frame read,
//! a `Copy`, a fast path's result or a phi; the binding is *dirty* from
//! then until its value is stored into the register's frame word, and
//! decision 2 of the optimizing JIT leaves no store out: before every
//! interrupt point -- a frame node, a back edge's poll, a trap -- every dirty
//! binding is written back, and where control from several blocks meets
//! and a register's binding does not carry on -- the register is dead
//! there, or bound differently without a phi -- the binding is written
//! back on its way in, since no later write-back knows its value, unless
//! the frame no longer needs the register there (`Binding::STALE`).
//! Each write-back is a use of its value, so the value lives until it.
//!
//! **A `Float64`'s shadow** (`r[vm.machine.float-shadow]`). The tagged
//! word a `Float64` has -- the `Float` it was decoded from
//! (`Node::TaggedToFloat`), or the one its first tagging made
//! (`Node::FloatToTagged`) -- is its shadow, and lives in the frame word
//! of each register bound to it: a binding of a `Float64` is *clean* where
//! its frame word holds the shadow, *shadow or mark* where it holds the
//! shadow or the mark that says the value has none yet -- where ways that
//! bring a shadow meet ways that bring none, the mark stored on the
//! latter -- and dirty where it holds nothing of the value. A tagging
//! takes the shadow and stores the word it answers into every register
//! bound to the value, a `Copy` of a value with a shadow copies the word,
//! and a register the frame needs no more keeps no shadow, since the
//! collector's pre-pass may drop its word.
use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use crate::bytecode::leftovers::SortedRanges;

use super::graph::{Block, BlockId, End, Graph, Node, Place, Standing, ValueId};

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

/// What a bytecode register holds: the value bound to it, or `None` for
/// what its frame word holds, and whether the frame word holds the value
/// -- always for `None`; for a `Float64`, its shadow -- and, for a
/// `Float64` whose frame word does not hold its shadow for certain,
/// whether it holds the shadow or the mark (`r[vm.machine.float-shadow]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) value: Option<ValueId>,
    pub(crate) clean: bool,
    pub(crate) shadow_or_mark: bool,
}

impl Binding {
    pub(crate) const FRAME_WORD: Binding = Binding {
        value: None,
        clean: true,
        shadow_or_mark: false,
    };

    /// A register whose frame word holds what no one may read: one the
    /// frame needs no more where ways in that bind it differently
    /// meet, whose bindings are therefore not written back -- the
    /// collector's pre-pass drops the word at every interrupt point until
    /// the register is written again, and no instruction reads it before.
    pub(crate) const STALE: Binding = Binding {
        value: None,
        clean: false,
        shadow_or_mark: false,
    };

    /// `value` bound, its frame word holding it -- for a `Float64`, its
    /// shadow.
    pub(crate) const fn clean(value: ValueId) -> Binding {
        Binding {
            value: Some(value),
            clean: true,
            shadow_or_mark: false,
        }
    }

    /// `value` bound, its frame word holding nothing of it yet.
    pub(crate) const fn dirty(value: ValueId) -> Binding {
        Binding {
            value: Some(value),
            clean: false,
            shadow_or_mark: false,
        }
    }

    /// Whether the frame word holds the bound `Float64`'s shadow, or the
    /// shadow or the mark: what a tagging may take the word for.
    pub(crate) fn holds_shadow_or_mark(self) -> bool {
        self.clean || self.shadow_or_mark
    }

    /// This binding of the same value with the shadow state `state` -- what
    /// a register bound to a `Float64` gets from a way or a sibling.
    fn with_shadow(self, state: Shadow) -> Binding {
        match state {
            Shadow::Holds => Binding {
                clean: true,
                shadow_or_mark: false,
                ..self
            },
            Shadow::OrMark => Binding {
                clean: false,
                shadow_or_mark: true,
                ..self
            },
            Shadow::None => Binding {
                clean: false,
                shadow_or_mark: false,
                ..self
            },
        }
    }

    /// What this binding's frame word holds of its value's shadow.
    pub(crate) fn shadow(self) -> Shadow {
        if self.clean {
            Shadow::Holds
        } else if self.shadow_or_mark {
            Shadow::OrMark
        } else {
            Shadow::None
        }
    }
}

/// What a frame word holds of a `Float64`'s shadow: the shadow, the
/// shadow or the mark, or nothing of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shadow {
    Holds,
    OrMark,
    None,
}

impl Shadow {
    /// What a merge holds where ways that hold `self` and `other` meet:
    /// the shadow where both hold it, nothing where neither holds anything
    /// of it, and otherwise the shadow or the mark, a way that holds
    /// nothing storing the mark (`allocate`'s `edge_moves`).
    fn meet(self, other: Shadow) -> Shadow {
        match (self, other) {
            (Shadow::Holds, Shadow::Holds) => Shadow::Holds,
            (Shadow::None, Shadow::None) => Shadow::None,
            _ => Shadow::OrMark,
        }
    }
}

/// What a way's frame word, bound as `held`, holds of the shadow of the
/// `Float64` `brought` it brings into a merge: what the binding holds,
/// where it is bound to `brought` or to a value of the same word
/// (`word_of`), and otherwise nothing. `join` and the allocator's moves
/// into a merge both judge a way by it.
pub(crate) fn brought_shadow(graph: &Graph, held: Binding, brought: ValueId) -> Shadow {
    let same_word = held
        .value
        .is_some_and(|value| value == brought || word_of(graph, value) == word_of(graph, brought));
    if same_word {
        held.shadow()
    } else {
        Shadow::None
    }
}

/// The value whose word `value` is: past every tagging (`Node::FloatToTagged`,
/// whose word is its input's shadow) and every decoding
/// (`Node::TaggedToFloat`, whose shadow is the word it decoded) to the
/// value that has the word first. Two values whose words are one value's
/// are one word wherever both are bound -- a frame word that holds one
/// holds the other. A value whose definition is not placed yet, as a pass
/// that inserts nodes leaves it, is its own.
pub(crate) fn word_of(graph: &Graph, value: ValueId) -> ValueId {
    let mut value = value;
    loop {
        let Some(definition) = graph.values.get(value.index()) else {
            return value;
        };
        let Place::Node(index) = definition.place else {
            return value;
        };
        let node = graph
            .blocks
            .get(definition.block.index())
            .and_then(|block| block.nodes.get(index));
        match node {
            Some(
                Node::FloatToTagged {
                    value: defined,
                    input,
                    ..
                }
                | Node::TaggedToFloat {
                    value: defined,
                    input,
                    ..
                },
            ) if *defined == value => value = *input,
            _ => return value,
        }
    }
}

/// The register whose frame word a `Copy` of `source` into
/// `destination` copies, under `bindings` before the copy: none where the
/// destination's frame word holds the source's word already -- it is
/// bound to the source, or clean to a value of the same word
/// (`word_of`) -- or where the source is no `Float64`, or one no register
/// holds the shadow of, or the shadow or the mark of; otherwise the
/// register that holds the shadow, or the shadow or the mark, with what it
/// holds, which the destination then holds too.
pub(crate) fn copied_shadow(
    graph: &Graph,
    bindings: &[Binding],
    destination: u16,
    source: ValueId,
) -> Option<u16> {
    let held = bindings.get(usize::from(destination))?;
    if held.value == Some(source) || !graph.is_float(source) {
        return None;
    }
    if held.clean
        && held
            .value
            .is_some_and(|value| word_of(graph, value) == word_of(graph, source))
    {
        return None;
    }
    let word = word_of(graph, source);
    // The shadow is asked first: it is a bit of the binding, where the
    // word is a walk of the value's definitions.
    let sibling = |wanted: Shadow| {
        bindings.iter().position(|binding| {
            binding.shadow() == wanted
                && binding
                    .value
                    .is_some_and(|value| value == source || word_of(graph, value) == word)
        })
    };
    let register = sibling(Shadow::Holds).or_else(|| sibling(Shadow::OrMark))?;
    Some(u16::try_from(register).expect("internal: a register number fits a u16"))
}

/// The registers a frame node's write-back marks: each it keeps that is
/// bound to a `Float64` whose frame word holds nothing of it -- so that
/// the collector, which may run under the node, reads no word the
/// interpreter's frame no longer holds -- but for one the frame
/// needs no more there, whose word the pre-pass drops.
pub(crate) fn marked_at_frame(graph: &Graph, bindings: &[Binding], node: &Node) -> Vec<u16> {
    let Node::Frame { kept, .. } = node else {
        return Vec::new();
    };
    let unmarked: Vec<u16> = kept
        .iter()
        .copied()
        .filter(|register| {
            bindings.get(usize::from(*register)).is_some_and(|binding| {
                binding
                    .value
                    .is_some_and(|value| graph.is_float(value) && binding.shadow() == Shadow::None)
            })
        })
        .collect();
    if unmarked.is_empty() {
        return unmarked;
    }
    let lost = lost_at_frame(graph, node);
    unmarked
        .into_iter()
        .filter(|register| !lost.contains(*register))
        .collect()
}

/// The registers whose frame words nobody reads any more under the frame
/// node `node`, whichever blocks its frame made: those it needs no more once
/// a callee of the instruction has its arguments, and those of ended
/// stretches (`Graph::lost_at`). One only a block reading the frame by
/// reference may still read is none of them: a frame that made such a block
/// is traced through that word, which so must hold a value or the mark.
fn lost_at_frame(graph: &Graph, node: &Node) -> SortedRanges {
    let Node::Frame {
        scope,
        program_counter,
        ..
    } = node
    else {
        return SortedRanges::default();
    };
    graph.lost_at(*scope, *program_counter, Standing::InSend)
}

/// The registers of `kept`, those the frame node `node` keeps, in whose
/// frame words the code past the node finds no shadow of the `Float64`
/// `bound` says each is bound to: `lost_at_frame`'s, and one only a block
/// reading the frame by reference may still read (`Graph::nilled_at`) where
/// another register the frame needs whichever blocks it made is bound to
/// the same word. A collection under the node finds the frame standing and
/// neither traces nor rewrites the word of such a register where the frame
/// made no such block, which only the run decides
/// (`r[vm.machine.standing-frames]`): the code takes the shadow from the
/// other register, which has it in its own frame word. Where there is none
/// no instruction reads the value any more, and the word is read only where
/// the frame's note says that such a block was made, whose frame is traced
/// through it: by the code where it leaves the register its word -- before a
/// frame node that does not keep it and on a way into a merge -- through
/// `Node::FloatForBlocks`, which tests the note first, and by an exit through
/// the descriptions, which list it under the same note
/// (`description::RetainedRegisters`).
pub(crate) fn unshadowed_past_frame(
    graph: &Graph,
    node: &Node,
    kept: &[u16],
    bound: impl Fn(u16) -> Option<ValueId>,
) -> Vec<u16> {
    let Node::Frame {
        scope,
        program_counter,
        ..
    } = node
    else {
        return Vec::new();
    };
    let floats: Vec<(u16, ValueId)> = kept
        .iter()
        .filter_map(|register| Some((*register, bound(*register)?)))
        .filter(|(_, value)| graph.is_float(*value))
        .collect();
    if floats.is_empty() {
        return Vec::new();
    }
    let lost = lost_at_frame(graph, node);
    let nilled = graph.nilled_at(*scope, *program_counter, Standing::InSend);
    // Sorted, so that a register asks for its word without looking at every
    // other one's.
    let mut needed: Vec<ValueId> = floats
        .iter()
        .filter(|(register, _)| !nilled.contains(*register))
        .map(|(_, value)| word_of(graph, *value))
        .collect();
    needed.sort_unstable();
    floats
        .into_iter()
        .filter(|(register, value)| {
            lost.contains(*register)
                || nilled.contains(*register)
                    && needed.binary_search(&word_of(graph, *value)).is_ok()
        })
        .map(|(register, _)| register)
        .collect()
}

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
            note(phi.register);
        }
        for node in &block.nodes {
            match node {
                Node::FrameRead { register, .. } => note(*register),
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
                    if let Some(written) = written {
                        note(*written);
                    }
                }
                Node::Constant { .. }
                | Node::Receiver { .. }
                | Node::OwnSlotLoad { .. }
                | Node::CurrentClass { .. }
                | Node::Overlay { .. }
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
                | Node::FloatForBlocks { .. }
                | Node::TaggedToFloat { .. }
                | Node::FloatConstant { .. }
                | Node::EliminatedBlock { .. } => {}
            }
        }
    }
    highest
}

/// What `node` does to the bindings, past its code: the frame node's
/// write-back and its leaving every register but those it keeps to its
/// frame word -- one it keeps that is bound to a `Float64` marked where
/// its word held nothing of it (`marked_at_frame`), and holding nothing of
/// it where the frame needs it no more there -- a frame read's clean
/// binding, a `Copy`'s and a fast path's dirty one -- a `Copy`'s clean
/// where the destination's word is the source's already, and holding
/// what a sibling holds of a `Float64`'s shadow where it copies the
/// sibling's word (`copied_shadow`) -- a tagging's leaving every register
/// bound to its input holding the shadow, and an overlay's ending its
/// registers' bindings unwritten (`Binding::STALE`).
/// What a `Copy` of `source` into `destination` binds the register to,
/// where it held another value: `source`, clean where the register's word
/// already holds `source`'s word -- the word of the `Float64` it tags or
/// untags (`word_of`) -- and otherwise dirty, holding the shadow a sibling
/// register's word holds (`copied_shadow`), or clean where the copy
/// stores the word the register is bound to as the shadow
/// (`stored_shadow`). Kept out of `bind`, which every pass over the nodes
/// runs, so that its common arms stay small.
#[inline(never)]
fn copied(graph: &Graph, bindings: &[Binding], destination: u16, source: ValueId) -> Binding {
    let held = bindings[usize::from(destination)];
    if held.clean
        && held
            .value
            .is_some_and(|value| word_of(graph, value) == word_of(graph, source))
    {
        return Binding::clean(source);
    }
    match copied_shadow(graph, bindings, destination, source) {
        Some(sibling) => {
            Binding::dirty(source).with_shadow(bindings[usize::from(sibling)].shadow())
        }
        None if unwritten_shadow(graph, held, source).is_some() => Binding::clean(source),
        None => Binding::dirty(source),
    }
}

/// The tagged value a `Copy` of the `Float64` `source` into `destination`
/// stores into the destination's frame word, under `bindings` before the
/// copy, where no sibling's word holds the shadow (`copied_shadow`): the
/// value the destination is bound to and has not written back, where its
/// word is `source`'s -- the word `source` was decoded from
/// (`Node::TaggedToFloat`), as a loop's entry converts the value a
/// register brings, or the box a tagging of it answered. So a `Float64`
/// bound to a register keeps the word the program has seen in the
/// register's frame word, and an exit takes that `Float` rather than make
/// a second one (`r[vm.machine.float-shadow]`). The copy reads the value,
/// which lives until it (`intervals_knowing`) in a machine register (a
/// frame node, past which no tagged value lives, would have bound the
/// register to its frame word). `None` otherwise.
pub(crate) fn stored_shadow(
    graph: &Graph,
    bindings: &[Binding],
    destination: u16,
    source: ValueId,
) -> Option<ValueId> {
    // Asked of every copy: a tagged source, every one of a graph without
    // a `Float64`, is answered first.
    if !graph.is_float(source) {
        return None;
    }
    let held = *bindings.get(usize::from(destination))?;
    if held.value == Some(source) || copied_shadow(graph, bindings, destination, source).is_some() {
        return None;
    }
    unwritten_shadow(graph, held, source)
}

/// `stored_shadow`'s value, `held` the destination's binding, before
/// the siblings are asked.
fn unwritten_shadow(graph: &Graph, held: Binding, source: ValueId) -> Option<ValueId> {
    let value = held.value?;
    (!held.clean
        && graph.is_float(source)
        && !graph.is_float(value)
        && word_of(graph, value) == word_of(graph, source))
    .then_some(value)
}

/// `bind` at a frame node that keeps registers: a register the node
/// keeps is one its instruction leaves alone -- its binding, and its frame
/// word, stay as they are, but for the mark its write-back stores, and a
/// shadow a collection under it may leave behind (`unshadowed_past_frame`) --
/// and every other is its frame word.
#[inline(never)]
fn bind_keeping_frame(graph: &Graph, bindings: &mut [Binding], node: &Node, kept: &[u16]) {
    let marked = marked_at_frame(graph, bindings, node);
    let unshadowed = unshadowed_past_frame(graph, node, kept, |register| {
        bindings.get(usize::from(register))?.value
    });
    for (register, binding) in bindings.iter_mut().enumerate() {
        let number = u16::try_from(register).expect("internal: a register number fits a u16");
        if !kept.contains(&number) {
            *binding = Binding::FRAME_WORD;
        } else if unshadowed.contains(&number) {
            *binding = binding.with_shadow(Shadow::None);
        } else if marked.contains(&number) {
            *binding = binding.with_shadow(Shadow::OrMark);
        }
    }
}

pub(crate) fn bind(graph: &Graph, bindings: &mut [Binding], node: &Node) {
    match node {
        Node::FrameRead { register, value } => {
            bindings[usize::from(*register)] = Binding::clean(*value);
        }
        Node::Copy {
            destination_register,
            source,
        } => {
            let destination = usize::from(*destination_register);
            if bindings[destination].value != Some(*source) {
                // A graph without a `Float64` has no tagging, so no two
                // values share a word and no binding a shadow.
                bindings[destination] = if graph.float_free {
                    Binding::dirty(*source)
                } else {
                    copied(graph, bindings, *destination_register, *source)
                };
            }
        }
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
        } => {
            bindings[usize::from(*destination_register)] = Binding::dirty(*value);
        }
        // Most frame nodes keep nothing -- every one of a graph without a
        // `Float64`, or of a twin's.
        Node::Frame { kept, .. } => {
            if kept.is_empty() {
                bindings.fill(Binding::FRAME_WORD);
            } else {
                bind_keeping_frame(graph, bindings, node, kept);
            }
        }
        Node::Overlay { ranges } => {
            for range in ranges {
                let end = usize::from(range.end).min(bindings.len());
                for binding in bindings.iter_mut().take(end).skip(usize::from(range.start)) {
                    *binding = Binding::STALE;
                }
            }
        }
        // The tagging stores the word it answers -- the shadow, or the box
        // it made -- into every register bound to its input
        // (`allocate::Tagging`).
        Node::FloatToTagged { input, .. } => {
            for binding in bindings.iter_mut() {
                if binding.value == Some(*input) {
                    *binding = Binding::clean(*input);
                }
            }
        }
        // Where the frame made a block, the word goes into every register
        // bound to the input, and where it did not, the mark into each that
        // held nothing of it (`allocate::ForBlocks`): which, the code past
        // the node does not know.
        Node::FloatForBlocks { input, .. } => {
            for binding in bindings.iter_mut() {
                if binding.value == Some(*input) && binding.shadow() == Shadow::None {
                    *binding = binding.with_shadow(Shadow::OrMark);
                }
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
        | Node::TaggedToFloat { .. }
        | Node::FloatConstant { .. }
        | Node::EliminatedBlock { .. } => {}
    }
}

/// The bindings at the top of `successor` from those its predecessors
/// leave it with, `None` for a predecessor not yet seen: a phi's register
/// is bound to the phi, dirty unless every way in brings its input
/// clean; a register every way in binds to one value stays bound to it;
/// any other is its frame word, every dirty binding of it written back on
/// its way in. A register the frame needs no more at `successor`'s top
/// (`dead`) is `Binding::STALE` where several ways meet and one binds it,
/// and nothing of it is written back. One a refused frame brought something in
/// is its frame word at the loop's head, though every way agrees
/// (`Graph::refused_at`). A `Float64`'s binding holds what every way's holds of
/// its shadow where they agree, and otherwise the shadow or the mark
/// (`Shadow::meet`) -- a way that brings a phi's input in another
/// register holding nothing of it -- but nothing of it in a register
/// `lost` holds, whose word holds nothing of a value there: a dead one's,
/// and that of an inlined block whose stretch has ended. `floats` says whether the graph holds a `Float64`
/// (`Graph::holds_float64`): without one, no binding has a shadow to meet,
/// and a phi's is clean where every way brings its input clean.
///
/// The phis are joined after the other registers rather than looked up
/// for each: a join is the fixed point's step, made at every top in every
/// round of every liveness the compile asks for.
pub(crate) fn join(
    graph: &Graph,
    successor: BlockId,
    incoming: &[Option<&[Binding]>],
    register_count: usize,
    tops: &LazyTops,
    floats: bool,
) -> Vec<Binding> {
    let block = graph.block(successor);
    // A loop's head has an entry besides, of a frame switching in from the
    // interpreter, whose frame words
    // hold what the interpreter's frame holds: the shadow of every `Float64`
    // the entry reads from them, a way in that holds it
    // (`r[vm.machine.float-shadow]`).
    // A block no poll enters has no such way: nothing to meet.
    let switched_in = (floats
        && block
            .predecessors
            .iter()
            .any(|predecessor| poll_target(graph, *predecessor) == Some(successor)))
    .then_some(Shadow::Holds);
    let with_switched_in = |shadow: Shadow| switched_in.map_or(shadow, |entry| shadow.meet(entry));
    let mut joined = vec![Binding::FRAME_WORD; register_count];
    if floats {
        join_registers::<true>(graph, incoming, &mut joined, tops, switched_in);
    } else {
        join_registers::<false>(graph, incoming, &mut joined, tops, switched_in);
    }
    // A value bound to a register nobody needs at the merge is held there
    // for no one: kept bound, a loop's head would keep it live round the
    // loop, for write-backs nobody reads and the head's entry to bring.
    if incoming.len() > 1 {
        for range in tops.get().dead_ranges() {
            let end = usize::from(range.end).min(register_count);
            for slot in joined.iter_mut().take(end).skip(usize::from(range.start)) {
                if slot.value.is_some() {
                    *slot = Binding::STALE;
                }
            }
        }
    }
    for register in graph.refused_at(successor) {
        if let Some(slot) = joined.get_mut(usize::from(register))
            && slot.value.is_some()
        {
            *slot = Binding::FRAME_WORD;
        }
    }
    // The phis' registers, the first phi of a register deciding it.
    for phi in block.phis.iter().rev() {
        let register = usize::from(phi.register);
        let Some(slot) = joined.get_mut(register) else {
            continue;
        };
        if !floats {
            let clean = incoming.iter().zip(&phi.inputs).all(|(bindings, input)| {
                bindings.is_none_or(|bindings| bindings[register] == Binding::clean(*input))
            });
            *slot = Binding {
                value: Some(phi.value),
                clean,
                shadow_or_mark: false,
            };
            continue;
        }
        // What each way's frame word holds of the input it brings.
        let mut ways = incoming
            .iter()
            .zip(&phi.inputs)
            .filter_map(|(bindings, input)| {
                Some(brought_shadow(graph, (*bindings)?[register], *input))
            });
        let met = with_switched_in(
            ways.next()
                .map_or(Shadow::Holds, |first| ways.fold(first, Shadow::meet)),
        );
        *slot = if graph.is_float(phi.value) {
            Binding::dirty(phi.value).with_shadow(if tops.get().lost(register) {
                Shadow::None
            } else {
                met
            })
        } else {
            Binding {
                value: Some(phi.value),
                clean: met == Shadow::Holds,
                shadow_or_mark: false,
            }
        };
    }
    joined
}

/// `join`'s registers but the phis': each holds what every way agrees on,
/// a `Float64`'s binding met over the ways' shadows (`FLOATS`), and is
/// stale where the ways disagree and the register is dead. Instantiated
/// apart for a graph without a `Float64`, whose loop then meets no shadow
/// and keeps its bindings in registers as it did before shadows were.
fn join_registers<const FLOATS: bool>(
    graph: &Graph,
    incoming: &[Option<&[Binding]>],
    joined: &mut [Binding],
    tops: &LazyTops,
    switched_in: Option<Shadow>,
) {
    // A block of one way in takes what the way brings, a `Float64`'s
    // binding but for its shadow: no register disagrees, so the top's
    // dead registers are asked of a `Float64`'s alone.
    let mut ways = incoming.iter().flatten();
    if let (Some(only), None) = (ways.next(), ways.next()) {
        joined.copy_from_slice(only);
        if !FLOATS {
            return;
        }
        let Some(entry) = switched_in else {
            // Without a frame's entry as a way in, a binding keeps the
            // shadow its way brings, but in a register the pre-pass may
            // drop: only those are asked after, not every register.
            let count = joined.len();
            for range in tops.get().lost_ranges() {
                let end = usize::from(range.end).min(count);
                for slot in joined.iter_mut().take(end).skip(usize::from(range.start)) {
                    if let Some(value) = slot.value
                        && graph.is_float(value)
                    {
                        *slot = slot.with_shadow(Shadow::None);
                    }
                }
            }
            return;
        };
        for (register, slot) in joined.iter_mut().enumerate() {
            if let Some(value) = slot.value
                && graph.is_float(value)
            {
                *slot = slot.with_shadow(if tops.get().lost(register) {
                    Shadow::None
                } else {
                    slot.shadow().meet(entry)
                });
            }
        }
        return;
    }
    for (register, slot) in joined.iter_mut().enumerate() {
        let mut seen = incoming.iter().flatten().map(|bindings| bindings[register]);
        let Some(first) = seen.next() else {
            continue;
        };
        let mut agreed = first;
        let mut agree = true;
        let mut shadow = first.shadow();
        for binding in seen {
            if binding.value != agreed.value {
                agree = false;
                break;
            }
            agreed.clean &= binding.clean;
            if FLOATS {
                shadow = shadow.meet(binding.shadow());
            }
        }
        if agree {
            *slot = match agreed.value {
                // Asked only of a `Float64`'s binding: every other
                // binding's shadow is its frame word's, which the
                // pre-pass drops only where `tops.dead` says.
                Some(value) if FLOATS && graph.is_float(value) => {
                    agreed.with_shadow(if tops.get().lost(register) {
                        Shadow::None
                    } else {
                        switched_in.map_or(shadow, |entry| shadow.meet(entry))
                    })
                }
                _ => agreed,
            };
        } else if tops.get().dead(register) {
            *slot = Binding::STALE;
        }
    }
}

/// What the leftover analysis says of the registers at a block's top:
/// those the frame no longer needs, and those of the inlined blocks whose
/// stretches have ended there (`Graph::lost_at_top`), which only a
/// `Float64`'s shadow asks after. Found once a block: the fixed point
/// joins at each top many times.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tops {
    dead: SortedRanges,
    lost: SortedRanges,
}

impl Tops {
    /// The registers the frame needs no more at the top.
    pub(crate) fn dead_ranges(&self) -> &[Range<u16>] {
        &self.dead
    }

    /// Whether `register` is dead at the top.
    fn dead(&self, register: usize) -> bool {
        u16::try_from(register).is_ok_and(|register| self.dead.contains(register))
    }

    /// Whether `register`'s word holds nothing of a value any more at the
    /// top: dead, or of an ended stretch (`Graph::lost_at`).
    fn lost(&self, register: usize) -> bool {
        u16::try_from(register).is_ok_and(|register| self.lost.contains(register))
    }

    /// The registers whose words hold nothing of a value any more at the
    /// top (`Graph::lost_at`).
    pub(crate) fn lost_ranges(&self) -> impl Iterator<Item = &Range<u16>> {
        self.lost.iter()
    }

    /// The top of `block`, reading the leftover analysis only where
    /// `knowing`, and the ended stretches only where `floats`.
    pub(crate) fn of_block(graph: &Graph, block: BlockId, knowing: bool, floats: bool) -> Tops {
        if !knowing {
            return Tops::default();
        }
        Tops {
            dead: graph.dead_at_top(block),
            lost: if floats {
                graph.lost_at_top(block)
            } else {
                SortedRanges::default()
            },
        }
    }
}

/// The `Tops` of the blocks a pass has asked after, by the point the
/// leftover analysis is read at (`Block::stands_at`) and whether the
/// ended stretches were: what a top holds depends on that point and the
/// graph's scopes alone, which no pass after the build changes, so that
/// the fixed points a pass asks for one after another -- after each fold,
/// for each round of write-backs -- read the analysis once a top.
#[derive(Default)]
pub(crate) struct TopsCache {
    /// By the point's scope, then its program counter, then whether the
    /// ended stretches were read: an index, since every join asks.
    found: RefCell<Vec<Vec<TopsAtPoint>>>,
}

/// A point's `Tops`, found without and with the ended stretches, each
/// once asked for.
type TopsAtPoint = [Option<Rc<Tops>>; 2];

impl TopsCache {
    /// `block`'s top, read as `Tops::of_block` reads it.
    pub(crate) fn of_block(
        &self,
        graph: &Graph,
        block: BlockId,
        knowing: bool,
        floats: bool,
    ) -> Rc<Tops> {
        if !knowing {
            return Rc::new(Tops::default());
        }
        let (scope, program_counter) = graph.block(block).stands_at;
        let (scope, program_counter) = (scope.0 as usize, program_counter as usize);
        let mut found = self.found.borrow_mut();
        if found.len() <= scope {
            found.resize_with(scope + 1, Vec::new);
        }
        let points = &mut found[scope];
        if points.len() <= program_counter {
            points.resize_with(program_counter + 1, Default::default);
        }
        Rc::clone(
            points[program_counter][usize::from(floats)]
                .get_or_insert_with(|| Rc::new(Tops::of_block(graph, block, knowing, floats))),
        )
    }
}

/// A block's `Tops`, found the first time a join asks: a join whose ways
/// agree on every register and bind no `Float64` there -- every block of
/// one way in without one -- never asks, and the leftover analysis is
/// read at a merge's top only.
pub(crate) struct LazyTops<'graph> {
    graph: &'graph Graph,
    block: BlockId,
    knowing: bool,
    floats: bool,
    cache: &'graph TopsCache,
    found: OnceCell<Rc<Tops>>,
}

impl<'graph> LazyTops<'graph> {
    /// The top of `block`, read as `Tops::of_block` reads it, through
    /// `cache`.
    pub(crate) fn of_block(
        graph: &'graph Graph,
        block: BlockId,
        (knowing, floats): (bool, bool),
        cache: &'graph TopsCache,
    ) -> LazyTops<'graph> {
        LazyTops {
            graph,
            block,
            knowing,
            floats,
            cache,
            found: OnceCell::new(),
        }
    }

    fn get(&self) -> &Tops {
        self.found.get_or_init(|| {
            self.cache
                .of_block(self.graph, self.block, self.knowing, self.floats)
        })
    }
}

/// The bindings at each block's top, `None` for a block not in the
/// order, found by iterating the joins to their fixed point: a loop's
/// head is first joined from its ways in from before it. `knowing` says
/// whether the leftover analysis the graph's scopes carry is read, its
/// tops kept in `tops` for the next fixed point over the same graph.
pub(crate) fn entry_bindings(
    graph: &Graph,
    positions: &Positions,
    register_count: usize,
    knowing: bool,
    tops: &TopsCache,
) -> Vec<Option<Vec<Binding>>> {
    FixedPoint::of_graph(graph, positions, (register_count, knowing), tops).entries
}

/// The bindings' fixed point over a graph (`entry_bindings`), kept so
/// that the fixed point over the graph changed in some of its blocks --
/// a pass's next round -- starts from it (`FixedPoint::after`).
pub(crate) struct FixedPoint {
    /// The bindings at each block's top, `None` for a block not in the
    /// order.
    pub(crate) entries: Vec<Option<Vec<Binding>>>,
    /// For each block, what it leaves each successor with.
    exits: Vec<Vec<(BlockId, Vec<Binding>)>>,
    /// Whether each block's entry changed after its first join: a block
    /// whose did not left its successors, from the first, what it leaves
    /// them at the fixed point.
    revised: Vec<bool>,
    order: Vec<BlockId>,
    register_count: usize,
    knowing: bool,
    floats: bool,
}

impl FixedPoint {
    /// The fixed point over `graph`, from no block's bindings known.
    pub(crate) fn of_graph(
        graph: &Graph,
        positions: &Positions,
        (register_count, knowing): (usize, bool),
        tops: &TopsCache,
    ) -> FixedPoint {
        let count = graph.blocks.len();
        let mut fixed = FixedPoint {
            entries: vec![None; count],
            exits: vec![Vec::new(); count],
            revised: vec![false; count],
            order: positions.order.clone(),
            register_count,
            knowing,
            // The ended stretches decide only a `Float64`'s shadow
            // (`join`), so a graph without one finds none.
            floats: graph.holds_float64(),
        };
        fixed.iterate(graph, tops, vec![true; count]);
        fixed
    }

    /// The fixed point over `graph`, which is the graph this one was
    /// found over but for the blocks `changed` marks -- their nodes, phis
    /// and ends -- its blocks, ways and order the same: what `of_graph`
    /// finds, joining again only the blocks a changed one reaches.
    ///
    /// Every other block's ways in come from blocks a changed one does
    /// not reach either, so that its joins run as they ran before, round
    /// for round, to the bindings this one holds. A block a changed one
    /// reaches is joined afresh from no bindings known, as `of_graph`
    /// joins it, and gets the same bindings wherever every way into it
    /// from a block not joined again brings, from that block's first
    /// join, what it brings at the end -- which a way back cannot, since
    /// its block is reached from the block it leads to. Where one does
    /// not, the joins in `of_graph`'s rounds would read bindings this one
    /// no longer holds, and the fixed point is found afresh. A debug build
    /// holds the answer to `of_graph`'s.
    pub(crate) fn after(
        mut self,
        graph: &Graph,
        positions: &Positions,
        register_count: usize,
        tops: &TopsCache,
        changed: &[bool],
    ) -> FixedPoint {
        let knowing = self.knowing;
        let count = graph.blocks.len();
        if self.order != positions.order
            || self.register_count != register_count
            || self.floats != graph.holds_float64()
            || self.entries.len() != count
        {
            return FixedPoint::of_graph(graph, positions, (register_count, knowing), tops);
        }
        // The blocks a changed one reaches, itself among them.
        let mut joined_again = vec![false; count];
        let mut pending: Vec<usize> = (0..count)
            .filter(|index| changed.get(*index).copied().unwrap_or(false))
            .collect();
        for index in &pending {
            joined_again[*index] = true;
        }
        let mut successors = Vec::new();
        while let Some(index) = pending.pop() {
            successors.clear();
            graph.blocks[index].successors_into(&mut successors);
            for successor in &successors {
                if !std::mem::replace(&mut joined_again[successor.index()], true) {
                    pending.push(successor.index());
                }
            }
        }
        for block in &self.order {
            let index = block.index();
            if joined_again[index] || !self.revised[index] {
                continue;
            }
            successors.clear();
            graph.blocks[index].successors_into(&mut successors);
            if successors
                .iter()
                .any(|successor| joined_again[successor.index()])
            {
                return FixedPoint::of_graph(graph, positions, (register_count, knowing), tops);
            }
        }
        for (index, again) in joined_again.iter().enumerate() {
            if *again {
                self.entries[index] = None;
                self.exits[index].clear();
                self.revised[index] = false;
            }
        }
        self.iterate(graph, tops, joined_again);
        debug_assert!(
            self.entries
                == FixedPoint::of_graph(graph, positions, (register_count, knowing), tops).entries,
            "internal: the fixed point joined again where blocks changed is the one found afresh"
        );
        self
    }

    /// Joins the blocks `stale` marks, and every block a way into which
    /// changes meanwhile, until none changes.
    fn iterate(&mut self, graph: &Graph, tops: &TopsCache, mut stale: Vec<bool>) {
        let register_count = self.register_count;
        loop {
            let mut changed = false;
            for block in &self.order {
                // A block none of whose ways in changed since it was last
                // joined joins to the entry it has, and leaves its
                // successors what it left them, so it is passed over in
                // its round.
                if !std::mem::replace(&mut stale[block.index()], false) {
                    continue;
                }
                let entry = if block.index() == 0 {
                    vec![Binding::FRAME_WORD; register_count]
                } else {
                    let incoming: Vec<Option<&[Binding]>> = graph
                        .block(*block)
                        .predecessors
                        .iter()
                        .map(|predecessor| {
                            self.exits[predecessor.index()]
                                .iter()
                                .find(|(successor, _)| successor == block)
                                .map(|(_, bindings)| bindings.as_slice())
                        })
                        .collect();
                    join(
                        graph,
                        *block,
                        &incoming,
                        register_count,
                        &LazyTops::of_block(graph, *block, (self.knowing, self.floats), tops),
                        self.floats,
                    )
                };
                let index = block.index();
                match &self.entries[index] {
                    Some(previous) if *previous == entry => continue,
                    Some(_) => self.revised[index] = true,
                    None => {}
                }
                changed = true;
                self.exits[index] = block_exits(graph, *block, &entry);
                for (successor, _) in &self.exits[index] {
                    stale[successor.index()] = true;
                }
                self.entries[index] = Some(entry);
            }
            if !changed {
                return;
            }
        }
    }
}

/// What `block`, entered with `entry`, leaves each of its successors
/// with.
fn block_exits(graph: &Graph, block: BlockId, entry: &[Binding]) -> Vec<(BlockId, Vec<Binding>)> {
    let nodes = &graph.block(block).nodes;
    let mut bindings = entry.to_vec();
    let mut exits = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if let Some(fallback) = node.fallback()
            && graph.block(block).exit_position(fallback) == Some(index)
        {
            exits.push((fallback, bindings.clone()));
        }
        bind(graph, &mut bindings, node);
    }
    // The last way out takes the bindings themselves.
    let successors = graph.block(block).end.successors();
    if let Some((last, others)) = successors.split_last() {
        for successor in others {
            exits.push((*successor, bindings.clone()));
        }
        exits.push((*last, bindings));
    }
    exits
}

/// A set of values, one bit each.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ValueSet {
    words: Vec<u64>,
}

impl ValueSet {
    fn empty(count: usize) -> ValueSet {
        ValueSet {
            words: vec![0; count.div_ceil(64)],
        }
    }

    fn insert(&mut self, value: ValueId) {
        self.words[value.index() / 64] |= 1 << (value.index() % 64);
    }

    /// The values in ascending order. Only the set bits are visited: the
    /// sets of a large body are sparse, and every round of the fixed point
    /// and every range reads them.
    fn values(&self) -> impl Iterator<Item = ValueId> {
        self.words.iter().enumerate().flat_map(|(index, word)| {
            let mut remaining = *word;
            std::iter::from_fn(move || {
                if remaining == 0 {
                    return None;
                }
                let bit = remaining.trailing_zeros() as usize;
                remaining &= remaining - 1;
                Some(ValueId(
                    u32::try_from(index * 64 + bit).expect("internal: a value id fits a u32"),
                ))
            })
        })
    }
}

/// How a position reads a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// In a machine register: an operand of a simple node or of an end.
    Register,
    /// Wherever it is: a write-back or a phi's input, which a move takes
    /// from a register or from a frame word alike.
    Anywhere,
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
    /// does not define: those its predecessors hand it, its phis apart.
    pub(crate) live_in: Vec<Vec<ValueId>>,
    /// The bindings at each block's top (`entry_bindings`).
    pub(crate) entry_bindings: Vec<Option<Vec<Binding>>>,
    /// How many bytecode registers the graph binds (`named_registers`).
    pub(crate) register_count: usize,
}

impl Intervals {
    /// Whether `value` is live at `position`.
    pub(crate) fn live_at(&self, value: ValueId, position: u32) -> bool {
        let ranges = &self.ranges[value.index()];
        let after = ranges.partition_point(|(start, _)| *start <= position);
        after > 0 && position < ranges[after - 1].1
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

/// The live ranges of `graph`'s values over its blocks in `order`, which
/// `block_order` gives, knowing nothing of the leftover analysis: every
/// binding a merge does not carry on is written back on its way in.
#[cfg(test)]
pub(crate) fn intervals(graph: &Graph, order: &[BlockId]) -> Intervals {
    intervals_with(graph, order, false)
}

/// `intervals`, with the registers the frame needs no more before
/// each instruction of each of the graph's scopes (`Graph::dead_at`):
/// a binding a merge does not carry on is not written back if the
/// frame no longer needs the register at the merge's top.
pub(crate) fn intervals_knowing(graph: &Graph, order: &[BlockId]) -> Intervals {
    intervals_with(graph, order, true)
}

fn intervals_with(graph: &Graph, order: &[BlockId], knowing: bool) -> Intervals {
    let positions = Positions::of_graph(graph, order);
    let register_count = named_registers(graph);
    let entry_bindings = entry_bindings(
        graph,
        &positions,
        register_count,
        knowing,
        &TopsCache::default(),
    );
    let value_count = graph.values.len();

    // Every read of a value in each block, write-backs included, and the
    // definitions.
    let mut reads: Vec<Vec<(u32, ValueId, Need)>> = vec![Vec::new(); graph.blocks.len()];
    let mut frames = Vec::new();
    let mut leaf_calls = Vec::new();
    let mut polls = Vec::new();
    for block in order {
        let entry = entry_bindings[block.index()]
            .as_ref()
            .expect("internal: every block in the order has its bindings");
        let mut bindings = entry.clone();
        let reads = &mut reads[block.index()];
        let write_back =
            |bindings: &[Binding], position: u32, reads: &mut Vec<(u32, ValueId, Need)>| {
                for binding in bindings {
                    if let Binding {
                        value: Some(value),
                        clean: false,
                        ..
                    } = binding
                    {
                        reads.push((position, *value, Need::Anywhere));
                    }
                }
            };
        let nodes = &graph.block(*block).nodes;
        for (index, node) in nodes.iter().enumerate() {
            let position = positions.node_use(*block, index);
            // A simple node reads each of its operands in a machine
            // register.
            if let Node::Frame { .. } = node {
                frames.push(position);
                write_back(&bindings, position, reads);
            } else {
                for operand in node.uses() {
                    reads.push((position, operand, Need::Register));
                }
                // A copy that stores its register's word as the shadow
                // reads it (`stored_shadow`).
                if let Node::Copy {
                    destination_register,
                    source,
                } = node
                    && let Some(shadow) =
                        stored_shadow(graph, &bindings, *destination_register, *source)
                {
                    reads.push((position, shadow, Need::Register));
                }
            }
            // A trap leaves the frame as the interpreter's, as a frame
            // node does, on the way its fast path fails.
            if node.trap().is_some() {
                write_back(&bindings, position, reads);
            }
            if node.calls_leaf() {
                leaf_calls.push(position);
            }
            bind(graph, &mut bindings, node);
        }
        let end_use = positions.end_use(*block);
        if let Some(value) = graph.block(*block).end.uses() {
            reads.push((end_use, value, Need::Register));
        }
        if poll_target(graph, *block).is_some() {
            polls.push(end_use);
            write_back(&bindings, end_use, reads);
        }
        if graph.end_trap(*block).is_some() {
            write_back(&bindings, end_use, reads);
        }
        // A merge's way in: the phis' inputs, and every dirty binding the
        // merge does not carry on.
        let end_definition = positions.end_definition(*block);
        for successor in graph.block(*block).end.successors() {
            let target = graph.block(successor);
            if target.predecessors.len() < 2 {
                continue;
            }
            let way = target
                .predecessors
                .iter()
                .position(|predecessor| predecessor == block)
                .expect("internal: a block is its successor's predecessor");
            for phi in &target.phis {
                reads.push((end_definition, phi.inputs[way], Need::Anywhere));
            }
            let merged = entry_bindings[successor.index()]
                .as_ref()
                .expect("internal: a successor is in the order");
            for (binding, joined) in bindings.iter().zip(merged) {
                if let Binding {
                    value: Some(value),
                    clean: false,
                    ..
                } = binding
                    && *joined == Binding::FRAME_WORD
                {
                    reads.push((end_definition, *value, Need::Anywhere));
                }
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

    let live_in = live_in_to_fixed_point(graph, order, &reads, &definition, value_count);
    let handed = |block: BlockId, live_in: &[ValueSet]| -> Vec<(u32, ValueId)> {
        let mut handed = Vec::new();
        for successor in graph.block(block).successors() {
            let exit = positions.exit(graph, block, successor);
            for value in live_in[successor.index()].values() {
                handed.push((exit, value));
            }
        }
        handed
    };

    // The ranges: in each block, from the definition or the top to past
    // the last position that needs the value.
    let mut ranges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); value_count];
    let mut register_uses: Vec<Vec<u32>> = vec![Vec::new(); value_count];
    for block in order {
        let mut last: std::collections::BTreeMap<ValueId, u32> = std::collections::BTreeMap::new();
        let mut need = |value: ValueId, position: u32| {
            let entry = last.entry(value).or_insert(position);
            *entry = (*entry).max(position);
        };
        for (position, value, kind) in &reads[block.index()] {
            need(*value, *position);
            if *kind == Need::Register {
                register_uses[value.index()].push(*position);
            }
        }
        for (exit, value) in handed(*block, &live_in) {
            need(value, exit);
        }
        for value in live_in[block.index()].values() {
            need(value, positions.entry(*block));
        }
        for phi in &graph.block(*block).phis {
            need(phi.value, positions.phi_definition(*block));
        }
        for (index, node) in graph.block(*block).nodes.iter().enumerate() {
            if let Some(value) = node.defined() {
                need(value, positions.node_definition(*block, index));
            }
        }
        for (value, end) in last {
            let (defining, defined_at) = definition[value.index()];
            let start = if defining == *block {
                defined_at
            } else {
                positions.entry(*block)
            };
            ranges[value.index()].push((start, end + 1));
        }
    }
    for ranges in &mut ranges {
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
        for (start, end) in ranges.drain(..) {
            match merged.last_mut() {
                Some(previous) if previous.1 >= start => previous.1 = previous.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        *ranges = merged;
    }
    for uses in &mut register_uses {
        uses.sort_unstable();
        uses.dedup();
    }

    Intervals {
        positions,
        ranges,
        register_uses,
        frames,
        leaf_calls,
        polls,
        live_in: live_in.iter().map(|set| set.values().collect()).collect(),
        entry_bindings,
        register_count,
    }
}

/// The values live at each block's top, to the least fixed point: those
/// it reads, or hands a successor, that it does not define -- each
/// block's own reads (`generated`) and definitions (`killed`) found once,
/// and every round taking a word of the sets at a time, since one word of
/// a block's set depends on that word of its successors' alone. The
/// blocks are visited in the reverse of `order`, each written in place.
fn live_in_to_fixed_point(
    graph: &Graph,
    order: &[BlockId],
    reads: &[Vec<(u32, ValueId, Need)>],
    definition: &[(BlockId, u32)],
    value_count: usize,
) -> Vec<ValueSet> {
    let block_count = graph.blocks.len();
    let mut killed = vec![ValueSet::empty(value_count); block_count];
    for (index, (block, _)) in definition.iter().enumerate() {
        if let Some(killing) = killed.get_mut(block.index()) {
            killing.insert(ValueId(
                u32::try_from(index).expect("internal: a value id fits a u32"),
            ));
        }
    }
    let mut generated = vec![ValueSet::empty(value_count); block_count];
    for block in order {
        for (_, value, _) in &reads[block.index()] {
            if definition[value.index()].0 != *block {
                generated[block.index()].insert(*value);
            }
        }
    }
    let successors: Vec<Vec<BlockId>> = graph.blocks.iter().map(Block::successors).collect();
    let word_count = value_count.div_ceil(64);
    let mut live_in = vec![ValueSet::empty(value_count); block_count];
    loop {
        let mut changed = false;
        for block in order.iter().rev() {
            let index = block.index();
            for word in 0..word_count {
                let handed = successors[index].iter().fold(0, |handed, successor| {
                    handed | live_in[successor.index()].words[word]
                });
                let live = generated[index].words[word] | (handed & !killed[index].words[word]);
                if live != live_in[index].words[word] {
                    live_in[index].words[word] = live;
                    changed = true;
                }
            }
        }
        if !changed {
            return live_in;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{block_order, intervals, intervals_with};
    use crate::bytecode::{Instruction, Literal};
    use crate::jit::optimizing::build::build_speculating as build;
    use crate::jit::optimizing::graph::{BlockId, Graph, Node};
    use crate::jit::optimizing::{corpus_of_bodies, test_snapshot};

    /// The live ranges computed the plain way, the oracle the computation
    /// in use is held to: every block's live-in set built afresh from its
    /// reads and its successors' in every round, every bit of every word
    /// tested, and every block joined again in every round of the
    /// bindings' fixed point.
    pub(crate) mod reference {
        use super::super::{
            Binding, Intervals, Need, Positions, Shadow, bind, block_exits, brought_shadow,
            named_registers, poll_target,
        };
        use crate::bytecode::leftovers::SortedRanges;
        use crate::jit::optimizing::graph::{BlockId, Graph, Node, ValueId};
        use std::ops::Range;

        /// The bindings at each block's top, `None` for a block not in the
        /// order, found by iterating the joins to their fixed point: a loop's
        /// head is first joined from its ways in from before it. `knowing` says
        /// whether the leftover analysis the graph's scopes carry is read.
        pub(crate) fn entry_bindings(
            graph: &Graph,
            positions: &Positions,
            register_count: usize,
            knowing: bool,
        ) -> Vec<Option<Vec<Binding>>> {
            let count = graph.blocks.len();
            // The registers dead at each block's top, and those of the inlined
            // blocks whose stretches have ended there, found once: the fixed
            // point joins at each top many times.
            let mut entries: Vec<Option<Vec<Binding>>> = vec![None; count];
            // For each block, what it leaves each successor with.
            let mut exits: Vec<Vec<(BlockId, Vec<Binding>)>> = vec![Vec::new(); count];
            loop {
                let mut changed = false;
                for block in &positions.order {
                    let entry = if block.index() == 0 {
                        vec![Binding::FRAME_WORD; register_count]
                    } else {
                        let incoming: Vec<Option<&[Binding]>> = graph
                            .block(*block)
                            .predecessors
                            .iter()
                            .map(|predecessor| {
                                exits[predecessor.index()]
                                    .iter()
                                    .find(|(successor, _)| successor == block)
                                    .map(|(_, bindings)| bindings.as_slice())
                            })
                            .collect();
                        let floats = graph.holds_float64();
                        let (dead, lost) = if knowing {
                            let lost = if floats {
                                graph.lost_at_top(*block)
                            } else {
                                SortedRanges::default()
                            };
                            (graph.dead_at_top(*block), lost)
                        } else {
                            (SortedRanges::default(), SortedRanges::default())
                        };
                        plain_join(
                            graph,
                            *block,
                            &incoming,
                            register_count,
                            (&dead, &lost),
                            floats,
                        )
                    };
                    if entries[block.index()].as_ref() != Some(&entry) {
                        changed = true;
                    }
                    exits[block.index()] = block_exits(graph, *block, &entry);
                    entries[block.index()] = Some(entry);
                }
                if !changed {
                    return entries;
                }
            }
        }

        /// The bindings at the top of `successor` from those its predecessors
        /// leave it with, `None` for a predecessor not yet seen: a phi's register
        /// is bound to the phi, dirty unless every way in brings its input
        /// clean; a register every way in binds to one value stays bound to it;
        /// any other is its frame word, every dirty binding of it written back on
        /// its way in. A register the frame needs no more at `successor`'s top
        /// (`dead`) is `Binding::STALE` where several ways meet and one binds it,
        /// and nothing of it is written back. A `Float64`'s binding holds what every way's holds of
        /// its shadow where they agree, and otherwise the shadow or the mark
        /// (`Shadow::meet`) -- a way that brings a phi's input in another
        /// register holding nothing of it -- but nothing of it in a register
        /// `lost` holds, whose word holds nothing of a value there: a dead one's,
        /// and that of an inlined block whose stretch has ended. `floats` says whether the graph holds a `Float64`
        /// (`Graph::holds_float64`): without one, no binding has a shadow to meet,
        /// and a phi's is clean where every way brings its input clean.
        fn plain_join(
            graph: &Graph,
            successor: BlockId,
            incoming: &[Option<&[Binding]>],
            register_count: usize,
            (dead, lost): (&[Range<u16>], &[Range<u16>]),
            floats: bool,
        ) -> Vec<Binding> {
            let block = graph.block(successor);
            // A loop's head has an entry besides, of a frame switching in from
            // the interpreter, whose frame
            // words hold what the interpreter's frame holds: the shadow of every
            // `Float64` the entry reads from them, a way in that holds it
            // (`r[vm.machine.float-shadow]`).
            // A block no poll enters has no such way: nothing to meet.
            let switched_in = (floats
                && block
                    .predecessors
                    .iter()
                    .any(|predecessor| poll_target(graph, *predecessor) == Some(successor)))
            .then_some(Shadow::Holds);
            let with_switched_in =
                |shadow: Shadow| switched_in.map_or(shadow, |entry| shadow.meet(entry));
            let mut joined = vec![Binding::FRAME_WORD; register_count];
            for (register, slot) in joined.iter_mut().enumerate() {
                // Asked only of a `Float64`'s binding: the ranges are many, the
                // registers more, and every other binding's shadow is its frame
                // word's, which the pre-pass drops only where `dead` says.
                let lost = || {
                    u16::try_from(register).is_ok_and(|register| {
                        dead.iter()
                            .chain(lost)
                            .any(|range| range.contains(&register))
                    })
                };
                if let Some(phi) = block
                    .phis
                    .iter()
                    .find(|phi| usize::from(phi.register) == register)
                {
                    if !floats {
                        let clean = incoming.iter().zip(&phi.inputs).all(|(bindings, input)| {
                            bindings
                                .is_none_or(|bindings| bindings[register] == Binding::clean(*input))
                        });
                        *slot = Binding {
                            value: Some(phi.value),
                            clean,
                            shadow_or_mark: false,
                        };
                        continue;
                    }
                    // What each way's frame word holds of the input it brings.
                    let mut ways =
                        incoming
                            .iter()
                            .zip(&phi.inputs)
                            .filter_map(|(bindings, input)| {
                                Some(brought_shadow(graph, (*bindings)?[register], *input))
                            });
                    let met = with_switched_in(
                        ways.next()
                            .map_or(Shadow::Holds, |first| ways.fold(first, Shadow::meet)),
                    );
                    *slot = if graph.is_float(phi.value) {
                        Binding::dirty(phi.value).with_shadow(if lost() {
                            Shadow::None
                        } else {
                            met
                        })
                    } else {
                        Binding {
                            value: Some(phi.value),
                            clean: met == Shadow::Holds,
                            shadow_or_mark: false,
                        }
                    };
                    continue;
                }
                let mut seen = incoming.iter().flatten().map(|bindings| bindings[register]);
                let Some(first) = seen.next() else {
                    continue;
                };
                let mut agreed = first;
                let mut agree = true;
                let mut shadow = first.shadow();
                for binding in seen {
                    if binding.value != agreed.value {
                        agree = false;
                        break;
                    }
                    agreed.clean &= binding.clean;
                    shadow = shadow.meet(binding.shadow());
                }
                if agree {
                    *slot = match agreed.value {
                        Some(value) if floats && graph.is_float(value) => {
                            agreed.with_shadow(if lost() {
                                Shadow::None
                            } else {
                                with_switched_in(shadow)
                            })
                        }
                        _ => agreed,
                    };
                } else if u16::try_from(register)
                    .is_ok_and(|register| dead.iter().any(|range| range.contains(&register)))
                {
                    *slot = Binding::STALE;
                }
            }
            // A value held in a dead register where several ways meet is held
            // for no one.
            for (register, slot) in joined.iter_mut().enumerate() {
                let number = u16::try_from(register).expect("a register number fits a u16");
                if incoming.len() > 1
                    && slot.value.is_some()
                    && dead.iter().any(|range| range.contains(&number))
                    && !block.phis.iter().any(|phi| phi.register == number)
                {
                    *slot = Binding::STALE;
                }
            }
            joined
        }

        /// A set of values, one bit each, every bit of every word tested.
        #[derive(Debug, Clone, PartialEq, Eq)]
        struct ReferenceValueSet {
            words: Vec<u64>,
        }

        impl ReferenceValueSet {
            fn empty(count: usize) -> ReferenceValueSet {
                ReferenceValueSet {
                    words: vec![0; count.div_ceil(64)],
                }
            }

            fn insert(&mut self, value: ValueId) {
                self.words[value.index() / 64] |= 1 << (value.index() % 64);
            }

            fn values(&self) -> impl Iterator<Item = ValueId> {
                self.words.iter().enumerate().flat_map(|(index, word)| {
                    (0..64)
                        .filter(move |bit| word & (1 << bit) != 0)
                        .map(move |bit| {
                            ValueId(
                                u32::try_from(index * 64 + bit)
                                    .expect("internal: a value id fits a u32"),
                            )
                        })
                })
            }
        }

        pub(super) fn intervals_with(graph: &Graph, order: &[BlockId], knowing: bool) -> Intervals {
            let positions = Positions::of_graph(graph, order);
            let register_count = named_registers(graph);
            let entry_bindings = entry_bindings(graph, &positions, register_count, knowing);
            let value_count = graph.values.len();

            // Every read of a value in each block, write-backs included, and the
            // definitions.
            let mut reads: Vec<Vec<(u32, ValueId, Need)>> = vec![Vec::new(); graph.blocks.len()];
            let mut frames = Vec::new();
            let mut leaf_calls = Vec::new();
            let mut polls = Vec::new();
            for block in order {
                let entry = entry_bindings[block.index()]
                    .as_ref()
                    .expect("internal: every block in the order has its bindings");
                let mut bindings = entry.clone();
                let reads = &mut reads[block.index()];
                let write_back =
                    |bindings: &[Binding], position: u32, reads: &mut Vec<(u32, ValueId, Need)>| {
                        for binding in bindings {
                            if let Binding {
                                value: Some(value),
                                clean: false,
                                ..
                            } = binding
                            {
                                reads.push((position, *value, Need::Anywhere));
                            }
                        }
                    };
                let nodes = &graph.block(*block).nodes;
                for (index, node) in nodes.iter().enumerate() {
                    let position = positions.node_use(*block, index);
                    // A simple node reads each of its operands in a machine
                    // register.
                    if let Node::Frame { .. } = node {
                        frames.push(position);
                        write_back(&bindings, position, reads);
                    } else {
                        for operand in node.uses() {
                            reads.push((position, operand, Need::Register));
                        }
                    }
                    // A trap leaves the frame as the interpreter's, as a frame
                    // node does, on the way its fast path fails.
                    if node.trap().is_some() {
                        write_back(&bindings, position, reads);
                    }
                    if node.calls_leaf() {
                        leaf_calls.push(position);
                    }
                    bind(graph, &mut bindings, node);
                }
                let end_use = positions.end_use(*block);
                if let Some(value) = graph.block(*block).end.uses() {
                    reads.push((end_use, value, Need::Register));
                }
                if poll_target(graph, *block).is_some() {
                    polls.push(end_use);
                    write_back(&bindings, end_use, reads);
                }
                if graph.end_trap(*block).is_some() {
                    write_back(&bindings, end_use, reads);
                }
                // A merge's way in: the phis' inputs, and every dirty binding the
                // merge does not carry on.
                let end_definition = positions.end_definition(*block);
                for successor in graph.block(*block).end.successors() {
                    let target = graph.block(successor);
                    if target.predecessors.len() < 2 {
                        continue;
                    }
                    let way = target
                        .predecessors
                        .iter()
                        .position(|predecessor| predecessor == block)
                        .expect("internal: a block is its successor's predecessor");
                    for phi in &target.phis {
                        reads.push((end_definition, phi.inputs[way], Need::Anywhere));
                    }
                    let merged = entry_bindings[successor.index()]
                        .as_ref()
                        .expect("internal: a successor is in the order");
                    for (binding, joined) in bindings.iter().zip(merged) {
                        if let Binding {
                            value: Some(value),
                            clean: false,
                            ..
                        } = binding
                            && *joined == Binding::FRAME_WORD
                        {
                            reads.push((end_definition, *value, Need::Anywhere));
                        }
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
                        definition[value.index()] =
                            (*block, positions.node_definition(*block, index));
                    }
                }
            }

            // The values live at each block's top, to the fixed point: those it
            // reads, or hands a successor, that it does not define.
            let mut live_in: Vec<ReferenceValueSet> =
                vec![ReferenceValueSet::empty(value_count); graph.blocks.len()];
            let handed = |block: BlockId, live_in: &[ReferenceValueSet]| -> Vec<(u32, ValueId)> {
                let mut handed = Vec::new();
                for successor in graph.block(block).successors() {
                    let exit = positions.exit(graph, block, successor);
                    for value in live_in[successor.index()].values() {
                        handed.push((exit, value));
                    }
                }
                handed
            };
            loop {
                let mut changed = false;
                for block in order.iter().rev() {
                    let mut live = ReferenceValueSet::empty(value_count);
                    let read = reads[block.index()].iter().map(|(_, value, _)| *value);
                    let handed_on = handed(*block, &live_in);
                    for value in read.chain(handed_on.into_iter().map(|(_, value)| value)) {
                        if definition[value.index()].0 != *block {
                            live.insert(value);
                        }
                    }
                    if live != live_in[block.index()] {
                        live_in[block.index()] = live;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }

            // The ranges: in each block, from the definition or the top to past
            // the last position that needs the value.
            let mut ranges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); value_count];
            let mut register_uses: Vec<Vec<u32>> = vec![Vec::new(); value_count];
            for block in order {
                let mut last: std::collections::BTreeMap<ValueId, u32> =
                    std::collections::BTreeMap::new();
                let mut need = |value: ValueId, position: u32| {
                    let entry = last.entry(value).or_insert(position);
                    *entry = (*entry).max(position);
                };
                for (position, value, kind) in &reads[block.index()] {
                    need(*value, *position);
                    if *kind == Need::Register {
                        register_uses[value.index()].push(*position);
                    }
                }
                for (exit, value) in handed(*block, &live_in) {
                    need(value, exit);
                }
                for value in live_in[block.index()].values() {
                    need(value, positions.entry(*block));
                }
                for phi in &graph.block(*block).phis {
                    need(phi.value, positions.phi_definition(*block));
                }
                for (index, node) in graph.block(*block).nodes.iter().enumerate() {
                    if let Some(value) = node.defined() {
                        need(value, positions.node_definition(*block, index));
                    }
                }
                for (value, end) in last {
                    let (defining, defined_at) = definition[value.index()];
                    let start = if defining == *block {
                        defined_at
                    } else {
                        positions.entry(*block)
                    };
                    ranges[value.index()].push((start, end + 1));
                }
            }
            for ranges in &mut ranges {
                ranges.sort_unstable();
                let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
                for (start, end) in ranges.drain(..) {
                    match merged.last_mut() {
                        Some(previous) if previous.1 >= start => previous.1 = previous.1.max(end),
                        _ => merged.push((start, end)),
                    }
                }
                *ranges = merged;
            }
            for uses in &mut register_uses {
                uses.sort_unstable();
                uses.dedup();
            }

            Intervals {
                positions,
                ranges,
                register_uses,
                frames,
                leaf_calls,
                polls,
                live_in: live_in.iter().map(|set| set.values().collect()).collect(),
                entry_bindings,
                register_count,
            }
        }
    }

    /// Over every body the JIT's and the shipped modules' snapshots hold
    /// and every graph the inlining corpus's trees plan, speculating and
    /// not, as built and with its representations chosen, the intervals a
    /// compile allocates over, knowing the leftover analysis, are those
    /// the reference computes: every block's bindings and live-in values,
    /// in the same ascending order, every range and every use. The
    /// represented graphs hold the `Float64`s whose shadows the join
    /// meets.
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn the_intervals_are_the_reference_computation_s() {
        use crate::jit::optimizing::build::{build_inlined, build_represented};
        use crate::jit::optimizing::plan::plan_with;
        use crate::jit::optimizing::{SWEEP_LIMITS, Speculation, inlining_corpus, shipped_bodies};

        let compare = |graph: &Graph| {
            let order = block_order(graph);
            assert_eq!(
                intervals_with(graph, &order, true),
                reference::intervals_with(graph, &order, true),
                "{graph:#?}"
            );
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
        let graph = build(&test_snapshot(vec![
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
        ]));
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
            positions.node_use(BlockId(0), 1),
            "its first use is the Copy into r3"
        );
    }

    #[test]
    fn a_dirty_binding_lives_until_the_send_writes_it_back() {
        // r3 := self. r6 := r5 foo: r5 -- the send writes r3 back.
        let graph = build(&test_snapshot(vec![
            Instruction::LoadSelf { destination: 3 },
            crate::jit::optimizing::test_send(5, 5, 6),
            Instruction::Return { register: 6 },
        ]));
        let intervals = intervals(&graph, &block_order(&graph));
        let Node::Receiver { value } = graph.blocks[0].nodes[0] else {
            panic!("the receiver first");
        };
        let send = intervals.frames[0];
        assert!(intervals.live_at(value, send));
        assert!(!intervals.live_at(value, send + 1));
    }
}
