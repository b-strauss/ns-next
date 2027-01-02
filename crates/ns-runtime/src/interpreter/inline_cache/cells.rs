//! The cells (`docs/design/execution.md`, "Inline caches"): beside every
//! inline-cache entry, a copy machine code can read -- the guard to compare
//! a receiver's with, the address to call, and where the callee's
//! `current_class` is found -- in an `ns-memory` reservation of its own.
//!
//! The entries live in the `Mutator` (`InlineCaches`), whose `sites`, a
//! `Vec`, moves when it grows, and no word machine code reads between two
//! leaf calls may lie inside the mutator ("The machine words"). A cell is
//! at a fixed address instead: the reservation's base never moves, and
//! each region is committed as its table grows. A cell names no handle, so
//! nothing here is traced.
//!
//! A cell is written only from its entry, in the function that writes the
//! entry (`InlineCaches::advance` and its neighbours): the cache records
//! what the lookup decided, and the cell copies that record.
//!
//! Aliasing: machine code is to reach the cells through the reservation's
//! own pointer (`Reservation::base_address`), while Rust writes them
//! through slices each method here borrows afresh and drops before it
//! returns -- the argument `Reservation::base_address` makes for the
//! activation stack.

use ns_memory::Reservation;

use super::POLYMORPHIC_WIDTH;

/// One entry's cell: four words, at the address machine code computes
/// from the site's index (`Cells::site_address`).
///
/// `guard` is what a receiver's guard is compared with: the entry's
/// `DispatchId` for a public site and a non-private lexical one, and for a
/// `super` site and a private lexical one the word the key class's
/// `class_field::APPLICATION` holds (`Heap::class_application_word`) --
/// the application that determines the entry's guard -- so that machine
/// code compares a word of the class object it found. `entry` is the
/// address a hit calls (`jit::cell_entry`). `level` and `chain_start` say
/// where the callee's `current_class` is found: `level` superclass steps
/// from the class `chain_start`'s low `CHAIN_START_BITS` name (`ChainStart`).
/// A polymorphic site's cell holds its block's number in `level` instead.
/// Above those bits `chain_start` holds, for a private or `super` slot
/// accessor's entry, the guard the entry recorded for its receiver
/// (`Target::Slot::recorded_guard`, `DispatchId::NONE`'s 0 where it
/// recorded none), which the accessor's stub compares a receiver's guard
/// with, as `Mutator::slot_level_holds` compares it first; 0 for every
/// other entry. Every reader of the chain start masks it
/// (`Cell::start`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) guard: u64,
    pub(crate) entry: u64,
    pub(crate) level: u64,
    pub(crate) chain_start: u64,
}

impl Cell {
    /// The chain start the cell's `chain_start` word names, the recorded
    /// guard above it masked off.
    pub(crate) fn start(self) -> u64 {
        start_of(self.chain_start)
    }
}

/// The chain start a cell's or a row's `chain_start` word names
/// (`Cell::start`).
pub(crate) fn start_of(chain_start: u64) -> u64 {
    chain_start & CHAIN_START_MASK
}

/// The low bits of a cell's `chain_start` word, which hold its
/// `ChainStart`; a private or `super` slot accessor's recorded guard lies
/// above them.
pub(crate) const CHAIN_START_BITS: u32 = 2;
/// The bits `CHAIN_START_BITS` covers.
pub(crate) const CHAIN_START_MASK: u64 = (1 << CHAIN_START_BITS) - 1;

const _: () = assert!(
    (ChainStart::Superclass as u64) <= CHAIN_START_MASK,
    "every chain start fits the bits below the recorded guard"
);

/// The class a cell's `level` is counted from (`Cell::chain_start`), as
/// `inline_cache::chain_start` finds it for a hit: the receiver's class
/// for a public or protected chain and its `doesNotUnderstand:` handler,
/// N for a private lexical one, S for a `super` one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChainStart {
    ReceiverClass = 0,
    LexicalClass = 1,
    Superclass = 2,
}

/// The guard of a cell that guards nothing -- a vacant, polymorphic or
/// megamorphic site, a vacant block slot, a vacant global row. Not
/// `DispatchId::VACANT`'s 1: that is the word a class object of
/// application 0 holds in its application field (a `SmallInteger` 0), so
/// a `super` or private lexical site would match it. No compared word is
/// all ones: a header's guard has 22 bits, and an application field holds
/// a `SmallInteger` -- the two bits above its tag clear -- or `nil`.
pub(crate) const VACANT_GUARD: u64 = u64::MAX;

impl Cell {
    /// What a cell reads while its entry is vacant.
    pub(crate) const VACANT: Cell = Cell {
        guard: VACANT_GUARD,
        entry: 0,
        level: 0,
        chain_start: ChainStart::ReceiverClass as u64,
    };

    pub(crate) const fn words(self) -> [u64; CELL_WORDS] {
        [self.guard, self.entry, self.level, self.chain_start]
    }

