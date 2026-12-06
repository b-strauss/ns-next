---
title: "No test checks the accessible words' end after `Reservation::record_failure`"
kind: missing-test
areas: [memory]
priority: P3
status: open
opened: 2026-10-24
origin: "Noted 2026-10-24, frames as words."
---

### What to do

A test of `ns-memory` that checks the accessible words' end after `Reservation::record_failure`.

### Where

`crates/ns-memory/src/lib.rs`; `the_accessible_words_are_the_committed_read_write_prefix`.

### Why

No portable test can provoke it; `record` refreshes it with the byte end on every change to the page map, so only the commit and decommit test pins it.
