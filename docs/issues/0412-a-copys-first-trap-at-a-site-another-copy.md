---
title: "A copy's first trap at a site another copy trapped at counts as a repeat"
kind: performance
areas: [jit]
priority: P3
status: closed
opened: 2026-12-07
closed: 2026-12-07
resolution: "Closed by the branch feature/copies-across-reclamation: each installed copy keeps the sites it trapped at (`InstalledBody::trapped_sites`), and a trap counts as a repeat only at a site the copy itself trapped at before; the site's shared trapped bit is still set for every later compile (execution.md, \"Guards and traps\")"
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

**Done.** The proposal's second half is the whole of it: a copy lays a trap
only at a site whose trapped bit was clear when it was compiled
(`Laying::expressed`, the type-case's never-ran guards), so a record of the
bits a copy was compiled against would never name a site the copy traps at.
Each installed copy keeps the sites it trapped at, by feedback base and
index, which no slide moves while the copy lives; `count_trap` counts a
repeat only there. `a_copys_first_trap_where_another_trapped_is_no_repeat`
(`tests/jit.rs`) holds it: two copies of one body, for an `A` and a `B`,
the `A` copy's trap first, then the `B` copy's first trap leaving it
entrant and its second retiring it; with the shared bit read as before,
the `B` copy is retired at its first.

### Where

- `jit/optimizing/build.rs`'s `Laying::expressed`, the trap's count in
  `jit/mod.rs` and `jit/optimizing/`
- [execution.md](../design/execution.md), "Speculation"
