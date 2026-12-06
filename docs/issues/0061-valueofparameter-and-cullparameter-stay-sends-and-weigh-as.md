---
title: "`ValueOfParameter` and `CullParameter` stay sends and weigh as cheap as an accessor"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
related: [69]
---

### What is slow or unexplained

`ValueOfParameter` and `CullParameter` stay sends, and the "cheap"
weight of a send counts their fast paths, the mirror's and a closure's
`value` among them, at an accessor's 2 though they may run a whole
block.

### Where

`ValueOfParameter`, `CullParameter`; the plan's weights (`crates/ns-runtime/src/jit/optimizing/plan.rs`).
