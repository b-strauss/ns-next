---
title: "A body shared by two interpreters would be compiled again at every switch between their zones"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What is slow or unexplained

**A body shared by two interpreters would ping-pong between their zones.** A
body's `JitSlot` names one zone, and `jit::note_entry` compiles a body whose
slot names another into the running interpreter's, so two interpreters running
one `CompiledCode` in turn would compile it again at every switch, each compile
leaving its old code in the other's zone until that zone is compacted. No body
is run by two interpreters today.

### Proposal or hypotheses

If code comes to be shared, the slot holds code per zone or the stale copy is
reclaimed.

### Where

- `JitSlot`, `jit::note_entry` (`crates/ns-runtime/src/jit/mod.rs`)
- [execution.md](../design/execution.md), "The code zone"
