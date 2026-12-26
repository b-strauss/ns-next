//! A full collection's reclamation of the ids nothing names any more
//! (`Mutator::reclaim_ids`; `docs/design/object-model.md`, "An application
//! has two ids").

use std::collections::HashSet;
use std::rc::{Rc, Weak};

use super::{FeedbackBase, Mutator};
use crate::hash::{IdentityBuildHasher, IdentityMap};
use crate::heap::reclaim::{
    BitSet, FreedIds, GatheredIds, InsideCounts, StackRoots, mixin_row_number,
};
use crate::heap::{ApplicationIndex, MixinId};
use crate::mixin::{DispatchId, Mixin};

impl Mutator<'_> {
    /// Frees every application nothing names any more, with its index and
    /// its guard id, and vacates exactly the cache entries that named one,
    /// so that the next application minted at a freed index or with a
    /// freed guard is never mistaken for the dead one; then every mixin id
    /// and code id nothing names any more, and the cache range of every
    /// family nothing runs any more. Runs in a full
    /// collection between marking and compaction (`World::collect`):
    /// `gathered` is what the marked objects name, and nothing here moves
    /// or allocates an object; `carried_budgets` is what the collection
    /// carries of each body's optimization budget across the ids it frees
    /// (`jit::budgets_before_collection`), which a dropped request's
    /// re-arming updates (`jit::forget_freed_copies`).
    ///
    /// The steps run in order, each releasing the `Rc`s the next one
    /// counts: the applications, the caches that hold them, the mixins
    /// the applications applied, the code ids, and the feedback ranges,
    /// whose starts it answers, ascending.
    pub(crate) fn reclaim_ids(
        &mut self,
        mut gathered: GatheredIds,
        carried_budgets: &mut IdentityMap<usize, i64>,
    ) -> Vec<FeedbackBase> {
        let ReclaimBuffers {
            mut live,
            mut work,
            mut stack,
            mut recorded,
            mut reified,
            mut held,
        } = std::mem::take(&mut self.reclaim_buffers);
        self.heap.stack_roots_into(&mut stack);
        // A running activation names its body by id, beside the marked
        // closures and frames: step 3 asks which bodies run, step 4 frees
        // the rest.
        gathered.running_codes(&stack.codes);
        // And a live copy of optimized code names every body it inlined,
        // which no activation may run (`jit::inlined_code_ids`).
        gathered.running_codes(&crate::jit::inlined_code_ids(self));
        // And machine code that was unlinked names its own body, in which a
        // frame may still stand (`jit::unlinked_code_ids`).
        gathered.running_codes(&crate::jit::unlinked_code_ids(self));
        // And a breakpoint's patched body, which the table holds by the
        // body itself: its id stays the one it was patched under, which
        // machine code and the optimized copies that inlined it know it
        // by, for as long as the patch stands.
        gathered.running_codes(&self.breakpoints.patched_code_ids(self));
        // Step 1: applications. Live: what a marked class object names,
        // what an activation was entered at, the application whose guard
        // an activation recorded -- a receiver forwarded under it must
        // never meet the guard reused -- and, transitively, superclass
        // links and successors; then what a live customized copy relied
        // on, once its key lives without it, and what an unlinked one did.
        let rows = self.heap.application_rows();
        // The buffers of the last collection, emptied when it ended: a
        // collection at every safepoint, as the collect stress mode makes,
        // would otherwise allocate them afresh each time.
        live.clear();
        live.resize(rows, false);
        work.clear();
        work.extend(
            (0..rows)
                .filter(|row| gathered.applications.contains(row_number(*row)))
                .map(application_index),
        );
        work.extend(
            stack
                .entered_levels
                .iter()
                .copied()
                .filter(|level| *level != ApplicationIndex::UNREGISTERED),
        );
        recorded.clear();
        recorded.extend(
            stack
                .recorded_guards
                .iter()
                .copied()
                .filter(|guard| *guard != DispatchId::NONE),
        );
        // The application a recorded guard names, through the table from
        // dispatch id to application, which holds exactly the live ones'.
        work.extend(
            recorded
                .iter()
                .filter_map(|guard| self.heap.application_of_dispatch_id(*guard)),
        );
        // None unless an install replaced an application: no lookup per row.
        let has_successors = self.heap.has_successors();
        // And, once a live copy's key lives without it -- through what the
        // heap names or what another such copy relied on -- every
        // application the copy relied on, until no further key comes
        // alive (`jit::copied_applications`).
        let mut copies = crate::jit::copied_applications(self);
        loop {
            while let Some(index) = work.pop() {
                let Some(flag) = live.get_mut(index.index()) else {
                    continue;
                };
                if std::mem::replace(flag, true) {
                    continue;
                }
                if let Some(application) = self.heap.application_ref(index)
                    && let Some(superclass) = &application.superclass
                {
                    work.push(superclass.index());
                }
                if has_successors && let Some(successor) = self.heap.successor(index) {
                    work.push(successor);
                }
            }
            let heap = &self.heap;
            let lives = |guard: DispatchId| {
                heap.application_of_dispatch_id(guard)
                    .is_some_and(|index| live.get(index.index()).copied().unwrap_or(false))
            };
            copies.retain(|copy| {
                if copy
                    .rooted_by
                    .is_some_and(|key| !(lives(key.receiver) && lives(key.entered)))
                {
                    return true;
                }
                work.extend(
                    copy.relied_on
                        .iter()
                        .filter_map(|guard| heap.application_of_dispatch_id(*guard)),
                );
                false
            });
            if work.is_empty() {
                break;
            }
        }
        if has_successors {
            self.heap
                .retain_successors(|old| live.get(old.index()).copied().unwrap_or(false));
        }
        let mut freed = FreedIds::default();
        let mut dropped = Vec::new();
        // The trace names a copy's key at its flush, after this collection:
        // a freed guard would be no class's by then, or another's minted it.
        let mut freed_names: IdentityMap<DispatchId, String> = IdentityMap::default();
        let naming = self.jit.tracer.is_on();
        for (row, is_live) in live.iter().enumerate() {
            let index = application_index(row);
            if *is_live || self.heap.application_ref(index).is_none() {
                continue;
            }
            let application = self.heap.free_application(index);
            let guard = application.dispatch_ids.instances;
            if naming
                && guard != DispatchId::NONE
                && let Some(name) =
                    crate::debugger::metadata::again::qualified_name(self, &application.mixin)
            {
                freed_names.insert(guard, name);
            }
            if guard != DispatchId::NONE {
                self.dispatch_ids.free(guard);
                freed.guards.insert(guard);
            }
            freed.applications.insert(index);
            dropped.push(application);
        }
        // Step 2: the caches, only when something was freed.
        if !freed.is_empty() {
            self.applications.retain(|(_, superclass), application| {
                !freed.applications.contains(&application.index())
                    && superclass.is_none_or(|superclass| !freed.applications.contains(&superclass))
            });
            self.caches.forget_freed(&freed);
            // The copies keyed on a freed guard go with it, their rows
            // too: the guard is minted again for another application.
            crate::jit::forget_freed_copies(self, &freed, carried_budgets);
        }
        if !freed_names.is_empty() {
            crate::trace_events::name_freed_keys(self, &freed_names);
        }
        // No other holder may outlive the scrub: an index freed while an
        // `Rc` still names it would alias the next application minted
        // there. A dropped application is held once by `dropped` and once
        // by each dropped application whose superclass it is -- a live one
        // never names a dead superclass -- so its count is checked against
        // exactly those links.
        if cfg!(debug_assertions) {
            let mut superclass_links: IdentityMap<ApplicationIndex, usize> = IdentityMap::default();
            for application in &dropped {
                if let Some(superclass) = &application.superclass {
                    *superclass_links.entry(superclass.index()).or_default() += 1;
                }
            }
            for application in &dropped {
                let links = superclass_links
                    .get(&application.index())
                    .copied()
                    .unwrap_or(0);
                assert_eq!(
                    Rc::strong_count(application),
                    1 + links,
                    "internal: a reclaimed application is held outside the tables and caches"
                );
            }
        }
        drop(dropped);
        self.heap.truncate_application_rows();
        self.reclaim_mixins(
            &gathered,
            !freed.applications.is_empty(),
            &mut reified,
            &mut held,
        );
        // Step 4: codes. The marked closures and frames and the running
        // activations, with the live copies of optimized code, are every
        // holder of one.
        self.heap.free_unnamed_codes(&gathered.codes);
        #[cfg(all(ns_jit, debug_assertions))]
        crate::jit::verify_inlined_code_ids(self);
        // Step 5: feedback ranges. Whether or not anything above was freed:
        // a body steps 3 and 4 let go of can end a family on its own.
        let mut live_bases = gathered.feedback_bases;
        live_bases.extend(stack.feedback_bases.iter().map(|base| base.raw()));
        let freed_ranges = self.caches.forget_families(&live_bases);
        // Empty between collections: no id of this one outlives it.
        live.clear();
        work.clear();
        stack.clear();
        recorded.clear();
        reified.clear();
        held.clear();
        self.reclaim_buffers = ReclaimBuffers {
            live,
            work,
            stack,
            recorded,
            reified,
            held,
        };
        freed_ranges
    }

    /// Step 3: frees every module's tree of mixin ids nothing names any
    /// more, then the superseded versions only the table holds and no
    /// closure, frame or activation runs code of. A tree
    /// lives while any of its ids is named by a live application, a marked
    /// class object's applied clause or a reified mixin a program can still
    /// compare, or any of its versions is held outside the tables: a
    /// holder that presents a version again must find it under the id it
    /// had, which is why a tree dies whole -- a live mixin names the ids of
    /// the mixins it is declared in and of those declared in it.
    ///
    /// The trees and each version's holders inside the tables are derived
    /// from the tables and the metaclass memo alone, so they are kept
    /// across collections while neither changes (`MixinReclaimMemo`);
    /// only the counts of the versions' holders are read afresh.
    ///
    /// Nothing is freed, and the trees are not walked, when every witness
    /// of the last walk still stands (`Witnesses`): the tables and the
    /// metaclass memo unchanged since, no application freed by step 1, and
    /// every id the gathered applied clauses, the surviving reified mixins
    /// and the held versions named then named again -- so every tree that
    /// lived then lives by the same id now. `applications_freed` is
    /// whether step 1 freed any.
    fn reclaim_mixins(
        &mut self,
        gathered: &GatheredIds,
        applications_freed: bool,
        reified: &mut BitSet,
        held: &mut BitSet,
    ) {
        let mut memo = self.current_mixin_memo();
        self.heap.reified_mixin_ids(reified);
        self.heap.held_mixin_ids(&memo.counts, held);
        let generation = self.mixin_generations();
        let witnessed = !applications_freed
            && memo.witnesses.as_ref().is_some_and(|witnesses| {
                witnesses.generation == generation
                    && gathered
                        .applied_clauses
                        .contains_all(&witnesses.applied_clauses)
                    && reified.contains_all(&witnesses.reified)
                    && held.contains_all(&witnesses.held)
            });
        if witnessed {
            #[cfg(debug_assertions)]
            {
                memo.skips += 1;
                if checked_at(memo.skips) {
                    let applied = self.heap.applied_mixin_ids();
                    assert!(
                        memo.trees.iter().all(|tree| tree.iter().any(|id| {
                            let row = mixin_row_number(*id);
                            applied.contains(row)
                                || gathered.applied_clauses.contains(row)
                                || reified.contains(row)
                                || held.contains(row)
                        })),
                        "internal: a collection skipped the mixin trees while one of them died"
                    );
                }
            }
            self.drop_superseded_versions(gathered);
            self.mixin_reclaim = memo;
            return;
        }
        let applied = self.heap.applied_mixin_ids();
        let mut freed = BitSet::default();
        let mut any_freed = false;
        for tree in &memo.trees {
            let lives = tree.iter().any(|id| {
                let row = mixin_row_number(*id);
                applied.contains(row)
                    || gathered.applied_clauses.contains(row)
                    || reified.contains(row)
                    || held.contains(row)
            });
            if lives {
                continue;
            }
            for id in tree {
                freed.insert(mixin_row_number(*id));
                // A memo of the tree, keyed by an id about to be minted
                // again for another mixin.
                self.metaclass_mixins.remove(*id);
            }
            any_freed = true;
        }
        if any_freed {
            // A prepared install names mixin ids, which this collection
            // frees and may mint again for other declarations, so its
            // commit prepares afresh. It holds no other id, no application
            // and no handle (`PreparedInstallCache`), so a collection that
            // frees no mixin id keeps it, and the clauses the Installer
            // evaluates after its collections are the ones it commits.
            self.prepared_install = None;
            debug_assert!(
                self.applications
                    .keys()
                    .all(|(mixin, _)| !freed.contains(mixin_row_number(*mixin))),
                "internal: a cached application's mixin is named by the application"
            );
            let dropped = self.heap.free_mixins(&freed);
            // Nothing outside the tables may still hold a dropped version:
            // it would find its id minted again for another mixin.
            let watched: Vec<Weak<Mixin>> = if cfg!(debug_assertions) {
                dropped.iter().map(Rc::downgrade).collect()
            } else {
                Vec::new()
            };
            drop(dropped);
            assert!(
                watched.iter().all(|version| version.upgrade().is_none()),
                "internal: a freed mixin is held outside the tables"
            );
        }
        self.drop_superseded_versions(gathered);
        self.heap.truncate_mixin_rows();
        // Every tree left lived by an id of these sets, at the tables as
        // they are now.
        memo.witnesses = Some(Witnesses {
            generation: self.mixin_generations(),
            applied_clauses: gathered.applied_clauses.clone(),
            reified: std::mem::take(reified),
            held: std::mem::take(held),
        });
        // Kept whatever changed above: its generation says whether the
        // next collection may read it.
        self.mixin_reclaim = memo;
    }

    /// The superseded versions only the table holds and no running body
    /// was compiled in, dropped (`Heap::drop_superseded`) -- before step 4
    /// frees the code ids that say which bodies run. A program that never
    /// installed an edit has no superseded version, and nothing to drop:
    /// the set of running bodies is not built.
    fn drop_superseded_versions(&mut self, gathered: &GatheredIds) {
        if self.heap.has_superseded() {
            let running = self.heap.running_bodies(&gathered.codes);
            self.heap.drop_superseded(&running);
        }
    }

    /// The mixin tables' generation and the metaclass memo's.
    fn mixin_generations(&self) -> (u64, u64) {
        (
            self.heap.mixin_generation(),
            self.metaclass_mixins.generation(),
        )
    }

    /// The memo of the trees and the inside counts, taken out of the
    /// mutator: the one kept, while the tables and the metaclass memo are
    /// at the generations it was derived at, and otherwise derived
    /// afresh. A debug build holds a kept one to the tables' lengths at
    /// every collection, and to a memo derived afresh at its first reuse
    /// and every `MIXIN_MEMO_CHECK_PERIOD`th, so that a change that raised no
    /// generation is found under the collect stress mode.
    fn current_mixin_memo(&mut self) -> MixinReclaimMemo {
        let generation = self.mixin_generations();
        #[cfg_attr(
            not(debug_assertions),
            allow(unused_mut, reason = "only a debug build counts the memo's reuses")
        )]
        let mut memo = std::mem::take(&mut self.mixin_reclaim);
        if memo.generation == Some(generation) {
            #[cfg(debug_assertions)]
            {
                assert_eq!(
                    memo.lengths,
                    self.heap.mixin_table_lengths(),
                    "internal: the mixin tables changed without raising their generation"
                );
                memo.reuses += 1;
                if checked_at(memo.reuses) {
                    let trees = self.heap.module_trees();
                    let counts = self.heap.inside_counts(&trees, &self.metaclass_mixins);
                    assert!(
                        trees == memo.trees && counts == memo.counts,
                        "internal: the mixin tables changed without raising their generation"
                    );
                }
            }
            return memo;
        }
        let trees = self.heap.module_trees();
        let counts = self.heap.inside_counts(&trees, &self.metaclass_mixins);
        MixinReclaimMemo {
            generation: Some(generation),
            trees,
            counts,
            // Recorded at a generation of their own, which they are
            // compared at.
            witnesses: memo.witnesses,
            #[cfg(debug_assertions)]
            lengths: self.heap.mixin_table_lengths(),
            #[cfg(debug_assertions)]
            reuses: 0,
            #[cfg(debug_assertions)]
            skips: memo.skips,
        }
    }
}

