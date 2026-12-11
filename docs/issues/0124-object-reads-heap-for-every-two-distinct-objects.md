---
title: "`Object>>==` reads the heap for every two distinct objects"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-10-02
origin: "Noted 2026-10-02."
related: [231]
---

### What is slow or unexplained

**`Object>>==` reads the heap for every two distinct objects.** The identity
leaf (`builtins/object_class.rs`, `identical`) gives a boxed `Float` bit
identity, so `==` of two distinct handles asks the heap whether both are boxed
floats before it answers `false`. Spur and Primordial Soup compare a boxed float
by its object identity and read nothing; giving bit identity up for that is a
design question, which a measurement of what the read costs a program should
inform. Unmeasured; noted 2026-10-02.
[object-model.md](../design/object-model.md), "Values and objects".

### Where

- [object-model.md](../design/object-model.md), "Values and objects"
- `builtins/object_class.rs`
