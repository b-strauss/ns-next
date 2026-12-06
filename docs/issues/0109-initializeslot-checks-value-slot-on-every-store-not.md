---
title: "`InitializeSlot` checks a value's slot on every store, not once per activation"
kind: performance
areas: [interpreter]
priority: P2
status: open
opened: 2026-09-28
origin: "From `execution.md`, \"What `Top`, `Value` and `Number` cost\". In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
related: [263]
---

### What is slow or unexplained

**The value check once per activation, not per store.** `InitializeSlot` runs
`check_value_slot` on every store of an object value (`vm.rs`,
`interpreter/instantiate.rs`); deciding it once per activation is the known
recovery for `bench_new2.ns`'s 3.6% ([issue
263](0263-bench-new2-ns-is-3-6-slower-since.md)).
[execution.md](../design/execution.md), "What `Top`, `Value` and `Number` cost".

### Where

- [execution.md](../design/execution.md), "What `Top`, `Value` and `Number`
  cost"
- `vm.rs`
- `interpreter/instantiate.rs`
- `bench_new2.ns`
