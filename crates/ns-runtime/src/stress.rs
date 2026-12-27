//! The names of the stress modes, the switches of a debug build that force
//! rare events, and the refusal of a variable that names none of them.
//!
//! Each mode is read where it acts -- the JIT's in `jit/mod.rs`, the others in
//! `interpreter/` and `debugger/` -- by its variable, `NS_NEXT_STRESS_<NAME>`,
//! which is on when set to anything but the empty text and `0`. This list is
//! the one all of them are held to.
//!
//! Two variables more switch no mode on and time those that are:
//! `NS_NEXT_STRESS_PACING`, `dense` as without it or `thin`, and
//! `NS_NEXT_STRESS_SEED`, from which every draw of a schedule and of
//! `FORCE_DEOPTS` is then made (`Timing`; `docs/design/memory.md`, "Thin pacing
//! and a seed").

/// What every stress mode's variable begins with.
#[cfg(debug_assertions)]
const VARIABLE_PREFIX: &str = "NS_NEXT_STRESS_";

/// Every stress mode's name. Debug builds only, as the modes are.
#[cfg(debug_assertions)]
pub const STRESS_MODES: [&str; 18] = [
    "MOVE_OBJECTS",
    "CLEAR_CACHES",
    "COLLECT_HEAP",
    "COLLECT_NURSERY",
    "WIDEN_INSTRUCTIONS",
    "SUSPEND_FRAMES",
    "COMPILE_EARLY",
    "EXIT_LOOPS",
    "COMPACT_CODE",
    "OPTIMIZE_EARLY",
    "FORCE_DEOPTS",
    "DISCARD_OPTIMIZED",
    "PAUSE_DEBUGGER",
    "PATCH_STATEMENTS",
    "STEP_DEBUGGER",
    "VERIFY_CACHES",
    "REENTER_LOOPS",
    "LEAVE_CALLERS",
];

/// The variable that says how densely the modes' schedules fire, without its
/// prefix.
#[cfg(debug_assertions)]
const PACING: &str = "PACING";

/// The variable every draw is made from, without its prefix.
#[cfg(debug_assertions)]
const SEED: &str = "SEED";

/// Why this process's environment is refused: a stress variable that names no
/// mode, whatever its value, since a misspelt or an old name would switch
/// nothing on and leave a run green that tested nothing, or a pacing or a seed
/// that is none, since the run would be another than the one asked for. `None`
/// where there is neither, and in a build without debug assertions, which reads
/// no stress variable.
pub fn stress_variables_refusal() -> Option<String> {
    #[cfg(debug_assertions)]
    return refusal_of(std::env::vars_os().map(|(name, value)| {
        (
            name.to_string_lossy().into_owned(),
            value.to_string_lossy().into_owned(),
        )
    }));
    #[cfg(not(debug_assertions))]
    None
}

/// The refusal of those of `variables`, names and values, that begin as a
/// stress mode's does and name none, or whose value means nothing.
#[cfg(debug_assertions)]
fn refusal_of(variables: impl Iterator<Item = (String, String)>) -> Option<String> {
    let mut unknown = Vec::new();
    let mut refusals = Vec::new();
    for (name, value) in variables {
        // Windows reads a variable whatever the case of its letters.
        let read_as = if cfg!(windows) {
            name.to_ascii_uppercase()
        } else {
            name.clone()
        };
        match read_as.strip_prefix(VARIABLE_PREFIX) {
            Some(PACING) if thin_of(&value).is_none() => refusals.push(format!(
                "{name} is `{value}`, which is neither `thin` nor `dense`"
            )),
            Some(SEED) if seed_of(&value).is_none() => refusals.push(format!(
                "{name} is `{value}`, which is no whole number from 0 to {}",
                u64::MAX
            )),
            Some(PACING | SEED) | None => {}
            Some(mode) if STRESS_MODES.contains(&mode) => {}
            Some(_) => unknown.push(name),
        }
    }
    if !unknown.is_empty() {
        unknown.sort();
        refusals.insert(
            0,
            format!(
                "no stress mode is switched by {}; the modes are {}, each switched by \
                 {VARIABLE_PREFIX}<NAME>, and {VARIABLE_PREFIX}{PACING} and \
                 {VARIABLE_PREFIX}{SEED} time them",
                unknown.join(", "),
                STRESS_MODES.join(", ")
            ),
        );
    }
    (!refusals.is_empty()).then(|| refusals.join("; "))
}

