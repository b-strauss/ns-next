---
title: "An evaluation at a stop searches the outer frame's variables once per variable"
kind: performance
areas: [debugger]
priority: P3
status: open
opened: 2026-12-29
origin: "A slow test under PAUSE_DEBUGGER, 2026-12-29, branch feature/standing-frames; older than the branch, filed on the user's word of that day"
---

### What is slow or unexplained

An expression evaluated at a stop inside a block asks for every variable in
its scope whether it may be assigned (`assignabilities`). For one the block
reads from an enclosing frame by reference it asks
`OuterFrame::may_have_copied`, which searches the enclosing body's variable
table from its start for the entry of that register. *n* variables over a
table of *n* entries make *n*² looks at each evaluation, so the cost of a stop
grows with the square of the method's variables.

No answer is wrong. The code reads the same since 2026-11-16.

It shows in the reference lowering, where a block reads every enclosing
variable by reference. In the optimized lowering a block is handed copies, or
a vector, and asks only for the variables a fallback block reads by
reference.

### Measurement

A debug build on Windows x64 under `PAUSE_DEBUGGER` and `OPTIMIZE_EARLY`,
pacing thin, seed 7, the reader evaluating eight expressions a stop. The
program is one method of many locals with a block in it, under the reference
lowering, one run each, other builds running beside it: enough to show the
growth, no measure of the time.

| Locals | as it is | without the search |
|---|---|---|
| 4,000 | 31.5 s | 7.3 s |
| 8,000 | 98 s | 11.2 s |

A test with some 65,000 locals took 1,509 s in the CI's run `debugger-pauses`
until it was made to run in the optimized lowering alone.

### Proposal or hypotheses

`OuterFrame` lists the entries of its own registers by register once, at the
first ask, as it lists its inlined blocks' temporaries (`temporaries`), and
`may_have_copied` looks the register up. `assignabilities` already keeps one
`OuterFrame` a depth, so the list is made once per evaluation. A test counts
the looks at *n* and 2 *n* variables.

### Where

`OuterFrame::may_have_copied` in `crates/ns-runtime/src/debugger/stack.rs`;
its one caller, `assignabilities`, in
`crates/ns-runtime/src/debugger/evaluation.rs`.
