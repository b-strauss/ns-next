---
title: "A boot from source spends 3.4 ms parsing `Kernel.ns`"
kind: performance
areas: [syntax]
priority: P2
status: open
opened: 2026-10-14
origin: "2026-10-14, release build on the measuring workstation (Windows 11)."
related: [324]
---

### What is slow or unexplained

**The parser's 3.4 ms for `Kernel.ns`** (2026-10-14): a boot that compiles the
shipped source still parses it, `Kernel.ns` in 3.44 ms of a 13.6 ms boot that
then compiled every module (release, the measuring workstation, Windows 11), and
the first demand of a module on that path parses it too, `CollectionsFactory.ns`
in 0.93 ms and `TypedArraysFactory.ns` in 0.58 ms. That is every boot under the
reference lowering, under which every golden runs, every boot with
`NS_NEXT_NO_PRIMITIVE_METHODS`, every boot of a binary built without a current
artifact, and `cargo xtask shipped-code` itself, which every gate run runs. Part
of it is the comment attachment the runtime discards ([issue
324](0324-runtime-pays-for-comment-attachment-and-discards-comments.md)).
[execution.md](../design/execution.md), "What the precompiled shipped code
moved"; [core-library.md](../design/core-library.md), "The embedded shipped
code".

### Where

- [execution.md](../design/execution.md), "What the precompiled shipped code
  moved"
- [core-library.md](../design/core-library.md), "The embedded shipped code"
- `Kernel.ns`
- `CollectionsFactory.ns`
- `TypedArraysFactory.ns`
