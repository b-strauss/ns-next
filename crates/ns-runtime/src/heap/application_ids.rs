//! What machine code reads of each application, by application index, in
//! a reservation of its own (`docs/design/execution.md`, "Sends in machine
//! code", "Stage 4: closures, non-local return, allocation and the
//! barrier"): a row of sixty-four words, nine fixed words (`RowWord`) and
//! the primary display's thirty-two entries from word `DISPLAY_WORD` on.
//!
//! - The instances dispatch id. The megamorphic stub finds a `super` or
//!   private lexical send's key -- S's or N's application, which its cell
//!   compares as the class object's application word -- and a lexical
//!   send's rule payload, N's id, here, so that it files the send under
//!   the dispatch id the global cache is keyed by, as the interpreter
//!   does.
//! - The instance header: the header word of an ordinary instance, which
//!   `AllocateInstance`'s template writes, or 0 for an application whose
//!   instances it does not make (`Row::instance_header`).
//! - The own slot base (`MixinApplication::own_slot_base`), from which an
//!   own-slot instruction addresses the slots of the level its frame was
//!   entered at, as `Heap::activation_slot_base` does.
//! - The flags (`ROW_FLAG_VALUE_SLOTS`).
//! - The display (`MixinApplication::display`): its length, the
//!   application's own word, its superclass's, its jump pointer and that
//!   pointer's length, and the primary display itself, inline, its entry
//!   at depth `d` the word `DISPLAY_WORD + d`, every entry past the
//!   application's own depth 0 -- HotSpot's `_primary_supers` in the
//!   klass, which its `check_klass_subtype_fast_path` reads at the
//!   superclass's `_super_check_offset` (`docs/design/object-model.md`,
//!   "The display"). A compiled prologue decides whether a receiver has
//!   the level its frame is entered at, as `Heap::receiver_has_level`
//!   does, by one load of the receiver's row at the level's depth and a
//!   compare with the level's word: a 0, which no application word is,
//!   says a shallower application, or a vacant row, whose words are all
//!   0, so that machine code follows no word of one. Inline, the display
//!   costs every application its thirty-two words, 512 bytes a row
//!   committed where 128 were: a pointer to a display in the
//!   application's own allocation put a dependent load at a distance no
//!   layout fixed into every check, and a row's address alone now
//!   decides where every word the check reads lies.
//!
//! The table is a copy of what the application table records, written
//! wherever a row of it is: `Heap::register_application` writes the row
//! of the application it registers, `Heap::free_application` the zeros
//! of a row that holds none -- the id `NONE` -- and
//! `Heap::truncate_application_rows` takes the bound back. An
//! application's row never changes once it is registered, and which
//! application a class object names (`Heap::class_set_application`) is
//! the class object's application word, which machine code reads afresh,
//! so nothing else writes it.
//!
//! The bound, `MachineWord::ApplicationIdRows`, is the number of rows
//! recorded, so that machine code never reads past what is committed: an
//! index at or past it -- none a class object of this heap holds, unless
//! the table ran out of room -- is a miss, which the miss leaf decides.
//! A full collection gives the pages past the bound and a headroom back
//! once the truncation lowered it (`ApplicationIds::shrink`).
//!
//! Aliasing: machine code reaches the rows through the reservation's own
//! pointer (`Reservation::base_address`), while Rust writes them through
//! a slice each write borrows afresh and drops before it returns, as the
//! cells' (`interpreter/inline_cache/cells.rs`).

use ns_memory::Reservation;

use crate::mixin::{DispatchId, Display};

/// The words of a row, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RowWord {
    /// The instances dispatch id, zero-extended.
    DispatchId = 0,
    /// The instance header word, or 0 (`Row::instance_header`).
    InstanceHeader = 1,
    /// The own slot base, a plain number.
    SlotBase = 2,
    /// The flags (`ROW_FLAG_VALUE_SLOTS`).
    Flags = 3,
    /// The display's length, a plain number, or 0 for a vacant row.
    Length = 4,
    /// The application's own word, as a class object's application field
    /// holds it.
    OwnWord = 5,
    /// The superclass application's word, or 0.
    Parent = 6,
    /// The jump pointer's application word, or 0.
    Jump = 7,
    /// The length of the jump pointer's application, a plain number.
    JumpLength = 8,
}

/// The word of a row holding the primary display's entry at depth 0, the
/// entry at depth `d` lying `d` words past it: the start of the row's
/// third cache line, so that the fixed words and the display's first
/// sixteen entries never share one.
pub(crate) const DISPLAY_WORD: usize = 16;

