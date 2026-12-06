---
title: "The plugin has no run configuration that debugs an image"
kind: enhancement
areas: [plugin, debugger]
priority: P3
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### Motivation

*The plugin starts no image*: its run configurations run a program or a project from source, so `ns-next load --debug-connect`, which the agent serves, has no run configuration of the plugin's; an image is debugged only by a client the user starts ([debugger.md](../design/debugger.md), "Launching, the start and the end"; [editor-support.md](../design/editor-support.md), "Known gaps").

### Where

- [debugger.md](../design/debugger.md), "Launching, the start and the end"
- [editor-support.md](../design/editor-support.md), "Known gaps"
