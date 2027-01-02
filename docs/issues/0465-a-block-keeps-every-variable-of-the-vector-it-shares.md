---
title: "A block keeps every variable of the vector it shares, not only its own"
kind: design-question
areas: [compiler, memory]
priority: P2
status: open
opened: 2026-12-31
origin: "A question of the user's about what a block keeps, on feature/standing-frames, 2026-12-31; older than that branch, since closure conversion (2026-09-20). Filed by the user's decision, 2026-12-31."
related: [49, 114, 381, 472]
---

### The question

A captured variable that is written after a block captures it lives in its
scope's indirection vector, one vector a scope, which the declaring body and
every block that needs one of its variables share
([execution.md](../design/execution.md), "Closure conversion"). The closure
holds the vector and the collector traces every slot of it, so a block keeps
what each of these variables holds, those that only another block names
included. A long-lived block can so keep a large object that no code will ever
read again.

```smalltalk
counterBeside: weak = (
  | big ::= Object new. count ::= 0. clear |
  weak at: 1 put: big.
  clear:: [big:: nil].
  ^[count:: count + 1]
)
```

With `weak` a `WeakArray` and the answered block held by the caller, the slot
still holds the object after `garbageCollect`: only `clear`, which nothing
reaches any more, names `big`. Without the line that makes `clear`, `big` is
no captured variable and the slot is `nil`. Both answers are the same with the
JIT and without it (a release build of 2026-12-30).

`r[runtime.memory.variable-lifetime]` lists what is kept past a variable's
last read. For a block it names the values it captured and the variables it
shares with its activation, and says nothing of a variable that lies in the
same vector and that the block does not name. So the runtime keeps more than
the rule allows, or the rule leaves out a case. No program gets a wrong
result: what is kept too long is seen through a weak reference and as memory.

A variable that is only read is copied into each closure and is not concerned.

### Options

- **One box a variable.** Each written variable has an object of its own, and a
  closure holds the boxes of the variables it names. Exact in every
  collection. It costs an allocation a variable instead of one a scope, and a
  closure of several such variables more captured values.
- **A vector for each set of blocks.** Variables named by the same blocks
  share a vector, the others lie apart. Exact, with fewer objects than one box
  a variable, as far as the blocks' sets agree; the grouping is decided at
  compile time.
- **The collector traces by name.** The vector stays one a scope, and a reached
  closure traces only the slots its code names. This is the rule planned on
  feature/standing-frames for the registers a block names by reference in a
  frame. Nothing changes in running code. A full collection decides, a
  scavenge keeps every slot; and the declaring activation, a block nested in
  another and the image writer each have to say which slots they name.
- **The rule says so.** The behaviour stays and
  `r[runtime.memory.variable-lifetime]` names the whole vector as kept.

What other systems do, read in their sources on 2026-12-31: V8
(`src/objects/objects-body-descriptors-inl.h:1816-1827`) and Strongtalk
(`vm/oops/blockKlass.cpp:169-177, 189-205`) keep a scope's whole context.
Cog, Primordial Soup and Eastasia copy what is only read and share a vector for
the rest, as ns-next does, and keep the whole vector. In HotSpot the case does
not arise: a lambda captures only variables that are never written again. None
of them traces a context or a vector by what the closure's code names.

### What decides it

- How often a vector holds variables of different blocks, and how many boxes
  the first two options would add, counted over the corpus and the benchmarks.
- The time of making closures and of reading and writing such variables, and
  the time of a full collection for the third.
- What the escape analysis of
  [issue 49](0049-the-optimizing-tier-has-no-escape-analysis-and.md) removes
  anyway: a vector whose blocks do not escape is never allocated there. A block
  that lives on needs its vector still, so it makes the case rarer and does not
  close it.
- What the collector's trace by name costs and proves on
  feature/standing-frames.

### Where

`crates/ns-runtime/src/compiler/capture.rs` (`needs_vector`,
`decide_vectors`, `Captured::Vector`), `MakeVector`, `LoadVector` and
`StoreVector` in the interpreter and the JIT, the closure's and the vector's
trace in `crates/ns-runtime/src/heap/`.
