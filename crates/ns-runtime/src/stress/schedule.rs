//! When a paced stress mode acts: the schedules, what each is fed and how
//! densely it fires, and the one the three modes that act on the heap share.
//! Debug builds only.

use super::{DrawnFor, Draws, Timing};

/// How a stress schedule spreads its work over the safepoints: at every
/// safepoint while the size it is fed is at most `floor`, and above it once
/// the safepoints since the schedule last fired reach the size over
/// `budget`, rounded up -- about `budget` units of work per safepoint on
/// average. A mode's work at a firing is proportional to the traced size
/// (a move, a collection's compaction, the remembered set's verification),
/// to the stack (a stop's reading) or to the program's code (a compaction
/// of the code zone), and each schedule is fed the size its firing costs,
/// in the traced size's unit: firing at literally every safepoint is
/// quadratic in a deep recursion or a long program; pacing by size is what a
/// real collector's allocation-driven trigger does. Fixed-frequency
/// stress modes (HotSpot's `ScavengeALotInterval`, SpiderMonkey's
/// `JS_GC_ZEAL` frequency) would take coverage from small programs to spare
/// large ones (`docs/design/memory.md`, "The stress mode `MOVE_OBJECTS`").
#[derive(Clone, Copy)]
pub(crate) struct Pacing {
    /// The size up to which every safepoint fires.
    pub(crate) floor: usize,
    /// The work spent per safepoint, on average, above the floor.
    pub(crate) budget: usize,
}

impl Pacing {
    /// `MOVE_OBJECTS`'s, `COLLECT_NURSERY`'s and that of the schedule the heap's
    /// modes share: every safepoint up to a traced size of 2,000, which a
    /// program that allocated little stays within -- the shipped world alone
    /// traces about 1,000 -- and above it a budget of 250.
    /// Measured over the goldens, 427 of 529 are then stressed at nine
    /// safepoints in ten or more, where a floor and budget of 1,000 stressed 21
    /// so, at 0.44 of that schedule's work: the floor decoupled from the budget
    /// keeps every small program's coverage whole and takes a quarter of a
    /// large program's.
    pub(crate) const HEAP_WALK: Pacing = Pacing {
        floor: 2_000,
        budget: 250,
    };

    /// The pacing of every other paced mode -- `COLLECT_HEAP`,
    /// `SUSPEND_FRAMES`, `COMPACT_CODE`, `PAUSE_DEBUGGER` and `STEP_DEBUGGER`:
    /// floor and budget alike, 1,000. The stress mode `COMPACT_CODE` is fed
    /// what a compaction walks (`code_zone_size`), which the global cache's
    /// 1,024 rows alone put at 4,096, so that no program lies within its floor:
    /// a compaction at every safepoint would free every baseline body before it
    /// spent its optimization budget, and the mode would never meet the
    /// optimized code it is there to move.
    pub(crate) const STANDARD: Pacing = Pacing {
        floor: 1_000,
        budget: 1_000,
    };

    /// Whether a schedule `safepoints_since_fired` safepoints after its last
    /// firing, this one counted, fires for a size of `size`, its wait being
    /// `wait`.
    fn due(self, safepoints_since_fired: usize, size: usize, wait: Wait) -> bool {
        let safepoints = safepoints_since_fired as u128;
        let times = u128::from(wait.times);
        if size <= self.floor {
            return safepoints >= times;
        }
        // No product of these passes 2^127.
        safepoints * self.budget as u128 * u128::from(WHOLE_WAIT)
            >= size as u128 * u128::from(wait.share) * times
    }
}

/// How long a schedule waits for its next firing, against the wait its
/// `Pacing` gives.
#[derive(Clone, Copy)]
struct Wait {
    /// How many times as long: 1, or under thin pacing what was drawn.
    times: u64,
    /// The share of the wait above the floor that is waited, in
    /// `WHOLE_WAIT`ths: all of it, or with a seed what was drawn.
    share: u64,
}

/// A whole wait's share (`Wait::share`).
const WHOLE_WAIT: u64 = 1_024;

/// How many times a schedule fires at its dense pacing before thin pacing
/// draws longer waits (`NS_NEXT_STRESS_PACING=thin`): enough that a short
/// program meets every one of its safepoints as it does under dense pacing, so
/// that what thin pacing leaves out are a long program's repetitions.
const DENSE_FIRINGS: usize = 2_000;

