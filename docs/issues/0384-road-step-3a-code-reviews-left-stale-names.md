---
title: "Road step 3a's code reviews left stale names and comments"
kind: code-quality
areas: [memory, image, interpreter]
priority: P3
status: open
opened: 2026-10-03
origin: "Noted 2026-10-03, road step 3a's code reviews."
---

### What to do

- [ ] Test names that outlived what they name
  (`class_data_is_reachable_through_object_data` in `types.rs`,
  `an_identity_hash_at_the_ceiling_is_refused_rather_than_overflowing_the_counter`
  in `tests/image.rs`).
- [ ] Stale comments in `image/decode.rs` (`describe` at the refusal's
  recompute; the eight-words-a-byte check, which no well-formed record
  approaches, to be called a backstop) and `interpreter/instantiate.rs` ("only
  the cold error path clones it").
- [ ] `closure_activation` reading the closure twice on the hottest closure
  path.
- [ ] `pointer_ranges` clamping silently to a block shorter than its format
  expects, where a `debug_assert!` would be louder.

### Where

As listed.

### Why

Review leftovers, none affecting an outcome.
