---
title: "A lazy slot's getter and `==` with a future trap again at every such instance"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-07
origin: "Road step 9's third stage, the callees always inlined, 2026-11-07, none a wrong answer"
---

### What is slow or unexplained

*Traps that recur*: a lazy slot's getter traps for every instance whose
slot is still empty, and `==` for every pair that holds a future; such a
site is sent once its trap retired the copy.

### Where

[execution.md](../design/execution.md), "Guards and traps", "Inlining".
