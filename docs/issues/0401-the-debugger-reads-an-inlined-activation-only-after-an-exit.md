---
title: "The debugger reads an inlined activation only after an exit"
kind: enhancement
areas: [debugger, jit]
priority: P3
status: open
opened: 2026-10-27
origin: "Road step 7c, the deoptimization contract, decided with the user 2026-10-27"
---

### Motivation

From [execution.md](../design/execution.md), "The deoptimization contract",
"Observers": any other request for an inlined activation as an object runs after
an exit, which writes it as an activation, and its frame goes on in baseline
code -- the debugger, a stack trace, an activation mirror; every write to an
activation, a restart and a forced return likewise. A leaf that reads its own
frame inside an inlined scope reads the scope's activation as the interpreter's
(`jit/materialize.rs`, `inlined_leaf_frame`).

### Proposal

Reading one through its metadata without leaving the code, as Strongtalk's
`vframe`s read (`prior-art/strongtalk/vm/prims/vframe_prims.cpp:67-214`), stays
open to the debugger.

### Where

- [execution.md](../design/execution.md), "The deoptimization contract",
  "Observers"
- `jit/materialize.rs`, `inlined_leaf_frame`
