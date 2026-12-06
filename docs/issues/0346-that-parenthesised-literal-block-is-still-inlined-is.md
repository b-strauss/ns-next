---
title: "That a parenthesised literal block is still inlined is pinned only by its golden's output"
kind: missing-test
areas: [compiler]
priority: P3
status: open
opened: 2026-10-12
origin: "Undated in the open work, where it stands at the latest since `935b5c4f` (2026-10-12, \"docs: narrow rule 12's continuation rule and record the formatter's open corners\")."
---

### What to do

A `disasm`-level check that `true ifTrue: ([1])` lowers inline.

### Where

`crates/ns-runtime/src/compiler/`; the golden that prints its answer.

### Why

The printed answer is the same whether the block is inlined or not.
