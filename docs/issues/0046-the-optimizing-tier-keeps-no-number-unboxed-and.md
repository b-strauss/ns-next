---
title: "The optimizing tier keeps no number unboxed and has no raw area"
kind: enhancement
areas: [jit, memory]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [49, 50, 75, 76]
---

### Motivation

Road step 9's fifth stage, numbers, with the raw area, is not built
([execution.md](../design/execution.md), "The optimizing JIT", "Numbers",
"Stages"). Pointer compression is decided only once the optimizing JIT keeps
floats unboxed in registers ([issue
76](0076-whether-pointer-compression-pays-is-unmeasured.md)).

Until then, `Float` operations are tagged in optimized code: each
`Node::FloatOperation` decodes its operands and encodes or boxes its result
("Floats in machine code"), until stage 5 keeps a `Float64` in a register
between them ("Inlining").

### Proposal

**Designed with the user on 2026-12-07** in seven decisions, which replace
the sketch below where the two differ
([execution.md](../design/execution.md), "The optimizing JIT", "Numbers"):
`SmallInteger`s stay tagged, so there is no `Int64` representation and no
range checked at tagging -- an untagged chain is [issue
415](0415-optimized-code-computes-every-smallinteger-chain-tagged.md); a
`Float64` comes from a float operation or a constant and is tagged lazily
at its uses; a phi is `Float64` where every input is, proven inside a loop
and checked once at its entry; floats get a register class, the entry stub
saving Win64's `xmm6` to `xmm15` and AArch64's `d8` to `d15` so that every
float register is caller-saved in machine code; across a send a `Float64`
lives raw in the raw area, which lies on the native stack below the return
address, its room checked in the prologue, and the exit's walk writes it
into its frame word, boxing in Rust what the `SmallFloat64` range does not
hold; and every NaN a `Float` object holds is the canonical one ([issue
220](0220-a-nan-payload-after-arithmetic-depends-on-the-tier.md)). The
batch also takes [issue
75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md).

The sketch from road step 9's design (2026-11-05):

As the design's stage 5 says: the representations, phi untagging, the range
checked at tagging, the differential number tests, and the raw area, built with
the first unboxed value, since nothing is unboxed before this stage and the area
costs the collector a lookup per frame ([execution.md](../design/execution.md),
"Stages"). It gets its design questions and its plan when it comes up.

From "Numbers":

**Each SSA value has a representation**: tagged, Int64 or Float64, chosen by the
feedback, as Maglev's nodes carry theirs (`maglev/maglev-ir.h:935-944`;
`maglev-graph-builder.cc:1623-1723`).
- **The 61-bit range is checked only where a value is tagged again.** Two
`SmallInteger`s added in 64 bits give the exact result unless 64 bits overflow,
so each operation checks only the flag its instruction sets, and the range is
checked when the value goes into a slot, an array, a send, the frame or a
return; a value that does not fit traps there, the metadata describing the
operation and its untagged inputs, and the interpreter computes the
`LargeInteger`. A comparison, an index or a loop counter that is never tagged
checks no range at all -- which V8, whose small integers are 31 or 32 bits,
cannot do.
- **Floats live raw** in floating-point registers and across a call in
the raw area; leaving optimized code, one in `SmallFloat`'s range is tagged, any
other allocates a `Float`, which escape analysis removes where it can. A loop
phi whose inputs share a representation takes it, Maglev's phi untagging
(`maglev/maglev-phi-representation-selector.h:167-313`), so a loop over numbers
tags nothing. Mixed arithmetic follows the kernel's semantics exactly and is
tested against the interpreter. The operations themselves are built:
`floats::emit` computes every float row machine code takes, tagged in and out,
for the baseline's row stubs and the third stage's `Node::FloatOperation`
("Floats in machine code"), so this stage turns the node's ends into conversions
to and from a raw `Float64` and keeps the operation between them.

From "The deoptimization contract", "Where a compiled frame lives":

**Optimized code may declare a raw area** in its frame, a range of words fixed
per code -- not per program counter -- that the walk of the stack, the leftover
pre-pass and the debug poison all pass over. An unboxed float or integer then
lives across a call without being boxed; with only tagged spills, a float
outside the `SmallFloat64` range kept across a call in a hot loop would allocate
a box on every iteration. HotSpot affords raw spills through its oop maps; one
range per code is the whole map ns-next needs. Baseline code declares none, and
optimized code none until its stage 5 unboxes a number.

From "Optimized frames": not built is a constant, an indirection vector or a box
to materialize, which only a value held outside its frame word across an
interrupt point needs -- an unboxed number (stage 5) or an object escape
analysis left virtual (stage 9, [issue
49](0049-the-optimizing-tier-has-no-escape-analysis-and.md)).

Verification (from "Verification"): the verification of representations after
every pass, as Maglev's `maglev_assert` (`:696-699, 774`), and of each interrupt
point's metadata against the leftover analysis's liveness once a value lives
outside its frame word and its eliminated blocks, and assertions in the
generated code of the types the compiler assumed; and differential tests that
run generated arithmetic over `SmallInteger`, `LargeInteger`, `SmallFloat` and
boxed `Float` at the 61-bit, 64-bit and `SmallFloat` bounds optimized and
interpreted, with stage 5. At every commit run the verifiers, the number tests,
the passes' own tests and goldens of the optimizer that switch
`NS_NEXT_STRESS_OPTIMIZE` on per test; a mode joins the gate table when it is
built.

Range analysis is [issue 50](0050-the-optimizing-tier-has-no-range-analysis.md).

### Prior art

Maglev's representations and phi untagging (`maglev/maglev-ir.h:935-944`;
`maglev-graph-builder.cc:1623-1723`;
`maglev/maglev-phi-representation-selector.h:167-313`) and its `maglev_assert`;
HotSpot's raw spills through its oop maps -- cited above.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Numbers",
  "Inlining", "Verification", "Stages"
- [execution.md](../design/execution.md), "The deoptimization contract", "Where
  a compiled frame lives", "Optimized frames"
- [execution.md](../design/execution.md), "Floats in machine code"
- `jit/floats.rs`, `Node::FloatOperation`
