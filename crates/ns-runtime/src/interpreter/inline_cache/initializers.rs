//! The initializer cell: an initializer invocation's decision --
//! `InitializeInstance`, `InitializeSuperclass` or `InitializeAppliedLevel`
//! -- recorded in a feedback slot of its body's family, numbered among the
//! family's sends, keyed by the application of the class object the
//! decision starts at (`docs/design/dispatch.md`, "The initializer cell").
//!
//! A decision reads class objects: the one it starts at and those above
//! it up to the level it enters, with the levels that level's own `<:`
//! clauses added where they decided that it is entered or where its
//! full initializer's clause checks read them -- the whole chain for one
//! that passes to its top -- and the classes the `<:` clauses of a level
//! it checks named; `InitializeAppliedLevel`'s reads the start alone
//! (`DecisionReads`). The application chain above the start is fixed by
//! the start's application (`Mutator::apply_mixin` keys an application by
//! its mixin and its superclass's application), so two class objects of
//! one application differ, for the decision, only in what is per class
//! object: an applied clause, a named class, a superclass of another
//! application than the application's own -- or none -- and the primary
//! factory its metaclass gives it. A decision that read class objects of
//! `Regular` applications alone (`mixin::ApplicationRegularity`), whose
//! class objects differ in none of those, is recorded as the one compare
//! of the start's application word; any other also records what it read
//! of the class objects whose applications are not `Regular`, each by its
//! distance above the level before it, which every hit reads again: a
//! `Regular` application's class objects are alike, so that the level
//! above one is of its application's superclass application, and an
//! irregular level's superclass application is one of the words read
//! again. Machine code reads them inline from the record's walk, a copy
//! of any length in the cells' initializer region, as the interpreter and
//! the initializer leaf read the record.
//!
//! A site holds a record for each application its starts had, up to
//! `POLYMORPHIC_WIDTH` in the order first seen, compared in that order, as
//! a send's polymorphic block is; past that it is megamorphic, decided
//! afresh at every invocation and recording nothing, until its entry is
//! vacated.

use std::rc::Rc;

use super::cells::{self, Cell, Cells, Room, VACANT_GUARD};
use super::{CacheEntry, FeedbackBase, InlineCaches, POLYMORPHIC_WIDTH, Target};
use crate::bytecode::CompiledCode;
use crate::heap::Heap;
use crate::interpreter::instantiate::InitializerBody;
use crate::interpreter::{Mutator, Step, StepArguments};
use crate::jit::{self, JitState};
use crate::mixin::{DispatchId, Factory};
use crate::types::*;

/// One decision a site recorded, beside the site table at the site's
/// index (`InitializerSite`).
pub(crate) struct InitializerRecord {
    /// The instances id of the start's application: the entry's guard
    /// while the site holds this record alone.
    pub(crate) guard: DispatchId,
    /// The application word of the class object the decision started at
    /// (`Heap::class_application_word`), which a hit compares first and
    /// machine code's cell holds as its guard.
    pub(crate) application_word: u64,
    pub(crate) outcome: InitializerOutcome,
    /// What the decision read of every class object it read whose
    /// application is not `Regular`, in the chain's order; empty for a
    /// decision that read `Regular` applications alone.
    pub(crate) walked: Box<[WalkedLevel]>,
    /// The room machine code reads `walked` from (`walk_words`), for a
    /// record machine code may take that holds levels; `None` where the
    /// initializer region had no room left.
    pub(crate) walk: Option<Room>,
}

/// What an initializer entry records, at its site's index, and the
/// stamp its target carries (`Target::Initializer`): the records of the
/// applications its starts had, in the order first seen -- one for a
/// monomorphic site, up to `POLYMORPHIC_WIDTH` -- and for several the
/// room holding their cells, which the site's own cell names; or none,
/// for a megamorphic site.
pub(crate) struct InitializerSite {
    pub(crate) stamp: u32,
    pub(crate) records: Vec<InitializerRecord>,
    /// The cells of the records of a site that holds several, in their
    /// order, `POLYMORPHIC_WIDTH` of them; `None` for one, and where the
    /// initializer region had no room left.
    pub(crate) block: Option<Room>,
    /// Whether more applications than a block holds started here: the
    /// site records nothing more, and every invocation is decided.
    pub(crate) megamorphic: bool,
}

/// What a decision answered.
pub(crate) enum InitializerOutcome {
    /// The instance: the chain's levels run no code (`Step::Value`).
    Passes,
    /// `code`, the `body` of the level `steps` superclasses above the
    /// start, entered with the invocation's arguments or, `owned`, with
    /// none.
    Enters {
        steps: u32,
        body: InitializerBody,
        code: Rc<CompiledCode>,
        owned: bool,
        /// The family range `code` was entered with when the decision was
        /// recorded, which machine code's entry into it is compiled
        /// against; and whether the body takes the arguments the
        /// invocation places, so that machine code may call it.
        callee_base: FeedbackBase,
        machine_callable: bool,
        /// Whether every check of the run of `CheckAppliedClause` the body
        /// opens with passed (`Mutator::clauses_verified`), which the
        /// record's walk verifies again at every hit: the cell then tells
        /// the body's machine code to skip the run
        /// (`Heap::initializer_kind_word`).
        clauses_verified: bool,
    },
}

/// Which class objects of the chain from the start a decision reads, and
/// so which of them its record holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecisionReads {
    /// `InitializeInstance`'s and `InitializeSuperclass`'s
    /// (`Mutator::enter_or_pass`): each level from the start up to the one
    /// it enters, the first that runs code, whose own initializer it
    /// answers, and the levels a passed level's `<:` clauses added, which
    /// lie below that one; and, where the entered level's own facts would
    /// let it pass, the levels its own `<:` clauses added, up to the first
    /// that runs code, which decide that it is entered
    /// (`Mutator::levels_read_above_entered`); and, where it enters a full
    /// initializer that opens with `<:` clause checks, every level those
    /// checks read, which it verifies (`Mutator::clauses_verified`);
    /// nothing above those. A decision that passes to the chain's top
    /// reads the whole chain.
    ToEnteredLevel,
    /// `InitializeAppliedLevel`'s: the level the clause added, the start,
    /// which it enters or passes by its mixin alone.
    Start,
}

/// What a decision reads of one class object of an application that is
/// not `Regular`, as a hit reads it again: how far above the level walked
/// before it -- or the start -- it lies, then its applied-clause word, the
/// application word of the metaclass of the class a `<:` clause named
/// (`nil`'s word where none is named), its own metaclass's application
/// word, which decide their primary factories, and its superclass's
/// application word; and, read again only in Rust, the two primary
/// factories themselves. A metaclass's application word is
/// `VACANT_GUARD` for a class object whose header is no metaclass of its
/// own, which machine code never compares (`machine_hit`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct WalkedLevel {
    steps: u32,
    /// Packs the id of the declaration whose clause added the level, which
    /// a collection may free and mint again for another declaration
    /// without vacating this record. The record stays right: which
    /// declaration a clause is decides an initializer only where the
    /// declaration's own full initializer runs the clause's level -- a
    /// start of an application of the declaration's mixin, or of a
    /// body-less declaration's last level, whose metaclass, the one
    /// `Mutator::metaclass_mixin` makes of the declaration, the walk
    /// compares (`metaclass`) -- and such an application lives as long as
    /// the id does (`Heap::applied_mixin_ids`), its free vacating every
    /// record (`InlineCaches::forget_stale`); a start of any other class
    /// reaches the level from outside, its mixin's standalone body
    /// entered whichever declaration added it, and compares the word
    /// only.
    applied: u64,
    named_metaclass: u64,
    metaclass: u64,
    superclass_application: u64,
    factory: Option<Factory>,
    named_factory: Option<Option<Factory>>,
}

