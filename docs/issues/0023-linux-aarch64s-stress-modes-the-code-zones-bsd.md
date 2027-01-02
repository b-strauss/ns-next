---
title: "The code zone's BSD paths run under no gate, and Apple's JIT under none that starts by itself"
kind: missing-test
areas: [jit, memory, tooling]
priority: P2
status: open
opened: 2026-11-04
origin: "Road step 8's sixth stage, the AArch64 encoder, 2026-11-04"
related: [24, 25]
---

### What to do

**Paths no gate runs** (2026-12-26): `images`, `caches` and the benchmark
programs run on Linux x64 alone, on a pull request
(`.github/workflows/tests.yml`). The code zone's BSD paths are checked by clippy
alone (`memory`) and never ran. Apple's JIT runs on GitHub Actions' macOS
runners only when started by hand, the commit gate and the stress modes alike,
since those runners were too often not to be had (decided with the user on
2026-12-26).

Linux AArch64 runs the commit gate at every pull request and the stress modes
nightly since then (`ubuntu-24.04-arm`), on hardware whose instruction cache is
not coherent by itself, so that a missing flush can show there; QEMU, the gate
group `aarch64`, models none.

### Where

- `.github/workflows/tests.yml`, `.github/workflows/stress.yml`,
  `xtask/src/main.rs` (the groups `aarch64` and `memory`)
- `crates/ns-memory/src/code_zone.rs` and its BSD platform code
- [execution.md](../design/execution.md), "Tests"

### Why

A defect on one of these paths passes every gate that starts by itself.
