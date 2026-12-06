---
title: "Windows on ARM runs interpreted"
kind: enhancement
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-04
origin: "Road step 8's sixth stage, the AArch64 encoder, 2026-11-04"
related: [23]
---

### Motivation

`build.rs` sets `cfg(ns_jit)` for AArch64 on Linux and Apple's platforms only,
so Windows on ARM runs interpreted.

### Proposal

Much of what the JIT needs there exists: the encoder never uses `x18`, the
register Windows reserves, so `Roles::of_abi(Abi::Aapcs64)` would serve, and
`ns-memory`'s Windows code zone and native-stack bounds exist and build for that
target. What is open is whether Windows on ARM's convention and unwinding differ
from AAPCS64 in anything a stub crosses -- the entry, the leaf shim, the stack
probes and the unwinder that finds machine code on the stack -- and a machine to
run it on: no gate builds the JIT for `aarch64-pc-windows-msvc`
(`release-checks` lints it without one), and nothing of it has ever run
([execution.md](../design/execution.md), "The baseline JIT's foundation").

### Where

- `crates/ns-runtime/build.rs`; `Roles::of_abi`
  (`crates/ns-runtime/src/jit/macro_assembler.rs`);
  `crates/ns-memory/src/code_zone.rs`, `crates/ns-memory/src/native_stack.rs`
- [execution.md](../design/execution.md), "The baseline JIT's foundation"
