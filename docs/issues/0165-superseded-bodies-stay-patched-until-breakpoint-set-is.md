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

The stress mode `PATCH_STATEMENTS` grows them too: its patches
(`PatchKind::Stress`) are no set a client sends again, so nothing ever takes
them from the bodies an install replaced. Counted in a generated
program that installs an edit of its own class in each round, interpreted, with
a full collection after each:

| Rounds | Live bodies | Superseded versions | Cache sites | One collection |
|---|---|---|---|---|
| 1 | 202 | 18 | 2,303 | 0.17 ms |
| 2 | 330 | 39 | 3,907 | 0.33 ms |
| 4 | 586 | 81 | 7,115 | 1.05 ms |
| 8 | 1,098 | 165 | 13,531 | 1.38 ms |

Each round leaves 128 bodies, 21 versions and about 1,600 cache sites more, so
that rounds with a collection each cost together the square of their number.
Without the mode every table is level from the second round on.

### Where

- [debugger.md](../design/debugger.md), "A breakpoint names a source position",
  "Method breakpoints"
- `MethodBreakpointEntry::bodies`
- `patch_running_for_stress` and `Breakpoints::patches`
  (`crates/ns-runtime/src/debugger/breakpoints.rs`)
