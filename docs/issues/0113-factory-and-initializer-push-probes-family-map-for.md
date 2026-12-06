---
title: "A factory and initializer push probes the family map for its base"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-12-06
origin: "From `dispatch.md`, \"Code families\"."
---

### What is slow or unexplained

**A `Factory` entry carrying the bases of its instantiation bodies**, to drop the family-map probe per factory and initializer push (`inline_cache.rs`'s `base_for`, from `push_step` and `push_initializer`); its cost was never isolated. Since `new` is compiled code every instantiation pushes its factory body, so the probe is paid at least once per `new`. [dispatch.md](../design/dispatch.md), "Code families".

### Where

- [dispatch.md](../design/dispatch.md), "Code families"
- `inline_cache.rs`
