//! The code zone's compaction, as Cog compacts its method zone
//! (`docs/design/execution.md`, "The code zone"). Cog's citations here are
//! to `prior-art/opensmalltalk-vm/src/spur64.cog/` (`cogitX64SysV.c`, or
//! `cointerp.c` where named).
//!
//! A compile that finds no room asks for a compaction and puts its body
//! back to counting (`compile_into_slot`); the run loop's next safepoint
//! serves the request (`Interpreter::safepoint`), where machine code is
//! not running and so no return address into the zone exists: moving a
//! body needs no walk of the compiled frames. The compaction marks the
//! bodies activations run, frees what is always freed and then the least
//! used until a quarter of the bodies' room past the stubs is free, and
//! at least what the compile that found no room needed, plans each
//! survivor's new
//! place, remaps every address outside the bodies that names one -- the
//! cells and the machine entry rows -- slides the survivors' bytes down,
//! and rewrites the JIT's own records, in the order of Cog's
//! `compactCogCompiledCode` (`:5852-5873`).
//!
//! A body is position-independent: stubs and leaves are reached through
//! the entry block's words, callees through cells, its data words relative
//! to `rip`. The stubs lie below every body and never move, so the entry
//! block's lasting words stay current. A compiled frame names its body by
//! code and program counter, never by address, so a frame stopped in code
//! a compaction freed resumes interpreted (`jit::resumed`).
//!
//! A lean body and its twin are one body to every step here: the twin is
//! freed whenever its lean body is, by death, abandonment, a freed feedback
//! range or usage, and never alone, so that it takes the lean body's usage;
//! each copy moves on its own, and the lean body's transfer words, which name
//! the twin's code, are written afresh once the copies moved. Optimized
//! code is freed whenever its baseline body is, and here with it, the
//! pair judged by its more used copy; only its own exits free it alone
//! (`jit::abandon_optimized`).

#[cfg(ns_jit)]
use std::rc::Rc;

use ns_memory::CodeOffset;

use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::interpreter::Mutator;
use crate::interpreter::inline_cache::{FeedbackBase, SiteSlide};

use super::{
    BODY_ALIGNMENT, BodyIndex, BodyState, COMPILED, CopyDependencies, InstalledBody, JitState, Tier,
};
use crate::trace_events::{
    CodeTier, CompactionFreeing, FreeCause, Pending, PendingKind, TraceCategory,
};

/// The usage a body is born with: what Cog's `initialMethodUsageCount`
/// answers for a method whose primitive has no machine-code generator
/// (`:9392-9405`), as no body here has one.
pub(crate) const INITIAL_USAGE: u8 = 2;

/// The usage of a body an activation runs, Cog's `CMMaxUsageCount`
/// (`:85`), which `markMethodAndReferents` sets an active method to
/// (`:10648-10649`).
pub(crate) const MAXIMUM_USAGE: u8 = 7;

/// The usage a cell or a machine entry row written to name a body raises
/// it to at most: Cog raises a linked send's target only while it is below
/// `CMMaxUsageCount / 2` (`:9207-9208`), so that only an active body
/// reaches the maximum.
pub(crate) const LINKED_USAGE_CEILING: u8 = MAXIMUM_USAGE / 2;

/// The compiles an exhausted zone holds before it asks for a compaction
/// again, after one compaction left it exhausted; each further fruitless
/// compaction in a row doubles it.
///
/// Cog compacts at every compile that finds no room
/// (`callForCogCompiledCodeCompaction`, `cointerp.c:15039-15045`), so its
/// zone is never exhausted for longer than the next failed compile; here
/// a compaction also walks every cell, so a zone full of active code
/// would pay that walk at every held entry. Doubling bounds the fruitless
/// compactions to the logarithm of the entries held, and the wait for the
/// first compaction after the active code returned to at most twice the
/// entries held since the zone became exhausted -- counted in entries, so
/// the rule depends neither on allocation, as a full collection does, nor
/// on time. A held compile is an interpreted entry of a body that came
/// due, and a fruitless compaction costs a walk over the cells and the
/// bodies, the order of a few dozen such entries: 64 keeps the retries
/// below what the held entries cost.
pub(crate) const COMPILES_HELD_BEFORE_RETRY: u32 = 64;

/// The most doublings of `COMPILES_HELD_BEFORE_RETRY`: as many as a `u32`
/// holds, 64 << 25 being its highest power of two.
const MAXIMUM_RETRY_DOUBLINGS: u32 = u32::BITS - 1 - COMPILES_HELD_BEFORE_RETRY.trailing_zeros();

/// The compiles an exhausted zone holds before it asks for a compaction
/// again, after `fruitless_compactions` compactions in a row left it
/// exhausted.
pub(crate) fn compiles_held_before_retry(fruitless_compactions: u32) -> u32 {
    let doublings = fruitless_compactions
        .saturating_sub(1)
        .min(MAXIMUM_RETRY_DOUBLINGS);
    COMPILES_HELD_BEFORE_RETRY << doublings
}

/// Which bodies a compaction frees beyond those always freed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Freeing {
    /// Cog's: the least used first, every body whose usage is at most 0,
    /// then at most 1, and so on below `MAXIMUM_USAGE`, until a quarter of
    /// the bodies' room past the stubs is free, and at least what the
    /// compile that found no room needed (`freeOlderMethodsForCompaction`,
    /// `:13512-13540`).
    ToAQuarter,
    /// The zone stress mode's: every body below `MAXIMUM_USAGE`, so every
    /// body no activation runs is freed and compiled again, and every
    /// other moves whenever something below it was freed.
    EveryInactiveBody,
}

impl Freeing {
    /// The freeing as a trace event names it.
    fn traced(self) -> CompactionFreeing {
        match self {
            Freeing::ToAQuarter => CompactionFreeing::ToAQuarter,
            Freeing::EveryInactiveBody => CompactionFreeing::EveryInactiveBody,
        }
    }
}

/// Where a compaction puts each surviving body: the survivors in
/// ascending order, each at the next multiple of its own alignment from
/// the end of the stubs, which yields the old start to new start table
/// Cog's `planCompaction` keeps in each method's header (`:13713-13728`).
pub(crate) struct CompactionPlan {
    /// The executable address of the zone's offset 0.
    base: u64,
    /// Where the bodies begin, past the stubs.
    bodies_start: u32,
    /// Where the bodies ended before the compaction, and so where an
    /// address the plan remaps may lie.
    old_end: u32,
    /// Where the zone's next body goes once the survivors are moved.
    new_end: u32,
    /// The executable address of the miss stub, which a cell naming a
    /// freed body names instead.
    miss_stub: u64,
    /// Every survivor, ascending by its old start.
    survivors: Vec<Survivor>,
}

/// A body that survives a compaction: its old place and its new start, and
/// whether anything may enter it there. One nothing enters any more is kept
/// for the frames that stand in it, and moves with the rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Survivor {
    pub(crate) old_start: u32,
    pub(crate) old_end: u32,
    pub(crate) new_start: u32,
    pub(crate) entrant: bool,
}

impl Survivor {
    /// How far the body moves down.
    pub(crate) fn delta(self) -> u32 {
        self.old_start - self.new_start
    }
}

/// A body as a plan sees it: its place, its alignment, and what may still
/// use it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlannedBody {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) alignment: u32,
    pub(crate) state: BodyState,
}

/// What a plan says of an address outside the bodies that names one.
enum Remapped {
    /// No body's: a stub's, or none.
    Outside,
    /// Inside a survivor: where it lies once the survivor moved.
    Moved(u64),
    /// Inside a body nothing may enter: a reclaimed one, or one kept only
    /// for the frames that stand in it.
    Freed,
}

impl CompactionPlan {
    /// The plan for `bodies`, ascending and laid out from `bodies_start`
    /// to `old_end` as installs lay them out, in the zone whose offset 0
    /// lies at `base`, its miss stub at `miss_stub`.
    pub(crate) fn new(
        bodies: &[PlannedBody],
        bodies_start: u32,
        old_end: u32,
        base: u64,
        miss_stub: u64,
    ) -> CompactionPlan {
        let mut cursor = bodies_start;
        let mut survivors = Vec::new();
        for body in bodies
            .iter()
            .filter(|body| body.state != BodyState::Reclaimed)
        {
            // As an install places it: at its alignment, and the next one
            // past it at the next multiple of `BODY_ALIGNMENT`. So no body
            // moves up: each survivor's new start is at most its old one.
            let Some(new_start) = cursor.checked_next_multiple_of(body.alignment) else {
                unreachable!("internal: a body's new start lies below its old one");
            };
            debug_assert!(new_start <= body.start, "internal: a body never moves up");
            survivors.push(Survivor {
                old_start: body.start,
                old_end: body.end,
                new_start,
                entrant: body.state == BodyState::Entrant,
            });
            cursor = (new_start + (body.end - body.start))
                .checked_next_multiple_of(BODY_ALIGNMENT)
                .unwrap_or(old_end);
        }
        CompactionPlan {
            base,
            bodies_start,
            old_end,
            new_end: cursor,
            miss_stub,
            survivors,
        }
    }

    /// Every survivor, ascending.
    pub(crate) fn survivors(&self) -> &[Survivor] {
        &self.survivors
    }

    /// Where the zone's next body goes once the survivors are moved.
    pub(crate) fn new_end(&self) -> u32 {
        self.new_end
    }

    /// Where the bodies ended before the compaction.
    pub(crate) fn old_end(&self) -> u32 {
        self.old_end
    }

    /// Where `address`, which a holder enters the zone at, lies once the
    /// bodies moved.
    fn locate(&self, address: u64) -> Remapped {
        let Some(offset) = address
            .checked_sub(self.base)
            .and_then(|offset| u32::try_from(offset).ok())
            .filter(|offset| *offset >= self.bodies_start && *offset < self.old_end)
        else {
            return Remapped::Outside;
        };
        let after = self
            .survivors
            .partition_point(|survivor| survivor.old_start <= offset);
        match after.checked_sub(1).map(|index| self.survivors[index]) {
            Some(survivor) if offset < survivor.old_end && survivor.entrant => {
                Remapped::Moved(address - u64::from(survivor.delta()))
            }
            _ => Remapped::Freed,
        }
    }

    /// `address` as a cell's entry once the bodies moved: an address inside
    /// a survivor moved by its delta, one inside a freed body the miss
    /// stub's, which `cell_entry` answers for a body counting its
    /// entries; and any other, a stub's, unchanged.
    pub(crate) fn remap(&self, address: u64) -> u64 {
        match self.locate(address) {
            Remapped::Outside => address,
            Remapped::Moved(moved) => moved,
            Remapped::Freed => self.miss_stub,
        }
    }

    /// `address` as a machine entry row's entry once the bodies moved:
    /// `remap`'s, but 0, no machine entry, for a freed body's.
    pub(crate) fn remap_row(&self, address: u64) -> u64 {
        match self.locate(address) {
            Remapped::Outside => address,
            Remapped::Moved(moved) => moved,
            Remapped::Freed => 0,
        }
    }
}

impl JitState {
    /// Whether each installed body is entrant and what its code's slot
    /// names, by index.
    #[cfg(ns_jit)]
    fn named_bodies(&self) -> Vec<bool> {
        (0..self.bodies.len())
            .map(|index| self.bodies[index].is_entrant() && self.still_named(index))
            .collect()
    }

    /// How many bodies the zone records -- lean bodies, twins, optimized
    /// copies and their twins, freed ones not yet reclaimed among them --
    /// each of which a compaction marks, plans and slides or reclaims: the
    /// zone stress mode's schedule is fed it (`World::code_zone_work`).
    #[cfg(debug_assertions)]
    pub(crate) fn body_count(&self) -> usize {
        self.bodies.len()
    }

    /// Every live body that has optimized code here: what the zone stress
    /// mode's sparing compaction keeps (`compact_code_zone_for_stress`).
    #[cfg(debug_assertions)]
    fn codes_with_optimized_code(&self) -> Vec<std::rc::Rc<CompiledCode>> {
        self.bodies
            .iter()
            .filter(|body| body.is_entrant())
            .filter_map(|body| body.code.upgrade())
            .filter(|code| self.has_optimized_code(code))
            .collect()
    }

    /// The bodies whose machine code a compaction freed, those `named`
    /// said were what their slots named before it and that nothing enters now,
    /// which still live: a copy freed before, whose body may have been
    /// compiled again, is none of them.
    #[cfg(ns_jit)]
    fn freed_codes(&self, named: &[bool]) -> Vec<Rc<CompiledCode>> {
        self.bodies
            .iter()
            .zip(named)
            .filter(|(body, named)| !body.is_entrant() && **named)
            .filter_map(|(body, _)| body.code.upgrade())
            .collect()
    }

    /// Unlinks the body at `body` for `cause`: from now on nothing enters
    /// it, while whatever a frame standing in it needs stays until it is
    /// reclaimed (`reclaim`). With it goes what is entered only through it:
    /// a lean body's twin and the optimized code beside it, a copy's
    /// optimized twin. Whoever unlinks writes the cells and the machine
    /// entry row that named it afresh, and then has the bodies no frame
    /// stands in reclaimed, once for all it unlinked
    /// (`Mutator::reclaim_unlinked`). A body unlinked already is left as it
    /// is. Only between entries.
    ///
    /// Each body's unlinking is traced as its free, with its `cause` -- but
    /// a retired or invalidated copy's, which has none, since its
    /// `deoptimize` event says why, and an optimized twin's that goes with
    /// its copy, whose copy's event names the body and the key. An optimized
    /// twin unlinked alone (`JitState::unlink_optimized_twins`) is traced
    /// with its own cause.
    pub(super) fn unlink(&mut self, body: BodyIndex, cause: Option<FreeCause>) {
        // Read before the body is unlinked, after which its slot names no
        // copy beside it.
        let twin = self.bodies.get(body as usize).and_then(|body| body.twin);
        let optimized = self.optimized_copies_of(body);
        for each in std::iter::once(body).chain(twin).chain(optimized) {
            if !self.unlink_one(each, cause) {
                continue;
            }
            if let Some(twin) = self.bodies[each as usize].optimized_twin {
                self.unlink_one(twin, None);
            }
        }
    }

    /// Unlinks the body at `index` alone, as `unlink` does each, answering
    /// whether it was entrant.
    fn unlink_one(&mut self, index: BodyIndex, cause: Option<FreeCause>) -> bool {
        #[cfg(debug_assertions)]
        assert_eq!(
            self.entries_in_progress, 0,
            "internal: machine code is freed only between entries"
        );
        let Some(body) = self.bodies.get_mut(index as usize) else {
            return false;
        };
        if !body.is_entrant() {
            return false;
        }
        body.state = BodyState::NotEntrant;
        // Held as the frames that may stand in it need them, though the
        // program drops them meanwhile.
        body.kept = body
            .code
            .upgrade()
            .map(|code| (code, body.method.as_ref().and_then(std::rc::Weak::upgrade)));
        self.unlinked.push(index);
        if let Some(cause) = cause
            && self.tracer.traces(TraceCategory::CodeZone)
        {
            let tier = match body.tier {
                Tier::Baseline => CodeTier::Baseline,
                Tier::Optimized if body.twin_of_copy.is_some() => CodeTier::OptimizedTwin,
                Tier::Optimized => CodeTier::Optimized,
            };
            // A body whose code died is named by none: no mixin holds it.
            self.tracer.record(Pending::about_body(
                TraceCategory::CodeZone,
                body.code.upgrade(),
                PendingKind::Freed {
                    key: body.key,
                    tier,
                    cause,
                },
            ));
        }
        // No invalidation may meet an unlinked copy in the dependency index,
        // nor take one installed later under its body and key for it.
        #[cfg(ns_jit)]
        for guard in body.depended_on_guards() {
            if let Some(handles) = self.dependents.get_mut(&guard) {
                handles.remove(&body.installation);
                if handles.is_empty() {
                    self.dependents.remove(&guard);
                }
            }
        }
        #[cfg(ns_jit)]
        {
            body.twin_compile = None;
        }
        let twin_of_copy = body.twin_of_copy;
        let transfers_elsewhere = body.baseline.is_some();
        let customized_beside = body.key.and(body.baseline);
        let own_block = body.dispatching.map(|dispatching| dispatching.rows);
        self.statistics.count_freed(body.lean.is_some());
        // The twin its transfers name goes with its baseline body, which may
        // be reclaimed while a frame still stands here.
        if transfers_elsewhere {
            self.write_transfer_words(index);
        }
        // A dispatching row naming an unlinked copy would go on entering it.
        #[cfg(ns_jit)]
        if let Some(lean) = customized_beside {
            self.write_dispatching_rows(lean);
        }
        // Nor may an unlinked lean body's own block keep its copies' rows:
        // unlinked with it, or before it, their rows are written by no one
        // once the lean body is unlinked (`write_dispatching_rows`), and only
        // that no word names the block would keep them from being entered.
        #[cfg(ns_jit)]
        if let Some(block) = own_block {
            self.vacate_dispatching_block(index, block);
        }
        #[cfg(not(ns_jit))]
        let _ = (customized_beside, own_block);
        // An optimized twin unlinked alone -- for what it relied on, which
        // its copy may not have -- leaves its copy without one: the next
        // switch of a reified frame compiles a fresh one. One that goes
        // with its copy stays linked to it, to be reclaimed with it.
        if let Some(copy) = twin_of_copy {
            let copy_body = &mut self.bodies[copy as usize];
            if copy_body.is_entrant() && copy_body.optimized_twin == Some(index) {
                copy_body.optimized_twin = None;
            }
        }
        true
    }

