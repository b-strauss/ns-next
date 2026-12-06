---
title: "Speculation's tests run long under stress pairs, skip a pin, or cannot fail on their own"
kind: missing-test
areas: [jit, tooling]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
related: [68]
---

### What to do

- `a_caller_whose_callees_keep_requesting_optimization_is_not_abandoned`
  takes about 95 to 150 s under INVALIDATE and the pairs of ZONE with
  OPTIMIZE or DEOPT, and `counting_loop` 72 to 97 s under the ZONE
  pairs.
- `a_hot_loop_requests_its_body_s_optimization` skips its pin under
  INVALIDATE in both lowerings, where only the reference lowering
  re-requests.
- `a_compaction_remaps_the_dispatching_rows` cannot fail on its own, the
  check being `verify_dispatching_rows` after every compaction under the
  zone stress mode.

### Where

`crates/ns-runtime/tests/` (the speculation tests); `goldens/runtime/jit/counting_loop.ns`; `verify_dispatching_rows`.

### Why

A slow test lengthens every stress run; a pin skipped or a test that
cannot fail holds less than its name says.
