//! Scratch directories in the system's temporary directory.

use std::path::{Path, PathBuf};

/// A scratch directory removed on drop, so that whoever makes one leaves
/// the temporary directory clean on every exit path -- an early return and
/// a failing test's unwinding included -- without having to remember to
/// clean up. A file in it that is still open is closed first: Windows may
/// refuse to remove the directory otherwise.
pub(crate) struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    /// `tag` is only for a human reading the temporary directory mid-run;
    /// the counter is what guarantees uniqueness within this process,
    /// alongside the process id that separates concurrent ones.
    pub(crate) fn new(tag: &str) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("ns-next-{}-{sequence}-{tag}", std::process::id()));
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("scratch dir {}: {error}", directory.display()))?;
        Ok(Self(directory))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        // Best-effort: a leftover temporary directory is a nuisance, never a
        // correctness problem, so a removal failure (e.g. a virus scanner
        // still holding the file open) must not turn into a panic-during-
        // unwind or a spurious second failure report.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