/// The work buffers of a full collection's `Mutator::reclaim_ids`: the
/// applications' liveness, the stack's roots and the recorded guards, kept
/// for the next collection so that one at every safepoint allocates none
/// afresh. They hold ids, indices and flags, no handle, and are empty
/// between collections in all but their capacity.
#[derive(Default)]
pub(crate) struct ReclaimBuffers {
    /// Per application row, whether it was found live.
    live: Vec<bool>,
    /// The rows still to be marked live.
    work: Vec<ApplicationIndex>,
    /// What the live activations name (`Heap::stack_roots_into`).
    stack: StackRoots,
    /// The guards the activations recorded.
    recorded: HashSet<DispatchId, IdentityBuildHasher>,
    /// The mixin rows with a surviving reified object, and the rows of
    /// which a version is held outside the tables (`Mutator::reclaim_mixins`);
    /// a walk of the trees moves both into the witnesses, which leaves
    /// these empty.
    reified: BitSet,
    held: BitSet,
}

/// What a full collection's reclamation of mixin ids derives from the
/// mixin tables and the metaclass memo, kept for the next collection:
/// every module's tree (`Heap::module_trees`) and each version's holders
/// inside the tables (`Heap::inside_counts`). Neither changes unless the
/// tables or the metaclass memo do, and every change to either raises its
/// generation (`Tables::mixins_changed`, `MetaclassMixins`), so a
/// collection that finds both at the generations recorded here reads the
/// trees as they are and decides which versions are held by one pass of
/// `Rc::strong_count` against the counts, no hashing. A missed raise
/// would read trees and counts the tables no longer have: a tree could be
/// freed while a version of it is held, and its ids minted again for
/// another mixin -- which a debug build's checks here and the
/// reclamation's own `watched` assertion catch.
#[derive(Default)]
pub(crate) struct MixinReclaimMemo {
    /// The tables' and the metaclass memo's generations it was derived
    /// at; `None` before the first collection.
    generation: Option<(u64, u64)>,
    trees: Vec<Vec<MixinId>>,
    counts: InsideCounts,
    /// What the last walk of the trees found every surviving tree live
    /// by; `None` before the first.
    witnesses: Option<Witnesses>,
    /// The tables' lengths it was derived at (`Heap::mixin_table_lengths`),
    /// which every change between two collections alters.
    #[cfg(debug_assertions)]
    lengths: [usize; 3],
    /// The collections that have read it since it was derived.
    #[cfg(debug_assertions)]
    reuses: u64,
    /// The collections that skipped the walk of the trees.
    #[cfg(debug_assertions)]
    skips: u64,
}

