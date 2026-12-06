---
title: "Mandelbrot, `bench_loop.ns` and NBody are slower after the object space"
kind: investigation
areas: [memory]
priority: P2
status: open
opened: 2026-10-03
origin: "Road step 3b's measurement; undated in the open work, where it stands at the latest since `a3f83f8a` (2026-10-03, \"docs: the object space is built, and road step 4 is next\")."
---

### What is slow or unexplained

Mandelbrot 2.5%, `bench_loop.ns` 1.9% and NBody 1.5% slower after the object
space, each with separated ranges against the tree road step 3b started from,
`9507d02`, while seventeen of the twenty-four sources got faster. None of the
three was profiled after the inlining fix that left List, DeltaBlueTon80 and
Richards no longer separated from the base.

### Measurement

The 64-bit handle alone measured 0.9% to 9.9% slower on every source. Whether
road steps 3a and 3b together are level with `5fc230b`, road step 3a's base, was
not measured: each was measured against its own base in its own sitting.

### Proposal or hypotheses

The first candidates to profile: `Heap::set_pointer_word`, still outlined (as on
master), and the extra zero test `Value::as_object` and `Value::kind` pay since
a handle is a `NonZeroU64`.

### Where

[execution.md](../design/execution.md), "What the object space moved", "What the
object representation moved".
