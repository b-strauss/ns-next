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
use std::ops::Range;

use crate::bytecode::HEADER_REGISTERS;
use crate::bytecode::leftovers::SortedRanges;
use crate::heap::Immediate;
use crate::jit::arrivals::Arrived;

use super::Speculation;
use super::graph::{
    Block, BlockId, End, Graph, HeaderBinding, KeptRegisters, Node, Place, Representation, ScopeId,
    Standing, StepStarts, ValueDefinition, ValueId, ValueKind,
};
use super::liveness::{Binding, FixedPoint, TopsCache, block_order};
use super::verify::{SegmentDominators, Stage};

/// Chooses every value's representation in `graph`, built and not yet
/// allocated: it marks each float operation that answers a `Float` and
/// each `SmallFloat64` constant -- which it makes a `Node::FloatConstant`
/// -- `Float64`; finds the phis' representations; folds each type-case on
/// a `Float64` to its `Float` arm; converts a loop phi's input from before
/// the loop on its edge; and converts a `Float64` before every use that
/// needs a tagged word. Under `Speculation::None`, for a copy that can
/// never trap, no loop entry is converted: such a phi stays tagged.
///
/// A `Float64` bound to a register a frame node cannot write -- none a block
/// the code makes shares with it (`Graph::shared`) -- is kept across the node,
/// the reads of the register's frame word after it replaced by the value
/// (`repair_across_frames`), and the representations chosen again until nothing
/// changes. Every binding of a `Float64` the frame must hold as a word -- at a
/// frame node that does not keep it, or on a way into a merge that does not
/// carry it on -- is converted where it leaves (`tag_write_backs`).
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
    // The leftover analysis at each block's top, read once for every
    // fixed point of the bindings the steps below ask for.
    let tops = TopsCache::default();
    // Whether a pass has made of a phi's being a `Float64` what holds for
    // no other value.
    let mut relied_on = false;
    loop {
        loop {
            choose_phi_representations(graph, speculation, relied_on);
            verified(graph, Stage::PhisChosen, "choosing the phis");
            // A fold drops the ways into the arms it leaves, whose inputs may
            // have kept a phi tagged.
            if !fold_float_type_cases(graph, &tops) {
                break;
            }
            relied_on = true;
            verified(graph, Stage::PhisPending, "folding the type-cases");
        }
        // A read replaced by a `Float64` may make a phi one, or a
        // type-case foldable.
        if !repair_across_frames(graph, &tops) {
            break;
        }
        relied_on = true;
        verified(graph, Stage::PhisPending, "the repair across frame nodes");
    }
    convert_loop_entries(graph);
    place_values(graph);
    verified(
        graph,
        Stage::EntriesConverted,
        "converting the loop entries",
    );
    let tagged = tag_float_uses(graph, &tops);
    place_values(graph);
    verified(graph, Stage::Chosen, "tagging the uses");
    tag_write_backs(graph, &tops, tagged);
    place_values(graph);
    graph.representations_chosen = true;
    // What the repair kept, and where it left a `Float64` for a frame
    // word, the verifier holds to `keeps` and the frame lifetimes.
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

/// What a register holds as the repair sees it: nothing yet, on a way
/// not reached; a `Float64`, by the value or the phi of a merge it is;
/// or anything else -- a tagged value, or its frame word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Unseen,
    Float(Reference),
    Other,
}

/// A `Float64` a register holds: a value, or the phi the repair makes at
/// the top of a block for a register its ways in bring different
/// `Float64`s in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Reference {
    Value(ValueId),
    Phi(usize, u16),
}

/// Keeps every `Float64` bound to a register across each frame node that
/// cannot write the register (`Node::Frame`'s `kept`), so that the code
/// after the node reads the value rather than the frame word the node
/// would have left: each such frame read is removed, its uses given the
/// value -- or a phi made where ways that bring different `Float64`s
/// meet, as Braun et al.'s construction places one only where a merge
/// needs it -- and every frame node's `kept` decided afresh. Answers
/// whether it replaced a read or made a phi, after which the
/// representations are chosen again (`docs/design/execution.md`,
/// "Numbers", decision 5).
fn repair_across_frames(graph: &mut Graph, tops: &TopsCache) -> bool {
    repair_walking(graph, tops).0
}

/// What the repair's fixed point spent: how many walks of a block it
/// made, and in how many rounds over the block order that walked one.
#[derive(Debug, Clone, Copy)]
struct RepairWalks {
    walks: usize,
    rounds: usize,
}

/// `repair_across_frames`, answering besides what its fixed point spent.
/// A block is walked once where its inputs settle at its first walk --
/// every block of a graph without a loop, in one round -- and again only
/// where a way in or a read it copies changed. A round walks a block at
/// most once and carries a change along every way that leads forward in
/// the block order, so a change waits for the next round only where it
/// crosses a back edge: the rounds end within the graph's loop nesting
/// depth plus two -- one more for each back edge a change crosses, and
/// one that finds nothing new -- Kam and Ullman's bound for iterating in
/// reverse postorder ("Global data flow analysis and iterative
/// algorithms", 1976). A `Float64` kept in a register before a loop
/// nest, whose register a frame node of the innermost loop cannot keep,
/// takes them: the frame word the node leaves reaches each enclosing
/// loop's head a round after the loop inside it, and each such round
/// walks that loop's body again.
fn repair_walking(graph: &mut Graph, tops: &TopsCache) -> (bool, RepairWalks) {
    let order = block_order(graph);
    let count = graph.blocks.len();
    // Every other register holds anything but a `Float64` throughout.
    let tracked = Tracked::of_graph(graph);
    let mut entries: Vec<Option<Vec<Held>>> = vec![None; count];
    // What each way leaves its successor with, by the way's block and the
    // successor.
    let mut exits: Exits = vec![Vec::new(); count];
    // What the frame needs no more at each block's top, which the
    // walks to the fixed point ask again and again.
    let floats = graph.holds_float64();
    let dead: Vec<_> = (0..count)
        .map(|index| tops.of_block(graph, BlockId::of_index(index), true, floats))
        .collect();
    // Each frame read whose register holds a `Float64`, and that one.
    let mut reads: HashMap<ValueId, Reference> = HashMap::new();
    // The blocks whose `Copy`s read each value: a walk of one reads what
    // `reads` holds for a frame read's.
    let mut copiers: HashMap<ValueId, Vec<usize>> = HashMap::new();
    for block_id in &order {
        for node in &graph.blocks[block_id.index()].nodes {
            if let Node::Copy { source, .. } = node {
                let readers = copiers.entry(*source).or_default();
                if readers.last() != Some(&block_id.index()) {
                    readers.push(block_id.index());
                }
            }
        }
    }
    // A walk answers from its block's entry and the `reads` its copies
    // read alone: a block is walked again only where one of them changed,
    // so that the rounds to the fixed point walk only what can change.
    let mut stale = vec![true; count];
    let mut spent = RepairWalks {
        walks: 0,
        rounds: 0,
    };
    let mut changed = true;
    while changed {
        changed = false;
        let walked_before = spent.walks;
        for block_id in &order {
            let index = block_id.index();
            if !std::mem::replace(&mut stale[index], false) {
                continue;
            }
            spent.walks += 1;
            let entry = entry_held(graph, index, &exits, &tracked, dead[index].dead_ranges());
            if entries[index].as_ref() != Some(&entry) {
                entries[index] = Some(entry.clone());
                changed = true;
            }
            let mut changed_reads = Vec::new();
            for (successor, held) in walk_held(
                graph,
                index,
                (entry, &tracked),
                &mut reads,
                &mut changed_reads,
                None,
            ) {
                let ways = &mut exits[index];
                match ways.iter_mut().find(|(each, _)| *each == successor) {
                    Some((_, brought)) if *brought == held => continue,
                    Some((_, brought)) => *brought = held,
                    None => ways.push((successor, held)),
                }
                changed = true;
                stale[successor] = true;
            }
            for value in changed_reads {
                changed = true;
                for reader in copiers.get(&value).into_iter().flatten() {
                    stale[*reader] = true;
                }
            }
        }
        if spent.walks > walked_before {
            spent.rounds += 1;
        }
    }
    // What each phi the walks took a merge for would join, by block and
    // register, so that a compile makes the same graph every time.
    let mut joined: std::collections::BTreeMap<(usize, u16), Vec<Reference>> =
        std::collections::BTreeMap::new();
    for (block, entry) in entries.iter().enumerate() {
        for (slot, held) in entry.iter().flatten().enumerate() {
            let register = tracked.registers[slot];
            if *held != Held::Float(Reference::Phi(block, register)) {
                continue;
            }
            let inputs = graph.blocks[block]
                .predecessors
                .iter()
                .map(|predecessor| {
                    let brought = exit_of(&exits, predecessor.index(), block)
                        .expect("internal: every way into a reached block is walked");
                    match brought[slot] {
                        Held::Float(reference) => reference,
                        held => unreachable!(
                            "internal: a repair phi's input is a Float64, not {held:?}"
                        ),
                    }
                })
                .collect();
            joined.insert((block, register), inputs);
        }
    }
    // The phis the merges need, each made once.
    let needed = needed_references(&joined);
    let mut phis: std::collections::BTreeMap<(usize, u16), ValueId> =
        std::collections::BTreeMap::new();
    for &(block, register) in joined.keys() {
        let phi = Reference::Phi(block, register);
        if needed[&phi] == phi {
            phis.insert((block, register), new_value(graph, Representation::Float64));
        }
    }
    let resolve = |reference: Reference| match needed.get(&reference).copied() {
        Some(Reference::Phi(block, register)) => phis[&(block, register)],
        Some(Reference::Value(value)) => value,
        None => match reference {
            Reference::Value(value) => value,
            Reference::Phi(..) => unreachable!("internal: a repair phi joins what its ways bring"),
        },
    };
    for (&(block, register), &value) in &phis {
        let inputs = joined[&(block, register)]
            .iter()
            .map(|input| resolve(*input))
            .collect();
        graph.blocks[block].phis.push(super::graph::Phi {
            register,
            value,
            inputs,
            arrives: None,
        });
    }
    // Every frame node's `kept`.
    for block_id in &order {
        let index = block_id.index();
        let Some(entry) = entries[index].clone() else {
            continue;
        };
        let mut kept = Vec::new();
        let mut unchanged = Vec::new();
        let ways = walk_held(
            graph,
            index,
            (entry, &tracked),
            &mut reads,
            &mut unchanged,
            Some(&mut kept),
        );
        debug_assert!(
            unchanged.is_empty(),
            "internal: the repair's walks reached their fixed point"
        );
        debug_assert!(
            ways.iter().all(|(successor, held)| exits[index]
                .iter()
                .any(|(each, brought)| each == successor && brought == held)),
            "internal: the repair's last walk leaves each way as its fixed point did"
        );
        for (position, registers) in kept {
            if let Node::Frame { kept, .. } = &mut graph.blocks[index].nodes[position] {
                *kept = KeptRegisters::from_registers(registers);
            }
        }
    }
    let replaced: HashMap<ValueId, ValueId> = reads
        .into_iter()
        .map(|(read, reference)| (read, resolve(reference)))
        .collect();
    if replaced.is_empty() && phis.is_empty() {
        return (false, spent);
    }
    remove_replaced_reads(graph, &replaced);
    place_values(graph);
    (true, spent)
}

/// The `Float64` each reference is, of the phis the repair's walks took
/// merges for, by block and register with what their ways bring (`joined`),
/// and of what those bring: itself, or, for a phi every way into which brings
/// one `Float64` in the end, that one.
///
/// The walks take a phi for good where two ways bring different `Float64`s,
/// also where they do so only until the change of one has come round a loop: a
/// loop's head an enclosing loop's phi reaches is brought that phi from before
/// the loop while its back edge still brings what the head held a round ago.
/// Such a phi is one `Float64` under a second name, which the graph must not
/// give it: a use the repair replaces takes the name its read's register held,
/// and the register goes on under the other, so that a way into a merge would
/// bring the phi there a value no register is bound to, whose shadow
/// (`r[vm.machine.float-shadow]`) nobody finds.
///
/// A phi is needed where two different `Float64`s reach it, through no matter
/// how many other phis: where, in the graph whose edges lead from what a phi
/// joins to the phi, from a root above every `Float64` that is no such phi,
/// the root is its immediate dominator. Every other is the `Float64` right
/// below the root on its way up the dominators, which every way to it passes.
/// That answers for phis that join each other in a cycle at once, whatever the
/// loops they stand at, where dropping one phi after another whose inputs are
/// one value and itself -- Braun et al.'s `tryRemoveTrivialPhi` -- would find
/// only those of loops entered at their heads.
fn needed_references(
    joined: &std::collections::BTreeMap<(usize, u16), Vec<Reference>>,
) -> HashMap<Reference, Reference> {
    if joined.is_empty() {
        return HashMap::new();
    }
    // The root is 0.
    let mut numbers: HashMap<Reference, usize> = HashMap::new();
    let mut references: Vec<Option<Reference>> = vec![None];
    let mut reached: Vec<Vec<usize>> = vec![Vec::new()];
    let mut number_of = |reference: Reference, reached: &mut Vec<Vec<usize>>| {
        *numbers.entry(reference).or_insert_with(|| {
            let number = references.len();
            references.push(Some(reference));
            reached.push(Vec::new());
            if matches!(reference, Reference::Value(_)) {
                reached[0].push(number);
            }
            number
        })
    };
    for (&(block, register), inputs) in joined {
        let phi = number_of(Reference::Phi(block, register), &mut reached);
        for input in inputs {
            let input = number_of(*input, &mut reached);
            if input != phi && reached[input].last() != Some(&phi) {
                reached[input].push(phi);
            }
        }
    }
    let dominators = super::verify::immediate_dominators(&reached);
    // The number each is, found once: the way up is kept for all on it.
    let mut found: Vec<Option<usize>> = vec![None; references.len()];
    let mut way = Vec::new();
    for number in 1..references.len() {
        let mut above = number;
        let top = loop {
            if let Some(top) = found[above] {
                break top;
            }
            way.push(above);
            match dominators[above].expect("internal: a Float64 reaches every repair phi") {
                0 => break above,
                dominator => above = dominator,
            }
        };
        for passed in way.drain(..) {
            found[passed] = Some(top);
        }
    }
    let named = |number: usize| references[number].expect("internal: the root is no Float64");
    (1..references.len())
        .map(|number| {
            let top = found[number].expect("internal: every Float64 was found");
            (named(number), named(top))
        })
        .collect()
}

/// What each block's ways out leave their successors with, by the
/// block's index: each successor's index and what its way brings, by
/// tracked register (`Tracked`).
type Exits = Vec<Vec<(usize, Vec<Held>)>>;

/// The registers the repair follows, each a slot of what it holds: those
/// a `Float64` can reach -- a `Float64` phi's, and the destination of a
/// node that defines one or of a `Copy` of one or of a frame read's
/// value, which the repair may make one. Every other register holds
/// anything but a `Float64` throughout, so the walks to the fixed point
/// spend nothing on it.
struct Tracked {
    /// The tracked registers, ascending, by slot.
    registers: Vec<u16>,
    /// Each register's slot, by register number, `None` if untracked.
    slots: Vec<Option<usize>>,
}

