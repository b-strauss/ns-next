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

Corrected 2026-12-07: `==` does not observe it -- `=` and `==` answer true for
any two NaNs (`Kernel.ns`, `Object>>==`; `builtins/numbers/float.rs`, `equal`)
and every NaN hashes alike -- so a typed array's bytes (`Float64Array`,
`Float32Array` and the `ByteArray` under them) are the one place a payload
shows. Beside the leaf's operand order, SSE and AArch64 differ too: with two
NaNs SSE answers the first operand's, AArch64 a signalling one before a quiet
one whichever operand it is, and the libm leaves (`sin`, `ln` and the rest)
answer whatever payload Rust's code gives.

### What should happen

A `Float` operation answers the same bits whichever tier runs it: the tier is
invisible to a program (decided with the user 2026-12-06, which made this a
defect rather than an open question). Which bits is still to be chosen:

- Canonicalize every NaN a `Float` operation answers, in the leaf and in machine
  code.
- Pin the leaf's operand order to machine code's.

The choice between the two is the user's.

Decided with the user on 2026-12-07, with road step 9's stage 5
([execution.md](../design/execution.md), "The optimizing JIT", "Numbers",
decision 7): every NaN a `Float` object holds is the canonical quiet positive
NaN, written by the three places that make a `Float` object --
`Mutator::new_float`, machine code's `box_float` and the exit's boxing of a raw
`Float64`. A NaN is never a `SmallFloat64`, so the test runs on the box's path
alone; pinning the operand order would leave AArch64 and the libm leaves apart
or cost a branch in every float operation there.

### Program that shows it

`+` or `*` of two NaNs with different payloads, its result compared by `==` with
a boxed `Float` of either payload, run once interpreted (`NS_NEXT_NO_JIT=1`) and
once in machine code.

### Where

- [execution.md](../design/execution.md), "Inlining" and "Floats in machine
  code"
- [core-library.md](../design/core-library.md), "The numeric tower"
