//! The running thread's native stack: how much of it is left below the
//! caller. Compiled frames keep their return addresses on the native stack
//! of the thread that runs the interpreter, so an entry into machine code
//! checks there is room for the deepest recursion the depth limit allows
//! before it enters (docs/design/execution.md, "The native stack carries
//! the return addresses").

use std::cell::{Cell, OnceCell};

use crate::platform;

thread_local! {
    /// The running thread's lowest usable stack address, asked of the
    /// system once per thread: it does not change while the thread lives,
    /// and on Linux the main thread's answer reads `/proc/self/maps`.
    static LOWEST_USABLE_ADDRESS: OnceCell<Option<usize>> = const { OnceCell::new() };

    /// The address of a local of the innermost `CodeZone::enter` running
    /// on this thread, 0 outside every entry: every frame machine code
    /// pushed since lies below it.
    static ENTERED_AT: Cell<usize> = const { Cell::new(0) };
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

/// Records `marker`, the address of a live local of `CodeZone::enter`, as
/// the innermost entry's, and answers the one it replaces, which the entry
/// puts back when the code returns.
pub(crate) fn enter_at(marker: usize) -> usize {
    ENTERED_AT.with(|entered| entered.replace(marker))
}

/// Puts back the entry marker `enter_at` replaced.
pub(crate) fn leave_to(previous: usize) {
    ENTERED_AT.with(|entered| entered.set(previous));
}

/// The 64-bit word machine code keeps at `address` on the running
/// thread's native stack -- a return address, or a raw double of a
/// frame's raw area (`docs/design/execution.md`, "Numbers") -- for a leaf
/// that walks the frames the code pushed. `None` for an address that is
/// not an aligned word between the caller's frame and the innermost
/// `CodeZone::enter`'s, where only the frames of machine code that entry
/// ran and the leaf calls below them lie.
pub fn machine_word(address: u64) -> Option<u64> {
    let address = usize::try_from(address).ok()?;
    let entered = ENTERED_AT.with(Cell::get);
    let below = current_position();
    let end = address.checked_add(std::mem::size_of::<u64>())?;
    if entered == 0
        || !address.is_multiple_of(std::mem::align_of::<u64>())
        || address <= below
        || end > entered
    {
        return None;
    }
    let word = std::ptr::with_exposed_provenance::<u64>(address);
    // SAFETY: the word lies on the running thread's own stack, between a
    // frame of this call and a live frame of `CodeZone::enter` that is
    // still running, so it is mapped, committed and aligned. Every byte
    // between the two belongs to frames machine code and the leaf shim
    // pushed -- no Rust local but those of the shim's callees, which lie
    // below this call -- so no Rust reference covers it, and the volatile
    // read makes no assumption about what wrote it.
    Some(unsafe { word.read_volatile() })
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

#[cfg(test)]
mod tests {
    use super::{enter_at, leave_to, machine_word, remaining_bytes};

    /// A word is read only between the reader's frame and the innermost
    /// entry's marker, aligned: nothing outside an entry, nothing above
    /// the marker, nothing misaligned.
    #[test]
    fn a_machine_word_is_read_only_below_the_entry() {
        let words = std::hint::black_box([7u64, 11u64]);
        let address = std::ptr::from_ref(&words[0]).expose_provenance() as u64;
        assert_eq!(machine_word(address), None, "outside every entry");
        let marker = 0u8;
        let previous = enter_at(std::ptr::from_ref(std::hint::black_box(&marker)).addr());
        let above = std::ptr::from_ref(&marker).addr() as u64 + 64;
        if address + 8 <= std::ptr::from_ref(&marker).addr() as u64 {
            assert_eq!(machine_word(address), Some(7));
            assert_eq!(machine_word(address + 1), None, "misaligned");
        }
        assert_eq!(machine_word(above), None, "above the entry");
        leave_to(previous);
        std::hint::black_box(&words);
    }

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
