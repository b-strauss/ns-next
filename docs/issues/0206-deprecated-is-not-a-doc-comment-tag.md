---
title: "`@deprecated` is not a doc comment tag"
kind: enhancement
areas: [analyzer, plugin]
priority: P3
status: open
opened: 2026-11-01
origin: "Decided with the user on 2026-11-01: not a tag for now."
---

### Motivation

**`@deprecated`**, not a doc comment tag for now (decided with the user on 2026-11-01); until it is, it is an unknown tag, shown in the description and warned about. Adding it means a section of its own and the grammar in both parsers; striking a deprecated member's uses through, as Java's editor does, would need the uses' declarations across files ([editor-support.md](../design/editor-support.md), "Doc comments").

### Where

- [editor-support.md](../design/editor-support.md), "Doc comments"
