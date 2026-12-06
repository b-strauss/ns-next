---
title: "The architecture scan misses a register built directly, re-exported or aliased outside `jit/`"
kind: missing-test
areas: [jit, tooling]
priority: P2
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

*The architecture scan's blind spots*: `tests/jit_architecture_split.rs`
sees an `x64` path or `use`, not a `Register(n)` built directly, a
register re-exported from `macro_assembler.rs`, or an alias declared
outside `jit/`.

### Where

`crates/ns-runtime/tests/jit_architecture_split.rs`; `crates/ns-runtime/src/jit/macro_assembler.rs`.

### Why

The scan holds the rule that no file under `jit/` but `macro_assembler.rs`
names an architecture's registers or its encoder (`CLAUDE.md`, "Machine
code is a lowering of the interpreter's instructions"); a breach in one
of these shapes passes it.