impl WalkedLevel {
    /// The level's words as its walk holds them, in the order machine code
    /// compares them (`MacroAssembler::compare_initializer_walk`).
    fn words(&self) -> [u64; cells::WALK_LEVEL_WORDS] {
        let mut words = [0; cells::WALK_LEVEL_WORDS];
        words[cells::WALK_STEPS] = u64::from(self.steps);
        words[cells::WALK_APPLIED] = self.applied;
        words[cells::WALK_NAMED_METACLASS] = self.named_metaclass;
        words[cells::WALK_METACLASS] = self.metaclass;
        words[cells::WALK_SUPERCLASS] = self.superclass_application;
        words
    }

    /// Whether machine code can compare the level: each class whose
    /// factory it decides has a metaclass of its own.
    fn machine_comparable(&self) -> bool {
        self.named_metaclass != VACANT_GUARD && self.metaclass != VACANT_GUARD
    }
}

/// The bit of an initializer cell's level word that says the record
/// answers the instance (`InitializerOutcome::Passes`), which machine code
/// stores without a call.
pub(crate) const LEVEL_PASSES: i32 = 1 << 30;
/// The bits of an initializer cell's level word that hold the entered
/// level's steps above the start. A chain is far shorter: the object
/// space's 64 GiB holds no 2^30 class objects of 14 words, and a record
/// whose steps would pass the mask is never made.
pub(crate) const LEVEL_STEPS_MASK: i32 = LEVEL_PASSES - 1;
/// Where an initializer cell's level word holds the offset of its room
/// from the site cells' start (`Cells::room_offset`) -- its record's walk,
/// or the cells of a site that holds several records -- 0 for none.
pub(crate) const LEVEL_ROOM_SHIFT: u8 = 32;
/// The chain-start word of the cell of a site that holds several records,
/// whose level word names their cells: a word no kind word is
/// (`Heap::initializer_kind_word`), which machine code tells such a cell
/// by.
pub(crate) const SEVERAL_RECORDS: u64 = u64::MAX;
/// The words of a site's room for several records: a cell each.
const BLOCK_WORDS: usize = POLYMORPHIC_WIDTH * cells::CELL_WORDS;

impl InitializerRecord {
    /// The level a hit enters and how far above the start it is.
    pub(crate) fn steps(&self) -> u32 {
        match self.outcome {
            InitializerOutcome::Passes => 0,
            InitializerOutcome::Enters { steps, .. } => steps,
        }
    }

    /// Whether the body the record enters may skip its run of
    /// `CheckAppliedClause` (`InitializerOutcome::Enters`).
    pub(crate) fn clauses_verified(&self) -> bool {
        matches!(
            self.outcome,
            InitializerOutcome::Enters {
                clauses_verified: true,
                ..
            }
        )
    }

    /// The body kind a hit hands machine code, `Full` for a record that
    /// enters none.
    pub(crate) fn body(&self) -> InitializerBody {
        match self.outcome {
            InitializerOutcome::Passes => InitializerBody::Full,
            InitializerOutcome::Enters { body, .. } => body,
        }
    }

    /// Whether machine code may take the record from its cell: the levels
    /// it reads again lie in its walk -- each comparable
    /// (`WalkedLevel::machine_comparable`), and a room taken for them --
    /// and it answers the instance or enters a body that takes the
    /// arguments the invocation placed.
    pub(crate) fn machine_hit(&self) -> bool {
        (self.walked.is_empty() || self.walk.is_some()) && self.machine_takes_outcome()
    }

    /// Whether machine code may take what the record answers: the instance,
    /// or a body that takes the arguments the invocation placed. A record
    /// whose outcome it may not take is never a hit there, and so takes no
    /// walk.
    fn machine_takes_outcome(&self) -> bool {
        match self.outcome {
            InitializerOutcome::Passes => true,
            InitializerOutcome::Enters {
                machine_callable, ..
            } => machine_callable,
        }
    }

    /// Whether machine code would read the record's walk: it holds levels,
    /// every one comparable, and machine code may take its outcome.
    fn wants_walk(&self) -> bool {
        !self.walked.is_empty()
            && self.machine_takes_outcome()
            && self.walked.iter().all(WalkedLevel::machine_comparable)
    }
}

/// The address machine code calls for `record` (`jit::cell_entry`): the
/// stub answering its receiver for a decision that runs no code, the
/// body's machine entry for one that enters a body machine code may call
/// and that has one compiled against the base it was recorded with, and 0
/// -- no call: the initializer leaf decides -- otherwise.
pub(crate) fn initializer_entry(state: &JitState, record: &InitializerRecord, noting: bool) -> u64 {
    if !record.machine_hit() {
        return 0;
    }
    match &record.outcome {
        InitializerOutcome::Passes => state.receiver_stub_address(),
        InitializerOutcome::Enters {
            code, callee_base, ..
        } => jit::initializer_entry_address(state, code, *callee_base, noting),
    }
}

/// The cell of `record`, raising the usage of the body it names only when
/// `noting` -- the verification of the cells reads it without
/// (`InlineCaches::verify_cells`): the start's application word as its
/// guard where machine code may take it, `VACANT_GUARD` otherwise; its
/// entry (`initializer_entry`); its level word (`level_word`); and the
/// kind word machine code hands the callee (`Heap::initializer_kind_word`).
pub(crate) fn initializer_cell_noting(
    state: &JitState,
    record: &InitializerRecord,
    noting: bool,
) -> Cell {
    Cell {
        guard: if record.machine_hit() {
            record.application_word
        } else {
            VACANT_GUARD
        },
        entry: initializer_entry(state, record, noting),
        level: level_word(record),
        chain_start: crate::heap::Heap::initializer_kind_word(
            record.body(),
            record.clauses_verified(),
        ),
    }
}

/// An initializer cell's level word: the entered level's steps above the
/// start, `LEVEL_PASSES` for a record that answers the instance, and its
/// walk's offset from the site cells' start.
fn level_word(record: &InitializerRecord) -> u64 {
    let passes = match record.outcome {
        InitializerOutcome::Passes => u64::from(LEVEL_PASSES.cast_unsigned()),
        InitializerOutcome::Enters { .. } => 0,
    };
    let walk = record
        .walk
        .map_or(0, |walk| Cells::room_offset(walk) << LEVEL_ROOM_SHIFT);
    u64::from(record.steps()) | passes | walk
}

/// The cells of `site`: its own, and for a site holding several records
/// the room their cells lie in with its words -- each record's cell in
/// their order, vacant past them. A megamorphic site's own cell is
/// vacant, and so is that of a site holding several without a room: the
/// initializer leaf decides there.
fn site_cells(
    state: &JitState,
    site: &InitializerSite,
    noting: bool,
) -> (Cell, Option<(Room, Vec<u64>)>) {
    match site.records.as_slice() {
        [] => (Cell::VACANT, None),
        [record] => (initializer_cell_noting(state, record, noting), None),
        records => {
            let Some(block) = site.block else {
                return (Cell::VACANT, None);
            };
            let mut words = Vec::with_capacity(BLOCK_WORDS);
            for slot in 0..POLYMORPHIC_WIDTH {
                let cell = records.get(slot).map_or(Cell::VACANT, |record| {
                    initializer_cell_noting(state, record, noting)
                });
                words.extend_from_slice(&cell.words());
            }
            let cell = Cell {
                guard: VACANT_GUARD,
                entry: 0,
                level: Cells::room_offset(block) << LEVEL_ROOM_SHIFT,
                chain_start: SEVERAL_RECORDS,
            };
            (cell, Some((block, words)))
        }
    }
}

/// The words of `record`'s walk: its levels', then `cells::WALK_END`.
fn walk_words(record: &InitializerRecord) -> Vec<u64> {
    let mut words: Vec<u64> = record.walked.iter().flat_map(WalkedLevel::words).collect();
    words.push(cells::WALK_END);
    words
}

/// Whether `room`'s words are `record`'s walk, zero past it.
fn walk_holds(room: &[u64], record: &InitializerRecord) -> bool {
    let words = walk_words(record);
    room.len() >= words.len()
        && room[..words.len()] == words[..]
        && room[words.len()..].iter().all(|word| *word == 0)
}

