---
title: "`jit::entered` is `#[cold]` though every push of a compiled body that is no send enters through it"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
related: [13]
---

### What is slow or unexplained

**`jit::entered` is `#[cold]`**, though every push of a compiled body
that is no send -- a block the interpreter pushes itself among them
([issue 13](0013-a-block-the-interpreter-pushes-itself-pays-the.md)) -- enters through it, and so does the push that
revives an abandoned body; since stage 4 made a closure's activation a
compiled call, fewer pushes reach it.

### Proposal or hypotheses

Its placement is to be measured again.

### Where

- `jit::entered` (`crates/ns-runtime/src/jit/mod.rs`)
- [execution.md](../design/execution.md), "The entry at a send"
