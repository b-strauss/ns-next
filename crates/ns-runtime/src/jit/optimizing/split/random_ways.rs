//! Ways parted and brought together at random in the compiles of a test, so that
//! what comes after the split meets merges, loops and edges a program would need
//! the right shape for.
//!
//! No rule of the split is bent for it: some stretches of the code are given out
//! for the bodies of callees inlined there, which make blocks naming their
//! registers by reference, and the split lays out what it does for such callees
//! (`Runs::split`). So a stretch is what an inlined callee's code is: runs with
//! one way in, which begins the activation, no part of a loop without the rest
//! of it unless it lies in one turn, and the callees inlined there with all of
//! their code. What gives out a making is a step that falls through. Afterwards
//! the ways forget the stretches: the copies stay, each the same code, on a way
//! that says of the real scopes what it says without them.

use super::{Decided, Loops, Run, Runs, Split};
use crate::jit::optimizing::graph::{ScopeId, SharingState, SharingWay, WayId};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};

/// How many steps more than its limit a split may lay out for stretches.
const ROOM: u64 = 1_500;

/// How many stretches a compile has at most, and how many runs one has.
const STRETCHES: usize = 6;
const LONGEST: usize = 60;

thread_local! {
    /// What the next compile's stretches are drawn from, if any are.
    static DRAWN_FROM: Cell<Option<u64>> = const { Cell::new(None) };
    /// How many compiles laid something out for a stretch.
    static ALTERED: Cell<usize> = const { Cell::new(0) };
}

/// While it lives, every compile of this thread that splits up to any limit but 0
/// has stretches drawn from the seed it was made with.
pub(crate) struct RandomWays(Option<u64>);

impl RandomWays {
    pub(crate) fn new(seed: u64) -> RandomWays {
        ALTERED.set(0);
        RandomWays(DRAWN_FROM.replace(Some(seed)))
    }

    /// How many compiles laid something out for a stretch since it was made.
    pub(crate) fn altered(&self) -> usize {
        ALTERED.get()
    }
}

impl Drop for RandomWays {
    fn drop(&mut self) {
        DRAWN_FROM.set(self.0);
    }
}

/// What one compile's stretches are drawn from.
pub(in crate::jit::optimizing) struct Drawn(u64);

/// The scopes with the stretches among them: what each was before, `None` for a
/// stretch.
pub(in crate::jit::optimizing) struct Stretches {
    was: Vec<Option<ScopeId>>,
}

/// The next compile's, where a test asks for them.
pub(in crate::jit::optimizing) fn drawn() -> Option<Drawn> {
    let mut drawn = Drawn(DRAWN_FROM.get()?);
    DRAWN_FROM.set(Some(drawn.next()));
    drawn.next();
    Some(drawn)
}

