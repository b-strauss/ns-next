//! Which steps of a compile are laid out more than once, so that a variable
//! leaves its machine register only once a block shares it
//! (`docs/design/execution.md`, "The graph splits where a block shares its
//! variables").
//!
//! A block that names its home's registers by reference reads and writes them
//! whenever its home is not running, so from its making on they lie where it
//! finds them. The making is mostly rare -- the fallback of a conditional whose
//! receiver is no Boolean -- and the code before it need not pay for it: the
//! steps past the making are laid out again, for a scope that has made one, and
//! the first copy never knows of it. A copy of a step is told by its *way*: for
//! each scope around it whose ways are kept apart, its `SharingState`, which
//! only rises while the scope's activation runs, and how many of the scope's
//! loops around the step are still in the turn in which it last rose.
//!
//! The turns are what keeps every loop with one way in. A making in the middle
//! of a loop's body leads to a copy of the rest of the turn, which jumps to the
//! head of the loop's own copy; without it that copy's body would be entered
//! beside its head.
//!
//! The order the copies are laid out in follows from the graph they make: every
//! way but a loop's way back goes on ascending, a loop's steps lying together.
//!
//! Everything here is a function of the runs of steps alone (`Runs`): the
//! builder says which runs there are and lays out what is answered.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use super::graph::{ScopeId, SharingState, SharingWay, Split, WayId};

#[cfg(all(test, ns_jit, debug_assertions))]
pub(crate) mod random_ways;

/// A run of steps with one way in at its top and its ways out at its end.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub(super) scope: ScopeId,
    /// How many steps it holds.
    pub(super) steps: usize,
    /// Whether its first step enters its scope: another activation than the one
    /// a way in may come from.
    pub(super) enters: bool,
    /// The state its scope is in past its last step, if that makes a block that
    /// names the scope's registers by reference.
    pub(super) raises: Option<SharingState>,
    /// Whether it ends in a type-case, whose every way out is a block only it
    /// enters.
    pub(super) cases: bool,
    /// The runs it goes on at.
    pub(super) successors: Vec<usize>,
}

/// The runs of a compile, the first where it begins.
pub(super) struct Runs {
    pub(super) runs: Vec<Run>,
    /// The scope each scope is inlined into, itself after it.
    pub(super) senders: Vec<Option<ScopeId>>,
    /// The runs that are loop heads of the body's own scope at which a frame of
    /// at least this state is to find a way in, though no making may lead there
    /// (`arrivals::RefusedAt::NoSharingWay`).
    pub(super) arrivals: Vec<(usize, SharingState)>,
}

/// What a place of the layout holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Holds {
    /// The steps of the run.
    Run(usize),
    /// Before the loop's head `head`: the choice between the way the code goes
    /// on in, first, and one it never takes, which only gives the loop of the
    /// state an arriving frame needs its place in the graph.
    Fork { head: usize },
    /// On the way never taken: what a making does to the scope's registers.
    Share { head: usize, state: SharingState },
}

/// A place of the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    pub(super) holds: Holds,
    pub(super) way: WayId,
    /// Where it goes on, by the places' numbers, as the run's successors.
    pub(super) successors: Vec<usize>,
}

/// The layout of a compile some of whose scopes' ways are kept apart.
#[derive(Debug)]
pub(super) struct Layout {
    /// The ways, the one that keeps no scope apart first.
    pub(super) ways: Vec<SharingWay>,
    /// What is laid out, in order, the compile's beginning first.
    pub(super) placed: Vec<Placed>,
}

/// What became of the scopes that make a block naming their registers by
/// reference, or that a marked frame is to enter.
#[derive(Debug, Default)]
pub(super) struct Decided {
    /// Each of them, ascending.
    pub(super) scopes: Vec<(ScopeId, Split)>,
    /// The layout, where any of them splits.
    pub(super) layout: Option<Layout>,
    /// How many runs were looked at to decide, for the tests that count.
    #[cfg(test)]
    pub(super) looked_at: usize,
}

/// A scope's state on a way, and how many of its loops around the place,
/// counted from the outermost, are still in the turn in which the state last
/// rose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
struct Sharing {
    state: SharingState,
    unfinished: u32,
}

/// Each scope around a place whose ways are kept apart, outermost first.
type Path = Vec<(ScopeId, Sharing)>;

/// The loops of a reducible graph, whose nodes are the runs or what is laid out
/// of them, each loop numbered after every one in it.
struct Nest {
    heads: Vec<usize>,
    /// The loop directly around each.
    parents: Vec<Option<usize>>,
    /// The innermost loop each node lies in.
    innermost: Vec<Option<usize>>,
    /// The loop each node is the head of.
    headed: Vec<Option<usize>>,
    reachable: Vec<bool>,
}

impl Nest {
    /// The loops of the graph that begins at its first node and goes on from
    /// each at those of `successors`; `None` where a loop is entered elsewhere
    /// than at its head. The loops are found from the innermost out, each node
    /// looked at once a loop it is directly in.
    fn find(successors: &[&[usize]]) -> Option<Nest> {
        let count = successors.len();
        let order = reverse_postorder(successors);
        let mut position = vec![usize::MAX; count];
        for (number, run) in order.iter().enumerate() {
            position[*run] = number;
        }
        let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); count];
        for run in &order {
            for successor in successors[*run] {
                predecessors[*successor].push(*run);
            }
        }
        let mut found = Nest {
            heads: Vec::new(),
            parents: Vec::new(),
            innermost: vec![None; count],
            headed: vec![None; count],
            reachable: position
                .iter()
                .map(|number| *number != usize::MAX)
                .collect(),
        };
        // The outermost loop found yet around each loop, by a chain that is
        // shortened as it is walked.
        let mut around: Vec<usize> = Vec::new();
        for head in order.iter().rev().copied() {
            let mut pending: Vec<usize> = (predecessors[head].iter().copied())
                .filter(|run| position[*run] >= position[head])
                .collect();
            if pending.is_empty() {
                continue;
            }
            let this = found.heads.len();
            found.heads.push(head);
            found.parents.push(None);
            around.push(this);
            found.headed[head] = Some(this);
            found.innermost[head] = Some(this);
            while let Some(run) = pending.pop() {
                if position[run] < position[head] {
                    return None;
                }
                let Some(inner) = found.innermost[run] else {
                    found.innermost[run] = Some(this);
                    pending.extend(&predecessors[run]);
                    continue;
                };
                let mut outermost = inner;
                while around[outermost] != outermost {
                    around[outermost] = around[around[outermost]];
                    outermost = around[outermost];
                }
                if outermost != this {
                    around[outermost] = this;
                    found.parents[outermost] = Some(this);
                    pending.extend(&predecessors[found.heads[outermost]]);
                }
            }
        }
        Some(found)
    }

    /// `innermost` and every loop around it.
    fn outward(&self, innermost: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(innermost, |number| self.parents[*number])
    }

    /// The innermost loop both runs lie in.
    fn common(&self, first: usize, second: usize) -> Option<usize> {
        let around: Vec<usize> = self.outward(self.innermost[first]).collect();
        self.outward(self.innermost[second])
            .find(|number| around.contains(number))
    }

    /// The loop the way from `from` to `into` goes back to the head of.
    fn goes_back(&self, from: usize, into: usize) -> Option<usize> {
        let headed = self.headed[into]?;
        self.outward(self.innermost[from])
            .any(|number| number == headed)
            .then_some(headed)
    }
}

