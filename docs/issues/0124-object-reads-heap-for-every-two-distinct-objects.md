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

Optimized code rests on that bit identity: it makes a second box of one double
wherever that is cheaper (`r[vm.machine.float-shadow]`), so an `==` that told
two boxes apart would show a program which tier ran it. The bit identity can
therefore not be given up while optimized code makes second boxes; what stays
open is a cheaper way to the same answer.

### Where

- [object-model.md](../design/object-model.md), "Values and objects"
- `builtins/object_class.rs`
