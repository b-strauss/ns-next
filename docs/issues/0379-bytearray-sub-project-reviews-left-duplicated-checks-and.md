---
title: "The `ByteArray` sub-project's reviews left duplicated checks and loose conversions"
kind: code-quality
areas: [memory, library, image]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
related: [462]
---

### What to do

- [ ] `Heap::byte_array_words` and `byte_array_words_mut` repeat the format
  check and the size computation.
- [ ] A string's UTF-8 size is computed twice, by `CodePoints::utf8_size` and by
  `argument_bytes` (`builtins/bytes.rs`).
- [ ] `builtins/bytes.rs` and `builtins/text.rs` convert sizes with `as i64`
  where a checked conversion would say why it cannot fail.
- [ ] `Element` and `Heap::byte_array_element` are public only for the tests.
- [ ] `DecodeError::ByteArrayRecordMismatch` carries two meanings, told apart by
  its `body`, where two variants would name each.

### Where

As listed.

### Why

Review leftovers.
