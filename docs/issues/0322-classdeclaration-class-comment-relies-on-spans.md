---
title: "`ClassDeclaration::class_comment()` relies on spans"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-12
origin: "Noted 2026-10-12."
---

### What happens

It tells a comment after the header's `(` from one after the first initializer expression by comparing their spans, so on a position-erased tree (`Module::without_positions`) or one the runtime builds, whose spans are zero, it can answer the wrong comment or none.

### Where

`crates/ns-syntax/src/ast.rs`, `ClassDeclaration::class_comment`.
