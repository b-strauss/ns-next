//! The cage: one reservation of address space, aligned to a power of two
//! at least its size, divided into regions at fixed offsets, each handed
//! out as a `Reservation` or as the two views of a `CodeZone`.
//!
//! Its purpose is the fixed relative layout of everything machine code
//! reads and writes by address: the cage's base is drawn at random among
//! the aligned positions (`Cage::reserve_at_random`), the system's pick
//! where none can be reserved, and no region's place is chosen apart, so
//! the bits of any two
//! regions' addresses above their offsets are equal and the difference
//! of two regions' addresses is the difference of their offsets
//! (docs/design/memory.md, "The cage"). V8's pointer-compression cage,
//! HotSpot's compressed class space reserved beside the heap and Cog's one
//! memory are the same shape. The offsets are the caller's to choose: this
//! crate knows nothing of what a region holds.
//!
//! A region is claimed whole and given back whole, while the cage lives;
//! a region given back may be claimed again. The cage's address space is
//! released when the cage and every claim of it are gone.

use std::cell::RefCell;
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

use crate::code_zone::{CodeWriter, CodeZone};
use crate::in_place::WordsPage;
use crate::{MemoryError, Operation, Reservation, platform, reach};

/// What every region's start and end are a multiple of: a code zone's
/// chunk on Windows (`CODE_CHUNK_BYTES`), a whole number of pages on
/// every system this crate supports, and of Windows' allocation
/// granularity.
pub const CAGE_GRANULARITY: usize = 1 << 20;

/// The end of the address space a cage's base is drawn below, at most:
/// 2^47, the end x64 systems and macOS give a process by default, below
/// which Linux places a mapping by default however wide its address space;
/// a system whose end (`platform::user_address_space_end`), rounded up to
/// a power of two, is smaller lowers it.
const USER_ADDRESS_SPACE_END: usize = 1 << 47;

/// How many random bases a cage tries before the system picks one.
const RANDOM_ATTEMPTS: usize = 8;

/// One cage. Its clones share it; it lasts as long as its last clone and
/// its last claim.
#[derive(Clone)]
pub struct Cage {
    range: Rc<CageRange>,
}

/// The cage's address space, released when its last holder goes: the
/// cage's record of claims, and every word a words page placed, which may
/// be held on another thread (`SharedWords`).
pub(crate) struct CageSpace {
    base: NonNull<u8>,
    size: usize,
    /// Every region and every gap between them, ascending, covering the
    /// whole cage: on Windows each is a placeholder of its own while it
    /// is not claimed (`platform::divide_cage`).
    pieces: Vec<Range<usize>>,
}

// SAFETY: the space holds addresses only, and touches the memory behind
// them only in its drop, which releases it once no holder is left on any
// thread.
unsafe impl Send for CageSpace {}
// SAFETY: as for `Send`; a shared space offers nothing but its drop.
unsafe impl Sync for CageSpace {}

impl Drop for CageSpace {
    fn drop(&mut self) {
        // SAFETY: every claim holds the record, which holds the space, and
        // every placed word holds the space: none is left, so each piece
        // is a placeholder again or a words page nothing reads.
        unsafe { platform::release_cage(self.base, self.size, &self.pieces) };
    }
}

/// The cage's address space and the record of its claimed regions.
pub(crate) struct CageRange {
    space: Arc<CageSpace>,
    regions: Vec<Range<usize>>,
    claimed: RefCell<Vec<bool>>,
}

/// A region claimed from a cage, given back when it is dropped -- after
/// what holds it has returned the region's address space to the cage's
/// state (`platform::return_region`, `platform::unmap_code`) -- unless it
/// is kept (`keep`).
pub(crate) struct Claim {
    range: Rc<CageRange>,
    region: usize,
    kept: bool,
}

