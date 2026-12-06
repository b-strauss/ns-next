---
title: "Whether a slot's reads and writes can be breakpoints is undecided"
kind: design-question
areas: [debugger, jit]
priority: P3
status: open
opened: 2026-11-10
origin: "Reviews of the debugger's decisions and of stage 1, 2026-11-10"
---

### The question

**Watchpoints on slots.** Whether a slot's reads and writes can be
breakpoints. Raised by the reviews of the debugger's decisions and of
stage 1; to be decided with the user, before a stage takes it.

### Options

Own-slot accesses are inline instructions, and machine code stores with
an inline barrier, so a watchpoint needs every body that accesses the
slot patched, or its layout level marked.

- Patch every body that accesses the slot.
- Mark the slot's layout level.

Proposal: patch the own-slot instructions of the slot's level, found
through the metadata.

### What decides it

Still to decide, before a stage takes it; the proposal is a proposal.

### Where

- [debugger.md](../design/debugger.md), "Open questions"
