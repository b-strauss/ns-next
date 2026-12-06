---
title: "Superseded bodies stay patched until a breakpoint set is sent again"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-13
origin: "The reviews of the debugger's stage 3, 2026-11-13 (\"none of them a wrong outcome\")."
---

### What happens

*Superseded bodies stay patched, until the set is sent again*: the old bodies an
install replaced keep a line breakpoint's patches, and their code ids are named
at every full collection, until the breakpoint is removed -- and a
`SetBreakpoints` re-sending the module's set, which an IDE sends at every change
of it, removes them from the old bodies and resolves the set against the current
ones only, so a frame still running an old body runs past it;
`MethodBreakpointEntry::bodies` likewise only grows across installs, every body
a method breakpoint was set on kept. A program that installs in a loop under a
breakpoint grows both ([debugger.md](../design/debugger.md), "A breakpoint names
a source position", "Method breakpoints").

### Where

- [debugger.md](../design/debugger.md), "A breakpoint names a source position",
  "Method breakpoints"
- `MethodBreakpointEntry::bodies`
