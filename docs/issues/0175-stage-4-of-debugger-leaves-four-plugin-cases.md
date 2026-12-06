---
title: "Stage 4 of the debugger leaves four plugin cases untested"
kind: missing-test
areas: [plugin, debugger]
priority: P3
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What to do

*Tests*: the real `newspeak/breakableLines` round trip through the platform's
LSP client (the breakpoint types' test replaces the fetcher), a breakpoint in a
shipped module's read-only file, the turning off and on that carries an edited
pass count or exception box to a running session, and a `pause` during a line
step's first repetition have none
([editor-support.md](../design/editor-support.md), "Known gaps", "Plugin testing
and gates").

### Where

- [editor-support.md](../design/editor-support.md), "Known gaps", "Plugin
  testing and gates"
- `newspeak/breakableLines`
