---
title: "No micro source covers trivial instantiation, `super` sends or body-less declarations"
kind: investigation
areas: [tooling, interpreter]
priority: P3
status: open
opened: 2026-10-23
origin: "Noted 2026-10-23."
---

### What is slow or unexplained

No micro source covers instantiating a class whose levels run no code (a factory
started at its `Return`), `super` sends, or body-less declarations. The goldens
and the debug cross-check of `lexical_origin` hold their correctness; their
speed is unmeasured.

### Proposal or hypotheses

Micro sources under `benchmarks/micro/` for the three.

### Where

`benchmarks/micro/`; [execution.md](../design/execution.md), "What `new` as
compiled code moved".
