---
title: "A `libtest-mimic` trial cannot name a rule of the book"
kind: specification
areas: [tooling, image]
priority: P3
status: open
opened: 2026-11-26
origin: "Noted 2026-11-26, with the image format."
---

### What to do

**A `libtest-mimic` trial cannot name a rule** (2026-11-26, with the image
format). `xtask/src/spec.rs` reads a `// spec:` line only above a `#[test]`, and
`crates/ns-runtime/tests/image_truncations.rs` is a harness of its own (`harness
= false`) whose trials are no `#[test]`s, so the truncation of every image it
checks names no rule; `image.untrusted` is named by four tests of
`tests/image.rs` instead. Whether the checker learns the trials, or the harness
names its rules another way, is undecided.

### Where

- `xtask/src/spec.rs`
- `crates/ns-runtime/tests/image_truncations.rs`
- `tests/image.rs`
