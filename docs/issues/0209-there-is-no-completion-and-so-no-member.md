---
title: "There is no completion, and so no member summary in it"
kind: enhancement
areas: [analyzer]
priority: P3
status: open
opened: 2026-11-01
origin: "From `editor-support.md`, \"Doc comments\". In `docs/OPEN-WORK.md` at the latest since `b01bccd3` (2026-11-01)."
---

### Motivation

**Completion showing a member's summary.** The summary of a doc comment
(`{@summary …}`, else its first sentence) is shown by the structure view's hover
only; there is no completion yet, and when there is, its items should carry the
summary as Java's carry the first sentence
([editor-support.md](../design/editor-support.md), "Doc comments").

### Where

- [editor-support.md](../design/editor-support.md), "Doc comments"
