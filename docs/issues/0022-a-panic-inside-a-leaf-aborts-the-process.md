---
title: "A panic inside a leaf aborts the process, so a debug build's dead-register read there ends the whole test run"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What to do

**A panic inside a leaf aborts the process**, by design, since nothing unwinds
through machine code; a debug build's dead-register read inside a leaf therefore
ends the whole test run rather than failing one test. A leaf that is to report
such a defect returns it as a value, as a template's read does
(`ExitKind::DeadRegister`).

### Where

The leaves (`crates/ns-runtime/src/jit/leaves.rs`); `ExitKind::DeadRegister`.

### Why

One defect found inside a leaf hides the outcome of every other test of the run.