    /// The body that is reclaimed only with the one at `body`: a lean body
    /// and its twin, whose code the lean body's transfer words name, and a
    /// copy and the optimized twin it still names.
    fn reclaimed_with(&self, body: BodyIndex) -> Option<BodyIndex> {
        let installed = &self.bodies[body as usize];
        let copy = installed
            .twin_of_copy
            .filter(|copy| self.bodies[*copy as usize].optimized_twin == Some(body));
        installed
            .twin
            .or(installed.lean)
            .or(installed.optimized_twin)
            .or(copy)
    }

    /// Reclaims the unlinked body at `body`, in which no frame stands, with
    /// the body that goes only with it (`reclaimed_with`), answering the
    /// bytes reclaimed: its return sites go, its metadata, its dependencies
    /// and its hold on its code, so that nothing it named is kept any
    /// longer, and its bytes are filled with stops at once, so that an
    /// address a holder kept traps there instead of running code that is
    /// gone. The next compaction gives the room to other bodies. Only
    /// between entries.
    pub(super) fn reclaim(&mut self, body: BodyIndex) -> u32 {
        #[cfg(debug_assertions)]
        assert_eq!(
            self.entries_in_progress, 0,
            "internal: machine code is reclaimed only between entries"
        );
        let with_it = self.reclaimed_with(body);
        std::iter::once(body)
            .chain(with_it)
            .map(|each| self.reclaim_one(each))
            .sum()
    }

    fn reclaim_one(&mut self, index: BodyIndex) -> u32 {
        let body = &mut self.bodies[index as usize];
        debug_assert_eq!(
            body.state,
            BodyState::NotEntrant,
            "internal: a body is unlinked before it is reclaimed, and reclaimed once"
        );
        body.state = BodyState::Reclaimed;
        for call in &body.map.returns {
            self.returns.remove(&(body.start + call.machine_offset));
        }
        // What a copy inlined is no one's any more: its scopes hold
        // the inlined bodies' code, which would keep every version an edit
        // replaced -- and its family's sites -- alive until a compaction
        // reuses the row. A frame stopped at one of its polls holds the
        // metadata of its own.
        body.kept = None;
        body.metadata = None;
        body.described = false;
        body.dependencies = CopyDependencies::default();
        #[cfg(ns_jit)]
        body.polls.clear();
        let (start, end, size) = (body.start, body.end, body.size());
        self.bytes_freed_since_compaction = self.bytes_freed_since_compaction.saturating_add(size);
        let Some(zone) = self.zone.as_mut() else {
            unreachable!("internal: an installed body lies in a zone");
        };
        fill_with_stops(zone, start, end);
        size
    }

    /// `standing` with the bodies a test makes pass for ones a frame stands
    /// in (`JitState::stand_in`), ascending.
    #[cfg(all(test, ns_jit))]
    fn with_stand_ins(&self, mut standing: Vec<BodyIndex>) -> Vec<BodyIndex> {
        standing.extend(
            (0..)
                .zip(&self.bodies)
                .filter(|(_, body)| self.stand_in.contains(&body.installation))
                .map(|(index, _)| index),
        );
        standing.sort_unstable();
        standing.dedup();
        standing
    }

    /// Whether one of `standing`, ascending, is the body at `body` or the
    /// one reclaimed only with it.
    fn stands(&self, body: BodyIndex, standing: &[BodyIndex]) -> bool {
        std::iter::once(body)
            .chain(self.reclaimed_with(body))
            .any(|each| standing.binary_search(&each).is_ok())
    }

    /// Reclaims each body unlinked since `self.unlinked` was `since` long
    /// that none of `standing`, ascending, keeps, answering the bytes
    /// reclaimed; one a frame stands in, or in the body that goes only with
    /// it, stays unlinked for a later call.
    fn reclaim_unlinked_since(&mut self, since: usize, standing: &[BodyIndex]) -> u32 {
        let mut bytes = 0;
        for body in self.unlinked.split_off(since) {
            // Reclaimed with the body it goes with.
            if self.bodies[body as usize].is_reclaimed() {
                continue;
            }
            if self.stands(body, standing) {
                self.unlinked.push(body);
            } else {
                bytes += self.reclaim(body);
            }
        }
        // What lies below `since` was not asked about now: counted only if
        // it was before, so that no later question hides one forgotten.
        #[cfg(debug_assertions)]
        if self.unlinked_asked >= since {
            self.unlinked_asked = self.unlinked.len();
        }
        bytes
    }

    /// Writes the block at `block`, the dispatching rows the lean body at
    /// `index` just unlinked names, vacant -- unless the body its code's slot
    /// names now, which took its place, names the same block, whose rows
    /// are that body's: one block per code id, and the id is the code's.
    #[cfg(ns_jit)]
    fn vacate_dispatching_block(&mut self, index: u32, block: u64) {
        let owned_by_another = self.bodies[index as usize]
            .code
            .upgrade()
            .and_then(|code| self.named_body(&code))
            .filter(|named| *named != index as usize)
            .and_then(|named| self.entrant_body(u32::try_from(named).unwrap_or(u32::MAX)))
            .and_then(|named| named.dispatching)
            .is_some_and(|dispatching| dispatching.rows == block);
        if owned_by_another {
            return;
        }
        if let Some(table) = self.optimized_copies.as_mut() {
            table.write(block, &[]);
        }
    }

