//! Which steps of a compile are laid out more than once, so that a variable
//! leaves its machine register only once a block shares it
//! (`docs/design/execution.md`, "The graph splits where a block shares its
//! variables").
//!
//! A block that names its home's registers by reference reads and writes them
//! whenever its home is not running, so from its making on they lie where it
//! finds them. The making is mostly rare -- the fallback of a conditional whose
//! receiver is no Boolean -- and the code before it need not pay for it: the
//! steps past the making are laid out again, and the first copy never knows of
//! it. Only the body's own scope makes such a block in the code; an inlined
//! scope's making leaves the copy. A copy of a step is told by its *way*: the
//! body's `SharingState`, which only rises while it runs, and how many of the
//! loops around the step are still in the turn in which it rose.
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

use super::graph::{SharingState, SharingWay, Split};

#[cfg(all(test, ns_jit, debug_assertions))]
pub(crate) mod random_ways;

/// A run of steps with one way in at its top and its ways out at its end.
#[derive(Debug, Clone)]
pub(super) struct Run {
    /// How many steps it holds.
    pub(super) steps: usize,
    /// Whether its last step makes a block that names the body's registers by
    /// reference.
    pub(super) makes: bool,
    /// Whether it ends in a type-case, whose every way out is a block only it
    /// enters.
    pub(super) cases: bool,
    /// The runs it goes on at.
    pub(super) successors: Vec<usize>,
}

/// The runs of a compile, the first where it begins.
pub(super) struct Runs {
    pub(super) runs: Vec<Run>,
    /// The runs that are loop heads of the body's own scope at which a frame
    /// that shares its registers is to find a way in, though no making may lead
    /// there (`arrivals::RefusedAt::NoSharingWay`).
    pub(super) arrivals: Vec<usize>,
}

/// What a place of the layout holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Holds {
    /// The steps of the run.
    Run(usize),
    /// Before the loop's head `head`: the choice between the way the code goes
    /// on in, first, and one it never takes, which only gives the loop an
    /// arriving frame needs its place in the graph.
    Fork { head: usize },
    /// On the way never taken: what a making does to the body's registers.
    Share { head: usize },
}

/// A place of the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    pub(super) holds: Holds,
    pub(super) way: SharingWay,
    /// Where it goes on, by the places' numbers, as the run's successors.
    pub(super) successors: Vec<usize>,
}

/// What is laid out of a compile, in order, its beginning first.
pub(super) type Layout = Vec<Placed>;

/// What became of the body's ways.
#[derive(Debug, Default)]
pub(super) struct Decided {
    pub(super) split: Split,
    /// The layout, where they are kept apart.
    pub(super) layout: Option<Layout>,
    /// How many places were looked at to decide, for the tests that count.
    #[cfg(test)]
    pub(super) looked_at: usize,
}

