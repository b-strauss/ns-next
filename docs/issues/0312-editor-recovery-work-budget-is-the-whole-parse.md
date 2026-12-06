---
title: "Editor recovery's work budget is the whole parse's"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

Once input has spent it, no later statement of the file is looked at again
(rule 1), so the members after an unclosed body there stay inside it, and a
recovery skip stops only at a nested class or a lazy slot, so a method after
junk is skipped with it. What spends it is pathological rather than typed: a
keyword message of thousands of parts holding an error (8,000 parts spend it in
5 ms), or half-typed members nested forty deep. Unclosed methods do not: twenty
`)` removed from `KernelTests.ns` spend 17,000 of its 9.8 million.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
