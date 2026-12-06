---
title: "A program-chosen size can get the process OOM-killed on an overcommitting system"
kind: bug
areas: [memory, library]
priority: P1
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `0cce74c5` (2026-10-01, \"docs: Are We Fast Yet stage 2, mixed arithmetic and the bit operations it added\")."
---

### What happens

`<<`, `Array new:`, `ByteArray new:` and `WeakArray new:` probe a program-chosen
size with `try_reserve_exact`, which refuses an impossible size on Windows but
on a system that overcommits (Linux) can succeed, and the process is then
OOM-killed while the zeros are written. No such leaf can tell an affordable size
from one the system will accept and then kill for.

### What should happen

A program-chosen size is meant never to abort the process.

### Where

`crates/ns-runtime/src/builtins/collections.rs`, `allocate`, through
`Heap::array_fits`, which probes an `Array` at or above the large-object
threshold; `heap.rs`, `Heap::byte_array_fits`, behind every leaf that makes a
`ByteArray` of a size the program chose, and `Heap::weak_array_fits`, behind
`WeakArray new:`; and `builtins/numbers/mod.rs`, `shift_left`, which reaches
`ArbitraryInteger::shift_left`
(`crates/ns-runtime/src/arbitrary_integer/mod.rs`), where the digits are
reserved; [core-library.md](../design/core-library.md), "Large integers".
