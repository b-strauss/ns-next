---
title: "There are no actors: an asynchronous send signals the gap"
kind: spec-deviation
areas: [interpreter, memory, library]
priority: P2
status: open
opened: 2026-11-24
origin: "How a turn waits for a promise left open with the user on 2026-11-24 (`specification.md`, \"The second batch's deviations\", decision 4)."
related: [233, 408]
---

### What the specification says

§3.7 "Actors" (`newspeak-spec.pdf` p. 18): "Actors are units of explicit
concurrency. Actors communicate only via *asynchronous messages*. Asynchronous
messages immediately return a *promise* as a result (3.1.2)." §5.6 "Asynchronous
Sends" (p. 33) defines `<-:`. The book records the gap as
`r[semantics.gap.actors]`.

### What ns-next does

**Actors and real concurrency**: an M:N scheduler, per-actor heaps as snapshot
units, promises for `<-:`, and copying value objects across an actor boundary --
a value under construction among them crossing as a far reference, never as a
value, since Bracha's formal semantics defines the transfer of a value only for
a fully initialized one
(`prior-art/newspeak/formal-semantics/actor-semantics.tex:41`;
`r[semantics.value.under-construction]`). The treatment of in-flight cross-actor
promises at snapshot time still needs design. How a turn waits for a promise is
open (decided with the user on 2026-11-24): callbacks and promise pipelining as
Bracha and E have it, `await` as Swift's actors have it, or a parked stack as
Go's goroutines and Java's virtual threads have it
([specification.md](../design/specification.md), "The second batch's
deviations", decision 4). Until then an asynchronous send signals the gap
`semantics.gap.actors`.
[liveness-and-reflection.md](../design/liveness-and-reflection.md).

### Where

- [specification.md](../design/specification.md), "The second batch's
  deviations"
- [liveness-and-reflection.md](../design/liveness-and-reflection.md)
- `prior-art/newspeak/formal-semantics/actor-semantics.tex:41`
- `r[semantics.value.under-construction]`
- `r[semantics.gap.actors]`
