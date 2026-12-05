//! Where an interpreter's reservations lie relative to one another: every
//! region machine code reads or writes by address -- the object space,
//! the activation stack, the application id table, the cells, the literal
//! rows, the machine entry table, the optimization budgets, the optimized
//! copies' table and both views of the code zone -- at a fixed offset of
//! one cage (`ns_memory::Cage`), whose base alone the operating system
//! picks (docs/design/memory.md, "The cage").
//!
//! The offsets follow one rule, measured on an Intel Core Ultra 9 285K
//! (`memory.md` has the measurements): the processor predicts whether a
//! load depends on an earlier store from a hash of the two addresses in
//! which bits 12 to 27 and bits 28 to 43 are folded together, so a load
//! from one region and a store to another whose page numbers fold to the
//! same value are taken for dependent, and the loop holding them runs at
//! less than half its rate -- D40 of the leaves' benchmarks 714 ms
//! instead of 255 ms. Where the regions lay wherever the system put
//! them, the difference of the activation stack's and the application id
//! table's bases decided which of their pages collide, and one run in
//! four was slow. Here each region's offset is a multiple of 256 MiB plus
//! a sixteenth of that times a value of its own (`Region`'s `nibble`),
//! distinct for every region, so that the bits 24 to 27 of any two
//! regions' addresses differ, the fold's top four bits of any two of
//! their pages differ while both lie in their region's first 16 MiB, and
//! no two such pages collide. The cage's base is a multiple of its size,
//! so its bits fold the same into every address and drop out of the
//! comparison. The activation stack's value differs in the top bit, 128
//! MiB of pages, from that of every region machine code reads or writes
//! -- every one but the code zone's writable view, through which only
//! Rust writes -- since its stores are the hottest.
//!
//! A region is used only at its full capacity: a reservation of another
//! size -- a test's smaller stack, a smaller object space after a
//! refusal -- and a second code zone made while the first lives are
//! reserved apart, as everything is where no cage could be reserved.

use ns_memory::{CAGE_GRANULARITY, Cage, CodeWriter, CodeZone, MemoryError, Reservation};

/// A region of the cage, in the order of their offsets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Region {
    ObjectSpace,
    ActivationStack,
    ApplicationIds,
    Cells,
    LiteralRows,
    MachineEntries,
    OptimizationBudgets,
    OptimizedCopies,
    CodeExecutable,
    CodeWritable,
}

/// The regions, in `Region`'s order.
const REGIONS: [Region; 10] = [
    Region::ObjectSpace,
    Region::ActivationStack,
    Region::ApplicationIds,
    Region::Cells,
    Region::LiteralRows,
    Region::MachineEntries,
    Region::OptimizationBudgets,
    Region::OptimizedCopies,
    Region::CodeExecutable,
    Region::CodeWritable,
];

/// What every region's offset is a multiple of, before its nibble.
const GRANULE: usize = 256 << 20;

/// What a region's nibble is a multiple of: bit 24, the lowest of the
/// four bits that fold into the top four of the processor's hash.
const NIBBLE: usize = 16 << 20;

impl Region {
    /// The bytes the region holds: the reservation its user makes.
    const fn capacity(self) -> usize {
        let bytes = match self {
            Region::ObjectSpace => super::space::DEFAULT_RESERVATION,
            Region::ActivationStack => super::frames::STACK_RESERVATION,
            Region::ApplicationIds => super::application_ids::RESERVATION_BYTES,
            Region::Cells => crate::interpreter::inline_cache::cells::RESERVATION_BYTES,
            Region::LiteralRows => super::literal_rows::RESERVATION_BYTES,
            #[cfg(ns_jit)]
            Region::MachineEntries => super::machine_entries::RESERVATION_BYTES,
            #[cfg(ns_jit)]
            Region::OptimizationBudgets => super::optimization_budgets::RESERVATION_BYTES,
            #[cfg(ns_jit)]
            Region::OptimizedCopies => super::optimized_copies::RESERVATION_BYTES,
            // Without a JIT the three tables do not exist; their regions
            // keep their place, so that the offsets are every target's.
            #[cfg(not(ns_jit))]
            Region::MachineEntries => 32 << 20,
            #[cfg(not(ns_jit))]
            Region::OptimizationBudgets => 9 << 20,
            #[cfg(not(ns_jit))]
            Region::OptimizedCopies => 49 << 20,
            Region::CodeExecutable | Region::CodeWritable => CodeZone::MAXIMUM_BYTES,
        };
        bytes.next_multiple_of(CAGE_GRANULARITY)
    }

    /// The region's value of bits 24 to 27, distinct for every region; the
    /// activation stack's differs in bit 27 from that of every region but
    /// the code zone's writable view, which only Rust writes through.
    const fn nibble(self) -> usize {
        match self {
            Region::ObjectSpace => 0,
            Region::ActivationStack => 8,
            Region::ApplicationIds => 4,
            Region::Cells => 2,
            Region::LiteralRows => 1,
            Region::MachineEntries => 6,
            Region::OptimizationBudgets => 3,
            Region::OptimizedCopies => 5,
            Region::CodeExecutable => 7,
            Region::CodeWritable => 12,
        }
    }

    /// The region's offset from the cage's base.
    pub(crate) const fn offset(self) -> usize {
        OFFSETS[self as usize]
    }
}

/// Each region's offset: past the previous region's end, rounded up to a
/// granule, plus its nibble.
const OFFSETS: [usize; 10] = {
    let mut offsets = [0; 10];
    let mut end: usize = 0;
    let mut index = 0;
    while index < REGIONS.len() {
        let region = REGIONS[index];
        assert!(region as usize == index, "the regions are in order");
        offsets[index] = end.next_multiple_of(GRANULE) + region.nibble() * NIBBLE;
        end = offsets[index] + region.capacity();
        index += 1;
    }
    offsets
};

