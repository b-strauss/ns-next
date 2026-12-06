---
title: "Optimized code takes no immediate literal as an operand"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-03
origin: "Register allocation over a body, decided with the user on 2026-11-03; road step 9's first stage, 2026-11-06"
related: [52, 105]
---

### What is slow or unexplained

**Register allocation over a body** (decided with the user on 2026-11-03): a
frame register's value kept in a machine register across instructions and merges
is built in the first stage, a linear scan between interrupt points
([execution.md](../design/execution.md), "The optimizing tier's foundation",
"The allocation and the write-back"), its registers `Roles::allocatable`, `r13`
and `x22` among them. Open: an immediate literal taken as an operand
([execution.md](../design/execution.md), "The register cache", "What a register
cache would move"). The interpreter's `IntegerBinary` takes none either ([issue
105](0105-integerbinary-takes-no-immediate-operand.md)); a `SmallInteger`
comparison fused with its branch is [issue
52](0052-optimized-code-does-not-fuse-a-smallinteger-comparison.md).

### Where

- `crates/ns-runtime/src/jit/optimizing/emit.rs`, `allocate.rs`
- [execution.md](../design/execution.md), "The allocation and the write-back",
  "The register cache", "What a register cache would move"
