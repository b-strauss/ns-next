//! Where an interpreter's reservations lie relative to one another: every
//! region machine code reads or writes by address -- the object space,
//! the activation stack, the application id table, the cells, the literal
//! rows, the machine entry table, the optimization budgets, the optimized
//! copies' table, both views of the code zone and the words page of the
//! machine words, the entry block and eden's bump cursor -- at a fixed
//! offset of one cage (`ns_memory::Cage`), whose base alone the operating
//! system picks (docs/design/memory.md, "The cage").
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
//! a sixteenth of that times a value chosen for it (`Region`'s `nibble`),
//! so that the 16 MiB each region is hot in have a value of bits 24 to 27
//! that no other region's have (`Region::hot_nibble`): the fold's top four
//! bits of any two pages there differ, and no two such pages collide. A
//! region is hot in its first 16 MiB, but the activation stack, which grows
//! downwards, in its last; its region starts at the words page's value,
//! where it is the last to be used.
//! The cage's base is a multiple of its size, so its bits fold the same
//! into every address and drop out of the comparison. The activation
//! stack's last 112 MiB fold onto the first 16 MiB of no region machine
//! code reads or writes -- every one but the code zone's writable view,
//! through which only Rust writes -- since its stores are the hottest
//! (`STACK_CLEAR_NIBBLES`).
//!
//! A region is used only at its full capacity: a reservation of another
//! size -- a test's smaller stack, a smaller object space after a
//! refusal -- and a second code zone made while the first lives are
//! reserved apart, as everything is where no cage could be reserved.

use ns_memory::{
    CAGE_GRANULARITY, Cage, CodeWriter, CodeZone, EntryBlock, MemoryError, Reservation,
    SharedWords, WordsPage,
};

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
    Words,
}

/// The regions, in `Region`'s order.
const REGIONS: [Region; 11] = [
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
    Region::Words,
];

/// What every region's offset is a multiple of, before its nibble.
const GRANULE: usize = 256 << 20;

/// The capacities of the three tables only a JIT makes, stated here for
/// every build, so that the offsets are every target's: without a JIT the
/// regions keep their place; with one, each table's reservation is held to
/// its region below.
const MACHINE_ENTRIES_CAPACITY: usize = 32 << 20;
const OPTIMIZATION_BUDGETS_CAPACITY: usize = 9 << 20;
const OPTIMIZED_COPIES_CAPACITY: usize = 49 << 20;

#[cfg(ns_jit)]
const _: () = {
    let granule = CAGE_GRANULARITY;
    assert!(
        super::machine_entries::RESERVATION_BYTES.next_multiple_of(granule)
            == MACHINE_ENTRIES_CAPACITY
    );
    assert!(
        super::optimization_budgets::RESERVATION_BYTES.next_multiple_of(granule)
            == OPTIMIZATION_BUDGETS_CAPACITY
    );
    assert!(
        super::optimized_copies::RESERVATION_BYTES.next_multiple_of(granule)
            == OPTIMIZED_COPIES_CAPACITY
    );
};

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
            Region::MachineEntries => MACHINE_ENTRIES_CAPACITY,
            Region::OptimizationBudgets => OPTIMIZATION_BUDGETS_CAPACITY,
            Region::OptimizedCopies => OPTIMIZED_COPIES_CAPACITY,
            Region::CodeExecutable | Region::CodeWritable => CodeZone::MAXIMUM_BYTES,
            Region::Words => CAGE_GRANULARITY,
        };
        bytes.next_multiple_of(CAGE_GRANULARITY)
    }

    /// The value of bits 24 to 27 the region starts at, which is the one it
    /// is hot at but for the activation stack (`hot_nibble`): that starts at
    /// the words page's value.
    const fn nibble(self) -> usize {
        match self {
            Region::ObjectSpace => 0,
            Region::ActivationStack => 15,
            Region::ApplicationIds => 4,
            Region::Cells => 2,
            Region::LiteralRows => 1,
            Region::MachineEntries => 6,
            Region::OptimizationBudgets => 3,
            Region::OptimizedCopies => 5,
            Region::CodeExecutable => 7,
            Region::CodeWritable => 12,
            Region::Words => 15,
        }
    }

    /// The value of bits 24 to 27 of the 16 MiB the region is hot in: its
    /// first, but the activation stack's last, whose capacity is a multiple
    /// of a granule, so that they end where its nibble begins. Distinct for
    /// every region, and that of every region machine code reads or writes
    /// but the code zone's writable view, which only Rust writes through,
    /// `STACK_CLEAR_NIBBLES` or more below the activation stack's.
    const fn hot_nibble(self) -> usize {
        match self {
            Region::ActivationStack => (self.nibble() + 15) % 16,
            _ => self.nibble(),
        }
    }

    /// The region's offset from the cage's base.
    pub(crate) const fn offset(self) -> usize {
        OFFSETS[self as usize]
    }
}

