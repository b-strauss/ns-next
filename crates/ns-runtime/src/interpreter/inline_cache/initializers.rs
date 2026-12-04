//! The initializer cell: an initializer invocation's decision --
//! `InitializeInstance`, `InitializeSuperclass` or `InitializeAppliedLevel`
//! -- recorded in a feedback slot of its body's family, numbered among the
//! family's sends, keyed by the application of the class object the
//! decision starts at (`docs/design/dispatch.md`, "The initializer cell").
//!
//! A decision reads class objects: the one it starts at and those above
//! it, and the classes the `<:` clauses of a level it checks named. The
//! application chain above the start is fixed by the start's application
//! (`Mutator::apply_mixin` keys an application by its mixin and its
//! superclass's application), so two class objects of one application
//! differ, for the decision, only in what is per class object: an applied
//! clause, a named class, a superclass of another application than the
//! application's own -- or none -- and the primary factory its metaclass
//! gives it. A decision that read class objects of `Regular` applications
//! alone (`mixin::ApplicationRegularity`), whose class objects differ in
//! none of those, is recorded as the one compare of the start's
//! application word; any other also records what it read of the class
//! objects of the chain whose applications are not `Regular`, each by its
//! distance above the level before it, which every hit reads again: a
//! `Regular` application's class objects are alike, so that the level
//! above one is of its application's superclass application, and an
//! irregular level's superclass application is one of the words read
//! again. Machine code reads them inline from the cell's walk, a copy in
//! the cells' reservation (`cells::WALK_LEVELS` levels at most), as the
//! interpreter and the initializer leaf read the record.

use std::rc::Rc;

use super::cells::{self, Cell, VACANT_GUARD};
use super::{CacheEntry, FeedbackBase, InlineCaches, Target};
use crate::bytecode::CompiledCode;
use crate::heap::Heap;
use crate::interpreter::instantiate::InitializerBody;
use crate::interpreter::{Mutator, Step, StepArguments};
use crate::jit::{self, JitState};
use crate::mixin::Factory;
use crate::types::*;

/// What an initializer cell records beside its guard, behind one
/// reference, so that a target stays the 16 bytes the caches were
/// measured at.
pub(crate) struct InitializerRecord {
    /// The stamp of the entry this is the record of (`Target::Initializer`).
    pub(crate) stamp: u32,
    /// The application word of the class object the decision started at
    /// (`Heap::class_application_word`), which a hit compares first and
    /// machine code's cell holds as its guard.
    pub(crate) application_word: u64,
    pub(crate) outcome: InitializerOutcome,
    /// What the decision read of every class object of the chain from the
    /// start whose application is not `Regular`, in the chain's order;
    /// empty for a decision that read `Regular` applications alone.
    pub(crate) walked: Box<[WalkedLevel]>,
    /// The walk machine code reads `walked` from (`Cells::walk`), for a
    /// record machine code may take that holds levels.
    pub(crate) walk: Option<u32>,
}

