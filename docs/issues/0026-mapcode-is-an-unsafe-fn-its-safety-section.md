---
title: "`map_code` is an `unsafe fn` its safety section does not need, and two smaller leftovers"
kind: code-quality
areas: [memory, jit]
priority: P3
status: open
opened: 2026-11-04
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What to do

**Small leftovers**: `ns-memory`'s `map_code` is an `unsafe fn` though its
safety section asks nothing of its caller; the leaf shim could be `unsafe extern
"C"`; `crates/ns-assembler/tests/encoding_sources.rs` reads a raw string as an
ordinary one.

### Where

- `map_code` and the leaf shim (`crates/ns-memory/src/code_zone.rs`)
- `crates/ns-assembler/tests/encoding_sources.rs`

### Why

Each says less or other than the code is.
