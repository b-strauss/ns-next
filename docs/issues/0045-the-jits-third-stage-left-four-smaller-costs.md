---
title: "The JIT's third stage left four smaller costs"
kind: performance
areas: [jit, interpreter, memory]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What is slow or unexplained

*Smaller costs*:

- `describe_activations` runs on every unhandled error for a test hook.
- `emit_group` uses `multiply_checked` as a plain multiply, four
  instructions on AArch64.
- The BSD stack-bounds path is built by no gate.
- The global mirror reserves 64 MiB of address space for 2^20 rows where
  1,024 is the default.

### Where

`describe_activations`; `emit_group`, `multiply_checked`; `crates/ns-memory/src/native_stack.rs` (the BSD path); the global mirror's reservation.
