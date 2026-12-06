---
title: "A mirror walks again what it walked a moment ago"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### What is slow or unexplained

**A mirror walks again what it walked a moment ago** (2026-10-18): a navigated
class mirror holds the way to its class, so every use walks it afresh, and
`superclass` and `gathered:` -- behind a class mirror's `slots`, `methods` and
`nestedClasses` -- walk the chain once per call, so reading every level of a
chain `n` deep through `superclass` costs `n²` steps. And an object mirror's
`slots` asks `getSlot:`'s leaf for each name, which rebuilds the visible slots
each time (`builtins/reflection.rs`, `visible_slots`), `n²` in the slots of the
object. And an object mirror's `slots`, a mixin mirror's `slotsLazy:` and a
class mirror's `gathered:` (`MirrorsFactory.ns`) build their result by repeated
`, {...}` concatenation, `n²` in the members again.

### Proposal or hypotheses

Nothing measures mirrors yet; a leaf answering the names and the values
together, and one walking a whole chain once, are candidates.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "Mirrors
that read".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "Mirrors
  that read"
- `builtins/reflection.rs`
- `MirrorsFactory.ns`
