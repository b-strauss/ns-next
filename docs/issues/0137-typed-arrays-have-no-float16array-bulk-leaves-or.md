---
title: "The typed arrays have no `Float16Array`, bulk leaves or reading cursor"
kind: enhancement
areas: [library]
priority: P3
status: open
opened: 2026-10-12
origin: "Noted with the user on 2026-10-12, none needed yet."
---

### Motivation

**Beyond the typed arrays and `DataView`** (noted with the user on 2026-10-12,
none needed yet): `Float16Array`, once Rust has a stable `f16` or with the GPU
API; bulk leaves over a typed array -- `add:into:`, `dot:`, and a `byteSwap`
that converts a big-endian block once; a reading view with a cursor
(`nextUint32` and the like) for parsers; and `List` applying the kernel's
sequence mixin. [core-library.md](../design/core-library.md), "`ByteArray`,
`StringBuilder` and the views".

### Where

- [core-library.md](../design/core-library.md), "`ByteArray`, `StringBuilder`
  and the views"
