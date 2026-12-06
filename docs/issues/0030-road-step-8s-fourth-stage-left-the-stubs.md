---
title: "Road step 8's fourth stage left the stubs, the barrier and the reclamation partly untested"
kind: missing-test
areas: [jit, memory]
priority: P2
status: open
opened: 2026-11-01
origin: "Reviews and measurement of road step 8's fourth stage, 2026-10-30 to 2026-11-01, none of them a wrong outcome"
---

### What to do

- The private and `super` accessor stubs reached through a polymorphic
  block's cell or a global row -- the row's `ROW_CHAIN_START` word, the
  shift by sixteen -- are reached by no test, a defect there costing
  speed only.
- The barrier's tests and most long-run tests of the reclamation
  (`tests/collector.rs` whole, the million program-made symbols, the
  churn of families, the rare exit with allocation) compile only with
  debug assertions, so the `release-checks` build runs few of them.
- The remembered set's limit request that machine code's barrier makes
  through `Heap::remember` is reached by no test of its own.
- The instantiation test of the refusals the inline bump does not make
  (`instantiations_the_inline_bump_does_not_make_answer_as_interpreted`
  in `tests/jit.rs`) holds their outcomes to the interpreter's but not
  that the refusing send ran in machine code.
- The class-format check of `MacroAssembler::load_instance_header` is
  reached by no program, since a factory body's receiver is always a
  class object.

### Where

- `crates/ns-runtime/tests/jit.rs`, `crates/ns-runtime/tests/collector.rs`
- `ROW_CHAIN_START`, `Heap::remember`, `MacroAssembler::load_instance_header`
- [execution.md](../design/execution.md), "Stage 4: closures, non-local return, allocation and the barrier"

### Why

These paths, the barrier among them (`r[vm.heap.barrier]`), are held by
no test, or by tests a release build does not run.
