---
title: "An interpolated string makes one intermediate `String` per part, where one join could make none"
kind: performance
areas: [compiler, jit]
priority: P3
status: open
opened: 2026-12-20
origin: "survey of literal constructs' machine-code paths on branch `feature/newspeaknext-syntax`, 2026-12-20, requested by the user"
related: [435, 436]
---

### What is slow or unexplained

A NewspeakNext interpolated string, `'h\(e)t'`, is lowered as the sends
`'h' , e asString , 't'` (`r[semantics.interpolation]`;
[compiler.md](../design/compiler.md), "Interpolation"). With k parts there
are k - 1 sends of `,`, and each copies everything accumulated so far into
a new `String`: the first copies the first two parts, the second the
result and the third, and so on, so k - 2 intermediate Strings are made and
dropped, and the code points of the leftmost parts are copied k - 1 times.
Each `,` is a cached send that machine code serves through the `String`
row stub, which allocates in eden for a result of at most 253 words
(`MacroAssembler::concatenate_strings`); a longer result leaves for the
mirror method leaf. In the optimizing tier a `,` stays a cached send to
that stub, never an inlined node.

The cost grows with the number of parts and, for the copies, with the
length of the leftmost parts. How much of a program's time it is has not
been measured: no benchmark under `benchmarks/` uses an interpolation or
builds a string out of more than two parts in a loop.

### Measurement

None. The proposal below is justified only by a measurement, which comes
first (`measuring-performance`): a micro-benchmark under
`benchmarks/micro/` of an interpolation of 2, 4 and 8 parts, with short
and with 200-character parts, in the baseline and the optimizing tier, and
a count of what the profile (`--trace=profile`) shows leaving machine
code. If the sends of `,` are not a visible share, the issue closes as not
worth it.

### Proposal or hypotheses

One operation that joins the N parts at once: the compiler evaluates every
text and expression left to right as now, each expression sent `asString`
before anything to its right (`r[semantics.interpolation]` fixes that
order and the error an `asString` that answers no string signals), then
one operation takes the N strings in consecutive registers, checks each is
a `String`, sums their lengths, allocates the result once and copies each
part in. The error of a part that is no string must stay the one the
concatenation `'' , 42` signals, naming the same receiver and argument, so
the operation either declines to the sends on the first part that is no
`String`, before anything is written (`r[vm.machine.decline-before-write]`),
or raises the same error.

Its layers, each a decision of its own:

- an instruction, `JoinStrings { destination, part_registers }`, whose
  register effects `bytecode.rs`'s exhaustive matches declare
  (`r[vm.compiler.register-effects-declared]`), with a wire tag assigned
  once (`r[bytecode.wire.tag-assigned-once]`), an eight-byte form and its
  depth in `outer_reach_of`; or a lowering to an existing allocation that
  adds no instruction, if one can be found;
- a template in the baseline tier that allocates in eden as
  `concatenate_strings` does, and an exit or a leaf past the 253-word
  bound or a part that is no `String`;
- a node in the optimizing tier, so the parts' values stay in registers up
  to the join, as `Node::NewArray` does for an allocation;
- the reference lowering emits the sends, the oracle the optimized lowering
  is checked against (`compiler/reference.rs`), and both must agree on every
  program, the error cases included.

An alternative that adds no instruction: a leaf-free `String` builder the
library offers, which the compiler targets. That makes the shipped library
part of the lowering and is weighed against the instruction.

### Where

`crates/ns-runtime/src/compiler/lower.rs` (`plan_interpolation`),
`bytecode.rs`, `jit/baseline.rs`, `jit/macro_assembler.rs`
(`concatenate_strings`), `jit/optimizing/`, `compiler/reference.rs`;
[compiler.md](../design/compiler.md), "Interpolation";
[execution.md](../design/execution.md), "The baseline JIT's foundation".
