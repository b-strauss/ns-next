---
title: "An `IntegerBinary` with a mixed operation answers no known kind"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "`Float` in machine code, 2026-11-09, none a wrong answer"
related: [46]
---

### What is slow or unexplained

An `Integer` arm whose row also takes a `Float` argument may answer a `Float`,
so a later node tests its tag again where it tested none before.

### Measurement

Measured level, Sieve +3.8% at forty iterations, not separated and without a
verdict ([execution.md](../design/execution.md), "What floats in machine code
moved").

### Proposal or hypotheses

A kind that says "a `SmallInteger` on the fast path's way" would remove the
test, and the mixed operation can only decline where the right operand is known
to be a `SmallInteger`, so it could be left out there.

Taken into road step 9's stage 5 with the user on 2026-12-07
([execution.md](../design/execution.md), "The optimizing JIT", "Numbers"):
the `mixed` `IntegerBinary` keeps its two ways apart up to their merge, the
fast way's value a known `SmallInteger`, the mixed way's a `Float64`.

### Where

`IntegerBinary`'s `mixed` operation; [execution.md](../design/execution.md),
"Floats in machine code", "What floats in machine code moved".