    /// The cell `words` -- `CELL_WORDS` of them -- hold.
    pub(crate) fn from_words(words: &[u64]) -> Cell {
        Cell {
            guard: words[0],
            entry: words[1],
            level: words[2],
            chain_start: words[3],
        }
    }
}

/// One row of the global cache's mirror, at the same group and way as its
/// `GlobalEntry`: the key -- the guard as the entry holds it, the
/// selector's index and the rule (`inline_cache::rule_word`) -- and the
/// rest of the cell of the entry's target. Eight words, the last two
/// padding, so that a row is one cache line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobalRow {
    pub(crate) guard: u64,
    pub(crate) selector: u64,
    pub(crate) rule: u64,
    pub(crate) entry: u64,
    pub(crate) level: u64,
    pub(crate) chain_start: u64,
}

impl GlobalRow {
    /// What a row reads while its entry is vacant.
    pub(crate) const VACANT: GlobalRow = GlobalRow {
        guard: VACANT_GUARD,
        selector: 0,
        rule: 0,
        entry: 0,
        level: 0,
        chain_start: ChainStart::ReceiverClass as u64,
    };

    pub(crate) const fn words(self) -> [u64; ROW_WORDS] {
        [
            self.guard,
            self.selector,
            self.rule,
            self.entry,
            self.level,
            self.chain_start,
            0,
            0,
        ]
    }

    /// Whether `words` hold `GlobalRow::VACANT` as `from_words` reads
    /// them, the padding not compared: the check of a run of vacant
    /// entries' rows, which decodes no row out of line.
    #[inline(always)]
    pub(crate) fn reads_vacant(words: &[u64; ROW_WORDS]) -> bool {
        let [guard, selector, rule, entry, level, chain_start, ..] = *words;
        GlobalRow {
            guard,
            selector,
            rule,
            entry,
            level,
            chain_start,
        } == GlobalRow::VACANT
    }

    /// The row `words` -- `ROW_WORDS` of them -- hold.
    pub(crate) fn from_words(words: &[u64]) -> GlobalRow {
        GlobalRow {
            guard: words[0],
            selector: words[1],
            rule: words[2],
            entry: words[3],
            level: words[4],
            chain_start: words[5],
        }
    }
}

/// Whose cell machine code went through (`Cells::entry_of_cell`).
#[cfg(ns_jit)]
pub(crate) enum CellOf {
    /// A site's own.
    Site(usize),
    /// A slot's of a polymorphic block.
    Block { block: usize, slot: usize },
    /// A row's of the global cache.
    Row(usize),
}

pub(crate) const CELL_WORDS: usize = 4;
pub(crate) const CELL_BYTES: usize = CELL_WORDS * 8;
pub(crate) const BLOCK_BYTES: usize = CELL_BYTES * POLYMORPHIC_WIDTH;
pub(crate) const ROW_WORDS: usize = 8;
pub(crate) const ROW_BYTES: usize = ROW_WORDS * 8;

/// The global cache's mirror: room for 2^20 rows, far past the 1024 the
/// cache has unless a test asks for another size.
const GLOBAL_REGION_BYTES: usize = 64 << 20;
/// The site cells: room for 6,291,456 sites.
const SITE_REGION_BYTES: usize = 192 << 20;
/// The polymorphic blocks' cells: a block for every site, the most the
/// pool can hold, since a block is taken only by a site that names it and
/// a freed one is reused first.
const BLOCK_REGION_BYTES: usize = SITE_REGION_BYTES / CELL_BYTES * BLOCK_BYTES;
/// The words of one level of a walk: how many superclasses above the
/// level before it -- or above the start, for the first -- it lies, then
/// the words of it a hit compares (`initializers::WalkedLevel::words`).
/// A walk is its levels' words, one level after another, then
/// `WALK_END`.
pub(crate) const WALK_LEVEL_WORDS: usize = 5;
/// A walked level's word: how many superclasses above the level before it
/// -- or the start -- it lies.
pub(crate) const WALK_STEPS: usize = 0;
/// A walked level's word: its applied-clause word.
pub(crate) const WALK_APPLIED: usize = 1;
/// A walked level's word: the application word of the metaclass of the
/// class its `<:` clause named, `nil`'s word where none is named.
pub(crate) const WALK_NAMED_METACLASS: usize = 2;
/// A walked level's word: the application word of its own metaclass.
pub(crate) const WALK_METACLASS: usize = 3;
/// A walked level's word: its superclass's application word,
/// `VACANT_GUARD` where it has none.
pub(crate) const WALK_SUPERCLASS: usize = 4;
/// The word that ends a walk where the next level's steps would stand: no
/// chain is that long, so that a walk holds any number of levels and
/// machine code's loop over it needs no count.
pub(crate) const WALK_END: u64 = u64::MAX;
/// The initializer region: the walks of the initializer cells' records
/// and the cells of their polymorphic sites, each a room of a power of
/// two words (`Room`).
const INITIALIZER_REGION_BYTES: usize = 64 << 20;
/// The whole reservation: 1 GiB and 64 MiB of address space, committed as
/// it grows.
pub(crate) const RESERVATION_BYTES: usize =
    GLOBAL_REGION_BYTES + SITE_REGION_BYTES + BLOCK_REGION_BYTES + INITIALIZER_REGION_BYTES;

