---
title: "The numbers sub-project's reviews left exactness, visibility and comment leftovers"
kind: code-quality
areas: [library]
priority: P3
status: open
opened: 2026-10-11
origin: "Noted in the numbers sub-project's reviews, 2026-10-11."
---

### What to do

- [ ] `numeric/rational.rs` scales by `2f64.powi`, whose exactness Rust does not
  guarantee, where a power of two built from its bits would be.
- [ ] `execute_float`'s `FloatPrimitive::Parse` arm is unreachable after the
  early return above it.
- [ ] `IntegerPrimitive` has no doc comment saying it is the family of a
  `SmallInteger` receiver.
- [ ] `builtins/numbers/mod.rs`'s helpers are `pub(super)`, visible to all of
  `builtins`, where private would do.
- [ ] `fraction.rs`'s module doc omits the decoder among the makers of a
  fraction, and `declines_for_another_class` reads backwards.
- [ ] The `Kernel.ns` comments of `Fraction>>numerator` and `denominator` omit
  `Fraction new`, and a few of `Number`'s run past the 72-column wrap.
- [ ] `tower`'s fast-path agreement test repeats `arithmetic_double` and
  `ordering_double` inline rather than calling them, and `float.rs`'s
  `doubles_equal` says in its doc that it compares two Floats only.
- [ ] `tests/image.rs` repeats its `1e+300` assertion inside the NaN and
  Infinity loop.
- [ ] `float_text`'s precondition lines lack a blank `///` before them.

### Where

`crates/ns-runtime/src/builtins/numbers/`; `Kernel.ns`;
`crates/ns-runtime/tests/image.rs`.

### Why

Review leftovers.
