---
title: "The interpreter is 1.35% slower than before stage 3"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-10-29
origin: "Stage 3's measurement, 2026-10-29."
---

### What is slow or unexplained

With the JIT off, the interpreter is 1.35% slower on the geometric mean than
before stage 3; with the JIT on, the programs whose hot code runs interpreted
carry the same cost. Two causes were found and fixed (the miss path's
store-forwarding stall, a shared accessor helper); the rest was not isolated.

### Measurement

Over twenty-two sources, twelve of them slower with their builds separated,
`bench_megamorphic.ns` the most at +3.6%, then Sieve +3.1%,
`bench_while.ns` +2.8%, Permute +2.5%, Json +2.2%, DeltaBlue and Bounce +2.0%
([execution.md](../design/execution.md), "What sends in machine code moved"). A
bisection of `bench_while.ns` with three builds a side puts the rest across
tasks 5 to 8 of the stage's plan -- 50.05 ms at `master`, 50.50 at
`69d29f57`, 51.28 at `83386841`, 51.82 at `c7d206bd` -- where the run loop's
switch gained the resumption flag and the real-safepoint test, the push and the
pop count the depth in the machine words, the return reads the caller's compiled
bit, and `vm::run` grew from 8,065 to 8,073 instructions; none of it was
isolated.

### Proposal or hypotheses

A bisection commit by commit with `cargo asm` of `vm::run`, `push_sent` and
`pop_activation` at each is the next step.
