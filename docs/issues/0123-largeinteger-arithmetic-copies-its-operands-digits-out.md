---
title: "`LargeInteger` arithmetic copies its operands' digits out"
kind: performance
areas: [library, memory]
priority: P3
status: open
opened: 2026-10-03
origin: "From `core-library.md`, \"Large integers\", and `memory.md`, \"Known rough edges in the seam\"; since road step 3a. In `docs/OPEN-WORK.md` at the latest since `c1b07d78` (2026-10-03)."
related: [452]
---

### What is slow or unexplained

**`LargeInteger` arithmetic copies its operands' digits out.** `=`, `hash`, the
comparisons and the sign tests read a `LargeInteger`'s digits in place
(`Heap::with_large_integer`), in `builtins/numbers/` and the derived equality
and hash of `builtins/value.rs`, since road step 3a keeps the digits inline in
the object. Arithmetic, `printString` and the other leaves that compute still
take each operand through `Heap::large_integer` (`execute_large_integer`,
`integer_operand`), an allocation and a pass over every digit before the
operation, which for a short integer can dominate it. Lending the operands to
`arbitrary_integer/`, which already works on `&[u64]`, would remove the copy;
the result is still allocated through `Mutator::new_integer`. Unmeasured.
[core-library.md](../design/core-library.md), "Large integers";
[memory.md](../design/memory.md), "Known rough edges in the seam".

### Where

- [core-library.md](../design/core-library.md), "Large integers"
- [memory.md](../design/memory.md), "Known rough edges in the seam"
- `Heap::with_large_integer`
- `builtins/numbers/`
- `builtins/value.rs`
- `Heap::large_integer`
- `arbitrary_integer/`
- `Mutator::new_integer`
