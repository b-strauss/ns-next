---
title: "The image encoder does not refuse a module class handed twice"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-09-30
origin: "Undated in the open work, where it stands at the latest since `7c98d956` (2026-09-30, \"docs: one artifact packaged before main:args:, and projects with a manifest\")."
---

### What happens

The image encoder does not refuse a module class handed twice among the modules
it writes; the artifact it writes then fails to load. No command hands it one:
`program.rs` hands each module once.

### What should happen

The encoder refuses it.

### Where

`crates/ns-runtime/src/image/encode.rs`; `crates/ns-cli/src/program.rs`.
