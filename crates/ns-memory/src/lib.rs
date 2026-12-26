//! Reserved, committed and protected memory for the object space and the
//! activation stack.
//!
//! One `Reservation` is one contiguous address range, reserved once and
//! committed as a space grows, so that a handle can be a byte offset from a
//! fixed base (docs/design/memory.md, "The memory layer"). This is
//! the only crate in the workspace with `unsafe` code: every operating-system
//! call is in `platform`, and everything this crate hands out is safe to use.
//! The heap reads its objects through `Reservation::prefix`, the committed
//! read-write range at the base, which is lent in O(1), and its activation
//! stack, which grows downwards, through the range at the high end
//! (`Reservation::accessible_suffix`), whose words `suffix_word` and its
//! neighbours number from that end, one comparison an access. The heap's
//! young allocations bump a cursor
//! the reservation holds (`Reservation::bump`), one comparison against a
//! limit inside that prefix; the cursor's two words lie in a cage's words
//! page or apart (`SharedCursor`), and machine code bumps them in place.
//!
//! The JIT's machine code lives in a `CodeZone`, mapped twice, one view
//! executable and one writable, and written only through its `CodeWriter`
//! (docs/design/execution.md, "Executable memory"); `CodeZone::enter` runs
//! it, and it calls Rust back through the zone's leaf shim. Before it
//! enters, the JIT asks `native_stack::remaining_bytes` whether the
//! running thread's stack has room for the leaves the code calls, whose
//! frames lie on the activation stack, and before it makes a zone at all,
//! it asks `shadow_stack::refuses_rewritten_returns` whether the process
//! may leave frames otherwise than by their returns.
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(clippy::undocumented_unsafe_blocks)]

mod cage;
mod code_zone;
mod in_place;
pub mod native_stack;
mod page_map;
mod platform;
mod random;
pub mod reach;
pub mod shadow_stack;

use std::cell::Cell;
use std::ops::Range;
use std::ptr::NonNull;

pub use cage::{CAGE_GRANULARITY, Cage};
pub use code_zone::{CodeOffset, CodeWriter, CodeZone, ENTRY_BLOCK_WORDS, EntryBlock, Leaf};
pub use in_place::{SharedWords, WordsPage};
use page_map::PageMap;
pub use random::{RandomError, fill_random};

/// How a committed page range may be accessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    /// Any access faults, and a stale offset into such a range finds no
    /// slice rather than reading whatever the collector left there. The
    /// heap protects nothing yet: its accessors lend only the words below
    /// the top, which already refuses an offset into the vacated tail
    /// (docs/design/memory.md, "The object space").
    NoAccess,
    /// Readable and writable.
    ReadWrite,
}

/// The operation a refusal came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Reserve,
    Commit,
    Decommit,
    Protect,
    /// Creating and mapping a code zone's views.
    Map,
}

/// Why an operation on a reservation did not happen. Nothing here panics:
/// a refusal is a value, and what running out of memory does is the heap's
/// to decide -- today it aborts, as a failed allocation of the Rust
/// allocator does (docs/design/memory.md, "The object space").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    /// The range is empty, not aligned as the operation requires, or not
    /// inside the reservation. No system call was made.
    InvalidRange,
    /// `protect` on a range that is not entirely committed.
    NotCommitted,
    /// The operating system refused; `code` is its error number
    /// (`GetLastError` on Windows, `errno` elsewhere).
    Refused { operation: Operation, code: i32 },
    /// The operating system lacks what a code zone needs, named by
    /// `requirement`; no zone was made.
    Unsupported { requirement: &'static str },
    /// A cage's region another claim holds (`Cage::reservation`,
    /// `Cage::code_zone`).
    Claimed,
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryError::InvalidRange => write!(
                formatter,
                "the range is not aligned or not inside the reservation"
            ),
            MemoryError::NotCommitted => write!(formatter, "the range is not entirely committed"),
            MemoryError::Claimed => write!(formatter, "the cage's region is claimed already"),
            MemoryError::Unsupported { requirement } => {
                write!(formatter, "the code zone needs {requirement}")
            }
            MemoryError::Refused { operation, code } => {
                let verb = match operation {
                    Operation::Reserve => "reserve",
                    Operation::Commit => "commit",
                    Operation::Decommit => "decommit",
                    Operation::Protect => "protect",
                    Operation::Map => "map",
                };
                write!(
                    formatter,
                    "the operating system refused to {verb} memory (error {code})"
                )
            }
        }
    }
}

impl std::error::Error for MemoryError {}

/// Where the next bump allocation begins and where none may end, in byte
/// offsets: the top word, then the limit word 8 bytes past it. The limit
/// never lies past the committed read-write prefix (`set_bump` checks it,
/// and `record` clamps it when the prefix shrinks), and the top is a
/// multiple of 8 inside the reservation, so a bump that stays within the
/// limit lends committed, initialized words.
///
/// Machine code bumps the cursor too, reading and writing both words in
/// place through `address` between two calls into Rust, so the words lie
/// in place of their own (`in_place`) -- an allocation, or a cage's words
/// page (`WordsPage::place_cursor`) -- rather than inline in the
/// reservation, which the code's caller holds a `&mut` to for the whole
/// time the code runs: an access through an address taken from the
/// reservation's own bytes would be foreign to that reference, undefined
/// behaviour once Rust wrote the word in between. Machine code keeps the
/// cursor's invariant as the reservation does: it moves the top only by a
/// bump that ends within the limit, and writes nothing else.
pub struct SharedCursor {
    words: in_place::InPlace<[Cell<usize>; 2]>,
}

impl SharedCursor {
    /// Where the top word lies in the allocation.
    const TOP: usize = 0;
    /// Where the limit word lies.
    const LIMIT: usize = 1;

    fn new() -> SharedCursor {
        SharedCursor {
            words: in_place::InPlace::shared([Cell::new(0), Cell::new(0)]),
        }
    }

    #[inline(always)]
    fn top(&self) -> usize {
        self.words.get()[Self::TOP].get()
    }

    #[inline(always)]
    fn limit(&self) -> usize {
        self.words.get()[Self::LIMIT].get()
    }

    #[inline(always)]
    fn set_top(&self, top: usize) {
        self.words.get()[Self::TOP].set(top);
    }