    /// A debug build's check, where nothing is being freed -- at every entry
    /// into machine code, and as a full collection and a compaction begin --
    /// that the frames were asked about every body unlinked before: a path
    /// that unlinks and forgets `Mutator::reclaim_unlinked` is found here,
    /// whichever it is, though the next collection would reclaim what it
    /// left. It asks no frame itself, so an entry pays one comparison.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_unlinked_asked(&self) {
        assert_eq!(
            self.unlinked_asked,
            self.unlinked.len(),
            "internal: machine code was unlinked and no one asked whether a frame stands in it"
        );
    }

    /// Whether the body at `index` is still what its code's slot names:
    /// its code lives, and it was neither abandoned nor compiled again; for
    /// a twin, whether its lean body is, entrant, and still has it as its
    /// twin; for optimized code, whether its baseline body is, and its
    /// slot names it as the optimized code beside it -- its one copy, or
    /// the copy its key's row names; for an optimized twin, whether its
    /// copy is, entrant, and still has it as its twin.
    fn still_named(&self, index: usize) -> bool {
        if let Some(copy) = self.bodies[index].twin_of_copy {
            let copy_body = &self.bodies[copy as usize];
            return copy_body.is_entrant()
                && copy_body
                    .optimized_twin
                    .is_some_and(|twin| twin as usize == index)
                && self.still_named(copy as usize);
        }
        if let Some(baseline) = self.bodies[index].baseline {
            return self
                .optimized_copies_of(baseline)
                .iter()
                .any(|optimized| *optimized as usize == index);
        }
        if let Some(lean) = self.bodies[index].lean {
            let lean_body = &self.bodies[lean as usize];
            return lean_body.is_entrant()
                && lean_body.twin.is_some_and(|twin| twin as usize == index)
                && self.still_named(lean as usize);
        }
        self.bodies[index]
            .code
            .upgrade()
            .is_some_and(|code| self.named_body(&code) == Some(index))
    }

    /// Unlinks the machine code of every installed body that died -- its
    /// code no longer upgrades: its mixin's row was freed or superseded,
    /// and nothing runs it -- or that its slot no longer names, without
    /// waiting for the zone to fill, as Cog's full collection frees the
    /// machine code of every unmarked method (`freeUnmarkedMachineCode`,
    /// `cogitX64SysV.c:7642-7674`, from `cointerp.c:60218`). Run by a full
    /// collection after the ids are reclaimed (`World::collect`), between
    /// entries. The bytes freed count towards the quarter the collection
    /// asks for a compaction at, once the caller had them reclaimed.
    ///
    /// No holder needs writing: a dead body's code is held by no cache
    /// entry, whose method would hold it, so no cell names it; its code id
    /// was freed with it, which cleared its machine entry row; and no
    /// activation runs it. A body alive but no longer named was abandoned
    /// or freed by its usage, and so freed already, with its holders
    /// written then -- but for one compiled again into another
    /// interpreter's zone, whose cells here could still name it: that
    /// rests on no body being run by two interpreters
    /// (`docs/issues/0019-a-body-shared-by-two-interpreters-would-be.md`).
    /// A frame
    /// stopped in a body its slot no longer names resumes interpreted
    /// (`jit::resumed`).
    pub(crate) fn unlink_dead_bodies(&mut self) {
        for index in 0..self.bodies.len() {
            if !self.bodies[index].is_entrant() || self.still_named(index) {
                continue;
            }
            let Ok(number) = BodyIndex::try_from(index) else {
                unreachable!("internal: a body's index fits its slot's map");
            };
            self.unlink(number, Some(FreeCause::DeadBody));
        }
    }

    /// Unlinks the machine code of every installed body compiled against a
    /// feedback range that starts at one of `freed`, ascending, which a full
    /// collection freed, answering the bodies' code. Every activation the
    /// range served is gone, and none will come: a method's family is freed
    /// with its body, and a decoded closure's range
    /// (`InlineCaches::fresh_loose_range`) with the last closure and
    /// activation that names it, though the block's body lives on in its
    /// method. A body its slot still names is put back to counting its
    /// entries. Its twin and the optimized code beside it, compiled against
    /// the same range, go with it. One pass over the bodies, each a binary
    /// search over `freed`.
    #[cfg(ns_jit)]
    fn unlink_bodies_of_freed_ranges(
        &mut self,
        freed: &[FeedbackBase],
    ) -> Vec<std::rc::Rc<CompiledCode>> {
        let mut unlinked = Vec::new();
        for index in 0..self.bodies.len() {
            let body = &self.bodies[index];
            if !body.is_entrant()
                || body.lean.is_some()
                || body.baseline.is_some()
                || freed
                    .binary_search_by_key(&body.feedback_base.raw(), |base| base.raw())
                    .is_err()
            {
                continue;
            }
            // `unlink_dead_bodies` met a dead one, and a body without sends
            // takes base 0, whatever range starts there.
            let Some(code) = body.code.upgrade().filter(|code| code.family_size > 0) else {
                continue;
            };
            let Ok(number) = BodyIndex::try_from(index) else {
                unreachable!("internal: a body's index fits its slot's map");
            };
            // Its slot is asked before and settled after: while it names the
            // body, the optimized code beside it is found through it
            // (`optimized_copies_of`), and is freed with it.
            let named = self.named_body(&code) == Some(index);
            self.unlink(number, Some(FreeCause::DeadBody));
            if named {
                code.jit.forget();
            }
            unlinked.push(code);
        }
        unlinked
    }

    /// Rewrites every body's machine code, and what is kept beside it, for a
    /// slide of the site ranges: each place that names a site, the body's
    /// feedback base and that of each scope it inlined, and the sites it
    /// trapped at. A body nothing enters any more is rewritten too, since a
    /// frame standing in it goes on there. Every body's base lies in a live
    /// range by now (`Mutator::free_code_of_freed_ranges`).
    ///
    /// Linear in the bodies, their inlined scopes, their recorded traps, and
    /// for a body whose sites moved its code's bytes and its places, each
    /// place a binary search over the ranges. A body's bytes are read and
    /// written once, through the zone's one writer, which flushes the
    /// instruction cache; only between entries, while no machine code runs.
    #[cfg(ns_jit)]
    pub(super) fn rewrite_moved_bases(&mut self, slide: &SiteSlide) {
        #[cfg(debug_assertions)]
        assert_eq!(
            self.entries_in_progress, 0,
            "internal: machine code is rewritten only between entries"
        );
        let Some(zone) = self.zone.as_mut() else {
            return;
        };
        let moved = |base: FeedbackBase| {
            debug_assert!(
                slide.holds(base.raw()),
                "internal: an installed body's base {base:?} lies in no live range"
            );
            slide.remap_base(base)
        };
        for body in &mut self.bodies {
            if body.is_reclaimed() {
                continue;
            }
            let own = moved(body.feedback_base);
            let mut any_moved = own != body.feedback_base;
            body.feedback_base = own;
            for scope in body
                .metadata
                .iter()
                .flat_map(|metadata| metadata.scopes.iter().flatten())
            {
                let base = moved(scope.feedback_base.get());
                any_moved |= base != scope.feedback_base.get();
                scope.feedback_base.set(base);
            }
            for (base, _) in body.trapped_sites.get_mut() {
                *base = moved(*base);
            }
            if !any_moved || body.site_places.is_empty() {
                continue;
            }
            let Some(mut code) = zone.writer.bytes(body.start..body.words) else {
                unreachable!("internal: an installed body lies in the committed zone");
            };
            super::site_places::rewrite(
                super::macro_assembler::Abi::host(),
                &mut code,
                &body.site_places,
                |site| slide.remap(site),
                own,
            );
            if zone.writer.write(CodeOffset(body.start), &code).is_err() {
                unreachable!("internal: an installed body lies in the committed zone");
            }
        }
    }

    /// A debug build's check of every body's places after a slide
    /// (`site_places::check`).
    #[cfg(all(ns_jit, debug_assertions))]
    fn verify_site_places(&self) {
        let Some(zone) = self.zone.as_ref() else {
            return;
        };
        for body in self.bodies.iter().filter(|body| !body.is_reclaimed()) {
            let Some(code) = zone.writer.bytes(body.start..body.words) else {
                unreachable!("internal: an installed body lies in the committed zone");
            };
            super::site_places::check::verify(body, &code);
        }
    }

    /// Whether a compile found no room since the last compaction, a held
    /// compile found the zone exhausted long enough, or a full collection
    /// freed a quarter of the bodies' room: the run loop's safepoint
    /// compacts the zone (`Interpreter::safepoint`).
    pub(crate) fn compaction_requested(&self) -> bool {
        self.compaction_requested
    }

    /// The zone has room again, or may have: the next compile tries for
    /// itself and asks again if it finds none, and the backoff of the
    /// retries starts afresh, so that a later exhaustion waits only on the
    /// compiles held since it began.
    fn end_exhaustion(&mut self) {
        self.zone_exhausted = false;
        self.wanted_bytes = 0;
        self.held_compiles = 0;
        self.fruitless_compactions = 0;
    }

    /// Whether a body that came due, with `slot`, may be compiled now:
    /// always while the zone is not exhausted; while it is, only if no
    /// compile found the zone without room for this body since it last
    /// had room (`JitSlot::needed`), or the room left holds what it needed.
    /// So an exhausted zone still compiles every body that fits the room
    /// it has, and a body that does not fit is assembled in vain at most
    /// once while the room stays as it is -- the room grows only at a
    /// compaction -- since a compile that finds no room records the bytes
    /// it needed and, while the zone is exhausted, asks for no compaction
    /// but counts as a held compile (`hold_compile`): no livelock between
    /// compiles and compactions is possible.
    pub(super) fn may_compile_now(&self, slot: &super::JitSlot) -> bool {
        self.may_compile_needing(slot.needed.get())
    }

    /// `may_compile_now` for a copy that needed `needed` bytes when a
    /// compile last found no room for it, 0 if none did: a lean body's
    /// slot records them, the lean body its twin's and its optimized
    /// code's.
    pub(super) fn may_compile_needing(&self, needed: u32) -> bool {
        if !self.zone_exhausted {
            return true;
        }
        needed == 0
            || self
                .zone
                .as_ref()
                .is_some_and(|zone| zone.limit.saturating_sub(zone.next_offset) >= needed)
    }

    /// A compile held because the zone is exhausted: once
    /// `compiles_held_before_retry` of them were held since the last
    /// compaction, another is asked for, which frees what the active code
    /// that exhausted the zone has since left. Every compaction halves the
    /// usage counts, so each retry finds less of what ran before kept.
    pub(super) fn hold_compile(&mut self) {
        self.held_compiles = self.held_compiles.saturating_add(1);
        if self.held_compiles >= compiles_held_before_retry(self.fruitless_compactions) {
            self.compaction_requested = true;
        }
    }

    /// A full collection ran, after it freed the dead bodies' code
    /// (`unlink_dead_bodies`): once the bytes freed since the last
    /// compaction reach a quarter of the bodies' room -- what Cog keeps as
    /// `methodBytesFreedSinceLastCompaction` (`cogitX64SysV.c:13500`)
    /// against the quarter its compaction aims at (`:13522-13526`) -- a
    /// compaction is asked for. Cog compacts only when a compile finds no
    /// room; asking here as well keeps the zone's committed end near what
    /// lives, and a compile from finding the zone full of dead code. A
    /// zone exhausted by active code is tried again, so that the next
    /// compile that finds no room compacts it once more. Answers whether a
    /// compaction is asked for, which the caller passes on to the
    /// safepoint request.
    pub(crate) fn note_full_collection(&mut self) -> bool {
        self.end_exhaustion();
        if let Some(zone) = self.zone.as_ref() {
            let room = zone.room();
            if room > 0 && self.bytes_freed_since_compaction >= room / 4 {
                self.compaction_requested = true;
            }
        }
        self.compaction_requested
    }

    /// Gives back the zone's committed pages above the end of its last
    /// body and `shrink`'s headroom once more than its threshold lies
    /// unused there (`heap::limits::Shrink`), and answers how many bytes
    /// that was. Run between entries, after a compaction slid the
    /// survivors down and at the end of a full collection: nothing runs
    /// from past the last body, and the next install there commits the
    /// pages again (`CodeWriter::decommit_above`).
    pub(crate) fn shrink_zone(
        &mut self,
        shrink: crate::heap::limits::Shrink,
        damped: bool,
    ) -> usize {
        #[cfg(debug_assertions)]
        assert_eq!(
            self.entries_in_progress, 0,
            "internal: the zone shrinks only between entries"
        );
        let Some(zone) = self.zone.as_mut() else {
            return 0;
        };
        match shrink.keep(
            &mut self.zone_damping,
            damped,
            zone.writer.take_grown(),
            zone.next_offset as usize,
            zone.writer.committed(),
        ) {
            Some(end) => zone.writer.decommit_above(end),
            None => 0,
        }
    }

    /// The index in `bodies` of the body `code`'s slot names in this zone,
    /// whether or not the JIT is on, while something may enter it.
    pub(super) fn named_body(&self, code: &CompiledCode) -> Option<usize> {
        let slot = &code.jit;
        let index = slot.map.get() as usize;
        let named = slot.state.get() == COMPILED
            && slot.zone.get() == self.zone_identity()
            && self.bodies.get(index).is_some_and(|body| {
                body.is_entrant() && std::ptr::eq(body.code.as_ptr(), std::ptr::from_ref(code))
            });
        named.then_some(index)
    }

    /// The executable address of the machine code `code`'s slot names in
    /// this zone, if any. For tests.
    pub(crate) fn body_entry_address(&self, code: &CompiledCode) -> Option<u64> {
        let index = self.named_body(code)?;
        let zone = self.zone.as_ref()?;
        Some(
            zone.writer
                .zone()
                .executable_address(CodeOffset(self.bodies[index].start)) as u64,
        )
    }

    /// The zone offset of the machine code `code`'s slot names, if any.
    /// For tests.
    pub(crate) fn body_offset(&self, code: &CompiledCode) -> Option<u32> {
        let index = self.named_body(code)?;
        Some(self.bodies[index].start)
    }

    /// The zone offset of `code`'s optimized code, if it has some here:
    /// its one copy's, or its first customized copy's. For tests.
    pub(crate) fn optimized_offset(&self, code: &CompiledCode) -> Option<u32> {
        let lean = u32::try_from(self.named_body(code)?).ok()?;
        let first = *self.optimized_copies_of(lean).first()?;
        Some(self.bodies[first as usize].start)
    }

    /// How many customized copies of `code`'s optimized code it has here.
    /// For tests.
    pub(crate) fn customized_copies(&self, code: &CompiledCode) -> usize {
        code.jit
            .copies
            .borrow()
            .iter()
            .filter(|copy| self.copy_of(code, copy.key).is_some())
            .count()
    }

    /// The machine entries the dispatching rows of `code`'s lean body name,
    /// in order, and those of the customized copies beside it, sorted.
    /// For tests.
    #[cfg(ns_jit)]
    pub(crate) fn dispatching_entries(&self, code: &CompiledCode) -> (Vec<u64>, Vec<u64>) {
        use crate::heap::optimized_copies::RowWord;
        let Some(index) = self.named_body(code) else {
            return (Vec::new(), Vec::new());
        };
        let Some(dispatching) = self.bodies[index].dispatching else {
            return (Vec::new(), Vec::new());
        };
        let rows = self
            .optimized_copies
            .as_ref()
            .map(|table| table.rows(dispatching.rows))
            .unwrap_or_default()
            .into_iter()
            .map(|row| row[RowWord::Entry as usize])
            .collect();
        let Some(zone) = self.zone.as_ref() else {
            return (rows, Vec::new());
        };
        let lean = u32::try_from(index).unwrap_or(u32::MAX);
        let mut copies: Vec<u64> = self
            .optimized_copies_of(lean)
            .into_iter()
            .filter(|copy| self.bodies[*copy as usize].key.is_some())
            .map(|copy| {
                zone.writer
                    .zone()
                    .executable_address(CodeOffset(self.bodies[copy as usize].start))
                    as u64
            })
            .collect();
        copies.sort_unstable();
        (rows, copies)
    }

    /// A debug build's check, after every compaction and slide, that every
    /// method's lean body's dispatching words name what the JIT recorded
    /// -- its rows' block and the tail -- and that the block of a body its
    /// slot names holds exactly its copies' rows.
    #[cfg(all(ns_jit, debug_assertions))]
    pub(crate) fn verify_dispatching_rows(&self) {
        let Some(zone) = self.zone.as_ref() else {
            return;
        };
        let word_at = |offset: u32| {
            let bytes = zone
                .writer
                .bytes(offset..offset + 8)
                .expect("internal: a body's words lie in the committed zone");
            u64::from_le_bytes(bytes.try_into().expect("eight bytes"))
        };
        for (index, body) in self.bodies.iter().enumerate() {
            let Some(dispatching) = body.dispatching.filter(|_| body.is_entrant()) else {
                continue;
            };
            assert_eq!(
                word_at(body.start + dispatching.rows_word),
                dispatching.rows,
                "internal: a dispatching entry's rows word names what the JIT recorded"
            );
            assert_eq!(
                word_at(body.start + dispatching.tail_word),
                self.dispatching_tail_address(body.settings.counting),
                "internal: a dispatching entry's tail word names the tail"
            );
            let named = body
                .code
                .upgrade()
                .is_some_and(|code| self.named_body(&code) == Some(index));
            let table = self.optimized_copies.as_ref();
            if !named || table.is_none_or(|table| table.vacant_address() == dispatching.rows) {
                continue;
            }
            let lean = u32::try_from(index).unwrap_or(u32::MAX);
            assert_eq!(
                table.map(|table| table.rows(dispatching.rows)),
                Some(self.dispatching_rows_of(lean)),
                "internal: a body's dispatching rows are its copies' after a compaction or a slide"
            );
        }
        // A freed lean body's block holds no row, unless a live body names
        // it now: the body that took its place, or one its id was minted
        // for again.
        let Some(table) = self.optimized_copies.as_ref() else {
            return;
        };
        let named_blocks: std::collections::HashSet<u64> = self
            .bodies
            .iter()
            .filter(|body| body.is_entrant())
            .filter_map(|body| body.dispatching.map(|dispatching| dispatching.rows))
            .collect();
        for body in self.bodies.iter().filter(|body| !body.is_entrant()) {
            let Some(block) = body.dispatching.map(|dispatching| dispatching.rows) else {
                continue;
            };
            if named_blocks.contains(&block) {
                continue;
            }
            assert!(
                table.rows(block).is_empty(),
                "internal: a freed lean body's dispatching rows are vacant"
            );
        }
    }

    /// The data words of the machine code `code`'s slot names -- its
    /// closure sites among them -- as the zone holds them. For tests.
    pub(crate) fn body_words(&self, code: &CompiledCode) -> Option<Vec<u64>> {
        let index = self.named_body(code)?;
        let body = &self.bodies[index];
        let zone = self.zone.as_ref()?;
        let bytes = zone.writer.bytes(body.words..body.words_end)?;
        Some(
            bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|word| u64::from_le_bytes(*word))
                .collect(),
        )
    }

    /// Whether the machine code `code`'s slot names reifies its frame, if
    /// it has some: never, since every body compiles lean and only its
    /// twin reifies (`baseline::BodyCopy`). For tests.
    pub(crate) fn body_reifies(&self, code: &CompiledCode) -> Option<bool> {
        let index = self.named_body(code)?;
        Some(self.bodies[index].reifies)
    }

    /// The twin of the machine code `code`'s slot names, if it has one.
    fn named_twin(&self, code: &CompiledCode) -> Option<&InstalledBody> {
        let index = self.named_body(code)?;
        let twin = self.bodies[index].twin?;
        Some(&self.bodies[twin as usize])
    }

    /// The zone offset of the twin of the machine code `code`'s slot
    /// names, if it has one. For tests.
    pub(crate) fn twin_offset(&self, code: &CompiledCode) -> Option<u32> {
        Some(self.named_twin(code)?.start)
    }

    /// The data words of the twin of the machine code `code`'s slot names
    /// -- its closure sites -- as the zone holds them. For tests.
    pub(crate) fn twin_words(&self, code: &CompiledCode) -> Option<Vec<u64>> {
        let twin = self.named_twin(code)?;
        let zone = self.zone.as_ref()?;
        let bytes = zone.writer.bytes(twin.words..twin.words_end)?;
        Some(
            bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|word| u64::from_le_bytes(*word))
                .collect(),
        )
    }

    /// A debug build's check, after every compaction and every slide of
    /// the site ranges, that the lean bodies and their twins are paired:
    /// a lean body's twin is in the state the lean body is in and names it
    /// back, as a twin's lean body is and does, and every transfer word of a
    /// lean body not reclaimed names its `MakeClosure`'s code in the twin, or
    /// is 0 for a body without one; an entrant copy's baseline body is
    /// entrant, and an unlinked copy's transfer words are 0.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_pairs(&self) {
        let Some(zone) = self.zone.as_ref() else {
            return;
        };
        for (index, body) in self.bodies.iter().enumerate() {
            if body.is_reclaimed() {
                continue;
            }
            if let Some(lean) = body.lean {
                let lean = &self.bodies[lean as usize];
                assert!(
                    lean.state == body.state
                        && lean.twin.is_some_and(|twin| twin as usize == index),
                    "internal: a live twin's lean body is freed or names another twin"
                );
                continue;
            }
            // Optimized code transfers into its baseline body's twin.
            let owner = match body.baseline {
                Some(baseline) if body.is_entrant() => {
                    let owner = &self.bodies[baseline as usize];
                    assert!(
                        owner.is_entrant() && body.twin.is_none(),
                        "internal: live optimized code's baseline body is freed, or it has a twin"
                    );
                    owner
                }
                _ => body,
            };
            let twin = owner.twin.map(|twin| &self.bodies[twin as usize]);
            if let Some(twin) = twin.filter(|_| body.baseline.is_none()) {
                assert!(
                    twin.state == body.state
                        && twin.lean.is_some_and(|lean| lean as usize == index),
                    "internal: a live lean body's twin is freed or names another body"
                );
            }
            for transfer in &body.twin_transfers {
                let start = body.start + transfer.offset;
                let Some(bytes) = zone.writer.bytes(start..start + 8) else {
                    unreachable!("internal: an installed body's words lie in the committed zone");
                };
                let mut word = [0; 8];
                word.copy_from_slice(&bytes);
                let expected = twin.map_or(0, |twin| {
                    let offset = twin
                        .map
                        .machine_offset(transfer.program_counter)
                        .unwrap_or(0);
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(twin.start + offset))
                        as u64
                });
                assert_eq!(
                    u64::from_le_bytes(word),
                    expected,
                    "internal: a transfer word does not name its twin's code"
                );
            }
        }
        self.verify_optimized_twins();
    }

    /// A debug build's check that the copies and their optimized twins
    /// are paired: an entrant optimized twin names an entrant copy that
    /// names it back, and a copy not reclaimed names no twin in another
    /// state than its own, nor one that names another copy. A twin freed alone
    /// without its copy's link cleared would never be compiled again, and one
    /// left live past its copy would be entered by no switch yet keep what it
    /// inlined named.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_optimized_twins(&self) {
        for (index, body) in self.bodies.iter().enumerate() {
            if body.is_reclaimed() {
                continue;
            }
            if let Some(copy) = body.twin_of_copy.filter(|_| body.is_entrant()) {
                let copy = &self.bodies[copy as usize];
                assert!(
                    copy.is_entrant()
                        && copy
                            .optimized_twin
                            .is_some_and(|twin| twin as usize == index),
                    "internal: a live optimized twin names a freed copy, or one that names another twin"
                );
            }
            if let Some(twin) = body.optimized_twin {
                let twin = &self.bodies[twin as usize];
                assert!(
                    twin.state == body.state
                        && twin.twin_of_copy.is_some_and(|copy| copy as usize == index),
                    "internal: a live copy names a freed optimized twin, or one of another copy"
                );
            }
        }
    }

    /// How many installed bodies nothing enters any more, whose rows no
    /// compaction dropped yet: what a compaction's trace event counts by.
    fn freed_body_count(&self) -> usize {
        self.bodies.iter().filter(|body| !body.is_entrant()).count()
    }

    /// Step 1, Cog's `markActiveMethodsAndReferents` (`cointerp.c:21728-21744`):
    /// every body an activation runs, on the activation stack or suspended
    /// into its frame, is set to `MAXIMUM_USAGE`, so that freeing by usage
    /// keeps it.
    fn mark_active(&self, active: &[std::rc::Rc<CompiledCode>]) {
        for code in active {
            if let Some(index) = self.named_body(code) {
                let body = &self.bodies[index];
                body.usage.set(MAXIMUM_USAGE);
                let optimized = u32::try_from(index)
                    .map(|index| self.optimized_copies_of(index))
                    .unwrap_or_default();
                for copy in body.twin.into_iter().chain(optimized) {
                    self.bodies[copy as usize].usage.set(MAXIMUM_USAGE);
                }
            }
        }
    }

    /// The free bytes a compaction aims at: a quarter of the bodies'
    /// room, and at least what the largest compile that found no room
    /// needed.
    fn wanted_free_bytes(&self, zone: &super::Zone) -> u32 {
        (zone.room() / 4).max(self.wanted_bytes)
    }

    /// Step 2: frees every body whose code died -- its mixin's row freed
    /// or superseded -- or that its slot no longer names: abandoned,
    /// compiled again, or compiled into another zone since. A body one of
    /// `standing` names is unlinked, and reclaimed once no frame stands in
    /// it, as step 3 does too.
    fn free_unnamed(&mut self, standing: &[BodyIndex]) {
        let since = self.unlinked.len();
        for index in 0..self.bodies.len() {
            if !self.bodies[index].is_entrant() || self.still_named(index) {
                continue;
            }
            let Ok(number) = BodyIndex::try_from(index) else {
                unreachable!("internal: a body's index fits its slot's map");
            };
            self.unlink(number, Some(FreeCause::Compaction));
        }
        self.reclaim_unlinked_since(since, standing);
    }

    /// Step 3, Cog's `freeOlderMethodsForCompaction` (`:13512-13540`):
    /// frees bodies by their usage as `freeing` says, each put back to
    /// counting its entries, until the freed bodies and the room past the
    /// last body count `wanted` bytes. Answers whether it freed any, and
    /// the bytes so counted, those of a body a frame still stands in not
    /// among them.
    fn free_by_usage(
        &mut self,
        freeing: Freeing,
        wanted: u32,
        standing: &[BodyIndex],
    ) -> (bool, u32) {
        let Some(zone) = self.zone.as_ref() else {
            return (false, 0);
        };
        let mut freed_any = false;
        let mut free_bytes = zone.limit.saturating_sub(zone.next_offset)
            + self
                .bodies
                .iter()
                .filter(|body| body.is_reclaimed())
                .map(InstalledBody::size)
                .sum::<u32>();
        let ceiling = match freeing {
            Freeing::ToAQuarter => 0,
            Freeing::EveryInactiveBody => MAXIMUM_USAGE - 1,
        };
        let mut freeable = ceiling;
        while freeable < MAXIMUM_USAGE {
            for index in 0..self.bodies.len() {
                if freeing == Freeing::ToAQuarter && free_bytes >= wanted {
                    return (freed_any, free_bytes);
                }
                let body = &self.bodies[index];
                // A twin, and optimized code, are freed here with their
                // lean body, never alone.
                if !body.is_entrant() || body.lean.is_some() || body.baseline.is_some() {
                    continue;
                }
                let Ok(number) = BodyIndex::try_from(index) else {
                    unreachable!("internal: a body's index fits its slot's map");
                };
                // The body is as used as its most used copy: once a body
                // is optimized, its cells and its row name the optimized
                // code, whose links raise that copy's usage alone, so that
                // the lean body's would make a hot optimized body the
                // first a compaction frees.
                let optimized = self.optimized_copies_of(number);
                let usage = optimized
                    .iter()
                    .map(|optimized| self.bodies[*optimized as usize].usage.get())
                    .fold(body.usage.get(), u8::max);
                if usage > freeable {
                    continue;
                }
                let code = body.code.upgrade();
                let since = self.unlinked.len();
                // With its twin and its optimized code, whose bytes count too.
                self.unlink(number, Some(FreeCause::Compaction));
                freed_any = true;
                // Alive: a body whose code died was freed in step 2.
                if let Some(code) = code {
                    code.jit.forget();
                }
                free_bytes += self.reclaim_unlinked_since(since, standing);
            }
            if freeing == Freeing::EveryInactiveBody {
                return (freed_any, free_bytes);
            }
            freeable += 1;
        }
        (freed_any, free_bytes)
    }

    /// Steps 3 and 4: frees by usage until the plan of the survivors'
    /// new places leaves `wanted` bytes past the last, and answers that
    /// plan. Step 3 counts the freed bodies' sizes, which lie apart, while
    /// the room the plan leaves is one gap past the re-aligned survivors,
    /// which can be less: so step 3 runs again for the shortfall until the
    /// plan leaves enough or nothing more is freed, and a compaction that
    /// reached its aim by its own count never leaves the zone exhausted.
    fn plan_freeing(
        &mut self,
        freeing: Freeing,
        wanted: u32,
        standing: &[BodyIndex],
    ) -> Option<CompactionPlan> {
        let mut counted = wanted;
        let mut first = true;
        loop {
            let (freed_any, free_bytes) = self.free_by_usage(freeing, counted, standing);
            let plan = self.plan()?;
            let left = self
                .zone
                .as_ref()
                .map_or(0, |zone| zone.limit.saturating_sub(plan.new_end()));
            if freeing == Freeing::EveryInactiveBody || left >= wanted || !(freed_any || first) {
                return Some(plan);
            }
            // The shortfall past what step 3 counted, so that it frees at
            // least one more body, or finds none left to free.
            counted = free_bytes.saturating_add(wanted - left);
            first = false;
        }
    }

    /// Step 4: the plan of the survivors' new places.
    fn plan(&self) -> Option<CompactionPlan> {
        let zone = self.zone.as_ref()?;
        let planned: Vec<PlannedBody> = self
            .bodies
            .iter()
            .map(|body| PlannedBody {
                start: body.start,
                end: body.end,
                alignment: body.alignment,
                state: body.state,
            })
            .collect();
        let base = zone.writer.zone().executable_address(CodeOffset(0)) as u64;
        let miss_stub = zone.writer.zone().executable_address(zone.miss_stub) as u64;
        Some(CompactionPlan::new(
            &planned,
            zone.bodies_start,
            zone.next_offset,
            base,
            miss_stub,
        ))
    }

    /// Steps 6 to 8: slides each survivor's bytes, code and data words, down
    /// to its new start in ascending order, through a buffer the writer
    /// reads back (Cog's `compactCompiledCode`, `:13353-13438`); rewrites the
    /// installed bodies, where each survivor's slot says its code lies (its
    /// exits kept, `JitSlot::relocated`), and the return sites keyed by
    /// zone offset; moves the zone's next offset to
    /// the end of the last survivor; and halves every survivor's usage
    /// (`:13369-13370`, `:13419-13420`). A survivor nothing enters any more
    /// moves as every other, but no slot names it.
    fn slide(&mut self, plan: &CompactionPlan) {
        let identity = self.zone_identity();
        let Some(zone) = self.zone.as_mut() else {
            return;
        };
        let old_bodies = std::mem::take(&mut self.bodies);
        // Each old index's new index and delta, `None` for a reclaimed body.
        let mut renumbered: Vec<Option<(u32, u32)>> = Vec::with_capacity(old_bodies.len());
        let mut survivors = plan.survivors().iter();
        let mut moved_bytes = 0u64;
        for (old_index, mut body) in old_bodies.into_iter().enumerate() {
            // A row naming a copy nothing enters would name whichever body
            // takes its index now.
            if !body.is_entrant()
                && let (Some(key), Some(code)) = (body.key, body.code.upgrade())
                && code
                    .jit
                    .copy_row(key)
                    .is_some_and(|row| row.body as usize == old_index)
            {
                code.jit.set_copy_body(key, super::NO_BODY);
            }
            if body.is_reclaimed() {
                renumbered.push(None);
                continue;
            }
            let Some(survivor) = survivors.next() else {
                unreachable!("internal: the plan has a place for every survivor");
            };
            debug_assert_eq!(survivor.old_start, body.start);
            let delta = survivor.delta();
            if delta != 0 {
                // Ascending, each body moves down onto bytes already moved
                // or its own, which the buffer keeps apart.
                let Some(bytes) = zone.writer.bytes(body.start..body.end) else {
                    unreachable!("internal: an installed body lies in the committed zone");
                };
                if zone
                    .writer
                    .write(CodeOffset(survivor.new_start), &bytes)
                    .is_err()
                {
                    unreachable!("internal: a body moves only down, inside the committed zone");
                }
                moved_bytes += u64::from(body.size());
            }
            let Ok(index) = u32::try_from(self.bodies.len()) else {
                unreachable!("internal: fewer survivors than bodies were installed");
            };
            body.start -= delta;
            body.end -= delta;
            body.words -= delta;
            body.words_end -= delta;
            body.usage.update(|usage| usage / 2);
            // A twin's slot is its lean body's, which names the lean body;
            // optimized code's slot names it beside the lean body, as its
            // one copy or in its key's row; an unlinked body's names whatever
            // took its place, or nothing.
            let code = body.code.upgrade().filter(|_| body.is_entrant());
            if body.twin_of_copy.is_some() {
                // An optimized twin is named by its copy alone.
            } else if let Some(code) = code.as_ref().filter(|_| body.baseline.is_some()) {
                let named = match body.key {
                    Some(key) => code.jit.copy_row(key).map(|row| row.body),
                    None => Some(code.jit.optimized.get()),
                };
                debug_assert_eq!(
                    named.map(|named| named as usize),
                    Some(old_index),
                    "internal: a compaction moves only optimized code its slot names"
                );
                match body.key {
                    Some(key) => code.jit.set_copy_body(key, index),
                    None => code.jit.optimized.set(index),
                }
            } else if let Some(code) = code.filter(|_| body.lean.is_none()) {
                let first_instruction = code.jit.first_instruction.get() - delta;
                debug_assert_eq!(
                    code.jit.zone.get(),
                    identity,
                    "internal: a survivor's slot names this zone"
                );
                code.jit.relocated(
                    [CodeOffset(body.start), CodeOffset(first_instruction)],
                    index,
                );
            }
            renumbered.push(Some((index, delta)));
            self.bodies.push(body);
        }
        let old_returns = std::mem::take(&mut self.returns);
        let mut returns = IdentityMap::default();
        for (offset, site) in old_returns {
            if let Some(Some((index, delta))) = renumbered.get(site.body as usize) {
                returns.insert(
                    offset - delta,
                    super::ReturnSite {
                        body: *index,
                        ..site
                    },
                );
            }
        }
        self.returns = returns;
        // The pairs renumbered: a twin survives exactly when its lean body
        // does, since the two are reclaimed together. An unlinked copy may
        // outlast its baseline body, and an optimized twin unlinked alone
        // its copy, each then naming none.
        let renumber = |old: Option<u32>| {
            old.and_then(|index| renumbered.get(index as usize).copied().flatten())
                .map(|(index, _)| index)
        };
        for body in &mut self.bodies {
            body.twin = renumber(body.twin);
            body.lean = renumber(body.lean);
            body.baseline = renumber(body.baseline);
            body.optimized_twin = renumber(body.optimized_twin);
            body.twin_of_copy = renumber(body.twin_of_copy);
        }
        self.unlinked = std::mem::take(&mut self.unlinked)
            .into_iter()
            .filter_map(|index| renumber(Some(index)))
            .collect();
        // Every byte the survivors no longer cover -- the gaps their
        // alignment leaves and the room freed past the last -- is filled
        // with stops, as Cog fills the freed end of its zone
        // (`stopsFromto`, `compactCogCompiledCode`, `:5867`): an address a
        // holder failed to remap traps there rather than running stale code.
        let mut covered = zone.bodies_start;
        for body in &self.bodies {
            fill_with_stops(zone, covered, body.start);
            covered = body.end;
        }
        fill_with_stops(zone, covered, plan.old_end());
        zone.next_offset = plan.new_end();
        self.statistics.zone_compactions += 1;
        self.statistics.moved_bytes += moved_bytes;
        // The transfer words name the twin's code, which may have moved
        // apart from the lean body and the optimized code beside it: each
        // written afresh at its body's new place.
        for index in 0..self.bodies.len() {
            let body = &self.bodies[index];
            let owner = body
                .baseline
                .map_or(body, |baseline| &self.bodies[baseline as usize]);
            if body.lean.is_none() && owner.twin.is_some() {
                let Ok(index) = u32::try_from(index) else {
                    unreachable!("internal: a body's index fits its slot's map");
                };
                self.write_transfer_words(index);
            }
        }
        // The dispatching rows name the copies' entries, which may have
        // moved: each lean body's written afresh.
        #[cfg(ns_jit)]
        for index in 0..self.bodies.len() {
            if self.bodies[index].dispatching.is_some() {
                let Ok(index) = u32::try_from(index) else {
                    unreachable!("internal: a body's index fits its slot's map");
                };
                self.write_dispatching_rows(index);
            }
        }
    }
}

