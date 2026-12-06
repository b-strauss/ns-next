---
title: "A long tail on a hugged block's `]` line can pass 100 columns in the formatter"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-12
origin: "Noted 2026-10-12."
---

### What happens

A `Choice` is decided by the first line of each alternative, so of the hugged form only the line up to the first `[` is measured; what follows the last `]` is measured again only when it is a group of its own, and a long run of plain links there -- `(a foo: [ … ]) bar baz qux …`, `] on: Error do: handler` -- stays on the line.

### What should happen

No line past 100 columns where a break would shorten it.

### Where

`crates/ns-syntax/src/printer/document.rs`, `layout`; [formatting.md](../design/formatting.md), "Measuring again after a line break".