/// The loops of the runs of a compile.
struct Loops {
    nest: Nest,
    /// Whose loop each is: the innermost scope one activation of which holds
    /// every run of the loop. The head alone does not say it: a loop that begins
    /// with a send the compile inlined has its head in the callee, whose
    /// activation ends within the turn.
    scopes: Vec<ScopeId>,
}

impl Loops {
    /// The loops of `runs`; `None` where one is entered elsewhere than at its
    /// head.
    fn find(runs: &Runs) -> Option<Loops> {
        let successors: Vec<&[usize]> = (runs.runs.iter())
            .map(|run| run.successors.as_slice())
            .collect();
        let nest = Nest::find(&successors)?;
        let mut scopes: Vec<Option<ScopeId>> = vec![None; nest.heads.len()];
        let holds = |known: Option<ScopeId>, scope: ScopeId| match known {
            Some(known) => runs.around_both(known, scope),
            None => scope,
        };
        for (run, innermost) in runs.runs.iter().zip(&nest.innermost) {
            if let Some(innermost) = *innermost {
                // The activation a run begins with is no longer than the turn.
                let scope = if run.enters {
                    runs.senders[run.scope.0 as usize].expect("internal: a scope entered is sent")
                } else {
                    run.scope
                };
                scopes[innermost] = Some(holds(scopes[innermost], scope));
            }
        }
        // Each loop's before that of the one around it, which has a later number.
        for number in 0..scopes.len() {
            if let (Some(parent), Some(scope)) = (nest.parents[number], scopes[number]) {
                scopes[parent] = Some(holds(scopes[parent], scope));
            }
        }
        let scopes = (scopes.into_iter())
            .map(|scope| scope.expect("internal: a loop holds its head"))
            .collect();
        Some(Loops { nest, scopes })
    }

    /// How many of `scope`'s own loops `innermost` and those around it are.
    fn depth_in(&self, scope: ScopeId, innermost: Option<usize>) -> u32 {
        let own = self
            .nest
            .outward(innermost)
            .filter(|number| self.scopes[*number] == scope);
        u32::try_from(own.count()).expect("internal: loops nest fewer than 2^32 deep")
    }
}

fn reverse_postorder(successors: &[&[usize]]) -> Vec<usize> {
    let mut visited = vec![false; successors.len()];
    let mut order = Vec::with_capacity(successors.len());
    let mut stack = vec![(0, 0)];
    visited[0] = true;
    while let Some((run, next)) = stack.last_mut() {
        if let Some(successor) = successors[*run].get(*next).copied() {
            *next += 1;
            if !std::mem::replace(&mut visited[successor], true) {
                stack.push((successor, 0));
            }
        } else {
            order.push(*run);
            stack.pop();
        }
    }
    order.reverse();
    order
}

impl Runs {
    /// Whether `scope` is `inner` or one it is inlined into, at any depth.
    fn stands_in(&self, inner: ScopeId, scope: ScopeId) -> bool {
        self.outward(inner).any(|each| each == scope)
    }

    /// `scope` and every scope it is inlined into.
    fn outward(&self, scope: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
        std::iter::successors(Some(scope), |each| self.senders[each.0 as usize])
    }

    /// The innermost scope both `first` and `second` are or are inlined into:
    /// every scope is inlined into the body's own.
    fn around_both(&self, first: ScopeId, second: ScopeId) -> ScopeId {
        (self.outward(first))
            .find(|scope| self.stands_in(second, *scope))
            .expect("internal: every scope is inlined into the body's own")
    }

    /// What `scope`, in `sharing` past the end of `from`, is in at the top of
    /// `into`; `None` where its activation has ended or another begins.
    fn passes(
        &self,
        loops: &Loops,
        (scope, sharing): (ScopeId, Sharing),
        (from, into): (usize, usize),
    ) -> Option<Sharing> {
        let run = &self.runs[into];
        if run.enters && run.scope == scope || !self.stands_in(run.scope, scope) {
            return None;
        }
        // A turn left is finished with, past the block of its own a type-case
        // leads to; one that ends at the head of its loop begins the next
        // there.
        let mut unfinished = sharing.unfinished;
        if unfinished > 0 && !self.runs[from].cases {
            unfinished = unfinished.min(loops.depth_in(scope, loops.nest.common(from, into)));
            if let Some(back) = loops.nest.goes_back(from, into)
                && loops.scopes[back] == scope
            {
                unfinished = unfinished.min(loops.depth_in(scope, Some(back)) - 1);
            }
        }
        Some(Sharing {
            state: sharing.state,
            unfinished,
        })
    }

    /// What `scope`, in `sharing` before the end of `run`, is in past it.
    fn past(&self, loops: &Loops, (scope, sharing): (ScopeId, Sharing), run: usize) -> Sharing {
        match self.runs[run].raises {
            Some(state) if self.runs[run].scope == scope && state > sharing.state => Sharing {
                state,
                unfinished: loops.depth_in(scope, loops.nest.innermost[run]),
            },
            _ => sharing,
        }
    }

    /// What the body's own scope is in where a frame arrives at the loop's head
    /// `head` in `state`.
    fn arriving(loops: &Loops, head: usize, state: SharingState) -> Sharing {
        Sharing {
            state,
            unfinished: loops.depth_in(ScopeId::ROOT, loops.nest.innermost[head]) - 1,
        }
    }

