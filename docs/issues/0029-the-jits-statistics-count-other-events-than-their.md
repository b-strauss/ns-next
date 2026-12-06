---
title: "The JIT's statistics count other events than their names say, and no line prints the decommits"
kind: code-quality
areas: [jit, tooling]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage (2026-10-28 and 2026-10-29) and fourth stage (2026-10-30 to 2026-11-01), and of road step 9's first stage (2026-11-05)"
related: [14]
---

### What to do

Three reviews found the JIT's statistics counting other events than their names
say, none of them a wrong outcome:

- Road step 8's third stage (2026-10-28 and 2026-10-29): a stub's hit is not
  counted in `compiled_calls`, and `compiled_calls` counts calls a prologue then
  refused.
- Road step 8's fourth stage (2026-10-30 to 2026-11-01):
  `JitStatistics::send_exits` does not count a call refused at an interpreter's
  send, which only `exits` counts; and `ns-next bench --collector-statistics`
  prints neither the JIT's statistics nor `CollectorStatistics.decommits`, so
  the final measurement read them from a binary with a temporary print. Since
  then `--jit-statistics` prints the JIT's counts
  (`crates/ns-cli/src/entry.rs`); no line prints `CollectorStatistics.decommits`
  yet.
- Road step 9's first stage (2026-11-05): `optimized_bodies_resumed` counts the
  frames returned to of every body that has optimized code, not only of frames
  that ran it, and `deepest_forced_exit` counts the points since the last
  safepoint across all optimized code, not per activation.

### Where

- `JitStatistics` (`compiled_calls`, `send_exits`, `exits`,
  `optimized_bodies_resumed`, `deepest_forced_exit`) in
  `crates/ns-runtime/src/jit/`
- `CollectorStatistics.decommits`; `ns-next bench --collector-statistics`
  (`crates/ns-cli/`)

### Why

A measurement that reads these counters reads something else than their names
say, or has to build a binary with a temporary print.
