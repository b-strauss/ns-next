---
title: "A site's trapped bit conflates a never-run site's trap with a failed check"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "`Float` in machine code, 2026-11-09, none a wrong answer"
related: [65, 456]
---

### What is slow or unexplained

A site's trapped bit is set by a never-run site's trap as by a failed check, and
a site that trapped is sent in the next copy (`build::Laying::expressed`): a
`Float` site whose copy was optimized early -- before the site ran, at a budget
spent inside a long loop -- traps once at its first run and stays a send through
its row stub in every later copy, where the node would have run.

### Proposal or hypotheses

A bit of its own for a never-run site's trap would keep the node.

### Where

`build::Laying::expressed`; [execution.md](../design/execution.md), "Floats in
machine code", "Guards and traps".