/// The body's state on a way, and how many of the loops around the place,
/// counted from the outermost, are still in the turn in which it rose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
struct Sharing {
    state: SharingState,
    unfinished: u32,
}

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

    /// How many loops lie around, `innermost` and those around it.
    fn depth(&self, innermost: Option<usize>) -> u32 {
        u32::try_from(self.outward(innermost).count())
            .expect("internal: loops nest fewer than 2^32 deep")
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
    /// The loops of the runs; `None` where one is entered elsewhere than at its
    /// head.
    fn loops(&self) -> Option<Nest> {
        let successors: Vec<&[usize]> = (self.runs.iter())
            .map(|run| run.successors.as_slice())
            .collect();
        Nest::find(&successors)
    }

    /// What the body, in `sharing` at the top of `from`, is in at the top of
    /// `into`.
    ///
    /// The makings are the body's own, and so every loop around one is: a loop
    /// that lies in one activation of an inlined scope holds none and lies
    /// within every loop a turn is left unfinished in, so that no way within it
    /// ends such a turn.
    fn passes(&self, loops: &Nest, sharing: Sharing, (from, into): (usize, usize)) -> Sharing {
        let run = &self.runs[from];
        let mut past = if run.makes && sharing.state == SharingState::Free {
            Sharing {
                state: SharingState::Open,
                unfinished: loops.depth(loops.innermost[from]),
            }
        } else {
            sharing
        };
        // A turn left is finished with, past the block of its own a type-case
        // leads to; one that ends at the head of its loop begins the next
        // there.
        if past.unfinished > 0 && !run.cases {
            let around = loops.depth(loops.common(from, into));
            past.unfinished = past.unfinished.min(around);
            if let Some(back) = loops.goes_back(from, into) {
                past.unfinished = past.unfinished.min(loops.depth(Some(back)) - 1);
            }
        }
        past
    }

    /// Decides whether the body's ways are kept apart: where that lays out at
    /// most `limit` steps more, and lays the runs out. None are at a limit of 0,
    /// nor in a compile with a loop entered elsewhere than at its head. Deciding
    /// is finding the layout, which stops past the limit: it looks at a run once
    /// and at no more than `limit` copies.
    pub(super) fn split(&self, limit: u64) -> Decided {
        let (mut decided, found) = self.decide(limit);
        decided.layout = found.map(|found| Runs::ordered(&found));
        decided
    }

    /// Whether the ways are kept apart (`split`), and what is laid out if they
    /// are, not in order yet.
    fn decide(&self, limit: u64) -> (Decided, Option<Found>) {
        let mut decided = Decided::default();
        let loops = self.loops();
        if !self.may_share(loops.as_ref()) {
            return (decided, None);
        }
        decided.split = Split::OverLimit;
        let Some(loops) = loops.filter(|_| limit > 0) else {
            return (decided, None);
        };
        debug_assert!(
            self.each_case_s_way_is_its_own(),
            "internal: a turn left at a type-case goes on in a run only that enters"
        );
        let found = self.walk(&loops, true, limit);
        #[cfg(test)]
        {
            decided.looked_at = found.successors.len();
        }
        if found.added > limit {
            return (decided, None);
        }
        decided.split = Split::Ways;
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

    /// Whether a way leads to a making, or a frame that shares its registers is
    /// to arrive.
    fn may_share(&self, loops: Option<&Nest>) -> bool {
        let reachable = |run: usize| loops.is_none_or(|loops| loops.reachable[run]);
        (self.runs.iter().enumerate()).any(|(number, run)| run.makes && reachable(number))
            || loops.is_some_and(|loops| self.arriving_at(loops).next().is_some())
    }

    /// The loop heads a frame arrives at.
    fn arriving_at<'runs>(&'runs self, loops: &'runs Nest) -> impl Iterator<Item = usize> + 'runs {
        (self.arrivals.iter().copied()).filter(|head| loops.headed[*head].is_some())
    }

    /// Finds every place there is, each run once each way it is reached on,
    /// `splits` saying whether the ways are kept apart, until more than `most`
    /// steps are laid out more.
    fn walk(&self, loops: &Nest, splits: bool, most: u64) -> Found {
        let mut found = Found {
            splits,
            ..Found::default()
        };
        // A frame arrives beside the ways into its loop from before it, unless
        // they already are in the state it needs.
        let arrives: HashSet<usize> = if splits {
            self.arriving_at(loops).collect()
        } else {
            HashSet::new()
        };
        let way_in = |found: &mut Found, from: Option<usize>, into: usize, sharing: Sharing| {
            let outside = from.is_none_or(|from| loops.goes_back(from, into).is_none());
            let forks = outside && sharing.state == SharingState::Free && arrives.contains(&into);
            let holds = if forks {
                Holds::Fork { head: into }
            } else {
                Holds::Run(into)
            };
            self.place(found, (holds, sharing))
        };
        way_in(&mut found, None, 0, Sharing::default());
        while found.successors.len() < found.places.len() && found.added <= most {
            let (holds, sharing) = found.places[found.successors.len()];
            let successors = match holds {
                Holds::Run(run) => (self.runs[run].successors.iter())
                    .map(|successor| {
                        let there = if splits {
                            self.passes(loops, sharing, (run, *successor))
                        } else {
                            sharing
                        };
                        way_in(&mut found, Some(run), *successor, there)
                    })
                    .collect(),
                Holds::Fork { head } => vec![
                    self.place(&mut found, (Holds::Run(head), sharing)),
                    self.place(&mut found, (Holds::Share { head }, sharing)),
                ],
                Holds::Share { head } => {
                    let arriving = Sharing {
                        state: SharingState::Open,
                        unfinished: loops.depth(loops.innermost[head]) - 1,
                    };
                    vec![self.place(&mut found, (Holds::Run(head), arriving))]
                }
            };
            found.successors.push(successors);
        }
        found
    }

    /// The number of `place`, found now or before. The first of a run is the one
    /// there would be anyway; every other, and what stands before a head a frame
    /// arrives at, is laid out more.
    fn place(&self, found: &mut Found, place: (Holds, Sharing)) -> usize {
        if let Some(number) = found.numbers.get(&place) {
            return *number;
        }
        let number = found.places.len();
        found.places.push(place);
        found.numbers.insert(place, number);
        found.added += match place.0 {
            Holds::Run(run) if found.laid_out.insert(run) => 0,
            Holds::Run(run) => self.runs[run].steps as u64,
            Holds::Fork { .. } | Holds::Share { .. } => 1,
        };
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
            let (holds, sharing) = found.places[place];
            let (run, second) = match holds {
                Holds::Fork { head } => (head, 0_u8),
                Holds::Share { head } => (head, 1),
                Holds::Run(run) => (run, 2),
            };
            Reverse((run, sharing, second, place))
        };
        // The places ready to be laid out, by the loop they are entered from:
        // a loop's head waits outside it.
        type Ready = BinaryHeap<Reverse<(usize, Sharing, u8, usize)>>;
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
        order
            .into_iter()
            .map(|place| {
                let (holds, sharing) = found.places[place];
                Placed {
                    holds,
                    way: SharingWay(found.splits.then_some(sharing.state)),
                    successors: (found.successors[place].iter())
                        .map(|successor| placed_at[*successor])
                        .collect(),
                }
            })
            .collect()
    }
}

