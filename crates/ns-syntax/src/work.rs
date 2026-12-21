//! The units of work the editor's parse does, counted so that a test can
//! hold [`crate::parse_for_editor`] to linear work without timing it: a
//! wall clock measures the allocator and the machine as much as the parse
//! (`docs/design/frontend.md`, "Recovery").
//!
//! A unit is a byte the lexer reads, a token the repair pass or the parser
//! fetches or peeks at -- a re-read after a backtrack and a rescan each
//! count again -- and a step of the repair pass's or the parser's walks
//! over their tables. Only a build with the `test-support` feature counts;
//! in every other build [`count`] is empty and inlined, so the parse pays
//! nothing for it. The count lives in a thread-local rather than in the
//! lexer, the repair pass and each of the parser's reads, so that every
//! read an editor parse makes is counted without a counter handed through
//! them, and two parses on two threads never count into one another.

#[cfg(feature = "test-support")]
thread_local! {
    static UNITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts `units` units of work.
#[inline(always)]
pub(crate) fn count(units: usize) {
    #[cfg(feature = "test-support")]
    UNITS.with(|counted| counted.set(counted.get() + units as u64));
    #[cfg(not(feature = "test-support"))]
    let _ = units;
}

/// `run`'s answer and the units of work it did on this thread.
#[cfg(feature = "test-support")]
pub(crate) fn counted<T>(run: impl FnOnce() -> T) -> (T, u64) {
    let before = UNITS.with(std::cell::Cell::get);
    let answer = run();
    let after = UNITS.with(std::cell::Cell::get);
    (answer, after - before)
}