    fn set_limit(&self, limit: usize) {
        self.words.get()[Self::LIMIT].set(limit);
    }

    /// The top word's address, its provenance exposed; the limit word lies
    /// 8 bytes past it. The words never move while the cursor lives, so
    /// the address lasts as long as the cursor: until the reservation goes
    /// or `WordsPage::place_cursor` replaces the cursor.
    fn address(&self) -> usize {
        self.words.address()
    }
}

/// One contiguous reserved address range and the record of which pages of it
/// are committed and how they are protected. The base never moves, so a byte
/// offset from it can serve as a handle. The heap's access path is
/// `prefix`: the end of the committed read-write range at the base is kept
/// as a field, refreshed whenever the page map changes. A reservation that
/// is committed from its high end down is read through `suffix`, `suffix_word`
/// and their neighbours, the committed range that ends there kept likewise.
pub struct Reservation {
    base: NonNull<u8>,
    /// The cage's claim of the region this reservation is, given back when
    /// it is dropped; `None` for a reservation of its own.
    claim: Option<cage::Claim>,
    size: usize,
    pages: PageMap,
    accessible_prefix: usize,
    /// The first word past the last the suffix lends, which `suffix_word`
    /// counts down from -- the reservation's end but for the words kept out
    /// of the suffix (`keep_past_suffix`): kept rather than computed, since
    /// the activation stack's every register access starts from it.
    high_end: NonNull<u64>,
    /// The words between `high_end` and the reservation's end, which no
    /// suffix lends.
    past_suffix: usize,
    /// The length of the committed read-write range that ends at the high
    /// end, in words, so that `suffix_word` compares without a shift.
    suffix_words: usize,
    /// `!suffix_words`, which every place of a word of the suffix lies above
    /// (`suffix_word_at`).
    suffix_floor: usize,
    cursor: SharedCursor,
}

impl Reservation {
    /// The page size: commit, decommit and protect work on multiples of it.
    pub fn page_size() -> usize {
        reach::record(reach::Reach::Platform);
        platform::page_size()
    }

    /// Reserves at least `bytes` of address space, committing none of it.
    /// The size is rounded up to the platform's reservation granularity; a
    /// size whose rounding up overflows `usize`, or passes `isize::MAX`,
    /// answers `InvalidRange`. No slice may be longer than `isize::MAX`
    /// bytes, so bounding the reservation once is what lets every lending
    /// below skip that comparison.
    pub fn reserve(bytes: usize) -> Result<Reservation, MemoryError> {
        reach::record(reach::Reach::Platform);
        if bytes == 0 {
            return Err(MemoryError::InvalidRange);
        }
        let granularity = platform::reservation_granularity();
        let size = bytes
            .checked_add(granularity - 1)
            .map(|rounded| rounded / granularity * granularity)
            .filter(|size| *size <= isize::MAX as usize)
            .ok_or(MemoryError::InvalidRange)?;
        // SAFETY: reserving touches no memory the program owns.
        let base = unsafe { platform::reserve(size) }.map_err(|code| MemoryError::Refused {
            operation: Operation::Reserve,
            code,
        })?;
        Ok(Reservation {
            base,
            claim: None,
            size,
            pages: PageMap::new(),
            accessible_prefix: 0,
            high_end: high_end_of(base, size),
            past_suffix: 0,
            suffix_words: 0,
            suffix_floor: !0,
            cursor: SharedCursor::new(),
        })
    }

    /// The reservation a cage's region is: `base`, `size` bytes, held by
    /// `claim` (`Cage::reservation`).
    pub(crate) fn in_cage(base: NonNull<u8>, size: usize, claim: cage::Claim) -> Reservation {
        Reservation {
            base,
            claim: Some(claim),
            size,
            pages: PageMap::new(),
            accessible_prefix: 0,
            high_end: high_end_of(base, size),
            past_suffix: 0,
            suffix_words: 0,
            suffix_floor: !0,
            cursor: SharedCursor::new(),
        }
    }

    /// Moves the bump cursor's two words to `words`, a place of a cage's
    /// words page (`WordsPage::place_cursor`), carrying its top and limit
    /// over.
    pub(crate) fn place_cursor(&mut self, words: in_place::InPlace<[Cell<usize>; 2]>) {
        let cursor = SharedCursor { words };
        cursor.set_top(self.cursor.top());
        cursor.set_limit(self.cursor.limit());
        self.cursor = cursor;
    }

    /// The reserved size in bytes.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Makes `range` committed and read-write. Pages committed before keep
    /// their contents; pages committed now read as zero.
    pub fn commit(&mut self, range: Range<usize>) -> Result<(), MemoryError> {
        self.check_pages(&range)?;
        // SAFETY: `check_pages` placed the range inside this reservation on
        // page boundaries.
        unsafe { platform::commit(self.address(range.start), range.len()) }.map_err(|code| {
            MemoryError::Refused {
                operation: Operation::Commit,
                code,
            }
        })?;
        self.record(range, Some(Protection::ReadWrite));
        Ok(())
    }

    /// Gives `range` back to the system; its contents are gone, and a later
    /// commit reads zeros. Takes `&mut self` so that no lent slice survives it.
    pub fn decommit(&mut self, range: Range<usize>) -> Result<(), MemoryError> {
        self.check_pages(&range)?;
        // SAFETY: the range is ours and page-aligned, and `&mut self` means no
        // slice into it is alive.
        let outcome = unsafe { platform::decommit(self.address(range.start), range.len()) };
        if let Err(code) = outcome {
            self.record_failure(range, None);
            return Err(MemoryError::Refused {
                operation: Operation::Decommit,
                code,
            });
        }
        self.record(range, None);
        Ok(())
    }

    /// Changes the protection of a committed `range`, keeping its contents.
    /// Takes `&mut self` so that no lent slice survives a change to no-access.
    pub fn protect(
        &mut self,
        range: Range<usize>,
        protection: Protection,
    ) -> Result<(), MemoryError> {
        self.check_pages(&range)?;
        if !self.pages.is_committed(range.clone()) {
            return Err(MemoryError::NotCommitted);
        }
        // SAFETY: the range is ours, page-aligned and committed, and `&mut self`
        // means no slice into it is alive.
        let outcome =
            unsafe { platform::protect(self.address(range.start), range.len(), protection) };
        if let Err(code) = outcome {
            if protection == Protection::NoAccess {
                self.record_failure(range, Some(Protection::NoAccess));
            }
            return Err(MemoryError::Refused {
                operation: Operation::Protect,
                code,
            });
        }
        self.record(range, Some(protection));
        Ok(())
    }

