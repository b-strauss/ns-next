//! The operating-system calls a reservation needs -- reserve, commit,
//! decommit, protect and release, plus the page-size and
//! reservation-granularity queries -- one implementation per platform behind
//! the same functions.

#[cfg(windows)]
pub(crate) mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg(windows)]
pub(crate) mod policy_child;

#[cfg(unix)]
mod posix;
#[cfg(unix)]
pub(crate) use posix::*;

#[cfg(test)]
thread_local! {
    /// Whether the next give-back of a cage's region or code zone views on
    /// this thread fails as a refused system call would: the failure no
    /// test can provoke from the system itself.
    static REFUSE_GIVE_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes the next give-back of a cage's region or code zone views on this
/// thread fail (`given_back_refused`).
#[cfg(test)]
pub(crate) fn refuse_next_give_back() {
    REFUSE_GIVE_BACK.with(|refused| refused.set(true));
}

/// Whether this give-back is to fail, once (`refuse_next_give_back`).
#[cfg(test)]
fn give_back_refused() -> bool {
    REFUSE_GIVE_BACK.with(std::cell::Cell::take)
}
