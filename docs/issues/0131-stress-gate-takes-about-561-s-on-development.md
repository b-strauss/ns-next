---
title: "The stress gate takes about 561 s on the development machine"
kind: performance
areas: [tooling]
priority: P3
status: open
opened: 2026-11-01
origin: "Noted with the user on 2026-11-01; times measured 2026-11-30, after the faster stress runs' two rounds."
related: [43, 235, 236, 457]
---

### What is slow or unexplained

**The stress gate's time** (noted with the user on 2026-11-01). The stress step
of `cargo xtask gates end-of-batch` takes about 561 s with its seventeen suites
at once (2026-11-30, after the faster stress runs' two rounds and the suites'
shares measured afresh): WIDEN_INSTRUCTIONS ends after 301 s, most modes after
379 to 471 s, PATCH_STATEMENTS after 491 s, MOVE_OBJECTS after 552 s and
COLLECT_HEAP, the last, after 558 s. The suites share the cores, so the gate is
bound by the work of all of them. Each mode leaves out the tests measured to
reach no switch (WIDEN_INSTRUCTIONS keeps those of them that compile;
`docs/design/README.md`, "The tests a gate leaves out"), runs `debug_metadata`
only under WIDEN_INSTRUCTIONS and starts the tests that ended a run alone first;
each runs 4,235 tests, WIDEN_INSTRUCTIONS 6,255. The slowest tests now, under
the seventeen suites at once, all under the reference lowering:
`a_long_chain_of_futures_resolves_without_recursing_per_link` 262 s,
`a_long_chain_of_futures_is_abandoned_without_recursing_per_link` 195 s,
`a_chain_deeper_than_the_depth_limit_overflows` 158 s,
`a_key_refused_for_good_does_not_starve_another_key` 150 s and
`runtime/jit/counting_loop` 144 s under COLLECT_HEAP (`counting_loop` traces
about 1,000 units over 10 million safepoints, so the floor collects, moves and
scavenges it at every one: 75 s under MOVE_OBJECTS, 39 s under COLLECT_NURSERY),
`the_depth_limit_counts_suspended_activations` 160 s under PAUSE_DEBUGGER and
`runtime/optimizer/inlined_block_returns_from_its_home` 101 s under
MOVE_OBJECTS. That is the group run by hand on the development machine; the CI
runs each suite a job (`docs/design/README.md`, "The gates in the CI"), the pull
request's without the reference lowering, and `opt-level = 2` and a
reference-lowered artifact would shorten both further ([issue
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
- `runtime/jit/counting_loop`
- `runtime/optimizer/inlined_block_returns_from_its_home`
- `Heap::applied_mixin_ids`
- `object-model.md`
