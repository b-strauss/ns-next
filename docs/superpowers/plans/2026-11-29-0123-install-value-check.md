# The install's value check Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An install refuses, atomically and before it changes anything, when an object would pass as a value after it without being one.

**Architecture:** Value status in ns-next is a class's (`instantiate::is_a_value` asks `class_inherits_value`), and the four conditions of §3.1.1 are checked only where an instance is made, so an install that breaks them leaves existing instances passing as values. The commit cannot be undone, so the check runs before it, on a *prediction* of what the commit builds: for every class object the install's walk found, its future chain of levels -- each level's mixin, clause, named declaration and enclosing object -- from which the same pure derivations the commit uses answer its value facts (inherits `Value`, first mutable slot, identity method), its level names and so its migrated fields. A debug assertion after the re-application holds the prediction to the chains the commit actually built, in every test and stress mode. The check then refuses an instance of a found class that would pass as a value and is none, and, when any class or class object loses value status, walks every value of the heap for a slot or enclosing object that stops being one.

**Tech Stack:** Rust 1.100 (edition 2024), `cargo-nextest`, Newspeak goldens, mdBook spec.

**Spec:** the decisions below. Background: `docs/OPEN-WORK.md`, "Defects that change a correct program's output", "An install leaves existing instances passing as values without being values"; `docs/design/liveness-and-reflection.md`, "The complete install"; `docs/design/object-model.md`, "A value object's four conditions". Task 6 writes them into those living documents.

## Decisions

Made with the user:

1. (2026-11-28) The install checks the existing instances and refuses, atomically, when one would pass as a value without being one; its text names the class and the reason. A class with instances re-parented onto `Value` has each instance checked, and one whose slots all hold values becomes a value. The cost is the install's alone.
2. (2026-11-29) The check covers every route by which an object would pass as a value without being one, not only the two the defect names:
   1. a mutable slot added to (or re-parented into the chain of) a value class that has instances;
   2. a class with instances re-parented onto `Value`, an instance whose surviving declared slots hold a non-value;
   3. an `==` declared below `Value` in a value class that has instances;
   4. an enclosing object of a value class's level that is no value after the install -- one a re-parenting onto `Value` brings in, or one whose own class loses value status (a module root changed from `= Value` to `= Object`);
   5. a value whose declared slot holds an object -- an instance or a class object -- that loses value status.

Proposed in this plan, not decided by the user (say so when reporting): the prediction and its debug assertion as the mechanism; the texts below; the rule names `runtime.install.values` and `vm.heap.install-prediction-matches-commit`.

The texts, one prefix and one reason each, `<Class>` the reflected name of the offending instance's class (`MixinApplication::mixin.reflected_name()`), signalled as the install's other refusals are (an `Error` whose `messageText` is the text):

| Route | Text |
|---|---|
| 1 | `cannot install: an instance of <Class> would pass as a value, but a value object is deeply immutable, and <Level> declares the mutable slot <slot>; nothing was installed` |
| 3 | `cannot install: an instance of <Class> would pass as a value, but a value class may not define ==, and <Level> defines it; nothing was installed` |
| 4 | `cannot install: an instance of <Class> would pass as a value, but a value class's enclosing objects must be values, and <Level>'s enclosing object, <described>, is not one; nothing was installed` (`<described>` by `Heap::describe`) |
| 2, 5 | `cannot install: an instance of <Class> would pass as a value, but a value object is deeply immutable, and its slot <slot> holds <described>, which is no value; nothing was installed` |

Checked in that order per instance -- 1, 3, 4, then the slots in field order -- and the instances in the walk's order, the first failure answered.

## Global Constraints

