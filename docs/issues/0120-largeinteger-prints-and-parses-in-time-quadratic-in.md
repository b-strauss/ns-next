---
title: "A `LargeInteger` prints and parses in time quadratic in its digits"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-09-29
origin: "From `core-library.md`, \"Large integers\". In `docs/OPEN-WORK.md` at the latest since `bba7ac9e` (2026-09-29)."
---

### What is slow or unexplained

**Divide-and-conquer decimal conversion.** `printString` of a `LargeInteger`
divides by `10^19` once per nineteen digits (`arbitrary_integer/conversion.rs`,
`to_decimal`), so an integer of *n* digits prints in time quadratic in *n*;
`num-bigint`'s divide-and-conquer radix conversion, not taken, splits by a power
of the radix and recurses. Parsing a literal is quadratic the same way
(`from_radix_digits`). [core-library.md](../design/core-library.md), "Large
integers".

### Where

- [core-library.md](../design/core-library.md), "Large integers"
- `arbitrary_integer/conversion.rs`