    /// The words of `range` -- byte offsets, 8-byte aligned -- when every
    /// byte of it is committed read-write, and `None` otherwise. An offset
    /// into a protected or uncommitted range finds no slice: that is the
    /// bounds check the object space's accessors rely on.
    pub fn words(&self, range: Range<usize>) -> Option<&[u64]> {
        self.check_words(&range)?;
        // SAFETY: `check_words` found the range inside the reservation,
        // 8-byte aligned (the base is page-aligned) and entirely committed
        // read-write; `&self` keeps `protect` and `decommit` away while the
        // slice lives, and committed memory is initialized (zero or written).
        Some(unsafe {
            std::slice::from_raw_parts(self.address(range.start).cast::<u64>(), range.len() / 8)
        })
    }

    /// As `words`, mutably.
    pub fn words_mut(&mut self, range: Range<usize>) -> Option<&mut [u64]> {
        self.check_words(&range)?;
        // SAFETY: as for `words`, and `&mut self` makes the slice unique.
        Some(unsafe {
            std::slice::from_raw_parts_mut(self.address(range.start).cast::<u64>(), range.len() / 8)
        })
    }

    /// Several disjoint ranges lent mutably at once -- the heap's spaces for
    /// one step -- or `None` when any is inaccessible or two overlap.
    pub fn split_words_mut<const COUNT: usize>(
        &mut self,
        ranges: [Range<usize>; COUNT],
    ) -> Option<[&mut [u64]; COUNT]> {
        for (index, range) in ranges.iter().enumerate() {
            self.check_words(range)?;
            for other in &ranges[index + 1..] {
                if range.start < other.end && other.start < range.end {
                    return None;
                }
            }
        }
        let base = self.base;
        Some(ranges.map(|range| {
            // SAFETY: every range was checked as `words_mut` checks one, and
            // no two overlap, so the slices never alias; `&mut self` keeps
            // everything else away while they live.
            unsafe {
                std::slice::from_raw_parts_mut(
                    base.as_ptr().wrapping_add(range.start).cast::<u64>(),
                    range.len() / 8,
                )
            }
        }))
    }

    /// A non-empty range inside the reservation, 8-byte aligned, committed
    /// read-write throughout.
    fn check_words(&self, range: &Range<usize>) -> Option<()> {
        let aligned = range.start.is_multiple_of(8) && range.end.is_multiple_of(8);
        // Inside the reservation, which `reserve` bounds by `isize::MAX`, is
        // also the byte length `from_raw_parts` allows.
        let inside = range.start < range.end && range.end <= self.size;
        (aligned && inside && self.pages.is_accessible(range.clone())).then_some(())
    }

    /// Records the state of `range` after a system call on it failed. The rule:
    /// after a failure the map may under-report access but never over-report
    /// it. A failed `mprotect` may have changed some pages before it failed,
    /// and a failed `mmap(MAP_FIXED)` may already have discarded the old
    /// mapping, so the caller passes the most restrictive state the call
    /// could have left, and `words` never lends memory the map calls
    /// accessible but the system no longer does.
    fn record_failure(&mut self, range: Range<usize>, conservative: Option<Protection>) {
        self.record(range, conservative);
    }

    /// Every change to the page map goes through here, so the prefix and the
    /// suffix the heap reads on every access are never stale.
    fn record(&mut self, range: Range<usize>, state: Option<Protection>) {
        self.pages.set(range, state);
        self.accessible_prefix = self.pages.accessible_prefix();
        self.suffix_words =
            (self.pages.accessible_suffix(self.size) / 8).saturating_sub(self.past_suffix);
        self.suffix_floor = !self.suffix_words;
        // A shrunken prefix takes the cursor's limit with it, so no bump
        // lends memory that is no longer committed.
        self.cursor
            .set_limit(self.cursor.limit().min(self.accessible_prefix));
    }

    /// Where the next bump begins.
    #[inline(always)]
    pub fn bump_top(&self) -> usize {
        self.cursor.top()
    }

    /// Where no bump may end past.
    pub fn bump_limit(&self) -> usize {
        self.cursor.limit()
    }

    /// The address of the bump cursor's top word, its provenance exposed,
    /// the limit word 8 bytes past it (`SharedCursor`): machine code bumps
    /// the cursor in place there, as `bump` does, and the next `bump` goes
    /// on from wherever it left the top. It lasts as long as the
    /// reservation, or until `WordsPage::place_cursor` moves the cursor,
    /// which is done before the address is first read.
    pub fn bump_cursor_address(&self) -> usize {
        self.cursor.address()
    }

    /// Places the bump cursor. Both offsets are multiples of 8; `top` lies
    /// inside the reservation and `limit` inside the committed read-write
    /// prefix. A `limit` below `top` is allowed, and refuses every bump
    /// until the cursor is placed again. `InvalidRange` otherwise, the
    /// cursor untouched.
    pub fn set_bump(&mut self, top: usize, limit: usize) -> Result<(), MemoryError> {
        let aligned = top.is_multiple_of(8) && limit.is_multiple_of(8);
        if !aligned || top > self.size || limit > self.accessible_prefix {
            return Err(MemoryError::InvalidRange);
        }
        self.cursor.set_top(top);
        self.cursor.set_limit(limit);
        Ok(())
    }

