---
title: "A large object is filled with `nil` store by store"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-09
origin: "Machine-level experiments noted with the user on 2026-11-09, last of all on the road"
related: [77, 79, 83]
---

### What is slow or unexplained

Last of all on the road, once everything before it is done: machine-level
experiments, each measured (noted with the user on 2026-11-09, for future
optimization). Small gains, none worth a step of its own before the structural
ones; each needs the encoder form, its `iced-x86` check, the AArch64 counterpart
where one applies, and a measurement. The encoder today has `move_if` (`cmov`)
and `multiply_checked`, none of these experiments' forms.

**`rep stosq` to initialize a large object**: an `Array new:` of about 1-2 KB
and more filled with `nil` in one instruction, unrolled stores below. `Array
new:` allocates in machine code only up to 253 elements, about 2 KB, and leaves
it through the mirror method leaf past that (2026-12-07; [issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md)).

### Where

The allocation idioms (`crates/ns-runtime/src/jit/macro_assembler.rs`);
[memory.md](../design/memory.md), "Inline allocation".
