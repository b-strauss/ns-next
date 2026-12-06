---
title: "A program cannot set its exit status"
kind: enhancement
areas: [library, tooling]
priority: P2
status: open
opened: 2026-09-30
origin: "The user decided on 2026-09-30 that this is an item of its own, outside the Are We Fast Yet benchmarks (plan `ns-next-are-we-fast-yet-stage-1`, \"What stays out\")."
---

### Motivation

**A program's exit status.** A program cannot set its exit status: a run exits 0
unless an error is uncaught, whatever `main:args:` answers. §8.4 is silent.
Primordial Soup exits through an explicit `exit:` primitive
(`prior-art/primordialsoup/newspeak/Actors.ns:588`,
`prior-art/primordialsoup/newspeak/TestRunner.ns:50`) and ignores `main:args:`'s
answer; SOMns takes the answer as the status
(`prior-art/somns/src/som/vm/ObjectSystem.java:557`) and also has `system exit:`
(`prior-art/somns/core-lib/System.ns:26`). The user decided on 2026-09-30 that
this is an item of its own, outside the Are We Fast Yet benchmarks.

### Proposal

The recommendation given then was an explicit `platform system exit:` rather
than the answer; that is not yet decided. Also open: whether pending `ensure:`
blocks run (Primordial Soup's primitive ends the process at once); that a host
embedding the interpreter in its own process needs an unwind to the entry rather
than `std::process::exit`; and the range of the status. No design document
covers it yet; the decision to keep it apart is in the plan
[ns-next-are-we-fast-yet-stage-1](../superpowers/plans/2026-09-30-1353-ns-next-are-we-fast-yet-stage-1.md),
"What stays out".

### Prior art

Named in the item: `prior-art/primordialsoup/newspeak/Actors.ns:588`,
`prior-art/primordialsoup/newspeak/TestRunner.ns:50`,
`prior-art/somns/src/som/vm/ObjectSystem.java:557`,
`prior-art/somns/core-lib/System.ns:26`.

### Where

- [ns-next-are-we-fast-yet-stage-1](../superpowers/plans/2026-09-30-1353-ns-next-are-we-fast-yet-stage-1.md),
  "What stays out"
- `std::process::exit`
