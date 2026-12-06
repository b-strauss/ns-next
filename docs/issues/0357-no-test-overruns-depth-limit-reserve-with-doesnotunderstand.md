---
title: "No test overruns the depth limit's reserve with a `doesNotUnderstand:`"
kind: missing-test
areas: [interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

A test of a `doesNotUnderstand:` overrunning the depth limit's reserve.

### Where

`crates/ns-runtime/tests/exceptions.rs`; `r[runtime.depth-limit]`, `r[vm.activation.depth-reserve-held-by-frame]`.

### Why

`tests/exceptions.rs` has the error and `pass` cases only.
