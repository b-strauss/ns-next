---
title: "An exception stop bypasses the platform's breakpoint handling"
kind: bug
areas: [plugin]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*An exception stop bypasses the platform's breakpoint handling*: a stop at an
exception is shown through `positionReached`, since its `hitBreakpointIds` name
no line or method breakpoint, so what the platform does at a breakpoint hit --
removing a temporary exception breakpoint, its suspend policy, its log -- does
not apply to it ([debugger.md](../design/debugger.md), "The JetBrains plugin").

### Where

- [debugger.md](../design/debugger.md), "The JetBrains plugin"
