---
title: "No model test explores the poll words' ordering"
kind: missing-test
areas: [debugger, memory]
priority: P2
status: open
opened: 2026-11-11
origin: "Noted 2026-11-11, with the debugger's first stage."
---

### What to do

A model test of the agent and the VM's two writers in the style of `loom`, which explores every interleaving the memory model allows. It needs `loom` as a dev-dependency, a new external dependency whose reason has to survive review, and the machine words behind a seam `loom`'s atomics can replace in the test build. It would cover the arming lock's argument too, which no test drives into its race.

### Where

`Heap::synchronize_depth_limit`; `no_pause_is_lost_to_a_racing_depth_limit_write` (`heap.rs`); [debugger.md](../design/debugger.md), "The poll words as atomics", "The arming lock", "Testing and gates".

### Why

The debugger's agent sets its bit in the request word and then stores 0 into `DepthLimit`, both `SeqCst`, from its own thread, while the VM's writes of the limit store it, issue a `SeqCst` fence and read the request word again; the argument that no pause is lost to a store-buffering reordering rests on that fence. It is held by review and by the threaded race test, which samples interleavings on the processor that runs it and cannot show that none loses the pause; the `aarch64` gate runs it under QEMU's user mode, which does not reproduce AArch64's weak ordering.
