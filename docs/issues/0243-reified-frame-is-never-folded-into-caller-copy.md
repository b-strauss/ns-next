---
title: "A reified frame is never folded into a caller's copy"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-12-05
origin: "Noted 2026-12-05."
---

### What is slow or unexplained

A reified frame switches into its own copy's optimized twin, but a caller's copy that inlined its body cannot take it: optimized code keeps no reified word for an inlined scope, so the search stops at the first reified frame (`frame-reified`). A callee that makes a block in its loop under a caller's copy therefore runs its own copy's twin, or its baseline twin where it has no copy, rather than the caller's inlined code.

### Measurement

Unmeasured.

### Where

[execution.md](../design/execution.md), "On-stack replacement into optimized code", "A reified frame enters the copy's twin".
