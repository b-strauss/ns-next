---
title: "A line step fetches the whole stack at every repetition"
kind: performance
areas: [debugger]
priority: P3
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What is slow or unexplained

*A line step fetches the whole stack at every repetition*: a `next` or `stepIn`
by line sends the VM's step again while its stop stays on the line in the same
frame, and to tell the frame it asks for the stop's whole stack trace each time
(`debug/stepping.rs`), up to 100,000 activations deep, where it needs only the
depth and the top frame; a VM query answering the depth alone would make a line
step in deep recursion cheap ([debugger.md](../design/debugger.md), decision 4).

### Where

- [debugger.md](../design/debugger.md)
- `debug/stepping.rs`
