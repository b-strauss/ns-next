---
title: "The exit decay and the revival walk whole tables"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "Reviews and measurement of road step 8's fourth stage, 2026-10-30 to 2026-11-01, none of them a wrong outcome"
related: [12]
---

### What is slow or unexplained

Every scavenge halves the exit count of every installed body
(`JitState::decay_exits`), and every revival writes every cell that names the
refusing stub afresh by a walk of every site, block and global row
(`InlineCaches::refresh_all_cells`), at most once per scavenge or compile
trigger.

### Measurement

Neither is measured on its own; the final measurement shows no program slower
for them ([execution.md](../design/execution.md), "What reclamation moved").

### Where

- `JitState::decay_exits`, `InlineCaches::refresh_all_cells`
- [execution.md](../design/execution.md), "The baseline JIT's foundation", "What
  reclamation moved"
