# Faster stress runs, round 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The suite and its stress runs spend markedly less time, with no change to what any test, golden or stress mode checks, and with the runtime itself faster where the cost lies in it.

**Architecture:** A second profile (2026-11-30; `.temp/stress-profile-2/report.md`, condensed there, with logs, profiles and the investigator's measuring patches) found three sources: a floor of ~400 s per stress mode that is the golden harness's discovery in every test process (a file-status call per directory entry, a second walk, every `.toml` read), the debug verifications of the active stress modes (the remembered set, the cache cells, the code zone's holders) and the cache vacating that rewrites vacant cells, and quadratic or wasteful runtime code a few tests hit in every mode (the optimizer's liveness, the resolver's duplicate-name check, the debugger's per-stop tables on SipHash, the AST cloned per mixin). Each task removes one cost; every observer sees what it saw before.

**Tech Stack:** Rust 1.100 (edition 2024), `cargo-nextest`, libtest-mimic (the golden harness), samply for numbers.

**Spec:** this plan; the user decided on 2026-11-30 that T1 and R1 to R6 of the report are built, and that the opt-level of the dev profile, a reference-lowered shipped artifact in debug builds and the reference lowering's place under stress are put to the user separately afterwards.

## Global Constraints

- Branch `feature/faster-stress-runs-2` (created).
- **No behaviour change.** No test, golden, `.toml`, stress mode schedule or action, error text or order of errors changes; a debug check is changed only to an equally strong one, argued line by line; every invariant of `CLAUDE.md` holds.
- **The golden harness lists exactly what it listed**: the same trial names, the same ignored flags, the same bodies; only what it does to find them and which trials it builds under `--exact` changes.
- No new external dependency.
- Names written out; comments explain decisions; conventional commits with the session's `Co-Authored-By` and `Claude-Session` lines.
- Measure each task's named test before and after, alone, and record both. After editing `ns-runtime`'s sources run `cargo xtask shipped-code` before timing, or every boot compiles the shipped source and the timing measures that.
- Gates per commit: `cargo xtask gates commit`; plus `codegen` for `vm.rs`, `interpreter/mod.rs`, `interpreter/sends.rs`, `heap.rs`, `heap/frames.rs`, `bytecode/compact.rs`; plus `caches` for `interpreter/inline_cache.rs`; plus `analyzer` for `crates/ns-analyzer`. End of batch: `cargo xtask gates end-of-batch`.

## Review Focus

1. **`--exact` with a name that is a prefix of another golden's**, and a filter that is no `--exact`: the harness must run exactly the trials libtest-mimic would have selected. Test: Task 1.
2. **A cache entry vacated while its cell is shared or mid-update by machine code**: only an entry already vacant is skipped, and its cell is already `VACANT` (`verify_cells`). Test: Task 2 under the CACHES and INSTALL modes.
3. **A stop's output order**: no answer may come out in an order a switched hasher changes. Test: Task 3.
4. **Liveness equal to the old computation on every compiled body**: a debug comparison or a test over every golden's optimized bodies. Test: Task 4.
5. **A verification made faster that stops catching a planted breach**: each sped-up check is shown to still fail on a forged bad state. Test: Task 6.

---

### Task 1: Golden discovery without a status call per entry, and only the selected trial under `--exact`

**Files:** `crates/ns-cli/tests/common/mod.rs` (~190-256, `walk_golden_directory`, `golden_projects`, `golden_programs`, `expectation_of`), `crates/ns-cli/tests/run_goldens.rs` (~35-38), `crates/ns-cli/tests/debug_metadata.rs` (~39), `crates/ns-cli/tests/golden_round_trips.rs`, `crates/ns-analyzer/tests/hinted_goldens.rs`.

- [ ] Measure before: `run_goldens --exact golden::optimized::language/syntax/line_comment` (expected ~77 ms) and `--exact nonexistent` (~63 ms).
- [ ] Take each entry's kind from the directory listing (`DirEntry::file_type`), walk once, and read a golden's `.toml` only when its trial is built. Under libtest-mimic's `--exact` (and any filter), build only the trials its own matching would select -- mirror its full-name exact matching, not a suffix match -- so that the listing (`--list`) and every non-filtered run are unchanged. Write the test of Review Focus 1: the listed names and ignored flags equal before and after (a test comparing against the full walk), and `--exact` selects the same trial set libtest-mimic does.
- [ ] Measure after; `cargo xtask gates commit analyzer`; commit `test: the golden harness finds its goldens in one walk and builds only the trials a filter selects`.

### Task 2: Vacate only the occupied cache entries

**Files:** `crates/ns-runtime/src/interpreter/inline_cache.rs` (~1280-1290 `InlineCaches::invalidate`, ~1770-1775 `GlobalCache::clear`), `crates/ns-runtime/src/interpreter/inline_cache/cells.rs` (~347, ~433, the temporary `vec!`s).

- [ ] Measure before: golden `goldens/runtime/optimizer/inlined_block_returns_from_its_home.ns`, reference lowering, under `NS_NEXT_STRESS_CACHES=1` (~28.8 s).
- [ ] Write `Cell::VACANT` / `GlobalRow::VACANT` only for entries that are not vacant, as `GlobalCache::retain` and `forget_stale` already do; drop the temporary vectors. A vacant entry's cell already reads `VACANT` whole (`verify_cells` checks it): state the invariant in the comment. Test of Review Focus 2: the caches suite (`cargo xtask gates caches`) and the inline-cache tests under CACHES and INSTALL.
- [ ] Measure after; `cargo xtask gates commit caches`; commit `perf: vacating the caches writes only the entries that hold something`.

### Task 3: A fast hasher in the debugger's per-stop tables

**Files:** `crates/ns-runtime/src/debugger/values.rs` (~78, ~88, ~95, and ~486, ~495, ~554), `crates/ns-runtime/src/debugger/stack.rs` (~1270, `named_variables`' set), `crates/ns-runtime/src/debugger/breakpoints.rs`'s maps on stop paths.

- [ ] Measure before: golden `goldens/runtime/jit/send_recursion_overflow.ns`, reference lowering, under STEP (~27 s) and PAUSE (~28 s).
- [ ] Switch those maps and sets to `crate::hash::IdentityMap` / `IdentityBuildHasher` (keys are VM offsets, addresses, `BodyKey`, interned `Symbol`s). Establish for each that no answer depends on its iteration order; where one would, keep it ordered as now. Test of Review Focus 3: the debugger tests, and the DAP agent's tests (`crates/ns-cli/tests/debug_adapter.rs`).
- [ ] Measure after; `cargo xtask gates commit`; commit `perf: a stop's tables hash with the VM's identity hasher`.

### Task 4: The optimizer's liveness

**Files:** `crates/ns-runtime/src/jit/optimizing/liveness.rs` (~453 `ValueSet::values`, ~660-679 the fixed point, `intervals_with`), `crates/ns-runtime/src/jit/optimizing/allocate.rs` (~201 `Allocation::registers_held_at`), `emit.rs` (~495).

- [ ] Measure before: `every_inlined_allocation_verifies` and `positions_ascend_and_cover_the_code` (~19 s and ~12 s alone).
- [ ] `ValueSet::values` iterates set bits (`trailing_zeros`), same values in the same order. The fixed point works word by word with per-block gen and kill and no per-round reallocation, reaching the same least fixed point. `registers_held_at`, debug-only and quadratic, becomes one sweep per compile answering the same set at every position. Compute the intervals once per compile only if `verify_allocation` is not meant as an independent recomputation (read its doc and the design, `execution.md`; if it is, keep its recomputation). Test of Review Focus 4: a debug comparison of the new liveness against the old computation over every optimized body the suite compiles, or a test over the goldens' optimized bodies.
- [ ] Measure after; `cargo xtask gates commit`; commit `perf: the optimizer's liveness iterates set bits and reaches its fixed point a word at a time`.

### Task 5: A linear duplicate-name check in the resolver

**Files:** `crates/ns-runtime/src/resolver/mod.rs` (~438-465, `check_activation_names`).

- [ ] Measure before: `a_factory_of_more_parameters_than_registers_raises_the_too_large_error` (~12 s alone, ~52 s under STEP).
- [ ] Replace the linear `seen.iter().find` with a map inserting only on a miss: the same errors, in the same order, the same first kind. A test with duplicate parameters and temporaries pins the order and texts against the old behaviour.
- [ ] Measure after; `cargo xtask gates commit`; commit `perf: the resolver finds an activation's duplicate names in one pass`.

### Task 6: The SCAVENGE and ZONE verifications at equal strength

**Files:** `crates/ns-runtime/src/heap.rs` (~11801-11846, `verify_remembered_set`), `crates/ns-runtime/src/interpreter/inline_cache.rs` (~3446, `verify_cells`), the code zone's holder verification (`verify_code_zone_holders`) and `remap_cell_entries`.

- [ ] Measure before: golden `goldens/runtime/optimizer/fallback_block_writes_its_home_s_local.ns`, reference lowering, under SCAVENGE (~56 s); golden `goldens/runtime/optimizer/mixin_applied_twice_customized.ns`, optimized, under ZONE.
- [ ] Make each check cheaper without weakening it: the SipHash sets to identity-hashed ones or sorted vectors, objects without pointer words skipped before their ranges are built, runs of vacant cells checked in bulk and `entry_of_target` asked only for filled entries. For every check, argue in the commit message what it caught before and that it catches it now. Test of Review Focus 5: for each sped-up check a test that forges the breach it exists for (an old object naming a young one unremembered; a cell disagreeing with its entry; a holder naming a freed address) and asserts it still panics.
- [ ] Measure after; `cargo xtask gates commit codegen caches`; commit `perf: the remembered set's and the cells' verifications check the same at a fraction of the cost`.

### Task 7: The syntax tree shared instead of cloned per mixin

**Files:** `crates/ns-runtime/src/interpreter/instantiate.rs` (~600, `mixin_level`'s `Rc::new(declaration.clone())`), the mixin's declaration field and its readers, `crates/ns-syntax` only if a shared handle is needed there.

- [ ] Measure before: a reference-lowered boot (`ns-next run goldens/library/platform/hello.ns --lowering reference`, ~18 ms) and a nested-class-heavy golden.
- [ ] Share the declaration (an `Rc` the parent already holds, or a path into it) instead of deep-cloning it per level. Nothing that reads a declaration may see a different tree; the debugger's metadata compile, the printer and the image writer read the same. If it needs a change to `ns-syntax`'s AST ownership that the grammar or the printer would see, stop and report.
- [ ] Measure after; `cargo xtask gates commit codegen`; commit `perf: a mixin shares its declaration's syntax tree`.

### Task 8: The whole stress group, and the documents

- [ ] `cargo xtask gates end-of-batch`; record each mode's summed test time and wall time before (round 1's logs, PROGRESS "Faster stress runs") and after.
- [ ] `docs/PROGRESS.md`: a section `## Faster stress runs, round 2 (2026-11-30)` and a table row. Design documents where a mechanism changed (`execution.md` for the liveness, `debugger.md` for the stop tables, `dispatch.md` for the vacating, `memory.md` for the verifications). `docs/OPEN-WORK.md`: the three decisions left to the user (the dev profile's opt-level, a reference-lowered artifact in debug builds, the reference lowering under stress and the pacing floor) under "Next"'s CI-gates item, with the measured numbers.
- [ ] Commit `docs: the faster stress runs, round 2`.
