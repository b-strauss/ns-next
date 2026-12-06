---
title: "Strings go through `CodePoints` where the packed words could serve directly"
kind: performance
areas: [memory, library]
priority: P2
status: open
opened: 2026-10-03
origin: "Noted 2026-10-03."
related: [84]
---

### What is slow or unexplained

`Heap::string_concatenation`, the `,` leaf, builds three `CodePoints` -- each
operand unpacked, then the result -- before the result is packed again, and
`Heap::str_value`, which every caller that wants a String's or a Symbol's text
as UTF-8 goes through, unpacks into `CodePoints` before converting.

### Measurement

`,` is on Json's path, which road step 3a's measurement shows 14.0% slower with
separated ranges ([execution.md](../design/execution.md), "What the object
representation moved").

### Proposal or hypotheses

Packing straight from the two `PackedString`s, and UTF-8 straight from one,
would leave out the copies.

### Where

`crates/ns-runtime/src/heap.rs`, `string_concatenation`, `str_value`.

Design record: [core-library.md](../design/core-library.md), the `String`
representation.
