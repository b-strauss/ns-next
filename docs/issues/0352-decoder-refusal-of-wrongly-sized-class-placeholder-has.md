---
title: "The decoder's refusal of a wrongly sized class placeholder has no test"
kind: missing-test
areas: [image]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `533922ea` (2026-10-03, \"docs: the final review's open items\")."
---

### What to do

A test of the `DecodeError` at `image/decode.rs`'s `fill_placeholder_class` call.

### Where

`crates/ns-runtime/src/image/decode.rs`, `fill_placeholder_class`.

### Why

No valid first pass reaches it; the heap-level test pins the contract.
