---
title: "The compiler reuses no register within a statement and keeps no liveness across statements"
kind: performance
areas: [compiler]
priority: P3
status: open
opened: 2026-12-06
origin: "From `compiler.md`."
---

### What is slow or unexplained

**Register reuse within a statement, and liveness across statements**, both
permitted and not done. [compiler.md](../design/compiler.md).

### Where

- [compiler.md](../design/compiler.md)
