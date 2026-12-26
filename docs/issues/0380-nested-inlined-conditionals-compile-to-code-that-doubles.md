---
title: "Nested inlined conditionals compile to code that doubles with each level"
kind: bug
areas: [compiler]
priority: P1
status: closed
opened: 2026-10-25
closed: 2026-12-26
resolution: "Closed by the branch feature/standing-frames: each block literal has one body, which every closure around it shares, a fallback closure naming the frame that made it and the frame whose variables it uses (execution.md, \"Fallback blocks\")"
origin: "Measured 2026-10-25, while bounding `bytecode::leftovers`."
---

### What happens

An inlined form's fallback closure holds its blocks compiled again, with their
own inlined forms and fallbacks. `a ifTrue: [b g: a. X]` ten deep compiles to
1,024 bodies, and twenty deep took 4.7 s where ten took 5 ms (measured
2026-10-25, a debug test build, while bounding `bytecode::leftovers`). A source
of about 400 bytes, `(a and: [(b g: a) or: [...]])` ten deep, compiles to
1,048,576 bodies and 18,175,273 instructions under the optimized lowering,
against 21 bodies and 106 instructions under the reference one. The duplication
multiplies the bodies and call sites per family, about 17 instructions per body
there, so the per-body instruction limit of 2^20 does not bound it
([compiler.md](../design/compiler.md), "Limits").

Checked 2026-12-06: nothing in `crates/ns-runtime/src/compiler/` bounds the
bodies of one family or the depth of the duplication. The parser's nesting limit
of 128 bounds the levels, not their product. The family's sends are numbered by
one `u32` counter, and `Lowerer::take_call_site` (`compiler/lower.rs`) panics
with "internal: more than u32::MAX - 1 sends in one code family" past it; long
before that, each level doubling the bodies, a deeper nesting of the same small
source exhausts the memory the compile allocates and ends the process, or runs
for hours -- twenty levels took 4.7 s, so thirty would take about an hour by the
measured doubling. Not run: derived from the code and the measurement above.

### What should happen

Every level is valid Newspeak; a fallback could instead share one closure body
per block literal.

Decided with the user on 2026-12-24: cured on the branch
`feature/standing-frames`, as Task 19a of its
[plan](../superpowers/plans/2026-12-22-2349-standing-optimized-frames.md). A
nested fallback closure is compiled once for each frame that can make it, since
it reads the method's registers through the frames between, one step more at
each level. The cure, derived from the code and not built:

- a fallback closure keeps the frame that made it, and names a second one, whose
  variables it uses. Every access is then one step deep, and one body per
  literal serves every maker. Naming the method's frame *instead of* the
  maker's was rejected: a debugger's step over a nested conditional finds the
  inner block through its maker (`debugger/stepping.rs`, `takes`);
- a fallback body lowers its own arm as an inlined block of itself, and a real
  block inside it is an ordinary converted one, so that every maker hands the
  same values over;
- the shipped code writes a shared body once, and the image decoder accepts a
  body with several makers, which it refuses today;
- every walk over nested bodies visits a shared one once.

The program below then has 21 bodies. Each fallback body still inlines what is
nested in it, so the work of a compile is bounded by the nesting depth, at most
128, times the source.

### Program that shows it

`(a and: [(b g: a) or: [...]])` nested ten deep (about 400 bytes).

### Where

`crates/ns-runtime/src/compiler/control_flow.rs`;
[execution.md](../design/execution.md), "Fallback blocks".

### Resolution

A fallback closure's body is marked as one (`CompiledCode::stands_in`) and
reaches the frame it stands in for in one step, however many fallback closures
lie between. Its closure keeps the frame that made it and, in its last word, the
frame whose variables it uses (`Heap::closure_variables_frame`); a step out
counts no frame that runs such a body (`Heap::frame_outward`,
`bytecode::outer_reach_of`). The body lowers its block inlined into itself, and
a real block in it is converted like any other, so that every maker hands the
same values over. It lowers its own block unsplit, the temporaries the closures
in it share in a vector it makes with its first instruction, so that a
debugger's restart of it keeps that vector for the blocks of its first run.
`Lowerer::lower_block_literal` lowers a literal once a family (`lower::Family`),
and a body past a compiler limit takes what it lowered first with it. Every walk
over nested bodies visits a shared one once: what the blocks of a body name of
its frame is found by reading each of them once a level
(`leftovers::BlockNames`), and a body printed for a failed assertion names a
block it printed already. The debugger's tables of either lowering keep the
names around a block in lists every block shares and list them when asked.

In an image the body has code kind 13 and its closure's record names the second
frame. The decoder accepts a block of several makers where each places it in the
same body, checked in one pass over the code table, and refuses the rest
(`BlockMakersDisagree`, `UnmadeFallbackBody`, `OuterLocalPastAFallback`,
`VariablesFrameMismatch`). `FORMAT_VERSION` stays 2, since the new tag tells the
change; the shipped code's own format rose to 11.

Rules changed: `r[vm.compiler.fallback-closure-by-reference]`,
`r[vm.compiler.inlined-temporaries-split]`, `r[vm.activation.outer-reach]`,
`r[vm.compiler.reach-derived-never-read]`, `r[bytecode.body.kind]`,
`r[bytecode.instruction.load-outer-local]`,
`r[bytecode.instruction.store-outer-local]`,
`r[bytecode.instruction.make-closure]`, `r[bytecode.wire.call-sites]`,
`r[bytecode.wire.tags]`, `r[bytecode.verify.blocks]`,
`r[bytecode.verify.outer-locals]`, `r[image.tags]` (the notation for a field a
code kind brings), `r[image.structure]`, `r[image.graph.record]` and
`r[image.verify.frames]`.

The program above compiles to 21 bodies and 2,332 instructions, against
1,048,576 bodies and 13,980,972 instructions counted on the commit before. Sixty
levels take 29,225 steps of the lowering and 79,982 instructions, thirty 7,415
and 20,192. The shipped code shrank from 309,760 to 292,424 bytes. Pinned by the
tests of `compiler/shared_literals.rs`, which also compile each literal at every
maker, over every golden, benchmark and shipped module, and compare.

Built on the branch `feature/standing-frames`, as Task 19a of its plan, in
`ace15da3`, `68e4b8b4`, `5475c981`, `dc5b4324` and `66db5812`. The mechanism is
described in
[execution.md](../design/execution.md), "Fallback blocks", and the bound in
[compiler.md](../design/compiler.md), "Limits".

### Rationale

The bodies differed only in how many frames lay between them and the method's,
so a second frame in the closure makes them one body. Decided with the user on
2026-12-24.

Naming the method's frame instead of the maker's was rejected: a debugger's step
over a nested conditional finds the inner block through its maker, and a
temporary of the outer fallback closure's block is shown in the inner one from
the maker's frame. Converting fallback closures like any other block was
rejected before, since it would put every variable a branch writes into a vector
and cost the common path; the fallback still pays only when it runs.

A fallback closure's body does not split its own block, though the method does.
It runs only once its conditional's receiver was no Boolean, so a split has no
path without a closure to save there. Teaching the restart to reuse a vector
made midway was the other choice, and would have needed the second copy to skip
making it.

The instructions of a family still grow with its depth, because each fallback
closure's body inlines what is nested in its block. The parser bounds the depth
by 128, so the growth is no longer a product of the levels.
