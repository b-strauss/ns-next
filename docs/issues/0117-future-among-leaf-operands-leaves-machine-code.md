---
title: "A future among a leaf's operands leaves machine code"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-10-31
origin: "Noted 2026-10-31."
related: [27]
---

### What is slow or unexplained

**A future as a leaf's operand leaves machine code** (noted 2026-10-31).
`ResolveFuture` forces a future by a compiled call of its `resolve`, and
`resolve` runs a whole chain of futures in machine code, but a future met as an
operand where no value is taken still exits: `InitializeSlot` handed a future
for a value's slot, and a leaf that declined for a future among its operands --
a mirror row, or a primitive method's leaf -- once the program has made a future
(`interpreter::mirror::send_inlined_for_machine_code` answers `Exit` for any
decline then). The interpreter sees a resolved one through and forces any other
under `Continuation::Reexecute`, running the instruction again interpreted
([execution.md](../design/execution.md), "Running an instruction again after
forcing a future"). A sibling's future handed to a leaf inside a slot clause --
`sum = 1 + base` -- can take that path, and each exit spends the exiting body's
exit budget, so a clause doing it often enough has its initializer abandoned.
How machine code should see through a future among a leaf's operands, and what
it costs, is open.

### Where

- [execution.md](../design/execution.md), "Running an instruction again after
  forcing a future"
- `interpreter::mirror::send_inlined_for_machine_code`
- `Continuation::Reexecute`
