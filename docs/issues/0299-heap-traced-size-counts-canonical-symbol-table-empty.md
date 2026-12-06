---
title: "`Heap::traced_size` counts the canonical symbol table's empty slots"
kind: code-quality
areas: [memory]
priority: P3
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

`Heap::traced_size` counts the canonical symbol table's empty slots, which never
shrink; worth revisiting once many heaps live in one process.

### Where

`crates/ns-runtime/src/heap.rs`, `Heap::traced_size`.