/// Whether `found` reads as `expected`, its entry word allowed to be 0
/// where `expected`'s names a body: compiled since the cell was written,
/// which the initializer leaf writes when it finds it
/// (`InlineCaches::refresh_initializer_cell`).
fn cell_alike(found: Cell, expected: Cell) -> bool {
    Cell {
        entry: expected.entry,
        ..found
    } == expected
        && (found.entry == expected.entry || found.entry == 0)
}

impl InlineCaches {
    /// Site `index`'s initializer records, whose target carries `stamp`;
    /// `None` for stale ones.
    fn initializer_site(&self, index: usize, stamp: u32) -> Option<&InitializerSite> {
        self.initializer_sites
            .get(index)?
            .as_ref()
            .filter(|site| site.stamp == stamp)
    }

    /// Site `index`'s initializer records when its entry is an
    /// initializer's.
    fn initializer_site_at(&self, index: usize) -> Option<&InitializerSite> {
        let Target::Initializer { stamp } = self.sites.get(index)?.target else {
            return None;
        };
        self.initializer_site(index, stamp)
    }

    /// Vacates every initializer entry with its cell: an application
    /// turned `Irregular`, so that a record of one compare may stand for
    /// one of its class objects no longer (`ApplicationRegularity`).
    pub(crate) fn vacate_initializer_cells(&mut self) {
        for (index, entry) in self.sites.iter_mut().enumerate() {
            if matches!(entry.target, Target::Initializer { .. }) {
                *entry = CacheEntry::vacant();
                self.cells.write_site(index, Cell::VACANT);
            }
        }
        self.clear_initializer_records();
    }

