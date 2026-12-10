//! An optimizing compile's own failures (`docs/design/execution.md`,
//! "The code"; `r[vm.machine.internal-failure-refuses]`): a check the
//! optimizing pipeline makes of itself -- the allocator finding no
//! register and no victim, a refused leaf-call survivor, an assertion of
//! the passes -- stops a debug build where it fails, as every other
//! assertion does, and refuses the copy in a build without debug
//! assertions where that build makes the check -- every panic of the
//! pipeline that is no debug assertion, an `assert!`, `expect`, `unwrap`,
//! `unreachable!`, `panic!` or an index or slice out of bounds, but
//! neither the graph's verification after each pass,
//! a debug build's alone, nor the allocation's replay
//! (`metadata::verify_allocation`), which such a build runs only under
//! `PANIC_VARIABLE` (`replays_allocation`) --, whose program then runs
//! on in the copy's baseline code as after any other refusal, rather
//! than ending because its JIT found a fault of its own. HotSpot's C2
//! records such a failure and leaves the method interpreted (`Compile::record_failure`), asserting first in a
//! debug build where it can (`opto/gcm.cpp:258-274`), and V8's Maglev and
//! Turbofan answer a `BailoutReason` for a code generation that failed.
//!
//! So that a refusal a release build makes never hides a fault, the
//! release checks run with `PANIC_VARIABLE` set, under which such a build
//! replays every allocation and panics where a debug build does.

use std::cell::Cell;
use std::sync::{Mutex, Once, OnceLock, PoisonError};

use crate::jit::Refusal;

/// The environment variable under which a build without debug assertions
/// panics at an internal failure, as a debug build does: set by the
/// release checks (`cargo xtask gates release-checks`), so that every
/// test and every program they run holds the compiles to none.
pub(crate) const PANIC_VARIABLE: &str = "NS_NEXT_INTERNAL_FAILURES_PANIC";

/// The check named when a failure's location is unknown.
const UNKNOWN: &str = "unknown";

thread_local! {
    /// Whether this thread runs a compile `caught` guards, whose panic the
    /// hook records rather than reports.
    static COMPILING: Cell<bool> = const { Cell::new(false) };
    /// The check the last such panic failed, as `check_of` names it.
    static FAILED: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Runs `compile`, the work of an optimizing compile -- which writes
/// nothing but what it owns, so that a failure leaves nothing half
/// changed -- answering what it answers; in a build without debug
/// assertions and without `PANIC_VARIABLE`, a check of its own that
/// fails is answered as `Refusal::Internal`, naming the check. `guarded`
/// guards it in any build: a test's compile made to fail
/// (`JitState::fail_optimizing_compiles`), which reaches the refusal in a
/// debug build too.
pub(crate) fn refusing<T>(guarded: bool, compile: impl FnOnce() -> T) -> Result<T, Refusal> {
    if guarded || !(cfg!(debug_assertions) || panics()) {
        caught(compile)
    } else {
        Ok(compile())
    }
}

/// Whether the compile replays its allocation (`metadata::replayed`):
/// always in a debug build, and in a build without debug assertions only
/// under `PANIC_VARIABLE`, the release checks' switch -- for 15 to 19% of
/// the optimizer's time, which a program's own run does not pay, its
/// compile paying the switch's one read.
pub(crate) fn replays_allocation() -> bool {
    cfg!(debug_assertions) || panics()
}

/// Whether a build without debug assertions panics at an internal
/// failure (`PANIC_VARIABLE`), read once.
fn panics() -> bool {
    static PANICS: OnceLock<bool> = OnceLock::new();
    *PANICS.get_or_init(|| std::env::var_os(PANIC_VARIABLE).is_some())
}

/// `refusing`'s guard: `compile` run with its panic caught, and its
/// report, which would go to the program's standard error, kept as the
/// refusal's check.
fn caught<T>(compile: impl FnOnce() -> T) -> Result<T, Refusal> {
    install_hook();
    let outer = COMPILING.replace(true);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(compile));
    COMPILING.set(outer);
    outcome.map_err(|_| Refusal::Internal(FAILED.take().unwrap_or(UNKNOWN)))
}

/// Puts a panic hook in front of the one installed, once: during a
/// guarded compile it records the failed check, and otherwise hands the
/// panic to the hook before it, so that nothing else changes.
fn install_hook() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |information| {
            if COMPILING.get() {
                FAILED.set(Some(check_of(information)));
            } else {
                previous(information);
            }
        }));
    });
}

/// The check a panic failed: its source file and line, the file's path
/// written with `/`. Each is made a `&'static str` once, so that a check
/// that keeps failing leaks no more than its first name.
fn check_of(information: &std::panic::PanicHookInfo<'_>) -> &'static str {
    static CHECKS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let Some(location) = information.location() else {
        return UNKNOWN;
    };
    let check = format!("{}:{}", location.file().replace('\\', "/"), location.line());
    let mut checks = CHECKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = checks.iter().find(|known| **known == check) {
        return known;
    }
    let named: &'static str = Box::leak(check.into_boxed_str());
    checks.push(named);
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failed check of a guarded compile is a refusal naming the check,
    /// its report kept from the standard error, and a compile that
    /// succeeds answers what it answers -- the guard every build without
    /// debug assertions runs a compile under, run here in any build.
    // spec: vm.machine.internal-failure-refuses
    #[test]
    fn a_failed_check_of_a_guarded_compile_is_a_refusal_naming_it() {
        assert_eq!(caught(|| 7), Ok(7));
        let line = line!() + 1;
        let failing = || -> u32 { panic!("internal: a check of the compile's own") };
        let refused = caught(failing);
        let Err(Refusal::Internal(check)) = refused else {
            panic!("a failed check is a refusal: {refused:?}");
        };
        assert!(
            check.ends_with(&format!("internal_failures.rs:{line}")),
            "{check}"
        );
        // A check that fails again is named by the same text, made once.
        let Err(Refusal::Internal(again)) = caught(failing) else {
            panic!("a failed check is a refusal");
        };
        assert!(std::ptr::eq(check, again));
        // Outside a guarded compile the hook hands a panic on.
        assert!(!COMPILING.get());
    }

    /// A build without debug assertions replays its allocations exactly
    /// where the release checks' switch is on, as their suite runs it.
    #[cfg(not(debug_assertions))]
    // spec: vm.machine.internal-failure-refuses
    #[test]
    fn a_release_build_replays_the_allocation_under_the_switch() {
        assert_eq!(
            replays_allocation(),
            std::env::var_os(PANIC_VARIABLE).is_some()
        );
    }
}
