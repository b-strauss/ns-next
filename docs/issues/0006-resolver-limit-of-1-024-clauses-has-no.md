---
title: "The resolver's limit of 1,024 `<:` clauses has no rule in the language chapters"
kind: specification
areas: [compiler]
priority: P2
status: open
opened: 2026-11-26
origin: "Noted 2026-11-26, with the image format."
---

### What to do

**The resolver's limit of 1,024 `<:` clauses has no rule in the language chapters** (2026-11-26, with the image format). The resolver refuses a declaration of more (`resolver/classes.rs`'s `clause_count_error`; [compiler.md](../design/compiler.md), "Limits"), and the image chapter's `image.limit.clauses` explains its own limit as "the most a resolved declaration has", but no rule of `docs/spec/language/` states it.

### Where

- [compiler.md](../design/compiler.md), "Limits"
- `resolver/classes.rs`
- `docs/spec/language/`
