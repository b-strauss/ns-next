---
title: "A `Float`'s floored `\\\\` can answer the divisor itself"
kind: bug
wrong-output: true
areas: [library]
priority: P1
status: open
opened: 2026-10-11
origin: "Kept by the numbers plan; found by the numbers sub-project's review, 2026-10-11."
related: [309]
---

### What happens

A `Float`'s floored `\\` corrects C's `fmod` by adding the divisor, and that sum
can round to the divisor itself: `-1.0e-20 \\ 1.0` answers `1.0`, outside the
range `[0, 1)` a remainder by `1.0` should lie in (Python answers the same). It
was kept by the numbers plan; found by the numbers sub-project's review,
2026-10-11. The same bullet named a second corner of the tower's `Float`
rounding divisions, [issue
309](0309-exact-divisor-too-small-for-double-beside-float.md).

Checked 2026-12-06: still so -- `float_compute`'s `Arithmetic::Modulo` arm
(`crates/ns-runtime/src/builtins/numbers/tower.rs`) answers `remainder + right`
for a remainder whose sign differs from the divisor's, unrounded against the
divisor.

### What should happen

A floored remainder by `1.0` lies in `[0, 1)`.

### Program that shows it

```
-1.0e-20 \\ 1.0
```

answers `1.0`.

### Where

- `crates/ns-runtime/src/builtins/numbers/tower.rs`, `float_compute`
- [core-library.md](../design/core-library.md), "The numeric tower"
