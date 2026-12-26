//! Each compiled body's literals' objects, one row per literal, in a
//! reservation of its own (`docs/design/memory.md`, "The literal table";
//! `r[bytecode.instruction.load-literal]`): a String, a Symbol, a
//! `LargeInteger` or a boxed `Float` a `LoadLiteral` loads is made at the
//! literal's first evaluation and kept in its row, which every later
//! evaluation reads -- the interpreter through `Heap::literal_object`'s
//! callers, machine code through the row's address, which its template
//! loads from the entry block's word and the row's offset
//! (`jit::baseline`).
//!
//! A body is given a range of rows the first time one of its literals is
//! made, or its machine code compiled (`Heap::literal_base`): one row per
//! entry of its literal table, then one per wide `LoadLiteral` of an
//! allocated literal (`EncodedBody::literal_row_count`). The range is keyed
//! by the body itself, never by its code id, which a full collection frees
//! while the body lives on in its mixin: the range lasts as long as the
//! body does, so that machine code that reads a row by an offset compiled
//! into it reads its own body's row for as long as the code can run. A full
//! collection frees the ranges of the bodies that died
//! (`free_dead_bodies`), whose rows no code can read any more: a body's
//! machine code is entered by nothing once the body died, every optimized
//! copy that inlined it keeps it alive through the code table while it
//! lives (`CopyDependencies`), and machine code that was unlinked holds its
//! own body until no frame stands in it (`JitState::reclaim`).
//!
//! The rows are roots: every row a full collection's marking reaches, a
//! move or a compaction rewrites, and a scavenge traces the rows that
//! may name a young object, recorded when they are filled (`young`), so
//! that no barrier is needed and a scavenge reads no other row. A row
//! holds a value's bits, 0 for a row not filled, which no value is: an
//! object's offset is never 0 and every immediate has a tag.
//!
//! The table is bounded as every table beside the space is: the rows in
//! use past their growth limit request a full collection, and a full
//! collection gives back the pages above the table's end and a headroom
//! (`shrink`). Past `CAPACITY_ROWS` no range is given, and the body's
//! literals are made afresh at every evaluation, as a checked evaluation
//! makes them (`interpreter::checked`).
//!
//! Aliasing: machine code reaches the rows through the reservation's own
//! pointer (`Reservation::base_address`), while Rust writes them through a
//! slice each access borrows afresh and drops before it returns, as the
//! machine entry table's.

use std::rc::{Rc, Weak};

use ns_memory::Reservation;

use super::FreeRanges;
use super::limits::{GrowthLimit, LITERAL_ROW_FLOOR, Shrink, ShrinkDamping};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;

/// The most rows the table holds: 16,777,216, 128 MiB of address space,
/// whose offsets a template's displacement holds in 31 bits.
pub(crate) const CAPACITY_ROWS: usize = 1 << 24;

/// The bytes of one row.
const ROW_BYTES: usize = 8;

/// The bytes the table reserves.
pub(super) const RESERVATION_BYTES: usize = CAPACITY_ROWS * ROW_BYTES;

/// The least a growth commits.
const MINIMUM_GROWTH: usize = 64 << 10;

/// Hands every heap's literal table an identity distinct in the process,
/// which a body's cache of its base is keyed by (`LiteralBaseCache`).
fn next_table_identity() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A body's first row in the table of the heap that last asked, with
/// that table's identity: a one-entry cache in front of the table's map,
/// read by every `LoadLiteral` the interpreter runs. A body's range lasts
/// as long as the body, so a cached base of the asking table is always
/// its own; a copy of a body is another body to the map, keyed by its
/// address, so a copy starts empty.
#[derive(Default)]
pub(crate) struct LiteralBaseCache(std::cell::Cell<Option<(u64, u32)>>);

impl Clone for LiteralBaseCache {
    fn clone(&self) -> LiteralBaseCache {
        LiteralBaseCache::default()
    }
}

impl std::fmt::Debug for LiteralBaseCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LiteralBaseCache")
    }
}

/// A body's range: held weakly, so that the table keeps no body alive and
/// the body's allocation, which keys the map, is never another body's
/// while the entry lives.
struct Range {
    code: Weak<CompiledCode>,
    base: u32,
    count: u32,
}