/// The places of a layout as they are found, numbered from the beginning.
#[derive(Default)]
struct Found {
    /// Whether the body's ways are kept apart among them.
    splits: bool,
    places: Vec<(Holds, Sharing)>,
    numbers: HashMap<(Holds, Sharing), usize>,
    /// Of each place looked at, where it goes on.
    successors: Vec<Vec<usize>>,
    /// The runs some place holds.
    laid_out: HashSet<usize>,
    /// The steps laid out more than if every run were laid out once.
    added: u64,
}

#[cfg(test)]
mod tests {
    use super::{Decided, Holds, Layout, Run, Runs};
    use crate::jit::optimizing::graph::{SharingState, Split};

    /// A body written as a tree, laid out into runs of one step each.
    #[derive(Clone)]
    enum Code {
        Steps(usize),
        /// A making, which leaves the copy in a scope inlined.
        Make,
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
        /// How many scopes inlined lie around.
        depth: usize,
        /// The runs that end the scope being written.
        leaves: Vec<usize>,
        heads: Vec<usize>,
    }

    impl Writer {
        /// Adds a run that every one of `from` goes on at.
        fn run(&mut self, from: &[usize]) -> usize {
            let number = self.runs.len();
            self.runs.push(Run {
                steps: 1,
                makes: false,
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
                Make => {
                    let run = self.run(&from);
                    self.runs[run].makes = self.depth == 0;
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
                    let ends = self.write(body, vec![head]);
                    if self.depth == 0 && !ends.is_empty() {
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
                    if self.depth == 0 && !turns.is_empty() {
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
                    let leaves = std::mem::take(&mut self.leaves);
                    self.depth += 1;
                    let entry = self.run(&from);
                    let mut ends = self.write(body, vec![entry]);
                    ends.append(&mut self.leaves);
                    self.depth -= 1;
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
            depth: 0,
            leaves: Vec::new(),
            heads: Vec::new(),
        };
        let entry = writer.run(&[]);
        writer.write(code, vec![entry]);
        let runs = Runs {
            runs: writer.runs,
            arrivals: Vec::new(),
        };
        (runs, writer.heads)
    }

    fn steps_of(runs: &Runs, layout: &Layout) -> u64 {
        (layout.iter())
            .map(|placed| match placed.holds {
                Holds::Run(run) => runs.runs[run].steps as u64,
                Holds::Fork { .. } | Holds::Share { .. } => 1,
            })
            .sum()
    }

    /// Holds a layout to what the builder relies on.
    fn holds(runs: &Runs, layout: &Layout) {
        let placed = layout;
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
                        Holds::Fork { head } | Holds::Share { head } => head,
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
        // No state falls, and none rises but at a making.
        for place in placed {
            let before = place.way.0.expect("the ways are kept apart");
            let makes = match place.holds {
                Holds::Run(run) => runs.runs[run].makes,
                Holds::Share { .. } => true,
                Holds::Fork { .. } => false,
            };
            let expected = if makes { SharingState::Open } else { before };
            for successor in &place.successors {
                assert_eq!(placed[*successor].way.0, Some(expected));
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
                1 => Make,
                2 if self.below(3) == 0 => Leave,
                2 => Make,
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
        Choose(Box::new(Make), Box::new(Steps(1)))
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
                runs.arrivals.push(head);
            }
            let limit = [6, 60, u64::MAX][turn % 3];
            let decided = runs.split(limit);
            refused += usize::from(decided.split == Split::OverLimit);
            let Some(layout) = &decided.layout else {
                assert_ne!(decided.split, Split::Ways);
                continue;
            };
            holds(&runs, layout);
            let added = steps_of(&runs, layout) - once(&runs);
            assert!(added <= limit);
            split += usize::from(added > 0);
            for head in &runs.arrivals {
                let has_way = (layout.iter()).any(|placed| {
                    placed.holds == Holds::Run(*head) && placed.way.0 == Some(SharingState::Open)
                });
                arrived += usize::from(has_way);
                let met = layout.iter().any(|placed| match placed.holds {
                    Holds::Run(run) => run == *head,
                    Holds::Fork { head: fork } | Holds::Share { head: fork } => fork == *head,
                });
                assert!(has_way || !met, "{head}: {layout:?}");
            }
        }
        assert!(
            split > 600 && refused > 100 && arrived > 200,
            "{split} {refused} {arrived}"
        );
    }

    /// The steps of `runs` laid out once each, where a way leads to them.
    fn once(runs: &Runs) -> u64 {
        let loops = runs.loops().expect("each loop is entered at its head");
        (runs.runs.iter().zip(&loops.reachable))
            .filter(|(_, reachable)| **reachable)
            .map(|(run, _)| run.steps as u64)
            .sum()
    }

    /// The limit is held against what the layout adds, neither more nor less:
    /// with that much the ways are kept apart, with one step less they are not,
    /// whatever makings, loops, scopes and arriving frames there are.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn the_count_is_what_the_layout_adds() {
        let mut random = Random(77_000_001);
        let (mut adding, mut arriving) = (0, 0);
        for turn in 0..15_000 {
            let code = Sequence((0..3).map(|_| random.code(3)).collect());
            let (mut runs, mut heads) = runs_of(&code);
            for _ in 0..2 {
                if turn % 2 == 0 && !heads.is_empty() {
                    let picked = random.below(heads.len() as u64);
                    let head = heads.swap_remove(usize::try_from(picked).expect("few"));
                    runs.arrivals.push(head);
                }
            }
            let Some(layout) = runs.split(3_000).layout else {
                continue;
            };
            let added = steps_of(&runs, &layout) - once(&runs);
            if added > 0 {
                assert_eq!(runs.split(added).split, Split::Ways, "{turn}: {added}");
                adding += 1;
                arriving += usize::from(!runs.arrivals.is_empty());
            }
            for limit in [0, added / 4, added / 2, added.saturating_sub(1)] {
                let decided = runs.split(limit);
                let fits = limit > 0 && limit == added;
                assert_eq!(decided.layout.is_some(), fits || added == 0 && limit > 0);
            }
        }
        assert!(adding > 5_000 && arriving > 2_000, "{adding} {arriving}");
    }

    /// A making every way passes lays nothing out more: the ways are kept apart
    /// at the least limit there is. A limit of 0 has none kept apart.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_making_no_way_goes_around_adds_nothing() {
        let (runs, _) = runs_of(&Sequence(vec![Make, Steps(400)]));
        let layout = runs.split(1).layout.expect("it splits");
        assert_eq!(steps_of(&runs, &layout), once(&runs));
        let refused = runs.split(0);
        assert!(refused.layout.is_none());
        assert_eq!(refused.split, Split::OverLimit);
    }

    /// Deciding looks at each run once and at no more copies than the limit: at
    /// `count` and at twice as many makings beside one another, loops in one
    /// another, and heads a frame arrives at, in one another and beside one
    /// another.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn deciding_is_bounded_by_the_runs_and_the_limit() {
        let makings = |count: usize| Sequence(vec![rare(); count]);
        let loops = |count: usize| {
            (0..count).fold(rare(), |inner, _| {
                Repeat(Box::new(Sequence(vec![Steps(1), inner, Steps(1)])))
            })
        };
        let beside = |count: usize| Sequence(vec![Repeat(Box::new(Steps(3))); count]);
        type Shape<'shape> = &'shape dyn Fn(usize) -> Code;
        let shapes: [(&str, Shape<'_>, bool); 4] = [
            ("makings", &makings, false),
            ("loops", &loops, false),
            ("heads in one another", &loops, true),
            ("heads beside one another", &beside, true),
        ];
        for (name, shape, arrives) in shapes {
            for limit in [1, 2_000] {
                for count in [32, 64, 128] {
                    let (mut runs, heads) = runs_of(&shape(count));
                    if arrives {
                        runs.arrivals = heads;
                    }
                    let decided = runs.split(limit);
                    let limit = usize::try_from(limit).expect("small");
                    let bound = runs.runs.len() + limit + 2;
                    assert!(
                        decided.looked_at <= bound,
                        "{name} {count}: {} {bound}",
                        decided.looked_at
                    );
                }
            }
        }
    }

    /// Nothing is laid out again where the body makes no block, whatever an
    /// inlined scope does, and what lies before a making is laid out once.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn only_what_follows_a_making_is_laid_out_again() {
        let (runs, _) = runs_of(&Repeat(Box::new(Sequence(vec![
            Inline(Box::new(rare())),
            Steps(5),
        ]))));
        let decided = runs.split(1_000);
        assert_eq!(decided.split, Split::Never);
        assert!(decided.layout.is_none());
        let (runs, _) = runs_of(&Sequence(vec![Steps(100), rare(), Steps(7)]));
        let layout = runs.split(1_000).layout.expect("it splits");
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        assert_eq!(steps_of(&runs, &layout), once + 7);
    }

    /// One step over what its ways need refuses a body, and what they need is
    /// enough.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_body_splits_up_to_the_limit_and_no_further() {
        let code = Repeat(Box::new(Sequence(vec![rare(), Steps(20)])));
        let (runs, _) = runs_of(&code);
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        let layout = runs.split(u64::MAX).layout.expect("it splits");
        let added = steps_of(&runs, &layout) - once;
        assert!(added > 20, "{added}");
        assert_eq!(runs.split(added).split, Split::Ways);
        let refused = runs.split(added - 1);
        assert_eq!(refused.split, Split::OverLimit);
        assert!(refused.layout.is_none());
    }

