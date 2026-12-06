---
title: "The instantiation refusals' selector and receiver are untested"
kind: missing-test
areas: [interpreter]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

- [ ] The selector and receiver of the instantiation refusals.
- [ ] A subclass inheriting a root clause's refusal.

### Where

`crates/ns-runtime/tests/value_conditions.rs`.

### Why

`tests/value_conditions.rs` checks the message only.