/// Writes stops over the zone's bytes from `start` to `end`.
#[cfg(ns_jit)]
fn fill_with_stops(zone: &mut super::Zone, start: u32, end: u32) {
    if start >= end {
        return;
    }
    let stops = super::macro_assembler::stop_bytes(
        super::macro_assembler::Abi::host(),
        (end - start) as usize,
    );
    if zone.writer.write(CodeOffset(start), &stops).is_err() {
        unreachable!("internal: the room a body left lies in the committed zone");
    }
}

#[cfg(not(ns_jit))]
fn fill_with_stops(_zone: &mut super::Zone, _start: u32, _end: u32) {}

impl Mutator<'_> {
    /// Reclaims every body that was unlinked and in which no frame stands
    /// (`JitState::reclaim`): what whoever unlinks calls once it has
    /// written the holders afresh, after the last body it unlinked, and a
    /// full collection before it marks, so that a body whose last frame has
    /// left since goes then. The frames are walked once, and only when
    /// something is unlinked. Only between entries.
    pub(crate) fn reclaim_unlinked(&mut self) {
        if self.jit.unlinked.is_empty() {
            return;
        }
        let standing = self.standing_bodies();
        self.jit.reclaim_unlinked_since(0, &standing);
    }

    /// The installed bodies a frame stands in, ascending, whose bytes must
    /// not become stops: those a return address in a frame names
    /// (`Heap::standing_bodies`, which says what that leaves out). Whoever
    /// lets frames stand while bodies are reclaimed adds the rest here,
    /// where every caller asks: the topmost frame's own body, and the body
    /// of a frame whose return address was replaced by a stub's.
    #[cfg(ns_jit)]
    fn standing_bodies(&self) -> Vec<BodyIndex> {
        let standing = self
            .heap
            .standing_bodies(|address| self.jit.body_returned_into(address));
        #[cfg(test)]
        let standing = self.jit.with_stand_ins(standing);
        standing
    }

    /// Without a JIT no frame stands in machine code.
    #[cfg(not(ns_jit))]
    fn standing_bodies(&self) -> Vec<BodyIndex> {
        Vec::new()
    }

    /// Compacts the code zone at the run loop's safepoint, once a compile
    /// found no room (`JitState::compaction_requested`): Cog's
    /// `compactCogCompiledCode` (`:5852-5873`), freeing the least used
    /// bodies until a quarter of the bodies' room past the stubs is free,
    /// and at least what the compile that found no room needed.
    pub(crate) fn compact_code_zone(&mut self) {
        self.compact_code_zone_freeing(Freeing::ToAQuarter, Vec::new());
    }

    /// The compaction the zone stress mode makes (`NS_NEXT_STRESS_ZONE`):
    /// every body no activation runs freed -- but, when
    /// `spare_optimized`, every body that has optimized code, which the
    /// compaction slides and remaps with the rest. The mode alternates
    /// the two: freed at every compaction, a callee's optimized code,
    /// installed while the callee still ran its baseline code, would be
    /// freed at its caller's next poll, before any call entered it, and
    /// never run at an address a compaction gave it; spared at every
    /// other one, it is moved, then run where it lies now, then freed and
    /// compiled again.
    #[cfg(debug_assertions)]
    pub(crate) fn compact_code_zone_for_stress(&mut self, spare_optimized: bool) {
        let spared = if spare_optimized {
            self.jit.codes_with_optimized_code()
        } else {
            Vec::new()
        };
        self.compact_code_zone_freeing(Freeing::EveryInactiveBody, spared);
    }

    /// A debug build's check, after every collection, compaction and slide,
    /// that a frame stands in each body still unlinked, or in the one that
    /// goes only with it: any other was to be reclaimed in the operation
    /// that unlinked it.
    #[cfg(debug_assertions)]
    pub(crate) fn verify_unlinked_stand(&self) {
        self.jit.verify_unlinked_asked();
        if self.jit.unlinked.is_empty() {
            return;
        }
        let standing = self.standing_bodies();
        for &body in &self.jit.unlinked {
            assert!(
                self.jit.stands(body, &standing),
                "internal: a body nothing enters and no frame stands in was not reclaimed"
            );
        }
    }

    /// The compaction, in Cog's order: the bodies marked, freed and
    /// planned; every address outside the bodies remapped before the bytes
    /// move, as Cog updates the stack zone and relocates its methods'
    /// references before it copies
    /// (`updateStackZoneReferencesToCompiledCodePreCompaction`,
    /// `cointerp.c:25573-25623`; `relocateMethodsPreCompaction`,
    /// `:14015-14032`); the bytes slid and the records rewritten; the
    /// request cleared, and the exhaustion once that much is free.
    fn compact_code_zone_freeing(
        &mut self,
        freeing: Freeing,
        spared: Vec<std::rc::Rc<CompiledCode>>,
    ) {
        #[cfg(debug_assertions)]
        assert_eq!(
            self.jit.entries_in_progress, 0,
            "internal: the zone is compacted only between entries"
        );
        #[cfg(debug_assertions)]
        self.jit.verify_unlinked_asked();
        self.jit.compaction_requested = false;
        self.jit.held_compiles = 0;
        let Some(wanted) = self
            .jit
            .zone
            .as_ref()
            .map(|zone| self.jit.wanted_free_bytes(zone))
        else {
            self.jit.zone_exhausted = false;
            return;
        };
        // The bodies still what their slots name before this compaction
        // frees any: only their rows are cleared below, never that of a
        // body compiled again since an older copy of it was freed.
        #[cfg(ns_jit)]
        let named_before = self.jit.named_bodies();
        // The bodies already freed, which the compaction reclaims but did
        // not free: what its event counts is the rest.
        let freed_before = self
            .jit
            .tracer
            .traces(TraceCategory::CodeZone)
            .then(|| self.jit.freed_body_count());
        let mut active = self.heap.active_codes();
        active.extend(spared);
        self.jit.mark_active(&active);
        drop(active);
        // Asked once: no frame comes or goes while the zone is compacted.
        let standing = self.standing_bodies();
        self.jit.reclaim_unlinked_since(0, &standing);
        self.jit.free_unnamed(&standing);
        let Some(plan) = self.jit.plan_freeing(freeing, wanted, &standing) else {
            return;
        };
        // The slide gives the room of every body reclaimed so far away.
        self.jit.bytes_freed_since_compaction = 0;
        if let Some(before) = freed_before {
            let bodies_freed = self.jit.freed_body_count() - before;
            self.jit.tracer.record(Pending::about_body(
                TraceCategory::CodeZone,
                None,
                PendingKind::Compacted {
                    freeing: freeing.traced(),
                    bodies_freed,
                },
            ));
        }
        self.caches.remap_cell_entries(&plan);
        #[cfg(ns_jit)]
        self.heap.remap_machine_entries(&plan);
        // A freed body's next compile arms its budget afresh, as its
        // machine entry row is written afresh; and the slide renumbers the
        // bodies a word still to be pointed names, which its first spend
        // points instead.
        #[cfg(ns_jit)]
        for code in self.jit.freed_codes(&named_before) {
            self.heap.forget_optimization_budget(&code);
        }
        self.jit.budget_words_to_point.clear();
        self.jit.slide(&plan);
        // After the slide, which lowered the zone's next offset: what the
        // freed bodies left past it is given back by the code zone's pair.
        let pairs = self.heap.shrink_pairs();
        let bytes = self.jit.shrink_zone(pairs.code_zone, pairs.damped);
        self.heap.count_decommit(bytes);
        let enough = self
            .jit
            .zone
            .as_ref()
            .is_some_and(|zone| zone.limit.saturating_sub(zone.next_offset) >= wanted);
        if enough {
            self.jit.end_exhaustion();
        } else if self.jit.zone_exhausted {
            // The next retry waits for twice the compiles this one did,
            // and aims at what the refused compile needed still: a retry
            // that freed a quarter but not that would end the exhaustion
            // only for the compile to find no room again at once.
            self.jit.fruitless_compactions = self.jit.fruitless_compactions.saturating_add(1);
        } else {
            self.jit.wanted_bytes = 0;
        }
        #[cfg(all(ns_jit, debug_assertions))]
        self.verify_code_zone_holders();
    }

    /// Frees the machine code compiled against the feedback ranges a full
    /// collection freed (`JitState::unlink_bodies_of_freed_ranges`): the
    /// next family that takes one would share its sites with it. Only a
    /// block's body lives past its range, which no cell names, so the
    /// machine entry rows are the only holders to clear. Run by
    /// `World::collect` after `unlink_dead_bodies`, between entries.
    pub(crate) fn free_code_of_freed_ranges(&mut self, freed: &[FeedbackBase]) {
        #[cfg(ns_jit)]
        if !freed.is_empty() {
            for code in self.jit.unlink_bodies_of_freed_ranges(freed) {
                self.heap.forget_machine_entry(&code);
            }
        }
        #[cfg(not(ns_jit))]
        let _ = freed;
    }

    /// Step 4 of a slide (`docs/design/dispatch.md`, "Code families"):
    /// rewrites the feedback bases in every body's machine code and in the
    /// machine entry rows, whose closure stubs compare one with the
    /// closure's, so that every body stays installed and every frame in one
    /// stands. The cells keep the entries they name, which do not move. Run
    /// by `World::collect` after the caches and the heap took the new bases,
    /// between entries.
    pub(crate) fn rewrite_code_of_moved_bases(&mut self, slide: &SiteSlide) {
        #[cfg(ns_jit)]
        {
            self.jit.rewrite_moved_bases(slide);
            self.heap.slide_machine_entry_bases(slide);
        }
        #[cfg(not(ns_jit))]
        let _ = slide;
        #[cfg(all(ns_jit, debug_assertions))]
        {
            self.jit.verify_site_places();
            self.verify_code_zone_holders();
        }
    }

    /// A debug build's check, after every compaction and every slide of the
    /// site ranges, that every holder of an address into the zone was
    /// remapped: every cell agrees with its entry, which names a live
    /// body's start, a stub, or the miss stub (`InlineCaches::verify_cells`),
    /// and every machine entry row names the start of a lean body or of
    /// optimized code the zone holds that something may enter; no cell names a
    /// twin's start. The zone and collect stress modes so check every
    /// compaction and every slide they make.
    #[cfg(all(ns_jit, debug_assertions))]
    fn verify_code_zone_holders(&self) {
        self.verify_unlinked_stand();
        // Only a lean body or the optimized code beside it is ever named:
        // a twin is entered by its lean body's and its optimized code's
        // transfers and by a resumption alone. Sorted, so that each holder
        // is a binary search.
        let live_starts = |twin: bool| -> Vec<u64> {
            let Some(zone) = self.jit.zone.as_ref() else {
                return Vec::new();
            };
            let mut starts: Vec<u64> = self
                .jit
                .bodies
                .iter()
                .filter(|body| body.is_entrant() && body.lean.is_some() == twin)
                .map(|body| {
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start)) as u64
                })
                .collect();
            starts.sort_unstable();
            starts
        };
        let (starts, twins) = (live_starts(false), live_starts(true));
        // The cells' check reads every cell already, so it hands over the
        // first entry naming a twin, reported where its own walk was.
        let mut twin_named = None;
        if let Err(message) =
            self.caches
                .verify_cells_visiting(&self.heap, &self.jit, &mut |entry| {
                    if twin_named.is_none() && twins.binary_search(&entry).is_ok() {
                        twin_named = Some(entry);
                    }
                })
        {
            panic!("internal: a cell names stale code after a compaction or a slide: {message}");
        }
        if self.jit.zone.is_none() {
            return;
        }
        for entry in self.heap.recorded_machine_entries() {
            assert!(
                starts.binary_search(&entry).is_ok(),
                "internal: a machine entry row names {entry:#x}, no live lean body's start, \
                 after a compaction or a slide"
            );
        }
        if let Some(entry) = twin_named {
            panic!(
                "internal: a cell names {entry:#x}, a twin's start, after a compaction or a slide"
            );
        }
        self.jit.verify_pairs();
        self.jit.verify_dispatching_rows();
    }
}