/// The longest wait thin pacing draws, in dense waits; 16 on average.
const LONGEST_THIN_WAIT: u64 = 31;

/// What a stress schedule decides the turns of: a mode, or the three that act
/// on the heap together.
#[derive(Clone, Copy)]
pub(crate) enum Scheduled {
    HeapTogether,
    MoveObjects,
    CollectHeap,
    CollectNursery,
    SuspendFrames,
    CompactCode,
    LeaveCallers,
    PauseDebugger,
    StepDebugger,
}

impl Scheduled {
    fn pacing(self) -> Pacing {
        match self {
            Scheduled::HeapTogether | Scheduled::MoveObjects | Scheduled::CollectNursery => {
                Pacing::HEAP_WALK
            }
            Scheduled::CollectHeap
            | Scheduled::SuspendFrames
            | Scheduled::CompactCode
            | Scheduled::LeaveCallers
            | Scheduled::PauseDebugger
            | Scheduled::StepDebugger => Pacing::STANDARD,
        }
    }

    /// Which of a seed's sequences the schedule draws from: one of its own, or
    /// two modes on together would wait alike.
    fn sequence(self) -> DrawnFor {
        DrawnFor::Schedule(self as u8)
    }
}

/// How many times `PAUSE_DEBUGGER`'s schedule counts each word of the
/// stack beside the traced size (`size_with_stack`): a stop reads every
/// frame's variables and their values' first children, measured at 70 to
/// 180 ns per stack word in a debug build, several times a move's cost per
/// traced unit, while the traced size counts a stack word once.
pub(crate) const PAUSE_STACK_WEIGHT: usize = 8;

/// How many traced units `COMPACT_CODE`'s schedule counts each cell
/// and each body a compaction walks (`World::code_zone_work`,
/// `code_zone_size`). Measured in a debug build on the generated number
/// differentials, the programs heavy in code and light in heap this pacing
/// is for: a firing costs 16 to 29 ns per cell and body -- the compaction
/// itself 11 to 15, the rest the recompiles of the bodies it freed and the
/// safepoints they ask for -- where a move of the same program costs 8 to 9
/// ns per traced unit, 13 counting what follows it: 1.2 to 3.3 times. The
/// budget bounds each safepoint's work, so the weight takes the costliest
/// program's ratio, rounded up.
pub(crate) const CODE_ZONE_WEIGHT: usize = 4;

/// The size a schedule of stops is fed: the traced size, with the stack's
/// `stack_words` counted `weight` times more, since every stop reads the
/// whole stack -- `PAUSE_DEBUGGER`'s (`PAUSE_STACK_WEIGHT`) and
/// `STEP_DEBUGGER`'s, whose burst reads it at each of its steps
/// (`debugger::STEP_DEBUGGER_BURST`). A deep stack's stops come as much
/// rarer as they cost more; a shallow program's are paced by its heap.
pub(crate) fn size_with_stack(traced_size: usize, stack_words: usize, weight: usize) -> usize {
    traced_size.saturating_add(weight.saturating_mul(stack_words))
}

/// The size `COMPACT_CODE`'s schedule is fed: the cells and bodies a
/// compaction walks (`World::code_zone_work`), each `CODE_ZONE_WEIGHT`
/// traced units, and the stack's `stack_words` once each, as the traced
/// size counts them, since the compaction walks every activation to keep
/// the bodies they run -- measured at 1.6 ns per stack word in a debug
/// build, below a move's cost per traced unit. Without the stack a deep
/// recursion would compact at every safepoint, each compaction walking
/// all of it.
pub(crate) fn code_zone_size(code_zone_work: usize, stack_words: usize) -> usize {
    code_zone_work
        .saturating_mul(CODE_ZONE_WEIGHT)
        .saturating_add(stack_words)
}

/// `MOVE_OBJECTS`'s schedule, and the safepoints it was asked at.
pub(crate) struct MoveObjectsStress {
    pub(super) schedule: StressSchedule,
    /// Every safepoint taken since the mode was turned on, moved at or
    /// not. For tests (`Interpreter::stress_safepoints`).
    pub(crate) safepoints: usize,
}

impl MoveObjectsStress {
    pub(crate) fn new(schedule: StressSchedule) -> MoveObjectsStress {
        MoveObjectsStress {
            schedule,
            safepoints: 0,
        }
    }

