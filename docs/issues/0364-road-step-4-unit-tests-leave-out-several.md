---
title: "Road step 4's unit tests leave out several collector paths"
kind: missing-test
areas: [memory]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted in road step 4's reviews, 2026-10-04."
---

### What to do

- [ ] `Space::new`'s refusal of a reservation too small for the nursery and the
  old space's first commit (`heap/space.rs`, `MemoryError::InvalidRange`).
- [ ] The move's `Shift::apply` across several non-empty regions at once, which
  only the stress runs exercise.
- [ ] That a full collection clears every survivor's age, and that it places the
  past survivor space's survivors before eden's.
- [ ] A stale canonical-symbol entry refused by the scavenge's check
  (`Heap::forward_weak_symbols`).
- [ ] A disagreement of the remembered set and the remembered bits.

### Where

`crates/ns-runtime/src/heap/`; `r[vm.heap.remembered-set-exact]`.

### Why

The remembered set's exactness is an invariant `CLAUDE.md` lists.
