---
title: "Which gates a change needs is read off the table by hand"
kind: enhancement
areas: [tooling]
priority: P3
status: open
opened: 2026-10-14
origin: "Noted 2026-10-14, with the user."
---

### Motivation

`cargo xtask gates <group>` runs the groups `CLAUDE.md`'s table "The gates"
names, but which groups a commit or a batch needs is still read off the table by
hand.

### Proposal

`xtask` is the place to choose them from `git diff --name-only` against the
table's paths, one group, say `changed`, so that a gate the table asks for
cannot be forgotten.

### Where

`xtask/src/main.rs`; `xtask/src/runtime_paths.rs`.
