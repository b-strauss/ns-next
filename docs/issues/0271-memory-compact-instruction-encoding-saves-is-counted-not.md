---
title: "The memory the compact instruction encoding saves is counted, not measured"
kind: investigation
areas: [interpreter, compiler]
priority: P3
status: open
opened: 2026-10-02
origin: "Noted 2026-10-02."
---

### What is slow or unexplained

The memory the compact instruction encoding saves is counted, not measured.

### Measurement

The forms compared put the eight-byte slots at 189 KB plus small tables against 1.13 MB for the stored enum over the benchmark programs' 23,635 instructions; no working set was measured before and after.

### Where

`bytecode/compact.rs`; [execution.md](../design/execution.md), "What the compact instruction encoding moved".
