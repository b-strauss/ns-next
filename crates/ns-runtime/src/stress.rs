//! The names of the stress modes, the switches of a debug build that force
//! rare events, and the refusal of a variable that names none of them.
//!
//! Each mode is read where it acts -- the JIT's in `jit/mod.rs`, the others in
//! `interpreter/` and `debugger/` -- by its variable, `NS_NEXT_STRESS_<NAME>`,
//! which is on when set to anything but the empty text and `0`. This list is
//! the one all of them are held to.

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

/// Why this process's environment is refused: a stress variable that names no
/// mode, whatever its value, since a misspelt or an old name would switch
/// nothing on and leave a run green that tested nothing. `None` where every
/// one names a mode, and in a build without debug assertions, which reads no
/// stress variable.
pub fn unknown_stress_variable_refusal() -> Option<String> {
    #[cfg(debug_assertions)]
    return refusal_of(std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()));
    #[cfg(not(debug_assertions))]
    None
}

/// The refusal of the variables `names` that begin as a stress mode's does and
/// name none.
#[cfg(debug_assertions)]
fn refusal_of(names: impl Iterator<Item = String>) -> Option<String> {
    let mut unknown: Vec<String> = names
        .filter(|name| {
            // Windows reads a variable whatever the case of its letters.
            let read_as = if cfg!(windows) {
                name.to_ascii_uppercase()
            } else {
                name.clone()
            };
            read_as
                .strip_prefix(VARIABLE_PREFIX)
                .is_some_and(|mode| !STRESS_MODES.contains(&mode))
        })
        .collect();
    if unknown.is_empty() {
        return None;
    }
    unknown.sort();
    Some(format!(
        "no stress mode is switched by {}; the modes are {}, each switched by {VARIABLE_PREFIX}<NAME>",
        unknown.join(", "),
        STRESS_MODES.join(", ")
    ))
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    fn refusal(names: &[&str]) -> Option<String> {
        refusal_of(names.iter().map(|name| name.to_string()))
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
