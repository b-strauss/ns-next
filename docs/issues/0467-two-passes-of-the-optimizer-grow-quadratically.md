---
title: "Two passes of the optimizer grow quadratically where scopes or variables grow with the body"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-31
origin: "Measurement of the split's limit (Task 24a of the plan for steps 3 to 7 of standing optimized frames), 2026-12-31, on branch feature/standing-frames; filed by the user's word the same day"
related: [48, 90]
---

### What is slow or unexplained

An optimizing compile of a body that only grows longer takes time in proportion
to its length. Where a second size grows with the body, two passes look at
almost four times as much for twice the body:

- **`Builder::merge`** (`jit/optimizing/build.rs`), where inlined methods lie in
  one another. At each block it looks at every register named there and walks
  out through every enclosing scope for the register that holds the scope's
  class.
- **`metadata::point_at`** (`jit/optimizing/metadata.rs`), where variables grow
  with the body. At each interrupt point it lists every register of every scope
  of the chain with its location.

Both are older than the branch that measured them: a8463699e, `master` at the
time, grows alike and is slower in the largest cases.

The register allocator grows by up to 2.8 times a doubling of the variables too.
Why was not traced.

A third pass, `Planner::escapes`, which walked every instruction once for each
block of the body, was found with them. The same branch's plan holds its cure,
so it is no part of this issue.

### Measurement

Release build with a timer and counters in each pass, the least of three runs,
one build, on d9292f52f; `master` is a8463699e.

| Pass | Shape | Counted | Time | `master` |
|---|---|---|---|---|
| `merge` | 20 / 40 / 80 methods inlined in one another | 4,242 / 14,762 / 55,002 registers, 1,917 / 6,997 / 26,757 scopes | 0.45 / 1.22 / 3.83 ms | 0.74 / 2.12 / 7.09 ms |
| `point_at` | 40 / 80 / 160 variables, each assigned in turn | 3,786 / 12,326 / 43,806 locations | 0.11 / 0.26 / 0.95 ms | 0.07 / 0.36 / 2.01 ms |
| the allocator | 40 / 80 / 160 variables, each assigned in turn | not counted | 0.25 / 0.54 / 1.47 ms | not measured |

The shapes, `n` the size that is doubled:

```newspeak
(* n methods in one another, each inlined into the last *)
step0: x = ( | own | own:: x + 1. own:: own + (step1: own). ^own )

(* n variables, each assigned in turn *)
long: keeper = (
  | v0 v1 index |
  index:: 0. v0:: 0. v1:: 1.
  [index < 40] whileTrue: [v0:: v0 + 1. v1:: v1 + 1. index:: index + 1].
  ^v0 + v1
)
```

What bounds them: `COMPILE_LIMIT`, 2,000 steps, and `REGISTER_STEPS_LIMIT`, 2^23
registers times steps. The compile runs at the safepoint, so its time is a pause
of the program ([issue
48](0048-the-optimizing-compiler-runs-synchronously-at-the-safepoint.md)).

### Proposal or hypotheses

- **`merge`:** visit only the registers written on a way into the block, found
  by the iterated dominance frontier, and share the rest of the state with the
  block's dominator. A scope's class need only be asked for again where a way in
  may have computed it.
- **`point_at`:** a point keeps what differs from the one before it, as the
  stored descriptions already share their parts
  ([execution.md](../design/execution.md), "The descriptions").
- **The allocator:** count first what it visits.

Each cure is held by a test that counts what the pass visits at doubled sizes,
never by a time. A larger `COMPILE_LIMIT`, or passes that make graphs larger
([issue 90](0090-five-families-of-jit-techniques-beyond-the-stages.md)), make
this weigh more.

### Where

- `jit/optimizing/build.rs`, `Builder::merge`; `jit/optimizing/metadata.rs`,
  `point_at`; `jit/optimizing/allocate.rs`
- [execution.md](../design/execution.md), "The code", "The registers and steps
  of a compile"
