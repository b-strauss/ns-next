//! Ways parted and brought together at random in the compiles of a test, so that
//! what comes after the split meets merges, loops and edges a program would need
//! the right shape for.
//!
//! No rule of the split is bent for it. The ways part wherever they meet, for
//! nothing (`Drawn::salted`): each place is told by a number more for each loop
//! around it, which any way within a turn may change and which a turn ends with,
//! as the sharing of the body's registers is. The copies are each the same code,
//! on a way that says of the frame what it says without them, and a graph so
//! made has its loops' one way in for the reason the split's has. Any two ways of
//! any register's holding something else meet somewhere.

use super::{Decided, Found, Holds, Nest, Runs, Split};
use std::cell::Cell;
use std::collections::HashMap;

/// How many steps more than its limit ways parted for nothing may lay out.
const ROOM: u64 = 1_500;

thread_local! {
    /// What the next compile's ways are parted by, if by any.
    static DRAWN_FROM: Cell<Option<u64>> = const { Cell::new(None) };
    /// How many compiles laid something out more than they would.
    static ALTERED: Cell<usize> = const { Cell::new(0) };
}

/// While it lives, every compile of this thread that splits up to any limit but 0
/// has its ways parted as numbers drawn from its seed say.
pub(crate) struct RandomWays(Option<u64>);

impl RandomWays {
    pub(crate) fn new(seed: u64) -> RandomWays {
        ALTERED.set(0);
        RandomWays(DRAWN_FROM.replace(Some(seed)))
    }

    /// How many compiles laid something out more than they would since it was made.
    pub(crate) fn altered(&self) -> usize {
        ALTERED.get()
    }
}

impl Drop for RandomWays {
    fn drop(&mut self) {
        DRAWN_FROM.set(self.0);
    }
}

/// What one compile's ways are parted by.
pub(in crate::jit::optimizing) struct Drawn(u64);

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

    /// Whether each of `count` steps ends its run though nothing follows from it,
    /// so that ways may part there.
    pub(in crate::jit::optimizing) fn ends(&mut self, count: usize) -> Vec<bool> {
        (0..count).map(|_| self.roll(6) == 0).collect()
    }

    /// What becomes of `runs`, a split of which may lay out `limit` steps, more
    /// than 0, and never more than `room`.
    pub(in crate::jit::optimizing) fn split(
        &mut self,
        runs: &Runs,
        (limit, room): (u64, u64),
    ) -> Decided {
        let (mut decided, found) = runs.decide(limit.min(room));
        let Some(loops) = runs.loops() else {
            return decided;
        };
        let plain = found.unwrap_or_else(|| runs.walk(&loops, false, u64::MAX));
        let most = ROOM.min(room.saturating_sub(plain.added));
        let salted = self.salted(runs, &plain, most);
        if salted.places.len() > plain.places.len() {
            ALTERED.set(ALTERED.get() + 1);
        }
        debug_assert_eq!(salted.splits, decided.split == Split::Ways);
        decided.layout = Some(Runs::ordered(&salted));
        decided
    }

    /// `found` with its ways parted at random, about `most` steps more: a place
    /// for each number each loop around it has there, and one for the body around
    /// them all. A way changes the number of the innermost loop it leads into,
    /// never at a loop's head, where it is 0, and no way that leads out of a
    /// type-case does, whose arms are entered by it alone. Past `most` every such
    /// way ends in the number 0, so that the ways come together again.
    fn salted(&mut self, runs: &Runs, found: &Found, most: u64) -> Found {
        let successors: Vec<&[usize]> = found.successors.iter().map(Vec::as_slice).collect();
        let nest = Nest::find(&successors)
            .expect("internal: a copy of a loop is entered at its head alone");
        let depth = |innermost: Option<usize>| nest.depth(innermost);
        // Where a number is not 0: how many loops lie around, and the number.
        type Salts = Vec<(u32, usize)>;
        let mut salted = Found {
            splits: found.splits,
            ..Found::default()
        };
        let mut places: Vec<(usize, Salts)> = vec![(0, Salts::new())];
        let mut numbers: HashMap<(usize, Salts), usize> = HashMap::from([(places[0].clone(), 0)]);
        while salted.successors.len() < places.len() {
            let (from, salts) = places[salted.successors.len()].clone();
            let (holds, _) = found.places[from];
            salted.places.push(found.places[from]);
            let mut onward = Vec::with_capacity(found.successors[from].len());
            for into in found.successors[from].iter().copied() {
                let mut there = salts.clone();
                let leaves_a_case = matches!(holds, Holds::Run(run) if runs.runs[run].cases);
                // The way of a frame that arrives is its fork's alone, as the
                // split's is, though it leads out of the loops around the fork.
                let arrives = matches!(found.places[into].0, Holds::Share { .. });
                if !leaves_a_case && !arrives {
                    let around = depth(nest.common(from, into));
                    there.retain(|(level, _)| *level <= around);
                    if let Some(back) = nest.goes_back(from, into) {
                        there.retain(|(level, _)| *level < depth(Some(back)));
                    }
                }
                let is_plain =
                    matches!(holds, Holds::Run(_)) && matches!(found.places[into].0, Holds::Run(_));
                if is_plain && !leaves_a_case && nest.headed[into].is_none() {
                    let level = depth(nest.innermost[into]);
                    let drawn = if salted.added >= most {
                        Some(0)
                    } else {
                        (self.roll(4) == 0).then(|| self.roll(3))
                    };
                    if let Some(number) = drawn {
                        there.retain(|(known, _)| *known != level);
                        there.extend((number > 0).then_some((level, number)));
                    }
                }
                let place = (into, there);
                let number = *numbers.entry(place).or_insert_with_key(|place| {
                    places.push(place.clone());
                    if !place.1.is_empty() {
                        salted.added += match found.places[into].0 {
                            Holds::Run(run) => runs.runs[run].steps as u64,
                            Holds::Fork { .. } | Holds::Share { .. } => 1,
                        };
                    }
                    places.len() - 1
                });
                onward.push(number);
            }
            salted.successors.push(onward);
        }
        salted
    }
}