/// What the last full walk of the mixin trees found the surviving trees
/// live by (`Mutator::reclaim_mixins`): the generations of the tables and
/// the metaclass memo after it, and the ids the gathered applied clauses,
/// the surviving reified mixins and the held versions named. The ids live
/// applications named are not kept: only step 1 frees an application, so
/// while it frees none, every id they named they still name.
struct Witnesses {
    generation: (u64, u64),
    applied_clauses: BitSet,
    reified: BitSet,
    held: BitSet,
}

/// How often a debug build derives a kept `MixinReclaimMemo` afresh to
/// compare: every collection would cost what the memo saves, and the
/// collect stress mode's collections at every safepoint make every
/// eighth plenty.
#[cfg(debug_assertions)]
const MIXIN_MEMO_CHECK_PERIOD: u64 = 8;

/// Whether a debug build checks the `count`th reuse or skip of a kept
/// memo: the first, since the reuses count afresh whenever the memo is
/// derived, so a program whose tables change every few collections would
/// otherwise never have a kept memo checked, and every
/// `MIXIN_MEMO_CHECK_PERIOD`th.
#[cfg(debug_assertions)]
fn checked_at(count: u64) -> bool {
    count == 1 || count.is_multiple_of(MIXIN_MEMO_CHECK_PERIOD)
}

/// The row of the application table a `GatheredIds` bit stands for.
fn row_number(row: usize) -> u32 {
    u32::try_from(row).expect("an application row fits a u32")
}

fn application_index(row: usize) -> ApplicationIndex {
    ApplicationIndex::from_index(row).expect("an application row fits a u32")
}