/// What a decision answered.
pub(crate) enum InitializerOutcome {
    /// The instance: the chain's levels run no code (`Step::Value`).
    Passes,
    /// `code`, the `body` of the level `steps` superclasses above the
    /// start, entered with the invocation's arguments or, `owned`, with
    /// none.
    Enters {
        steps: u16,
        body: InitializerBody,
        code: Rc<CompiledCode>,
        owned: bool,
        /// The family range `code` was entered with when the decision was
        /// recorded, which machine code's entry into it is compiled
        /// against; and whether the body takes the arguments the
        /// invocation places, so that machine code may call it.
        callee_base: FeedbackBase,
        machine_callable: bool,
    },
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
    steps: u16,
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

/// How many levels of applications that are not `Regular` machine code
/// reads again before it calls the initializer leaf: a whole chain's, to
/// `Top`, of a class whose superclass adds a level by a `<:` clause and
/// whose levels' applications are all shared -- `D = C <: M` walks D, the
/// level M adds, C, `Object` and `Top` -- with room to spare. A record of
/// more is taken by the leaf, which reads it again in Rust.
pub(crate) const INLINE_REREAD_LEVELS: usize = cells::WALK_LEVELS;

/// The bit of an initializer cell's level word that says the record
/// answers the instance (`InitializerOutcome::Passes`), which machine code
/// stores without a call.
pub(crate) const LEVEL_PASSES: i32 = 1 << 16;
/// Where an initializer cell's level word holds its walk's level count.
pub(crate) const LEVEL_WALKED_SHIFT: u8 = 24;
/// Where an initializer cell's level word holds its walk's offset from
/// the site cells' start (`Cells::walk_offset`).
pub(crate) const LEVEL_WALK_SHIFT: u8 = 32;
/// The bits of an initializer cell's level word that hold the entered
/// level's steps above the start.
pub(crate) const LEVEL_STEPS_MASK: i32 = 0xFFFF;
/// The bits of an initializer cell's level word that hold the walk's
/// level count, once shifted down.
pub(crate) const LEVEL_WALKED_MASK: u64 = 0xFF;

const _: () = assert!(cells::WALK_LEVELS as u64 <= LEVEL_WALKED_MASK);

/// The longest chain a record walks: a superclass chain is far shorter,
/// and a longer one -- only a crafted image could build one -- is decided
/// afresh at every invocation.
const WALK_LIMIT: usize = 4096;

impl InitializerRecord {
    /// The level a hit enters and how far above the start it is.
    pub(crate) fn steps(&self) -> u16 {
        match self.outcome {
            InitializerOutcome::Passes => 0,
            InitializerOutcome::Enters { steps, .. } => steps,
        }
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
    /// it reads again lie in its walk -- `INLINE_REREAD_LEVELS` at most,
    /// each comparable (`WalkedLevel::machine_comparable`) -- and it
    /// answers the instance or enters a body that takes the arguments the
    /// invocation placed.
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

/// The cell of an initializer entry whose record is `record`: the start's
/// application word as its guard where machine code may take it,
/// `VACANT_GUARD` otherwise; its entry (`initializer_entry`); the entered
/// level's steps above the start; and the kind word machine code hands the
/// callee (`Heap::initializer_kind_word`).
pub(crate) fn initializer_cell(state: &JitState, record: &InitializerRecord) -> Cell {
    initializer_cell_noting(state, record, true)
}

/// `initializer_cell`, raising the usage of the body it names only when
/// `noting`: the verification of the cells reads it without
/// (`InlineCaches::verify_cells`).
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
        chain_start: crate::heap::Heap::initializer_kind_word(record.body()),
    }
}

/// An initializer cell's level word: the entered level's steps above the
/// start, `LEVEL_PASSES` for a record that answers the instance, and its
/// walk's level count and offset from the site cells' start.
fn level_word(record: &InitializerRecord) -> u64 {
    let passes = match record.outcome {
        InitializerOutcome::Passes => u64::from(LEVEL_PASSES.cast_unsigned()),
        InitializerOutcome::Enters { .. } => 0,
    };
    let walk = record.walk.map_or(0, |walk| {
        (record.walked.len() as u64) << LEVEL_WALKED_SHIFT
            | cells::Cells::walk_offset(walk) << LEVEL_WALK_SHIFT
    });
    u64::from(record.steps()) | passes | walk
}

/// Whether `walk`'s words are `record`'s levels', zero past them.
pub(crate) fn walk_holds(walk: &[u64], record: &InitializerRecord) -> bool {
    let words: Vec<u64> = record.walked.iter().flat_map(WalkedLevel::words).collect();
    walk.len() >= words.len()
        && walk[..words.len()] == words[..]
        && walk[words.len()..].iter().all(|word| *word == 0)
}

impl InlineCaches {
    /// The record of site `index`'s initializer entry, whose target
    /// carries `stamp`; `None` for a stale one.
    pub(crate) fn initializer_record(
        &self,
        index: usize,
        stamp: u32,
    ) -> Option<&Rc<InitializerRecord>> {
        self.initializer_records
            .get(index)?
            .as_ref()
            .filter(|record| record.stamp == stamp)
    }

