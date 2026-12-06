---
title: "A non-private lexical site computes N on every guard mismatch"
kind: performance
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What is slow or unexplained

A non-private lexical site computes N on every guard mismatch, though only the
megamorphic probe needs it, and the miss block takes the receiver by value (a
possible store-forwarding stall). `vm::run` gained 48 instructions in its miss
blocks.

### Measurement

Neither is measured.

### Where

- The lexical send's miss path
  (`crates/ns-runtime/src/interpreter/inline_cache.rs`), `vm::run`
- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes"