/// The table.
pub(crate) struct LiteralRows {
    reservation: Reservation,
    /// How many rows are committed.
    committed_rows: usize,
    /// One past the last row a range holds or held: the table's end, free
    /// ranges below it included.
    length: usize,
    /// The ranges below `length` no body holds.
    free: FreeRanges,
    /// Each body's range, by the body's address.
    ranges: IdentityMap<usize, Range>,
    /// The rows filled with a young object, which a scavenge traces: a
    /// row is filled once, so the list holds what the nursery made since
    /// the last scavenge that tenured it, and a scavenge keeps a row only
    /// while its object stays young.
    young: Vec<u32>,
    /// How many rows are filled.
    filled: usize,
    /// The rows in use's growth limit (`heap::limits`).
    limit: GrowthLimit,
    /// How far the next shrink goes (`shrink`).
    damping: ShrinkDamping,
    /// Whether it committed more since the last shrink.
    grew: bool,
    /// Distinct in the process (`LiteralBaseCache`).
    identity: u64,
    /// Whether a body without a range is refused one, as a full table
    /// refuses it: a test's way to the path of a body the table has no
    /// room for (`Interpreter::set_literal_rows_refused`).
    refused: bool,
}

impl LiteralRows {
    /// Reserves the table, committing none of it. A refusal is running out
    /// of memory, as the object space's is.
    pub(crate) fn new(layout: &super::layout::Layout) -> LiteralRows {
        let bytes = RESERVATION_BYTES;
        let reservation = layout
            .reserve(
                super::layout::Region::LiteralRows,
                bytes,
                Reservation::reserve,
            )
            .unwrap_or_else(|_| super::out_of_memory(bytes));
        LiteralRows {
            reservation,
            committed_rows: 0,
            length: 0,
            free: FreeRanges::default(),
            ranges: IdentityMap::default(),
            young: Vec::new(),
            filled: 0,
            limit: GrowthLimit::at_floor(LITERAL_ROW_FLOOR),
            damping: ShrinkDamping::default(),
            grew: false,
            identity: next_table_identity(),
            refused: false,
        }
    }

    /// The address of row 0, fixed for the reservation's life: what the
    /// entry block's word names (`jit::stubs::BlockWord::LiteralRows`).
    pub(crate) fn address(&self) -> u64 {
        self.reservation.base_address() as u64
    }

    /// `code`'s first row, when it has a range: the cache, then the map.
    #[inline]
    pub(crate) fn known_base(&self, code: &Rc<CompiledCode>) -> Option<u32> {
        if let Some((identity, base)) = code.literal_base_cache.0.get()
            && identity == self.identity
        {
            return Some(base);
        }
        let base = self.ranges.get(&(Rc::as_ptr(code) as usize))?.base;
        code.literal_base_cache.0.set(Some((self.identity, base)));
        Some(base)
    }

    /// `code`'s first row, its range given first when it has none:
    /// `None` for a body with no literal to load and when the table has
    /// no room. Answers too whether the rows in use reached their growth
    /// limit, which the heap turns into a request for a full collection.
    pub(crate) fn base(&mut self, code: &Rc<CompiledCode>) -> (Option<u32>, bool) {
        // A body without a literal to make, the most common, answers
        // before the cache and the map are read.
        let Ok(count) = u32::try_from(code.body().literal_row_count()) else {
            return (None, false);
        };
        if count == 0 {
            return (None, false);
        }
        if let Some(base) = self.known_base(code) {
            return (Some(base), false);
        }
        if self.refused {
            return (None, false);
        }
        let base = match self.free.take_first_fit(count) {
            Some(base) => base,
            None => {
                let end = self.length + count as usize;
                if end > CAPACITY_ROWS {
                    return (None, false);
                }
                if end > self.committed_rows {
                    self.commit_through(end - 1);
                }
                let base = u32::try_from(self.length).expect("the capacity fits a u32");
                self.length = end;
                base
            }
        };
        self.ranges.insert(
            Rc::as_ptr(code) as usize,
            Range {
                code: Rc::downgrade(code),
                base,
                count,
            },
        );
        code.literal_base_cache.0.set(Some((self.identity, base)));
        (Some(base), self.limit.reached(self.rows_in_use()))
    }

    /// Row `row`'s bits: 0 for a row not filled.
    #[inline]
    pub(crate) fn row(&self, row: u32) -> u64 {
        let offset = row as usize * ROW_BYTES;
        self.reservation
            .words(offset..offset + ROW_BYTES)
            .map_or(0, |word| word[0])
    }

    /// Fills row `row`, empty, with `bits`, a value's, recording it for the
    /// scavenge when the value is a young object.
    pub(crate) fn fill(&mut self, row: u32, bits: u64, young: bool) {
        let offset = row as usize * ROW_BYTES;
        if let Some(word) = self.reservation.words_mut(offset..offset + ROW_BYTES) {
            debug_assert_eq!(word[0], 0, "internal: a literal's row is filled once");
            word[0] = bits;
            self.filled += 1;
            if young {
                self.young.push(row);
            }
        }
    }

