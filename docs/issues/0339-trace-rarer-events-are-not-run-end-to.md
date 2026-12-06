---
title: "The trace's rarer events are not run end to end"
kind: missing-test
areas: [devtool, plugin, tooling]
priority: P3
status: open
opened: 2026-11-20
origin: "Noted 2026-11-20, with the trace's stage 1."
---

### What to do

- [ ] No test runs a program to `[optimize] … not-due`: the walk's
  `recompilable` and `optimization_due` read the same settled state, and nothing
  between them settles a copy, so no program reaches it today.
- [ ] Nor to `[osr] … osr-refused` for a reason other than `twin-held`
  (`other-feedback-base`, `no-machine-code`, `no-entry`, `native-stack-full`).
- [ ] Nor to `[optimize] … dropped` for an edit -- the install leaf is reached
  only through sends, each a safepoint that compiles the pending requests
  first -- or, in a build without debug assertions, for a reclaimed id: only a
  host's collection between runs (`Interpreter::collect_now`, debug builds only)
  falls between the run-out that records a request and the safepoint that
  compiles it. These are pinned only by the line format's unit test.
- [ ] No plugin test covers the runtime options with the Benchmark command, or a
  blank field stored as none.
- [ ] On a target without a JIT the CLI's trace tests return without asserting
  anything and without saying so; the MCP server's assert what a binary without
  a JIT answers there (`installs: none`), but no gate runs a target without a
  JIT, so those branches have run in no gate, one of them only once, forced,
  while it was written.

### Where

`trace_events.rs`; `crates/ns-cli/tests/`; `crates/ns-cli/tests/mcp.rs`;
`editors/jetbrains/`; [developer-tool.md](../design/developer-tool.md), "Tests".

### Why

These events and branches are held by a unit test of the line format at most.
