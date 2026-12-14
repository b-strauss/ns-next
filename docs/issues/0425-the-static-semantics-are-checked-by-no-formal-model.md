---
title: "The static semantics are checked by no formal model"
kind: enhancement
areas: [compiler, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's third layer, left open when the issue closed with its first layer, the grammar, on the branch feature/lean-grammar on 2026-12-14; filed at the user's word"
related: [417, 426]
---

### Motivation

Name resolution, `outer` and `self`, access control and the meaning of
mixin clauses and slot declarations are stated in the specification
book's prose (`docs/spec/language/semantics.md`) and checked only by
examples -- the goldens, the corpus and the resolver's tests -- so an
ambiguity in them, or a gap against Bracha's specification, is found
only when a program meets it. The grammar beneath them is modelled and
proved in Lean ([formal-model.md](../design/formal-model.md)), and its
abstract syntax is what this layer reads.
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)
proposed it as the third layer, each on the one before, in the
direction decided with the user on 2026-12-08: verification-guided
development, the model proved and the Rust code held to it by
differential tests, no Rust translated to Lean.

### Proposal

The static semantics as a relation over the model's abstract syntax:
name resolution through the lexical nesting (§5), `outer` and `self`,
access control, mixin clauses and slot declarations, checking whole
programs -- every name resolved, no access refused -- with the
resolver (`crates/ns-runtime`'s `resolver`) tested against it. Each
lemma names the book's rule it proves in a `-- spec:` line, and the
layer is built and checked by `cargo xtask gates lean`. Its design
questions are decided with the user before a plan.

### Prior art

- AWS Cedar: its validation modelled and proved in Lean, the Rust
  implementation bound to it by differential random testing ("How We
  Built Cedar: A Verification-Guided Approach", 2024).
- JSCert, KJS, λJS and λπ: mechanized semantics of dynamically typed
  languages.

### Where

- [docs/spec/language/semantics.md](../spec/language/semantics.md)
- `crates/ns-runtime`'s resolver
- `formal-model/`, [formal-model.md](../design/formal-model.md)
