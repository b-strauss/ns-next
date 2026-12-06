---
title: "Four frame accessors debug-assert only that the frame is not married"
kind: code-quality
areas: [memory]
priority: P3
status: open
opened: 2026-10-24
origin: "Noted 2026-10-24, road step 7b."
---

### What to do

Assert that the frame has returned (`!frame_is_running`), which would say what they mean.

### Where

`crates/ns-runtime/src/heap.rs`: `Heap::frame_set_program_counter`, `frame_register_shape`, `frame_record`, `frame_set_uncontinuable`.

### Why

These format- and test-level frame accessors debug-assert only that the frame is not married (`frame_activation` is none), which a suspended frame passes; their callers are the encoder, which debug-asserts separately that no frame it writes is suspended, and tests.
