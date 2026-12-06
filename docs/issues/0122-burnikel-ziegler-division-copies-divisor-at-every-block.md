---
title: "Burnikel-Ziegler division copies the divisor at every block and level"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-09-29
origin: "From `core-library.md`, \"Large integers\"; as upstream `num-bigint` does. In `docs/OPEN-WORK.md` at the latest since `bba7ac9e` (2026-09-29)."
---

### What is slow or unexplained

**Burnikel-Ziegler division copies the divisor at every block and level**
(`arbitrary_integer/division.rs`: `divide_blocks` passes `divisor.to_vec()` per
block, `divide_two_blocks_by_one` clones both divisor halves and
`divide_three_halves_by_two` the high one per call), as upstream `num-bigint`
does. Lending the slices instead removes an allocation and a copy per recursive
step; unmeasured. [core-library.md](../design/core-library.md), "Large
integers".

### Where

- [core-library.md](../design/core-library.md), "Large integers"
- `arbitrary_integer/division.rs`