const _: () = assert!(RESERVATION_BYTES == (1 << 30) + (64 << 20));

/// The initializer region's words.
const INITIALIZER_REGION_WORDS: usize = INITIALIZER_REGION_BYTES / 8;
/// The smallest room: eight words, a walk of one level and its end.
const SMALLEST_ROOM_CLASS: u32 = 3;
/// How many sizes of room there are, from the smallest to the whole
/// region.
const ROOM_CLASSES: usize =
    (INITIALIZER_REGION_WORDS.trailing_zeros() - SMALLEST_ROOM_CLASS + 1) as usize;

const _: () = assert!(INITIALIZER_REGION_WORDS.is_power_of_two());

/// The initializer region's start, counted from the site cells' start:
/// what an initializer cell's level word adds a room's offset to
/// (`Cells::room_offset`), so that machine code finds a walk or a
/// polymorphic site's cells from the site cells' address it already
/// holds.
const INITIALIZER_FROM_SITES: usize = SITE_REGION_BYTES + BLOCK_REGION_BYTES;

const _: () = assert!(INITIALIZER_FROM_SITES + INITIALIZER_REGION_BYTES <= u32::MAX as usize);

/// The most sites the table may hold: one cell each.
pub(crate) const MAXIMUM_SITES: usize = SITE_REGION_BYTES / CELL_BYTES;
/// The most polymorphic blocks the pool may hold.
pub(crate) const MAXIMUM_BLOCKS: usize = BLOCK_REGION_BYTES / BLOCK_BYTES;
/// The most entries the global cache may have.
pub(crate) const MAXIMUM_GLOBAL_ROWS: usize = GLOBAL_REGION_BYTES / ROW_BYTES;

/// The least a region's growth commits, so that a small program commits
/// each region once.
pub(crate) const MINIMUM_GROWTH: usize = 64 << 10;

/// One table's part of the reservation: where it starts, how large it may
/// grow, and how much of it is committed from its start, in bytes.
struct Region {
    start: usize,
    size: usize,
    committed: usize,
    /// Whether it committed more since the last shrink: demand, which
    /// keeps the next collection from shrinking the cells. Written in the
    /// cold growth path only (`ensure_committed`).
    grew: bool,
}

impl Region {
    const fn new(start: usize, size: usize) -> Region {
        Region {
            start,
            size,
            committed: 0,
            grew: false,
        }
    }
}

/// A room of the initializer region: `1 << class` words from word
/// `offset` of the region, taken by one initializer record's walk or one
/// polymorphic initializer site's cells (`Cells::take_room`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Room {
    offset: u32,
    class: u32,
}

impl Room {
    /// How many words the room holds.
    pub(crate) fn words(self) -> usize {
        1 << self.class
    }
}

/// The rooms of the initializer region: one free list a size, every room
/// a power of two words, the region's untaken rest past `taken` words. A
/// size class keeps a walk of any length contiguous, so that machine
/// code's loop over its levels reads one word after another, and at most
/// doubles what a room holds; a freed room is taken again first by a
/// record of its size.
struct Rooms {
    free: [Vec<u32>; ROOM_CLASSES],
    taken: usize,
}

impl Rooms {
    fn new() -> Rooms {
        Rooms {
            free: std::array::from_fn(|_| Vec::new()),
            taken: 0,
        }
    }
}

/// The cell reservation: the global cache's mirror, the site cells, the
/// polymorphic blocks' cells and the initializer region, each region
/// committed as its table grows.
pub(crate) struct Cells {
    reservation: Reservation,
    global: Region,
    sites: Region,
    blocks: Region,
    /// The initializer region, which never shrinks: a room is taken only
    /// by a record that holds levels or a polymorphic initializer site,
    /// and a freed one is taken again first.
    initializers: Region,
    rooms: Rooms,
    /// How far the next shrink of the site and block regions goes
    /// (`shrink`).
    damping: crate::heap::limits::ShrinkDamping,
}

impl Cells {
    /// Reserves the 1 GiB and 64 MiB, committing none of it. A refusal is running out
    /// of memory, as the object space's is.
    #[cfg(test)]
    pub(crate) fn new() -> Cells {
        Cells::new_in(&crate::heap::layout::Layout::apart())
    }