    /// Bumps the cursor by `words` words when they end within its limit,
    /// and lends exactly those words, whatever they hold, with their byte
    /// offset; `None`, the cursor untouched, otherwise. One comparison:
    /// a `u8` count cannot carry the top past the end of the address
    /// space, and the subtraction saturates when the limit lies below the
    /// top.
    #[inline(always)]
    pub fn bump(&mut self, words: u8) -> Option<(usize, &mut [u64])> {
        let start = self.cursor.top();
        let bytes = usize::from(words) * 8;
        if bytes > self.cursor.limit().saturating_sub(start) {
            return None;
        }
        self.cursor.set_top(start + bytes);
        // SAFETY: `bytes <= limit - start` with `limit <= accessible_prefix`
        // -- which every writer of the cursor keeps, machine code included
        // (`SharedCursor`) --
        // or `bytes == 0`, which lends an empty slice at an aligned address
        // inside the reservation; so every byte lent is committed read-write
        // and initialized; `start` is a
        // multiple of 8 above a page-aligned base, so the words are
        // aligned; the cursor moved past them, so no later bump lends them
        // again, and `&mut self` keeps every other slice away while this
        // one lives.
        let words = unsafe {
            std::slice::from_raw_parts_mut(self.address(start).cast::<u64>(), usize::from(words))
        };
        Some((start, words))
    }

    /// `bump` for a fixed number of words, lent as an array, so that a
    /// caller's stores into it carry no index check.
    #[inline(always)]
    pub fn bump_array<const COUNT: usize>(&mut self) -> Option<(usize, &mut [u64; COUNT])> {
        const { assert!(COUNT <= u8::MAX as usize) };
        let start = self.cursor.top();
        let bytes = COUNT * 8;
        if bytes > self.cursor.limit().saturating_sub(start) {
            return None;
        }
        self.cursor.set_top(start + bytes);
        // SAFETY: as for `bump`, for `COUNT` words; an array of `u64` has
        // their alignment.
        let words = unsafe { &mut *self.address(start).cast::<[u64; COUNT]>() };
        Some((start, words))
    }

    /// The cold bump, of any size, within `ceiling` rather than the limit:
    /// answers the byte offset of the first word, and lends nothing (the
    /// caller writes through `prefix_mut`). `None`, the cursor untouched,
    /// when the words would end past `ceiling` or `ceiling` lies past the
    /// committed read-write prefix.
    pub fn bump_up_to(&mut self, words: usize, ceiling: usize) -> Option<usize> {
        let start = self.cursor.top();
        let end = words
            .checked_mul(8)
            .and_then(|bytes| start.checked_add(bytes))?;
        if end > ceiling || ceiling > self.accessible_prefix {
            return None;
        }
        self.cursor.set_top(end);
        Some(start)
    }

    /// The words of `0..end` when every byte of it is committed read-write --
    /// the heap's space, read on every access, so this is one comparison
    /// against the end the page map last reported rather than a walk of it.
    /// `end` must be a multiple of 8; 0 lends an empty slice.
    ///
    /// Inlined, with `prefix_mut` and `check_prefix`: every object access of
    /// the heap goes through one of them, and a call there would outweigh the
    /// comparison it makes.
    #[inline]
    pub fn prefix(&self, end: usize) -> Option<&[u64]> {
        self.check_prefix(end)?;
        // SAFETY: `check_prefix` found `0..end` inside the committed read-write
        // prefix, which starts at the page-aligned base, so it is 8-byte
        // aligned and initialized; `&self` keeps `protect` and `decommit` away
        // while the slice lives.
        Some(unsafe { std::slice::from_raw_parts(self.base.as_ptr().cast::<u64>(), end / 8) })
    }

    /// As `prefix`, mutably.
    #[inline]
    pub fn prefix_mut(&mut self, end: usize) -> Option<&mut [u64]> {
        self.check_prefix(end)?;
        // SAFETY: as for `prefix`, and `&mut self` makes the slice unique.
        Some(unsafe { std::slice::from_raw_parts_mut(self.base.as_ptr().cast::<u64>(), end / 8) })
    }

    /// The accessible prefix lies inside the reservation, which `reserve`
    /// bounds by `isize::MAX`, so `end` needs no comparison against it.
    #[inline]
    fn check_prefix(&self, end: usize) -> Option<()> {
        (end.is_multiple_of(8) && end <= self.accessible_prefix).then_some(())
    }

    /// Keeps the reservation's last `words` words out of the suffix, whose
    /// numbering begins below them from now on: nothing the suffix lends
    /// reaches them, so that they read as the zero their page was committed
    /// with for as long as it stays committed. For a reservation of which
    /// nothing is committed yet, and for less than a page.
    ///
    /// # Panics
    ///
    /// For a reservation of which something is committed, and for `words`
    /// that fill a page.
    pub fn keep_past_suffix(&mut self, words: usize) {
        assert!(
            self.pages.accessible_suffix(self.size) == 0 && words < Reservation::page_size() / 8,
            "words are kept out of a suffix before it is committed, and less than a page of them"
        );
        self.past_suffix = words;
        // SAFETY: a reservation holds a page at least, and `words` fill less
        // than one, so the address lies inside it.
        self.high_end = unsafe { high_end_of(self.base, self.size).sub(words) };
    }

    /// The words `keep_past_suffix` kept out of the suffix, in address
    /// order; none while their page is not committed.
    pub fn words_past_suffix(&self) -> &[u64] {
        if self.pages.accessible_suffix(self.size) == 0 {
            return &[];
        }
        // SAFETY: the words are the reservation's last `past_suffix`, less
        // than a page of them, and the last page is committed read-write;
        // `&self` keeps `protect` and `decommit` away while the slice lives.
        unsafe { std::slice::from_raw_parts(self.high_end.as_ptr(), self.past_suffix) }
    }

    /// The words of the whole committed read-write range that ends at the
    /// reservation's high end, in address order, with no check at all: its
    /// length is the field every change to the page map refreshes.
    pub fn accessible_suffix(&self) -> &[u64] {
        // SAFETY: as for `suffix`, for every word of the suffix.
        unsafe {
            std::slice::from_raw_parts(self.word_from_end(self.suffix_words), self.suffix_words)
        }
    }

    /// The last `words` words of the reservation, in address order, when
    /// every one is committed read-write: `prefix` for what grows down from
    /// the high end, one comparison like it. 0 lends an empty slice.
    #[inline(always)]
    pub fn suffix(&self, words: usize) -> Option<&[u64]> {
        if words > self.suffix_words {
            return None;
        }
        // SAFETY: the last `suffix_words` words of the reservation are
        // committed read-write (`record`), and so initialized; the high end
        // is a page boundary, so they are 8-byte aligned; they lie inside
        // the reservation, which `reserve` bounds by `isize::MAX` bytes;
        // `&self` keeps `protect` and `decommit` away while the slice lives.
        Some(unsafe { std::slice::from_raw_parts(self.word_from_end(words), words) })
    }

