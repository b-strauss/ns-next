//! The countdown of `FORCE_DEOPTS` and `DISCARD_OPTIMIZED`, and the bodies
//! that sit `DISCARD_OPTIMIZED`'s rounds out: what those modes decide of
//! optimized code. The countdown's word lies among the machine words
//! (`MachineWord::DeoptCountdown`), which the code spends; what it was armed
//! at lies here. In every build, as the modes' hooks are.

#[cfg(ns_jit)]
use std::rc::{Rc, Weak};

use super::{DrawnFor, Draws, Stress};
#[cfg(ns_jit)]
use crate::bytecode::CompiledCode;
use crate::heap::machine_words::{MachineWord, MachineWords};

/// The interrupt points optimized code passes between two rounds of the
/// stress mode `DISCARD_OPTIMIZED` (`Stress::arm_invalidation_count`): enough
/// that the copies installed since the last round run past their entry
/// before they are freed, few enough that a program whose optimized code
/// runs at all -- a golden's few sends -- meets a round, as a hundred did
/// not for most goldens. A body freed often backs off on its own
/// (`StressBackOff`).
const STRESS_INVALIDATION_POINTS: u64 = 10;

/// The most rounds of the stress mode `DISCARD_OPTIMIZED` one body sits out
/// between two invalidations of its copies, as a power of two
/// (`StressBackOff`): a body freed at a round sits out the next one, then
/// two, then four, up to 2 to this power, as an abandoned body's revival
/// backs off (`revival_entries`), so that a body every round would
/// recompile -- a hundred-send body takes a debug build seconds to
/// optimize -- is recompiled a number of times that grows with the
/// logarithm of the run's length until the cap, and every body is still
/// invalidated now and then in a long run.
const MAXIMUM_STRESS_BACK_OFF_DOUBLINGS: u32 = 10;

/// One body's back-off under the stress mode `DISCARD_OPTIMIZED`
/// (`MAXIMUM_STRESS_BACK_OFF_DOUBLINGS`): how many times a round freed its
/// copies, and how many rounds it has sat out since the last.
#[cfg(ns_jit)]
struct StressBackOff {
    code: Weak<CompiledCode>,
    invalidations: u32,
    rounds_sat_out: u32,
}

#[cfg(ns_jit)]
impl StressBackOff {
    /// The back-off of a body no round has met.
    fn of_body(code: &Rc<CompiledCode>) -> StressBackOff {
        StressBackOff {
            code: Rc::downgrade(code),
            invalidations: 0,
            rounds_sat_out: 0,
        }
    }

    /// Whether this round frees the body's copies, counting the round
    /// either way: the first round always does, and each after waits
    /// twice as many rounds as the last, up to the cap.
    fn take_round(&mut self) -> bool {
        let doublings = self
            .invalidations
            .saturating_sub(1)
            .min(MAXIMUM_STRESS_BACK_OFF_DOUBLINGS);
        let wait = if self.invalidations == 0 {
            0
        } else {
            1_u32 << doublings
        };
        if self.rounds_sat_out < wait {
            self.rounds_sat_out += 1;
            return false;
        }
        self.invalidations = self.invalidations.saturating_add(1);
        self.rounds_sat_out = 0;
        true
    }
}

/// The countdowns `FORCE_DEOPTS`'s safepoints draw from
/// (`MachineWord::DeoptCountdown`), the Fibonacci numbers up to 987:
/// small ones, so that the exit falls on every point of a short stretch
/// of optimized code, and large ones, so that it falls deep in a long
/// one too. A forced exit has its activation leave the optimized code, which
/// goes back into it at a loop's head at the earliest, and holds the
/// safepoint that sets the next countdown, so that an activation's n-th
/// point is forced only by a countdown of at least n: a rotation that
/// stopped at 13 would never force an exit past a loop's first few turns,
/// where the values its back edge carries are written back.
const DEOPTIMIZATION_ROTATION: [u64; 15] =
    [1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233, 377, 610, 987];

