---
title: "The recompilee walk never takes a home with a loop of its own"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
related: [72, 93, 444]
---

### What is slow or unexplained

The walk goes up from a block to its home only when the home has been called
`LEAST_HOME_CALLS` times since its budget was armed, which only a body without a
backward jump can show (`jit::recompilable`, `called_repeatedly`;
[execution.md](../design/execution.md), "Inlining", "The recompilee walk"). A
home with a loop of its own is refused even when called often, and is optimized
at its own run-out instead: its budget row cannot tell its entries from its back
edges.

A home refused because it was called fewer than `LEAST_HOME_CALLS` times is not
asked for again either (found 2027-01-02, on branch feature/standing-frames;
older than that branch). The walk then answers the block and after it the loop
method that calls it. Both get copies, optimized code spends no budget, and so
no later run-out comes; the home waits for its own budget, 240,000 instructions
of its own, thousands of calls.

### Measurement

No cost was measured on the twenty-seven sources. Programs written for it,
2027-01-02, x64, Windows, one release build a side, medians of four while other
work ran, so directions only (ms):

| Shape | today | asked for again (prototype) |
|---|---|---|
| a home with one loop over one block | 325 | 159 |
| a later home, its `to:do:` already optimized | 600 | 279 |
| a home with a loop of its own | 229 | 143 |
| a caller entered once, the loop its own | 411 | 359 |

### Proposal or hypotheses

**A refused caller is asked for when it is time** (prototyped 2027-01-02). Where
`recompilable` refuses only because a caller is not hot yet, and the plan would
inline the callee, the caller's budget row is lowered to what is missing; its
own next entries or loop turns run it out, and it is requested as any body is.
Strongtalk raises the home's counter for the same reason (`fixBlockParent`,
`prior-art/strongtalk`, `vm/recompiler/recompiler.cpp:204-215`). No instruction
of either tier changes. Open before it is built:

- A body that waits out a retirement must keep its wait, so only a row at the
  plain wait may be lowered.
- `raise_running` lifts a row below 40,000 back to it at a cache's fill, which
  undoes the lowering.
- Bounce, warm for 3,000 runs, was 21% slower with it, 94 against 114 µs in 14
  rounds, and level from 9,000 runs on. The cause is not known. A guess: a copy
  whose fallback block escapes is retired at other times, which Task 32 of the
  plan of [issue
  444](0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md)
  removes.


A count of entries apart from the back edges' spend would let the walk take it,
and a walk that took a home called once would have its running activation enter
the copy at its loop's head, as a frame enters its own copy there
([execution.md](../design/execution.md), "The optimizing JIT", "The walk up to a
home called once").

From [execution.md](../design/execution.md), "The optimizing JIT", "When a body
is optimized", **the walk up to a home called once**: a frame enters its copy at
a loop's head ("On-stack replacement into optimized code"), so the recompilee
walk could go up to a block's home called once, whose running activation would
enter the copy inlining the block at the home's loop, where today it stops below
such a home (`called_repeatedly`; "Inlining", "The recompilee walk").

### Where

- `jit::recompilable`, `called_repeatedly`, `LEAST_HOME_CALLS`
- [execution.md](../design/execution.md), "The recompilee walk"
