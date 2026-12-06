---
title: "Road step 8's third stage left the overflow depth, transfers, safepoints at compiled pushes and the miss leaf's stack use untested"
kind: missing-test
areas: [jit]
priority: P2
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

- `send_recursion_overflow.ns` pins the overflow depth to the nearest
  thousand.
- No test pins that an uncached send, a declaration's own lexical send
  or an exit row's `SendMirror` does not count as a transfer.
- No JIT test pins that a requested safepoint is taken at a compiled
  push and return.
- The miss leaf's compile on the native stack within
  `NATIVE_STACK_NEED`'s 64 KiB leaf allowance is not measured at depth
  in a debug build.

### Where

`goldens/**/send_recursion_overflow.ns`; `crates/ns-runtime/tests/jit.rs`; `NATIVE_STACK_NEED`.

### Why

These behaviours are held by no test, or only coarsely.
