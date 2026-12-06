---
title: "A compaction and a site slide write pages just before they are given back"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-01
origin: "Reviews and measurement of road step 8's fourth stage, 2026-10-30 to 2026-11-01, none of them a wrong outcome"
---

### What is slow or unexplained

*Wasted writes*: a compaction fills the room it frees with stops and a site
slide writes vacant cells over ranges that the shrink after the collection then
gives back (`jit/zone.rs`, `InlineCaches::vacate_sites`), dirtying pages just
before they go.

### Proposal or hypotheses

A cost only, worth changing if a measurement shows it.

### Where

- `crates/ns-runtime/src/jit/zone.rs`, `InlineCaches::vacate_sites`
- [execution.md](../design/execution.md), "The code zone"
