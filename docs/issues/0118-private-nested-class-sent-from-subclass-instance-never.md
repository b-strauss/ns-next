---
title: "A private nested class sent from a subclass instance never takes the cached field"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What is slow or unexplained

**A private nested class sent from a subclass instance never takes the cached field** (noted 2026-10-22). A private site's entry is guarded by N's application, and its hidden-slot index is that application's, so a hit reads the field only for a receiver of exactly that application (`inline_cache.rs`'s `materialize`); a receiver of a subclass takes the accessor's own path, two hash lookups, as before the field was cached. Recording the receiver's guard as well would take the entry past `Target`'s pinned 16 bytes. Measure a program that does this before acting. [object-model.md](../design/object-model.md), "The nested-class accessor"; [dispatch.md](../design/dispatch.md), "An entry".

Checked 2026-12-06: the behaviour stands -- on a private site `materialize` gives the cached field only to a receiver whose dispatch id is the key's guard, N's application, and any other takes the accessor's lookup (`NO_CACHED_FIELD`). The reason the item gives for not recording the receiver's guard no longer holds as written: a nested-class entry already records a guard, `nested_guard`'s, behind the `Rc` of its `NestedClassRecord` together with the mixin, which keeps `Target` at 16 bytes ([dispatch.md](../design/dispatch.md), "An entry"), so a further guard, or a level check such as the slot entries' `Mutator::slot_level_holds`, would go into that record without growing the entry.

### Where

- [object-model.md](../design/object-model.md), "The nested-class accessor"
- [dispatch.md](../design/dispatch.md), "An entry"
- `inline_cache.rs`
- `Mutator::slot_level_holds`
