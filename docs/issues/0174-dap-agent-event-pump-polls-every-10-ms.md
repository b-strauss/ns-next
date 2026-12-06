---
title: "The DAP agent's event pump polls every 10 ms"
kind: performance
areas: [debugger]
priority: P3
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What is slow or unexplained

*The agent's event pump polls*: the pump waits for the VM's next event 10 ms at
a time, so that it notices a detach or the drain at the program's end
(`debug/mod.rs`, `PUMP_SLICE`), and wakes a hundred times a second for the whole
run; a wake-up the agent sends with its request would let it sleep. Only a
debugged process pays it ([debugger.md](../design/debugger.md), "Launching, the
start and the end").

### Where

- [debugger.md](../design/debugger.md), "Launching, the start and the end"
- `debug/mod.rs`
