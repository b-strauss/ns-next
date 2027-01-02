---
title: "`bench_recursion.ns` is 0.7% slower than `master` after the reifying twin"
kind: investigation
areas: [jit]
priority: P2
status: open
opened: 2026-11-01
origin: "Measured 2026-11-01."
related: [455]
---

### What is slow or unexplained

What the reifying twin leaves of the cost a conditional's fallback closure put
on `fib:`'s Boolean path, which was 4.1% before the twin. The lean body runs
none of the reifying code there; where the rest lies was not isolated.

### Measurement

0.670 against 0.665 ms, builds separated (2026-11-01).

### Where

[execution.md](../design/execution.md), "A frame reifies only in its body's
twin", "What reclamation moved".
