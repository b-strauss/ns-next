---
title: "The optimizing compiler runs synchronously at the safepoint, on no thread of its own"
kind: enhancement
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [466, 467]
---

### Motivation

Road step 9's eighth stage, the compiler thread, is not built: the optimizing
compiler compiles the snapshot tree it takes at the safepoint synchronously
([execution.md](../design/execution.md), "The compiler thread and the snapshot",
"Stages").

### Proposal

As designed in [execution.md](../design/execution.md), "The compiler thread and
the snapshot". It gets its design questions and its plan when it comes up.

From "The compiler thread and the snapshot":

**The optimizing compiler runs on a thread of its own and never touches the
heap.** What is built takes the snapshot tree at the safepoint, Strongtalk's
`RScope` tree (`compiler/rscope.cpp`), down to what the inlining limits could
take, with no handle, since machine code loads literals through the heap's
tables, and compiles it there, synchronously ("Inlining", "The snapshot tree and
the plan"). What is not: an epoch per application in the tree, the bodies'
instructions made shareable across threads or copied, and the thread, which
compiles from the tree alone and writes the code through the zone's writable
view. A finished compile requests a safepoint; there the mutator checks the
epoch of every application the code rests on and installs it, or discards it and
requests the compile again, as V8 retries a compile whose dependencies changed
(`compiler/compilation-dependencies.cc:1455-1518`) and HotSpot discards one
under `Compile_lock` (`ci/ciEnv.cpp:975-996`). The body runs its baseline code
meanwhile, its budget parked. The same compiler runs synchronously on the same
snapshot for the tests and the stress modes. Reading the live heap from the
thread, HotSpot's and V8's way, is not an option: the heap is one thread's,
`CompiledCode` holds `Cell`s and `MixinMethod`s live in `Rc`s, `ns-runtime`
forbids `unsafe`, and the brand forbids a handle outside `World::enter`.
- **The baseline compiler stays synchronous** (decided 2026-11-05): its
share of a run is 0.01% to 4.2%, nearly all of it in the warm-up ("What on-stack
replacement moved"), where a thread would leave bodies interpreted until a
safepoint and take from the miss leaf its compile of a callee, so that warm-up
exits more and an exit budget could abandon a body that would never exit again.
It is measured again only if its share of a program rises well past what was
measured.

From "Invalidation": what is not built is each application's epoch, which a
compile on its own thread checks for every application it relied on before it
installs (stage 8).

Learned on 2026-12-08 from road step 9's stage 5 (branch
feature/numbers-unboxed): the synchronous compile is a pause the program
pays in full. The stage's first measurement found programs without a
float 2-11% slower from the representations pass and the float register
class alone, and CD's representations pass took 17.8 ms in a sitting of
its own; both were cut on the branch -- a graph without a `Float64` is
left as built, and the pass follows only what changed in its fixed points
-- but on CD the pass still takes 5.5 ms beside the 8.5 ms that build its
graph ([execution.md](../design/execution.md), "What unboxed floats
moved").
The thread is where that cost stops being a pause. The stage adds to what
the thread must not touch: the snapshot tree's `Rc<CompiledCode>` and the
per-loop-head trap record a compile reads (`JitSlot::entries_trapped`).

### Prior art

Strongtalk's `RScope` tree (`compiler/rscope.cpp`); V8's retry of a compile
whose dependencies changed (`compiler/compilation-dependencies.cc:1455-1518`);
HotSpot's discard under `Compile_lock` (`ci/ciEnv.cpp:975-996`) -- cited above.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "The compiler
  thread and the snapshot", "Invalidation", "Stages"
- `jit/optimizing/snapshot.rs`, `jit/optimizing/tree.rs`
