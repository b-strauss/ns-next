---
title: "A frame that cannot switch delays the other frames of its body"
kind: investigation
areas: [jit]
priority: P3
status: open
opened: 2026-11-03
origin: "Noted 2026-11-03."
---

### What is slow or unexplained

A body's count of back jumps is the body's, so a frame that cannot switch delays another frame of the same body by up to 39 jumps.

### Measurement

Unmeasured.

### Where

`jit::back_edge_ready`; [execution.md](../design/execution.md), "When a body is compiled".
