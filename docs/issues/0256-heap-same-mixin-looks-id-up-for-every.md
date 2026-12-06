---
title: "`Heap::same_mixin` looks an id up for every level that differs by reference"
kind: investigation
areas: [interpreter, memory]
priority: P3
status: open
opened: 2026-10-18
origin: "Noted 2026-10-18."
---

### What is slow or unexplained

Since road step 5b2a an old and a new application of one id match, so
`Heap::with_level_applying_mixin_of` (behind `Mutator::kernel_slot` and an
ephemeron's slot base, `builtins/weak.rs`) and `builtins/activation.rs`'s
`inherits_mixin_of` (an exception handler's class test) compare each level of a
chain by reference and then, where that fails, by `known_mixin_id`, a hash
lookup per non-matching level, which the pointer compare alone never paid.

### Measurement

Unmeasured.

### Proposal or hypotheses

A release measurement of an exception-heavy program decides whether to narrow
it, for example to look the candidate's id up only when the id was edited, since
an id never edited has one version; the heap keeps no mark of an edited id, so
that would add one, set by `Heap::replace_mixin`.

### Where

`Heap::same_mixin`;
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "A
MirrorBuilder and an atomic install".
