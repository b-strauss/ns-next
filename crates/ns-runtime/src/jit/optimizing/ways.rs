//! What the registers of a frame hold where it stands in a graph
//! (`docs/design/execution.md`, "The graph splits where a block shares its
//! variables").
//!
//! The program counter alone does not say it. A frame inlined into others keeps
//! what they need, an eliminated block keeps what it captured and what it names,
//! and a graph that keeps the ways of the body apart comes by one instruction
//! more than once, on one way with registers a block shares, on another with
//! none. So the tables that go by the instruction (`ByCounter`) are nobody's but
//! this module's, and a frame is asked instead, which knows its way and every
//! scope it stands in (`FrameAt`). The builder binds by it, the liveness keeps
//! by it, the descriptions name by it and the replay checks by it.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use crate::bytecode::InlinedLifetime;
use crate::bytecode::leftovers::{self, SortedRanges};

use super::graph::GraphScope;
use super::places::StandingPlace;
use super::plan::{EliminatedId, ScopeId};
use super::snapshot::{DeadSets, Snapshot};

/// Whether the body's own frame shares registers with a block that names them by
/// reference (`docs/design/execution.md`, "The graph splits where a block shares
/// its variables"). It only rises while the activation runs, and only a block
/// that is made raises it: one the compile eliminated is read and written by the
/// code alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) enum SharingState {
    /// With none: no register is anyone's but the code's.
    #[default]
    Free,
    /// With one that was made: the registers blocks name lie in their own words.
    Open,
}

/// What the way to a block of the graph says of the body's own frame: its state,
/// or, where the graph does not keep the ways apart, nothing. No other scope has
/// one, since the code makes no block of an inlined scope that names its
/// registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct SharingWay(pub(crate) Option<SharingState>);

impl SharingWay {
    /// The registers of `shared` that lie in their own words on the way: all of
    /// them, but none where the body has made no block that names one.
    pub(crate) fn shared_of(self, shared: &SortedRanges) -> &SortedRanges {
        static NONE: SortedRanges = SortedRanges::none();
        match self.0 {
            Some(SharingState::Free) => &NONE,
            Some(SharingState::Open) | None => shared,
        }
    }

    /// Whether code on this way goes on right in an activation of `scope` that
    /// shares its registers as `sharing` says: one that shares none may go on in
    /// code that does, since what it has in them lies in their words all the
    /// same, but where the ways are kept apart it has a way of its own; and one
    /// that shares its own goes on in no code that keeps them in registers.
    /// `shares` is whether the graph's code shares any (`Graph::shared`).
    #[cfg(ns_jit)]
    pub(crate) fn takes(self, scope: ScopeId, sharing: SharingState, shares: bool) -> bool {
        match (self.0, sharing) {
            _ if scope != ScopeId::ROOT => sharing == SharingState::Free,
            (Some(state), _) => state == sharing,
            (None, SharingState::Free) => true,
            (None, SharingState::Open) => shares,
        }
    }
}

/// Of each block the plan eliminated, the registers it found it in before each of
/// a body's instructions, in the body's own numbering
/// (`plan::ScopePlan::eliminated_before`). Before an instruction the registers
/// ascend, each listed once.
pub(crate) type EliminatedBefore = Vec<Vec<(u16, EliminatedId)>>;

/// What is known of a body's registers before each of its instructions, and in
/// the send it is, whichever way leads there.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ByCounter {
    /// Those its frame needs no more, in its own numbering (`Snapshot::dead`).
    dead: Arc<DeadSets>,
    /// The stretches of the body's inlined blocks' registers
    /// (`Snapshot::inlined_lifetimes`).
    inlined_lifetimes: Box<[InlinedLifetime]>,
    /// Those the plan found an eliminated block in.
    eliminated_before: EliminatedBefore,
}

impl ByCounter {
    pub(crate) fn of_body(snapshot: &Snapshot, eliminated_before: EliminatedBefore) -> ByCounter {
        ByCounter {
            dead: Arc::clone(&snapshot.dead),
            inlined_lifetimes: snapshot.inlined_lifetimes.clone(),
            eliminated_before,
        }
    }

