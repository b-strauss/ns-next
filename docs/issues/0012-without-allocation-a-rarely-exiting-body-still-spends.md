---
title: "Without allocation, a rarely exiting body still spends a bounded share interpreted"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
related: [28, 246, 331]
---

### What is slow or unexplained

In a run that allocates nothing the exit counts never decay, and an abandoned
body is revived only by its interpreted entries: 4,096 of them, doubling at each
further abandonment up to 65,536 (`jit::REVIVAL_ENTRIES`,
`jit::MAXIMUM_REVIVAL_DOUBLINGS`; [execution.md](../design/execution.md), "The
baseline JIT's foundation"). A body that exits once in N calls so runs 64·N
calls in machine code between waits of at most 65,536 interpreted calls: an
interpreted share below 65,536 / (65,536 + 64·N), about half for an exit in a
thousand calls and a tenth for one in ten thousand, where an always-exiting body
should be interpreted.

### Measurement

Stage 4's measurement found no program that needs it: of the twenty-three
sources only CD and `bench_signal` abandon a body at all, and both allocate
([execution.md](../design/execution.md), "What reclamation moved"). Related:
[issue 331](0331-caller-entered-once-and-compiled-by-on-stack.md), [issue
246](0246-bench-signal-ns-is-0-9-slower-for.md).

### Proposal or hypotheses

Telling the two apart needs the count of the body's calls in machine code, which
the hot path does not keep; whether to count them, or to pace the decay by
something other than allocation (polls, entries), is open.

### Where

- `jit::REVIVAL_ENTRIES`, `jit::MAXIMUM_REVIVAL_DOUBLINGS`
  (`crates/ns-runtime/src/jit/mod.rs`)
- [execution.md](../design/execution.md), "The baseline JIT's foundation", "What
  reclamation moved"
