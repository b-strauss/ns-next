---
title: "Two rules of optimized code's emission are not checked by a debug build"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-11-05
origin: "Reviews of road step 9's first stage, 2026-11-05, none a wrong answer"
---

### What to do

*Checks a debug build lacks*: the back edges' cold polls are emitted under a
stale hold set rather than each under its own (`optimizing/emit.rs`,
`emit_polls`); a direct write through `assembler()` or a template's `Roles`
between two frame nodes is documented, not guarded by
`MacroAssembler::temporary`.

### Where

`emit_polls` (`crates/ns-runtime/src/jit/optimizing/emit.rs`);
`MacroAssembler::temporary`.

### Why

A breach of `r[vm.machine.registers-held-between-frame-nodes]` in these shapes
is found by no check.