    /// The registers that hold an eliminated block before some instruction on
    /// some way, in the body's own numbering, as often as they do.
    pub(crate) fn ever_holding_a_block(&self) -> impl Iterator<Item = u16> {
        (self.eliminated_before.iter().flatten()).map(|(register, _)| *register)
    }

    /// The registers of the inlined blocks whose stretches have ended at
    /// `program_counter`.
    fn ended(&self, program_counter: u32) -> Vec<Range<u16>> {
        leftovers::with_ended_temporaries(Vec::new(), &self.inlined_lifetimes, program_counter)
    }

    /// How many stretches the body's inlined blocks' registers have.
    pub(crate) fn stretch_count(&self) -> u64 {
        self.inlined_lifetimes.len() as u64
    }

    /// Has `register` hold `block` before the instruction at `program_counter`.
    #[cfg(test)]
    pub(crate) fn name_block(&mut self, program_counter: u32, register: u16, block: EliminatedId) {
        let held = &mut self.eliminated_before[program_counter as usize];
        if let Err(index) = held.binary_search_by_key(&register, |(holder, _)| *holder) {
            held.insert(index, (register, block));
        }
    }
}

/// A frame of a graph where it stands: on its way, at an instruction of a scope,
/// each scope it is inlined into in the send it is inlined at. What each register
/// holds there is asked of it. One of a graph that knows no scope answers that
/// none is dead and none holds a block.
#[derive(Clone, Copy)]
pub(crate) struct FrameAt<'graph> {
    scopes: &'graph [GraphScope],
    place: StandingPlace,
    standing: Standing,
}

/// The eliminated blocks found live at a point (`FrameAt::unneeded`). One is kept
/// over a walk that asks at many points: a body of many blocks holds as many at
/// each of its steps, so none is looked for among the others, and the room is
/// taken once.
#[derive(Debug, Default)]
pub(crate) struct LiveBlocks {
    found: Vec<EliminatedId>,
    /// Whether the block of each number is among them.
    is_found: Vec<bool>,
    /// How many blocks were looked at to add those found.
    #[cfg(test)]
    pub(crate) looked_at: u64,
}

impl LiveBlocks {
    /// Begins another point, with none.
    fn clear(&mut self) {
        for block in self.found.drain(..) {
            self.is_found[block.0 as usize] = false;
        }
    }

    /// Adds `block`, once.
    fn add(&mut self, block: EliminatedId) {
        #[cfg(test)]
        {
            self.looked_at += 1;
        }
        let number = block.0 as usize;
        if number >= self.is_found.len() {
            self.is_found.resize(number + 1, false);
        }
        if !std::mem::replace(&mut self.is_found[number], true) {
            self.found.push(block);
        }
    }
}

/// A scope a frame stands in: `FrameAt::outward`.
#[derive(Clone, Copy)]
pub(crate) struct StandsIn<'graph> {
    pub(crate) scope: ScopeId,
    pub(crate) owner: &'graph GraphScope,
    pub(crate) program_counter: u32,
    standing: Standing,
}

#[cfg(test)]
thread_local! {
    /// How many registers that hold a block `StandsIn::block_in` has compared.
    pub(crate) static REGISTERS_COMPARED: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

impl<'graph> StandsIn<'graph> {
    /// Every register of the scope that holds an eliminated block there, in the
    /// scope's own numbering, and the block.
    fn blocks(self) -> impl Iterator<Item = (u16, EliminatedId)> + 'graph {
        let tables = &self.owner.by_counter;
        let planned = tables.eliminated_before.get(self.program_counter as usize);
        planned.into_iter().flatten().copied()
    }

    /// The eliminated block the scope's `register` holds there, if it holds one.
    pub(crate) fn block_in(self, register: u16) -> Option<EliminatedId> {
        let tables = &self.owner.by_counter;
        let held = (tables.eliminated_before).get(self.program_counter as usize)?;
        let found = held.binary_search_by_key(&register, |(holder, _)| {
            #[cfg(test)]
            REGISTERS_COMPARED.set(REGISTERS_COMPARED.get() + 1);
            *holder
        });
        found.ok().map(|index| held[index].1)
    }
}

