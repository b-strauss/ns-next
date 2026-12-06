---
title: "`Heap::machine_word_count_bits` relies on a guard and a format both encoding as 0"
kind: code-quality
areas: [memory]
priority: P3
status: open
opened: 2026-11-01
origin: "Reviews and measurement of road step 8's fourth stage, 2026-10-30 to 2026-11-01, none of them a wrong outcome"
---

### What to do

*Code that says less than it could*: `Heap::machine_word_count_bits`
builds a header of guard `DispatchId::NONE` and format `FixedPointers`
and relies on both encoding as 0, where an accessor of `heap/header.rs`
for a word count's bits would state it.

### Where

`Heap::machine_word_count_bits` (`crates/ns-runtime/src/heap.rs`); `crates/ns-runtime/src/heap/header.rs`.

### Why

The function's correctness rests on two encodings nothing names.
