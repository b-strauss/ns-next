---
title: "Optimized code builds an array literal through a frame node, with no node of its own"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-20
origin: "survey of literal constructs' machine-code paths on branch `feature/newspeaknext-syntax`, 2026-12-20, requested by the user"
related: [434, 436, 49]
---

### What is slow or unexplained

A tuple literal, Newspeak3's `{1. 2}` and NewspeakNext's `[1. 2]`, lowers to
`Instruction::MakeArray { destination, element_registers }`. The
interpreter and the baseline tier build it well: `BodyAssembler::make_array`
bumps eden's cursor inline, writes the header and the class word and stores
the element registers with no barrier, leaving through `Leaf::Allocate`
only for a full eden or a block at the large-object threshold. It is no
leaf call per element and no send.

The optimizing tier has no node for it. `jit/optimizing/build.rs` carries
the instruction as `Kind::Frame`: a `Node::Frame` that writes back every
register it reads into the frame, runs the baseline template, and reads
its destination from the frame again. `Array new:` has `Node::NewArray`,
which keeps its operands in machine registers; the literal does not, so a
literal's elements pay a store and a load through the frame each, and the
node is an opaque write of the frame for the allocator and for every later
pass. Because it is no node of its own the array can never be a candidate
for the scalar replacement
[issue 49](0049-the-optimizing-tier-has-no-escape-analysis-and.md) asks for.

Whether it matters is unmeasured: Are We Fast Yet's programs build arrays
mostly through `Array new:`, and no benchmark has a tuple literal in a hot
loop.

### Measurement

None. A micro-benchmark under `benchmarks/micro/` that builds a `{a. b. c}`
of values it computes in a loop and sums its elements, optimized, against
the same loop over `Array new: 3` and `at:put:`, would show whether the
frame round trip is visible (`measuring-performance`).

### Proposal or hypotheses

A `Node::MakeArray { element_values, value }` that allocates as
`Node::NewArray` does -- eden's cursor against its limit, a full eden the
exit that is no trap (`ExitKind::EdenFull`) -- and stores each element's
value from its register, with no barrier because the object is new
(`r[vm.heap.barrier]`). A literal of more than a bound of elements, or one
at the large-object threshold, stays a frame node. The exit must write
every scope's header as any exit does (`r[vm.machine.exit-writes-every-scope]`),
and an element that is a `Float64` is boxed at the store.

### Where

`crates/ns-runtime/src/jit/optimizing/build.rs` (`Kind::Frame` for
`MakeArray`), `graph.rs` (`Node::NewArray`), `emit.rs`, `jit/baseline.rs`
(`make_array`); [execution.md](../design/execution.md), "The optimizing
tier's foundation".
