---
title: "`==` on immediates in a hot loop pays two dispatches"
kind: investigation
areas: [interpreter, library]
priority: P3
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`==` on immediates in a hot loop pays two dispatches; no benchmark sends `=` or
`==`.

### Where

[core-library.md](../design/core-library.md).
