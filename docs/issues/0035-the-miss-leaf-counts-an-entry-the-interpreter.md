---
title: "The miss leaf counts an entry the interpreter counts again"
kind: bug
areas: [jit]
priority: P2
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What happens

The miss leaf counts an entry the interpreter counts again when it refuses a
callee without code, so a body first reached from machine code is compiled at
its first real entry.

### What should happen

Each entry is counted once, so that such a body is compiled at its second entry
as every other is ([execution.md](../design/execution.md), "When a body is
compiled").

### Where

The miss leaf (`crates/ns-runtime/src/jit/leaves.rs`), `jit::note_entry`.
