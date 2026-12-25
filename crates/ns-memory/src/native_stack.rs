//! The running thread's native stack: how much of it is left below the
//! caller. Machine code keeps its frames on the activation stack and calls
//! every Rust leaf on the native stack of the thread that runs the
//! interpreter, so an entry into machine code checks that the thread has
//! room for the deepest leaf before it enters (docs/design/execution.md,
//! "The return addresses lie in the frames").

use std::cell::OnceCell;

use crate::platform;

thread_local! {
    /// The running thread's lowest usable stack address, asked of the
    /// system once per thread: it does not change while the thread lives,
    /// and on Linux the main thread's answer reads `/proc/self/maps`.
    static LOWEST_USABLE_ADDRESS: OnceCell<Option<usize>> = const { OnceCell::new() };
}

/// The running thread's lowest usable stack address, as `remaining_bytes`
/// measures from it, or `None` where the platform does not say.
pub fn lowest_usable_address() -> Option<usize> {
    LOWEST_USABLE_ADDRESS.with(|lowest| {
        *lowest.get_or_init(|| {
            crate::reach::record(crate::reach::Reach::Platform);
            platform::thread_stack_lowest_usable_address()
        })
    })
}

/// The bytes the system may write below the stack pointer of code it
/// interrupts with a signal, beside what the handler itself takes: the
/// processor's saved state, whose size Linux on x86_64 publishes
/// (`AT_MINSIGSTKSZ`), since it grows with the processor's registers; 0
/// where nothing is published and where no handler runs on machine code's
/// stack -- Windows writes a fault's record there, no more than a small
/// constant, and AArch64's machine code never points `sp` at it.
pub fn signal_frame_bytes() -> usize {
    crate::reach::record(crate::reach::Reach::Platform);
    platform::signal_frame_bytes()
}

/// The bytes of the running thread's native stack between the caller's
/// frame and the stack's lowest usable address, or `None` where the
/// platform does not say -- which the JIT answers by running interpreted.
/// Windows reports its guard pages and the guarantee for the overflow
/// handler, which are left out; a system whose report includes a guard
/// page (glibc before 2.27) answers that much more, which a caller's
/// margin covers. A Linux main thread under a large or unlimited stack
/// limit reports a stack reaching down to the next mapping, the kernel's
/// guard gap included, so it answers up to that gap (1 MiB by default)
/// more -- of a stack far larger than any need the JIT has. The stack
/// grows down on every platform the code zone supports.
pub fn remaining_bytes() -> Option<usize> {
    current_position().checked_sub(lowest_usable_address()?)
}

/// An address within the caller's frame: a local of a frame of its own,
/// never inlined, so that it lies below whatever the caller holds.
#[inline(never)]
fn current_position() -> usize {
    let marker = 0u8;
    std::ptr::from_ref(std::hint::black_box(&marker)).addr()
}

/// The bytes of the painted part of a thread's stack a write is always let
/// out of: `paint_below`'s own frame and those of what it calls lie there.
const PAINTER_BYTES: usize = 1 << 10;

/// What `paint_below` writes.
const PAINT: u64 = 0x9A17_9A17_9A17_9A17;

/// A stretch of the running thread's stack below a caller, painted, by which
/// a test measures how deep what the caller calls next goes.
pub struct PaintedStack {
    low: usize,
    words: usize,
    /// The address it was painted below, and another thread's stack is not
    /// this one's.
    below: usize,
    thread: std::marker::PhantomData<*const u8>,
}