impl<'graph> FrameAt<'graph> {
    /// The frame of `scopes` that stands at `place`.
    pub(crate) fn new(
        scopes: &'graph [GraphScope],
        place: StandingPlace,
        standing: Standing,
    ) -> FrameAt<'graph> {
        FrameAt {
            scopes,
            place,
            standing,
        }
    }

    /// Each scope the frame stands in, innermost first.
    pub(crate) fn outward(self) -> impl Iterator<Item = StandsIn<'graph>> {
        let there = move |scope: ScopeId, program_counter, standing| {
            (self.scopes.get(scope.0 as usize)).map(|owner| StandsIn {
                scope,
                owner,
                program_counter,
                standing,
            })
        };
        let innermost = there(
            self.place.scope(),
            self.place.program_counter(),
            self.standing,
        );
        std::iter::successors(innermost, move |inner| {
            let (sender, call) = inner.owner.parent?;
            there(sender, call, Standing::InSend)
        })
    }

    /// The eliminated block the physical `register` holds there, if it holds one.
    /// It is the innermost scope's that it can be: an inlined scope's arguments
    /// are its own as well as slots of its sender.
    pub(crate) fn block_in(self, register: u16) -> Option<EliminatedId> {
        let within = self.outward().find(|each| register >= each.owner.offset)?;
        within.block_in(register - within.owner.offset)
    }

    /// The physical registers the frame needs no more there: those no
    /// instruction needs any more, the scope's own, and every register past the
    /// highest it names, where no frame lies -- what a callee inlined there left,
    /// past the sender's own; for each scope it is inlined into, that scope's own
    /// in the send it is inlined at, among the registers below the slots the send
    /// lays it on, the rest being the callee's; and the header words the exit
    /// writes of every inlined scope of the chain, which no instruction reads.
    ///
    /// An argument of an inlined scope is its sender's slot, one word, and so
    /// dead only where neither needs it. A register a live eliminated block
    /// names is not dead, whatever its home's instructions still read, and of the
    /// registers past the highest neither are those bound to what one captured
    /// (`graph::CapturedValue`): the exit makes the closure from them, and a block
    /// that runs keeps every value it captured
    /// (`r[runtime.memory.variable-lifetime]`). What a block that was made names
    /// is the block's (`FrameAt::shared`).
    ///
    /// The builder, the liveness, the collector's pre-pass and the descriptions
    /// ask this one function, so that a register has a value wherever a
    /// description names it, and a value lives no longer than something names or
    /// reads it. `live` is the caller's, over all the points it asks at.
    pub(crate) fn unneeded(self, live: &mut LiveBlocks) -> SortedRanges {
        let chain: Vec<StandsIn<'_>> = self.outward().collect();
        if chain.is_empty() {
            return SortedRanges::default();
        }
        // The eliminated blocks found live, and what their homes keep for them:
        // each may have captured another.
        live.clear();
        loop {
            let mut found = chain_registers_at(&chain, &live.found);
            let known = live.found.len();
            for (each, dead) in chain.iter().zip(found.each()) {
                let held = (each.blocks())
                    .filter(|(register, _)| {
                        let physical = each.owner.offset.saturating_add(*register);
                        !leftovers::holds(dead, physical)
                    })
                    .map(|(_, block)| block);
                for block in each.owner.block.into_iter().chain(held) {
                    live.add(block);
                }
            }
            let mut captured: Vec<u16> = Vec::new();
            let mut next = 0;
            while let Some(block) = live.found.get(next).copied() {
                next += 1;
                for made in chain.iter().filter_map(|each| each.owner.made(block)) {
                    captured.extend(made.captured.iter().map(|captured| captured.register));
                    for block in made.captured.iter().filter_map(|captured| captured.block) {
                        live.add(block);
                    }
                }
            }
            if live.found.len() > known {
                continue;
            }
            // Each scope's below the slots the next one in lies on.
            let mut limit = u16::MAX;
            for (index, each) in chain.iter().enumerate() {
                for range in found.of_mut(index) {
                    range.end = range.end.min(limit);
                }
                limit = each.owner.offset;
            }
            let mut registers = found.ranges;
            captured.sort_unstable();
            captured.dedup();
            let past_every_scope = chain[0].owner.top()..u16::MAX;
            registers.extend(leftovers::ranges_without(&[past_every_scope], &captured));
            registers.extend(chain.iter().flat_map(|each| each.owner.exit_words()));
            return SortedRanges::from_ranges(registers);
        }
    }

    /// Of `shared`, the registers blocks share with the code (`Graph::shared`),
    /// those that only a block the frame made may still read there: the frame
    /// needs them no more itself (`unneeded` is what `FrameAt::unneeded`
    /// answered), and no stretch of an inlined block's temporary has ended in
    /// one. Whether such a block is left is not known to the code, and so a
    /// description lists them apart from what the frame needs
    /// (`r[vm.heap.shared-registers-traced-through-closures]`).
    pub(crate) fn shared(self, shared: &SortedRanges, unneeded: &SortedRanges) -> SortedRanges {
        let named = self.place.way().shared_of(shared);
        let root = self.outward().last().filter(|_| !named.is_empty());
        let Some(root) = root else {
            return SortedRanges::default();
        };
        let ended = root.owner.by_counter.ended(root.program_counter);
        let unneeded = named.within(unneeded);
        SortedRanges::from_ranges(leftovers::ranges_beside(&unneeded, ended))
    }
}

