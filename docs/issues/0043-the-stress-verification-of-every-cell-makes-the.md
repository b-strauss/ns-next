---
title: "The stress verification of every cell makes the slowest golden 32% slower under the stress mode `COLLECT_NURSERY`"
kind: performance
areas: [jit, tooling]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
related: [131]
---

### What is slow or unexplained

A debug build checks every cell against its entry before every
`NS_NEXT_STRESS_COLLECT_NURSERY` scavenge (`InlineCaches::verify_cells`).

### Measurement

About 1.2 µs a check, which made the slowest golden under that mode 32% slower
(34 s to 45 s, `runtime/jit/counting_loop` under the reference lowering).

### Proposal or hypotheses

Pacing it by the cells checked, as `StressSchedule` paces collections by the
bytes traced, would cut the stress gate's time if it comes to matter ([issue
131](0131-stress-gate-takes-about-561-s-on-development.md)).

### Where

`InlineCaches::verify_cells`, `StressSchedule`.
