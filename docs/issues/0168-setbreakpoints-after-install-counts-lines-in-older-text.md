---
title: "A `setBreakpoints` after an install counts lines in the older text"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*A `setBreakpoints` after an install counts lines in the older text*: the agent knows a module's text as a stop last read it, so a `setBreakpoints` sent after an install but before the next stop turns its lines into offsets of the older text, which the VM then resolves in the current one; the breakpoint can land a line off until the client sends the set again ([debugger.md](../design/debugger.md), "Launching, the start and the end").

### Where

- [debugger.md](../design/debugger.md), "Launching, the start and the end"