    /// `new`, in `layout`'s region of the cells.
    pub(crate) fn new_in(layout: &crate::heap::layout::Layout) -> Cells {
        let reservation = layout
            .reserve(
                crate::heap::layout::Region::Cells,
                RESERVATION_BYTES,
                Reservation::reserve,
            )
            .unwrap_or_else(|_| crate::heap::out_of_memory(RESERVATION_BYTES));
        Cells {
            reservation,
            global: Region::new(0, GLOBAL_REGION_BYTES),
            sites: Region::new(GLOBAL_REGION_BYTES, SITE_REGION_BYTES),
            blocks: Region::new(GLOBAL_REGION_BYTES + SITE_REGION_BYTES, BLOCK_REGION_BYTES),
            initializers: Region::new(
                GLOBAL_REGION_BYTES + INITIALIZER_FROM_SITES,
                INITIALIZER_REGION_BYTES,
            ),
            rooms: Rooms::new(),
            damping: crate::heap::limits::ShrinkDamping::default(),
        }
    }

    /// How many bytes of the reservation are committed, every region's.
    pub(crate) fn committed_bytes(&self) -> usize {
        self.global.committed
            + self.sites.committed
            + self.blocks.committed
            + self.initializers.committed
    }

    /// Gives back the committed pages of the site cells above the first
    /// `sites` cells and of the blocks' cells above the first `blocks`
    /// blocks, each past `shrink`'s headroom once more than its threshold
    /// lies unused (`limits::Shrink`), and answers how many bytes that
    /// was. The global mirror never shrinks: its rows are a fixed number.
    /// Machine code reads a site's cell only for a site of a live range,
    /// below the table's end, and a block's only for a block a site names,
    /// in the pool; a cell past either reads as vacant to Rust, and the
    /// next write past it commits it again.
    pub(crate) fn shrink(
        &mut self,
        sites: usize,
        blocks: usize,
        shrink: crate::heap::limits::Shrink,
        damped: bool,
    ) -> usize {
        // Every region's flag taken, none left set for the next
        // collection.
        let grew = [
            std::mem::take(&mut self.global.grew),
            std::mem::take(&mut self.sites.grew),
            std::mem::take(&mut self.blocks.grew),
        ]
        .contains(&true);
        let [sites_end, blocks_end] = shrink.keep_each(
            &mut self.damping,
            damped,
            grew,
            [
                (sites * CELL_BYTES, self.sites.committed),
                (blocks * BLOCK_BYTES, self.blocks.committed),
            ],
        );
        shrink_region(&mut self.reservation, &mut self.sites, sites_end)
            + shrink_region(&mut self.reservation, &mut self.blocks, blocks_end)
    }

    /// The address of site `index`'s cell: the site cells' base plus
    /// `index` cells, fixed for the reservation's life.
    pub(crate) fn site_address(&self, index: usize) -> usize {
        self.reservation.base_address() + self.sites.start + index * CELL_BYTES
    }

    /// The site whose cell lies at `address`, or `None` for an address
    /// that is no site's cell -- a block's cell or a global row.
    pub(crate) fn site_of_cell(&self, address: u64) -> Option<usize> {
        let offset = usize::try_from(address)
            .ok()?
            .checked_sub(self.reservation.base_address() + self.sites.start)?;
        (offset < self.sites.committed && offset % CELL_BYTES == 0).then_some(offset / CELL_BYTES)
    }

    /// The entry whose cell or global row a compiled send went through that
    /// left `address` in `Roles::send_cells`: a cell's own, or one inside a row
    /// (`jit::targets`'s `emit_hit`). `None` for an address that is neither, 0
    /// among them.
    #[cfg(ns_jit)]
    #[inline]
    pub(crate) fn entry_of_cell(&self, address: u64) -> Option<CellOf> {
        let within = |region: &Region, bytes: usize| {
            let offset = usize::try_from(address)
                .ok()?
                .checked_sub(self.reservation.base_address() + region.start)?;
            (offset < region.committed).then_some(offset / bytes)
        };
        if let Some(site) = within(&self.sites, CELL_BYTES) {
            return Some(CellOf::Site(site));
        }
        if let Some(cell) = within(&self.blocks, CELL_BYTES) {
            return Some(CellOf::Block {
                block: cell / POLYMORPHIC_WIDTH,
                slot: cell % POLYMORPHIC_WIDTH,
            });
        }
        within(&self.global, ROW_BYTES).map(CellOf::Row)
    }

    /// The address of polymorphic block `block`'s four cells, in the order
    /// of its slots: block 0's is where the polymorphic stub finds a block
    /// from (`jit::stubs::BlockWord::PolymorphicBlocks`).
    pub(crate) fn block_address(&self, block: u32) -> usize {
        self.reservation.base_address() + self.blocks.start + block as usize * BLOCK_BYTES
    }

    /// The byte offset of `room` from the site cells' start, which an
    /// initializer cell's level word carries (`initializers::level_word`).
    pub(crate) fn room_offset(room: Room) -> u64 {
        (INITIALIZER_FROM_SITES + room.offset as usize * 8) as u64
    }

