---
title: "No `setClass:` changes an object's class to one of another shape"
kind: design-question
areas: [library, memory, interpreter]
priority: P2
status: open
opened: 2026-10-05
origin: "Road step 5, `become:` as an eager bulk forward, 2026-10-05; made a topic of its own 2026-11-24"
related: [9]
---

### The question

**Whether a shape-changing `setClass:` is ever offered, and at what cost.** §8.2
makes it possible to change the class of an individual object; with `become:` an
eager bulk forward, changing one object to a class of another shape would pay a
walk of the whole heap for one object. Road step 5b2a leaves it out. It is the
specification's gap `r[semantics.gap.reflection.object-class]`, a topic of its
own (decided with the user on 2026-11-24,
[specification.md](../design/specification.md), "The second batch's deviations",
decision 7).

### Options

- The canonical Newspeak's `setClass:` rewrites the class word in place
  (`changeClassOf:to:`).
- Primordial Soup offers none.
- On ns-next's eager bulk forward, a walk of the whole heap for one object.

### What decides it

Open besides the cost are what happens to the slots the two classes do not
share, and what it may do to a value object, a builtin instance or the receiver
of a running activation.

### Where

- [object-model.md](../design/object-model.md), "`become:` is an eager bulk
  forward"
- [specification.md](../design/specification.md), "The second batch's
  deviations", decision 7
- `r[semantics.gap.reflection.object-class]`
