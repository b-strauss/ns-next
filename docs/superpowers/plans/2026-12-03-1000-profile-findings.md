# The profile's findings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the causes the `profile` trace category found for what leaves machine code in CD, Richards, Splay, Havlak, DeltaBlue, Json, NBody and Mandelbrot: the refused private nested-class accessor and the abandonment cascade it starts, the mirror method leaves of rows that recur without a stub, the initializer leaf deciding "nothing to run", literals made at every evaluation, and `whileTrue:` loops whose blocks declare temporaries.

**Architecture:** Five decisions taken with the user on 2026-12-03, in their order: a guarded stub for a nested class's accessor on a private or `super` chain, modelled on `targets.rs`'s `emit_guarded_accessor`; an exit budget charged only for exits the body causes itself; row stubs (`RowStub`) for the recurring mirror rows, first `value:sameAs:ifFail:`, and the optimizing tier expressing `Value>>=` for a `nil`, `true` or `false` receiver; a cell for the initializer decision keyed by the class's application, then each literal's object made once; and the bytecode compiler inlining blocks with temporaries. Each stub decides exactly what its leaf or the interpreter decides, or declines to it; nothing is a second interpreter.

**Tech Stack:** Rust 1.100, edition 2024 (`ns-runtime`, `ns-cli`); the macro assembler's idioms over the x64 and AArch64 encoders; the specification's book under `docs/spec/`.

**Spec:** `.temp/profile-findings-diagnosis.md` (every cause with file:line, its candidate fixes and prior art; raw readings in `.temp/profile-findings-readings/`, the Splay driver in `splay-driver/`), and the user's decisions of 2026-12-03:

