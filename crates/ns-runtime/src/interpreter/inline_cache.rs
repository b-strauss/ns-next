//! Inline caches (`docs/design/dispatch.md`, "3b -- The caches"): the table of
//! every call site's entry, per heap, reached from an activation's
//! `feedback_base` -- V8's split of shared code and per-context feedback,
//! reached the way HotSpot's interpreter reaches `MethodData` -- with a
//! polymorphic block pool and a global cache behind every site.
//!
//! A cache records what `resolve` decided and never decides: a hit is `act`
//! on a `Resolved` rebuilt from an entry, so it can do nothing a miss would
//! not (`resolve.rs`).

pub(crate) mod cells;
pub(crate) mod initializers;
#[cfg(debug_assertions)]
mod verify;

pub(crate) use initializers::{DecisionReads, InitializerSite};

use super::Arguments;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::BuildHasher;
use std::ops::Range;
use std::rc::Rc;

use crate::Symbol;
use crate::builtins::primitive::Primitive;
use crate::bytecode::{CachedSend, CachedSendKind};
use crate::bytecode::{CallSite, CompiledCode, Instruction};
use crate::dispatch::{self, LexicalOrigin};
use crate::hash::IdentityMap;
use crate::heap::limits::{GrowthLimit, SITE_FLOOR};
use crate::heap::reclaim::{FreedIds, StaleIds};
use crate::heap::{ActivationReference, ApplicationIndex, FreeRanges, Heap};
use crate::interpreter::counting;
use crate::jit::{self, JitState};
use crate::mixin::{AccessorKind, DispatchId, Mixin, MixinMethod};
use crate::trace_events::SendOutcome;
use crate::trace_events::{
    MissOutcome, Pending, PendingKind, SiteState, TraceCategory, VacateCause,
};
use crate::types::*;
use crate::vm::RunMode;

use super::resolve::{Chain, Resolved};
use super::sends::{decide_lexical_send, decide_super_send};
use super::{Mutator, Signal, Step};
use cells::{CHAIN_START_BITS, Cell, Cells, ChainStart, GlobalRow, VACANT_GUARD};

/// Where an activation's code family starts in its heap's cache table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedbackBase(u32);

impl FeedbackBase {
    /// A closure decoded from an image, or a method step the uncached path
    /// decided: the range is found or assigned when the activation is pushed.
    pub const NOT_ASSIGNED: FeedbackBase = FeedbackBase(u32::MAX);

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }

    /// The number a closure object stores in its feedback-base word.
    pub(crate) fn raw(self) -> u32 {
        self.0
    }

    /// The base a closure object's feedback-base word names.
    pub(crate) fn from_raw(raw: u32) -> FeedbackBase {
        FeedbackBase(raw)
    }
}

/// A cache entry's target: a `Resolved` with its defining class replaced by
/// the number of superclass steps from the chain's start, so that it holds no
/// handle (`docs/design/dispatch.md`, "An entry"). `Vacant`, `Polymorphic`
/// and `Megamorphic` are site states, guarded by `DispatchId::VACANT`.
#[derive(Clone)]
pub(crate) enum Target {
    Vacant,
    Method {
        method: Rc<MixinMethod>,
        /// The method's family's range, so that a hit's push need not ask
        /// the map for it.
        feedback_base: FeedbackBase,
        level: u16,
        chain: Chain,
    },
    Slot {
        field: u32,
        kind: AccessorKind,
        chain: Chain,
        /// The application whose own slot `field` is.
        level: ApplicationIndex,
        /// For a private or super site, the guard of the receiver the entry
        /// was filled for when its chain contains `level`, and
        /// `DispatchId::NONE` otherwise (`record`): the one compare a hit's
        /// `Mutator::slot_level_holds` makes before its cold check.
        recorded_guard: DispatchId,
    },
    NestedClass {
        /// The declaration and the guard the entry recorded, behind one
        /// reference, so that a target stays the 16 bytes the caches were
        /// measured at.
        recorded: Rc<NestedClassRecord>,
        /// The absolute index of the hidden slot the declaration's class
        /// is cached in, in the layout of the application the entry's
        /// guard names (`record`); `nested::NO_CACHED_FIELD` where that
        /// application reserves none or the index passes `u32`.
        field: u32,
        level: u16,
        chain: Chain,
    },
    Primitive {
        primitive: Primitive,
        level: u16,
        chain: Chain,
    },
    /// §6.3's primary factory. It carries no level, unlike every other
    /// target: §6.3 instantiates the *receiver*, a class object, and the
    /// guard -- its metaclass's instances id -- already names the one
    /// application whose own method table held the entry -- and so the
    /// entry's body, `code`, which the fill records as `Method` records its
    /// method.
    Factory {
        code: Rc<crate::bytecode::CompiledCode>,
        chain: Chain,
    },
    /// The site's entries are `block` in the pool. `private` is the site's
    /// §5.9 decision, kept across the transition.
    Polymorphic {
        block: u32,
        private: bool,
    },
    Megamorphic {
        private: bool,
    },
    /// An initializer invocation's decision, at its initializer cell
    /// (`initializers`); its entry's guard is the instances id of the
    /// application of the class object the decision started at. The record
    /// lies beside the sites, at the site's index, and is the entry's only
    /// where it carries `stamp` (`InlineCaches::initializer_record`): a
    /// reference in the target would give every write of an entry the
    /// record's drop, which grew the run loop by about 450 instructions.
    Initializer {
        stamp: u32,
    },
}

/// What a nested-class entry records beside its slot, level and chain.
pub(crate) struct NestedClassRecord {
    pub(crate) mixin: Rc<Mixin>,
    /// For a private or `super` site, the dispatch id a receiver must
    /// have for the entry's field to be its own -- N's application's on a
    /// private chain, the running class's instances' on a `super` one --
    /// when the receiver the entry was filled for has it, and
    /// `DispatchId::NONE` otherwise (`record`): the one compare the
    /// guarded nested-class stub makes before it reads the slot.
    pub(crate) recorded_guard: DispatchId,
}

impl Target {
    /// Whether the site this target stands at is a private lexical site;
    /// `None` while the site is vacant and the decision not yet made.
    fn site_privacy(&self) -> Option<bool> {
        match self {
            Target::Vacant | Target::Initializer { .. } => None,
            Target::Polymorphic { private, .. } | Target::Megamorphic { private } => Some(*private),
            Target::Method { chain, .. }
            | Target::Slot { chain, .. }
            | Target::NestedClass { chain, .. }
            | Target::Primitive { chain, .. }
            | Target::Factory { chain, .. } => Some(*chain == Chain::Private),
        }
    }
}

#[derive(Clone)]
pub(crate) struct CacheEntry {
    pub(crate) guard: DispatchId,
    pub(crate) target: Target,
}

impl CacheEntry {
    /// Not a `const`: `Target` holds `Rc`s, which a constant cannot drop.
    fn vacant() -> CacheEntry {
        CacheEntry {
            guard: DispatchId::VACANT,
            target: Target::Vacant,
        }
    }

    fn vacant_block() -> [CacheEntry; POLYMORPHIC_WIDTH] {
        std::array::from_fn(|_| CacheEntry::vacant())
    }
}

/// The rule a global-cache key names: the same receiver id and selector
/// resolve differently under §5.5, §5.9 and §5.10. `Lexical` carries N's
/// application (its `instances` dispatch id) -- `DispatchId::NONE` where it
/// is not yet known -- so that the key does not need a separate component for
/// it: §5.9's private rule is a function of N and the selector alone, never
/// of `o`, so a `Lexical` entry recorded for one N is right to reuse only at
/// a site whose own N matches, and this is what lets a still-vacant lexical
/// site read the cache at all before it has resolved anything
/// (`docs/design/dispatch.md`, "3b -- The caches"). `LexicalPrivate` needs no
/// payload: its `guard` is already N's application alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CacheRule {
    Public,
    Lexical(DispatchId),
    LexicalPrivate,
    Super,
}

