---
title: "The language server has no range formatting and no formatting on type"
kind: enhancement
areas: [analyzer, syntax]
priority: P3
status: open
opened: 2026-10-12
origin: "From `editor-support.md`, \"Planned later\". In `docs/OPEN-WORK.md` at the latest since `ceeeec91` (2026-10-12)."
---

### Motivation

**Range formatting (`textDocument/rangeFormatting`) and formatting on type**
(`textDocument/onTypeFormatting`). The server formats a whole open document
only; the printer lays out a module from its tree and refuses a source that does
not parse, which a line being typed usually is
([editor-support.md](../design/editor-support.md), "What comes later";
[formatting.md](../design/formatting.md), "What is deliberately not done").

### Proposal

**Range formatting and formatting on type.** `textDocument/rangeFormatting` and
`textDocument/onTypeFormatting`, for the selection or the line just typed. The
printer lays out a whole module from its tree, so a range needs the enclosing
members printed and only their edit answered, and a half-typed line does not
parse at all, which the printer refuses
([formatting.md](../design/formatting.md), "What is deliberately not done").

### Where

- [editor-support.md](../design/editor-support.md), "What comes later"
- [formatting.md](../design/formatting.md), "What is deliberately not done"
- `textDocument/rangeFormatting`
- `textDocument/onTypeFormatting`
