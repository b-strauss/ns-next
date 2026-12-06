---
title: "The initializer leaf copies its decided `Step` through memory"
kind: investigation
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-11-05
origin: "2026-11-05; the initializer cell, 2026-12-05, left the remaining share unmeasured."
---

### What is slow or unexplained

**The initializer leaf copies its decided `Step` through memory** (2026-11-05).
`Mutator::decide_superclass_initializer` answers a `Result<Step, Signal>`
through a stack slot it writes field by field, which the initializer leaf
(`jit::leaves`) copies out with 16-byte loads, a load no store forwards: the
instruction after the first of them holds about 4% of `bench_new2`'s samples.
Inline, or an answer in two scalars, would remove it, as inlining
`JitState::body_of` removed the same stall from `materialize::leaf_frame`. Since
the initializer cell (2026-12-05; [dispatch.md](../design/dispatch.md), "The
initializer cell") machine code calls the leaf only where the cell misses, so
how much of the 4% is left is unmeasured.
[execution.md](../design/execution.md), "What the optimizing tier's foundation
moved".

### Where

- [dispatch.md](../design/dispatch.md), "The initializer cell"
- [execution.md](../design/execution.md), "What the optimizing tier's foundation
  moved"
- `Mutator::decide_superclass_initializer`
- `jit::leaves`
- `JitState::body_of`
- `materialize::leaf_frame`
