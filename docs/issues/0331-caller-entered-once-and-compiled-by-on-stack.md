---
title: "A caller entered once and compiled by on-stack replacement can be abandoned for good in practice"
kind: bug
areas: [jit]
priority: P2
status: open
opened: 2026-11-02
origin: "Noted 2026-11-02."
related: [12]
---

### What happens

While a callee it calls in its loop is abandoned, every call is refused, the
caller exits at each and switches back in at its next backward jump, so it
spends its own exit budget and is abandoned too. Its revival waits for its
interpreted entries or for collections, and a caller entered once in a run that
allocates nothing gets neither, so its loop runs interpreted to its end, calling
the revived callee's machine code through the call stub.

### Program that shows it

`crates/ns-runtime/tests/jit.rs`,
`a_rare_exit_without_allocation_does_not_end_a_long_run_interpreted`
(`run:exitEvery:`).

### Where

`jit/mod.rs` (abandonment, revival); [execution.md](../design/execution.md),
"When a body is compiled".
