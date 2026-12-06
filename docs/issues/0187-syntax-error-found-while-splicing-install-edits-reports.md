---
title: "A syntax error found while splicing an install's edits reports a line of a text no builder shows"
kind: bug
areas: [library, interpreter]
priority: P2
status: open
opened: 2026-10-19
origin: "2026-10-19."
---

### What happens

**A syntax error found while splicing an install's edits** (2026-10-19) reports
a line of the module's composed text: its current text with the install's edits
of that module spliced in, in the builders' order, up to the one refused, which
no builder's `source` shows -- not a line of the module's current text nor of
the operation the program gave (`interpreter/edit.rs`, `prepare_edit`,
`prepare_module`). Whether the diagnostic should name the operation, or a line
of the text it was given, is undesigned.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "A
MirrorBuilder and an atomic install".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "A
  MirrorBuilder and an atomic install"
- `interpreter/edit.rs`
