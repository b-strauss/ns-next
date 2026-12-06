---
title: "A rarely taken path in machine code costs an exit"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "Reviews and measurement of road step 8's fourth stage, 2026-10-30 to 2026-11-01, none of them a wrong outcome"
related: [117]
---

### What is slow or unexplained

An object whose header's guard is `DispatchId::NONE` -- its application past
`DispatchId::LIMIT` -- exits at every own-slot access; a closure stub declines
to copy a block's arguments past the ordinary end, so the interpreter's push
grows the stack, where the growth leaf could make the room; a block whose code
id lies past the machine entry table's 2^20 rows is always called by the
interpreter; a future's clause end, which exits for a future among a leaf's
operands ([issue 117](0117-future-among-leaf-operands-leaves-machine-code.md)),
is unmeasured.

### Where

- `DispatchId::NONE`, `DispatchId::LIMIT`; the closure stubs
  (`crates/ns-runtime/src/jit/stubs.rs`);
  `crates/ns-runtime/src/heap/machine_entries.rs`
- [execution.md](../design/execution.md), "Stage 4: closures, non-local return,
  allocation and the barrier"
