---
title: "`bench_signal.ns` is 0.9% slower for the inline count of an abandoned body's entries"
kind: investigation
areas: [jit]
priority: P2
status: open
opened: 2026-11-01
origin: "The reclamation's measurement, 2026-11-01."
related: [12]
---

### What is slow or unexplained

Every interpreted push of an abandoned body adds one to its slot's state, an
increment and a store where the tree before the reclamation compared once and
never revived the body, and `bench_signal` pushes its abandoned `descend:` about
255,000 times a send. The count is what revival by interpreted entries needs,
kept so that a run that allocates nothing does not end with every body that once
spent its budget interpreted for good.

### Measurement

Against stage 4's tree before the reclamation, builds separated: 18.756
against 18.582 ms (2026-11-01).

### Proposal or hypotheses

A cheaper count, or none on a path the decay serves, is open.

### Where

[execution.md](../design/execution.md), "The baseline JIT's foundation" (the
abandonment), "What reclamation moved".
