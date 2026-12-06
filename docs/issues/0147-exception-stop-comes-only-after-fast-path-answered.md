---
title: "An exception stop comes only after a fast path answered the `defaultAction` override or the handler's `cull:`"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-14
origin: "The debugger's roadmap in `docs/OPEN-WORK.md`. Stage 4 of the debugger, built 2026-11-14."
---

### What happens

An uncaught exception whose `defaultAction` override a fast path answers -- a
constant, a slot -- pushes nothing at that send, so it stops at the next poll,
the return to `signal`, after the override answered; a handler that is no block
and whose `cull:` a fast path answers likewise stops after it ran
([debugger.md](../design/debugger.md), "Exceptions").

### Where

- [debugger.md](../design/debugger.md), "Exceptions"
