---
title: "Whether a send calls through its cache cell or through a patched direct call is unmeasured"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "Road step 8's third stage's measurement, 2026-10-29"
---

### What is slow or unexplained

Left to road step 8, and measured: whether a send calls through its cache cell
or through a patched direct call, which stage 3's measurement could not isolate
([execution.md](../design/execution.md), "What sends in machine code moved").

### Proposal or hypotheses

A measurement of the two, by the measuring protocol
([execution.md](../design/execution.md), "What removing the re-entries moved").

### Where

- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes", "What sends in machine code moved"
- `crates/ns-runtime/src/interpreter/inline_cache/cells.rs`,
  `crates/ns-runtime/src/jit/sends.rs`