#[cfg(ns_jit)]
impl RowWord {
    /// The word's displacement from its row's address.
    pub(crate) const fn displacement(self) -> i32 {
        self as i32 * 8
    }
}

/// The words of a row: the nine `RowWord`s, seven unused -- the last of
/// them, just before the display, read as the entry of a vacant level's
/// length 0, which must stay 0 -- the display's
/// `PRIMARY_DISPLAY` entries and sixteen unused, so that a row's offset
/// is a shift of its index.
const ROW_WORDS: usize = 64;

/// How far an application index is shifted to be its row's byte offset.
pub(crate) const ROW_SHIFT: u8 = 9;

/// The bytes of one row.
const ROW_BYTES: usize = ROW_WORDS * 8;

// `Row::words` writes the words in this order.
const _: () = assert!(
    1 << ROW_SHIFT == ROW_BYTES
        && RowWord::DispatchId as usize == 0
        && RowWord::InstanceHeader as usize == 1
        && RowWord::SlotBase as usize == 2
        && RowWord::Flags as usize == 3
        && RowWord::Length as usize == 4
        && (RowWord::JumpLength as usize) < DISPLAY_WORD
        && DISPLAY_WORD + crate::mixin::PRIMARY_DISPLAY <= ROW_WORDS
);

/// The flag of an application whose instances' slots take §3.1.1's
/// check of what a value's slot may hold (`instantiate::check_value_slot`):
/// the application inherits from `Value`
/// (`MixinApplication::inherits_value`).
pub(crate) const ROW_FLAG_VALUE_SLOTS: u64 = 1;

/// What a row records of an application -- or of none, the zeros.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    /// The instances dispatch id.
    pub(crate) dispatch_id: DispatchId,
    /// The header word an instance is born with
    /// (`MixinApplication::instance_header`), or 0 where
    /// `allocate_for_factory` makes no ordinary instance of the
    /// application's slot count by it: the application refuses
    /// instantiation, or its count needs an overflow word. What depends
    /// on the class object rather than the application -- a builtin's own
    /// way of making its instances, the value class refusal -- the
    /// template reads off the class object afresh at every instantiation.
    pub(crate) instance_header: u64,
    /// `MixinApplication::own_slot_base`.
    pub(crate) slot_base: usize,
    /// `MixinApplication::inherits_value`.
    pub(crate) value_slots: bool,
    /// `MixinApplication::display`.
    pub(crate) display: Display,
    /// The application's own word.
    pub(crate) own_word: u64,
    /// The superclass application's word, or 0.
    pub(crate) parent_word: u64,
    /// The jump pointer's application word, or 0.
    pub(crate) jump_word: u64,
}

impl Row {
    /// The row's words, in `RowWord` order.
    fn words(self) -> [u64; ROW_WORDS] {
        let fixed = [
            u64::from(self.dispatch_id.bits()),
            self.instance_header,
            self.slot_base as u64,
            if self.value_slots {
                ROW_FLAG_VALUE_SLOTS
            } else {
                0
            },
        ];
        let mut words = [0; ROW_WORDS];
        words[..4].copy_from_slice(&fixed);
        words[RowWord::Length as usize] = u64::from(self.display.length);
        words[RowWord::OwnWord as usize] = self.own_word;
        words[RowWord::Parent as usize] = self.parent_word;
        words[RowWord::Jump as usize] = self.jump_word;
        words[RowWord::JumpLength as usize] = u64::from(self.display.jump_length);
        // An entry past the application's own depth stays 0.
        let own = usize::try_from(self.display.length)
            .unwrap_or(usize::MAX)
            .min(crate::mixin::PRIMARY_DISPLAY);
        words[DISPLAY_WORD..DISPLAY_WORD + own].copy_from_slice(&self.display.primary[..own]);
        words
    }
}

/// The most rows the table records: room for 4,194,304 applications, 2
/// GiB of address space, committed as applications are registered, past
/// the ids the header word's 22-bit guard field can mint
/// (`DispatchId::LIMIT`), so that only applications without an id of
/// their own fall past it.
const CAPACITY_ROWS: usize = 1 << 22;

/// The bytes the table reserves.
pub(super) const RESERVATION_BYTES: usize = CAPACITY_ROWS * ROW_BYTES;

/// The least a growth commits.
const MINIMUM_GROWTH: usize = 64 << 10;

