---
title: "A debugger that goes right after a restart or a forced return panics the VM"
kind: bug
areas: [debugger]
priority: P1
status: open
opened: 2026-12-28
origin: "Re-review of Task 22d's fixes, 2026-12-28, branch feature/standing-frames; older than the branch, filed on the user's word of that day"
---

### What happens

At a stop, an agent sends `RestartFrame` or `ForceReturn` and drops both
halves of its remote before the VM has answered. The process ends in a panic,
"internal: a stop that started an unwind holds it"
(`Interpreter::take_started_unwind`), with the JIT and without it.

The stop puts the unwind it started into the debugger (`Debugger::started`)
and then sends `Continued`. Where nobody receives that event, `tell` detaches
the debugger, and the unwind goes with it. The stop answers
`Served::Unwind` all the same, and the run loop, which raises the unwind at
once, finds none.

It is so since `3b8a3e51e` of 2026-11-17, which built restart and forced
return.

### What should happen

A debugger that goes ends no program. A detach drops what the debugger asked
for and lets the program run on
([debugger.md](../design/debugger.md), "Detaching").

### Program that shows it

A Rust test's agent thread that waits for a stop, sends
`RestartFrame { frame: 0 }` and drops both halves at once, in a loop over new
runs: it panics within the first few of 3,000 turns. It was seen at the
runtime's API only. Not examined: whether the DAP agent of `ns-next`, which
serves the JetBrains plugin and the MCP server, can drop its remote between
the command and the answer, by a `disconnect` or a lost connection.

### Where

`Interpreter::take_started_unwind`, `tell` and the stop's arm that sets
`Debugger::started` in `crates/ns-runtime/src/debugger/mod.rs`;
`crates/ns-runtime/src/debugger/unwinding.rs`. Two ways to fix it, neither
tried:

- the unwind is handed to the run loop outside the debugger, so that it is
  raised although nobody listens any more;
- the stop that finds the remote gone goes on without the unwind. The step
  begun, the restart recorded and the token forgotten have to be undone
  then.
