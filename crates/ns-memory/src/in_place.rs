//! Words Rust and machine code both reach in place: an allocation of
//! their own, or a place in a cage's words page (`WordsPage`), so that
//! they too lie at a fixed offset of the cage (docs/design/memory.md,
//! "The cage").
//!
//! Machine code reads and writes such words by their address between two
//! calls into Rust, while its caller holds the context it was entered
//! with by `&mut`; so they never lie inside that context, and Rust reaches
//! them only through shared references to interior-mutable cells or
//! atomics, which assert no uniqueness, and machine code through the
//! address derived from the memory's own pointer -- the cage mapping's,
//! or the `Rc`'s or `Arc`'s (`Rc::as_ptr`) -- with no reference in
//! between: no access from either side invalidates the other's
//! (docs/design/execution.md, "The machine words").

use std::cell::RefCell;
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use crate::cage::{CageSpace, Claim};
use crate::{MemoryError, Reservation, platform};

/// `T` in place, kept alive by `owner`.
pub(crate) struct InPlace<T> {
    pointer: NonNull<T>,
    owner: Owner<T>,
}

/// What keeps a `InPlace`'s memory: its own allocation, or the cage's
/// address space, in which a words page is never decommitted.
enum Owner<T> {
    Shared(Rc<T>),
    Synchronized(Arc<T>),
    Cage(Arc<CageSpace>),
}

impl<T> Clone for Owner<T> {
    fn clone(&self) -> Owner<T> {
        match self {
            Owner::Shared(shared) => Owner::Shared(shared.clone()),
            Owner::Synchronized(synchronized) => Owner::Synchronized(synchronized.clone()),
            Owner::Cage(space) => Owner::Cage(space.clone()),
        }
    }
}

impl<T> Clone for InPlace<T> {
    fn clone(&self) -> InPlace<T> {
        InPlace {
            pointer: self.pointer,
            owner: self.owner.clone(),
        }
    }
}

impl<T> InPlace<T> {
    /// `value` in an `Rc` of its own.
    pub(crate) fn shared(value: T) -> InPlace<T> {
        let shared = Rc::new(value);
        InPlace {
            pointer: NonNull::new(Rc::as_ptr(&shared).cast_mut())
                .expect("an `Rc`'s pointer is never null"),
            owner: Owner::Shared(shared),
        }
    }

    /// `value` in an `Arc` of its own.
    pub(crate) fn synchronized(value: T) -> InPlace<T> {
        let synchronized = Arc::new(value);
        InPlace {
            pointer: NonNull::new(Arc::as_ptr(&synchronized).cast_mut())
                .expect("an `Arc`'s pointer is never null"),
            owner: Owner::Synchronized(synchronized),
        }
    }

    /// The value. `T` is cells or atomics, so a shared reference is all
    /// Rust ever takes.
    #[inline(always)]
    pub(crate) fn get(&self) -> &T {
        // SAFETY: the pointer names a `T` that `owner` keeps alive --
        // an allocation, or a committed page of a cage whose address space
        // outlives every `Arc` of it and is never decommitted while it is
        // a words page -- aligned and initialized (zeros, which every `T`
        // here takes as a value), and only ever reached through shared
        // references or machine code's raw accesses.
        unsafe { self.pointer.as_ref() }
    }

    /// The value's address, its provenance exposed.
    pub(crate) fn address(&self) -> usize {
        self.pointer.as_ptr().expose_provenance()
    }
}

/// `COUNT` atomic words Rust and machine code reach in place, in an
/// allocation or a cage's words page. Its clones share the words, and
/// they may cross threads.
#[derive(Clone)]
pub struct SharedWords<const COUNT: usize> {
    words: InPlace<[AtomicU64; COUNT]>,
}

// SAFETY: the words are atomics, which every thread may read and write
// through a shared reference; the owner is an `Arc` of the atomics or of
// the cage's address space, both `Send` and `Sync`, never an `Rc` (only
// `synchronized` and `WordsPage::shared_words` make one).
unsafe impl<const COUNT: usize> Send for SharedWords<COUNT> {}
// SAFETY: as for `Send`.
unsafe impl<const COUNT: usize> Sync for SharedWords<COUNT> {}

