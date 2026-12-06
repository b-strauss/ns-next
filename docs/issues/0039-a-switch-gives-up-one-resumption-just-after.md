---
title: "A switch gives up one resumption just after a served collection"
kind: performance
areas: [jit, interpreter]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What is slow or unexplained

A switch gives up one resumption just after a served collection, since
`Heap::real_safepoint_requested` still answers `true` before the request is
cleared.

### Where

`Heap::real_safepoint_requested`; the run loop's switch
(`crates/ns-runtime/src/vm.rs`).