    /// The record of site `index`'s entry when it is an initializer's.
    fn initializer_record_at(&self, index: usize) -> Option<&Rc<InitializerRecord>> {
        let Target::Initializer { stamp } = self.sites.get(index)?.target else {
            return None;
        };
        self.initializer_record(index, stamp)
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
    #[cfg(test)]
    pub(crate) fn initializer_records_holding(&self, code: &Rc<CompiledCode>) -> usize {
        self.initializer_records
            .iter()
            .flatten()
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
        let walks: Vec<u32> = self
            .initializer_records
            .iter()
            .flatten()
            .filter_map(|record| record.walk)
            .collect();
        for walk in &walks {
            let mut words = self.cells.walk(*walk);
            words[index] ^= 1 << 8;
            self.cells.write_walk(*walk, &words);
        }
        walks.len()
    }

    /// How many records read levels again at a hit (`walked`).
    #[cfg(test)]
    pub(crate) fn initializer_records_walking(&self) -> usize {
        self.initializer_records
            .iter()
            .flatten()
            .filter(|record| !record.walked.is_empty())
            .count()
    }

    /// Drops every record and frees every walk: no entry names one any
    /// more.
    pub(crate) fn clear_initializer_records(&mut self) {
        self.initializer_records.clear();
        self.free_walks.clear();
        self.walks_taken = 0;
    }

    /// Drops site `index`'s record, if it holds one, and frees its walk:
    /// its entry was vacated, so that neither the callee's code the record
    /// holds nor its walk outlives it.
    pub(crate) fn drop_initializer_record(&mut self, index: usize) {
        if let Some(record) = self
            .initializer_records
            .get_mut(index)
            .and_then(Option::take)
            && let Some(walk) = record.walk
        {
            self.free_walks.push(walk);
        }
    }

    /// Drops the records of the sites from `end` on, as the site table is
    /// truncated to `end`.
    pub(crate) fn truncate_initializer_records(&mut self, end: usize) {
        while self.initializer_records.len() > end {
            let index = self.initializer_records.len() - 1;
            self.drop_initializer_record(index);
            self.initializer_records.pop();
        }
    }

    /// A walk for a record that holds levels: a freed one first; `None`
    /// once the region holds `MAXIMUM_WALKS`.
    fn take_walk(&mut self) -> Option<u32> {
        if let Some(walk) = self.free_walks.pop() {
            return Some(walk);
        }
        let walk = self.walks_taken;
        if walk as usize >= cells::MAXIMUM_WALKS {
            return None;
        }
        self.walks_taken += 1;
        Some(walk)
    }

    /// Writes site `index`'s cell afresh from its record when it holds an
    /// initializer entry: the initializer leaf found its body compiled
    /// since, or the body was freed or abandoned.
    pub(crate) fn refresh_initializer_cell(&mut self, index: usize, state: &JitState) {
        if let Some(record) = self.initializer_record_at(index) {
            let cell = initializer_cell(state, record);
            self.cells.write_site(index, cell);
        }
    }

    /// Fills site `index` with an initializer entry guarded by `guard`
    /// for `record`, and its cell.
    fn fill_initializer(
        &mut self,
        index: usize,
        guard: crate::mixin::DispatchId,
        mut record: InitializerRecord,
        state: &JitState,
    ) {
        let stamp = self.next_initializer_stamp;
        self.next_initializer_stamp = stamp.wrapping_add(1);
        record.stamp = stamp;
        self.drop_initializer_record(index);
        if !record.walked.is_empty()
            && record.machine_takes_outcome()
            && record.walked.len() <= INLINE_REREAD_LEVELS
            && record.walked.iter().all(WalkedLevel::machine_comparable)
        {
            record.walk = self.take_walk();
            if let Some(walk) = record.walk {
                let words: Vec<u64> = record.walked.iter().flat_map(WalkedLevel::words).collect();
                self.cells.write_walk(walk, &words);
            }
        }
        let cell = initializer_cell(state, &record);
        if self.initializer_records.len() <= index {
            self.initializer_records.resize(index + 1, None);
        }
        self.initializer_records[index] = Some(Rc::new(record));
        self.sites[index] = CacheEntry {
            guard,
            target: Target::Initializer { stamp },
        };
        self.cells.write_site(index, cell);
    }
}

impl<'gc> Mutator<'gc> {
    /// The step site `index` recorded for an invocation starting at
    /// `start` on `instance`, when it holds one recorded for `start`'s
    /// application and, for a record of an irregular chain, every class
    /// object of the chain from `start` reads as it did.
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
        let record = self.caches.initializer_record_at(index)?;
        if self.heap.class_application_word(start)? != record.application_word
            || (!record.walked.is_empty() && !walks_alike(&self.heap, start, &record.walked))
        {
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
    /// `placed` arguments decided, `step`: nothing for a decision the
    /// cell cannot stand for -- arguments it computed, a level it entered
    /// that is not above `start`, a chain past `WALK_LIMIT`.
    pub(crate) fn record_initializer(
        &mut self,
        index: usize,
        start: ClassReference<'gc>,
        step: &Step<'gc>,
        placed: u16,
    ) {
        if index >= self.caches.sites.len() {
            return;
        }
        let Some(application_word) = self.heap.class_application_word(start) else {
            return;
        };
        let mut chain = Vec::new();
        let mut irregular = Vec::new();
        let mut current = Some(start);
        while let Some(class) = current {
            if chain.len() == WALK_LIMIT {
                return;
            }
            if !self
                .heap
                .class_application(class)
                .is_some_and(|application| application.regularity.is_regular())
            {
                irregular.push(chain.len());
            }
            chain.push(class);
            current = self.heap.class_superclass(class);
        }
        let outcome = match step {
            Step::Value(_) => InitializerOutcome::Passes,
            Step::Initializer {
                level,
                arguments,
                body,
                code,
                ..
            } => {
                let owned = match arguments {
                    StepArguments::Send => false,
                    StepArguments::Owned(values) if values.is_empty() => true,
                    _ => return,
                };
                let Some(steps) = chain
                    .iter()
                    .position(|class| class.same(*level))
                    .and_then(|steps| u16::try_from(steps).ok())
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
                }
            }
            _ => return,
        };
        let mut walked = Vec::with_capacity(irregular.len());
        let mut previous = 0;
        for position in irregular {
            let Ok(steps) = u16::try_from(position - previous) else {
                return;
            };
            walked.push(walked_level(&self.heap, chain[position], steps));
            previous = position;
        }
        let guard = self.heap.class_dispatch_ids(start).instances;
        // A base minted for the callee above may have grown the table,
        // never moved it.
        let record = InitializerRecord {
            stamp: 0,
            application_word,
            outcome,
            walked: walked.into_boxed_slice(),
            walk: None,
        };
        self.caches
            .fill_initializer(index, guard, record, &self.jit);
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
    steps: u16,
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
fn walked_level<'gc>(heap: &Heap<'gc>, class: ClassReference<'gc>, steps: u16) -> WalkedLevel {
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
    use crate::interpreter::inline_cache::cells;
    use crate::interpreter::{HostResult, HostSignal, Interpreter};
    use crate::types::SourceOrigin;
    use crate::{Root, Symbol};
    use indoc::indoc;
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
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_walked_word_that_differs_is_a_miss_in_machine_code() {
        if std::env::vars_os().any(|(name, value)| {
            name.to_string_lossy().starts_with("NS_NEXT_STRESS_")
                && !value.is_empty()
                && value != "0"
        }) {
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
}
