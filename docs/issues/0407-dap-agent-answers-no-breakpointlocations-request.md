---
title: "The DAP agent answers no `breakpointLocations` request"
kind: enhancement
areas: [debugger]
priority: P3
status: open
opened: 2026-11-10
origin: "The debugger's design, decision 6, 2026-11-10 (`debugger.md`, \"6. The protocol is DAP over a localhost socket\")"
---

### Motivation

DAP's `breakpointLocations` names the breakable places of a line and
their variants within a session. The agent in `ns-cli` serves every
request stages 1 to 5 need; this one it does not, and a client other
than the JetBrains plugin, which takes the places from the language server's
`newspeak/breakableLines` before any session runs, has no way to ask the
running program for them.

### Proposal

The agent answers `breakpointLocations` from
`Interpreter::breakable_statements`, as the language server's request
does: the statements starting on the requested lines and the block
bodies beginning on each, as columns.

### Where

- [debugger.md](../design/debugger.md), "6. The protocol is DAP over a
  localhost socket"
- `crates/ns-cli/src/debug/`
- `crates/ns-analyzer/src/breakable.rs`, the language server's request