- Branch `feature/install-value-check` (created).
- Names are written out (CLAUDE.md, Conventions); conventional commits; every commit ends with the session's `Co-Authored-By` and `Claude-Session` lines.
- The commit still runs nothing and fails nowhere: every new refusal is decided before the line `// The commit: nothing below fails.` in `Mutator::commit_install` (`r[vm.heap.install-commit-runs-nothing]`).
- No logic is duplicated between the prediction and the commit: the value facts, the level names and the value predicate each have one implementation that both call (Tasks 1 and 2).
- A new golden's `.toml` is recorded with `NS_NEXT_NO_JIT=1` and names its rules (`rules = [...]`); a Rust test names its rules in a `// spec:` line directly above `#[test]`.
- A commit that changes behaviour or an invariant changes its rule in `docs/spec/` in the same commit.
- After editing a `.ns`: `cargo run -p ns-analyzer -- fmt <files>`; goldens use `///` comments.
- Every commit runs `cargo xtask gates commit`. Task 1 also runs `codegen` (it touches `interpreter/mod.rs`). The batch's end runs `cargo xtask gates end-of-batch`; a commit before it is work in progress. No plugin change, so no `plugin-verification`.

## Review Focus

1. **A re-parenting onto `Value` that removes the offending slot in the same install** must be accepted: the check reads the fields the migration keeps, never the old layout's. Test: golden `a_reparenting_onto_value_that_drops_the_mutable_slot_is_installed.ns` (Task 4).
2. **Two classes made values by one install, each instance holding the other's**: a slot's value is judged by its class's status *after* the install. Test: golden `two_classes_made_values_together_may_hold_each_other.ns` (Task 4).
3. **A class without instances** gets no refusal on any route: an install that makes a value class unsound for later instantiation stays legal, refused only where an instance is made (`redecide_value_class`, unchanged). Test: golden `a_value_class_without_instances_takes_a_mutable_slot.ns` (Task 4).
4. **An instance under construction** of a value class whose slot is still `nil` passes; its unfilled slots are `nil`, a value. Test: Rust test `an_instance_under_construction_passes_the_value_check` (Task 4).
5. **A body-less class re-parented** (`Mixed = Value new <: Trait.` over instances) is predicted through `reparent_body_less`'s shape; the debug assertion of Task 3 over the existing body-less tests and the golden `a_body_less_class_made_a_value_checks_its_instances.ns` (Task 4) cover it.

---

### Task 1: One derivation of value facts and one value predicate

Refactor; no behaviour change.

**Files:**
- Modify: `crates/ns-runtime/src/mixin.rs` (new `ValueFacts`)
- Modify: `crates/ns-runtime/src/interpreter/mod.rs:3793` (`apply_mixin` uses it)
- Modify: `crates/ns-runtime/src/interpreter/instantiate.rs:1906-1961` (`is_a_value`, `class_object_is_a_value` over a view)

**Interfaces:**
- Produces:
  - `pub(crate) struct ValueFacts { pub(crate) inherits_value: bool, pub(crate) first_mutable_slot: Option<MutableValueSlot>, pub(crate) identity_method: Option<Symbol> }` in `mixin.rs`, with `pub(crate) fn over(superclass: Option<&ValueFacts>, mixin: &Mixin, is_value_mixin: bool) -> ValueFacts` -- `inherits_value` and `first_mutable_slot` exactly as `apply_mixin` computes them now; `identity_method` the superclass's, or else this level's name when it inherits `Value`, is not `Value`'s mixin and declares an instance-side `Symbol::IDENTICAL`. `pub(crate) fn of_application(application: &MixinApplication) -> ValueFacts` rebuilds the facts of a built application (its `identity_method` read from `instantiation_refusal`'s `IdentityMethod`, or found by walking `superclass` -- whichever keeps it exact).
  - `apply_mixin` computes `ValueFacts::over(superclass facts, mixin, is_value_mixin)` and keeps composing `instantiation_refusal` in its present order, the identity-method arm reading this level's own declaration only.
  - `pub(crate) trait ValueView<'gc> { fn inherits_value(&self, class: ClassReference<'gc>) -> bool; fn enclosing(&self, class: ClassReference<'gc>) -> Option<ObjectReference<'gc>>; fn declaration_enclosing(&self, class: ClassReference<'gc>) -> Option<Option<ObjectReference<'gc>>>; }` in `instantiate.rs` (the last `None` for a class object with no declaration scope), `pub(crate) struct CurrentView<'a, 'gc>(&'a Heap<'gc>)` answering from the heap, and `pub(crate) fn is_a_value_in<'gc>(mutator: &Mutator<'gc>, object: ObjectReference<'gc>, view: &impl ValueView<'gc>) -> bool`. `is_a_value` becomes `is_a_value_in(mutator, object, &CurrentView(...))`, `class_object_is_a_value` likewise; the metaclass's `class_this_class` step stays inside `is_a_value_in`.

