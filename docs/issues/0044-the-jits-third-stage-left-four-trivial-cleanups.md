---
title: "The JIT's third stage left four trivial cleanups"
kind: code-quality
areas: [jit, memory]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

*Trivia*:

- `GlobalCache::group` is `pub(crate)` for one test, where a
  `#[cfg(test)]` accessor would keep it private.
- `goldens/runtime/jit/mixin_applied_twice.ns` covers the
  implicit-receiver form of an outer send but not the `outer` keyword's
  lowering.
- `ns-memory`'s Windows stack bounds read a failed
  `SetThreadStackGuarantee` as a guarantee of 0 rather than as no answer
  (`platform/windows.rs`).
- `the_ordinary_end_follows_growth` does not say why three distinct ends
  prove that the end follows a growth.

### Where

`GlobalCache::group`; `goldens/runtime/jit/mixin_applied_twice.ns`; `crates/ns-memory/src/platform/windows.rs`; the test `the_ordinary_end_follows_growth`.

### Why

Each is a small gap between what the code or test says and what it does.
