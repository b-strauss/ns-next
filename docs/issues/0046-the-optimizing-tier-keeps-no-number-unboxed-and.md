---
title: "The optimizing tier keeps no number unboxed and has no raw area"
kind: enhancement
areas: [jit, memory]
priority: P2
status: closed
opened: 2026-11-05
closed: 2026-12-08
resolution: "Closed by the branch feature/numbers-unboxed: optimized code keeps a `Float` unboxed, a `Float64` in a float register between interrupt points and in the frame's raw area on the native stack across them, its tagged word kept as its shadow and the exit boxing the rest into the frame words; Mandelbrot 74.6%, NBody 51.3% and CD 23.2% faster, the geometric mean 8.82% (execution.md, \"Numbers\", \"What unboxed floats moved\")"
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [49, 50, 75, 76, 415, 416]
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

### Resolution

Built on the branch `feature/numbers-unboxed`, `d74eb805` to `2d5a65d4`,
to the eight decisions of [execution.md](../design/execution.md), "The
optimizing JIT", "Numbers", which describes it:

- Every optimized value has a representation, tagged or `Float64`
  (`graph.rs`), chosen by `represent::choose_representations`: a float
  operation that answers a `Float` and a `Float` constant define a
  `Float64`, a phi is one where every input is -- a loop's proven
  optimistically, its tagged entry input converted and checked once
  before the loop, a trapped entry recorded on the body
  (`JitSlot::entries_trapped`) so that the next compile leaves that
  loop's phis tagged -- and a type-case on a `Float64` folds to its
  `Float` arm; a `Float64` is tagged lazily, at the first use that needs
  a word. A `Float64` kept in a register across a frame node the node
  cannot write is repaired into the graph, its frame reads replaced by
  the value with Braun et al.'s phis. `SmallInteger`s stay tagged ([issue
  415](0415-optimized-code-computes-every-smallinteger-chain-tagged.md)).
- `Node::FloatOperation` computes on raw float registers
  (`floats::emit_with`, `FloatInput::Raw`, `FloatAnswer::Raw`).
- The linear scan has a float register class (`Roles::float_allocatable`,
  13 on x64, every one caller-saved in machine code since the entry, call
  and closure call stubs save the host's preserved ones,
  `r[vm.machine.host-float-registers-preserved]`); a `Float64` live
  across an interrupt point has a raw slot in the frame's raw area on
  the native stack below its return address
  (`r[vm.machine.raw-area]`), whose room the prologue checks, and every
  way out of the frame gives it back. The exit's walk copies the area,
  and `materialize_floats` boxes each value into its frame words.
- A `Float64` keeps its tagged word as its shadow in its frame words,
  so that no tagging and no exit boxes a `Float` the program has seen
  twice (`r[vm.machine.float-shadow]`); the poll's entry and the switch
  into optimized code at a loop's head decode it again.
- Every NaN a `Float` object holds is the canonical one
  ([issue 220](0220-a-nan-payload-after-arithmetic-depends-on-the-tier.md),
  closed on the same branch).
- A graph without a `Float64` is left as built and allocated over no
  float register (`r[vm.machine.float-free-graph]`), after the first
  measurement found the pass and the float register class costing
  integer programs 2 to 11% in compile time; the pass's fixed points are
  carried on from one step to the next rather than found afresh
  (`liveness::FixedPoint`).

Pinned by `verify::check_representations` after every step of the pass,
the allocation's replay of raw slots, shadows and marks
(`metadata::verify_allocation`), the representations' and the
allocator's unit tests, the passes held to the plain ones they replaced
(`the_passes_are_the_reference_passes_step_by_step`), the loop-entry
goldens and `tests/number_differential.rs`, 240 generated methods over
`SmallInteger`, `LargeInteger`, `SmallFloat64` and boxed `Float` at the
representations' bounds, 60 of loop-carried `Float`s and 80 probes in
the shapes the reviews' probes found wrong results in, optimized and
interpreted, one of their two modules holding an instance of each shape
that fails the run with its fix taken out.