impl Drawn {
    /// `splitmix64`'s next number.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn roll(&mut self, sides: usize) -> usize {
        usize::try_from(self.next() % sides as u64).expect("below its sides")
    }

    /// Whether each of `count` steps ends its run though nothing follows from it:
    /// a making may be given out at any.
    pub(in crate::jit::optimizing) fn ends(&mut self, count: usize) -> Vec<bool> {
        (0..count).map(|_| self.roll(6) == 0).collect()
    }

    /// `runs` with stretches of them given out for inlined callees.
    pub(in crate::jit::optimizing) fn with_stretches(
        &mut self,
        mut runs: Runs,
    ) -> (Runs, Stretches) {
        let mut stretches = Stretches {
            was: (0..runs.senders.len())
                .map(|scope| Some(scope_id(scope)))
                .collect(),
        };
        let Some(loops) = Loops::find(&runs.runs) else {
            return (runs, stretches);
        };
        for _ in 0..=self.roll(STRETCHES) {
            let entry = self.roll(runs.runs.len());
            if let Some(stretch) = self.stretch(&runs, &loops, entry) {
                self.give_out(&mut runs, &mut stretches, entry, &stretch);
            }
        }
        (runs, stretches)
    }

    /// The runs of a stretch that begins at `entry`; `None` where none can.
    fn stretch(&mut self, runs: &Runs, loops: &Loops, entry: usize) -> Option<BTreeSet<usize>> {
        let scope = runs.runs[entry].scope;
        let is_own = |run: usize| {
            let arrives = runs.arrivals.iter().any(|(head, _)| *head == run);
            let known = &runs.runs[run];
            known.scope == scope && !known.enters && known.raises.is_none() && !arrives
        };
        let may_be_a_callees = |grown: &BTreeSet<usize>| {
            let within = |run: &usize| runs.stands_in(runs.runs[*run].scope, scope);
            (grown.iter())
                .all(|run| within(run) && (runs.runs[*run].scope != scope || is_own(*run)))
        };
        if entry == 0 || !loops.reachable[entry] || loops.headed[entry].is_some() || !is_own(entry)
        {
            return None;
        }
        let mut stretch =
            grown_by(runs, loops, &BTreeSet::new(), scope, entry).filter(may_be_a_callees)?;
        let most = 1 + self.roll(LONGEST);
        while stretch.len() < most {
            let reached: BTreeSet<usize> = (stretch.iter())
                .flat_map(|run| &runs.runs[*run].successors)
                .copied()
                .filter(|run| !stretch.contains(run))
                .collect();
            let mut grown: Vec<BTreeSet<usize>> = (reached.into_iter())
                .filter_map(|run| grown_by(runs, loops, &stretch, scope, run))
                .filter(may_be_a_callees)
                .collect();
            if grown.is_empty() {
                break;
            }
            let taken = self.roll(grown.len());
            stretch.extend(grown.swap_remove(taken));
        }
        Some(stretch)
    }

    /// Gives out `stretch`, which begins at `entry`, for a callee of the scope it
    /// lies in, with a making or more, where it has a step that could be one.
    fn give_out(
        &mut self,
        runs: &mut Runs,
        stretches: &mut Stretches,
        entry: usize,
        stretch: &BTreeSet<usize>,
    ) {
        let scope = runs.runs[entry].scope;
        let mut makings: Vec<usize> = (stretch.iter().copied())
            .filter(|run| {
                let known = &runs.runs[*run];
                known.scope == scope && !known.cases && known.successors == [run + 1]
            })
            .collect();
        if makings.is_empty() {
            return;
        }
        // The callee's number follows its sender's, and so those of what is
        // inlined into it.
        let number = scope.0 as usize + 1;
        let moved = |id: ScopeId| {
            if id.0 as usize >= number {
                ScopeId(id.0 + 1)
            } else {
                id
            }
        };
        let callees: BTreeSet<ScopeId> = stretch
            .iter()
            .map(|run| moved(runs.runs[*run].scope))
            .collect();
        for run in &mut runs.runs {
            run.scope = moved(run.scope);
        }
        for sender in runs.senders.iter_mut().flatten() {
            *sender = moved(*sender);
        }
        runs.senders.insert(number, Some(scope));
        stretches.was.insert(number, None);
        let callee = scope_id(number);
        for inlined in callees.into_iter().filter(|inlined| *inlined != scope) {
            let sender = &mut runs.senders[inlined.0 as usize];
            if *sender == Some(scope) {
                *sender = Some(callee);
            }
        }
        for run in stretch {
            if runs.runs[*run].scope == scope {
                runs.runs[*run].scope = callee;
            }
        }
        runs.runs[entry].enters = true;
        for _ in 0..=self.roll(3) {
            if makings.is_empty() {
                break;
            }
            let run = makings.swap_remove(self.roll(makings.len()));
            let state = [SharingState::Noted, SharingState::Open][self.roll(2)];
            runs.runs[run].raises = Some(state);
        }
    }
}

