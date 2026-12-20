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

The editor no longer shows this. The repair pass places the members,
the parser's local repair inside the placements gives one refusal per
token, and `editor_breach` (`crates/ns-syntax/tests/recovery.rs`) fails
an editor answer that describes a token as "the start of the next
member". `parse` still shows it: `Parser::found` (`parser/mod.rs`)
describes a token that way when a speculative re-parse's bound holds the
span, and another diagnostic describes it by its kind.

### What should happen

One description per token.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
