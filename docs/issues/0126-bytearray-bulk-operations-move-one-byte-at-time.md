---
title: "A `ByteArray`'s bulk operations move one byte at a time"
kind: performance
areas: [library, memory]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted by the `ByteArray` sub-project, 2026-10-13."
---

### What is slow or unexplained

**A `ByteArray`'s bulk operations move one byte at a time.**
`ByteArrayDataMut::copy_within` and `write` (`heap/object.rs`), behind the
leaves that copy into or replace within a `ByteArray`, read and write each byte
through `data_byte` and `set_data_byte`, and `read_element` and `write_element`,
behind a typed array's and a `DataView`'s accessors, assemble the value byte by
byte too. The data are whole words at a 32-byte address, so a word-wise path for
the aligned middle of a range, and a whole-word load for an aligned element, are
open; they matter for the bulk work the alignment exists for. Unmeasured; noted
by the `ByteArray` sub-project, 2026-10-13.
[core-library.md](../design/core-library.md), "`ByteArray` in the heap, the
movers and the image".

### Where

- [core-library.md](../design/core-library.md), "`ByteArray` in the heap, the
  movers and the image"
- `ByteArrayDataMut::copy_within`
- `heap/object.rs`
