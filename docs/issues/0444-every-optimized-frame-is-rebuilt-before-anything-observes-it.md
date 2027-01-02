---
title: "Every optimized frame is rebuilt before anything observes it"
kind: enhancement
areas: [jit, interpreter, memory]
priority: P2
status: open
opened: 2026-12-22
origin: "The design of standing optimized frames, ten decisions with the user on 2026-12-22"
related: [3, 10, 17, 57, 75, 82, 401, 445, 455]
---

### Motivation

Machine code exits before the unwinder, the debugger, an install or a compaction
of the code zone looks at a frame or its code, and every value of an optimized
frame that lives across a send has the place of an interpreter register. So each
of these throws every optimized caller out of its code, a call into a callee
without machine code is a full exit, and a value has a place across a send only
where an interpreter register is bound to it.

Before the switch back after a collection, a caller thrown out went back
only once a budget of 240,000 instructions had run out in baseline code.
Measured then, on 2026-12-22 with the release build of 2026-12-14, a loop
that calls an allocating method: over 126 scavenges the caller's loop
went back into its optimized code 54 times where the loop's body holds
nothing else, 116 times with 5 turns of an inner loop and 126 times with
50.

A first step had such a loop go back in at its next backward jump but one, by
arming its body's budget at each collection's exit. Counted on 2026-12-22 with
another program of that shape, the warm-up and one run of `ns-next bench
--iterations 1 --jit-statistics`, commit `6019d03b` before the switch back and
`269ec0ce` with it:

| The caller's loop | Scavenges | Switches before | Switches now | Armings |
|---|---|---|---|---|
| nothing but the call | 128 | 45 | 129 | 126 |
| 5 turns of an inner loop | 128 | 129 | 131 | 128 |
| 50 turns of an inner loop | 128 | 130 | 130 | 128 |
| a collection at nearly every turn | 130 | 4 | 67 | 66 |

The switches count those after an install too; none was refused. In the
last form the frame meets the next collection in the turn it runs
interpreted, so that it is back for every other one only.

In time this moved little: by three builds a side and eight path lengths,
the first three forms run 0.5%, 1.8% and 0.7% faster and the last is
level. NBody, Havlak, CD and Mandelbrot did not move; DeltaBlue runs 2.5%
faster in its first runs and 0.8% slower once warm
([execution.md](../design/execution.md), "On-stack replacement into
optimized code").

Frames now stand through a collection ([execution.md](../design/execution.md),
"Frames stand through a collection"), through an optimizing compile and through
a debugger's request that stops nothing: none is written out. What remains is a
debugger's stop: each optimized frame is written out as the interpreter's and
leaves its code, a loop is back at its next backward jump, and a frame that
stands in no loop finishes in baseline code. The full exit at a call into a
callee without machine code and the values bound to interpreter registers across
a send are as above.

### Proposal

As designed in [execution.md](../design/execution.md), "Standing
optimized frames", in the steps of its "The order of building it", each
measured before the next: the first two by a plan of their own, the third
to the seventh by one plan, the eighth once its count asks for it.

### Prior art

HotSpot, V8, Strongtalk, Cog and Eastasia keep optimized frames standing
at a collection; the design cites them decision by decision.

### Where

- `crates/ns-runtime/src/jit/` and its `optimizing/`,
  `crates/ns-runtime/src/interpreter/unwind.rs`,
  `crates/ns-runtime/src/heap/frames.rs`, `crates/ns-memory/src/`
- [execution.md](../design/execution.md), "Standing optimized frames"
