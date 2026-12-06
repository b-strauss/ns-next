---
title: "`document_symbols.rs`'s `effective` answers an `Option` that is always `Some`"
kind: code-quality
areas: [analyzer]
priority: P3
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What to do

- [ ] `effective` answers an `Option` that is always `Some`, so `detail`'s
  `(None, true)` arm is unreachable.
- [ ] `SymbolCategory` has no doc comment of its own.

### Where

`crates/ns-analyzer/src/document_symbols.rs`.

### Why

Dead code and a missing doc comment.