/// Each region's offset: past the previous region's end, rounded up to a
/// granule, plus its nibble.
const OFFSETS: [usize; 11] = {
    let mut offsets = [0; 11];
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

/// How many sixteenths of a granule of the activation stack, from its
/// high end down, fold onto no other region's first sixteenth: 112 MiB.
const STACK_CLEAR_NIBBLES: usize = 7;

/// Every region's nibble is a value of four bits, every two of those the
/// regions are hot at differ, and every region machine code reads or
/// writes lies at least `STACK_CLEAR_NIBBLES` nibbles below the one the
/// activation stack is hot at, counting round from 0 to 15 -- every one but
/// the code zone's writable view, through which only Rust writes: the rule
/// the offsets are for.
const _: () = {
    let stack = Region::ActivationStack.hot_nibble();
    assert!(
        Region::ActivationStack.capacity().is_multiple_of(GRANULE),
        "the stack ends at the nibble it starts at"
    );
    let mut first = 0;
    while first < REGIONS.len() {
        let nibble = REGIONS[first].nibble();
        let hot = REGIONS[first].hot_nibble();
        assert!(nibble < 16, "a nibble is bits 24 to 27");
        if first != Region::ActivationStack as usize && first != Region::CodeWritable as usize {
            assert!((stack + 16 - hot) % 16 >= STACK_CLEAR_NIBBLES);
        }
        let mut second = first + 1;
        while second < REGIONS.len() {
            assert!(hot != REGIONS[second].hot_nibble());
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
    /// The first page of the cage's `Words` region, where the machine
    /// words, the entry block and eden's bump cursor lie.
    words: Option<std::rc::Rc<WordsPage>>,
}

/// Where in the words page each of its users lies: each on its own
/// cache line, apart.
const MACHINE_WORDS_OFFSET: usize = 0;
const ENTRY_BLOCK_OFFSET: usize = 1024;
const CURSOR_OFFSET: usize = 2048;

/// The three places do not overlap, or the later users would fall back
/// apart, silently, and the collision the page removes would return.
const _: () = {
    const WORD_BYTES: usize = 8;
    assert!(
        MACHINE_WORDS_OFFSET + super::machine_words::WORD_COUNT * WORD_BYTES <= ENTRY_BLOCK_OFFSET
    );
    assert!(ENTRY_BLOCK_OFFSET + ns_memory::ENTRY_BLOCK_WORDS * WORD_BYTES <= CURSOR_OFFSET);
    assert!(CURSOR_OFFSET + 2 * WORD_BYTES <= 4096, "the smallest page");
};

impl Layout {
    /// A cage for one interpreter, or none where the system grants none --
    /// an address-space limit, Windows without placeholders -- and every
    /// region is reserved apart.
    pub(crate) fn new() -> Layout {
        let cage = Cage::reserve(&Self::ranges()).ok();
        let words = cage
            .as_ref()
            .and_then(|cage| cage.words_page(Region::Words as usize).ok())
            .map(std::rc::Rc::new);
        Layout { cage, words }
    }

    /// `COUNT` machine words: in the words page when there is one, or
    /// else of their own. The first call has the page's place; a later
    /// one gets words of its own.
    pub(crate) fn machine_words<const COUNT: usize>(&self) -> SharedWords<COUNT> {
        self.words
            .as_ref()
            .and_then(|page| page.shared_words(MACHINE_WORDS_OFFSET).ok())
            .unwrap_or_default()
    }

    /// An entry block, in the words page as `machine_words` places its
    /// words.
    pub(crate) fn entry_block(&self) -> EntryBlock {
        self.words
            .as_ref()
            .and_then(|page| page.entry_block(ENTRY_BLOCK_OFFSET).ok())
            .unwrap_or_default()
    }

    /// Moves the object space's bump cursor into the words page, when the
    /// space lies in the cage and the page's place is free.
    pub(crate) fn place_cursor(&self, reservation: &mut Reservation) {
        let caged = self.cage.as_ref().is_some_and(|cage| {
            reservation.base_address() == cage.base_address() + Region::ObjectSpace.offset()
        });
        if let Some(page) = self.words.as_ref().filter(|_| caged) {
            // A second space of the same layout keeps its own cursor.
            let _ = page.place_cursor(reservation, CURSOR_OFFSET);
        }
    }

    /// No cage: every region reserved apart. For tests.
    #[cfg(test)]
    pub(crate) fn apart() -> Layout {
        Layout {
            cage: None,
            words: None,
        }
    }

    /// The regions' byte ranges from the cage's base.
    fn ranges() -> [std::ops::Range<usize>; 11] {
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
                0, 65_776, 82_240, 84_512, 85_776, 86_112, 86_320, 86_608, 86_896, 87_232, 87_792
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
            panic!(
                "a cage: an address space with a free 256 GiB (memory.md, \"A small address space\")"
            )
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
        let mut space = layout
            .reserve(
                Region::ObjectSpace,
                super::super::space::DEFAULT_RESERVATION,
                Reservation::reserve,
            )
            .expect("the object space");
        assert_eq!(space.base_address(), base);
        let committed = Reservation::page_size();
        space.commit(0..committed).expect("commit");
        space.set_bump(64, committed).expect("a cursor");
        layout.place_cursor(&mut space);
        assert_eq!(
            space.bump_cursor_address(),
            base + Region::Words.offset() + CURSOR_OFFSET
        );
        assert_eq!((space.bump_top(), space.bump_limit()), (64, committed));
        let page = base + Region::Words.offset();
        let words = layout.machine_words::<4>();
        assert_eq!(words.address(), page + MACHINE_WORDS_OFFSET);
        let apart = layout.machine_words::<4>();
        assert!(!(base..base + size).contains(&apart.address()));
        let block = layout.entry_block();
        assert_eq!(block.address(), page + ENTRY_BLOCK_OFFSET);
        assert!(!(base..base + size).contains(&layout.entry_block().address()));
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
