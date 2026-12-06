---
title: "Writing an image of more than about four billion objects aborts instead of refusing"
kind: bug
areas: [image]
priority: P1
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `a3f83f8a` (2026-10-03, \"docs: the object space is built, and road step 4 is next\")."
---

### What happens

The encoder writes object ids and counts through `u32_field`, which asserts that
a count fits 32 bits; while a handle was a 32-bit index no heap could pass it,
but a 64-bit offset no longer caps the object count, so a heap past `u32::MAX`
objects is now reachable and `build` aborts on it.

### What should happen

Refusing it with an encode error, or widening the ids on the wire, would close
it.

### Where

`crates/ns-runtime/src/image/encode.rs`, `u32_field`;
[image-format.md](../design/image-format.md), "The instruction encoding" ("A
count past its field refuses the image").
