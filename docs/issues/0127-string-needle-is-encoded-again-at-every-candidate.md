---
title: "A `String` needle is encoded again at every candidate position of a `ByteArray` search"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
---

### What is slow or unexplained

**A `String` needle is encoded again at every candidate position.** `ByteArray`'s `indexOf:startingAt:`, `lastIndexOf:startingAt:`, `startsWith:` and `endsWith:` with a `String` argument (`builtins/bytes.rs`) compare it as its UTF-8 bytes by encoding it while they compare, allocating nothing, but anew at each position they try: O(n·m) with an encoder's constant per byte, where encoding a non-ASCII needle once into a buffer would cost one allocation. Unmeasured; noted 2026-10-13. [core-library.md](../design/core-library.md), "`ByteArray`'s protocol".

### Where

- [core-library.md](../design/core-library.md), "`ByteArray`'s protocol"
- `builtins/bytes.rs`
