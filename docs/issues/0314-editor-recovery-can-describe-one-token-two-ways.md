---
title: "Editor recovery can describe one token two ways at one span"
kind: bug
areas: [syntax]
priority: P2
status: closed
opened: 2026-10-04
closed: 2026-12-20
resolution: "The editor's diagnostics are the parser's local repair's, one description per token"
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

### Resolution

The editor's answer no longer carries a diagnostic that describes a
token as "the start of the next member": the repair pass places the
members, and the parser's local repair inside the placements gives one
refusal per token. Pinned by the editor-breach check
(`editor_breach`, `crates/ns-syntax/tests/recovery.rs`), which fails an
editor answer holding such a description, over the typical in-progress
edits and the promise modules' damages. Branch
`feature/newspeaknext-syntax`; the design is `frontend.md`,
"Recovery".

### Rationale

The second description came from the bound the speculative re-parse
set at the next member's start. With the members placed by the pass
there is no such bound to report, so the check against the description
is a property of the editor's answer (decision 16 and promise 2 of
contract A) and not a special case.