/// Paints the `bytes` of the running thread's stack below the caller's frame,
/// which must be left there: for a test's measurement alone.
///
/// # Panics
///
/// Where the thread has fewer left, or the platform does not say.
#[inline(never)]
pub fn paint_below(bytes: usize) -> PaintedStack {
    let below = current_position();
    let remaining = remaining_bytes().expect("the platform says what is left of a stack");
    assert!(remaining > bytes + 2 * PAINTER_BYTES, "{remaining} left");
    // Windows commits a stack's pages one after another from the guard page
    // down, so each is touched by a frame that lies on it first.
    touch(below, bytes + PAINTER_BYTES);
    let words = (bytes - PAINTER_BYTES) / 8;
    let low = (below - bytes).next_multiple_of(8);
    for word in 0..words {
        let place = std::ptr::with_exposed_provenance_mut::<u64>(low + word * 8);
        // SAFETY: the word lies on this thread's own stack, above its lowest
        // usable address and on a page `touch` committed, and at least
        // `PAINTER_BYTES` less a word below this frame, where no live frame
        // stands: this loop's callee takes less.
        unsafe { place.write_volatile(PAINT) };
    }
    PaintedStack {
        low,
        words,
        below,
        thread: std::marker::PhantomData,
    }
}

/// Has a frame lie on every page of the stack from the caller's down to
/// `bytes` below `from`.
#[inline(never)]
fn touch(from: usize, bytes: usize) {
    let padding = std::hint::black_box([0u8; 1 << 10]);
    if from - current_position() < bytes {
        touch(from, bytes);
    }
    std::hint::black_box(&padding);
}

impl PaintedStack {
    /// How many bytes below the painter's caller the deepest word lies that
    /// was written over since, no less than the unpainted part's.
    ///
    /// # Panics
    ///
    /// Where the lowest painted word was written over, so that how deep it
    /// went is unknown.
    #[inline(never)]
    pub fn deepest_use(&self) -> usize {
        let written = (0..self.words).find(|word| {
            let place = std::ptr::with_exposed_provenance::<u64>(self.low + word * 8);
            // SAFETY: the word lies on this thread's own stack, on a page
            // `paint_below` committed, and `u64` holds any bits; a frame that
            // lies there now makes it no less readable.
            let bits = unsafe { place.read_volatile() };
            bits != PAINT
        });
        assert_ne!(written, Some(0), "the painted stretch is too short");
        self.below - (self.low + written.unwrap_or(self.words) * 8)
    }
}

#[cfg(test)]
mod tests {
    use super::{PAINTER_BYTES, paint_below, remaining_bytes};

    /// The bytes `remaining_bytes` answers `depth` frames of at least 256
    /// bytes each below the caller.
    #[inline(never)]
    fn remaining_at_depth(depth: u32) -> usize {
        let padding = std::hint::black_box([0u8; 256]);
        let remaining = if depth == 0 {
            remaining_bytes().expect("known on every platform the suite runs on")
        } else {
            remaining_at_depth(depth - 1)
        };
        std::hint::black_box(&padding);
        remaining
    }

    #[test]
    fn the_remaining_native_stack_is_known_and_shrinks_with_depth() {
        let here = remaining_bytes().expect("known on every platform the suite runs on");
        let deeper = remaining_at_depth(16);
        assert!(deeper < here, "{deeper} below {here}");
        assert!(here - deeper >= 16 * 256, "each frame holds its padding");
    }

    #[test]
    fn a_painted_stack_says_how_deep_a_call_went() {
        let painted = paint_below(256 << 10);
        let shallow = painted.deepest_use();
        assert!(shallow < 4 * PAINTER_BYTES, "{shallow}");
        remaining_at_depth(200);
        let deep = painted.deepest_use();
        assert!(deep >= 200 * 256, "each frame holds its padding: {deep}");
        assert!(deep < 200 << 10, "{deep}");
    }

    #[test]
    fn a_thread_knows_the_stack_it_was_given() {
        let bytes = 1 << 20;
        let remaining = std::thread::Builder::new()
            .stack_size(bytes)
            .spawn(remaining_bytes)
            .expect("a thread")
            .join()
            .expect("joined")
            .expect("known on every platform the suite runs on");
        // The system rounds a thread's stack up and keeps a guard; the
        // answer is that stack's, not the spawning thread's.
        assert!(remaining > bytes / 2, "{remaining} of {bytes}");
        assert!(remaining <= 2 * bytes, "{remaining} of {bytes}");
    }
}
