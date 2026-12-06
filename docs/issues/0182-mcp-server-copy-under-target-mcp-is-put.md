---
title: "The MCP server's copy under `target/mcp/` is put by hand"
kind: enhancement
areas: [tooling, debugger]
priority: P3
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### Motivation

*The MCP server's copy is put by hand*: `.mcp.json` starts `target/mcp/ns-next`,
so until `cargo xtask mcp` has run -- in a fresh checkout, or after `target/`
was cleaned -- the client fails to start the server, and the copy stays at the
build it was made from until `target/mcp/` is deleted and the task run again
([debugger.md](../design/debugger.md), "The MCP server", "Starting it").

### Where

- [debugger.md](../design/debugger.md), "The MCP server", "Starting it"
- `.mcp.json`
- `target/mcp/ns-next`
- `target/`
- `target/mcp/`