- [ ] **Step 1:** Write `ValueFacts` and the view; make `apply_mixin`, `is_a_value` and `class_object_is_a_value` call them. Add the unit test `value_facts_find_the_first_identity_method_below_value` in `mixin.rs`'s tests, or beside `apply_mixin`'s tests if `mixin.rs` has no interpreter at hand: a chain `Object → Value → A (declares ==) → B (declares ==)` answers `identity_method == Some(A)`, and `Object → Foo (declares ==) → Value` answers `None`. `// spec: semantics.value.conditions`.
- [ ] **Step 2:** Run `cargo nextest run -p ns-runtime` and the value goldens: `cargo nextest run --workspace -E 'test(/value/)'`. Expected: all pass.
- [ ] **Step 3:** Run `cargo xtask gates commit codegen`. Expected: both pass; `apply_mixin` is off the send path, so codegen's budgets hold unchanged.
- [ ] **Step 4:** Commit: `refactor: one derivation of a chain's value facts, one value predicate over a view`.

### Task 2: Level names from level keys

Refactor; no behaviour change.

**Files:**
- Modify: `crates/ns-runtime/src/interpreter/install.rs:772-866` (`field_names_of_class`)

**Interfaces:**
- Produces:
  - `pub(super) struct LevelKey { pub(super) mixin: MixinId, pub(super) clause: Option<(MixinId, usize)>, pub(super) named: MixinId }` -- one level of a chain, root first, as `field_names_of_class` reads it now (`named` the owner's own mixin for a level no clause added).
  - `fn chain_level_keys(&self, class: ClassReference<'gc>) -> Vec<(Rc<MixinApplication>, LevelKey)>`, root first, from the heap.
  - `pub(super) fn level_names(keys: &[LevelKey], clauses_changed: &[MixinId]) -> Vec<LevelName>` -- the grouping, occurrence and `LevelPlace` logic now inside `field_names_of_class`, counted from the top as now; a free function, since it reads nothing but its arguments.
  - `field_names_of_class` = `chain_level_keys` → `level_names` → `lay_out_fields`, its result unchanged.

- [ ] **Step 1:** Split the function as above.
- [ ] **Step 2:** Run `cargo nextest run -p ns-runtime -E 'test(/install/)'` and the mirror-builder goldens, `cargo nextest run --workspace -E 'test(/mirror_builder/)'`. Expected: all pass (the migration goldens pin the names).
- [ ] **Step 3:** `cargo xtask gates commit`; commit `refactor: level names derived from a chain's level keys`.

### Task 3: The prediction of every re-applied chain

**Files:**
- Create: `crates/ns-runtime/src/interpreter/install/prediction.rs`
- Modify: `crates/ns-runtime/src/interpreter/install.rs` (`commit_install` builds it before the commit; asserts it after `reapply`)
- Modify: `docs/spec/vm-invariants.md` (new rule `vm.heap.install-prediction-matches-commit`, after `vm.heap.install-commit-runs-nothing`)

**Interfaces:**
- Consumes: `ValueFacts` (Task 1), `LevelKey`, `level_names` (Task 2), `Reparenting` (`install/superclasses.rs`), `reapply_order`.
- Produces:
  - `pub(super) struct PredictedLevel<'gc> { pub(super) mixin: Rc<Mixin>, pub(super) key: LevelKey, pub(super) enclosing: Option<ObjectReference<'gc>> }`.
  - `pub(super) struct PredictedClass<'gc> { pub(super) levels: Vec<PredictedLevel<'gc>>, pub(super) facts: ValueFacts, pub(super) declaration_enclosing: Option<Option<ObjectReference<'gc>>> }`, `levels` root first over the whole chain.
  - `pub(super) struct Prediction<'gc>` holding a `PredictedClass` per position of `classes`, built by `pub(super) fn predict(mutator: &Mutator<'gc>, classes: &[ClassReference<'gc>], class_positions: &IdentityMap<usize, usize>, reparentings: &[Reparenting<'gc>], reparented: &IdentityMap<usize, usize>, fresh_by_id: &IdentityMap<MixinId, Rc<Mixin>>) -> Prediction<'gc>`, in `reapply_order`'s order so that a class's superclass and named class are predicted first; a level of a class outside `classes` is read from the heap, and the facts below the first such level are `ValueFacts::of_application` of its application.
  - `impl ValueView<'gc> for Prediction<'gc>`, answering from the prediction for a class in `classes` and from the heap otherwise (a metaclass in `classes` too, since the walk finds metaclasses).
  - `pub(super) fn verify_against_commit(&self, mutator: &Mutator<'gc>, classes: &[ClassReference<'gc>])`, `#[cfg(debug_assertions)]`: for each class, its chain's keys, mixins (by `Rc::ptr_eq`) and enclosing objects equal the prediction's, its application's `inherits_value` and `first_mutable_slot` equal `facts`'; `panic!` naming the class and the first differing level.

The future chain of a class `C` in `classes`, top first, as the commit builds it (`reapply`, `reparent_body_less`, `gain_a_body`, `nested::build_applied_levels`) -- the debug assertion decides wherever this reading of them is wrong:
- re-parented, `becomes_body_less`: `C` itself the level of the last `<:` clause -- the named class's own future mixin, clause `(declaration, last index)`, enclosing the named class's future enclosing -- over the levels of the other clauses in reverse clause order, over `superclass`'s future chain; its declaration's enclosing `previous_scope`'s, or `C`'s own enclosing until now;
- re-parented otherwise: the fresh version of `declaration`, enclosing `previous_scope`'s when it gains a body and its own otherwise, over its `<:` levels in reverse clause order, over `superclass`'s future chain;
- a level whose named class the commit re-applies: the named class's own future mixin and enclosing, the clause unchanged;
- any other: its mixin's current version (`fresh_by_id`, or the heap's row), clause, named class and enclosing unchanged, over its superclass's future chain.

