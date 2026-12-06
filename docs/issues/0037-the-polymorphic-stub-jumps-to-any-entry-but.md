---
title: "The polymorphic stub jumps to any entry but its own on a `VACANT_GUARD` cell"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
related: [36]
---

### What to do

*The polymorphic stub jumps to any entry but its own* on a `VACANT_GUARD` cell;
only the megamorphic stub's can be there today.

### Where

The polymorphic stub (`crates/ns-runtime/src/jit/targets.rs`), `VACANT_GUARD`.

### Why

The stub relies on what can stand in such a cell today without stating it.
