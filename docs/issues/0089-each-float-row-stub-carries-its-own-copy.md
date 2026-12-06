---
title: "Each float row stub carries its own copy of the box and the return"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "2026-11-09."
---

### What is slow or unexplained

**The float row stubs could share their tail** (2026-11-09). Each float row stub is about 455 bytes on x64, its own copy of the box and the return -- 30 stubs, about 14 KB of every zone, 0.1% of its 16 MiB.

### Proposal or hypotheses

A tail shared by every float stub, entered with the double in a float scratch register, would shrink them to the operation and its operand checks. [execution.md](../design/execution.md), "Floats in machine code".

### Where

- [execution.md](../design/execution.md), "Floats in machine code"
