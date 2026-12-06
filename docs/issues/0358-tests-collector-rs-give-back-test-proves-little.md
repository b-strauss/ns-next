---
title: "`tests/collector.rs`'s give-back test proves little and runs in debug builds only"
kind: missing-test
areas: [memory]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

A give-back test that holds the committed memory given back after a peak, in
release builds too.

### Where

`crates/ns-runtime/tests/collector.rs`; `heap/limits.rs`;
[memory.md](../design/memory.md), "Giving committed memory back".

### Why

The test proves little and runs in debug builds only.