/// What one site has cached (`InlineCaches::entries_of`).
pub(crate) enum SiteEntries<'caches> {
    /// The site's one entry.
    Monomorphic(&'caches CacheEntry),
    /// The slots of the site's polymorphic block, in the order their
    /// receivers were first seen; a slot whose target is `Vacant` caches
    /// nothing.
    Polymorphic(&'caches [CacheEntry]),
    /// More receivers than a block holds: no entry records them.
    Megamorphic,
    /// Nothing cached.
    Vacant,
}

pub(crate) const POLYMORPHIC_WIDTH: usize = 4;
pub(crate) const GLOBAL_CACHE_ENTRIES: usize = 1024;

/// One bit per site of the table, indexed as `InlineCaches::sites` is and
/// sized with it: a bit past the table's length is always clear, so a
/// range the table grows into again starts with every bit clear.
#[derive(Default)]
struct SiteBits {
    words: Vec<u64>,
}

impl SiteBits {
    const WORD_BITS: usize = u64::BITS as usize;

    fn contains(&self, index: usize) -> bool {
        self.words
            .get(index / Self::WORD_BITS)
            .is_some_and(|word| word & (1 << (index % Self::WORD_BITS)) != 0)
    }

    /// Sets `index`'s bit, answering whether it was set before; an index
    /// past the words the table's length took sets nothing.
    fn insert(&mut self, index: usize) -> bool {
        let Some(word) = self.words.get_mut(index / Self::WORD_BITS) else {
            return false;
        };
        let bit = 1 << (index % Self::WORD_BITS);
        let before = *word & bit != 0;
        *word |= bit;
        before
    }

    fn remove(&mut self, index: usize) {
        if let Some(word) = self.words.get_mut(index / Self::WORD_BITS) {
            *word &= !(1 << (index % Self::WORD_BITS));
        }
    }

    fn clear(&mut self, range: Range<usize>) {
        for index in range {
            self.remove(index);
        }
    }

    /// Sizes the set for a table of `length` sites, every bit at or past
    /// `length` clear.
    fn resize(&mut self, length: usize) {
        let held = self.words.len() * Self::WORD_BITS;
        self.clear(length..held.max(length));
        self.words.resize(length.div_ceil(Self::WORD_BITS), 0);
    }

    /// Moves `source`'s bit to `destination`, clearing `source`: a slide's
    /// move of one site.
    fn move_bit(&mut self, source: usize, destination: usize) {
        let set = self.contains(source);
        self.remove(source);
        if set {
            self.insert(destination);
        } else {
            self.remove(destination);
        }
    }
}

pub(crate) struct InlineCaches {
    /// Every call site of every family that has run, `VACANT` until filled.
    sites: Vec<CacheEntry>,
    /// The sites an entry was ever written at (`advance`): the optimizing
    /// compiler's "never executed", read by `site_executed`. An
    /// invalidation or a scrub that vacates a site keeps its bit -- the
    /// send ran, and a speculation that it never runs would trap at once
    /// -- and only `forget_families`, which frees the range, clears it.
    /// Set on the slow path alone, so a hit pays nothing for it.
    executed: SiteBits,
    /// The sites a speculation resting on them has trapped at
    /// (`note_trap`), kept and cleared as `executed` is: a site that
    /// trapped is not speculated on again.
    trapped: SiteBits,
    /// The sites whose send a cold path saw take a case the inlined
    /// allocation of `Array new:` does not take (`note_decline`): a
    /// receiver other than the kernel's `Array`, or a size that is no
    /// `SmallInteger` from 0 to `MAX_INLINE_ARRAY_ELEMENTS`. Kept and
    /// cleared as `executed` is, and set only where the row's leaf decided
    /// the send, never by a full eden, which is no such case: the
    /// optimizing compiler expresses no `Node::NewArray` at a site whose
    /// bit is set, where it would trap on a case the program already took.
    declined: SiteBits,
    /// Polymorphic blocks, four entries each in the order first seen --
    /// V8's width, Strongtalk's shape.
    pool: Vec<[CacheEntry; POLYMORPHIC_WIDTH]>,
    /// Blocks a megamorphic transition or an invalidation gave back.
    free_blocks: Vec<u32>,
    /// Ranges of `sites` whose family died, served first by `fresh_range`.
    free_ranges: FreeRanges,
    global: GlobalCache,
    /// Every entry's machine-readable cell -- the sites', the blocks' and
    /// the global cache's -- in a reservation of its own (`cells.rs`),
    /// written wherever the entry is.
    cells: Cells,
    /// The last receiver guard a private or super slot accessor's cold
    /// check found to have a level, with that level
    /// (`Mutator::slot_level_holds`): a verification the check made, not a
    /// decision, so the next access by a receiver of that application to
    /// that level's slots passes with one compare wherever its site is.
    ///
    /// It rests on a guard naming one application whose chain does not
    /// change while the caches persist. So `DispatchId::NONE`, which names
    /// no one application -- every application once the ids run out
    /// (`Mutator::mint_dispatch_ids`), a class without one in a crafted
    /// image -- is never recorded nor answered; and whatever changes a
    /// class object's application or chain under an unchanged guard
    /// (`Heap::class_set_application` on a superclass changes every
    /// subclass's chain) must invalidate the caches after it, as road
    /// step 5b2a's atomic install does: after re-applying, itself when it
    /// migrates no instance, else through the bulk forward
    /// (`heap::forward_identity`), which vacates them.
    verified_slot_level: Option<(DispatchId, ApplicationIndex)>,
    /// Root body identity -> its family. A collection drops a family nothing
    /// runs any more (`forget_families`).
    families: IdentityMap<usize, Family>,
    /// The sites' growth limit (`heap::limits`): held here, beside the
    /// sites, since the caches have no heap to compare against.
    site_limit: GrowthLimit,
    /// Whether a new range grew `sites` to `site_limit` since the last
    /// collection (`wants_collection`).
    collection_wanted: bool,
    /// The range each closure an image decoded was given at its first
    /// activation (`fresh_loose_range`), start to size: no family's, so
    /// recorded here, that a full collection frees it as it frees a
    /// family's (`forget_families`) and the slide moves it while a closure
    /// or an activation still names it (`plan_slide`).
    loose_ranges: BTreeMap<u32, u32>,
    /// How many slides ran, and how many sites they moved
    /// (`CacheStatistics`).
    site_slides: u64,
    sites_moved: u64,
    /// How many initializer invocations the interpreter or the initializer
    /// leaf took from their cells without deciding (`CacheStatistics`).
    pub(crate) initializer_hits: u64,
    /// How many initializer invocations were decided afresh
    /// (`CacheStatistics`).
    pub(crate) initializer_decisions: u64,
    /// The records of each initializer entry, at its site's index, with
    /// the stamp its target carries; stale ones, at a site vacated or
    /// filled since, are never read (`initializers::InitializerSite`).
    initializer_sites: Vec<Option<InitializerSite>>,
    /// The stamp the next initializer entry carries.
    next_initializer_stamp: u32,
    /// Whether a full collection slides whenever any range is free, not
    /// only once a quarter of the table is: `COLLECT_HEAP`'s
    /// (`StressMode::CollectHeap`), so that its collections
    /// exercise every slide.
    #[cfg(debug_assertions)]
    eager_slides: bool,
}

/// A family that has run: its range and its root body, held so that the
/// body's address -- the key in `families` -- is never another body's
/// while the entry lives.
struct Family {
    base: FeedbackBase,
    code: Rc<CompiledCode>,
}

impl InlineCaches {
    /// `new_in` apart from any cage. For tests.
    #[cfg(test)]
    pub(crate) fn new() -> InlineCaches {
        InlineCaches::new_in(&crate::heap::layout::Layout::apart())
    }

    /// Empty caches whose cells lie in `layout`'s region of them.
    pub(crate) fn new_in(layout: &crate::heap::layout::Layout) -> InlineCaches {
        let mut cells = Cells::new_in(layout);
        cells.vacate_global_rows(0..GLOBAL_CACHE_ENTRIES);
        InlineCaches {
            sites: Vec::new(),
            executed: SiteBits::default(),
            trapped: SiteBits::default(),
            declined: SiteBits::default(),
            pool: Vec::new(),
            free_blocks: Vec::new(),
            free_ranges: FreeRanges::default(),
            global: GlobalCache::with_groups(GLOBAL_CACHE_ENTRIES / 2),
            cells,
            verified_slot_level: None,
            families: IdentityMap::default(),
            site_limit: GrowthLimit::at_floor(SITE_FLOOR),
            collection_wanted: false,
            loose_ranges: BTreeMap::new(),
            site_slides: 0,
            sites_moved: 0,
            initializer_hits: 0,
            initializer_decisions: 0,
            initializer_sites: Vec::new(),
            next_initializer_stamp: 0,
            #[cfg(debug_assertions)]
            eager_slides: false,
        }
    }

    /// `code`'s range, assigned the first time its family's root is
    /// activated, so that a family that never runs takes no room -- as V8
    /// allocates a feedback vector lazily. A body with no sends is given
    /// base 0 and no room: no site of it is ever indexed.
    ///
    /// A new range may grow the table past its limit; the caller asks
    /// `wants_collection` after it (`Mutator::feedback_base_for`).
    pub(crate) fn base_for(&mut self, code: &Rc<CompiledCode>) -> FeedbackBase {
        if let Some(base) = self.known_base(code) {
            return base;
        }
        let key = Rc::as_ptr(code) as usize;
        let base = self.fresh_range(code.family_size);
        self.families.insert(
            key,
            Family {
                base,
                code: Rc::clone(code),
            },
        );
        base
    }

    /// `code`'s range when its family already has one, or needs none:
    /// `base_for` without minting.
    #[inline]
    pub(crate) fn known_base(&self, code: &Rc<CompiledCode>) -> Option<FeedbackBase> {
        if code.family_size == 0 {
            return Some(FeedbackBase(0));
        }
        self.families
            .get(&(Rc::as_ptr(code) as usize))
            .map(|family| family.base)
    }

    /// Whether `site`, in the range at `feedback_base` of a family of
    /// `family_size`, has cached receivers and every one of them has the
    /// dispatch id `guard`: an entry of that guard alone, at the site or in
    /// its polymorphic block. A megamorphic site, whose receivers no entry
    /// records, answers false. The optimizing compiler reads it as the
    /// feedback of an integer fast path whose fallback the site is
    /// (`optimizing::snapshot::Snapshot::take`); it decides nothing a send
    /// runs.
    pub(crate) fn saw_only_receivers_of(
        &self,
        feedback_base: FeedbackBase,
        family_size: u32,
        site: CallSite,
        guard: DispatchId,
    ) -> bool {
        let Some(entry) =
            site_index(feedback_base, family_size, site).and_then(|index| self.sites.get(index))
        else {
            return false;
        };
        match entry.target {
            Target::Vacant | Target::Megamorphic { .. } => false,
            Target::Polymorphic { block, .. } => {
                // A block whose every slot named a freed id stays
                // polymorphic, vacant (`forget_freed`): it has cached
                // nothing, so it answers false as a vacant site does.
                self.pool.get(block as usize).is_some_and(|slots| {
                    let mut filled = slots
                        .iter()
                        .filter(|slot| !matches!(slot.target, Target::Vacant))
                        .peekable();
                    filled.peek().is_some() && filled.all(|slot| slot.guard == guard)
                })
            }
            _ => entry.guard == guard,
        }
    }

    /// What `site`, in the range at `feedback_base` of a family of
    /// `family_size`, has cached: its one entry, the four slots of its
    /// polymorphic block in the order their receivers were first seen --
    /// a slot a collection vacated among them (`forget_freed`) -- or
    /// neither, for a megamorphic site, whose receivers no entry records,
    /// and a vacant one, a site past the family or of a family the table
    /// had no room for included. The optimizing compiler reads it as the
    /// receivers a send saw and the callees they reached
    /// (`optimizing::tree`); it decides nothing a send runs.
    pub(crate) fn entries_of(
        &self,
        feedback_base: FeedbackBase,
        family_size: u32,
        site: CallSite,
    ) -> SiteEntries<'_> {
        let Some(entry) =
            site_index(feedback_base, family_size, site).and_then(|index| self.sites.get(index))
        else {
            return SiteEntries::Vacant;
        };
        match entry.target {
            Target::Vacant => SiteEntries::Vacant,
            Target::Megamorphic { .. } => SiteEntries::Megamorphic,
            Target::Polymorphic { block, .. } => self
                .pool
                .get(block as usize)
                .map_or(SiteEntries::Vacant, |slots| {
                    SiteEntries::Polymorphic(slots.as_slice())
                }),
            _ => SiteEntries::Monomorphic(entry),
        }
    }

    /// The index of `site` in the range at `feedback_base`, or `None` for
    /// a family the table had no room for, whose sends run uncached and
    /// leave no record.
    fn bit_index(feedback_base: FeedbackBase, site: u32) -> Option<usize> {
        (feedback_base != FeedbackBase::NOT_ASSIGNED).then(|| feedback_base.index() + site as usize)
    }

    /// Whether a send ever filled `site` of the range at `feedback_base`
    /// (`executed`), even if an invalidation has vacated it since: what
    /// the optimizing compiler's speculation that a send never runs rests
    /// on (`optimizing::snapshot::Snapshot::take`). A site the table holds
    /// no record of -- a family it had no room for -- answers true, so
    /// that nothing is speculated on it.
    pub(crate) fn site_executed(&self, feedback_base: FeedbackBase, site: u32) -> bool {
        Self::bit_index(feedback_base, site).is_none_or(|index| self.executed.contains(index))
    }

    /// Whether a speculation resting on `site` of the range at
    /// `feedback_base` has trapped there (`note_trap`); true, as
    /// `site_executed` answers, for a site the table holds no record of.
    pub(crate) fn site_trapped(&self, feedback_base: FeedbackBase, site: u32) -> bool {
        Self::bit_index(feedback_base, site).is_none_or(|index| self.trapped.contains(index))
    }

    /// Records that a speculation resting on `site` of the range at
    /// `feedback_base` trapped, answering whether one had trapped there
    /// before -- true for a site the table holds no record of, which can
    /// record none.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(dead_code, reason = "only machine code traps")
    )]
    pub(crate) fn note_trap(&mut self, feedback_base: FeedbackBase, site: u32) -> bool {
        match Self::bit_index(feedback_base, site) {
            Some(index) => self.trapped.insert(index),
            None => true,
        }
    }

    /// Whether a cold path saw the send at `site` of the range at
    /// `feedback_base` take a case the inlined allocation does not take
    /// (`note_decline`); true, as `site_trapped` answers, for a site the
    /// table holds no record of.
    pub(crate) fn site_declined(&self, feedback_base: FeedbackBase, site: u32) -> bool {
        Self::bit_index(feedback_base, site).is_none_or(|index| self.declined.contains(index))
    }

    /// Records that the send at `site` of the range at `feedback_base`
    /// took a case the inlined allocation does not take: one store, made
    /// on the cold path that decided the case. A site the table holds no
    /// record of records nothing, and reads as declined already.
    pub(crate) fn note_decline(&mut self, feedback_base: FeedbackBase, site: u32) {
        if let Some(index) = Self::bit_index(feedback_base, site) {
            self.declined.insert(index);
        }
    }

    /// Whether a new range has grown the sites to their growth limit since
    /// the last collection: the caches have no heap, so the mutator that
    /// minted the range requests the collection (`Mutator::feedback_base_for`,
    /// `Mutator::fresh_feedback_range`).
    #[inline]
    pub(crate) fn wants_collection(&self) -> bool {
        self.collection_wanted
    }

    /// After a collection: the sites' next limit, from what the collection
    /// left of them (`heap::limits::GrowthLimit::reset`).
    pub(crate) fn reset_site_limit(&mut self) {
        self.collection_wanted = false;
        self.site_limit.reset(self.sites_in_use());
    }

    /// The sites no free range holds: what the sites' growth limit
    /// measures, since a freed range is minted again before the table
    /// grows, so the table's length follows the sites in use.
    fn sites_in_use(&self) -> usize {
        self.sites.len().saturating_sub(self.free_ranges.free_sites)
    }

    /// Records that a new range may have brought the sites in use to their
    /// growth limit (`wants_collection`).
    fn check_site_limit(&mut self) {
        if self.site_limit.reached(self.sites_in_use()) {
            self.collection_wanted = true;
        }
    }

    /// Sets the sites' floor and next limit (`Interpreter::set_table_floors`).
    pub(crate) fn set_site_floor(&mut self, floor: usize) {
        self.site_limit.set_floor(floor);
    }

    /// How many bytes the cells' reservation has committed
    /// (`Interpreter::table_sizes`).
    pub(crate) fn cells_committed_bytes(&self) -> usize {
        self.cells.committed_bytes()
    }

    /// Gives back the cells' committed pages above the site table's end
    /// and the pool's, by `shrink` (`Cells::shrink`), and answers how many
    /// bytes that was: run at the end of a full collection, after a slide
    /// moved the live ranges down and truncated the table.
    pub(crate) fn shrink_cells(
        &mut self,
        shrink: crate::heap::limits::Shrink,
        damped: bool,
    ) -> usize {
        self.cells
            .shrink(self.sites.len(), self.pool.len(), shrink, damped)
    }

    /// Drops every family whose root body only the family holds and whose
    /// range no live closure or activation names (`live_bases`), and every
    /// decoded closure's range none names, vacates its sites and frees its
    /// range for the next family, then gives back the table's free tail. A
    /// body nothing else holds can never be activated again, so no new
    /// activation asks for the range; a closure or activation of the family
    /// still names it by base, which is what `live_bases` keeps -- a range
    /// freed under one would be filled by another family's sends, and its
    /// hits would act on them. Answers where each range freed starts,
    /// ascending: machine code compiled against one is never entered again,
    /// and the next family there would find it
    /// (`Mutator::free_code_of_freed_ranges`). Run by a full collection
    /// (`Mutator::reclaim_ids`).
    pub(crate) fn forget_families(&mut self, live_bases: &BTreeSet<u32>) -> Vec<FeedbackBase> {
        let mut freed = Vec::new();
        self.families.retain(|_, family| {
            let held = Rc::strong_count(&family.code) > 1;
            if held || live_bases.contains(&family.base.raw()) {
                return true;
            }
            freed.push((family.base, family.code.family_size));
            false
        });
        // A decoded closure's range has no body to hold it: only the
        // closures and activations that name its base do.
        self.loose_ranges.retain(|start, size| {
            if live_bases.contains(start) {
                return true;
            }
            freed.push((FeedbackBase(*start), *size));
            false
        });
        // `base_for` records no family without sends, and an empty range
        // inside another free one would break the map's coalescing. A
        // family the table had no room for holds no range to free.
        freed.retain(|(base, size)| *size > 0 && *base != FeedbackBase::NOT_ASSIGNED);
        let mut dropped_records = Vec::new();
        let InlineCaches {
            sites,
            executed,
            trapped,
            declined,
            pool,
            free_blocks,
            free_ranges,
            cells,
            ..
        } = self;
        for &(base, size) in &freed {
            let range = base.index()..base.index() + size as usize;
            dropped_records.push(range.clone());
            for entry in &mut sites[range.clone()] {
                if let Target::Polymorphic { block, .. } = entry.target
                    && let Some(slots) = pool.get_mut(block as usize)
                {
                    *slots = CacheEntry::vacant_block();
                    cells.vacate_blocks(block as usize..block as usize + 1);
                    free_blocks.push(block);
                }
                *entry = CacheEntry::vacant();
            }
            // The next family the range serves has run none of its sends.
            executed.clear(range.clone());
            trapped.clear(range.clone());
            declined.clear(range.clone());
            cells.vacate_sites(range);
            free_ranges.free(base.raw(), size);
        }
        let mut end = u32::try_from(sites.len()).expect("the site table fits a u32");
        while let Some((start, _)) = free_ranges.take_ending_at(end) {
            end = start;
        }
        sites.truncate(end as usize);
        executed.resize(sites.len());
        trapped.resize(sites.len());
        declined.resize(sites.len());
        // A record of a vacated site would hold its callee's code, whose
        // family `strong_count` then keeps, and its walk.
        for range in dropped_records {
            for index in range {
                self.drop_initializer_record(index);
            }
        }
        self.truncate_initializer_records(self.sites.len());
        let mut starts: Vec<FeedbackBase> = freed.into_iter().map(|(base, _)| base).collect();
        starts.sort_unstable_by_key(|base| base.raw());
        // Whoever asks for a base among them searches by halves.
        debug_assert!(
            starts.is_sorted_by(|before, after| before.raw() < after.raw()),
            "internal: a range of sites was freed twice"
        );
        starts
    }

    /// A range of `size` sites: the first free one that fits, else a new one
    /// at the end of the table. `NOT_ASSIGNED` if the table cannot grow that
    /// far -- past `cells::MAXIMUM_SITES`, the sites its cells have room
    /// for -- which leaves every site of the family uncached.
    pub(crate) fn fresh_range(&mut self, size: u32) -> FeedbackBase {
        if let Some(start) = self.free_ranges.take_first_fit(size) {
            self.check_site_limit();
            return FeedbackBase(start);
        }
        let start = self.sites.len();
        match start
            .checked_add(size as usize)
            .filter(|end| *end <= cells::MAXIMUM_SITES)
            .and_then(|end| u32::try_from(end).ok())
        {
            Some(end) if end < FeedbackBase::NOT_ASSIGNED.0 => {
                self.sites.resize(end as usize, CacheEntry::vacant());
                self.executed.resize(self.sites.len());
                self.trapped.resize(self.sites.len());
                self.declined.resize(self.sites.len());
                self.cells.vacate_sites(start..end as usize);
                self.check_site_limit();
                // `end` fits 32 bits, and `start` lies `size` below it.
                FeedbackBase(end - size)
            }
            _ => FeedbackBase::NOT_ASSIGNED,
        }
    }

    /// A range of `size` sites for a closure an image decoded, which carries
    /// none since a base is never serialized: `fresh_range`'s, recorded in
    /// `loose_ranges` so that a full collection frees it once nothing names
    /// it and a slide moves it while something does. A block without sends
    /// takes base 0 and no room, as `known_base` gives a body without sends.
    pub(crate) fn fresh_loose_range(&mut self, size: u32) -> FeedbackBase {
        if size == 0 {
            return FeedbackBase(0);
        }
        let base = self.fresh_range(size);
        if base != FeedbackBase::NOT_ASSIGNED {
            self.loose_ranges.insert(base.raw(), size);
        }
        base
    }

    /// Turns on or off `COLLECT_HEAP`'s slide at every collection
    /// that finds a range free (`eager_slides`).
    #[cfg(debug_assertions)]
    pub(crate) fn set_eager_slides(&mut self, eager: bool) {
        self.eager_slides = eager;
    }

    /// The slide a full collection makes after `forget_families`, or `None`
    /// while the free ranges cover less than a quarter of the table -- the
    /// code zone's fraction (`jit::zone`), so that neither table compacts
    /// for a hole of a few entries -- or none is free at all: every live
    /// range, a family's or a decoded closure's, packed from 0 in
    /// ascending order (`docs/design/dispatch.md`, "Code families").
    pub(crate) fn plan_slide(&self) -> Option<SiteSlide> {
        let free = self.free_ranges.free_sites;
        if free == 0 {
            return None;
        }
        #[cfg(debug_assertions)]
        let eager = self.eager_slides;
        #[cfg(not(debug_assertions))]
        let eager = false;
        if !eager && free.saturating_mul(4) < self.sites.len() {
            return None;
        }
        let mut live: Vec<(u32, u32)> = self
            .families
            .values()
            .filter(|family| {
                family.base != FeedbackBase::NOT_ASSIGNED && family.code.family_size > 0
            })
            .map(|family| (family.base.raw(), family.code.family_size))
            .chain(
                self.loose_ranges
                    .iter()
                    .map(|(start, size)| (*start, *size)),
            )
            .collect();
        live.sort_unstable();
        let mut ranges: Vec<MovedRange> = Vec::with_capacity(live.len());
        let mut end = 0u32;
        for (start, size) in live {
            debug_assert!(
                ranges
                    .last()
                    .is_none_or(|last| last.old + last.size <= start),
                "internal: two live ranges overlap"
            );
            ranges.push(MovedRange {
                old: start,
                size,
                new: end,
            });
            end += size;
        }
        debug_assert_eq!(
            end as usize + free,
            self.sites.len(),
            "internal: every site lies in a live range or a free one"
        );
        Some(SiteSlide { ranges, end })
    }

    /// Steps 1 and 2 of a slide (`docs/design/dispatch.md`, "Code
    /// families"): every live range's entries and their cells move down,
    /// in ascending order, onto sites already moved or vacant; the table is
    /// truncated to the packed end and no range is free any more; then
    /// every base the caches hold -- each family's, each decoded closure's
    /// range, and each method target's in a site, a polymorphic block or
    /// the global cache -- is rewritten through `slide`. A polymorphic
    /// block is named by its number, so it stays where it is. The heap's
    /// holders are the compaction's (`Heap::compact_with`), and the machine
    /// code compiled against a moved base is rewritten after both
    /// (`Mutator::rewrite_code_of_moved_bases`).
    pub(crate) fn apply_slide(&mut self, slide: &SiteSlide) {
        let old_end = self.sites.len();
        for range in &slide.ranges {
            if range.new == range.old {
                continue;
            }
            for offset in 0..range.size as usize {
                let source = range.old as usize + offset;
                let destination = range.new as usize + offset;
                self.sites[destination] =
                    std::mem::replace(&mut self.sites[source], CacheEntry::vacant());
                let cell = self.cells.site(source);
                self.cells.write_site(destination, cell);
                self.executed.move_bit(source, destination);
                self.trapped.move_bit(source, destination);
                self.declined.move_bit(source, destination);
            }
            self.sites_moved += u64::from(range.size);
        }
        self.sites.truncate(slide.end as usize);
        self.executed.resize(self.sites.len());
        self.trapped.resize(self.sites.len());
        self.declined.resize(self.sites.len());
        self.cells.vacate_sites(slide.end as usize..old_end);
        self.free_ranges = FreeRanges::default();
        self.site_slides += 1;
        for family in self.families.values_mut() {
            family.base = slide.remap_base(family.base);
        }
        self.loose_ranges = std::mem::take(&mut self.loose_ranges)
            .into_iter()
            .map(|(start, size)| (slide.remap(start), size))
            .collect();
        let remap_target = |target: &mut Target| {
            if let Target::Method { feedback_base, .. } = target {
                *feedback_base = slide.remap_base(*feedback_base);
            }
        };
        for (index, entry) in self.sites.iter_mut().enumerate() {
            // An initializer record names its callee's base, behind the
            // reference its target shares: decided afresh instead.
            if matches!(entry.target, Target::Initializer { .. }) {
                *entry = CacheEntry::vacant();
                self.cells.write_site(index, Cell::VACANT);
            }
            remap_target(&mut entry.target);
        }
        self.clear_initializer_records();
        for slots in &mut self.pool {
            for slot in slots {
                remap_target(&mut slot.target);
            }
        }
        for entry in &mut self.global.entries {
            remap_target(&mut entry.target);
        }
    }

    /// Whether the last cold check that passed found `guard`'s receivers
    /// to have `level` (`verified_slot_level`); never for
    /// `DispatchId::NONE`.
    #[inline(always)]
    pub(crate) fn slot_level_verified(&self, guard: DispatchId, level: ApplicationIndex) -> bool {
        guard != DispatchId::NONE && self.verified_slot_level == Some((guard, level))
    }

    /// Records that a receiver with `guard` was found to have `level`;
    /// nothing for `DispatchId::NONE`, which names no one application.
    pub(crate) fn record_slot_level(&mut self, guard: DispatchId, level: ApplicationIndex) {
        if guard != DispatchId::NONE {
            self.verified_slot_level = Some((guard, level));
        }
    }

    /// How many sites the table holds -- `statistics`'s `site_entries`.
    pub(crate) fn table_len(&self) -> usize {
        self.sites.len()
    }

    /// How many cells a walk of every cell reads -- each site's, each
    /// polymorphic block slot's and each global row, vacant or not --
    /// which a compaction of the code zone remaps and a debug build's
    /// check after it verifies: `COMPACT_CODE`'s schedule is fed it
    /// (`World::code_zone_work`).
    #[cfg(debug_assertions)]
    pub(crate) fn cell_count(&self) -> usize {
        self.sites.len() + self.pool.len() * POLYMORPHIC_WIDTH + self.global.entries.len()
    }

    /// The address of site 0's cell, which machine code finds a send's
    /// cell from (`jit::stubs::BlockWord::Cells`): fixed for the
    /// reservation's life.
    pub(crate) fn site_cells_address(&self) -> usize {
        self.cells.site_address(0)
    }

    /// The slot accessor whose site's own cell lies at `cell_address`, when
    /// the site's entry records one: the cell machine code's send hit,
    /// which the leaf stub hands its leaf. A cell copies its entry and the
    /// two are written together, so the hit on the site's own cell is a
    /// hit on this entry, for this key; a hit on a block's cell or a
    /// global row answers `None`, and the leaf decides the send as the
    /// interpreter's cached send does.
    pub(crate) fn site_slot_hit<'gc>(&self, cell_address: u64) -> Option<Resolved<'gc>> {
        let index = self.cells.site_of_cell(cell_address)?;
        match self.sites.get(index)?.target {
            Target::Slot {
                field,
                kind,
                chain,
                level,
                recorded_guard,
            } => Some(Resolved::Slot {
                kind,
                field: field as usize,
                chain,
                level,
                recorded_guard,
            }),
            _ => None,
        }
    }

    /// The target of the entry whose cell or global row machine code left
    /// `cell_address` for (`Cells::entry_of_cell`).
    #[cfg(ns_jit)]
    fn target_of_cell(&self, cell_address: u64) -> Option<&Target> {
        self.target_of(self.cells.entry_of_cell(cell_address)?)
    }

    /// The target of the entry `cell` is the cell or global row of.
    #[cfg(ns_jit)]
    #[inline(always)]
    fn target_of(&self, cell: cells::CellOf) -> Option<&Target> {
        use cells::CellOf;
        match cell {
            CellOf::Site(site) => Some(&self.sites.get(site)?.target),
            CellOf::Block { block, slot } => Some(&self.pool.get(block)?.get(slot)?.target),
            CellOf::Row(row) => Some(&self.global.entries.get(row)?.target),
        }
    }

    /// The address of polymorphic block 0's cells, which the polymorphic
    /// stub finds a site's block from (`jit::stubs::BlockWord::PolymorphicBlocks`).
    pub(crate) fn block_cells_address(&self) -> usize {
        self.cells.block_address(0)
    }

    /// The address of the global cache's mirror, which the megamorphic
    /// stub probes (`jit::stubs::BlockWord::GlobalRows`).
    pub(crate) fn global_rows_address(&self) -> usize {
        self.cells.global_address()
    }

    /// The global cache's group mask (`GlobalCache::group`), which the
    /// megamorphic stub hashes a key with (`jit::stubs::BlockWord::GlobalMask`).
    pub(crate) fn global_mask(&self) -> u64 {
        self.global.mask as u64
    }

    /// Writes afresh from their entries the cells through which machine
    /// code found the decision the miss leaf just made for `guard` at site
    /// `index` (`decide_at`): the site's own, the slot of its polymorphic
    /// block that holds `guard`, and, when `rule` names the key the global
    /// cache files it under, the mirror's row of that key. Each cell copies
    /// what its entry records, its entry address from the JIT's state,
    /// which the miss leaf found changed -- a body compiled since the
    /// entry was filled, or found never to be compiled -- so that the
    /// site's next send calls the body directly, or exits at once, from the
    /// site's cell, the polymorphic stub's scan or the megamorphic stub's
    /// probe alike.
    fn refresh_cells(
        &mut self,
        index: usize,
        guard: DispatchId,
        global_key: Option<(Symbol, CacheRule)>,
        jit: &JitState,
    ) {
        let Some(entry) = self.sites.get(index) else {
            return;
        };
        match entry.target {
            Target::Vacant | Target::Megamorphic { .. } => {}
            Target::Polymorphic { block, .. } => {
                let slot = self.pool.get(block as usize).and_then(|slots| {
                    slots
                        .iter()
                        .position(|slot| slot.guard == guard)
                        .map(|position| (position, jit::cell_entry(jit, &slots[position])))
                });
                if let Some((position, address)) = slot {
                    let cell = Cell {
                        entry: address,
                        ..self.cells.block_cell(block, position)
                    };
                    self.cells.write_block_cell(block, position, cell);
                }
            }
            Target::Initializer { .. } => self.refresh_initializer_cell(index, jit),
            _ if entry.guard == guard => {
                let cell = Cell {
                    entry: jit::cell_entry(jit, entry),
                    ..self.cells.site(index)
                };
                self.cells.write_site(index, cell);
            }
            _ => {}
        }
        if let Some((selector, rule)) = global_key {
            self.global
                .refresh(&mut self.cells, guard, selector, rule, jit);
        }
    }

    /// Writes afresh from its entry every cell whose entry address is
    /// `address`, its entry address from the JIT's state: a site's own, a
    /// polymorphic block's, a global row. The JIT abandoned the body whose
    /// machine entry `address` is (`jit::abandon`), so that a cell of an
    /// entry for its method now names the stub that refuses the call
    /// instead; or `address` is the refusing stub's, and the JIT revived a
    /// body (`refresh_all_cells`).
    pub(crate) fn refresh_cells_entering(&mut self, address: u64, jit: &JitState) {
        self.refresh_cells_entering_any(&[address], jit);
    }

    /// `refresh_cells_entering` for every address of `addresses`, sorted:
    /// the entries of the machine code one change freed, so that no cell
    /// names any of it. Only a cell that
    /// names one is written, from its entry, so that the walk raises no
    /// other body's usage.
    pub(crate) fn refresh_cells_entering_any(&mut self, addresses: &[u64], jit: &JitState) {
        debug_assert!(addresses.is_sorted(), "internal: the addresses are sorted");
        if addresses.is_empty() {
            return;
        }
        let named = |address: u64| addresses.binary_search(&address).is_ok();
        for index in 0..self.sites.len() {
            if matches!(self.sites[index].target, Target::Initializer { .. }) {
                if self.initializer_cells_name(index, &named) {
                    self.refresh_initializer_cell(index, jit);
                }
                continue;
            }
            let cell = self.cells.site(index);
            if named(cell.entry) {
                let entry = jit::cell_entry(jit, &self.sites[index]);
                self.cells.write_site(index, Cell { entry, ..cell });
            }
        }
        for (block, slots) in (0..).zip(&self.pool) {
            for (position, slot) in slots.iter().enumerate() {
                let cell = self.cells.block_cell(block, position);
                if named(cell.entry) {
                    let entry = jit::cell_entry(jit, slot);
                    self.cells
                        .write_block_cell(block, position, Cell { entry, ..cell });
                }
            }
        }
        self.global.refresh_entering(&mut self.cells, &named, jit);
    }

    /// Writes afresh from its entry every cell -- a site's own, a
    /// polymorphic block's, a global row -- that names the refusing stub:
    /// the JIT revived an abandoned body (`JitState::decay_exits`,
    /// `JitState::note_abandoned_entry`), and a revival changes only such
    /// cells, a cell that refused the calls of the revived body's method
    /// naming the miss stub again. Every other cell is compared and left
    /// alone, so that the walk raises no body's usage.
    pub(crate) fn refresh_all_cells(&mut self, jit: &JitState) {
        let refusing = jit.refusing_stub_address();
        if refusing != 0 {
            self.refresh_cells_entering(refusing, jit);
        }
    }

    /// Rewrites the entry address of every cell -- a site's own, a
    /// polymorphic block's, a global row -- through `plan`: a compaction of
    /// the code zone moved the bodies the cells name, and freed some, whose
    /// cells now name the miss stub (`jit::zone`). Not written from the
    /// entry, as every other write of a cell is: what the entry decided is
    /// unchanged, only the address of the code it decided moved, and a
    /// freed body's target is one `cell_entry` answers the miss stub for.
    ///
    /// A vacant entry's cell is not read: the cells hold it vacant, its
    /// entry word 0 (`verify_cells`), which names no code to move. Most
    /// of the global cache's thousand rows are vacant, and a stress
    /// compaction at every safepoint read each of them.
    pub(crate) fn remap_cell_entries(&mut self, plan: &crate::jit::zone::CompactionPlan) {
        for index in 0..self.sites.len() {
            match self.sites[index].target {
                Target::Vacant => continue,
                Target::Initializer { .. } => {
                    self.remap_initializer_cells(index, plan);
                    continue;
                }
                _ => {}
            }
            let cell = self.cells.site(index);
            let entry = plan.remap(cell.entry);
            if entry != cell.entry {
                self.cells.write_site(index, Cell { entry, ..cell });
            }
        }
        for (block, slots) in (0..).zip(&self.pool) {
            for (position, slot) in slots.iter().enumerate() {
                if matches!(slot.target, Target::Vacant) {
                    continue;
                }
                let cell = self.cells.block_cell(block, position);
                let entry = plan.remap(cell.entry);
                if entry != cell.entry {
                    self.cells
                        .write_block_cell(block, position, Cell { entry, ..cell });
                }
            }
        }
        self.global.remap_entries(&mut self.cells, plan);
    }

    /// Moves site `index` on after a miss found `target` for `guard`
    /// (`docs/design/dispatch.md`, "A site's states"): vacant to
    /// monomorphic, monomorphic to a polymorphic block of four in the order
    /// first seen, a full block to megamorphic, which stays so -- Strongtalk's
    /// and V8's transitions. A site whose §5.9 decision differs from
    /// `private` is left alone: only a crafted image makes one.
    ///
    /// `cell` is the new entry's cell, which the caller computes from the
    /// send's key and `jit::cell_entry` (`cell_for`); it is written beside
    /// the entry wherever the entry lands, and the site's own cell follows
    /// the site's state, its entry address from `jit`.
    ///
    /// Answers the site's state before and after, only where it changed:
    /// what the `caches` trace records (`record_transition`). A refill
    /// that keeps the state answers `None`.
    fn advance(
        &mut self,
        index: usize,
        guard: DispatchId,
        target: Target,
        private: bool,
        cell: Cell,
        jit: &JitState,
    ) -> Option<(SiteState, SiteState)> {
        let entry = self.sites.get_mut(index)?;
        if entry
            .target
            .site_privacy()
            .is_some_and(|site_private| site_private != private)
        {
            return None;
        }
        // Every arm below writes a non-vacant entry or keeps one that is
        // already there.
        self.executed.insert(index);
        match entry.target {
            Target::Vacant => {
                *entry = CacheEntry { guard, target };
                self.cells.write_site(index, cell);
                Some((SiteState::Vacant, SiteState::Monomorphic))
            }
            Target::Megamorphic { .. } => None,
            Target::Polymorphic { block, .. } => {
                let slots = self.pool.get_mut(block as usize)?;
                // A guard already in the block is one whose entry could not
                // be materialized for this receiver; the fresh answer
                // replaces it rather than taking a second slot.
                if let Some(slot) = slots
                    .iter()
                    .position(|slot| slot.guard == guard || matches!(slot.target, Target::Vacant))
                {
                    slots[slot] = CacheEntry { guard, target };
                    self.cells.write_block_cell(block, slot, cell);
                    return None;
                }
                *slots = CacheEntry::vacant_block();
                self.cells.vacate_blocks(block as usize..block as usize + 1);
                self.free_blocks.push(block);
                let megamorphic = Target::Megamorphic { private };
                self.cells
                    .write_site(index, site_state_cell(jit, &megamorphic, cell.start()));
                *entry = CacheEntry {
                    guard: DispatchId::VACANT,
                    target: megamorphic,
                };
                Some((SiteState::Polymorphic, SiteState::Megamorphic))
            }
            _ if entry.guard == guard => {
                *entry = CacheEntry { guard, target };
                self.cells.write_site(index, cell);
                None
            }
            _ => {
                let block = match self.free_blocks.pop() {
                    Some(block) => block,
                    None => match u32::try_from(self.pool.len()) {
                        Ok(block) if self.pool.len() < cells::MAXIMUM_BLOCKS => {
                            self.pool.push(CacheEntry::vacant_block());
                            self.cells.vacate_blocks(block as usize..block as usize + 1);
                            block
                        }
                        _ => return None,
                    },
                };
                let polymorphic = Target::Polymorphic { block, private };
                let site_cell = site_state_cell(jit, &polymorphic, cell.start());
                let first = std::mem::replace(
                    entry,
                    CacheEntry {
                        guard: DispatchId::VACANT,
                        target: polymorphic,
                    },
                );
                // The first entry's cell as its target decides it now: its
                // entry address follows the JIT's state, which may have
                // changed since the site's cell was written.
                let first_cell = Cell {
                    entry: jit::cell_entry(jit, &first),
                    ..self.cells.site(index)
                };
                let slots = &mut self.pool[block as usize];
                slots[0] = first;
                slots[1] = CacheEntry { guard, target };
                self.cells.write_block_cell(block, 0, first_cell);
                self.cells.write_block_cell(block, 1, cell);
                self.cells.write_site(index, site_cell);
                Some((SiteState::Monomorphic, SiteState::Polymorphic))
            }
        }
    }

    /// The root body of the family whose range holds site `index`, with
    /// the site's number within it; `None` for a site of no family's, a
    /// loose range's. A scan of every family: only a traced transition
    /// asks it.
    pub(crate) fn family_of_site(&self, index: usize) -> Option<(Rc<CompiledCode>, u32)> {
        self.families.values().find_map(|family| {
            let number = index.checked_sub(family.base.index())?;
            let number = u32::try_from(number).ok()?;
            (number < family.code.family_size).then(|| (Rc::clone(&family.code), number))
        })
    }

    /// Site `index`'s number within the loose range that holds it -- a
    /// closure's an image decoded, no family's -- or within the table
    /// when none does.
    fn loose_site_number(&self, index: usize) -> u32 {
        // Every site lies in a range whose start is a `u32`
        // (`FeedbackBase`), so its index fits and `u32::MAX`, a number no
        // site of a range has, is never answered: it only keeps a site the
        // trace names from panicking the run the trace describes.
        let Ok(index) = u32::try_from(index) else {
            return u32::MAX;
        };
        match self.loose_ranges.range(..=index).next_back() {
            Some((start, size)) if index - start < *size => index - start,
            _ => index,
        }
    }

    /// The target the polymorphic site `index` holds for `guard`.
    fn polymorphic_hit(&self, index: usize, guard: DispatchId) -> Option<Target> {
        let Target::Polymorphic { block, .. } = self.sites.get(index)?.target else {
            return None;
        };
        self.pool
            .get(block as usize)?
            .iter()
            .find(|slot| slot.guard == guard)
            .map(|slot| slot.target.clone())
    }

    /// Vacates every site, every polymorphic block and the global cache
    /// (`docs/design/dispatch.md`, "Invalidation"), untraced: a run's
    /// caller goes through `vacate_every_cache`. A class redefinition
    /// invalidates every guard at once, rather than tracking which ones a
    /// change could affect. `families` stays -- an activation already
    /// running still names its family's range, so the next send through a
    /// vacated site fills the same index again instead of minting a new
    /// one; only a collection's `forget_families` drops a family, once
    /// nothing runs it. Clearing the pool rather than only the sites
    /// is what leaves every polymorphic block vacant too, not merely
    /// unreachable from a site that still names it.
    pub(crate) fn invalidate(&mut self) {
        // Only an entry that holds something has a cell to write: a vacant
        // entry's cell already reads `Cell::VACANT` whole, which every writer
        // keeps and the COLLECT_NURSERY, COMPACT_CODE, COLLECT_HEAP and
        // VERIFY_CACHES modes' `verify_cells` checks, so rewriting it would
        // only cost (a stress mode vacates at every safepoint). Reading it back
        // here to assert that would cost more than the write it saves.
        for (index, entry) in self.sites.iter_mut().enumerate() {
            if !matches!(entry.target, Target::Vacant) {
                self.cells.write_site(index, Cell::VACANT);
            }
            *entry = CacheEntry::vacant();
        }
        self.cells.vacate_blocks(0..self.pool.len());
        self.pool.clear();
        self.free_blocks.clear();
        self.global.clear(&mut self.cells);
        self.verified_slot_level = None;
        self.clear_initializer_records();
    }

    /// Vacates exactly the entries that name an id a collection freed
    /// (`forget_stale`). The one scrub a collection makes, run only when
    /// it freed something: a guard or an index minted again must never
    /// meet an entry filled for the application it named before, and
    /// every other entry stays warm (`docs/design/dispatch.md`,
    /// "Invalidation").
    pub(crate) fn forget_freed(&mut self, freed: &FreedIds) {
        self.forget_stale(freed);
    }

    /// Vacates exactly the entries, with their cells, that name a stale id
    /// -- a guard, as an entry's own or a lexical rule's N, an
    /// application, as a slot target's level, with the guard it recorded,
    /// and a replaced declaration, as a nested-class target's mixin -- and
    /// forgets the verified slot level if it names one; every other entry
    /// stays warm. What a collection's scrub (`forget_freed`) and an
    /// install's (`Mutator::commit_install`) vacate: every lookup an
    /// install changes is one of an application it re-applies, whose old
    /// guard and index no receiver carries any more, but for the
    /// nested-class accessor, whose entry is guarded by the enclosing
    /// object's unchanged application and would create the class of the
    /// replaced version (`docs/design/dispatch.md`, "Invalidation"). A
    /// polymorphic site stays polymorphic with its matching slots vacant;
    /// a megamorphic one holds no guard.
    pub(crate) fn forget_stale(&mut self, stale: &StaleIds) {
        let names_stale = |entry: &CacheEntry| {
            stale.guards.contains(&entry.guard) || target_names(&entry.target, stale)
        };
        for (index, entry) in self.sites.iter_mut().enumerate() {
            match entry.target {
                Target::Vacant | Target::Megamorphic { .. } => {}
                Target::Polymorphic { block, .. } => {
                    if let Some(slots) = self.pool.get_mut(block as usize) {
                        for (position, slot) in slots.iter_mut().enumerate() {
                            if names_stale(slot) {
                                *slot = CacheEntry::vacant();
                                self.cells.write_block_cell(block, position, Cell::VACANT);
                            }
                        }
                    }
                }
                // Every initializer entry names every application
                // (`target_names`); its records, which hold their callees'
                // code, are dropped with it, all at once below.
                Target::Initializer { .. } => {
                    *entry = CacheEntry::vacant();
                    self.cells.write_site(index, Cell::VACANT);
                }
                _ => {
                    if names_stale(entry) {
                        *entry = CacheEntry::vacant();
                        self.cells.write_site(index, Cell::VACANT);
                    }
                }
            }
        }
        // No initializer entry is left, so that the region is given back
        // whole, as the slide and `invalidate` give it back.
        self.clear_initializer_records();
        self.global.retain(&mut self.cells, |entry| {
            let lexical_stale =
                matches!(entry.rule, CacheRule::Lexical(guard) if stale.guards.contains(&guard));
            !(stale.guards.contains(&entry.guard)
                || lexical_stale
                || target_names(&entry.target, stale))
        });
        if self.verified_slot_level.is_some_and(|(guard, level)| {
            stale.guards.contains(&guard) || stale.applications.contains(&level)
        }) {
            self.verified_slot_level = None;
        }
    }

    /// The table's sizes: how much of what is allocated is actually filled,
    /// and how large one entry of each kind is, for
    /// `Interpreter::cache_statistics` and `--cache-statistics`.
    pub(crate) fn statistics(&self) -> CacheStatistics {
        let mut filled_sites = 0;
        let mut megamorphic_sites = 0;
        for entry in &self.sites {
            match entry.target {
                Target::Vacant => {}
                Target::Megamorphic { .. } => megamorphic_sites += 1,
                _ => filled_sites += 1,
            }
        }
        let filled_global_entries = self
            .global
            .entries
            .iter()
            .filter(|entry| !entry.is_vacant())
            .count();
        CacheStatistics {
            site_entries: self.table_len(),
            filled_sites,
            polymorphic_blocks: self.pool.len(),
            polymorphic_blocks_in_use: self.pool.len() - self.free_blocks.len(),
            megamorphic_sites,
            global_entries: self.global.entries.len(),
            filled_global_entries,
            entry_bytes: std::mem::size_of::<CacheEntry>(),
            global_entry_bytes: std::mem::size_of::<GlobalEntry>(),
            loose_ranges: self.loose_ranges.len(),
            site_slides: self.site_slides,
            sites_moved: self.sites_moved,
            initializer_hits: self.initializer_hits,
            initializer_decisions: self.initializer_decisions,
        }
    }

    /// Replaces the global cache with a fresh one sized for `entries`,
    /// vacating whatever it held: a test hook for measuring a program's
    /// answer under a cache small enough that every insert evicts
    /// (`NS_NEXT_GLOBAL_CACHE_ENTRIES`, `set_global_cache_size`), never a
    /// host's input path, so `entries` must be twice a power of two -- two
    /// per group -- and a size that is not is the host's mistake:
    /// `GlobalCache::with_groups` panics on it rather than rounding
    /// silently.
    pub(crate) fn set_global_cache_size(&mut self, entries: usize) {
        assert!(
            entries.is_multiple_of(2) && (entries / 2).is_power_of_two(),
            "the global cache must be sized to twice a power of two, not {entries}"
        );
        assert!(
            entries <= cells::MAXIMUM_GLOBAL_ROWS,
            "the global cache's mirror has room for {} entries, not {entries}",
            cells::MAXIMUM_GLOBAL_ROWS
        );
        let old_entries = self.global.entries.len();
        self.global = GlobalCache::with_groups(entries / 2);
        self.cells.vacate_global_rows(0..old_entries.max(entries));
    }

    /// The global cache's entry for the key, promoting it within its group
    /// (`GlobalCache::get`), its mirror row moving with it.
    fn global_get(
        &mut self,
        guard: DispatchId,
        selector: Symbol,
        rule: CacheRule,
    ) -> Option<&Target> {
        self.global.get(&mut self.cells, guard, selector, rule)
    }

    /// Records `target` for the key in the global cache, and `cell`, the
    /// target's cell for the send that found it, in its mirror row
    /// (`GlobalCache::insert`).
    fn global_insert(
        &mut self,
        guard: DispatchId,
        selector: Symbol,
        rule: CacheRule,
        target: Target,
        cell: Cell,
    ) {
        self.global
            .insert(&mut self.cells, guard, selector, rule, target, cell);
    }
}

