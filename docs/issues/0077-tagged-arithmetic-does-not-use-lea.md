---
title: "Tagged arithmetic does not use `lea`"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "Machine-level experiments noted with the user on 2026-11-09, last of all on the road"
related: [78, 79, 80, 81]
---

### What is slow or unexplained

Last of all on the road, once everything before it is done: machine-level
experiments, each measured (noted with the user on 2026-11-09, for future
optimization). Small gains, none worth a step of its own before the structural
ones; each needs the encoder form, its `iced-x86` check, the AArch64 counterpart
where one applies, and a measurement. The encoder today has `move_if` (`cmov`)
and `multiply_checked`, none of these experiments' forms.

**`lea` for tagged arithmetic**: an addition with a constant, an index or an
address computed into another register without touching the flags, a `mov` saved
per operation (`SmallInteger` with a constant, `at:`).

### Where

`crates/ns-assembler/src/x64.rs`, `crates/ns-assembler/src/aarch64.rs`; the
templates (`crates/ns-runtime/src/jit/baseline.rs`).
