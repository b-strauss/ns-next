---
title: "`disasm` of an artifact reaches module 0 only"
kind: bug
areas: [analyzer, image]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `7c98d956` (2026-09-30, \"docs: one artifact packaged before main:args:, and projects with a manifest\")."
---

### What happens

`--class` is rooted at the application's root class, so a project's other modules, the manifest's included, have no path; `inspect --full` disassembles every body.

### What should happen

A module selector, by name or index, would close it.

### Where

`crates/ns-analyzer/src/commands/disasm.rs`; [image-format.md](../design/image-format.md), "Reading an artifact".
