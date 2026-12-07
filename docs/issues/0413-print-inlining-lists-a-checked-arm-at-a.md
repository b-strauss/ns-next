---
title: "`--print-inlining` lists a checked arm at a trapped site as `always`"
kind: code-quality
areas: [devtool, jit]
priority: P3
status: open
opened: 2026-12-07
origin: "The allocating row stubs' review, 2026-12-07; older than the branch (ba7d6fe7, c9a56157)"
related: [65]
---

### What to do

Decide whether an arm always inlined is expressed in the plan, not in the
graph's build. `planned_arms` in `jit/optimizing/mod.rs` lists every
`ArmPlan::Always` of the plan as `always`, but `build.rs`'s `Laying::expressed`
sends a callee with a check at a site whose trapped bit is set, or in a copy
that speculates nothing. `--print-inlining` and the trace file then list as
inlined a send the copy's code sends. The plan should decline such an arm as
not expressed (`InlineDecline::NotExpressed`), as `plan::Planner::classify_at`
already does for `Array new:` at a site whose declined bit is set, and the
build should follow the plan.

### Where

- `jit/optimizing/mod.rs`'s `planned_arms`, `jit/optimizing/plan.rs`'s
  `classify_at`, `jit/optimizing/build.rs`'s `Laying::expressed`

### Why

The listing is the developer tool's account of what a compile inlined; an arm
it shows as `always` that the code sends misleads exactly where a trap made
the difference.
