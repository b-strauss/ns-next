---
title: "A clean block is made afresh, with a reified frame, at every `MakeClosure`"
kind: performance
areas: [compiler]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
related: [49, 465, 472]
---

### What is slow or unexplained

**Clean blocks** (noted 2026-10-22): a block that needs neither `self`, outer
registers, an implicit receiver nor `^` needs no frame and could be one closure
made once, as Cog's clean blocks are, instead of a closure, and a frame reified,
at every `MakeClosure`. A lowering change still to be weighed.
[compiler.md](../design/compiler.md), [execution.md](../design/execution.md),
"Closure conversion".

### Where

- [compiler.md](../design/compiler.md)
- [execution.md](../design/execution.md), "Closure conversion"
