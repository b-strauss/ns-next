---
title: "The recompilee walk takes a snapshot tree and a plan at every step"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "Noted at the inlining branch's final review, 2026-11-09."
related: [57, 72]
---

### What is slow or unexplained

**The recompilee walk takes a snapshot tree and a plan at every step** (noted at
the inlining branch's final review, 2026-11-09). `jit::find_recompilee` asks
`inlines` at each frame it goes up to, which takes a whole `SnapshotTree` and
makes a plan of the candidate every time, and `inlined_into_a_copy_below` reads
up to `RECOMPILEE_SEARCH_LENGTH`, ten, senders per step: up to ten trees and a
hundred frame reads per budget exit. Budget exits are rare -- one per body per
budget, counted by `budget_exits` -- and the walk's cost was not separated from
the rest in the measurements of [execution.md](../design/execution.md),
"Inlining".

### Proposal or hypotheses

What would find out whether it matters: the time of the run loop's budget-exit
path, by the measuring protocol ([execution.md](../design/execution.md), "What
removing the re-entries moved"; every compared binary built with the same
explicit `RUSTFLAGS`, three builds a side), on the benchmarks with the most
`budget_exits`; if it shows, the tree and plan cached per candidate body within
one walk. [execution.md](../design/execution.md), "The recompilee walk".

### Where

- [execution.md](../design/execution.md), "Inlining"
- [execution.md](../design/execution.md), "What removing the re-entries moved"
- [execution.md](../design/execution.md), "The recompilee walk"
- `jit::find_recompilee`
