---
title: "The table of shipped modules is still the host's, and user modules have no file-system fallback"
kind: enhancement
areas: [library, interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "From `core-library.md`, \"Planned: the module namespace on the mirror\"."
---

### Motivation

**The module namespace on the mirror.** `moduleInstanceNamed:`, and the build of a shipped module on its first demand, are built; the table of shipped modules is still the host's, a table entry has no "shipped" flag, and the file-system fallback for user modules does not exist — all three come with the first user module. Static module linking through it is decided, not built. [core-library.md](../design/core-library.md), "Planned: the module namespace on the mirror".

### Where

- [core-library.md](../design/core-library.md), "Planned: the module namespace on the mirror"
