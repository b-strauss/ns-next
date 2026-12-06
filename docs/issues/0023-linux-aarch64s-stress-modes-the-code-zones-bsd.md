---
title: "Linux AArch64's stress modes, the code zone's BSD paths and a missing instruction-cache flush run under no gate"
kind: missing-test
areas: [jit, memory, tooling]
priority: P2
status: open
opened: 2026-11-04
origin: "Road step 8's sixth stage, the AArch64 encoder, 2026-11-04"
related: [24, 25]
---

### What to do

**Paths no gate runs** (2026-11-04): `images`, `caches` and the benchmark
programs run on Linux x64 alone, on a pull request
(`.github/workflows/tests.yml`); the stress modes run on Linux x64 at a pull
request and on Linux x64, macOS on Apple silicon and Windows x64 nightly
(`.github/workflows/stress.yml`), never on Linux AArch64, which the gate group
`aarch64` reaches under QEMU, when the user asks, with no benchmark program. The
code zone's BSD paths are checked by clippy alone (`memory`) and never ran;
Apple's JIT runs on GitHub Actions' macOS runners, but QEMU models no incoherent
instruction cache, so a missing flush on Linux AArch64 would pass the `aarch64`
group.

### Where

- `.github/workflows/tests.yml`, `.github/workflows/stress.yml`,
  `xtask/src/main.rs` (the groups `aarch64` and `memory`)
- `crates/ns-memory/src/code_zone.rs` and its BSD platform code
- [execution.md](../design/execution.md), "Tests"

### Why

A defect on one of these paths -- a missing instruction-cache flush among
them -- passes every gate.