    /// Decides which scopes' ways are kept apart where that lays out at most
    /// `limit` steps more, and lays the runs out: the body's own scope is asked
    /// first, then the others, each after the one it is inlined into. A scope
    /// that would lay out more than is left does not split; one that lays out
    /// nothing more does, whatever is left. None does at a limit of 0, nor in a
    /// compile with a loop entered elsewhere than at its head.
    ///
    /// A scope is walked as the layout walks all (`Runs::walk`), from its entry,
    /// alone: deciding looks at a run of the scope once, and at no more than
    /// `limit` copies, whatever is refused. A copy it finds of a run weighs as
    /// many copies as the scopes decided before already lay out of that run, and
    /// so the weights add up to what the layout adds. For at every run the paths
    /// the layout has are every combination of what each scope around it that
    /// splits is in there on its own walk:
    ///
    /// - What an outer scope is in at a run of an inner one follows from what it
    ///   was in where the inner one was entered, whichever way led on from
    ///   there. Its state does not rise, since only its own runs raise it. Its
    ///   turns end by the run alone: a loop of its own holds a run outside the
    ///   inner scope's activation (`Loops::scopes`), and so all of that
    ///   activation or none of it, and its head lies outside or is the entry, so
    ///   that no way within the inner scope goes back to the head or enters the
    ///   loop, and a run in the loop is reached from within it alone; a compile
    ///   with any other loop has nothing split. Past a type-case a turn that was left stands one run longer, and
    ///   that run is entered from the type-case alone, so that this too follows
    ///   from the run.
    /// - What the inner scope is in does not depend on the outer ones, whose
    ///   paths part no way: each way within it is there for every one that
    ///   enters it.
    /// - So the paths at a run are those of the outer scopes at the inner one's
    ///   entry, each taken to what it is there, with each the inner scope has
    ///   there; and a combination of what several outer scopes are in, each
    ///   taken for itself, stays every combination. Ways of an outer scope that
    ///   come together within the inner one do so in the outer one's own walk as
    ///   well, which goes over the inner scope's runs.
    ///
    /// Where a way leaves -- a return inlined, one from the body, a trap -- only
    /// says which runs there are. A scope is decided after every one around it,
    /// so that none weighs in later, and one that was refused has one way.
    pub(super) fn split(&self, limit: u64) -> Decided {
        let (mut decided, found) = self.decide(limit);
        decided.layout = found.map(|found| Runs::ordered(&found));
        decided
    }

    /// Which scopes' ways are kept apart (`split`), and what is laid out if any
    /// scope's are, not in order yet.
    fn decide(&self, limit: u64) -> (Decided, Option<Found>) {
        let mut decided = Decided::default();
        let Some(loops) = Loops::find(self) else {
            decided.scopes = self.asking(None);
            return (decided, None);
        };
        decided.scopes = self.asking(Some(&loops));
        if limit == 0 {
            return (decided, None);
        }
        let mut entries: HashMap<ScopeId, usize> = HashMap::from([(ScopeId::ROOT, 0)]);
        for (number, run) in self.runs.iter().enumerate() {
            if run.enters && loops.nest.reachable[number] {
                entries.insert(run.scope, number);
            }
        }
        debug_assert!(
            self.each_case_s_way_is_its_own() && self.each_scope_follows_its_sender(),
            "internal: what the count rests on"
        );
        let mut left = limit;
        // How many copies the scopes that split so far lay out of each run.
        let mut copies = vec![1_u64; self.runs.len()];
        let mut splitting: HashSet<ScopeId> = HashSet::new();
        for (scope, split) in &mut decided.scopes {
            let within = Walked {
                start: entries[scope],
                within: Some(*scope),
                weights: Some(&copies),
                most: left,
            };
            let found = self.walk(&loops, &|each| each == *scope, within);
            #[cfg(test)]
            {
                decided.looked_at += found.successors.len();
            }
            if found.added <= left {
                *split = Split::Ways;
                left -= found.added;
                splitting.insert(*scope);
                for (run, ways) in found.copies {
                    copies[run] = copies[run].saturating_mul(ways);
                }
            }
        }
        if splitting.is_empty() {
            return (decided, None);
        }
        let found = self.walk(&loops, &|scope| splitting.contains(&scope), Walked::whole());
        debug_assert_eq!(
            found.added,
            limit - left,
            "internal: the layout adds the steps counted"
        );
        (decided, Some(found))
    }

    /// Whether each run a type-case leads to is led to by it alone.
    fn each_case_s_way_is_its_own(&self) -> bool {
        let mut led_to = vec![0; self.runs.len()];
        for successor in self.runs.iter().flat_map(|run| &run.successors) {
            led_to[*successor] += 1;
        }
        (self.runs.iter().filter(|run| run.cases))
            .flat_map(|run| &run.successors)
            .all(|successor| led_to[*successor] == 1)
    }

    /// Whether each scope is numbered after the one it is inlined into, and so
    /// decided after it.
    fn each_scope_follows_its_sender(&self) -> bool {
        (self.senders.iter().enumerate())
            .all(|(scope, sender)| sender.is_none_or(|sender| (sender.0 as usize) < scope))
    }

    /// The scopes with a making a way leads to, or a frame to arrive, none
    /// split yet.
    fn asking(&self, loops: Option<&Loops>) -> Vec<(ScopeId, Split)> {
        let mut scopes: Vec<ScopeId> = (self.runs.iter().enumerate())
            .filter(|(number, run)| {
                run.raises.is_some() && loops.is_none_or(|loops| loops.nest.reachable[*number])
            })
            .map(|(_, run)| run.scope)
            .collect();
        let arrives = |(head, _): &(usize, SharingState)| {
            loops.is_some_and(|loops| loops.nest.headed[*head].is_some())
        };
        if self.arrivals.iter().any(arrives) {
            scopes.push(ScopeId::ROOT);
        }
        scopes.sort_unstable();
        scopes.dedup();
        scopes
            .into_iter()
            .map(|scope| (scope, Split::OverLimit))
            .collect()
    }

    /// The state in which a frame arrives beside the way from `from` into
    /// `into`, on which the body's own scope is in `state`: where `into` is a
    /// loop's head entered from before the loop, and the way is not in that
    /// state already.
    fn forks(
        loops: &Loops,
        arrivals: &HashMap<usize, SharingState>,
        (from, into): (Option<usize>, usize),
        state: SharingState,
    ) -> Option<SharingState> {
        let arriving = *arrivals.get(&into)?;
        let outside = from.is_none_or(|from| loops.nest.goes_back(from, into).is_none());
        (outside && state < arriving).then_some(arriving)
    }

