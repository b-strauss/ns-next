# Faster stress runs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The stress group runs markedly faster with no change to what any test, golden or stress mode checks.

**Architecture:** A profile of the slowest stress tests (2026-11-29; samply on debug test binaries) found that the outliers come from a few costs, not from the stress modes themselves. The Rust allocator in the in-process test binaries is the system heap, 36% of self time under PAUSE and STEP. The debugger's stop reader builds a whole field layout for an empty child range and recomputes names at every stop. Each breakpoint patch re-boxes its body's originals. The move stress mode walks the space a second time to realign byte objects. The collector's per-collection fixed costs (the id reclamation's buffers, a forward walk over a heap that did not slide) dominate the tiny heaps of non-allocating loops. Each task removes one of these costs; every observer sees what it saw before.

**Tech Stack:** Rust 1.100 (edition 2024), `cargo-nextest`, samply for the before/after numbers.

**Spec:** this plan; the profile's findings are in its Architecture and in each task. The user decided on 2026-11-29 that these five (the allocator, the empty-range layout and layout cache, batched patches, the realignment walk, and the smaller collector and naming costs) are built, before the gates move into the CI.

## Global Constraints

- Branch `feature/faster-stress-runs` (created).
- **No behaviour change**: no test, golden, `.toml`, stress mode schedule (`Pacing`, `PAUSE_STACK_WEIGHT`, `STEP_STRESS_BURST`) or stress mode action is changed or weakened; every stress mode does exactly what it does now; every invariant of `CLAUDE.md` holds (the barrier, handles across moves, the brand, safepoints, `r[vm.heap.every-mover-realigns]`). A change a reviewer finds observable is a defect.
- No new external dependency (mimalloc is already a workspace dependency, `Cargo.toml:34`).
- Names written out; comments explain the decision; conventional commits with the session's `Co-Authored-By` and `Claude-Session` lines.
- A commit that changes an invariant's mechanism updates the design document that describes it (`docs/design/memory.md`, `debugger.md`) in the same commit; the spec's rules do not change.
- Gates per commit: `cargo xtask gates commit`; a commit touching `heap.rs`, `heap/frames.rs` or `interpreter/mod.rs` also `cargo xtask gates codegen`. End of batch: `cargo xtask gates end-of-batch`. Every command in the foreground with `timeout: 600000`.
- Each task measures its own effect: the profiled test named in the task, run alone under its mode before and after (`cargo test -p <crate> --test <file> -- <test> --exact --test-threads 1` with the mode's `NS_NEXT_STRESS_<MODE>=1`, or `ns-next run <golden> --lowering reference` for a golden), recorded in the task report. A debug build is the subject here, so the `measuring-performance` protocol's release rule does not apply; no release timing is claimed.

## Review Focus

1. **A cache read across a change.** A per-stop cache (Tasks 2, 4) must not survive anything that can change what it caches: an evaluation at the stop, `SetVariable`, a restart or force return, an install. Test: a debugger test that evaluates an install at a stop and then reads the frame's variables and names (Task 2).
2. **A breakpoint patched and restored in one flood** at the same slot, and a body patched by both a user breakpoint and a step's one-shot. Batched patching must keep the originals exactly as the one-by-one path did. Test: existing breakpoint and stepping tests plus one that patches and restores overlapping sets (Task 3).
3. **An `AlignedBytes` object at the space's end or start under MOVES**, and one of zero bytes. Test: existing byte-array tests under `NS_NEXT_STRESS_MOVES=1` (Task 5).
4. **A collection whose slide is the identity but whose nursery is not empty**, and one after a scavenge tenured objects: the skipped walk must be skipped only when it would rewrite nothing. Test: a collector unit test asserting the skip's condition on both sides (Task 7).
5. **The allocator in a test binary that also maps the code zone** (JIT tests): mimalloc must not interfere with `ns-memory`'s reservations. Test: the JIT tests under the default suite with the new allocator (Task 1).

---

### Task 1: mimalloc in the in-process test binaries

**Files:** `crates/ns-runtime/Cargo.toml` (`[dev-dependencies]` `mimalloc.workspace = true`), `crates/ns-runtime/src/lib.rs` (`#[cfg(test)]` global allocator), each integration test crate under `crates/ns-runtime/tests/` (one shared module, e.g. `tests/support/allocator.rs`, declared by each file, or whatever keeps it to one definition). Extend to another crate's in-process tests only if its profile shows the system heap.

- [ ] Measure before: `stress.rs` `the_depth_limit_counts_suspended_activations::reference` under PAUSE; `compact_encoding.rs` `a_send_site_past_sixteen_bits_sends_from_the_wide_form` under STEP (expected about 227 s and 131 s alone).
- [ ] Install `mimalloc::MiMalloc` as `#[global_allocator]` for the unit tests and every integration test binary of `ns-runtime`, with a comment that says why (the system heap was a third of the stop reader's time; the shipped binaries already use it, `crates/ns-cli/src/main.rs:283`).
- [ ] Measure after; `cargo xtask gates commit`; commit `test: the runtime's test binaries allocate through mimalloc, as the shipped binaries do`.

### Task 2: no layout for an empty child range, and a layout cache per stop

**Files:** `crates/ns-runtime/src/debugger/values.rs` (~188-239, `StopValues::children`), the stop's state it lives in.

- [ ] Measure before: golden `goldens/language/class/instantiation/a_chain_deeper_than_the_depth_limit_overflows.ns`, reference lowering, under PAUSE (about 118 s).
- [ ] `children` answers an empty list without building the field layout when the requested range is empty.
- [ ] The field labels (`checked_field_layout`'s result) are cached per application for the duration of one stop, and the cache is cleared wherever the stop's world can change: an evaluation's push and its answer, `SetVariable`, restart frame, force return, and any install. Write the test of Review Focus 1.
- [ ] Measure after; `cargo xtask gates commit`; update `debugger.md` where the stop reader is described; commit `perf: a stop reads no layout for an empty range and lays out each application once`.

### Task 3: breakpoint originals patched and restored in batches

**Files:** `crates/ns-runtime/src/bytecode/compact.rs` (~1611-1637, `EncodedBody::patch` / `restore`), `crates/ns-runtime/src/debugger/breakpoints.rs` (~1201, `add`), `crates/ns-runtime/src/debugger/stepping.rs` (the flood and its sweep).

- [ ] Measure before: `compact_encoding.rs` `a_send_site_past_sixteen_bits_sends_from_the_wide_form` under STEP (after Task 1).
- [ ] `EncodedBody::patch_all(slots)` and `restore_all(slots)`: one sorted merge and one boxing per body; `patch`/`restore` stay for single slots or become calls of them. The flood patches each body once; `sweep` restores per body. Same originals, same order, same `changed` bookkeeping. Write the test of Review Focus 2.
- [ ] Measure after; `cargo xtask gates commit`; commit `perf: a step's breakpoints patch and restore each body once`.

### Task 4: names cached per stop

**Files:** `crates/ns-runtime/src/heap.rs` (~6743, `class_display_name`, called from `debugger/values.rs` ~159), `crates/ns-runtime/src/debugger/stack.rs` (`name_of`, `body_of`).

- [ ] Measure before: `trampoline.rs` `the_depth_limit_is_exact_and_counts_alike_under_both_lowerings::reference` under STEP.
- [ ] Cache a class's display name and a frame body's name for one stop, cleared exactly as Task 2's cache (share its invalidation point). The texts the agent answers stay byte for byte the same.
- [ ] Measure after; `cargo xtask gates commit codegen`; commit `perf: a stop names each class and body once`.

### Task 5: the move stress mode realigns byte objects in its forward walk

**Files:** `crates/ns-runtime/src/heap.rs` (~12396-12404, `move_everything`'s separate realignment walk; `forward_everything`, `Relocation`).

- [ ] Measure before: golden `goldens/runtime/optimizer/inlined_block_returns_from_its_home.ns`, reference lowering, under MOVES (about 80-88 s).
- [ ] `Relocation` gains a per-object hook, a no-op by default; the move mode's shift implements it with `realign` for `AlignedBytes` objects; the separate walk goes. Every mover still realigns through `heap/object.rs`'s `realign` (`r[vm.heap.every-mover-realigns]`); write the test of Review Focus 3.
- [ ] Measure after; `cargo xtask gates commit codegen`; update `memory.md`, "The move stress mode", if it describes the walk; commit `perf: the move stress mode realigns byte objects as it forwards`.

### Task 6: the id reclamation reuses its buffers

**Files:** `crates/ns-runtime/src/heap/reclaim.rs`, `crates/ns-runtime/src/interpreter/reclaim.rs` (`reclaim_ids`: `inside_counts`, `held_mixin_ids`, `module_trees`, `stack_roots`).

- [ ] Measure before: golden `goldens/runtime/jit/counting_loop.ns`, reference lowering, under COLLECT (about 106 s).
- [ ] Keep the per-collection buffers across collections (cleared, capacity kept), as `idle_forwarding` already is; nothing a collection decides changes.
- [ ] Measure after; `cargo xtask gates commit codegen`; commit `perf: a full collection reuses the id reclamation's buffers`.

### Task 7: no object forward walk when the slide moves nothing

**Files:** `crates/ns-runtime/src/heap/compaction.rs` (`compact_with`), `crates/ns-runtime/src/heap.rs` as needed.

- [ ] Measure before: same golden as Task 6, after it.
- [ ] When the slide is the identity -- no live object has a gap below it, the nursery is empty, nothing is slid -- skip only the walk that rewrites the objects' words, which would rewrite every word to itself; Rust-side handles, the epoch and everything else a collection does stay as they are. Write the test of Review Focus 4. If the condition cannot be stated so that skipping is provably an identity, stop and report rather than approximate.
- [ ] Measure after; `cargo xtask gates commit codegen`; update `memory.md` where the compaction's passes are described; commit `perf: a full collection that slides nothing rewrites no object`.

### Task 8: the whole stress group, and the documents

- [ ] `cargo xtask gates end-of-batch`; record each stress mode's wall time and the slowest tests before (the 2026-11-29 logs: COLLECT 914 s, MOVES 748 s, STEP 843 s, SCAVENGE 722 s, PAUSE 818 s wall) and after.
- [ ] `docs/PROGRESS.md`: a section `## Faster stress runs (2026-11-29)` with the numbers. `docs/OPEN-WORK.md`: the item "Gates into CI and the reference lowering under stress" if it is not there (pointer to this plan's measurements), since that work follows.
- [ ] Commit `docs: the faster stress runs`.
