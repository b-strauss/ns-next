---
title: "Editor recovery gives two diagnostics for the one missing `=` of `class Module () (`"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

`class Module () (` gives two diagnostics for its one missing `=` -- a missing
message selector, then the missing `=`.

### What should happen

One diagnostic, the missing `=`.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