    pub(super) fn restart(&mut self) {
        self.schedule.restart();
        self.safepoints = 0;
    }
}

/// `COLLECT_NURSERY`'s schedule, and what its scavenges found.
pub(crate) struct CollectNurseryStress {
    pub(super) schedule: StressSchedule,
    /// Its scavenges that found an object in eden. For tests
    /// (`Interpreter::stress_filled_scavenges`): only such a one can lose an
    /// object a store hid from it.
    pub(crate) filled: usize,
}

impl CollectNurseryStress {
    pub(crate) fn new(schedule: StressSchedule) -> CollectNurseryStress {
        CollectNurseryStress {
            schedule,
            filled: 0,
        }
    }

    pub(super) fn restart(&mut self) {
        self.schedule.restart();
        self.filled = 0;
    }
}

/// `PAUSE_DEBUGGER`'s schedule, and what its stops found.
pub(crate) struct PauseDebuggerStress {
    pub(crate) schedule: StressSchedule,
    /// Its stops where a collection was asked for, which read the stack and
    /// evaluated nothing. For tests
    /// (`Interpreter::stress_pauses_ahead_of_a_collection`).
    pub(crate) ahead_of_a_collection: usize,
}

impl PauseDebuggerStress {
    pub(crate) fn new(schedule: StressSchedule) -> PauseDebuggerStress {
        PauseDebuggerStress {
            schedule,
            ahead_of_a_collection: 0,
        }
    }

    pub(super) fn restart(&mut self) {
        self.schedule.restart();
        self.ahead_of_a_collection = 0;
    }
}

/// The schedule of a paced stress mode, or of the heap's modes together, by its
/// `Pacing` (`Scheduled::pacing`): `Pacing::HEAP_WALK` for `COLLECT_NURSERY` as
/// for `MOVE_OBJECTS`, since the walk of the old space that verifies the
/// remembered set before each scavenge is proportional to the traced size as a
/// move is, and `Pacing::STANDARD` for the other modes -- `COMPACT_CODE`'s fed
/// what a compaction walks rather than the traced size (`code_zone_size`).
///
/// Its waits are the pacing's own unless the environment says otherwise
/// (`stress::Timing`): with a seed each wait above the floor is drawn between
/// half and one and a half times as long, so that another seed meets other
/// safepoints at the same density, and under thin pacing, past
/// `DENSE_FIRINGS`, each wait is drawn 1 to `LONGEST_THIN_WAIT` times as long.
/// Drawn at a firing, so that a safepoint's decision is constant work.
pub(crate) struct StressSchedule {
    scheduled: Scheduled,
    timing: Timing,
    /// What its waits, and a shared schedule's actions, are drawn from.
    draws: Draws,
    /// The wait under way.
    wait: Wait,
    /// Whether it fires at every safepoint, whatever its pacing and `timing`
    /// say (`StressSchedule::at_every_safepoint`).
    at_every_safepoint: bool,
    safepoints_since_fired: usize,
    /// How many times this schedule has actually fired since the mode was
    /// turned on -- incremented only when `due` answers `true`, never
    /// merely on a safepoint taken, and in a mode that acts on the heap also
    /// when the shared schedule draws it. `Interpreter::moves` cannot stand in
    /// for this: an ordinary collection or scavenge advances it too, so it
    /// cannot tell "the stress mode worked" from "something else did". What
    /// `Stress::count` answers for a paced mode: without this, a schedule whose
    /// `due` always answered `false` would still pass every existing
    /// assertion -- the gate would be a no-op that stays green.
    pub(crate) fired: usize,
}

impl StressSchedule {
    /// A schedule that has not fired yet, timed as the environment says.
    pub(crate) fn new(scheduled: Scheduled) -> StressSchedule {
        StressSchedule::timed(scheduled, Timing::from_env())
    }

    /// A schedule that has not fired yet of a mode a host switches on, timed by
    /// its pacing alone whatever the environment says: a test that switches a
    /// mode asserts what the mode's own schedule does, and asserts the same
    /// under every seed.
    pub(crate) fn switched(scheduled: Scheduled) -> StressSchedule {
        StressSchedule::timed(scheduled, Timing::DENSE)
    }

    /// A schedule that fires at every safepoint, whatever the size it is fed:
    /// for a run held to what another may have done at any safepoint.
    pub(crate) fn at_every_safepoint(scheduled: Scheduled) -> StressSchedule {
        StressSchedule {
            at_every_safepoint: true,
            ..StressSchedule::switched(scheduled)
        }
    }

