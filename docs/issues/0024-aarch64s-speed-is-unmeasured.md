---
title: "AArch64's speed is unmeasured"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-11-04
origin: "Road step 8's sixth stage, the AArch64 encoder, 2026-11-04"
related: [23]
---

### What is slow or unexplained

QEMU checks correctness only and times nothing, so whether the port's code is
fast -- the 16-byte return-address slot, the `movz`/`movk` constants without a
literal pool, the `call_unentered` sequence at every entry at a push, a
conditional branch's one `b.cond` -- and whether the codegen budgets x64 is held
to have an AArch64 analogue, is unknown.

### Proposal or hypotheses

It needs real hardware to measure on, which the project does not have
([execution.md](../design/execution.md), "Stages").

### Where

- `crates/ns-assembler/src/aarch64.rs`; `xtask/src/codegen.rs` (the codegen
  budgets)
- [execution.md](../design/execution.md), "Stages", "Fixed registers and the
  calling convention", "The native stack carries the return addresses"
