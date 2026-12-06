---
title: "Optimized code does not fuse a `SmallInteger` comparison with the branch that tests it"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-03
origin: "Register allocation over a body, decided with the user on 2026-11-03; road step 9's first stage, 2026-11-06"
related: [51]
---

### What is slow or unexplained

**Register allocation over a body** (decided with the user on 2026-11-03): a
frame register's value kept in a machine register across instructions and merges
is built in the first stage, a linear scan between interrupt points
([execution.md](../design/execution.md), "The optimizing tier's foundation",
"The allocation and the write-back"), its registers `Roles::allocatable`, `r13`
and `x22` among them. Open: a `SmallInteger` comparison fused with the branch
that tests it ([execution.md](../design/execution.md), "The register cache",
"What a register cache would move"). An immediate literal as an operand is
[issue 51](0051-optimized-code-takes-no-immediate-literal-as-an.md).

### Measurement

Such a comparison runs at most 0.08 times per instruction.

### Where

- `crates/ns-runtime/src/jit/optimizing/emit.rs`
- [execution.md](../design/execution.md), "The allocation and the write-back",
  "The register cache", "What a register cache would move"
