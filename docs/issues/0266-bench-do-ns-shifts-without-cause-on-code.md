---
title: "`bench_do.ns` shifts without a cause on code a change does not execute"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-09-28
origin: "The measurement of the step before 3c; undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`bench_do.ns` measured 2.8% / 3.3% slower on the flat-metaclass and factory
change, although its loop neither instantiates, nor sends to a class object, nor
reaches a megamorphic site — the fourth recorded uniform shift on unexecuted
code, which the function-alignment pin does not remove.

### Proposal or hypotheses

A fifth instance wants one focused investigation rather than another footnote.

### Where

[execution.md](../design/execution.md), "What the step before 3c moved".
