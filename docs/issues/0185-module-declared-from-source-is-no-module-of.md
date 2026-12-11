---
title: "A module declared from source is no module of the tools, and no Newspeak code makes its class object"
kind: bug
areas: [debugger, devtool, library]
priority: P2
status: open
opened: 2026-11-27
origin: "2026-11-27, the complete install (hot swap's batch A); both parts are batch C's, developing an application in an empty world."
related: [1, 2]
---

### What happens

**A module declared from source is no module of the tools, and no Newspeak code
makes its class object** (2026-11-27). An install of `ClassDeclarationBuilder
fromSource:` registers the module in the heap, but the lists the tools name
modules by -- `ns-cli`'s `known_modules` (`program.rs`), the trace filter's
`KnownModule::resolve` and the DAP agent's sources -- are built before the run
and never learn it, so a breakpoint, a trace filter or a frame's source cannot
name it by its id; and the builder answers its declaration mirror, from which no
program can make the module's class object, since the manifest a running
application holds does not answer it either. Both are batch C's, developing an
application in an empty world.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install", decision 7.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install"
- `program.rs`
- `KnownModule::resolve`