/// The inline caches' sizes, read without disturbing them
/// (`InlineCaches::statistics`): how much of what is allocated is actually
/// filled -- a `filled_sites`/`megamorphic_sites` gap from `site_entries`
/// is every site still vacant -- and how large one entry of each kind is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheStatistics {
    pub site_entries: usize,
    pub filled_sites: usize,
    pub polymorphic_blocks: usize,
    pub polymorphic_blocks_in_use: usize,
    pub megamorphic_sites: usize,
    pub global_entries: usize,
    pub filled_global_entries: usize,
    pub entry_bytes: usize,
    pub global_entry_bytes: usize,
    /// The ranges given to closures an image decoded that are still
    /// recorded (`InlineCaches::fresh_loose_range`).
    pub loose_ranges: usize,
    /// How many full collections slid the site ranges down, and how many
    /// sites they moved in all (`InlineCaches::plan_slide`).
    pub site_slides: u64,
    pub sites_moved: u64,
    /// How many initializer invocations were taken from their initializer
    /// cells in Rust -- by the interpreter or the initializer leaf --
    /// without deciding; machine code's inline hits are not counted
    /// (`docs/design/dispatch.md`, "The initializer cell").
    pub initializer_hits: u64,
    /// How many initializer invocations a decision ran for -- the
    /// interpreter's or the initializer leaf's -- whether or not its record
    /// was kept: every one no cell stood for, in any tier.
    pub initializer_decisions: u64,
}

/// One live range of a slide: where it starts, how many sites it has, and
/// where it starts once packed.
struct MovedRange {
    old: u32,
    size: u32,
    new: u32,
}

/// Where a full collection slides the site table's live ranges
/// (`InlineCaches::plan_slide`): each family's and each decoded closure's,
/// ascending, packed from 0. Read by every holder of a base the collection
/// rewrites -- the caches (`InlineCaches::apply_slide`), the heap's
/// closures and frames (`Heap::compact_with`) -- and by the JIT, which
/// rewrites the machine code compiled against a base that moved
/// (`JitState::rewrite_moved_bases`). A range moves only down, or stays.
pub(crate) struct SiteSlide {
    ranges: Vec<MovedRange>,
    /// The packed table's length.
    end: u32,
}

impl SiteSlide {
    /// The slide that moves the one live range of `size` sites starting at
    /// `old` to `new`, for a test of a holder the collection rewrites.
    #[cfg(test)]
    pub(crate) fn moving_one_range(old: u32, size: u32, new: u32) -> SiteSlide {
        SiteSlide {
            ranges: vec![MovedRange { old, size, new }],
            end: new + size,
        }
    }

    /// The live range `base` lies in, if any: a binary search.
    fn range_of(&self, base: u32) -> Option<&MovedRange> {
        let following = self.ranges.partition_point(|range| range.old <= base);
        let range = &self.ranges[following.checked_sub(1)?];
        (base - range.old < range.size).then_some(range)
    }

    /// Where `base` lies once the ranges are packed: a base inside a live
    /// range moves with it. Any other base stays as it is --
    /// `NOT_ASSIGNED`, and 0, which a body without sends takes and which
    /// indexes no site -- since nothing that names one indexes the table.
    pub(crate) fn remap(&self, base: u32) -> u32 {
        self.range_of(base)
            .map_or(base, |range| range.new + (base - range.old))
    }

    /// `remap` for a `FeedbackBase`.
    pub(crate) fn remap_base(&self, base: FeedbackBase) -> FeedbackBase {
        FeedbackBase(self.remap(base.0))
    }

    /// Whether `base` is one a live holder may name: 0, `NOT_ASSIGNED`, or
    /// inside a live range. A full collection frees no range a marked
    /// closure or an activation names (`InlineCaches::forget_families`),
    /// so a heap holder of any other base would name, once the ranges are
    /// packed, another family's sites: the heap's rewriters assert it in a
    /// debug build (`Heap::compact_with`).
    pub(crate) fn holds(&self, base: u32) -> bool {
        base == 0 || base == FeedbackBase::NOT_ASSIGNED.0 || self.range_of(base).is_some()
    }
}

/// Whether `target` names a stale application, guard or declaration: a
/// slot target's level, and the guard it recorded for a receiver with
/// that level, and a nested-class target's mixin. Every other target
/// names no id but its entry's guard.
fn target_names(target: &Target, stale: &StaleIds) -> bool {
    match target {
        // A decision reads the start's chain and the mixins of its levels,
        // any of which an install or a reclaimed id may have changed: it is
        // decided afresh after every one.
        Target::Initializer { .. } => true,
        Target::Slot {
            level,
            recorded_guard,
            ..
        } => stale.applications.contains(level) || stale.guards.contains(recorded_guard),
        Target::NestedClass { recorded, .. } => {
            stale.guards.contains(&recorded.recorded_guard)
                || stale
                    .declarations
                    .iter()
                    .any(|replaced| Rc::ptr_eq(replaced, &recorded.mixin))
        }
        _ => false,
    }
}

/// The index of `site` in its activation's range, or `None` when the send
/// runs uncached: the reference lowering's sends, a site at or past its
/// code's family, and an activation whose range could not be assigned.
#[inline(always)]
pub(crate) fn site_index(
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
) -> Option<usize> {
    if site.number >= family_size || feedback_base == FeedbackBase::NOT_ASSIGNED {
        return None;
    }
    Some(feedback_base.index() + site.number as usize)
}

struct GlobalEntry {
    guard: DispatchId,
    selector: Symbol,
    /// Carries N's application for a `Lexical` entry -- see `CacheRule`.
    rule: CacheRule,
    target: Target,
}

impl GlobalEntry {
    fn vacant() -> GlobalEntry {
        GlobalEntry {
            guard: DispatchId::VACANT,
            selector: Symbol::NEW,
            rule: CacheRule::Public,
            target: Target::Vacant,
        }
    }

    fn holds(&self, guard: DispatchId, selector: Symbol, rule: CacheRule) -> bool {
        self.guard == guard && self.selector == selector && self.rule == rule
    }

    fn is_vacant(&self) -> bool {
        matches!(self.target, Target::Vacant)
    }
}

/// Every site's miss path, and the only cache a megamorphic site consults
/// (`docs/design/dispatch.md`, "The global cache"): a fixed number of
/// two-slot groups keyed by (dispatch id, selector, rule), whatever the
/// program's size -- Strongtalk's `lookupCache`
/// (`prior-art/strongtalk/vm/lookup/lookupCache.cpp`), one hash picking the
/// group rather than two hashes each picking a slot anywhere in the table.
pub(crate) struct GlobalCache {
    /// `groups` two-slot groups, flattened: group `index`'s slots are
    /// `entries[index * 2]` and `entries[index * 2 + 1]`.
    entries: Vec<GlobalEntry>,
    /// The number of groups, minus one.
    mask: usize,
}

impl GlobalCache {
    /// The first of the key's group's two adjacent slots, which the
    /// megamorphic stub computes as this does (`jit::targets`).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the hash only picks a group, so folding it to the target's width keeps all the mask reads"
    )]
    pub(crate) fn group(&self, guard: DispatchId, selector: Symbol, rule: CacheRule) -> usize {
        let hash = crate::hash::IdentityBuildHasher::default().hash_one((guard, selector, rule));
        (hash as usize & self.mask) * 2
    }

    /// Strongtalk's `lookupCache`, `lookup_probe`/`lookup`
    /// (`prior-art/strongtalk/vm/lookup/lookupCache.cpp:188-205,231-242`):
    /// the read itself keeps the group least-recently-used. A hit at the
    /// first slot answers in place; a hit at the second slot promotes it --
    /// swaps the two -- before answering, so the key just used is the one a
    /// colliding key evicts last. A read costs at most the two comparisons
    /// plus, on a second-slot hit, one swap (`docs/design/dispatch.md`, "3b
    /// -- The caches").
    fn get(
        &mut self,
        cells: &mut Cells,
        guard: DispatchId,
        selector: Symbol,
        rule: CacheRule,
    ) -> Option<&Target> {
        let first = self.group(guard, selector, rule);
        if self.entries[first].holds(guard, selector, rule) {
            return Some(&self.entries[first].target);
        }
        if self.entries[first + 1].holds(guard, selector, rule) {
            self.entries.swap(first, first + 1);
            cells.swap_global_rows(first, first + 1);
            return Some(&self.entries[first].target);
        }
        None
    }

    /// The key already at the first slot is refreshed in place. Otherwise
    /// the first slot's entry moves to the second, discarding whatever the
    /// second held, and the key is written into the first. `get` is what
    /// keeps the group least-recently-used; this is what makes a genuine
    /// miss evict the slot `get`'s promotion left least recently used
    /// (`docs/design/dispatch.md`, "3b -- The caches"). This replaces 3b's
    /// rule, which evicted the first probe whatever its use.
    ///
    /// The second slot is never where the key is found: every caller runs a
    /// `get` for this same key first (`fill`'s two callers, `miss` and
    /// `send_lexical_first`, and nothing between the two writes the cache),
    /// and a `get` that hit the second slot promoted it. So the `else` arm
    /// always means "not in this group at all". It is written as one arm
    /// rather than three because it is also correct if the key *were* at the
    /// second slot -- the displaced first entry overwrites it, so no group
    /// can come to hold one key twice -- and a case that cannot arise is
    /// better handled than asserted against on the send path.
    ///
    /// `cell` is the target's cell for the send that found it (`cell_for`),
    /// whose `entry`, `level` and `chain_start` the mirror row records
    /// beside the key.
    fn insert(
        &mut self,
        cells: &mut Cells,
        guard: DispatchId,
        selector: Symbol,
        rule: CacheRule,
        target: Target,
        cell: Cell,
    ) {
        let first = self.group(guard, selector, rule);
        let second = first + 1;
        let entry = GlobalEntry {
            guard,
            selector,
            rule,
            target,
        };
        let row = GlobalRow {
            guard: u64::from(guard.bits()),
            selector: selector.index() as u64,
            rule: rule_word(rule),
            entry: cell.entry,
            level: cell.level,
            chain_start: cell.chain_start,
        };
        if self.entries[first].holds(guard, selector, rule) {
            self.entries[first] = entry;
        } else {
            self.entries[second] = std::mem::replace(&mut self.entries[first], entry);
            cells.write_global_row(second, cells.global_row(first));
        }
        cells.write_global_row(first, row);
    }

    /// Writes the mirror row of the key's entry afresh, its entry address
    /// from the JIT's state: `InlineCaches::refresh_cells`'s global part.
    fn refresh(
        &mut self,
        cells: &mut Cells,
        guard: DispatchId,
        selector: Symbol,
        rule: CacheRule,
        jit: &JitState,
    ) {
        let first = self.group(guard, selector, rule);
        for row in [first, first + 1] {
            if self.entries[row].holds(guard, selector, rule) && !self.entries[row].is_vacant() {
                let found = cells.global_row(row);
                cells.write_global_row(
                    row,
                    GlobalRow {
                        entry: jit::cell_entry_for(
                            jit,
                            self.entries[row].guard,
                            &self.entries[row].target,
                        ),
                        ..found
                    },
                );
            }
        }
    }

    /// Writes afresh every mirror row whose entry address `named` accepts:
    /// `InlineCaches::refresh_cells_entering_any`'s global part.
    fn refresh_entering(&self, cells: &mut Cells, named: &impl Fn(u64) -> bool, jit: &JitState) {
        for (row, entry) in self.entries.iter().enumerate() {
            let found = cells.global_row(row);
            if named(found.entry) {
                cells.write_global_row(
                    row,
                    GlobalRow {
                        entry: jit::cell_entry_for(jit, entry.guard, &entry.target),
                        ..found
                    },
                );
            }
        }
    }

    /// Rewrites every mirror row's entry address through `plan`:
    /// `InlineCaches::remap_cell_entries`'s global part.
    fn remap_entries(&self, cells: &mut Cells, plan: &crate::jit::zone::CompactionPlan) {
        for (row, entry) in self.entries.iter().enumerate() {
            if entry.is_vacant() {
                continue;
            }
            let found = cells.global_row(row);
            let entry = plan.remap(found.entry);
            if entry != found.entry {
                cells.write_global_row(row, GlobalRow { entry, ..found });
            }
        }
    }

    /// Vacates every entry: `InlineCaches::invalidate`'s global half.
    fn clear(&mut self, cells: &mut Cells) {
        // As for the sites: a vacant entry's row already is
        // `GlobalRow::VACANT`, every writer vacates a row whole, and
        // `verify_cells` checks it, so only the rows of entries that hold
        // something are written.
        for (index, entry) in self.entries.iter_mut().enumerate() {
            if !entry.is_vacant() {
                *entry = GlobalEntry::vacant();
                cells.write_global_row(index, GlobalRow::VACANT);
            }
        }
    }

    /// Vacates every entry `keep` refuses: `InlineCaches::forget_freed`'s
    /// global half. A group whose first slot is vacated keeps its second,
    /// which `get` still finds there.
    fn retain(&mut self, cells: &mut Cells, keep: impl Fn(&GlobalEntry) -> bool) {
        for (index, entry) in self.entries.iter_mut().enumerate() {
            if !entry.is_vacant() && !keep(entry) {
                *entry = GlobalEntry::vacant();
                cells.write_global_row(index, GlobalRow::VACANT);
            }
        }
    }

    /// `groups` two-slot groups: `2 * groups` entries in all. `groups` must
    /// be a power of two so the group mask is a bitmask; a host that gets
    /// this wrong (`set_global_cache_size`) panics rather than the cache
    /// rounding it silently.
    pub(crate) fn with_groups(groups: usize) -> GlobalCache {
        assert!(
            groups.is_power_of_two(),
            "the global cache must have a power-of-two number of groups, not {groups}"
        );
        GlobalCache {
            entries: (0..groups * 2).map(|_| GlobalEntry::vacant()).collect(),
            mask: groups - 1,
        }
    }
}

/// What a cached send carries besides its site: the guard, the rule the
/// global cache files it under -- `Lexical`'s payload is N's application,
/// filled in only once a miss is certain (`docs/design/dispatch.md`, "3b --
/// The caches") -- and what `materialize` and `act` need: the receiver (`o`
/// for a lexical send, `self` for `super`), N's class for a private lexical
/// site, S for `super`.
///
/// The receiver is held by reference, to the send's own local, not copied
/// into the key. A `Value` field lets LLVM's SROA split the key's copy of it
/// into the pieces the hit path reads (the tag, a Boolean's byte, a handle's
/// word, the gap between them, the payload word) and store them one by one
/// wherever a whole `Value` is needed again -- the temporary a native takes,
/// `Step::Method`'s receiver, the key `miss` is handed -- so the next
/// 16-byte load of it fails store-to-load forwarding. That stall cost
/// `bench_send` 6% and `bench_megamorphic` 3.4% once a change elsewhere
/// tipped SROA over (`docs/design/execution.md`, "What `Behavior`, `Class`
/// and `Metaclass` cost"). Behind a reference the local stays one object
/// in memory and every whole copy is a single 16-byte move.
#[derive(Clone, Copy)]
struct SendKey<'send, 'gc> {
    guard: DispatchId,
    rule: CacheRule,
    receiver: &'send Value<'gc>,
    lexical_class: Option<ClassReference<'gc>>,
    superclass: Option<ClassReference<'gc>>,
    /// The running activation's `current_class`, for a `super` send only:
    /// a nested-class hit takes the cached hidden slot only for a receiver
    /// of exactly that application (`materialize`), whose chain contains
    /// S. `None` for every other send.
    current_class: Option<ClassReference<'gc>>,
}

impl SendKey<'_, '_> {
    fn private(&self) -> bool {
        self.rule == CacheRule::LexicalPrivate
    }
}

/// Where `chain`'s levels are counted from for this send. `None` when the
/// start does not exist -- only a crafted image makes that -- which makes
/// the send a miss.
#[inline(always)]
fn chain_start<'gc>(
    mutator: &mut Mutator<'gc>,
    chain: Chain,
    key: SendKey<'_, 'gc>,
) -> Option<ClassReference<'gc>> {
    match chain {
        Chain::Public | Chain::Protected | Chain::DoesNotUnderstand => {
            Some(mutator.class_of(*key.receiver))
        }
        Chain::Private => key.lexical_class,
        Chain::Super | Chain::SuperDoesNotUnderstand => key.superclass,
    }
}

/// How many superclass steps from `start` reach `level`, if at most
/// `u16::MAX`. Only the miss path counts, once per recorded target.
fn levels_between<'gc>(
    heap: &Heap<'gc>,
    start: ClassReference<'gc>,
    level: ClassReference<'gc>,
) -> Option<u16> {
    let mut current = start;
    for steps in 0..=u16::MAX {
        if current.same(level) {
            return Some(steps);
        }
        current = heap.class_superclass(current)?;
    }
    None
}

/// `level` superclass steps up from `start`: the defining class a hit
/// recomputes, since a class object is per enclosing instance and so is
/// never recorded (`docs/design/dispatch.md`, "An entry").
#[inline(always)]
fn level_above<'gc>(
    heap: &Heap<'gc>,
    start: ClassReference<'gc>,
    level: u16,
) -> Option<ClassReference<'gc>> {
    let mut current = start;
    for _ in 0..level {
        current = heap.class_superclass(current)?;
    }
    Some(current)
}

/// What an entry records for `resolved`, or `None` for what is never
/// recorded: `Unhandled`, a `super` send's `doesNotUnderstand:` slot
/// handler, a level too far up, a field past `u32`. It runs nothing;
/// `base_for` may assign the method's family its range.
fn record<'gc>(
    mutator: &mut Mutator<'gc>,
    resolved: &Resolved<'gc>,
    key: SendKey<'_, 'gc>,
) -> Option<Target> {
    let chain = resolved.chain()?;
    let needs_start = matches!(
        resolved,
        Resolved::Method { .. } | Resolved::NestedClass { .. } | Resolved::Primitive { .. }
    );
    let start = if needs_start {
        chain_start(mutator, chain, key)
    } else {
        None
    };
    Some(match resolved {
        Resolved::Method {
            method,
            defining_class,
            ..
        } => Target::Method {
            method: method.clone(),
            feedback_base: mutator.feedback_base_for(&method.code),
            level: levels_between(&mutator.heap, start?, *defining_class)?,
            chain,
        },
        // §5.10's slot handler is never recorded: its field is decided from
        // S's chain, so the receiver must be checked before it runs, and a
        // check in `act`'s handler arm -- even one more argument to the
        // handler's call -- slowed every program 4-9%, public sends
        // included. Uncached, `miss` and `decide_super_send` check it
        // before `act` (`Mutator::check_super_handler_slot`).
        Resolved::Slot {
            chain: Chain::SuperDoesNotUnderstand,
            ..
        } => return None,
        Resolved::Slot {
            kind, field, level, ..
        } => Target::Slot {
            field: u32::try_from(*field).ok()?,
            kind: *kind,
            chain,
            level: *level,
            recorded_guard: slot_guard(&mutator.heap, chain, *key.receiver, *level),
        },
        Resolved::NestedClass {
            mixin,
            declaring_class,
            ..
        } => Target::NestedClass {
            field: nested_field(mutator, chain, key, mixin),
            level: levels_between(&mutator.heap, start?, *declaring_class)?,
            chain,
            recorded: Rc::new(NestedClassRecord {
                mixin: mixin.clone(),
                recorded_guard: nested_guard(mutator, chain, key),
            }),
        },
        Resolved::Primitive {
            primitive, level, ..
        } => Target::Primitive {
            primitive: *primitive,
            level: levels_between(&mutator.heap, start?, *level)?,
            chain,
        },
        Resolved::Factory { code, .. } => Target::Factory {
            code: code.clone(),
            chain,
        },
        Resolved::Unhandled => return None,
    })
}

/// The hidden slot a nested-class entry records: its index in the layout
/// of the application the entry's guard names, which is the one a hit can
/// rely on. A public or protected guard is the receiver's own dispatch id,
/// a private one N's application, and a `super` one S's
/// (`sends::super_start`). A hidden slot's index is the same in every
/// application over the one that declares it, since an application's
/// `nested_slot` extends its superclass application's, and the
/// declaration a `super` send finds lies in S's chain: so its index is S's,
/// which every receiver whose chain contains S shares (`materialize` checks
/// that the receiver has the running class's application).
fn nested_field<'gc>(
    mutator: &Mutator<'gc>,
    chain: Chain,
    key: SendKey<'_, 'gc>,
    mixin: &Rc<Mixin>,
) -> u32 {
    let class = match chain {
        Chain::Private => key.lexical_class,
        Chain::Super => key.superclass,
        _ => Some(mutator.class_of(*key.receiver)),
    };
    class
        .and_then(|class| super::nested::hidden_slot_index(mutator, class, mixin))
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(super::nested::NO_CACHED_FIELD)
}

/// The guard a nested-class entry records: the dispatch id `materialize`
/// lets take the hidden slot `nested_field` decided without the receiver
/// -- the key's, N's application, on a private site, and the running
/// class's instances' on a `super` one -- when the receiver the entry is
/// filled for has it, so that a hit on that receiver's application takes
/// the slot in the stub with one compare; `DispatchId::NONE` otherwise,
/// and on a public or protected site, whose guard is the receiver's own
/// already.
fn nested_guard<'gc>(mutator: &Mutator<'gc>, chain: Chain, key: SendKey<'_, 'gc>) -> DispatchId {
    let required = match chain {
        Chain::Private => Some(key.guard),
        Chain::Super => key
            .current_class
            .map(|current_class| mutator.heap.class_dispatch_ids(current_class).instances),
        _ => None,
    };
    match required {
        Some(required)
            if required != DispatchId::NONE
                && mutator.heap.dispatch_id(*key.receiver) == required =>
        {
            required
        }
        _ => DispatchId::NONE,
    }
}

/// The guard a slot entry records: the receiver's own, for a private or
/// super site whose receiver has `level` -- so a hit on that receiver's
/// application passes `Mutator::slot_level_holds` with one compare -- and
/// `DispatchId::NONE` otherwise, so an entry never holds a guard for a
/// receiver without the level. A public or protected entry's guard is the
/// receiver's own dispatch id already, and `act` checks nothing for it.
fn slot_guard<'gc>(
    heap: &Heap<'gc>,
    chain: Chain,
    receiver: Value<'gc>,
    level: ApplicationIndex,
) -> DispatchId {
    match chain {
        Chain::Private | Chain::Super if heap.receiver_has_level(receiver, level) => {
            heap.dispatch_id(receiver)
        }
        _ => DispatchId::NONE,
    }
}