/// Every two regions' nibbles differ, and the activation stack's differs
/// in its top bit from that of every region machine code reads or
/// writes, which excludes only the code zone's writable view: the rule
/// the offsets are for.
const _: () = {
    let mut first = 0;
    while first < REGIONS.len() {
        let mut second = first + 1;
        while second < REGIONS.len() {
            let difference = REGIONS[first].nibble() ^ REGIONS[second].nibble();
            assert!(difference != 0 && difference < 16);
            if first == Region::ActivationStack as usize && second != Region::CodeWritable as usize
            {
                assert!(difference & 8 != 0);
            }
            second += 1;
        }
        first += 1;
    }
};

/// An interpreter's cage, shared by everything that reserves a region of
/// it, or none where none could be reserved. Clones share the cage.
#[derive(Clone)]
pub(crate) struct Layout {
    cage: Option<Cage>,
}

impl Layout {
    /// A cage for one interpreter, or none where the system grants none --
    /// an address-space limit, Windows without placeholders, a 32-bit
    /// target -- and every region is reserved apart.
    pub(crate) fn new() -> Layout {
        let cage = cfg!(target_pointer_width = "64")
            .then(|| Cage::reserve(&Self::ranges()).ok())
            .flatten();
        Layout { cage }
    }

    /// No cage: every region reserved apart. For tests.
    #[cfg(test)]
    pub(crate) fn apart() -> Layout {
        Layout { cage: None }
    }

    /// The regions' byte ranges from the cage's base.
    fn ranges() -> [std::ops::Range<usize>; 10] {
        REGIONS.map(|region| region.offset()..region.offset() + region.capacity())
    }

    /// The cage's base address, `None` without one. For tests.
    #[cfg(test)]
    pub(crate) fn base_address(&self) -> Option<usize> {
        self.cage.as_ref().map(Cage::base_address)
    }

    /// `region`, when `bytes` is its capacity and the cage has it free, or
    /// else what `apart` reserves of `bytes`.
    pub(crate) fn reserve(
        &self,
        region: Region,
        bytes: usize,
        apart: impl FnOnce(usize) -> Result<Reservation, MemoryError>,
    ) -> Result<Reservation, MemoryError> {
        let caged = self
            .cage
            .as_ref()
            .filter(|_| bytes.next_multiple_of(CAGE_GRANULARITY) == region.capacity())
            .and_then(|cage| cage.reservation(region as usize).ok());
        caged.map_or_else(|| apart(bytes), Ok)
    }

    /// A code zone of `bytes`, its two views in the cage's code regions
    /// when they are free, or else reserved apart (`CodeZone::reserve`).
    pub(crate) fn reserve_code(&self, bytes: usize) -> Result<CodeWriter, MemoryError> {
        let caged = self.cage.as_ref().and_then(|cage| {
            cage.code_zone(
                Region::CodeExecutable as usize,
                Region::CodeWritable as usize,
                bytes,
            )
            .ok()
        });
        caged.map_or_else(|| CodeZone::reserve(bytes), Ok)
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::*;

    const MEBIBYTE: usize = 1 << 20;

    // spec: vm.heap.fixed-layout
    #[test]
    fn the_regions_lie_at_their_pinned_offsets() {
        let offsets = REGIONS.map(|region| region.offset() / MEBIBYTE);
        assert_eq!(
            offsets,
            [
                0, 65_664, 82_240, 84_512, 85_776, 86_112, 86_320, 86_608, 86_896, 87_232
            ],
            "a change of the layout changes which pages the processor takes for dependent"
        );
        for region in REGIONS {
            assert_eq!(
                (region.offset() / NIBBLE) % 16,
                region.nibble(),
                "{region:?}"
            );
        }
    }

    // spec: vm.heap.fixed-layout
    #[test]
    fn a_layout_places_each_region_at_its_offset_from_an_aligned_base() {
        let layout = Layout::new();
        let Some(base) = layout.base_address() else {
            panic!("a cage on a 64-bit system")
        };
        let size = layout.cage.as_ref().map_or(0, Cage::size);
        assert_eq!(size, 128 << 30);
        assert!(base.is_multiple_of(size));
        let stack = layout
            .reserve(
                Region::ActivationStack,
                super::super::frames::STACK_RESERVATION,
                Reservation::reserve,
            )
            .expect("the stack");
        assert_eq!(
            stack.base_address(),
            base + Region::ActivationStack.offset()
        );
        let apart = layout
            .reserve(Region::ActivationStack, 1 << 20, Reservation::reserve)
            .expect("a smaller stack");
        assert!(
            !(base..base + size).contains(&apart.base_address()),
            "a smaller reservation lies apart"
        );
        let again = layout
            .reserve(
                Region::ActivationStack,
                super::super::frames::STACK_RESERVATION,
                Reservation::reserve,
            )
            .expect("a second stack, apart");
        assert!(!(base..base + size).contains(&again.base_address()));
        let space = layout
            .reserve(
                Region::ObjectSpace,
                super::super::space::DEFAULT_RESERVATION,
                Reservation::reserve,
            )
            .expect("the object space");
        assert_eq!(space.base_address(), base);
        let first = layout.reserve_code(16 << 20).expect("a zone");
        let second = layout.reserve_code(16 << 20).expect("a second zone, apart");
        let address =
            |writer: &CodeWriter| writer.zone().executable_address(ns_memory::CodeOffset(0));
        if cfg!(not(all(target_vendor = "apple", target_arch = "aarch64"))) {
            assert_eq!(address(&first), base + Region::CodeExecutable.offset());
        }
        assert!(!(base..base + size).contains(&address(&second)));
    }
}
