---
title: "The stress gate takes about 376 s on the development machine"
kind: performance
areas: [tooling]
priority: P3
status: open
opened: 2026-11-01
origin: "Noted with the user on 2026-11-01; times measured 2026-11-30, after the faster stress runs' two rounds."
related: [43, 235, 236, 457]
---

### What is slow or unexplained

**The stress gate's time** (noted with the user on 2026-11-01). `cargo xtask
gates stress` takes 376 s on the development machine, its seven runs at once
(2026-12-28; `docs/design/README.md`, "Gates"), where the seventeen suites of a
mode each took 561 s on 2026-11-30. One run alone takes 69 s
(`suspended-frames`) or 103 s (`moving-code`), and since 2026-12-27 a change of
the runtime needs only the modes that fit it here; the CI runs the rest. The
runs share the cores, so the gate is bound by the work of all of them: 8,323 s
of tests summed, 2,064 of them `moving-code`'s. The longest test is
`the_depth_limit_counts_suspended_activations` under the reference lowering in
`debugger-pauses`, 102 s, the next
`a_churn_of_method_edits_collects_without_old_space_growth` in `moving-code`, 61
s. The dense pacing of a night takes longer. `opt-level = 2` and a
reference-lowered artifact would shorten the runs ([issue
235](0235-dev-profile-opt-level-2-against-1-is.md); [issue
236](0236-debug-builds-reference-lowered-boot-compiles-source.md)). The
candidates left, none built:

- *The cell verification under `NS_NEXT_STRESS_COLLECT_NURSERY`*, paced by the
  cells checked ([issue
  43](0043-the-stress-verification-of-every-cell-makes-the.md)); the remembered
  set's verification beside it still walks the old space at every scavenge,
  which the floor runs at every safepoint of a small loop, at a fraction of its
  former cost. A gain for the gate only.
- *A full collection's remaining fixed costs*: `Heap::applied_mixin_ids` is
  built afresh whenever the tree walk runs (the walk is skipped while the last
  walk's witnesses stand, `object-model.md`), and marking's roots outside the
  heap are visited in full at each collection. Both are small beside the marking
  of a real heap.

### Where

- `docs/design/README.md`
- `xtask/src/stress.rs`
- `Heap::applied_mixin_ids`
- `object-model.md`
