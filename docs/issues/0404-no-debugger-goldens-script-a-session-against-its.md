---
title: "No debugger golden scripts a session against its expected stops"
kind: missing-test
areas: [debugger, tooling]
priority: P3
status: open
opened: 2026-11-11
origin: "The debugger's design, 2026-11-11 (`debugger.md`, \"Testing and gates\")"
---

### What to do

**Debugger goldens**: a `.ns` with a script of commands and the stops,
stacks and values expected, run by a scripted DAP client in `ns-cli`'s
tests, so that a debugging session is pinned as a program's output is
pinned by its golden.

### Where

- [debugger.md](../design/debugger.md), "Testing and gates"
- `crates/ns-cli/tests/debug_adapter.rs`, the DAP agent's tests today

### Why

The debugger's behaviour is held by Rust tests that each drive one
session by hand; a golden would make a new scenario a file, held under
both lowerings as every other golden is.
