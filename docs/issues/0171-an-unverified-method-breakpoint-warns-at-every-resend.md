---
title: "An unverified method breakpoint warns at every resend"
kind: bug
areas: [plugin]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*An unverified method breakpoint warns at every resend*: the plugin reports a
method breakpoint the agent cannot set as a warning each time it sends the
method breakpoints, which the platform does at every change of any of them,
since it shows no verified state for a method breakpoint
([debugger.md](../design/debugger.md), "The JetBrains plugin").

### Where

- [debugger.md](../design/debugger.md), "The JetBrains plugin"
