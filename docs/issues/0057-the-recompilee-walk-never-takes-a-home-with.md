---
title: "The recompilee walk never takes a home with a loop of its own"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
related: [72, 93]
---

### What is slow or unexplained

The walk goes up from a block to its home only when the home has been called
`LEAST_HOME_CALLS` times since its budget was armed, which only a body without a
backward jump can show (`jit::recompilable`, `called_repeatedly`;
[execution.md](../design/execution.md), "Inlining", "The recompilee walk"). A
home with a loop of its own is refused even when called often, and is optimized
at its own run-out instead: its budget row cannot tell its entries from its back
edges.

### Measurement

No cost was measured on the twenty-seven sources.

### Proposal or hypotheses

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
