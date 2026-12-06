---
title: "A call refused at the depth bound is counted by no exit budget"
kind: performance
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-10-29
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
related: [29]
---

### What is slow or unexplained

A call the callee's own prologue refuses -- at the depth limit's bound, which
the machine words' `DepthLimit` keeps at L while a `doesNotUnderstand:` handler
holds the reserve -- answers `Called::Refused`, and the interpreter pushes the
callee; no exit budget counts it, only the statistics' `exits` and
`pushes_refused` (`jit::called`). So a recursion that stays at the bound pays a
round trip through the call stub on every send that no budget stops: correct,
only slow ([execution.md](../design/execution.md), "The entry at a send", "A
refusal is the push's").

### Proposal or hypotheses

Whether such a refusal should spend the callee's exit budget, or the bound be
read before the call, is open.

### Where

- `jit::called`, `Called::Refused`, the machine words' `DepthLimit`
- [execution.md](../design/execution.md), "The entry at a send", "A refusal is
  the push's"