/// The `Resolved` an entry's target names for this send, with the base a
/// method's activation takes, or `None` when a step up does not exist,
/// which makes the send a miss. Takes the target by value, so that a
/// method's `Rc` moves into the step rather than being counted twice.
#[inline(always)]
fn materialize<'gc>(
    mutator: &mut Mutator<'gc>,
    target: Target,
    key: SendKey<'_, 'gc>,
) -> Option<(Resolved<'gc>, FeedbackBase)> {
    Some(match target {
        Target::Method {
            method,
            feedback_base,
            level,
            chain,
        } => {
            let start = chain_start(mutator, chain, key)?;
            let defining_class = level_above(&mutator.heap, start, level)?;
            (
                Resolved::Method {
                    method,
                    defining_class,
                    chain,
                },
                feedback_base,
            )
        }
        Target::Slot {
            field,
            kind,
            chain,
            level,
            recorded_guard,
        } => (
            Resolved::Slot {
                kind,
                field: field as usize,
                chain,
                level,
                recorded_guard,
            },
            FeedbackBase::NOT_ASSIGNED,
        ),
        Target::NestedClass {
            recorded,
            field,
            level,
            chain,
        } => {
            let mixin = recorded_mixin(recorded);
            let start = chain_start(mutator, chain, key)?;
            let declaring_class = level_above(&mutator.heap, start, level)?;
            // The field is the guard's application's, which is the
            // receiver's on a public or protected site; on a private one
            // only a receiver of exactly that application may take it, and
            // on a `super` one only a receiver of the running class's
            // application, whose chain contains S -- a recorded guard as
            // the slot index's, decided without the receiver, needs. Any
            // other takes the accessor's lookup.
            let receiver_has = |guard: DispatchId| mutator.heap.dispatch_id(*key.receiver) == guard;
            let field = match chain {
                Chain::Private if !receiver_has(key.guard) => super::nested::NO_CACHED_FIELD,
                Chain::Super
                    if !key.current_class.is_some_and(|current_class| {
                        receiver_has(mutator.heap.class_dispatch_ids(current_class).instances)
                    }) =>
                {
                    super::nested::NO_CACHED_FIELD
                }
                _ => field,
            };
            (
                Resolved::NestedClass {
                    mixin,
                    declaring_class,
                    chain,
                    field,
                },
                FeedbackBase::NOT_ASSIGNED,
            )
        }
        Target::Primitive {
            primitive,
            level,
            chain,
        } => {
            let start = chain_start(mutator, chain, key)?;
            let level = level_above(&mutator.heap, start, level)?;
            (
                Resolved::Primitive {
                    primitive,
                    level,
                    chain,
                },
                FeedbackBase::NOT_ASSIGNED,
            )
        }
        // §6.3 instantiates the class object the factory message was sent
        // to, so the entry records no level: the class a hit instantiates is
        // the receiver, and the guard -- its metaclass's instances id --
        // names the application whose own method table held the entry
        // (`resolve::resolved_for` records nothing found anywhere else). A
        // receiver with that id is a class object of that metaclass's
        // declaration, so a hit reaches what a miss would -- the entry's
        // body too, which comes from the entry, for a hit and a miss alike.
        Target::Factory { code, chain } => match key.receiver.as_object() {
            Some(class_object) => (
                Resolved::Factory {
                    level: class_object,
                    code,
                    chain,
                },
                FeedbackBase::NOT_ASSIGNED,
            ),
            _ => return None,
        },
        // Site states are guarded by `VACANT`, which no receiver has, so a
        // guard that matched never names one; and no send's site holds an
        // initializer's decision.
        Target::Vacant
        | Target::Polymorphic { .. }
        | Target::Megamorphic { .. }
        | Target::Initializer { .. } => return None,
    })
}

/// The declaration a nested-class entry's record holds, the record
/// released: out of line, since the release's drop of a last reference --
/// a record whose entry a collection or an install vacated meanwhile --
/// inlined into every cached send grew `vm::run` past its instruction
/// budget (`xtask/src/codegen.rs`).
#[inline(never)]
fn recorded_mixin(recorded: Rc<NestedClassRecord>) -> Rc<Mixin> {
    Rc::clone(&recorded.mixin)
}

/// The key of an explicit-receiver send to `receiver` (§5.5): its guard
/// the receiver's own dispatch id. The one place that builds it, for
/// `send_public` and the miss leaf's `decide_at`.
#[inline(always)]
fn public_key<'send, 'gc>(heap: &Heap<'gc>, receiver: &'send Value<'gc>) -> SendKey<'send, 'gc> {
    SendKey {
        guard: heap.dispatch_id(*receiver),
        rule: CacheRule::Public,
        receiver,
        lexical_class: None,
        superclass: None,
        current_class: None,
    }
}

/// An explicit-receiver send (§5.5), cached (`docs/design/dispatch.md`, "A
/// send, step by step"), in the run loop's instantiation `Mode`
/// (`Mutator::act`), as every send kind's path below is: the counting
/// one notes what the cache answered (`interpreter::counting`).
#[inline(always)]
pub(crate) fn send_public<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
    receiver: Value<'gc>,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let Some(index) = site_index(feedback_base, family_size, site) else {
        return mutator.decide_send_in::<Mode>(receiver, selector, arguments);
    };
    let key = public_key(&mutator.heap, &receiver);
    cached::<Mode>(
        mutator,
        index,
        key,
        selector,
        arguments,
        // `Public` carries no payload, so `miss` never calls this: a
        // zero-sized closure `cached`/`miss` never invoke, kept because
        // splitting them by send kind (an enum, a trait, or a duplicated
        // `miss`) would cost more than this one line does.
        |_mutator| None,
        |mutator, _| mutator.resolve_public(receiver, selector),
    )
}

/// A lexical send's cached site and its §5.9 privacy, `None` while the
/// site is vacant -- or `None` for an uncached send: the one place that
/// decides them, for `send_lexical` and the miss leaf's `decide_at`. A
/// body-less declaration's own code runs once per instantiation of its
/// class and starts its walk from the declaration's scope: it runs
/// uncached, so that every cached send starts at its class.
#[inline(always)]
fn lexical_site(
    caches: &InlineCaches,
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
    declaration_code: bool,
) -> Option<(usize, Option<bool>)> {
    site_index(feedback_base, family_size, site)
        .filter(|_| !declaration_code)
        .and_then(|index| {
            caches
                .sites
                .get(index)
                .map(|entry| (index, entry.target.site_privacy()))
        })
}

/// The enclosing object a cached lexical send of `activation` at lexical
/// `depth` is sent to, and where its walk started -- decided by
/// `sends::lexical_origin`, for the uncached path and this one.
#[inline(always)]
fn lexical_receiver<'gc>(
    heap: &Heap<'gc>,
    activation: ActivationReference,
    depth: u16,
) -> (Value<'gc>, LexicalOrigin<'gc>) {
    let (self_value, origin) = super::sends::lexical_origin(heap, activation, false);
    let enclosing = dispatch::kth_enclosing_object(heap, self_value, origin, depth);
    (enclosing, origin)
}

/// The key of a lexical send to `enclosing` at a site whose privacy is
/// decided: N's application for a private site, `o`'s otherwise, so a
/// non-private *hit* still never computes N -- `miss` only calls its
/// `lexical_of` closure on an actual miss, once N is needed for the
/// `Lexical` rule's payload (`docs/design/dispatch.md`, "3b -- The
/// caches").
#[inline(always)]
fn lexical_key<'send, 'gc>(
    heap: &Heap<'gc>,
    enclosing: &'send Value<'gc>,
    origin: LexicalOrigin<'gc>,
    depth: u16,
    private: bool,
) -> SendKey<'send, 'gc> {
    if private {
        let lexical_class = dispatch::kth_lexical_class(heap, origin, depth);
        SendKey {
            guard: lexical_dispatch_id(heap, lexical_class),
            rule: CacheRule::LexicalPrivate,
            receiver: enclosing,
            lexical_class,
            superclass: None,
            current_class: None,
        }
    } else {
        SendKey {
            guard: heap.dispatch_id(*enclosing),
            // A placeholder payload: `miss` fills it in only on a genuine
            // miss, so a monomorphic hit still never computes N.
            rule: CacheRule::Lexical(DispatchId::NONE),
            receiver: enclosing,
            lexical_class: None,
            superclass: None,
            current_class: None,
        }
    }
}

/// N for a lexical send's `Lexical` payload, which `miss` asks only on a
/// genuine miss. The closure borrows the send's locals, as one written in
/// place would, so that handing it to `miss` copies a pointer rather than
/// the walk's origin.
#[inline(always)]
fn lexical_class_of<'send, 'gc>(
    origin: &'send LexicalOrigin<'gc>,
    depth: &'send u16,
) -> impl FnOnce(&Mutator<'gc>) -> Option<ClassReference<'gc>> + 'send {
    move |mutator| dispatch::kth_lexical_class(&mutator.heap, *origin, *depth)
}

/// A lexical send's lookup, handed N where the miss already knows it;
/// borrowing as `lexical_class_of` does.
#[inline(always)]
fn resolve_lexical_send<'send, 'gc>(
    enclosing: &'send Value<'gc>,
    origin: &'send LexicalOrigin<'gc>,
    depth: &'send u16,
    selector: &'send Symbol,
) -> impl FnOnce(&mut Mutator<'gc>, LexicalClass<'gc>) -> Resolved<'gc> + 'send {
    move |mutator, known_lexical_class| {
        let lexical_class = match known_lexical_class {
            LexicalClass::Known(lexical_class) => lexical_class,
            LexicalClass::NotComputed => {
                dispatch::kth_lexical_class(&mutator.heap, *origin, *depth)
            }
        };
        mutator.resolve_lexical(*enclosing, lexical_class, *selector)
    }
}

/// A lexical send (§5.7-§5.9), cached. The site's privacy, decided when it
/// was first filled, chooses the guard (`lexical_key`).
#[expect(
    clippy::too_many_arguments,
    reason = "the site, its guard and the closures that decide a miss are passed separately so the hit path builds nothing"
)]
#[inline(always)]
pub(crate) fn send_lexical<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
    depth: u16,
    declaration_code: bool,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let Some((index, privacy)) = lexical_site(
        &mutator.caches,
        feedback_base,
        family_size,
        site,
        declaration_code,
    ) else {
        return decide_lexical_send::<Mode>(
            mutator,
            activation,
            depth,
            declaration_code,
            selector,
            arguments,
        );
    };
    let (enclosing, origin) = lexical_receiver(&mutator.heap, activation, depth);
    let Some(private) = privacy else {
        return send_lexical_first::<Mode>(
            mutator, index, enclosing, origin, depth, selector, arguments,
        );
    };
    let key = lexical_key(&mutator.heap, &enclosing, origin, depth, private);
    cached::<Mode>(
        mutator,
        index,
        key,
        selector,
        arguments,
        lexical_class_of(&origin, &depth),
        resolve_lexical_send(&enclosing, &origin, &depth, &selector),
    )
}

/// N's application (`kth_lexical_class`'s class, by its `instances` dispatch
/// id) for the `Lexical` rule's payload, `DispatchId::NONE` where the
/// lexical chain does not reach that far.
#[inline(always)]
fn lexical_dispatch_id<'gc>(
    heap: &Heap<'gc>,
    lexical_class: Option<ClassReference<'gc>>,
) -> DispatchId {
    lexical_class.map_or(DispatchId::NONE, |class| {
        heap.class_dispatch_ids(class).instances
    })
}

/// A vacant lexical site's first send: `decided_lexical_first`'s
/// decision, acted on.
#[inline(never)]
fn send_lexical_first<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    index: usize,
    enclosing: Value<'gc>,
    origin: LexicalOrigin<'gc>,
    depth: u16,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let (resolved, base, _, looked_up) = decided_lexical_first(
        mutator,
        Sender::Running,
        index,
        enclosing,
        origin,
        depth,
        selector,
    );
    if Mode::COUNTING {
        let outcome = if looked_up {
            SendOutcome::Miss
        } else {
            SendOutcome::GlobalHit
        };
        counting::note_send_outcome(mutator, outcome);
    }
    mutator.act_with_base::<Mode>(resolved, base, enclosing, selector, arguments)
}

/// A vacant lexical site's first decision, for `send_lexical_first` and
/// the miss leaf's `decide_at`, with the guard the site's entry is found
/// under and whether the lookup decided it, which the profile tells from
/// a global cache's answer (`interpreter::counting`). Whether §5.9's private rule applies is not known until N is:
/// §5.9's private rule depends only on N and the selector, never on `o`,
/// so once N's application is the `Lexical` rule's payload, a match there
/// is right regardless of which site left it -- and the two rows this
/// checks, `LexicalPrivate` keyed by N alone and `Lexical` keyed by (`o`,
/// N), are the only ones N's decision could have filled. Only a genuine
/// miss on both falls to resolving here, recorded under the key its
/// privacy chooses.
fn decided_lexical_first<'gc>(
    mutator: &mut Mutator<'gc>,
    sender: Sender<'_>,
    index: usize,
    enclosing: Value<'gc>,
    origin: LexicalOrigin<'gc>,
    depth: u16,
    selector: Symbol,
) -> (Resolved<'gc>, FeedbackBase, DispatchId, bool) {
    let lexical_class = dispatch::kth_lexical_class(&mutator.heap, origin, depth);
    let lexical_id = lexical_dispatch_id(&mutator.heap, lexical_class);
    if lexical_id != DispatchId::NONE {
        let private_key = SendKey {
            guard: lexical_id,
            rule: CacheRule::LexicalPrivate,
            receiver: &enclosing,
            lexical_class,
            superclass: None,
            current_class: None,
        };
        if let Some((resolved, base)) = global_found(mutator, index, private_key, selector) {
            return (resolved, base, lexical_id, false);
        }
    }
    let guard = mutator.heap.dispatch_id(enclosing);
    if guard != DispatchId::NONE {
        let public_key = SendKey {
            guard,
            rule: CacheRule::Lexical(lexical_id),
            receiver: &enclosing,
            lexical_class: None,
            superclass: None,
            current_class: None,
        };
        if let Some((resolved, base)) = global_found(mutator, index, public_key, selector) {
            return (resolved, base, guard, false);
        }
    }
    let resolved = mutator.resolve_lexical(enclosing, lexical_class, selector);
    let private = resolved.chain() == Some(Chain::Private);
    let (guard, rule) = if private {
        (lexical_id, CacheRule::LexicalPrivate)
    } else {
        (guard, CacheRule::Lexical(lexical_id))
    };
    let key = SendKey {
        guard,
        rule,
        receiver: &enclosing,
        lexical_class,
        superclass: None,
        current_class: None,
    };
    fill(mutator, sender, index, key, selector, &resolved);
    (resolved, FeedbackBase::NOT_ASSIGNED, guard, true)
}

/// `key`'s global-cache row materialized, the still-vacant site `index`
/// advanced to it; `None` on a miss, which leaves the site untouched for
/// the caller to resolve instead.
fn global_found<'gc>(
    mutator: &mut Mutator<'gc>,
    index: usize,
    key: SendKey<'_, 'gc>,
    selector: Symbol,
) -> Option<(Resolved<'gc>, FeedbackBase)> {
    let target = mutator
        .caches
        .global_get(key.guard, selector, key.rule)
        .cloned()?;
    let found = materialize(mutator, target.clone(), key)?;
    let cell = cell_for(mutator, key, &target);
    let transition =
        mutator
            .caches
            .advance(index, key.guard, target, key.private(), cell, &mutator.jit);
    if let Some(transition) = transition
        && mutator.jit.tracer.traces(TraceCategory::Caches)
    {
        record_transition(mutator, index, transition, selector, *key.receiver);
    }
    Some(found)
}

/// A `super` send's cached site, the current class of the code it is in,
/// which `current_class` finds once the send is known to be cached, and S
/// (`sends::super_start`): the one place that decides them, for
/// `send_super` and the miss leaf's `decide_at`. `None` for an uncached
/// site, and where there is no current class or no superclass, whose
/// errors the uncached path raises.
#[inline(always)]
fn super_site<'gc>(
    mutator: &Mutator<'gc>,
    current_class: impl FnOnce(&Heap<'gc>) -> Option<ClassReference<'gc>>,
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
) -> Option<(usize, ClassReference<'gc>, ClassReference<'gc>)> {
    site_index(feedback_base, family_size, site).and_then(|index| {
        let current_class = current_class(&mutator.heap)?;
        let superclass = super::sends::super_start(&mutator.heap, current_class)?;
        Some((index, current_class, superclass))
    })
}

/// The key of a `super` send of `self_value`, keyed by S's application:
/// everything §5.10 finds, and the step `level_above` takes from S on a
/// hit, is a function of S alone.
#[inline(always)]
fn super_key<'send, 'gc>(
    heap: &Heap<'gc>,
    self_value: &'send Value<'gc>,
    current_class: ClassReference<'gc>,
    superclass: ClassReference<'gc>,
) -> SendKey<'send, 'gc> {
    SendKey {
        guard: heap.class_dispatch_ids(superclass).instances,
        rule: CacheRule::Super,
        receiver: self_value,
        lexical_class: None,
        superclass: Some(superclass),
        current_class: Some(current_class),
    }
}

/// A `super` send (§5.10), cached, keyed by S's application
/// (`super_key`). A body-less declaration's own code is cached like any
/// other: its S is its class object's superclass, as every code's is. Its
/// two errors are raised by the uncached path, which is where a send
/// without a `current_class` or a superclass goes.
#[inline(always)]
pub(crate) fn send_super<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    feedback_base: FeedbackBase,
    family_size: u32,
    site: CallSite,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let Some((index, current_class, superclass)) = super_site(
        mutator,
        #[inline(always)]
        |heap| heap.activation_current_class(activation),
        feedback_base,
        family_size,
        site,
    ) else {
        return decide_super_send::<Mode>(mutator, activation, selector, arguments);
    };
    let self_value = mutator.heap.activation_receiver(activation);
    let key = super_key(&mutator.heap, &self_value, current_class, superclass);
    cached::<Mode>(
        mutator,
        index,
        key,
        selector,
        arguments,
        // `Super` carries no payload either -- see `send_public`'s copy of
        // this closure for why it stays rather than being split out.
        |_mutator| None,
        |mutator, _| mutator.resolve_super(superclass, selector),
    )
}

/// What a miss already knows of a lexical send's N when it falls to the
/// lookup, so that N is computed once.
#[derive(Clone, Copy)]
enum LexicalClass<'gc> {
    /// Nothing needed N yet -- every `Public` and `Super` send, and a
    /// `Lexical` one whose guard has no id.
    NotComputed,
    /// N as computed: the class `depth` levels out, or `None` where the
    /// lexical chain does not reach that far.
    Known(Option<ClassReference<'gc>>),
}

/// The target of the site's own entry for `key`'s guard: a monomorphic
/// hit once `materialize` finds its step up, or `None`. It answers the
/// target rather than its `Resolved`, so that the caller materializes
/// and acts where the `Resolved` is consumed: a `Resolved` answered out
/// of here is handed back through memory and tested again before
/// `act_with_base`, on the hit path of every send.
#[inline(always)]
fn site_target(mutator: &Mutator<'_>, index: usize, guard: DispatchId) -> Option<Target> {
    let entry = mutator.caches.sites.get(index)?;
    (entry.guard == guard).then(|| entry.target.clone())
}

/// A monomorphic hit, or everything else out of line. `lexical_of` answers
/// N, for the `Lexical` rule's payload; it is never called here, only handed
/// to `miss`, so a hit costs nothing for it.
#[inline(always)]
fn cached<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    index: usize,
    key: SendKey<'_, 'gc>,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
    lexical_of: impl FnOnce(&Mutator<'gc>) -> Option<ClassReference<'gc>>,
    resolve: impl FnOnce(&mut Mutator<'gc>, LexicalClass<'gc>) -> Resolved<'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    if let Some(target) = site_target(mutator, index, key.guard)
        && let Some((resolved, base)) = materialize(mutator, target, key)
    {
        if Mode::COUNTING {
            counting::note_send_outcome(mutator, SendOutcome::Hit);
        }
        return mutator.act_with_base::<Mode>(resolved, base, *key.receiver, selector, arguments);
    }
    miss::<Mode>(
        mutator,
        index,
        key.guard,
        key.rule,
        *key.receiver,
        key.lexical_class,
        key.superclass,
        key.current_class,
        selector,
        arguments,
        lexical_of,
        resolve,
    )
}

/// `decided_miss`'s decision, acted on. Out of line so that a monomorphic
/// hit keeps its registers; not `#[cold]`, since a polymorphic hit comes
/// through here. It takes its key's parts rather than the key: a key
/// handed over whole is handed over through memory, and the sender then
/// builds it in memory where it is made -- before the guard's compare,
/// on the hit path of every send, the receiver's word spilled for the
/// key's reference to it -- where its parts, in registers until this
/// call, are stored only on the miss (`cargo xtask gates codegen`).
#[expect(
    clippy::too_many_arguments,
    reason = "the key's parts are passed one by one so that the hit path builds no key in memory"
)]
#[inline(never)]
fn miss<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    index: usize,
    guard: DispatchId,
    rule: CacheRule,
    receiver: Value<'gc>,
    lexical_class: Option<ClassReference<'gc>>,
    superclass: Option<ClassReference<'gc>>,
    current_class: Option<ClassReference<'gc>>,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
    lexical_of: impl FnOnce(&Mutator<'gc>) -> Option<ClassReference<'gc>>,
    resolve: impl FnOnce(&mut Mutator<'gc>, LexicalClass<'gc>) -> Resolved<'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let key = SendKey {
        guard,
        rule,
        receiver: &receiver,
        lexical_class,
        superclass,
        current_class,
    };
    decided_miss(
        mutator,
        Sender::Running,
        index,
        key,
        selector,
        lexical_of,
        resolve,
        #[inline(always)]
        |mutator, resolved, base, global| {
            if Mode::COUNTING {
                let outcome = if global {
                    SendOutcome::GlobalHit
                } else {
                    SendOutcome::PolymorphicHit
                };
                counting::note_send_outcome(mutator, outcome);
            }
            mutator.act_with_base::<Mode>(resolved, base, receiver, selector, arguments)
        },
        |mutator, resolved| {
            if Mode::COUNTING {
                counting::note_send_outcome(mutator, SendOutcome::Miss);
            }
            mutator.check_super_handler_slot(&resolved, receiver)?;
            mutator.act::<Mode>(resolved, receiver, selector, arguments)
        },
    )
}

/// A send's decision past its site's own entry, for `miss` and the miss
/// leaf's `decided`: the site's polymorphic block, then the global cache,
/// then `resolve`, whose answer is recorded in both. `lexical_of` is
/// called at most once, only once a miss is certain and the `Lexical`
/// rule's payload is actually needed -- and not at all for a `Public` or
/// `Super` key, whose rule has no payload to fill. `resolve` is handed N
/// where it is already known -- a private key's, or the payload's -- so
/// that a lexical miss computes it once. Only a resolution can be a
/// `super` `doesNotUnderstand:` slot handler, which is never recorded, so
/// that `miss`'s check of it after any of the three is the uncached
/// send's.
///
/// What is decided goes on where it is found rather than back as a
/// value: a hit in the block or the global cache to `hit`, told which by
/// its last argument (`true` for the global cache's), which the profile
/// counts apart (`interpreter::counting`), a lookup's resolution to
/// `resolved`, so that `miss` acts at each, as the
/// interpreter's send did before the miss leaf shared the decision. A
/// resolution carried back through one join was copied through memory on
/// every polymorphic and megamorphic hit, read back wider than it was
/// written, a store-forwarding stall that cost DeltaBlue 5% with the JIT
/// off.
#[expect(
    clippy::too_many_arguments,
    reason = "the key, the two lookups it may need and the two places a decision goes on, each a closure the caller's send inlines"
)]
#[inline(always)]
fn decided_miss<'gc, Answer>(
    mutator: &mut Mutator<'gc>,
    sender: Sender<'_>,
    index: usize,
    mut key: SendKey<'_, 'gc>,
    selector: Symbol,
    lexical_of: impl FnOnce(&Mutator<'gc>) -> Option<ClassReference<'gc>>,
    resolve: impl FnOnce(&mut Mutator<'gc>, LexicalClass<'gc>) -> Resolved<'gc>,
    hit: impl FnOnce(&mut Mutator<'gc>, Resolved<'gc>, FeedbackBase, bool) -> Answer,
    resolved: impl FnOnce(&mut Mutator<'gc>, Resolved<'gc>) -> Answer,
) -> Answer {
    let mut known_lexical_class = if key.private() {
        LexicalClass::Known(key.lexical_class)
    } else {
        LexicalClass::NotComputed
    };
    if key.guard != DispatchId::NONE {
        if let Some(target) = mutator.caches.polymorphic_hit(index, key.guard)
            && let Some((found, base)) = materialize(mutator, target, key)
        {
            return hit(mutator, found, base, false);
        }
        if let CacheRule::Lexical(ref mut lexical) = key.rule {
            let lexical_class = lexical_of(mutator);
            *lexical = lexical_dispatch_id(&mutator.heap, lexical_class);
            known_lexical_class = LexicalClass::Known(lexical_class);
        }
        let global = mutator
            .caches
            .global_get(key.guard, selector, key.rule)
            .cloned();
        if let Some(target) = global
            && let Some((found, base)) = materialize(mutator, target.clone(), key)
        {
            let cell = cell_for(mutator, key, &target);
            let transition =
                mutator
                    .caches
                    .advance(index, key.guard, target, key.private(), cell, &mutator.jit);
            if let Some(transition) = transition
                && mutator.jit.tracer.traces(TraceCategory::Caches)
            {
                record_transition(mutator, index, transition, selector, *key.receiver);
            }
            return hit(mutator, found, base, true);
        }
    }
    let found = resolve(mutator, known_lexical_class);
    fill(mutator, sender, index, key, selector, &found);
    resolved(mutator, found)
}

/// Records site `index`'s `transition` at a miss of a send of `selector`
/// to `receiver`, its body the family's root and its receiver named now,
/// qualified as every class is, so that the pending event holds no
/// handle. Out of line and cold: only a traced transition comes here. A
/// transition the miss leaf made waits in the queue, as every leaf's
/// event does, for the next safepoint or host return.
#[cold]
#[inline(never)]
fn record_transition<'gc>(
    mutator: &mut Mutator<'gc>,
    index: usize,
    (before, after): (SiteState, SiteState),
    selector: Symbol,
    receiver: Value<'gc>,
) {
    let class = mutator.class_of(receiver);
    let receiver = mutator
        .heap
        .class_application(class)
        .and_then(|application| {
            crate::debugger::metadata::again::qualified_name(mutator, &application.mixin)
        })
        .unwrap_or_else(|| mutator.heap.class_display_name(class));
    let (body, site) = match mutator.caches.family_of_site(index) {
        Some((code, number)) => (Some(code), number),
        None => (None, mutator.caches.loose_site_number(index)),
    };
    mutator.jit.tracer.record(Pending::about_body(
        TraceCategory::Caches,
        body,
        PendingKind::CacheTransition {
            before,
            after,
            selector,
            site,
            receiver,
        },
    ));
}

/// Vacates every inline cache (`InlineCaches::invalidate`) for `cause`,
/// traced as one event about no body, so that the `vacant->monomorphic`
/// transitions that follow have their reason.
pub(crate) fn vacate_every_cache(mutator: &mut Mutator<'_>, cause: VacateCause) {
    mutator.caches.invalidate();
    trace_vacated(mutator, cause);
}

/// Vacates the entries an install made stale
/// (`InlineCaches::forget_stale`), traced as one event about no body for
/// `VacateCause::Edit`, so that the transitions of the sites it vacated
/// have their reason and an install is never silent in the trace.
pub(crate) fn vacate_stale(mutator: &mut Mutator<'_>, stale: &crate::heap::reclaim::StaleIds) {
    mutator.caches.forget_stale(stale);
    trace_vacated(mutator, VacateCause::Edit);
}

/// Records the caches' vacating for `cause`, when the trace takes the
/// `caches` category.
fn trace_vacated(mutator: &mut Mutator<'_>, cause: VacateCause) {
    if mutator.jit.tracer.traces(TraceCategory::Caches) {
        mutator.jit.tracer.record(Pending::about_body(
            TraceCategory::Caches,
            None,
            PendingKind::CachesVacated { cause },
        ));
    }
}

