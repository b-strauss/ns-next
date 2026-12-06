---
title: "The AST's derived `PartialEq` and `Debug` recurse along a chain of messages"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
related: [277]
---

### What happens

The AST's derived `PartialEq` and `Debug` (`crates/ns-syntax/src/ast.rs`) recurse along a chain of messages, as the compiler does: only `Send`'s `Drop` and `Clone` and `Send::receiver_chain` take a chain link by link. `ns-analyzer`'s `the_editor_parse_agrees_with_parse` compares modules with `==`, and the snapshot tests print them with `{:?}`; both are safe only because no fixture holds such a chain.

### What should happen

Hand-written impls that take the chain link by link would close it.

### Where

`crates/ns-syntax/src/ast.rs`; `crates/ns-analyzer/tests/corpus.rs`; [frontend.md](../design/frontend.md), "Recovery", rule 7.
