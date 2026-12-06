---
title: "The DAP agent once answered a command named by an empty string"
kind: investigation
areas: [debugger]
priority: P3
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What is slow or unexplained

*An unexplained failure*: once, while the MCP server's start was built (2026-11-17), the agent answered a request "`` is not supported yet" -- a command named by an empty string -- in a run whose server's standard output closed early; it did not recur in more than twenty runs, nor since. A debug build's agent now logs an unknown command's connection, name, seq and message keys to its standard error, and the MCP server every refused response, so that a recurrence says what arrived ([debugger.md](../design/debugger.md), "The MCP server").

### Where

- [debugger.md](../design/debugger.md), "The MCP server"
