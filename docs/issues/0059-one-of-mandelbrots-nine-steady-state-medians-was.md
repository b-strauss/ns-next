---
title: "One of Mandelbrot's nine steady-state medians was slow"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "The steady-state comparison against Java, 2026-11-09"
related: [58]
---

### What is slow or unexplained

*Mandelbrot's one slow median*: in the steady-state comparison against Java
(2026-11-09) one of Mandelbrot's nine `bench` medians, on build c, was 1968 ms,
two of its three runs slow, against 1781 to 1808 ms for the other eight. Not
looked into.

### Where

[execution.md](../design/execution.md), "Against Java";
`benchmarks/are-we-fast-yet/newspeak/Mandelbrot.ns`.