    /// How many records -- read or not -- hold `code` as the body they
    /// enter.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn initializer_records_holding(&self, code: &Rc<CompiledCode>) -> usize {
        self.initializer_sites
            .iter()
            .flatten()
            .flat_map(|site| &site.records)
            .filter(|record| {
                matches!(&record.outcome, InitializerOutcome::Enters { code: entered, .. }
                    if Rc::ptr_eq(entered, code))
            })
            .count()
    }

    /// Writes word `index` of every walk's first level with one bit
    /// changed, the records left as they are: what a class object whose
    /// word differs from its level's record reads to machine code.
    #[cfg(test)]
    pub(crate) fn disturb_walks(&mut self, index: usize) -> usize {
        let walks: Vec<Room> = self
            .initializer_sites
            .iter()
            .flatten()
            .flat_map(|site| &site.records)
            .filter_map(|record| record.walk)
            .collect();
        for walk in &walks {
            let mut words = self.cells.room(*walk);
            words[index] ^= 1 << 8;
            self.cells.write_room(*walk, &words);
        }
        walks.len()
    }

    /// Changes the first walked level of the first record of every site
    /// that holds several, in the record alone -- the cells left as they
    /// are -- so that the interpreter's hit misses on it: what a class
    /// object of the record's application whose word differs reads to the
    /// interpreter. Answers how many records it changed.
    #[cfg(test)]
    pub(crate) fn disturb_first_records(&mut self) -> usize {
        let mut disturbed = 0;
        for site in self.initializer_sites.iter_mut().flatten() {
            if site.records.len() < 2 {
                continue;
            }
            if let Some(level) = site
                .records
                .first_mut()
                .and_then(|record| record.walked.first_mut())
            {
                level.applied ^= 1 << 8;
                disturbed += 1;
            }
        }
        disturbed
    }

    /// Whether every room a record or a site holds is held once and is on
    /// no free list (`Cells::rooms_held_once`).
    #[cfg(test)]
    pub(crate) fn initializer_rooms_held_once(&self) -> bool {
        let held: Vec<Room> = self
            .initializer_sites
            .iter()
            .flatten()
            .flat_map(|site| {
                site.records
                    .iter()
                    .filter_map(|record| record.walk)
                    .chain(site.block)
            })
            .collect();
        self.cells.rooms_held_once(&held)
    }

    /// The application words of each site's records, in the site's order.
    #[cfg(test)]
    pub(crate) fn initializer_record_order(&self) -> Vec<Vec<u64>> {
        self.initializer_sites
            .iter()
            .flatten()
            .map(|site| {
                site.records
                    .iter()
                    .map(|record| record.application_word)
                    .collect()
            })
            .collect()
    }

    /// Each record's entered level's steps above its start -- `None` for
    /// one that passes -- and how many levels it reads again.
    #[cfg(test)]
    pub(crate) fn initializer_records_entering(&self) -> Vec<(Option<u32>, usize)> {
        self.initializer_sites
            .iter()
            .flatten()
            .flat_map(|site| &site.records)
            .map(|record| {
                let steps = match record.outcome {
                    InitializerOutcome::Enters { steps, .. } => Some(steps),
                    InitializerOutcome::Passes => None,
                };
                (steps, record.walked.len())
            })
            .collect()
    }

    /// How many records read levels again at a hit (`walked`).
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn initializer_records_walking(&self) -> usize {
        self.initializer_sites
            .iter()
            .flatten()
            .flat_map(|site| &site.records)
            .filter(|record| !record.walked.is_empty())
            .count()
    }

    /// The initializer sites that hold an entry: for each, how many levels
    /// each of its records reads again and whether machine code reads them
    /// from a walk, in the site's order, and whether it is megamorphic.
    #[cfg(test)]
    pub(crate) fn initializer_site_shapes(&self) -> Vec<(Vec<(usize, bool)>, bool)> {
        (0..self.sites.len())
            .filter_map(|index| self.initializer_site_at(index))
            .map(|site| {
                let walked = site
                    .records
                    .iter()
                    .map(|record| (record.walked.len(), record.walk.is_some()));
                (walked.collect(), site.megamorphic)
            })
            .collect()
    }

    /// Drops every record and frees every room: no entry names one any
    /// more.
    pub(crate) fn clear_initializer_records(&mut self) {
        self.initializer_sites.clear();
        self.cells.clear_rooms();
    }

    /// Drops site `index`'s records, if it holds any, and frees their
    /// rooms: its entry was vacated, so that neither the callees' code the
    /// records hold nor their rooms outlive it.
    pub(crate) fn drop_initializer_record(&mut self, index: usize) {
        if let Some(site) = self.initializer_sites.get_mut(index).and_then(Option::take) {
            for record in &site.records {
                if let Some(walk) = record.walk {
                    self.cells.free_room(walk);
                }
            }
            if let Some(block) = site.block {
                self.cells.free_room(block);
            }
        }
    }

    /// Drops the records of the sites from `end` on, as the site table is
    /// truncated to `end`.
    pub(crate) fn truncate_initializer_records(&mut self, end: usize) {
        while self.initializer_sites.len() > end {
            let index = self.initializer_sites.len() - 1;
            self.drop_initializer_record(index);
            self.initializer_sites.pop();
        }
    }

    /// Writes site `index`'s cells afresh from its records when it holds
    /// an initializer entry: the initializer leaf found a body compiled
    /// since, or a body was freed or abandoned.
    pub(crate) fn refresh_initializer_cell(&mut self, index: usize, state: &JitState) {
        if let Some(site) = self.initializer_site_at(index) {
            let (cell, block) = site_cells(state, site, true);
            if let Some((room, words)) = block {
                self.cells.write_room(room, &words);
            }
            self.cells.write_site(index, cell);
        }
    }

    /// The entry words of site `index`'s cells: its own or, for several
    /// records, theirs.
    fn initializer_entries(&self, index: usize) -> Vec<u64> {
        let Some(site) = self.initializer_site_at(index) else {
            return Vec::new();
        };
        match site.block {
            Some(block) if site.records.len() > 1 => self
                .cells
                .room(block)
                .as_chunks::<{ cells::CELL_WORDS }>()
                .0
                .iter()
                .map(|words| Cell::from_words(words).entry)
                .collect(),
            _ => vec![self.cells.site(index).entry],
        }
    }

    /// Whether a cell of initializer site `index` names an address `named`
    /// answers for (`refresh_cells_entering_any`).
    pub(crate) fn initializer_cells_name(&self, index: usize, named: &dyn Fn(u64) -> bool) -> bool {
        self.initializer_entries(index)
            .into_iter()
            .any(|entry| entry != 0 && named(entry))
    }

    /// Rewrites the entry address of every cell of initializer site
    /// `index` through `plan` (`remap_cell_entries`): a freed body's cell
    /// names no stub, so that the initializer leaf decides its invocation.
    pub(crate) fn remap_initializer_cells(
        &mut self,
        index: usize,
        plan: &crate::jit::zone::CompactionPlan,
    ) {
        let Some(site) = self.initializer_site_at(index) else {
            return;
        };
        match site.block {
            Some(block) if site.records.len() > 1 => {
                let mut words = self.cells.room(block);
                let mut changed = false;
                for cell in words.as_chunks_mut::<{ cells::CELL_WORDS }>().0 {
                    let entry = plan.remap_row(cell[1]);
                    changed |= entry != cell[1];
                    cell[1] = entry;
                }
                if changed {
                    self.cells.write_room(block, &words);
                }
            }
            _ => {
                let cell = self.cells.site(index);
                let entry = plan.remap_row(cell.entry);
                if entry != cell.entry {
                    self.cells.write_site(index, Cell { entry, ..cell });
                }
            }
        }
    }

    /// Checks initializer site `index`, whose entry is `entry` and whose
    /// own cell reads `found`, against its records: the entry's guard,
    /// every cell and every walk as the records write them
    /// (`verify_cells`), adding the entry word of each cell of its
    /// records' room to `entries`, which `verify_cells_visiting` hands its
    /// visitor.
    pub(crate) fn verify_initializer_site(
        &self,
        index: usize,
        entry: &CacheEntry,
        found: Cell,
        application_of: &dyn Fn(u64) -> Option<DispatchId>,
        jit: &JitState,
        entries: &mut Vec<u64>,
    ) -> Result<(), String> {
        let Target::Initializer { stamp } = entry.target else {
            return Ok(());
        };
        let Some(site) = self.initializer_site(index, stamp) else {
            return Err(format!(
                "site {index}: an initializer entry without its record"
            ));
        };
        let guard = match site.records.as_slice() {
            [record] => record.guard,
            _ => DispatchId::VACANT,
        };
        if entry.guard != guard
            || site.megamorphic != site.records.is_empty()
            || site.records.len() > POLYMORPHIC_WIDTH
            || (site.block.is_some() && site.records.len() < 2)
        {
            return Err(format!(
                "site {index}: the initializer entry is not its records'"
            ));
        }
        for record in &site.records {
            if application_of(record.application_word) != Some(record.guard) {
                return Err(format!(
                    "site {index}: an initializer record's guard is not its application's"
                ));
            }
            if let Some(walk) = record.walk
                && !walk_holds(&self.cells.room(walk), record)
            {
                return Err(format!(
                    "site {index}: an initializer record's walk is not its record's"
                ));
            }
        }
        let (expected, block) = site_cells(jit, site, false);
        let alike = match site.records.len() {
            1 => cell_alike(found, expected),
            _ => found == expected,
        };
        if !alike {
            return Err(format!(
                "site {index}: the initializer cell reads {found:?}, its entry's is {expected:?}"
            ));
        }
        if let Some((room, words)) = block {
            let read = self.cells.room(room);
            let expected_cells = words.as_chunks::<{ cells::CELL_WORDS }>().0;
            let read_cells = read.as_chunks::<{ cells::CELL_WORDS }>().0;
            for cell in read_cells {
                entries.push(Cell::from_words(cell).entry);
            }
            let cells_alike = read.len() >= words.len()
                && expected_cells
                    .iter()
                    .zip(read_cells)
                    .all(|(expected, read)| {
                        cell_alike(Cell::from_words(read), Cell::from_words(expected))
                    })
                && read[words.len()..].iter().all(|word| *word == 0);
            if !cells_alike {
                return Err(format!(
                    "site {index}: the cells of its initializer records read {read:?}, theirs are {words:?}"
                ));
            }
        }
        Ok(())
    }

    /// Fails where a site's records outlive its entry: they hold their
    /// callees' code and their rooms (`drop_initializer_record`).
    pub(crate) fn verify_initializer_records(&self) -> Result<(), String> {
        if self.initializer_sites.len() > self.sites.len() {
            return Err("an initializer record lies past the site table".to_owned());
        }
        for (index, site) in self.initializer_sites.iter().enumerate() {
            if let Some(site) = site
                && !matches!(
                    self.sites[index].target,
                    Target::Initializer { stamp } if stamp == site.stamp
                )
            {
                return Err(format!(
                    "site {index}: an initializer record outlived its entry"
                ));
            }
        }
        Ok(())
    }

    /// Whether site `index` is a megamorphic initializer site, which
    /// records nothing more.
    fn initializer_megamorphic(&self, index: usize) -> bool {
        self.initializer_site_at(index)
            .is_some_and(|site| site.megamorphic)
    }

    /// Takes a room for `record`'s walk and writes it there, where machine
    /// code would read one.
    fn take_walk(&mut self, record: &mut InitializerRecord) {
        if !record.wants_walk() {
            return;
        }
        let words = walk_words(record);
        record.walk = self.cells.take_room(words.len());
        if let Some(walk) = record.walk {
            self.cells.write_room(walk, &words);
        }
    }

    /// Records `record` at site `index`, as `advance` moves a send's site
    /// on: a vacant site -- or one holding anything but an initializer's
    /// records -- takes it alone; a site holding a record of its
    /// application replaces that one in its place; one holding fewer than
    /// `POLYMORPHIC_WIDTH` adds it after them, their cells in a room the
    /// site's own cell names; a full one turns megamorphic, dropping them
    /// all; a megamorphic one records nothing. The site's cells are
    /// written with its records.
    fn fill_initializer(&mut self, index: usize, mut record: InitializerRecord, state: &JitState) {
        let held = match self.sites.get(index).map(|entry| &entry.target) {
            Some(Target::Initializer { stamp }) => self.initializer_site(index, *stamp).is_some(),
            Some(_) => false,
            None => return,
        };
        let current = if held {
            self.initializer_sites[index].take()
        } else {
            self.drop_initializer_record(index);
            None
        };
        let site = match current {
            None => {
                self.take_walk(&mut record);
                let stamp = self.next_initializer_stamp;
                self.next_initializer_stamp = stamp.wrapping_add(1);
                InitializerSite {
                    stamp,
                    records: vec![record],
                    block: None,
                    megamorphic: false,
                }
            }
            Some(site) if site.megamorphic => site,
            Some(mut site) => {
                let same = site
                    .records
                    .iter()
                    .position(|held| held.application_word == record.application_word);
                if let Some(position) = same {
                    self.take_walk(&mut record);
                    let replaced = std::mem::replace(&mut site.records[position], record);
                    if let Some(walk) = replaced.walk {
                        self.cells.free_room(walk);
                    }
                } else if site.records.len() < POLYMORPHIC_WIDTH {
                    self.take_walk(&mut record);
                    site.records.push(record);
                    if site.block.is_none() {
                        site.block = self.cells.take_room(BLOCK_WORDS);
                    }
                } else {
                    for held in site.records.drain(..) {
                        if let Some(walk) = held.walk {
                            self.cells.free_room(walk);
                        }
                    }
                    if let Some(block) = site.block.take() {
                        self.cells.free_room(block);
                    }
                    site.megamorphic = true;
                }
                site
            }
        };
        let guard = match site.records.as_slice() {
            [record] => record.guard,
            _ => DispatchId::VACANT,
        };
        let (cell, block) = site_cells(state, &site, true);
        if let Some((room, words)) = block {
            self.cells.write_room(room, &words);
        }
        if self.initializer_sites.len() <= index {
            self.initializer_sites.resize_with(index + 1, || None);
        }
        self.sites[index] = CacheEntry {
            guard,
            target: Target::Initializer { stamp: site.stamp },
        };
        self.initializer_sites[index] = Some(site);
        self.cells.write_site(index, cell);
    }
}

