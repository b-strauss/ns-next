---
title: "Editor recovery keeps only the first of more than 128 consecutive unclosed methods"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

Each method's statement parses the method after it speculatively, and that one
the next, so the speculative parses nest one per method of the run and reach
`MAX_DEPTH`. Measured in a file of nothing else (release): a run of up to 128
keeps every method, one diagnostic each, in at most 7 ms; from 129 on only the
first survives, the rest inside its body, in 8 ms at 200 and 60 ms at 1,000.
Nothing is invented.

### What should happen

Every method of the run kept, one diagnostic each.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
