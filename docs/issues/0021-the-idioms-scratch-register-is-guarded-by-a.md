---
title: "The idioms' scratch register is guarded by a `debug_assert!` alone"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What to do

The idioms' scratch register (`r11`, `x9` under AAPCS64,
`load_frame_register`) is guarded by a `debug_assert!` alone: a template
that kept a value in it across an idiom would be found only by a debug
build that reaches it.

### Where

`load_frame_register` and the idioms of `crates/ns-runtime/src/jit/macro_assembler.rs`.

### Why

A misuse is found only where a debug build happens to reach it.