impl<'gc> Mutator<'gc> {
    /// The step site `index` recorded for an invocation starting at
    /// `start` on `instance`, when it holds one recorded for `start`'s
    /// application and, for a record of irregular levels, every class
    /// object it read reads as it did.
    pub(crate) fn initializer_hit(
        &mut self,
        index: usize,
        start: ClassReference<'gc>,
        instance: Value<'gc>,
    ) -> Option<Step<'gc>> {
        if self.heap.irregular_pending() {
            self.vacate_for_irregular_applications();
            return None;
        }
        let site = self.caches.initializer_site_at(index)?;
        let application_word = self.heap.class_application_word(start)?;
        let record = site
            .records
            .iter()
            .find(|record| record.application_word == application_word)?;
        if !record.walked.is_empty() && !walks_alike(&self.heap, start, &record.walked) {
            return None;
        }
        let step = match &record.outcome {
            InitializerOutcome::Passes => Step::Value(instance),
            InitializerOutcome::Enters {
                steps,
                body,
                code,
                owned,
                ..
            } => Step::Initializer {
                receiver: instance,
                level: level_above(&self.heap, start, *steps)?,
                arguments: if *owned {
                    StepArguments::Owned(Vec::new())
                } else {
                    StepArguments::Send
                },
                body: *body,
                code: Rc::clone(code),
            },
        };
        self.caches.initializer_hits += 1;
        Some(step)
    }

    /// Records at site `index` what an invocation starting at `start` with
    /// `placed` arguments decided, `step`, having read what `reads` says:
    /// nothing for a decision the cell cannot stand for -- arguments it
    /// computed, a level it entered that is not above `start` -- nor at a
    /// megamorphic site.
    pub(crate) fn record_initializer(
        &mut self,
        index: usize,
        start: ClassReference<'gc>,
        step: &Step<'gc>,
        placed: u16,
        reads: DecisionReads,
    ) {
        self.caches.initializer_decisions += 1;
        if index >= self.caches.sites.len() || self.caches.initializer_megamorphic(index) {
            return;
        }
        let Some(application_word) = self.heap.class_application_word(start) else {
            return;
        };
        let entered = match step {
            Step::Value(_) => None,
            Step::Initializer { level, code, .. } => Some((*level, code)),
            _ => return,
        };
        // The class objects the decision read: from the start up to the
        // level it entered and the levels above that one its decision to
        // enter rather than pass read (`levels_read_above_entered`) and its
        // verification of the entered body's run of `CheckAppliedClause`
        // (`clause_checks_reach`) or, for one that passed, the chain's top
        // -- the start alone for an applied level's. No chain closes on
        // itself: the decoder refuses one (`DecodeError::SuperclassCycle`),
        // and so does an install's re-parenting.
        let mut irregular = Vec::new();
        let mut entered_steps = None;
        let mut last = None;
        let mut position = 0usize;
        let mut current = Some(start);
        while let Some(class) = current {
            if !self
                .heap
                .class_application(class)
                .is_some_and(|application| application.regularity.is_regular())
            {
                irregular.push((position, class));
            }
            if let Some((_, code)) = entered.filter(|(level, _)| class.same(*level))
                && entered_steps.is_none()
            {
                entered_steps = Some(position);
                let reach = self
                    .levels_read_above_entered(class)
                    .max(super::super::instantiate::clause_checks_reach(code));
                last = Some(position + reach);
            }
            if reads == DecisionReads::Start || last.is_some_and(|last| position >= last) {
                break;
            }
            current = self.heap.class_superclass(class);
            position += 1;
        }
        let outcome = match step {
            Step::Initializer {
                arguments,
                body,
                code,
                level,
                ..
            } => {
                let owned = match arguments {
                    StepArguments::Send => false,
                    StepArguments::Owned(values) if values.is_empty() => true,
                    _ => return,
                };
                let Some(steps) = entered_steps
                    .and_then(|steps| u32::try_from(steps).ok())
                    .filter(|steps| *steps <= LEVEL_STEPS_MASK.cast_unsigned())
                else {
                    return;
                };
                let taken = if owned { 0 } else { placed };
                InitializerOutcome::Enters {
                    steps,
                    body: *body,
                    code: Rc::clone(code),
                    owned,
                    callee_base: self.feedback_base_for(code),
                    machine_callable: taken == code.argument_count,
                    clauses_verified: reads == DecisionReads::ToEnteredLevel
                        && self.clauses_verified(*level, code),
                }
            }
            _ => InitializerOutcome::Passes,
        };
        let mut walked = Vec::with_capacity(irregular.len());
        let mut previous = 0;
        for (position, class) in irregular {
            let Ok(steps) = u32::try_from(position - previous) else {
                return;
            };
            walked.push(walked_level(&self.heap, class, steps));
            previous = position;
        }
        let guard = self.heap.class_dispatch_ids(start).instances;
        // A base minted for the callee above may have grown the table,
        // never moved it.
        let record = InitializerRecord {
            guard,
            application_word,
            outcome,
            walked: walked.into_boxed_slice(),
            walk: None,
        };
        self.caches.fill_initializer(index, record, &self.jit);
    }

    /// Vacates the initializer cells once an application turned
    /// `Irregular` (`Heap::take_irregular_pending`): what every place that
    /// makes or changes a class object runs after it.
    pub(crate) fn vacate_for_irregular_applications(&mut self) {
        if self.heap.take_irregular_pending() {
            self.caches.vacate_initializer_cells();
        }
    }

    /// Judges `class` against its application, as every class object made
    /// after the boot is (`Heap::judge_class_object`), and vacates the
    /// initializer cells if that made a `Regular` application `Irregular`.
    pub(crate) fn judge_class_object(&mut self, class: ClassReference<'gc>) {
        self.heap.judge_class_object(class);
        self.vacate_for_irregular_applications();
    }

    /// Turns judging on and judges every class object of the space: the
    /// end of the boot, once every class object has its metaclass, and of
    /// an image's decoding, whose class objects were made with judging off.
    pub(crate) fn judge_every_class_object(&mut self) {
        self.heap.set_judging_regularity(true);
        for class in self.heap.class_objects() {
            self.heap.judge_class_object(class);
        }
        self.vacate_for_irregular_applications();
    }
}

/// The class object `steps` superclasses above `class`, if the chain is
/// that long.
fn level_above<'gc>(
    heap: &Heap<'gc>,
    class: ClassReference<'gc>,
    steps: u32,
) -> Option<ClassReference<'gc>> {
    let mut level = class;
    for _ in 0..steps {
        level = heap.class_superclass(level)?;
    }
    Some(level)
}

/// The application word of `class`'s metaclass, which decides its primary
/// factory (`Heap::class_factory`); `VACANT_GUARD` for a class object whose
/// header is no metaclass of its own.
fn metaclass_word<'gc>(heap: &Heap<'gc>, class: ClassReference<'gc>) -> u64 {
    heap.class_metaclass(class)
        .map_or(VACANT_GUARD, |metaclass| {
            heap.class_application_word_or_vacant(metaclass)
        })
}

/// What a decision reads of `class`, `steps` above the level walked
/// before it (`WalkedLevel`).
fn walked_level<'gc>(heap: &Heap<'gc>, class: ClassReference<'gc>, steps: u32) -> WalkedLevel {
    let named = heap.class_named(class);
    WalkedLevel {
        steps,
        applied: heap.class_applied_clause_word(class),
        named_metaclass: named.map_or(crate::heap::nil_word(), |named| metaclass_word(heap, named)),
        metaclass: metaclass_word(heap, class),
        superclass_application: heap
            .class_superclass(class)
            .map_or(VACANT_GUARD, |superclass| {
                heap.class_application_word_or_vacant(superclass)
            }),
        factory: heap.class_factory(class),
        named_factory: named.map(|named| heap.class_factory(named)),
    }
}

/// Whether every level `walked` holds reads, in the chain from `start`, as
/// it did when recorded.
fn walks_alike<'gc>(heap: &Heap<'gc>, start: ClassReference<'gc>, walked: &[WalkedLevel]) -> bool {
    let mut class = start;
    for recorded in walked {
        let Some(level) = level_above(heap, class, recorded.steps) else {
            return false;
        };
        if walked_level(heap, level, recorded.steps) != *recorded {
            return false;
        }
        class = level;
    }
    true
}