/// How a frame stands at an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// It runs the instruction next, or again.
    Before,
    /// The callee of the instruction runs and will deliver to it.
    InSend,
}

/// What `chain_registers_at` found, in one allocation, since a compile asks
/// at every step and every point.
struct ChainRegisters {
    /// Each scope's registers, the outermost's first.
    ranges: Vec<Range<u16>>,
    /// Where each scope's begin, the outermost's first.
    starts: Vec<usize>,
}

impl ChainRegisters {
    /// Where those of the scope at `index` of the chain, innermost first,
    /// lie.
    fn span(&self, index: usize) -> Range<usize> {
        let position = self.starts.len() - 1 - index;
        let end = self.starts.get(position + 1);
        self.starts[position]..end.copied().unwrap_or(self.ranges.len())
    }

    /// Each scope's, in the chain's order.
    fn each(&self) -> impl Iterator<Item = &[Range<u16>]> {
        (0..self.starts.len()).map(|index| &self.ranges[self.span(index)])
    }

    fn of_mut(&mut self, index: usize) -> &mut [Range<u16>] {
        let span = self.span(index);
        &mut self.ranges[span]
    }
}

/// Each scope of `chain`'s own registers it needs no more, in the physical
/// numbering, the eliminated blocks of `live` being live: its arguments
/// among them only where its sender needs them no more either. A scope's
/// are ascending and disjoint.
fn chain_registers_at(chain: &[StandsIn<'_>], live: &[EliminatedId]) -> ChainRegisters {
    let mut found = ChainRegisters {
        ranges: Vec::with_capacity(16),
        starts: Vec::with_capacity(chain.len()),
    };
    // From the outermost in, whose arguments no scope shares.
    for each in chain.iter().rev() {
        let (owner, program_counter) = (each.owner, each.program_counter);
        let tables = &owner.by_counter;
        let mut own = Cow::Borrowed(match each.standing {
            Standing::Before => tables.dead.before(program_counter),
            Standing::InSend => tables.dead.in_send(program_counter),
        });
        let made = live.iter().filter_map(|block| owner.made(*block));
        let named: Vec<Range<u16>> = (made.flat_map(|made| made.named.iter())).cloned().collect();
        if !named.is_empty() {
            let named = SortedRanges::from_ranges(named);
            own = Cow::Owned(leftovers::ranges_beside(&own, named.iter().cloned()));
        }
        // A stretch that has ended takes its register from a block that names
        // it, as it does in the interpreter's frame.
        if !tables.inlined_lifetimes.is_empty() {
            own = Cow::Owned(leftovers::with_ended_temporaries(
                own.into_owned(),
                &tables.inlined_lifetimes,
                program_counter,
            ));
        }
        let own = own.iter().map(|range| {
            range.start.saturating_add(owner.offset)..range.end.saturating_add(owner.offset)
        });
        let shared_end = owner.offset.saturating_add(owner.argument_count);
        let start = found.ranges.len();
        match found.starts.last().map(|sender| *sender..start) {
            None => found.ranges.extend(own),
            Some(sender) => {
                for range in own {
                    let shared = range.start..range.end.min(shared_end);
                    // The sender's that meet it alone, both ascending and
                    // disjoint: a crafted sender has thousands beside them.
                    let from = found.ranges[sender.clone()]
                        .partition_point(|other| other.end <= shared.start);
                    for position in sender.start + from..sender.end {
                        let other = found.ranges[position].clone();
                        if other.start >= shared.end {
                            break;
                        }
                        let both = shared.start.max(other.start)..shared.end.min(other.end);
                        if !both.is_empty() {
                            found.ranges.push(both);
                        }
                    }
                    let unshared = range.start.max(shared_end)..range.end;
                    if !unshared.is_empty() {
                        found.ranges.push(unshared);
                    }
                }
            }
        }
        found.starts.push(start);
    }
    found
}

#[cfg(test)]
mod tests {
    /// The arguments of an inlined callee are its sender's slots, dead only
    /// where neither needs them: what both say is joined within the ranges
    /// they hold, never their product, however many each has.
    // spec: image.untrusted
    #[test]
    fn a_callee_s_dead_arguments_are_joined_within_what_both_hold() {
        use std::sync::Arc;

        use super::{ByCounter, Standing, StandsIn, chain_registers_at};
        use crate::jit::optimizing::graph::{GraphScope, ScopeId};
        use crate::jit::optimizing::snapshot::DeadSets;

        /// One dead register in two below this in the sender, and in the
        /// callee one in two of its arguments, which lie on the upper half.
        const REGISTERS: u16 = 2_000;
        let striped = |until: u16| (0..until).step_by(2).map(|index| index..index + 1);
        let scope = |parent, offset, argument_count, dead: Vec<_>| GraphScope {
            parent,
            offset,
            argument_count,
            by_counter: ByCounter {
                dead: Arc::new(DeadSets::of_each(&[dead])),
                ..ByCounter::default()
            },
            ..GraphScope::alone(REGISTERS)
        };
        let half = REGISTERS / 2;
        let scopes = [
            scope(None, 0, 0, striped(REGISTERS).collect()),
            scope(
                Some((ScopeId::ROOT, 0)),
                half,
                half,
                striped(half).collect(),
            ),
        ];
        let stands_in = |scope: ScopeId, standing| StandsIn {
            scope,
            owner: &scopes[scope.0 as usize],
            program_counter: 0,
            standing,
        };
        let found = chain_registers_at(
            &[
                stands_in(ScopeId(1), Standing::Before),
                stands_in(ScopeId::ROOT, Standing::InSend),
            ],
            &[],
        );
        let shared: Vec<_> = striped(REGISTERS)
            .filter(|range| range.start >= half)
            .collect();
        let of_callee = found.each().next().expect("the callee's");
        assert_eq!(of_callee, shared, "both have them dead");
        // The sender's lie beside them, and a `Vec` doubles its room.
        assert!(
            found.ranges.capacity() <= usize::from(4 * REGISTERS),
            "room for {} ranges",
            found.ranges.capacity()
        );
    }
}
