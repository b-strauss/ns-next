---
title: "The table of shipped modules is still the host's, and user modules have no file-system fallback"
kind: enhancement
areas: [library, interpreter]
priority: P2
status: open
opened: 2026-09-21
origin: "From `core-library.md`, \"Planned: the module namespace on the mirror\"; the design decided with the user on 2026-09-21."
---

### Motivation

**The module namespace on the mirror.** `moduleInstanceNamed:`, and the build of
a shipped module on its first demand, are built; the table of shipped modules is
still the host's, a table entry has no "shipped" flag, and the file-system
fallback for user modules does not exist — all three come with the first user
module. Static module linking through it is decided, not built.
[core-library.md](../design/core-library.md), "Partial: the module namespace on
the mirror".

### Proposal

**The module namespace on the mirror.** For the modules there are, the namespace
belongs on the mirror (decided with the user on 2026-09-21): a primitive that
looks a module up in a table the CLI filled in advance, rather than a namespace
builtin of its own or an invented factory convention. Nothing would touch the
file system at run time, which is what linking statically means here. Later the
same primitive falls back to the file system on a miss, so dynamic loading
extends one primitive and changes neither `Kernel.ns` nor anything else on the
Newspeak side. Its first half is built: `moduleInstanceNamed:` ("The platform
and collections as core-library modules" below) looks a name up among the module
instances recorded from the table the binary carries, and
`shippedModuleClassNamed:` builds an entry's root class on its first demand. The
table itself is still the host's rather than the mirror's, and the fallback to
the file system comes with user modules.

### Where

- [core-library.md](../design/core-library.md), "Partial: the module namespace
  on the mirror"
