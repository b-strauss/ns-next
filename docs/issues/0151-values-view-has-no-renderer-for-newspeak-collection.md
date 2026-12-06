---
title: "The values view has no renderer for a Newspeak collection"
kind: enhancement
areas: [debugger, plugin]
priority: P3
status: open
opened: 2026-11-17
origin: "The debugger's roadmap in `docs/OPEN-WORK.md`. What the values view still lacks, as the debugger item lists it."
---

### Motivation

What the values view still lacks: a Newspeak collection's renderer -- `List`,
`Map` and `Set` show their slots, where a renderer would run `size`, `do:` and
`printString` as an evaluation under a limit of time and sends
([debugger.md](../design/debugger.md), "Values the IDE holds").

### Where

- [debugger.md](../design/debugger.md), "Values the IDE holds"
