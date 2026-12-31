---
title: "A fallback closure reloads its scope's indirection vector on every access"
kind: performance
areas: [compiler]
priority: P3
status: open
opened: 2026-10-03
origin: "Undated in the open work, where it stands at the latest since `2fef13b3` (2026-10-03, \"docs: say what a fallback closure's single vector load would take\")."
related: [465]
---

### What is slow or unexplained

A fallback closure (an inlined conditional's, sent to a non-Boolean) reloads its
scope's indirection vector (`LoadOuterLocal`, then `LoadVector`/`StoreVector`)
on every access. The vector register is written once, by the frame's
`MakeVector` at instruction 0, so one load per activation would do. The cost
falls only on a fallback closure's run, as "Fallback blocks" in
[execution.md](../design/execution.md) intends: the common path pays nothing.

### Proposal or hypotheses

The load must dominate every use, so the fallback body would need to know before
it is lowered which outer vectors it reaches (a pre-scan), a register for each
in its by-reference `Layout`, and a prologue outside every statement range --
not a simple change.

### Where

`crates/ns-runtime/src/compiler/`.
