---
title: "The optimizing tier's first stage left test gaps"
kind: missing-test
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Reviews of road step 9's first stage, 2026-11-05, none a wrong answer"
---

### What to do

- `SnapshotInstruction`'s fidelity tests would pass a slip made the same
  in `convert` and `unsnapshot`.
- A two-phi swap is tested on one shape only.
- Nothing compares baseline code byte for byte with the code before the
  snapshot form, a probe that ran once over 14,106 bodies and was
  removed.
- `futures_exit` in optimized code has no test of its own.
- `a_deferred_optimization_keeps_its_back_off` runs the held path twice
  and never the full zone's install path its comment names.
- `a_full_collection_keeps_what_is_left_of_a_budget` runs in debug
  builds only, `collect_now` having no release counterpart.

### Where

`SnapshotInstruction`, `convert`, `unsnapshot`, `futures_exit`, `collect_now`; `crates/ns-runtime/tests/` (the optimizer's tests).

### Why

These paths are held by no test, or by tests that cannot fail as their
comments say.