    /// As `suffix`, mutably.
    #[inline(always)]
    pub fn suffix_mut(&mut self, words: usize) -> Option<&mut [u64]> {
        if words > self.suffix_words {
            return None;
        }
        // SAFETY: as for `suffix`, and `&mut self` makes the slice unique.
        Some(unsafe { std::slice::from_raw_parts_mut(self.word_from_end(words), words) })
    }

    /// Word `index` counted down from the reservation's high end, word 0
    /// the last. Panics past the committed read-write suffix: the one
    /// comparison the access makes, which the run loop makes for a register
    /// on nearly every instruction.
    #[inline(always)]
    pub fn suffix_word(&self, index: usize) -> u64 {
        if index >= self.suffix_words {
            past_the_suffix(index, self.suffix_words);
        }
        // SAFETY: `index < suffix_words`, so the word is one of `suffix`'s.
        unsafe { self.word_below(index).read() }
    }

    /// Writes the word `suffix_word` reads.
    #[inline(always)]
    pub fn set_suffix_word(&mut self, index: usize, bits: u64) {
        if index >= self.suffix_words {
            past_the_suffix(index, self.suffix_words);
        }
        // SAFETY: as for `suffix_word`, and `&mut self` keeps every slice of
        // the reservation away.
        unsafe { self.word_below(index).write(bits) }
    }

    /// `suffix_word` of word `index + further`: one comparison, of the sum,
    /// and an address in which a constant `further` is the processor's
    /// displacement, where the sum counted down would be computed.
    #[inline(always)]
    pub fn suffix_word_past(&self, index: usize, further: usize) -> u64 {
        let word = index.wrapping_add(further);
        if word >= self.suffix_words {
            past_the_suffix(word, self.suffix_words);
        }
        // SAFETY: `word < suffix_words`, so the word is one of `suffix`'s, and
        // the address, computed modulo the address space as the sum was, is
        // `word_below(word)`.
        unsafe { self.word_below(index).wrapping_sub(further).read() }
    }

    /// Writes the word `suffix_word_past` reads.
    #[inline(always)]
    pub fn set_suffix_word_past(&mut self, index: usize, further: usize, bits: u64) {
        let word = index.wrapping_add(further);
        if word >= self.suffix_words {
            past_the_suffix(word, self.suffix_words);
        }
        // SAFETY: as for `suffix_word_past`, and `&mut self` keeps every
        // slice of the reservation away.
        unsafe { self.word_below(index).wrapping_sub(further).write(bits) }
    }

    /// The word at `place`, the complement of its index: word `index` lies
    /// `!index` words from the high end as a signed number, so what holds
    /// `!base` finds word `base + further` at `!base - further` in one
    /// subtraction, which both the comparison and the address take. Panics
    /// past the committed read-write suffix, as `suffix_word` does.
    #[inline(always)]
    pub fn suffix_word_at(&self, place: usize) -> u64 {
        if place <= self.suffix_floor {
            past_the_suffix(!place, self.suffix_words);
        }
        // SAFETY: `place > !suffix_words` is `!place < suffix_words`, so the
        // word is one of `suffix`'s, and the address is `word_below(!place)`.
        unsafe { self.word_at(place).read() }
    }

    /// Writes the word `suffix_word_at` reads.
    #[inline(always)]
    pub fn set_suffix_word_at(&mut self, place: usize, bits: u64) {
        if place <= self.suffix_floor {
            past_the_suffix(!place, self.suffix_words);
        }
        // SAFETY: as for `suffix_word_at`, and `&mut self` keeps every slice
        // of the reservation away.
        unsafe { self.word_at(place).write(bits) }
    }

    /// The `COUNT` words from word `index` on, counted down from the high
    /// end as `suffix_word` counts: in address order, so that word `index`
    /// is the last of the array. One comparison for all of them; `None`
    /// where one lies past the committed read-write suffix.
    #[inline(always)]
    pub fn suffix_array<const COUNT: usize>(&self, index: usize) -> Option<&[u64; COUNT]> {
        if index >= self.suffix_words || COUNT > self.suffix_words - index {
            return None;
        }
        // SAFETY: `index + COUNT <= suffix_words`, so the words are among
        // `suffix`'s; an array of `u64` has their alignment.
        Some(unsafe { &*self.word_from_end(index + COUNT).cast::<[u64; COUNT]>() })
    }

    /// The address `words` words below the high end. `wrapping_sub` keeps it
    /// safe; every caller has checked that the words are the suffix's.
    /// Derived from the pointer the reservation keeps, never from a slice
    /// (`base_address`).
    #[inline(always)]
    fn word_from_end(&self, words: usize) -> *mut u64 {
        self.high_end.as_ptr().wrapping_sub(words)
    }

    /// Words `index..end`, counted down from the high end, in two pieces:
    /// the first `COUNT` as an array, and the rest, each in address order.
    /// One comparison of the range against the committed read-write suffix,
    /// and the array's address counted from `index` alone, so that a
    /// constant place in it is a displacement. `None` where the range is
    /// shorter than `COUNT` or passes the suffix.
    #[inline(always)]
    pub fn suffix_split_mut<const COUNT: usize>(
        &mut self,
        index: usize,
        end: usize,
    ) -> Option<(&mut [u64; COUNT], &mut [u64])> {
        if end > self.suffix_words || index > end || COUNT > end - index {
            return None;
        }
        let first = self
            .word_from_end(index)
            .wrapping_sub(COUNT)
            .cast::<[u64; COUNT]>();
        let rest = self.word_from_end(end);
        // SAFETY: `index + COUNT <= end <= suffix_words`, so both pieces lie
        // among `suffix`'s words, the array's `index..index + COUNT` and the
        // slice's `index + COUNT..end`, which are disjoint; `&mut self`
        // makes both unique.
        Some(unsafe {
            (
                &mut *first,
                std::slice::from_raw_parts_mut(rest, end - index - COUNT),
            )
        })
    }