/// What the miss leaf answers machine code for a send its cell did not
/// decide (`decide_at`).
pub(crate) enum MissAnswer {
    /// Jump to this address, the callee's machine entry, its receiver and
    /// current class handed over in the machine words
    /// (`Heap::hand_machine_callee`).
    Enter(u64),
    /// Jump to this address, the stub that runs the target, its receiver
    /// handed over (`Heap::hand_machine_receiver`).
    EnterStub(u64),
    /// Refuse the call: the interpreter runs the send. Machine code refuses
    /// it alike for every reason; the profile tells them apart.
    Refuse(MissOutcome),
}

impl MissAnswer {
    /// The address machine code jumps to, 0 to refuse the call.
    pub(crate) fn address(&self) -> u64 {
        match self {
            MissAnswer::Enter(address) | MissAnswer::EnterStub(address) => *address,
            MissAnswer::Refuse(_) => 0,
        }
    }

    /// What the answer was, as the profile counts it.
    pub(crate) fn outcome(&self) -> MissOutcome {
        match self {
            MissAnswer::Enter(_) => MissOutcome::Entered,
            MissAnswer::EnterStub(_) => MissOutcome::EnteredStub,
            MissAnswer::Refuse(outcome) => *outcome,
        }
    }
}

/// The address the compiled send at `program_counter` of `activation`
/// calls through its cells for its receiver, and the receiver's dispatch
/// id: its site's own cell's entry, or, at a polymorphic or a megamorphic
/// site, the entry the site's block or the global cache holds for the
/// send's key, as the stub the site's cell names looks it up -- `None`
/// where nothing holds it, and for a send without a cell. Read for the
/// profile at a refused push (`jit::declined_stub`), it changes nothing:
/// no entry promoted, no cell written.
#[cfg(ns_jit)]
pub(crate) fn entry_called_at<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
    program_counter: u32,
) -> (Option<u64>, Option<DispatchId>) {
    let (named, receiver) = named_at(mutator, activation, program_counter);
    (named.map(|(_, entry)| entry), receiver)
}

/// Whether the send at `program_counter` of `activation` calls a builtin
/// operation: a method that forwards to a row of the VM mirror, or a primitive
/// that is one. Asks the entry the send's cells name, as `entry_called_at`
/// does, which the call that machine code just left went through or the miss
/// leaf wrote, so that nothing is decided again.
///
/// What refuses decides. `value` and its kin alone can be refused by something
/// other than the operation itself, the push of the block: for a wrong count of
/// arguments, for want of room or at the depth limit, as any method's. Every
/// other refusal or exit is the operation's own: its machine code or its leaf
/// declined, it left an error to the interpreter, or the run loop runs it.
/// `valueWithArguments:` is among these: its list is the operation's argument,
/// so that where the push of its block is refused, for a list of another length
/// too, the operation is what is left to the interpreter.
#[cfg(ns_jit)]
#[cold]
pub(crate) fn calls_a_row_at(
    mutator: &Mutator<'_>,
    activation: ActivationReference,
    program_counter: u32,
) -> bool {
    use crate::builtins::primitive::{BlockPrimitive, mirror_entry};
    use crate::mixin::MethodFastPath;

    let (named, _) = named_at(mutator, activation, program_counter);
    let primitive = match named.and_then(|(cell, _)| mutator.caches.target_of(cell)) {
        Some(Target::Method { method, chain, .. })
            if !matches!(
                chain,
                Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand
            ) =>
        {
            match method.fast_path() {
                Some(MethodFastPath::Mirror(row)) => mirror_entry(row).primitive,
                _ => return false,
            }
        }
        Some(Target::Primitive { primitive, .. }) => *primitive,
        _ => return false,
    };
    primitive != Primitive::Block(BlockPrimitive::Value)
}

/// The cell the send at `program_counter` of `activation` calls through and the
/// address it holds, and the receiver's dispatch id, as `entry_called_at` says.
#[cfg(ns_jit)]
fn named_at<'gc>(
    mutator: &Mutator<'gc>,
    activation: ActivationReference,
    program_counter: u32,
) -> (Option<(cells::CellOf, u64)>, Option<DispatchId>) {
    use cells::CellOf;

    let heap = &mutator.heap;
    let code = heap.activation_code(activation);
    let feedback_base = heap.activation_feedback_base(activation);
    let family_size = code.family_size;
    let Some(CachedSend {
        kind,
        selector,
        call_site,
        ..
    }) = code.cached_send(program_counter as usize)
    else {
        return (None, None);
    };
    let application_word = |class: Option<ClassReference<'gc>>| {
        class
            .and_then(|class| heap.class_application_word(class))
            .unwrap_or(VACANT_GUARD)
    };
    // The site, the key's guard and rule, the word its cells compare a
    // receiver's guard with (`cell_for`), and the receiver.
    let keyed = match kind {
        CachedSendKind::Public {
            receiver: receiver_register,
        } => site_index(feedback_base, family_size, call_site).and_then(|index| {
            let receiver = heap.activation_held(activation, receiver_register)?;
            let guard = heap.dispatch_id(receiver);
            let key = (guard, CacheRule::Public, u64::from(guard.bits()));
            Some((index, Some(key), receiver))
        }),
        CachedSendKind::Lexical { depth } => lexical_site(
            &mutator.caches,
            feedback_base,
            family_size,
            call_site,
            code.is_declaration_code(),
        )
        .map(|(index, privacy)| {
            let (enclosing, origin) = lexical_receiver(heap, activation, depth);
            // A site whose privacy is undecided has never been filled.
            let key = privacy.map(|private| {
                let key = lexical_key(heap, &enclosing, origin, depth, private);
                if private {
                    (
                        key.guard,
                        CacheRule::LexicalPrivate,
                        application_word(key.lexical_class),
                    )
                } else {
                    let lexical_class = dispatch::kth_lexical_class(heap, origin, depth);
                    (
                        key.guard,
                        CacheRule::Lexical(lexical_dispatch_id(heap, lexical_class)),
                        u64::from(key.guard.bits()),
                    )
                }
            });
            (index, key, enclosing)
        }),
        CachedSendKind::Super => {
            let current_class = |heap: &Heap<'gc>| heap.activation_current_class(activation);
            super_site(
                mutator,
                current_class,
                feedback_base,
                family_size,
                call_site,
            )
            .map(|(index, current_class, superclass)| {
                let self_value = heap.activation_receiver(activation);
                let key = super_key(heap, &self_value, current_class, superclass);
                (
                    index,
                    Some((
                        key.guard,
                        CacheRule::Super,
                        application_word(Some(superclass)),
                    )),
                    self_value,
                )
            })
        }
    };
    let Some((index, key, receiver)) = keyed else {
        return (None, None);
    };
    let receiver = Some(heap.dispatch_id(receiver));
    let caches = &mutator.caches;
    let entry = match (caches.sites.get(index).map(|site| &site.target), key) {
        (Some(Target::Polymorphic { block, .. }), Some((_, _, guard_word))) => (0
            ..POLYMORPHIC_WIDTH)
            .map(|slot| (slot, caches.cells.block_cell(*block, slot)))
            .find(|(_, cell)| cell.guard == guard_word)
            .map(|(slot, cell)| {
                let block = *block as usize;
                (CellOf::Block { block, slot }, cell.entry)
            }),
        (Some(Target::Megamorphic { .. }), Some((guard, rule, _))) => {
            let first = caches.global.group(guard, selector, rule);
            (first..first + 2)
                .find(|slot| {
                    caches
                        .global
                        .entries
                        .get(*slot)
                        .is_some_and(|entry| entry.holds(guard, selector, rule))
                })
                .map(|slot| (CellOf::Row(slot), caches.cells.global_row(slot).entry))
        }
        (Some(Target::Polymorphic { .. } | Target::Megamorphic { .. }), None) | (None, _) => None,
        (Some(_), _) => Some((CellOf::Site(index), caches.cells.site(index).entry)),
    };
    (entry, receiver)
}

/// What a send is decided by, for machine code's leaves, which find it
/// without an activation of the sender (`jit::leaves`'s `sending`): the
/// code the send is in -- an inlined scope's own -- with its feedback base,
/// the send, whom it is sent to -- a lexical send's enclosing object, a
/// `super` send's `self` -- and, for those two kinds, the current class of
/// that code. The interpreter's sends find the same from their activation,
/// one by one as they need them.
pub(crate) struct SendFacts<'gc> {
    pub(crate) code: Rc<CompiledCode>,
    pub(crate) feedback_base: FeedbackBase,
    pub(crate) send: CachedSend,
    pub(crate) receiver: Value<'gc>,
    /// `None` for a public send, which is decided without it, and for code
    /// without a current class.
    pub(crate) current_class: Option<ClassReference<'gc>>,
}

/// A send's decision as `decision_at` makes it for machine code's leaves:
/// what it resolved to and the activation's base, its receiver, the guard
/// and site it was decided at, the global key its cells are refreshed
/// under (`InlineCaches::refresh_cells`), and its selector and how many
/// arguments it has.
struct Decision<'gc> {
    resolved: Resolved<'gc>,
    base: FeedbackBase,
    receiver: Value<'gc>,
    guard: DispatchId,
    index: usize,
    global_key: Option<(Symbol, CacheRule)>,
    selector: Symbol,
    argument_count: u16,
}

/// The decision of the send `facts` names -- a `SendPublic`, `SendLexical`
/// or `SendSuper` -- for machine code's leaves: the decision the
/// interpreter's cached send makes (`send_public`, `send_lexical`,
/// `send_super`), through the same functions -- its site and key
/// (`public_key`, `lexical_site`, `lexical_key`, `super_site` and
/// `super_key`), the site's entry (`site_target`, materialized), the rest
/// (`decided_miss`, or a vacant lexical site's `decided_lexical_first`),
/// filling the caches as they fill them -- but no `act`. `None` for an
/// uncached site, which only the interpreter decides, and for a `super` send
/// without a current class or a superclass, whose error it raises.
fn decision_at<'gc>(mutator: &mut Mutator<'gc>, facts: &SendFacts<'gc>) -> Option<Decision<'gc>> {
    let SendFacts {
        ref code,
        feedback_base,
        send:
            CachedSend {
                kind,
                selector,
                call_site,
                argument_base: _,
                argument_count,
            },
        receiver,
        current_class,
    } = *facts;
    let family_size = code.family_size;
    let sender = Sender::Code(code);
    let (resolved, base, guard, index, global_key) = match kind {
        CachedSendKind::Public { .. } => {
            let index = site_index(feedback_base, family_size, call_site)?;
            let key = public_key(&mutator.heap, &receiver);
            let (resolved, base) = decided(
                mutator,
                sender,
                index,
                key,
                selector,
                |_mutator| None,
                |mutator, _| mutator.resolve_public(receiver, selector),
            );
            let global_key = Some((selector, CacheRule::Public));
            (resolved, base, key.guard, index, global_key)
        }
        CachedSendKind::Lexical { depth } => {
            let (index, privacy) = lexical_site(
                &mutator.caches,
                feedback_base,
                family_size,
                call_site,
                code.is_declaration_code(),
            )?;
            // `lexical_origin`'s, for code that is no body-less
            // declaration's own, which has no cached site.
            let origin = LexicalOrigin::Class(current_class);
            match privacy {
                None => {
                    // The site's own cell is the only one its first send
                    // could have reached.
                    let (resolved, base, guard, _) = decided_lexical_first(
                        mutator, sender, index, receiver, origin, depth, selector,
                    );
                    (resolved, base, guard, index, None)
                }
                Some(private) => {
                    let key = lexical_key(&mutator.heap, &receiver, origin, depth, private);
                    let (resolved, base) = decided(
                        mutator,
                        sender,
                        index,
                        key,
                        selector,
                        lexical_class_of(&origin, &depth),
                        resolve_lexical_send(&receiver, &origin, &depth, &selector),
                    );
                    // The rule as `decided_miss` filled its payload in.
                    let rule = if private {
                        CacheRule::LexicalPrivate
                    } else {
                        let lexical_class =
                            dispatch::kth_lexical_class(&mutator.heap, origin, depth);
                        CacheRule::Lexical(lexical_dispatch_id(&mutator.heap, lexical_class))
                    };
                    (resolved, base, key.guard, index, Some((selector, rule)))
                }
            }
        }
        CachedSendKind::Super => {
            let (index, current_class, superclass) = super_site(
                mutator,
                |_| current_class,
                feedback_base,
                family_size,
                call_site,
            )?;
            let key = super_key(&mutator.heap, &receiver, current_class, superclass);
            let (resolved, base) = decided(
                mutator,
                sender,
                index,
                key,
                selector,
                |_mutator| None,
                |mutator, _| mutator.resolve_super(superclass, selector),
            );
            let global_key = Some((selector, CacheRule::Super));
            (resolved, base, key.guard, index, global_key)
        }
    };
    Some(Decision {
        resolved,
        base,
        receiver,
        guard,
        index,
        global_key,
        selector,
        argument_count: crate::heap::register_number(argument_count),
    })
}

/// The miss leaf's decision (`jit::leaves`'s `miss`) of the send `facts`
/// names: `decision_at`'s, and so an uncached
/// site, which only the interpreter decides, refuses. A method machine
/// code runs (`jit::runs_in_machine_code`) is its callee: its body is
/// compiled when this entry is the one that compiles it
/// (`jit::note_entry_by_call`), and the cells the send reached its
/// decision through -- the site's, its polymorphic block's slot, the
/// global cache's row -- are written afresh
/// (`InlineCaches::refresh_cells`): once the body has machine code they
/// name its machine entry, so that its next send calls the body straight,
/// and the answer is that entry, the callee's receiver and current class
/// handed over for it to store; once the body never will -- refused, or
/// exiting at once -- they name the refusing stub, so that the next send
/// exits at once, and the answer refuses the call. A target that is no method with code is entered at the stub
/// its cell names (`jit::stub_entry`), which runs it as `act` does, the
/// receiver handed over. Every other decision refuses the call, and the interpreter,
/// running the send again, finds the entry the fill made, or raises the
/// error a `super` send without a current class or a superclass raises.
/// Answered with the receiver's dispatch id in the counting miss leaf
/// (`COUNTING`), which keys the miss's count (`trace_events::profile`).
pub(crate) fn decide_at<'gc, const COUNTING: bool>(
    mutator: &mut Mutator<'gc>,
    facts: &SendFacts<'gc>,
) -> (MissAnswer, Option<DispatchId>) {
    let Some(Decision {
        resolved,
        base,
        receiver,
        guard,
        index,
        global_key,
        argument_count,
        ..
    }) = decision_at(mutator, facts)
    else {
        return (MissAnswer::Refuse(MissOutcome::RefusedUncachedSite), None);
    };
    // The receiver's own application, read only for the profile: a
    // `super` send's or a private lexical send's guard is another's.
    let receiver_id = COUNTING.then(|| mutator.heap.dispatch_id(receiver));
    (
        decided_at(
            mutator,
            Decided {
                resolved,
                base,
                receiver,
                guard,
                index,
                global_key,
                argument_count,
            },
        ),
        receiver_id,
    )
}

/// What `decide_at` acts on of a send's decision.
struct Decided<'gc> {
    resolved: Resolved<'gc>,
    base: FeedbackBase,
    receiver: Value<'gc>,
    guard: DispatchId,
    index: usize,
    global_key: Option<(Symbol, CacheRule)>,
    argument_count: u16,
}

/// `decide_at`'s answer for a send `decision_at` decided.
// Inline into both copies of `decide_at`: called from two, it would be
// outlined, and the plain miss leaf would pay a call the profile's off
// state must not cost.
#[inline(always)]
fn decided_at<'gc>(mutator: &mut Mutator<'gc>, decided: Decided<'gc>) -> MissAnswer {
    let Decided {
        resolved,
        base,
        receiver,
        guard,
        index,
        global_key,
        argument_count,
    } = decided;
    // A factory's body runs on the class object the send instantiates, as
    // its receiver and its current class: compiled and entered as a
    // method's body is, below. Every factory takes what its selector
    // counts, and so what the send places, before any send meets it
    // (`r[vm.activation.push-checks-arity]`), so that the count asked here
    // refuses none, and nothing rests on it: a hit does not ask it, and a
    // host's instantiation has the body compiled without coming here. One
    // whose count a `u16` cannot hold, which its body saturates, is sent by
    // no body either, since a send passes at most `ARGUMENT_LIMIT`.
    // Every miss counts the entry: the interpreter's push of a
    // factory runs its first two instructions itself
    // (`Mutator::enter_factory_body`) and never enters its body at its
    // start, where a push counts, so a count left to it would never
    // compile the body.
    if let Resolved::Factory { level, code, .. } = &resolved {
        if code.argument_count != argument_count {
            return MissAnswer::Refuse(MissOutcome::RefusedFactoryArguments);
        }
        let base = mutator.feedback_base_for(code);
        let literal_base = mutator.heap.literal_base(code);
        jit::note_entry(
            &mut mutator.jit,
            code,
            base,
            literal_base,
            None,
            crate::trace_events::CompileTrigger::Call,
        );
        jit::after_compile_trigger_in_leaf(mutator);
        let address = jit::machine_entry_address(&mutator.jit, code, base, None);
        mutator
            .caches
            .refresh_cells(index, guard, global_key, &mutator.jit);
        let Some(address) = address else {
            return MissAnswer::Refuse(MissOutcome::RefusedNoMachineEntry);
        };
        mutator.heap.hand_machine_callee(receiver, *level);
        return MissAnswer::Enter(address);
    }
    let stubbed = match &resolved {
        Resolved::Method { method, chain, .. } if !jit::runs_in_machine_code(method, *chain) => {
            Some(jit::Stubbed::Method {
                method,
                chain: *chain,
            })
        }
        Resolved::Method { .. } => None,
        Resolved::Slot {
            kind, field, chain, ..
        } => Some(jit::Stubbed::Slot {
            kind: *kind,
            chain: *chain,
            field: *field,
        }),
        Resolved::Primitive {
            primitive, chain, ..
        } => Some(jit::Stubbed::Primitive {
            primitive: *primitive,
            chain: *chain,
        }),
        Resolved::Factory { .. } => {
            unreachable!("internal: a factory was answered above")
        }
        Resolved::NestedClass { chain, field, .. } => Some(jit::Stubbed::NestedClass {
            chain: *chain,
            field: *field,
        }),
        Resolved::Unhandled => {
            return MissAnswer::Refuse(MissOutcome::RefusedUnhandled);
        }
    };
    if let Some(stubbed) = stubbed {
        return match jit::stub_entry(&mutator.jit, &stubbed) {
            Some(entry) => {
                mutator.heap.hand_machine_receiver(receiver);
                MissAnswer::EnterStub(entry)
            }
            None => MissAnswer::Refuse(MissOutcome::RefusedNoStubEntry),
        };
    }
    let Resolved::Method {
        method,
        defining_class,
        chain: _,
    } = resolved
    else {
        unreachable!("internal: every other resolution was answered above");
    };
    let base = if base == FeedbackBase::NOT_ASSIGNED {
        mutator.feedback_base_for(&method.code)
    } else {
        base
    };
    let literal_base = mutator.heap.literal_base(&method.code);
    jit::note_entry_by_call(
        &mut mutator.jit,
        &method.code,
        base,
        literal_base,
        Some(&method),
    );
    jit::after_compile_trigger_in_leaf(mutator);
    // The callee entered at its copy for its key, which a cell names only
    // behind a guard that is the receiver's own id.
    let key = jit::entry_key(&mutator.heap, &method.code, receiver, Some(defining_class));
    let address = jit::machine_entry_address(&mutator.jit, &method.code, base, key);
    // The cells the decision went through follow the JIT's state either
    // way: the callee's machine entry once it has one, the refusing stub
    // once it never will -- refused or exiting at once -- so that the
    // site's next send exits at once rather than calling the miss leaf
    // again; the miss stub while it may still be compiled.
    mutator
        .caches
        .refresh_cells(index, guard, global_key, &mutator.jit);
    let Some(address) = address else {
        return MissAnswer::Refuse(MissOutcome::RefusedNoMachineEntry);
    };
    mutator.heap.hand_machine_callee(receiver, defining_class);
    MissAnswer::Enter(address)
}

/// The leaf stub's run (`jit::leaves`'s `act`) of the send `facts` names,
/// whose cell named the leaf stub for the target it records: `decision_at`'s
/// decision -- which finds that entry, since a cell and its entry are
/// written together -- acted on by `Mutator::act_for_machine_code`, on the
/// send's `arguments`, which the leaf read off the slots the call placed
/// them in. The value the send answers, or `None` where the interpreter must
/// run the send, nothing having changed.
pub(crate) fn act_at<'gc>(
    mutator: &mut Mutator<'gc>,
    facts: &SendFacts<'gc>,
    arguments: Arguments<'_, 'gc>,
) -> Option<Value<'gc>> {
    let decision = decision_at(mutator, facts)?;
    // `Array new:`'s row records a decline of its inlined allocation at the
    // innermost activation's send (`note_declined_interpreted_send`), and
    // the sender here is none: another send of `new:` would be marked. No
    // cell names the leaf stub for a method of the row, whose stub
    // `jit::stub_entry` names, so that only a send of the row to the mirror
    // comes here, and the interpreter runs it.
    match &decision.resolved {
        Resolved::Method { method, chain, .. } => debug_assert!(
            !matches!(
                method.fast_path(),
                Some(crate::mixin::MethodFastPath::Mirror(row)) if allocates_array(row)
            ) || matches!(
                chain,
                Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand
            ),
            "internal: a cell named the leaf stub for a method of `Array new:`'s row"
        ),
        Resolved::Primitive {
            primitive: Primitive::Mirror(row),
            ..
        } if allocates_array(*row) => return None,
        _ => {}
    }
    mutator.act_for_machine_code(
        decision.resolved,
        decision.receiver,
        decision.selector,
        arguments,
    )
}

/// The activation the interpreter would push for the send `facts` names, on
/// its `arguments`, by `decision_at`'s decision and `act`: for a callee that
/// machine code called and that has no machine code
/// (`jit::interpreted_calls`). `None`, nothing having changed, where the send
/// pushes none, raises, or does more than push: where the interpreter runs the
/// send from the start. `near_the_limit` says whether a `doesNotUnderstand:`
/// may take the depth limit's reserve, which only an activation below it can
/// hold.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
pub(crate) fn interpreted_step_at<'gc>(
    mutator: &mut Mutator<'gc>,
    facts: &SendFacts<'gc>,
    arguments: Arguments<'_, 'gc>,
    near_the_limit: impl FnOnce(&Mutator<'gc>) -> bool,
) -> Option<Step<'gc>> {
    let Decision {
        resolved,
        base,
        receiver,
        selector,
        ..
    } = decision_at(mutator, facts)?;
    let found = Found { resolved, base };
    if !found.pushes_alone(mutator, receiver, arguments, near_the_limit) {
        return None;
    }
    let step = found.act(mutator, (receiver, selector), arguments).ok()?;
    (!matches!(step, Step::Value(_))).then_some(step)
}

/// What a send resolved to, and the base a method's activation takes.
#[cfg(ns_jit)]
pub(crate) struct Found<'gc> {
    resolved: Resolved<'gc>,
    base: FeedbackBase,
}

/// What the cell or global row at `cell_address` names for the send of
/// `receiver` that went through it and that it gave `class` as the callee's
/// current class: what `materialize` makes of the entry, without the key,
/// which the cell's guard was held to, and without the walk to the class, which
/// machine code made. `None` for a target whose activation is not pushed, and
/// for an address that is no cell's: the send is decided then.
#[cfg(ns_jit)]
#[inline]
pub(crate) fn found_by_cell<'gc>(
    mutator: &Mutator<'gc>,
    cell_address: u64,
    receiver: Value<'gc>,
    class: impl FnOnce(&Heap<'gc>) -> Option<ClassReference<'gc>>,
) -> Option<Found<'gc>> {
    match mutator.caches.target_of_cell(cell_address)? {
        Target::Method {
            method,
            feedback_base,
            chain,
            level: _,
        } => Some(Found {
            resolved: Resolved::Method {
                method: Rc::clone(method),
                defining_class: class(&mutator.heap)?,
                chain: *chain,
            },
            base: *feedback_base,
        }),
        Target::Factory { code, chain } => Some(Found {
            resolved: Resolved::Factory {
                level: receiver.as_object()?,
                code: Rc::clone(code),
                chain: *chain,
            },
            base: FeedbackBase::NOT_ASSIGNED,
        }),
        _ => None,
    }
}

/// Pushes the body the cell or global row at `cell_address` names for the send
/// that went through it above the compiled frame that stands whose call it is,
/// on the slots the call placed its arguments in, from `registers` on. `None`,
/// nothing done, where what the entry names is not itself the body to run, and
/// the send is acted on (`found_by_cell`): a method with a fast path, which may
/// run something else or nothing, a message's handler, any other target, and a
/// factory no push has given its range of sites yet.
///
/// The arguments are not counted, as they are not where machine code enters a
/// compiled body (`r[vm.activation.push-checks-arity]`): it placed what the
/// selector counts, and a method and a factory take that many, an image's too,
/// which the decoder holds to it. Everything is lent from the entry, so that a
/// call costs the frame's words and no count of an owner.
#[cfg(ns_jit)]
#[inline(always)]
pub(crate) fn push_what_a_cell_names<'gc>(
    mutator: &mut Mutator<'gc>,
    cell_address: u64,
    registers: crate::heap::walk::StackPosition,
) -> Option<Result<PushedByACell, crate::heap::PushRefused>> {
    let Mutator { caches, heap, .. } = mutator;
    let receiver = heap.machine_callee_receiver();
    let (header, is_factory) = match caches.target_of_cell(cell_address)? {
        Target::Method {
            method,
            feedback_base,
            chain,
            level: _,
        } => {
            let is_handler = matches!(
                chain,
                Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand
            );
            if is_handler || method.fast_path().is_some() {
                return None;
            }
            let header = crate::heap::LentHeader {
                receiver,
                current_class: Some(heap.machine_callee_class()?),
                kind: ActivationKind::Method(method.selector),
                method: Some(method),
                feedback_base: *feedback_base,
                code: &method.code,
                counted: true,
            };
            (header, false)
        }
        Target::Factory { code, .. } => {
            let class = receiver.as_object()?;
            let header = crate::heap::LentHeader {
                receiver,
                current_class: Some(class),
                kind: ActivationKind::Factory(class),
                method: None,
                feedback_base: caches.known_base(code)?,
                code,
                counted: true,
            };
            (header, true)
        }
        _ => return None,
    };
    debug_assert!(
        header.feedback_base != FeedbackBase::NOT_ASSIGNED,
        "internal: a method's entry names the range of its sites"
    );
    let argument_count = header.code.argument_count;
    let temporaries = header.code.registers_above_header();
    let pushed = heap.push_above_standing(header, registers, None, temporaries);
    Some(pushed.map(|activation| PushedByACell {
        activation,
        argument_count,
        is_factory,
    }))
}

/// What `push_what_a_cell_names` pushed.
#[cfg(ns_jit)]
pub(crate) struct PushedByACell {
    pub(crate) activation: ActivationReference,
    pub(crate) argument_count: u16,
    pub(crate) is_factory: bool,
}

