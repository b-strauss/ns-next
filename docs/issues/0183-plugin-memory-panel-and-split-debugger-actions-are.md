---
title: "The plugin's memory panel and split-debugger actions are tested by hand only"
kind: missing-test
areas: [plugin]
priority: P3
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What to do

*The plugin*: the memory view's panel is tested through its model only; and
Force Return, Step Into Shipped, Mark Object…, Smart Step Into, Reset Frame and
the memory panel under the split debugger were checked by hand on 2026-11-17
(IntelliJ 2026.2, `xdebugger.toolwindow.split` on) but by no test, the plugin's
tests running the monolithic one ([debugger.md](../design/debugger.md), "The
JetBrains plugin").

### Where

- [debugger.md](../design/debugger.md), "The JetBrains plugin"
