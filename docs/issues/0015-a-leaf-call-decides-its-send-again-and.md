---
title: "A leaf call decides its send again and finds its call site by a hash lookup"
kind: performance
areas: [jit, interpreter]
priority: P2
status: open
opened: 2026-10-31
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01; extended by the row stubs, 2026-12-05"
related: [83, 86]
---

### What is slow or unexplained

**A leaf call costs more than the interpreter's step for the same target**: the
leaf stub's leaf decides the send again (`inline_cache::act_at`) for every
target but a slot accessor its send hit on its site's own cell directly -- a
builtin class's accessor, a slot accessor whose field lies past the stubs
`jit::stub_entry` assembles -- writing a frame for a sender machine code pushed,
and the mirror method leaf finds its send's selector and argument count by a
hash lookup of the call's return address (`JitState::call_site`).

### Measurement

Such a call costs about 3.4 ns (measured 2026-10-31, when 83 million of CD's 85
million leaf calls a run were `Float`'s); `Float`'s operations no longer make
it, run by row stubs and nodes instead ("Floats in machine code" in
[execution.md](../design/execution.md)), nor do `Integer`'s bit operations,
sizes, identities and a String's `at:` since their row stubs (2026-12-05), and
of what still does, `Array new:` is the hottest left ([issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md); what else leaves
machine code: [issue
86](0086-several-sends-still-leave-machine-code-after-profile.md)).

### Proposal or hypotheses

Reading the selector and argument count where the leaf can reach them without a
lookup would remove most of what remains.

### Where

- `inline_cache::act_at`, `jit::stub_entry`, `JitState::call_site`
- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes", "Floats in machine code"
