---
title: "A release binary without the embedded shipped code boots from source silently"
kind: enhancement
areas: [tooling]
priority: P2
status: open
opened: 2026-10-14
origin: "2026-10-14."
---

### Motivation

**A release binary without the embedded shipped code boots from source**
(2026-10-14): a tree that never ran `cargo xtask shipped-code`, or whose Rust or
core-library sources changed after it last ran, embeds no current artifact, and
the binary boots from source silently -- correct, but slowly: parsing, resolving
and compiling the kernel alone took about 8.6 ms of a 13.6 ms boot from source
that compiled every module, where the same measurement's boot from the artifact
took 1.6 ms. The gates regenerate it and the `commit` gate's
`the_optimized_boot_decodes_the_embedded_code` is red without it, but a plain
`cargo build --release` is not checked.

### Proposal

A later packaging (`cargo install`, a release build for distribution) needs a
way to require it, a build that fails without a current artifact, say.
[core-library.md](../design/core-library.md), "The embedded shipped code".

### Where

- [core-library.md](../design/core-library.md), "The embedded shipped code"
