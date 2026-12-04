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
//! application word; any other also records what it read of every class
//! object of the chain from the start, which every hit reads again.

use std::rc::Rc;

use super::cells::{Cell, VACANT_GUARD};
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
    /// start, the start first, for a decision that read a class object of
    /// an application that is not `Regular`; empty otherwise.
    pub(crate) walked: Box<[WalkedLevel]>,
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

/// What a decision reads of one class object beside its identity, as a
/// hit reads it again: its application and applied-clause words, its
/// primary factory, the primary factory of the class a `<:` clause named,
/// and its superclass's application word.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct WalkedLevel {
    application: u64,
    applied: u64,
    factory: Option<Factory>,
    named_factory: Option<Option<Factory>>,
    superclass_application: u64,
}

/// How many levels of a record of an irregular chain machine code reads
/// again before it calls the initializer leaf: none, so that only a record
/// of regular applications, one compare, is taken inline
/// (`jit::sends::initialize`). A record of an irregular chain stands for a
/// chain with a level a `<:` clause added or a body-less declaration's
/// class object, whose instantiations none of the measured programs runs
/// hot (`docs/design/dispatch.md`, "The initializer cell"); the leaf takes
/// it from the cell all the same, after reading the chain again in Rust,
/// without deciding.
pub(crate) const INLINE_REREAD_LEVELS: usize = 0;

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

    /// Whether machine code may take the record from its cell: it read
    /// `Regular` applications alone, so one compare of the start's
    /// application word stands for it, and it answers the instance or
    /// enters a body that takes the arguments the invocation placed.
    #[expect(
        clippy::absurd_extreme_comparisons,
        reason = "the bound is named where a record is judged for machine code; at 0 it admits records of regular applications alone"
    )]
    pub(crate) fn machine_hit(&self) -> bool {
        self.walked.len() <= INLINE_REREAD_LEVELS
            && match self.outcome {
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
        level: u64::from(record.steps()),
        chain_start: crate::heap::Heap::initializer_kind_word(record.body()),
    }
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
        self.initializer_records.clear();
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
        let mut regular = true;
        let mut current = Some(start);
        while let Some(class) = current {
            if chain.len() == WALK_LIMIT {
                return;
            }
            regular &= self
                .heap
                .class_application(class)
                .is_some_and(|application| application.regularity.is_regular());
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
        let walked = if regular {
            Box::default()
        } else {
            chain
                .iter()
                .map(|class| walked_level(&self.heap, *class))
                .collect()
        };
        let guard = self.heap.class_dispatch_ids(start).instances;
        // A base minted for the callee above may have grown the table,
        // never moved it.
        let record = InitializerRecord {
            stamp: 0,
            application_word,
            outcome,
            walked,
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

/// What a decision reads of `class` (`WalkedLevel`).
fn walked_level<'gc>(heap: &Heap<'gc>, class: ClassReference<'gc>) -> WalkedLevel {
    WalkedLevel {
        application: heap.class_application_word_or_vacant(class),
        applied: heap.class_applied_clause_word(class),
        factory: heap.class_factory(class),
        named_factory: heap
            .class_named(class)
            .map(|named| heap.class_factory(named)),
        superclass_application: heap
            .class_superclass(class)
            .map_or(VACANT_GUARD, |superclass| {
                heap.class_application_word_or_vacant(superclass)
            }),
    }
}

/// Whether the chain from `start` reads as `walked` recorded it, level by
/// level, to its end.
fn walks_alike<'gc>(heap: &Heap<'gc>, start: ClassReference<'gc>, walked: &[WalkedLevel]) -> bool {
    let mut current = Some(start);
    for recorded in walked {
        let Some(class) = current else {
            return false;
        };
        if walked_level(heap, class) != *recorded {
            return false;
        }
        current = heap.class_superclass(class);
    }
    current.is_none()
}
