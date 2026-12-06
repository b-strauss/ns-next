---
title: "The refusal of a level over a shipped class side prints the mixin as `class side`"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-11-26
origin: "Undated in the open work, where it stands at the latest since `4c1cdd85` (2026-11-26, \"docs: a level over a shipped class side is refused by the image writer\")."
related: [281]
---

### What happens

The image writer's refusal of a level over a shipped class side prints the mixin
as `class side`.

### What should happen

It names the mixin as `Mixin::reflected_name` would print it, `List class`.

### Program that shows it

`a_level_over_a_shipped_class_side_is_refused`,
`crates/ns-runtime/tests/image.rs`.

### Where

`crates/ns-runtime/src/image/encode.rs`, `encode_class_record`;
`Mixin::reflected_name`.
