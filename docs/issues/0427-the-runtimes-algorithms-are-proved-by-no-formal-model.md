---
title: "The runtime's algorithms are proved by no formal model"
kind: enhancement
areas: [compiler, interpreter, jit, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's fifth layer, left open when the issue closed with its first layer, the grammar, on the branch feature/lean-grammar on 2026-12-14; filed at the user's word"
related: [75, 416, 417]
---

### Motivation

Several of the runtime's algorithms are held by tests, debug
comparisons and stress modes where the argument that they are right is
the hard part, and a wrong one is silent wrong output at exit status 0.
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)
proposed them as its fifth layer, in the direction decided with the user
on 2026-12-08: each modelled and proved in Lean, the Rust code following
the model's structure, the proof's invariants becoming its checks, and
differential tests binding the two.

### Proposal

Modelled and proved where the argument is the hard part:

- the live values of a graph, found in two walks by the nest of its
  loops (`liveness::live_into_blocks`), today held by tests to values
  built afresh in every round until nothing changes
  (`the_intervals_are_the_reference_computation_s`);
- the SSA repair and `keeps` (a register no block reaches is unchanged
  across a send);
- the leftover analysis and the inlined lifetimes
  (`bytecode/leftovers.rs`);
- splitting at a fast path's merge before it is built
  ([issue 75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md));
- the tagging and the `SmallInteger` operations' bit formulas
  (`bv_decide`);
- the eight-byte encoding's round trip (`bytecode/compact.rs`);
- the supertype display's jump pointers.

What does not fit: the moving collector and `ns-memory`'s `unsafe`
(separation logic has no mature Lean framework), machine code and the
stubs (an instruction set model), IEEE doubles bit for bit (Lean has no
complete formalisation), concurrency.

### Prior art

- CompCert: a verified compiler, its register allocation validated per
  compile by a verified checker rather than verified itself.
- Flückiger et al., "Correctness of Speculative Optimizations with
  Dynamic Deoptimization" (POPL 2018), and Barrière et al., "Formally
  Verified Speculation and Deoptimization in a JIT Compiler" (POPL
  2021): the optimizing tier's speculation and exits as a proved model.

### Where

- `crates/ns-runtime/src/jit/optimizing/` (`represent.rs`,
  `liveness.rs`), `bytecode/leftovers.rs`, `bytecode/compact.rs`,
  `heap/value.rs`, `mixin::Display`
- `formal-model/`, [formal-model.md](../design/formal-model.md)