/// What the send of `facts` is decided to, by the lookup of an uncached send:
/// no cache is read, filled or put in another order, so that a check may ask it
/// between two reads of a cell. `None` for a `super` send that raises.
#[cfg(all(ns_jit, debug_assertions))]
fn decided_without_caches<'gc>(
    mutator: &mut Mutator<'gc>,
    facts: &SendFacts<'gc>,
) -> Option<Resolved<'gc>> {
    let (receiver, selector) = (facts.receiver, facts.send.selector);
    match facts.send.kind {
        CachedSendKind::Public { .. } => Some(mutator.resolve_public(receiver, selector)),
        CachedSendKind::Lexical { depth } => {
            let origin = LexicalOrigin::Class(facts.current_class);
            let lexical_class = dispatch::kth_lexical_class(&mutator.heap, origin, depth);
            Some(mutator.resolve_lexical(receiver, lexical_class, selector))
        }
        CachedSendKind::Super => {
            let superclass = super::sends::super_start(&mutator.heap, facts.current_class?)?;
            Some(mutator.resolve_super(superclass, selector))
        }
    }
}

/// Holds what a cell named for the send of `facts` to what the send is decided
/// to (`decided_without_caches`), and changes nothing: a global row whose place
/// it moved would name another send's callee to whoever reads the cell next.
#[cfg(all(ns_jit, debug_assertions))]
pub(crate) fn verify_found_by_cell<'gc>(
    mutator: &mut Mutator<'gc>,
    found: &Found<'gc>,
    facts: &SendFacts<'gc>,
    (selector, argument_count): (Symbol, u16),
) {
    let decided = decided_without_caches(mutator, facts)
        .expect("internal: a send with a cell was decided to a callee");
    assert_eq!(
        selector, facts.send.selector,
        "internal: a call names its send's selector"
    );
    let same = match (&found.resolved, &decided) {
        (
            Resolved::Method {
                method,
                defining_class,
                chain,
            },
            Resolved::Method {
                method: decided_method,
                defining_class: decided_class,
                chain: decided_chain,
            },
        ) => {
            Rc::ptr_eq(method, decided_method)
                && defining_class.same(*decided_class)
                && chain == decided_chain
                && mutator.caches.known_base(&method.code) == Some(found.base)
        }
        (
            Resolved::Factory { level, code, .. },
            Resolved::Factory {
                level: decided_level,
                code: decided_code,
                ..
            },
        ) => Rc::ptr_eq(code, decided_code) && level.same(*decided_level),
        _ => false,
    };
    assert!(
        same,
        "internal: the cell a send went through names what it is decided to"
    );
    let handles = matches!(
        found.resolved,
        Resolved::Method {
            chain: Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand,
            ..
        }
    );
    assert!(
        handles || found.code().argument_count == argument_count,
        "internal: machine code places the arguments its callee takes"
    );
}

#[cfg(ns_jit)]
impl<'gc> Found<'gc> {
    /// The body a method or a factory names.
    #[cfg(debug_assertions)]
    pub(crate) fn code(&self) -> &Rc<CompiledCode> {
        match &self.resolved {
            Resolved::Method { method, .. } => &method.code,
            Resolved::Factory { code, .. } => code,
            _ => unreachable!("internal: a cell names a body by a method or a factory"),
        }
    }

    /// Whether a send of `receiver` on `arguments` that resolved to this pushes
    /// an activation and does nothing else (`pushes_alone`).
    #[inline(always)]
    pub(crate) fn pushes_alone(
        &self,
        mutator: &Mutator<'gc>,
        receiver: Value<'gc>,
        arguments: Arguments<'_, 'gc>,
        near_the_limit: impl FnOnce(&Mutator<'gc>) -> bool,
    ) -> bool {
        pushes_alone(mutator, &self.resolved, receiver, arguments, near_the_limit)
    }

    /// `act` on it for a send of `sent`, its receiver and selector, on
    /// `arguments`, which reads afresh what no cache records. Its answer is
    /// handed on as `act` wrote it: taken out of its `Result` it would be
    /// copied, its narrow words read back wide, a load no store forwards.
    #[inline(always)]
    pub(crate) fn act(
        self,
        mutator: &mut Mutator<'gc>,
        sent: (Value<'gc>, Symbol),
        arguments: Arguments<'_, 'gc>,
    ) -> Result<Step<'gc>, Signal<'gc>> {
        let (receiver, selector) = sent;
        mutator.act_with_base::<crate::vm::Plain>(
            self.resolved,
            self.base,
            receiver,
            selector,
            arguments,
        )
    }
}

/// What a public send of `selector` to `receiver` decides, for a message a
/// program sends by `sendTo:` from machine code: an activation to push, or the
/// value a leaf machine code calls answers. `None`, nothing changed, for every
/// other send. The depth limit is not near.
#[cfg(ns_jit)]
pub(crate) fn decide_public_for_machine_code<'gc>(
    mutator: &mut Mutator<'gc>,
    receiver: Value<'gc>,
    selector: Symbol,
    arguments: Arguments<'_, 'gc>,
) -> Option<Step<'gc>> {
    let resolved = mutator.resolve_public(receiver, selector);
    if pushes_alone(mutator, &resolved, receiver, arguments, |_| false) {
        return (mutator.act::<crate::vm::Plain>(resolved, receiver, selector, arguments)).ok();
    }
    (mutator.act_for_machine_code(resolved, receiver, selector, arguments)).map(Step::Value)
}

/// Whether `act` answers `resolved` by an activation to push and changes
/// nothing else: a method's, that of a quick method that sends `value`
/// included, a factory's, a block's by the rows that run one, and a
/// `doesNotUnderstand:`'s.
#[cfg(ns_jit)]
fn pushes_alone<'gc>(
    mutator: &Mutator<'gc>,
    resolved: &Resolved<'gc>,
    receiver: Value<'gc>,
    arguments: Arguments<'_, 'gc>,
    near_the_limit: impl FnOnce(&Mutator<'gc>) -> bool,
) -> bool {
    use crate::builtins::primitive::{BlockPrimitive, mirror_entry};
    use crate::mixin::MethodFastPath;

    match resolved {
        Resolved::Method {
            chain: Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand,
            ..
        } => !near_the_limit(mutator),
        Resolved::Method { method, .. } => match method.fast_path() {
            None | Some(MethodFastPath::ValueOfParameter(_) | MethodFastPath::CullParameter(_)) => {
                true
            }
            Some(MethodFastPath::Mirror(row)) => {
                let is_closure = |receiver| mutator.heap.is_closure(receiver);
                let runs_a_block = receiver.as_object().is_some_and(is_closure);
                match mirror_entry(row).primitive {
                    Primitive::Block(BlockPrimitive::Value) => runs_a_block,
                    Primitive::Block(BlockPrimitive::ValueWithArguments) => {
                        let list = arguments.try_get(&mutator.heap, 0);
                        let list = list.and_then(|list| list.as_object());
                        runs_a_block
                            && list.is_some_and(|list| {
                                mutator.heap.array_element_count(list).is_some()
                            })
                    }
                    _ => false,
                }
            }
            Some(_) => false,
        },
        Resolved::Factory { .. } => true,
        Resolved::Slot { .. }
        | Resolved::Primitive { .. }
        | Resolved::NestedClass { .. }
        | Resolved::Unhandled => false,
    }
}

/// Whether `row` is `Array new:`'s.
fn allocates_array(row: crate::builtins::primitive::MirrorPrimitive) -> bool {
    use crate::builtins::primitive::{CollectionPrimitive, mirror_entry};
    mirror_entry(row).primitive == Primitive::Collection(CollectionPrimitive::Allocate)
}

/// Records that the send at `program_counter` of `code`, which runs with
/// `feedback_base`, took a case `Array new:`'s inlined allocation does not take
/// (`collections::allocation_declines_inline`), for the cold path that
/// decided it: the site's declined bit, by which no later optimizing
/// compile expresses the allocation there (`InlineCaches::note_decline`).
/// A send past its family runs uncached and records nothing, as it
/// records no other fact.
pub(crate) fn note_declined_send(
    mutator: &mut Mutator<'_>,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    program_counter: usize,
) {
    let Some(send) = code.cached_send(program_counter) else {
        return;
    };
    if send.call_site.number < code.family_size {
        mutator
            .caches
            .note_decline(feedback_base, send.call_site.number);
    }
}

/// `note_declined_send` for the send of `selector` the interpreter is
/// making: the innermost activation's, at the program counter `vm::invoke`
/// stored before it decided the send. A leaf reached any other way -- a
/// host's send, a mirror's `sendTo:` -- finds no send of `selector` there
/// and records nothing; a mirror send of the row, whose reported selector
/// is `new:`, does too, since the one in `Array class>>new:` stands before
/// its method's only cached `new:` send in straight-line code
/// (`collections::execute`'s `Allocate` arm), and a wrong bit would only
/// send `new:`.
#[cold]
#[inline(never)]
pub(crate) fn note_declined_interpreted_send(mutator: &mut Mutator<'_>, selector: Symbol) {
    let Some(activation) = mutator.heap.top_activation() else {
        return;
    };
    let program_counter = mutator.heap.activation_program_counter(activation);
    let code = mutator.heap.activation_code(activation);
    let sent = code
        .cached_send(program_counter)
        .is_some_and(|send| send.selector == selector);
    if sent {
        let feedback_base = mutator.heap.activation_feedback_base(activation);
        note_declined_send(mutator, &code, feedback_base, program_counter);
    }
}

/// `cached`'s decision, without `act`: the site's own entry
/// (`site_target`, materialized), else `decided_miss`.
fn decided<'gc>(
    mutator: &mut Mutator<'gc>,
    sender: Sender<'_>,
    index: usize,
    key: SendKey<'_, 'gc>,
    selector: Symbol,
    lexical_of: impl FnOnce(&Mutator<'gc>) -> Option<ClassReference<'gc>>,
    resolve: impl FnOnce(&mut Mutator<'gc>, LexicalClass<'gc>) -> Resolved<'gc>,
) -> (Resolved<'gc>, FeedbackBase) {
    if let Some(target) = site_target(mutator, index, key.guard)
        && let Some(found) = materialize(mutator, target, key)
    {
        return found;
    }
    decided_miss(
        mutator,
        sender,
        index,
        key,
        selector,
        lexical_of,
        resolve,
        |_mutator, found, base, _| (found, base),
        |_mutator, found| (found, FeedbackBase::NOT_ASSIGNED),
    )
}

/// Who makes a send being decided, whose feedback a fill changes.
#[derive(Clone, Copy)]
enum Sender<'send> {
    /// The innermost activation: the interpreter's own send.
    Running,
    /// This code, in a frame of machine code, which no activation names.
    #[cfg_attr(not(ns_jit), expect(dead_code, reason = "only machine code's leaves"))]
    Code(&'send Rc<CompiledCode>),
}

/// Records `resolved` in the global cache and at the site -- unless the key
/// has no id, or the resolution's privacy is not the site's (only a crafted
/// image makes a site's N change; refinement 1). Before `act`, which may run
/// code. `key.rule`'s `Lexical` payload, if any, must already be N's
/// application -- `decided_miss` fills it in before falling through
/// here; `decided_lexical_first` builds it directly, since it never goes
/// through `decided_miss`.
fn fill<'gc>(
    mutator: &mut Mutator<'gc>,
    sender: Sender<'_>,
    index: usize,
    key: SendKey<'_, 'gc>,
    selector: Symbol,
    resolved: &Resolved<'gc>,
) {
    if key.guard == DispatchId::NONE {
        return;
    }
    if (resolved.chain() == Some(Chain::Private)) != key.private() {
        return;
    }
    if let Some(target) = record(mutator, resolved, key) {
        let cell = cell_for(mutator, key, &target);
        mutator
            .caches
            .global_insert(key.guard, selector, key.rule, target.clone(), cell);
        let transition =
            mutator
                .caches
                .advance(index, key.guard, target, key.private(), cell, &mutator.jit);
        if let Some(transition) = transition
            && mutator.jit.tracer.traces(TraceCategory::Caches)
        {
            record_transition(mutator, index, transition, selector, *key.receiver);
        }
        // The sender's feedback changed: its optimization waits for it to
        // settle -- but under the stress mode `OPTIMIZE_EARLY`, whose budgets
        // run out at once.
        #[cfg(ns_jit)]
        if !mutator.stress.optimize_early.is_on() {
            let at_least = jit::BUDGET_AFTER_CACHE_CHANGE;
            match sender {
                Sender::Running => jit::budgets::raise_running(&mut mutator.heap, at_least),
                Sender::Code(code) => {
                    jit::budgets::raise_wait_of(&mut mutator.heap, code, at_least);
                }
            }
        }
        #[cfg(not(ns_jit))]
        let _ = sender;
    }
}

/// The cell an entry for `target` takes at a site with `key`: its guard
/// (the key's dispatch id, or for a `super` or private lexical site the
/// key class's application word, as `Cell` says), its entry address from
/// the JIT (`jit::cell_entry`), and where its `current_class` is found.
fn cell_for<'gc>(mutator: &Mutator<'gc>, key: SendKey<'_, 'gc>, target: &Target) -> Cell {
    let application_word = |class: Option<ClassReference<'gc>>| {
        class
            .and_then(|class| mutator.heap.class_application_word(class))
            .unwrap_or(VACANT_GUARD)
    };
    let chain_start = rule_chain_start(key.rule);
    let guard = match key.rule {
        CacheRule::Public | CacheRule::Lexical(_) => u64::from(key.guard.bits()),
        CacheRule::LexicalPrivate => application_word(key.lexical_class),
        CacheRule::Super => application_word(key.superclass),
    };
    Cell {
        guard,
        entry: jit::cell_entry_for(&mutator.jit, key.guard, target),
        level: cell_level(target),
        chain_start: chain_start_word(chain_start, target),
    }
}

/// A cell's `chain_start` word for `target`, counted from `chain_start`:
/// the chain start, and above it a private or `super` slot accessor's or
/// nested class accessor's recorded guard, which its stub compares a
/// receiver's with (`Cell::chain_start`) -- a copy of what the entry
/// records, so that the cell stays a function of its entry's target.
fn chain_start_word(chain_start: ChainStart, target: &Target) -> u64 {
    let recorded = match target {
        Target::Slot {
            chain: Chain::Private | Chain::Super,
            recorded_guard,
            ..
        } => u64::from(recorded_guard.bits()),
        Target::NestedClass {
            chain: Chain::Private | Chain::Super,
            recorded,
            ..
        } => u64::from(recorded.recorded_guard.bits()),
        _ => 0,
    };
    chain_start as u64 | (recorded << CHAIN_START_BITS)
}

/// The cell of a site that holds no entry of its own -- polymorphic or
/// megamorphic -- whose guard no receiver matches, so that machine code
/// takes the stub its entry names; `chain_start` is the site's, kept so
/// that a lexical site's cell still says which guard its sends compare.
fn site_state_cell(jit: &JitState, target: &Target, chain_start: u64) -> Cell {
    Cell {
        guard: VACANT_GUARD,
        entry: jit::cell_entry_for(jit, DispatchId::VACANT, target),
        level: cell_level(target),
        chain_start,
    }
}

/// A cell's `level` word for `target`: its superclass steps from the
/// chain's start, 0 for a target that counts none -- a slot, which runs
/// no body, and a factory, which instantiates the receiver -- and a
/// polymorphic site's block number.
fn cell_level(target: &Target) -> u64 {
    match target {
        Target::Method { level, .. }
        | Target::NestedClass { level, .. }
        | Target::Primitive { level, .. } => u64::from(*level),
        Target::Polymorphic { block, .. } => u64::from(*block),
        Target::Vacant
        // An initializer site's cells are written from its records alone
        // (`initializers::site_cells`).
        | Target::Initializer { .. }
        | Target::Megamorphic { .. }
        | Target::Slot { .. }
        | Target::Factory { .. } => 0,
    }
}

/// Where a target found on `chain` counts its levels from, for its cell.
fn chain_start_of(chain: Chain) -> ChainStart {
    match chain {
        Chain::Public | Chain::Protected | Chain::DoesNotUnderstand => ChainStart::ReceiverClass,
        Chain::Private => ChainStart::LexicalClass,
        Chain::Super | Chain::SuperDoesNotUnderstand => ChainStart::Superclass,
    }
}

/// A global row's `rule` word: the rule's tag in the low
/// `RULE_TAG_BITS` bits, and a `Lexical` rule's N -- its application's
/// dispatch id -- above them.
pub(crate) fn rule_word(rule: CacheRule) -> u64 {
    match rule {
        CacheRule::Lexical(lexical) => {
            rule_tag(rule) | (u64::from(lexical.bits()) << RULE_TAG_BITS)
        }
        CacheRule::Public | CacheRule::LexicalPrivate | CacheRule::Super => rule_tag(rule),
    }
}

/// How many low bits of a rule word its tag takes.
pub(crate) const RULE_TAG_BITS: u8 = 2;

/// The mask of a rule word's tag.
pub(crate) const RULE_TAG_MASK: i32 = (1 << RULE_TAG_BITS) - 1;

/// A `Lexical` rule's tag, beneath its N.
pub(crate) const RULE_TAG_LEXICAL: i32 = 1;

/// The tag of `rule`, which a send in machine code hands the stubs
/// (`jit::targets`): its discriminant, in `CacheRule`'s order, which is
/// also what the rule's derived `Hash` writes first -- the megamorphic
/// stub hashes the tag where `GlobalCache::group` hashes the rule.
pub(crate) const fn rule_tag(rule: CacheRule) -> u64 {
    match rule {
        CacheRule::Public => 0,
        CacheRule::Lexical(_) => RULE_TAG_LEXICAL as u64,
        CacheRule::LexicalPrivate => 2,
        CacheRule::Super => 3,
    }
}

/// A call site's state as a test sees it (`Interpreter::call_site_states`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallSiteState {
    Vacant,
    Monomorphic(CachedTarget),
    /// The block's filled entries, in the order first seen.
    Polymorphic(Vec<CachedTarget>),
    Megamorphic,
}

/// One entry's target as a test sees it: what it runs, and whether §5.9's
/// private rule found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedTarget {
    pub kind: CachedTargetKind,
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CachedTargetKind {
    Method(Symbol),
    Slot {
        field: u32,
    },
    /// The nested class's name, and the absolute index of the hidden slot
    /// a hit reads, `None` where a hit takes the accessor's lookup.
    NestedClass {
        name: Symbol,
        field: Option<u32>,
    },
    Primitive,
    Factory,
    /// A `doesNotUnderstand:` handler, whatever it is.
    DoesNotUnderstand,
}

/// Which side of a class a method is looked up on for
/// `Interpreter::call_site_states`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodSide {
    Instance,
    Class,
}

/// A call site's cell as a test reads it (`Interpreter::call_site_cells`):
/// the four words machine code reads (`cells::Cell`).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallSiteCell {
    pub guard: u64,
    pub entry: u64,
    pub level: u64,
    pub chain_start: u64,
}

impl CallSiteCell {
    /// Whether the cell reads as a vacant site's: no receiver matches it.
    pub fn is_vacant(&self) -> bool {
        let vacant = Cell::VACANT;
        (self.guard, self.entry, self.level, self.chain_start)
            == (vacant.guard, vacant.entry, vacant.level, vacant.chain_start)
    }
}

impl InlineCaches {
    /// The states of the sites in `code`'s family that send `sent`, in
    /// emission order, or all vacant when the family has not run. For tests
    /// (`Interpreter::call_site_states`).
    pub(crate) fn states_of(&self, code: &Rc<CompiledCode>, sent: Symbol) -> Vec<CallSiteState> {
        self.site_indices_of(code, sent)
            .into_iter()
            .map(
                |index| match index.and_then(|index| self.sites.get(index)) {
                    None => CallSiteState::Vacant,
                    Some(entry) => self.state_of(entry),
                },
            )
            .collect()
    }

    /// The cells of the sites in `code`'s family that send `sent`, in
    /// emission order, each vacant while the family has not run. For tests
    /// (`Interpreter::call_site_cells`).
    pub(crate) fn cells_of(&self, code: &Rc<CompiledCode>, sent: Symbol) -> Vec<CallSiteCell> {
        self.site_indices_of(code, sent)
            .into_iter()
            .map(|index| {
                let cell = index.map_or(Cell::VACANT, |index| self.cells.site(index));
                CallSiteCell {
                    guard: cell.guard,
                    entry: cell.entry,
                    level: cell.level,
                    chain_start: cell.chain_start,
                }
            })
            .collect()
    }

    /// The table index of each site in `code`'s family that sends `sent`,
    /// in emission order; `None` for each while the family has not run.
    fn site_indices_of(&self, code: &Rc<CompiledCode>, sent: Symbol) -> Vec<Option<usize>> {
        // Call-site numbers are dense in emission order across the family,
        // so sorting by number is emission order.
        let mut numbers = Vec::new();
        let mut pending: Vec<Rc<CompiledCode>> = vec![Rc::clone(code)];
        let mut seen = std::collections::HashSet::new();
        while let Some(body) = pending.pop() {
            if !seen.insert(Rc::as_ptr(&body).addr()) {
                continue;
            }
            for instruction in &body.instructions() {
                if let Instruction::MakeClosure { code: block, .. } = instruction {
                    pending.push(Rc::clone(block));
                }
                if let Some(site) = instruction.call_site()
                    && site != CallSite::UNCACHED
                    && sent_selector(instruction) == Some(sent)
                {
                    numbers.push(site.number);
                }
            }
        }
        numbers.sort_unstable();
        // `families` has no entry at all while the family has never run --
        // treated the same as `NOT_ASSIGNED`, since `site_index` already
        // answers `None` for that and every site is vacant either way.
        let base = self
            .families
            .get(&(Rc::as_ptr(code) as usize))
            .map_or(FeedbackBase::NOT_ASSIGNED, |family| family.base);
        numbers
            .into_iter()
            .map(|number| site_index(base, code.family_size, CallSite { number }))
            .collect()
    }

    /// Whether every cell agrees with its entry -- each site's, each
    /// polymorphic block slot's, each global row's -- as the writes beside
    /// the entries are to keep it: the first disagreement found, described,
    /// otherwise. Run by `Interpreter::verify_cells` and, in a debug build,
    /// before every scavenge of the stress mode `COLLECT_NURSERY`.
    pub(crate) fn verify_cells(&self, heap: &Heap<'_>, jit: &JitState) -> Result<(), String> {
        self.verify_cells_visiting(heap, jit, &mut |_| {})
    }

    /// `verify_cells`, handing `visit` the entry address of every cell of
    /// an entry that is not vacant -- a site's own, a polymorphic block's,
    /// an initializer room's, a global row -- in that order, as the cells
    /// hold them: what a debug
    /// build's check after a compaction or a slide holds to naming no twin
    /// (`Mutator::verify_code_zone_holders`), with no second walk of the
    /// cells. A vacant entry's cell is held to `Cell::VACANT` whole, its
    /// entry word 0, which names no code.
    pub(crate) fn verify_cells_visiting(
        &self,
        heap: &Heap<'_>,
        jit: &JitState,
        visit: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        self.verify_cells_visiting_against(
            &|word| heap.application_dispatch_id_for_word(word),
            jit,
            visit,
        )
    }

    /// `verify_cells`, with `application_of` answering the instances id
    /// of the application whose class objects hold a word in their
    /// application field (`Heap::application_dispatch_id_for_word`).
    #[cfg(test)]
    fn verify_cells_against(
        &self,
        application_of: &dyn Fn(u64) -> Option<DispatchId>,
        jit: &JitState,
    ) -> Result<(), String> {
        self.verify_cells_visiting_against(application_of, jit, &mut |_| {})
    }

    /// `verify_cells_visiting`, with `application_of` as
    /// `verify_cells_against` takes it.
    fn verify_cells_visiting_against(
        &self,
        application_of: &dyn Fn(u64) -> Option<DispatchId>,
        jit: &JitState,
        visit: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        self.verify_initializer_records()?;
        let mut room_entries = Vec::new();
        let site_words = self.cells.site_words(self.sites.len());
        let block_words = self.cells.block_words(self.pool.len());
        let global_words = self.cells.global_words(self.global.entries.len());
        // Every table's cells were written vacant as it grew, so each slice
        // holds one cell or row per entry.
        if site_words.len() != self.sites.len() * cells::CELL_WORDS
            || block_words.len() != self.pool.len() * POLYMORPHIC_WIDTH * cells::CELL_WORDS
            || global_words.len() != self.global.entries.len() * cells::ROW_WORDS
        {
            return Err("the cells of a table were never written".to_owned());
        }
        // Most entries are vacant, and a vacant entry's cell must read
        // `Cell::VACANT` whole: the guard no receiver matches, and the entry
        // word 0, since the polymorphic stub, entered on every mismatch,
        // jumps to the entry of a cell whose guard is vacant.
        let mut check_cell =
            |entry: &CacheEntry, words: &[u64; cells::CELL_WORDS], place: &dyn Fn() -> String| {
                if matches!(entry.target, Target::Vacant) {
                    if *words != Cell::VACANT.words() {
                        return Err(format!(
                            "{}: a vacant entry's cell reads {words:?}",
                            place()
                        ));
                    }
                    return Ok(None);
                }
                let found = Cell::from_words(words);
                visit(found.entry);
                // Checked against its record by the site's walk below; a
                // block holding one is refused there as a site state.
                if matches!(entry.target, Target::Initializer { .. }) {
                    return Ok(Some(found));
                }
                match expected_cell(entry.guard, &entry.target, found, application_of, jit) {
                    Ok(Some(expected)) if !cell_may_be(found, expected, jit) => Err(format!(
                        "{}: the cell reads {found:?}, its entry's is {expected:?}",
                        place()
                    )),
                    Ok(Some(_)) => Ok(None),
                    Ok(None) => Ok(Some(found)),
                    Err(problem) => Err(format!("{}: {problem}", place())),
                }
            };
        for (index, (entry, words)) in self
            .sites
            .iter()
            .zip(site_words.as_chunks::<{ cells::CELL_WORDS }>().0)
            .enumerate()
        {
            let checked = check_cell(entry, words, &|| format!("site {index}"))?;
            if let (Target::Initializer { .. }, Some(found)) = (&entry.target, checked) {
                self.verify_initializer_site(
                    index,
                    entry,
                    found,
                    application_of,
                    jit,
                    &mut room_entries,
                )?;
                continue;
            }
            if let Some(found) = checked {
                verify_site_state_cell(entry, found, jit)
                    .map_err(|problem| format!("site {index}: {problem}"))?;
            }
        }
        for (block, (slots, words)) in self
            .pool
            .iter()
            .zip(
                block_words
                    .as_chunks::<{ POLYMORPHIC_WIDTH * cells::CELL_WORDS }>()
                    .0,
            )
            .enumerate()
        {
            for (position, (slot, words)) in slots
                .iter()
                .zip(words.as_chunks::<{ cells::CELL_WORDS }>().0)
                .enumerate()
            {
                let place = || format!("block {block} slot {position}");
                if check_cell(slot, words, &place)?.is_some() {
                    return Err(format!("{}: a block holds a site state", place()));
                }
            }
        }
        // An initializer site's room of cells, after the blocks'.
        for entry in room_entries {
            visit(entry);
        }
        let rows = global_words.as_chunks::<{ cells::ROW_WORDS }>().0;
        for (index, (entry, words)) in self.global.entries.iter().zip(rows).enumerate() {
            // Most of the thousand entries are vacant, each row held to
            // `GlobalRow::VACANT` as plain words, no row decoded.
            if entry.is_vacant() {
                if !GlobalRow::reads_vacant(words) {
                    return Err(format!(
                        "global row {index} of a vacant entry reads {words:?}"
                    ));
                }
                continue;
            }
            let found = GlobalRow::from_words(words);
            visit(found.entry);
            let found_cell = Cell {
                guard: found.guard,
                entry: found.entry,
                level: found.level,
                chain_start: found.chain_start,
            };
            // A row's guard is the key's dispatch id whatever the rule,
            // compared below, so the cell's guard is not asked about.
            let any_guard = |_: u64| Some(entry.guard);
            let cell = expected_cell(entry.guard, &entry.target, found_cell, &any_guard, jit)
                .map_err(|problem| format!("global entry {index}: {problem}"))?
                .ok_or_else(|| format!("global entry {index} holds a site state"))?;
            if cell.start() != rule_chain_start(entry.rule) as u64 {
                return Err(format!("global entry {index}'s rule is not its target's"));
            }
            let expected = GlobalRow {
                guard: u64::from(entry.guard.bits()),
                selector: entry.selector.index() as u64,
                rule: rule_word(entry.rule),
                entry: cell.entry,
                level: cell.level,
                chain_start: cell.chain_start,
            };
            let entry_holds = jit.cell_entry_may_be(found.entry, expected.entry);
            let others_hold = GlobalRow {
                entry: expected.entry,
                ..found
            } == expected;
            if !others_hold || !entry_holds || words[cells::ROW_WORDS - 2..] != [0, 0] {
                return Err(format!(
                    "global row {index} reads {words:?}, its entry's is {expected:?}"
                ));
            }
        }
        Ok(())
    }