/// The table: a reservation of `CAPACITY_ROWS` rows, committed as it
/// grows, and how many rows are recorded.
pub(crate) struct ApplicationIds {
    reservation: Reservation,
    committed: usize,
    rows: usize,
    /// How far the next shrink goes (`shrink`).
    damping: super::limits::ShrinkDamping,
    /// Whether it committed more since the last shrink: demand, which
    /// keeps the next collection from shrinking it. Written in the cold
    /// growth path only.
    grew: bool,
}

impl ApplicationIds {
    /// Reserves the table, committing none of it. A refusal is running
    /// out of memory, as the object space's is.
    pub(crate) fn new(layout: &super::layout::Layout) -> ApplicationIds {
        let bytes = RESERVATION_BYTES;
        let reservation = layout
            .reserve(
                super::layout::Region::ApplicationIds,
                bytes,
                Reservation::reserve,
            )
            .unwrap_or_else(|_| super::out_of_memory(bytes));
        ApplicationIds {
            reservation,
            committed: 0,
            rows: 0,
            damping: super::limits::ShrinkDamping::default(),
            grew: false,
        }
    }

    /// The address of row 0, fixed for the reservation's life.
    pub(crate) fn address(&self) -> usize {
        self.reservation.base_address()
    }

    /// How many rows are recorded: the bound machine code compares an
    /// index with.
    pub(crate) fn rows(&self) -> usize {
        self.rows
    }

    /// How many rows are committed, recorded or not.
    pub(crate) fn committed_rows(&self) -> usize {
        self.committed / ROW_BYTES
    }

    /// Records `recorded` as row `row` of a table of `table_rows` rows, and
    /// the bound the table's length sets; a row past the capacity is not
    /// recorded, and the bound stays at the capacity.
    pub(crate) fn record(&mut self, row: usize, recorded: Row, table_rows: usize) {
        self.set_rows(table_rows);
        if row >= self.rows {
            return;
        }
        let offset = row * ROW_BYTES;
        if let Some(words) = self.reservation.words_mut(offset..offset + ROW_BYTES) {
            words.copy_from_slice(&recorded.words());
        }
    }

    /// Takes the bound to what a table of `table_rows` rows records,
    /// committing the rows it newly covers, which read as zeros -- the id
    /// `NONE` -- until a registration writes them.
    pub(crate) fn set_rows(&mut self, table_rows: usize) {
        let rows = table_rows.min(CAPACITY_ROWS);
        let end = rows * ROW_BYTES;
        if end > self.committed {
            self.grew = true;
            let page = Reservation::page_size();
            let needed = end.div_ceil(page) * page;
            let generous = (self.committed + self.committed.max(MINIMUM_GROWTH))
                .div_ceil(page)
                .saturating_mul(page)
                .min(CAPACITY_ROWS * ROW_BYTES);
            let target = needed.max(generous);
            let from = self.committed;
            self.committed = if self.reservation.commit(from..target).is_ok() {
                target
            } else if self.reservation.commit(from..needed).is_ok() {
                needed
            } else {
                super::out_of_memory(needed - self.committed)
            };
        }
        self.rows = rows;
    }

    /// Gives back the committed pages above the recorded rows and
    /// `shrink`'s headroom once more than its threshold lies above them
    /// (`limits::Shrink`), and answers how many bytes that was. Run after
    /// a full collection, once `Heap::truncate_application_rows` has taken
    /// the bound -- the rows recorded, which machine code compares an index
    /// with -- back to the application table's length: the bound lies at
    /// or below the high mark, so no page machine code reads goes.
    pub(crate) fn shrink(&mut self, shrink: super::limits::Shrink, damped: bool) -> usize {
        let Some(end) = shrink.keep(
            &mut self.damping,
            damped,
            std::mem::take(&mut self.grew),
            self.rows * ROW_BYTES,
            self.committed,
        ) else {
            return 0;
        };
        let from = self.committed;
        self.committed = end;
        match self.reservation.decommit(end..from) {
            Ok(()) => from - end,
            // Counted uncommitted, the next growth commits them again.
            Err(_) => 0,
        }
    }

    /// The words row `row` records; `None` past the bound.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn row_words(&self, row: usize) -> Option<[u64; ROW_WORDS]> {
        if row >= self.rows {
            return None;
        }
        let offset = row * ROW_BYTES;
        self.reservation
            .words(offset..offset + ROW_BYTES)
            .and_then(|words| <[u64; ROW_WORDS]>::try_from(words).ok())
    }

    /// The words `recorded` writes into a row, for a check of the table.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn expected_words(recorded: Row) -> [u64; ROW_WORDS] {
        recorded.words()
    }
}
