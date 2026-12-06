---
title: "An evaluation abort names no evaluation"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What happens

*An abort names no evaluation*: `Command::AbortEvaluation` aborts whichever
evaluation runs, so an abort the agent sends for a hover the VM answered
meanwhile can abort the client's next `evaluate`, which answers "evaluation
aborted"; and dropping a remote's `DebugEvents` alone, its `DebugControl` kept,
never aborts an endless evaluation ([debugger.md](../design/debugger.md),
"Evaluation").

### Where

- [debugger.md](../design/debugger.md), "Evaluation"
- `Command::AbortEvaluation`
