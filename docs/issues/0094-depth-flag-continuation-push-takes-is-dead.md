---
title: "The depth flag a continuation's push takes is dead"
kind: code-quality
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-27
origin: "2026-10-27."
---

### What to do

Removing the flag, and `Popped::counted` with it if nothing else reads it,
changes the return path, which `cargo xtask gates codegen` holds to a budget and
the measuring protocol ([execution.md](../design/execution.md), "What removing
the re-entries moved"; every compared binary built with the same explicit
`RUSTFLAGS`, three builds a side) must time before it is kept.
[compiler.md](../design/compiler.md), "How the limit counts";
[execution.md](../design/execution.md), "The depth limit".

### Where

- [execution.md](../design/execution.md), "What removing the re-entries moved"
- [compiler.md](../design/compiler.md), "How the limit counts"
- [execution.md](../design/execution.md), "The depth limit"
- `Mutator::push_continuation`
- `vm::finish`
- `Popped::counted`

### Why

**The depth flag a continuation's push takes is dead** (2026-10-27).
`Mutator::push_continuation` takes `replaced_counted`, whether the activation a
continuation replaces counted against the depth limit, which `vm::finish` and
`apply_continuation` thread through from the popped frame (`Popped::counted`),
so that a block a continuation pushes in its place could stay exempt. Only the
native loops ever replaced an exempt activation; since `whileTrue:`,
`whileFalse:` and `Array>>do:` are Newspeak, every exempt activation delivers,
and everything `push_continuation` pushes is counted.
