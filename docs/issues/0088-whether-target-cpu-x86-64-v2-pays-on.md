---
title: "Whether `target-cpu=x86-64-v2` pays on the Rust side is unmeasured"
kind: investigation
areas: [interpreter, memory, tooling]
priority: P3
status: open
opened: 2026-11-09
origin: "2026-11-09, after the `Float` work's measurement."
---

### What is slow or unexplained

**Whether x86-64-v2 pays on the Rust side** (2026-11-09). Every x86_64 build is
compiled with `target-cpu=x86-64-v2`, decided for the JIT's `roundsd`
([execution.md](../design/execution.md), "Floats in machine code"), which also
lets LLVM use SSE4.2, POPCNT and the rest in the interpreter, the collector and
the leaves. The measurement of the `Float` work built both sides with the flag,
so what it moves on its own is not known
([execution.md](../design/execution.md), "What floats in machine code moved",
"Not covered").

### Proposal or hypotheses

What would find out: `master`'s shipped configuration against the same tree with
the flag, three pinned builds a side, by the measuring protocol
([execution.md](../design/execution.md), "What removing the re-entries moved";
every compared binary built with the same explicit `RUSTFLAGS`, three builds a
side). It is a requirement either way; the measurement says only whether the
Rust side gains anything from it.

### Where

- [execution.md](../design/execution.md), "Floats in machine code"
- [execution.md](../design/execution.md), "What floats in machine code moved",
  "Not covered"
- [execution.md](../design/execution.md), "What removing the re-entries moved"