    /// Every row below the table's end, filled or not, as words a tracer
    /// rewrites: what a marking reaches and a move or a compaction
    /// forwards. A row not filled is the zero word, which names nothing.
    pub(crate) fn words_mut(&mut self) -> &mut [u64] {
        self.reservation
            .words_mut(0..self.length * ROW_BYTES)
            .unwrap_or_default()
    }

    /// The rows a scavenge traces, taken: the caller traces each and hands
    /// back those whose object is still young (`keep_young`).
    pub(crate) fn take_young(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.young)
    }

    /// Records `rows` as the rows naming a young object.
    pub(crate) fn keep_young(&mut self, rows: Vec<u32>) {
        self.young = rows;
    }

    /// The row's word as a tracer rewrites it, for the scavenge.
    pub(crate) fn word_mut(&mut self, row: u32) -> Option<&mut u64> {
        let offset = row as usize * ROW_BYTES;
        self.reservation
            .words_mut(offset..offset + ROW_BYTES)
            .map(|word| &mut word[0])
    }

    /// After a move or a compaction, which rewrote every row: the rows that
    /// name a young object, found afresh, since a compaction leaves none
    /// young and a move keeps a young object young.
    pub(crate) fn find_young(&mut self, is_young: impl Fn(u64) -> bool) {
        let words = self
            .reservation
            .words(0..self.length * ROW_BYTES)
            .unwrap_or_default();
        self.young = words
            .iter()
            .enumerate()
            .filter(|(_, bits)| is_young(**bits))
            .map(|(row, _)| u32::try_from(row).expect("the capacity fits a u32"))
            .collect();
    }

    /// Frees the range of every body that died, its rows emptied, and gives
    /// the table's free tail back to the end: run by a full collection
    /// after its marking, which kept the rows' objects for this
    /// collection, so that the next one reclaims those nothing else holds.
    /// No machine code reads a freed row: a dead body's code is entered by
    /// nothing, an optimized copy keeps every body it inlined alive, and
    /// machine code a frame may still stand in holds its own body.
    pub(crate) fn free_dead_bodies(&mut self) {
        let mut freed = Vec::new();
        self.ranges.retain(|_, range| {
            let alive = range.code.strong_count() > 0;
            if !alive {
                freed.push((range.base, range.count));
            }
            alive
        });
        for (base, count) in freed {
            let start = base as usize * ROW_BYTES;
            if let Some(words) = self
                .reservation
                .words_mut(start..start + count as usize * ROW_BYTES)
            {
                for word in words {
                    if *word != 0 {
                        self.filled -= 1;
                        *word = 0;
                    }
                }
            }
            self.free.free(base, count);
        }
        let mut end = u32::try_from(self.length).expect("the capacity fits a u32");
        while let Some((start, _)) = self.free.take_ending_at(end) {
            end = start;
        }
        self.length = end as usize;
        self.young.retain(|row| {
            let offset = *row as usize * ROW_BYTES;
            self.reservation
                .words(offset..offset + ROW_BYTES)
                .is_some_and(|word| word[0] != 0)
        });
    }

    /// Refuses every body without a range one from now on, as a full table
    /// does, or gives them again.
    pub(crate) fn set_refused(&mut self, refused: bool) {
        self.refused = refused;
    }

    /// After a collection: the rows in use's next limit.
    pub(crate) fn reset_limit(&mut self) {
        self.limit.reset(self.rows_in_use());
    }

    /// Sets the rows' floor and next limit (`Interpreter::set_table_floors`).
    pub(crate) fn set_floor(&mut self, floor: usize) {
        self.limit.set_floor(floor);
    }

    /// The rows a range holds: the table's end less its free ranges.
    pub(crate) fn rows_in_use(&self) -> usize {
        self.length - self.free.free_sites
    }

    /// How many rows are filled.
    pub(crate) fn filled(&self) -> usize {
        self.filled
    }

    /// How many bytes are committed.
    pub(crate) fn committed_bytes(&self) -> usize {
        self.committed_rows * ROW_BYTES
    }

    /// How many bodies hold a range.
    #[cfg(test)]
    pub(crate) fn bodies(&self) -> usize {
        self.ranges.len()
    }

    /// Gives back the committed pages above the table's end and `shrink`'s
    /// headroom once more than its threshold lies above them
    /// (`limits::Shrink`), and answers how many bytes that was. Every row
    /// past the end is empty: a freed range's rows are emptied as it is
    /// freed.
    pub(crate) fn shrink(&mut self, shrink: Shrink, damped: bool) -> usize {
        let committed = self.committed_bytes();
        let Some(end) = shrink.keep(
            &mut self.damping,
            damped,
            std::mem::take(&mut self.grew),
            self.length * ROW_BYTES,
            committed,
        ) else {
            return 0;
        };
        self.committed_rows = end / ROW_BYTES;
        match self.reservation.decommit(end..committed) {
            Ok(()) => committed - end,
            // Counted uncommitted, the next growth commits them again.
            Err(_) => 0,
        }
    }

    /// Commits the rows through `row`, and a generous margin past it, which
    /// read as empty until a row is filled.
    fn commit_through(&mut self, row: usize) {
        self.grew = true;
        let committed = self.committed_bytes();
        let page = Reservation::page_size();
        let needed = ((row + 1) * ROW_BYTES).div_ceil(page) * page;
        let generous = (committed + committed.max(MINIMUM_GROWTH))
            .div_ceil(page)
            .saturating_mul(page);
        let target = needed.max(generous).min(CAPACITY_ROWS * ROW_BYTES);
        let end = if self.reservation.commit(committed..target).is_ok() {
            target
        } else if self.reservation.commit(committed..needed).is_ok() {
            needed
        } else {
            super::out_of_memory(needed - committed)
        };
        self.committed_rows = end / ROW_BYTES;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::{CodeKind, HEADER_REGISTERS, Instruction, Literal};

    /// A body that loads `count` String literals and answers the last.
    fn body_of_strings(count: u16) -> Rc<CompiledCode> {
        let mut instructions: Vec<Instruction> = (0..count)
            .map(|index| Instruction::LoadLiteral {
                destination: HEADER_REGISTERS,
                literal: Literal::String(format!("text {index}")),
            })
            .collect();
        instructions.push(Instruction::Return {
            register: HEADER_REGISTERS,
        });
        Rc::new(CompiledCode::new(
            CodeKind::Method,
            instructions,
            0,
            HEADER_REGISTERS + 1,
            0,
            Vec::new(),
            ns_syntax::Span::new(0, 0),
        ))
    }

    /// A body's range lasts as long as the body: the next asking answers
    /// the same base, a body that died gives its rows back, emptied, at
    /// the next `free_dead_bodies`, and a living body keeps its own.
    // spec: bytecode.instruction.load-literal
    // spec: vm.heap.literal-rows-live-with-body
    #[test]
    fn a_body_that_died_gives_its_rows_back_emptied() {
        let mut rows = LiteralRows::new(&crate::heap::layout::Layout::apart());
        let first = body_of_strings(3);
        let second = body_of_strings(2);
        let (Some(first_base), false) = rows.base(&first) else {
            panic!("a range for the first body");
        };
        let (Some(second_base), false) = rows.base(&second) else {
            panic!("a range for the second body");
        };
        assert_eq!(
            rows.base(&first),
            (Some(first_base), false),
            "the same range"
        );
        assert_eq!(rows.rows_in_use(), 5);
        rows.fill(first_base, 0x10, false);
        rows.fill(first_base + 2, 0x20, true);
        rows.fill(second_base, 0x30, true);
        assert_eq!(rows.filled(), 3);
        drop(first);
        rows.free_dead_bodies();
        assert_eq!(rows.bodies(), 1);
        assert_eq!(rows.filled(), 1);
        assert_eq!(rows.row(first_base), 0, "a freed row is emptied");
        assert_eq!(rows.row(first_base + 2), 0, "a freed row is emptied");
        assert_eq!(rows.row(second_base), 0x30, "a living body keeps its row");
        assert_eq!(
            rows.take_young(),
            vec![second_base],
            "a freed row is no longer young"
        );
        // The freed range is the next body's, and the table's end stays.
        let third = body_of_strings(3);
        assert_eq!(rows.base(&third).0, Some(first_base));
        drop((second, third));
        rows.free_dead_bodies();
        assert_eq!(rows.rows_in_use(), 0, "the free tail goes back to the end");
        assert_eq!(rows.filled(), 0);
    }

    /// A body without a literal made once has no range: it would read no
    /// row.
    // spec: bytecode.instruction.load-literal
    #[test]
    fn a_body_without_a_literal_to_make_has_no_range() {
        let mut rows = LiteralRows::new(&crate::heap::layout::Layout::apart());
        let none = body_of_strings(0);
        assert_eq!(rows.base(&none), (None, false));
        assert_eq!(rows.bodies(), 0);
    }

    /// The rows in use past their floor say a full collection is due.
    #[test]
    fn rows_past_the_floor_request_a_collection() {
        let mut rows = LiteralRows::new(&crate::heap::layout::Layout::apart());
        rows.set_floor(4);
        let first = body_of_strings(3);
        assert!(!rows.base(&first).1);
        let second = body_of_strings(1);
        assert!(rows.base(&second).1);
    }
}
