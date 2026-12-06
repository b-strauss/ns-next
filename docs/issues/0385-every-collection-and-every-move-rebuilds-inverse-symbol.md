---
title: "Every collection and every move rebuilds the inverse symbol map through a temporary `Vec`"
kind: performance
areas: [memory]
priority: P3
status: open
opened: 2026-10-03
origin: "Noted 2026-10-03."
---

### What is slow or unexplained

Every collection and every move rebuilds the inverse symbol map (`Heap::symbol_of`) through a temporary `Vec` of the live symbols, drained from the map and re-inserted under their forwarded offsets.

### Proposal or hypotheses

Walking `canonical_symbols` directly would avoid it, but needs a way to make a `Symbol` from its table index, which `Symbol` does not offer.

### Where

`crates/ns-runtime/src/heap.rs`, `Heap::symbol_of`; `heap/symbols.rs`.
