# Effect Classes on the VM Mirror's Rows, and the Side-Effect-Free Hover Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every row of the VM mirror says what its leaf may do, and an evaluation the debugger runs for a hover uses that to change nothing the program can see.

**Architecture:** An exhaustive `Primitive::effect()` classifies every leaf into eight classes, held by tests. A *checked* evaluation -- the DAP context `hover` -- runs in a second instantiation of the run loop, `const CHECKED: bool`, interpreted only, which refuses every write to an object made before the evaluation began (V8's rule: writes to the evaluation's own temporaries pass), found by allocation marks taken at its start; a collection during it, an output row, a reflective row and a resource row end it refused.

**Tech Stack:** Rust 1.100 (edition 2024), `ns-runtime`, `ns-cli`'s DAP agent, the JetBrains plugin (Kotlin), mdBook for `docs/spec/`.

**Spec:** `docs/runtime-comparison/effect-classes-on-mirror-rows.md` (the improvement) and the decisions below, taken with the user on 2026-12-02.

## Decisions (user, 2026-12-02)

1. The class is an exhaustive method `Primitive::effect()`, a `match` without a default arm, as `answers_false_to_a_stranger` is.
2. Eight classes: `Pure`, `HeapRead`, `HeapWrite` (allocation included), `Control`, `Reflective`, `Input`, `Output`, `Resource`. No `Turn` until actors exist.
3. Drawing an identity hash is `HeapWrite`: the hash comes from a counter on first request (`heap.rs:2882`), so a hover drawing one shifts every later object's hash.
4. A checked evaluation refuses a write unless its target was allocated during the evaluation (V8, `src/debug/debug.cc:3871`, `temporary_objects_`).
5. The batch builds the classes and the hover as their first user; the optimizing tier reads them later.
6. A checked evaluation runs interpreted only: its run loop never enters machine code.
7. Temporaries are recognized by allocation marks taken at the evaluation's start -- eden's bump cursor and the old space's top; a collection during a checked evaluation ends it refused rather than move objects across the marks.
8. The checks live in a run-loop instantiation for the checked mode (`const CHECKED: bool`); a normal run pays nothing, in time or in the codegen gate.

## Global Constraints

