---
title: "How an image writes an object holding external state is undecided"
kind: design-question
areas: [image, library]
priority: P3
status: open
opened: 2026-09-28
origin: "Image format, open questions"
related: [198]
---

### The question

**Image format.** How an object holding external state (an open file or socket)
is written.

### What decides it

Decided when the first such module arrives.

### Where

- [image-format.md](../design/image-format.md), "Open questions"
- [core-library.md](../design/core-library.md), "Shipped names in the image"

The item's other half, whether upstream strips source at packaging, is [issue
198](0198-whether-upstream-strips-source-at-packaging-time-is.md).
