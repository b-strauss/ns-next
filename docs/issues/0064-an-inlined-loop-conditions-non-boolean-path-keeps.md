---
title: "An inlined loop condition's non-Boolean path keeps its exit"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
---

### What is slow or unexplained

*What is not speculated*: an inlined `whileTrue:` or `whileFalse:` condition's
non-Boolean path, `SignalNonBoolean`, has no site, so it keeps its exit, an
ordinary one counted against the exit budget.

### Where

`SignalNonBoolean`; [execution.md](../design/execution.md), "Guards and traps".
