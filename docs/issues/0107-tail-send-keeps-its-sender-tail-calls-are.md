---
title: "A tail send keeps its sender: tail calls are not eliminated"
kind: spec-deviation
areas: [interpreter, debugger]
priority: P2
status: open
opened: 2026-12-06
origin: "From the specification's gap `semantics.gap.tail-calls`; planned in `execution.md`, \"Planned: tail calls, skipped but kept\"."
---

### What the specification says

§3.6 "Activations" (`newspeak-spec.pdf` p. 17), on the continuation object: "If *sender* has further computation that it needs to perform after this invocation, then the continuation object is *sender*. Otherwise, the continuation object is the continuation object of *sender*." -- "*This specifies tail call elimination, to the extent that it is observable. Unimplemented*." The book records the gap as `r[semantics.gap.tail-calls]`: ns-next keeps every activation until it returns, a recursion of any kind bounded by the depth limit.

### What ns-next does

**Tail calls, skipped but kept** (§3.6). A tail send skips the sender in the continuation while the skipped activations stay reachable for the debugger; an `on:do:` activation is never skipped; how much history to keep is undecided. Not designed. [execution.md](../design/execution.md), "Planned: tail calls, skipped but kept".

### Where

- [execution.md](../design/execution.md), "Planned: tail calls, skipped but kept"
- `r[semantics.gap.tail-calls]`
