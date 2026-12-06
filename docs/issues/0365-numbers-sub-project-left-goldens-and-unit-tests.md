---
title: "The numbers sub-project left goldens and unit tests out"
kind: missing-test
areas: [library]
priority: P3
status: open
opened: 2026-10-11
origin: "Noted in the numbers sub-project's reviews, 2026-10-11."
---

### What to do

- [ ] Goldens for a `LargeInteger` receiver of `/`, `quo:` and `rem:`, a
  negative divisor of `quo:` and `rem:`, a `Fraction` with a `Float` under `//`
  and `\\`, `(-1/2) rounded`, and the class-side `LargeInteger parse: …` (a send
  to the subclass, which declines and ends in doesNotUnderstand:).
- [ ] Unit tests for a negative `shift_right` at a 64-bit boundary, for
  `float_text`'s precision text of zero and of 21 digits.
- [ ] `numeric_hash`'s test of `1/P`, which should assert the infinity's hash.

### Where

`goldens/`; `crates/ns-runtime/src/builtins/numbers/`.

### Why

Untested cases of the tower.
