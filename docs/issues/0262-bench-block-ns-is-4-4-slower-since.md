---
title: "`bench_block.ns` is 4.4% slower since the value conditions"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "The value conditions' measurement; undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`bench_block.ns` is 4.4% slower since the value conditions. Not isolated.

### Proposal or hypotheses

Hypothesis (a), the seeded symbol, is refuted; (b), the extra `Value`-level
class object, and (c), hardware counters, are to run.

### Where

[execution.md](../design/execution.md), "What the value conditions cost".
