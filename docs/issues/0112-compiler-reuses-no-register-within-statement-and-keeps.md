---
title: "The compiler reuses no register within a statement and keeps no liveness across statements"
kind: performance
areas: [compiler]
priority: P3
status: open
opened: 2026-09-28
origin: "From `compiler.md`. In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### What is slow or unexplained

**Register reuse within a statement, and liveness across statements**, both
permitted and not done. [compiler.md](../design/compiler.md).

### Where

- [compiler.md](../design/compiler.md)
