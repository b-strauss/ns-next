---
title: "An exception stop comes only after a fast path answered the `defaultAction` override or the handler's `cull:`"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-14
origin: "The debugger's roadmap in `docs/OPEN-WORK.md`. Stage 4 of the debugger, built 2026-11-14."
related: [463]
---

### What happens

An uncaught exception whose `defaultAction` override a fast path answers -- a
constant, a slot -- pushes nothing at that send, so it stops at the next poll,
the return to `signal`, after the override answered; a handler that is no block
and whose `cull:` a fast path answers likewise stops after it ran
([debugger.md](../design/debugger.md), "Exceptions").

It reaches further than the fast paths. Optimized code of the kernel's
`Exception>>invokeNextHandler` that inlines the override pushes nothing at that
send either, so an override that is a short method, such as
`defaultAction = (note: 3. ^3)`, runs before the stop as well, and the stop
comes at the next push or poll. Seen 2026-12-30 with generated programs run
under a debugger; the generator's own `defaultAction` is long enough not to be
inlined, so that this does not hide other differences
(`crates/ns-runtime/tests/generated_programs.rs`).

### Where

- [debugger.md](../design/debugger.md), "Exceptions"