    /// The loop heads a frame arrives at, each once, with the state it needs.
    fn arriving_at<'runs>(
        &'runs self,
        loops: &'runs Loops,
    ) -> impl Iterator<Item = (usize, SharingState)> + 'runs {
        (self.arrivals.iter().copied()).filter(|(head, _)| loops.nest.headed[*head].is_some())
    }

    /// The path at the top of `into`, come from `from`, whose own is `path`.
    fn path_at(
        &self,
        loops: &Loops,
        splits: &dyn Fn(ScopeId) -> bool,
        (from, path): (usize, &Path),
        into: usize,
    ) -> Path {
        let mut scopes: Vec<ScopeId> = self
            .outward(self.runs[into].scope)
            .filter(|scope| splits(*scope))
            .collect();
        scopes.reverse();
        scopes
            .into_iter()
            .map(|scope| {
                let known = path.iter().find(|(known, _)| *known == scope);
                let sharing = known.and_then(|(_, sharing)| {
                    let past = self.past(loops, (scope, *sharing), from);
                    self.passes(loops, (scope, past), (from, into))
                });
                (scope, sharing.unwrap_or_default())
            })
            .collect()
    }

    /// Finds every place there is, each run once each way it is reached on,
    /// `splits` saying whose ways are kept apart: what is laid out, and, for one
    /// scope, what that scope lays out more.
    fn walk(&self, loops: &Loops, splits: &dyn Fn(ScopeId) -> bool, walked: Walked<'_>) -> Found {
        let mut found = Found::default();
        // A frame arrives beside the ways into its loop from before it, unless
        // they already are in the state it needs.
        let arrivals: HashMap<usize, SharingState> = if splits(ScopeId::ROOT) {
            self.arriving_at(loops).collect()
        } else {
            HashMap::new()
        };
        let state_of = |path: &Path| {
            path.first()
                .map_or(SharingState::Free, |(_, sharing)| sharing.state)
        };
        let place = |found: &mut Found, holds: Holds, path: Path| {
            self.place(found, walked.weights, (holds, path))
        };
        let way_in =
            |found: &mut Found, from: Option<usize>, into: usize, path: Path| match Runs::forks(
                loops,
                &arrivals,
                (from, into),
                state_of(&path),
            ) {
                Some(_) => place(found, Holds::Fork { head: into }, path),
                None => place(found, Holds::Run(into), path),
            };
        let start = (self.outward(self.runs[walked.start].scope))
            .filter(|scope| splits(*scope))
            .map(|scope| (scope, Sharing::default()))
            .collect();
        way_in(&mut found, None, walked.start, start);
        while found.successors.len() < found.places.len() && found.added <= walked.most {
            let (holds, path) = found.places[found.successors.len()].clone();
            let successors = match holds {
                Holds::Run(run) => (self.runs[run].successors.iter())
                    .filter(|successor| {
                        // A scope's ways end with its activation.
                        (walked.within).is_none_or(|scope| {
                            let known = (scope, Sharing::default());
                            self.passes(loops, known, (run, **successor)).is_some()
                        })
                    })
                    .map(|successor| {
                        let there = self.path_at(loops, splits, (run, &path), *successor);
                        way_in(&mut found, Some(run), *successor, there)
                    })
                    .collect(),
                Holds::Fork { head } => {
                    let state = arrivals[&head];
                    vec![
                        place(&mut found, Holds::Run(head), path.clone()),
                        place(&mut found, Holds::Share { head, state }, path),
                    ]
                }
                Holds::Share { head, state } => {
                    // The body's own scope alone is in another state there.
                    let arriving = Runs::arriving(loops, head, state);
                    let path = (path.into_iter())
                        .map(|(scope, sharing)| match scope {
                            ScopeId::ROOT => (scope, arriving),
                            _ => (scope, sharing),
                        })
                        .collect();
                    vec![place(&mut found, Holds::Run(head), path)]
                }
            };
            found.successors.push(successors);
        }
        found
    }

    /// The number of the place that holds `holds` on `path`, found now or
    /// before. The first of a run is the one there would be anyway; every other,
    /// and what stands before a head a frame arrives at, is laid out more, a run
    /// as often as `weights` says.
    fn place(&self, found: &mut Found, weights: Option<&[u64]>, place: (Holds, Path)) -> usize {
        if let Some(number) = found.numbers.get(&place) {
            return *number;
        }
        let number = found.places.len();
        let holds = place.0;
        found.places.push(place.clone());
        found.numbers.insert(place, number);
        let added = match holds {
            Holds::Run(run) => {
                let copies = found.copies.entry(run).or_default();
                *copies += 1;
                if *copies > 1 {
                    let weight = weights.map_or(1, |weights| weights[run]);
                    weight.saturating_mul(self.runs[run].steps as u64)
                } else {
                    0
                }
            }
            // Before a head of the body's own scope, which none is around.
            Holds::Fork { .. } | Holds::Share { .. } => 1,
        };
        found.added = found.added.saturating_add(added);
        number
    }

    /// `found` in the order it is laid out in: each place after every place a
    /// way leads to it from but a loop's way back, a loop's places together,
    /// and otherwise as the runs lie, a lower state first. The loops are those of
    /// what is laid out, not of the runs: a copy of a loop's step no way leads
    /// back to the head from lies in none.
    fn ordered(found: &Found) -> Layout {
        let successors: Vec<&[usize]> = found.successors.iter().map(Vec::as_slice).collect();
        let nest = Nest::find(&successors)
            .expect("internal: a copy of a loop is entered at its head alone");
        const OUTSIDE: usize = usize::MAX;
        let within = |place: usize| nest.innermost[place].unwrap_or(OUTSIDE);
        let around = |number: usize| nest.parents[number].unwrap_or(OUTSIDE);
        // A way back stays in the loop it goes back to the head of.
        let back = |from: usize, into: usize| nest.goes_back(from, into).is_some();
        let mut waits = vec![0_usize; found.places.len()];
        for (from, successors) in found.successors.iter().enumerate() {
            for into in successors {
                waits[*into] += usize::from(!back(from, *into));
            }
        }
        let place_key = |place: usize| {
            let (holds, path) = &found.places[place];
            let (run, second) = match holds {
                Holds::Fork { head } => (*head, 0_u8),
                Holds::Share { head, .. } => (*head, 1),
                Holds::Run(run) => (*run, 2),
            };
            Reverse((run, path.clone(), second, place))
        };
        // The places ready to be laid out, by the loop they are entered from:
        // a loop's head waits outside it.
        type Ready = BinaryHeap<Reverse<(usize, Path, u8, usize)>>;
        let mut ready: Vec<Ready> = vec![Ready::new(); nest.heads.len()];
        let mut ready_outside = Ready::new();
        let mut current = OUTSIDE;
        let mut order = Vec::with_capacity(found.places.len());
        let mut entered = vec![0];
        loop {
            for place in entered.drain(..) {
                let from = nest.headed[place].map_or_else(|| within(place), around);
                let ready = ready.get_mut(from).unwrap_or(&mut ready_outside);
                ready.push(place_key(place));
            }
            let waiting = ready.get_mut(current).unwrap_or(&mut ready_outside);
            let Some(Reverse((.., place))) = waiting.pop() else {
                if current == OUTSIDE {
                    break;
                }
                current = around(current);
                continue;
            };
            order.push(place);
            if let Some(headed) = nest.headed[place] {
                current = headed;
            }
            for into in &found.successors[place] {
                if !back(place, *into) {
                    waits[*into] -= 1;
                    if waits[*into] == 0 {
                        entered.push(*into);
                    }
                }
            }
        }
        assert_eq!(
            order.len(),
            found.places.len(),
            "internal: every place is laid out once all that leads to it is"
        );
        let mut placed_at = vec![0; order.len()];
        for (position, place) in order.iter().enumerate() {
            placed_at[*place] = position;
        }
        let mut ways = Ways::default();
        let placed = order
            .into_iter()
            .map(|place| {
                let (holds, path) = &found.places[place];
                Placed {
                    holds: *holds,
                    way: ways.number(path),
                    successors: (found.successors[place].iter())
                        .map(|successor| placed_at[*successor])
                        .collect(),
                }
            })
            .collect();
        Layout {
            ways: ways.ways,
            placed,
        }
    }
}

/// What a walk of the runs goes over (`Runs::walk`).
#[derive(Clone, Copy)]
struct Walked<'weights> {
    /// The run it begins at.
    start: usize,
    /// The scope it keeps to the activation of, if to one.
    within: Option<ScopeId>,
    /// How many copies one it finds of each run stands for, one if `None`.
    weights: Option<&'weights [u64]>,
    /// How many steps laid out more it finds before it stops.
    most: u64,
}

