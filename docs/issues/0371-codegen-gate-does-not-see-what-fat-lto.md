---
title: "The codegen gate does not see what fat LTO inlines"
kind: bug
areas: [tooling]
priority: P2
status: open
opened: 2026-11-16
origin: "Noted 2026-11-16."
---

### What happens

`xtask/src/codegen.rs` reads `cargo asm`'s listing of `ns-runtime`'s lib, which is compiled without the binaries' cross-crate LTO. Under LLVM 23, `builtins::execute` saved two XMM registers in that listing and all ten in `ns-next.exe`, so the gate passed a 3.4% slowdown of Json that only a measurement found.

### What should happen

Holding the binary's listing, and counting a hot function's saved XMM registers, would catch it.

### Where

`xtask/src/codegen.rs`; [execution.md](../design/execution.md), "What Rust 1.100.0 moved".