- `CLAUDE.md` applies throughout: names written out (clippy's `min_ident_chars`), comments explain the decision, `vm.rs` holds no dispatch logic (`r[runtime.send]`), every store through `heap.rs`'s accessors, handles never held across a run.
- The VM mirror stays a capability: the classes are metadata of the Rust table, never reachable from Newspeak; no lock of "The VM mirror is a capability" loosens.
- Images are untouched: `SendMirror` has no wire tag; no tag is added or renumbered.
- Every commit runs the `commit` gate; a commit touching `crates/ns-analyzer` also `analyzer` (none should).
- A new test names the rules it checks (`// spec: …`); a changed behaviour changes its rule in `docs/spec/` in the same commit.
- Hot path: the normal run loop's compiled code is unchanged (`cargo xtask gates codegen` stays within its budgets); measure nothing from a debug build.

## Review Focus

- A getter that builds and fills a helper object (`StringBuilder`, `List`) answers in a hover: writes to temporaries pass. Test in Task 4.
- A lazy slot read for the first time in a hover is refused, the slot left empty: the fill is a write to an old object. Test in Task 4.
- A hover that allocates enough to need a scavenge is refused, and the program goes on unchanged afterwards. Test in Task 4.
- A hover assigning the stopped frame's local (`x:: 3`) is refused; a block inside the expression assigning its own local is not. Test in Task 3.
- A hover asking `identityHash` of an object that has one answers it; of one that has none is refused, and the next hash the program draws is unchanged. Test in Task 4.

---

### Task 1: The effect classes

**Files:**
- Create: `crates/ns-runtime/src/builtins/effect.rs`
- Modify: `crates/ns-runtime/src/builtins/mod.rs` (the module), `crates/ns-runtime/src/builtins/primitive.rs` (nothing but a `use` if needed)
- Test: `crates/ns-runtime/tests/mirror_effects.rs`

**Interfaces:**
- Produces: `pub enum Effect { Pure, HeapRead, HeapWrite, Control, Reflective, Input, Output, Resource }` (`Debug, Clone, Copy, PartialEq, Eq`); `impl Primitive { pub fn effect(self) -> Effect }`; `pub enum Written { NewObjects, Subject, IdentityHash }` and `impl Primitive { pub fn written(self) -> Option<Written> }` -- `Some` exactly for the `HeapWrite` rows: what the leaf writes besides the objects it allocates (`NewObjects`: nothing else; `Subject`: its subject, the mirror send's first argument; `IdentityHash`: may draw an identity hash). Both methods `match` exhaustively over every family and variant.
- Produces: `pub fn mirror_rows() -> impl Iterator<Item = (&'static str, Primitive)>` in `builtins::primitive`, the selector and leaf of every `MIRROR` row, for the tests.

- [ ] **Step 1: Write the failing tests** in `tests/mirror_effects.rs`:
  - `every_row_has_a_class_and_writes_only_if_it_writes_the_heap`: for every row, `written().is_some() == (effect() == Effect::HeapWrite)`.
  - `the_classes_are_pinned`: a table of `(selector, Effect)` for all 278 rows, compared to `mirror_rows()` mapped through `effect()` -- as `tests/opcode_tags.rs` pins the tags, so that a reclassification is a reviewed change.
  - `only_input_and_output_rows_reach_the_host`: the rows whose leaf is in `platform.rs` are exactly `transcript:show:ifFail:` and `transcriptNewLine:ifFail:` (`Output`) and `clockMonotonicNanoseconds:ifFail:` (`Input`), and no other row is `Input` or `Output`.
  - `a_row_answering_a_step_is_control`: every row whose leaf answers a `Step` other than a value (block `value…`, `valueWithArguments:`, `message:sendTo:`, the activation rows that unwind or restart) is `Control`.

- [ ] **Step 2: Run them to see them fail:** `cargo nextest run -p ns-runtime --test mirror_effects` -- FAIL: `effect` not defined.

- [ ] **Step 3: Implement `effect.rs`**, classifying each variant from its leaf's code. The rules, in order:
  - `Pure`: a function of its arguments' values that allocates nothing observable but its answer -- integer, large-integer, float, fraction-part, number, symbol and string operations that compute (`Add`…`Equal`, `Size`, `IndexOf`, `PrintString`, `AsStringRadix`, `Parse`), `Fits`.
  - `HeapRead`: reads an existing object's state -- `ElementAt`, `SlotAt`, `SlotCount`, the behaviour readers, the reflection readers that only read (`MixinOf`, `MixinName`, `SlotNamesOf`, …), `EphemeronKey`/`Value`/`Finalizer`, the future readers (`IsFuture`, `State`, `Computation`), `Value`'s `SameAs`.
  - `HeapWrite`: allocates or writes -- `Allocate`, `Make…`, `Concatenate`, `CopyRange`, `FromCodePoint(s)`, `AsUtf8`, `FromUtf8`, `AsSymbol` (`NewObjects`); `ElementAtPut`, `Replace`, `WriteCodePoint`, `EphemeronSet…`, `TakeOver`, `ResolveTo`, `Abandon` (`Subject`); `Object`'s `Hash`, `Value`'s `Hash` and `HashUnfolds`, and every row that may hash a non-value (`IdentityHash`).
  - `Control`: creates or transfers control -- `Block`, `Message`, the `Activation` rows, `Future`'s `Made`.
  - `Reflective`: changes the program or reaches populations -- `ForwardIdentity`, `CheckEdit`, `PrepareInstall`, `EvaluateClause`, `CommitInstall`, `Module`'s `Record` and its building rows (`InstanceNamed`, `ClassNamed` build a module on first demand).
  - `Input`: `MonotonicNanoseconds`. `Output`: `Show`, `NewLine`. `Resource`: `Weak`'s `Collect` (a full collection).
  - `Primitive::Mirror`: `Control` (a send to the mirror object is decided as its row).
  A comment on `Object`'s `Hash` says it is idempotent per object, which an optimizer may rely on.

- [ ] **Step 4: Fill the pinning table** from the implementation, then read it row by row against each leaf once more; run the tests: PASS.

- [ ] **Step 5: The book.** `docs/spec/runtime.md`, `r[runtime.vm-mirror]`: no change; add to `docs/spec/vm-invariants.md` after the `vm.mirror.*` rules:
  `r[vm.mirror.effect-classified]` -- every row of the mirror has one effect class; only an `Input` row answers a value that is no function of the program's state, and only an `Output` row sends a value out of the VM. Protects `r[vm.machine.stub-acts-as-interpreter]`; detected by `mirror_effects`'s tests. Name it in the tests' `// spec:` lines; run `cargo xtask spec`.

- [ ] **Step 6: Commit** -- `cargo xtask gates commit`, then `feat: an effect class on every row of the VM mirror`.

### Task 2: The checked run loop and the evaluation's mode

**Files:**
- Modify: `crates/ns-runtime/src/vm.rs` (`run` becomes a driver over `run_mode::<CHECKED>`), `crates/ns-runtime/src/interpreter/mod.rs` (the send path's generic parameter down to `act`), `crates/ns-runtime/src/debugger/evaluation.rs` (the mode), `crates/ns-runtime/src/debugger/remote.rs` (`Command::Evaluate`), `crates/ns-runtime/src/heap.rs` (the marks)
- Test: `crates/ns-runtime/tests/debugger_checked_evaluation.rs`

**Interfaces:**
- Consumes: `Primitive::effect`, `Primitive::written` (Task 1).
- Produces: `Command::Evaluate { frame: usize, expression: String, checked: bool }`; `pub(crate) struct AllocationMarks { eden: usize, old: usize }` with `Heap::allocation_marks(&self) -> AllocationMarks` and `Heap::made_since(&self, marks: AllocationMarks, object: ObjectReference) -> bool`; the refusal text `pub(crate) const SIDE_EFFECT: &str = "the evaluation would change the program: "`, followed by what it would change (`"`at:put:` writes an object made before it"`, `"`show:` writes output"`, …).
- Produces: `fn run_mode<const CHECKED: bool>(…) -> Transfer` in `vm.rs`; the checked instantiation is entered when a checked evaluation is pushed and left at its end (`returned`, `ended_by`, `abort`), the normal one continuing the kept stop.

- [ ] **Step 1: Write the failing test** `a_checked_evaluation_runs_interpreted_and_answers` (`// spec: vm.activation.evaluation-checked`): a stop in a program whose method `twice: n` has been compiled (run it 1,000 times before the stop), `Evaluate { checked: true }` of `self twice: 21` answers 42, and the JIT statistics show no entry into machine code between the evaluation's start and its end.

- [ ] **Step 2: Run it:** FAIL -- no field `checked`.

- [ ] **Step 3: Implement** the field (every existing constructor passes `false`), the marks (`Space`'s eden cursor and the old region's top, read once when the checked evaluation is pushed and kept on the evaluation's record), and `run_mode::<CHECKED>`: `CHECKED` compiles out every call into machine code (`jit::entered`, `jit::called`, `jit::called_closure`, `jit::at_back_edge`, `vm::after_safepoint`'s resumption) and threads to `Mutator::act` and the slot accessors through a generic parameter. Keep `vm.rs` free of dispatch logic: the checks of Task 3 are functions in `interpreter/`, called from the arms.

- [ ] **Step 4: Run** the test: PASS; run `cargo xtask gates codegen` locally if `cargo-show-asm` is installed, else note it for the CI: the normal instantiation's budgets unchanged.

- [ ] **Step 5: The book**: `r[vm.activation.evaluation-checked]` in `vm-invariants.md` beside the `evaluation-*` rules -- a checked evaluation runs no machine code and writes no object made before it. Commit `feat: a checked evaluation runs in an interpreted run loop of its own`.

### Task 3: The writes a checked evaluation refuses

**Files:**
- Create: `crates/ns-runtime/src/interpreter/checked.rs`
- Modify: the checked arms of `vm.rs` (`InitializeSlot`, `InitializeSlotProvisionally`, `StoreVector`, `StoreOuterLocal`, `SendMirror`), `interpreter/slots.rs` (a slot setter), the fast-path leaves `act` runs
- Test: `crates/ns-runtime/tests/debugger_checked_evaluation.rs`

**Interfaces:**
- Consumes: `AllocationMarks`, `SIDE_EFFECT` (Task 2); `Effect`, `Written` (Task 1).
- Produces: `pub(crate) fn allows_store(mutator: &Mutator, target: ObjectReference) -> Result<(), Signal>`, `pub(crate) fn allows_row(mutator: &Mutator, primitive: Primitive, subject: Value, reported: &str) -> Result<(), Signal>`, `pub(crate) fn allows_outer_store(mutator: &Mutator, activation: ActivationReference) -> Result<(), Signal>` in `interpreter/checked.rs`. A refusal ends the evaluation as `abort` does, its answer the error `SIDE_EFFECT` + what.

  The rules: a store into an object passes when `made_since`; a store into another activation's registers passes when the activation lies above the evaluation's base; a row passes when its class is `Pure`, `HeapRead`, `Control` or `Input`, or `HeapWrite` with `NewObjects`, or `Subject` with a subject `made_since`, or `IdentityHash` (Task 4 checks the draw itself); `Output`, `Reflective` and `Resource` rows are refused.

- [ ] **Step 1: Write the failing tests:**
  - `a_hover_assigning_the_stopped_frames_local_is_refused` (`x:: 3` refused, `x` unchanged after).
  - `a_block_in_the_hover_assigning_its_own_local_passes` (`[:y | | z | z:: y. z] value: 4` answers 4).
  - `a_hover_writing_an_old_array_is_refused` (`array at: 1 put: 0` refused, the element unchanged).
  - `a_hover_printing_is_refused` (`Transcript show:` through `platform transcript`, refused, nothing printed).
  - `a_hover_setting_a_slot_of_an_old_object_is_refused` (a setter send).
  - `an_unchecked_evaluation_still_writes` (the same expressions with `checked: false` change the program, as today).

- [ ] **Step 2: Run them:** FAIL. **Step 3: Implement** `checked.rs` and its calls in the checked arms only. **Step 4: Run:** PASS.

- [ ] **Step 5: Commit** `feat: a checked evaluation refuses writes to objects made before it`.

### Task 4: Temporaries, identity hashes and collections

**Files:**
- Modify: `crates/ns-runtime/src/heap.rs` (the identity hash's draw), the safepoint's collection decision in `vm.rs` (`take_safepoint`), `interpreter/checked.rs`
- Test: `crates/ns-runtime/tests/debugger_checked_evaluation.rs`

- [ ] **Step 1: Write the failing tests** of the Review Focus:
  - `a_getter_filling_a_builder_answers_in_a_hover` (a method building a `StringBuilder` and a `List` of three elements answers their text).
  - `a_lazy_slot_first_read_in_a_hover_is_refused_and_stays_empty` (an unchecked read afterwards runs the initializer once).
  - `a_hover_needing_a_collection_is_refused_and_the_program_goes_on` (allocates ~100 MB of Arrays; refused with `SIDE_EFFECT` + `"it allocates too much"`; continuing the program runs to its end with its golden output).
  - `an_identity_hash_drawn_in_a_hover_is_refused` (an object without a hash: refused; the program's next drawn hash is the one it draws without the hover) and `an_identity_hash_already_drawn_answers_in_a_hover`.

- [ ] **Step 2: Run them:** FAIL. **Step 3: Implement**: the draw in `heap.rs` asks the checked evaluation's marks, when one runs, and refuses for an object not `made_since` (a flag on the cold path of the first draw only); a safepoint that would collect while a checked evaluation runs ends it refused instead, then collects as it would have. **Step 4: Run:** PASS.

- [ ] **Step 5: Commit** `feat: a checked evaluation keeps temporaries, identity hashes and collections apart`.

### Task 5: The DAP agent, the plugin and the documents

**Files:**
- Modify: `crates/ns-cli/src/debug/evaluation.rs` (`checked: context == "hover"`), `crates/ns-cli/src/mcp/` (the MCP server's `debug_evaluate` passes `checked: false`, unchanged), `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/debugger/NewspeakEvaluator.kt` (a hover sends `context: "hover"`, and `getExpressionInfoAtOffsetAsync` takes any identifier when side effects are not allowed, since the evaluation is now checked)
- Docs: `docs/design/debugger.md` ("Evaluation": the checked mode, decision 8's hover), `docs/design/core-library.md` ("The VM mirror is the whole Rust boundary": the classes), `docs/design/execution.md` (the checked run loop beside "Keeping the hot path in registers"), `docs/RUNTIME-COMPARISON.md` and its document (the entry removed, the others moved up), `docs/PROGRESS.md` (the table and an entry), `CLAUDE.md` (`ns-runtime`'s debugger sentence: a hover's evaluation checked)
- Test: `crates/ns-cli/tests/debug_adapter.rs`, the plugin's `dapSessionTest`

- [ ] **Step 1: Write the failing tests:** `a_hover_evaluate_is_checked` in `debug_adapter.rs` (an `evaluate` with `context: "hover"` of `array at: 1 put: 0` answers an error starting with `SIDE_EFFECT`; the same with `context: "repl"` writes); a plugin test that a hover sends `context: "hover"`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement.** **Step 4: Run:** PASS; `cargo xtask gates commit` (it runs the plugin's tests).
- [ ] **Step 5: The documents** as listed, in the present tense; then `cargo xtask spec`. Commit `feat: the editor's hover evaluates checked` and `docs: …` as one or two commits.
