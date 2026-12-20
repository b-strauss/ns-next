---
title: "Editor recovery's work budget is the whole parse's"
kind: bug
areas: [syntax]
priority: P2
status: closed
opened: 2026-10-04
closed: 2026-12-20
resolution: "No work budget decides which members the editor keeps; the pass is linear and placed them first"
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

### Resolution

No work budget a keyword message or a nesting could spend decides
which members the editor keeps. The repair pass is linear in the tokens
(`the_pass_is_linear`), and the parser's skip at a side's level stops at
every member the pass placed. Pinned by
`a_keyword_message_of_eight_thousand_parts_keeps_the_members_after_it`
(`crates/ns-syntax/tests/recovery.rs`): a keyword message of 8,000 parts
holding an error before a method the text leaves open, a statement
between members and a method after it, every member kept, the class
side's too, in both dialects. Branch `feature/newspeaknext-syntax`; the
design is `frontend.md`, "Recovery". `parse` keeps rule 1's speculation
and its budget for the diagnostics after the first; the editor's
members do not depend on them.

### Rationale

Contract A has the pass decide where members are from evidence in the
tokens, which costs a bounded number of steps per token, so a budget
that stops later statements from being looked at has nothing to bound.
A larger budget would only have moved the point at which pathological
input spends it.
