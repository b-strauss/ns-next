---
title: "`vm::run` reloads the `Mutator` pointer from its frame"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-10-25
origin: "2026-10-25, the first stage of road step 7a′; a sampling profile of `bench_send.ns`."
---

### What is slow or unexplained

**`vm::run` reloads the `Mutator` pointer from its frame** (2026-10-25). Since
the first stage of road step 7a′ the pointer arrives in a callee-saved register
(`r12`) but is also spilled to the frame and reloaded at about 163 sites, one of
them right before a public send's cache guard compare; `master` keeps it in
`rdi` throughout `vm::run`, with no reload.

### Measurement

A sampling profile of `bench_send.ns` puts 25 of 637 `vm::run` samples on or
right after the reloads. Two experiments did not change it -- dropping the
two-argument send arms' call to `place_arguments` (160 reloads) and
`PendingSend::wide` out of line (186) -- so it is not those calls alone.

### Proposal or hypotheses

What would find out why: the register allocator's spill remarks for `vm::run`
(`-C llvm-args=-pass-remarks-missed=regalloc`) at the merge base and at the
stage, and the stage's changes to `vm::run` reverted one at a time until the
pointer stays in its register, each build checked by disassembly.
[execution.md](../design/execution.md), "What contiguous arguments moved".

### Where

- [execution.md](../design/execution.md), "What contiguous arguments moved"
- `vm::run`
- `bench_send.ns`
- `PendingSend::wide`