- [ ] **Step 1:** Write `prediction.rs`; in `commit_install` call `predict` after `refuse_an_unmigratable_instance` and `verify_against_commit` right after `reapply`.
- [ ] **Step 2:** Run `cargo nextest run --workspace -E 'test(/install/) | test(/mirror_builder/) | test(/reparent/) | test(/body_less/)'`. Expected: all pass; every panic of the assertion is a misreading of the commit, fixed in `predict`, never in the commit.
- [ ] **Step 3:** Run the install stress mode over the same filter: `NS_NEXT_STRESS_INSTALL=1 cargo nextest run --workspace -E 'test(/install/) | test(/mirror_builder/)'`. Expected: pass.
- [ ] **Step 4:** Write `r[vm.heap.install-prediction-matches-commit]`: before its commit an install predicts every chain the commit re-applies -- each level's mixin, clause, named declaration and enclosing object and the chain's value facts -- and every refusal the commit relies on is decided on that prediction; the commit builds exactly the predicted chains. Protects `runtime.install`, `semantics.reflection.atomic-install`; detector: a debug build's checks (`verify_against_commit`), with a line in the chapter's table of detectors. Run `cargo xtask spec`. Expected: pass.
- [ ] **Step 5:** `cargo xtask gates commit`; commit `feat: an install predicts every chain it re-applies, checked against the commit`.

### Task 4: Routes 1 to 4 -- the instances of the re-applied classes

**Files:**
- Create: `crates/ns-runtime/src/interpreter/install/values.rs`
- Modify: `crates/ns-runtime/src/interpreter/install.rs` (`commit_install` calls the check after `predict`)
- Modify: `docs/spec/runtime.md` (new rule `runtime.install.values`; step 5 of `runtime.install` points at it)
- Create: goldens under `goldens/library/mirror-builder/` (below)
- Test: `crates/ns-runtime/src/interpreter/install.rs` tests

**Interfaces:**
- Consumes: `Prediction`, `PredictedClass`, `is_a_value_in`, `level_names`, the old field names `commit_install` already computes (`old_names`), `lay_out_fields`'s declared slots.
- Produces: `pub(super) fn refuse_a_false_value(&self, prediction: &Prediction<'gc>, classes: &[ClassReference<'gc>], class_positions: &IdentityMap<usize, usize>, instances: &[ObjectReference<'gc>], old_names: &[Vec<FieldName>], clauses_changed: &[MixinId]) -> Result<(), String>` on `Mutator`. (`old_names` moves above the commit line; it reads only the heap.)

