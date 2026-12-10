---
title: "A NaN's payload after arithmetic on two NaNs depends on the tier"
kind: bug
wrong-output: true
areas: [jit, library]
priority: P1
status: closed
opened: 2026-11-09
closed: 2026-12-07
resolution: "Closed by the branch feature/numbers-unboxed: every NaN a `Float` object holds is the canonical quiet positive NaN, written by `Heap::allocate_float` and machine code's `box_float` (`CANONICAL_NAN_BITS`), pinned by the golden `nan_payload_is_canonical`"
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

### Resolution

Every NaN a `Float` object holds is the canonical NaN, the quiet
positive NaN `0x7FF8000000000000` (`CANONICAL_NAN_BITS` in
`heap/value.rs`, handed to machine code as
`MachineLayout::canonical_nan_bits`). A NaN is never a `SmallFloat64`,
so it is always boxed, and the two boxes test for it:
`Heap::allocate_float`, behind `Mutator::new_float`, which every leaf,
the typed arrays' `at:`, the literals and the image decoder go through,
writes the canonical bits for any NaN, and `MacroAssembler::box_float`,
which the row stubs and optimized code's float nodes box through,
compares the double with itself and stores the canonical bits where it
is unordered. In
registers a NaN still holds whatever payload its operation left; no
object and so no program sees it. `r[vm.heap.number-one-representation]`
and `r[semantics.literal.float]` say so; the typed arrays' doc comments
in `TypedArraysFactory.ns` say that `at:` answers the canonical NaN.

`goldens/library/number/float/nan_payload_is_canonical` pins it: a quiet
NaN with a payload, a signalling NaN and a binary32 NaN with a payload,
read through the typed arrays, and the NaNs `+`, `*`, `sin`, `negated`,
`abs`, `-` of two infinities and `/` of two zeros answer, each computed
10,000 times in a loop of its own so that the baseline and the
optimizing JIT compile it, each read back as `7FF8000000000000`. Without
`box_float`'s test, `negated`, `-` and `/` answered `FFF8…` in machine
code; without either, every line kept its payload.

Built on the branch feature/numbers-unboxed, the first task of road
step 9's stage 5; the exit's boxing of a raw `Float64`, which that stage
adds, is to write the same bits, as decision 7 of the design asks.
[execution.md](../design/execution.md), "The optimizing JIT", "Numbers",
decision 7, and "Floats in machine code", and
[core-library.md](../design/core-library.md), "The numeric tower",
describe it.

### Rationale

The user decided on 2026-12-07, with stage 5's design, to canonicalize
rather than to pin the leaf's operand order to machine code's. Pinning
the order would have matched SSE alone: AArch64 propagates a signalling
NaN before a quiet one whichever operand it is, and the libm leaves
answer whatever payload Rust's code gives, so the tiers and the
platforms would still have differed, or every float operation there
would have needed a branch. Canonicalizing tests only on the box's
path, which a NaN always takes, never in arithmetic, and it makes the
tier, the platform and libm invisible at once. `=`, `==` and `hash`
already treated every NaN alike, so a typed array's bytes were the one
place a payload showed, and the typed arrays' reads go through the same
box.