    /// A head a frame that shares may arrive at has a choice and a sharing laid
    /// out before it where a way that shares nothing enters its loop, and both
    /// count.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn the_choice_before_a_head_a_frame_arrives_at_counts_against_the_limit() {
        let code = Repeat(Box::new(Sequence(vec![
            rare(),
            Repeat(Box::new(Steps(20))),
        ])));
        let (mut runs, heads) = runs_of(&code);
        runs.arrivals.push(heads[0]);
        let once: u64 = runs.runs.iter().map(|run| run.steps as u64).sum();
        let layout = runs.split(u64::MAX).layout.expect("it splits");
        let choices = (layout.iter())
            .filter(|placed| matches!(placed.holds, Holds::Fork { .. }))
            .count();
        assert_eq!(choices, 1, "{layout:?}");
        let added = steps_of(&runs, &layout) - once;
        assert_eq!(runs.split(added).split, Split::Ways);
        let refused = runs.split(added - 1);
        assert_eq!(refused.split, Split::OverLimit);
        assert!(refused.layout.is_none());

        // The body begins with the head.
        let mut runs = runs_of(&Steps(20)).0;
        runs.runs[1].successors.push(0);
        runs.arrivals.push(0);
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

    /// Twice the makings beside one another, alone and in a loop each, are twice
    /// the steps; loops in one another add a copy a loop.
    // spec: vm.machine.shared-variable-in-its-slot
    #[test]
    fn a_layout_grows_with_its_makings() {
        let making = || Sequence(vec![rare(), Steps(4)]);
        let shapes = [
            ("in one scope", making()),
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
    }
}
