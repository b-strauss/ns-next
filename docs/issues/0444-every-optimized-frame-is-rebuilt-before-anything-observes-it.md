---
title: "Every optimized frame is rebuilt before anything observes it"
kind: enhancement
areas: [jit, interpreter, memory]
priority: P2
status: open
opened: 2026-12-22
origin: "The design of standing optimized frames, ten decisions with the user on 2026-12-22"
related: [3, 10, 17, 75, 82]
---

### Motivation

Machine code exits before the collector, the unwinder or the debugger
looks at a frame, and an optimized frame is the interpreter's word for
word at every interrupt point. So a collection throws every optimized
caller out of its code, a call into a callee without machine code is a
full exit, and a value has a place across a send only where an
interpreter register is bound to it.

Measured on 2026-12-22 with the release build of 2026-12-14, a loop that
calls an allocating method: over 126 scavenges the caller's loop went
back into its optimized code 54 times where the loop's body holds
nothing else, 116 times with 5 turns of an inner loop and 126 times with
50, since before the switch back after a collection it went back only
once a budget of 240,000 instructions had run out in baseline code. What
that cost in time was not measured.

The switch back (`jit::arm_for_switch_back`) has such a loop go back in
at its next backward jump but one. What remains is the exit itself: at
every collection each optimized frame of the stretch is written out as
the interpreter's and leaves its code, a loop runs one turn interpreted
before it is back, and a frame that stands in no loop finishes in
baseline code. The full exit at a call into a callee without machine
code and the values bound to interpreter registers across a send are as
above.

### Proposal

As designed in [execution.md](../design/execution.md), "Standing
optimized frames", in the steps of its "The order of building it", each
step with a plan and a measurement of its own.

### Prior art

HotSpot, V8, Strongtalk, Cog and Eastasia keep optimized frames standing
at a collection; the design cites them decision by decision.

### Where

- `crates/ns-runtime/src/jit/` and its `optimizing/`,
  `crates/ns-runtime/src/interpreter/unwind.rs`,
  `crates/ns-runtime/src/heap/frames.rs`, `crates/ns-memory/src/`
- [execution.md](../design/execution.md), "Standing optimized frames"
