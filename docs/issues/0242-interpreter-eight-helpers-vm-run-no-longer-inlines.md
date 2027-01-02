---
title: "The interpreter's eight helpers `vm::run` no longer inlines are not measured by the final protocol"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-11-03
origin: "Road step 8's fifth stage, 2026-11-03; left as it is with the user then."
---

### What is slow or unexplained

Since road step 8's fifth stage, the interpreted backward jump's test of
`JitSlot::back_edge_is_armed` lowers LLVM's static frequency estimate of the
instruction loop, so fat LTO no longer counts the call sites of
`read_outer_local`, `write_outer_local`, `load_vector`, `store_vector`,
`enclosing_object`, `new_array_from_registers`, `check_applied_clause` and
`Heap::allocate_object` as locally hot and calls them
([execution.md](../design/execution.md), "What on-stack replacement moved",
which has the mechanism).

### Measurement

An interim measurement under `NS_NEXT_NO_JIT=1` moved the geometric mean +0.03%
and `bench_block.ns` +2.7%; left as it is with the user, since machine code runs
none of the eight.

### Proposal or hypotheses

What would settle it: a final measurement under `NS_NEXT_NO_JIT=1`, and if
`bench_block.ns`'s cost holds, the test compiled out where the JIT is
(`cfg!(ns_jit)`, always false on a target without one, today Windows on ARM and
macOS on x86_64) and `#[inline(always)]` on the helpers -- worth taking up when
interpreted speed is measured on such a target.

### Where

`vm::run`; `JitSlot::back_edge_is_armed`; the eight helpers named above.
