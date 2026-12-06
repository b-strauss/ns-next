---
title: "A NaN's payload after arithmetic on two NaNs depends on the tier"
kind: bug
wrong-output: true
areas: [jit, library]
priority: P1
status: open
opened: 2026-11-09
origin: "Inlining of the optimizing JIT's third stage, 2026-11-09"
---

### What happens

**A NaN's payload after arithmetic on two NaNs** (2026-11-09). `+` and `*` of
two NaNs answer the left operand's payload in machine code and whatever LLVM's
code for the Rust leaf answers, which nothing pins -- an operand order it may
swap. A program observes the difference through `==` on boxed `Float`s, which
compares their bits, and through a `Float64Array`'s bytes; no golden depends on
it.

### What should happen

A `Float` operation answers the same bits whichever tier runs it: the tier is
invisible to a program (decided with the user 2026-12-06, which made this a
defect rather than an open question). Which bits is still to be chosen:

- Canonicalize every NaN a `Float` operation answers, in the leaf and in machine
  code.
- Pin the leaf's operand order to machine code's.

The choice between the two is the user's.

### Program that shows it

`+` or `*` of two NaNs with different payloads, its result compared by `==` with
a boxed `Float` of either payload, run once interpreted (`NS_NEXT_NO_JIT=1`) and
once in machine code.

### Where

- [execution.md](../design/execution.md), "Inlining" and "Floats in machine
  code"
- [core-library.md](../design/core-library.md), "The numeric tower"