/// Whether the pacing `value` names is the thin one; `None` where it names none.
#[cfg(debug_assertions)]
fn thin_of(value: &str) -> Option<bool> {
    match value {
        "thin" => Some(true),
        "dense" | "" => Some(false),
        _ => None,
    }
}

/// The seed `value` names, if it names one.
#[cfg(debug_assertions)]
fn seed_of(value: &str) -> Option<u64> {
    value.parse().ok()
}

/// How the stress modes' schedules are timed beside their own pacing. Debug
/// builds only.
#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
pub(crate) struct Timing {
    /// Whether a schedule that has fired often draws longer waits.
    pub(crate) thin: bool,
    /// What every draw is made from; without one a constant, and a dense wait
    /// is not drawn at all.
    pub(crate) seed: Option<u64>,
}

#[cfg(debug_assertions)]
impl Timing {
    /// The timing of an environment that says nothing. For tests of a schedule
    /// of their own; what a mode runs by is `from_env`'s.
    #[cfg(test)]
    pub(crate) const DENSE: Timing = Timing {
        thin: false,
        seed: None,
    };

    /// What the environment says, whose values `stress_variables_refusal` has
    /// checked. Read once per process.
    pub(crate) fn from_env() -> Timing {
        static THIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let thin = *THIN.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Runtime);
            std::env::var("NS_NEXT_STRESS_PACING")
                .ok()
                .and_then(|value| thin_of(&value))
                .unwrap_or(false)
        });
        Timing {
            thin,
            seed: seed_from_env(),
        }
    }

    /// The draws of `drawn_for`, from the seed or from the constant that stands
    /// for one.
    pub(crate) fn draws(self, drawn_for: DrawnFor) -> Draws {
        Draws::from_seed(self.seed.unwrap_or(0), drawn_for)
    }
}

/// The seed `NS_NEXT_STRESS_SEED` names, if it is set: never in a build without
/// debug assertions, which has no stress mode. Read once per process.
pub(crate) fn seed_from_env() -> Option<u64> {
    #[cfg(debug_assertions)]
    {
        static SEED: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        *SEED.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Runtime);
            std::env::var("NS_NEXT_STRESS_SEED")
                .ok()
                .and_then(|value| seed_of(&value))
        })
    }
    #[cfg(not(debug_assertions))]
    None
}

/// What a sequence of draws is made for: each has one of its own of the same
/// seed, or what they decide would go in step.
#[derive(Clone, Copy)]
pub(crate) enum DrawnFor {
    /// `FORCE_DEOPTS`'s countdowns.
    ForcedDeoptimizations,
    /// The waits and actions of a schedule, by its number.
    #[cfg(debug_assertions)]
    Schedule(u8),
}

/// A sequence of draws, Marsaglia's xorshift on 64 bits, which passes through
/// every state but 0 before it repeats.
pub(crate) struct Draws(u64);

impl Draws {
    /// The sequence after `state`, which is not 0.
    pub(crate) const fn starting_at(state: u64) -> Draws {
        assert!(state != 0, "internal: xorshift never leaves 0");
        Draws(state)
    }