impl Claim {
    /// Keeps the region claimed for the cage's life: a words page, whose
    /// words may outlive every handle of the cage.
    pub(crate) fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if !self.kept {
            self.range.claimed.borrow_mut()[self.region] = false;
        }
    }
}

impl Cage {
    /// Reserves a cage holding `regions`, byte ranges from its base that
    /// are ascending, disjoint, non-empty and multiples of
    /// `CAGE_GRANULARITY`. Its size is the least power of two that holds
    /// the last region, and its base a multiple of that size, so that an
    /// address in the cage is its base's high bits and its offset's low
    /// ones. Commits nothing. `InvalidRange` for regions that break those
    /// rules; `Refused` when the system grants no such range, or lacks
    /// what dividing it takes (Windows before 10 version 1803).
    pub fn reserve(regions: &[Range<usize>]) -> Result<Cage, MemoryError> {
        reach::record(reach::Reach::Platform);
        let well_formed = regions.iter().all(|region| {
            region.start < region.end
                && region.start.is_multiple_of(CAGE_GRANULARITY)
                && region.end.is_multiple_of(CAGE_GRANULARITY)
        }) && regions.windows(2).all(|pair| pair[0].end <= pair[1].start);
        let end = regions.last().map(|region| region.end);
        let size = end
            .filter(|_| well_formed)
            .and_then(usize::checked_next_power_of_two)
            .filter(|size| *size <= isize::MAX as usize)
            .ok_or(MemoryError::InvalidRange)?;
        let mut pieces = Vec::with_capacity(regions.len() * 2 + 1);
        let mut covered = 0;
        for region in regions {
            if region.start > covered {
                pieces.push(covered..region.start);
            }
            pieces.push(region.clone());
            covered = region.end;
        }
        if covered < size {
            pieces.push(covered..size);
        }
        let base = Self::reserve_at_random(size)
            .map_or_else(
                // SAFETY: reserving touches no memory the program owns; `size`
                // is a power of two and a multiple of the granularity.
                || unsafe { platform::reserve_cage(size) },
                Ok,
            )
            .map_err(|code| MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            })?;
        // SAFETY: the cage was reserved just above, `size` long, and the
        // pieces cover it in ascending order; on a refusal the division
        // releases what it made itself.
        unsafe { platform::divide_cage(base, size, &pieces) }.map_err(|code| {
            MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            }
        })?;
        Ok(Cage {
            range: Rc::new(CageRange {
                space: Arc::new(CageSpace { base, size, pieces }),
                regions: regions.to_vec(),
                claimed: RefCell::new(vec![false; regions.len()]),
            }),
        })
    }

    /// The cage's base address, a multiple of its size.
    pub fn base_address(&self) -> usize {
        self.range.space.base.as_ptr().addr()
    }

    /// The cage's size: a power of two.
    pub fn size(&self) -> usize {
        self.range.space.size
    }

    /// Region `region` as a reservation of its own, committing none of it.
    /// `InvalidRange` for a region the cage does not have; `Claimed` while
    /// another claim holds it.
    pub fn reservation(&self, region: usize) -> Result<Reservation, MemoryError> {
        let (claim, range) = self.claim(region)?;
        let address = self.range.space.base.as_ptr().wrapping_add(range.start);
        // SAFETY: the region lies inside the cage, is claimed by no one
        // else and is in the state `divide_cage` left it.
        unsafe { platform::claim_region(address, range.len()) }.map_err(|code| {
            MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            }
        })?;
        let base = NonNull::new(address).ok_or(MemoryError::InvalidRange)?;
        Ok(Reservation::in_cage(base, range.len(), claim))
    }

    /// The first page of region `region`, committed, at which the words
    /// machine code reaches in place take their places (`WordsPage`); the
    /// region stays claimed for the cage's life.
    pub fn words_page(&self, region: usize) -> Result<WordsPage, MemoryError> {
        let (claim, range) = self.claim(region)?;
        let address = self.range.space.base.as_ptr().wrapping_add(range.start);
        // SAFETY: as in `reservation`.
        unsafe { platform::claim_region(address, range.len()) }.map_err(|code| {
            MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            }
        })?;
        // SAFETY: the page starts the region just claimed, which commits
        // as a reservation does.
        if let Err(code) = unsafe { platform::commit(address, platform::page_size()) } {
            // SAFETY: the region was claimed above and nothing refers into it.
            if unsafe { platform::return_region(address, range.len()) }.is_err() {
                // Not given back whole, it is never claimed again
                // (`Reservation`'s drop).
                claim.keep();
            }
            return Err(MemoryError::Refused {
                operation: Operation::Commit,
                code,
            });
        }
        let base = NonNull::new(address).ok_or(MemoryError::InvalidRange)?;
        Ok(WordsPage::new(self.range.space.clone(), base, claim))
    }

    /// A code zone of `bytes` whose executable view starts region
    /// `executable` and whose writable view starts region `writable`, both
    /// at least `bytes` long, rounded up as `CodeZone::reserve` rounds.
    /// Where the system maps one view only (`MAP_JIT` on Apple's AArch64),
    /// the zone is reserved apart from the cage, as `CodeZone::reserve`
    /// reserves one. `InvalidRange` for a region the cage does not have or
    /// a zone larger than either; `Claimed` while another claim holds one.
    pub fn code_zone(
        &self,
        executable: usize,
        writable: usize,
        bytes: usize,
    ) -> Result<CodeWriter, MemoryError> {
        let size = CodeZone::checked_size(bytes)?;
        if !platform::CODE_ZONE_IN_CAGE {
            return CodeZone::reserve(bytes);
        }
        if executable == writable {
            return Err(MemoryError::InvalidRange);
        }
        let (executable_claim, executable_range) = self.claim(executable)?;
        let (writable_claim, writable_range) = self.claim(writable)?;
        if size > executable_range.len() || size > writable_range.len() {
            return Err(MemoryError::InvalidRange);
        }
        let base = self.range.space.base.as_ptr();
        // SAFETY: both regions lie inside the cage, are claimed by no one
        // else and are in the state `divide_cage` left them; `size` is a
        // positive multiple of the code zone granularity within both.
        let mapping = unsafe {
            platform::map_code_in_cage(
                base.wrapping_add(executable_range.start),
                executable_range.len(),
                base.wrapping_add(writable_range.start),
                writable_range.len(),
                size,
            )
        }
        .map_err(|code| MemoryError::Refused {
            operation: Operation::Map,
            code,
        })?;
        Ok(CodeZone::writer(
            mapping,
            size,
            Some([executable_claim, writable_claim]),
        ))
    }

    /// A cage of `size` at a base the operating system's random source
    /// picks among the multiples of `size` below the end of the address
    /// space -- the system's end rounded up to a power of two, at most
    /// `USER_ADDRESS_SPACE_END`, so 2^47 on x64 Windows, Linux and macOS
    /// and on macOS for AArch64 -- the lowest and the highest left out. The
    /// lowest holds the null page and, on Windows, macOS and in a program
    /// not built position-independent, the executable and the first heap.
    /// The highest holds the system's end: on Windows and macOS the end
    /// lies below the power of two -- by 64 KiB on Windows, 2 MiB on x64
    /// macOS and 32 MiB on AArch64 macOS -- so a larger cage there crosses
    /// it and is refused, and on Linux the highest ends where the stack
    /// does, the mapping base and the libraries just below it. What else
    /// lies there differs: Windows' system libraries, and on x64 macOS the
    /// shared region and the commpage; on AArch64 macOS nothing else, since
    /// XNU puts the shared region, the commpage and the stack in the
    /// lowest (`vm_map_range_configure`'s comment and `USRSTACK64`,
    /// docs/design/memory.md, "What the cage costs"). 1,022 positions for
    /// a cage of 128 GiB under 2^47.
    /// `None` -- and the system picks the base instead -- when the address
    /// space's end is unknown or holds no candidate, the source is not
    /// ready or fails, or every one of `RANDOM_ATTEMPTS` picks is refused
    /// or occupied. The system's own pick spreads over few bases
    /// (docs/design/memory.md, "What the cage costs").
    fn reserve_at_random(size: usize) -> Option<NonNull<u8>> {
        let end = platform::user_address_space_end()?
            .checked_next_power_of_two()?
            .min(USER_ADDRESS_SPACE_END);
        let candidates = (end / size).checked_sub(2).filter(|count| *count > 0)?;
        for _ in 0..RANDOM_ATTEMPTS {
            let mut bytes = [0; 8];
            crate::random::fill_random_without_waiting(&mut bytes).ok()?;
            // The bias of a 64-bit value reduced modulo fewer than 2^27
            // candidates is below one part in 2^37.
            let index = usize::try_from(u64::from_le_bytes(bytes) % candidates as u64).ok()?;
            // SAFETY: reserving touches no memory the program owns; the
            // address is a multiple of `size`, which is of the granularity.
            if let Ok(base) = unsafe { platform::reserve_cage_at((index + 1) * size, size) } {
                return Some(base);
            }
        }
        None
    }

    /// Claims region `region`, answering the claim and its range.
    fn claim(&self, region: usize) -> Result<(Claim, Range<usize>), MemoryError> {
        let range = self
            .range
            .regions
            .get(region)
            .cloned()
            .ok_or(MemoryError::InvalidRange)?;
        let mut claimed = self.range.claimed.borrow_mut();
        if claimed[region] {
            return Err(MemoryError::Claimed);
        }
        claimed[region] = true;
        Ok((
            Claim {
                range: self.range.clone(),
                region,
                kept: false,
            },
            range,
        ))
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::*;

    const MEBIBYTE: usize = 1 << 20;

    fn regions() -> Vec<Range<usize>> {
        vec![
            0..4 * MEBIBYTE,
            8 * MEBIBYTE..9 * MEBIBYTE,
            16 * MEBIBYTE..20 * MEBIBYTE,
            24 * MEBIBYTE..28 * MEBIBYTE,
        ]
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_cage_is_aligned_to_its_size_and_each_region_lies_at_its_offset() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        assert_eq!(cage.size(), 32 * MEBIBYTE);
        assert!(cage.base_address().is_multiple_of(cage.size()));
        let first = cage.reservation(0).expect("the first region");
        let second = cage.reservation(1).expect("the second region");
        assert_eq!(first.base_address(), cage.base_address());
        assert_eq!(second.base_address(), cage.base_address() + 8 * MEBIBYTE);
        assert_eq!(second.size(), MEBIBYTE);
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_random_base_is_a_multiple_of_the_size_inside_the_user_address_space() {
        let size = 32 * MEBIBYTE;
        // Where the system tells no end -- Linux without `/proc`, or a
        // system other than Linux, Android, macOS and Windows -- no base is
        // drawn and the system picks.
        let Some(reported) = platform::user_address_space_end() else {
            assert!(Cage::reserve_at_random(size).is_none());
            return;
        };
        let end = reported
            .checked_next_power_of_two()
            .expect("an end below 2^63")
            .min(USER_ADDRESS_SPACE_END);
        let mut bases = std::collections::BTreeSet::new();
        // Windows reserves a placeholder at the requested address or
        // refuses; Linux and macOS place a mapping without `MAP_FIXED` at a
        // free hint (memory.md, "What the cage costs", cites XNU's source),
        // and among some 2^22 positions of 32 MiB a free one is all but
        // certain within eight draws.
        for _ in 0..4 {
            let base = Cage::reserve_at_random(size).expect("a random base");
            let address = base.as_ptr().addr();
            assert!(address.is_multiple_of(size));
            assert!((size..end - size).contains(&address));
            bases.insert(address);
            // SAFETY: reserved just above, undivided, nothing refers into it.
            unsafe { platform::release_cage(base, size, std::slice::from_ref(&(0..size))) };
        }
        assert!(bases.len() != 1, "{bases:x?}");
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_region_is_claimed_once_and_again_once_given_back_reading_zeros() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        let page = Reservation::page_size();
        let mut reservation = cage.reservation(1).expect("the region");
        assert!(matches!(cage.reservation(1), Err(MemoryError::Claimed)));
        reservation.commit(0..page).expect("commit");
        reservation.words_mut(0..8).expect("committed")[0] = 7;
        drop(reservation);
        let mut again = cage.reservation(1).expect("the region given back");
        again.commit(0..page).expect("commit");
        assert_eq!(again.words(0..8).expect("committed")[0], 0);
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn malformed_regions_are_refused() {
        let refused = |regions: &[Range<usize>]| {
            matches!(Cage::reserve(regions), Err(MemoryError::InvalidRange))
        };
        assert!(refused(&[]));
        let half = 0..MEBIBYTE / 2;
        assert!(refused(std::slice::from_ref(&half)));
        assert!(refused(&[0..2 * MEBIBYTE, MEBIBYTE..3 * MEBIBYTE]));
        let empty = MEBIBYTE..MEBIBYTE;
        assert!(refused(std::slice::from_ref(&empty)));
        let cage = Cage::reserve(&regions()).expect("a cage");
        assert!(matches!(
            cage.reservation(4),
            Err(MemoryError::InvalidRange)
        ));
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_code_zone_maps_its_views_at_their_regions_and_is_made_again_after_its_drop() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        for bytes in [MEBIBYTE, 4 * MEBIBYTE, 2 * MEBIBYTE] {
            let mut writer = cage.code_zone(2, 3, bytes).expect("a zone");
            if platform::CODE_ZONE_IN_CAGE {
                assert_eq!(
                    writer.zone().executable_address(crate::CodeOffset(0)),
                    cage.base_address() + 16 * MEBIBYTE
                );
                assert!(matches!(
                    cage.code_zone(2, 3, bytes),
                    Err(MemoryError::Claimed)
                ));
            }
            writer.write(crate::CodeOffset(0), &[0xc3]).expect("room");
            assert_eq!(writer.bytes(0..1), Some(vec![0xc3]));
        }
        // A zone outside the cage is not bounded by the cage's regions.
        if platform::CODE_ZONE_IN_CAGE {
            assert!(matches!(
                cage.code_zone(2, 3, 8 * MEBIBYTE),
                Err(MemoryError::InvalidRange)
            ));
        }
    }

    /// A region the system did not take back whole stays claimed, so that
    /// no later claim reads its old words or finds no placeholder there;
    /// the cage's release frees it all the same.
    // spec: vm.heap.fixed-layout
    #[test]
    fn a_region_not_given_back_stays_claimed_until_the_cage_is_released() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        let page = Reservation::page_size();
        let mut reservation = cage.reservation(1).expect("the region");
        reservation.commit(0..page).expect("commit");
        reservation.words_mut(0..8).expect("committed")[0] = 7;
        platform::refuse_next_give_back();
        drop(reservation);
        assert!(matches!(cage.reservation(1), Err(MemoryError::Claimed)));
        assert!(cage.reservation(0).is_ok(), "the others claimed as before");
        #[cfg(windows)]
        {
            let base = cage.base_address();
            drop(cage);
            assert!(platform::is_free(std::ptr::without_provenance(
                base + 8 * MEBIBYTE
            )));
        }
    }

    /// As a region: a code zone whose views did not go back whole -- on
    /// Windows, its chunk placeholders not merged again -- keeps both
    /// regions claimed, and the cage's release frees every chunk.
    // spec: vm.heap.fixed-layout
    #[test]
    fn a_code_zone_not_given_back_keeps_its_regions_claimed() {
        if !platform::CODE_ZONE_IN_CAGE {
            return;
        }
        let cage = Cage::reserve(&regions()).expect("a cage");
        let mut writer = cage.code_zone(2, 3, 4 * MEBIBYTE).expect("a zone");
        for offset in [0, 1 << 20, 3 << 20] {
            writer
                .write(crate::CodeOffset(offset), &[0xc3])
                .expect("room");
        }
        platform::refuse_next_give_back();
        drop(writer);
        assert!(matches!(
            cage.code_zone(2, 3, MEBIBYTE),
            Err(MemoryError::Claimed)
        ));
        #[cfg(windows)]
        {
            let base = cage.base_address();
            drop(cage);
            for offset in (16..28).map(|mebibytes| mebibytes * MEBIBYTE) {
                assert!(
                    platform::is_free(std::ptr::without_provenance(base + offset)),
                    "{offset:#x} released"
                );
            }
        }
    }

    /// The refusal of a Windows division, which only a placeholder can
    /// meet.
    #[cfg(windows)]
    mod windows {
        use super::*;

        // spec: vm.heap.fixed-layout
        #[test]
        fn a_refused_division_releases_what_it_split_and_the_rest_once() {
            let size = 8 * MEBIBYTE;
            // SAFETY: a fresh cage, which nothing else refers into.
            let base = unsafe { platform::reserve_cage(size) }.expect("a cage");
            // The second piece runs past the cage, so its split is refused.
            let pieces = [
                0..MEBIBYTE,
                MEBIBYTE..size + MEBIBYTE,
                size + MEBIBYTE..size + 2 * MEBIBYTE,
            ];
            // SAFETY: the cage is one placeholder nothing maps; the pieces
            // break only the coverage, which the division's refusal tests.
            let refused = unsafe { platform::divide_cage(base, size, &pieces) };
            assert!(refused.is_err());
            for offset in [0, MEBIBYTE, size - MEBIBYTE] {
                assert!(
                    platform::is_free(base.as_ptr().wrapping_add(offset)),
                    "{offset:#x} released"
                );
            }
        }
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_words_page_places_each_user_once_on_its_committed_first_page() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        let page = cage.words_page(1).expect("the words page");
        assert!(matches!(cage.words_page(1), Err(MemoryError::Claimed)));
        let words = page.shared_words::<4>(0).expect("four words");
        assert_eq!(words.address(), cage.base_address() + 8 * MEBIBYTE);
        assert!(matches!(
            page.shared_words::<1>(24),
            Err(MemoryError::InvalidRange)
        ));
        assert!(matches!(
            page.shared_words::<1>(Reservation::page_size()),
            Err(MemoryError::InvalidRange)
        ));
        for offset in [
            usize::MAX - 7,
            usize::MAX - 31,
            0usize.wrapping_sub(Reservation::page_size()) + 8,
        ] {
            assert!(
                matches!(
                    page.shared_words::<4>(offset),
                    Err(MemoryError::InvalidRange)
                ),
                "{offset:#x} wraps round below the page"
            );
        }
        let block = page.entry_block(64).expect("an entry block");
        block.set(4, 9);
        words.words()[3].store(5, std::sync::atomic::Ordering::Relaxed);
        drop((cage, page));
        let elsewhere =
            std::thread::spawn(move || words.words()[3].load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(elsewhere.join().expect("the thread"), 5);
        assert_eq!(block.get(4), 9);
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_cage_outlives_its_handle_while_a_region_is_claimed() {
        let cage = Cage::reserve(&regions()).expect("a cage");
        let page = Reservation::page_size();
        let mut reservation = cage.reservation(0).expect("the region");
        drop(cage);
        reservation.commit(0..page).expect("commit");
        reservation.words_mut(0..8).expect("committed")[0] = 1;
    }
}
