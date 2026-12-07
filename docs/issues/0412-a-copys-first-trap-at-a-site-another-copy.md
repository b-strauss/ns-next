---
title: "A copy's first trap at a site another copy trapped at counts as a repeat"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-07
origin: "The allocating row stubs' review of DeltaBlue's leaf stub calls, 2026-12-07"
related: [15, 65]
---

### What is slow or unexplained

A site's trapped bit lives in its body's caches and is shared by every
optimized copy that inlines the body. A copy compiled while the bit was clear
expresses the site's check; when another copy then traps there and sets the
bit, the first copy's own first trap at the site is counted as a repeat -- a
check that failed before -- and goes towards retiring that copy, although the
copy was never compiled against the trap.

### Measurement

DeltaBlue, one iteration (`ns-next run --trace=profile,deoptimize
benchmarks/are-we-fast-yet/newspeak -- DeltaBlue`) on release builds of
`a7f3bc42` and `450f8842`, before a decline of `Array new:` was recorded at
its site: `Som`'s `Vector>>growTo:` was inlined into the copies
of `Vector>>append:` for `Vector` and for `Plan`, both compiled while
`growTo:`'s `new:` had not yet taken a size past 253. The `Vector` copy trapped
there first and set the bit; the `Plan` copy's own first trap there then counted
as a repeat, the copy was retired, and the plan's slot reads went through the
leaf stub from baseline code: 232,266 leaf stub calls against `master`'s
139,462, and 139,462 again on `78667e9a`, where the decline is recorded. The
declined bit removed this instance ([execution.md](../design/execution.md),
"What the profile's findings moved"); the mechanism stands for every other
check an inlined body's site expresses.

### Proposal or hypotheses

Each copy records the trapped bits it was compiled against -- the sites whose
check it expressed -- and a trap counts as a repeat for a copy only where that
copy's own record says the site had trapped, or where the copy itself trapped
there before.

### Where

- `jit/optimizing/build.rs`'s `Laying::expressed`, the trap's count in
  `jit/mod.rs` and `jit/optimizing/`
- [execution.md](../design/execution.md), "Speculation"