    /// The address of word `index` counted down from the high end: the high
    /// end and `-(index + 1)` words, which is `!index` as a signed number,
    /// so that the processor's scaled addressing takes it after one
    /// instruction, where the subtraction written out takes two.
    #[inline(always)]
    fn word_below(&self, index: usize) -> *mut u64 {
        self.word_at(!index)
    }

    /// The address `place` words from the high end, `place` read as a signed
    /// number.
    #[inline(always)]
    fn word_at(&self, place: usize) -> *mut u64 {
        self.high_end.as_ptr().wrapping_offset(place.cast_signed())
    }

    /// The address of the high end the suffix is counted from, the first past
    /// the last byte it lends (`keep_past_suffix`), its provenance exposed
    /// as `base_address` exposes the base's and under the same rule of
    /// aliasing: machine code addresses the activation stack's frames down
    /// from it.
    pub fn high_end_address(&self) -> usize {
        self.high_end.as_ptr().expose_provenance()
    }

    /// The reservation's base address, its provenance exposed, for machine
    /// code that addresses the memory itself -- the JIT's, which reaches
    /// the object space's fields from it, and the activation stack's frames
    /// from the other end (`high_end_address`).
    /// It creates no reference to the memory: no slice, and so no retag.
    ///
    /// Aliasing: machine code reaches the memory through this address while
    /// Rust code reborrows the reservation through `prefix`, `suffix` and
    /// their neighbours between two leaf calls. The address is taken from
    /// the pointer the reservation keeps, which it obtained from the
    /// mapping, and every slice those accessors lend is derived from that
    /// same pointer afresh. So a write through a slice is an access by a
    /// child of the pointer the address carries, never a foreign one to
    /// it, and leaves the address valid; the machine code's access is
    /// foreign only to slices, none of which is alive then -- each lives
    /// within one accessor's caller, which returned before the code went
    /// on. An address taken from such a slice instead (`as_mut_ptr` on
    /// `prefix_mut`) would be a child of that `&mut` retag, which the
    /// next sibling slice's write invalidates under Tree Borrows: undefined
    /// behaviour that no processor notices and Miri cannot run machine
    /// code to find.
    pub fn base_address(&self) -> usize {
        self.base.as_ptr().expose_provenance()
    }

    /// A non-empty range inside the reservation, on page boundaries.
    fn check_pages(&self, range: &Range<usize>) -> Result<(), MemoryError> {
        let page = platform::page_size();
        let aligned = range.start.is_multiple_of(page) && range.end.is_multiple_of(page);
        if range.start < range.end && range.end <= self.size && aligned {
            Ok(())
        } else {
            Err(MemoryError::InvalidRange)
        }
    }

    fn address(&self, offset: usize) -> *mut u8 {
        // `wrapping_add` keeps this safe; every caller has checked that
        // `offset` lies inside the reservation.
        self.base.as_ptr().wrapping_add(offset)
    }
}

/// The first word past a reservation of `size` bytes at `base`, whose
/// provenance is the base's. `size` is a multiple of the page size, and so
/// of 8.
fn high_end_of(base: NonNull<u8>, size: usize) -> NonNull<u64> {
    // SAFETY: the reservation is one allocated range of `size` bytes, at most
    // `isize::MAX`, so its end is in bounds of it and not null.
    unsafe { base.add(size) }.cast()
}

/// The refusal of `suffix_word` and `set_suffix_word`, out of line of the
/// access.
#[cold]
#[inline(never)]
fn past_the_suffix(index: usize, words: usize) -> ! {
    panic!("word {index} from the high end lies past the committed suffix of {words} words")
}

impl Drop for Reservation {
    fn drop(&mut self) {
        match self.claim.take() {
            Some(claim) => {
                // SAFETY: the reservation is the claimed region, `size`
                // bytes from `base`, and `&mut self` in `drop` means nothing
                // refers into it any more.
                match unsafe { platform::return_region(self.base.as_ptr(), self.size) } {
                    Ok(()) => drop(claim),
                    // A region not given back whole holds the old words or
                    // is no placeholder: claimed again, it would break a
                    // claim's promise of fresh pages, so it stays claimed
                    // until the cage is released.
                    Err(_) => claim.keep(),
                }
            }
            // SAFETY: `base` is this reservation's own base, and `&mut self`
            // in `drop` means nothing refers into it any more.
            None => unsafe { platform::release(self.base.as_ptr(), self.size) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_is_lent_up_to_the_end_of_the_committed_read_write_range() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(4 * page).expect("reserve");
        assert!(reservation.prefix(8).is_none(), "nothing committed yet");
        assert_eq!(reservation.prefix(0).map(<[u64]>::len), Some(0));
        reservation.commit(0..2 * page).expect("commit");
        assert_eq!(
            reservation.prefix(2 * page).map(<[u64]>::len),
            Some(2 * page / 8)
        );
        assert!(reservation.prefix(2 * page + 8).is_none());
        assert!(
            reservation.prefix(12).is_none(),
            "an end that is no word boundary"
        );
        reservation.commit(2 * page..3 * page).expect("commit");
        assert!(reservation.prefix(3 * page).is_some());
        reservation
            .protect(page..2 * page, Protection::NoAccess)
            .expect("protect");
        assert!(reservation.prefix(page).is_some());
        assert!(reservation.prefix(page + 8).is_none());
        reservation.decommit(0..page).expect("decommit");
        assert!(reservation.prefix(8).is_none());
    }

    /// The words a stack that grows downwards uses: committed, given back
    /// and lent from the reservation's high end.
    #[test]
    fn the_accessible_suffix_grows_and_shrinks_at_its_low_end() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        assert!(
            reservation.accessible_suffix().is_empty(),
            "nothing committed yet"
        );
        reservation.commit(size - page..size).expect("commit");
        assert_eq!(reservation.accessible_suffix().len(), page / 8);
        reservation.set_suffix_word(0, 0xABCD);
        assert_eq!(reservation.words(size - 8..size), Some(&[0xABCD][..]));
        reservation
            .commit(size - 3 * page..size - page)
            .expect("commit");
        assert_eq!(reservation.accessible_suffix().len(), 3 * page / 8);
        reservation.set_suffix_word(page / 8, 0x1234);
        assert_eq!(
            reservation.words(size - page - 8..size - page),
            Some(&[0x1234][..]),
            "the word a page below the highest"
        );
        assert_eq!(reservation.suffix_word(0), 0xABCD);
        reservation
            .decommit(size - 3 * page..size - page)
            .expect("decommit");
        assert_eq!(reservation.accessible_suffix().len(), page / 8);
        assert_eq!(reservation.suffix_word(0), 0xABCD, "the rest is kept");
        reservation.commit(0..page).expect("commit");
        assert_eq!(
            reservation.accessible_suffix().len(),
            page / 8,
            "the low end's pages belong to no suffix"
        );
        assert_eq!(reservation.prefix(page).map(<[u64]>::len), Some(page / 8));
    }

    /// Words are lent from the high end, the highest address last in the
    /// slice and first in the numbering.
    #[test]
    fn a_suffix_numbers_its_words_from_the_high_end() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        reservation.commit(size - page..size).expect("commit");
        reservation
            .suffix_mut(4)
            .expect("committed")
            .copy_from_slice(&[3, 2, 1, 0]);
        for index in 0..4u64 {
            assert_eq!(
                reservation.suffix_word(usize::try_from(index).expect("small")),
                index
            );
        }
        assert_eq!(reservation.suffix_word_past(1, 2), 3);
        assert_eq!(reservation.suffix_word_at(!1 - 2), 3);
        reservation.set_suffix_word_past(2, 2, 4);
        assert_eq!(reservation.suffix_word(4), 4);
        assert_eq!(reservation.suffix(2), Some(&[1, 0][..]));
        let (first, rest) = reservation.suffix_split_mut::<2>(1, 4).expect("committed");
        assert_eq!((first, rest), (&mut [2, 1], &mut [3][..]));
        assert!(reservation.suffix_split_mut::<2>(1, 2).is_none());
        assert!(reservation.suffix_split_mut::<2>(4, 1).is_none());
        assert!(reservation.suffix_split_mut::<2>(1, page / 8 + 1).is_none());
        assert_eq!(reservation.suffix_array::<3>(1), Some(&[3, 2, 1]));
        assert_eq!(
            reservation.high_end_address(),
            reservation.base_address() + size
        );
    }