/// Where the xorshift sequence that draws each safepoint's countdown from
/// `DEOPTIMIZATION_ROTATION` starts unless `NS_NEXT_STRESS_SEED` is set
/// (`Stress::rotate_deoptimization_countdown`), set afresh whenever the
/// mode is turned on, so that a run's forced exits reproduce. Drawn, not
/// walked in order: an order of fixed period locks in step with any
/// activation that spans a multiple of its safepoints, which then starts
/// at the same countdown every time and is never forced at the points
/// the others name.
const DEOPTIMIZATION_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// `FORCE_DEOPTS`'s draws from their start: its own constant's, or a sequence
/// of `seed`.
fn deoptimization_draws(seed: Option<u64>) -> Draws {
    match seed {
        Some(seed) => Draws::from_seed(seed, DrawnFor::ForcedDeoptimizations),
        None => Draws::starting_at(DEOPTIMIZATION_SEED),
    }
}

/// The countdown optimized code spends under `FORCE_DEOPTS` or
/// `DISCARD_OPTIMIZED`.
pub(super) struct Countdown {
    /// The seed the environment names, until a host switches `FORCE_DEOPTS`:
    /// one it turned on draws from the mode's constant
    /// (`Interpreter::set_stress`).
    seed: Option<u64>,
    /// The state of the sequence that draws the next safepoint's countdown from
    /// `DEOPTIMIZATION_ROTATION` (`deoptimization_draws`).
    draws: Draws,
    /// What the last safepoint armed it at, which a forced exit came at
    /// (`JitStatistics::deepest_forced_exit`).
    armed: u64,
}

impl Countdown {
    /// Unarmed, its draws at their start, from the environment's seed.
    pub(super) fn new() -> Countdown {
        let seed = super::seed_from_env();
        Countdown {
            seed,
            draws: deoptimization_draws(seed),
            armed: 0,
        }
    }
}

/// Each body's back-off under the stress mode `DISCARD_OPTIMIZED`, by its
/// address, checked against the `Weak` it holds.
#[cfg(ns_jit)]
#[derive(Default)]
pub(super) struct BackOffs(crate::hash::IdentityMap<usize, StressBackOff>);

impl Stress {
    /// Whether optimized code is compiled to spend the countdown: under both
    /// modes it leaves at the point that brings the countdown to zero.
    #[cfg(ns_jit)]
    pub(crate) fn counts_down(&self) -> bool {
        self.force_deopts.is_on() || self.discard_optimized.is_on()
    }

    /// What the last safepoint armed the countdown at.
    #[cfg(ns_jit)]
    pub(crate) fn armed_countdown(&self) -> u64 {
        self.countdown.armed
    }

    /// Whether `DISCARD_OPTIMIZED` is on and its safepoint runs a round now:
    /// once the code compiled under the mode has spent the countdown the last
    /// round armed (`arm_invalidation_count`), whose last point left for this
    /// safepoint (`take_forced_exit`) -- or, under the stress mode
    /// `FORCE_DEOPTS` too, which sets the countdown at every safepoint, once it
    /// passed any point since the last. So every copy freed has had the chance
    /// to run: a round at every safepoint a run-out requests would free each
    /// copy before a frame entered it, and every body would ask for its copy
    /// again at its next spend, compiling at every safepoint for ever.
    #[cfg(ns_jit)]
    pub(crate) fn invalidation_due(&self, words: &MachineWords) -> bool {
        if !self.discard_optimized.is_on() {
            return false;
        }
        let countdown = words.get(MachineWord::DeoptCountdown);
        if self.force_deopts.is_on() {
            return countdown != self.countdown.armed;
        }
        // Spent: at zero, or past it -- `take_forced_exit` sets it to
        // `u64::MAX`, below which every later point counts.
        countdown == 0 || countdown > self.countdown.armed
    }

    /// Under the stress mode `DISCARD_OPTIMIZED` alone, arms the countdown at
    /// `STRESS_INVALIDATION_POINTS`, so that the point that spends it leaves
    /// for the next round (`take_forced_exit`): at the mode's start and after
    /// each round. Under the stress mode `FORCE_DEOPTS` too, its safepoints set
    /// the countdown themselves (`rotate_deoptimization_countdown`), and every
    /// one that follows a point passed runs a round.
    pub(crate) fn arm_invalidation_count(&mut self, words: &MachineWords) {
        if self.discard_optimized.is_on() && !self.force_deopts.is_on() {
            self.countdown.armed = STRESS_INVALIDATION_POINTS;
            words.set(MachineWord::DeoptCountdown, STRESS_INVALIDATION_POINTS);
        }
    }