impl Walked<'_> {
    /// All there is.
    fn whole() -> Self {
        Walked {
            start: 0,
            within: None,
            weights: None,
            most: u64::MAX,
        }
    }
}

/// The places of a layout as they are found, numbered from the beginning.
#[derive(Default)]
struct Found {
    places: Vec<(Holds, Path)>,
    numbers: HashMap<(Holds, Path), usize>,
    /// Of each place looked at, where it goes on.
    successors: Vec<Vec<usize>>,
    /// How many places hold each run.
    copies: HashMap<usize, u64>,
    /// The steps laid out more than if every run were laid out once.
    added: u64,
}

/// The ways of a layout, numbered by their scopes' states alone.
struct Ways {
    ways: Vec<SharingWay>,
    numbers: HashMap<SharingWay, WayId>,
}

impl Default for Ways {
    fn default() -> Ways {
        Ways {
            ways: vec![SharingWay::default()],
            numbers: HashMap::from([(SharingWay::default(), WayId::default())]),
        }
    }
}

impl Ways {
    fn number(&mut self, path: &Path) -> WayId {
        let way = SharingWay::in_states(
            (path.iter())
                .map(|(scope, sharing)| (*scope, sharing.state))
                .collect(),
        );
        *self.numbers.entry(way).or_insert_with_key(|way| {
            self.ways.push(way.clone());
            WayId(u32::try_from(self.ways.len() - 1).expect("internal: the limit bounds the ways"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Decided, Holds, Layout, Loops, Run, Runs};
    use crate::jit::optimizing::graph::{ScopeId, SharingState, Split};

    /// A body written as a tree, laid out into runs of one step each.
    #[derive(Clone)]
    enum Code {
        Steps(usize),
        /// A making of the scope it stands in.
        Make(SharingState),
        Sequence(Vec<Code>),
        /// Either of the two, or neither.
        Choose(Box<Code>, Box<Code>),
        /// Left at its head.
        Repeat(Box<Code>),
        /// The first left where it ends, and otherwise gone back to the
        /// beginning of by the second: where the first is a scope inlined, the
        /// loop's head is its entry.
        While(Box<Code>, Box<Code>),
        /// A scope inlined here.
        Inline(Box<Code>),
        /// Ends the scope, wherever it stands.
        Leave,
        /// Ends the compile, wherever it stands: a trap, or a return from the
        /// body.
        End,
        /// A type-case, each of whose arms begins with a run of its own.
        Case(Vec<Code>),
    }

    use Code::{Case, Choose, End, Inline, Leave, Make, Repeat, Sequence, Steps, While};

    struct Writer {
        runs: Vec<Run>,
        senders: Vec<Option<ScopeId>>,
        scope: ScopeId,
        /// The runs that end the scope being written.
        leaves: Vec<usize>,
        heads: Vec<usize>,
    }

    impl Writer {
        /// Adds a run that every one of `from` goes on at.
        fn run(&mut self, from: &[usize]) -> usize {
            let number = self.runs.len();
            self.runs.push(Run {
                scope: self.scope,
                steps: 1,
                enters: false,
                raises: None,
                cases: false,
                successors: Vec::new(),
            });
            for run in from {
                self.runs[*run].successors.push(number);
            }
            number
        }

        /// Writes `code` after the runs `from`, and answers those it ends in.
        fn write(&mut self, code: &Code, from: Vec<usize>) -> Vec<usize> {
            if from.is_empty() {
                return from;
            }
            match code {
                Steps(count) => {
                    let run = self.run(&from);
                    self.runs[run].steps = *count;
                    vec![run]
                }
                Make(state) => {
                    let run = self.run(&from);
                    self.runs[run].raises = Some(*state);
                    vec![run]
                }
                Sequence(parts) => (parts.iter()).fold(from, |from, part| self.write(part, from)),
                Choose(first, second) => {
                    let test = self.run(&from);
                    let mut ends = vec![test];
                    ends.extend(self.write(first, vec![test]));
                    ends.extend(self.write(second, vec![test]));
                    ends
                }
                Repeat(body) => {
                    let head = self.run(&from);
                    let scope = self.scope;
                    let ends = self.write(body, vec![head]);
                    if scope == ScopeId::ROOT && !ends.is_empty() {
                        self.heads.push(head);
                    }
                    for end in ends {
                        if !self.runs[end].successors.contains(&head) {
                            self.runs[end].successors.push(head);
                        }
                    }
                    vec![head]
                }
                While(condition, body) => {
                    let head = self.runs.len();
                    let ends = self.write(condition, from);
                    let turns = self.write(body, ends.clone());
                    if self.scope == ScopeId::ROOT && !turns.is_empty() {
                        self.heads.push(head);
                    }
                    for turn in turns {
                        if !self.runs[turn].successors.contains(&head) {
                            self.runs[turn].successors.push(head);
                        }
                    }
                    ends
                }
                Inline(body) => {
                    let sender = self.scope;
                    let leaves = std::mem::take(&mut self.leaves);
                    self.scope = ScopeId(u32::try_from(self.senders.len()).expect("few scopes"));
                    self.senders.push(Some(sender));
                    let entry = self.run(&from);
                    self.runs[entry].enters = true;
                    let mut ends = self.write(body, vec![entry]);
                    ends.append(&mut self.leaves);
                    self.scope = sender;
                    self.leaves = leaves;
                    vec![self.run(&ends)]
                }
                Leave => {
                    let run = self.run(&from);
                    self.leaves.push(run);
                    Vec::new()
                }
                End => {
                    self.run(&from);
                    Vec::new()
                }
                Case(arms) => {
                    let test = self.run(&from);
                    self.runs[test].cases = true;
                    (arms.iter())
                        .flat_map(|arm| self.write(arm, vec![test]))
                        .collect()
                }
            }
        }
    }

    fn runs_of(code: &Code) -> (Runs, Vec<usize>) {
        let mut writer = Writer {
            runs: Vec::new(),
            senders: vec![None],
            scope: ScopeId::ROOT,
            leaves: Vec::new(),
            heads: Vec::new(),
        };
        let entry = writer.run(&[]);
        writer.write(code, vec![entry]);
        let runs = Runs {
            runs: writer.runs,
            senders: writer.senders,
            arrivals: Vec::new(),
        };
        (runs, writer.heads)
    }

    fn steps_of(runs: &Runs, layout: &Layout) -> u64 {
        (layout.placed.iter())
            .map(|placed| match placed.holds {
                Holds::Run(run) => runs.runs[run].steps as u64,
                Holds::Fork { .. } | Holds::Share { .. } => 1,
            })
            .sum()
    }

    /// Holds a layout to what the builder relies on.
    fn holds(runs: &Runs, layout: &Layout) {
        let placed = &layout.placed;
        let run_at = |place: usize| match placed[place].holds {
            Holds::Run(run) => Some(run),
            Holds::Fork { .. } | Holds::Share { .. } => None,
        };
        // It goes on wherever the runs do, and where it goes back is a loop's
        // head, of the same loop laid out once.
        let mut backs = Vec::new();
        for (from, place) in placed.iter().enumerate() {
            if let Some(run) = run_at(from) {
                let wanted = &runs.runs[run].successors;
                assert_eq!(place.successors.len(), wanted.len());
                for (successor, wanted) in place.successors.iter().zip(wanted) {
                    let found = match placed[*successor].holds {
                        Holds::Run(run) => run,
                        Holds::Fork { head } | Holds::Share { head, .. } => head,
                    };
                    assert_eq!(found, *wanted);
                }
            }
            for successor in &place.successors {
                if *successor <= from {
                    backs.push((*successor, from));
                }
            }
        }
        // Each loop is entered at its head alone: whatever lies between the
        // head and its last way back is reached from within.
        for (head, mut last) in backs.clone() {
            // A loop within ends later than the way back past its head.
            while let Some((_, further)) = (backs.iter())
                .find(|(inner, further)| (head..=last).contains(inner) && *further > last)
            {
                last = *further;
            }
            for (from, place) in placed.iter().enumerate() {
                for successor in &place.successors {
                    let enters = (head + 1..=last).contains(successor);
                    let within = (head..=last).contains(&from);
                    assert!(
                        !enters || within,
                        "{from} enters {head}..={last}: {placed:?}"
                    );
                }
            }
        }
        // No state falls but where a scope is entered.
        for place in placed {
            let left = &layout.ways[place.way.0 as usize];
            for successor in &place.successors {
                let into = &layout.ways[placed[*successor].way.0 as usize];
                let enters = run_at(*successor)
                    .filter(|run| runs.runs[*run].enters)
                    .map(|run| runs.runs[run].scope);
                for (scope, state) in &into.states {
                    let before = left.state_of(*scope).filter(|_| enters != Some(*scope));
                    let raised = match place.holds {
                        Holds::Run(run) if runs.runs[run].scope == *scope => runs.runs[run].raises,
                        Holds::Share { state, .. } if *scope == ScopeId::ROOT => Some(state),
                        _ => None,
                    };
                    let expected = before.map_or(SharingState::Free, |before| {
                        before.max(raised.unwrap_or_default())
                    });
                    assert_eq!(*state, expected);
                }
            }
        }
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, count: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % count
        }

        fn code(&mut self, depth: u32) -> Code {
            let kinds = if depth == 0 { 3 } else { 12 };
            let inner = |random: &mut Random| Box::new(random.code(depth - 1));
            match self.below(kinds) {
                0 => Steps(1 + usize::try_from(self.below(4)).expect("small")),
                1 => Make(SharingState::Noted),
                2 if self.below(3) == 0 => Leave,
                2 => Make(SharingState::Open),
                3 => Repeat(inner(self)),
                4 => Inline(inner(self)),
                5 => Choose(inner(self), inner(self)),
                6 => Case(vec![Inline(inner(self)), Steps(1), Inline(inner(self))]),
                7 => self.leaving(depth),
                8 => While(Box::new(Inline(inner(self))), inner(self)),
                9 => While(inner(self), inner(self)),
                _ => Sequence((0..3).map(|_| self.code(depth - 1)).collect()),
            }
        }

        /// A loop that rarely makes a block, and in it a type-case one of whose
        /// arms never comes back to the loop and rarely makes a block too.
        fn leaving(&mut self, depth: u32) -> Code {
            let arm = Sequence(vec![self.code(depth - 1), rare(), Steps(3), End]);
            Repeat(Box::new(Sequence(vec![
                rare(),
                self.code(depth - 1),
                Case(vec![Inline(Box::new(arm)), Steps(1)]),
            ])))
        }
    }

    /// A block made on one way of two.
    fn rare() -> Code {
        Choose(Box::new(Make(SharingState::Open)), Box::new(Steps(1)))
    }

    /// Whether a scope that `layout` lays out in two states has fewer ways of
    /// those around it at one of its runs than where it is entered: ways that
    /// enter it apart come together within it.
    fn come_together(runs: &Runs, layout: &Layout) -> bool {
        let mut places = vec![0; runs.runs.len()];
        let mut states: Vec<Vec<(ScopeId, SharingState)>> = vec![Vec::new(); runs.runs.len()];
        for placed in &layout.placed {
            if let Holds::Run(run) = placed.holds {
                places[run] += 1;
                states[run].extend(&layout.ways[placed.way.0 as usize].states);
            }
        }
        for states in &mut states {
            states.sort_unstable();
            states.dedup();
        }
        let mut entries = (runs.runs.iter().enumerate()).filter(|(_, run)| run.enters);
        entries.any(|(entry, entered)| {
            (states.iter().zip(&places)).any(|(states, there)| {
                let own = (states.iter())
                    .filter(|(scope, _)| *scope == entered.scope)
                    .count();
                own > 1 && *there < own * places[entry]
            })
        })
    }

    /// Loops in one another, scopes inlined in them, makings and ways out
    /// anywhere: whatever splits is laid out with every way but a loop's back
    /// edge ascending, every loop entered at its head and no state falling, in
    /// at most the limit's steps more, and a head a frame is to arrive at has a
    /// way for it.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_way_that_shares_never_returns_to_the_one_that_does_not() {
        let mut random = Random(7);
        let (mut split, mut refused, mut arrived) = (0, 0, 0);
        for turn in 0..3_000_usize {
            let (mut runs, heads) = runs_of(&random.code(5));
            if turn % 2 == 0 && !heads.is_empty() {
                let head = heads[usize::try_from(random.below(heads.len() as u64)).expect("few")];
                let state = [SharingState::Noted, SharingState::Open][turn / 2 % 2];
                runs.arrivals.push((head, state));
            }
            let limit = [6, 60, u64::MAX][turn % 3];
            let decided = runs.split(limit);
            refused += usize::from((decided.scopes.iter()).any(|(_, split)| *split != Split::Ways));
            let Some(layout) = &decided.layout else {
                assert!(
                    decided
                        .scopes
                        .iter()
                        .all(|(_, split)| *split != Split::Ways)
                );
                continue;
            };
            holds(&runs, layout);
            let added = steps_of(&runs, layout) - once(&runs);
            assert!(added <= limit);
            split += usize::from(added > 0);
            let root = (decided.scopes.iter()).find(|(scope, _)| *scope == ScopeId::ROOT);
            let splits = root.is_some_and(|(_, split)| *split == Split::Ways);
            for (head, state) in runs.arrivals.iter().filter(|_| splits) {
                let has_way = (layout.placed.iter()).any(|placed| {
                    placed.holds == Holds::Run(*head)
                        && layout.ways[placed.way.0 as usize].state_of(ScopeId::ROOT)
                            >= Some(*state)
                });
                arrived += usize::from(has_way);
                let met = layout.placed.iter().any(|placed| match placed.holds {
                    Holds::Run(run) => run == *head,
                    Holds::Fork { head: fork } | Holds::Share { head: fork, .. } => fork == *head,
                });
                assert!(has_way || !met, "{head} {state:?}: {layout:?}");
            }
        }
        assert!(
            split > 600 && refused > 100 && arrived > 200,
            "{split} {refused} {arrived}"
        );
    }

    /// The steps of `runs` laid out once each, where a way leads to them.
    fn once(runs: &Runs) -> u64 {
        let loops = Loops::find(runs).expect("each loop is entered at its head");
        (runs.runs.iter().zip(&loops.nest.reachable))
            .filter(|(_, reachable)| **reachable)
            .map(|(run, _)| run.steps as u64)
            .sum()
    }

    fn all_split(decided: &Decided) -> bool {
        (decided.scopes.iter()).all(|(_, split)| *split == Split::Ways)
    }

    /// The limit is held against what the layout adds, neither more nor less:
    /// with that much every scope splits, with one step less one does not, and
    /// no layout adds more than its limit, whatever makings, loops, scopes and
    /// arriving frames there are.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn the_count_is_what_the_layout_adds() {
        let mut random = Random(77_000_001);
        let (mut adding, mut arriving, mut nested, mut together) = (0, 0, 0, 0);
        for turn in 0..15_000 {
            let code = Sequence((0..3).map(|_| random.code(3)).collect());
            let (mut runs, mut heads) = runs_of(&code);
            for state in [SharingState::Noted, SharingState::Open] {
                if turn % 2 == 0 && !heads.is_empty() {
                    let picked = random.below(heads.len() as u64);
                    let head = heads.swap_remove(usize::try_from(picked).expect("few"));
                    runs.arrivals.push((head, state));
                }
            }
            let once = once(&runs);
            let most = 3_000;
            let decided = runs.split(most);
            let Some(layout) = decided.layout.as_ref().filter(|_| all_split(&decided)) else {
                continue;
            };
            let added = steps_of(&runs, layout) - once;
            if added > 0 {
                assert!(all_split(&runs.split(added)), "{turn}: {added}");
                adding += 1;
                arriving += usize::from(!runs.arrivals.is_empty());
                nested += usize::from(decided.scopes.len() > 1);
                together += usize::from(come_together(&runs, layout));
            }
            for limit in [0, added / 4, added / 2, added.saturating_sub(1)] {
                let decided = runs.split(limit);
                assert!(limit > 0 || decided.layout.is_none());
                assert!(limit == added || decided.scopes.is_empty() || !all_split(&decided));
                if let Some(layout) = decided.layout {
                    assert!(steps_of(&runs, &layout) - once <= limit, "{turn}: {limit}");
                }
            }
        }
        assert!(
            adding > 10_000 && arriving > 3_000 && nested > 8_000 && together > 5_000,
            "{adding} {arriving} {nested} {together}"
        );
    }

    /// The ways of a loop that enter an arm of a type-case in the turn a block
    /// was made in and in a later one are one way past the arm's entry where the
    /// arm never comes back to the loop: the arm's own copies count as often as
    /// they are laid out, not as often as the arm is entered.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn ways_that_come_together_in_a_scope_count_once_from_there() {
        let arm = |steps: Vec<Code>| Inline(Box::new(Sequence(steps)));
        let looping =
            |arm: Code| Repeat(Box::new(Sequence(vec![rare(), Case(vec![arm, Steps(1)])])));
        let inner = || arm(vec![Steps(2), rare(), Steps(3), End]);
        let shapes = [
            ("rarely", looping(arm(vec![rare(), Steps(3), End]))),
            ("later", looping(inner())),
            ("two loops", Repeat(Box::new(looping(inner())))),
            (
                "an arm's arm",
                looping(arm(vec![rare(), Case(vec![inner(), Steps(4)]), End])),
            ),
            (
                "two of its ways go on",
                looping(arm(vec![rare(), Choose(Box::new(End), Box::new(Steps(5)))])),
            ),
            ("beside one another", {
                let second = Case(vec![inner(), arm(vec![rare(), Steps(2)])]);
                Repeat(Box::new(Sequence(vec![looping(inner()), rare(), second])))
            }),
        ];
        for (name, code) in shapes {
            let (runs, _) = runs_of(&code);
            let layout = runs.split(u64::MAX).layout.expect("it splits");
            holds(&runs, &layout);
            assert!(come_together(&runs, &layout), "{name}");
            let added = steps_of(&runs, &layout) - once(&runs);
            assert!(all_split(&runs.split(added)), "{name}: {added}");
            assert!(!all_split(&runs.split(added - 1)), "{name}: {added}");
        }
    }

