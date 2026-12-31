//! What the registers of a frame hold where it stands in a graph
//! (`docs/design/execution.md`, "The graph splits where a block shares its
//! variables").
//!
//! The program counter alone does not say it. A graph that keeps the ways of a
//! scope apart comes by one instruction more than once: on one way a register
//! still holds a block the compile eliminated, on another the making of a second
//! block has dropped it; on one a block may still read a variable, on another
//! none was made. So the tables that go by the instruction (`ByCounter`) are
//! nobody's but this module's, and a frame is asked instead, which knows its way
//! and every scope it stands in (`FrameAt`). The builder binds by it, the
//! liveness keeps by it, the descriptions name by it and the replay checks by it.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use crate::bytecode::InlinedLifetime;
use crate::bytecode::leftovers::{self, SortedRanges};

use super::graph::{GraphScope, Split};
use super::places::StandingPlace;
use super::plan::{EliminatedId, ScopeId};
use super::snapshot::{DeadSets, Snapshot};

/// Which blocks naming its registers by reference a scope's activation has
/// made on the way to a block of the graph, for a scope whose ways the graph
/// keeps apart (`docs/design/execution.md`, "The graph splits where a block
/// shares its variables"). It only rises while the activation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) enum SharingState {
    /// None: no register is anyone's but the code's.
    #[default]
    Free,
    /// One the compile eliminated: the activation keeps what such a block
    /// names, and nobody but the code reads or writes it.
    Noted,
    /// One that was made: the registers blocks share lie in their own words.
    Open,
}

/// What the way to a block of the graph says of the frame there: the state of
/// each scope whose ways the graph keeps apart, of those the block stands in,
/// outermost first; and which registers it dropped an eliminated block in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct SharingWay {
    pub(crate) states: Vec<(ScopeId, SharingState)>,
    /// The physical registers, ascending, whose variable a making on some way
    /// to the block found needed no more, and that nothing has written since:
    /// they hold the word of a dropped one, whatever the plan found in them
    /// (`FrameAt::block_in`, `Flat::find_dropped`).
    dropped: Vec<u16>,
}

impl SharingWay {
    /// The state of `scope` on the way; `None` for one whose ways are not kept
    /// apart.
    pub(crate) fn state_of(&self, scope: ScopeId) -> Option<SharingState> {
        (self.states.iter())
            .find(|(id, _)| *id == scope)
            .map(|(_, state)| *state)
    }

    /// The way on which each scope is in the state `states` says, nothing dropped.
    pub(crate) fn in_states(states: Vec<(ScopeId, SharingState)>) -> SharingWay {
        SharingWay {
            states,
            dropped: Vec::new(),
        }
    }

    /// The way that dropped `dropped`, ascending, and is otherwise this one.
    pub(crate) fn having_dropped(&self, dropped: Vec<u16>) -> SharingWay {
        SharingWay {
            states: self.states.clone(),
            dropped,
        }
    }

    /// The physical registers the way dropped an eliminated block in, ascending.
    pub(crate) fn dropped(&self) -> &[u16] {
        &self.dropped
    }

    /// Whether `scope`, one of `scopes`, retains its registers on the way.
    /// `retaining` is `Graph::retaining`.
    pub(crate) fn retention(
        &self,
        (scopes, retaining): (&[GraphScope], bool),
        scope: ScopeId,
    ) -> Retention {
        match self.state_of(scope) {
            Some(SharingState::Free) => Retention::None,
            Some(state) => Retention::Made(state),
            None if run_decides_retention((scopes, retaining), scope) => Retention::ByRun,
            None => Retention::None,
        }
    }

    /// The registers of `shared` that lie in their own words on the way: all of
    /// them, but none where the body's own scope has made no block that names
    /// one.
    pub(crate) fn shared_of<'shared>(
        &self,
        shared: &'shared SortedRanges,
    ) -> &'shared SortedRanges {
        static NONE: SortedRanges = SortedRanges::none();
        match self.state_of(ScopeId::ROOT) {
            Some(SharingState::Free | SharingState::Noted) => &NONE,
            Some(SharingState::Open) | None => shared,
        }
    }
}

/// A way of a graph, by its number in `Graph::ways`: 0 the one that keeps no
/// scope apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub(crate) struct WayId(pub(crate) u32);

/// Whether the activation of a scope retains its registers for a block that
/// names them by reference, as the code knows it at a block of the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retention {
    /// It made none.
    None,
    /// The run decides it, and a word of the frame says it
    /// (`Node::NoteRetained`, `closures::make_closure`).
    ByRun,
    /// It made one, as the block's way says.
    Made(SharingState),
}

