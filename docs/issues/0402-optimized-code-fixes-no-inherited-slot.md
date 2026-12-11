---
title: "Optimized code fixes no inherited slot, `self` send or outer walk's structure"
kind: enhancement
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user, 2026-11-04 and 2026-11-05"
related: [69]
---

### Motivation

Road step 9's design ([execution.md](../design/execution.md), "The optimizing
JIT", designed with the user on 2026-11-04 and 2026-11-05 in fourteen decisions)
customizes optimized code to its receiver; what is built customizes only part of
it.

### Proposal

What is built customizes a method body's own slots per key ("Speculation", "The
key and the copies", "Own slots at fixed offsets"), each inlined callee to its
arm's receiver application, its own slots read at that application's base, and a
block compiled with its home to that home's ("Inlining"). What is not: every
inherited slot a fixed offset too, every send to `self` bound at compile time,
and every outer walk's structure fixed (the enclosing object is still loaded, a
class object existing per enclosing instance), whose fixed structure inlining is
what pays for; a block created by baseline code has no home that could customize
it.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Customization"
- [execution.md](../design/execution.md), "Speculation", "The key and the
  copies", "Own slots at fixed offsets"
- `jit/mod.rs`, `CustomizationKey`
