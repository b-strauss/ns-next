---
title: "A doc comment cannot link to a declaration"
kind: enhancement
areas: [analyzer, plugin]
priority: P3
status: open
opened: 2026-11-01
origin: "Decided with the user on 2026-11-01: no `[Name]` link until go to definition exists."
related: [203]
---

### Motivation

**Links in doc comments** (decided with the user on 2026-11-01): no `[Name]`
link; a reference stays in backticks until go to definition ([issue
203](0203-language-server-has-no-go-to-definition-and.md)) exists, which a link
needs to resolve a name to a declaration in this or another module.