#[cfg(test)]
mod tests {
    #[cfg(ns_jit)]
    use crate::interpreter::inline_cache::cells;
    use crate::interpreter::{HostResult, HostSignal, Interpreter};
    use crate::types::SourceOrigin;
    use crate::{Root, Symbol};
    use indoc::{formatdoc, indoc};
    use std::path::PathBuf;
    use std::rc::Rc;

    /// `Tagged`'s level, which its `<:` clause adds, shares its
    /// application with `Marker`'s class object, so that the cells of
    /// `make:`'s instantiations record it.
    const APPLIED: &str = indoc! {"
        class Applied = Object new () (
          class Marker withTag: aTag = Object new (| public tag = aTag. |) ()

          class Tagged label: aLabel = Object new <: Marker withTag: aLabel () ()

          public make: count = (
            | sum ::= 0. |
            Marker withTag: 0.
            1 to: count do: [:index | sum:: sum + (Tagged label: index) tag].
            ^sum
          )
        )
    "};

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    fn make(interpreter: &mut Interpreter, instance: &Root, count: i64) -> u64 {
        let before = interpreter.enter(|mutator| mutator.caches.initializer_hits);
        let argument = interpreter.stash(crate::heap::Value::small_integer(count));
        let answer = expect_ok(
            interpreter.send(instance, Symbol::intern("make:"), &[argument]),
            "make:",
        );
        let sum = interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer());
        assert_eq!(sum, Some(count * (count + 1) / 2));
        interpreter.enter(|mutator| mutator.caches.initializer_hits) - before
    }

