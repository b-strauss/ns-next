---
title: "No test holds what a rejected image load allocates"
kind: missing-test
areas: [image]
priority: P2
status: open
opened: 2026-11-26
origin: "Noted 2026-11-26, with the image format."
---

### What to do

- [ ] A test that loads crafted images of growing size that are refused only
  after the graph pass's placeholders exist, and holds the object space's
  high-water mark to the derivation's line.
- [ ] A test that isolates `image.bound.sizing`'s eight-word refusal, a guard no
  record format reaches.

### Where

`crates/ns-runtime/src/image/decode.rs`; `crates/ns-runtime/tests/image.rs`;
`r[image.bound.linear]`, `r[image.bound.sizing]`.

### Why

The specification's `image.bound.linear` -- a rejected load allocates at most a
constant multiple of the image's length plus a constant -- is named by no test;
the factors are derived by hand ([memory.md](../design/memory.md), "The
amplification bound of a rejected load").
