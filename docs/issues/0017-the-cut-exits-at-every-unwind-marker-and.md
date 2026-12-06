---
title: "The cut exits at every unwind marker and calls a leaf per frame it passes"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
---

### What is slow or unexplained

**The cut exits at every unwind marker, `on:do:`'s too, and calls a leaf per
frame it passes** (`jit/cut.rs`; [execution.md](../design/execution.md), "Stage
4: closures, non-local return, allocation and the barrier"). An `on:do:`
activation runs nothing when an unwind pops it -- the unwinder answers a block
only for `ensure:` and `ifCurtailed:` -- so the cut could pop it as it pops any
frame, and an `ensure:` or `ifCurtailed:` whose block has run (`complete` set)
likewise; a `^` out of a protected block now exits instead. And Rust reads no
native stack, so the walk to the home costs a leaf call per frame above it.

### Proposal or hypotheses

Pop an `on:do:` activation, and an `ensure:` or `ifCurtailed:` whose block has
run, in the cut. Whether a `^` from a block several calls deep below its home is
worth a walk in machine code that hands the frames over at once is to be
measured with the stage.

### Where

- `crates/ns-runtime/src/jit/cut.rs`
- [execution.md](../design/execution.md), "Stage 4: closures, non-local return,
  allocation and the barrier"
