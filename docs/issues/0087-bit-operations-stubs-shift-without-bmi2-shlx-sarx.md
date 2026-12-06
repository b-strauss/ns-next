---
title: "The bit operations' stubs shift without BMI2's `shlx`, `sarx` and `lzcnt`"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "2026-11-09; the row stubs and nodes of the bit operations built 2026-12-05."
---

### What is slow or unexplained

**BMI2's shifts for the bit operations' stubs** (2026-11-09; the row stubs and
nodes of `<<`, `>>`, `bitAnd:`, `bitOr:`, `bitXor:`, `\\` and `abs` are built,
2026-12-05, [execution.md](../design/execution.md), "Sends, returns and the exit
that materializes"). BMI2's `shlx` and `sarx`, which shift without the flags and
without `cl`, and `lzcnt`, for the shift's overflow check, would save about 0.2
ns a shift, but lie beyond x86-64-v2: they need a detection at start, a choice
in the macro assembler and a stress mode that forces the base forms, or no test
on a machine with them runs the base forms -- the machinery the `Float` work
decided not to build ([execution.md](../design/execution.md), "No extension form
beyond v2"). Whether they pay for it is open.
[execution.md](../design/execution.md), "Floats in machine code".

### Where

- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes"
- [execution.md](../design/execution.md), "No extension form beyond v2"
- [execution.md](../design/execution.md), "Floats in machine code"
