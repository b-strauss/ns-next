---
title: "`new` as compiled code's reviews left four small cleanups"
kind: code-quality
areas: [compiler, memory, image]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What to do

- [ ] The reference lowering's `Body::prologue` (`compiler/reference.rs`) does
  not stop lowering once the body is too large, as `lower.rs`'s prologue does.
- [ ] `Heap::frame_kind` (`heap.rs`) calls `InitializerBody::of_frame_tag` twice
  for one tag.
- [ ] `RETIRED_CODE_KIND_TAGS`'s doc in `image/opcodes.rs` names the reader of
  the live tags loosely, as "`decode`".
- [ ] A doc comment above
  `past_sixteen_bits_the_other_tables_take_the_wide_form`
  (`bytecode/compact.rs`) is wrapped unevenly.

### Where

As listed.

### Why

Review leftovers.
