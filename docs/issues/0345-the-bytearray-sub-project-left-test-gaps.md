---
title: "The `ByteArray` sub-project left test gaps"
kind: missing-test
areas: [memory, library, image]
priority: P2
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13, the `ByteArray` sub-project."
---

### What to do

- [ ] The movers' test (`heap.rs`,
  `an_aligned_byte_array_keeps_its_bytes_through_every_mover_at_every_position`)
  has no `ByteArray` of size 0 and none large enough for an overflow word.
- [ ] The integration round trip (`tests/image.rs`) does not assert the decoded
  data's alignment, which only the unit test checks.
- [ ] `inspect` is not run over every cut of a byte-array image.
- [ ] No image test gives a byte-array body a class record's header (a program's
  class) rather than a shipped one.
- [ ] `ByteArray new:`'s refusal of a size the operating system will not commit
  has no test, since no portable one can provoke it.
- [ ] No golden appends `''` to a builder whose data are full.
- [ ] `a_typed_array_has_the_sequence_protocol` cannot tell an `Int16Array`'s
  copy from a `Uint16Array`'s.
- [ ] A `LargeInteger` index is not pinned by a golden.
- [ ] The crafted-slot tests cover a `BigEndianDataView` and one typed array,
  not `LittleEndianDataView` or the other kinds.

### Where

`crates/ns-runtime/src/heap.rs`; `crates/ns-runtime/tests/image.rs`;
[core-library.md](../design/core-library.md), "Errors and tests";
`r[vm.heap.every-mover-realigns]`.

### Why

The first gap leaves `r[vm.heap.every-mover-realigns]`, an invariant `CLAUDE.md`
lists, untested at its edges.
