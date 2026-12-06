---
title: "A comment on its own line before a chain's receiver or an operand breaks every level around it in the formatter"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-12
origin: "Noted 2026-10-12."
---

### What happens

`^x +` then `(* c *)` then `y` prints `^x`, `+` alone on a continuation line, and the comment and `y` at +8; `^(` then `/// c` then `a foo) bar` puts `^(`, the comment, `a`, `foo)` and `bar` each on a line of its own. The comment's `FreshLine` marks every group around it broken, and `expression` puts the operand at +4 after it, so rule 21's "the level it stands in" is taken literally for each level out to the statement. Idempotent and preserving, but it reads badly.

### What should happen

The comment's break should end at the operand.

### Where

`crates/ns-syntax/src/printer/`; [formatting.md](../design/formatting.md), rule 21.
