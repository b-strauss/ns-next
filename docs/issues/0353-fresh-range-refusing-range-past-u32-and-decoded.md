---
title: "`fresh_range` refusing a range past `u32`, and a decoded closure's base write-back, have no test"
kind: missing-test
areas: [interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

- [ ] `fresh_range` refusing a range past `u32`.
- [ ] A decoded closure's base write-back in isolation.

### Where

`crates/ns-runtime/src/interpreter/inline_cache.rs`.

### Why

Untested.