/// How many steps a split with stretches lays out at most, for a limit of
/// `limit`: none at 0, as without them.
pub(in crate::jit::optimizing) fn limit_with_stretches(limit: u64) -> u64 {
    if limit == 0 { 0 } else { limit + ROOM }
}

impl Stretches {
    /// `decided` as it is of the scopes there are.
    pub(in crate::jit::optimizing) fn forgotten(&self, mut decided: Decided) -> Decided {
        let was = |scope: ScopeId| self.was[scope.0 as usize];
        if decided.layout.is_some()
            && (decided.scopes.iter())
                .any(|(scope, split)| was(*scope).is_none() && *split == Split::Ways)
        {
            ALTERED.set(ALTERED.get() + 1);
        }
        decided.scopes = (decided.scopes.into_iter())
            .filter_map(|(scope, split)| Some((was(scope)?, split)))
            .collect();
        if let Some(layout) = &mut decided.layout {
            let mut ways: Vec<SharingWay> = Vec::new();
            let mut numbers: HashMap<SharingWay, WayId> = HashMap::new();
            let of_scopes: Vec<WayId> = (layout.ways.iter())
                .map(|way| {
                    let states = way.states.iter();
                    let way = SharingWay {
                        states: states
                            .filter_map(|(scope, state)| Some((was(*scope)?, *state)))
                            .collect(),
                        ..way.clone()
                    };
                    *numbers.entry(way).or_insert_with_key(|way| {
                        ways.push(way.clone());
                        WayId(u32::try_from(ways.len() - 1).expect("few ways"))
                    })
                })
                .collect();
            layout.ways = ways;
            for placed in &mut layout.placed {
                placed.way = of_scopes[placed.way.0 as usize];
            }
        }
        decided
    }
}

fn scope_id(number: usize) -> ScopeId {
    ScopeId(u32::try_from(number).expect("few scopes"))
}

/// What `stretch` grows by to have `run` in it as well: the loop it is the head
/// of, the arms of a send it ends in and every callee inlined there, whole;
/// `None` where something else leads there. An empty stretch begins with `run`,
/// wherever that is entered from.
fn grown_by(
    runs: &Runs,
    loops: &Loops,
    stretch: &BTreeSet<usize>,
    scope: ScopeId,
    run: usize,
) -> Option<BTreeSet<usize>> {
    let lies_in = |run: &Run, scope: ScopeId| runs.stands_in(run.scope, scope);
    let mut grown = BTreeSet::from([run]);
    let mut pending = vec![run];
    while let Some(inside) = pending.pop() {
        let own = runs.runs[inside].scope;
        let numbered = || runs.runs.iter().enumerate();
        let mut with: Vec<usize> = Vec::new();
        if let Some(headed) = loops.headed[inside] {
            with.extend((0..runs.runs.len()).filter(|other| {
                loops
                    .outward(loops.innermost[*other])
                    .any(|around| around == headed)
            }));
        }
        // A callee has a send with all its arms.
        if runs.runs[inside].cases {
            with.extend(&runs.runs[inside].successors);
        }
        if own != scope {
            // The callee of the stretch's scope it lies in.
            let callee = (runs.outward(own))
                .find(|each| runs.senders[each.0 as usize] == Some(scope))
                .unwrap_or(own);
            with.extend(
                numbered()
                    .filter(|(_, other)| lies_in(other, callee))
                    .map(|(number, _)| number),
            );
        }
        for other in with {
            if !stretch.contains(&other) && grown.insert(other) {
                pending.push(other);
            }
        }
    }
    let is_inside = |run: &usize| stretch.contains(run) || grown.contains(run);
    let entered_elsewhere = (runs.runs.iter().enumerate())
        .filter(|(number, _)| loops.reachable[*number] && !is_inside(number))
        .flat_map(|(_, other)| &other.successors)
        .any(|onward| grown.contains(onward) && !(stretch.is_empty() && *onward == run));
    (!entered_elsewhere).then_some(grown)
}