impl Retention {
    /// Whether code in which a scope retains its registers as `self` says goes
    /// on right in an activation that shares its own as `sharing` says: a
    /// description names what a block may still read where it retains them alone,
    /// and an activation without one would keep more than it has to.
    #[cfg(ns_jit)]
    pub(crate) fn takes(self, sharing: SharingState) -> bool {
        match self {
            Retention::None => sharing == SharingState::Free,
            Retention::ByRun => true,
            Retention::Made(most) => sharing != SharingState::Free && sharing <= most,
        }
    }

    /// Whether `self` is the way of exactly such an activation.
    #[cfg(ns_jit)]
    pub(crate) fn is_of(self, sharing: SharingState) -> bool {
        match self {
            Retention::Made(most) => sharing == most,
            Retention::None | Retention::ByRun => self.takes(sharing),
        }
    }
}

/// Of each block the plan eliminated, the registers it found it in before each of
/// a body's instructions, in the body's own numbering
/// (`plan::ScopePlan::eliminated_before`).
pub(crate) type EliminatedBefore = Vec<Vec<(u16, EliminatedId)>>;

/// What is known of a body's registers before each of its instructions, and in
/// the send it is, whichever way leads there.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ByCounter {
    /// Those its frame needs no more, in its own numbering (`Snapshot::dead`).
    dead: Arc<DeadSets>,
    /// Those the collector's pre-pass may drop in it (`Snapshot::nilled`).
    nilled: Option<Arc<DeadSets>>,
    /// The stretches of the body's inlined blocks' registers
    /// (`Snapshot::inlined_lifetimes`).
    inlined_lifetimes: Box<[InlinedLifetime]>,
    /// Those the plan found an eliminated block in, on every way that did not
    /// drop it since.
    eliminated_before: EliminatedBefore,
}

impl ByCounter {
    pub(crate) fn of_body(snapshot: &Snapshot, eliminated_before: EliminatedBefore) -> ByCounter {
        ByCounter {
            dead: Arc::clone(&snapshot.dead),
            nilled: snapshot.nilled.clone(),
            inlined_lifetimes: snapshot.inlined_lifetimes.clone(),
            eliminated_before,
        }
    }

    /// The registers that hold an eliminated block before some instruction on
    /// some way, in the body's own numbering, as often as they do.
    pub(crate) fn ever_holding_a_block(&self) -> impl Iterator<Item = u16> {
        (self.eliminated_before.iter().flatten()).map(|(register, _)| *register)
    }

    /// How many stretches the body's inlined blocks' registers have.
    pub(crate) fn stretch_count(&self) -> u64 {
        self.inlined_lifetimes.len() as u64
    }

    /// Whether a frame of the body needs more registers once it made a block
    /// that names them by reference.
    pub(crate) fn keeps_more_for_blocks(&self) -> bool {
        self.nilled.is_some()
    }

    /// Has `register` hold `block` before the instruction at `program_counter`.
    #[cfg(test)]
    pub(crate) fn name_block(&mut self, program_counter: u32, register: u16, block: EliminatedId) {
        self.eliminated_before[program_counter as usize].push((register, block));
    }
}

/// Whether the run of the code decides whether a frame of `scope` retains its
/// registers: where the scope notes a block the compile eliminated, and in the
/// body's own scope, where a `MakeClosure` the code runs makes one that names
/// registers (`retaining`, `Graph::retaining`). In any other scope a
/// `MakeClosure` leaves the copy; a frame marked elsewhere is refused at a loop's
/// head (`jit::switch_refusal`).
pub(crate) fn run_decides_retention(
    (scopes, retaining): (&[GraphScope], bool),
    scope: ScopeId,
) -> bool {
    let scope_of = &scopes[scope.0 as usize];
    scope_of.notes_retained()
        || retaining && scope == ScopeId::ROOT && scope_of.split != Split::Ways
}

/// A frame of a graph where it stands: on its way, at an instruction of a scope,
/// each scope it is inlined into in the send it is inlined at. What each register
/// holds there is asked of it. One of a graph that knows no scope answers that
/// none is dead and none holds a block.
#[derive(Clone, Copy)]
pub(crate) struct FrameAt<'graph> {
    scopes: &'graph [GraphScope],
    /// `Graph::retaining`.
    retaining: bool,
    way: &'graph SharingWay,
    place: StandingPlace,
    standing: Standing,
}

