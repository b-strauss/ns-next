---
title: "Allocation does not prefetch the lines past the bump pointer"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-09
origin: "Machine-level experiments noted with the user on 2026-11-09, last of all on the road"
related: [77, 80]
---

### What is slow or unexplained

Last of all on the road, once everything before it is done: machine-level
experiments, each measured (noted with the user on 2026-11-09, for future
optimization). Small gains, none worth a step of its own before the structural
ones; each needs the encoder form, its `iced-x86` check, the AArch64 counterpart
where one applies, and a measurement. The encoder today has `move_if` (`cmov`)
and `multiply_checked`, none of these experiments' forms.

**Prefetch at allocation (`prefetchw`)**: the lines past the bump pointer
fetched ahead, for allocation-heavy programs (CD, Storage, Richards); strongly
CPU-dependent.

### Proposal or hypotheses

HotSpot's `AllocatePrefetch` does it.

### Where

The inline bump in machine code
(`crates/ns-runtime/src/jit/macro_assembler.rs`);
[memory.md](../design/memory.md), "Inline allocation".
