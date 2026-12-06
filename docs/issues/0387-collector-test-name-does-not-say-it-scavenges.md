---
title: "A collector test's name does not say it scavenges at every safepoint"
kind: code-quality
areas: [memory]
priority: P3
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04, road step 4."
---

### What to do

Rename `every_kind_of_stored_word_survives_moves_and_collections`, or say in it, that it runs a scavenge at every safepoint too.

### Where

`crates/ns-runtime/tests/collector.rs`.

### Why

Its name does not say it.
