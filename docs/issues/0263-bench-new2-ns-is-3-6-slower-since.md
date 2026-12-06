---
title: "`bench_new2.ns` is 3.6% slower since `Top`, `Value` and `Number`"
kind: performance
areas: [interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "The measurement of `Top`, `Value` and `Number`; undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
related: [109]
---

### What is slow or unexplained

`bench_new2.ns` is 3.6% slower since `Top`, `Value` and `Number`: a real regression.

### Proposal or hypotheses

A known recovery: [issue 109](0109-initializeslot-checks-value-slot-on-every-store-not.md).

### Where

[execution.md](../design/execution.md), "What `Top`, `Value` and `Number` cost".
