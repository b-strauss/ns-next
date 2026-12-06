---
title: "An ephemeron's finalizer is held and never run"
kind: enhancement
areas: [memory, library]
priority: P2
status: open
opened: 2026-10-16
origin: "Decided with the user on 2026-10-16: it comes with the actors' event loop."
---

### Motivation

**Running an ephemeron's finalizer comes with the actors' event loop** (decided
with the user on 2026-10-16). Today an `Ephemeron`'s finalizer is held and never
run: a collection whose key is reached by nothing but ephemerons mourns it,
setting its key, value and finalizer to `nil`. A finalizer needs a point at
which code may run without interrupting the program, which a turn of the event
loop gives; the collector then fires an ephemeron instead -- keeps its key and
value and queues it -- and the loop runs the finalizer between turns, as
JavaScript's `FinalizationRegistry` does.
[core-library.md](../design/core-library.md), "Weak references".

### Where

- [core-library.md](../design/core-library.md), "Weak references"
