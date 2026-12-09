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
    /// pushed since lies below it; and the address of the entry's block,
    /// whose leaf call's stack pointer (`code_zone::LEAF_STACK_POINTER_WORD`)
    /// bounds them from below.
    static ENTERED_AT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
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

/// Records `marker`, the address of a live local of `CodeZone::enter`,
/// and `block`, the address of the block it enters with, as the innermost
/// entry's, and answers the pair it replaces, which the entry puts back
/// when the code returns.
pub(crate) fn enter_at(marker: usize, block: usize) -> (usize, usize) {
    ENTERED_AT.with(|entered| entered.replace((marker, block)))
}

/// Puts back the entry `enter_at` replaced.
pub(crate) fn leave_to(previous: (usize, usize)) {
    ENTERED_AT.with(|entered| entered.set(previous));
}

/// The 64-bit word machine code keeps at `address` on the running
/// thread's native stack -- a return address, or a raw double of a
/// frame's raw area (`docs/design/execution.md`, "Numbers") -- for a leaf
/// that walks the frames the code pushed. `None` for an address that is
/// not an aligned word at or above the stack pointer of the code's
/// running leaf call (`LEAF_STACK_POINTER_WORD`) and below the innermost
/// `CodeZone::enter`'s marker, where only the frames of machine code that
/// entry ran lie -- and `None` before the entry's first leaf call, where
/// no such stack pointer is.
pub fn machine_word(address: u64) -> Option<u64> {
    let address = usize::try_from(address).ok()?;
    let (entered, block) = ENTERED_AT.with(Cell::get);
    if entered == 0 {
        return None;
    }
    let marker_word = std::ptr::with_exposed_provenance::<u64>(
        block + crate::code_zone::LEAF_STACK_POINTER_WORD * std::mem::size_of::<u64>(),
    );
    // SAFETY: `block` is the address of the block the innermost entry,
    // still running, borrows, whose words are cells of `ENTRY_BLOCK_WORDS`
    // `u64`s, read through the memory's own provenance, which `address`
    // exposed.
    let called = usize::try_from(unsafe { marker_word.read_volatile() }).ok()?;
    let end = address.checked_add(std::mem::size_of::<u64>())?;
    if called == 0
        || !address.is_multiple_of(std::mem::align_of::<u64>())
        || address < called
        || end > entered
    {
        return None;
    }
    let word = std::ptr::with_exposed_provenance::<u64>(address);
    // SAFETY: the word lies on the running thread's own stack, between the
    // stack pointer of the running leaf call -- which only the code and
    // `enter` write, `EntryBlock::set` refusing it -- and a local of
    // `CodeZone::enter`, both still running, so it is mapped, committed
    // and aligned. Every byte between the two belongs to frames machine
    // code pushed: the leaf call's own frame, the shim's and the leaf's
    // Rust frames, which may hold references, lie below that stack
    // pointer, so no Rust reference covers the word, whoever calls this;
    // the volatile read makes no assumption about what wrote it.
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
    use crate::code_zone::{EntryBlock, LEAF_STACK_POINTER_WORD};

    /// The address of `value`, a local of a live frame.
    fn address_of<T>(value: &T) -> usize {
        std::ptr::from_ref(std::hint::black_box(value)).expose_provenance()
    }

    /// A word is read only at or above the leaf call's stack pointer and
    /// below the innermost entry's marker, aligned: nothing outside an
    /// entry or before its first leaf call, nothing above the entry,
    /// nothing below the leaf call's stack pointer -- where the leaf's own
    /// frames lie -- and nothing misaligned.
    /// The entry's frame is this test's, the machine code's the frame of
    /// `machine_frame`, and the leaf's the frame of `leaf`, each called by
    /// the one before.
    #[test]
    fn a_machine_word_is_read_only_between_the_leaf_and_the_entry() {
        let marker = 0u8;
        let entry = address_of(&marker);
        let block = EntryBlock::new();
        assert_eq!(machine_frame(None, &block), None, "outside every entry");
        let previous = enter_at(entry, block.address());
        machine_frame(Some(entry), &block);
        leave_to(previous);
        std::hint::black_box(&marker);
    }

    /// No safe code moves the leaf call's stack pointer.
    #[test]
    #[should_panic(expected = "is written by the entry and its code alone")]
    fn the_leaf_call_s_stack_pointer_is_the_code_s_alone() {
        EntryBlock::new().set(LEAF_STACK_POINTER_WORD, 1);
    }

    /// A frame of the machine code's, holding a word, which calls a leaf
    /// that reads it: only the reads `entry`, the entry's marker, allows.
    #[inline(never)]
    fn machine_frame(entry: Option<usize>, block: &EntryBlock) -> Option<u64> {
        let words = std::hint::black_box([7u64, 11u64]);
        let address = address_of(&words[0]) as u64;
        let read = leaf(address, entry, block);
        std::hint::black_box(&words);
        read
    }

    /// The leaf: reads `address` before the leaf call's stack pointer is
    /// set and from below it, and a word of its own frame. The stack
    /// pointer stands in as a local of the leaf's, which lies below the
    /// machine code's frame as the leaf call's stack pointer does.
    #[inline(never)]
    fn leaf(address: u64, entry: Option<usize>, block: &EntryBlock) -> Option<u64> {
        let marker = 0u8;
        let own = std::hint::black_box(5u64);
        let leaf_marker = address_of(&marker);
        let Some(entry) = entry else {
            return machine_word(address);
        };
        assert_eq!(machine_word(address), None, "before the first leaf call");
        block.set_own(LEAF_STACK_POINTER_WORD, leaf_marker as u64);
        // The frames lie as the stack grows, downwards, unless the
        // compiler laid them otherwise, which leaves nothing to check.
        if (leaf_marker as u64) <= address && address + 8 <= entry as u64 {
            assert_eq!(machine_word(address), Some(7));
            assert_eq!(machine_word(address + 1), None, "misaligned");
        }
        assert_eq!(machine_word(entry as u64 + 64), None, "above the entry");
        let own_address = address_of(&own) as u64;
        if own_address < leaf_marker as u64 {
            assert_eq!(machine_word(own_address), None, "the leaf's own frame");
        }
        std::hint::black_box(&marker);
        None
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