    fn state_of(&self, entry: &CacheEntry) -> CallSiteState {
        match &entry.target {
            Target::Vacant => CallSiteState::Vacant,
            Target::Megamorphic { .. } => CallSiteState::Megamorphic,
            Target::Polymorphic { block, .. } => CallSiteState::Polymorphic(
                self.pool
                    .get(*block as usize)
                    .into_iter()
                    .flatten()
                    .filter_map(|slot| cached_target(&slot.target))
                    .collect(),
            ),
            target => match cached_target(target) {
                Some(cached) => CallSiteState::Monomorphic(cached),
                None => CallSiteState::Vacant,
            },
        }
    }
}

/// The cell an entry with `guard` and `target` is to have, `found` the
/// one it has, or `None` for a site state, whose cell
/// `verify_site_state_cell` checks: `Cell::VACANT` for a vacant entry,
/// and for a filled one its guard -- the entry's own, or for a target
/// counted from N or S a word of the application whose id the entry's
/// guard is, as `application_of` finds -- with the entry address, level
/// and chain start its target decides. A global row's guard is the
/// entry's own whatever the rule, and its caller compares it so.
fn expected_cell(
    guard: DispatchId,
    target: &Target,
    found: Cell,
    application_of: &dyn Fn(u64) -> Option<DispatchId>,
    jit: &JitState,
) -> Result<Option<Cell>, String> {
    let chain = match target {
        Target::Vacant => return Ok(Some(Cell::VACANT)),
        Target::Polymorphic { .. } | Target::Megamorphic { .. } => return Ok(None),
        Target::Initializer { .. } => {
            unreachable!("internal: an initializer cell is checked on its own")
        }
        Target::Method { chain, .. }
        | Target::Slot { chain, .. }
        | Target::NestedClass { chain, .. }
        | Target::Primitive { chain, .. }
        | Target::Factory { chain, .. } => *chain,
    };
    let chain_start = chain_start_of(chain);
    let entry_guard = guard;
    let guard = match chain_start {
        ChainStart::ReceiverClass => u64::from(guard.bits()),
        ChainStart::LexicalClass | ChainStart::Superclass => {
            if application_of(found.guard) != Some(guard) {
                return Err(format!(
                    "the guard {} is no word of the application with id {}",
                    found.guard,
                    guard.bits()
                ));
            }
            found.guard
        }
    };
    Ok(Some(Cell {
        guard,
        entry: jit::expected_cell_entry(jit, entry_guard, target),
        level: cell_level(target),
        chain_start: chain_start_word(chain_start, target),
    }))
}

/// Whether `found` is a cell an entry whose cell is `expected` may hold:
/// the same, but for an entry address the JIT's state has moved on from
/// since -- the miss stub of a body since compiled or refused, which the
/// site's next miss rewrites (`decide_at`).
fn cell_may_be(found: Cell, expected: Cell, jit: &JitState) -> bool {
    Cell {
        entry: expected.entry,
        ..found
    } == expected
        && jit.cell_entry_may_be(found.entry, expected.entry)
}

/// Whether a polymorphic or megamorphic site's cell is the one its state
/// is to have (`site_state_cell`): no receiver matches its guard, its
/// entry and level are its state's, and it counts from N exactly when the
/// site is private -- the one thing its chain start must say, since
/// whether the site is a `super` one its instruction says.
fn verify_site_state_cell(entry: &CacheEntry, found: Cell, jit: &JitState) -> Result<(), String> {
    let private = entry.target.site_privacy() == Some(true);
    let lexical = found.chain_start == ChainStart::LexicalClass as u64;
    let expected = Cell {
        chain_start: found.chain_start,
        ..site_state_cell(jit, &entry.target, 0)
    };
    if found != expected || private != lexical {
        return Err(format!(
            "the site state's cell reads {found:?}, its state's is {expected:?} (private: {private})"
        ));
    }
    Ok(())
}

/// Where a target recorded under `rule` counts its levels from: the
/// `chain_start_of` its chain, which `fill` keeps consistent with the rule.
fn rule_chain_start(rule: CacheRule) -> ChainStart {
    match rule {
        CacheRule::Public | CacheRule::Lexical(_) => ChainStart::ReceiverClass,
        CacheRule::LexicalPrivate => ChainStart::LexicalClass,
        CacheRule::Super => ChainStart::Superclass,
    }
}

/// The selector a send instruction sends.
fn sent_selector(instruction: &Instruction) -> Option<Symbol> {
    match instruction {
        Instruction::SendPublic { selector, .. }
        | Instruction::SendInlinable { selector, .. }
        | Instruction::SendLexical { selector, .. }
        | Instruction::SendSuper { selector, .. } => Some(*selector),
        _ => None,
    }
}

