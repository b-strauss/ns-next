---
title: "A large `Array`, `ByteArray` or `WeakArray` that fits the old space but not its free room still aborts"
kind: bug
areas: [memory]
priority: P1
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22; the probe is older than road step 6."
---

### What happens

`Heap::fields_fit`, behind `array_fits`, `byte_array_fits` and
`weak_array_fits`, compares the object's bytes against the old space's size --
its end less its base -- not against what is left of it above its top, so a
length the probe passes can still find no room, and `allocate_block` then aborts
as running out of memory.

### What should happen

The leaf answers its `ArgumentError`, as it means to.

### Where

`crates/ns-runtime/src/heap.rs`, `Heap::fields_fit`;
[memory.md](../design/memory.md), "Arrays without a `Vec`".