For each ordinary instance (not a class object) whose class's predicted `facts.inherits_value` holds: route 1 from `facts.first_mutable_slot`, route 3 from `facts.identity_method`, route 4 from every predicted level's enclosing and the declaration's enclosing, each judged by `is_a_value_in(…, prediction)`; then each declared slot field the migration keeps -- an old `FieldName::Slot` that the predicted chain's names (`level_names` over the predicted keys, with each level's mixin's slots) still hold -- its value judged by `is_a_value_in` (an immediate is a value). The texts are the table's.

- [ ] **Step 1: Write the failing tests.** Rust tests in `install.rs` (`// spec: runtime.install.values` above each), each asserting the exact text and that a send afterwards answers as before the install (nothing installed):
  - `a_mutable_slot_added_to_a_value_class_with_instances_is_refused` -- `class Point = Value (| public x = 1. |)` with an instance, edit adding `| public count ::= 0. |`; text route 1 naming `Point` and `count`.
  - `an_identity_method_added_to_a_value_class_with_instances_is_refused` -- add `= other = (^true)` to `Point`; route 3.
  - `a_reparenting_onto_value_over_a_non_value_slot_is_refused` -- `class Holder = Object (| public items = Array new: 2. |)` with an instance, re-parented `= Value`; route 2 naming `items` and `an Array`.
  - `a_reparenting_onto_value_under_a_mutable_enclosing_object_is_refused` -- a nested class of a mutable enclosing instance, with an instance, re-parented onto `Value`; route 4.
  - `a_reparenting_onto_value_whose_slots_hold_values_makes_values` -- instances holding `3` and `'text'`, re-parented onto `Value`; installed, and two of them with equal state compare `=` true.
  - `an_instance_under_construction_passes_the_value_check` (Review Focus 4).
  Goldens (rules `["runtime.install.values"]`, in a module that declares itself a value where the scenario needs a value enclosing object, the refusal printed through `on: Error do: [:error | error messageText]` as `an_install_from_the_clause_of_a_creation_in_progress_is_refused.ns` does): `a_mutable_slot_added_to_a_value_class_with_instances_is_refused.ns`, `an_identity_method_added_to_a_value_class_with_instances_is_refused.ns`, `a_reparenting_onto_value_keeps_its_instances_only_when_their_slots_hold_values.ns` (one refused class, one accepted, `=` printed for both), `a_reparenting_onto_value_that_drops_the_mutable_slot_is_installed.ns`, `two_classes_made_values_together_may_hold_each_other.ns`, `a_value_class_without_instances_takes_a_mutable_slot.ns`, `a_body_less_class_made_a_value_checks_its_instances.ns`.
- [ ] **Step 2:** Run them: `cargo nextest run --workspace -E 'test(/value/)'`. Expected: the refusal tests FAIL (the install succeeds today); the accepting ones pass.
- [ ] **Step 3:** Implement `refuse_a_false_value` in `values.rs` and call it in `commit_install` after `predict`, before the commit line.
- [ ] **Step 4:** Record each golden's `.toml` with `NS_NEXT_NO_JIT=1`, checking each output by hand against the decision: refused texts exact, instances unchanged, accepted ones compared by state.
- [ ] **Step 5:** Write `r[runtime.install.values]` in `docs/spec/runtime.md` after `runtime.install.superclass`: before step 5 of `runtime.install`, the install decides, for every object that would pass as a value after it -- an instance whose class inherits from `Value` once installed -- §3.1.1's conditions on the instance as it would be migrated ([`semantics.value.conditions`]), and signals the table's text for the first that fails, changing nothing; a class without instances is held to nothing here. Step 5 of `runtime.install` names it. Run `cargo xtask spec`. Expected: pass.
- [ ] **Step 6:** Run `cargo nextest run --workspace`, then `cargo xtask gates commit`. Expected: pass. Commit `feat: an install refuses to leave an instance of a re-applied class passing as a value`.