    /// A making every way passes lays nothing out more, nor do scopes in one
    /// another that each always make a block: each splits at the least limit
    /// there is. A limit of 0 has nothing split.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_making_no_way_goes_around_adds_nothing() {
        let always = Sequence(vec![Make(SharingState::Open), Steps(400)]);
        let nested = (0..10).fold(Steps(10), |inner, _| {
            Inline(Box::new(Sequence(vec![Make(SharingState::Open), inner])))
        });
        for code in [always, nested] {
            let (runs, _) = runs_of(&code);
            let decided = runs.split(1);
            assert!(all_split(&decided));
            let layout = decided.layout.expect("it splits");
            assert_eq!(steps_of(&runs, &layout), once(&runs));
            let refused = runs.split(0);
            assert!(!refused.scopes.is_empty() && refused.layout.is_none());
            assert!((refused.scopes.iter()).all(|(_, split)| *split == Split::OverLimit));
        }
    }

    /// Deciding looks at each run of a scope once and at no more copies than the
    /// limit, a scope: at `count` and at twice as many scopes in one another,
    /// loops in one another, and heads a frame arrives at, in one another and
    /// beside one another.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn deciding_is_bounded_by_the_scopes_and_the_limit() {
        let scopes = |count: usize| {
            (0..count).fold(rare(), |inner, _| {
                Inline(Box::new(Sequence(vec![rare(), inner, rare()])))
            })
        };
        // Each scope an arm that leaves the loop of the one it is inlined into.
        let leaving = |count: usize| {
            (0..count).fold(rare(), |inner, _| {
                let body = Sequence(vec![rare(), Case(vec![inner, Steps(1)]), Steps(24)]);
                Inline(Box::new(Sequence(vec![Repeat(Box::new(body)), End])))
            })
        };
        let always = |count: usize| {
            (0..count).fold(Steps(1), |inner, _| {
                Inline(Box::new(Sequence(vec![Make(SharingState::Open), inner])))
            })
        };
        let loops = |count: usize| {
            (0..count).fold(rare(), |inner, _| {
                Repeat(Box::new(Sequence(vec![Steps(1), inner, Steps(1)])))
            })
        };
        let beside = |count: usize| Sequence(vec![Repeat(Box::new(Steps(3))); count]);
        type Shape<'shape> = &'shape dyn Fn(usize) -> Code;
        let shapes: [(&str, Shape<'_>, bool); 6] = [
            ("scopes", &scopes, false),
            ("scopes that leave a loop", &leaving, false),
            ("scopes that always make", &always, false),
            ("loops", &loops, false),
            ("heads in one another", &loops, true),
            ("heads beside one another", &beside, true),
        ];
        for (name, shape, arrives) in shapes {
            for limit in [1, 2_000] {
                for count in [32, 64, 128] {
                    let (mut runs, heads) = runs_of(&shape(count));
                    if arrives {
                        let arrivals = heads.iter().map(|head| (*head, SharingState::Open));
                        runs.arrivals = arrivals.collect();
                    }
                    let decided = runs.split(limit);
                    let bound: usize = (decided.scopes.iter())
                        .map(|(scope, _)| {
                            let own = (runs.runs.iter())
                                .filter(|run| runs.stands_in(run.scope, *scope))
                                .count();
                            own + usize::try_from(limit).expect("small") + 2
                        })
                        .sum();
                    assert!(
                        decided.looked_at <= bound,
                        "{name} {count}: {} {bound}",
                        decided.looked_at
                    );
                }
            }
        }
    }

    /// Nothing is laid out again where no block is made, and a scope that makes
    /// one leaves those around it and beside it as they are.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn only_what_follows_a_making_is_laid_out_again() {
        let (runs, _) = runs_of(&Repeat(Box::new(Sequence(vec![
            Inline(Box::new(Steps(3))),
            Steps(5),
        ]))));
        let decided = runs.split(1_000);
        assert!(decided.scopes.is_empty() && decided.layout.is_none());
        let callee = Sequence(vec![
            Steps(10),
            Choose(Box::new(Make(SharingState::Noted)), Box::new(Steps(1))),
            Steps(7),
        ]);
        let (runs, _) = runs_of(&Sequence(vec![
            Steps(100),
            Inline(Box::new(callee)),
            Steps(100),
        ]));
        let decided = runs.split(1_000);
        let layout = decided.layout.expect("it splits");
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        assert_eq!(decided.scopes, [(ScopeId(1), Split::Ways)]);
        assert_eq!(steps_of(&runs, &layout), once + 7);
    }

    /// One step over what its ways need refuses a scope, and what they need is
    /// enough.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_scope_splits_up_to_the_limit_and_no_further() {
        let code = Repeat(Box::new(Sequence(vec![
            Choose(Box::new(Make(SharingState::Noted)), Box::new(Steps(1))),
            Steps(20),
        ])));
        let (runs, _) = runs_of(&code);
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        let layout = runs.split(u64::MAX).layout.expect("it splits");
        let added = steps_of(&runs, &layout) - once;
        assert!(added > 20, "{added}");
        assert_eq!(runs.split(added).scopes, [(ScopeId::ROOT, Split::Ways)]);
        let refused = runs.split(added - 1);
        assert_eq!(refused.scopes, [(ScopeId::ROOT, Split::OverLimit)]);
        assert!(refused.layout.is_none());
    }

    /// A head a frame arrives at has a choice and a sharing laid out before it
    /// for each way that enters its loop in a lower state, and each of them is
    /// counted: here the way past no making, the turn of the outer loop a block
    /// was made in and the turns after it.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn every_way_into_a_head_a_frame_arrives_at_counts_against_the_limit() {
        let code = Repeat(Box::new(Sequence(vec![
            Choose(Box::new(Make(SharingState::Noted)), Box::new(Steps(1))),
            Repeat(Box::new(Steps(20))),
        ])));
        let (mut runs, heads) = runs_of(&code);
        runs.arrivals.push((heads[0], SharingState::Open));
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        let layout = runs.split(u64::MAX).layout.expect("it splits");
        let choices = (layout.placed.iter())
            .filter(|placed| matches!(placed.holds, Holds::Fork { .. }))
            .count();
        assert_eq!(choices, 3, "{layout:?}");
        let added = steps_of(&runs, &layout) - once;
        assert_eq!(runs.split(added).scopes, [(ScopeId::ROOT, Split::Ways)]);
        let refused = runs.split(added - 1);
        assert_eq!(refused.scopes, [(ScopeId::ROOT, Split::OverLimit)]);
        assert!(refused.layout.is_none());

        // The body begins with the head.
        let mut runs = runs_of(&Steps(20)).0;
        runs.runs[1].successors.push(0);
        runs.arrivals.push((0, SharingState::Open));
        let added = 1 + 20 + 2;
        let decided = runs.split(added);
        let layout = decided.layout.expect("it splits");
        assert_eq!(steps_of(&runs, &layout), 1 + 20 + added);
        assert!(runs.split(added - 1).layout.is_none());
    }

    fn sizes(shape: &dyn Fn(usize) -> Code, limit: u64) -> Vec<(u64, usize)> {
        [8, 16, 32, 64]
            .into_iter()
            .map(|count| {
                let (runs, _) = runs_of(&shape(count));
                let Decided {
                    layout, looked_at, ..
                } = runs.split(limit);
                (
                    layout.map_or(0, |layout| steps_of(&runs, &layout)),
                    looked_at,
                )
            })
            .collect()
    }

    /// Twice the makings beside one another, in one scope, in a scope each and
    /// in a loop each, are twice the steps; loops in one another add a copy a
    /// loop; and scopes in one another, whose ways multiply, are held by the
    /// limit, the runs looked at to decide with them.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_layout_grows_with_its_makings() {
        let making = || {
            Sequence(vec![
                Choose(Box::new(Make(SharingState::Noted)), Box::new(Steps(1))),
                Steps(4),
            ])
        };
        let shapes = [
            ("in one scope", making()),
            ("in a scope each", Inline(Box::new(making()))),
            ("in a loop each", Repeat(Box::new(making()))),
        ];
        for (name, code) in shapes {
            let beside = |count: usize| Sequence(vec![code.clone(); count]);
            for pair in sizes(&beside, u64::MAX).windows(2) {
                assert!(pair[1].0 <= 2 * pair[0].0 + 8, "{name}: {pair:?}");
                assert!(pair[1].1 <= 2 * pair[0].1 + 8, "{name}: {pair:?}");
            }
        }
        // `count` loops in one another around one making: the turn each is left
        // in is laid out once more.
        let loops = |count: usize| {
            (0..count).fold(making(), |inner, _| {
                Repeat(Box::new(Sequence(vec![Steps(1), inner, Steps(1)])))
            })
        };
        for pair in sizes(&loops, u64::MAX).windows(2) {
            assert!(pair[1].0 <= 4 * pair[0].0, "{pair:?}");
        }
        let nested = |count: usize| {
            (0..count).fold(making(), |inner, _| {
                Inline(Box::new(Sequence(vec![making(), inner, making()])))
            })
        };
        for (steps, looked_at) in sizes(&nested, 2_000) {
            assert!(steps <= 2_000 + 64 * 20, "{steps}");
            assert!(looked_at <= 64 * 64 * 20, "{looked_at}");
        }
    }
}
