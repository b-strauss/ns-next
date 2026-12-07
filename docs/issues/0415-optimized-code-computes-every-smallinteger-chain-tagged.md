---
title: "Optimized code computes every `SmallInteger` chain tagged"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-07
origin: "Road step 9's stage 5, decision 1, with the user on 2026-12-07 (branch feature/numbers-unboxed)"
related: [46, 50]
---

### What is slow or unexplained

Stage 5 keeps `SmallInteger`s tagged in optimized code and unboxes only
floats (decided with the user on 2026-12-07,
[execution.md](../design/execution.md), "The optimizing JIT", "Numbers").
On the 61-bit encoding the tagged operation's overflow flag is the exact
range test, so an untagged `Int64` saves at most one `sar` an operation --
in `*`, `//`, `\\` and the shifts, which untag an operand -- and costs a
range test and a tag (`sar 60; add 1; cmp 1; ja`, `shl 3; or 1`) at every
use that needs a tagged word, and the exit's materialization of a
`LargeInteger` from an untagged value. Estimated by instruction counts on
x64: one operation between two tagged ends costs about 10 instructions
untagged against 3 or 4 tagged, and the two break even at about four
operations in a row with no tagged use. Unmeasured: no Are We Fast Yet
benchmark is known to have a hot chain of multiplications or shifts;
`Som.ns`'s hash arithmetic is the candidate to look at.

### Measurement

None. The estimate above counts instructions; a measurement needs a
program with a hot integer chain and the `measuring-performance` protocol.

### Proposal or hypotheses

Oil's rule (`prior-art/opensmalltalk-vm/src/spur64.oil/cogitX64SysV.c`,
`fuseIntegers`, comment at `:49780-49792`): untag a chain of at least two
integer operations at least one of which needs untagged operands, or one
that ends in a conversion to a `Float64`; check 64-bit overflow at each
operation and the 61-bit range only where the chain's result is tagged
(`genBoxInt:into:at:site:`, `:40610-40640`). The choice is a pass over the
graph after it is built that reads each value's uses, as Maglev's use
hints feed its phi representation selector
(`prior-art/v8/src/maglev/maglev-reducer-inl.h:1476-1478`;
`maglev-phi-representation-selector.cc:314-336`). A trap inside the chain
either re-executes from the chain's start, Oil's way, whose inputs are
still tagged in their frame words, or the metadata describe the untagged
inputs as `Int64` and the exit materializes them, Maglev's
(`maglev-code-generator.cc:1458-1510`).

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Numbers"
- `crates/ns-runtime/src/jit/optimizing/graph.rs`, `Node::IntegerBinary`
- `MacroAssembler::small_integer_operation`
