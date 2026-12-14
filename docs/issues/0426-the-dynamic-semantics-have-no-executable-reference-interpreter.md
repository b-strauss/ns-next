---
title: "The dynamic semantics have no executable reference interpreter"
kind: enhancement
areas: [interpreter, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's fourth layer, left open when the issue closed with its first layer, the grammar, on the branch feature/lean-grammar on 2026-12-14; filed at the user's word"
related: [417, 425, 428]
---

### Motivation

What a program does is checked by examples: the goldens under both
lowerings, the corpus, the replay and the stress modes, with the
interpreter and the reference lowering as each other's oracle. Both are
ns-next's own code, so a reading of the specification they share is
checked by nothing. The book states the run-time semantics in prose
(`docs/spec/language/semantics.md` and the run-time semantics' abstract
operations).
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)
proposed it as the fourth layer, on the static semantics
([issue 425](0425-the-static-semantics-are-checked-by-no-formal-model.md)).

### Proposal

An executable reference interpreter in Lean taken from the
specification, over the formal model's abstract syntax and the static
semantics' resolution, run on the goldens as a third oracle beside the
interpreter and the reference lowering, as WebAssembly's mechanisations
are run beside its prose specification. Its design questions are
decided with the user before a plan.

### Prior art

- WebAssembly: a prose specification mechanised in Isabelle and Coq
  (WasmCert), the mechanisation finding gaps in the prose.
- JSCert, KJS, λJS and λπ: mechanized semantics of dynamically typed
  languages.

### Where

- [docs/spec/language/semantics.md](../spec/language/semantics.md), the
  run-time semantics under `docs/spec/`
- `goldens/`, `crates/ns-runtime`'s interpreter and
  `compiler/reference.rs`
- `formal-model/`, [formal-model.md](../design/formal-model.md)