    /// Words kept past the suffix are lent by none of its accessors and read
    /// as zero while their page stays committed.
    #[test]
    fn words_kept_past_the_suffix_stay_zero() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        reservation.keep_past_suffix(8);
        assert!(reservation.words_past_suffix().is_empty());
        assert_eq!(
            reservation.high_end_address(),
            reservation.base_address() + size - 64
        );
        reservation.commit(size - 2 * page..size).expect("commit");
        let words = 2 * page / 8 - 8;
        assert_eq!(reservation.accessible_suffix().len(), words);
        assert!(reservation.suffix(words + 1).is_none());
        reservation.suffix_mut(words).expect("committed").fill(!0);
        assert_eq!(reservation.words_past_suffix(), [0; 8]);
        reservation
            .decommit(size - 2 * page..size - page)
            .expect("decommit");
        assert_eq!(reservation.accessible_suffix().len(), page / 8 - 8);
        assert_eq!(reservation.suffix_word(0), !0);
        assert_eq!(reservation.words_past_suffix(), [0; 8]);
    }

    #[test]
    fn a_read_past_the_low_end_of_the_suffix_is_refused() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        reservation.commit(size - page..size).expect("commit");
        let words = page / 8;
        assert!(reservation.suffix(words).is_some());
        assert!(reservation.suffix(words + 1).is_none());
        assert!(reservation.suffix_mut(words + 1).is_none());
        assert!(reservation.suffix_array::<2>(words - 2).is_some());
        assert!(reservation.suffix_array::<2>(words - 1).is_none());
        assert!(reservation.suffix_array::<2>(usize::MAX).is_none());
        for index in [words, usize::MAX] {
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                reservation.suffix_word(index)
            }));
            assert!(read.is_err(), "word {index} lies past the low end");
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                reservation.suffix_word_at(!index)
            }));
            assert!(read.is_err(), "the place of word {index}");
        }
        assert_eq!(reservation.suffix_word_at(!(words - 1)), 0);
        for (index, further) in [(words - 1, 1), (0, words), (words, usize::MAX - words)] {
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                reservation.suffix_word_past(index, further)
            }));
            assert!(read.is_err(), "word {index} + {further} lies past it too");
        }
    }

    #[test]
    #[should_panic(expected = "past the committed suffix")]
    fn a_write_past_the_low_end_of_the_suffix_is_refused() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        reservation.commit(size - page..size).expect("commit");
        reservation.set_suffix_word(page / 8, 1);
    }

    #[test]
    fn a_reservation_past_isize_max_is_refused() {
        assert!(matches!(
            Reservation::reserve(isize::MAX as usize + 1),
            Err(MemoryError::InvalidRange)
        ));
    }

    #[test]
    fn a_write_through_the_mutable_prefix_reads_back_through_words() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(page).expect("reserve");
        reservation.commit(0..page).expect("commit");
        let prefix = reservation.prefix_mut(16).expect("committed");
        prefix[1] = 0xABCD;
        assert_eq!(reservation.words(8..16), Some(&[0xABCD][..]));
    }

    #[test]
    fn a_recorded_failure_ends_the_prefix() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(2 * page).expect("reserve");
        reservation.commit(0..2 * page).expect("commit");
        reservation.record_failure(page..2 * page, None);
        assert!(reservation.prefix(page).is_some());
        assert!(reservation.prefix(page + 8).is_none());
    }

    #[test]
    fn a_recorded_failure_ends_the_suffix() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(1 << 20).expect("reserve");
        let size = reservation.size();
        reservation.commit(size - 2 * page..size).expect("commit");
        reservation.record_failure(size - 2 * page..size - page, None);
        assert_eq!(reservation.accessible_suffix().len(), page / 8);
        assert!(reservation.suffix(page / 8 + 1).is_none());
    }

    /// Pins the rule only: a range recorded after a failed call is no longer
    /// lent. It does not provoke an operating-system failure.
    #[test]
    fn a_range_recorded_after_a_failure_is_not_lent() {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(4 * page).expect("reserve");
        reservation.commit(0..2 * page).expect("commit");
        reservation.record_failure(0..page, Some(Protection::NoAccess));
        assert!(reservation.words(0..8).is_none());
        assert!(reservation.words(page..page + 8).is_some());
        reservation.record_failure(page..2 * page, None);
        assert!(reservation.words(page..page + 8).is_none());
    }

    /// A reservation of four pages with the first two committed.
    fn two_committed_pages() -> (Reservation, usize) {
        let page = Reservation::page_size();
        let mut reservation = Reservation::reserve(4 * page).expect("reserve");
        reservation.commit(0..2 * page).expect("commit");
        (reservation, page)
    }

    #[test]
    fn a_bump_lends_exactly_its_words_and_moves_the_top() {
        let (mut reservation, page) = two_committed_pages();
        reservation.set_bump(64, page).expect("inside the prefix");
        let (start, words) = reservation.bump(3).expect("room");
        assert_eq!(start, 64);
        assert_eq!(words.len(), 3);
        words.copy_from_slice(&[1, 2, 3]);
        assert_eq!(reservation.bump_top(), 64 + 3 * 8);
        let prefix = reservation.prefix(page).expect("committed");
        assert_eq!(&prefix[8..11], &[1, 2, 3]);
    }

    #[test]
    fn a_bump_past_the_limit_fails_and_leaves_the_top() {
        let (mut reservation, _) = two_committed_pages();
        reservation
            .set_bump(64, 64 + 2 * 8)
            .expect("inside the prefix");
        assert!(reservation.bump(3).is_none());
        assert_eq!(reservation.bump_top(), 64);
        assert!(reservation.bump(2).is_some());
        assert!(reservation.bump(1).is_none());
    }

    #[test]
    fn a_fixed_bump_lends_an_array() {
        let (mut reservation, page) = two_committed_pages();
        reservation.set_bump(0, page).expect("inside the prefix");
        let (start, words) = reservation.bump_array::<3>().expect("room");
        assert_eq!(start, 0);
        *words = [7, 8, 9];
        assert_eq!(reservation.bump_top(), 24);
    }

    #[test]
    fn set_bump_refuses_a_limit_past_the_committed_prefix_or_unaligned() {
        let (mut reservation, page) = two_committed_pages();
        assert_eq!(
            reservation.set_bump(0, 2 * page + 8),
            Err(MemoryError::InvalidRange)
        );
        assert_eq!(
            reservation.set_bump(4, page),
            Err(MemoryError::InvalidRange)
        );
        assert_eq!(
            reservation.set_bump(0, page + 4),
            Err(MemoryError::InvalidRange)
        );
        assert_eq!(
            reservation.set_bump(reservation.size() + 8, page),
            Err(MemoryError::InvalidRange)
        );
    }

    // spec: vm.heap.bump-limit-within-committed
    #[test]
    fn a_limit_below_the_top_refuses_every_bump() {
        let (mut reservation, page) = two_committed_pages();
        reservation
            .set_bump(page, 64)
            .expect("a limit below the top is allowed");
        assert!(reservation.bump(1).is_none());
        assert!(reservation.bump_array::<1>().is_none());
    }

    // spec: vm.heap.bump-limit-within-committed
    #[test]
    fn a_decommit_clamps_the_limit_to_the_new_prefix() {
        let (mut reservation, page) = two_committed_pages();
        reservation
            .set_bump(page - 16, 2 * page)
            .expect("inside the prefix");
        reservation.decommit(page..2 * page).expect("decommit");
        assert_eq!(reservation.bump_limit(), page);
        assert!(reservation.bump(2).is_some());
        assert!(reservation.bump(1).is_none());
    }

    #[test]
    fn the_cold_bump_takes_any_size_up_to_a_ceiling_inside_the_prefix() {
        let (mut reservation, page) = two_committed_pages();
        reservation.set_bump(0, 0).expect("inside the prefix");
        assert_eq!(reservation.bump_up_to(300, 2 * page), Some(0));
        assert_eq!(reservation.bump_top(), 300 * 8);
        assert_eq!(reservation.bump_up_to(1, 2 * page + 8), None);
        assert_eq!(reservation.bump_up_to(usize::MAX, 2 * page), None);
        assert_eq!(reservation.bump_top(), 300 * 8);
    }

    /// The top word and the limit word 8 bytes past it, read and written
    /// through the address machine code is given.
    fn cursor_words(reservation: &Reservation) -> *mut usize {
        std::ptr::with_exposed_provenance_mut::<usize>(reservation.bump_cursor_address())
    }

    #[test]
    fn a_shared_cursor_is_the_reservations_own() {
        let (mut reservation, page) = two_committed_pages();
        reservation.set_bump(64, page).expect("inside the prefix");
        let words = cursor_words(&reservation);
        // SAFETY: the address names the reservation's two live cursor
        // words, which nothing else holds a reference to here.
        unsafe {
            assert_eq!(*words, 64);
            assert_eq!(*words.add(1), page);
        }
        reservation.bump(3).expect("room");
        // SAFETY: as above.
        unsafe {
            assert_eq!(*words, 64 + 3 * 8, "a bump moves the shared top");
            *words = 128;
        }
        assert_eq!(reservation.bump_top(), 128);
        let (start, _) = reservation.bump(1).expect("room");
        assert_eq!(start, 128, "a top written there moves the next bump");
        // SAFETY: as above.
        unsafe { *words.add(1) = 136 };
        assert_eq!(reservation.bump_limit(), 136);
        assert!(
            reservation.bump(1).is_none(),
            "a limit written there refuses the next bump"
        );
    }

    #[test]
    fn record_shrinks_the_shared_limit() {
        let (mut reservation, page) = two_committed_pages();
        reservation
            .set_bump(0, 2 * page)
            .expect("inside the prefix");
        reservation.decommit(page..2 * page).expect("decommit");
        let words = cursor_words(&reservation);
        // SAFETY: the address names the reservation's two live cursor
        // words, which nothing else holds a reference to here.
        let limit = unsafe { *words.add(1) };
        assert_eq!(limit, page, "machine code reads the shrunken limit");
    }
}
