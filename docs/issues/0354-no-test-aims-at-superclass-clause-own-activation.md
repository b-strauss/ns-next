---
title: "No test aims a `^` at a superclass clause's own activation"
kind: missing-test
areas: [image, interpreter]
priority: P3
status: closed
opened: 2026-09-28
closed: 2026-12-20
resolution: "Tested from source on the branch `feature/newspeaknext-syntax`, once NewspeakNext's parenthesized superclass receiver ran (issue 430)."
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
related: [430]
---

### What to do

A test of a `^` aimed at a superclass clause's own activation.

### Where

`crates/ns-runtime/tests/`.

### Why

It needs a crafted image.

### Resolution

A `^` aimed at a superclass clause's own activation is written from
source since NewspeakNext's parenthesized superclass receiver runs (issue
430): the receiver is an expression of the clause's body, so a `return`
in a block of it has the clause's activation as its home, which catches
it (`Mutator::catches_return`), as the lowering already decided
(`compiler/lower.rs`, `return_instruction`). The golden
`goldens/language/class/nesting/parenthesized_receiver_return_ends_the_clause.ns`
pins it under both lowerings: an inlined closure's `return`, a
`NonLocalReturn` the clause's own activation raises and catches; a
closure's `return` that unwinds through the method it was handed to; the
same clause evaluated for five enclosing objects, so that its body and
its block run as machine code and the cut returns from the clause; and a
closure that escaped the receiver and returns after the clause ended,
which meets `cannotReturn`. The value returned is the superclass, and
the name after the parentheses is never sent
(`r[semantics.superclass.parenthesized-receiver]`). The images profile
runs the golden through `build` and `load`, so a decoded clause body
catches the return too. Branch `feature/newspeaknext-syntax`.

### Rationale

The issue asked for a crafted image only because no source could put a
`^` inside a superclass clause: a Newspeak3 clause's receiver is a name
with an optional prefix, which holds no block. NewspeakNext's
parenthesized receiver holds any expression, so a test from source
reaches the same activation by the same compiled code a crafted image
would hold, and checks it under both lowerings, the JIT and the image
round trip, which a crafted image would not.
