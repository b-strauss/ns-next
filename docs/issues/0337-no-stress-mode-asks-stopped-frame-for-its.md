---
title: "No stress mode asks a stopped frame for its code"
kind: missing-test
areas: [devtool, debugger]
priority: P3
status: open
opened: 2026-11-20
origin: "Noted 2026-11-20, with the developer tool's stage 2."
---

### What to do

A reader that asks every stop's frames for their code would hold the reassembly
to the zone under every mode. The check is a debug build's only: a release build
would pair the zone's bytes with the positions of a diverging layout, where an
answer of `None` on a mismatch would hold in release too.

### Where

`jit::frame_code_listing`; `PAUSE_DEBUGGER`'s and `STEP_DEBUGGER`'s readers;
[developer-tool.md](../design/developer-tool.md), "A stopped frame's code";
[debugger.md](../design/debugger.md), "The stress mode `PAUSE_DEBUGGER`".

### Why

`PAUSE_DEBUGGER`'s and `STEP_DEBUGGER`'s readers never issue
`Command::FrameCode`, so `jit::frame_code_listing`'s check that a body assembled
again is the body in the zone -- a debug build's `debug_assert_eq!` over every
byte up to `code_end` -- runs only in the debugger's and the DAP agent's few
tests, never where the stress modes compact the zone, move objects and free
bodies.