    /// Under the stress mode `FORCE_DEOPTS`, sets the countdown to the next
    /// value drawn from `DEOPTIMIZATION_ROTATION` by a xorshift sequence from
    /// `deoptimization_draws`, whose period of 2^64 - 1 draws every value
    /// again and again: what the run loop's safepoint does, so that of
    /// the points passed until the next safepoint the one the countdown
    /// names leaves. Nothing outside the mode.
    pub(crate) fn rotate_deoptimization_countdown(&mut self, words: &MachineWords) {
        if !self.force_deopts.is_on() {
            return;
        }
        let draw = self
            .countdown
            .draws
            .below(DEOPTIMIZATION_ROTATION.len() as u64);
        let index =
            usize::try_from(draw).expect("internal: an index into the rotation fits a usize");
        let countdown = DEOPTIMIZATION_ROTATION[index];
        self.countdown.armed = countdown;
        words.set(MachineWord::DeoptCountdown, countdown);
    }

    /// Starts `FORCE_DEOPTS`'s and `DISCARD_OPTIMIZED`'s countdown afresh, its
    /// draws from their start: at the boot's end, so that a program's forced
    /// exits and rounds are counted from its own first safepoint, whatever the
    /// boot passed, and when `FORCE_DEOPTS` is switched
    /// (`start_unseeded_countdown`).
    pub(crate) fn start_countdown_afresh(&mut self, words: &MachineWords) {
        self.countdown.draws = deoptimization_draws(self.countdown.seed);
        self.rotate_deoptimization_countdown(words);
        self.arm_invalidation_count(words);
    }

    /// `start_countdown_afresh` once a host switched `FORCE_DEOPTS`, whose draws
    /// are its constant's from then on, whatever seed the environment names.
    pub(crate) fn start_unseeded_countdown(&mut self, words: &MachineWords) {
        self.countdown.seed = None;
        self.start_countdown_afresh(words);
    }

    /// Whether the exit just taken was `FORCE_DEOPTS`'s or
    /// `DISCARD_OPTIMIZED`'s own: the countdown at zero, which only the point
    /// that brought it there, and exited at once, leaves it at, since the
    /// safepoint sets it afresh to at least 1. The countdown is then spent past
    /// zero, so that no later exit is taken for one. `FORCE_DEOPTS` counts it.
    #[cfg(ns_jit)]
    pub(crate) fn take_forced_exit(&mut self, words: &MachineWords) -> bool {
        if !self.counts_down() || words.get(MachineWord::DeoptCountdown) != 0 {
            return false;
        }
        words.set(MachineWord::DeoptCountdown, u64::MAX);
        self.force_deopts.act();
        true
    }

    /// Whether `DISCARD_OPTIMIZED`'s round frees `code`'s copies, counting the
    /// round in its back-off (`StressBackOff`).
    #[cfg(ns_jit)]
    pub(crate) fn round_frees(&mut self, code: &Rc<CompiledCode>) -> bool {
        let key = Rc::as_ptr(code) as usize;
        let back_off = self
            .back_offs
            .0
            .entry(key)
            .or_insert_with(|| StressBackOff::of_body(code));
        // Another body at the address of a dead one starts afresh.
        if !std::ptr::eq(back_off.code.as_ptr(), Rc::as_ptr(code))
            || back_off.code.strong_count() == 0
        {
            *back_off = StressBackOff::of_body(code);
        }
        back_off.take_round()
    }

    /// Ends a round of `DISCARD_OPTIMIZED`, which `freed` some copy or none and
    /// counts only where it did: the back-offs of dead bodies forgotten, the
    /// countdown armed for the next.
    #[cfg(ns_jit)]
    pub(crate) fn end_round(&mut self, words: &MachineWords, freed: bool) {
        self.back_offs
            .0
            .retain(|_, back_off| back_off.code.strong_count() > 0);
        if freed {
            self.discard_optimized.act();
        }
        self.arm_invalidation_count(words);
    }
}
