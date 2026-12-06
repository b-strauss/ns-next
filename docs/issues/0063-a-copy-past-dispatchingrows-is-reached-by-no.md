---
title: "A copy past `DISPATCHING_ROWS` is reached by no `super` or private lexical send"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
---

### What is slow or unexplained

A body's block holds eight rows, so a ninth key's copy stands in none,
and a `super` or private lexical send of that key runs the baseline
code, while an interpreted send reaches it through the key's lookup
(`jit::called`) and a receiver-guarded cell names it directly
([execution.md](../design/execution.md), "Speculation").

### Where

`DISPATCHING_ROWS` (`crates/ns-runtime/src/heap/optimized_copies.rs`); `jit::called`.
