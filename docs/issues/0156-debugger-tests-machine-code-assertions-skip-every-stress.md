---
title: "The debugger tests' machine-code assertions skip every stress mode"
kind: missing-test
areas: [debugger, jit]
priority: P3
status: open
opened: 2026-11-11
origin: "The reviews of the debugger's stage 1, 2026-11-11 (\"none of them a wrong outcome\")."
---

### What to do

*The machine-code assertions skip every stress mode*: `counters_are_exact`
(`crates/ns-runtime/tests/debugger.rs`) turns off the assertions of
`a_pause_stops_compiled_recursion` and
`a_stop_at_an_optimized_poll_is_deoptimized` on the JIT's counters under any
`NS_NEXT_STRESS_*`, where only the modes that change when code is compiled or
left (COMPILE_EARLY, EXIT_LOOPS, COMPACT_CODE, OPTIMIZE_EARLY, FORCE_DEOPTS,
DISCARD_OPTIMIZED) make them inexact.

### Where

- `crates/ns-runtime/tests/debugger.rs`
