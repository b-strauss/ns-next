---
title: "An optimized caller is never recompiled to inline a callee that became hot later"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage, inlining, 2026-11-08"
related: [57, 93]
---

### What is slow or unexplained

The recompilee walk (`jit::find_recompilee`) stops at every caller whose key has
a copy installed: optimized code spends no budget, so no row says how long a
copy has run since its install, and `optimize` drops a request for a pair that
has its copy. A caller optimized first keeps sending a callee that grew hot
afterwards, which is then optimized alone.

### Proposal or hypotheses

The fix needs a spend measure in optimized code and a way to recompile a live
copy: raise its version, compile, install in its place. Strongtalk recompiles an
old nmethod when its own counters fire (`recompiler/recompiler.cpp`,
`shouldNotRecompileNMethod`, `code/nmethod.cpp`'s `isYoung`).

From [execution.md](../design/execution.md), "The optimizing JIT", "When a body
is optimized", **a copy grows old**: a spend measure in optimized code, so that
a copy installed long ago is no longer young and the walk may request its frame
again, and a recompile of a live copy -- its version raised, compiled, installed
in its place -- so that a caller optimized first inlines a callee that grew hot
after it, as Strongtalk recompiles an old nmethod (`code/nmethod.cpp:970-979`).
And from "Inlining", "The recompilee walk", **every installed copy is young**:
the walk stops at a caller whose key has its copy, Strongtalk's stop at young
optimized code (`code/nmethod.cpp:970-979`, `isYoung`), but no copy grows old:
optimized code spends no budget, so no row says how long a copy has run since
its install, and a request for a pair with a copy is dropped.

### Where

- `jit::find_recompilee`, `optimize`
- [execution.md](../design/execution.md), "The recompilee walk"
