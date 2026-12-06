---
title: "`become:` is an eager bulk forward, and lazy forwarding is not revisited"
kind: design-question
areas: [memory, interpreter]
priority: P3
status: open
opened: 2026-10-05
origin: "Road step 5, decided with the user 2026-10-05"
---

### The question

**Whether lazy forwarding is revisited.** `become:` is eager, one walk per
forward, because its one consumer, the atomic install, walks the heap anyway.

### Options

- Eager, one walk per forward, as built.
- Spur's lazy forwarders, which would cost every send, `==`, leaf and generated
  code a check, behind the same bulk-forward seam.

### What decides it

Revisit it, behind the same bulk-forward seam, only if a measurement shows
`become:` frequent (decided with the user on 2026-10-05).

### Where

- [object-model.md](../design/object-model.md), "`become:` is an eager bulk
  forward"
- `Heap::forward_identity`
