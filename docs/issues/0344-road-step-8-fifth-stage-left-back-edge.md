---
title: "Road step 8's fifth stage left the back-edge wait and the zone replacement untested"
kind: missing-test
areas: [jit]
priority: P3
status: open
opened: 2026-11-02
origin: "Noted 2026-11-02 to 2026-11-03, road step 8's fifth stage."
---

### What to do

- [ ] The wait of a body whose frame could not switch at a backward jump, or
  whose compile the exhausted zone held (`jit::back_edge_ready`), has no test of
  its own.
- [ ] `a_compiled_call_at_a_requested_safepoint_is_refused`
  (`crates/ns-runtime/tests/jit.rs`) passes with the prologue's separate check
  of the request as with the one compare, a guard against a regression only.
- [ ] `compiling_takes_time_that_is_counted` was never seen failing.
- [ ] The compile at a backward jump of a body compiled into another zone, at
  once as at an entry, has no test: it needs a frame that runs on across its
  zone's replacement, or a body two interpreters run.
- [ ] The stub tests' harness writes `SafepointRequested` without `DepthLimit`
  (`jit/stubs.rs`), which no test reads today.

### Where

`jit::back_edge_ready`; `crates/ns-runtime/tests/jit.rs`; `jit/stubs.rs`.

### Why

These paths are held by no test, or by tests that cannot fail.
