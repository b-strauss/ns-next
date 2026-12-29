---
title: "A fast path's merge has its registers loaded again on its fallback way"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-05
origin: "Road step 9's first stage, 2026-11-05"
related: [47, 75]
---

### What is slow or unexplained

**The reloads at a fast path's merge** (2026-11-05). An `IntegerBinary`'s fast
path and its fallback send meet in a merge whose values the allocator keeps in
registers where the fast way first reaches it, so the fallback way loads each of
them again after its send. Its stores are gone: a value that lives across the
send is stored once into its slot, and a register's binding asks for none.

### Measurement

A float-fed site is sent alone (`Snapshot::fallback_taken`), which takes most of
it away. The merges remain on the sites that saw `SmallInteger`s and something
else ([execution.md](../design/execution.md), "What the optimizing tier's
foundation moved").

### Proposal or hypotheses

The merge's state chosen from the way the counts of stage 7 say is taken ([issue
47](0047-polymorphic-and-megamorphic-sites-count-no-receiver-frequencies.md))
would load on the rare way alone.

Decided with the user on 2026-12-08: splitting at such merges, a stage of its
own after stage 5 ([issue
75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md)), builds the
steps after the merge once per way, so the fast way keeps its registers and the
merge whose reloads this issue describes is gone on it; this issue is closed
with that stage.

### Where

- `Snapshot::fallback_taken`; `crates/ns-runtime/src/jit/optimizing/allocate.rs`
- [execution.md](../design/execution.md), "The optimizing tier's foundation",
  "What the optimizing tier's foundation moved"
