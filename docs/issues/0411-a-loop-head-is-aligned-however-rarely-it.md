---
title: "A loop head is aligned however rarely its loop runs a second time"
kind: enhancement
areas: [jit]
priority: P3
status: open
opened: 2026-12-06
origin: "The placement policy decided with the user on 2026-12-06, decision 2: every loop head aligned now, a condition on the back edge's frequency filed"
related: [90, 409]
---

### Motivation

The placement policy ([issue
409](0409-machine-code-lands-in-the-code-zone-wherever.md)) aligns every loop
head to 64 bytes, unconditionally. The padding before a head runs at each entry
into the loop from above -- on x64 up to 63 bytes, seven multi-byte NOPs, on
AArch64 up to fifteen `nop`s -- so a loop entered often that rarely runs a
second iteration, an inner loop of zero or one trip inside a hot outer one,
pays the NOPs at each outer iteration and gains nothing from the alignment.
Neither tier knows how often a back edge is taken: the baseline compiles a body
at its second entry, and the optimizing tier estimates frequencies per inlined
scope (`jit/optimizing/plan.rs`), not per branch.

Decided with the user on 2026-12-06: built only when a measurement shows the
costly case, or once counts per back edge exist for another reason, such as the
loop optimizations of [issue
90](0090-five-families-of-jit-techniques-beyond-the-stages.md). A measurement of
issue 409's branch that shows it makes it that branch's finding instead.

### Proposal

A count per back edge, carried into the optimizing tier's snapshot, and a loop
head left unaligned when its back edge is rarely taken.

### Prior art

HotSpot's C2 leaves a loop head unaligned when its back edge's probability is
below 0.01, and aligns pre- and post-loops to a quarter of `OptoLoopAlignment`
(`prior-art/jdk/src/hotspot/share/opto/block.cpp:87-109`); its comment holds
that this "divide by 4" heuristic gets nearly all of the gain. V8 aligns every
non-deferred loop header in TurboFan and every loop in Maglev, with no
frequency test (`prior-art/v8/src/compiler/backend/instruction.cc:903-944`,
`prior-art/v8/src/maglev/maglev-code-generator.cc:822-824`).

### Where

- `crates/ns-runtime/src/jit/baseline.rs`, `jit/optimizing/emit.rs`,
  `jit/optimizing/snapshot.rs`
- [execution.md](../design/execution.md), "Where machine code lands"