impl<const COUNT: usize> SharedWords<COUNT> {
    /// Words of their own, all 0.
    pub fn new() -> SharedWords<COUNT> {
        SharedWords {
            words: InPlace::synchronized(std::array::from_fn(|_| AtomicU64::new(0))),
        }
    }

    /// The words.
    #[inline(always)]
    pub fn words(&self) -> &[AtomicU64; COUNT] {
        self.words.get()
    }

    /// The first word's address, its provenance exposed, which lasts as
    /// long as any clone does.
    pub fn address(&self) -> usize {
        self.words.address()
    }
}

impl<const COUNT: usize> Default for SharedWords<COUNT> {
    fn default() -> SharedWords<COUNT> {
        SharedWords::new()
    }
}

/// The first page of a cage's region, committed, from which the words
/// machine code reaches in place take their places (`Cage::words_page`).
/// The region stays claimed and committed for the cage's life, however
/// long the page and what it handed out live: a word placed here is never
/// decommitted under a clone that another thread may still hold.
pub struct WordsPage {
    space: Arc<CageSpace>,
    base: NonNull<u8>,
    /// The byte ranges handed out, which never overlap.
    taken: RefCell<Vec<Range<usize>>>,
}

impl WordsPage {
    /// The committed page of `claim`'s region at `base`; the claim is
    /// kept for the cage's life.
    pub(crate) fn new(space: Arc<CageSpace>, base: NonNull<u8>, claim: Claim) -> WordsPage {
        claim.keep();
        WordsPage {
            space,
            base,
            taken: RefCell::new(Vec::new()),
        }
    }

    /// Takes `bytes` at `offset`: a multiple of 8, inside the page, and
    /// overlapping nothing taken before. Answers the pointer.
    fn take<T>(&self, offset: usize, bytes: usize) -> Result<NonNull<T>, MemoryError> {
        // An end past the address space would wrap round below the page.
        let end = offset.checked_add(bytes).ok_or(MemoryError::InvalidRange)?;
        let range = offset..end;
        let mut taken = self.taken.borrow_mut();
        if !offset.is_multiple_of(8)
            || range.end > platform::page_size()
            || taken
                .iter()
                .any(|other| other.start < range.end && range.start < other.end)
        {
            return Err(MemoryError::InvalidRange);
        }
        taken.push(range);
        NonNull::new(self.base.as_ptr().wrapping_add(offset).cast::<T>())
            .ok_or(MemoryError::InvalidRange)
    }

    /// `COUNT` atomic words at `offset`.
    pub fn shared_words<const COUNT: usize>(
        &self,
        offset: usize,
    ) -> Result<SharedWords<COUNT>, MemoryError> {
        Ok(SharedWords {
            words: self.in_place(offset)?,
        })
    }

    /// An entry block at `offset` (`EntryBlock`).
    pub fn entry_block(&self, offset: usize) -> Result<crate::EntryBlock, MemoryError> {
        Ok(crate::EntryBlock::in_place(self.in_place(offset)?))
    }

    /// Moves `reservation`'s bump cursor to `offset`, carrying its top
    /// and limit over. An address of the cursor read before
    /// (`Reservation::bump_cursor_address`) names the old words, which go
    /// with it: the cursor is placed before its address is first read.
    pub fn place_cursor(
        &self,
        reservation: &mut Reservation,
        offset: usize,
    ) -> Result<(), MemoryError> {
        reservation.place_cursor(self.in_place(offset)?);
        Ok(())
    }

    /// A `T` in place at `offset`, whose zeros the fresh page holds.
    fn in_place<T>(&self, offset: usize) -> Result<InPlace<T>, MemoryError> {
        Ok(InPlace {
            pointer: self.take(offset, std::mem::size_of::<T>())?,
            owner: Owner::Cage(self.space.clone()),
        })
    }
}
