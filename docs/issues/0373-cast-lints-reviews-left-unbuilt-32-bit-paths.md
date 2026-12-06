---
title: "The cast lints' reviews left unbuilt 32-bit paths and unexplained narrowings"
kind: code-quality
areas: [tooling, library, analyzer]
priority: P3
status: open
opened: 2026-10-26
origin: "Noted 2026-10-26."
---

### What to do

- [ ] No 32-bit target is installed or gated, so the
  `cfg(not(target_pointer_width = "64"))` paths and the 32-bit index fix
  (`builtins/collections.rs`'s `element_position`, `builtins/value.rs`'s
  `SlotAt`) are never built, only reasoned about.
- [ ] The analyzer's clamping test pins `lsp_number` (`documents.rs`), not a
  `LineIndex` over a text past `u32`.
- [ ] `bytecode/leftovers.rs` narrows an instruction index to `u32` with the
  same `expect` in two places.
- [ ] `arbitrary_integer`'s `low_digit` also narrows two values that are bounded
  rather than split (`division.rs`'s `divide_wide`, `multiplication.rs`'s final
  carry), which its doc does not say.
- [ ] `conversion.rs`'s `radix_digit` checks every printed digit against a radix
  the compiler cannot see is at most 36.

### Where

As listed.

### Why

Leftovers of the cast lints' reviews.
