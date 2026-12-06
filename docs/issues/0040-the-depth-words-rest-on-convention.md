---
title: "The depth words rest on convention"
kind: code-quality
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

`Mutator::depth_reserve` is still `pub(crate)`, so that every change goes
through `set_depth_reserve`, which writes `DepthLimit`, is a rule no type holds;
the immediates' arrays are typed `[_; 5]` beside `IMMEDIATE_COUNT`; and
`an_immediate_class_word_survives_a_compaction` says it covers the move stress
mode's move, which it does not run.

### Where

`Mutator::depth_reserve`, `set_depth_reserve`
(`crates/ns-runtime/src/interpreter/mod.rs`); `IMMEDIATE_COUNT`; the test
`an_immediate_class_word_survives_a_compaction`.

### Why

A write of the reserve that skips `set_depth_reserve` leaves `DepthLimit` stale,
and nothing but convention prevents it.
