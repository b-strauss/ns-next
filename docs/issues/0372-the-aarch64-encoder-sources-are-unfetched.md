---
title: "The AArch64 encoder's sources are unfetched"
kind: documentation
areas: [jit]
priority: P3
status: open
opened: 2026-11-03
origin: "Noted 2026-11-03."
---

### What to do

Open every support.arm.com page `crates/ns-assembler/src/aarch64.rs` cites and correct the paths that name no page.

### Where

`crates/ns-assembler/src/aarch64.rs`; `crates/ns-assembler/tests/encoding_sources.rs`.

### Why

Every constant cites a support.arm.com page, as the convention asks, but the pages' paths were written from the site's naming scheme and never opened, so a citation may name a page that does not exist; `tests/encoding_sources.rs` checks only the prefix.