/// `target` in the test view; `None` for a site state.
fn cached_target(target: &Target) -> Option<CachedTarget> {
    let (kind, chain) = match target {
        Target::Vacant
        | Target::Polymorphic { .. }
        | Target::Megamorphic { .. }
        | Target::Initializer { .. } => return None,
        Target::Factory { chain, .. } => (CachedTargetKind::Factory, *chain),
        Target::Method { method, chain, .. } => (CachedTargetKind::Method(method.selector), *chain),
        Target::Slot { field, chain, .. } => (CachedTargetKind::Slot { field: *field }, *chain),
        Target::NestedClass {
            recorded,
            field,
            chain,
            ..
        } => (
            CachedTargetKind::NestedClass {
                name: recorded.mixin.name,
                field: (*field != super::nested::NO_CACHED_FIELD).then_some(*field),
            },
            *chain,
        ),
        Target::Primitive { chain, .. } => (CachedTargetKind::Primitive, *chain),
    };
    let kind = match (kind, chain) {
        (CachedTargetKind::Factory, _) => CachedTargetKind::Factory,
        (_, Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand) => {
            CachedTargetKind::DoesNotUnderstand
        }
        (kind, _) => kind,
    };
    Some(CachedTarget {
        kind,
        private: chain == Chain::Private,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StressMode;
    use crate::bytecode::{CodeKind, CompiledCode, Instruction};
    use ns_syntax::Span;

    /// The cell a public site's entry for `target` takes with `guard`.
    pub(super) fn public_cell(guard: DispatchId, target: &Target, jit: &JitState) -> Cell {
        Cell {
            guard: u64::from(guard.bits()),
            entry: jit::cell_entry_for(jit, guard, target),
            level: cell_level(target),
            chain_start: ChainStart::ReceiverClass as u64,
        }
    }

    impl InlineCaches {
        /// `advance` with the cell a public site's entry takes, for the
        /// tests of the caches themselves.
        fn advance_public(
            &mut self,
            index: usize,
            guard: DispatchId,
            target: Target,
            private: bool,
            jit: &JitState,
        ) {
            let cell = public_cell(guard, &target, jit);
            self.advance(index, guard, target, private, cell, jit);
        }
    }

    /// A global cache with its cells, for the tests of the global cache
    /// alone, whose entries are filed as a public site's.
    struct TestGlobal {
        global: GlobalCache,
        cells: Cells,
        jit: JitState,
    }

    impl TestGlobal {
        fn with_groups(groups: usize) -> TestGlobal {
            let mut cells = Cells::new();
            cells.vacate_global_rows(0..groups * 2);
            TestGlobal {
                global: GlobalCache::with_groups(groups),
                cells,
                jit: JitState::new(),
            }
        }

        fn get(&mut self, guard: DispatchId, selector: Symbol, rule: CacheRule) -> Option<&Target> {
            self.global.get(&mut self.cells, guard, selector, rule)
        }

        fn insert(&mut self, guard: DispatchId, selector: Symbol, rule: CacheRule, target: Target) {
            let cell = public_cell(guard, &target, &self.jit);
            self.global
                .insert(&mut self.cells, guard, selector, rule, target, cell);
        }

        fn clear(&mut self) {
            self.global.clear(&mut self.cells);
        }
    }

    /// A factory target on `chain`, for the tests of the caches themselves,
    /// which read only its chain.
    fn factory_target(chain: Chain) -> Target {
        Target::Factory {
            code: Rc::new(crate::compiler::factory_body(0)),
            chain,
        }
    }

    #[test]
    fn free_ranges_coalesce_and_fit_first() {
        let mut free = FreeRanges::default();
        free.free(10, 4);
        free.free(20, 3);
        free.free(14, 6); // joins 10..14 and 20..23 into 10..23
        assert_eq!(free.take_first_fit(5), Some(10));
        assert_eq!(free.take_first_fit(8), Some(15));
        assert_eq!(free.take_first_fit(1), None);
    }

    #[test]
    fn the_free_range_ending_at_the_table_is_taken_for_truncation() {
        let mut free = FreeRanges::default();
        free.free(4, 2);
        free.free(30, 10);
        assert_eq!(free.take_ending_at(40), Some((30, 10)));
        assert_eq!(free.take_ending_at(40), None);
        assert_eq!(free.take_ending_at(6), Some((4, 2)));
    }

    /// A slide packs the live ranges from 0: a base inside one moves with
    /// it, by its offset in the range, and every other base stays, which
    /// only `NOT_ASSIGNED` and 0 may be where a holder lives.
    // spec: vm.dispatch.slide-rewrites-every-base
    #[test]
    fn a_slide_packs_the_live_ranges_and_remaps_each_base_inside_one() {
        let slide = SiteSlide {
            ranges: vec![
                MovedRange {
                    old: 0,
                    size: 3,
                    new: 0,
                },
                MovedRange {
                    old: 10,
                    size: 4,
                    new: 3,
                },
                MovedRange {
                    old: 20,
                    size: 2,
                    new: 7,
                },
            ],
            end: 9,
        };
        assert_eq!(slide.remap(0), 0);
        assert_eq!(slide.remap(2), 2);
        assert_eq!(slide.remap(10), 3);
        assert_eq!(slide.remap(12), 5);
        assert_eq!(slide.remap(21), 8);
        assert_eq!(slide.remap(5), 5, "a free site's base stays");
        assert_eq!(slide.remap(30), 30, "a base past the table stays");
        let not_assigned = FeedbackBase::NOT_ASSIGNED;
        assert_eq!(slide.remap_base(not_assigned), not_assigned);
        assert!(slide.holds(0));
        assert!(slide.holds(13));
        assert!(!slide.holds(5), "a base in no live range");
        assert!(!slide.holds(14), "past its range");
        assert!(slide.holds(not_assigned.raw()));
    }

    /// A body of `family_size` sites, which nothing runs: the register it
    /// returns is a number of its header.
    fn body(family_size: u32) -> Rc<CompiledCode> {
        let mut code = CompiledCode::new(
            CodeKind::Method,
            vec![Instruction::Return { register: 0 }],
            0,
            1,
            0,
            vec![],
            Span::new(0, 0),
        );
        // Only the cache table's arithmetic is under test, so the family
        // size is set rather than derived from sends.
        code.family_size = family_size;
        Rc::new(code)
    }

    /// A family gets one contiguous range the first time it is asked for,
    /// and the same one every time after; ranges never overlap.
    // spec: vm.dispatch.family-range-own
    #[test]
    fn a_family_keeps_the_range_it_was_first_given() {
        let mut caches = InlineCaches::new();
        let (first, second) = (body(3), body(2));
        let first_base = caches.base_for(&first);
        let second_base = caches.base_for(&second);
        assert_eq!(caches.base_for(&first), first_base);
        assert_eq!(first_base.index(), 0);
        assert_eq!(second_base.index(), 3);
        assert_eq!(caches.table_len(), 5);
    }

    /// A family whose body only the table holds gives its range back unless
    /// a live closure or activation names its base; a range inside the
    /// table is taken by the next family, one at its end is cut off.
    // spec: vm.dispatch.family-range-own
    #[test]
    fn a_family_nothing_runs_gives_its_range_back() {
        let mut caches = InlineCaches::new();
        let (named, unnamed, held, last) = (body(2), body(3), body(1), body(4));
        let named_base = caches.base_for(&named);
        let unnamed_base = caches.base_for(&unnamed);
        caches.base_for(&held);
        let last_base = caches.base_for(&last);
        assert_eq!(caches.table_len(), 10);
        drop((named, unnamed, last));
        let live_bases = BTreeSet::from([named_base.raw()]);
        caches.forget_families(&live_bases);
        // `last`'s range was the table's end; `unnamed`'s stays free inside.
        assert_eq!(last_base.index(), 6);
        assert_eq!(caches.table_len(), 6);
        assert_eq!(caches.base_for(&body(3)), unnamed_base);
        drop(held);
    }

    /// A body with no sends needs no range and never allocates one.
    #[test]
    fn a_family_without_sends_takes_no_room() {
        let mut caches = InlineCaches::new();
        let base = caches.base_for(&body(0));
        assert_ne!(base, FeedbackBase::NOT_ASSIGNED);
        assert_eq!(caches.table_len(), 0);
    }

    /// A decoded closure's range is fresh each time it is asked for: any
    /// range of the family's size is a correct one.
    #[test]
    fn a_fresh_range_is_appended() {
        let mut caches = InlineCaches::new();
        caches.base_for(&body(2));
        assert_eq!(caches.fresh_range(4).index(), 2);
        assert_eq!(caches.table_len(), 6);
    }

    /// A site index past its code's family, or from an unassigned base, is
    /// never used: the send runs uncached.
    // spec: vm.dispatch.site-within-family
    #[test]
    fn a_site_outside_its_family_is_uncached() {
        assert_eq!(site_index(FeedbackBase(4), 3, CallSite { number: 3 }), None);
        assert_eq!(
            site_index(FeedbackBase::NOT_ASSIGNED, 3, CallSite { number: 0 }),
            None
        );
        assert_eq!(site_index(FeedbackBase(4), 3, CallSite::UNCACHED), None);
        assert_eq!(
            site_index(FeedbackBase(4), 3, CallSite { number: 2 }),
            Some(6)
        );
    }

    /// A group of one -- every key hashes into the same two slots -- keeps
    /// three distinct keys apart by rule, evicts the least recently used
    /// when a third arrives, and `clear` vacates every key at once.
    #[test]
    fn a_global_cache_keeps_colliding_keys_apart() {
        let mut global = TestGlobal::with_groups(1);
        let selector = Symbol::NEW;
        let guards: Vec<DispatchId> = (3..6).map(DispatchId::from_counter).collect();
        let chain_of = |global: &mut TestGlobal, guard: DispatchId, rule: CacheRule| match global
            .get(guard, selector, rule)
        {
            Some(Target::Factory { chain, .. }) => Some(*chain),
            _ => None,
        };
        let chains = [Chain::Public, Chain::Super, Chain::SuperDoesNotUnderstand];
        global.insert(
            guards[0],
            selector,
            CacheRule::Public,
            factory_target(chains[0]),
        );
        global.insert(
            guards[1],
            selector,
            CacheRule::Public,
            factory_target(chains[1]),
        );
        assert_eq!(
            chain_of(&mut global, guards[0], CacheRule::Public),
            Some(chains[0])
        );
        assert_eq!(
            chain_of(&mut global, guards[1], CacheRule::Public),
            Some(chains[1])
        );
        assert_eq!(
            chain_of(&mut global, guards[0], CacheRule::Super),
            None,
            "the rule is part of the key"
        );
        global.insert(
            guards[2],
            selector,
            CacheRule::Public,
            factory_target(chains[2]),
        );
        assert_eq!(
            chain_of(&mut global, guards[0], CacheRule::Public),
            None,
            "evicted"
        );
        assert_eq!(
            chain_of(&mut global, guards[1], CacheRule::Public),
            Some(chains[1])
        );
        assert_eq!(
            chain_of(&mut global, guards[2], CacheRule::Public),
            Some(chains[2])
        );
        global.clear();
        assert!(
            guards
                .iter()
                .all(|guard| global.get(*guard, selector, CacheRule::Public).is_none())
        );
    }

    /// Two entries that agree on guard and selector but carry a different
    /// `Lexical` payload -- N's application -- answer independently: a read
    /// under one N never sees what a different N left behind, which is what
    /// lets a vacant lexical site trust a hit without having resolved its
    /// own N yet (`docs/design/dispatch.md`, "3b -- The caches").
    #[test]
    fn a_global_cache_keys_a_lexical_entry_by_its_lexical_application_too() {
        let mut global = TestGlobal::with_groups(2);
        let selector = Symbol::NEW;
        let guard = DispatchId::from_counter(3);
        let (first_lexical, second_lexical) =
            (DispatchId::from_counter(4), DispatchId::from_counter(5));
        global.insert(
            guard,
            selector,
            CacheRule::Lexical(first_lexical),
            factory_target(Chain::Protected),
        );
        assert!(matches!(
            global.get(guard, selector, CacheRule::Lexical(first_lexical)),
            Some(Target::Factory {
                chain: Chain::Protected,
                ..
            })
        ));
        assert!(
            global
                .get(guard, selector, CacheRule::Lexical(second_lexical))
                .is_none(),
            "a different N never answers from another N's entry"
        );
    }

    /// Strongtalk's `lookupCache`, `lookup_probe`/`lookup`
    /// (`prior-art/strongtalk/vm/lookup/lookupCache.cpp:188-205,231-242`): a
    /// hit at the second slot promotes it to the first, so a colliding key a
    /// later send reads survives a third key's insert even though it was
    /// inserted first, while a key nothing reads again is the one that
    /// insert evicts -- the group keeps the more recently *used* of two
    /// colliding keys, not merely the more recently inserted (which is all
    /// `insert` alone, without a promoting `get`, would give: 3b's insert
    /// evicted the first probe whatever its use, and even a non-evicting
    /// insert-only policy would still evict by insertion order, never by
    /// use).
    #[test]
    fn a_group_keeps_the_more_recently_used_of_two_keys() {
        let mut cache = TestGlobal::with_groups(1);
        let selector = Symbol::NEW;
        let (first, second, third) = (
            DispatchId::from_counter(3),
            DispatchId::from_counter(4),
            DispatchId::from_counter(5),
        );
        let target_for = factory_target;
        cache.insert(
            first,
            selector,
            CacheRule::Public,
            target_for(Chain::Public),
        );
        cache.insert(
            second,
            selector,
            CacheRule::Public,
            target_for(Chain::Protected),
        );
        // `first` sits at the group's second (least recently used) slot
        // after `second`'s insert shifted it there; reading it here promotes
        // it back to the first slot.
        assert!(
            cache.get(first, selector, CacheRule::Public).is_some(),
            "the older key is still found"
        );
        cache.insert(third, selector, CacheRule::Public, target_for(Chain::Super));
        assert!(
            cache.get(second, selector, CacheRule::Public).is_none(),
            "the key nothing read again is the one a third key evicts"
        );
        assert!(
            cache.get(first, selector, CacheRule::Public).is_some(),
            "the key a read promoted survives the third key's insert"
        );
        assert!(cache.get(third, selector, CacheRule::Public).is_some());
    }

    /// `DispatchId::NONE` names no one application, so it is never
    /// recorded as verified nor answered as one.
    #[test]
    fn no_slot_level_verification_is_recorded_or_answered_for_no_guard() {
        let mut caches = InlineCaches::new();
        let level = ApplicationIndex::from_index(1).expect("a small index");
        caches.record_slot_level(DispatchId::NONE, level);
        assert!(!caches.slot_level_verified(DispatchId::NONE, level));
        caches.verified_slot_level = Some((DispatchId::NONE, level));
        assert!(!caches.slot_level_verified(DispatchId::NONE, level));
    }

    /// A slot level verification answers only for the guard and level it
    /// was recorded for, the last one recorded, and is gone after an
    /// invalidation.
    #[test]
    fn a_slot_level_verification_answers_its_own_pair_until_invalidated() {
        let mut caches = InlineCaches::new();
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        let level = |index: usize| ApplicationIndex::from_index(index).expect("a small index");
        assert!(!caches.slot_level_verified(guard(0), level(1)));
        caches.record_slot_level(guard(0), level(1));
        assert!(caches.slot_level_verified(guard(0), level(1)));
        assert!(!caches.slot_level_verified(guard(1), level(1)));
        assert!(!caches.slot_level_verified(guard(0), level(2)));
        caches.record_slot_level(guard(1), level(1));
        assert!(!caches.slot_level_verified(guard(0), level(1)));
        caches.invalidate();
        assert!(!caches.slot_level_verified(guard(1), level(1)));
    }

    /// A collection's scrub vacates exactly what names a freed id -- a
    /// monomorphic entry's guard, a slot target's level and the guard it
    /// recorded, a polymorphic block's matching slot, a global entry's
    /// guard and a lexical rule's N, the verified slot level -- and keeps
    /// every other entry warm.
    // spec: vm.dispatch.freed-ids-scrubbed
    // spec: vm.dispatch.application-cache-key
    #[test]
    fn forgetting_freed_ids_vacates_exactly_the_entries_naming_them() {
        let mut caches = InlineCaches::new();
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        let level = |index: usize| ApplicationIndex::from_index(index).expect("a small index");
        let slot = |level, recorded_guard| Target::Slot {
            field: 0,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level,
            recorded_guard,
        };
        let kept = level(9);
        let jit = JitState::new();
        let base = caches.fresh_range(5).index();
        caches.advance_public(base, guard(0), slot(kept, DispatchId::NONE), false, &jit);
        caches.advance_public(
            base + 1,
            guard(1),
            slot(level(1), DispatchId::NONE),
            false,
            &jit,
        );
        caches.advance_public(base + 2, guard(1), slot(kept, guard(2)), false, &jit);
        caches.advance_public(
            base + 3,
            guard(1),
            slot(kept, DispatchId::NONE),
            false,
            &jit,
        );
        caches.advance_public(
            base + 4,
            guard(0),
            slot(kept, DispatchId::NONE),
            false,
            &jit,
        );
        caches.advance_public(
            base + 4,
            guard(1),
            slot(kept, DispatchId::NONE),
            false,
            &jit,
        );
        let selector = Symbol::intern("value");
        let lexical = CacheRule::Lexical(guard(0));
        for (key, rule) in [
            (guard(0), CacheRule::Public),
            (guard(1), lexical),
            (guard(1), CacheRule::Public),
        ] {
            let target = slot(kept, DispatchId::NONE);
            let cell = public_cell(key, &target, &jit);
            caches.global_insert(key, selector, rule, target, cell);
        }
        caches.record_slot_level(guard(1), level(1));
        let mut freed = FreedIds::default();
        freed.guards.extend([guard(0), guard(2)]);
        freed.applications.insert(level(1));
        caches.forget_freed(&freed);
        for site in &caches.sites[base..base + 3] {
            assert!(matches!(site.target, Target::Vacant));
        }
        assert!(!matches!(caches.sites[base + 3].target, Target::Vacant));
        assert!(matches!(
            caches.sites[base + 4].target,
            Target::Polymorphic { .. }
        ));
        assert!(caches.polymorphic_hit(base + 4, guard(0)).is_none());
        assert!(caches.polymorphic_hit(base + 4, guard(1)).is_some());
        assert!(
            caches
                .global_get(guard(0), selector, CacheRule::Public)
                .is_none()
        );
        assert!(caches.global_get(guard(1), selector, lexical).is_none());
        assert!(
            caches
                .global_get(guard(1), selector, CacheRule::Public)
                .is_some()
        );
        assert!(!caches.slot_level_verified(guard(1), level(1)));
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
    }

    /// Two unrelated classes, `Edited` and `Untouched`, each sent `value`
    /// by `warm:and:`, their nested-class accessors sent by `classes`, and
    /// a lexical send of `Edited`'s `helper` from `Edited`'s nested `Deep`;
    /// `Sub`, a subclass of `Edited`, and `Mixed`, whose `<:` clause
    /// applies `Edited`, each sent `value` by `warmLevels`, which also
    /// sends `new` to `Sub`, `Mixed`, `Edited` and `Untouched`; and
    /// `subAdded`, which sends the method the install adds to a new `Sub`.
    const AN_EDITED_AND_AN_UNTOUCHED_CLASS: &str = indoc::indoc! {"
        class Program = Object new () (
          public class Edited = Object new () (
            public value = ( ^1 )
            public helper = ( ^2 )
            public class Deep = Object new () (
              public run = ( ^helper )
            )
          )
          public class Untouched = Object new () (
            public value = ( ^3 )
          )
          public warm: edited and: untouched = (
            edited value.
            untouched value.
            ^0
          )
          public classes = (
            Edited.
            Untouched.
            ^0
          )
          public class Sub = Edited () ()
          public class Mixed = Object new <: Edited () ()
          public warmLevels = (
            Sub new value.
            Mixed new value.
            Edited new.
            Untouched new.
            ^0
          )
          public subAdded = ( ^Sub new added )
        ) : ()
    "};

    /// An install vacates exactly what names an application it re-applies
    /// or a declaration it replaces, with its cell -- `Edited`'s site
    /// entry, the entries of a subclass and of a `<:` level over `Edited`,
    /// `Edited new`'s factory entry, guarded by `Edited`'s metaclass, whose
    /// class side the install replaced, the global-cache entry whose
    /// lexical rule names `Edited`'s application, the verified pair naming
    /// `Edited`'s level, and the accessor's entry naming `Edited`'s
    /// replaced declaration -- and keeps `Untouched`'s entries and cells
    /// as they were, every cell agreeing with its entry after. `Sub new`'s
    /// and `Mixed new`'s factory entries stay too: §3.2 inherits no class
    /// side, so each metaclass applies its own class side to `Class`, which
    /// the install changes for neither, and the kept entry instantiates
    /// `Sub` in its new layout.
    /// The cells name machine code: every body is compiled at its first
    /// entry. A subclass in another module is re-applied as this one is;
    /// the stress mode `VERIFY_CACHES` checks every entry against a fresh
    /// lookup after each install of the suite, that one among them.
    // spec: vm.dispatch.invalidation-after-change
    #[test]
    fn an_install_vacates_only_entries_naming_a_reapplied_application() {
        let source = AN_EDITED_AND_AN_UNTOUCHED_CLASS;
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = crate::Interpreter::bootstrap();
        // Each would vacate every cache between the warming and the
        // install: the stress mode `CLEAR_CACHES` at every safepoint, a
        // breakpoint or a step through a fast path's switch.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::ClearCaches, false);
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
        }
        interpreter.set_stress(StressMode::CompileEarly, true);
        let class = interpreter.load_module(&resolved);
        let program = expect_ok(interpreter.instantiate(&class, &[]), "a Program");
        let edited_class = expect_ok(
            interpreter.send(&program, Symbol::intern("Edited"), &[]),
            "Edited",
        );
        let untouched_class = expect_ok(
            interpreter.send(&program, Symbol::intern("Untouched"), &[]),
            "Untouched",
        );
        let edited = expect_ok(
            interpreter.send(&edited_class, Symbol::NEW, &[]),
            "an Edited",
        );
        let untouched = expect_ok(
            interpreter.send(&untouched_class, Symbol::NEW, &[]),
            "an Untouched",
        );
        let deep_class = expect_ok(
            interpreter.send(&edited, Symbol::intern("Deep"), &[]),
            "Deep",
        );
        let deep = expect_ok(interpreter.send(&deep_class, Symbol::NEW, &[]), "a Deep");
        for _ in 0..2 {
            expect_ok(
                interpreter.send(
                    &program,
                    Symbol::intern("warm:and:"),
                    &[edited.clone(), untouched.clone()],
                ),
                "warm:and:",
            );
            expect_ok(
                interpreter.send(&program, Symbol::intern("classes"), &[]),
                "classes",
            );
            expect_ok(interpreter.send(&deep, Symbol::intern("run"), &[]), "run");
            expect_ok(
                interpreter.send(&program, Symbol::intern("warmLevels"), &[]),
                "warmLevels",
            );
        }
        interpreter.enter(|mutator| {
            let edited_object = mutator.fetch(&edited_class).as_object().expect("a class");
            let edited_guard = mutator.heap.class_dispatch_ids(edited_object).instances;
            let edited_level = mutator
                .heap
                .class_application_index(edited_object)
                .expect("applied");
            let program_object = mutator.fetch(&class).as_object().expect("a class");
            let program_mixin = mutator
                .heap
                .class_application(program_object)
                .expect("applied")
                .mixin
                .clone();
            let code_of = |selector: &str| {
                program_mixin
                    .compiled_method(Symbol::intern(selector))
                    .expect("Program has the method")
                    .code
                    .clone()
            };
            let value_sites = mutator
                .caches
                .site_indices_of(&code_of("warm:and:"), Symbol::intern("value"));
            let edited_site = value_sites[0].expect("warmed");
            let untouched_site = value_sites[1].expect("warmed");
            let accessor_sites = |name: &str| {
                mutator
                    .caches
                    .site_indices_of(&code_of("classes"), Symbol::intern(name))[0]
                    .expect("warmed")
            };
            let edited_accessor = accessor_sites("Edited");
            let untouched_accessor = accessor_sites("Untouched");
            let warmed = |sites: Vec<Option<usize>>| -> Vec<usize> {
                sites
                    .into_iter()
                    .map(|site| site.expect("warmed"))
                    .collect()
            };
            let level_values = warmed(
                mutator
                    .caches
                    .site_indices_of(&code_of("warmLevels"), Symbol::intern("value")),
            );
            let factories = warmed(
                mutator
                    .caches
                    .site_indices_of(&code_of("warmLevels"), Symbol::NEW),
            );
            // `Sub`'s and `Mixed`'s `value`, and `Edited`'s `new`.
            let reapplied: Vec<usize> = std::iter::once(edited_site)
                .chain(level_values.iter().copied())
                .chain(std::iter::once(factories[2]))
                .collect();
            let lexical_naming_edited = |caches: &InlineCaches| {
                caches.global.entries.iter().any(|entry| {
                    !entry.is_vacant() && entry.rule == CacheRule::Lexical(edited_guard)
                })
            };
            let caches = &mutator.caches;
            assert_eq!(caches.sites[edited_site].guard, edited_guard);
            assert!(matches!(
                caches.sites[edited_accessor].target,
                Target::NestedClass { .. }
            ));
            assert!(lexical_naming_edited(caches), "the lexical entry is warm");
            for site in &reapplied {
                assert!(
                    !matches!(caches.sites[*site].target, Target::Vacant),
                    "every entry over `Edited` is warm"
                );
                assert_ne!(caches.cells.site(*site), Cell::VACANT);
            }
            assert!(matches!(
                caches.sites[factories[2]].target,
                Target::Factory { .. }
            ));
            // `Untouched`'s, and the factories of `Sub`, `Mixed` and
            // `Untouched`.
            let untouched_sites = [
                untouched_site,
                untouched_accessor,
                factories[0],
                factories[1],
                factories[3],
            ];
            let untouched_before: Vec<(CacheEntry, Cell)> = untouched_sites
                .iter()
                .map(|site| (caches.sites[*site].clone(), caches.cells.site(*site)))
                .collect();
            assert!(
                untouched_before
                    .iter()
                    .all(|(entry, _)| !matches!(entry.target, Target::Vacant)),
                "Untouched's entries are warm"
            );
            mutator.caches.record_slot_level(edited_guard, edited_level);

            let edited_id = mutator
                .heap
                .known_mixin_id(
                    &mutator
                        .heap
                        .class_application(edited_object)
                        .expect("applied")
                        .mixin,
                )
                .expect("registered");
            let edit = crate::interpreter::edit::Edit {
                header: None,
                instance_side: vec![crate::interpreter::edit::MemberEdit::AddMethod(
                    "public added = ( ^4 )".to_string(),
                )],
                class_side: Vec::new(),
                new_name: None,
            };
            if let Err(diagnostic) = mutator.install_one(edited_id, &edit) {
                panic!("the install was refused: {diagnostic}");
            }

            let caches = &mutator.caches;
            assert!(matches!(caches.sites[edited_site].target, Target::Vacant));
            assert!(
                matches!(caches.sites[edited_accessor].target, Target::Vacant),
                "the accessor's entry named the replaced declaration"
            );
            assert!(!lexical_naming_edited(caches));
            assert!(!caches.slot_level_verified(edited_guard, edited_level));
            for site in reapplied.iter().chain([&edited_accessor]) {
                assert!(
                    matches!(caches.sites[*site].target, Target::Vacant),
                    "an entry over `Edited` is vacated"
                );
                assert_eq!(caches.cells.site(*site), Cell::VACANT);
            }
            for (site, (before, cell)) in untouched_sites.iter().zip(&untouched_before) {
                let after = &caches.sites[*site];
                assert_eq!(before.guard, after.guard);
                assert_eq!(caches.state_of(before), caches.state_of(after));
                assert_eq!(caches.cells.site(*site), *cell, "the cell stays");
            }
            assert_eq!(caches.verify_cells(&mutator.heap, &mutator.jit), Ok(()));
        });
        let added = expect_ok(
            interpreter.send(&program, Symbol::intern("subAdded"), &[]),
            "subAdded",
        );
        let added = interpreter.enter(|mutator| mutator.fetch(&added).as_small_integer());
        assert_eq!(added, Some(4), "the kept factory entry makes a new `Sub`");
    }

    /// A site moves vacant, monomorphic, polymorphic in the order first
    /// seen, megamorphic on a fifth guard, and gives its block back.
    #[test]
    fn a_site_moves_through_its_states() {
        let mut caches = InlineCaches::new();
        let base = caches.fresh_range(1);
        let index = base.index();
        let slot = |field| Target::Slot {
            field,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level: ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        let jit = JitState::new();
        caches.advance_public(index, guard(0), slot(0), false, &jit);
        assert_eq!(
            caches.state_of(&caches.sites[index]),
            CallSiteState::Monomorphic(CachedTarget {
                kind: CachedTargetKind::Slot { field: 0 },
                private: false
            })
        );
        for number in 1..4 {
            caches.advance_public(index, guard(number), slot(number), false, &jit);
        }
        let fields = match caches.state_of(&caches.sites[index]) {
            CallSiteState::Polymorphic(targets) => targets
                .into_iter()
                .map(|target| target.kind)
                .collect::<Vec<_>>(),
            _ => panic!("four guards make a polymorphic site"),
        };
        assert_eq!(
            fields,
            (0..4)
                .map(|field| CachedTargetKind::Slot { field })
                .collect::<Vec<_>>()
        );
        assert!(matches!(
            caches.polymorphic_hit(index, guard(2)),
            Some(Target::Slot { field: 2, .. })
        ));
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
        caches.advance_public(index, guard(4), slot(4), false, &jit);
        assert_eq!(
            caches.state_of(&caches.sites[index]),
            CallSiteState::Megamorphic
        );
        assert_eq!(caches.free_blocks, vec![0]);
        assert!(caches.polymorphic_hit(index, guard(2)).is_none());
        // A private target never enters a site decided non-private.
        caches.advance_public(index, guard(5), slot(5), true, &jit);
        assert_eq!(
            caches.state_of(&caches.sites[index]),
            CallSiteState::Megamorphic
        );
        // Out of range is a no-op, not a panic.
        caches.advance_public(usize::MAX, guard(0), slot(0), false, &jit);
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
    }

    /// Caches with one site filled and one left vacant, and one global
    /// entry filled among the vacant rest, each cell as its entry's: the
    /// ground the forged cells below disagree with.
    fn caches_to_forge(jit: &JitState) -> (InlineCaches, usize, usize, usize) {
        let mut caches = InlineCaches::new();
        let base = caches.fresh_range(2).index();
        let slot = Target::Slot {
            field: 0,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level: ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let guard = DispatchId::from_counter(DispatchId::FIRST_MINTED);
        caches.advance_public(base, guard, slot.clone(), false, jit);
        let cell = public_cell(guard, &slot, jit);
        caches.global_insert(
            guard,
            Symbol::intern("value"),
            CacheRule::Public,
            slot,
            cell,
        );
        let row = caches
            .global
            .entries
            .iter()
            .position(|entry| !entry.is_vacant())
            .expect("the inserted entry");
        assert_eq!(caches.verify_cells_against(&|_| None, jit), Ok(()));
        (caches, base, base + 1, row)
    }

    /// The verification's answer for `caches`, which must find a breach.
    fn breach_found(caches: &InlineCaches, jit: &JitState) -> String {
        match caches.verify_cells_against(&|_| None, jit) {
            Ok(()) => panic!("the forged cell went unnoticed"),
            Err(problem) => problem,
        }
    }

    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_verification_finds_a_vacant_site_s_cell_that_is_not_vacant() {
        let jit = JitState::new();
        let (mut caches, _, vacant, _) = caches_to_forge(&jit);
        caches.cells.write_site(
            vacant,
            Cell {
                level: 1,
                ..Cell::VACANT
            },
        );
        let problem = breach_found(&caches, &jit);
        assert!(
            problem.starts_with(&format!("site {vacant}: a vacant entry's cell reads")),
            "{problem}"
        );
    }

    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_verification_finds_a_filled_site_s_cell_disagreeing_with_its_entry() {
        let jit = JitState::new();
        let (mut caches, filled, _, _) = caches_to_forge(&jit);
        let cell = caches.cells.site(filled);
        caches.cells.write_site(
            filled,
            Cell {
                level: cell.level + 1,
                ..cell
            },
        );
        let problem = breach_found(&caches, &jit);
        assert!(
            problem.starts_with(&format!("site {filled}: the cell reads")),
            "{problem}"
        );
    }

    /// A filled slot of a polymorphic block whose cell disagrees with it
    /// is reported by its block and slot.
    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_verification_finds_a_polymorphic_block_slot_s_cell_disagreeing_with_its_slot() {
        let jit = JitState::new();
        let mut caches = InlineCaches::new();
        let index = caches.fresh_range(1).index();
        let slot = |field| Target::Slot {
            field,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level: ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        for number in 0..3 {
            caches.advance_public(index, guard(number), slot(number), false, &jit);
        }
        let Target::Polymorphic { block, .. } = caches.sites[index].target else {
            panic!("three guards make a polymorphic site");
        };
        assert_eq!(caches.verify_cells_against(&|_| None, &jit), Ok(()));
        let position = 1;
        let cell = caches.cells.block_cell(block, position);
        caches.cells.write_block_cell(
            block,
            position,
            Cell {
                level: cell.level + 1,
                ..cell
            },
        );
        let problem = breach_found(&caches, &jit);
        assert!(
            problem.starts_with(&format!("block {block} slot {position}: the cell reads")),
            "{problem}"
        );
    }

    /// Every vacant row is read, wherever it stands in its run of vacant
    /// entries: right before the filled one, right after it, and the last.
    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_verification_finds_a_vacant_global_row_that_is_not_vacant() {
        let jit = JitState::new();
        let (caches, _, _, filled) = caches_to_forge(&jit);
        let last = caches.global.entries.len() - 1;
        for row in [0, filled.saturating_sub(1), filled + 1, last] {
            if row == filled {
                continue;
            }
            let (mut caches, _, _, _) = caches_to_forge(&jit);
            caches.cells.write_global_row(
                row,
                GlobalRow {
                    selector: 7,
                    ..GlobalRow::VACANT
                },
            );
            let problem = breach_found(&caches, &jit);
            assert!(
                problem.starts_with(&format!("global row {row} of a vacant entry reads")),
                "{problem}"
            );
        }
        // The padding is no field of a row, which `from_words` reads.
        let mut words = GlobalRow::VACANT.words();
        words[cells::ROW_WORDS - 1] = 1;
        assert!(GlobalRow::reads_vacant(&words));
    }

    // spec: vm.machine.cells-follow-entries
    #[test]
    fn the_verification_finds_a_filled_global_row_disagreeing_with_its_entry() {
        let jit = JitState::new();
        let (mut caches, _, _, filled) = caches_to_forge(&jit);
        let row = caches.cells.global_row(filled);
        caches.cells.write_global_row(
            filled,
            GlobalRow {
                level: row.level + 1,
                ..row
            },
        );
        let problem = breach_found(&caches, &jit);
        assert!(
            problem.starts_with(&format!("global row {filled} reads")),
            "{problem}"
        );
    }

    /// The verification hands over the entry word of every cell of an
    /// entry that holds something, in the order of the tables, and of no
    /// vacant one's: what the code zone's check holds to naming no twin.
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn the_verification_visits_every_filled_cell_s_entry() {
        let jit = JitState::new();
        let (caches, filled, _, row) = caches_to_forge(&jit);
        let mut visited = Vec::new();
        let result = caches.verify_cells_visiting_against(&|_| None, &jit, &mut |entry| {
            visited.push(entry);
        });
        assert_eq!(result, Ok(()));
        assert_eq!(
            visited,
            [
                caches.cells.site(filled).entry,
                caches.cells.global_row(row).entry
            ]
        );
    }

    /// A site saw only receivers of a guard while it caches at least one
    /// and every one it caches has that guard: vacant answers false, one
    /// entry of the guard true, a polymorphic block with another guard
    /// beside it false (Json's `nil` beside its `SmallInteger`s), a block
    /// whose every slot named a freed id false, and megamorphic false.
    #[test]
    fn a_site_saw_only_a_guard_while_it_caches_that_guard_alone() {
        let mut caches = InlineCaches::new();
        let base = caches.fresh_range(5);
        let slot = |field| Target::Slot {
            field,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level: ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        };
        let guard = |number: u32| DispatchId::from_counter(DispatchId::FIRST_MINTED + number);
        let float = guard(0);
        let jit = JitState::new();
        let saw_only = |caches: &InlineCaches, number: u32| {
            caches.saw_only_receivers_of(base, 5, CallSite { number }, float)
        };
        let index = |number: usize| base.index() + number;
        assert!(!saw_only(&caches, 0), "vacant");
        caches.advance_public(index(1), float, slot(0), false, &jit);
        assert!(saw_only(&caches, 1), "monomorphic of the guard");
        caches.advance_public(index(2), float, slot(0), false, &jit);
        caches.advance_public(index(2), guard(1), slot(1), false, &jit);
        assert!(
            matches!(caches.sites[index(2)].target, Target::Polymorphic { .. }),
            "two guards make a polymorphic site"
        );
        assert!(!saw_only(&caches, 2), "another guard beside it");
        caches.advance_public(index(3), float, slot(0), false, &jit);
        caches.advance_public(index(3), guard(2), slot(1), false, &jit);
        let mut freed = FreedIds::default();
        freed.guards.extend([float, guard(2)]);
        caches.forget_freed(&freed);
        assert!(
            matches!(caches.sites[index(3)].target, Target::Polymorphic { .. }),
            "a block whose slots are all vacant stays polymorphic"
        );
        assert!(!saw_only(&caches, 3), "a block with nothing cached");
        for number in 0..5 {
            caches.advance_public(index(4), guard(number), slot(number), false, &jit);
        }
        assert_eq!(
            caches.state_of(&caches.sites[index(4)]),
            CallSiteState::Megamorphic
        );
        assert!(!saw_only(&caches, 4), "megamorphic");
        assert!(!saw_only(&caches, 5), "outside the family");
    }

    /// An entry holds no handle and is the size the pool's blocks are laid
    /// out for.
    #[cfg(all(target_pointer_width = "64", not(debug_assertions)))]
    #[test]
    fn an_entry_stays_the_size_the_caches_were_measured_at() {
        assert_eq!(std::mem::size_of::<Target>(), 16);
        assert_eq!(std::mem::size_of::<CacheEntry>(), 24);
        // Pins the global cache's own entry: `CacheRule`'s `Lexical` payload
        // is a `DispatchId`, which padding happens to absorb today -- add a
        // second payload to any rule and this catches it silently doubling
        // the cache's footprint instead of a passing test hiding it.
        assert_eq!(std::mem::size_of::<GlobalEntry>(), 32);
    }

    /// A slot target, for the tests of the executed and trapped bits,
    /// which read nothing of it.
    fn any_slot() -> Target {
        Target::Slot {
            field: 0,
            kind: AccessorKind::Getter,
            chain: Chain::Public,
            level: ApplicationIndex::UNREGISTERED,
            recorded_guard: DispatchId::NONE,
        }
    }

    /// An invalidation vacates a site but does not make it one that never
    /// ran: a speculation that it never runs would trap at once.
    #[test]
    fn a_site_filled_once_stays_executed_through_an_invalidation() {
        let mut caches = InlineCaches::new();
        let jit = JitState::new();
        let base = caches.fresh_range(3);
        let site = 1;
        let guard = DispatchId::from_counter(DispatchId::FIRST_MINTED);
        assert!(!caches.site_executed(base, site));
        caches.advance_public(base.index() + 1, guard, any_slot(), false, &jit);
        assert!(caches.site_executed(base, site));
        assert!(!caches.site_executed(base, 0), "its neighbour never ran");
        caches.invalidate();
        assert!(matches!(
            caches.sites[base.index() + 1].target,
            Target::Vacant
        ));
        assert!(caches.site_executed(base, site));
        caches.note_decline(base, site);
        caches.invalidate();
        assert!(
            caches.site_declined(base, site),
            "a decline outlives an invalidation"
        );
        assert!(!caches.site_declined(base, 0));
        let mut freed = FreedIds::default();
        freed.guards.insert(guard);
        caches.advance_public(base.index() + 1, guard, any_slot(), false, &jit);
        caches.forget_freed(&freed);
        assert!(caches.site_executed(base, site));
    }

    /// A family a collection drops gives its range to the next family,
    /// whose sends have not run: the range's bits go with the family.
    #[test]
    fn a_forgotten_family_forgets_that_its_sites_ran() {
        let mut caches = InlineCaches::new();
        let jit = JitState::new();
        let (forgotten, held) = (body(2), body(1));
        let base = caches.base_for(&forgotten);
        caches.base_for(&held);
        let site = 1;
        let guard = DispatchId::from_counter(DispatchId::FIRST_MINTED);
        caches.advance_public(base.index() + 1, guard, any_slot(), false, &jit);
        assert!(!caches.note_trap(base, site));
        caches.note_decline(base, site);
        assert!(caches.site_executed(base, site));
        drop(forgotten);
        caches.forget_families(&BTreeSet::new());
        assert!(!caches.site_executed(base, site));
        assert!(!caches.site_trapped(base, site));
        assert!(!caches.site_declined(base, site));
        // The range, inside the table, serves the next family afresh.
        assert_eq!(caches.base_for(&body(2)), base);
        assert!(!caches.site_executed(base, site));
        drop(held);
    }

    /// The bits stay with their family's sites as a slide moves them, and
    /// the free tail a truncation cut off grows back clear.
    #[test]
    fn a_slide_carries_the_executed_trapped_and_declined_bits() {
        let mut caches = InlineCaches::new();
        let jit = JitState::new();
        let (dropped, moved) = (body(2), body(2));
        caches.base_for(&dropped);
        let old_base = caches.base_for(&moved);
        let guard = DispatchId::from_counter(DispatchId::FIRST_MINTED);
        caches.advance_public(old_base.index() + 1, guard, any_slot(), false, &jit);
        caches.note_trap(old_base, 0);
        caches.note_decline(old_base, 1);
        drop(dropped);
        caches.forget_families(&BTreeSet::new());
        let slide = caches.plan_slide().expect("half the table is free");
        caches.apply_slide(&slide);
        let new_base = slide.remap_base(old_base);
        assert_eq!(new_base.index(), 0);
        assert!(caches.site_executed(new_base, 1));
        assert!(!caches.site_executed(new_base, 0));
        assert!(caches.site_trapped(new_base, 0));
        assert!(!caches.site_trapped(new_base, 1));
        assert!(caches.site_declined(new_base, 1));
        assert!(!caches.site_declined(new_base, 0));
        let fresh = caches.fresh_range(2);
        assert_eq!(fresh.index(), 2);
        assert!(!caches.site_executed(fresh, 1));
        assert!(!caches.site_trapped(fresh, 0));
        assert!(!caches.site_declined(fresh, 1));
        drop(moved);
    }

    /// The first trap at a site says it is the first; every later one
    /// that it trapped before. A family the table had no room for keeps
    /// no record, and reads as executed and trapped so that nothing is
    /// speculated on it.
    #[test]
    fn a_second_trap_at_a_site_says_it_trapped_before() {
        let mut caches = InlineCaches::new();
        let base = caches.fresh_range(2);
        let site = 1;
        assert!(!caches.site_trapped(base, site));
        assert!(!caches.note_trap(base, site));
        assert!(caches.site_trapped(base, site));
        assert!(caches.note_trap(base, site));
        assert!(!caches.site_trapped(base, 0));
        let unassigned = FeedbackBase::NOT_ASSIGNED;
        assert!(caches.site_executed(unassigned, 0));
        assert!(caches.site_trapped(unassigned, 0));
        assert!(caches.note_trap(unassigned, 0));
    }

    /// A decline is recorded at its site alone, and a family the table had
    /// no room for, which records nothing, reads as declined so that no
    /// allocation is expressed on it.
    #[test]
    fn a_decline_is_recorded_at_its_site() {
        let mut caches = InlineCaches::new();
        let base = caches.fresh_range(2);
        assert!(!caches.site_declined(base, 1));
        caches.note_decline(base, 1);
        assert!(caches.site_declined(base, 1));
        assert!(!caches.site_declined(base, 0));
        assert!(!caches.site_trapped(base, 1), "a decline is no trap");
        let unassigned = FeedbackBase::NOT_ASSIGNED;
        caches.note_decline(unassigned, 0);
        assert!(caches.site_declined(unassigned, 0));
    }

    /// A factory entry records the body the lookup found, and a hit hands
    /// that very body to the factory's activation: the guard -- the
    /// metaclass's instances id -- fixes the entry, so the hit reads nothing
    /// of the method table again.
    #[test]
    fn a_factory_hit_pushes_the_body_the_fill_recorded() {
        let source = "class Plain = Object new () () : ()\n";
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = crate::Interpreter::bootstrap();
        let class = interpreter.load_module(&resolved);
        interpreter.enter(|mutator| {
            let receiver = mutator.fetch(&class);
            let found = mutator.resolve_public(receiver, Symbol::NEW);
            let Resolved::Factory {
                code: found_code, ..
            } = &found
            else {
                panic!("`new` resolves to the factory entry");
            };
            let found_code = found_code.clone();
            let key = SendKey {
                guard: mutator.heap.dispatch_id(receiver),
                rule: CacheRule::Public,
                receiver: &receiver,
                lexical_class: None,
                superclass: None,
                current_class: None,
            };
            let target = record(mutator, &found, key).expect("a factory is recorded");
            let Target::Factory { code: recorded, .. } = &target else {
                panic!("a factory is recorded as one");
            };
            assert!(Rc::ptr_eq(recorded, &found_code));
            let (hit, _) = materialize(mutator, target, key).expect("a hit");
            match mutator.act::<crate::vm::Plain>(hit, receiver, Symbol::NEW, Arguments::NONE) {
                Ok(crate::interpreter::Step::Factory { code, .. }) => {
                    assert!(
                        Rc::ptr_eq(&code, &found_code),
                        "the hit pushes the recorded body"
                    );
                }
                _ => panic!("a factory hit decides the factory's activation"),
            }
        });
    }

    fn expect_ok(result: crate::HostResult, what: &str) -> crate::Root {
        match result {
            Ok(root) => root,
            Err(crate::HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(crate::HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    /// The one site `narrow Inner` fills for `Narrow`, whose hidden slot is
    /// field 0; a forward then replaces the enclosing object with a `Wide`,
    /// whose hidden slot is field 3. The next sends miss `Narrow`'s guard
    /// and answer the `Wide`'s own class -- never what field 0 of the `Wide`
    /// holds -- and the entry they leave records field 3.
    #[test]
    fn a_nested_class_hit_after_the_enclosing_object_was_reshaped_takes_the_slow_path() {
        let source = indoc::indoc! {"
            class Subject = Object new () (
              class Narrow = Object new () (
                public class Inner = Object new () ()
              )
              class Wide = Object new (
                | first ::= 1. second ::= 2. third ::= 3. |
              ) (
                public class Inner = Object new () ()
              )
              public run: mirror = (
                | narrow wide classes |
                narrow:: Narrow new.
                wide:: Wide new.
                classes:: Array new: 3.
                1 to: 3 do: [:index |
                  classes at: index put: narrow Inner.
                  index = 1 ifTrue: [
                    mirror elementsOf: {narrow} forwardIdentityToElementsOf: {wide} ifFail: [^4].
                  ].
                ].
                (classes at: 1) == (classes at: 2) ifTrue: [^1].
                (classes at: 2) == (classes at: 3) ifFalse: [^2].
                (classes at: 3) == wide Inner ifFalse: [^3].
                ^0
              )
            ) : ()
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = crate::Interpreter::bootstrap();
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::ClearCaches, false);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let mirror = interpreter.enter(|mutator| {
            let mirror = mutator.vm_mirror();
            mutator.stash(mirror)
        });
        let answer = expect_ok(
            interpreter.send(&instance, Symbol::intern("run:"), &[mirror]),
            "run:",
        );
        let answer = interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer());
        assert_eq!(answer, Some(0));
        assert_eq!(
            interpreter.call_site_states(
                &class,
                MethodSide::Instance,
                Symbol::intern("run:"),
                Symbol::intern("Inner"),
            ),
            vec![
                CallSiteState::Monomorphic(CachedTarget {
                    kind: CachedTargetKind::NestedClass {
                        name: Symbol::intern("Inner"),
                        field: Some(3),
                    },
                    private: false,
                }),
                CallSiteState::Monomorphic(CachedTarget {
                    kind: CachedTargetKind::NestedClass {
                        name: Symbol::intern("Inner"),
                        field: Some(3),
                    },
                    private: false,
                }),
            ]
        );
    }
}