#[cfg(test)]
mod tests {
    #[cfg(ns_jit)]
    use super::BodyIndex;
    use super::{CompactionPlan, PlannedBody, Survivor};
    use crate::jit::BodyState::{self, Entrant, NotEntrant, Reclaimed};

    fn body(start: u32, end: u32, alignment: u32, state: BodyState) -> PlannedBody {
        PlannedBody {
            start,
            end,
            alignment,
            state,
        }
    }

    /// Each survivor goes to the next multiple of its own alignment past
    /// the last, from the end of the stubs: a body whose data words lie on
    /// lines of their own keeps them there.
    #[test]
    fn a_plan_keeps_each_body_at_its_alignment() {
        let bodies = [
            body(0x1000, 0x1030, 16, Reclaimed),
            body(0x1040, 0x1070, 16, Entrant),
            body(0x1080, 0x1100, 64, Entrant),
            body(0x1100, 0x1110, 16, Reclaimed),
            body(0x1140, 0x11c0, 64, Entrant),
        ];
        let plan = CompactionPlan::new(&bodies, 0x1000, 0x11c0, 0x10_0000, 0x10_0040);
        assert_eq!(
            plan.survivors(),
            [
                Survivor {
                    old_start: 0x1040,
                    old_end: 0x1070,
                    new_start: 0x1000,
                    entrant: true
                },
                Survivor {
                    old_start: 0x1080,
                    old_end: 0x1100,
                    new_start: 0x1040,
                    entrant: true
                },
                Survivor {
                    old_start: 0x1140,
                    old_end: 0x11c0,
                    new_start: 0x10c0,
                    entrant: true
                },
            ]
        );
        for survivor in plan.survivors() {
            assert!(survivor.new_start <= survivor.old_start);
        }
        assert_eq!(plan.new_end(), 0x1140);
    }

    /// An address inside a survivor moves by its delta; one inside a freed
    /// or an unlinked body becomes the miss stub's for a cell, and no entry for
    /// a row; one outside the bodies -- a stub's, 0 -- stays.
    #[test]
    fn a_plan_remaps_an_address_inside_a_survivor_by_its_delta() {
        let base = 0x10_0000;
        let miss_stub = base + 0x40;
        let bodies = [
            body(0x1000, 0x1030, 16, Reclaimed),
            body(0x1040, 0x1070, 16, Entrant),
            body(0x1080, 0x1100, 64, Entrant),
            body(0x1100, 0x1140, 16, NotEntrant),
        ];
        let plan = CompactionPlan::new(&bodies, 0x1000, 0x1140, base, miss_stub);
        assert_eq!(plan.remap(base + 0x1040), base + 0x1000, "an entry");
        assert_eq!(plan.remap(base + 0x1055), base + 0x1015, "inside");
        assert_eq!(plan.remap(base + 0x1080), base + 0x1040);
        assert_eq!(plan.remap(base + 0x1000), miss_stub, "a freed body's");
        assert_eq!(plan.remap_row(base + 0x1000), 0, "no machine entry");
        assert_eq!(plan.remap(miss_stub), miss_stub, "a stub's");
        assert_eq!(plan.remap(0), 0, "none");
        assert_eq!(plan.remap(base + 0x1140), base + 0x1140, "past the bodies");
        // One kept for the frames that stand in it moves, but nothing may
        // go on entering it.
        assert_eq!(
            plan.survivors().last(),
            Some(&Survivor {
                old_start: 0x1100,
                old_end: 0x1140,
                new_start: 0x10c0,
                entrant: false
            })
        );
        assert_eq!(plan.remap(base + 0x1100), miss_stub, "an unlinked body's");
        assert_eq!(plan.remap_row(base + 0x1100), 0, "no machine entry");
    }

    /// Machine code holds no address of its own but those relative to
    /// `rip`: one body compiled at two offsets of a zone is the same
    /// bytes, so that a compaction may move it.
    #[cfg(ns_jit)]
    // spec: vm.machine.code-holds-no-handle
    #[test]
    fn a_body_assembled_at_two_offsets_is_the_same_bytes() {
        use crate::jit::{JitState, install};
        let mut state = JitState::for_test(1 << 16, true);
        let first = crate::jit::tests::machine::body_making_a_closure();
        crate::jit::tests::machine::enter_twice(&mut state, &first);
        let zone = state.zone.as_mut().expect("a zone");
        install(zone, &[0x90; 40]).expect("the padding fits");
        let second = crate::jit::tests::machine::body_making_a_closure();
        crate::jit::tests::machine::enter_twice(&mut state, &second);
        assert_eq!(state.bodies.len(), 2, "both compiled");
        let (one, other) = (&state.bodies[0], &state.bodies[1]);
        assert_ne!(one.start, other.start);
        let zone = state.zone.as_ref().expect("a zone");
        let bytes = |body: &crate::jit::InstalledBody| {
            zone.writer
                .bytes(body.start..body.end)
                .expect("committed")
                .to_vec()
        };
        assert_eq!(bytes(one), bytes(other));
    }

    /// Pushes a factory's activation of `code`, as the run loop pushes
    /// one: a top-level activation is never entered in machine code.
    #[cfg(ns_jit)]
    fn push(
        mutator: &mut crate::interpreter::Mutator<'_>,
        code: &std::rc::Rc<crate::bytecode::CompiledCode>,
    ) -> crate::heap::ActivationReference {
        let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
        mutator
            .heap
            .push_activation(
                crate::heap::ActivationHeader {
                    receiver: crate::Value::object(class),
                    current_class: Some(class),
                    kind: crate::types::ActivationKind::Factory(class),
                    method: None,
                    feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
                    code: std::rc::Rc::clone(code),
                    then: crate::types::Continuation::Deliver,
                    counted: true,
                },
                crate::interpreter::Arguments::NONE,
                code.registers_above_header(),
            )
            .unwrap_or_else(|_| panic!("the stack holds the frame"))
    }

