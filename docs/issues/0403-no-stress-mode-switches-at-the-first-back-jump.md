---
title: "No stress mode switches into optimized code at the first back jump"
kind: missing-test
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, 2026-11-05; left by its sixth stage, 2026-12-06"
---

### What to do

From [execution.md](../design/execution.md), "The optimizing JIT",
"Verification": not built is on-stack replacement at the first back jump under
`NS_NEXT_STRESS_OPTIMIZE_EARLY`, as V8's `stress_maglev`
(`prior-art/v8/src/flags/flag-definitions.h:621`), with stage 6. Stage 6,
on-stack replacement into optimized code, is built
([execution.md](../design/execution.md), "On-stack replacement into optimized
code"); its stress mode for the switch exists, but
`NS_NEXT_STRESS_OPTIMIZE_EARLY` does not yet switch a frame in at the first back
jump.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Verification"
- `jit::at_back_edge`, `jit::switched_into_optimized`
- `r[vm.machine.switch-into-optimized-code]`

### Why

So that every loop's switch into optimized code is exercised on every golden,
not only where a budget runs out.
