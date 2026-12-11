---
title: "A body's budget and a site's trapped bit are shared by every key of the body"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
related: [74, 412, 413]
---

### What is slow or unexplained

*Approximations*: the budget is one per body, shared by its keys, so a re-arm
for one key shortens another retired key's wait of 4 to its version
(`rearm_optimization_budget`); the trapped bit is per site, shared by every key
of the body, so one key's trap gives every key's next copy that site's slow
path.

### Where

`rearm_optimization_budget`;
`crates/ns-runtime/src/heap/optimization_budgets.rs`;
[execution.md](../design/execution.md), "Guards and traps", "Versions and the
refusal for good".
