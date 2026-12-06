---
title: "Road step 6's arrays part is +1.7% on NBody, not measured again alone"
kind: investigation
areas: [memory, interpreter]
priority: P2
status: open
opened: 2026-10-22
origin: "2026-10-22, road step 6; all five parts kept (decided with the user on 2026-10-22)."
---

### What is slow or unexplained

**Road step 6's residual slowdowns** (2026-10-22): no part of the step is slower
than the tree before it with the 18-value ranges separated, but with the
per-build medians separated and in both sittings the arrays part is +1.7% on
NBody, and the fast `new` +1.1% on Richards, +0.8% on DeltaBlue and +0.5% on
NBody and Havlak, about level on the microbenchmark sources. Neither obviously
touches those programs' hot paths, so code or data layout is a likelier cause
than the work; it is undecided. All five parts were kept (decided with the user
on 2026-10-22). The fast `new` is gone, replaced by `new` as compiled code, and
measured again against `master` all seven micro sources and fifteen of sixteen
Are We Fast Yet programs are faster, Sieve level, NBody included (-3.4%), so
none of the residuals survives; what is open is the arrays part, to be measured
again by itself with the next change to allocation.
[execution.md](../design/execution.md), "What inline allocation moved", "What
`new` as compiled code moved".

### Where

- [execution.md](../design/execution.md), "What inline allocation moved", "What
  `new` as compiled code moved"
