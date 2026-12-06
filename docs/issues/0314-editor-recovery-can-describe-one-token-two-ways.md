---
title: "Editor recovery can describe one token two ways at one span"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

One token can be described two ways at one span: "found the start of the next
member" by a diagnostic under a re-parse's bound and "found Bar" (the token's
kind) by another.

### What should happen

One description per token.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
