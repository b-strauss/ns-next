---
title: "`Array>>do:` with a closure reads each element through `Heap::array_element` per step"
kind: investigation
areas: [library]
priority: P3
status: open
opened: 2026-10-06
origin: "The kernel aligning sub-project, 2026-10-06."
---

### What is slow or unexplained

`Array>>do:` with a closure reads each element through `Heap::array_element` per
step instead of indexing a copy taken at the start. Its cost on the benchmarks
is unmeasured.

### Proposal or hypotheses

Measure it per the `measuring-performance` skill
([execution.md](../design/execution.md)'s protocol) before the next performance
step.

### Where

`Heap::array_element`.

Design record: [core-library.md](../design/core-library.md), "What is measured".