Measured at `1a8bf036` against `master` at `b0c43152` by the
measuring-performance protocol, three pinned builds a side, ten rounds
in one sitting: Mandelbrot 74.3%, NBody 51.2% and CD 22.9% faster, the
geometric mean over twenty-five sources 8.64% faster;
`bench_running_maximum` 2.1% faster; `bench_signal` 2.9%, Bounce and
Richards 2.1%, Towers 1.0% and `bench_send` 0.7% slower with their
builds apart. `bench_signal`'s was the exit's walk, which looked each
frame up twice and cleared baseline frames of marks, which they hold
in no register they read before writing it (a mark a popped frame left
is dead, nilled by the collector's pre-pass and by a divorce's copy),
fixed in `3149ee22`. Measured again at `3149ee22`, Richards, Bounce,
Towers and `bench_send` are within noise of `master`; `bench_signal` and
Havlak, separated in that sitting, are not slower once the executable's
path varies, which alone moves `master`'s `bench_signal` between 17.5
and 18.6 ms: over 24 builds a side, three layouts at eight path
lengths, `bench_signal` is 0.44% faster (-0.9 to +0.4%) and Havlak
0.07% slower (-1.5 to +2.2%). Pooled over the path sweep, neither
`master`'s exit walk nor dropping the entry stubs' float saves moves
either; in layout a alone `master`'s walk took 0.55% off the branch's
`bench_signal` (-1.0 to -0.1%) and the float saves nothing (+0.07%).
CD's
representations pass, 17.8 ms at `a9c97356` in a sitting of its own,
took 7.8 ms at `70a3e425` and 5.5 ms at `1a8bf036` against the graph's
build of 8.5 and 8.6 ms in one sitting
([execution.md](../design/execution.md), "What unboxed floats moved").

The branch's final review found an edge's moves made one after another
where a loop's floats take one another's values -- wrong floats at exit
status 0 -- and the allocator aborting with more live taggings than
registers: an edge's moves are now one parallel move
(`allocate::parallel`), and a value bound to no register for which none
is free waits in a raw slot of its own (`Move::StoreWordRaw`); the
differential generator gained loop-carried rotations, a previous and a
current value and more accumulators than registers, which found two
more defects, an inlined scope's `Float` receiver at an exit and a loop
entry's conversion of a value the repair had made a `Float64`, both
fixed. An internal failure of an optimizing compile refuses the copy in
a release build and stops a debug build
(`r[vm.machine.internal-failure-refuses]`), and
`native_stack::machine_word` reads only between the stack pointer of
the running leaf call, which machine code stores at every leaf call,
and the entry's marker. The re-review found an inlined scope's `Float`
receiver kept raw across a frame node whose template reads it from the
header, and a loop entry's copy that left a register without the word
it decoded; both fixed, a frame node never keeping a header binding of
its scope and such a copy storing the word. The leaf shim's marker
is gone, the bound on the native stack the stack pointer machine code
stores at every leaf call, and a graph the builder made without a
float candidate pays the optimizer nothing for floats. Measured at
`2d5a65d4`, three builds a side, ten rounds: the geometric mean 8.82%
faster, CD 23.2%, Mandelbrot 74.6% and NBody 51.3%, DeltaBlueTon80
+1.1%, not separated, +0.2% over fifteen rounds of it alone, its
compiles 1.0% shorter than `master`'s and its steady state level.

Left open: NBody's loop temporaries in indirection vectors, until escape
analysis
([issue 49](0049-the-optimizing-tier-has-no-escape-analysis-and.md));
a value past a fast path's merge with its taken fallback, CD's
`index * 3.0`, until splitting
([issue 75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md));
untagged `SmallInteger` chains
([issue 415](0415-optimized-code-computes-every-smallinteger-chain-tagged.md)).

### Rationale

The design replaced the sketch of 2026-11-05 in seven decisions with the
user on 2026-12-07 and an eighth on 2026-12-08, after reading Maglev,
Turbofan, HotSpot's C1 and C2, Cog's Sista and Oil cogits, Strongtalk,
Eastasia and Eurasia. The sketch's `Int64` representation and its range
check at tagging were dropped: on the 61-bit encoding the tagged
operation's overflow flag is already the exact range test, so untagging
saves at most a shift and costs a range test and a tag at every tagged
use, as Cog and Strongtalk compute small integers tagged. The raw area
went to the native stack rather than the activation stack, where a
callee covers every word above its sender's argument slots, and no
walker of the activation stack changes. Every float register is made
caller-saved in machine code by saving the host's preserved ones at the
entry, HotSpot's call stub on Win64, rather than a callee-saved
discipline per frame whose exits and cut would restore registers
through a map. Tagging every live float at each send, Oil's way, was
rejected for its cost per send and its box per send outside the
`SmallFloat64` range.

Three things changed in the building, each decided with the user: the
graph lets no value live across a frame node, so the representations
pass repairs it for a kept `Float64` rather than have the builder keep
bindings whose representation it cannot know yet (2026-12-08); a
trapped loop entry is recorded per loop so that a recompile does not
retire every version; and the shadow (decision 8, 2026-12-08), from a
`Float` a `WeakArray` held that optimized code boxed again and let go
-- identity is observable, so a `Float` the program has seen stays that
object. The batch's seventh task, a known kind for a mixed
`IntegerBinary` past its merge, was dropped on 2026-12-08: its cause is
every fast path's merge with its taken fallback, which splitting solves
for every node after such a merge, the next work.