    /// A room of at least `words` words: a freed one of its size first,
    /// else the next of the region's untaken rest; `None` once the region
    /// has no room of that size left, which leaves the record or site
    /// that asked to the initializer leaf, as a site the table has no room
    /// for runs uncached.
    pub(crate) fn take_room(&mut self, words: usize) -> Option<Room> {
        let class = words
            .max(1)
            .checked_next_power_of_two()?
            .trailing_zeros()
            .max(SMALLEST_ROOM_CLASS);
        let index = (class - SMALLEST_ROOM_CLASS) as usize;
        let free = self.rooms.free.get_mut(index)?;
        if let Some(offset) = free.pop() {
            return Some(Room { offset, class });
        }
        let offset = self.rooms.taken;
        let end = offset.checked_add(1 << class)?;
        if end > INITIALIZER_REGION_WORDS {
            return None;
        }
        self.rooms.taken = end;
        Some(Room {
            offset: u32::try_from(offset).ok()?,
            class,
        })
    }

    /// Gives `room` back, to be taken again by a record or site of its
    /// size.
    pub(crate) fn free_room(&mut self, room: Room) {
        if let Some(free) = self
            .rooms
            .free
            .get_mut((room.class - SMALLEST_ROOM_CLASS) as usize)
        {
            free.push(room.offset);
        }
    }

    /// Whether each of `held` is held once and lies on no free list, no
    /// room lies on the free lists twice, and the held and the free rooms
    /// make up every word the region gave out: none was freed twice, kept
    /// after its free or lost without one.
    #[cfg(test)]
    pub(crate) fn rooms_held_once(&self, held: &[Room]) -> bool {
        let free_words: usize = self
            .rooms
            .free
            .iter()
            .zip(SMALLEST_ROOM_CLASS..)
            .map(|(free, class)| free.len() << class)
            .sum();
        let held_words: usize = held.iter().map(|room| 1usize << room.class).sum();
        let mut held: Vec<u32> = held.iter().map(|room| room.offset).collect();
        let mut free: Vec<u32> = self.rooms.free.iter().flatten().copied().collect();
        let (held_count, free_count) = (held.len(), free.len());
        held.sort_unstable();
        held.dedup();
        free.sort_unstable();
        free.dedup();
        held_words + free_words == self.rooms.taken
            && held.len() == held_count
            && free.len() == free_count
            && held
                .iter()
                .all(|offset| free.binary_search(offset).is_err())
    }

    /// Gives every room back: no record or site holds one any more.
    pub(crate) fn clear_rooms(&mut self) {
        for free in &mut self.rooms.free {
            free.clear();
        }
        self.rooms.taken = 0;
    }

    /// `room`'s words, zero past what was written; all zero for a room
    /// never written.
    pub(crate) fn room(&self, room: Room) -> Vec<u64> {
        let offset = room.offset as usize * 8;
        let end = offset + room.words() * 8;
        if end > self.initializers.committed {
            return vec![0; room.words()];
        }
        let start = self.initializers.start;
        self.reservation
            .words(start + offset..start + end)
            .map_or_else(|| vec![0; room.words()], <[u64]>::to_vec)
    }

    /// Writes `room`, `words` from its start and zero past them,
    /// committing what it needs first.
    pub(crate) fn write_room(&mut self, room: Room, words: &[u64]) {
        let offset = room.offset as usize * 8;
        let end = offset + room.words() * 8;
        if words.len() > room.words()
            || !ensure_committed(&mut self.reservation, &mut self.initializers, end)
        {
            debug_assert!(false, "internal: a room holds what was taken for it");
            return;
        }
        let start = self.initializers.start;
        if let Some(slot) = self.reservation.words_mut(start + offset..start + end) {
            slot.fill(0);
            slot[..words.len()].copy_from_slice(words);
        }
    }

    /// The address of the global cache's mirror: row `index` lies `index`
    /// rows past it, so group `group`'s two ways are rows `2 * group` and
    /// `2 * group + 1`, where the megamorphic stub probes them
    /// (`jit::stubs::BlockWord::GlobalRows`).
    pub(crate) fn global_address(&self) -> usize {
        self.reservation.base_address() + self.global.start
    }

    /// Site `index`'s cell; `Cell::VACANT` for one never written.
    pub(crate) fn site(&self, index: usize) -> Cell {
        read_cell(&self.reservation, &self.sites, index * CELL_BYTES)
    }

    /// Writes site `index`'s cell.
    pub(crate) fn write_site(&mut self, index: usize, cell: Cell) {
        write_cells(
            &mut self.reservation,
            &mut self.sites,
            index * CELL_BYTES,
            &[cell],
        );
    }

    /// Writes every site cell of `range` vacant.
    pub(crate) fn vacate_sites(&mut self, range: std::ops::Range<usize>) {
        vacate_cells(
            &mut self.reservation,
            &mut self.sites,
            range.start * CELL_BYTES,
            range.len(),
        );
    }

