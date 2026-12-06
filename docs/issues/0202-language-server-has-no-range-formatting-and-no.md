---
title: "The language server has no range formatting and no formatting on type"
kind: enhancement
areas: [analyzer, syntax]
priority: P3
status: open
opened: 2026-12-06
origin: "From `editor-support.md`, \"Planned later\"."
---

### Motivation

**Range formatting (`textDocument/rangeFormatting`) and formatting on type** (`textDocument/onTypeFormatting`). The server formats a whole open document only; the printer lays out a module from its tree and refuses a source that does not parse, which a line being typed usually is ([editor-support.md](../design/editor-support.md), "Planned later"; [formatting.md](../design/formatting.md), "What is deliberately not done").

### Where

- [editor-support.md](../design/editor-support.md), "Planned later"
- [formatting.md](../design/formatting.md), "What is deliberately not done"
- `textDocument/rangeFormatting`
- `textDocument/onTypeFormatting`