    /// A hot optimized body's pair is judged by its more used copy: its
    /// cells and row link its optimized code, whose usage they raise,
    /// while its lean body's is halved by every slide, so that a freeing
    /// by usage frees a colder body first.
    #[cfg(ns_jit)]
    #[test]
    fn a_hot_optimized_body_outlives_a_colder_one_at_a_usage_compaction() {
        use crate::jit::tests::machine::{body_with_a_loop, enter_twice};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let cold = body_with_a_loop();
            let hot = body_with_a_loop();
            for code in [&cold, &hot] {
                enter_twice(&mut mutator.jit, code);
            }
            crate::jit::after_compile_trigger(mutator);
            mutator
                .jit
                .optimization_requests
                .push(crate::jit::OptimizationRequest::uncustomized(&hot));
            crate::jit::optimize_requested(mutator);
            let (cold_lean, hot_lean) = (cold.jit.map.get(), hot.jit.map.get());
            let optimized = hot.jit.optimized.get();
            assert_ne!(optimized, crate::jit::NO_BODY, "the hot body is optimized");
            // Linked since its optimization, its optimized code is the
            // copy whose usage went up, while slides halved its lean
            // body's; the cold body is used, a little.
            mutator.jit.bodies[hot_lean as usize].usage.set(0);
            mutator.jit.bodies[optimized as usize]
                .usage
                .set(super::LINKED_USAGE_CEILING);
            mutator.jit.bodies[cold_lean as usize].usage.set(1);
            let (_, free) = mutator
                .jit
                .free_by_usage(super::Freeing::ToAQuarter, 0, &[]);
            let (freed_any, _) =
                mutator
                    .jit
                    .free_by_usage(super::Freeing::ToAQuarter, free + 1, &[]);
            assert!(freed_any);
            assert!(
                mutator.jit.bodies[cold_lean as usize].is_reclaimed(),
                "the colder body is freed"
            );
            assert!(mutator.jit.bodies[hot_lean as usize].is_entrant());
            assert!(mutator.jit.bodies[optimized as usize].is_entrant());
            assert!(mutator.jit.optimized(&hot).is_some());
        });
    }

    /// A freeing by usage counts every byte it frees: a copy's with its
    /// optimized twin's, which the copy's free frees, so that the count
    /// is the room past the last body and every freed body's size.
    #[cfg(ns_jit)]
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn a_usage_compaction_counts_the_optimized_twin_it_frees() {
        use crate::jit::tests::machine::{body_with_a_loop, enter_twice};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let code = body_with_a_loop();
            enter_twice(&mut mutator.jit, &code);
            crate::jit::after_compile_trigger(mutator);
            mutator
                .jit
                .optimization_requests
                .push(crate::jit::OptimizationRequest::uncustomized(&code));
            crate::jit::optimize_requested(mutator);
            let optimized = code.jit.optimized.get();
            assert_ne!(optimized, crate::jit::NO_BODY, "the body is optimized");
            let twin = crate::jit::optimized_twin(mutator, optimized).expect("its twin compiles");
            for body in &mutator.jit.bodies {
                body.usage.set(0);
            }
            let (freed_any, counted) =
                mutator
                    .jit
                    .free_by_usage(super::Freeing::EveryInactiveBody, 0, &[]);
            assert!(freed_any);
            assert!(
                mutator.jit.bodies[twin as usize].is_reclaimed(),
                "the twin is freed"
            );
            let zone = mutator.jit.zone.as_ref().expect("a zone");
            let room = zone.limit.saturating_sub(zone.next_offset);
            let freed: u32 = mutator
                .jit
                .bodies
                .iter()
                .filter(|body| body.is_reclaimed())
                .map(super::InstalledBody::size)
                .sum();
            assert_eq!(counted, room + freed);
        });
    }

    /// Two applications deep: `total`, whose optimized copy inlines `part:`,
    /// each with a String literal of its own, and calls a factory, which no
    /// copy inlines.
    #[cfg(all(ns_jit, debug_assertions))]
    const AN_INLINED_CALLEE_WITH_A_LITERAL: &str = indoc::indoc! {"
        class Subject = Object new () (
          class A = Object new () (
            part: value = (
              ^value + 'part' size.
            )

            public total = (
              |
                sum ::= 'total' size.
                index ::= 0.
              |
              A new.
              [index < 100] whileTrue: [
                sum:: sum + (part: index).
                index:: index + 1.
              ].
              ^sum.
            )
          )

          public run = (
            ^A new total.
          )

          public aClass = (
            ^A.
          )
        ) : ()
    "};

    /// An interpreter that compiles a body at its first entry and optimizes
    /// it at once.
    #[cfg(all(ns_jit, debug_assertions))]
    fn optimizing_interpreter() -> crate::interpreter::Interpreter {
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_stress_breakpoints(false);
        interpreter.set_stress_step(false);
        interpreter.set_jit_enabled(true);
        interpreter.set_jit_stress(true);
        interpreter.set_optimize_stress(true);
        interpreter.set_switch_stress(false);
        interpreter
    }

    /// An instance of the module `source` declares.
    #[cfg(all(ns_jit, debug_assertions))]
    fn instance_of(interpreter: &mut crate::interpreter::Interpreter, source: &str) -> crate::Root {
        let resolved = crate::resolve(
            ns_syntax::parse(source).expect("parse"),
            std::rc::Rc::from(source),
            crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let class = interpreter.load_module(&resolved);
        match interpreter.instantiate(&class, &[]) {
            Ok(instance) => instance,
            Err(_) => panic!("no instance"),
        }
    }

    /// Whether the process runs under a stress mode.
    #[cfg(all(ns_jit, debug_assertions))]
    fn a_stress_mode_is_on() -> bool {
        std::env::vars_os().any(|(name, value)| {
            name.to_str()
                .is_some_and(|name| name.starts_with("NS_NEXT_STRESS_"))
                && !value.is_empty()
                && value != "0"
        })
    }

    /// `total` of `AN_INLINED_CALLEE_WITH_A_LITERAL` with its baseline code
    /// and a customized copy installed: the interpreter, an instance and the
    /// code. `None` under a stress mode, which may have freed either, or
    /// frees what a test makes stand.
    #[cfg(all(ns_jit, debug_assertions))]
    fn total_with_a_copy() -> Option<(
        crate::interpreter::Interpreter,
        crate::Root,
        std::rc::Rc<crate::bytecode::CompiledCode>,
    )> {
        let mut interpreter = optimizing_interpreter();
        let subject = instance_of(&mut interpreter, AN_INLINED_CALLEE_WITH_A_LITERAL);
        let mut send =
            |selector: &str| match interpreter.send(&subject, crate::Symbol::intern(selector), &[])
            {
                Ok(root) => root,
                Err(_) => panic!("{selector}: an error"),
            };
        send("run");
        send("run");
        let nested = send("aClass");
        if a_stress_mode_is_on() {
            return None;
        }
        let code = interpreter.enter(|mutator| {
            crate::interpreter::method_code(
                mutator,
                &nested,
                crate::MethodSide::Instance,
                crate::Symbol::intern("total"),
            )
            .expect("total")
        });
        Some((interpreter, subject, code))
    }

    /// The indices of `code`'s lean body and of its one optimized copy.
    #[cfg(all(ns_jit, debug_assertions))]
    fn lean_and_copy(
        mutator: &crate::interpreter::Mutator<'_>,
        code: &crate::bytecode::CompiledCode,
    ) -> (BodyIndex, BodyIndex) {
        let lean = mutator.jit.named_body(code).expect("compiled");
        let lean = BodyIndex::try_from(lean).expect("an index");
        let copies = mutator.jit.optimized_copies_of(lean);
        let [copy] = copies[..] else {
            panic!("one copy: {copies:?}");
        };
        (lean, copy)
    }

    /// Makes a frame pass for standing in each of `bodies`, and in no other.
    #[cfg(ns_jit)]
    fn stand_in(mutator: &mut crate::interpreter::Mutator<'_>, bodies: &[BodyIndex]) {
        let bodies = bodies
            .iter()
            .map(|body| mutator.jit.bodies[*body as usize].installation)
            .collect();
        mutator.jit.stand_in = bodies;
    }

    /// The index by now of the body installed as `installation`, which a
    /// compaction changes.
    #[cfg(ns_jit)]
    fn index_of(mutator: &crate::interpreter::Mutator<'_>, installation: u64) -> BodyIndex {
        let index = mutator
            .jit
            .bodies
            .iter()
            .position(|body| body.installation == installation)
            .expect("the body is still installed");
        BodyIndex::try_from(index).expect("an index")
    }

    /// The states of `bodies`, in order.
    #[cfg(ns_jit)]
    fn states(mutator: &crate::interpreter::Mutator<'_>, bodies: &[BodyIndex]) -> Vec<BodyState> {
        bodies
            .iter()
            .map(|body| mutator.jit.bodies[*body as usize].state)
            .collect()
    }

    /// The zone address the first call of the body at `body` returns to.
    #[cfg(all(ns_jit, debug_assertions))]
    fn first_return(mutator: &crate::interpreter::Mutator<'_>, body: BodyIndex) -> u64 {
        let installed = &mutator.jit.bodies[body as usize];
        let call = installed.map.returns.first().expect("a call");
        let zone = mutator.jit.zone.as_ref().expect("a zone");
        zone.writer
            .zone()
            .executable_address(ns_memory::CodeOffset(installed.start + call.machine_offset))
            as u64
    }

    /// Code that was unlinked while a frame stands in it keeps what the
    /// frame needs, though the program drops the module meanwhile: full
    /// collections leave its return sites, its descriptions, the code ids it
    /// and the bodies it inlined are named by, the applications it relied on
    /// and its key names, and every literal row its code reads. Once no
    /// frame stands there the next collection reclaims it, and the one after
    /// frees all of it.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.heap.literal-rows-live-with-body
    #[test]
    fn an_unlinked_body_keeps_what_its_frames_need() {
        use std::rc::Rc;
        let Some((mut interpreter, subject, code)) = total_with_a_copy() else {
            return;
        };
        let rows_with_the_module = interpreter.table_sizes().literal_rows_filled;
        let weak = Rc::downgrade(&code);
        let (named, guards, returns, key) = interpreter.enter(|mutator| {
            let (lean, copy) = lean_and_copy(mutator, &code);
            stand_in(mutator, &[lean, copy]);
            crate::jit::abandon(mutator, &code);
            assert_eq!(states(mutator, &[lean, copy]), [NotEntrant, NotEntrant]);
            assert!(mutator.jit.installed(&code).is_none(), "nothing enters it");
            let heap = &mutator.heap;
            let installed = &mutator.jit.bodies[copy as usize];
            assert!(!installed.dependencies.code_ids.is_empty(), "part: inlined");
            let named: Vec<_> = installed
                .dependencies
                .code_ids
                .iter()
                .copied()
                .chain(heap.minted_code_id(&code))
                .map(|id| (id, Rc::downgrade(&heap.code(id).expect("a row"))))
                .collect();
            let guards: Vec<_> = installed
                .depended_on_guards()
                .into_iter()
                .map(|guard| (guard, heap.application_of_dispatch_id(guard)))
                .collect();
            let returns = [
                (first_return(mutator, lean), lean),
                (first_return(mutator, copy), copy),
            ];
            (named, guards, returns, installed.key.expect("customized"))
        });
        assert!(guards.iter().all(|(_, application)| application.is_some()));
        drop((subject, code));
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for (address, body) in returns {
                assert_eq!(mutator.jit.body_returned_into(address), Some(body));
            }
            let copy = returns[1].1;
            assert!(mutator.jit.bodies[copy as usize].metadata.is_some());
            for (id, body) in &named {
                let row = mutator.heap.code(*id).expect("the id stays");
                assert!(std::ptr::eq(Rc::as_ptr(&row), body.as_ptr()), "its own");
            }
            for (guard, application) in &guards {
                assert_eq!(
                    mutator.heap.application_of_dispatch_id(*guard),
                    *application
                );
            }
            stand_in(mutator, &[]);
        });
        assert_eq!(
            interpreter.table_sizes().literal_rows_filled,
            rows_with_the_module,
            "every literal stays the one object it is"
        );
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for (address, _) in returns {
                assert_eq!(mutator.jit.body_returned_into(address), None);
            }
            assert!(mutator.jit.unlinked.is_empty());
            // What the kernel's own classes are applied as lives on.
            assert_eq!(mutator.heap.application_of_dispatch_id(key.receiver), None);
        });
        assert_eq!(weak.strong_count(), 0, "nothing holds the body any more");
        assert_eq!(
            interpreter.table_sizes().literal_rows_filled,
            rows_with_the_module - 2,
            "the literals of `total` and `part:` go with them"
        );
    }

    /// `total:`'s customized copy, which inlines `part:` but not the nested
    /// class's accessor and factory it sends to, so that the copy holds cells
    /// of `part:`'s sites; `part:`'s range lies above the hole another
    /// module left while `total:`'s lies below: the next full collection
    /// slides `part:`'s sites and leaves `total:`'s. `None` under a stress
    /// mode, which may have freed the copy or slid the ranges before.
    #[cfg(all(ns_jit, debug_assertions))]
    fn a_copy_and_a_hole_below_its_inlined_body()
    -> Option<(crate::interpreter::Interpreter, crate::Root, [BodyIndex; 2])> {
        let mut interpreter = optimizing_interpreter();
        let subject = instance_of(
            &mut interpreter,
            indoc::indoc! {"
                class Subject = Object new () (
                  class Piece = Object new () () : ()

                  part: value = (
                    Piece new.
                    ^value yourself yourself.
                  )

                  public total: count = (
                    |
                      sum ::= 0.
                      index ::= 0.
                    |
                    [index < count] whileTrue: [
                      sum:: sum + (part: index).
                      index:: index + 1.
                    ].
                    ^sum.
                  )
                ) : ()
            "},
        );
        // `total:`'s range, then the other module's, then `part:`'s.
        total_to(&mut interpreter, &subject, 0);
        let between = instance_of(
            &mut interpreter,
            indoc::indoc! {"
                class Between = Object new () (
                  public answer = (
                    ^self yourself yourself yourself yourself yourself.
                  )
                ) : ()
            "},
        );
        assert!(
            interpreter
                .send(&between, crate::Symbol::intern("answer"), &[])
                .is_ok()
        );
        for _ in 0..3 {
            total_to(&mut interpreter, &subject, 100);
        }
        if a_stress_mode_is_on() {
            return None;
        }
        drop(between);
        let bodies = interpreter.enter(|mutator| {
            let copies: Vec<_> = (0..)
                .zip(&mutator.jit.bodies)
                .filter(|(_, body)| inlined_base(body).is_some())
                .map(|(index, _): (BodyIndex, _)| index)
                .collect();
            let [copy] = copies[..] else {
                panic!("one copy that inlined a body: {copies:?}");
            };
            let body = &mutator.jit.bodies[copy as usize];
            assert!(
                inlined_base(body).expect("`part:`") > body.feedback_base.raw(),
                "`part:`'s range lies above"
            );
            mutator.caches.set_eager_slides(true);
            [body.baseline.expect("a copy has a baseline body"), copy]
        });
        Some((interpreter, subject, bodies))
    }

    /// Sends `total:` with `count`.
    #[cfg(all(ns_jit, debug_assertions))]
    fn total_to(
        interpreter: &mut crate::interpreter::Interpreter,
        subject: &crate::Root,
        count: i64,
    ) {
        let count = interpreter.stash(crate::Value::small_integer(count));
        let total = crate::Symbol::intern("total:");
        assert!(interpreter.send(subject, total, &[count]).is_ok());
    }

    /// The feedback base of the first body `body` inlines, if it inlines any.
    #[cfg(all(ns_jit, debug_assertions))]
    fn inlined_base(body: &super::InstalledBody) -> Option<u32> {
        let metadata = body.metadata.as_ref()?;
        let scope = metadata.scopes.iter().flatten().next()?;
        Some(scope.feedback_base.get().raw())
    }

    /// The code of the body at `body`, as it lies in the zone.
    #[cfg(all(ns_jit, debug_assertions))]
    fn code_bytes(mutator: &crate::interpreter::Mutator<'_>, body: BodyIndex) -> Vec<u8> {
        let body = &mutator.jit.bodies[body as usize];
        let zone = mutator.jit.zone.as_ref().expect("a zone");
        zone.writer
            .bytes(body.start..body.words)
            .expect("committed")
    }

    /// A slide that moves only the sites of a body a copy inlined keeps the
    /// copy: its inlined scope's sends name their cells at the new base --
    /// the slide's own check holds each to it -- and it runs on, nothing
    /// compiled and no send missing.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn a_slide_of_an_inlined_body_s_sites_alone_keeps_the_copy() {
        let Some((mut interpreter, subject, bodies)) = a_copy_and_a_hole_below_its_inlined_body()
        else {
            return;
        };
        let read = |interpreter: &mut crate::interpreter::Interpreter| {
            interpreter.enter(|mutator| {
                assert_eq!(states(mutator, &bodies), [Entrant, Entrant]);
                let copy = &mutator.jit.bodies[bodies[1] as usize];
                (
                    copy.feedback_base.raw(),
                    inlined_base(copy).expect("`part:`"),
                    code_bytes(mutator, bodies[1]),
                )
            })
        };
        let (own, inlined, code) = read(&mut interpreter);
        let slides = interpreter.cache_statistics().site_slides;
        interpreter.collect_now();
        assert_eq!(interpreter.cache_statistics().site_slides, slides + 1);
        let (own_after, inlined_after, code_after) = read(&mut interpreter);
        assert_eq!(own_after, own, "`total:`'s sites stayed");
        assert!(inlined_after < inlined, "`part:`'s slid");
        assert_ne!(code_after, code, "and its cells in the copy with them");
        let before = interpreter.jit_statistics();
        total_to(&mut interpreter, &subject, 100);
        let after = interpreter.jit_statistics();
        assert_eq!(after.compiled_bodies, before.compiled_bodies);
        assert_eq!(after.optimized_bodies, before.optimized_bodies);
        assert_eq!(after.miss_leaf_calls, before.miss_leaf_calls);
        assert_eq!(after.exits, before.exits);
    }

    /// A body nothing enters any more is rewritten too while a frame stands
    /// in it, whose sends go on through its cells.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn a_slide_rewrites_an_unlinked_body_a_frame_stands_in() {
        let Some((mut interpreter, _subject, [lean, copy])) =
            a_copy_and_a_hole_below_its_inlined_body()
        else {
            return;
        };
        let (inlined, code) = interpreter.enter(|mutator| {
            stand_in(mutator, &[lean, copy]);
            let total = mutator.jit.bodies[lean as usize]
                .code
                .upgrade()
                .expect("it lives");
            crate::jit::abandon(mutator, &total);
            assert_eq!(states(mutator, &[lean, copy]), [NotEntrant, NotEntrant]);
            let inlined = inlined_base(&mutator.jit.bodies[copy as usize]);
            (inlined.expect("`part:`"), code_bytes(mutator, copy))
        });
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            assert_eq!(states(mutator, &[lean, copy]), [NotEntrant, NotEntrant]);
            let after = inlined_base(&mutator.jit.bodies[copy as usize]).expect("`part:`");
            assert!(after < inlined, "`part:`'s sites slid");
            assert_ne!(code_bytes(mutator, copy), code);
            mutator.jit.verify_site_places();
        });
    }

    /// Whether `check` fails with a message that holds `message`.
    #[cfg(all(ns_jit, debug_assertions))]
    fn fails_with(check: impl FnOnce(), message: &str) -> bool {
        let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) else {
            return false;
        };
        let text = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied());
        text.is_some_and(|text| text.contains(message))
    }

    /// The check a slide makes in a debug build finds each place a body's
    /// list leaves out, by the body's bytes, and each one whose value is not
    /// what its instruction asks: every place of every body the program
    /// compiled, copies and twins among them, in turn.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn the_check_finds_a_place_left_out() {
        use crate::jit::macro_assembler::Abi;
        use crate::jit::site_places::{self, SitePlaceKind};
        let mut interpreter = optimizing_interpreter();
        let subject = instance_of(
            &mut interpreter,
            indoc::indoc! {"
                class Subject = Object new () (
                  class Piece = Object new () () : ()

                  part: value = (
                    Piece new.
                    ^value yourself yourself.
                  )

                  adding: addend = (
                    ^[:value | value yourself + addend].
                  )

                  public run = (
                    |
                      sum ::= 0.
                      index ::= 0.
                      kept ::= nil.
                    |
                    [index < 100] whileTrue: [
                      sum:: sum + (part: index).
                      index:: index + 1.
                      kept:: adding: index.
                    ].
                    sum:: sum + (kept value: 3).
                    ^sum.
                  )
                ) : ()
            "},
        );
        for _ in 0..3 {
            assert!(
                interpreter
                    .send(&subject, crate::Symbol::intern("run"), &[])
                    .is_ok()
            );
        }
        if a_stress_mode_is_on() {
            return;
        }
        interpreter.enter(|mutator| {
            mutator.jit.verify_site_places();
            let (mut cells, mut inlining, mut closures) = (0, 0, 0);
            for index in 0..mutator.jit.bodies.len() {
                let number = BodyIndex::try_from(index).expect("an index");
                if mutator.jit.bodies[index].is_reclaimed() {
                    continue;
                }
                let code = code_bytes(mutator, number);
                for left_out in 0..mutator.jit.bodies[index].site_places.len() {
                    let body = &mut mutator.jit.bodies[index];
                    let place = body.site_places.remove(left_out);
                    let short: &_ = body;
                    assert!(
                        fails_with(
                            || site_places::check::verify(short, &code),
                            "are not those it lists"
                        ),
                        "{place:?} left out"
                    );
                    let body = &mut mutator.jit.bodies[index];
                    body.site_places.insert(left_out, place);
                    // Listed, but not rewritten as the others were.
                    let mut stale = code.clone();
                    site_places::rewrite(
                        Abi::host(),
                        &mut stale,
                        &[place],
                        |site| site + 1,
                        crate::interpreter::FeedbackBase::from_raw(body.feedback_base.raw() + 1),
                    );
                    let body = &mutator.jit.bodies[index];
                    assert!(
                        fails_with(
                            || site_places::check::verify(body, &stale),
                            "of a body's code holds"
                        ),
                        "{place:?} stale"
                    );
                    match place.kind {
                        SitePlaceKind::Cell if inlined_base(body).is_some() => inlining += 1,
                        SitePlaceKind::Cell => cells += 1,
                        SitePlaceKind::ClosureBase => closures += 1,
                    }
                }
            }
            mutator.jit.verify_site_places();
            assert!(
                cells > 0 && inlining > 0 && closures > 0,
                "{cells} cells, {inlining} beside inlined bodies, {closures} closures"
            );
        });
    }

    /// A block's body outlives the range a decoded closure of it brought
    /// (`InlineCaches::fresh_loose_range`), its method holding it: once
    /// nothing names the range its machine code goes with it, its optimized
    /// copy and the copy's twin among it, though nothing slides, since the
    /// next family in the range would share its sites.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn a_freed_range_frees_the_code_compiled_against_it() {
        free_the_range_of_a_compiled_block(false);
    }

    /// The same where the collection slides the ranges above the freed one:
    /// the slide's rewriting finds no body compiled against it.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn a_range_a_slide_closes_over_frees_the_code_compiled_against_it() {
        free_the_range_of_a_compiled_block(true);
    }

    /// Compiles a block against a range of its own, its optimized copy and
    /// the copy's twin with it, and collects, which frees the range: with
    /// `slides`, the ranges of a module loaded since slide down over it.
    #[cfg(all(ns_jit, debug_assertions))]
    fn free_the_range_of_a_compiled_block(slides: bool) {
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        // Whose collections, while the module runs, would free the range
        // before the one that slides.
        interpreter.set_stress_collect(false);
        let block = {
            use crate::bytecode::{
                CallSite, CodeKind, CompiledCode, HEADER_REGISTERS, Instruction,
            };
            let mut code = CompiledCode::new(
                CodeKind::Block,
                vec![
                    Instruction::SendPublic {
                        destination: HEADER_REGISTERS,
                        receiver_register: 0,
                        selector: crate::Symbol::intern("yourself"),
                        argument_base: HEADER_REGISTERS + 1,
                        argument_sources: Vec::new(),
                        call_site: CallSite { number: 0 },
                    },
                    Instruction::ImplicitReturn {
                        register: HEADER_REGISTERS,
                    },
                ],
                0,
                HEADER_REGISTERS + 2,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            );
            code.family_size = 1;
            std::rc::Rc::new(code)
        };
        interpreter.enter(|mutator| {
            let base = mutator.caches.fresh_loose_range(block.family_size);
            for _ in 0..2 {
                crate::jit::note_entry(
                    &mut mutator.jit,
                    &block,
                    base,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
            }
            let body = mutator.jit.named_body(&block).expect("compiled");
            assert_eq!(mutator.jit.bodies[body].feedback_base, base);
            assert!(!mutator.jit.bodies[body].site_places.is_empty());
            mutator
                .jit
                .optimization_requests
                .push(crate::jit::OptimizationRequest::uncustomized(&block));
            crate::jit::optimize_requested(mutator);
            let copy = block.jit.optimized.get();
            crate::jit::optimized_twin(mutator, copy).expect("the copy's twin");
            assert_eq!(live_bodies_of(mutator, &block), 3);
        });
        let _subject = slides.then(|| {
            let subject = instance_of(&mut interpreter, AN_INLINED_CALLEE_WITH_A_LITERAL);
            let run = crate::Symbol::intern("run");
            assert!(interpreter.send(&subject, run, &[]).is_ok());
            subject
        });
        interpreter.enter(|mutator| mutator.caches.set_eager_slides(slides));
        let before = interpreter.cache_statistics().site_slides;
        interpreter.collect_now();
        let slid = interpreter.cache_statistics().site_slides > before;
        assert_eq!(slid, slides, "whether the ranges above slid");
        interpreter.enter(|mutator| {
            assert!(mutator.jit.named_body(&block).is_none(), "nothing names it");
            assert!(mutator.jit.installed(&block).is_none());
            assert_eq!(live_bodies_of(mutator, &block), 0, "all of it is freed");
            assert!(mutator.jit.unlinked.is_empty(), "and it is reclaimed");
        });
    }

    /// How many bodies something still enters were compiled from `code`,
    /// copies and twins among them.
    #[cfg(all(ns_jit, debug_assertions))]
    fn live_bodies_of(
        mutator: &crate::interpreter::Mutator<'_>,
        code: &std::rc::Rc<crate::bytecode::CompiledCode>,
    ) -> usize {
        let bodies = mutator.jit.bodies.iter();
        bodies
            .filter(|body| {
                body.is_entrant() && std::ptr::eq(body.code.as_ptr(), std::rc::Rc::as_ptr(code))
            })
            .count()
    }

    /// The check takes no operand for an instruction it searches for: a
    /// program's constant may hold the bytes of a load of the site cells'
    /// address.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn the_check_takes_no_constant_for_an_instruction() {
        let mut interpreter = optimizing_interpreter();
        // On x64 252236137 is an immediate of the bytes 49 8B 46 78, which
        // are `mov rax, [r14 + 78h]`.
        let subject = instance_of(
            &mut interpreter,
            indoc::indoc! {"
                class Subject = Object new () (
                  public run = (
                    ^252236137 yourself.
                  )
                ) : ()
            "},
        );
        for _ in 0..3 {
            let run = crate::Symbol::intern("run");
            assert!(interpreter.send(&subject, run, &[]).is_ok());
        }
        interpreter.enter(|mutator| mutator.jit.verify_site_places());
    }

    /// The check that every body still unlinked has a frame standing in it
    /// finds one that no frame stands in.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn the_check_finds_an_unlinked_body_no_frame_stands_in() {
        use crate::jit::tests::machine::{body_making_a_closure, enter_twice};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let code = body_making_a_closure();
            enter_twice(&mut mutator.jit, &code);
            let body = mutator.jit.named_body(&code).expect("compiled");
            let body = BodyIndex::try_from(body).expect("an index");
            stand_in(mutator, &[body]);
            crate::jit::abandon(mutator, &code);
            assert_eq!(states(mutator, &[body]), [NotEntrant]);
            mutator.verify_unlinked_stand();
            // The frame left, and nobody asked since.
            stand_in(mutator, &[]);
            let message = "a body nothing enters and no frame stands in was not reclaimed";
            assert!(fails_with(|| mutator.verify_unlinked_stand(), message));
            mutator.reclaim_unlinked();
            mutator.verify_unlinked_stand();
        });
    }

    /// An unlinked body's bytes stay as they are, for the frames that return
    /// into them; reclaimed, every one of them is a stop, before any
    /// compaction, and no byte of its neighbours is.
    #[cfg(ns_jit)]
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn a_reclaimed_body_s_bytes_are_stops() {
        use crate::jit::tests::machine::{body_making_a_closure, enter_twice};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let bodies = [(); 3].map(|()| body_making_a_closure());
            let indices = bodies.each_ref().map(|code| {
                enter_twice(&mut mutator.jit, code);
                code.jit.map.get()
            });
            let bytes = |mutator: &crate::interpreter::Mutator<'_>, body: BodyIndex| {
                let body = &mutator.jit.bodies[body as usize];
                let zone = mutator.jit.zone.as_ref().expect("a zone");
                zone.writer
                    .bytes(body.start..body.end)
                    .expect("committed")
                    .to_vec()
            };
            let before = indices.map(|body| bytes(mutator, body));
            let [_, gone, _] = indices;
            stand_in(mutator, &[gone]);
            crate::jit::abandon(mutator, &bodies[1]);
            assert_eq!(states(mutator, &[gone]), [NotEntrant]);
            assert_eq!(bytes(mutator, gone), before[1], "a frame returns into them");
            stand_in(mutator, &[]);
            mutator.reclaim_unlinked();
            assert_eq!(states(mutator, &indices), [Entrant, Reclaimed, Entrant]);
            let stops = crate::jit::macro_assembler::stop_bytes(
                crate::jit::macro_assembler::Abi::host(),
                before[1].len(),
            );
            assert!(bytes(mutator, gone) == stops, "stops from end to end");
            assert_eq!(bytes(mutator, indices[0]), before[0]);
            assert_eq!(bytes(mutator, indices[2]), before[2]);
        });
    }

    /// A machine entry row that still enters code nothing may enter is
    /// reported by the check of the zone's holders, though the code is all
    /// there for the frames that stand in it.
    #[cfg(all(ns_jit, debug_assertions))]
    #[should_panic(expected = "no live lean body's start")]
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.machine-entry-rows
    #[test]
    fn the_holders_check_refuses_an_entry_into_an_unlinked_body() {
        use crate::heap::CodeId;
        use crate::interpreter::FeedbackBase;
        use crate::jit::tests::machine::{body_making_a_closure, enter_twice};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let code = body_making_a_closure();
            enter_twice(&mut mutator.jit, &code);
            let body = code.jit.map.get();
            let start = mutator.jit.body_entry_address(&code).expect("compiled");
            stand_in(mutator, &[body]);
            crate::jit::abandon(mutator, &code);
            assert_eq!(states(mutator, &[body]), [NotEntrant]);
            // Unlinked, it is named by nothing.
            mutator.verify_code_zone_holders();
            mutator.heap.record_machine_entry(
                CodeId::from_raw(0),
                start,
                FeedbackBase::NOT_ASSIGNED,
                0,
            );
            mutator.verify_code_zone_holders();
        });
    }

    /// A body compiled again while a frame still stands in the code it had
    /// has two bodies: the slot, every entry and the optimized code installed
    /// now are the new one's, the old one answers only for the return
    /// addresses into it, and neither a full collection nor a compaction,
    /// which moves both, takes the one for the other. The same for a copy
    /// installed anew for its key.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.compaction-remaps-every-holder
    // spec: vm.machine.dispatching-rows
    #[test]
    fn a_body_compiled_again_leaves_its_unlinked_code_to_its_frames() {
        let Some((mut interpreter, subject, code)) = total_with_a_copy() else {
            return;
        };
        let run = |interpreter: &mut crate::interpreter::Interpreter| {
            for _ in 0..2 {
                let Ok(answer) = interpreter.send(&subject, crate::Symbol::intern("run"), &[])
                else {
                    panic!("run: an error");
                };
                let is_right = interpreter.enter(|mutator| {
                    matches!(
                        mutator.fetch(&answer).kind(),
                        crate::ValueKind::SmallInteger(5355)
                    )
                });
                assert!(is_right, "'total' size, and 'part' size added to 0 to 99");
            }
        };
        // The copy alone goes, and one is installed anew for its key.
        let (lean, old_copy) = interpreter.enter(|mutator| {
            let (lean, copy) = lean_and_copy(mutator, &code);
            stand_in(mutator, &[copy]);
            crate::jit::invalidate_all_optimized(
                mutator,
                crate::trace_events::InvalidationCause::BulkForward,
            );
            assert_eq!(states(mutator, &[lean, copy]), [Entrant, NotEntrant]);
            assert_eq!(mutator.jit.dispatching_entries(&code).0, []);
            (lean, copy)
        });
        run(&mut interpreter);
        let old_lean = interpreter.enter(|mutator| {
            let (same, new_copy) = lean_and_copy(mutator, &code);
            assert_eq!(same, lean);
            assert_ne!(new_copy, old_copy);
            assert_eq!(
                states(mutator, &[old_copy, new_copy]),
                [NotEntrant, Entrant]
            );
            // Then the baseline code, as a breakpoint's patch frees it, which
            // lets the body count its entries again.
            stand_in(mutator, &[old_copy, lean]);
            crate::jit::free_for_patch(mutator, &code);
            mutator.reclaim_unlinked();
            assert_eq!(
                states(mutator, &[old_copy, lean, new_copy]),
                [NotEntrant, NotEntrant, Reclaimed]
            );
            lean
        });
        run(&mut interpreter);
        // What each old body answers for, whatever its index is by now.
        let installations = interpreter.enter(|mutator| {
            let (new_lean, _) = lean_and_copy(mutator, &code);
            assert_ne!(new_lean, old_lean);
            [old_copy, old_lean, new_lean]
                .map(|body| mutator.jit.bodies[body as usize].installation)
        });
        let check = |mutator: &crate::interpreter::Mutator<'_>| {
            let indices = installations.map(|installation| index_of(mutator, installation));
            let [old_copy, old_lean, new_lean] = indices;
            assert_eq!(states(mutator, &indices), [NotEntrant, NotEntrant, Entrant]);
            assert_eq!(lean_and_copy(mutator, &code).0, new_lean);
            for body in [old_copy, old_lean, new_lean] {
                assert_eq!(
                    mutator.jit.body_returned_into(first_return(mutator, body)),
                    Some(body)
                );
            }
            // An unlinked copy transfers nowhere, whatever twins there are.
            mutator.verify_code_zone_holders();
        };
        interpreter.enter(|mutator| check(mutator));
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            check(mutator);
            let before = mutator.jit.statistics.moved_bytes;
            mutator.compact_code_zone_for_stress(true);
            assert!(mutator.jit.statistics.moved_bytes > before, "bodies moved");
            check(mutator);
        });
        run(&mut interpreter);
        interpreter.enter(|mutator| {
            check(mutator);
            stand_in(mutator, &[]);
            mutator.reclaim_unlinked();
            assert!(mutator.jit.unlinked.is_empty());
            assert!(mutator.jit.installed(&code).is_some(), "the new code stays");
            mutator.verify_code_zone_holders();
        });
        run(&mut interpreter);
    }

    /// A twin goes with its lean body and an optimized twin with its copy,
    /// at the unlinking and at the reclaiming alike: a frame in either body
    /// of a pair keeps both, and neither pair keeps the other.
    #[cfg(ns_jit)]
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn a_pair_is_unlinked_and_reclaimed_as_one() {
        use crate::jit::tests::machine::{body_with_a_loop, enter_twice};
        for standing in 0..4 {
            let mut interpreter =
                crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let lean = code.jit.map.get();
                let twin = crate::jit::compile_twin(&mut mutator.jit, lean).expect("a twin");
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                let copy = code.jit.optimized.get();
                let copy_s_twin = crate::jit::optimized_twin(mutator, copy).expect("its twin");
                let bodies = [lean, twin, copy, copy_s_twin];
                stand_in(mutator, &[bodies[standing]]);
                crate::jit::abandon(mutator, &code);
                let kept = if standing < 2 {
                    [NotEntrant, NotEntrant, Reclaimed, Reclaimed]
                } else {
                    [Reclaimed, Reclaimed, NotEntrant, NotEntrant]
                };
                assert_eq!(states(mutator, &bodies), kept, "standing in {standing}");
                #[cfg(debug_assertions)]
                mutator.jit.verify_pairs();
                // The pair kept moves, and the other's rows are gone. Its
                // indices are asked afresh, since a stress mode compiles
                // other bodies as the interpreter starts.
                let pair = if standing < 2 {
                    [lean, twin]
                } else {
                    [copy, copy_s_twin]
                };
                let installations = pair.map(|body| mutator.jit.bodies[body as usize].installation);
                mutator.compact_code_zone();
                let pair = installations.map(|installation| index_of(mutator, installation));
                assert_eq!(states(mutator, &pair), [NotEntrant, NotEntrant]);
                let mut unlinked = mutator.jit.unlinked.clone();
                unlinked.sort_unstable();
                assert_eq!(unlinked, pair);
                #[cfg(debug_assertions)]
                mutator.jit.verify_pairs();
                stand_in(mutator, &[]);
                mutator.reclaim_unlinked();
                assert_eq!(states(mutator, &pair), [Reclaimed, Reclaimed]);
            });
        }
    }

    /// An unlinked copy transfers nowhere: the twin its `MakeClosure` went
    /// to goes with its baseline body, while a frame may still stand in the
    /// copy, so its transfer words are 0; and the twin leaf, which such a
    /// frame then calls, compiles nothing for it.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn an_unlinked_copy_s_closures_transfer_nowhere() {
        let mut interpreter = optimizing_interpreter();
        let subject = instance_of(
            &mut interpreter,
            indoc::indoc! {"
                class Subject = Object new (
                  |
                    kept
                  |
                ) (
                  public total = (
                    |
                      index ::= 0.
                    |
                    [index < 100] whileTrue: [
                      kept:: [:value | value].
                      index:: index + 1.
                    ].
                    ^index.
                  )
                ) : ()
            "},
        );
        for _ in 0..3 {
            let answer = interpreter.send(&subject, crate::Symbol::intern("total"), &[]);
            assert!(answer.is_ok());
        }
        if a_stress_mode_is_on() {
            return;
        }
        interpreter.enter(|mutator| {
            let copies: Vec<BodyIndex> = (0..)
                .zip(&mutator.jit.bodies)
                .filter(|(_, body)| {
                    body.is_entrant() && body.baseline.is_some() && !body.twin_transfers.is_empty()
                })
                .map(|(index, _)| index)
                .collect();
            let [copy] = copies[..] else {
                panic!("one copy that makes a closure: {copies:?}");
            };
            let body = &mutator.jit.bodies[copy as usize];
            let code = body.code.upgrade().expect("its code");
            let lean = body.baseline.expect("a copy has a baseline body");
            let twin = crate::jit::compile_twin(&mut mutator.jit, lean).expect("a twin");
            let words = |mutator: &crate::interpreter::Mutator<'_>| -> Vec<u64> {
                let body = &mutator.jit.bodies[copy as usize];
                let zone = mutator.jit.zone.as_ref().expect("a zone");
                body.twin_transfers
                    .iter()
                    .map(|transfer| {
                        let start = body.start + transfer.offset;
                        let bytes = zone.writer.bytes(start..start + 8).expect("committed");
                        u64::from_le_bytes(bytes[..].try_into().expect("eight bytes"))
                    })
                    .collect()
            };
            assert!(
                words(mutator).iter().all(|word| *word != 0),
                "into the twin"
            );
            stand_in(mutator, &[copy]);
            crate::jit::abandon(mutator, &code);
            assert_eq!(
                states(mutator, &[lean, twin, copy]),
                [Reclaimed, Reclaimed, NotEntrant]
            );
            assert!(words(mutator).iter().all(|word| *word == 0), "nowhere");

            let start = mutator.jit.bodies[copy as usize].start;
            let zone = mutator.jit.zone.as_ref().expect("a zone");
            let inside = zone
                .writer
                .zone()
                .executable_address(ns_memory::CodeOffset(start))
                + 1;
            let installed = mutator.jit.bodies.len();
            assert!(!crate::jit::compile_twin_at(&mut mutator.jit, inside));
            assert_eq!(mutator.jit.bodies.len(), installed, "nothing is installed");
        });
    }

    /// A path that unlinks and asks no frame is found at the next entry into
    /// machine code, collection or compaction.
    #[cfg(all(ns_jit, debug_assertions))]
    #[should_panic(expected = "no one asked whether a frame stands in it")]
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn an_unlinking_no_one_reclaims_after_is_refused() {
        use crate::jit::tests::machine::{body_making_a_closure, enter_twice};
        let mut interpreter = optimizing_interpreter();
        interpreter.enter(|mutator| {
            let code = body_making_a_closure();
            enter_twice(&mut mutator.jit, &code);
            mutator.jit.unlink(
                code.jit.map.get(),
                Some(crate::trace_events::FreeCause::Abandoned),
            );
        });
        interpreter.collect_now();
    }

    /// The body a frame stands in is the one its callee's frame keeps the
    /// return address into, found in one pass over the frames, each body
    /// once; a stack no machine code left an address in names none.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.machine.code-ids-kept-with-code
    #[test]
    fn a_return_address_in_a_frame_names_the_body_below_it() {
        let Some((mut interpreter, _subject, code)) = total_with_a_copy() else {
            return;
        };
        interpreter.enter(|mutator| {
            let (lean, copy) = lean_and_copy(mutator, &code);
            let returns = [lean, copy, lean].map(|body| first_return(mutator, body));
            let frames = [(); 4].map(|()| push(mutator, &code));
            assert_eq!(mutator.standing_bodies(), []);
            // The word a compiled call's return address lies in, the first of
            // the header, which follows a frame's arguments, of which these
            // have none.
            let place = |mutator: &crate::interpreter::Mutator<'_>,
                         frame: crate::heap::ActivationReference| {
                crate::heap::Heap::register_base_position(
                    mutator.heap.activation_register_base(frame),
                )
            };
            for (frame, address) in frames[1..].iter().zip(returns) {
                let place = place(mutator, *frame);
                mutator.heap.set_walked_word(place, address);
            }
            let mut expected = [lean, copy];
            expected.sort_unstable();
            assert_eq!(mutator.standing_bodies(), expected);
            crate::jit::abandon(mutator, &code);
            assert_eq!(states(mutator, &[lean, copy]), [NotEntrant, NotEntrant]);
            for frame in frames.into_iter().rev() {
                mutator.heap.clear_return_address(frame);
                mutator.heap.pop_activation(frame);
            }
            mutator.reclaim_unlinked();
            assert_eq!(states(mutator, &[lean, copy]), [Reclaimed, Reclaimed]);
        });
    }

    /// A frame an exit left stopped in machine code a compaction freed --
    /// active, but abandoned, which always frees -- resumes interpreted:
    /// it names its body by code and program counter, never by address,
    /// and `resumed` finds no machine code for it. A frame of a body the
    /// compaction moved resumes in its machine code at its new place.
    #[cfg(ns_jit)]
    #[test]
    fn a_frame_stopped_in_freed_code_resumes_interpreted() {
        use crate::interpreter::FeedbackBase;
        use crate::jit::tests::machine::body_with_a_loop;
        use crate::jit::{Resumption, abandon, note_entry, resumed};
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let freed = body_with_a_loop();
            let moved = body_with_a_loop();
            for code in [&freed, &moved] {
                note_entry(
                    &mut mutator.jit,
                    code,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                note_entry(
                    &mut mutator.jit,
                    code,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
            }
            let moved_before = mutator.jit.body_offset(&moved).expect("compiled");
            let stopped = push(mutator, &freed);
            abandon(mutator, &freed);
            mutator.compact_code_zone();
            assert_eq!(mutator.jit.body_offset(&freed), None, "its code is freed");
            let moved_after = mutator.jit.body_offset(&moved).expect("it survives");
            assert!(
                moved_after < moved_before,
                "it moved down over the freed code"
            );
            let register_base = mutator.heap.activation_register_base(stopped);
            let Resumption::Interpreted {
                program_counter: 0, ..
            } = resumed(mutator, stopped, &freed, register_base, 0)
            else {
                panic!("a frame stopped in freed code resumes interpreted");
            };
            mutator.heap.pop_activation(stopped);
            let running = push(mutator, &moved);
            let register_base = mutator.heap.activation_register_base(running);
            let Resumption::Returned { value } =
                resumed(mutator, running, &moved, register_base, 0)
            else {
                panic!("a frame of a moved body resumes in its machine code");
            };
            assert_eq!(value, crate::heap::Immediate::boolean(false).bits());
            mutator.heap.pop_returned();
        });
    }

    /// A machine entry row naming code a compaction freed is reported by
    /// the check of the zone's holders.
    #[cfg(all(ns_jit, debug_assertions))]
    #[should_panic(expected = "no live lean body's start")]
    // spec: vm.machine.compaction-remaps-every-holder
    // spec: vm.machine.machine-entry-rows
    #[test]
    fn the_holders_check_finds_a_machine_entry_row_naming_freed_code() {
        use crate::heap::CodeId;
        use crate::interpreter::FeedbackBase;
        use crate::jit::tests::machine::{body_making_a_closure, enter_twice};
        use ns_memory::CodeOffset;
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        interpreter.enter(|mutator| {
            let code = body_making_a_closure();
            enter_twice(&mut mutator.jit, &code);
            let start = {
                let body = mutator.jit.installed(&code).expect("compiled");
                let zone = mutator.jit.zone.as_ref().expect("a zone");
                zone.writer
                    .zone()
                    .executable_address(CodeOffset(body.start)) as u64
            };
            // The compaction frees the body no activation runs, and its
            // own check finds every holder remapped.
            mutator.compact_code_zone_for_stress(false);
            assert_eq!(mutator.jit.body_offset(&code), None, "its code is freed");
            let id = CodeId::from_raw(0);
            assert!(!mutator.heap.machine_entry_recorded(id));
            mutator
                .heap
                .record_machine_entry(id, start, FeedbackBase::NOT_ASSIGNED, 0);
            mutator.verify_code_zone_holders();
        });
    }

    /// A cell naming a twin's start is reported by the check of the
    /// zone's holders, which the check of the cells hands every filled
    /// cell's entry: here a cell naming a lean body agrees with its entry,
    /// and the body is made to pass for a twin.
    #[cfg(all(ns_jit, debug_assertions))]
    #[should_panic(expected = "a twin's start")]
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn the_holders_check_finds_a_cell_naming_a_twin_s_start() {
        use crate::Symbol;
        use ns_memory::CodeOffset;
        let source = indoc::indoc! {"
            class Program = Object new () (
              public value = ( ^1 )
              public run = ( ^value + value )
            )
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            std::rc::Rc::from(source),
            crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter =
            crate::interpreter::Interpreter::bootstrap_with(crate::Lowering::Optimized);
        // Each would free the code or vacate the cell the test needs.
        interpreter.set_stress_caches(false);
        interpreter.set_stress_zone(false);
        interpreter.set_stress_collect(false);
        interpreter.set_stress_breakpoints(false);
        interpreter.set_stress_step(false);
        interpreter.set_stress_install(false);
        interpreter.set_jit_enabled(true);
        let class = interpreter.load_module(&resolved);
        let Ok(program) = interpreter.instantiate(&class, &[]) else {
            panic!("a Program");
        };
        for _ in 0..4 {
            if interpreter
                .send(&program, Symbol::intern("run"), &[])
                .is_err()
            {
                panic!("run");
            }
        }
        interpreter.enter(|mutator| {
            let mut named = Vec::new();
            let checked =
                mutator
                    .caches
                    .verify_cells_visiting(&mutator.heap, &mutator.jit, &mut |entry| {
                        named.push(entry);
                    });
            assert_eq!(checked, Ok(()));
            let zone = mutator.jit.zone.as_ref().expect("a zone");
            let named_body = mutator.jit.bodies.iter().position(|body| {
                body.is_entrant()
                    && body.lean.is_none()
                    && named.contains(
                        &(zone
                            .writer
                            .zone()
                            .executable_address(CodeOffset(body.start))
                            as u64),
                    )
            });
            let index = named_body.expect("a cell names a compiled body");
            let lean = u32::try_from(index).expect("a body index");
            // Neither earlier assertion trips: the cells' check computes
            // each expected cell from the slot, which still names the
            // body whatever its `lean` says, so the cell agrees with its
            // entry; and `value` is a method, which no machine entry row
            // names. Their messages lack "a twin's start", so a breach
            // reported on either path fails the test loudly.
            mutator.jit.bodies[index].lean = Some(lean);
            mutator.verify_code_zone_holders();
        });
    }
}
