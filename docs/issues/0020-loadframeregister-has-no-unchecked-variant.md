---
title: "`load_frame_register` has no unchecked variant"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-10-29
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What to do

Every frame register a template loads is checked against the
dead-register poison in a debug build, as the interpreter checks a read;
a send's argument placement reads only registers the interpreter reads,
so stage 3 needed none, but a copy the interpreter does not treat as a
read would. Add an unchecked variant of `load_frame_register` when such
a copy comes.

### Where

`load_frame_register` (`crates/ns-runtime/src/jit/macro_assembler.rs`).

### Why

A copy the interpreter does not treat as a read would trip the
dead-register check in a debug build without a defect.