    /// `new`, timed by `timing`.
    fn timed(scheduled: Scheduled, timing: Timing) -> StressSchedule {
        let mut schedule = StressSchedule {
            scheduled,
            timing,
            draws: timing.draws(scheduled.sequence()),
            wait: Wait {
                times: 1,
                share: WHOLE_WAIT,
            },
            at_every_safepoint: false,
            safepoints_since_fired: 0,
            fired: 0,
        };
        schedule.wait = schedule.draw_wait();
        schedule
    }

    /// Starts afresh, as if it had not fired yet, timed as before.
    pub(crate) fn restart(&mut self) {
        *self = StressSchedule {
            at_every_safepoint: self.at_every_safepoint,
            ..StressSchedule::timed(self.scheduled, self.timing)
        };
    }

    /// Counts one safepoint and answers whether the schedule fires there,
    /// fed `size`.
    pub(crate) fn due(&mut self, size: usize) -> bool {
        self.safepoints_since_fired += 1;
        let pacing = self.scheduled.pacing();
        if !self.at_every_safepoint && !pacing.due(self.safepoints_since_fired, size, self.wait) {
            return false;
        }
        self.safepoints_since_fired = 0;
        self.fired += 1;
        self.wait = self.draw_wait();
        true
    }

    /// The wait for the next firing, which draws nothing where neither a seed
    /// nor thin pacing asks for a draw.
    fn draw_wait(&mut self) -> Wait {
        let thin = self.timing.thin && self.fired >= DENSE_FIRINGS;
        Wait {
            times: if thin {
                1 + self.draws.below(LONGEST_THIN_WAIT)
            } else {
                1
            },
            share: if self.timing.seed.is_some() {
                WHOLE_WAIT / 2 + self.draws.below(WHOLE_WAIT + 1)
            } else {
                WHOLE_WAIT
            },
        }
    }
}

/// The stress modes that act on the heap: `MOVE_OBJECTS`, `COLLECT_HEAP` and
/// `COLLECT_NURSERY`. One that is on alone acts at the safepoints of its own
/// schedule. Two or three share one, each of whose firings has a single one of
/// them act, drawn by `HEAP_WEIGHTS`: with a schedule each, a collection would
/// empty the nursery right before the scavenge that looks for what a store
/// missed, and their work would add up (`docs/design/memory.md`, "The heap's
/// modes together"). Debug builds only.
pub(crate) struct HeapStress {
    /// `MOVE_OBJECTS`'s schedule, when it is on.
    pub(crate) move_objects: Option<MoveObjectsStress>,
    /// `COLLECT_HEAP`'s schedule, when it is on: a full collection at the
    /// safepoints its schedule picks, paced like the stress mode `MOVE_OBJECTS`
    /// since a collection's cost is proportional to the traced size too
    /// (`docs/design/memory.md`, "The gates the collector needs").
    pub(crate) collect_heap: Option<StressSchedule>,
    /// `COLLECT_NURSERY`'s schedule, when it is on: a check of the remembered
    /// set and a scavenge at the safepoints its schedule picks, paced like the
    /// stress mode `COLLECT_HEAP` since the check walks the old space.
    pub(crate) collect_nursery: Option<CollectNurseryStress>,
    /// The schedule two or three of them share.
    pub(crate) together: StressSchedule,
}

/// What a mode that acts on the heap does at a safepoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeapAction {
    /// `MOVE_OBJECTS`'s: everything moves.
    Move,
    /// `COLLECT_HEAP`'s: a full collection.
    Collect,
    /// `COLLECT_NURSERY`'s: the remembered set verified, then a scavenge.
    Scavenge,
}

/// How often the shared schedule draws each action against the others that are
/// on: a scavenge twice as often as either other, since one that follows a
/// scavenge or a collection closely finds little in eden.
const HEAP_WEIGHTS: [(HeapAction, u64); 3] = [
    (HeapAction::Move, 1),
    (HeapAction::Collect, 1),
    (HeapAction::Scavenge, 2),
];

impl HeapStress {
    /// Whether the mode that does `action` is on.
    fn is_on(&self, action: HeapAction) -> bool {
        match action {
            HeapAction::Move => self.move_objects.is_some(),
            HeapAction::Collect => self.collect_heap.is_some(),
            HeapAction::Scavenge => self.collect_nursery.is_some(),
        }
    }

