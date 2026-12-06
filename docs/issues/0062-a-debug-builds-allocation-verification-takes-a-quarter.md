---
title: "A debug build's allocation verification takes a quarter to a third of its optimizing compiles"
kind: performance
areas: [jit, tooling]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
---

### What is slow or unexplained

*Compile time*: a debug build's verification of every allocation takes a
quarter to a third of its optimizing compiles; DeltaBlue's 97 copies
take 29 ms in a release build.

### Where

The allocation's verifier (`crates/ns-runtime/src/jit/optimizing/allocate.rs`).
