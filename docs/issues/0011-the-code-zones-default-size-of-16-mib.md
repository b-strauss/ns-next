---
title: "The code zone's default size of 16 MiB is a first guess"
kind: investigation
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-01
origin: "Road step 8's fourth stage's measurement, 2026-11-01"
related: [18, 454]
---

### What is slow or unexplained

The code zone's default size, 16 MiB today (`jit::DEFAULT_ZONE_BYTES`), is a
first guess, which no measured program fills: none compacts it in a run of one
iteration since the guarded nested-class stub ended CD's churn
([execution.md](../design/execution.md), "Sends, returns and the exit that
materializes"). Left to road step 8, to be measured.

### Where

- `jit::DEFAULT_ZONE_BYTES`
- [execution.md](../design/execution.md), "The code zone", "Sends, returns and
  the exit that materializes"
