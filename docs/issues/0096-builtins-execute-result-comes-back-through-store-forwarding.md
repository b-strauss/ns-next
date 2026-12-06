---
title: "`builtins::execute`'s result comes back through a store-forwarding stall"
kind: performance
areas: [interpreter]
priority: P2
status: open
opened: 2026-10-25
origin: "2026-10-25."
---

### What is slow or unexplained

**`builtins::execute`'s result comes back through a store-forwarding stall**
(2026-10-25). Its `Option<Result<Step, Signal>>` is returned through a
sixteen-byte stack slot the callee writes as a qword and a byte, which the
caller copies out with one sixteen-byte load: a load the store buffer cannot
forward.

### Measurement

On `master` already, 24% of Mandelbrot's samples sit on that copy.

### Proposal or hypotheses

A smaller result, or the value written straight to the destination register,
would remove it; the first stage of road step 7a′ removed the same stall on the
way in, for the argument window. [execution.md](../design/execution.md), "What
contiguous arguments moved", "No re-entry from Rust".

### Where

- [execution.md](../design/execution.md), "What contiguous arguments moved", "No
  re-entry from Rust"
- `builtins::execute`
