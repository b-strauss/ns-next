---
title: "No generated or fuzzed programs are compared under both lowerings"
kind: missing-test
areas: [compiler]
priority: P2
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

- [ ] Generated or fuzzed programs run under both lowerings and compared run
  against run.
- [ ] Several `ns-runtime` integration test files (`tests/value_conditions.rs`,
  `tests/image.rs`, others) run under one lowering only.

### Where

`crates/ns-runtime/tests/`; `compiler/reference.rs`.

### Why

The reference lowering is the oracle (`r[vm.dispatch.cache-records-lookup]`,
`compiler.md`, "The reference lowering"); only the goldens hold the optimized
one to it.

Design record: [compiler.md](../design/compiler.md), "The reference lowering".