1. A guarded nested-class stub for private and `super` chains, so that a lexical or `super` send of a private nested class's name gets a machine-code path instead of the refusing stub (`jit::stub_entry` answers `None` for those chains today).
2. Exit-budget policy (b): only exits a body causes itself count against its exit budget; a refusal at a call whose cause is the callee -- no machine entry, the refusing stub, a prologue refusal the callee's state caused -- does not count against the caller. The exit itself stays.
3. Row stubs for mirror rows that have none and recur across the benchmarks, first `value:sameAs:ifFail:` (deciding as `constant_identity` does, falling back to the leaf for futures and same-class objects), and the optimizing tier expressing `Value>>=` (`plan::expressed`); then Object's `==`, `symbol =`, `collectionSize`/`stringSize`/`string at:` and the `SmallInteger` bit operations, each with the profile reading that motivates it.
4. A cache for the initializer decision (an initializer cell keyed by the class's application), then literals made once (§5.1.5: string literals are canonicalized value objects; identity is unobservable for a `Value`; Symbol literals likewise).
5. Blocks with temporaries inlined, so that `whileTrue:` loops with block temporaries are inlined as the canonical compiler inlines them.

## Global Constraints

- CLAUDE.md's invariants on machine code hold for every stub and template added: a stub does what `Mutator::act_with_base` does for its target and nothing more (`r[vm.machine.stub-acts-as-interpreter]`), declines before it writes (`r[vm.machine.decline-before-write]`), a cell's every word is a copy of its entry (`r[vm.machine.cells-follow-entries]`), no file under `jit/` but `macro_assembler.rs` names an architecture's registers, a new register need is a named role, and machine code holds no handle (`r[vm.machine.code-holds-no-handle]`).
- A cache records what the lookup decided; it never decides (`r[vm.dispatch.cache-records-lookup]`, `r[vm.dispatch.key-covers-every-dependency]`); a cell holds no handle.
- `vm.rs` holds no dispatch logic; a decision the interpreter makes stays in `interpreter/`, widened to `pub(crate)` where machine code's leaf needs it.
- Compiling an already-resolved module can never raise a `NewspeakError` (`r[vm.compiler.total]`); both lowerings stay alike in what a program observes, and the reference lowering stays the oracle.
- Program outcomes are pinned: a golden's `.toml` changes only when the new output is established right; a new golden is recorded with `NS_NEXT_NO_JIT=1`.
- `r[vm.machine.tracing-changes-nothing]`: no decision depends on whether the profile counts; the exit-budget classification of Task 2 runs whether the category is on or off.
- Every encoding constant of `ns-assembler` a task needs is a named, sourced `const`; no new external dependency.
- A commit that changes observable behaviour, a format or an invariant changes its rule in `docs/spec/` in the same commit; each new test names its rules (`// spec: <rule>` above `#[test]`, `rules = [...]` in a golden's `.toml`).
- Names written out; comments explain decisions; never `{:?}` a `Value`; tests use a local `expect_ok`; an inline module is an `indoc! {"…"}`; `.ns` files formatted with `cargo run -p ns-analyzer -- fmt <paths>`.
- Every commit ends with the session's `Co-Authored-By` and `Claude-Session` lines; this branch is `feature/profile-findings`; nothing is pushed without the user's word.

**The gates each task names** (CLAUDE.md, "The gates"):

- **G-commit:** `cargo xtask gates commit` (formatting, clippy warning-free, the suite with every golden under both lowerings, the doctests, `cargo xtask spec`, the corpus parse, the plugin's checks).
- **G-codegen:** `cargo xtask gates codegen` -- every budget of `xtask/src/codegen.rs` holds, for a task that touches the interpreter's send, push, return or `LoadLiteral` path.
- **G-stress(<modes>):** `cargo xtask gates stress --only "stress <MODE>"` for each mode named, one after another, each log in `.temp/stress-<MODE>.log`; the full `stress` group runs in the CI at the pull request (`stress-optimized`) and nightly.
- **G-reading:** `cargo xtask shipped-code`, `cargo build --release -p ns-cli`, then `target/release/ns-next run --trace=profile benchmarks/are-we-fast-yet/newspeak -- <Name>` (and for Splay `target/release/ns-next run --trace=profile .temp/profile-findings-readings/splay-driver`), stderr into `.temp/profile-findings-readings/after-task-<N>/<Name>.profile`; the task's commit message body and its `execution.md` paragraph quote the before (the diagnosis's figure) and the after.
- **G-interim:** the `measuring-performance` skill's interim measurement (point 4): one pinned build of `master` and one of the branch, `bench --iterations 15`, three rounds, the micro sources the change can move and the motivating Are We Fast Yet program at `--iterations 3`, the timed processes pinned to the performance cores; reported in the task's `execution.md` paragraph as interim.

## Review Focus

- **A guarded nested-class stub after an install or a bulk forward.** An enclosing object `become:`-forwarded, or its class re-applied by an install, after the cell recorded its guard: the stub must take the hidden slot only for a receiver whose header guard is the recorded one, decline a `nil` or creation-in-progress slot, and the class read must be the one `nested::nested_class` answers (Task 1's `a_private_nested_class_after_a_forward_is_the_interpreter_s`).
- **A row stub deciding identity for a future.** `nil = aFuture`, `aFuture == nil`, `x == x` with `x` a future, and `UndefinedObject new = nil`: the stub falls back to the leaf, which forces the future and compares its value (§6.3.2), and never answers `false` for a future whose value is `nil` (Tasks 3, 4 and 5's `…_for_a_future_…` tests).
- **The budget change hiding a pathological exit loop.** A body whose own instruction exits on every turn is still abandoned at `EXIT_BUDGET`, and a caller of a callee refused for its own reasons is not left exiting forever where the interpreter would run faster (Task 2's `a_body_that_exits_on_its_own_is_still_abandoned` and the open question below).
- **An initializer cell stale after an edit.** An install that changes a class's superclass clause, re-parents in place or makes the superclass's level run code where it ran none: the next instantiation runs the new initializer, never the cell's old "passes" (Task 8's `an_install_that_gives_the_superclass_an_initializer_is_seen`).
- **Block-temporary inlining with a non-local return or a capturing block.** A loop body's temporary captured by a block made in it keeps one variable per evaluation (`r[semantics.literal.block]`, "Its temporaries are fresh at each invocation"), a temporary read before it is written in a later evaluation reads `nil`, and a `^` inside the inlined body returns from the home method (Task 10's goldens).

---

### Task 1: A guarded stub for a nested class's accessor on a private or `super` chain

Motivating reading: CD, one iteration -- 3,702 compiled, 3,657 abandoned, 3,629 revived; `push-refused:refusing receiver={CD}` 174,835 (`{CD/Vector2D>>minus:} at=0` alone 12,424), the abandonment spreading to `RedBlackTree` and `Closure>>whileTrue:`. With the classes made public in a scratch copy: 0 abandoned, 2.69 s against 0.95 s (indicative).

**Files:**
- Modify: `crates/ns-runtime/src/interpreter/inline_cache.rs` (`Target::NestedClass` gains the recorded guard; `chain_start_word`, `decide_at`'s nested-class arm at ~1935, `act`'s rebuild at ~2047), `crates/ns-runtime/src/interpreter/inline_cache/verify.rs`, `crates/ns-runtime/src/jit/targets.rs` (the guarded nested-class stubs beside `guarded_getters`, `AccessorEntries::guarded_nested_classes`), `crates/ns-runtime/src/jit/mod.rs` (`stub_entry`'s `Stubbed::NestedClass` arm for `Chain::Private | Chain::Super`), `docs/spec/vm-invariants.md`, `docs/design/execution.md` ("Sends in machine code", the stubs' list), `docs/design/dispatch.md` if it lists the nested-class entry's words
- Test: `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/nested_classes.rs`, `goldens/runtime/jit/private_nested_class_in_machine_code.ns` (+ `.toml`)

**Interfaces:**
- Produces: `Target::NestedClass { mixin, field, level, chain, recorded_guard: DispatchId }`, `recorded_guard` the dispatch id a receiver must have for `field` to be its own -- on a private chain the guard `decide_at` checks today (`receiver_has(key.guard)`), on a `super` chain the running class's instances' id -- and `DispatchId::NONE` where none was verified; `chain_start_word` puts it above the chain start for nested-class targets as it does for slot targets.
- Produces: `fn emit_guarded_nested_class(macro_assembler: &mut MacroAssembler, registers: [Register; 3], decline: Label, act: Label)` in `targets.rs`: `emit_guarded_accessor`'s guard compare (cell 0, receiver no object, recorded `NONE`, guard differs: go on to `act`), then the public nested-class stub's checks and load, declining a `nil` slot and a creation underway; `AccessorEntries::guarded_nested_classes: Vec<u32>`, one per `NESTED_CLASS_STUBS` field, as `nested_classes`.

- [ ] **Step 1: Write the failing tests.**
  - `tests/profile.rs`, `a_private_nested_class_s_accessor_runs_in_machine_code` (`// spec: vm.machine.stub-acts-as-interpreter`): a module with `private class Point = (...)` whose method `twice` sends `Point x: 1 y: 2` in a 2,000-turn loop; the profile holds no `push-refused:refusing` and no `abandoned` compile event for `twice`.
  - Same file, `a_super_chain_nested_class_runs_in_machine_code`: the class reached through `super Inner` from a subclass, the same assertions.
  - `tests/nested_classes.rs`, `a_private_nested_class_after_a_forward_is_the_interpreter_s` (`// spec: vm.dispatch.slot-guard-checked`, `vm.dispatch.nested-cache-slot-relooked`): the enclosing object forwarded by `become:` to an instance of another application after the cell is warm; the next send answers the class `nested::nested_class` answers under `NS_NEXT_NO_JIT`, and a first access to a not-yet-made class in machine code makes it through the interpreter (class identity compared across two accesses).
  - The golden: a private nested class reached at depth 1 from a nested class's method and through `super`, printed results; recorded with `NS_NEXT_NO_JIT=1`; `rules = ["semantics.class.per-enclosing-object", "runtime.implicit-receiver"]`.
- [ ] **Step 2: Run** `cargo nextest run -p ns-runtime --test profile --test nested_classes` → the two profile tests FAIL (`push-refused:refusing` counted, the body abandoned).
- [ ] **Step 3: Implement** the `Interfaces` above; `stub_entry` answers the guarded stub for `Chain::Private | Chain::Super`, `act` past the stubs' fields, and keeps `None` for the `doesNotUnderstand:` chains.
- [ ] **Step 4: Run** the tests → PASS; `cargo nextest run -p ns-runtime --test inline_caches --test jit`.
- [ ] **Step 5: Spec and docs.** `r[vm.dispatch.slot-guard-checked]`'s list of accesses names "a nested class's hidden slot read by a private or `super` chain's stub"; `execution.md`'s stub list gains the guarded nested-class stub; `docs/runtime-comparison/inlined-lexical-sends-past-depth-zero.md`, "Where ns-next stands", says that baseline code now calls a private nested class's accessor at any depth through the guarded stub, and quotes CD's reading as the first count of lexical sends past depth 0 in a hot loop.
- [ ] **Step 6: G-reading** (CD, Havlak), **G-interim** (CD, `bench_new*`), **G-stress(JIT, EXIT, CACHES, INSTALL, MOVES)**, **G-commit**; commit `perf: a private or super nested class's accessor runs in machine code`.

### Task 2: Only a body's own exits spend its exit budget

Moved behind the transition topic (user, 2026-12-03): implemented as 719a7fa6/6b9a1cce, reverted, recorded in OPEN-WORK.

Motivating reading: Havlak -- 147 abandoned, 147 revived, 391,640 abandoned entries, started by `push-refused:accessor receiver={Som/IdentityDictionary}` (387 and 305) while a new `IdentityDictionary`'s `IdentityEntry` class is not made yet; CD's cascade, in which callers of an abandoned callee are refused through the refusing stub and abandoned in turn.

**Files:**
- Modify: `crates/ns-runtime/src/jit/mod.rs` (`EXIT_BUDGET`'s doc comment, `ExitCircumstances`, `exit_counts`, `resumption_after_exit`, `declined_stub` made available outside the profile), `crates/ns-runtime/src/interpreter/inline_cache.rs` (`entry_called_at`, if it needs the target's kind), `docs/design/execution.md` ("Exits, abandonment and the code zone"), `docs/spec/vm-invariants.md` (the glossary's "abandoned" sentence if the policy is stated there)
- Test: `crates/ns-runtime/src/jit/mod.rs`'s `exit_counts` unit tests (~10986), `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/jit.rs`

**Interfaces:**
- Produces: `ExitCircumstances::refused_for_its_callee: bool`, set in `resumption_after_exit` for a `MachineExit::PushRefused` whose refuser, read from the site's cells after the exit (`declined_stub`'s reading without the profile's note), is the refusing stub naming a callee abandoned, exiting at once or refused, or a nested-class accessor stub that declined for a class not made yet; `exit_counts` answers `false` for it, beside `refused_for_an_uncompiled_callee`. The classification is a cold function, `fn refused_for_its_callee(mutator: &Mutator<'_>, activation: ActivationReference, program_counter: u32) -> bool`, the same whether the profile counts or not. The prologue's refusals the callee's state causes are already exempt (`refused_for_a_request`, `refused_for_its_inlining`); a prologue refusal at the depth limit or the stack's room without a request is the program's depth and keeps counting.

- [ ] **Step 1: Write the failing tests.**
  - `exit_counts`' unit test: `!exit_counts(refused, ExitCircumstances { refused_for_its_callee: true, ..plain })`, and an `exit:reexecute` with it set still counts.
  - `tests/jit.rs`, `a_caller_of_an_abandoned_callee_is_not_abandoned` (`// spec: vm.machine.stub-acts-as-interpreter` or the rule Step 5 names): a callee forced to exit on every call (a `Float` row that declines on every turn, as the existing abandonment tests do) is abandoned; its caller's body stays compiled after 10,000 calls (the JIT's state for the caller's body, read as the existing abandonment tests read it).
  - Same file, `a_body_that_exits_on_its_own_is_still_abandoned`: an exit at the body's own instruction on every turn abandons it at `EXIT_BUDGET`, as today.
  - `tests/profile.rs`, `a_nested_class_made_per_enclosing_object_abandons_nothing`: Havlak's shape (an object whose nested class is made per instance, 500 instances in a loop); the profile's compile events hold no `abandoned`.
- [ ] **Step 2: Run** → the three behaviour tests FAIL.
- [ ] **Step 3: Implement** the `Interfaces`; the existing `DECLINING` profile test's comment and assertions follow the open question's answer (below).
- [ ] **Step 4: Run** the tests and `cargo nextest run -p ns-runtime --test profile --test jit` → PASS.
- [ ] **Step 5: Spec and docs.** `EXIT_BUDGET`'s doc comment states the new policy and why (a callee abandoned for its own reasons no longer drags its callers down); `execution.md`'s "Exits, abandonment and the code zone" likewise, with Havlak's and CD's readings before and after; if `docs/spec/vm-invariants.md` states which exits count (it names abandonment only in its glossary today, line ~221), the statement changes in the same commit.
- [ ] **Step 6: G-reading** (Havlak, CD), **G-interim** (Havlak, CD), **G-stress(JIT, EXIT, ZONE, OPTIMIZE, DEOPT)**, **G-commit**; commit `perf: a refusal the callee caused spends no exit budget of the caller's`.

> **Decided by the user (2026-12-03), (i):** every refusing-stub refusal is exempt -- transient and permanent alike; the caller stays compiled and exits only at that send. The question was: whether a refusing stub named for a target machine code never runs -- a `doesNotUnderstand:` handler, a row whose `MachineCall` is `Exit`, a primitive that is not leaf-safe -- is "caused by the callee". (i) Yes, every refusing-stub refusal is exempt, as the decision reads: such a caller stays compiled and exits on every call of that send for good (the `DECLINING` profile test's body is then never abandoned). (ii) Only refusals whose cause can pass -- a callee abandoned, exiting at once or not compiled, a nested class not made yet -- are exempt; a refusal for the target's kind still counts, so a loop calling a `doesNotUnderstand:` handler ends interpreted as today. (iii) Exempt from `EXIT_BUDGET` but counted on a second, larger budget of their own.

### Task 3: A row stub for `value:sameAs:ifFail:`

Motivating reading: Richards `--timed --warm-up 2000 --measure 2000`: `mirror-method:value:sameAs:ifFail:` 48,283,881, all at `{Value>>==} at=0 receiver={UndefinedObject}`; Splay's driver 4,827,486 (1.21 M at `SplayTree>>splay:` at=83); CD (public) 0.43 M.

**Files:**
- Modify: `crates/ns-runtime/src/builtins/primitive.rs` (the row `stubbed(RowStub::ConstantIdentity)`, `RowStub::ConstantIdentity`), `crates/ns-runtime/src/jit/targets.rs` (`emit_row_stub`'s arm), `crates/ns-runtime/src/jit/macro_assembler.rs` (an idiom testing a word against the three constants and comparing a heap object's dispatch id against a constant's, beside `jump_if_identity_undecided` at ~2547 and `jump_if_future` at ~2572), the machine words or roles that give the stub the three constants' words and their classes' dispatch ids, `crates/ns-runtime/src/trace_events/profile.rs` (`DeclinedStub::Row`'s doc), `docs/spec/vm-invariants.md`, `docs/design/execution.md`
- Test: `crates/ns-runtime/tests/jit.rs`, `crates/ns-runtime/tests/profile.rs`, `goldens/runtime/jit/constant_identity_in_machine_code.ns` (+ `.toml`)

**Interfaces:**
- Produces: `RowStub::ConstantIdentity`, whose stub decides as `builtins/value.rs`'s `constant_identity` and `interpreter/future.rs`'s `declines_for_a_future`: a receiver that is not `nil`, `true` or `false` goes on to the row's mirror method stub; an argument the same word answers `true`; another of the three answers `false`; an argument object that is a future, or whose dispatch id is the receiver's class's (an `UndefinedObject new`, which `=` answers `true` for, `Kernel.ns:2179-2183`), goes on to the mirror method stub; every other answers `false`.
- Produces: the rule `r[vm.machine.row-stub-as-leaf]` in `docs/spec/vm-invariants.md`, beside `r[vm.machine.float-rows-as-leaf]`: every row stub answers what its row's leaf answers for the cases it takes and goes on to the row's leaf for every other, before it writes anything. Tasks 5 to 7 cite it.

- [ ] **Step 1: Write the failing tests.**
  - `tests/profile.rs`, `nil_compared_in_a_loop_calls_no_leaf` (`// spec: vm.machine.row-stub-as-leaf`): `nil == x` and `nil = x` in a 2,000-turn loop over `x` in `nil`, `3`, an object; the profile counts no `mirror-method:value:sameAs:ifFail:` once the loop's body is compiled (assert below 50).
  - `tests/jit.rs`, `constant_identity_answers_as_the_leaf_for_a_future` (Review Focus): `nil = f`, `nil == f`, `true = f` with `f` a future whose value is `nil`, `true`, `3`; `nil = UndefinedObject new`; each answer equal to the same program's under `NS_NEXT_NO_JIT` (the existing tier-comparison helper of `tests/jit.rs`).
  - The golden: the cases above printed; recorded with `NS_NEXT_NO_JIT=1`; `rules = ["semantics.literal.boolean-and-nil", "runtime.vm-mirror"]` (check the identity rule's id in `docs/spec/language/semantics.md` and name it too).
- [ ] **Step 2: Run** → the profile test FAILS.
- [ ] **Step 3: Implement** the `Interfaces`; the constants' words and dispatch ids are read the way the existing stubs read builtin words (no handle in code).
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Spec and docs:** the new rule; `execution.md`'s row stubs paragraph lists `ConstantIdentity`.
- [ ] **Step 6: G-reading** (Richards, Splay driver), **G-interim** (Richards, Splay driver), **G-stress(JIT, EXIT, OPTIMIZE, DEOPT, MOVES)**, **G-commit**; commit `perf: a row stub for comparing nil, true and false`.

### Task 4: The optimizing tier expresses `Value>>=` for `nil`, `true` and `false`

Motivating reading: Richards' 18 optimized copies inline `Value>>==` at 20+ sites and decline its `=` as `declined-no-body … reasons=not-expressed:N`; Splay's `splay:` `not-expressed:3`.

**Files:**
- Modify: `crates/ns-runtime/src/jit/optimizing/tree.rs` (`ReceiverFacts` gains the flag), `crates/ns-runtime/src/jit/optimizing/plan.rs` (`expressed`, ~938), `crates/ns-runtime/src/jit/optimizing/build.rs` (`expressed_primitive`, ~1783), `crates/ns-runtime/src/jit/optimizing/graph.rs` and `emit.rs` (the node, beside `Node::IdentityCompare` at `emit.rs` ~850), `docs/spec/vm-invariants.md`, `docs/design/execution.md` ("Inlining")
- Test: `crates/ns-runtime/src/jit/inlining_tests.rs`, `crates/ns-runtime/tests/profile.rs`

**Interfaces:**
- Consumes: Task 3's decision, the same cases.
- Produces: `ReceiverFacts::constant: bool` -- the guard is `UndefinedObject`'s, `True`'s or `False`'s -- and `expressed(Primitive::Value(ValuePrimitive::SameAs), receiver)` answering `receiver.constant`; the node is `Node::IdentityCompare` with a `constant_receiver` variant whose undecided path (a future, or an argument of the receiver's class) is the send, through `jump_if_identity_undecided`.

- [ ] **Step 1: Write the failing tests.** `inlining_tests.rs`, `nil_equals_is_expressed_after_value_identity_is_inlined` (`// spec: vm.machine.row-stub-as-leaf`): a hot method doing `nil == x` optimized; its plan's outcome holds no `not-expressed` and its `Value>>==` site inlines to a compare (the plan's recorded outcome, as the neighbouring tests read it); `the_constant_compare_goes_to_the_send_for_a_future`: the same with a future argument answers as the interpreter.
- [ ] **Step 2: Run** → FAIL (`not-expressed`).
- [ ] **Step 3: Implement** the `Interfaces`.
- [ ] **Step 4: Run** → PASS; `cargo nextest run -p ns-runtime inlining`.
- [ ] **Step 5: Docs:** `execution.md`, "Inlining", names `Value>>=` among the expressed rows; the rule of Task 3 names optimized nodes as `r[vm.machine.float-rows-as-leaf]` does.
- [ ] **Step 6: G-reading** (Richards with `--trace=profile,optimize,inlining`), **G-interim** (Richards), **G-stress(OPTIMIZE, DEOPT, INVALIDATE)**, **G-commit**; commit `perf: optimized code compares nil, true and false inline`.

### Task 5: Row stubs for Object's `==` and `symbol =`

Motivating reading: `object:identicalTo:` CD (public) 0.48 M, DeltaBlue 0.57 M, Json 3,126 (`Vector>>append:` at=2); `symbol:equals:` DeltaBlue 2.11 M (`EqualityConstraint>>execute` at=4, 1.25 M), CD (public) 0.72 M.

**Files:**
- Modify: `crates/ns-runtime/src/builtins/primitive.rs` (rows `object:identicalTo:ifFail:` ~1176 and `symbol:equals:ifFail:` ~1636 `stubbed`, `RowStub::Identical`, `RowStub::SymbolEquals`), `crates/ns-runtime/src/jit/targets.rs`, `docs/design/execution.md`
- Test: `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/jit.rs`, a golden under `goldens/runtime/jit/`

**Interfaces:**
- Produces: `RowStub::Identical` -- the same word answers `true`; otherwise a future on either side (`jump_if_identity_undecided`) goes on to the leaf; else `false`. `RowStub::SymbolEquals` -- decided exactly as the row's leaf decides for a Symbol receiver (read the leaf: the same word `true`, an argument that is a Symbol and another word `false`, which symbols' canonicity makes sound), every other argument to the leaf.

- [ ] **Step 1: Write the failing tests:** `identity_and_symbol_equality_call_no_leaf` (profile, `// spec: vm.machine.row-stub-as-leaf`), no `mirror-method:object:identicalTo:ifFail:` and no `mirror-method:symbol:equals:ifFail:` in a compiled loop; `identity_answers_as_the_leaf_for_a_future` and `symbol_equals_a_string_as_the_leaf` (`#abc = 'abc'` and its converse, under both tiers alike).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: G-reading** (DeltaBlue, CD, Json), **G-interim** (DeltaBlue), **G-stress(JIT, EXIT, MOVES, OPTIMIZE)**, **G-commit**; commit `perf: row stubs for identity and symbol equality`.

### Task 6: Row stubs for sizes and a string's element

Motivating reading: `collectionSize:` Havlak 7.53 M (`Vector>>append:` at=13, 1.76 M), NBody 1.75 M, DeltaBlue 0.60 M; `stringSize:` Json 26,418 and `string:at:` 25,818 (`JsonParser>>read` at=51, at=59).

**Files:**
- Modify: `crates/ns-runtime/src/builtins/primitive.rs` (rows `collectionSize:ifFail:` ~1660, `stringSize:ifFail:` ~1580, `string:at:ifFail:` ~2121; `RowStub::CollectionSize`, `RowStub::StringSize`, `RowStub::StringAt`), `crates/ns-runtime/src/jit/targets.rs`, `crates/ns-runtime/src/jit/macro_assembler.rs` (a format's element count read from the header, if no idiom gives it), `docs/design/execution.md`
- Test: `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/element_access.rs`, a golden

**Interfaces:**
- Produces: the three stubs, each taking only the receiver formats its leaf takes first (an Array's pointer words, a String's code points as the heap lays them out, the in-range `SmallInteger` index for `at:`) and going on to the leaf for every other receiver and index; `StringAt` answers the element as the leaf builds it (a character value, never an allocation; if the leaf allocates, the stub goes on to it).

- [ ] **Step 1: Write the failing tests:** `sizes_and_string_elements_call_no_leaf` (profile, `// spec: vm.machine.row-stub-as-leaf`); in `element_access.rs`, `string_at_answers_as_the_leaf_at_every_bound` (index 0, 1, size, size + 1, a `LargeInteger`, a non-integer; an empty string; a string of code points above 255), compared with `NS_NEXT_NO_JIT`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: G-reading** (Havlak, NBody, Json), **G-interim** (Havlak, NBody), **G-stress(JIT, EXIT, MOVES, SCAVENGE, OPTIMIZE)**, **G-commit**; commit `perf: row stubs for a collection's and a string's size and a string's element`.

### Task 7: Row stubs for the `SmallInteger` bit operations

Motivating reading: Mandelbrot `shiftLeft:` 563,247 (`[] in mandelbrot:` at=95), `bitXor:` 70,498; Havlak `bitAnd:` 1.83 M, `shiftRight:` 1.41 M, `bitXor:` 1.41 M; Richards (timed) `bitAnd:` 1.32 M, `bitXor:` 0.66 M; RichardsTon80 `bitAnd:` 12,664, `bitOr:` 4,728; Splay 1.6 M together.

**Files:**
- Modify: `crates/ns-runtime/src/builtins/primitive.rs` (rows `integer:bitAnd:ifFail:` ~1942, `integer:bitOr:ifFail:` ~2014, `integer:bitXor:ifFail:` ~2030, `integer:shiftLeft:ifFail:` ~2046, `integer:shiftRight:ifFail:` ~2070; `RowStub::IntegerBits(IntegerBitOperation)`), `crates/ns-runtime/src/jit/targets.rs`, `crates/ns-runtime/src/jit/macro_assembler.rs` (shift idioms with an overflow test, if absent), `crates/ns-assembler/src/{x64.rs,aarch64.rs}` only if an instruction is missing (named, sourced constants), `docs/design/execution.md`
- Test: `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/builtins_boolean_numbers.rs`, a golden

**Interfaces:**
- Produces: `pub enum IntegerBitOperation { And, Or, Xor, ShiftLeft, ShiftRight }` and one stub per row: both operands `SmallInteger`s, the three logical operations on the tagged words; `ShiftLeft` only for a non-negative count whose result stays in the `SmallInteger` range, `ShiftRight` for a non-negative count (a count past the word's width answering 0 or -1 as the leaf does); every other case -- a `LargeInteger`, a negative count, an overflow -- goes on to the leaf.

- [ ] **Step 1: Write the failing tests:** `bit_operations_call_no_leaf` (profile, `// spec: vm.machine.row-stub-as-leaf`); `bit_operations_answer_as_the_leaf_at_the_edges`: each operation on 0, -1, the largest and smallest `SmallInteger`, a `LargeInteger`, shift counts 0, 1, 61, 62, 63, 64, 200 and -1, compared with `NS_NEXT_NO_JIT`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: G-reading** (Mandelbrot, Havlak, Richards), **G-interim** (Mandelbrot, Havlak), **G-stress(JIT, EXIT, OPTIMIZE, DEOPT)**, the `aarch64` group only if the user asks, **G-commit**; commit `perf: row stubs for the SmallInteger bit operations`.

> **Decided by the user (2026-12-03):** `\` and `abs` join this task, and the optimizing tier expresses the bit operations (with `\` and `abs`), `collectionSize`/`stringSize` and `string at:` as nodes. The question was: whether `integer:modulo:ifFail:` (`\\`) and `integerAbsolute:ifFail:` (`abs`), which the diagnosis lists beside the bit operations (Bounce `abs` 1,426 and `\\` 396 in one iteration, Storage `\\` 4,095), join this task, wait for a profile that shows them hot, or go to OPEN-WORK. And whether the optimizing tier also expresses the bit operations, sizes and `string at:` as nodes (`plan::expressed`), or relies on the row stubs through the cell as it does today for unexpressed sends.

### Task 8: A cell for the initializer decision

Motivating reading: Splay's driver `initializer` 12,095,589 (`{Leaf initializer} at=0` 2,815,992 and `{Leaf class>>withTag:} at=1` 2,815,986; `Payload` 2.73 M twice; `Node` 0.50 M twice); Havlak 6.16 M (`Vector initializer` at=0 and `Vector class>>new:` at=1, 1.74 M each); CD (public) 6.2 M; DeltaBlue 0.43 M.

**Files:**
- Modify: `crates/ns-runtime/src/interpreter/instantiate.rs` (the decision taken apart into what the cell records -- the body or "passes" -- and its check, ~940-1035), `crates/ns-runtime/src/interpreter/inline_cache.rs` and `inline_cache/cells.rs` (the initializer cell and its invalidation with the send caches at an install), `crates/ns-runtime/src/jit/sends.rs` (`initialize`, ~820), `crates/ns-runtime/src/jit/baseline.rs` (~1636), `crates/ns-runtime/src/jit/leaves.rs` (`Leaf::Initializer` writes the cell), the open question's further files, `docs/spec/vm-invariants.md`, `docs/design/execution.md` ("Sends in machine code"), `docs/design/dispatch.md` ("3b — The caches")
- Test: `crates/ns-runtime/tests/vm_initializer.rs`, `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/inline_caches.rs`, a golden

**Interfaces:**
- Produces: `pub(crate) enum InitializerDecision { Enter { code: Rc<CompiledCode> }, Passes }`, what `enter_or_pass` answered with the selector and arity checks passed, recorded keyed by the application word of the class the instruction's class level names (`InitializeInstance`: the factory's receiver; `InitializeSuperclass`/`InitializeAppliedLevel`: the activation's current class); a hit runs the recorded decision, a miss runs today's decision and records it; a decision that raised an error is never recorded.
- Produces in machine code: the cell's guard compared with the class's application word inline; `Passes` writes the instance into `destination` with no leaf call; `Enter` calls the body's machine entry the cell names (or the miss stub), as a send's cell does; a miss calls today's `Leaf::Initializer`, which writes the cell.

- [ ] **Step 1: Write the failing tests.**
  - `tests/profile.rs`, `an_instantiation_in_a_loop_calls_no_initializer_leaf` (`// spec: vm.dispatch.cache-records-lookup`): Splay's `Leaf` shape (`class Leaf withTag: t = (| tag = t. |) ()` instantiated 2,000 times); the profile counts `initializer` below 50.
  - `tests/vm_initializer.rs`, `an_install_that_gives_the_superclass_an_initializer_is_seen` (Review Focus, `// spec: vm.dispatch.invalidation-after-change`): a warm cell for a class whose superclass passes; an install adds a slot initializer with an effect to the superclass; the next instantiation runs it.
  - Same file, `a_cell_keyed_by_application_tells_two_enclosing_objects_apart`: one nested class declared in two enclosing objects of different superclass applications (`r[semantics.class.per-enclosing-object]`), instantiated alternately at one site, each instantiation running its own superclass's initializer.
  - Same file, `an_arity_error_is_raised_after_the_cell_is_warm`: a `<:` clause or factory whose arity check fails for one class at a site warm for another raises the error the interpreter raises.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** the `Interfaces`, in the place the open question decides.
- [ ] **Step 4: Run** → PASS; `cargo nextest run -p ns-runtime --test vm_initializer --test instantiate --test inline_caches --test factory_send`.
- [ ] **Step 5: Spec and docs:** `r[vm.dispatch.cache-records-lookup]` and `r[vm.machine.cells-follow-entries]` name the initializer cell beside the send caches; if the cell is an operand of the instruction, the instructions' pages in `docs/spec/bytecode.md`, their wire and eight-byte encodings and `tests/opcode_tags.rs` change with it, a new tag never reusing an old one (`r[bytecode.wire.tag-assigned-once]`), and `regenerate_the_golden_fixture` rewrites `tests/fixtures/golden-image.bin`.
- [ ] **Step 6: G-reading** (Splay driver, Havlak, CD), **G-interim** (`bench_new*`, Splay driver, Havlak), **G-codegen**, **G-stress(JIT, EXIT, CACHES, INSTALL, INVALIDATE, MOVES, OPTIMIZE)**, **G-commit**; the `images` group by hand if the bytecode changed; commit `perf: the initializer decision cached by the class's application`.

> **Decided by the user (2026-12-03), (a):** a feedback slot per initializer instruction. The question was: where the initializer cell lives. (a) A feedback slot per initializer instruction, numbered among the body's sends: the interpreter's arm hits it too, it is vacated with every send cache at an install, but the three instructions gain an operand -- the bytecode's pages, its wire and compact encodings, the image and the golden fixture change. (b) A word pair among the body's machine-code data words (`JitState::write_body_words`): machine code alone benefits, nothing in the bytecode or the image changes, and the install must free or rewrite those words wherever it re-applies an application. (c) A per-mixin table keyed by the instruction's index, read by both tiers, outside the bytecode.

### Task 9: Each literal's object made once

Motivating reading: the `step` leaf at `LoadLiteral`: Splay's driver 5,632,009 (`{Leaf initializer}` at=1 and at=3, a String each, 2.8 M each), DeltaBlue 2.17 M (`EqualityConstraint>>execute` at=1, `LoadLiteral #forward`, 1.25 M), CD 2.0 M.

**Files:**
- Modify: `crates/ns-runtime/src/vm.rs` (`make_value`, ~3842, calling into `interpreter/`), `crates/ns-runtime/src/interpreter/mod.rs` (`new_string` ~3485, `new_symbol` ~3554; the literal's object looked up or made), the table under `crates/ns-runtime/src/heap/` (traced, bounded by `heap/limits.rs`'s growth limit as every table beside the space is), `crates/ns-runtime/src/jit/baseline.rs` (`allocated_literal` ~1222 and the `LoadLiteral` template ~1491: a load from the table with the step leaf as the miss), `crates/ns-runtime/src/interpreter/checked.rs` (a checked evaluation's first evaluation of a literal), `docs/spec/bytecode.md` (`r[bytecode.instruction.load-literal]` step 4: "a new `String` each time it runs" becomes the one `String` of the literal), `docs/design/execution.md`, `docs/design/memory.md` (the table)
- Test: `crates/ns-runtime/tests/vm.rs`, `crates/ns-runtime/tests/profile.rs`, `crates/ns-runtime/tests/debugger_checked_evaluation.rs`, `crates/ns-runtime/tests/image.rs`, a golden

**Interfaces:**
- Produces: `pub(crate) fn literal_object<'gc>(mutator: &mut Mutator<'gc>, code: &Rc<CompiledCode>, literal_index: usize) -> Value<'gc>` in `interpreter/`, answering the literal's one object (a String or a Symbol; the open question decides LargeInteger and boxed Float), made at its first evaluation; machine code reads the object's word from the table through an index the body's data words or the heap's machine words name, never an embedded handle; a body freed or reclaimed takes its rows with it.

- [ ] **Step 1: Write the failing tests.**
  - `tests/vm.rs`, `a_string_literal_is_one_object` (`// spec: bytecode.instruction.load-literal`, `semantics.literal.string`): `(1 to: 2) collect: [:index | 'abc']` answers two elements `==`; the same for a Symbol, which already holds and stays.
  - `tests/profile.rs`, `a_string_literal_in_a_loop_calls_no_step_leaf`: the profile counts `step` below 50 at the loop's `LoadLiteral`.
  - `tests/debugger_checked_evaluation.rs`, `a_checked_evaluation_of_a_new_literal_writes_nothing_outside_its_marks` (`// spec:` the checked evaluation's rule in `docs/spec/`, found by `grep checked docs/spec/vm-invariants.md`): a hover over a literal never evaluated before leaves the table as it was, or the evaluation is refused as a write would be.
  - `tests/image.rs`, `an_image_holds_no_literal_table`: an image built after literals were evaluated decodes, and the loaded program's literals are made afresh at first evaluation; the image bytes do not change with the table.
  - The golden: `'abc' == 'abc'` at one site in a loop, `#abc == #abc`, a literal's `identityHash` twice; recorded with `NS_NEXT_NO_JIT=1`.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** the `Interfaces`; confirm first, with a test, that no String operation mutates a String in place and that `may_be_forwarded` refuses a String (`builtins/reflection.rs:394`: a builtin class's instance is refused), so that one object per literal is unobservable.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Spec and docs:** `r[bytecode.instruction.load-literal]` as above; `memory.md` names the table, its roots and its limit; `execution.md` the template.
- [ ] **Step 6: G-reading** (Splay driver, DeltaBlue, CD), **G-interim** (Splay driver, DeltaBlue), **G-codegen**, **G-stress(JIT, EXIT, COLLECT, SCAVENGE, MOVES, ZONE)**, **G-commit**; commit `perf: each String and Symbol literal made once`.

> **Decided by the user (2026-12-03):** (a) a row per literal of a compiled body (no content-keyed table now; a checked evaluation makes a literal afresh and fills no row); (b) LargeInteger and boxed Float literals are made once in the same rows. The question was: (a) the table's key: a row per literal of a compiled body (an index load, rows reclaimed with the body's code id), or one weak table of strings by their code points, as the symbols are (`heap/symbols.rs`), which makes equal literals of different sites one object too but hashes at a miss; (b) whether `LargeInteger` and boxed `Float` literals, also `Value`s, are made once in the same table, or stay made at every evaluation.

### Task 10: Blocks with temporaries inlined

Motivating reading: CD's `RedBlackTree>>findNode:` and `treeAt:insert:` (`CD.ns:736`, `:752`), `[current notNil] whileTrue: [ | comparisonResult | … ]`: `Closure>>whileTrue:` at=1 and at=4, 4.7 M and 3.4 M sends; with the classes public, `cut` 0.35 M and `cut-frame` 0.92 M remain from the `^current` inside the real block.

**Files:**
- Modify: `crates/ns-runtime/src/compiler/control_flow.rs` (`as_inlinable_block`, ~55-70, and its doc comment), `crates/ns-runtime/src/compiler/lower.rs` (`lower_inline_block_body`, ~2396: the block's temporaries declared in the inlined scope, nilled or initialized at each evaluation, the immutable ones in `read_only_locals`), `crates/ns-runtime/src/compiler/capture.rs` (the inlined block's temporaries declared where the walk enters it), `crates/ns-runtime/src/compiler/reference.rs` (the `SendInlinable` marking follows the gate, so that the depth limit counts alike, `r[bytecode.instruction.send-inlinable]`), `crates/ns-runtime/src/debugger/metadata/` (the inlined temporaries named over their program-counter ranges), `docs/spec/vm-invariants.md`, `docs/design/compiler.md`, `docs/design/execution.md`
- Test: `crates/ns-runtime/tests/compiler.rs`, `crates/ns-runtime/tests/reference_lowering.rs`, `crates/ns-runtime/tests/debugger.rs`, goldens under `goldens/language/block/`

**Interfaces:**
- Produces: `as_inlinable_block` admitting a parameterless block with temporaries (subject to the open question for captured ones); `lower_inline_block_body` writing each temporary's initial value -- `nil`, or its initializer's -- at the start of every evaluation of the block; the rule `r[vm.compiler.inlined-temporaries-fresh]`: an inlined block's temporaries start afresh at each evaluation, and one a block made in it captures is a variable of that evaluation alone.

- [ ] **Step 1: Write the failing tests.**
  - `tests/compiler.rs`, `a_while_loop_with_block_temporaries_is_inlined` (`// spec: vm.compiler.inlined-temporaries-fresh`): the bytecode of `findNode:`'s shape holds no `MakeClosure` and no `SendPublic #whileTrue:`.
  - Goldens (`goldens/language/block/inlined_temporaries_*.ns`, recorded with `NS_NEXT_NO_JIT=1` from the current, not-inlining compiler, so that they pin today's semantics): a temporary read before its write in the second turn answers `nil`; `| t = turn * 2 |` initialized at each turn; a block made in the loop body capturing the temporary, the closures collected and evaluated after the loop, each seeing its own turn's value (Review Focus); `^current` from inside the inlined body returning from the method; an `ifTrue: [ | t | … ] ifFalse: [ | u | … ]` with both arms' temporaries; nested loops whose bodies declare the same name. `rules = ["semantics.literal.block", …]`.
  - `tests/debugger.rs`, `an_inlined_temporary_is_a_frame_variable`: stopped inside the loop body, the frame's variables name `comparisonResult` with its value.
  - `tests/reference_lowering.rs`: the depth limit is reached at the same depth under both lowerings for a recursion through such a loop.
- [ ] **Step 2: Run** → the bytecode and debugger tests FAIL; the goldens PASS (they pin today's outcome).
- [ ] **Step 3: Implement** the `Interfaces`.
- [ ] **Step 4: Run** → PASS, the goldens unchanged under both lowerings.
- [ ] **Step 5: Spec and docs:** the new rule; `control_flow.rs`'s doc comment states the new gate and what keeps freshness; `compiler.md` and `execution.md` the inlining.
- [ ] **Step 6: G-reading** (CD), **G-interim** (CD, the micro sources with loops), **G-stress(WIDE, JIT, EXIT, OPTIMIZE, STEP, BREAKPOINTS)**, the `analyzer` group if the analyzer's hints read the gate, **G-commit**; commit `perf: blocks with temporaries inlined as control flow`.

> **Decided by the user (2026-12-03), (b):** inlined, captured temporaries in a vector made afresh at each evaluation. The question was: a loop body's temporary that a real block inside it captures. (a) The block stays a real send, as today, wherever any of its temporaries is captured -- the gate widens only to temporaries nothing captures. (b) It is inlined too, and the captured temporaries get a vector made afresh at each evaluation (`MakeVector`, as captured locals already do), so every such loop is inlined as the canonical compiler inlines it, at the cost of an allocation per turn where a block captures.

### Task 11: The final measurement and the documents

**Files:**
- Modify: `docs/OPEN-WORK.md` (the three measurement items -- Splay and ParserCombinators, "CD runs slower on ns-next than on CPython", "The send- and object-heavy programs are barely ahead of CPython" -- each rewritten with the readings after this branch; the items closed or narrowed as the readings support, nothing claimed they do not show; `String ,` through a leaf, the initializer and factory inlining in the optimizing tier and every finding of the diagnosis left undone added as items), `docs/RUNTIME-COMPARISON.md` and `docs/runtime-comparison/inlined-lexical-sends-past-depth-zero.md` (point 5: what Task 1 changed in "Where ns-next stands"; the optimizing tier's inlining stays open), `docs/design/execution.md` (the final measurement), `docs/design/developer-tool.md` ("The profile": the readings it took to find these causes, if that section quotes them), `docs/PROGRESS.md` (a row and an entry), `CLAUDE.md` (the stubs' list: the guarded nested-class stub and the new row stubs; the exit budget's policy if CLAUDE.md states it)

- [ ] **Step 1: The final measurement** by the `measuring-performance` skill: three builds a side (`master` at `bdc965e5` and the branch's head), three rounds rotating, one sitting, the Are We Fast Yet programs (CD, Havlak, Mandelbrot, NBody and DeltaBlue at `--iterations 3`, the others at 8) and the micro sources; the report in `execution.md` with each program's change and whether the builds separate it.
- [ ] **Step 2: The profile readings** of every Are We Fast Yet program and the Splay driver (**G-reading**) into `.temp/profile-findings-readings/final/`, and the tables of `OPEN-WORK.md`'s three items from them.
- [ ] **Step 3: The documents** as listed; `cargo xtask spec`.
- [ ] **Step 4: G-commit**; commit `docs: what the profile's findings moved`.
- [ ] **Step 5:** the `finishing-a-batch` skill before the pull request.

## Decisions on the questions the plan raised

All five were decided by the user on 2026-12-03; each task's note above records the answer.