    /// Each word machine code reads again of a walked level is compared:
    /// a walk whose word differs from what the class object holds misses,
    /// so that every invocation goes to the initializer leaf, which reads
    /// the record -- left as it was -- in Rust and takes it there.
    #[cfg(ns_jit)]
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_walked_word_that_differs_is_a_miss_in_machine_code() {
        if stressed() {
            // A stress mode vacates and fills the cells afresh, walks and
            // all, between the disturbance and the run.
            return;
        }
        for index in [
            cells::WALK_APPLIED,
            cells::WALK_NAMED_METACLASS,
            cells::WALK_METACLASS,
            cells::WALK_SUPERCLASS,
        ] {
            let module = ns_syntax::parse(APPLIED).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(APPLIED),
                SourceOrigin::File(PathBuf::from("applied.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap();
            // Machine code is what reads a walk, under `NS_NEXT_NO_JIT=1`
            // too.
            interpreter.set_jit_enabled(true);
            let class = interpreter.load_module(&resolved);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "an Applied");
            make(&mut interpreter, &instance, 2000);
            let warm = make(&mut interpreter, &instance, 1000);
            let disturbed = interpreter.enter(|mutator| mutator.caches.disturb_walks(index));
            assert!(disturbed > 0, "the cells hold walks");
            let cold = make(&mut interpreter, &instance, 1000);
            assert!(
                cold >= warm + 1000,
                "word {index}: {cold} invocations taken in Rust, {warm} before the walks changed"
            );
        }
    }

    /// Whether a stress mode is on, which vacates and fills the cells
    /// afresh at its safepoints, so that what a cell holds after a run is
    /// not what the run's last invocations left.
    fn stressed() -> bool {
        std::env::vars_os().any(|(name, value)| {
            name.to_string_lossy().starts_with("NS_NEXT_STRESS_")
                && !value.is_empty()
                && value != "0"
        })
    }

    /// An instance of the module `source` declares, in a fresh
    /// interpreter.
    fn loaded(source: &str) -> (Interpreter, Root) {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            SourceOrigin::File(PathBuf::from("test.ns")),
        )
        .expect("resolve");
        let mut interpreter = Interpreter::bootstrap();
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "the module");
        (interpreter, instance)
    }

    /// What `selector` sent to `instance` answers, a `SmallInteger`.
    fn answer(interpreter: &mut Interpreter, instance: &Root, selector: &str) -> i64 {
        let answer = expect_ok(
            interpreter.send(instance, Symbol::intern(selector), &[]),
            selector,
        );
        interpreter
            .enter(|mutator| mutator.fetch(&answer).as_small_integer())
            .expect("a SmallInteger")
    }

    /// The shapes of the initializer sites (`initializer_site_shapes`).
    fn shapes(interpreter: &mut Interpreter) -> Vec<(Vec<(usize, bool)>, bool)> {
        interpreter.enter(|mutator| mutator.caches.initializer_site_shapes())
    }

    /// A host that changes a class object in place through a public class
    /// setter turns its application `Irregular`, which machine code's
    /// inline compare of a record never reads: its entry vacates every
    /// initializer cell before it ends, so that no record of the chain as
    /// it was is taken again.
    // spec: vm.dispatch.invalidation-after-change
    #[test]
    fn a_hosts_class_setter_vacates_the_initializer_cells_by_the_end_of_its_entry() {
        let (mut interpreter, instance) = loaded(APPLIED);
        make(&mut interpreter, &instance, 20);
        if !stressed() {
            assert!(
                !shapes(&mut interpreter).is_empty(),
                "the run filled an initializer site"
            );
        }
        interpreter.enter(|mutator| {
            let crate::ValueKind::Object(object) = mutator.fetch(&instance).kind() else {
                panic!("the module's instance is an object");
            };
            let class = mutator.heap().object_class(object);
            let superclass = mutator
                .heap()
                .class_superclass(class)
                .expect("the module's class has a superclass");
            assert!(mutator.heap_mut().class_set_superclass(class, superclass));
            assert!(
                mutator.heap().irregular_pending(),
                "the setter turned the module's application irregular"
            );
        });
        assert!(!interpreter.enter(|mutator| mutator.heap().irregular_pending()));
        assert!(
            shapes(&mut interpreter).is_empty(),
            "the entry left an initializer entry"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
        make(&mut interpreter, &instance, 20);
    }

    /// Nine `<:` clauses over three declarations, each level adding a
    /// slot, so that every invocation of the chain enters the level it
    /// starts at or the one its clause names.
    const NINE_CLAUSES: &str = indoc! {"
        class NineClauses = Object new () (
          class A = Object new (| public a ::= 1. |) ()
          class M1 = Object new (| public m1 ::= 2. |) ()
          class M2 = Object new (| public m2 ::= 2. |) ()
          class M3 = Object new (| public m3 ::= 2. |) ()
          class M4 = Object new (| public m4 ::= 2. |) ()
          class M5 = Object new (| public m5 ::= 2. |) ()
          class M6 = Object new (| public m6 ::= 2. |) ()
          class M7 = Object new (| public m7 ::= 2. |) ()
          class M8 = Object new (| public m8 ::= 2. |) ()
          class M9 = Object new (| public m9 ::= 2. |) ()
          class X = A new <: M1 new <: M2 new <: M3 new (| public x ::= 3. |) ()
          class Y = X new <: M4 new <: M5 new <: M6 new (| public y ::= 3. |) ()
          class Z = Y new <: M7 new <: M8 new <: M9 new (| public z ::= 3. |) ()

          public run = (
            | sum ::= 0. |
            1 to: 20 do: [:index | sum:: sum + Z new z].
            ^sum
          )
        )
    "};

    /// A record holds the class objects its decision read and no more:
    /// up to the level it enters and that level's own clause levels, whose
    /// checks the decision verifies (`Mutator::clauses_verified`), so that
    /// `Z new`, entering `Z` itself, reads the three levels `Z`'s clauses
    /// added and none of the six above them, and an applied level's own
    /// part, entered at the level its clause added, reads that level alone.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_record_holds_the_levels_up_to_the_one_it_enters() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(NINE_CLAUSES);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 60);
        let records = interpreter.enter(|mutator| mutator.caches.initializer_records_entering());
        assert!(
            records.iter().all(|(_, walked)| *walked <= 3),
            "a record read levels above the entered level's clause levels: {records:?}"
        );
        assert!(
            records.contains(&(Some(0), 3)) && records.contains(&(Some(0), 1)),
            "the full initializers' records read their three clause levels, the applied levels' their own: {records:?}"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// A class over forty `<:` clauses no level of which runs code.
    fn forty_clauses() -> String {
        let mixins: String = (1..=40)
            .map(|number| format!("  class M{number} = Object new () ()\n"))
            .collect();
        let clauses: String = (1..=40)
            .map(|number| format!(" <: M{number} new"))
            .collect();
        formatdoc! {"
            class FortyClauses = Object new () (
            {mixins}  class X = Object new{clauses} () ()

              public run = (
                | count ::= 0. |
                1 to: 20 do: [:index | X new == nil ifFalse: [count:: count + 1]].
                ^count
              )
            )
        "}
    }

    /// A decision that passes the whole chain records every irregular
    /// level of it, however many: the forty a class's `<:` clauses add,
    /// in one walk machine code reads, no level count bounding it.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_pass_over_forty_clauses_reads_every_level_from_one_walk() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(&forty_clauses());
        assert_eq!(answer(&mut interpreter, &instance, "run"), 20);
        let shapes = shapes(&mut interpreter);
        assert!(
            shapes
                .iter()
                .any(|(records, _)| records.iter().any(|(walked, walk)| *walked >= 40 && *walk)),
            "no record walks the forty levels: {shapes:?}"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// A nested class whose superclass is its enclosing object's slot,
    /// over the first `width` of five bases taken in turn, `make` and
    /// `run` sending `N new b` from each.
    fn nested_over_bases(width: usize) -> String {
        formatdoc! {"
            class NestedOverBases = Object new (|
              bases = {{B1. B2. B3. B4. B5}}.
              outers = Array new: {width}.
            |) (
              public class B1 = Object new (| public b ::= 1. |) ()
              class B2 = Object new (| public b ::= 2. |) ()
              class B3 = Object new (| public b ::= 3. |) ()
              class B4 = Object new (| public b ::= 4. |) ()
              class B5 = Object new (| public b ::= 5. |) ()
              class Outer withBase: aBase = Object new (| public base = aBase. |) (
                class N = base new (| public n ::= 1. |) ()

                public make = (
                  ^N new b
                )
              )

              public run = (
                | sum ::= 0. |
                (outers at: 1) == nil ifTrue: [
                  1 to: {width} do: [:index | outers at: index put: (Outer withBase: (bases at: index))]].
                1 to: 20 do: [:index | sum:: sum + (outers at: (index rem: {width}) + 1) make].
                ^sum
              )
            )
        "}
    }

    /// The records of the sites that hold more than one, as `shapes`
    /// gives them.
    fn polymorphic(shapes: &[(Vec<(usize, bool)>, bool)]) -> Vec<usize> {
        shapes
            .iter()
            .filter(|(records, _)| records.len() > 1)
            .map(|(records, _)| records.len())
            .collect()
    }

    /// A site whose starts had two or three applications holds a record of
    /// each, in the order first seen, its cells in a room of their own, and
    /// a site of more than a block holds is megamorphic, recording
    /// nothing: the factory's `InitializeInstance`, whose start is `N`'s
    /// class object of each base, and `N`'s `InitializeSuperclass`, whose
    /// start is the base.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_site_holds_a_record_for_each_application_up_to_a_block() {
        if stressed() {
            return;
        }
        for width in [2, 3, 4] {
            let (mut interpreter, instance) = loaded(&nested_over_bases(width));
            answer(&mut interpreter, &instance, "run");
            let shapes = shapes(&mut interpreter);
            assert_eq!(
                polymorphic(&shapes),
                vec![width, width],
                "over {width} bases: {shapes:?}"
            );
            assert!(shapes.iter().all(|(_, megamorphic)| !megamorphic));
            assert_eq!(interpreter.verify_cells(), Ok(()));
        }
        let (mut interpreter, instance) = loaded(&nested_over_bases(5));
        answer(&mut interpreter, &instance, "run");
        let shapes = shapes(&mut interpreter);
        let megamorphic = shapes
            .iter()
            .filter(|(_, megamorphic)| *megamorphic)
            .count();
        assert_eq!(megamorphic, 2, "over five bases: {shapes:?}");
        assert!(
            shapes
                .iter()
                .all(|(records, megamorphic)| !megamorphic || records.is_empty()),
            "a megamorphic site records nothing: {shapes:?}"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// Installs `header` as the header of the class `instance` answers to
    /// `accessor`, panicking where the install is refused.
    fn install_header(
        interpreter: &mut Interpreter,
        instance: &Root,
        accessor: &str,
        header: &str,
    ) {
        let class = expect_ok(
            interpreter.send(instance, Symbol::intern(accessor), &[]),
            accessor,
        );
        let id = interpreter.enter(|mutator| {
            let class = mutator.fetch(&class).as_object().expect("a class object");
            let mixin = mutator
                .heap
                .class_application(class)
                .expect("the class has an application")
                .mixin
                .clone();
            mutator.heap.mixin_id(&mixin)
        });
        let edit = crate::interpreter::edit::Edit {
            header: Some(header.to_owned()),
            instance_side: Vec::new(),
            class_side: Vec::new(),
            new_name: None,
        };
        if let Err(diagnostic) = interpreter.enter(|mutator| mutator.install_one(id, &edit)) {
            panic!("the install was refused: {diagnostic}");
        }
    }

    /// A class whose `<:` clause names `M1`'s primary factory, `new`.
    const CLAUSE_CHANGED: &str = indoc! {"
        class ClauseChanged = Object new () (
          public class M1 = Object new (| public m1 ::= 2. |) ()
          class X = Object new <: M1 new (| public x ::= 3. |) ()

          public run = (
            | sum ::= 0. |
            1 to: 20 do: [:index | sum:: sum + X new x].
            ^sum
          )
        )
    "};

    /// A clause a change made wrong is still refused where the class is
    /// instantiated, in machine code too, after the cells verified its
    /// check at every invocation: an install that renames `M1`'s primary
    /// factory vacates them, the decision finds the check failing and
    /// records the clauses unverified, and `X`'s initializer runs its
    /// check, which raises §6.1's error.
    // spec: vm.dispatch.clause-checks-skipped-only-when-verified
    // spec: semantics.mixin.clause-order
    #[test]
    fn a_clause_made_wrong_after_its_check_was_verified_is_refused() {
        let (mut interpreter, instance) = loaded(CLAUSE_CHANGED);
        interpreter.set_jit_enabled(true);
        for _ in 0..20 {
            assert_eq!(answer(&mut interpreter, &instance, "run"), 60);
        }
        install_header(
            &mut interpreter,
            &instance,
            "M1",
            "public class M1 withValue: value = Object new (| public m1 ::= value. |) ",
        );
        for _ in 0..3 {
            match interpreter.send(&instance, Symbol::intern("run"), &[]) {
                Err(HostSignal::Error(error)) => assert!(
                    error
                        .message
                        .contains("a mixin application clause of class X sends #new"),
                    "{}",
                    error.message
                ),
                Ok(_) => panic!("a wrong clause was instantiated"),
                Err(HostSignal::Return) => panic!("a non-local return escaped"),
            }
        }
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// An install that changes one base's slot between two runs over two
    /// bases vacates every initializer site, the polymorphic ones with
    /// their records and rooms, so that the next run initializes the
    /// changed base's instances by its new initializer and fills the
    /// sites afresh, a record for each base again.
    // spec: vm.dispatch.invalidation-after-change
    #[test]
    fn an_install_vacates_a_site_of_several_records() {
        let (mut interpreter, instance) = loaded(&nested_over_bases(2));
        assert_eq!(answer(&mut interpreter, &instance, "run"), 30);
        install_header(
            &mut interpreter,
            &instance,
            "B1",
            "public class B1 = Object new (| public b ::= 10. |) ",
        );
        if !stressed() {
            assert!(
                shapes(&mut interpreter).is_empty(),
                "the install left an initializer entry"
            );
        }
        assert!(interpreter.enter(|mutator| mutator.caches.initializer_rooms_held_once()));
        assert_eq!(interpreter.verify_cells(), Ok(()));
        assert_eq!(answer(&mut interpreter, &instance, "run"), 120);
        assert_eq!(interpreter.verify_cells(), Ok(()));
        assert!(interpreter.enter(|mutator| mutator.caches.initializer_rooms_held_once()));
        if !stressed() {
            assert_eq!(polymorphic(&shapes(&mut interpreter)), vec![2, 2]);
        }
    }

    /// A class with a level of its own without code over two `<:`
    /// clauses: `M2`'s level one above `X` has no code and `M1`'s two
    /// above has a slot, whose read decides that `X` is entered rather
    /// than passed.
    const ENTERED_FOR_ITS_CLAUSE: &str = indoc! {"
        class EnteredForItsClause = Object new () (
          class M1 = Object new (| public m1 ::= 2. |) ()
          class M2 = Object new () ()
          class X = Object new <: M1 new <: M2 new () ()

          public run = (
            | sum ::= 0. |
            1 to: 20 do: [:index | sum:: sum + X new m1].
            ^sum
          )
        )
    "};

    /// A record of a decision that entered a level holds that level's own
    /// clause levels its decision read to enter rather than pass it, above
    /// the entered level: `X new` enters `X` at its start, having read the
    /// clause levels `M2`'s and `M1`'s clauses added, one and two above it,
    /// both of which a hit reads again.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_record_holds_the_clause_levels_that_decided_its_entry() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(ENTERED_FOR_ITS_CLAUSE);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 40);
        let records = interpreter.enter(|mutator| mutator.caches.initializer_records_entering());
        assert!(
            records.contains(&(Some(0), 2)),
            "no record entering at its start reads its clause level: {records:?}"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// A body-less declaration over two `<:` clauses: `X`'s class object is
    /// the level its last clause, `M2`'s, added, without code, and `M1`'s
    /// level one above has a slot, whose read decides that `X` is entered.
    const BODY_LESS_ENTERED_FOR_ITS_CLAUSE: &str = indoc! {"
        class BodyLessEnteredForItsClause = Object new () (
          class M1 = Object new (| public m1 ::= 2. |) ()
          class M2 = Object new () ()
          class X = Object new <: M1 new <: M2 new.

          public run = (
            | sum ::= 0. |
            1 to: 20 do: [:index | sum:: sum + X new m1].
            ^sum
          )
        )
    "};

    /// A record of a decision that entered a body-less declaration's class
    /// object, whose clause levels start at that level itself, holds the
    /// clause level above it that its decision read: `X new` enters `X`,
    /// `M2`'s level, at its start, and reads `M1`'s one above it again.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_body_less_record_holds_the_clause_level_above_it() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(BODY_LESS_ENTERED_FOR_ITS_CLAUSE);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 40);
        let records = interpreter.enter(|mutator| mutator.caches.initializer_records_entering());
        assert!(
            records.contains(&(Some(0), 2)),
            "no record entering at its start reads the clause level above it: {records:?}"
        );
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// A class without code over a code-free `<:` clause and a superclass
    /// with a slot: the decision passes `X` and its clause level and enters
    /// `A` two above the start, reading the clause level between.
    const PASSED_TO_A_SLOT: &str = indoc! {"
        class PassedToASlot = Object new () (
          class A = Object new (| public a ::= 1. |) ()
          class M1 = Object new () ()
          class X = A new <: M1 new () ()

          public run = (
            | sum ::= 0. |
            1 to: 50 do: [:index | sum:: sum + X new a].
            ^sum
          )
        )
    "};

    /// A record that passes irregular levels and enters a level above the
    /// start is taken inline, machine code reading its walk and walking its
    /// steps: after a warm-up nearly no invocation is taken in Rust.
    #[cfg(ns_jit)]
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_record_entered_above_its_walked_levels_is_taken_inline() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(PASSED_TO_A_SLOT);
        interpreter.set_jit_enabled(true);
        for _ in 0..20 {
            assert_eq!(answer(&mut interpreter, &instance, "run"), 50);
        }
        let records = interpreter.enter(|mutator| mutator.caches.initializer_records_entering());
        assert!(
            records.contains(&(Some(2), 1)),
            "no record enters two above its start over a walked level: {records:?}"
        );
        assert!(
            shapes(&mut interpreter)
                .iter()
                .any(|(records, _)| records.contains(&(1, true)))
        );
        let before = interpreter.enter(|mutator| mutator.caches.initializer_hits);
        let decisions_before = interpreter.enter(|mutator| mutator.caches.initializer_decisions);
        for _ in 0..20 {
            assert_eq!(answer(&mut interpreter, &instance, "run"), 50);
        }
        let taken = interpreter.enter(|mutator| mutator.caches.initializer_hits) - before;
        assert!(taken < 50, "{taken} of 1000 invocations taken in Rust");
        // A record both tiers missed would be decided at every invocation
        // and recorded again alike.
        let decisions =
            interpreter.enter(|mutator| mutator.caches.initializer_decisions) - decisions_before;
        assert!(decisions < 50, "{decisions} decisions in 1000 invocations");
        assert_eq!(interpreter.verify_cells(), Ok(()));
    }

    /// A nested class over the first `width` of two bases, each applied
    /// below a `<:` clause, so that its applied level's invocation starts
    /// at an irregular level of another application for each base.
    fn nested_over_clause_bases() -> String {
        indoc! {"
            class NestedOverClauseBases = Object new (|
              outers = {Outer withBase: B1. Outer withBase: B2}.
            |) (
              class M = Object new (| public m ::= 1. |) ()
              class B1 = Object new (| public b ::= 1. |) ()
              class B2 = Object new (| public b ::= 2. |) ()
              class Outer withBase: aBase = Object new (| public base = aBase. |) (
                class N = base new <: M new (| public n ::= 1. |) ()

                public make = (
                  ^N new b
                )
              )

              public run = (
                | sum ::= 0. |
                1 to: 20 do: [:index | sum:: sum + (outers at: (index rem: 2) + 1) make].
                ^sum
              )
            )
        "}
        .to_owned()
    }

    /// A record of a site of several whose walk no longer reads as its
    /// class objects is decided again and replaced in its place: the site
    /// keeps its records' order and count, the replaced record's walk is
    /// freed once and the new one taken, and the cells read as the
    /// records.
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_record_decided_again_is_replaced_in_its_place() {
        if stressed() {
            return;
        }
        let (mut interpreter, instance) = loaded(&nested_over_clause_bases());
        // The interpreter's hit compares the record, which the test
        // disturbs; machine code would compare the cells, which it leaves.
        interpreter.set_jit_enabled(false);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 30);
        let before = shapes(&mut interpreter);
        assert!(
            before
                .iter()
                .any(|(records, _)| records.len() == 2 && records.iter().all(|(_, walk)| *walk)),
            "no site holds two walking records: {before:?}"
        );
        let entering = interpreter.enter(|mutator| mutator.caches.initializer_records_entering());
        let order = interpreter.enter(|mutator| mutator.caches.initializer_record_order());
        let hits = interpreter.enter(|mutator| mutator.caches.initializer_hits);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 30);
        let per_run = interpreter.enter(|mutator| mutator.caches.initializer_hits) - hits;
        let disturbed = interpreter.enter(|mutator| mutator.caches.disturb_first_records());
        assert!(disturbed > 0);
        let hits = interpreter.enter(|mutator| mutator.caches.initializer_hits);
        assert_eq!(answer(&mut interpreter, &instance, "run"), 30);
        assert_eq!(shapes(&mut interpreter), before);
        assert_eq!(
            interpreter.enter(|mutator| mutator.caches.initializer_record_order()),
            order
        );
        assert_eq!(
            interpreter.enter(|mutator| mutator.caches.initializer_records_entering()),
            entering
        );
        assert!(interpreter.enter(|mutator| mutator.caches.initializer_rooms_held_once()));
        assert_eq!(interpreter.verify_cells(), Ok(()));
        // Every invocation hit but the one per disturbed record that
        // decided it again.
        let taken = interpreter.enter(|mutator| mutator.caches.initializer_hits) - hits;
        assert_eq!(
            taken + u64::try_from(disturbed).expect("a count"),
            per_run,
            "{taken} hits with {disturbed} records disturbed"
        );
    }
}
