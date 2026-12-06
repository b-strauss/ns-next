---
title: "An `own_index` bound is unchecked at load"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `c1b07d78` (2026-10-03, \"docs: the object representation is built, and road step 3b is next\"); recorded as accepted.."
---

### What happens

An `own_index` bound is unchecked — wrong but safe output, accepted; it stays safe because every access is bounds-checked per object, against the object's own word count in the space ([memory.md](../design/memory.md), "The object space").

### What should happen

The decoder refuses an out-of-bound `own_index`.

### Where

`crates/ns-runtime/src/image/decode.rs`; [image-format.md](../design/image-format.md), "Verification".
