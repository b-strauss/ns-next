---
title: "`Mutator.builtin_classes` is a `Vec` whose bounds check sits at every inlined `act`"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "From the measurement of the class accessors' cost (`execution.md`, \"What the class accessors cost\"). In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### What is slow or unexplained

**`Mutator.builtin_classes` as a fixed-size array** instead of a `Vec`
(`interpreter/mod.rs:255`). `builtin_class(kind)` carries a bounds check, and
the fast-path arm puts it and its cold panic block at every site `act` is
inlined into; an array would return most of `vm::run`'s growth from 6,507 to
6,626 instructions as headroom under LLVM's inlining threshold. It needs the
bootstrap restructured: `World::new` must initialise the field before any class
object exists, and `build_builtin_classes` builds them through the `Mutator`
itself. A forged placeholder handle, `Option` and `MaybeUninit` were rejected:
each breaks a handle invariant, puts the check back, or needs `unsafe`.
[execution.md](../design/execution.md), "What the class accessors cost".

### Where

- [execution.md](../design/execution.md), "What the class accessors cost"
- `interpreter/mod.rs:255`
- `vm::run`
- `World::new`
