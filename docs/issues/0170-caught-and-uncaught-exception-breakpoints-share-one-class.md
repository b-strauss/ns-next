---
title: "Caught and uncaught exception breakpoints share one class list"
kind: bug
areas: [debugger, plugin]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*One class list for both exception filters*: the VM keeps one list of classes
(`Command::SetExceptionBreakpoints`), so a class condition given for caught
exceptions restricts uncaught ones too, and the plugin's class breakpoints share
it; two lists would give each filter its own
([debugger.md](../design/debugger.md), "Exceptions", "The JetBrains plugin").

### Where

- [debugger.md](../design/debugger.md), "Exceptions", "The JetBrains plugin"
- `Command::SetExceptionBreakpoints`
