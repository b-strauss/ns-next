---
title: "Five families of JIT techniques beyond the ten stages are options, none decided"
kind: research
areas: [jit]
priority: P3
status: open
opened: 2026-11-10
origin: "Noted with the user on 2026-11-10 as options, none decided"
related: [92, 240]
---

### The direction

**Further JIT techniques, options beyond the ten stages** (noted with
the user on 2026-11-10 as options, none decided). The ten stages of
"Planned: the optimizing JIT" already plan unboxed numbers, counting
at polymorphic sites, the compiler thread, partial escape analysis
with late inlining and range analysis, and on-stack replacement into
optimized code is built; a sea of nodes, a second optimizing tier now and Cranelift
are rejected there, with reasons. Five families are planned nowhere,
each to be weighed once the stages that precede it are built, each by
a measurement on the programs of "Against Java and CPython":

### Options and prior art

- **Loop optimizations** after stage 5: loop-invariant code motion,
  global value numbering, loop peeling and unrolling, strength
  reduction, and guards hoisted out of a loop -- C2's and Graal's
  standard set, which NBody, Mandelbrot and the array programs would
  meet first. Each must keep the facts a frame switching into a copy
  is checked against complete: the facts are derived on the ground
  that the graph refines no value along a way, numbers no two nodes
  as one and moves no node across a loop's head
  ([execution.md](../design/execution.md), "On-stack replacement into
  optimized code"), so a pass that does any of these adds the facts
  it relies on at each poll, or refuses the switch there. A send of a
  mirror row that stays a leaf call takes part through its row's
  effect class (`builtins/effect.rs`): a `Pure` call may be folded
  over constant arguments and numbered as one with an equal call, a
  `HeapRead` call numbered or hoisted only where no `HeapWrite`,
  `Control` call or real send lies between, and either removed when
  its answer is unused. A call folded at compile time must have
  succeeded there, since a leaf that declines or fails keeps its
  fallback path.
- **A better register allocator**: a graph-colouring or SSA-based one
  (`regalloc2`, which "Planned: the optimizing JIT" keeps possible
  behind the same interface) if a measurement shows the linear scan
  limits the peak.
- **Code in step with the collector**: a write barrier left out where
  the target is provably young, pretenuring by allocation site (V8's
  allocation-site feedback), and allocations folded into one bump --
  for CD and the allocating programs, once a profile shows where their
  time goes ([issue 240](0240-cd-runs-20-6-times-behind-java.md)).
- **Less warm-up**: machine code or profiles kept across runs, as V8's
  code cache, Java's class-data sharing and Leyden, or .NET's
  ReadyToRun do; an image ([image-format.md](../design/image-format.md))
  could carry them.
- **More speculation**: argument and return type profiles (HotSpot's),
  class-hierarchy assumptions invalidated by an edit, and splitting --
  duplicating a merge's tail rather than merging the types, Self's.
Considered and not pursued: SIMD vectorization, which serves only
loops over typed arrays, and a different architecture -- a tracing
JIT (PyPy, LuaJIT) or partial evaluation of an interpreter (Truffle,
on which SOMns runs) -- which would replace the method JIT in
Strongtalk's and V8's line rather than extend it.

### Where

- [execution.md](../design/execution.md), "Planned: the optimizing JIT", "Stages"
- [execution.md](../design/execution.md), "On-stack replacement into optimized code"
- `builtins/effect.rs`
