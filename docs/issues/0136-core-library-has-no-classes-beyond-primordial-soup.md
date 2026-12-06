---
title: "The core library has no classes beyond Primordial Soup's core API"
kind: enhancement
areas: [library]
priority: P3
status: open
opened: 2026-10-06
origin: "From `core-library.md`; each class is added when a module on `corpus/runnable.toml` or a program under `benchmarks/` asks for it. In `docs/OPEN-WORK.md` at the latest since `ff59ba18` (2026-10-06)."
---

### Motivation

**Library classes beyond Primordial Soup's core API**, each when a module on
`corpus/runnable.toml` or a program under `benchmarks/` asks for it:
`IdentitySet`; exceptions beyond §8.6's core and Primordial Soup's
(`ExceptionSet`, `Notification`, `Warning`, `outer`, `retryUsing:`,
`signalerContext`, `Object>>error:`); an embedded compiled kernel image if the
kernel grows. What Primordial Soup's core API has is built
([core-library.md](../design/core-library.md), "The kernel completed to
Primordial Soup's core API"). [core-library.md](../design/core-library.md).

### Where

- [core-library.md](../design/core-library.md)
- `corpus/runnable.toml`
- `benchmarks/`