impl Tracked {
    fn of_graph(graph: &Graph) -> Tracked {
        // A frame read's value is a `Float64`'s only where its register
        // is tracked, and a `Copy` of it makes its destination tracked:
        // grown to its fixed point from the registers a `Float64` is
        // defined in.
        let mut tracked: std::collections::HashSet<u16> = std::collections::HashSet::new();
        let mut copies: Vec<(u16, ValueId)> = Vec::new();
        let mut frame_reads: HashMap<ValueId, u16> = HashMap::new();
        for block in &graph.blocks {
            for phi in &block.phis {
                if graph.is_float(phi.value) {
                    tracked.insert(phi.register);
                }
            }
            for node in &block.nodes {
                match node {
                    Node::FrameRead { register, value } => {
                        frame_reads.insert(*value, *register);
                    }
                    Node::Copy {
                        destination_register,
                        source,
                    } => {
                        if graph.is_float(*source) {
                            tracked.insert(*destination_register);
                        } else {
                            copies.push((*destination_register, *source));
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
                    } if graph.is_float(*value) => {
                        tracked.insert(*destination_register);
                    }
                    _ => {}
                }
            }
        }
        let mut grown = true;
        while grown {
            grown = false;
            for (destination, source) in &copies {
                if !tracked.contains(destination)
                    && frame_reads
                        .get(source)
                        .is_some_and(|register| tracked.contains(register))
                {
                    tracked.insert(*destination);
                    grown = true;
                }
            }
        }
        let mut registers: Vec<u16> = tracked.into_iter().collect();
        registers.sort_unstable();
        registers.dedup();
        let length = registers.last().map_or(0, |last| usize::from(*last) + 1);
        let mut slots = vec![None; length];
        for (slot, register) in registers.iter().enumerate() {
            slots[usize::from(*register)] = Some(slot);
        }
        Tracked { registers, slots }
    }

    /// `register`'s slot, if tracked.
    fn slot(&self, register: u16) -> Option<usize> {
        self.slots.get(usize::from(register)).copied().flatten()
    }
}

/// What the way from the block at `predecessor` brings into the block at
/// `block`, once walked.
fn exit_of(exits: &Exits, predecessor: usize, block: usize) -> Option<&[Held]> {
    exits[predecessor]
        .iter()
        .find(|(successor, _)| *successor == block)
        .map(|(_, held)| held.as_slice())
}

/// A register number of a graph, which fits a `u16`.
fn register_number(register: usize) -> u16 {
    u16::try_from(register).expect("internal: a register number fits a u16")
}

/// What each register holds at the top of the block at `index`, from
/// what its ways in leave it: a phi's register its phi, if a `Float64`; a
/// register its ways in bring one `Float64` in, that one; different
/// `Float64`s, the repair's phi; anything else, or a register the frame
/// needs no more there (`dead`), `Held::Other`, as is one a frame an earlier
/// copy refused at a loop's head brought something in (`LoopArrivals`): the
/// frame would have to bring that very `Float64`. The entry block's registers
/// are their frame words.
fn entry_held(
    graph: &Graph,
    index: usize,
    exits: &Exits,
    tracked: &Tracked,
    dead: &[Range<u16>],
) -> Vec<Held> {
    let count = tracked.registers.len();
    if index == 0 {
        return vec![Held::Other; count];
    }
    let block = &graph.blocks[index];
    let mut entry = vec![Held::Unseen; count];
    for predecessor in &block.predecessors {
        let Some(brought) = exit_of(exits, predecessor.index(), index) else {
            continue;
        };
        for ((held, brought), register) in entry.iter_mut().zip(brought).zip(&tracked.registers) {
            *held = match (*held, *brought) {
                (Held::Unseen, brought) | (brought, Held::Unseen) => brought,
                (Held::Float(first), Held::Float(second)) if first == second => Held::Float(first),
                (Held::Float(_), Held::Float(_)) => Held::Float(Reference::Phi(index, *register)),
                _ => Held::Other,
            };
        }
    }
    for register in graph.refused_at(BlockId::of_index(index)) {
        if let Some(slot) = tracked.slot(register) {
            entry[slot] = Held::Other;
        }
    }
    // A phi decides its register whatever the ways bring, the first phi
    // of a register deciding it; that decides over a phi.
    for phi in block.phis.iter().rev() {
        let Some(slot) = tracked.slot(phi.register) else {
            continue;
        };
        entry[slot] = if graph.is_float(phi.value) {
            Held::Float(Reference::Value(phi.value))
        } else {
            Held::Other
        };
    }
    for range in dead {
        let first = tracked
            .registers
            .partition_point(|register| *register < range.start);
        for (held, _) in entry[first..]
            .iter_mut()
            .zip(&tracked.registers[first..])
            .take_while(|(_, register)| **register < range.end)
        {
            *held = Held::Other;
        }
    }
    entry
}

/// Walks the block at `index` from `held`, its top's, and answers what
/// each way out leaves its successor with: each frame read whose register
/// holds a `Float64` recorded in `reads` with that one, each read whose
/// record changed in `changed`, and, given `kept`, the registers each
/// frame node keeps, by the node's position.
fn walk_held(
    graph: &Graph,
    index: usize,
    (mut held, tracked): (Vec<Held>, &Tracked),
    reads: &mut HashMap<ValueId, Reference>,
    changed: &mut Vec<ValueId>,
    mut kept: Option<&mut Vec<(usize, Vec<u16>)>>,
) -> Vec<(usize, Vec<Held>)> {
    let block = &graph.blocks[index];
    let mut ways = Vec::new();
    let float_of = |value: ValueId, reads: &HashMap<ValueId, Reference>| {
        if let Some(reference) = reads.get(&value) {
            return Held::Float(*reference);
        }
        if graph.is_float(value) {
            Held::Float(Reference::Value(value))
        } else {
            Held::Other
        }
    };
    for (position, node) in block.nodes.iter().enumerate() {
        if let Some(fallback) = node.fallback() {
            ways.push((fallback.index(), held.clone()));
        }
        match node {
            Node::FrameRead { register, value } => {
                let mut other = Held::Other;
                let slot = match tracked.slot(*register) {
                    Some(slot) => &mut held[slot],
                    None => &mut other,
                };
                match *slot {
                    Held::Float(reference) => {
                        if reads.insert(*value, reference) != Some(reference) {
                            changed.push(*value);
                        }
                    }
                    _ => {
                        if reads.remove(value).is_some() {
                            changed.push(*value);
                        }
                        *slot = Held::Other;
                    }
                }
            }
            Node::Copy {
                destination_register,
                source,
            } => {
                if let Some(slot) = tracked.slot(*destination_register) {
                    held[slot] = float_of(*source, reads);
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
                if let Some(slot) = tracked.slot(*destination_register) {
                    held[slot] = float_of(*value, reads);
                }
            }
            Node::Frame { .. } => {
                let mut registers = Vec::new();
                // Asked once a node, and only where a register holds a
                // `Float64`.
                let after = if held.iter().any(|slot| matches!(slot, Held::Float(_))) {
                    dead_after(graph, node)
                } else {
                    SortedRanges::default()
                };
                for (slot, number) in held.iter_mut().zip(&tracked.registers) {
                    let number = *number;
                    if matches!(slot, Held::Float(_)) && keeps_given(graph, node, number, &after) {
                        registers.push(number);
                    } else {
                        *slot = Held::Other;
                    }
                }
                if let Some(kept) = kept.as_deref_mut() {
                    kept.push((position, registers));
                }
            }
            Node::Overlay { ranges } => {
                for (slot, register) in held.iter_mut().zip(&tracked.registers) {
                    if ranges.iter().any(|range| range.contains(register)) {
                        *slot = Held::Other;
                    }
                }
            }
            _ => {}
        }
    }
    // The last way out takes what the registers hold itself.
    let successors = block.end.successors();
    if let Some((last, others)) = successors.split_last() {
        for successor in others {
            ways.push((successor.index(), held.clone()));
        }
        ways.push((last.index(), held));
    }
    ways
}

/// Whether the frame node `node` keeps `register`, bound to a `Float64`:
/// whether nothing its instruction runs can write the register's frame
/// word -- not the register it writes, none on or past its callee's
/// argument slots, none the frame needs no more after it, where the
/// frame may hold what a callee left, and none a block may name
/// (`Graph::shared`), which such a block reads and writes in its frame word
/// wherever it runs -- nor reads it unnamed: no header binding of the node's
/// inlined scope, its receiver or its current class, which a template
/// reads from its frame's header without naming it among its operands --
/// a send to `self`, a lexical, `super` or outer send, an own slot's
/// access -- so that the header holds the tagged word the interpreter's
/// activation would. A register the node reads by name is bound to the
/// value's tagging before it (`tag_float_uses`), which its frame word then
/// holds.
pub(crate) fn keeps(graph: &Graph, node: &Node, register: u16) -> bool {
    keeps_given(graph, node, register, &dead_after(graph, node))
}

/// The registers the frame needs no more after the frame node
/// `node`, nothing for any other node.
fn dead_after(graph: &Graph, node: &Node) -> SortedRanges {
    match node {
        Node::Frame {
            scope,
            program_counter,
            ..
        } => graph.dead_at(*scope, program_counter + 1),
        _ => SortedRanges::default(),
    }
}

/// `keeps`, given `after`, what `dead_after` answers for `node`.
fn keeps_given(graph: &Graph, node: &Node, register: u16, after: &SortedRanges) -> bool {
    let Node::Frame {
        scope,
        instruction,
        written,
        ..
    } = node
    else {
        return false;
    };
    if *written == Some(register) || !instruction.falls_through() || graph.shared.contains(register)
    {
        return false;
    }
    let graph_scope = graph.scopes.get(scope.0 as usize);
    if let Some(graph_scope) = graph_scope
        && graph_scope.parent.is_some()
        && [HeaderBinding::Receiver, HeaderBinding::CurrentClass]
            .into_iter()
            .any(|binding| graph_scope.header_register(binding) == register)
    {
        return false;
    }
    let offset = graph_scope.map_or(0, |scope| scope.offset);
    if let Some((argument_base, _)) = instruction.argument_slots()
        && register >= offset.saturating_add(argument_base)
    {
        return false;
    }
    !after.contains(register)
}

/// Removes every frame read `replaced` names, giving each of its uses the
/// value that replaces it -- followed through a chain of replacements --
/// and moving each block's step starts with the nodes. A conversion into
/// a `Float64` (`Node::TaggedToFloat`) whose input a replacement made a
/// `Float64` -- a loop entry's, converted where a fold took the loop's
/// back edges, whose tagged input the repair then replaced by the value it
/// read -- is removed the same way, its uses given its input: the input is
/// a `Float` already, and a conversion reads only a tagged word. Answers,
/// by block, whether it changed the block.
fn remove_replaced_reads(graph: &mut Graph, replaced: &HashMap<ValueId, ValueId>) -> Vec<bool> {
    let mut replaced = replaced.clone();
    let mut changed = vec![false; graph.blocks.len()];
    loop {
        replace_reads(graph, &replaced, &mut changed);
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
    changed
}

/// `remove_replaced_reads`'s pass over every block, which records in
/// `changed` the blocks it changed.
fn replace_reads(graph: &mut Graph, replaced: &HashMap<ValueId, ValueId>, changed: &mut [bool]) {
    let resolved = |mut value: ValueId| {
        while let Some(next) = replaced.get(&value) {
            value = *next;
        }
        value
    };
    for (block, changed) in graph.blocks.iter_mut().zip(changed) {
        let mut resolve = |operand: &mut ValueId| {
            let value = resolved(*operand);
            if value != *operand {
                *operand = value;
                *changed = true;
            }
        };
        for phi in &mut block.phis {
            for input in &mut phi.inputs {
                resolve(input);
            }
        }
        let length = block.nodes.len();
        let mut moved = vec![0; length + 1];
        let mut kept_nodes = Vec::with_capacity(length);
        for (position, node) in std::mem::take(&mut block.nodes).into_iter().enumerate() {
            moved[position] = kept_nodes.len();
            if let Node::FrameRead { value, .. } | Node::TaggedToFloat { value, .. } = node
                && replaced.contains_key(&value)
            {
                continue;
            }
            let mut node = node;
            for operand in node.uses_mut() {
                resolve(operand);
            }
            kept_nodes.push(node);
        }
        moved[length] = kept_nodes.len();
        let removed_any = kept_nodes.len() != length;
        block.nodes = kept_nodes;
        for (start, _) in &mut block.step_starts {
            *start = moved[*start];
        }
        if let Some(operand) = block.end.uses_mut() {
            resolve(operand);
        }
        *changed |= removed_any;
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
        .get(block.scope.0 as usize)
        .is_some_and(|scope| scope.entries_trapped.contains(&block.program_counter));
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
/// Once a fold or a repair has `relied_on` the choice, a phi that is a
/// `Float64` stays one, reached by such a node or not. A fold took a type-case
/// on it for a `Float`'s without a test, and the repair replaced a frame read
/// past a frame node by it, which only a `Float64` lives across; neither is
/// undone. The next fold may drop the way back that brought the phi its one
/// `Float64` -- behind a type-case whose `Float` arm no execution took, folded
/// to its trap -- and the phi made tagged then would be no `Float` for certain,
/// and hold nothing past the node. No input makes such a phi tagged either: a
/// repair makes more of them `Float64`s, and a fold leaves fewer.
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
        remove_replaced_reads(graph, &HashMap::new());
        place_values(graph);
    }
}

/// Folds every reachable type-case whose receiver is a `Float64` to the
/// arm a `Float`'s guard selects (`Graph::float_guard`), or to its
/// fall-through where it has none, or to the trap it takes for any other
/// receiver where it has neither; the ways into the arms left are dropped,
/// and with them every way from a block no longer reached. Answers whether
/// it folded any.
fn fold_float_type_cases(graph: &mut Graph, tops: &TopsCache) -> bool {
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
        remove_unreachable_blocks(graph, tops);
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
/// its phis, each use reading the value the way brings, and each frame
/// read past it of a register the way binds to a value its frame word
/// does not hold reads that value instead
/// (`forward_unwritten_frame_reads`). The values the removed blocks
/// defined stay in the value table, read by nothing, their block
/// `BlockId::REMOVED`, so that a lookup of one fails and `verify` refuses
/// a use of one.
fn remove_unreachable_blocks(graph: &mut Graph, tops: &TopsCache) {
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
    // A `Float64` phi of a loop whose back edges went took its tagged
    // inputs from before the loop to the entry's conversion, which
    // `convert_loop_entries` makes only at a loop's head; and the repair
    // may have given its value to reads past a frame node that keeps it,
    // where a tagged word does not hold. So its ways in convert those
    // inputs now, as they would have into the loop, however many ways
    // there are -- a conditional's arms both may lead to the head -- each
    // trapping at the head's instruction as the entry's would. From the
    // last back, so that a split moves only heads already converted.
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
        remove_replaced_reads(graph, &joined_no_more);
    }
    place_values(graph);
    forward_unwritten_frame_reads(graph, tops);
}

/// Whether a frame read may read a register bound to a value its frame
/// word does not hold, as the bindings' fixed point would find it
/// (`liveness::entry_bindings`): found over two bits a register, whether
/// it may be bound to a value and whether that binding may be unwritten,
/// each a union over the ways in -- a cheaper question than the fixed
/// point's, whose answer `forward_unwritten_frame_reads` asks after every
/// fold, and which a fold that leaves every merge's bindings as they were
/// answers no. A binding may turn unwritten where it is not written to:
/// at a merge's top, or a frame node that keeps it, where the shadow of a
/// `Float64` the collector's pre-pass may drop is lost (`liveness::join`).
fn may_read_unwritten(graph: &Graph, tops: &TopsCache) -> bool {
    let order = block_order(graph);
    let count = graph.blocks.len();
    let registers = super::liveness::named_registers(graph);
    let words = registers.div_ceil(64);
    // Each register's two bits, as words: the may be bound, then the may
    // be unwritten.
    let width = 2 * words;
    let floats = graph.holds_float64();
    let set = |bits: &mut [u64], register: usize| bits[register / 64] |= 1 << (register % 64);
    let holds = |bits: &[u64], register: usize| bits[register / 64] & (1 << (register % 64)) != 0;
    let tops_of: Vec<Option<std::rc::Rc<super::liveness::Tops>>> = (0..count)
        .map(|index| {
            (index != 0).then(|| tops.of_block(graph, BlockId::of_index(index), true, floats))
        })
        .collect();
    // The bits at each block's top, and what its end leaves its
    // successors with; a fast path's fallback leaves before the node.
    let mut entries = vec![0u64; count * width];
    let mut ends = vec![0u64; count * width];
    let mut fallbacks: Vec<Vec<(usize, Vec<u64>)>> = vec![Vec::new(); count];
    let mut walked = vec![false; count];
    let mut bits = vec![0u64; width];
    let mut changed = true;
    while changed {
        changed = false;
        for block_id in &order {
            let index = block_id.index();
            let block = &graph.blocks[index];
            bits.fill(0);
            for predecessor in &block.predecessors {
                let predecessor = predecessor.index();
                if !walked[predecessor] {
                    continue;
                }
                let brought = if graph.blocks[predecessor].end.leads_to(*block_id) {
                    Some(&ends[predecessor * width..(predecessor + 1) * width])
                } else {
                    fallbacks[predecessor]
                        .iter()
                        .find(|(successor, _)| *successor == index)
                        .map(|(_, brought)| brought.as_slice())
                };
                for (word, each) in bits.iter_mut().zip(brought.into_iter().flatten()) {
                    *word |= each;
                }
            }
            let (bound, unwritten) = bits.split_at_mut(words);
            for phi in &block.phis {
                let register = usize::from(phi.register);
                if register < registers {
                    set(bound, register);
                    set(unwritten, register);
                }
            }
            for range in tops_of[index].iter().flat_map(|top| top.lost_ranges()) {
                for register in usize::from(range.start)..usize::from(range.end).min(registers) {
                    if holds(bound, register) {
                        set(unwritten, register);
                    }
                }
            }
            let entry = &mut entries[index * width..(index + 1) * width];
            if walked[index] && *entry == *bits {
                continue;
            }
            entry.copy_from_slice(&bits);
            walked[index] = true;
            changed = true;
            fallbacks[index].clear();
            for (position, node) in block.nodes.iter().enumerate() {
                if let Some(fallback) = node.fallback()
                    && block.exit_position(fallback) == Some(position)
                {
                    fallbacks[index].push((fallback.index(), bits.clone()));
                }
                walk_unwritten(node, bits.split_at_mut(words));
            }
            ends[index * width..(index + 1) * width].copy_from_slice(&bits);
        }
    }
    order.iter().any(|block_id| {
        let index = block_id.index();
        bits.copy_from_slice(&entries[index * width..(index + 1) * width]);
        graph.blocks[index].nodes.iter().any(|node| {
            let read_unwritten = matches!(node, Node::FrameRead { register, .. }
                if holds(&bits[words..], usize::from(*register)));
            walk_unwritten(node, bits.split_at_mut(words));
            read_unwritten
        })
    })
}

/// What `node` does to the two bits of `may_read_unwritten`, as `bind`
/// does to the bindings: a frame read binds its register written, a node
/// that defines one into a register binds it unwritten, a frame node
/// leaves every register it does not keep its frame word's and one it
/// keeps maybe unwritten, and an overlay ends its registers' bindings.
/// A tagging only writes, which the bits need not follow.
fn walk_unwritten(node: &Node, (bound, unwritten): (&mut [u64], &mut [u64])) {
    let bit = |register: usize| (register / 64, 1u64 << (register % 64));
    match node {
        Node::FrameRead { register, .. } => {
            let (word, mask) = bit(usize::from(*register));
            bound[word] |= mask;
            unwritten[word] &= !mask;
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
        } => {
            let (word, mask) = bit(usize::from(*destination_register));
            bound[word] |= mask;
            unwritten[word] |= mask;
        }
        Node::Frame { kept, .. } => {
            let mut keeping = vec![0u64; if kept.is_empty() { 0 } else { bound.len() }];
            for register in kept {
                let (word, mask) = bit(usize::from(*register));
                if let Some(each) = keeping.get_mut(word) {
                    *each |= mask;
                }
            }
            for (word, (bound, unwritten)) in bound.iter_mut().zip(unwritten.iter_mut()).enumerate()
            {
                let keeping = keeping.get(word).copied().unwrap_or(0);
                *bound &= keeping;
                *unwritten = (*unwritten | *bound) & keeping;
            }
        }
        Node::Overlay { ranges } => {
            let count = bound.len() * 64;
            for range in ranges {
                for register in usize::from(range.start)..usize::from(range.end).min(count) {
                    let (word, mask) = bit(register);
                    bound[word] &= !mask;
                    unwritten[word] &= !mask;
                }
            }
        }
        _ => {}
    }
}

/// Whether the bindings' fixed point finds a frame read to forward: what
/// `may_read_unwritten` is held to in a debug build.
fn forwards_any(graph: &Graph, tops: &TopsCache) -> bool {
    let order = block_order(graph);
    let positions = super::liveness::Positions::of_graph(graph, &order);
    let register_count = super::liveness::named_registers(graph);
    let fixed = FixedPoint::of_graph(graph, &positions, (register_count, true), tops);
    order.iter().any(|block_id| {
        let Some(mut bindings) = fixed.entries[block_id.index()].clone() else {
            return false;
        };
        graph.block(*block_id).nodes.iter().any(|node| {
            let forwarded = matches!(node, Node::FrameRead { register, .. }
                if matches!(bindings.get(usize::from(*register)), Some(Binding { value: Some(_), clean: false, .. })));
            super::liveness::bind(graph, &mut bindings, node);
            forwarded
        })
    })
}
/// Gives each frame read of a register bound to a value its frame word
/// does not hold the value instead, the read removed. A merge that a
/// removal left one way in joins that way's binding rather than the frame
/// word its ways disagreed on, so the write-back the way made on its way
/// in is made no more, and a read the build placed after the merge would
/// read the word the frame held before (`liveness::join`). A binding holds
/// across no frame node that does not keep it, so the value lives where it
/// is read.
fn forward_unwritten_frame_reads(graph: &mut Graph, tops: &TopsCache) {
    // Where no frame read can read a register bound to a value its word
    // does not hold, the bindings' fixed point would find none to forward.
    if !may_read_unwritten(graph, tops) {
        debug_assert!(
            !forwards_any(graph, tops),
            "internal: no frame read of an unwritten binding is found where none may be"
        );
        return;
    }
    // The fixed point of the round before, and the blocks the round's
    // removals changed: the next round joins only what they reach again.
    let mut before: Option<(FixedPoint, Vec<bool>)> = None;
    loop {
        let order = block_order(graph);
        let positions = super::liveness::Positions::of_graph(graph, &order);
        let register_count = super::liveness::named_registers(graph);
        let fixed = match before.take() {
            Some((fixed, changed)) => {
                fixed.after(graph, &positions, register_count, tops, &changed)
            }
            None => FixedPoint::of_graph(graph, &positions, (register_count, true), tops),
        };
        let entries = &fixed.entries;
        let mut replaced: HashMap<ValueId, ValueId> = HashMap::new();
        for block_id in &order {
            let Some(mut bindings) = entries[block_id.index()].clone() else {
                continue;
            };
            for node in &graph.block(*block_id).nodes {
                if let Node::FrameRead { register, value } = node
                    && let Some(Binding {
                        value: Some(bound),
                        clean: false,
                        ..
                    }) = bindings.get(usize::from(*register))
                {
                    replaced.insert(*value, *bound);
                    // The read is removed: the register stays bound to
                    // the value.
                    continue;
                }
                super::liveness::bind(graph, &mut bindings, node);
            }
        }
        if replaced.is_empty() {
            return;
        }
        let changed = remove_replaced_reads(graph, &replaced);
        place_values(graph);
        before = Some((fixed, changed));
    }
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
/// a `Node::TaggedToFloat` trapping at the head's first instruction for
/// anything but a `Float`, at the end of the way's block where that block
/// belongs to the head's scope and ends in a jump to the head alone, so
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
            .map(|(index, phi)| (index, phi.register, phi.inputs[position]))
            .collect();
        if conversions.is_empty() {
            continue;
        }
        let program_counter = graph.blocks[head].program_counter;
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
        return;
    }
    let count = splits.len();
    shift_blocks(graph, head, count);
    let moved_head = BlockId::of_index(head + count);
    let (scope, program_counter, stands_at) = {
        let block = &graph.blocks[head];
        (block.scope, block.program_counter, block.stands_at)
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
                stands_at,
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

/// The conversions made so far: for each `Float64` value, its tagged
/// values, each with the block that defines it, the old node it goes
/// before and the segment of that block it lies in (`SegmentDominators`),
/// by the positions the block had before this pass.
struct Conversions {
    made: HashMap<ValueId, Vec<(usize, usize, usize, ValueId)>>,
    /// Where the frame nodes and the leaf calls stand, by the positions
    /// before this pass, which inserts none.
    frames: FrameNodes,
    /// The bits of each `Float` constant, whose tagged word is a constant
    /// too.
    constants: HashMap<ValueId, u64>,
    /// The graph's segments before this pass, which inserts nodes but
    /// neither cuts nor joins a block.
    segments: SegmentDominators,
}

/// The frame nodes and the leaf calls of a graph and its edges, by which a
/// tagging made before a read is taken only where neither lies between
/// them on any way from one to the other: no word value lives across a
/// frame node (`r[vm.machine.registers-held-between-frame-nodes]`), and a
/// tagging, bound to no register, has no frame word to wait out a leaf
/// call in when every register the call keeps is taken
/// (`allocate::Allocator::keep_across_leaf_call`), so it is made again
/// past the call, where it takes the value's shadow from the frame word
/// the first stored it into (`r[vm.machine.float-shadow]`): the same
/// `Float`, not a second box.
struct FrameNodes {
    /// The positions of each block's frame nodes and leaf calls.
    positions: Vec<Vec<usize>>,
    successors: Vec<Vec<usize>>,
    /// Each block's ways in, found once rather than by a scan of every
    /// block's successors at each step of each walk.
    predecessors: Vec<Vec<usize>>,
    /// Whether the blocks a way from the first block to the second passes
    /// whole hold no frame node, by the pair: what a block pair answers
    /// is asked again for every read of every value converted there.
    between: HashMap<(usize, usize), bool>,
}

impl FrameNodes {
    fn of_graph(graph: &Graph) -> FrameNodes {
        let successors = successors_of(graph);
        let mut predecessors = vec![Vec::new(); successors.len()];
        for (block, each) in successors.iter().enumerate() {
            for successor in each {
                if !predecessors[*successor].contains(&block) {
                    predecessors[*successor].push(block);
                }
            }
        }
        FrameNodes {
            positions: graph
                .blocks
                .iter()
                .map(|block| {
                    block
                        .nodes
                        .iter()
                        .enumerate()
                        .filter(|(_, node)| matches!(node, Node::Frame { .. }) || node.calls_leaf())
                        .map(|(position, _)| position)
                        .collect()
                })
                .collect(),
            successors,
            predecessors,
            between: HashMap::new(),
        }
    }

    /// Whether no frame node lies on any way from before the old node
    /// `from.1` of block `from.0` to before the old node `until.1` of
    /// block `until.0`, the first dominating the second.
    fn free(&mut self, from: (usize, usize), until: (usize, usize)) -> bool {
        let ((from_block, from_position), (to_block, to_position)) = (from, until);
        let any_in = |positions: &[usize], range: std::ops::Range<usize>| {
            positions.iter().any(|position| range.contains(position))
        };
        if from_block == to_block && from_position <= to_position {
            return !any_in(&self.positions[from_block], from_position..to_position);
        }
        if any_in(&self.positions[from_block], from_position..usize::MAX)
            || any_in(&self.positions[to_block], 0..to_position)
        {
            return false;
        }
        if let Some(free) = self.between.get(&(from_block, to_block)) {
            return *free;
        }
        // Every block a way passes whole: reached from `from`'s
        // successors and reaching `to`'s predecessors, a block on a cycle
        // through either end taken whole too.
        let reached = |start: &[usize], edges: &[Vec<usize>]| {
            let mut seen = vec![false; self.positions.len()];
            let mut stack: Vec<usize> = start.to_vec();
            while let Some(block) = stack.pop() {
                if !std::mem::replace(&mut seen[block], true) {
                    stack.extend_from_slice(&edges[block]);
                }
            }
            seen
        };
        let forward = reached(&self.successors[from_block], &self.successors);
        let backward = reached(&self.predecessors[to_block], &self.predecessors);
        let free = (0..self.positions.len())
            .all(|block| !(forward[block] && backward[block]) || self.positions[block].is_empty());
        self.between.insert((from_block, to_block), free);
        free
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

/// What nobody but a block naming a frame's registers by reference still
/// reads at a point of a graph: where the code leaves such a register its
/// frame word there, a `Float64` bound to it is no value the program needs
/// but where the frame made such a block, which only its run decides
/// (`Node::FloatForBlocks`).
struct BlocksAlone {
    /// The registers that need a value for no other reason
    /// (`Graph::nilled_at`), dead ones among them.
    unneeded: SortedRanges,
    /// The header words of the scopes that stand there, which a template
    /// and a walk of the stack read without naming them.
    headers: Vec<Range<u16>>,
    /// Each scope whose run decides whether it made such a block, with the
    /// registers unneeded where it alone did.
    noted: Vec<(ScopeId, SortedRanges)>,
}

impl BlocksAlone {
    /// Before the instruction at `program_counter` of `scope`.
    fn before(graph: &Graph, (scope, program_counter): (ScopeId, u32)) -> BlocksAlone {
        let mut found = BlocksAlone {
            unneeded: graph.nilled_at(scope, program_counter, Standing::Before),
            headers: Vec::new(),
            noted: Vec::new(),
        };
        let mut next = (!graph.scopes.is_empty()).then_some(scope);
        while let Some(standing) = next {
            let owner = graph.scope(standing);
            let header = owner.offset + owner.argument_count;
            found.headers.push(header..header + HEADER_REGISTERS);
            if graph.run_decides_retention(standing) {
                let unneeded =
                    graph.unneeded_at(scope, program_counter, Standing::Before, Some(standing));
                found.noted.push((standing, unneeded));
            }
            next = owner.parent.map(|(sender, _)| sender);
        }
        found
    }

    /// The scopes a block of which may still read `register`, none where no
    /// one does; `None` where the frame needs the register itself.
    fn scopes_reading(&self, register: u16) -> Option<Box<[ScopeId]>> {
        if !self.unneeded.contains(register)
            || self.headers.iter().any(|header| header.contains(&register))
        {
            return None;
        }
        Some(
            self.noted
                .iter()
                .filter(|(_, unneeded)| !unneeded.contains(register))
                .map(|(scope, _)| *scope)
                .collect(),
        )
    }
}

/// The node that defines `value` as the word a register keeps of `float`
/// for the blocks of the scopes `noted` alone (`BlocksAlone::scopes_reading`): `nil`
/// where there is none.
fn word_for_blocks(
    value: ValueId,
    float: ValueId,
    noted: Box<[ScopeId]>,
    program_counter: u32,
) -> Node {
    if noted.is_empty() {
        return Node::Constant {
            value,
            word: Immediate::NIL.bits(),
        };
    }
    Node::FloatForBlocks {
        program_counter,
        value,
        input: float,
        noted,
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
        block.step_starts.is_empty() && block.stands_at.0 == block.scope,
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
    match successor.map(|successor| graph.block(successor).stands_at) {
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
/// tagged phi, converted where its way leaves the predecessor -- for a
/// phi of a register only a block still reads at the merge, the word such a
/// block needs (`BlocksAlone`). Each
/// conversion is made at the start of its use's step (`step_at`) -- or
/// past the value's definition, where the step defines it -- whose
/// instruction its eden-full exit runs again, never one already done; and
/// it is reused by every later use it dominates, the blocks walked so that
/// a block's dominators come first -- in another block only where its
/// segment dominates the use's (`SegmentDominators`): a conversion past a
/// fast path is not made on the way its fallback leaves by.
fn tag_float_uses(graph: &mut Graph, tops: &TopsCache) -> (FixedPoint, Vec<bool>) {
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
        frames: FrameNodes::of_graph(graph),
    };
    // What each block binds its registers to at its top, before this
    // pass, which binds a register only to a tagging of what it held or
    // back to the `Float64`.
    let register_count = super::liveness::named_registers(graph);
    let fixed = FixedPoint::of_graph(
        graph,
        &super::liveness::Positions::of_graph(graph, &order),
        (register_count, true),
        tops,
    );
    let entries = &fixed.entries;
    let mut changed = vec![false; graph.blocks.len()];
    for block_id in order {
        let index = block_id.index();
        // A block that reads no `Float64` tagged and brings none to a
        // tagged phi changes not at all: it is passed over rather than
        // copied and laid again.
        if !takes_tagged_float(graph, block_id) {
            continue;
        }
        changed[index] = true;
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
            // A tagging made before is taken where no frame node or leaf
            // call lies between it and the read (`FrameNodes`).
            if let Some(&(before, value)) = here.get(&float)
                && conversions.frames.free((index, before), (index, reading))
            {
                return value;
            }
            let read_in = conversions.segments.read_at(index, reading);
            if let Some(list) = conversions.made.get(&float)
                && let Some(&(_, _, _, value)) =
                    list.iter().rev().find(|(defining, before, segment, _)| {
                        *defining != index
                            && conversions.segments.dominates(*segment, read_in)
                            && conversions
                                .frames
                                .free((*defining, *before), (index, reading))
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
                .push((index, before, segment, value));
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
        let mut rebound: Vec<(usize, u16, ValueId, ValueId)> = Vec::new();
        // The phis' registers bound to a converted input where the way
        // leaves: the old node it goes before, the register, the tagging
        // and the `Float64`.
        let mut leaving: Vec<(usize, u16, ValueId, ValueId)> = Vec::new();
        // What the block binds each register to before the old node at
        // `position`, carried along the nodes rather than bound afresh
        // from the top for each way out.
        let mut bindings = entries[index]
            .clone()
            .unwrap_or_else(|| vec![super::liveness::Binding::STALE; register_count]);
        exits.sort_by_key(|(leaving, _)| *leaving);
        let mut next_exit = 0;
        for position in 0..=length {
            if position > 0 {
                super::liveness::bind(graph, &mut bindings, &block.nodes[position - 1]);
            }
            while let Some(&(leaves, successor)) = exits.get(next_exit)
                && leaves == position
            {
                next_exit += 1;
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
                let inputs: Vec<(usize, u16, ValueId)> = entered
                    .phis
                    .iter()
                    .enumerate()
                    .filter(|(_, phi)| {
                        !graph.is_float(phi.value) && graph.is_float(phi.inputs[way])
                    })
                    .map(|(phi_index, phi)| (phi_index, phi.register, phi.inputs[way]))
                    .collect();
                // The step whose instruction an exit on the way runs again.
                let step = if position == length {
                    exit_at_end(graph, &block, Some(successor))
                } else {
                    step_at(&block, position)
                };
                let alone = (!inputs.is_empty())
                    .then(|| BlocksAlone::before(graph, graph.block(successor).stands_at));
                for (phi_index, register, input) in inputs {
                    let for_blocks = alone
                        .as_ref()
                        .filter(|_| !conversions.constants.contains_key(&input))
                        .and_then(|alone| alone.scopes_reading(register));
                    let value = match for_blocks {
                        Some(noted) => {
                            let definition = graph.values[input.index()];
                            let before = match definition.place {
                                Place::Node(defined) if definition.block == block_id => {
                                    step.0.max(defined + 1)
                                }
                                Place::Node(_) | Place::Phi(_) => step.0,
                            };
                            let value = new_value(graph, Representation::Tagged);
                            let node = word_for_blocks(value, input, noted, step.1);
                            planned.push(Planned { before, node });
                            value
                        }
                        None => tagged(graph, &mut planned, input, position, step),
                    };
                    graph.blocks[successor.index()].phis[phi_index].inputs[way] = value;
                    // The register the phi joins goes into the merge bound
                    // to the input the phi takes, as the merge assumes.
                    if bindings
                        .get(usize::from(register))
                        .is_some_and(|binding| binding.value == Some(input))
                    {
                        leaving.push((position, register, value, input));
                    }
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
                            let float = *value;
                            let step = step_at(&block, position);
                            *value = tagged(graph, &mut planned, *value, position, step);
                            rebound.push((position, *register, *value, float));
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
        // Each list taken in the order of the old nodes, the conversions
        // in the order they were planned at each.
        planned.sort_by_key(|each| each.before);
        fn placed_at(
            list: &[(usize, u16, ValueId, ValueId)],
            position: usize,
        ) -> &[(usize, u16, ValueId, ValueId)] {
            let start = list.partition_point(|each| each.0 < position);
            let end = list.partition_point(|each| each.0 <= position);
            &list[start..end]
        }
        let mut laid = Vec::with_capacity(length + planned.len());
        let mut moved = vec![0; length + 1];
        let mut planned = planned.into_iter().peekable();
        for (position, slot) in moved.iter_mut().enumerate() {
            *slot = laid.len();
            while let Some(each) = planned.next_if(|each| each.before == position) {
                laid.push(each.node);
            }
            for &(_, register, value, _) in placed_at(&leaving, position) {
                laid.push(Node::Copy {
                    destination_register: register,
                    source: value,
                });
            }
            if let Some(node) = nodes.get(position) {
                for &(_, register, value, _) in placed_at(&rebound, position) {
                    laid.push(Node::Copy {
                        destination_register: register,
                        source: value,
                    });
                }
                laid.push(node.clone());
                // A fallback's way leaves before the node; past it the
                // register is bound to the `Float64` again.
                for &(_, register, _, float) in placed_at(&leaving, position) {
                    laid.push(Node::Copy {
                        destination_register: register,
                        source: float,
                    });
                }
                // A register the node keeps goes on bound to the `Float64`
                // itself, never its tagging: no word value lives across a
                // frame node (`r[vm.machine.registers-held-between-frame-nodes]`).
                if let Node::Frame { kept, .. } = node {
                    for &(_, register, _, float) in placed_at(&rebound, position)
                        .iter()
                        .filter(|each| kept.contains(&each.1))
                    {
                        laid.push(Node::Copy {
                            destination_register: register,
                            source: float,
                        });
                    }
                }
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
        place_block_values(graph, index);
    }
    (fixed, changed)
}

/// Converts every `Float64` binding the frame must hold as a word where
/// it leaves for it (`docs/design/execution.md`, "Numbers", decision 5): a
/// register bound to a `Float64` at a frame node that does not keep it is
/// bound to the value's tagging right before the node, which its
/// write-back stores; and one that a way into a merge does not carry on
/// -- no phi of the merge, nor one binding there, takes it, and the
/// frame still needs it there -- is bound to the tagging at
/// the end of the way's block, which the merge's write-back stores. A
/// register only a block still reads there is bound to the word such a
/// block needs instead (`BlocksAlone`): no `Float` is made for it, and none
/// of its frame word read, but where the frame made one. Each
/// conversion is placed at the start of the step its exit runs again, or
/// past the value's definition. Repeated until no binding needs one: a
/// conversion changes the bindings the merges join.
fn tag_write_backs(graph: &mut Graph, tops: &TopsCache, before: (FixedPoint, Vec<bool>)) {
    const ROUNDS: usize = 8;
    // The fixed point the round before found, and the blocks it changed
    // since: each round joins only what they reach again.
    let (mut fixed, mut changed) = before;
    for _ in 0..ROUNDS {
        let order = block_order(graph);
        let positions = super::liveness::Positions::of_graph(graph, &order);
        let register_count = super::liveness::named_registers(graph);
        fixed = fixed.after(graph, &positions, register_count, tops, &changed);
        let entries = &fixed.entries;
        changed = vec![false; graph.blocks.len()];
        let mut converted = false;
        for block_id in &order {
            let index = block_id.index();
            let Some(mut bindings) = entries[index].clone() else {
                continue;
            };
            // The conversions the block needs, found over the graph as it
            // is: a block that needs none is neither copied nor laid again.
            let requests = write_back_requests(graph, *block_id, entries, &mut bindings);
            if requests.is_empty() {
                continue;
            }
            converted = true;
            changed[index] = true;
            let block = graph.blocks[index].clone();
            let length = block.nodes.len();
            // Each insertion: the old node it goes before, then whether it
            // is the binding, which goes after the conversions there.
            let mut inserted: Vec<(usize, bool, Node)> = Vec::new();
            let convert = |graph: &mut Graph,
                           inserted: &mut Vec<(usize, bool, Node)>,
                           (register, float): (usize, ValueId),
                           (start, program_counter): (usize, u32),
                           bound_before: usize,
                           for_blocks: Option<Box<[ScopeId]>>| {
                // A tagging of the value made earlier in the block, by
                // this pass or `tag_float_uses`, dominates the binding:
                // the binding takes it -- one past the last frame node or
                // leaf call before it, which the tagging, bound to no
                // register until the binding, may not live across
                // (`FrameNodes`).
                let since = block.nodes[..bound_before]
                    .iter()
                    .rposition(|node| matches!(node, Node::Frame { .. }) || node.calls_leaf())
                    .map_or(0, |frame| frame + 1);
                let earlier = block.nodes[since..bound_before]
                    .iter()
                    .chain(
                        inserted
                            .iter()
                            .filter(|(before, binding, _)| {
                                (since..=bound_before).contains(before) && !binding
                            })
                            .map(|(_, _, node)| node),
                    )
                    .find_map(|node| match node {
                        Node::FloatToTagged { value, input, .. } if *input == float => Some(*value),
                        _ => None,
                    });
                if let Some(value) = earlier {
                    inserted.push((
                        bound_before,
                        true,
                        Node::Copy {
                            destination_register: register_number(register),
                            source: value,
                        },
                    ));
                    return;
                }
                let definition = graph.values[float.index()];
                let before = match definition.place {
                    Place::Node(defined) if definition.block == *block_id => start.max(defined + 1),
                    Place::Node(_) | Place::Phi(_) => start,
                };
                let value = new_value(graph, Representation::Tagged);
                // A `Float` constant's tagged word is a constant too.
                let node = match graph.defining_node(float) {
                    Some(Node::FloatConstant { bits, .. }) => Node::Constant {
                        value,
                        word: Immediate::small_float(f64::from_bits(*bits))
                            .expect("internal: a Float constant is a SmallFloat64's")
                            .bits(),
                    },
                    _ => match for_blocks {
                        Some(noted) => word_for_blocks(value, float, noted, program_counter),
                        None => Node::FloatToTagged {
                            program_counter,
                            value,
                            input: float,
                        },
                    },
                };
                inserted.push((before, false, node));
                inserted.push((
                    bound_before,
                    true,
                    Node::Copy {
                        destination_register: register_number(register),
                        source: value,
                    },
                ));
            };
            for (conversion, step, position, for_blocks) in requests {
                convert(graph, &mut inserted, conversion, step, position, for_blocks);
            }
            if inserted.is_empty() {
                continue;
            }
            inserted.sort_by_key(|(before, binding, _)| (*before, *binding));
            let mut laid = Vec::with_capacity(length + inserted.len());
            let mut moved = vec![0; length + 1];
            let mut pending = inserted.into_iter().peekable();
            for (position, slot) in moved.iter_mut().enumerate() {
                *slot = laid.len();
                while let Some((_, _, node)) = pending.next_if(|(before, _, _)| *before == position)
                {
                    laid.push(node);
                }
                if let Some(node) = block.nodes.get(position) {
                    laid.push(node.clone());
                }
            }
            let block = &mut graph.blocks[index];
            for (start, _) in &mut block.step_starts {
                *start = moved[*start];
            }
            block.nodes = laid;
            place_block_values(graph, index);
        }
        if !converted {
            return;
        }
    }
    panic!("internal: the write-backs' conversions reach their fixed point");
}

/// A conversion `write_back_requests` finds: the register and the
/// `Float64` bound to it, the step whose exit runs again there, the
/// old node the register is bound to the tagging before, and what
/// `BlocksAlone::scopes_reading` says of the register where the code leaves it.
type WriteBackRequest = (
    (usize, ValueId),
    (usize, u32),
    usize,
    Option<Box<[ScopeId]>>,
);

/// The conversions `tag_write_backs` makes in the block `block_id`, in
/// the order it makes them, walking `bindings` from the block's top
/// (`entries`): each a register and the `Float64` bound to it dirty, the
/// step whose exit runs again there, and the old node it is bound before.
fn write_back_requests(
    graph: &Graph,
    block_id: BlockId,
    entries: &[Option<Vec<Binding>>],
    bindings: &mut [Binding],
) -> Vec<WriteBackRequest> {
    let block = graph.block(block_id);
    let length = block.nodes.len();
    let dirty_float = |binding: &Binding| match binding {
        Binding {
            value: Some(value),
            clean: false,
            ..
        } if graph.is_float(*value) => Some(*value),
        _ => None,
    };
    let mut requests = Vec::new();
    for position in 0..=length {
        let leaving: Vec<BlockId> = if position == length {
            block.end.successors()
        } else {
            block.nodes[position]
                .fallback()
                .filter(|fallback| block.exit_position(*fallback) == Some(position))
                .into_iter()
                .collect()
        };
        for successor in leaving {
            let Some(joined) = entries[successor.index()].as_ref() else {
                continue;
            };
            let phis = &graph.block(successor).phis;
            let mut alone = None;
            for (register, binding) in bindings.iter().enumerate() {
                let Some(float) = dirty_float(binding) else {
                    continue;
                };
                let carried = joined[register].value == Some(float)
                    || joined[register] == Binding::STALE
                    || phis
                        .iter()
                        .any(|phi| phi.register == register_number(register));
                if carried {
                    continue;
                }
                let step = if position == length {
                    exit_at_end(graph, block, Some(successor))
                } else {
                    step_at(block, position)
                };
                let for_blocks = alone
                    .get_or_insert_with(|| {
                        BlocksAlone::before(graph, graph.block(successor).stands_at)
                    })
                    .scopes_reading(register_number(register));
                requests.push(((register, float), step, position, for_blocks));
            }
        }
        let Some(node) = block.nodes.get(position) else {
            break;
        };
        if let Node::Frame {
            scope,
            program_counter,
            kept,
            ..
        } = node
        {
            let mut alone = None;
            for (register, binding) in bindings.iter().enumerate() {
                let Some(float) = dirty_float(binding) else {
                    continue;
                };
                if kept.contains(&register_number(register)) {
                    continue;
                }
                let for_blocks = alone
                    .get_or_insert_with(|| BlocksAlone::before(graph, (*scope, *program_counter)))
                    .scopes_reading(register_number(register));
                let step = step_at(block, position);
                requests.push(((register, float), step, position, for_blocks));
            }
        }
        super::liveness::bind(graph, bindings, node);
    }
    requests
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::super::liveness::TopsCache;
    use super::super::snapshot::SnapshotInstruction;

    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::build::build_represented;
    use crate::jit::optimizing::graph::{BlockId, End, Graph, Node, Representation, ValueId};
    use crate::jit::optimizing::plan::plan;
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::jit::optimizing::verify::{VerifyError, verify};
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

    /// A loop's accumulator that no way in brings a shadow of -- `0.0` in,
    /// a sum on the back edge -- is taken at the head for its shadow or
    /// the mark, since a frame that switches in there is a way in whose
    /// frame word holds the value's word: the back edge stores the mark on
    /// its way into the head, past its poll, and the entry, which goes to
    /// the head itself, keeps the `Float` the frame holds as the shadow.
    #[cfg(ns_jit)]
    // spec: vm.machine.float-shadow
    #[test]
    fn a_loop_entered_at_its_head_keeps_the_frame_word_as_the_shadow() {
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::allocate::{Move, PointKind, allocate};
        use crate::jit::optimizing::liveness::{block_order, intervals_knowing};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};

        let graph = represented(&tree_of_run(ACCUMULATOR, "run"));
        let (head, _) = the_loop(&graph);
        let sum = returned_phi(&graph, head);
        let register = graph.blocks[head]
            .phis
            .iter()
            .find(|phi| phi.value == sum)
            .expect("the accumulator's phi")
            .register;
        let order = block_order(&graph);
        let lives = intervals_knowing(&graph, &order);
        let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::Windows64));
        let entry = allocation.entries[head].as_ref().expect("the head's state");
        let binding = entry.bindings[usize::from(register)];
        assert!(
            !binding.clean && binding.shadow_or_mark,
            "{binding:?}: {graph:#?}"
        );
        let poll = allocation
            .dirty_at
            .iter()
            .find(|point| point.kind == PointKind::Poll)
            .expect("the back edge's poll");
        let marks = |position: u32| {
            allocation
                .moves_at(position)
                .contains(&Move::Mark { register })
        };
        assert!(!marks(poll.position), "{:?}", allocation.moves);
        assert!(marks(poll.position + 1), "{:?}", allocation.moves);
        assert!(
            poll.raw_registers
                .iter()
                .any(|(physical, _, _, shadow_or_mark)| *physical == register && !*shadow_or_mark),
            "{:?}",
            poll.raw_registers
        );
        let described = metadata(&graph, &allocation);
        assert_eq!(
            verify_allocation(&graph, &allocation, &described, &lives),
            Ok(())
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

    /// A merge no poll enters has no way in but its predecessors': a
    /// tagged phi every way brings its input clean to is clean, and a
    /// `Float64` every way holds the shadow of holds it there, neither met
    /// with an entry that does not exist.
    // spec: vm.machine.float-shadow
    #[test]
    fn a_merge_no_poll_enters_keeps_what_every_way_holds() {
        use crate::jit::optimizing::liveness::{Binding, join, named_registers, poll_target};

        let graph = represented(&tree_of_run(MIXED_MERGE, "pick:with:"));
        let (merge, phi) = graph
            .blocks
            .iter()
            .enumerate()
            .find_map(|(index, block)| {
                let merge = BlockId::of_index(index);
                let entered_by_a_poll = block
                    .predecessors
                    .iter()
                    .any(|predecessor| poll_target(&graph, *predecessor) == Some(merge));
                (block.predecessors.len() > 1 && !entered_by_a_poll)
                    .then(|| block.phis.first().cloned().map(|phi| (merge, phi)))
                    .flatten()
            })
            .unwrap_or_else(|| panic!("a merge with a phi: {graph:#?}"));
        let float = (0..graph.values.len())
            .map(|index| ValueId(u32::try_from(index).expect("a value id fits a u32")))
            .find(|value| graph.is_float(*value))
            .expect("a Float64");
        // One register past every register the graph names, bound to the
        // `Float64` with its shadow on every way.
        let spare = named_registers(&graph);
        let register_count = spare + 1;
        let ways: Vec<Vec<Binding>> = phi
            .inputs
            .iter()
            .map(|input| {
                let mut bindings = vec![Binding::FRAME_WORD; register_count];
                bindings[usize::from(phi.register)] = Binding::clean(*input);
                bindings[spare] = Binding::clean(float);
                bindings
            })
            .collect();
        let incoming: Vec<Option<&[Binding]>> =
            ways.iter().map(|way| Some(way.as_slice())).collect();
        let joined = join(
            &graph,
            merge,
            &incoming,
            register_count,
            &super::super::liveness::LazyTops::of_block(
                &graph,
                merge,
                (false, false),
                &TopsCache::default(),
            ),
            graph.holds_float64(),
        );
        assert_eq!(
            joined[usize::from(phi.register)],
            Binding::clean(phi.value),
            "{graph:#?}"
        );
        assert_eq!(joined[spare], Binding::clean(float), "{graph:#?}");
    }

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
            stands_at: (ScopeId::ROOT, 0),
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
        head.program_counter = 1;
        head.phis.push(Phi {
            register: 1,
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

    /// The passes the representation choice repaired and tagged by before
    /// their walks were made to follow only what changed -- the repair's
    /// walk of every tracked and untracked register in every round, every
    /// use tagged as it walks, every fixed point of the bindings found
    /// afresh by the plain join -- the oracle the passes in use are held
    /// to (`the_passes_are_the_reference_passes_step_by_step`).
    mod reference {
        use std::collections::HashMap;

        use super::super::{
            BlocksAlone, Conversions, FrameNodes, Held, Planned, Reference, SegmentDominators,
            convert_entries_of, exit_at_end, keeps, new_value, place_block_values, place_values,
            reachable_blocks, register_number, remove_predecessor, remove_replaced_reads, step_at,
            word_for_blocks,
        };
        use crate::heap::Immediate;
        use crate::jit::optimizing::graph::{
            BlockId, End, Graph, Node, Place, Representation, ScopeId, ValueId,
        };
        use crate::jit::optimizing::liveness::{Binding, block_order};

        /// The bindings' fixed point as the plain join finds it.
        fn plain_entry_bindings(
            graph: &Graph,
            positions: &crate::jit::optimizing::liveness::Positions,
            register_count: usize,
            knowing: bool,
        ) -> Vec<Option<Vec<Binding>>> {
            crate::jit::optimizing::liveness::tests::reference::entry_bindings(
                graph,
                positions,
                register_count,
                knowing,
            )
        }

        /// Keeps every `Float64` bound to a register across each frame node that
        /// cannot write the register (`Node::Frame`'s `kept`), so that the code
        /// after the node reads the value rather than the frame word the node
        /// would have left: each such frame read is removed, its uses given the
        /// value -- or a phi made where ways that bring different `Float64`s
        /// meet, as Braun et al.'s construction places one only where a merge
        /// needs it -- and every frame node's `kept` decided afresh. Answers
        /// whether it replaced a read or made a phi, after which the
        /// representations are chosen again (`docs/design/execution.md`,
        /// "Numbers", decision 5).
        pub(super) fn repair_across_frames(graph: &mut Graph) -> bool {
            let register_count = crate::jit::optimizing::liveness::named_registers(graph);
            let order = block_order(graph);
            let count = graph.blocks.len();
            let mut entries: Vec<Option<Vec<Held>>> = vec![None; count];
            // What each way leaves its successor with, by the way's block and the
            // successor.
            let mut exits: HashMap<(usize, usize), Vec<Held>> = HashMap::new();
            // Each frame read whose register holds a `Float64`, and that one.
            let mut reads: HashMap<ValueId, Reference> = HashMap::new();
            let mut changed = true;
            while changed {
                changed = false;
                for block_id in &order {
                    let index = block_id.index();
                    let entry = entry_held(graph, index, &exits, register_count);
                    if entries[index].as_ref() != Some(&entry) {
                        entries[index] = Some(entry.clone());
                        changed = true;
                    }
                    for (successor, held) in
                        walk_held(graph, index, entry, &mut reads, &mut changed, None)
                    {
                        if exits.get(&(index, successor)) != Some(&held) {
                            exits.insert((index, successor), held);
                            changed = true;
                        }
                    }
                }
            }
            // The phis the merges need, each made once: of those the walks
            // took merges for, one whose ways bring one value, or itself, is
            // that value, until every phi left joins two (Braun et al.'s
            // `tryRemoveTrivialPhi`).
            let mut joined: Vec<(usize, u16)> = Vec::new();
            for (index, entry) in entries.iter().enumerate() {
                for (register, held) in entry.iter().flatten().enumerate() {
                    if *held == Held::Float(Reference::Phi(index, register_number(register))) {
                        joined.push((index, register_number(register)));
                    }
                }
            }
            let mut dropped: HashMap<Reference, Reference> = HashMap::new();
            let followed = |mut reference: Reference, dropped: &HashMap<Reference, Reference>| {
                while let Some(next) = dropped.get(&reference) {
                    reference = *next;
                }
                reference
            };
            let mut dropped_one = true;
            while dropped_one {
                dropped_one = false;
                for &(block, register) in &joined {
                    let phi = Reference::Phi(block, register);
                    if dropped.contains_key(&phi) {
                        continue;
                    }
                    let mut brought: Vec<Reference> = graph.blocks[block]
                        .predecessors
                        .iter()
                        .filter_map(|predecessor| {
                            match exits[&(predecessor.index(), block)][usize::from(register)] {
                                Held::Float(reference) => Some(followed(reference, &dropped)),
                                _ => None,
                            }
                        })
                        .filter(|reference| *reference != phi)
                        .collect();
                    brought.dedup();
                    if let [only] = brought[..] {
                        dropped.insert(phi, only);
                        dropped_one = true;
                    }
                }
            }
            let mut phis: HashMap<(usize, u16), ValueId> = HashMap::new();
            for (block, register) in joined {
                if !dropped.contains_key(&Reference::Phi(block, register)) {
                    let value = new_value(graph, Representation::Float64);
                    phis.insert((block, register), value);
                }
            }
            let resolve = |reference: Reference| match followed(reference, &dropped) {
                Reference::Value(value) => value,
                Reference::Phi(block, register) => phis[&(block, register)],
            };
            for (&(block, register), &value) in &phis {
                let inputs = graph.blocks[block]
                    .predecessors
                    .iter()
                    .map(|predecessor| {
                        let brought = exits
                            .get(&(predecessor.index(), block))
                            .expect("internal: every way into a reached block is walked");
                        match brought[usize::from(register)] {
                            Held::Float(reference) => resolve(reference),
                            held => {
                                unreachable!(
                                    "internal: a repair phi's input is a Float64, not {held:?}"
                                )
                            }
                        }
                    })
                    .collect();
                graph.blocks[block]
                    .phis
                    .push(crate::jit::optimizing::graph::Phi {
                        register,
                        value,
                        inputs,
                        arrives: None,
                    });
            }
            // Every frame node's `kept`.
            for block_id in &order {
                let index = block_id.index();
                let Some(entry) = entries[index].clone() else {
                    continue;
                };
                let mut kept = Vec::new();
                let mut unchanged = false;
                walk_held(
                    graph,
                    index,
                    entry,
                    &mut reads,
                    &mut unchanged,
                    Some(&mut kept),
                );
                debug_assert!(
                    !unchanged,
                    "internal: the repair's walks reached their fixed point"
                );
                for (position, registers) in kept {
                    if let Node::Frame { kept, .. } = &mut graph.blocks[index].nodes[position] {
                        *kept =
                            crate::jit::optimizing::graph::KeptRegisters::from_registers(registers);
                    }
                }
            }
            let replaced: HashMap<ValueId, ValueId> = reads
                .into_iter()
                .map(|(read, reference)| (read, resolve(reference)))
                .collect();
            if replaced.is_empty() && phis.is_empty() {
                return false;
            }
            let _ = remove_replaced_reads(graph, &replaced);
            place_values(graph);
            true
        }

        /// What each register holds at the top of the block at `index`, from
        /// what its ways in leave it: a phi's register its phi, if a `Float64`; a
        /// register its ways in bring one `Float64` in, that one; different
        /// `Float64`s, the repair's phi; anything else, or a register the frame
        /// needs no more there, `Held::Other`. The entry block's registers are
        /// their frame words.
        fn entry_held(
            graph: &Graph,
            index: usize,
            exits: &HashMap<(usize, usize), Vec<Held>>,
            register_count: usize,
        ) -> Vec<Held> {
            if index == 0 {
                return vec![Held::Other; register_count];
            }
            let block = &graph.blocks[index];
            let dead = graph.dead_at_top(BlockId::of_index(index));
            let mut entry = vec![Held::Unseen; register_count];
            for (register, held) in entry.iter_mut().enumerate() {
                let number = register_number(register);
                if dead.iter().any(|range| range.contains(&number)) {
                    *held = Held::Other;
                    continue;
                }
                if let Some(phi) = block.phis.iter().find(|phi| phi.register == number) {
                    *held = if graph.is_float(phi.value) {
                        Held::Float(Reference::Value(phi.value))
                    } else {
                        Held::Other
                    };
                    continue;
                }
                for predecessor in &block.predecessors {
                    let Some(brought) = exits.get(&(predecessor.index(), index)) else {
                        continue;
                    };
                    *held = match (*held, brought[register]) {
                        (Held::Unseen, brought) | (brought, Held::Unseen) => brought,
                        (Held::Float(first), Held::Float(second)) if first == second => {
                            Held::Float(first)
                        }
                        (Held::Float(_), Held::Float(_)) => {
                            Held::Float(Reference::Phi(index, number))
                        }
                        _ => Held::Other,
                    };
                }
            }
            entry
        }

        /// Walks the block at `index` from `held`, its top's, and answers what
        /// each way out leaves its successor with: each frame read whose register
        /// holds a `Float64` recorded in `reads` with that one, `changed` set
        /// when `reads` changes, and, given `kept`, the registers each frame node
        /// keeps, by the node's position.
        fn walk_held(
            graph: &Graph,
            index: usize,
            mut held: Vec<Held>,
            reads: &mut HashMap<ValueId, Reference>,
            changed: &mut bool,
            mut kept: Option<&mut Vec<(usize, Vec<u16>)>>,
        ) -> Vec<(usize, Vec<Held>)> {
            let block = &graph.blocks[index];
            let mut ways = Vec::new();
            let float_of = |value: ValueId, reads: &HashMap<ValueId, Reference>| {
                if let Some(reference) = reads.get(&value) {
                    return Held::Float(*reference);
                }
                if graph.is_float(value) {
                    Held::Float(Reference::Value(value))
                } else {
                    Held::Other
                }
            };
            for (position, node) in block.nodes.iter().enumerate() {
                if let Some(fallback) = node.fallback() {
                    ways.push((fallback.index(), held.clone()));
                }
                match node {
                    Node::FrameRead { register, value } => {
                        let slot = &mut held[usize::from(*register)];
                        match *slot {
                            Held::Float(reference) => {
                                if reads.insert(*value, reference) != Some(reference) {
                                    *changed = true;
                                }
                            }
                            _ => {
                                if reads.remove(value).is_some() {
                                    *changed = true;
                                }
                                *slot = Held::Other;
                            }
                        }
                    }
                    Node::Copy {
                        destination_register,
                        source,
                    } => {
                        held[usize::from(*destination_register)] = float_of(*source, reads);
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
                        held[usize::from(*destination_register)] = float_of(*value, reads);
                    }
                    Node::Frame { .. } => {
                        let mut registers = Vec::new();
                        for (register, slot) in held.iter_mut().enumerate() {
                            let number = register_number(register);
                            if matches!(slot, Held::Float(_)) && keeps(graph, node, number) {
                                registers.push(number);
                            } else {
                                *slot = Held::Other;
                            }
                        }
                        if let Some(kept) = kept.as_deref_mut() {
                            kept.push((position, registers));
                        }
                    }
                    Node::Overlay { ranges } => {
                        for range in ranges {
                            let end = usize::from(range.end).min(held.len());
                            for slot in held.iter_mut().take(end).skip(usize::from(range.start)) {
                                *slot = Held::Other;
                            }
                        }
                    }
                    _ => {}
                }
            }
            for successor in block.end.successors() {
                ways.push((successor.index(), held.clone()));
            }
            ways
        }

        /// Folds every reachable type-case whose receiver is a `Float64` to the
        /// arm a `Float`'s guard selects (`Graph::float_guard`), or to its
        /// fall-through where it has none, or to the trap it takes for any other
        /// receiver where it has neither; the ways into the arms left are dropped,
        /// and with them every way from a block no longer reached. Answers whether
        /// it folded any.
        pub(super) fn fold_float_type_cases(graph: &mut Graph) -> bool {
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
        /// its phis, each use reading the value the way brings, and each frame
        /// read past it of a register the way binds to a value its frame word
        /// does not hold reads that value instead
        /// (`forward_unwritten_frame_reads`). The values the removed blocks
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
            let renumber =
                |block: &mut BlockId| *block = BlockId::of_index(renumbered[block.index()]);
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
            // A `Float64` phi of a loop whose back edges went took its tagged
            // inputs from before the loop to the entry's conversion, which
            // `convert_loop_entries` makes only at a loop's head; and the repair
            // may have given its value to reads past a frame node that keeps it,
            // where a tagged word does not hold. So its ways in convert those
            // inputs now, as they would have into the loop, however many ways
            // there are -- a conditional's arms both may lead to the head -- each
            // trapping at the head's instruction as the entry's would. From the
            // last back, so that a split moves only heads already converted.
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
                remove_replaced_reads(graph, &joined_no_more);
            }
            place_values(graph);
            forward_unwritten_frame_reads(graph);
        }

        /// Gives each frame read of a register bound to a value its frame word
        /// does not hold the value instead, the read removed. A merge that a
        /// removal left one way in joins that way's binding rather than the frame
        /// word its ways disagreed on, so the write-back the way made on its way
        /// in is made no more, and a read the build placed after the merge would
        /// read the word the frame held before (`liveness::join`). A binding holds
        /// across no frame node that does not keep it, so the value lives where it
        /// is read.
        fn forward_unwritten_frame_reads(graph: &mut Graph) {
            loop {
                let order = block_order(graph);
                let positions =
                    crate::jit::optimizing::liveness::Positions::of_graph(graph, &order);
                let register_count = crate::jit::optimizing::liveness::named_registers(graph);
                let entries = plain_entry_bindings(graph, &positions, register_count, true);
                let mut replaced: HashMap<ValueId, ValueId> = HashMap::new();
                for block_id in &order {
                    let Some(mut bindings) = entries[block_id.index()].clone() else {
                        continue;
                    };
                    for node in &graph.block(*block_id).nodes {
                        if let Node::FrameRead { register, value } = node
                            && let Some(Binding {
                                value: Some(bound),
                                clean: false,
                                ..
                            }) = bindings.get(usize::from(*register))
                        {
                            replaced.insert(*value, *bound);
                            // The read is removed: the register stays bound to
                            // the value.
                            continue;
                        }
                        crate::jit::optimizing::liveness::bind(graph, &mut bindings, node);
                    }
                }
                if replaced.is_empty() {
                    return;
                }
                let _ = remove_replaced_reads(graph, &replaced);
                place_values(graph);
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
        pub(super) fn tag_float_uses(graph: &mut Graph) {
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
                frames: FrameNodes::of_graph(graph),
            };
            // What each block binds its registers to at its top, before this
            // pass, which binds a register only to a tagging of what it held or
            // back to the `Float64`.
            let register_count = crate::jit::optimizing::liveness::named_registers(graph);
            let entries = plain_entry_bindings(
                graph,
                &crate::jit::optimizing::liveness::Positions::of_graph(graph, &order),
                register_count,
                true,
            );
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
                    // A tagging made before is taken where no frame node or leaf
                    // call lies between it and the read (`FrameNodes`).
                    if let Some(&(before, value)) = here.get(&float)
                        && conversions.frames.free((index, before), (index, reading))
                    {
                        return value;
                    }
                    let read_in = conversions.segments.read_at(index, reading);
                    if let Some(list) = conversions.made.get(&float)
                        && let Some(&(_, _, _, value)) =
                            list.iter().rev().find(|(defining, before, segment, _)| {
                                *defining != index
                                    && conversions.segments.dominates(*segment, read_in)
                                    && conversions
                                        .frames
                                        .free((*defining, *before), (index, reading))
                            })
                    {
                        return value;
                    }
                    let definition = graph.values[float.index()];
                    let before = match definition.place {
                        Place::Node(defined) if definition.block == block_id => {
                            start.max(defined + 1)
                        }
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
                        .push((index, before, segment, value));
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
                let mut rebound: Vec<(usize, u16, ValueId, ValueId)> = Vec::new();
                // The phis' registers bound to a converted input where the way
                // leaves: the old node it goes before, the register, the tagging
                // and the `Float64`.
                let mut leaving: Vec<(usize, u16, ValueId, ValueId)> = Vec::new();
                for position in 0..=length {
                    for &(_, successor) in exits.iter().filter(|(leaving, _)| *leaving == position)
                    {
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
                        let inputs: Vec<(usize, u16, ValueId)> = entered
                            .phis
                            .iter()
                            .enumerate()
                            .filter(|(_, phi)| {
                                !graph.is_float(phi.value) && graph.is_float(phi.inputs[way])
                            })
                            .map(|(phi_index, phi)| (phi_index, phi.register, phi.inputs[way]))
                            .collect();
                        // What the block binds each register to where the way
                        // leaves.
                        let mut bindings = entries[index].clone().unwrap_or_else(|| {
                            vec![crate::jit::optimizing::liveness::Binding::STALE; register_count]
                        });
                        for node in &block.nodes[..position] {
                            crate::jit::optimizing::liveness::bind(graph, &mut bindings, node);
                        }
                        // The step whose instruction an exit on the way runs again.
                        let step = if position == length {
                            exit_at_end(graph, &block, Some(successor))
                        } else {
                            step_at(&block, position)
                        };
                        let alone = BlocksAlone::before(graph, graph.block(successor).stands_at);
                        for (phi_index, register, input) in inputs {
                            let for_blocks = alone
                                .scopes_reading(register)
                                .filter(|_| !conversions.constants.contains_key(&input));
                            let value = match for_blocks {
                                Some(noted) => {
                                    let definition = graph.values[input.index()];
                                    let before = match definition.place {
                                        Place::Node(defined) if definition.block == block_id => {
                                            step.0.max(defined + 1)
                                        }
                                        Place::Node(_) | Place::Phi(_) => step.0,
                                    };
                                    let value = new_value(graph, Representation::Tagged);
                                    let node = word_for_blocks(value, input, noted, step.1);
                                    planned.push(Planned { before, node });
                                    value
                                }
                                None => tagged(graph, &mut planned, input, position, step),
                            };
                            graph.blocks[successor.index()].phis[phi_index].inputs[way] = value;
                            // The register the phi joins goes into the merge bound
                            // to the input the phi takes, as the merge assumes.
                            if bindings
                                .get(usize::from(register))
                                .is_some_and(|binding| binding.value == Some(input))
                            {
                                leaving.push((position, register, value, input));
                            }
                        }
                    }
                    let Some(node) = nodes.get_mut(position) else {
                        break;
                    };
                    match node {
                        Node::FloatOperation { .. }
                        | Node::Copy { .. }
                        | Node::FloatToTagged { .. } => {}
                        Node::Frame { reads, .. } => {
                            for (register, value) in reads.iter_mut() {
                                if graph.is_float(*value) {
                                    let float = *value;
                                    let step = step_at(&block, position);
                                    *value = tagged(graph, &mut planned, *value, position, step);
                                    rebound.push((position, *register, *value, float));
                                }
                            }
                        }
                        other => {
                            for operand in other.uses_mut() {
                                if graph.is_float(*operand) {
                                    let step = step_at(&block, position);
                                    *operand =
                                        tagged(graph, &mut planned, *operand, position, step);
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
                    for &(_, register, value, _) in leaving.iter().filter(|each| each.0 == position)
                    {
                        laid.push(Node::Copy {
                            destination_register: register,
                            source: value,
                        });
                    }
                    if let Some(node) = nodes.get(position) {
                        for &(_, register, value, _) in
                            rebound.iter().filter(|each| each.0 == position)
                        {
                            laid.push(Node::Copy {
                                destination_register: register,
                                source: value,
                            });
                        }
                        laid.push(node.clone());
                        // A fallback's way leaves before the node; past it the
                        // register is bound to the `Float64` again.
                        for &(_, register, _, float) in
                            leaving.iter().filter(|each| each.0 == position)
                        {
                            laid.push(Node::Copy {
                                destination_register: register,
                                source: float,
                            });
                        }
                        // A register the node keeps goes on bound to the `Float64`
                        // itself, never its tagging: no word value lives across a
                        // frame node (`r[vm.machine.registers-held-between-frame-nodes]`).
                        if let Node::Frame { kept, .. } = node {
                            for &(_, register, _, float) in rebound
                                .iter()
                                .filter(|each| each.0 == position && kept.contains(&each.1))
                            {
                                laid.push(Node::Copy {
                                    destination_register: register,
                                    source: float,
                                });
                            }
                        }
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
                place_block_values(graph, index);
            }
        }

        /// Converts every `Float64` binding the frame must hold as a word where
        /// it leaves for it (`docs/design/execution.md`, "Numbers", decision 5): a
        /// register bound to a `Float64` at a frame node that does not keep it is
        /// bound to the value's tagging right before the node, which its
        /// write-back stores; and one that a way into a merge does not carry on
        /// -- no phi of the merge, nor one binding there, takes it, and the
        /// frame still needs it there -- is bound to the tagging at
        /// the end of the way's block, which the merge's write-back stores. Each
        /// conversion is placed at the start of the step its exit runs again, or
        /// past the value's definition. Repeated until no binding needs one: a
        /// conversion changes the bindings the merges join.
        pub(super) fn tag_write_backs(graph: &mut Graph) {
            const ROUNDS: usize = 8;
            for _ in 0..ROUNDS {
                let order = block_order(graph);
                let positions =
                    crate::jit::optimizing::liveness::Positions::of_graph(graph, &order);
                let register_count = crate::jit::optimizing::liveness::named_registers(graph);
                let entries = plain_entry_bindings(graph, &positions, register_count, true);
                let mut converted = false;
                for block_id in &order {
                    let index = block_id.index();
                    let Some(mut bindings) = entries[index].clone() else {
                        continue;
                    };
                    let block = graph.blocks[index].clone();
                    let length = block.nodes.len();
                    // Each insertion: the old node it goes before, then whether it
                    // is the binding, which goes after the conversions there.
                    let mut inserted: Vec<(usize, bool, Node)> = Vec::new();
                    let convert =
                        |graph: &mut Graph,
                         inserted: &mut Vec<(usize, bool, Node)>,
                         (register, float): (usize, ValueId),
                         (start, program_counter): (usize, u32),
                         bound_before: usize,
                         for_blocks: Option<Box<[ScopeId]>>| {
                            // A tagging of the value made earlier in the block, by
                            // this pass or `tag_float_uses`, dominates the binding:
                            // the binding takes it -- one past the last frame node or
                            // leaf call before it, which the tagging, bound to no
                            // register until the binding, may not live across
                            // (`FrameNodes`).
                            let since = block.nodes[..bound_before]
                                .iter()
                                .rposition(|node| {
                                    matches!(node, Node::Frame { .. }) || node.calls_leaf()
                                })
                                .map_or(0, |frame| frame + 1);
                            let earlier = block.nodes[since..bound_before]
                                .iter()
                                .chain(
                                    inserted
                                        .iter()
                                        .filter(|(before, binding, _)| {
                                            (since..=bound_before).contains(before) && !binding
                                        })
                                        .map(|(_, _, node)| node),
                                )
                                .find_map(|node| match node {
                                    Node::FloatToTagged { value, input, .. } if *input == float => {
                                        Some(*value)
                                    }
                                    _ => None,
                                });
                            if let Some(value) = earlier {
                                inserted.push((
                                    bound_before,
                                    true,
                                    Node::Copy {
                                        destination_register: register_number(register),
                                        source: value,
                                    },
                                ));
                                return;
                            }
                            let definition = graph.values[float.index()];
                            let before = match definition.place {
                                Place::Node(defined) if definition.block == *block_id => {
                                    start.max(defined + 1)
                                }
                                Place::Node(_) | Place::Phi(_) => start,
                            };
                            let value = new_value(graph, Representation::Tagged);
                            // A `Float` constant's tagged word is a constant too.
                            let node = match graph.defining_node(float) {
                                Some(Node::FloatConstant { bits, .. }) => Node::Constant {
                                    value,
                                    word: Immediate::small_float(f64::from_bits(*bits))
                                        .expect("internal: a Float constant is a SmallFloat64's")
                                        .bits(),
                                },
                                _ => match for_blocks {
                                    Some(noted) => {
                                        word_for_blocks(value, float, noted, program_counter)
                                    }
                                    None => Node::FloatToTagged {
                                        program_counter,
                                        value,
                                        input: float,
                                    },
                                },
                            };
                            inserted.push((before, false, node));
                            inserted.push((
                                bound_before,
                                true,
                                Node::Copy {
                                    destination_register: register_number(register),
                                    source: value,
                                },
                            ));
                        };
                    let dirty_float = |graph: &Graph, binding: &Binding| match binding {
                        Binding {
                            value: Some(value),
                            clean: false,
                            ..
                        } if graph.is_float(*value) => Some(*value),
                        _ => None,
                    };
                    for position in 0..=length {
                        let leaving: Vec<BlockId> = if position == length {
                            block.end.successors()
                        } else {
                            block.nodes[position]
                                .fallback()
                                .filter(|fallback| block.exit_position(*fallback) == Some(position))
                                .into_iter()
                                .collect()
                        };
                        for successor in leaving {
                            let phi_registers: Vec<u16> = graph
                                .block(successor)
                                .phis
                                .iter()
                                .map(|phi| phi.register)
                                .collect();
                            let Some(joined) = entries[successor.index()].as_ref() else {
                                continue;
                            };
                            for (register, binding) in bindings.iter().enumerate() {
                                let Some(float) = dirty_float(graph, binding) else {
                                    continue;
                                };
                                let carried = joined[register].value == Some(float)
                                    || joined[register] == Binding::STALE
                                    || phi_registers.contains(&register_number(register));
                                if carried {
                                    continue;
                                }
                                let step = if position == length {
                                    exit_at_end(graph, &block, Some(successor))
                                } else {
                                    step_at(&block, position)
                                };
                                let point = graph.block(successor).stands_at;
                                let for_blocks = BlocksAlone::before(graph, point)
                                    .scopes_reading(register_number(register));
                                convert(
                                    graph,
                                    &mut inserted,
                                    (register, float),
                                    step,
                                    position,
                                    for_blocks,
                                );
                                converted = true;
                            }
                        }
                        let Some(node) = block.nodes.get(position) else {
                            break;
                        };
                        if let Node::Frame {
                            scope,
                            program_counter,
                            kept,
                            ..
                        } = node
                        {
                            for (register, binding) in bindings.iter().enumerate() {
                                let Some(float) = dirty_float(graph, binding) else {
                                    continue;
                                };
                                if kept.contains(&register_number(register)) {
                                    continue;
                                }
                                let step = step_at(&block, position);
                                let for_blocks =
                                    BlocksAlone::before(graph, (*scope, *program_counter))
                                        .scopes_reading(register_number(register));
                                convert(
                                    graph,
                                    &mut inserted,
                                    (register, float),
                                    step,
                                    position,
                                    for_blocks,
                                );
                                converted = true;
                            }
                        }
                        crate::jit::optimizing::liveness::bind(graph, &mut bindings, node);
                    }
                    if inserted.is_empty() {
                        continue;
                    }
                    inserted.sort_by_key(|(before, binding, _)| (*before, *binding));
                    let mut laid = Vec::with_capacity(length + inserted.len());
                    let mut moved = vec![0; length + 1];
                    let mut pending = inserted.into_iter().peekable();
                    for (position, slot) in moved.iter_mut().enumerate() {
                        *slot = laid.len();
                        while let Some((_, _, node)) =
                            pending.next_if(|(before, _, _)| *before == position)
                        {
                            laid.push(node);
                        }
                        if let Some(node) = block.nodes.get(position) {
                            laid.push(node.clone());
                        }
                    }
                    let block = &mut graph.blocks[index];
                    for (start, _) in &mut block.step_starts {
                        *start = moved[*start];
                    }
                    block.nodes = laid;
                    place_block_values(graph, index);
                }
                if !converted {
                    return;
                }
            }
            panic!("internal: the write-backs' conversions reach their fixed point");
        }
    }

    /// Over every graph the inlining corpus's trees plan that holds a
    /// float, speculating and not, each pass the walks that follow only
    /// what changed made faster -- the fold with its forwarding of the
    /// frame reads, the repair across frame nodes, the tagging of the
    /// uses and of the write-backs -- leaves the graph its reference
    /// leaves (`reference`), from the same graph, step by step as
    /// `choose_representations` takes them: the repair's tracked
    /// registers and its walks again where a way in or a read changed,
    /// the tagging that passes over a block no tagged `Float64` reaches,
    /// and the join that joins the phis after the other registers. The
    /// phis are compared by register, the order the reference's map gave
    /// them in no part of what it decides.
    // spec: vm.machine.registers-held-between-frame-nodes
    // spec: vm.machine.float-shadow
    #[test]
    fn the_passes_are_the_reference_passes_step_by_step() {
        let normalized = |graph: &Graph| {
            let mut graph = graph.clone();
            for block in &mut graph.blocks {
                block.phis.sort_by_key(|phi| phi.register);
            }
            super::place_values(&mut graph);
            graph
        };
        // Folds, repairs, taggings of the uses and of the write-backs
        // compared, each that changed the graph.
        let mut changed = [0usize; 4];
        // The corpus, and the programs of this module's tests, which keep
        // floats across sends and restart their taggings; and a callee
        // that adds `SmallInteger`s and `Float`s, whose type-case the
        // copy inlined with `Float` operands folds.
        let mut trees = inlining_corpus();
        for (source, selector) in [
            (ACCUMULATOR, "run"),
            (SLOT_STARTED, "run"),
            (MIXED_MERGE, "pick:with:"),
            (TAGGED_BACK_EDGE, "run"),
            (PAIR, "pair:"),
            (RESTARTS, "bump:"),
            (RESTARTS, "store:"),
            (ACROSS_A_SEND, "accumulate:"),
            (ESCAPING, "capture:"),
            (
                indoc! {"
                    class Mixed = () (
                      add: augend to: addend = (
                        ^augend + addend
                      )
                      public run = (
                        | sum ::= 0.5. |
                        self add: 1 to: 2.
                        1 to: 10 do: [:index | sum:: self add: sum to: 0.25].
                        ^sum
                      )
                    )
                "},
                "run",
            ),
        ] {
            trees.push(tree_of_run(source, selector));
        }
        for tree in trees {
            for speculation in [Speculation::Traps, Speculation::None] {
                let plan = plan(&tree, speculation);
                let mut graph =
                    crate::jit::optimizing::build::build_inlined(&tree, &plan, speculation);
                super::represent_floats(&mut graph);
                if !graph.holds_float64() {
                    continue;
                }
                graph.place_step_starts();
                let tops = TopsCache::default();
                let mut relied_on = false;
                loop {
                    loop {
                        super::choose_phi_representations(&mut graph, speculation, relied_on);
                        let mut expected = graph.clone();
                        let expected_folded = reference::fold_float_type_cases(&mut expected);
                        let folded = super::fold_float_type_cases(&mut graph, &tops);
                        assert_eq!(folded, expected_folded, "{expected:#?}");
                        assert_eq!(normalized(&graph), normalized(&expected));
                        if !folded {
                            break;
                        }
                        relied_on = true;
                        changed[0] += 1;
                    }
                    let mut expected = graph.clone();
                    let expected_repaired = reference::repair_across_frames(&mut expected);
                    let repaired = super::repair_across_frames(&mut graph, &tops);
                    assert_eq!(repaired, expected_repaired, "{expected:#?}");
                    assert_eq!(normalized(&graph), normalized(&expected));
                    if !repaired {
                        break;
                    }
                    relied_on = true;
                    changed[1] += 1;
                }
                super::convert_loop_entries(&mut graph);
                super::place_values(&mut graph);
                let mut expected = graph.clone();
                reference::tag_float_uses(&mut expected);
                super::place_values(&mut expected);
                let before = graph.clone();
                let tagged = super::tag_float_uses(&mut graph, &tops);
                super::place_values(&mut graph);
                assert_eq!(normalized(&graph), normalized(&expected));
                changed[2] += usize::from(graph != before);
                let mut expected = graph.clone();
                reference::tag_write_backs(&mut expected);
                super::place_values(&mut expected);
                let before = graph.clone();
                super::tag_write_backs(&mut graph, &tops, tagged);
                super::place_values(&mut graph);
                assert_eq!(normalized(&graph), normalized(&expected));
                changed[3] += usize::from(graph != before);
            }
        }
        assert!(
            changed.iter().all(|count| *count > 0),
            "every pass changed a graph: {changed:?}"
        );
    }

    /// What the repair's fixed point spends on `tree`'s graph, built and
    /// its phis chosen: the blocks it orders, their deepest loop nesting
    /// and the walks and rounds the repair made, `None` for a graph that
    /// holds no `Float64`.
    fn repair_spent(tree: &SnapshotTree) -> Option<(usize, usize, super::RepairWalks)> {
        repair_spent_sharing(tree, None)
    }

    /// `repair_spent` with the registers `shared` says a block shares with
    /// the code, where it says any, in place of the ones the tree does.
    fn repair_spent_sharing(
        tree: &SnapshotTree,
        shared: Option<crate::bytecode::leftovers::SortedRanges>,
    ) -> Option<(usize, usize, super::RepairWalks)> {
        let plan = plan(tree, Speculation::Traps);
        let mut graph =
            crate::jit::optimizing::build::build_inlined(tree, &plan, Speculation::Traps);
        if let Some(shared) = shared {
            graph.shared = shared;
        }
        super::represent_floats(&mut graph);
        if !graph.holds_float64() {
            return None;
        }
        super::choose_phi_representations(&mut graph, Speculation::Traps, false);
        let blocks = super::block_order(&graph).len();
        let depth = loop_nesting_depth(&graph);
        let (_, spent) = super::repair_walking(&mut graph, &TopsCache::default());
        Some((blocks, depth, spent))
    }

    /// The most loops of `graph` any block lies in: each loop the blocks
    /// that reach one of its back edges -- a way to a block at or before
    /// its own in the block order -- without passing its head.
    fn loop_nesting_depth(graph: &Graph) -> usize {
        let order = super::block_order(graph);
        let mut position = vec![None; graph.blocks.len()];
        for (index, block) in order.iter().enumerate() {
            position[block.index()] = Some(index);
        }
        let successors = super::successors_of(graph);
        let mut nesting = vec![0_usize; graph.blocks.len()];
        for head in order.iter().map(|block| block.index()) {
            let latches: Vec<usize> = order
                .iter()
                .map(|block| block.index())
                .filter(|latch| {
                    successors[*latch].contains(&head) && position[*latch] >= position[head]
                })
                .collect();
            if latches.is_empty() {
                continue;
            }
            let mut inside = vec![false; graph.blocks.len()];
            inside[head] = true;
            let mut pending = latches;
            while let Some(block) = pending.pop() {
                if position[block].is_some() && !std::mem::replace(&mut inside[block], true) {
                    pending.extend(
                        graph.blocks[block]
                            .predecessors
                            .iter()
                            .map(|predecessor| predecessor.index()),
                    );
                }
            }
            for (block, inside) in inside.iter().enumerate() {
                if *inside {
                    nesting[block] += 1;
                }
            }
        }
        nesting.into_iter().max().unwrap_or(0)
    }

    /// The repair's fixed point walks a block again only where a way in
    /// or a read it copies changed: every block of a graph without a loop
    /// once, in one round, and a graph with loops in at most its loop
    /// nesting depth plus two rounds, each walking a block at most once,
    /// so that its cost grows with the graph and its nesting, never with
    /// the graph times its tracked registers or the changes they take.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_repair_walks_a_block_again_only_where_its_inputs_changed() {
        let mut acyclic = 0;
        for tree in inlining_corpus() {
            let Some((blocks, depth, spent)) = repair_spent(&tree) else {
                continue;
            };
            assert!(
                spent.walks <= spent.rounds * blocks,
                "{spent:?} over {blocks} blocks"
            );
            if depth == 0 {
                assert_eq!((spent.walks, spent.rounds), (blocks, 1));
                acyclic += 1;
            } else {
                assert!(
                    spent.rounds <= depth + 2,
                    "{spent:?} over {blocks} blocks nested {depth} deep"
                );
            }
        }
        assert!(acyclic > 0, "the corpus holds a float graph without a loop");
    }

    /// A `Float64` kept in a register before two nested loops, and a closure
    /// made in the inner loop, whose frame node keeps no register, since a
    /// block shares each: the inner loop's back edge brings the register's
    /// frame word to the inner loop's head in the second round, and the outer
    /// loop's back edge brings it to the outer loop's head in the third, whose
    /// body is walked again -- more rounds than a graph of single loops takes,
    /// and still within the nesting depth plus two. The shape a collection at
    /// every safepoint first gave the corpus.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn a_frame_node_in_an_inner_loop_reaches_the_outer_loop_s_head_a_round_later() {
        let tree = tree_of_run(
            indoc! {"
                class Nested = (
                  | kept |
                ) (
                  keep: aBlock = (
                    kept:: aBlock
                  )
                  public run = (
                    ^self nest: 3 from: 0.25
                  )
                  public nest: count from: start = (
                    | sum ::= start * 2.0. row ::= 0. column |
                    [row < count] whileTrue: [
                      column:: 0.
                      [column < count] whileTrue: [
                        self keep: [self].
                        column:: column + 1].
                      row:: row + 1].
                    ^sum + 1.0
                  )
                )
            "},
            "nest:from:",
        );
        let registers = u16::try_from(tree.root.register_count()).expect("few registers");
        let every = std::iter::once(0..registers).collect();
        let shared = crate::bytecode::leftovers::SortedRanges::from_ranges(every);
        let (blocks, depth, spent) =
            repair_spent_sharing(&tree, Some(shared)).expect("the graph holds a Float64");
        assert!(depth >= 2, "the loops nest {depth} deep");
        assert!(
            (3..=depth + 2).contains(&spent.rounds),
            "{spent:?} over {blocks} blocks nested {depth} deep"
        );
    }

    /// `FrameNodes::free`, which finds each block's ways in once and
    /// keeps the answer for a pair of blocks, answers as a walk of every
    /// way from scratch does over the corpus's float graphs, for every
    /// pair of a sample of their positions: the start, the middle and the
    /// end of every block at a step of a fifth of the graph's blocks,
    /// since the fresh walk is quadratic in the blocks for each pair.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_frame_nodes_between_two_points_are_found_as_a_fresh_walk_finds_them() {
        let fresh = |graph: &Graph,
                     successors: &[Vec<usize>],
                     (from_block, from_position): (usize, usize),
                     (to_block, to_position): (usize, usize)| {
            let frame_at = |block: usize, position: usize| {
                graph.blocks[block]
                    .nodes
                    .get(position)
                    .is_some_and(|node| matches!(node, Node::Frame { .. }) || node.calls_leaf())
            };
            let length = |block: usize| graph.blocks[block].nodes.len();
            if from_block == to_block && from_position <= to_position {
                return !(from_position..to_position)
                    .any(|position| frame_at(from_block, position));
            }
            if (from_position..length(from_block)).any(|position| frame_at(from_block, position))
                || (0..to_position).any(|position| frame_at(to_block, position))
            {
                return false;
            }
            let reach = |start: Vec<usize>, forward: bool| {
                let mut seen = vec![false; graph.blocks.len()];
                let mut stack = start;
                while let Some(block) = stack.pop() {
                    if !std::mem::replace(&mut seen[block], true) {
                        if forward {
                            stack.extend(&successors[block]);
                        } else {
                            stack.extend(
                                (0..successors.len())
                                    .filter(|candidate| successors[*candidate].contains(&block)),
                            );
                        }
                    }
                }
                seen
            };
            let forward = reach(successors[from_block].clone(), true);
            let backward = reach(
                (0..successors.len())
                    .filter(|candidate| successors[*candidate].contains(&to_block))
                    .collect(),
                false,
            );
            (0..graph.blocks.len()).all(|block| {
                !(forward[block] && backward[block])
                    || (0..length(block)).all(|position| !frame_at(block, position))
            })
        };
        let mut asked = 0;
        for tree in inlining_corpus() {
            let graph = represented(&tree);
            if !graph.holds_float64() {
                continue;
            }
            let mut frames = super::FrameNodes::of_graph(&graph);
            let successors = super::successors_of(&graph);
            // A sample of the graph's points -- a block's start, middle
            // and end, every few blocks -- which the fresh walk, quadratic
            // in the blocks, can answer in a test's time.
            let step = graph.blocks.len().div_ceil(5).max(1);
            let points: Vec<(usize, usize)> = (0..graph.blocks.len())
                .step_by(step)
                .flat_map(|block| {
                    let length = graph.blocks[block].nodes.len();
                    [(block, 0), (block, length / 2), (block, length)]
                })
                .collect();
            for from in &points {
                for until in &points {
                    // Asked twice, so that the kept answer is checked too.
                    let expected = fresh(&graph, &successors, *from, *until);
                    assert_eq!(
                        frames.free(*from, *until),
                        expected,
                        "{from:?} to {until:?}"
                    );
                    assert_eq!(
                        frames.free(*from, *until),
                        expected,
                        "{from:?} to {until:?}"
                    );
                    asked += 1;
                }
            }
        }
        assert!(asked > 0, "the corpus holds a float graph");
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
        use crate::jit::optimizing::liveness::{block_order, intervals_knowing};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};

        const KINDS: [Arrived; 4] = [
            Arrived::Any,
            Arrived::SmallInteger,
            Arrived::Float,
            Arrived::Boolean,
        ];
        let holds = |tree: &SnapshotTree| {
            let graph = represented(tree);
            let lives = intervals_knowing(&graph, &block_order(&graph));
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
        let arrivals = |head: u32, registers| LoopArrivals {
            head,
            reached: false,
            registers,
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
                        arrivals(*head, registers.collect())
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
                for kind in KINDS {
                    tree.root.arrivals = vec![arrivals(head, vec![(register, kind)])];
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
            stands_at: (ScopeId::ROOT, 0),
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
                    written: Some(3),
                    kept: crate::jit::optimizing::graph::KeptRegisters::default(),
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
            *graph.blocks[0].step_starts,
            [(0, 0), (1, 1), (4, 2), (7, 3)]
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
            arrives: None,
        }];
        join.stands_at = (crate::jit::optimizing::graph::ScopeId::ROOT, 3);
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
            register: 4,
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

    /// The frame nodes of `graph` that keep a register, with the block
    /// each lies in and its position there.
    fn keeping(graph: &Graph) -> Vec<(usize, usize, Vec<u16>)> {
        graph
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(index, block)| {
                block
                    .nodes
                    .iter()
                    .enumerate()
                    .filter_map(move |(position, node)| match node {
                        Node::Frame { kept, .. } if !kept.is_empty() => {
                            Some((index, position, kept.to_vec()))
                        }
                        _ => None,
                    })
            })
            .collect()
    }

    /// An accumulator's `Float64` computed before a `sin` send and read
    /// after it stays one value across the send: the send keeps its
    /// register, nothing after the send in its block reads the register's
    /// frame word, the addition takes the value itself, and the graph
    /// verifies.
    // spec: vm.machine.raw-area
    #[test]
    fn an_accumulator_across_a_send_stays_one_float64() {
        let graph = represented(&tree_of_run(ACROSS_A_SEND, "accumulate:"));
        let kept = keeping(&graph);
        assert!(!kept.is_empty(), "a send keeps a Float64: {graph:#?}");
        for (index, position, registers) in &kept {
            let after = &graph.blocks[*index].nodes[position + 1..];
            assert!(
                after.iter().all(|node| !matches!(
                    node,
                    Node::FrameRead { register, .. } if registers.contains(register)
                )),
                "{graph:#?}"
            );
        }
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

    /// No send keeps a register on or past its argument slots, which its
    /// callee writes, nor the one it writes.
    // spec: vm.machine.raw-area
    #[test]
    fn a_send_keeps_no_register_of_its_callee_s() {
        let graph = represented(&tree_of_run(ACROSS_A_SEND, "accumulate:"));
        for (_, node) in nodes(&graph) {
            let Node::Frame {
                instruction,
                written,
                kept,
                ..
            } = node
            else {
                continue;
            };
            if let Some((argument_base, _)) = instruction.argument_slots() {
                assert!(
                    kept.iter().all(|register| *register < argument_base),
                    "{graph:#?}"
                );
            }
            assert!(
                written.is_none_or(|written| !kept.contains(&written)),
                "{graph:#?}"
            );
        }
    }

    /// The frame node that keeps a register in `graph`, the first, where
    /// it lies.
    fn first_keeping(graph: &Graph) -> (usize, usize) {
        let (index, position, _) = keeping(graph)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("a send keeps a Float64: {graph:#?}"));
        (index, position)
    }

    /// The registers the frame node at `position` of block `index` keeps.
    fn kept_at(
        graph: &mut Graph,
        (index, position): (usize, usize),
    ) -> &mut crate::jit::optimizing::graph::KeptRegisters {
        match &mut graph.blocks[index].nodes[position] {
            Node::Frame { kept, .. } => kept,
            other => panic!("not a frame node: {other:?}"),
        }
    }

    /// A register a block shares with the code is read and written in its
    /// frame word by the block whenever a frame node's callee runs it, so
    /// the verifier refuses a frame node that keeps one.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_verifier_refuses_a_kept_register_a_block_shares() {
        let mut graph = represented(&tree_of_run(ACROSS_A_SEND, "accumulate:"));
        let node = first_keeping(&graph);
        let register = kept_at(&mut graph, node)
            .iter()
            .copied()
            .next()
            .expect("one");
        graph.shared = crate::bytecode::leftovers::SortedRanges::from_ranges(
            std::iter::once(register..register + 1).collect(),
        );
        assert!(
            matches!(verify(&graph), Err(VerifyError::KeptAmiss { .. })),
            "{:?}",
            verify(&graph)
        );
    }

    /// The verifier holds every kept register to the rule the
    /// representations pass kept it by (`keeps`): `x`'s at the making of
    /// a closure that names it is refused.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_verifier_refuses_a_register_the_node_cannot_keep() {
        let mut graph = represented(&tree_of_run(SHARING, "capture:"));
        let (index, _, frame, register) = tagged_before_a_frame(&graph);
        let kept = kept_at(&mut graph, (index, frame));
        *kept = crate::jit::optimizing::graph::KeptRegisters::from_registers(
            kept.iter().copied().chain([register]).collect(),
        );
        assert_eq!(
            verify(&graph),
            Err(VerifyError::KeptAmiss {
                register,
                block: BlockId::of_index(index),
            })
        );
    }

    /// A `Float64` lives across a frame node only in a register the node
    /// keeps: the verifier refuses the graph once the node keeps it no
    /// longer.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_verifier_refuses_a_float64_across_a_frame_node_that_keeps_it_not() {
        let mut graph = represented(&tree_of_run(ACROSS_A_SEND, "accumulate:"));
        let node = first_keeping(&graph);
        *kept_at(&mut graph, node) = crate::jit::optimizing::graph::KeptRegisters::default();
        assert!(
            matches!(verify(&graph), Err(VerifyError::AcrossFrame { .. })),
            "{:?}",
            verify(&graph)
        );
    }

    /// Where a register the frame node does not read is bound to a
    /// `Float64`'s tagging right before the node (`tag_write_backs`): the
    /// block, the binding's position, the node's and the register.
    fn tagged_before_a_frame(graph: &Graph) -> (usize, usize, usize, u16) {
        graph
            .blocks
            .iter()
            .enumerate()
            .find_map(|(index, block)| {
                block.nodes.iter().enumerate().find_map(|(position, node)| {
                    let Node::Copy {
                        destination_register,
                        source,
                    } = node
                    else {
                        return None;
                    };
                    if !matches!(
                        graph.defining_node(*source),
                        Some(Node::FloatToTagged { .. })
                    ) {
                        return None;
                    }
                    let frame = position
                        + 1
                        + block.nodes[position + 1..]
                            .iter()
                            .position(|node| !matches!(node, Node::Copy { .. }))?;
                    match &block.nodes[frame] {
                        Node::Frame { reads, .. }
                            if reads.iter().all(|(read, _)| read != destination_register) =>
                        {
                            Some((index, position, frame, *destination_register))
                        }
                        _ => None,
                    }
                })
            })
            .unwrap_or_else(|| panic!("`x` is tagged before the closure is made: {graph:#?}"))
    }

    /// The replay refuses a `Float64` binding a frame node neither keeps
    /// nor finds written back: with the binding of `x`'s tagging before the
    /// closure is made removed, and the tagging's store of its word into
    /// `x`'s register too, the register goes into the node bound to the
    /// raw double.
    #[cfg(ns_jit)]
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_replay_refuses_a_float64_left_unwritten_at_a_frame_node() {
        use crate::jit::macro_assembler::{Abi, Roles};
        use crate::jit::optimizing::allocate::allocate;
        use crate::jit::optimizing::liveness::{Positions, block_order, intervals_knowing};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};

        let mut graph = represented(&tree_of_run(SHARING, "capture:"));
        let (index, position, _, register) = tagged_before_a_frame(&graph);
        let Node::Copy { source, .. } = graph.blocks[index].nodes[position] else {
            unreachable!("the write-back is a copy")
        };
        graph.blocks[index].nodes.remove(position);
        super::place_values(&mut graph);
        assert_eq!(verify(&graph), Ok(()));
        let order = block_order(&graph);
        let lives = intervals_knowing(&graph, &order);
        let mut allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::Windows64));
        let positions = Positions::of_graph(&graph, &order);
        let tagging = graph.values[source.index()].place;
        let crate::jit::optimizing::graph::Place::Node(tagging) = tagging else {
            unreachable!("the tagging is a node")
        };
        let tagging = positions.node_use(graph.values[source.index()].block, tagging);
        allocation
            .taggings
            .get_mut(&tagging)
            .expect("the tagging is allocated")
            .stores
            .retain(|stored| *stored != register);
        let described = metadata(&graph, &allocation);
        assert!(
            matches!(
                verify_allocation(&graph, &allocation, &described, &lives),
                Err(VerifyError::FloatNotWrittenBack { .. } | VerifyError::NotWrittenBack { .. })
            ),
            "{:?}",
            verify_allocation(&graph, &allocation, &described, &lives)
        );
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

    /// The closure nodes of `graph`, with whether each keeps a register, and
    /// whether an operation after `x`'s product reads the product itself.
    fn closures_and_reuse(graph: &Graph) -> (Vec<bool>, bool) {
        let closures = nodes(graph)
            .filter_map(|(_, node)| match node {
                Node::Frame {
                    instruction: SnapshotInstruction::MakeClosure { .. },
                    kept,
                    ..
                } => Some(!kept.is_empty()),
                _ => None,
            })
            .collect();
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
        use crate::jit::optimizing::liveness::{block_order, intervals_knowing};
        use crate::jit::optimizing::metadata::{metadata, verify_allocation};

        let replayed_saying = |source: &str, said: (bool, bool)| {
            let mut graph = represented(&tree_of_run(source, "capture:"));
            let made = graph.makes_own_block();
            assert_eq!((graph.reifying, graph.retaining), made);
            (graph.reifying, graph.retaining) = said;
            let lives = intervals_knowing(&graph, &block_order(&graph));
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

    /// A register a block names by reference is kept across no frame node:
    /// `x + 1.0` adds what `x`'s frame word holds after the block was made
    /// and could run, read there, never the product bound before.
    // spec: vm.machine.raw-area
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn a_register_a_block_shares_keeps_its_frame_read() {
        let graph = represented(&tree_of_run(SHARING, "capture:"));
        assert_eq!(
            closures_and_reuse(&graph),
            (vec![false], false),
            "{graph:#?}"
        );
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
        let kept: Vec<usize> = nodes(&graph)
            .filter_map(|(_, node)| match node {
                Node::Frame {
                    instruction: SnapshotInstruction::MakeClosure { .. },
                    kept,
                    ..
                } => Some(kept.len()),
                _ => None,
            })
            .collect();
        assert_eq!(kept, vec![1], "`y` alone: {graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
    }

    /// A register no block names stays unboxed across the making of one, as
    /// in a method that makes none.
    // spec: vm.machine.raw-area
    #[test]
    fn a_register_no_block_names_is_kept_where_a_block_is_made() {
        let graph = represented(&tree_of_run(ESCAPING, "capture:"));
        assert!(graph.shared.is_empty());
        assert_eq!(closures_and_reuse(&graph), (vec![true], true), "{graph:#?}");
        assert_eq!(verify(&graph), Ok(()));
    }

    /// Of the phis the repair's walks took merges for, one `Float64` reaches
    /// some and two reach the others: a phi that joins one with itself, phis
    /// that join it with each other, and one behind them are that one; a phi
    /// that joins two is needed, as are phis in a cycle two come into, and
    /// what joins only a needed phi is that phi.
    // spec: vm.machine.repaired-float-has-one-name
    #[test]
    fn a_repair_phi_is_needed_where_two_floats_reach_it() {
        use super::{Reference, needed_references};
        let value = |index| Reference::Value(ValueId(index));
        let phi = |block| Reference::Phi(block, 7);
        let joined = std::collections::BTreeMap::from([
            // One `Float64` around a loop.
            ((1, 7), vec![value(0), phi(1)]),
            // Two phis that join each other, each entered with it.
            ((2, 7), vec![phi(1), phi(3)]),
            ((3, 7), vec![value(0), phi(2)]),
            ((4, 7), vec![phi(3), phi(2), phi(4)]),
            // Two in a cycle, one `Float64` coming into each.
            ((5, 7), vec![value(0), phi(6)]),
            ((6, 7), vec![value(1), phi(5)]),
            // Behind a needed one.
            ((8, 7), vec![phi(6), phi(9)]),
            ((9, 7), vec![phi(8), phi(9)]),
            ((10, 7), vec![phi(6), phi(5)]),
        ]);
        let needed = needed_references(&joined);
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

    /// Two variables share a `Float64` over a loop that assigns neither, and
    /// one of them turns in a later one: past the repair, no phi of the graph
    /// brings one `Float64` around under a second name.
    // spec: vm.machine.repaired-float-has-one-name
    #[test]
    fn the_repair_leaves_no_phi_of_one_float() {
        let tree = tree_of_run(
            indoc! {"
                class Shared = () (
                  public run = (
                    ^self share: 30
                  )
                  public share: rounds = (
                    | turning ::= 0.5. held ::= 'x'. digits ::= 0.
                      round ::= 1. column ::= 1. inner ::= 1. |
                    [round <= rounds] whileTrue: [
                      column:: 1.
                      inner:: 1.
                      [column <= 12] whileTrue: [
                        held:: turning.
                        [inner <= 7] whileTrue: [inner:: inner + 1].
                        column:: column + 1].
                      [column <= 18] whileTrue: [
                        turning:: (turning + 0.5) - 0.25.
                        digits:: digits + column printString size.
                        column:: column + 1].
                      round:: round + 1].
                    ^held
                  )
                )
            "},
            "share:",
        );
        let graph = represented(&tree);
        let mut floats = 0;
        for block in &graph.blocks {
            for phi in block.phis.iter().filter(|phi| graph.is_float(phi.value)) {
                floats += 1;
                let mut brought: Vec<ValueId> = (phi.inputs.iter().copied())
                    .filter(|input| *input != phi.value)
                    .collect();
                brought.dedup();
                assert!(brought.len() > 1, "{phi:?} is {brought:?}: {graph:#?}");
            }
        }
        assert!(floats > 0, "{graph:#?}");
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
            register: 3,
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
