---
title: "`load --print-source` of a project prints every module's source with nothing between them"
kind: bug
areas: [image, tooling]
priority: P2
status: open
opened: 2026-09-30
origin: "Undated in the open work, where it stands at the latest since `7c98d956` (2026-09-30, \"docs: one artifact packaged before main:args:, and projects with a manifest\")."
---

### What happens

`load --print-source` of a project prints every module's source with nothing
between them, so a reader cannot tell where one module ends.

### What should happen

A boundary line naming each module's id and path would fix it.

### Where

`crates/ns-cli/src/commands/load.rs`;
[image-format.md](../design/image-format.md), "Reading an artifact".
