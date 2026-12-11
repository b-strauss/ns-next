---
title: "The language server has no go to definition and no find usages"
kind: enhancement
areas: [analyzer]
priority: P2
status: open
opened: 2026-09-28
origin: "From `editor-support.md`, \"Planned later\". In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
related: [208]
---

### Motivation

**Navigation** — go to definition, find usages — `definition` and `references`
in the server, on the fault-tolerant parse that exists
([frontend.md](../design/frontend.md), "Recovery").

### Proposal

**Navigation.** Go to definition and find usages need an AST for a file that
does not parse, while it is typed; the fault-tolerant parse exists
([frontend.md](../design/frontend.md), "Recovery"). What remains is `definition`
and `references` in the server.

### Where

- [frontend.md](../design/frontend.md), "Recovery"
