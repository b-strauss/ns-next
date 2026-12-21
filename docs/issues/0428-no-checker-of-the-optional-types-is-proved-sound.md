---
title: "No checker of the optional types is proved sound"
kind: enhancement
areas: [compiler, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's sixth layer, left open when the issue closed with its first layer, the grammar, on the branch feature/lean-grammar on 2026-12-14; filed at the user's word"
related: [417, 426, 431]
---

### Motivation

Newspeak's types are optional: the grammar reads them -- the formal
model's abstract syntax holds them by the canonical type grammar
([formal-model.md](../design/formal-model.md)) -- and nothing checks
them, so a program can fail with `doesNotUnderstand:` where its own
annotations say it cannot.
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)
proposed, as its sixth and last layer, a checker proved sound against
the dynamic semantics, and beside it properties of single programs
through a program logic, both on the layers before them.

### Proposal

A checker of Newspeak's optional types proved sound against the
dynamic semantics' reference interpreter ([issue
426](0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md)):
a program it accepts gets no `doesNotUnderstand:`. And on the same
semantics, properties of single programs proved through a program
logic. Both wait for the layers before them, and their design
questions are decided with the user before a plan.

### Prior art

- Bracha's pluggable types and Strongtalk's optional type system.

### Where

- `docs/spec/language/grammar.md`, the types (`r[syntax.type]`)
- `crates/ns-syntax/src/parser/types.rs`
- `formal-model/`, [formal-model.md](../design/formal-model.md)
