---
title: "An exact divisor too small for a double beside a `Float` signals division by zero"
kind: bug
areas: [library]
priority: P1
status: open
opened: 2026-10-11
origin: "Kept by the numbers plan; found by the numbers sub-project's review, 2026-10-11."
related: [308]
---

### What happens

`float_compute` (`crates/ns-runtime/src/builtins/numbers/tower.rs`) tests the
divisor for zero after rounding it to a double, so an exact divisor too small
for a double -- a `Fraction` below the smallest subnormal -- beside a `Float`
signals "division by zero" though it is not zero. It was kept by the numbers
plan; found by the numbers sub-project's review, 2026-10-11. The same bullet
named a second corner of the tower's `Float` rounding divisions, [issue
308](0308-a-float-floored-can-answer-the-divisor-itself.md).

Checked 2026-12-06: still so -- `float_compute` takes both operands as `f64` and
refuses `right == 0.0` for `//`, `\\`, `quo:` and `rem:`.

### What should happen

The divisor is tested for zero before it is rounded, so that an exact divisor
that is not zero is never reported as one.

### Where

- `crates/ns-runtime/src/builtins/numbers/tower.rs`, `float_compute`
- [core-library.md](../design/core-library.md), "The numeric tower"
