---
title: "No `runIde` check covers the core library as the IDE draws it"
kind: missing-test
areas: [plugin]
priority: P3
status: open
opened: 2026-11-15
origin: "Noted 2026-11-15, with the header stops and the library."
---

### What to do

- [ ] A `runIde` check of the "Newspeak Core Library" node under External
  Libraries -- its name, its three modules and `platform/` directly under it.
- [ ] A check that the library's editors are read-only.
- [ ] A line breakpoint in a `LightVirtualFile`, the module a source shown by
  reference opens when no library file has its text.

A check under `runIde` recorded in
[editor-support.md](../design/editor-support.md) beside the earlier ones would
close the first two.

### Where

`editors/jetbrains/src/main/kotlin/.../library/`;
[editor-support.md](../design/editor-support.md).

### Why

The tests check the provider, the file index, the project view's nodes and the
files' writability on disk, not what the IDE draws.
