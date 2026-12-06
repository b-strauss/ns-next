---
title: "The optimizing tier has no range analysis"
kind: enhancement
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [46]
---

### Motivation

Road step 9's tenth and last stage, range analysis, is not built
([execution.md](../design/execution.md), "Planned: the optimizing JIT",
"Stages").

### Proposal

From "Numbers": **range analysis**, which removes overflow and bounds
checks a range proves unnecessary, is a later pass; Strongtalk's
`optimizeIntegerLoop` shows how easily one goes wrong ("fix this: must
check upper bound against maxInt", `compiler/loopOpt.cpp:385-405`). It
gets its design questions and its plan when it comes up. The numbers'
representations it works on are [issue 46](0046-the-optimizing-tier-keeps-no-number-unboxed-and.md).

### Prior art

Strongtalk's `optimizeIntegerLoop` (`compiler/loopOpt.cpp:385-405`),
cited above as a warning.

### Where

- [execution.md](../design/execution.md), "Planned: the optimizing JIT", "Numbers", "Stages"