    /// How many of the modes are on.
    pub(super) fn modes_on(&self) -> usize {
        let HeapStress {
            move_objects,
            collect_heap,
            collect_nursery,
            together: _,
        } = self;
        usize::from(move_objects.is_some())
            + usize::from(collect_heap.is_some())
            + usize::from(collect_nursery.is_some())
    }

    /// Counts one safepoint, whose traced size is `traced_size`, and answers
    /// what one of the modes does there: the one that is on alone by its own
    /// schedule, or the one drawn where the shared schedule fires, which is
    /// counted as a firing of its own. A `COLLECT_HEAP` that acts at every
    /// safepoint shares with no other.
    pub(crate) fn due(&mut self, traced_size: usize) -> Option<HeapAction> {
        if let Some(moves) = &mut self.move_objects {
            moves.safepoints += 1;
        }
        if let Some(schedule) = &mut self.collect_heap
            && schedule.at_every_safepoint
        {
            schedule.due(traced_size);
            return Some(HeapAction::Collect);
        }
        if self.modes_on() > 1 {
            if !self.together.due(traced_size) {
                return None;
            }
            let action = self.draw();
            self.schedule_of(action)
                .expect("internal: a mode that is off was drawn")
                .fired += 1;
            return Some(action);
        }
        HEAP_WEIGHTS
            .into_iter()
            .map(|(action, _)| action)
            .find(|action| {
                self.schedule_of(*action)
                    .is_some_and(|schedule| schedule.due(traced_size))
            })
    }

    /// The schedule of the mode that does `action`, when it is on.
    fn schedule_of(&mut self, action: HeapAction) -> Option<&mut StressSchedule> {
        match action {
            HeapAction::Move => self.move_objects.as_mut().map(|moves| &mut moves.schedule),
            HeapAction::Collect => self.collect_heap.as_mut(),
            HeapAction::Scavenge => self
                .collect_nursery
                .as_mut()
                .map(|scavenges| &mut scavenges.schedule),
        }
    }

    /// Draws one of the modes that are on, by `HEAP_WEIGHTS`.
    fn draw(&mut self) -> HeapAction {
        let weights = HEAP_WEIGHTS
            .map(|(action, weight)| (action, if self.is_on(action) { weight } else { 0 }));
        let mut ticket = self
            .together
            .draws
            .below(weights.iter().map(|(_, weight)| weight).sum());
        for (action, weight) in weights {
            if ticket < weight {
                return action;
            }
            ticket -= weight;
        }
        unreachable!("internal: a ticket lies below the weights' sum")
    }

    /// Starts the shared schedule afresh once a host has turned one of the
    /// modes on or off: timed by its pacing alone while a mode a host turned on
    /// is (`StressSchedule::switched`), and as the environment says, which
    /// timed the others, once none is left.
    pub(crate) fn restart_together(&mut self) {
        let mut timing = None;
        for (action, _) in HEAP_WEIGHTS {
            let Some(schedule) = self.schedule_of(action) else {
                continue;
            };
            if schedule.timing == Timing::DENSE {
                timing = Some(Timing::DENSE);
                break;
            }
            timing = Some(schedule.timing);
        }
        // With none on, nothing asks the schedule before the next is.
        let timing = timing.unwrap_or(self.together.timing);
        self.together = StressSchedule::timed(Scheduled::HeapTogether, timing);
    }