    /// The sequence of `seed` for `drawn_for`. The seed is mixed by
    /// SplitMix64's finalizer, so that two seeds that differ in one bit, 0
    /// among them, begin far apart.
    pub(crate) fn from_seed(seed: u64, drawn_for: DrawnFor) -> Draws {
        let sequence: u64 = match drawn_for {
            DrawnFor::ForcedDeoptimizations => 1,
            #[cfg(debug_assertions)]
            DrawnFor::Schedule(number) => 2 + u64::from(number),
        };
        let mut state = seed.wrapping_add(sequence.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        state ^= state >> 31;
        Draws::starting_at(if state == 0 { 1 } else { state })
    }

    /// The next draw, from 0 up to `bound`, which it stays below.
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    fn refusal(names: &[&str]) -> Option<String> {
        refusal_of(
            names
                .iter()
                .map(|name| (name.to_string(), String::from("1"))),
        )
    }

    fn refusal_of_value(name: &str, value: &str) -> Option<String> {
        refusal_of([(format!("{VARIABLE_PREFIX}{name}"), value.to_string())].into_iter())
    }

    #[test]
    fn a_pacing_and_a_seed_that_are_none_are_refused_with_their_value() {
        for (name, values) in [
            (PACING, &["thin", "dense", ""][..]),
            (SEED, &["0", "7", "18446744073709551615"]),
        ] {
            for value in values {
                assert_eq!(refusal_of_value(name, value), None, "{name}={value}");
            }
        }
        for (name, values) in [
            (PACING, &["thinn", "1", "0", "Thin"][..]),
            (SEED, &["", "-1", "0x7", "seven", "18446744073709551616"]),
        ] {
            for value in values {
                let refused = refusal_of_value(name, value).expect("a refusal");
                assert!(
                    refused.starts_with(&format!("NS_NEXT_STRESS_{name} is `{value}`, which is ")),
                    "{refused}"
                );
            }
        }
    }

    /// What `FORCE_DEOPTS` draws from its own constant, without a seed, is
    /// pinned, so that a mode set alone goes on as it did.
    #[test]
    fn the_constant_s_draws_are_the_shifts_of_its_state() {
        let mut draws = Draws::starting_at(0x9E37_79B9_7F4A_7C15);
        let drawn: Vec<u64> = (0..8).map(|_| draws.below(15)).collect();
        assert_eq!(drawn, [9, 9, 0, 0, 8, 0, 7, 0]);
    }

    /// Every seed and every use of one has another sequence.
    #[test]
    fn every_seed_and_every_use_draws_a_sequence_of_its_own() {
        let drawn =
            |mut draws: Draws| -> Vec<u64> { (0..20).map(|_| draws.below(1_000)).collect() };
        let mut sequences = vec![drawn(Draws::starting_at(0x9E37_79B9_7F4A_7C15))];
        for seed in [0, 1, 2, u64::MAX] {
            sequences.push(drawn(Draws::from_seed(
                seed,
                DrawnFor::ForcedDeoptimizations,
            )));
            sequences.push(drawn(Draws::from_seed(seed, DrawnFor::Schedule(0))));
            sequences.push(drawn(Draws::from_seed(seed, DrawnFor::Schedule(1))));
        }
        for (index, sequence) in sequences.iter().enumerate() {
            assert!(!sequences[..index].contains(sequence), "sequence {index}");
        }
    }

    #[test]
    fn every_modes_variable_is_known_and_a_variable_of_another_kind_is_ignored() {
        for mode in STRESS_MODES {
            assert_eq!(refusal(&[&format!("{VARIABLE_PREFIX}{mode}")]), None);
        }
        assert_eq!(refusal(&["NS_NEXT_NO_JIT", "PATH", "UNKNOWN"]), None);
    }

    #[test]
    fn every_variable_no_mode_has_is_named_in_one_refusal() {
        let refused = refusal(&[
            "NS_NEXT_STRESS_UNKNOWN",
            "NS_NEXT_STRESS_COMPACT_CODE",
            "NS_NEXT_STRESS_",
            "NS_NEXT_STRESS_COLLECT_HEEP",
        ])
        .expect("a refusal");
        assert!(
            refused.starts_with(
                "no stress mode is switched by NS_NEXT_STRESS_, NS_NEXT_STRESS_COLLECT_HEEP, \
                 NS_NEXT_STRESS_UNKNOWN; the modes are MOVE_OBJECTS, "
            ),
            "{refused}"
        );
    }

    /// The case of a variable's letters decides where the operating system
    /// says it does.
    #[test]
    fn a_variable_in_other_letters_is_refused_where_it_would_be_read() {
        assert_eq!(
            refusal(&["ns_next_stress_unknown"]).is_some(),
            cfg!(windows)
        );
        assert_eq!(refusal(&["ns_next_stress_move_objects"]), None);
    }
}
