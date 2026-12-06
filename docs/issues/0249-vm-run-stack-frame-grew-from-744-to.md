---
title: "`vm::run`'s stack frame grew from 744 to 904 bytes"
kind: investigation
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-26
origin: "Noted 2026-10-26."
---

### What is slow or unexplained

`vm::run`'s stack frame grew from 744 to 904 bytes when every raising
instruction came to store its program counter before it unwinds (`vm::raise`,
which passes the index through the `Handoff`). The change adds no local to
`vm::run`; every variant that stores the counter in the raising arms, an inline
store included, gave 904 bytes, so it is likely LLVM's spill slots shifting.

### Measurement

With three builds a side, the 24 programs are level (+0.07%, none slower with
its builds separated), and 904 bytes stays under a page, so no stack probe is
added.

### Proposal or hypotheses

Comparing the base's and the head's assembly of `vm::run` would name it.

### Where

`vm::run`, `vm::raise`; [execution.md](../design/execution.md), "Where
`program_counter` is stored".