    /// Starts every schedule afresh, each mode left on or off as it is.
    pub(super) fn restart(&mut self) {
        let HeapStress {
            move_objects,
            collect_heap,
            collect_nursery,
            together,
        } = self;
        if let Some(moves) = move_objects {
            moves.restart();
        }
        if let Some(schedule) = collect_heap {
            schedule.restart();
        }
        if let Some(scavenges) = collect_nursery {
            scavenges.restart();
        }
        together.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The schedule of `scheduled` without what the environment says.
    fn dense(scheduled: Scheduled) -> StressSchedule {
        StressSchedule::timed(scheduled, Timing::DENSE)
    }

    #[test]
    fn a_heap_within_the_floor_moves_at_every_safepoint() {
        let mut stress = dense(Scheduled::MoveObjects);
        for _ in 0..10 {
            assert!(stress.due(Pacing::HEAP_WALK.floor));
        }
    }

    /// Past the floor, a move comes once the safepoints since the last one
    /// reach the traced size over the budget, rounded up -- 9 for a size of
    /// the floor and one, 11 for ten budgets and one past the floor -- so
    /// a move's cost, proportional to the size, is spread over as many
    /// safepoints.
    #[test]
    fn a_heap_past_the_floor_moves_once_per_its_size_over_the_budget() {
        let mut stress = dense(Scheduled::MoveObjects);
        let size = Pacing::HEAP_WALK.floor + 1;
        let due: Vec<bool> = (0..18).map(|_| stress.due(size)).collect();
        assert_eq!(due.iter().filter(|due| **due).count(), 2);
        assert!(due[8] && due[17]);
        let mut stress = dense(Scheduled::MoveObjects);
        let size = 10 * Pacing::HEAP_WALK.budget + 1;
        let due: Vec<bool> = (0..22).map(|_| stress.due(size)).collect();
        assert_eq!(due.iter().filter(|due| **due).count(), 2);
        assert!(due[10] && due[21]);
    }

    /// The floor and the budget are two numbers: below the floor every
    /// safepoint fires whatever the budget, and the standard pacing keeps
    /// both at 1,000, so that a size between them fires at every
    /// safepoint under the heap walk's pacing and at every second under
    /// the standard one.
    #[test]
    fn the_floor_and_the_budget_pace_apart() {
        let mut heap_walk = dense(Scheduled::CollectNursery);
        let mut standard = dense(Scheduled::CollectHeap);
        let size = 1_500;
        let heap_walk_fired = (0..10).filter(|_| heap_walk.due(size)).count();
        let standard_fired = (0..10).filter(|_| standard.due(size)).count();
        assert_eq!((heap_walk_fired, standard_fired), (10, 5));
        assert_eq!((heap_walk.fired, standard.fired), (10, 5));
        let mut standard = dense(Scheduled::CollectHeap);
        assert!((0..10).all(|_| standard.due(Pacing::STANDARD.floor)));
    }

    /// `COMPACT_CODE`'s schedule is fed its cells and bodies, weighted, and its
    /// stack: even the global cache's 1,024 rows alone lie above the floor, so
    /// that a small program compacts at about every fifth safepoint, and a
    /// program of 10,000, heavy in code however little it allocates, or one as
    /// deep in recursion, once per its size over the budget.
    #[test]
    fn the_zone_schedule_is_paced_by_what_a_compaction_walks() {
        let small = code_zone_size(1_024, 0);
        assert_eq!(small, 1_024 * CODE_ZONE_WEIGHT);
        assert!(small > Pacing::STANDARD.floor);
        let mut schedule = dense(Scheduled::CollectHeap);
        let fired = (0..10).filter(|_| schedule.due(small)).count();
        assert_eq!(fired, 2);
        for size in [code_zone_size(10_000, 0), code_zone_size(1_000, 100_000)] {
            let mut schedule = dense(Scheduled::CollectHeap);
            let safepoints = size.div_ceil(Pacing::STANDARD.budget);
            let fired = (0..2 * safepoints).filter(|_| schedule.due(size)).count();
            assert_eq!(fired, 2);
        }
        assert_eq!(code_zone_size(usize::MAX, 1), usize::MAX);
    }

    /// A stop's schedule is fed the stack's words, weighted, beside the
    /// traced size: a deep stack's stops come rarer than its heap alone
    /// would pace them.
    #[test]
    fn a_deep_stack_spaces_the_stops_out() {
        assert_eq!(size_with_stack(1_000, 0, PAUSE_STACK_WEIGHT), 1_000);
        let size = size_with_stack(1_000, 1_000, PAUSE_STACK_WEIGHT);
        assert_eq!(size, 9_000);
        let mut schedule = dense(Scheduled::CollectHeap);
        let fired = (0..18).filter(|_| schedule.due(size)).count();
        assert_eq!(fired, 2);
        assert_eq!(
            size_with_stack(usize::MAX, 1, PAUSE_STACK_WEIGHT),
            usize::MAX
        );
    }

    /// Sizes below, between and above every floor, a different one at each
    /// safepoint.
    fn sizes() -> impl Iterator<Item = usize> {
        (0..).map(|safepoint: usize| 500 + safepoint * 37 % 9_000)
    }

    /// The heap's modes, those of `modes` switched on, timed by `timing`.
    fn heap_stress(modes: &[HeapAction], timing: Timing) -> HeapStress {
        let schedule = |action, scheduled| {
            modes
                .contains(&action)
                .then(|| StressSchedule::timed(scheduled, timing))
        };
        HeapStress {
            move_objects: schedule(HeapAction::Move, Scheduled::MoveObjects)
                .map(MoveObjectsStress::new),
            collect_heap: schedule(HeapAction::Collect, Scheduled::CollectHeap),
            collect_nursery: schedule(HeapAction::Scavenge, Scheduled::CollectNursery)
                .map(CollectNurseryStress::new),
            together: StressSchedule::timed(Scheduled::HeapTogether, timing),
        }
    }

    const EVERY_ACTION: [HeapAction; 3] =
        [HeapAction::Move, HeapAction::Collect, HeapAction::Scavenge];

    /// What the heap's modes, all on, do at each of 20,000 safepoints.
    fn actions(timing: Timing) -> Vec<Option<HeapAction>> {
        let mut stress = heap_stress(&EVERY_ACTION, timing);
        sizes().take(20_000).map(|size| stress.due(size)).collect()
    }

    /// The heap's modes the environment switches on act by its timing again
    /// once every mode a host turned on beside them is off, and by their pacing
    /// alone while one is on.
    #[test]
    fn the_shared_schedule_is_the_environments_again_once_no_host_mode_is_on() {
        let timing = Timing {
            thin: true,
            seed: Some(7),
        };
        let left = [HeapAction::Move, HeapAction::Scavenge];
        let acts = |stress: &mut HeapStress| -> Vec<Option<HeapAction>> {
            sizes().take(20_000).map(|size| stress.due(size)).collect()
        };
        let mut stress = heap_stress(&left, timing);
        stress.collect_heap = Some(StressSchedule::switched(Scheduled::CollectHeap));
        stress.restart_together();
        assert_eq!(acts(&mut stress), actions(Timing::DENSE));

        stress.collect_heap = None;
        stress.restart_together();
        assert_eq!(acts(&mut stress), acts(&mut heap_stress(&left, timing)));
    }

    /// Without a seed and with dense pacing, a heap mode on alone acts where
    /// its floor and its budget say and nowhere else.
    #[test]
    fn a_heap_mode_alone_keeps_its_schedule() {
        for (action, floor, budget) in [
            (HeapAction::Move, 2_000, 250),
            (HeapAction::Collect, 1_000, 1_000),
            (HeapAction::Scavenge, 2_000, 250),
        ] {
            let mut stress = heap_stress(&[action], Timing::DENSE);
            let mut since = 0;
            for size in sizes().take(20_000) {
                since += 1;
                let expected = size <= floor || since * budget >= size;
                if expected {
                    since = 0;
                }
                assert_eq!(stress.due(size), expected.then_some(action));
            }
        }
    }

    /// Any two or all three of the heap's modes act by one schedule, paced as
    /// `MOVE_OBJECTS`'s, each about as often as its weight says and counted as
    /// its own firing.
    #[test]
    fn the_heap_s_modes_share_the_firings_by_their_weights() {
        for modes in [
            &EVERY_ACTION[..],
            &EVERY_ACTION[..2],
            &EVERY_ACTION[1..],
            &[HeapAction::Move, HeapAction::Scavenge],
        ] {
            let mut stress = heap_stress(modes, Timing::DENSE);
            let mut alone = dense(Scheduled::MoveObjects);
            let mut counts = [0_usize; 3];
            for size in sizes().take(20_000) {
                let action = stress.due(size);
                assert_eq!(action.is_some(), alone.due(size));
                if let Some(action) = action {
                    counts[action as usize] += 1;
                }
            }
            let weight_of = |action| {
                HEAP_WEIGHTS
                    .iter()
                    .find(|(weighted, _)| *weighted == action)
                    .map_or(0, |(_, weight)| *weight)
            };
            let weights: u64 = modes.iter().copied().map(weight_of).sum();
            for action in EVERY_ACTION {
                let count = counts[action as usize];
                let fired = stress.schedule_of(action).map(|schedule| schedule.fired);
                assert_eq!(fired, modes.contains(&action).then_some(count));
                if modes.contains(&action) {
                    let expected = alone.fired as u64 * weight_of(action) / weights;
                    assert!(
                        (count as u64).abs_diff(expected) * 10 < expected,
                        "{action:?} acted {count} times of {expected}, of {modes:?}"
                    );
                }
            }
        }
    }

    /// How many safepoints each of `firings` firings of `schedule` came after
    /// the one before, at `size`.
    fn waits(schedule: &mut StressSchedule, size: usize, firings: usize) -> Vec<usize> {
        (0..firings)
            .map(|_| 1 + (0..).take_while(|_| !schedule.due(size)).count())
            .collect()
    }

    #[test]
    fn thin_pacing_is_dense_for_the_first_2_000_firings() {
        let thin = Timing {
            thin: true,
            ..Timing::DENSE
        };
        for (size, dense_wait) in [(500, 1), (10_000, 10)] {
            let mut schedule = StressSchedule::timed(Scheduled::CompactCode, thin);
            let waited = waits(&mut schedule, size, 4_000);
            let (first, drawn) = waited.split_at(2_000);
            assert!(first.iter().all(|wait| *wait == dense_wait));
            assert!(
                drawn
                    .iter()
                    .all(|wait| (dense_wait..=31 * dense_wait).contains(wait))
            );
            for times in [1, 16, 31] {
                assert!(drawn.contains(&(times * dense_wait)), "{times} times");
            }
        }
    }

    #[test]
    fn a_seed_repeats_every_draw() {
        for thin in [false, true] {
            let seeded = |seed| Timing {
                thin,
                seed: Some(seed),
            };
            for seed in [0, 1, u64::MAX] {
                assert_eq!(actions(seeded(seed)), actions(seeded(seed)));
                assert_ne!(actions(seeded(seed)), actions(seeded(2)));
            }
        }
    }

    #[test]
    fn without_a_seed_the_draws_are_the_constant_s() {
        for thin in [false, true] {
            let unseeded = Timing { thin, seed: None };
            assert_eq!(actions(unseeded), actions(unseeded));
        }
        // The first actions of the constant's sequence, which every run without
        // a seed repeats.
        let first: Vec<HeapAction> = actions(Timing::DENSE)
            .into_iter()
            .flatten()
            .take(8)
            .collect();
        use HeapAction::{Collect, Move, Scavenge};
        assert_eq!(
            first,
            [
                Scavenge, Scavenge, Scavenge, Scavenge, Move, Scavenge, Collect, Scavenge
            ]
        );
    }

    /// A seed draws a wait above the floor evenly between half and one and a
    /// half times the dense one, so that the density stays; within the floor
    /// every safepoint still fires.
    #[test]
    fn a_seed_spreads_the_waits_and_keeps_their_density() {
        let seeded = Timing {
            thin: false,
            seed: Some(5),
        };
        let mut schedule = StressSchedule::timed(Scheduled::SuspendFrames, seeded);
        assert!(
            waits(&mut schedule, 1_000, 100)
                .iter()
                .all(|wait| *wait == 1)
        );
        // One wait was drawn before the size changed; all are as wide.
        let waited = waits(&mut schedule, 100_000, 4_000);
        assert!(waited.iter().all(|wait| (50..=150).contains(wait)));
        let mean = waited.iter().sum::<usize>() / waited.len();
        assert!((97..=103).contains(&mean), "a mean wait of {mean}");
        assert!(waited.iter().any(|wait| *wait < 55) && waited.iter().any(|wait| *wait > 145));
    }

    /// Two modes on together draw their waits apart.
    #[test]
    fn two_schedules_of_a_seed_wait_apart() {
        let seeded = Timing {
            thin: true,
            seed: Some(5),
        };
        let drawn = |scheduled| waits(&mut StressSchedule::timed(scheduled, seeded), 100_000, 50);
        assert_ne!(
            drawn(Scheduled::SuspendFrames),
            drawn(Scheduled::CompactCode)
        );
    }

    /// Started afresh a schedule repeats its draws, so that a program's turns
    /// do not depend on what the boot drew.
    #[test]
    fn a_restarted_schedule_repeats_its_draws() {
        let timing = Timing {
            thin: true,
            seed: Some(9),
        };
        let mut stress = heap_stress(&EVERY_ACTION, timing);
        let mut run = || {
            let acted: Vec<_> = sizes().take(20_000).map(|size| stress.due(size)).collect();
            stress.restart();
            acted
        };
        assert_eq!(run(), run());
    }
}
