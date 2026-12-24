---
title: "A fast path's merge writes back and reloads every dirty binding on its fallback way"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-05
origin: "Road step 9's first stage, 2026-11-05"
related: [47, 75]
---

### What is slow or unexplained

**The stores and reloads at a fast path's merge** (2026-11-05). An
`IntegerBinary`'s fast path and its fallback send meet in a merge whose phis the
allocator keeps in registers where the fast way first reaches it, so the
fallback way writes back every dirty binding before its send and reloads after
it, and a binding dead and untainted at a merge is stored on every pass through
its way in, as frame consistency at every interrupt point requires.

Only a store a body provably needs no longer may be left out, and only once the
collector's pre-pass drops what the frame did not write, or the leftover
analysis is broken; the first stage leaves none out.

### Measurement

Two rules took most of it away: a float-fed site is sent alone
(`Snapshot::fallback_taken`), and a natural loop's head leaves a register its
frame word where every way in brings it so. The fallback-merge phis remain, on
the sites that saw `SmallInteger`s and something else
([execution.md](../design/execution.md), "What the optimizing tier's foundation
moved").

### Proposal or hypotheses

A phi of the optimizer's own for a dead dirty register, or the merge's state
chosen from the way the counts of stage 7 say is taken ([issue
47](0047-polymorphic-and-megamorphic-sites-count-no-receiver-frequencies.md)),
would remove them.

Decided with the user on 2026-12-08: splitting at such merges, a stage
of its own after stage 5 ([issue
75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md)), builds
the steps after the merge once per way, so the fast way keeps its
registers bound and the merge whose write-backs and reloads this issue
describes is gone on it; this issue is closed with that stage.

### Where

- `Snapshot::fallback_taken`; `crates/ns-runtime/src/jit/optimizing/allocate.rs`
- [execution.md](../design/execution.md), "The optimizing tier's foundation",
  "What the optimizing tier's foundation moved"
