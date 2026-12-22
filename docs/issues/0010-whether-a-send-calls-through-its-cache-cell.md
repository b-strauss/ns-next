---
title: "Whether a send calls through its cache cell or through a patched direct call is unmeasured"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "Road step 8's third stage's measurement, 2026-10-29"
related: [444]
---

### What is slow or unexplained

Left to road step 8, and measured: whether a send calls through its cache cell
or through a patched direct call, which stage 3's measurement could not isolate
([execution.md](../design/execution.md), "What sends in machine code moved").

### Proposal or hypotheses

A measurement of the two, by the measuring protocol
([execution.md](../design/execution.md), "What removing the re-entries moved").

Decided with the user on 2026-12-22
([execution.md](../design/execution.md), "Standing optimized frames",
decision 5): where a compile knows the callee, the call checks nothing
again and holds the callee's address in its instruction. This issue's
measurement is made in that step, the direct call against an address
loaded from a table; the table is taken if the direct call gains
nothing.

### Where

- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes", "What sends in machine code moved"
- `crates/ns-runtime/src/interpreter/inline_cache/cells.rs`,
  `crates/ns-runtime/src/jit/sends.rs`
