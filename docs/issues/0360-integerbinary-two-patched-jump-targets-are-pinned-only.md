---
title: "`IntegerBinary`'s two patched jump targets are pinned only by snapshots"
kind: missing-test
areas: [compiler]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

- [ ] A unit test pinning `IntegerBinary`'s two patched jump targets (only the
  `insta` snapshots do).
- [ ] The aliasing test in `compiler/lower.rs` hardcodes register 0.

### Where

`crates/ns-runtime/src/compiler/lower.rs`.

### Why

A snapshot shows a change but says nothing about which jump is right.
