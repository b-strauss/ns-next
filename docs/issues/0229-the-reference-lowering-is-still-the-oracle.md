---
title: "The reference lowering is still the oracle the user wants removed eventually"
kind: design-question
areas: [compiler]
priority: P3
status: open
opened: 2026-09-19
origin: "The user, 2026-09-19"
related: [236]
---

### The question

**The reference lowering's future.** It is the oracle today; the user said
(2026-09-19) it should eventually be removed, with the goldens carrying the
tests.

### Options

- Keep it as the oracle every golden runs under.
- Remove it, the goldens carrying the tests.

### What decides it

When it goes is undecided; the reference-lowered shipped artifact ([issue
236](0236-debug-builds-reference-lowered-boot-compiles-source.md)) turns on the
same role of the oracle.

### Where

- [compiler.md](../design/compiler.md), "The reference lowering"
- `compiler/reference.rs`
