---
title: "`Reservation::prefix` growing back after `protect(ReadWrite)` has no test"
kind: missing-test
areas: [memory]
priority: P3
status: open
opened: 2026-10-03
origin: "Undated in the open work, where it stands at the latest since `533922ea` (2026-10-03, \"docs: the final review's open items\")."
---

### What to do

A test that `Reservation::prefix` grows back after `protect(ReadWrite)` restores
a no-access range.

### Where

`crates/ns-memory/src/lib.rs`.

### Why

Untested.