    /// The cell of slot `slot` of polymorphic block `block`;
    /// `Cell::VACANT` for one never written.
    pub(crate) fn block_cell(&self, block: u32, slot: usize) -> Cell {
        read_cell(
            &self.reservation,
            &self.blocks,
            block as usize * BLOCK_BYTES + slot * CELL_BYTES,
        )
    }

    /// Writes the cell of slot `slot` of polymorphic block `block`.
    pub(crate) fn write_block_cell(&mut self, block: u32, slot: usize, cell: Cell) {
        write_cells(
            &mut self.reservation,
            &mut self.blocks,
            block as usize * BLOCK_BYTES + slot * CELL_BYTES,
            &[cell],
        );
    }

    /// Writes every cell of the blocks of `blocks` vacant.
    pub(crate) fn vacate_blocks(&mut self, blocks: std::ops::Range<usize>) {
        vacate_cells(
            &mut self.reservation,
            &mut self.blocks,
            blocks.start * BLOCK_BYTES,
            blocks.len() * POLYMORPHIC_WIDTH,
        );
    }

    /// Global row `index`; `GlobalRow::VACANT` for one never written.
    pub(crate) fn global_row(&self, index: usize) -> GlobalRow {
        let offset = index * ROW_BYTES;
        if offset + ROW_BYTES > self.global.committed {
            return GlobalRow::VACANT;
        }
        let start = self.global.start + offset;
        self.reservation
            .words(start..start + ROW_BYTES)
            .map_or(GlobalRow::VACANT, GlobalRow::from_words)
    }

    /// The words of the first `count` site cells, of the first `count`
    /// blocks' cells in slot order, and of the first `count` global rows,
    /// each one slice: what `InlineCaches::verify_cells` compares, which a
    /// stress mode runs before every scavenge. Empty where `count` is past
    /// what any write has committed, which a table never is.
    pub(crate) fn site_words(&self, count: usize) -> &[u64] {
        prefix_words(&self.reservation, &self.sites, count * CELL_BYTES)
    }

    /// See `site_words`.
    pub(crate) fn block_words(&self, count: usize) -> &[u64] {
        prefix_words(&self.reservation, &self.blocks, count * BLOCK_BYTES)
    }

    /// See `site_words`.
    pub(crate) fn global_words(&self, count: usize) -> &[u64] {
        prefix_words(&self.reservation, &self.global, count * ROW_BYTES)
    }

    /// Writes global row `index`.
    pub(crate) fn write_global_row(&mut self, index: usize, row: GlobalRow) {
        self.write_global_rows(index, &[row]);
    }

    /// Exchanges global rows `first` and `second`, as the global cache's
    /// promotion exchanges their entries.
    pub(crate) fn swap_global_rows(&mut self, first: usize, second: usize) {
        let (first_row, second_row) = (self.global_row(first), self.global_row(second));
        self.write_global_row(first, second_row);
        self.write_global_row(second, first_row);
    }

    /// Writes every global row of `rows` vacant.
    pub(crate) fn vacate_global_rows(&mut self, rows: std::ops::Range<usize>) {
        if rows.is_empty() {
            return;
        }
        let offset = rows.start * ROW_BYTES;
        let end = offset + rows.len() * ROW_BYTES;
        if !ensure_committed(&mut self.reservation, &mut self.global, end) {
            return;
        }
        let range = self.global.start + offset..self.global.start + end;
        if let Some(words) = self.reservation.words_mut(range) {
            for slot in words.as_chunks_mut::<ROW_WORDS>().0.iter_mut() {
                *slot = GlobalRow::VACANT.words();
            }
        }
    }

    /// Writes `rows` from row `index` on, committing what they need first.
    fn write_global_rows(&mut self, index: usize, rows: &[GlobalRow]) {
        if rows.is_empty() {
            return;
        }
        let offset = index * ROW_BYTES;
        let end = offset + rows.len() * ROW_BYTES;
        if !ensure_committed(&mut self.reservation, &mut self.global, end) {
            return;
        }
        let range = self.global.start + offset..self.global.start + end;
        if let Some(words) = self.reservation.words_mut(range) {
            for (slot, row) in words.as_chunks_mut::<ROW_WORDS>().0.iter_mut().zip(rows) {
                *slot = row.words();
            }
        }
    }
}

/// The cell at `offset` bytes into `region`; `Cell::VACANT` past its
/// committed part, which no table has reached.
fn read_cell(reservation: &Reservation, region: &Region, offset: usize) -> Cell {
    if offset + CELL_BYTES > region.committed {
        return Cell::VACANT;
    }
    let start = region.start + offset;
    reservation
        .words(start..start + CELL_BYTES)
        .map_or(Cell::VACANT, Cell::from_words)
}

