---
title: "A module declared from source is no module of the tools, and no Newspeak code makes its class object"
kind: bug
areas: [debugger, devtool, library]
priority: P2
status: open
opened: 2026-11-27
origin: "2026-11-27, the complete install (hot swap's batch A); both parts are batch C's, developing an application in an empty world."
related: [1, 2, 448]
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

**How long an installed module lives is said nowhere** (added 2026-12-23,
the user's question on branch feature/standing-frames). As built, the world
does not hold a module declared from source: once nothing reaches it -- its
builder, a mirror, a class object, an instance, a running activation -- a
full collection reclaims its ids and frees its identity
(`an_unreferenced_module_from_source_is_reclaimed`,
`interpreter/install.rs`). The rule says only that the commit makes it one
of the world's (`r[runtime.install.module]`), and no design decision names
its lifetime. A program can observe it: whether a second install of the
same id and version is refused depends on whether a collection ran since
the first module was dropped. A variable keeps its object only until its
last read (`r[runtime.memory.variable-lifetime]`), so that a module held by
a variable alone can go before its method returns;
`goldens/library/mirror-builder/a_module_from_source_with_a_taken_identity_is_refused.ns`
reads its first builder once more for that reason.

### What should happen

A breakpoint, a trace filter and a frame's source name the module by its id,
and a program can make its class object.

The module's lifetime is decided with that, and the rule states it. Two
options were named, neither chosen:

- **Until nothing reaches it**, as built. Newspeak has no global namespace,
  and in Bracha's IDE the install does not enter the class anywhere
  either: a step of its own puts it into a namespace
  (`prior-art/newspeak/Browsing.ns:6858-6868`). A discarded attempt of live
  development leaves nothing behind; the second install's outcome depends
  on the collector.
- **Until it is removed explicitly**, held by the world or by the manifest
  that comes to answer it. An install's outcome is then always the same;
  every discarded attempt stays in memory until it is removed.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install"
- `program.rs`
- `KnownModule::resolve`
