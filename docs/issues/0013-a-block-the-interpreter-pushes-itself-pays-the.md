---
title: "A block the interpreter pushes itself pays the bridge into its machine code"
kind: performance
areas: [jit, interpreter]
priority: P2
status: open
opened: 2026-10-29
origin: "Road step 8's entry at a send, 2026-10-29; accepted with the user until stage 4, which left these pushes"
related: [16]
---

### What is slow or unexplained

**A block the interpreter pushes above its sender's window pays the bridge**
(accepted with the user on 2026-10-29 until stage 4, which left these pushes to
it). An interpreted `value` send and its kin call a block's machine code through
the closure call stub, as a method's (`jit::called_closure`), once a push of the
block has written its machine entry row, and every compiled send that activates
a block calls it through a closure stub, but the interpreter's own pushes of a
block -- for `ifTrue:` and its relatives sent a block that is no literal,
`ifNotNil:` and its relatives, a mirror row's failure block, a future's
computation -- are entered at the push.

Of the bridge itself, `run_machine_code` still clones two `Rc`s at every entry,
the zone's and the entry block's; and `vm::run_stretch`'s `Transfer::Stopped`
arm repeats the five reloads of its `Switched` arm, left as it is since a change
there costs a codegen round for nothing measured.

### Measurement

The entry at the push costs about 8.5 ns more than interpreting a
one-instruction block -- the switch, `jit::run_machine_code`, `jit::entered`,
the entry stub saving and restoring eight registers
([execution.md](../design/execution.md), "What the entry at a send moved").

### Where

- `jit::called_closure`, `jit::run_machine_code`, `jit::entered`;
  `vm::run_stretch`'s `Transfer::Stopped` and `Switched` arms
- [execution.md](../design/execution.md), "The entry at a send", "What the entry
  at a send moved"