/// The words of the first `bytes` of `region`; empty when they are not
/// all committed.
fn prefix_words<'reservation>(
    reservation: &'reservation Reservation,
    region: &Region,
    bytes: usize,
) -> &'reservation [u64] {
    if bytes == 0 || bytes > region.committed {
        return &[];
    }
    reservation
        .words(region.start..region.start + bytes)
        .unwrap_or_default()
}

/// Writes `cells` from `offset` bytes into `region`, committing what they
/// need first.
fn write_cells(reservation: &mut Reservation, region: &mut Region, offset: usize, cells: &[Cell]) {
    if cells.is_empty() {
        return;
    }
    let end = offset + cells.len() * CELL_BYTES;
    if !ensure_committed(reservation, region, end) {
        return;
    }
    if let Some(words) = reservation.words_mut(region.start + offset..region.start + end) {
        for (slot, cell) in words.as_chunks_mut::<CELL_WORDS>().0.iter_mut().zip(cells) {
            *slot = cell.words();
        }
    }
}

/// Writes `count` vacant cells from `offset` bytes into `region`, the words
/// `write_cells` would write for a slice of `Cell::VACANT`, without the
/// slice: a stress mode vacates at every safepoint.
fn vacate_cells(reservation: &mut Reservation, region: &mut Region, offset: usize, count: usize) {
    if count == 0 {
        return;
    }
    let end = offset + count * CELL_BYTES;
    if !ensure_committed(reservation, region, end) {
        return;
    }
    if let Some(words) = reservation.words_mut(region.start + offset..region.start + end) {
        for slot in words.as_chunks_mut::<CELL_WORDS>().0.iter_mut() {
            *slot = Cell::VACANT.words();
        }
    }
}

/// Commits `region` up to at least `end` bytes from its start: double what
/// is committed, at least `MINIMUM_GROWTH`, within the region, and only
/// what `end` needs when the operating system refuses that much; a refusal
/// of that is running out of memory. False, committing nothing, past the
/// region's end, which no table reaches: `InlineCaches` grows none past
/// `MAXIMUM_SITES`, `MAXIMUM_BLOCKS` or `MAXIMUM_GLOBAL_ROWS`.
fn ensure_committed(reservation: &mut Reservation, region: &mut Region, end: usize) -> bool {
    if end <= region.committed {
        return true;
    }
    if end > region.size {
        debug_assert!(false, "internal: a cache table grew past its cells' region");
        return false;
    }
    let page = Reservation::page_size();
    let needed = end.div_ceil(page) * page;
    let generous = (region.committed + region.committed.max(MINIMUM_GROWTH))
        .div_ceil(page)
        .saturating_mul(page)
        .min(region.size);
    let target = needed.max(generous);
    let from = region.start + region.committed;
    region.grew = true;
    region.committed = if reservation.commit(from..region.start + target).is_ok() {
        target
    } else if reservation.commit(from..region.start + needed).is_ok() {
        needed
    } else {
        crate::heap::out_of_memory(needed - region.committed)
    };
    true
}

