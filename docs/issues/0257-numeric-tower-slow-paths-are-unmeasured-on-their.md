---
title: "The numeric tower's slow paths are unmeasured on their own"
kind: investigation
areas: [library]
priority: P3
status: open
opened: 2026-10-11
origin: "Noted by the numbers sub-project, 2026-10-11."
---

### What is slow or unexplained

The Are We Fast Yet benchmarks run as fast as without the tower, but none of
them stresses what still goes the long way:

- `Float>>hash` of a non-integral double builds a `Rational` and computes a
  modular inverse by Fermat's theorem, some 120 multiplications in `u128`, where
  it used to hash the bits (an integer and an integral double skip the inverse);
- a value's derived hash (`builtins/value.rs`, `hash_node`) asks the tower for
  every number it hashes and looks up `hash` -- and, to unfold a node, `=` -- in
  the class of every other object below the root; a value with a node whose
  class brings its own `hash` (or `=`) within its first 4,096 nodes is hashed
  wholly by the Newspeak queue walk in `Value>>valueHashOfSlots`, which sends
  that node its `hash` and asks the leaf of every node whether it unfolds;
- an integer's leaf with a `Float` argument (`3 * 2.5`, `3 < 2.5`) goes through
  the tower's classification, where `Float`'s own leaf takes a `SmallInteger` on
  its fast path, where machine code does not run the mixed row itself
  (`execution.md`, "Floats in machine code").

### Proposal or hypotheses

A program keying a `Map` by floats, or hashing large values, would show what
they cost.

### Where

`builtins/numbers/tower.rs`, `builtins/value.rs`;
[core-library.md](../design/core-library.md), "The numeric tower".
