---
title: "`pointer_ranges`' test has no short block and no `IndexablePointers` case"
kind: missing-test
areas: [memory]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `533922ea` (2026-10-03, \"docs: the final review's open items\")."
---

### What to do

Add to `pointer_ranges`' test a block shorter than its format expects (the clamp) and an `IndexablePointers` case.

### Where

`crates/ns-runtime/src/heap/object.rs`, `pointer_ranges`; `r[vm.heap.format-decides-pointer-words]`.

### Why

The format's pointer words are an invariant `CLAUDE.md` lists.
