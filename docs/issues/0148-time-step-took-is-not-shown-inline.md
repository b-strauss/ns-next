---
title: "The time a step took is not shown inline"
kind: enhancement
areas: [debugger, plugin]
priority: P3
status: open
opened: 2026-11-15
origin: "The debugger's roadmap in `docs/OPEN-WORK.md`. Decided with the user on 2026-11-15: planned in no stage yet."
---

### Motivation

The time a step took, shown inline, stays planned in no stage yet (decided with
the user on 2026-11-15; [debugger.md](../design/debugger.md), "The time a step
took").

The agent measures the wall time from the resume to the stop, minus the time it
spent serving commands meanwhile, and sends it with the `stopped` event, which
the plugin shows inline as IntelliJ does. It is planned in no stage yet (decided
with the user on 2026-11-15): neither stage 5 nor stage 6 builds it
([debugger.md](../design/debugger.md), "The order of building it").

### Where

- [debugger.md](../design/debugger.md), "The time a step took"
