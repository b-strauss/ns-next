---
title: "Polymorphic and megamorphic sites count no receiver frequencies"
kind: enhancement
areas: [jit, interpreter]
priority: P2
status: open
opened: 2026-11-05
origin: "Road step 9's design, with the user on 2026-11-04 and 2026-11-05 (execution.md, \"Planned: the optimizing JIT\")"
related: [3, 53, 75]
---

### Motivation

Road step 9's seventh stage, counting at polymorphic and megamorphic sites, is
not built ([execution.md](../design/execution.md), "The optimizing JIT",
"Feedback", "Stages"). The fallback-merge phis of [issue
53](0053-a-fast-paths-merge-writes-back-and-reloads.md) could be removed by the
merge's state chosen from the way its counts say is taken.

### Proposal

Built after the measurement of their share. Left by the design to measurement,
in the stage that builds it: the share of polymorphic and megamorphic sends in
the benchmarks before their counting is built, and the counting window's size
and rhythm. It gets its design questions and its plan when it comes up.

From "Feedback":

What is built reads the feedback as layout ("The optimizing tier's foundation",
"The snapshot") and as each site's executed and trapped bits, the sticky bits of
an overflow, a non-Boolean and a trap ("Speculation", "Guards and traps"), and
the receiver types as the cache entries, unchanged
([dispatch.md](../design/dispatch.md), "3b — The caches"), the type-cases' arms
in the cache's order, through the table from dispatch id back to application;
frequencies of bodies come from their budgets, within a body from loop depth, as
Strongtalk derives them from callee counts (`compiler/rscope.cpp:337-346`;
"Inlining", "The snapshot tree and the plan"). What is not:

- **Counts only at polymorphic and megamorphic sites**: a count per polymorphic
  entry; a megamorphic site keeps a profile of four rows of guard and count and
  a count of the rest, taken over from its polymorphic block, a row replaced as
  in Space-Saving (Metwally, Agrawal and El Abbadi, 2005) -- the smallest row's
  count plus one -- so that any type above a fifth of the sends holds a row
  however late it first appears. A monomorphic site counts nothing. HotSpot
  counts at every virtual call and its profiling tier runs about 30% slower for
  it (`compiler/compilationPolicy.hpp:130, 204`).
- **Counting in windows**: every polymorphic and megamorphic stub has a counting
  and a non-counting variant, and the cell's entry address selects which, part
  of the JIT's state a cell's entry is a function of. A window counts every send
  of its site; when it is full a leaf switches the cell to the non-counting
  stub, which then costs exactly what it costs today. An invalidation, a trap at
  the site and a full collection, which halves the counts, arm it again. The
  compiler orders a type-case by frequency, leaves a type below a threshold to a
  send, and at a megamorphic site whose leading type has 90% of the sends,
  HotSpot's `TypeProfileMajorReceiverPercent` (`opto/c2_globals.hpp:721`),
  inlines that type behind a real send for the rest (`opto/doCall.cpp:259-346`).
  Before the counting is built, the share of polymorphic and megamorphic sends
  in the benchmarks is measured with `JitStatistics`; the window's size and
  rhythm are measured.

From "Speculation and its failure": not built is that **a trap arms its site's
counting window**, so that the type-case compiled after it orders its arms by
the sends counted since.

Added on 2026-12-08: splitting at a fast path's merge ([issue
75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md)) is built
with a fixed budget, since nothing counts how often each way in runs.
This stage's design is to count that too -- how often an
`IntegerBinary` instruction's fallback and each type-case arm runs, in
the same windows -- so that the budget can weigh a way by its frequency,
as Graal's duplication weighs benefit by probability.

### Prior art

Space-Saving (Metwally, Agrawal and El Abbadi, 2005); HotSpot's counting at
every virtual call (`compiler/compilationPolicy.hpp:130, 204`) and
`TypeProfileMajorReceiverPercent` (`opto/c2_globals.hpp:721`;
`opto/doCall.cpp:259-346`); Strongtalk's frequencies from callee counts
(`compiler/rscope.cpp:337-346`) -- cited above.

### Where

- [execution.md](../design/execution.md), "The optimizing JIT", "Feedback",
  "Speculation and its failure", "Stages"
- [dispatch.md](../design/dispatch.md), "3b — The caches"
- `JitStatistics`