### Task 5: Route 5 and losses elsewhere -- every value of the heap

**Files:**
- Modify: `crates/ns-runtime/src/interpreter/install/values.rs`
- Modify: `docs/spec/runtime.md` (`runtime.install.values` covers every value, not only instances of the re-applied classes)
- Create: goldens under `goldens/library/mirror-builder/` (below)
- Test: `crates/ns-runtime/src/interpreter/install.rs` tests

**Interfaces:**
- Consumes: Task 4's check and texts.
- Produces: `fn refuse_a_value_left_holding_a_non_value(&self, prediction: &Prediction<'gc>, classes: &[ClassReference<'gc>]) -> Result<(), String>`, called by `refuse_a_false_value` after its own loop, and only when some class of `classes` inherits `Value` now and not by the prediction, or some class object of `classes` is a value now (`is_a_value`) and not by the prediction (`is_a_value_in`).

It walks the space once (`Heap::each_object`), skipping the instances Task 4 checked, and for every ordinary object whose class inherits `Value` checks route 4 over its class's chain (predicted for a class of `classes`, the heap's otherwise; decided once per class, not per object) and every declared slot of its application (`declared_slots`) by `is_a_value_in(…, prediction)`, with Task 4's texts. The walk sees dead objects too; the Installer serves a full collection before the commit already ("The three rows"), so what it meets is what the program reaches.

- [ ] **Step 1: Write the failing tests** (`// spec: runtime.install.values`):
  - `a_class_reparented_off_value_under_a_value_s_slot_is_refused` -- `class Plain = Value ()`, `class Box = Value (| public item = Plain new. |)` with a `Box`; `Plain` re-parented `= Object`; route 5 naming `Box` and `item`.
  - `a_root_reparented_off_value_under_its_values_is_refused` -- a module `= Value` with a nested value class with an instance; the root's header changed to `= Object`; route 4 naming the nested class and the module instance.
  - `a_class_reparented_off_value_that_no_value_holds_is_installed` -- the same `Plain` with no `Box`; installed, and `Plain new = Plain new` answers `false`.
  Goldens: `a_class_reparented_off_value_under_a_value_s_slot_is_refused.ns`, `a_module_reparented_off_value_under_its_values_is_refused.ns`.
- [ ] **Step 2:** Run them. Expected: the refusal tests FAIL.
- [ ] **Step 3:** Implement and call `refuse_a_value_left_holding_a_non_value`.
- [ ] **Step 4:** Record the goldens with `NS_NEXT_NO_JIT=1`, outputs checked by hand.
- [ ] **Step 5:** Widen `r[runtime.install.values]` to every object that would pass as a value; `cargo xtask spec`.
- [ ] **Step 6:** `cargo nextest run --workspace`, `cargo xtask gates commit`; commit `feat: an install refuses to leave any value holding what stops being one`.

### Task 6: The living documents

Markdown only.

**Files:**
- Modify: `docs/design/liveness-and-reflection.md` -- the paragraph "A value class whose re-parented chain breaks §3.1.1's conditions is no refusal of the install" (about line 869) rewritten: a class *without* instances still only has its verdict decided again; one with instances is held by the check; the refusal table gains the four texts; "The commit runs nothing" lists the prediction and the check as the find step's last refusals.
- Modify: `docs/design/object-model.md`, "A value object's four conditions" -- a paragraph: the conditions are decided where an instance is made and again, for every existing value, by an install that could break them.
- Modify: `docs/OPEN-WORK.md` -- delete the defect "An install leaves existing instances passing as values without being values" and the first paragraph of "Next"; "Next" begins with batch B.
- Modify: `docs/PROGRESS.md` -- a section `## The install's value check (2026-11-29)` after "Values under construction".

- [ ] **Step 1:** Write the four changes, present tense, the decisions marked as the user's and the mechanism as built.
- [ ] **Step 2:** `cargo xtask spec` (links). Expected: pass.
- [ ] **Step 3:** Commit `docs: the install's value check`.
- [ ] **Step 4:** End of batch: `cargo xtask gates end-of-batch`. Expected: every group passes; a failure is fixed on this branch and the group run again.
