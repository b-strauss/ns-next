---
title: "A frame's compiled bit outlives the stop in machine code its documentation names"
kind: code-quality
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

*The compiled bit outlives its meaning*: a frame resumed in machine code
that exits at its own instruction, or a switch that returns for a
requested safepoint, keeps the bit, so the frame re-enters machine code
at its next send's return; valid, since a baseline frame is the
interpreter's at every boundary, but `FrameFlags::compiled`'s
documentation says "stopped in machine code" (`heap/frames.rs`).

### Where

`FrameFlags::compiled` (`crates/ns-runtime/src/heap/frames.rs`).

### Why

The flag's documentation says less than the states it is set in.
