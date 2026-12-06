---
title: "A level over a shipped class side cannot be written into an image"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-11-26
origin: "Undated in the open work, where it stands at the latest since `4c1cdd85` (2026-11-26, \"docs: a level over a shipped class side is refused by the image writer\")."
related: [282]
---

### What happens

A program whose `<:` clause names a shipped metaclass -- `List class`, handed in
as a factory argument -- applies that class side as a mixin and runs, but the
image writer refuses the level the clause added, since no shipped name names a
level over a class side.

### What should happen

Undecided: whether the shipped names should gain a kind for such a level, and
the loader resolve it.

### Program that shows it

`a_level_over_a_shipped_class_side_is_refused`,
`crates/ns-runtime/tests/image.rs`.

### Where

`crates/ns-runtime/src/image/encode.rs`, `encode_class_record`;
`crates/ns-runtime/src/image/shipped_names.rs`; `docs/spec/image-format.md`,
`image.write.refusals`.
