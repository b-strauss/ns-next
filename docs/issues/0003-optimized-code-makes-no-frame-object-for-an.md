---
title: "Optimized code makes no frame object for an inlined activation and no non-local return into an inlined home"
kind: enhancement
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\"); its frames of inlined scopes decided again with the user 2026-11-07; the plan's rule measured with the third stage, 2026-11-08"
related: [47, 444]
---

### Motivation

Road step 9's fourth stage, the next when the work returns to road step
9: **inlined frame objects and the non-local return into an inlined home**, with
`NS_NEXT_STRESS_INLINED_FRAMES` ([execution.md](../design/execution.md), "The
optimizing JIT", "Closures, frames and non-local return in inlined scopes",
"Stages").

It lifts the plan's rule that sends every callee whose scope would create a
block that escapes. *An inlined scope that would create a block is sent* (noted
with the third stage's measurement, 2026-11-08): until optimized code creates
blocks itself (stage 4), a `MakeClosure` in an inlined scope leaves the copy, so
the plan sends every callee whose scope would create a block it does not
eliminate on a way that ran (`plan::Planner::creates_a_block`). The rule is
stage 4's to lift, and it costs eliminated blocks: a callee handed one that
creates another is sent, and the block handed to it escapes -- the inlining
corpus eliminates 6 blocks with the rule, 18 without it
([execution.md](../design/execution.md), "What inlining moved"). From
"Inlining": a callee whose scope creates a block that escapes is inlined once
optimized code creates the block itself, its home an inlined frame object; until
then the plan sends it.

### Proposal

As designed in [execution.md](../design/execution.md), "Closures, frames and
non-local return in inlined scopes" and "The deoptimization contract" (a frame
object for an inlined activation and the non-local return into an inlined home
are what is not built of the contract); it gets its design questions and its
plan when it comes up.

From "Closures, frames and non-local return in inlined scopes":

What is built compiles a block with its home and eliminates it where nothing
lets it escape, made by the exit that finds it live, and compiles its `^` as its
home's return ("Inlining", "Blocks with their home"). What is not, stage 4:

- **A frame object in the state "inlined"** stands for an activation the
  optimizer inlined: inlined code that creates a closure leaving the compile
  allocates one, naming the physical frame and the scope's index in its
  metadata, shared by every closure of that scope; a closure costs no more than
  it does today, where its creation reifies its frame. Every read of such an
  object -- `enclosingActivation`, the debugger, a mirror, a sender, a
  variable -- runs after an exit, whose walk writes the scopes as activations
  and marries the object to the scope's; a normal return of the physical frame
  divorces it. The plan then inlines a callee whose scope creates a block that
  escapes, which it sends today. Every reader of frame objects -- the unwinder,
  the leaves that read activations, the collector, the mirrors, the image
  encoder -- knows the state; it never reaches an image, which is written after
  an exit. A block compiled on its own reads its home only through this chain
  and checks nothing at its entry, since the object is always valid: inlined,
  married or divorced. Strongtalk's compiled contexts are the model: real
  objects shaped by the compiler, converted on deoptimization
  (`compiler/oldCodeGenerator.cpp:625ff`; `runtime/uncommonBranch.cpp:61,
  188-218`).
- **A non-local return into an inlined home** within the running stretch is cut
  by `cut.rs` down to the physical frame, which continues at the scope's
  non-local-return continuation, as Strongtalk's `NLRTestNode` compares home and
  scope (`compiler/oldCodeGenerator.cpp:1355-1402`;
  `code/stubRoutines.cpp:463-479`); outside the stretch it takes the exit, as
  "Non-local return and unwinding" says, as the cut does today for every return
  into an inlined scope.

From "The deoptimization contract", "A closure created in an inlined scope": a
block that escapes is created by its `MakeClosure` in the outermost scope, which
transfers the frame into the baseline body's reifying twin; in an inlined scope
the plan sends the callee instead, where the block would be created on a way
that ran, and a `MakeClosure` left on a way that never ran is a trap or an exit.
Taking a frame object that stands for the inlined activation as its home, so
that optimized code creates such a block itself, is stage 4's. And from
"Non-local return and unwinding": the cut of a return into an inlined home from
a block not compiled with it is stage 4's.

Verification (from "Verification"): `NS_NEXT_STRESS_INLINED_FRAMES`, every read
of an inlined frame object taking an exit and every non-local return into an
inlined home taken in turn by its continuation and by the unwinder, with
stage 4.

Decided again with the user on 2026-12-22
([execution.md](../design/execution.md), "Standing optimized frames",
decision 7): the object names the physical frame and the inlined scope,
is made only when a block escapes, is shared by every block of that
activation and is marked ended when the scope ends. Frames stand by
then, so a read of the object needs no exit. Its size is open.

### Prior art

Strongtalk's compiled contexts (`compiler/oldCodeGenerator.cpp:625ff`;
`runtime/uncommonBranch.cpp:61, 188-218`) and its `NLRTestNode`
(`compiler/oldCodeGenerator.cpp:1355-1402`; `code/stubRoutines.cpp:463-479`),
cited above.

### Where

- `plan::Planner::creates_a_block`
  (`crates/ns-runtime/src/jit/optimizing/plan.rs`), `jit/cut.rs`
- [execution.md](../design/execution.md), "The optimizing JIT", "Closures,
  frames and non-local return in inlined scopes", "Inlining", "Verification",
  "Stages", "What inlining moved"
- [execution.md](../design/execution.md), "The deoptimization contract", "A
  closure created in an inlined scope", "Non-local return and unwinding"