/// Decommits `region` above `end` bytes from its start, the end its
/// shrink keeps, if there is one, and answers how many bytes that was
/// (`Cells::shrink`).
fn shrink_region(reservation: &mut Reservation, region: &mut Region, end: Option<usize>) -> usize {
    let Some(end) = end else {
        return 0;
    };
    let from = region.committed;
    region.committed = end;
    // The region's start is a whole number of pages into the reservation.
    match reservation.decommit(region.start + end..region.start + from) {
        Ok(()) => from - end,
        // Counted uncommitted, the next write commits them again.
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::inline_cache::{InlineCaches, Target};
    use crate::mixin::{AccessorKind, DispatchId};

    /// A site's cell is at the cell table's base plus its index, so its
    /// address holds while the site table -- a `Vec` that moves -- grows
    /// past several of the cells' commit steps, and the cell still reads
    /// what the fill wrote.
    #[test]
    fn a_site_cell_is_at_a_fixed_address_while_the_table_grows() {
        let mut caches = InlineCaches::new();
        let jit = crate::jit::JitState::new();
        let index = caches.fresh_range(1).index();
        let address = caches.cells.site_address(index);
        let guard = DispatchId::from_counter(DispatchId::FIRST_MINTED);
        let target = Target::Slot {
            field: 0,
            kind: AccessorKind::Getter,
            chain: crate::interpreter::resolve::Chain::Public,
            level: crate::heap::ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let written = Cell {
            guard: u64::from(guard.bits()),
            entry: crate::jit::cell_entry_for(&jit, guard, &target),
            level: 0,
            chain_start: ChainStart::ReceiverClass as u64,
        };
        caches.advance(index, guard, target, false, written, &jit);
        let grown = MINIMUM_GROWTH / CELL_BYTES * 8;
        let base = caches.fresh_range(u32::try_from(grown).expect("a small range"));
        assert_eq!(caches.cells.site_address(index), address);
        assert_eq!(caches.cells.site(index), written);
        let last = base.index() + grown - 1;
        assert_eq!(caches.cells.site(last), Cell::VACANT);
        assert_eq!(
            caches.cells.site_address(last),
            address + (last - index) * CELL_BYTES
        );
    }

    /// The four tables lie where machine code computes them from the
    /// reservation: the global mirror at its base, the site cells after
    /// it, a block's four cells after the sites', the initializer region
    /// after the blocks', and every region inside the 1 GiB and 64 MiB.
    #[test]
    fn the_cells_lie_where_machine_code_computes_them() {
        let mut cells = Cells::new();
        let base = cells.global_address();
        assert_eq!(cells.site_address(0), base + GLOBAL_REGION_BYTES);
        assert_eq!(
            cells.block_address(0),
            base + GLOBAL_REGION_BYTES + SITE_REGION_BYTES
        );
        assert_eq!(cells.block_address(1) - cells.block_address(0), BLOCK_BYTES);
        assert_eq!(
            cells.block_address(u32::try_from(MAXIMUM_BLOCKS).expect("a u32")),
            base + RESERVATION_BYTES - INITIALIZER_REGION_BYTES
        );
        let first = cells.take_room(1).expect("a room");
        assert_eq!(
            cells.site_address(0) + usize::try_from(Cells::room_offset(first)).expect("an offset"),
            cells.block_address(u32::try_from(MAXIMUM_BLOCKS).expect("a u32")),
            "the initializer region begins where the blocks' ends"
        );
        let mut cells = Cells::new();
        let base = cells.global_address();
        let whole = cells
            .take_room(INITIALIZER_REGION_WORDS)
            .expect("the whole region");
        assert_eq!(
            cells.site_address(0)
                + usize::try_from(Cells::room_offset(whole)).expect("an offset")
                + whole.words() * 8,
            base + RESERVATION_BYTES,
            "the initializer region ends the reservation"
        );
        assert_eq!(cells.take_room(1), None, "the region is taken whole");
        assert_eq!(
            cells.site_address(MAXIMUM_SITES),
            cells.block_address(0),
            "the sites' region ends where the blocks' begins"
        );
        assert_eq!(std::mem::size_of::<Cell>(), CELL_BYTES);
    }

    /// A room is a power of two words, at least eight, a freed one taken
    /// again first by a request of its size and none past the region.
    #[test]
    fn a_room_is_taken_by_its_size_and_freed_for_its_size() {
        let mut cells = Cells::new();
        let small = cells.take_room(6).expect("a room");
        assert_eq!(small.words(), 8);
        let larger = cells.take_room(41).expect("a room");
        assert_eq!(larger.words(), 64);
        cells.free_room(small);
        assert_eq!(cells.take_room(16).map(Room::words), Some(16));
        assert_eq!(cells.take_room(3), Some(small), "the freed room again");
        cells.write_room(larger, &[7; 41]);
        let words = cells.room(larger);
        assert_eq!(words[..41], [7; 41]);
        assert!(words[41..].iter().all(|word| *word == 0));
        assert_eq!(cells.take_room(INITIALIZER_REGION_WORDS + 1), None);
        cells.clear_rooms();
        assert_eq!(
            cells.take_room(1),
            Some(Room {
                offset: 0,
                class: SMALLEST_ROOM_CLASS
            }),
            "every room given back"
        );
    }

    /// A global row moves with its entry: the second way's key, read,
    /// is promoted to the first way, its row with it, and the row a third
    /// key's insert writes takes the first way while the displaced one
    /// moves to the second.
    #[test]
    fn a_global_row_moves_with_its_entry() {
        let mut caches = InlineCaches::new();
        caches.set_global_cache_size(2);
        let jit = crate::jit::JitState::new();
        let selector = crate::Symbol::NEW;
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        let slot = |field| Target::Slot {
            field,
            kind: AccessorKind::Getter,
            chain: crate::interpreter::resolve::Chain::Public,
            level: crate::heap::ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let rule = crate::interpreter::inline_cache::CacheRule::Public;
        for number in 0..2 {
            let target = slot(number);
            let cell =
                crate::interpreter::inline_cache::tests::public_cell(guard(number), &target, &jit);
            caches.global_insert(guard(number), selector, rule, target, cell);
        }
        let guard_word = |number: u32| u64::from(guard(number).bits());
        assert_eq!(caches.cells.global_row(0).guard, guard_word(1));
        assert_eq!(caches.cells.global_row(1).guard, guard_word(0));
        assert!(caches.global_get(guard(0), selector, rule).is_some());
        assert_eq!(caches.cells.global_row(0).guard, guard_word(0));
        assert_eq!(caches.cells.global_row(1).guard, guard_word(1));
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
        caches.invalidate();
        assert_eq!(caches.cells.global_row(0), GlobalRow::VACANT);
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
    }
}
