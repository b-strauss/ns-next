//! The cage: one reservation of address space, aligned to a power of two
//! at least its size, divided into regions at fixed offsets, each handed
//! out as a `Reservation` or as the two views of a `CodeZone`.
//!
//! Its purpose is the fixed relative layout of everything machine code
//! reads and writes by address: the operating system still picks the
//! cage's base, but no longer each region's, so the bits of any two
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

use crate::code_zone::{CodeWriter, CodeZone};
use crate::{MemoryError, Operation, Reservation, platform, reach};

/// What every region's start and end are a multiple of: a code zone's
/// chunk on Windows (`CODE_CHUNK_BYTES`), a whole number of pages on
/// every system this crate supports, and of Windows' allocation
/// granularity.
pub const CAGE_GRANULARITY: usize = 1 << 20;

/// One cage. Its clones share it; it lasts as long as its last clone and
/// its last claim.
#[derive(Clone)]
pub struct Cage {
    range: Rc<CageRange>,
}

/// The cage's address space and the record of its claimed regions.
pub(crate) struct CageRange {
    base: NonNull<u8>,
    size: usize,
    regions: Vec<Range<usize>>,
    /// Every region and every gap between them, ascending, covering the
    /// whole cage: on Windows each is a placeholder of its own while it
    /// is not claimed (`platform::divide_cage`).
    pieces: Vec<Range<usize>>,
    claimed: RefCell<Vec<bool>>,
}

/// A region claimed from a cage, given back when it is dropped -- after
/// what holds it has returned the region's address space to the cage's
/// state (`platform::return_region`, `platform::unmap_code`).
pub(crate) struct Claim {
    range: Rc<CageRange>,
    region: usize,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.range.claimed.borrow_mut()[self.region] = false;
    }
}

impl Drop for CageRange {
    fn drop(&mut self) {
        // SAFETY: every claim holds the range, so none is left: each piece
        // is unclaimed and in the state `divide_cage` left it.
        unsafe { platform::release_cage(self.base, self.size, &self.pieces) };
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
        // SAFETY: reserving touches no memory the program owns; `size` is a
        // power of two and a multiple of the granularity.
        let base =
            unsafe { platform::reserve_cage(size) }.map_err(|code| MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            })?;
        // SAFETY: the cage was reserved just above, `size` long, and the
        // pieces cover it in ascending order.
        if let Err(code) = unsafe { platform::divide_cage(base, size, &pieces) } {
            // SAFETY: as above; nothing is claimed.
            unsafe { platform::release_cage(base, size, &pieces) };
            return Err(MemoryError::Refused {
                operation: Operation::Reserve,
                code,
            });
        }
        Ok(Cage {
            range: Rc::new(CageRange {
                base,
                size,
                regions: regions.to_vec(),
                pieces,
                claimed: RefCell::new(vec![false; regions.len()]),
            }),
        })
    }

    /// The cage's base address, a multiple of its size.
    pub fn base_address(&self) -> usize {
        self.range.base.as_ptr().addr()
    }

    /// The cage's size: a power of two.
    pub fn size(&self) -> usize {
        self.range.size
    }

    /// Region `region` as a reservation of its own, committing none of it.
    /// `InvalidRange` for a region the cage does not have; `Claimed` while
    /// another claim holds it.
    pub fn reservation(&self, region: usize) -> Result<Reservation, MemoryError> {
        let (claim, range) = self.claim(region)?;
        let address = self.range.base.as_ptr().wrapping_add(range.start);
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
        let base = self.range.base.as_ptr();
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
        assert!(matches!(
            cage.code_zone(2, 3, 8 * MEBIBYTE),
            Err(MemoryError::InvalidRange)
        ));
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