/// A scope a frame stands in, with the frame's way: `FrameAt::outward`.
#[derive(Clone, Copy)]
pub(crate) struct StandsIn<'graph> {
    pub(crate) scope: ScopeId,
    pub(crate) owner: &'graph GraphScope,
    pub(crate) program_counter: u32,
    standing: Standing,
    way: &'graph SharingWay,
}

impl<'graph> StandsIn<'graph> {
    /// Every register of the scope that holds an eliminated block there, in the
    /// scope's own numbering, and the block.
    fn blocks(self) -> impl Iterator<Item = (u16, EliminatedId)> + 'graph {
        let tables = &self.owner.by_counter;
        let planned = tables.eliminated_before.get(self.program_counter as usize);
        (planned.into_iter().flatten().copied()).filter(move |(register, _)| {
            let physical = self.owner.offset.saturating_add(*register);
            self.way.dropped.binary_search(&physical).is_err()
        })
    }

    /// The eliminated block the scope's `register` holds there, if it holds one.
    pub(crate) fn block_in(self, register: u16) -> Option<EliminatedId> {
        (self.blocks())
            .find(|(holder, _)| *holder == register)
            .map(|(_, block)| block)
    }
}

impl<'graph> FrameAt<'graph> {
    /// The frame of `scopes`, `retaining` being `Graph::retaining`, that stands at
    /// `place`, whose way is one of `ways`.
    pub(crate) fn new(
        (scopes, retaining): (&'graph [GraphScope], bool),
        ways: &'graph [SharingWay],
        place: StandingPlace,
        standing: Standing,
    ) -> FrameAt<'graph> {
        FrameAt {
            scopes,
            retaining,
            way: &ways[place.way().0 as usize],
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
                way: self.way,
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

    /// Whether the activation of `scope` retains its registers there.
    fn retention(self, scope: ScopeId) -> Retention {
        self.way.retention((self.scopes, self.retaining), scope)
    }

    /// The physical registers whose words hold nothing of a value any more for
    /// optimized code that goes on from there: those dead and those of the
    /// inlined blocks whose stretches have ended (`Asked::Lost`).
    pub(crate) fn lost(self) -> SortedRanges {
        self.registers(Asked::Lost)
    }

    /// The physical registers whose words the collector's pre-pass may drop:
    /// those nothing needs any more, the scope's own, and every register past the
    /// highest it names, where no frame lies -- what a callee inlined there left,
    /// past the sender's own; for each scope it is inlined into, that scope's own
    /// in the send it is inlined at, among the registers below the slots the send
    /// lays it on, the rest being the callee's; and the header words the exit
    /// writes of every inlined scope of the chain, which no instruction reads.
    ///
    /// An argument of an inlined scope is its sender's slot, one word, and so
    /// dead only where neither needs it. A register whose value a live
    /// eliminated block copied is not dead, whatever its home's instructions
    /// still read: the exit makes the closure from it, and a block that runs
    /// keeps every value it captured (`r[runtime.memory.variable-lifetime]`).
    pub(crate) fn nilled(self) -> SortedRanges {
        self.registers(Asked::Nilled)
    }

    /// The physical registers the frame needs no more where, of its scopes whose
    /// run decides it, `retaining` alone made a block naming its registers by
    /// reference, or none did (`Asked::Unneeded`).
    pub(crate) fn unneeded(self, retaining: Option<ScopeId>) -> SortedRanges {
        let retains =
            |id| retaining == Some(id) || matches!(self.retention(id), Retention::Made(_));
        self.registers(Asked::Unneeded { retains: &retains })
    }

    /// The physical registers no description names there: those the frame needs
    /// no more whichever of its scopes made a block naming registers by
    /// reference, where the run of the code decides it, and with those that did
    /// where the way does. The builder, the liveness and the descriptions ask
    /// this one function, so that a register has a value wherever a description
    /// names it, and a value lives no longer than something names or reads it
    /// (`r[runtime.memory.variable-lifetime]`).
    pub(crate) fn unnamed(self) -> SortedRanges {
        let mut unnamed = self.unneeded(None);
        for each in self.outward() {
            if self.retention(each.scope) == Retention::ByRun {
                unnamed = unnamed.within(&self.unneeded(Some(each.scope)));
            }
        }
        unnamed
    }

    fn registers(self, asked: Asked<'_>) -> SortedRanges {
        let chain: Vec<StandsIn<'_>> = self.outward().collect();
        if chain.is_empty() {
            return SortedRanges::default();
        }
        // The eliminated blocks found live, and what their homes keep for them:
        // each may hold another in a register it copied.
        let mut live: Vec<EliminatedId> = Vec::new();
        loop {
            let mut found = chain_registers_at(&chain, asked, &live);
            let known = live.len();
            for (each, dead) in chain.iter().zip(found.each()) {
                let held = (each.blocks())
                    .filter(|(register, _)| {
                        let physical = each.owner.offset.saturating_add(*register);
                        !leftovers::holds(dead, physical)
                    })
                    .map(|(_, block)| block);
                for block in each.owner.block.into_iter().chain(held) {
                    if !live.contains(&block) {
                        live.push(block);
                    }
                }
            }
            if live.len() > known {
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
            registers.push(chain[0].owner.top()..u16::MAX);
            registers.extend(chain.iter().flat_map(|each| each.owner.exit_words()));
            return SortedRanges::from_ranges(registers);
        }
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

/// Which registers `FrameAt::registers` answers.
#[derive(Clone, Copy)]
enum Asked<'asked> {
    /// Those of `ByCounter::dead`, and the registers of the inlined blocks
    /// whose stretches have ended, which `dead` leaves out since a stretch
    /// does not follow control flow
    /// (`r[vm.compiler.inlined-temporaries-fresh]`). A frame word `Nilled`
    /// holds beside these is one only a block reading the frame by reference
    /// may still read: the pre-pass keeps it where the frame made such a
    /// block, and where it drops it, nobody reads the word.
    Lost,
    /// Those the collector's pre-pass may drop, and so no fewer: in a frame
    /// that made no block naming its registers by reference, all it needs
    /// no more in that form, and the registers of the inlined blocks whose
    /// stretches have ended.
    Nilled,
    /// Those a frame needs no more where the scopes `retains` says, and no
    /// other, made a block naming its registers by reference, whichever
    /// blocks the compile eliminated: what a description lists the rest of,
    /// those a scope needs only if its run made one apart from every scope's.
    Unneeded {
        retains: &'asked dyn Fn(ScopeId) -> bool,
    },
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

/// Each scope of `chain`'s own registers `asked` asks for, in the physical
/// numbering, the eliminated blocks of `live` being live: its arguments
/// among them only where its sender needs them no more either. A scope's
/// are ascending and disjoint.
fn chain_registers_at(
    chain: &[StandsIn<'_>],
    asked: Asked<'_>,
    live: &[EliminatedId],
) -> ChainRegisters {
    let mut found = ChainRegisters {
        ranges: Vec::with_capacity(16),
        starts: Vec::with_capacity(chain.len()),
    };
    // From the outermost in, whose arguments no scope shares.
    for each in chain.iter().rev() {
        let (owner, program_counter) = (each.owner, each.program_counter);
        let tables = &owner.by_counter;
        let made = owner.makes.iter().filter(|made| live.contains(&made.block));
        let retains = made.clone().any(|made| made.retains);
        let sets = match (asked, &tables.nilled) {
            (Asked::Nilled, Some(nilled)) if !retains => nilled,
            (Asked::Unneeded { retains }, Some(nilled)) if !retains(each.scope) => nilled,
            _ => &tables.dead,
        };
        let mut own = Cow::Borrowed(match each.standing {
            Standing::Before => sets.before(program_counter),
            Standing::InSend => sets.in_send(program_counter),
        });
        if !tables.inlined_lifetimes.is_empty() {
            own = Cow::Owned(leftovers::with_ended_temporaries(
                own.into_owned(),
                &tables.inlined_lifetimes,
                program_counter,
            ));
        }
        let mut kept: Vec<u16> = made.flat_map(|made| made.copied.iter().copied()).collect();
        if !kept.is_empty() {
            kept.sort_unstable();
            own = Cow::Owned(leftovers::ranges_without(&own, &kept));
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

        use super::{Asked, ByCounter, SharingWay, Standing, StandsIn, chain_registers_at};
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
        let way = SharingWay::default();
        let stands_in = |scope: ScopeId, standing| StandsIn {
            scope,
            owner: &scopes[scope.0 as usize],
            program_counter: 0,
            standing,
            way: &way,
        };
        let found = chain_registers_at(
            &[
                stands_in(ScopeId(1), Standing::Before),
                stands_in(ScopeId::ROOT, Standing::InSend),
            ],
            Asked::Lost,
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