#[cfg(test)]
mod tests {
    #![cfg_attr(
        not(debug_assertions),
        allow(
            dead_code,
            reason = "the helpers are read only by tests gated to debug builds"
        )
    )]

    use crate::heap::MixinId;
    use crate::interpreter::edit::{Edit, MemberEdit};
    use crate::interpreter::{HostResult, HostSignal, Interpreter, Mutator};
    use crate::mixin::Mixin;
    use crate::types::SourceOrigin;
    use crate::{Lowering, Root, Symbol};
    use indoc::indoc;
    use std::path::PathBuf;
    use std::rc::Rc;

    fn load_into(interpreter: &mut Interpreter, source: &str) -> Root {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        interpreter.load_module(&resolved)
    }

    fn load(source: &str) -> (Interpreter, Root) {
        load_with(Lowering::Optimized, source)
    }

    fn load_with(lowering: Lowering, source: &str) -> (Interpreter, Root) {
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        // What a collection reclaims is what these pin: the breakpoint
        // stress mode's patches keep every body they patched, and its code
        // id, for as long as the mode is on.
        #[cfg(debug_assertions)]
        interpreter.set_stress_breakpoints(false);
        // The step stress mode is off for the same reason: a step's one-shot
        // breakpoints keep the bodies they patch, and their code ids, while the
        // step lasts.
        #[cfg(debug_assertions)]
        interpreter.set_stress_step(false);
        let class = load_into(&mut interpreter, source);
        (interpreter, class)
    }

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    fn send(interpreter: &mut Interpreter, receiver: &Root, selector: &str) -> Root {
        expect_ok(
            interpreter.send(receiver, Symbol::intern(selector), &[]),
            selector,
        )
    }

    fn send_with(
        interpreter: &mut Interpreter,
        receiver: &Root,
        selector: &str,
        arguments: &[Root],
    ) -> Root {
        expect_ok(
            interpreter.send(receiver, Symbol::intern(selector), arguments),
            selector,
        )
    }

    fn integer(interpreter: &mut Interpreter, root: &Root) -> Option<i64> {
        interpreter.enter(|mutator| mutator.fetch(root).as_small_integer())
    }

    /// The application rows and the guard ids' high water.
    fn id_counts(interpreter: &mut Interpreter) -> (usize, u32) {
        interpreter.enter(|mutator| {
            (
                mutator.heap.application_rows(),
                mutator.dispatch_ids.high_water(),
            )
        })
    }

    /// `run:` builds a chain of a hundred classes over `start`, each
    /// round's `Local` over the previous round's, and keeps none of it.
    /// Two runs over the same start would share every application through
    /// the application cache, so the test starts each run from a class of
    /// its own: only the second run's chain is new, and it must take the
    /// rows and guards the first one left.
    const CHURN: &str = indoc! {"
        Newspeak3
        'Test'
        class Churn = (
        ) (
          public class First = (
          ) (
          )
          public class Second = (
          ) (
          )
          class Holder base: superclass = (
            | public base = superclass. |
          ) (
            public class Local = base (
            ) (
            )
          )
          public run: start = (
            | current |
            current:: start.
            1 to: 100 do: [:each | current:: (Holder base: current) Local].
            ^current new
          )
        )
    "};

    /// A chain of a hundred applications, each over the previous round's
    /// class, built and dropped twice: the second chain takes the rows and
    /// the guards the collection after the first freed, so neither count
    /// grows.
    #[cfg(debug_assertions)]
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    #[test]
    fn dead_applications_are_reclaimed_and_their_guards_minted_again() {
        let (mut interpreter, churn) = load(CHURN);
        let instance = expect_ok(interpreter.instantiate(&churn, &[]), "a Churn");
        let first = send(&mut interpreter, &instance, "First");
        let second = send(&mut interpreter, &instance, "Second");
        drop(send_with(&mut interpreter, &instance, "run:", &[first]));
        interpreter.collect_now();
        let counts = id_counts(&mut interpreter);
        drop(send_with(&mut interpreter, &instance, "run:", &[second]));
        interpreter.collect_now();
        assert_eq!(id_counts(&mut interpreter), counts);
        interpreter.enter(|mutator| {
            assert_eq!(mutator.heap.verify_application_ids(), Ok(()));
        });
        // Between runs no activation is live, so the stack roots nothing.
        interpreter.enter(|mutator| {
            let stack = mutator.heap.stack_roots();
            assert!(stack.entered_levels.is_empty());
            assert!(stack.recorded_guards.is_empty());
            assert!(stack.feedback_bases.is_empty());
            assert!(stack.codes.is_empty());
        });
    }

    const SUPERSEDED: &str = indoc! {"
        Newspeak3
        'Test'
        class Superseded = (
        ) (
          class Base = (
            | public zero = 10. |
          ) (
          )
          class Subject before: install after: collect = Base (
            |
              public first = install value.
              public second = 2.
              public third = collect value.
              public fourth = 4.
            |
          ) (
          )
          public run: platform = (
            | builder instance |
            builder:: (platform mirrors ClassMirror reflecting: Subject) mixin declaration
                asBuilder.
            builder instanceSide methods addFromSource: 'public added = (^3)'.
            instance:: Subject
                before: [
                  builder install.
                  1
                ]
                after: [
                  platform kernel garbageCollect.
                  3
                ].
            ^instance zero + instance first + instance second + instance third
              + instance fourth + instance added
          )
        )
    "};

    /// The application id table machine code reads
    /// (`heap/application_ids.rs`) follows the application table through
    /// registration, a collection's freeing of a hundred dead rows, the
    /// trailing ones given back, and their minting again.
    // `collect_now` is a debug build's.
    #[cfg(debug_assertions)]
    // spec: vm.machine.application-id-table
    #[test]
    fn the_application_id_table_follows_the_application_table() {
        let (mut interpreter, churn) = load(CHURN);
        let verify = |interpreter: &mut Interpreter| {
            interpreter.enter(|mutator| {
                assert_eq!(mutator.heap.verify_application_ids(), Ok(()));
            });
        };
        verify(&mut interpreter);
        let instance = expect_ok(interpreter.instantiate(&churn, &[]), "a Churn");
        let first = send(&mut interpreter, &instance, "First");
        let second = send(&mut interpreter, &instance, "Second");
        drop(send_with(&mut interpreter, &instance, "run:", &[first]));
        verify(&mut interpreter);
        interpreter.collect_now();
        verify(&mut interpreter);
        drop(send_with(&mut interpreter, &instance, "run:", &[second]));
        verify(&mut interpreter);
        interpreter.collect_now();
        verify(&mut interpreter);
    }

    /// An initializer whose class an install re-applied, keeping its
    /// slots, runs on at the level it was entered at across a later full
    /// collection: the superseded application stays, so the slots after
    /// the collection are written where the code expects them. `second`,
    /// written between the install and the collection, passes the slot
    /// check's cold path and records the receiver's new guard, so that only
    /// the activation's entered level keeps the old application live; and
    /// `Base`'s slot puts `Subject`'s at base 1, so that a slot base read
    /// off a freed row would write `third` over `zero`.
    #[test]
    fn an_activation_at_a_superseded_level_runs_on_across_a_collection() {
        let (mut interpreter, class) = load(SUPERSEDED);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "a Superseded");
        let platform = interpreter.platform();
        let collections = interpreter.collector_statistics().collections;
        let answer = send_with(&mut interpreter, &instance, "run:", &[platform]);
        assert!(interpreter.collector_statistics().collections > collections);
        assert_eq!(integer(&mut interpreter, &answer), Some(23));
    }

    /// `A` is made through a fresh `Maker` each time, so that once the
    /// instances are dropped nothing holds `A`'s class object: the `Guards`
    /// instance caches `Maker`, never an `A`. `drive` leaves `probe:`
    /// monomorphic on `A`, `poly:` polymorphic on `A`, `B` and `D`, and
    /// `mega:` megamorphic, so that the global cache holds `A`'s entry.
    /// `drive` answers `a` so that `A` lives until it returns: a collection
    /// inside it would free the guard, and a later class of it mint it.
    const GUARDS: &str = indoc! {"
        Newspeak3
        'Test'
        class Guards = (
        ) (
          class Maker = (
          ) (
            public class A = (
            ) (
              public value = (
                ^1
              )
            )
          )
          public class B = (
          ) (
            public value = (
              ^2
            )
          )
          public class C = (
          ) (
            public value = (
              ^3
            )
          )
          public class D = (
          ) (
            public value = (
              ^4
            )
          )
          public class E = (
          ) (
            public value = (
              ^5
            )
          )
          public class F = (
          ) (
            public value = (
              ^6
            )
          )
          public newA = (
            ^Maker new A new
          )
          public probe: object = (
            ^object value
          )
          public poly: object = (
            ^object value
          )
          public mega: object = (
            ^object value
          )
          public drive = (
            | a |
            a:: newA.
            1 to: 3 do: [:each | probe: a].
            poly: a.
            poly: B new.
            poly: D new.
            mega: a.
            mega: B new.
            mega: D new.
            mega: E new.
            mega: F new.
            ^a
          )
        )
    "};

    /// The mixin the class object `class` applies.
    fn mixin_of(mutator: &Mutator<'_>, class: &Root) -> Rc<Mixin> {
        let class = mutator.fetch(class).as_object().expect("a class object");
        mutator
            .heap()
            .class_application(class)
            .expect("a class object")
            .mixin
            .clone()
    }

    /// The id of the mixin the class object `class` applies.
    fn id_of(interpreter: &mut Interpreter, class: &Root) -> MixinId {
        interpreter.enter(|mutator| {
            let mixin = mixin_of(mutator, class);
            mutator.heap.mixin_id(&mixin)
        })
    }

    fn install(interpreter: &mut Interpreter, id: MixinId, edit: &Edit) {
        if let Err(diagnostic) = interpreter.enter(|mutator| mutator.install_one(id, edit)) {
            panic!("the install was refused: {diagnostic}");
        }
    }

    fn add_method(text: &str) -> Edit {
        Edit {
            header: None,
            instance_side: vec![MemberEdit::AddMethod(text.to_string())],
            class_side: Vec::new(),
            new_name: None,
        }
    }

    /// The mixin rows, the superseded versions and the code rows.
    fn table_counts(interpreter: &mut Interpreter) -> (usize, usize, usize) {
        interpreter.enter(|mutator| {
            (
                mutator.heap.mixin_rows(),
                mutator.heap.superseded_count(),
                mutator.heap.code_rows(),
            )
        })
    }

    const MAKER: &str = indoc! {"
        Newspeak3
        'Test'
        class Maker = (
        ) (
          public class Made = (
            | public tag = 7. |
          ) (
          )
          public make = (
            | sum ::= 0. |
            1 to: 10 do: [:index | sum:: sum + Made new tag].
            ^sum
          )
        )
    "};

    /// A body an initializer cell entered dies once an install replaced
    /// its class and a full collection ran: the cell's record, vacated by
    /// the install, holds it no longer, so that its family, its range and
    /// its machine code are freed with it (`drop_initializer_record`).
    #[cfg(debug_assertions)]
    // spec: vm.dispatch.invalidation-after-change
    #[test]
    fn a_body_an_initializer_cell_entered_dies_after_its_class_is_replaced() {
        let (mut interpreter, maker) = load(MAKER);
        let instance = expect_ok(interpreter.instantiate(&maker, &[]), "a Maker");
        let made = send(&mut interpreter, &instance, "Made");
        let answer = send(&mut interpreter, &instance, "make");
        assert_eq!(integer(&mut interpreter, &answer), Some(70));
        let (id, entered) = interpreter.enter(|mutator| {
            let mixin = mixin_of(mutator, &made);
            let code = mixin
                .initializer_code
                .as_ref()
                .expect("Made's initializer runs its slot's");
            // A stress mode may vacate the cell at any safepoint since.
            let stressed = std::env::vars_os().any(|(name, value)| {
                name.to_string_lossy().starts_with("NS_NEXT_STRESS_")
                    && !value.is_empty()
                    && value != "0"
            });
            assert!(stressed || mutator.caches.initializer_records_holding(code) == 1);
            (mutator.heap.mixin_id(&mixin), Rc::downgrade(code))
        });
        install(&mut interpreter, id, &add_method("public added = ( ^3 )"));
        interpreter.enter(|mutator| {
            let code = entered
                .upgrade()
                .expect("the activations' code is held until collected");
            assert_eq!(mutator.caches.initializer_records_holding(&code), 0);
        });
        drop(answer);
        interpreter.collect_now();
        assert!(
            entered.upgrade().is_none(),
            "the replaced initializer outlived its class"
        );
        let answer = send(&mut interpreter, &instance, "make");
        assert_eq!(integer(&mut interpreter, &answer), Some(70));
    }

    /// A class whose method an install added is instantiated as before it:
    /// the commit re-applied every class object of the class alike, so
    /// that its applications are judged `Regular` again, and the cell
    /// filled afresh records one compare, no level read again
    /// (`Heap::rejudge_changed_applications`).
    #[cfg(debug_assertions)]
    // spec: vm.dispatch.cache-records-lookup
    #[test]
    fn a_method_added_by_an_install_leaves_the_class_regular() {
        let (mut interpreter, maker) = load(MAKER);
        let instance = expect_ok(interpreter.instantiate(&maker, &[]), "a Maker");
        let made = send(&mut interpreter, &instance, "Made");
        drop(send(&mut interpreter, &instance, "make"));
        let id = id_of(&mut interpreter, &made);
        install(&mut interpreter, id, &add_method("public added = ( ^3 )"));
        let answer = send(&mut interpreter, &instance, "make");
        assert_eq!(integer(&mut interpreter, &answer), Some(70));
        interpreter.enter(|mutator| {
            let class = mutator.fetch(&made).as_object().expect("a class object");
            let application = mutator
                .heap
                .class_application(class)
                .expect("Made has an application");
            assert!(application.regularity.is_regular());
            assert_eq!(mutator.caches.initializer_records_walking(), 0);
        });
    }

    const OUTER: &str = indoc! {"
        Newspeak3
        'Test'
        class Outer = (
          | public kept ::= nil. |
        ) (
          public class Inner = (
          ) (
            public answer = (
              ^1
            )
          )
          public make = (
            ^[ 7 ]
          )
        )
    "};

    /// A module nothing names any more gives back every row of its tree --
    /// the root, the nested class and the class sides their metaclasses
    /// registered: every row of the tree is free after the collection.
    #[cfg(debug_assertions)]
    #[test]
    fn a_dead_module_tree_is_reclaimed() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let inner_class = send(&mut interpreter, &instance, "Inner");
        let inner = send(&mut interpreter, &inner_class, "new");
        drop(send(&mut interpreter, &inner, "answer"));
        // Numbers, which hold nothing.
        let outer_id = id_of(&mut interpreter, &outer);
        let inner_id = id_of(&mut interpreter, &inner_class);
        let tree = interpreter.enter(|mutator| {
            mutator
                .heap
                .module_trees()
                .into_iter()
                .find(|tree| tree.contains(&outer_id))
                .expect("the module has a tree")
        });
        assert!(tree.contains(&inner_id));
        // The two class sides besides the two instance sides.
        assert!(tree.len() >= 4, "the tree holds the class sides too");
        drop((outer, instance, inner_class, inner));
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for id in &tree {
                assert!(
                    mutator.heap.mixin(*id).is_none(),
                    "a row of the tree is free"
                );
            }
        });
    }

    /// A module of one class whose `count` loops long enough to be
    /// optimized: the copy keyed on `Hot`'s application, whose code lives
    /// in the module's own tree.
    #[cfg(all(ns_jit, debug_assertions))]
    const HOT: &str = indoc! {"
        Newspeak3
        'Test'
        class Hot = (
        ) (
          public count = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 2000] whileTrue: [
              sum:: sum + index.
              index:: index + 1.
            ].
            ^sum
          )
        )
    "};

    /// A module nothing names any more is reclaimed whole although a live
    /// optimized copy of its own code is keyed on its class's application:
    /// the copy roots what it relied on only once its key lives without it
    /// (`jit::copied_applications`), and its entered application holds the
    /// mixin whose tree holds the copy's body, so a copy rooting its own
    /// key would keep the module until a compaction of the zone freed it.
    /// Each round loads the module afresh, optimizes `count` and drops
    /// everything; every row of each round's tree is free after its
    /// collection.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    #[test]
    fn a_dead_module_with_optimized_code_is_reclaimed() {
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.set_stress_breakpoints(false);
        interpreter.set_stress_step(false);
        interpreter.set_jit_enabled(true);
        interpreter.set_optimize_stress(true);
        for _ in 0..3 {
            let hot = load_into(&mut interpreter, HOT);
            let instance = expect_ok(interpreter.instantiate(&hot, &[]), "a Hot");
            let optimized_before = interpreter.jit_statistics().optimized_bodies;
            for _ in 0..5 {
                let answer = send(&mut interpreter, &instance, "count");
                assert_eq!(integer(&mut interpreter, &answer), Some(1999 * 1000));
            }
            assert!(
                interpreter.jit_statistics().optimized_bodies > optimized_before,
                "count was optimized"
            );
            let hot_id = id_of(&mut interpreter, &hot);
            let tree = interpreter.enter(|mutator| {
                mutator
                    .heap
                    .module_trees()
                    .into_iter()
                    .find(|tree| tree.contains(&hot_id))
                    .expect("the module has a tree")
            });
            drop((hot, instance));
            interpreter.collect_now();
            interpreter.enter(|mutator| {
                for id in &tree {
                    assert!(
                        mutator.heap.mixin(*id).is_none(),
                        "a row of the dead module's tree is free"
                    );
                }
            });
        }
    }

    /// A host's `Rc` of a module's mixin keeps the whole tree's ids: the
    /// mixin answers its id after a collection nothing else survives, and
    /// its nested declaration the same one as before.
    #[cfg(debug_assertions)]
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    #[test]
    fn a_host_held_mixin_keeps_its_id() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        drop(send(&mut interpreter, &instance, "Inner"));
        let (held, id, nested) = interpreter.enter(|mutator| {
            let held = mixin_of(mutator, &outer);
            let id = mutator.heap.mixin_id(&held);
            let nested = mutator.heap.nested_of(id).to_vec();
            (held, id, nested)
        });
        assert_eq!(nested.len(), 1);
        drop((outer, instance));
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            assert_eq!(mutator.heap.known_mixin_id(&held), Some(id));
            assert_eq!(mutator.heap.nested_of(id), nested.as_slice());
            let inner = mutator.heap.mixin(nested[0]).expect("Inner keeps its row");
            assert_eq!(inner.name.as_str(), "Inner");
        });
    }

    fn remove_class(name: &str) -> Edit {
        Edit {
            header: None,
            instance_side: vec![MemberEdit::RemoveClass(name.to_string())],
            class_side: Vec::new(),
            new_name: None,
        }
    }

    /// The rows of the tree of `Inner`'s and its class side's ids, as an
    /// `Inner` instance's class's metaclass registered them.
    fn inner_rows(interpreter: &mut Interpreter, inner_id: MixinId) -> Vec<MixinId> {
        interpreter.enter(|mutator| {
            mutator
                .heap
                .module_trees()
                .into_iter()
                .find(|tree| tree.contains(&inner_id))
                .expect("Inner has a tree")
        })
    }

    /// A removed class nothing names any more is freed on its own, its
    /// class side with it, while the module it was declared in lives on
    /// with every row it still declares.
    #[cfg(debug_assertions)]
    // spec: vm.heap.obsolete-mixin-out-of-tree
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    #[test]
    fn an_unreachable_obsolete_class_is_reclaimed() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let inner_class = send(&mut interpreter, &instance, "Inner");
        let inner = send(&mut interpreter, &inner_class, "new");
        drop(send(&mut interpreter, &inner, "answer"));
        let outer_id = id_of(&mut interpreter, &outer);
        let inner_id = id_of(&mut interpreter, &inner_class);
        install(&mut interpreter, outer_id, &remove_class("Inner"));
        let obsolete = inner_rows(&mut interpreter, inner_id);
        assert_eq!(obsolete[0], inner_id);
        assert!(obsolete.len() >= 2, "the tree holds Inner's class side");
        let module = interpreter.enter(|mutator| {
            mutator
                .heap
                .module_trees()
                .into_iter()
                .find(|tree| tree.contains(&outer_id))
                .expect("the module has a tree")
        });
        assert!(module.iter().all(|id| !obsolete.contains(id)));
        drop((inner_class, inner));
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for id in &obsolete {
                assert!(
                    mutator.heap.mixin(*id).is_none(),
                    "an obsolete row is freed"
                );
            }
            for id in &module {
                assert!(
                    mutator.heap.mixin(*id).is_some(),
                    "a row of the module stays"
                );
            }
        });
        let answer = send(&mut interpreter, &instance, "make");
        let seven = send(&mut interpreter, &answer, "value");
        assert_eq!(integer(&mut interpreter, &seven), Some(7));
    }

    /// A removed class an instance still reaches keeps its rows across a
    /// collection, and the instance answers its last version's method.
    #[cfg(debug_assertions)]
    // spec: vm.heap.obsolete-mixin-out-of-tree
    #[test]
    fn a_reachable_obsolete_class_survives_a_collection() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let inner_class = send(&mut interpreter, &instance, "Inner");
        let inner = send(&mut interpreter, &inner_class, "new");
        let outer_id = id_of(&mut interpreter, &outer);
        let inner_id = id_of(&mut interpreter, &inner_class);
        install(&mut interpreter, outer_id, &remove_class("Inner"));
        let obsolete = inner_rows(&mut interpreter, inner_id);
        drop((outer, instance, inner_class));
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            assert!(mutator.heap.is_obsolete(inner_id));
            assert!(
                mutator.heap.mixin(inner_id).is_some(),
                "Inner keeps its row"
            );
        });
        assert_eq!(inner_rows(&mut interpreter, inner_id)[0], obsolete[0]);
        let answer = send(&mut interpreter, &inner, "answer");
        assert_eq!(integer(&mut interpreter, &answer), Some(1));
    }

    /// A subclass in another module of a removed class keeps it alive
    /// across collections: the obsolete rows stay, and the subclass's
    /// instance runs on, inheriting the removed class's last version.
    #[cfg(debug_assertions)]
    // spec: vm.heap.obsolete-mixin-out-of-tree
    #[test]
    fn a_subclass_in_another_module_keeps_an_obsolete_class() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let inner_class = send(&mut interpreter, &instance, "Inner");
        let source = indoc! {"
            class Other usingInner: innerClass = Object new (
              | public inner = innerClass. |
            ) (
              public class Sub = inner () (
                public answer = (
                  ^super answer + 1
                )
              )
            )
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            SourceOrigin::File(PathBuf::from("other.ns")),
        )
        .expect("resolve");
        let other = interpreter.load_module(&resolved);
        let other_instance = expect_ok(
            interpreter.instantiate(&other, std::slice::from_ref(&inner_class)),
            "an Other",
        );
        let sub_class = send(&mut interpreter, &other_instance, "Sub");
        let sub = send(&mut interpreter, &sub_class, "new");
        let outer_id = id_of(&mut interpreter, &outer);
        let inner_id = id_of(&mut interpreter, &inner_class);
        install(&mut interpreter, outer_id, &remove_class("Inner"));
        let obsolete = inner_rows(&mut interpreter, inner_id);
        drop((
            outer,
            instance,
            inner_class,
            other,
            other_instance,
            sub_class,
        ));
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for id in &obsolete {
                assert!(mutator.heap.mixin(*id).is_some(), "an obsolete row stays");
            }
            assert!(mutator.heap.is_obsolete(inner_id));
        });
        let answer = send(&mut interpreter, &sub, "answer");
        assert_eq!(integer(&mut interpreter, &answer), Some(2));
    }

    /// A removed class held while nothing names its former module outlives
    /// that module: the module's rows are freed, and the obsolete root
    /// forgets the freed row it was declared in and stays obsolete.
    #[cfg(debug_assertions)]
    // spec: vm.heap.obsolete-mixin-out-of-tree
    #[test]
    fn an_obsolete_class_outlives_its_module() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let inner_class = send(&mut interpreter, &instance, "Inner");
        let outer_id = id_of(&mut interpreter, &outer);
        let inner_id = id_of(&mut interpreter, &inner_class);
        install(&mut interpreter, outer_id, &remove_class("Inner"));
        let module = interpreter.enter(|mutator| {
            mutator
                .heap
                .module_trees()
                .into_iter()
                .find(|tree| tree.contains(&outer_id))
                .expect("the module has a tree")
        });
        let held = interpreter.enter(|mutator| mixin_of(mutator, &inner_class));
        drop((outer, instance, inner_class));
        interpreter.collect_now();
        interpreter.collect_now();
        interpreter.enter(|mutator| {
            for id in &module {
                assert!(
                    mutator.heap.mixin(*id).is_none(),
                    "a row of the module is freed"
                );
            }
            assert_eq!(mutator.heap.known_mixin_id(&held), Some(inner_id));
            assert_eq!(mutator.heap.enclosing_mixin_id(inner_id), None);
            assert!(mutator.heap.is_obsolete(inner_id));
            assert!(
                mutator
                    .heap
                    .module_trees()
                    .iter()
                    .any(|tree| tree[0] == inner_id)
            );
        });
    }

    /// Three edits of `Outer` leave three superseded versions of it, and of
    /// `Inner`, which the install replaced with it; once no activation,
    /// closure or class object holds one, a collection drops them all.
    #[cfg(debug_assertions)]
    #[test]
    fn superseded_versions_nothing_holds_are_dropped() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let id = id_of(&mut interpreter, &outer);
        for answer in 1..=3 {
            install(
                &mut interpreter,
                id,
                &add_method(&format!("public answer = ( ^{answer} )")),
            );
            let result = send(&mut interpreter, &instance, "answer");
            assert_eq!(integer(&mut interpreter, &result), Some(answer));
        }
        assert!(table_counts(&mut interpreter).1 >= 3);
        interpreter.collect_now();
        assert_eq!(table_counts(&mut interpreter).1, 0);
        let result = send(&mut interpreter, &instance, "answer");
        assert_eq!(integer(&mut interpreter, &result), Some(3));
    }

    /// A closure made by a version three edits superseded still runs after
    /// a collection: its body lives on with the closure, though no
    /// superseded version is kept for it.
    #[cfg(debug_assertions)]
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    #[test]
    fn a_closure_of_a_superseded_version_runs_after_a_collection() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let block = send(&mut interpreter, &instance, "make");
        drop(send_with(&mut interpreter, &instance, "kept:", &[block]));
        let id = id_of(&mut interpreter, &outer);
        for answer in 8..=10 {
            install(
                &mut interpreter,
                id,
                &add_method(&format!("public make = ( ^[ {answer} ] )")),
            );
        }
        interpreter.collect_now();
        assert!(table_counts(&mut interpreter).1 <= 1);
        let kept = send(&mut interpreter, &instance, "kept");
        let answer = send(&mut interpreter, &kept, "value");
        assert_eq!(integer(&mut interpreter, &answer), Some(7));
        let fresh = send(&mut interpreter, &instance, "make");
        let answer = send(&mut interpreter, &fresh, "value");
        assert_eq!(integer(&mut interpreter, &answer), Some(10));
    }

    /// A hundred closures, each of a body of its own -- the method is
    /// edited every round -- and each dropped: the collection frees the
    /// code ids nothing names, so the code table ends no larger than after
    /// the first round.
    #[cfg(debug_assertions)]
    #[test]
    fn codes_nothing_names_are_freed() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let id = id_of(&mut interpreter, &outer);
        let mut after_first_round = None;
        for round in 1..=100 {
            install(
                &mut interpreter,
                id,
                &add_method(&format!("public make = ( ^[ {round} ] )")),
            );
            let block = send(&mut interpreter, &instance, "make");
            let answer = send(&mut interpreter, &block, "value");
            assert_eq!(integer(&mut interpreter, &answer), Some(round));
            drop((block, answer));
            if round == 1 {
                interpreter.collect_now();
                after_first_round = Some(table_counts(&mut interpreter).2);
            }
        }
        interpreter.collect_now();
        let after_first_round = after_first_round.expect("the first round ran");
        assert!(table_counts(&mut interpreter).2 <= after_first_round);
    }

    /// Each round edits `count` anew, runs the new body compiled -- the
    /// stress setting compiles it at its first entry -- and collects, which
    /// lets the old body die and frees its code id for a later body. The
    /// zone keeps no body alive and records no id a collection can free:
    /// every installed body's return address answers that body, under the
    /// id the heap has for it now, or nothing once it died -- never another
    /// body, though ids are minted again.
    #[cfg(all(ns_jit, debug_assertions))]
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    // spec: vm.machine.code-ids-kept-with-code
    // spec: vm.machine.frame-names-body-by-code
    #[test]
    fn a_return_address_never_names_a_body_that_took_a_freed_id() {
        let (mut interpreter, outer) = load(OUTER);
        interpreter.set_jit_enabled(true);
        interpreter.set_jit_stress(true);
        // The ids minted again are what this pins; the collect stress
        // mode's slide at every collection with a range free would free
        // the code of every body whose family moved, so that no live body
        // would be left to name one. Its collections stay.
        interpreter.world.set_eager_slides(false);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let id = id_of(&mut interpreter, &outer);
        // Every body each id was answered for, by its allocation.
        let mut bodies_by_id: std::collections::HashMap<crate::heap::CodeId, Vec<usize>> =
            std::collections::HashMap::new();
        let mut died = 0;
        for round in 1..=20 {
            install(
                &mut interpreter,
                id,
                &add_method(&format!(
                    "public count = ( | sum ::= 0. index ::= 0. | [index < {round}] whileTrue: [ sum:: sum + index. index:: index + 1 ]. ^sum + {round} )"
                )),
            );
            let answer = send(&mut interpreter, &instance, "count");
            assert_eq!(
                integer(&mut interpreter, &answer),
                Some(round * (round - 1) / 2 + round)
            );
            drop(answer);
            interpreter.collect_now();
            interpreter.enter(|mutator| {
                for (return_address, body, free) in mutator.jit.installed_bodies_for_test() {
                    let answered = mutator.jit.body_at(return_address, &mut mutator.heap);
                    match (body, answered) {
                        (Some(body), Some((code_id, _))) => {
                            let named = mutator.heap.code(code_id).expect("a live row");
                            assert!(Rc::ptr_eq(&named, &body), "its own body, no other");
                            let allocation = Rc::as_ptr(&body) as usize;
                            let seen = bodies_by_id.entry(code_id).or_default();
                            if !seen.contains(&allocation) {
                                seen.push(allocation);
                            }
                        }
                        (None, None) => died += 1,
                        // A slide of the site ranges frees the code of a
                        // live body whose base moved, and its returns.
                        (Some(_), None) if free => {}
                        (Some(_), None) => panic!("a live body's return address answers nothing"),
                        (None, Some(_)) => panic!("a dead body's return address answers a body"),
                    }
                }
            });
        }
        // The zone stress mode's compactions free a dead body's code, which
        // no installed body then names.
        assert!(
            died > 0 || crate::jit::stress_zone_from_env(),
            "edited-away bodies die with their mixin"
        );
        assert!(
            bodies_by_id.values().any(|bodies| bodies.len() > 1),
            "some id was minted again for another body"
        );
    }

    /// Every table a hundred edit-install-call-collect rounds could grow.
    #[derive(Debug, PartialEq, Eq)]
    struct TableSizes {
        mixin_rows: usize,
        superseded: usize,
        application_rows: usize,
        successors: usize,
        code_rows: usize,
        cached_applications: usize,
        metaclass_mixins: usize,
        cache_sites: usize,
        guard_high_water: u32,
    }

    fn table_sizes(interpreter: &mut Interpreter) -> TableSizes {
        interpreter.enter(|mutator| TableSizes {
            mixin_rows: mutator.heap.mixin_rows(),
            superseded: mutator.heap.superseded_count(),
            application_rows: mutator.heap.application_rows(),
            successors: mutator.heap.successor_count(),
            code_rows: mutator.heap.code_rows(),
            cached_applications: mutator.applications.len(),
            metaclass_mixins: mutator.metaclass_mixins.len(),
            cache_sites: mutator.caches.table_len(),
            guard_high_water: mutator.dispatch_ids.high_water(),
        })
    }

    impl TableSizes {
        /// Each table's larger size of the two.
        fn larger(&self, other: &TableSizes) -> TableSizes {
            TableSizes {
                mixin_rows: self.mixin_rows.max(other.mixin_rows),
                superseded: self.superseded.max(other.superseded),
                application_rows: self.application_rows.max(other.application_rows),
                successors: self.successors.max(other.successors),
                code_rows: self.code_rows.max(other.code_rows),
                cached_applications: self.cached_applications.max(other.cached_applications),
                metaclass_mixins: self.metaclass_mixins.max(other.metaclass_mixins),
                cache_sites: self.cache_sites.max(other.cache_sites),
                guard_high_water: self.guard_high_water.max(other.guard_high_water),
            }
        }

        /// Whether no table is larger than in `bound`.
        fn within(&self, bound: &TableSizes) -> bool {
            self.mixin_rows <= bound.mixin_rows
                && self.superseded <= bound.superseded
                && self.application_rows <= bound.application_rows
                && self.successors <= bound.successors
                && self.code_rows <= bound.code_rows
                && self.cached_applications <= bound.cached_applications
                && self.metaclass_mixins <= bound.metaclass_mixins
                && self.cache_sites <= bound.cache_sites
                && self.guard_high_water <= bound.guard_high_water
        }
    }

    /// A hundred rounds, each installing an edit of `value`, calling it and
    /// collecting, grow no table past the sizes the second and third rounds
    /// left it, and the hundredth ends at exactly the second's: each
    /// round's dead version, body, family and ids are given back and taken
    /// again by the next. The second round, not the first, begins the
    /// measure: the first round's applications fill holes the boot's
    /// collection left, which the second round's give back from the
    /// table's end. From the second round on, each round's `value` body is
    /// given its range while the previous round's still holds one -- the
    /// collection that frees it comes after the call -- so the body's
    /// one-site family alternates between two ranges, the last site of the
    /// site table and the one below it, which the first fit takes in every
    /// other round: the site table alone ends at two lengths, 35 sites
    /// after an even round and 36 after an odd one, whichever round two
    /// takes decided by the holes the boot left, and every other table at
    /// one size.
    #[cfg(debug_assertions)]
    #[test]
    fn a_hundred_edits_grow_no_table_past_its_second_round_size() {
        let (mut interpreter, outer) = load(OUTER);
        let instance = expect_ok(interpreter.instantiate(&outer, &[]), "an Outer");
        let id = id_of(&mut interpreter, &outer);
        let mut after_second_round = None;
        let mut bound = None;
        for round in 1..=100 {
            install(
                &mut interpreter,
                id,
                &add_method(&format!("public value = ( ^{round} yourself )")),
            );
            let answer = send(&mut interpreter, &instance, "value");
            assert_eq!(integer(&mut interpreter, &answer), Some(round));
            drop(answer);
            interpreter.collect_now();
            let sizes = table_sizes(&mut interpreter);
            match round {
                1 => {}
                2 => after_second_round = Some(sizes),
                3 => {
                    let second = after_second_round.as_ref().expect("the second round ran");
                    assert_eq!(
                        TableSizes {
                            cache_sites: second.cache_sites,
                            ..sizes
                        },
                        *second,
                        "the site table alone alternates"
                    );
                    // Whether it alternates at all depends on where the
                    // boot left its holes; by more than the family it
                    // never does.
                    assert!(
                        sizes.cache_sites.abs_diff(second.cache_sites) <= 1,
                        "by the `value` body's one-site family at most"
                    );
                    bound = Some(second.larger(&sizes));
                }
                _ => {
                    let bound = bound.as_ref().expect("the third round ran");
                    assert!(
                        sizes.within(bound),
                        "round {round}: {sizes:?} outgrew {bound:?}"
                    );
                }
            }
        }
        let after_second_round = after_second_round.expect("the second round ran");
        assert_eq!(table_sizes(&mut interpreter), after_second_round);
    }

    const KEEPER: &str = indoc! {"
        Newspeak3
        'Test'
        class Keeper = (
          | public kept ::= nil. |
        ) (
          public make = (
            ^[:object | object size]
          )
          public probe = (
            ^kept value: {1. 2. 3}
          )
        )
    "};

    crate::for_each_lowering! {
        /// A closure whose method an edit superseded keeps its family's
        /// range across a collection: another family run afterwards takes
        /// the smallest free range, and the closure's site, monomorphic on
        /// `Array`s, still answers what it filled. `drop_superseded`'s
        /// running-body rule already keeps the root body here, so this
        /// guards the superseded-but-running path;
        /// `a_family_nothing_runs_gives_its_range_back` is what guards
        /// `live_bases`.
        #[cfg(debug_assertions)]
        fn a_closure_keeps_its_feedback_range_across_a_collection(lowering) {
            let (mut interpreter, keeper) = load_with(lowering, KEEPER);
            let instance = expect_ok(interpreter.instantiate(&keeper, &[]), "a Keeper");
            let block = send(&mut interpreter, &instance, "make");
            drop(send_with(&mut interpreter, &instance, "kept:", &[block]));
            for _ in 0..3 {
                let answer = send(&mut interpreter, &instance, "probe");
                assert_eq!(integer(&mut interpreter, &answer), Some(3));
            }
            let id = id_of(&mut interpreter, &keeper);
            install(&mut interpreter, id, &add_method("public make = ( ^[:object | object hash] )"));
            interpreter.collect_now();
            install(
                &mut interpreter,
                id,
                &add_method("public other = ( ^{1. 2. 3. 4. 5} size yourself )"),
            );
            let answer = send(&mut interpreter, &instance, "other");
            assert_eq!(integer(&mut interpreter, &answer), Some(5));
            let answer = send(&mut interpreter, &instance, "probe");
            assert_eq!(integer(&mut interpreter, &answer), Some(3));
        }
    }

    crate::for_each_lowering! {
        /// A guard a collection freed is minted again for a new class, and
        /// no cache entry filled for the dead class answers for it: the
        /// monomorphic site, the polymorphic block and the global cache
        /// behind the megamorphic site all send the new class's `value`.
        /// The reference lowering, which caches nothing, is the oracle.
        #[cfg(debug_assertions)]
        // spec: vm.dispatch.freed-ids-scrubbed
        fn a_reused_guard_misses_every_cache_entry_of_its_old_application(lowering) {
            let (mut interpreter, class) = load_with(lowering, GUARDS);
            // No optimized copy of `probe:`, `poly:` or `mega:`: one keyed
            // on the live `Guards` would keep `A`'s application, whose
            // type-case arm it tests, and with it the guard this reuses
            // (`jit::copied_applications`).
            // Off, it turns the deopt, invalidate and switch modes off too.
            interpreter.set_optimize_stress(false);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "a Guards");
            let instance_of_a = send(&mut interpreter, &instance, "newA");
            let guard = interpreter.enter(|mutator| mutator.heap.dispatch_id(mutator.fetch(&instance_of_a)));
            drop(instance_of_a);
            drop(send(&mut interpreter, &instance, "drive"));
            interpreter.collect_now();
            // The guards freed below `A`'s are minted first; `A`'s, once
            // minted, is given back so that the next application takes it.
            interpreter.enter(|mutator| {
                let high_water = mutator.dispatch_ids.high_water();
                loop {
                    let minted = mutator.dispatch_ids.mint().expect("a guard id");
                    if minted == guard {
                        mutator.dispatch_ids.free(minted);
                        break;
                    }
                    assert!(minted.bits() < high_water, "A's guard was not freed");
                }
            });
            let class_c = send(&mut interpreter, &instance, "C");
            let instance_of_c = send(&mut interpreter, &class_c, "new");
            let reused = interpreter.enter(|mutator| mutator.heap.dispatch_id(mutator.fetch(&instance_of_c)));
            assert!(reused == guard, "C's instances carry A's old guard");
            for selector in ["probe:", "poly:", "mega:"] {
                let answer = send_with(&mut interpreter, &instance, selector, std::slice::from_ref(&instance_of_c));
                assert_eq!(integer(&mut interpreter, &answer), Some(3), "{selector}");
            }
        }
    }
}
