---
title: "Setting breakpoints on a large module is unmeasured"
kind: investigation
areas: [debugger]
priority: P3
status: open
opened: 2026-11-13
origin: "The reviews of the debugger's stage 3, 2026-11-13 (\"none of them a wrong outcome\")."
---

### What is slow or unexplained

*Setting breakpoints on a large module is unmeasured*: `SetBreakpoints` resolves
its offsets against every level of the module, compiling each again for its
metadata (`metadata::Cache::level`), so a breakpoint in the kernel or another
large module compiles all of it once per install; the cache keeps the result,
but the first `SetBreakpoints` after an install pays it at a stop or a safepoint
([debugger.md](../design/debugger.md), "A breakpoint names a source position").

### Where

- [debugger.md](../design/debugger.md), "A breakpoint names a source position"
- `metadata::Cache::level`
