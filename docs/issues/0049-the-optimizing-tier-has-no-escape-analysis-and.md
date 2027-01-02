---
title: "The optimizing tier has no escape analysis and no late inlining, so a value object is always allocated"
kind: enhancement
areas: [jit, memory]
priority: P2
status: open
opened: 2026-10-22
origin: "Noted with the user on 2026-10-22 (scalar replacement of value objects); road step 9's design, 2026-11-04 and 2026-11-05"
related: [46, 85, 114, 435, 465, 466, 471, 472]
---

### Motivation

Road step 9's ninth stage, escape analysis and late inlining, the four
value-object questions first, is not built
([execution.md](../design/execution.md), "The optimizing JIT", "Escape
analysis", "Stages"). Factories, initializers and nested classes' accessors are
not inlined today, so an instantiation's allocation stays out of a copy's graph
([issue 85](0085-optimizing-tier-inlines-no-factory-initializer-or-nested.md)).

**Scalar replacement of value objects** (noted with the user on 2026-10-22): a
value whose allocation the JIT sees can live in registers and never be
allocated, as escape analysis does for any object, and a value need not even
keep its identity when it escapes, since its `==` is its `=` and its
`identityHash` its `hash` (`Kernel.ns`, `newspeak-spec.pdf` §3.1.1). `new` as
compiled code is what makes it possible: allocation and initialization are code
the JIT can inline.

### Proposal

The partial escape analysis of the ninth stage does it; four questions are
decided one by one when that stage begins (decided with the user on 2026-11-05):
a value's lazy slot (§6.3.3), which each copy would compute again; `self`
escaping a value's initializer before its slots are filled; whether the bulk
forward (`become:`) may take a value; and flattening values into other objects
and arrays, which without static slot types needs speculative layouts.

From "Escape analysis":

**Partial escape analysis over the whole graph, for every allocation** --
closures, inlined frame objects, indirection vectors, `Float` boxes and a
program's objects alike: an allocation starts virtual, its fields SSA values,
and is materialized only on the path where it escapes; a merge of differing
states materializes before the merge; an interrupt point describes each virtual
object in its metadata, and an exit, as it makes an eliminated block,
materializes them before anything else, as V8's does
(`runtime/runtime-compiler.cc:587-618`) and HotSpot's `realloc_objects`
(`runtime/deoptimization.cpp:356-425`). Graal's partial escape analysis
(Stadler, Würthinger and Mössenböck, CGO 2014), which SOMns relies on, is the
model; C2's is flow-insensitive (`opto/escape.cpp`), so an object that escapes
on one slow path is allocated on every path, and Strongtalk's covers only blocks
(`MemoizeBlocks`, `compiler/node.cpp:2365ff`). A value object, whose `==` is its
`=`, is materialized afresh at each escape, as far as four questions allow,
decided when the stage comes: a value's lazy slot, `self` leaving a value's
initializer before its slots are filled, whether the bulk forward may take a
value, and values flattened into other objects and arrays
([object-model.md](../design/object-model.md), "A value object's four
conditions").

From "Inlining": **late inlining**, C2's (`opto/doCall.cpp:244-254`), inlines
after optimization a send whose receiver the graph proved -- an object a callee
returns, a value object made and used at once -- as a pass of its own, built
with escape analysis.

From "The deoptimization contract", "Optimized frames": not built is a constant,
an indirection vector or an object escape analysis left virtual to materialize;
an unboxed `Float64` is materialized already, boxed into its frame words by the
exit (stage 5, [issue
46](0046-the-optimizing-tier-keeps-no-number-unboxed-and.md), closed).

Learned from stage 5's measurement (2026-12-08, branch
feature/numbers-unboxed): a method's temporary that a `to:do:` or `do:` loop's
block captures lives in the block's indirection vector, whose fields hold words,
so a `Float` stored there is tagged, boxed outside the `SmallFloat64` range, and
decoded at its next read. NBody's `energy` -- `total` and the deltas the outer
loop's block captures -- is that case, and NBody, 51.2% faster with the floats
unboxed, keeps it until the vector is replaced by its values
([execution.md](../design/execution.md), "Numbers", "What it does not
reach").

### Prior art

Graal's partial escape analysis (Stadler, Würthinger and Mössenböck, CGO 2014);
V8's materialization at an exit (`runtime/runtime-compiler.cc:587-618`);
HotSpot's `realloc_objects` (`runtime/deoptimization.cpp:356-425`) and C2's
flow-insensitive escape analysis (`opto/escape.cpp`) and late inlining
(`opto/doCall.cpp:244-254`); Strongtalk's `MemoizeBlocks`
(`compiler/node.cpp:2365ff`) -- cited above.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Escape
  analysis", "Inlining", "Stages"
- [execution.md](../design/execution.md), "The deoptimization contract",
  "Optimized frames"
- [object-model.md](../design/object-model.md), "A value object's four
  conditions"
