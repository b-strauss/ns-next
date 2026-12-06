---
title: "A store-forwarding stall in `push_step`'s `FrameKind` write"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-23
origin: "Noted 2026-10-23."
---

### What is slow or unexplained

`FrameKind` is written as a byte and a word into a stack slot that the merged
push code reads back in sixteen bytes.

### Measurement

About 6% of `bench_new.ns`'s samples (2026-10-23).

### Proposal or hypotheses

A restructured entry write would speed every push, not only a factory's; not
attempted.

### Where

`push_step`; [execution.md](../design/execution.md), "What `new` as compiled
code moved".
