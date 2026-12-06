---
title: "A started write refuses a hashed shipped object of another module its graph does not reach"
kind: design-question
areas: [image]
priority: P3
status: open
opened: 2026-11-26
origin: "Image format work, 2026-11-26"
---

### The question

**A started write and a hashed shipped object of another module** (2026-11-26,
with the image format). `write_image` checks a started image's shipped names
after the tag-named hashes have added one for every shipped object with an
identity hash, so a host that hashed a shipped object of another module before
`main:args:` -- a `CollectionsFactory` class, say -- has the write refused even
where the graph does not reach that object
(`a_started_write_refuses_a_hashed_shipped_class_of_another_module`,
`crates/ns-runtime/tests/image.rs`; `docs/spec/image-format.md`,
`image.write.started`). No program reaches such an object before `main:args:`,
so no `build` meets it.

### Options

- Keep the refusal: a started write refuses a hashed shipped object of another
  module, reached or not.
- A started write drops the hashes of shipped objects its graph does not reach.

Whether a started write should instead drop the hashes of shipped objects its
graph does not reach is undecided.

### Where

- [image-format.md](../design/image-format.md), "What `build` writes"
- `write_image`
- `crates/ns-runtime/tests/image.rs`,
  `a_started_write_refuses_a_hashed_shipped_class_of_another_module`
- `docs/spec/image-format.md`, `r[image.write.started]`
