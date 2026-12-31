---
title: "The optimizing tier has no range analysis"
kind: enhancement
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [46, 415, 466]
---

### Motivation

Road step 9's tenth and last stage, range analysis, is not built
([execution.md](../design/execution.md), "The optimizing JIT", "Stages").

### Proposal

From "Numbers": **range analysis**, which removes overflow and bounds checks a
range proves unnecessary, is a later pass; Strongtalk's `optimizeIntegerLoop`
shows how easily one goes wrong ("fix this: must check upper bound against
maxInt", `compiler/loopOpt.cpp:385-405`). It gets its design questions and its
plan when it comes up. The numbers' representations it works on are built
(stage 5, [issue 46](0046-the-optimizing-tier-keeps-no-number-unboxed-and.md),
closed): a `SmallInteger` stays tagged, its overflow flag the exact range test,
so a range proven here removes that test and the bounds checks; an untagged
chain is [issue
415](0415-optimized-code-computes-every-smallinteger-chain-tagged.md).

### Prior art

Strongtalk's `optimizeIntegerLoop` (`compiler/loopOpt.cpp:385-405`), cited above
as a warning.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Numbers",
  "Stages"
