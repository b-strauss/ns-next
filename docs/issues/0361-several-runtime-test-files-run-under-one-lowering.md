---
title: "Several runtime test files run under one lowering only"
kind: missing-test
areas: [compiler]
priority: P2
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

- [x] Generated or fuzzed programs run under both lowerings and compared run
  against run. Since 2026-12-30 `ns-runtime`'s generated programs
  (`crates/ns-runtime/tests/generated_programs.rs`) are run by the
  interpreter and in both tiers' machine code under each lowering, every
  answer compared with the others, and debugged by the same commands under
  both, what the debugger said compared: a few fixed seeds in the suite and
  fresh ones in the gate groups `generated` and `generated-release`
  ([README.md](../design/README.md), "Generated programs").
- [ ] Several `ns-runtime` integration test files (`tests/value_conditions.rs`,
  `tests/image.rs`, others) run under one lowering only.

### Where

`crates/ns-runtime/tests/`; `compiler/reference.rs`.

### Why

The reference lowering is the oracle (`r[vm.dispatch.cache-records-lookup]`,
`compiler.md`, "The reference lowering"); the goldens and the generated
programs hold the optimized one to it, and a test under one lowering says
nothing of the other.

Design record: [compiler.md](../design/compiler.md), "The reference lowering".
