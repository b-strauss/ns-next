---
title: "The runtime's hash tables do not hash with `crc32`"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-09
origin: "Machine-level experiments noted with the user on 2026-11-09, last of all on the road"
related: [15, 77]
---

### What is slow or unexplained

Last of all on the road, once everything before it is done: machine-level
experiments, each measured (noted with the user on 2026-11-09, for future
optimization). Small gains, none worth a step of its own before the structural
ones; each needs the encoder form, its `iced-x86` check, the AArch64 counterpart
where one applies, and a measurement. The encoder today has `move_if` (`cmov`)
and `multiply_checked`, none of these experiments' forms.

**`crc32` (SSE4.2) for the runtime's hash tables**, such as the mirror method
leaf's lookup by return address ([issue
15](0015-a-leaf-call-decides-its-send-again-and.md)).

### Proposal or hypotheses

Every x86_64 build targets x86-64-v2, which has SSE4.2
([execution.md](../design/execution.md), "Floats in machine code"), so the Rust
side needs no `#[target_feature]` and no runtime switch for it; AArch64's
`crc32` instructions are optional before ARMv8.1, so the hash there needs its
own answer.

### Where

`JitState::call_site`; the runtime's hash tables in `crates/ns-runtime/src/`.
