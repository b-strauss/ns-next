---
title: "Optimized code loads a String, Symbol, `LargeInteger` or boxed `Float` literal through a frame node"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-20
origin: "survey of literal constructs' machine-code paths on branch `feature/newspeaknext-syntax`, 2026-12-20, requested by the user"
related: [434, 435]
---

### What is slow or unexplained

A String, Symbol, `LargeInteger` or boxed `Float` literal is one object
made at its first evaluation and kept in its body's row of the literal
table ([memory.md](../design/memory.md), "The literal table";
`r[vm.heap.literal-rows-live-with-body]`). The baseline tier loads it with
`BodyAssembler::load_literal_row`: one read of the row, the frame's
destination written, a call out of line to `Leaf::Step` only for a row not
filled yet.

The optimizing tier has no node for the load. `build.rs` takes
`LoadLiteral` as `Kind::Constant` only where `jit::immediate_literal`
answers a word (`nil`, a Boolean, a `SmallInteger`, a `Float` that is a
`SmallFloat64`); every literal made once is `Kind::Frame`: the frame
nodes' write-back of the registers it reads, the baseline template, and a
read of the destination from the frame afterwards. A hot loop that sends
a String or Symbol literal as an argument, `log show: 'x'` or `at: #key`,
has such a node on each iteration, and the node is opaque to the register
allocator and to every pass after it.

The row's object moves with the collector, so the load cannot fold into a
constant word as an immediate's does. A node that reads the row, as the
template does, can.

Unmeasured: how much a frame node costs against a node that reads the row
into a register has not been seen on any program.

### Measurement

None. A micro-benchmark under `benchmarks/micro/` whose loop sends a
Symbol literal to a quick method and a String literal's `size`, optimized,
against the same with the literal in a local, would show the difference
(`measuring-performance`).

### Proposal or hypotheses

A `Node::LiteralLoad { row, value }` whose emission is the template's load
of the row into a register. The row is read at the node, never cached
across a safepoint, and a row not filled keeps the template's miss as an
exit that re-executes the instruction before anything is written
(`r[vm.machine.decline-before-write]`), so that the interpreter fills the
row. The copy's `CopyDependencies` already keep alive each body it inlined,
so the row range stays valid
(`r[vm.heap.literal-rows-live-with-body]`). Where the literal's class is
known (a String's, a Symbol's), the node's value carries it, so a later
send's receiver guard is folded: a `size` or `at:` of a String literal
needs no class check.

A boxed `Float` literal needs no row in optimized code at all. No program tells
two boxes of one double apart (`r[vm.machine.float-shadow]`), so it can be a
`Node::FloatConstant` as a `SmallFloat64` literal is, boxed only where a use
needs its word; today a constant's word is an immediate wherever one is read
(`metadata::float_constant_word`).

### Where

`crates/ns-runtime/src/jit/optimizing/build.rs` (`Kind::Frame` for a
`LoadLiteral` made once), `graph.rs`, `emit.rs`, `jit/baseline.rs`
(`load_literal_row`), `heap/literal_rows.rs`;
[execution.md](../design/execution.md), "The optimizing tier's
foundation"; [memory.md](../design/memory.md), "The literal table".
