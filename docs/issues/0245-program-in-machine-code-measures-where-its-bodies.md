---
title: "A program in machine code measures where its bodies land in the code zone"
kind: investigation
areas: [jit]
priority: P2
status: closed
opened: 2026-10-30
closed: 2026-12-06
resolution: "Its open question became the placement policy decided with the user on 2026-12-06 (execution.md, \"Where machine code lands\"), built and measured by issue 409"
origin: "Noted 2026-10-30 with the closures in machine code, extended by part 4c and by the inlined lifetimes' measurement."
related: [409, 410]
---

### What is slow or unexplained

**A program in machine code measures where its bodies land in the code zone**
(2026-10-30). `bench_loop.ns` measured 5% slower after the closures in machine
code on machine code identical to the tree before, instruction for instruction,
its stubs too: the stubs grew, so the body moved from zone offset 0x2de0 to
0x30a0.

### Measurement

Padding the zone before the first body moves the same binary between 48.9
and 52.2 ms on a 5,000,000-step loop by its 16-byte position, and aligning every
body to 64 bytes made `bench_loop.ns` level but `bench_while.ns` 9.6% and
Richards 1.9% slower.

The stubs' placement counts as much as the bodies': the cut stub and five mirror
rows of part 4c moved the stubs after the cut stub by 224 bytes, those after the
mirror-method entries by 279 and the bodies by 288, and on that alone
`bench_send.ns` measured +2.1%, `bench_while.ns` +1.5% and DeltaBlueTon80 +1.2%,
builds separated, every body executed instruction for instruction the same. The
tree before, its stubs and bodies padded to the same offsets, runs
`bench_while.ns` at the same time as the tree after at every body padding
(5.93-6.95 ms over thirteen), while body padding alone leaves the two 2.4% apart
pooled, since it never moves the closure stubs the loop calls. DeltaBlueTon80's
extra samples lie in the zone (stubs +201, bodies +150 of 6,153), its Rust
functions taking fewer, and two builds with other Rust code are level on it: the
zone's offsets and the binary's layout roll together.

The measurement protocol now lays each of its three builds' zones out at a
padding of its own, so the pool samples the zone's placement as it samples
`vm::run`'s ([execution.md](../design/execution.md), "Measurements"). The
paddings shift every body alike and leave the lottery inside a body and in the
install order: CD measured 2.2% slower (318.1 against 325.0 ms, builds
separated) after the inlined lifetimes removed dead `nil` stores, its optimized
code otherwise instruction for instruction the same and a few bytes smaller, its
retired instructions within 0.05%; the hot `recurse:seen:voxel:motion:` moved
from 64-byte phase 0 to 48, two optimizing compiles swapped their install order
because the baseline budget spends less a pass, and laying the newer tree's
bodies at the older one's offsets left 0.8%, aligning every body to 64 bytes
left the two level. `bench_running_maximum.ns`'s hot loop, the same code, moved
25 bytes inside its body when a cold arm before it shrank.

### Proposal or hypotheses

Open: whether a placement policy (aligned loop heads, hot stubs on their own
lines) measures better than the lottery -- the next batch
([OPEN-WORK.md](../OPEN-WORK.md), "Next").

Among the road's last machine-level experiments: **Loop heads aligned** to 32 or
64 bytes for the micro-op cache and the front end, HotSpot's
`OptoLoopAlignment`; 0-3%, sometimes negative.

### Where

- [execution.md](../design/execution.md), "Measurements"
- [execution.md](../design/execution.md), "The code zone"
- `crates/ns-runtime/src/jit/zone.rs`, `crates/ns-runtime/src/jit/stubs.rs`

### Resolution

Closed on 2026-12-06 without code. Its open question -- whether a
placement policy measures better than the lottery of where the bytes
before a body end -- became the policy decided with the user that day
in four decisions:

1. alignment at 64 bytes on every processor;
2. alignment of every body's start, every loop head in both tiers and
   every stub;
3. alignment of every loop head unconditionally;
4. acceptance by a sweep of zone paddings whose spread must be far
   smaller than `master`'s.

[execution.md](../design/execution.md), "Where machine code lands",
describes the policy, and issue 409 holds the work to build and measure
it. That work is unscheduled. The measurements above stay this issue's.
The measurement protocol's three zone paddings
([execution.md](../design/execution.md), "Measurements") already sample
the placement in every comparison.

### Rationale

The issue was an investigation, and its question was answered by a
decision, not by code: the measurements above showed that no single
alignment is level everywhere -- every body at 64 bytes made CD level
but `bench_while.ns` 9.6% and Richards 1.9% slower -- so the question
became which placement to build and how to accept it. The user decided
on 2026-12-06:

- 64 bytes on every processor, since the mechanism -- fetch windows,
  cache lines, micro-op cache windows -- holds on every core while its
  best parameters differ by microarchitecture, and one machine cannot
  justify a parameter tuned to it;
- bodies, loop heads and stubs, as V8 aligns code objects and loop
  headers and HotSpot every stub;
- every loop head unconditionally, as TurboFan and Maglev do, since
  neither tier here has the back-edge frequency C2's condition reads;
- accepted by its spread over a sweep of zone paddings, which must be
  far smaller than `master`'s.

Building it is work of its own, so it was filed as issue 409 and this
issue closed with its question answered. The user left it unscheduled
the same day.
