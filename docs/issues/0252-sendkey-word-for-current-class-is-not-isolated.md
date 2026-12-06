---
title: "`SendKey`'s word for `current_class` is not isolated by a measurement"
kind: investigation
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What is slow or unexplained

A `super` send's key carries the running class beside S, so that a nested-class hit on a `super` site keeps its cached field for a receiver of the running class's application (`inline_cache.rs`, `SendKey`, `materialize`); every other send sets it to `None`. A monomorphic hit pays nothing for it, a polymorphic or global hit one store more, and the key is passed by reference because its copies were measured to matter.

### Measurement

Not isolated by a measurement: no micro source sends `super` or reaches a polymorphic or global hit with a `super` key, and "What `new` as compiled code moved" measured the whole batch, not this word.

### Proposal or hypotheses

The alternative that costs no word: a `super` key has no use for `lexical_class`, so it could carry `current_class` there.

### Where

`interpreter/inline_cache.rs`; [dispatch.md](../design/dispatch.md), "A send, step by step"; [execution.md](../design/execution.md), "What `new` as compiled code moved".
