---
title: "A tail send keeps its sender: tail calls are not eliminated"
kind: spec-deviation
areas: [interpreter, debugger]
priority: P2
status: open
opened: 2026-09-25
origin: "From the specification's gap `semantics.gap.tail-calls`; planned in `execution.md`, \"Planned: tail calls, skipped but kept\"; the direction set with the user on 2026-09-25."
related: [232]
---

### What the specification says

§3.6 "Activations" (`newspeak-spec.pdf` p. 17), on the continuation object:
"If *sender* has further computation that it needs to perform after this
invocation, then the continuation object is *sender*. Otherwise, the
continuation object is the continuation object of *sender*." -- "*This specifies
tail call elimination, to the extent that it is observable. Unimplemented*." The
book records the gap as `r[semantics.gap.tail-calls]`: ns-next keeps every
activation until it returns, a recursion of any kind bounded by the depth limit.

### What ns-next does

**Tail calls, skipped but kept** (§3.6). A tail send skips the sender in the
continuation while the skipped activations stay reachable for the debugger; an
`on:do:` activation is never skipped; how much history to keep is undecided. Not
designed. [execution.md](../design/execution.md), "Tail calls, skipped but
kept".

**A direction the user set on 2026-09-25, not designed and not built.** Today
every send pushes an activation and nothing is eliminated. §3.6 specifies
tail-call elimination through the continuation object — when the sender has
nothing left to do, the invoked activation's continuation is the sender's own —
"to the extent that it is observable", marks it "Unimplemented", and in the same
section requires that "programming environments must always allow developers to
retain activations during debugging", noting that elimination "runs counter to
Newspeak philosophy" when it throws history away.

**The direction is the middle way, not a debug switch.** Making elimination
depend on a debug mode was considered and rejected for two reasons: elimination
is observable through stack depth, so a program that runs with it would hit the
depth limit without it, and the recorded outcomes would depend on the mode; and
a live system has no mode decided in advance — the debugger opens on an uncaught
error, a `halt` or an interrupt, by which time eliminated activations would be
gone. Instead, when it is built, a tail send **skips** the sender in the
continuation — the return goes straight to the sender's continuation, which is
what makes the stack not grow — while the skipped activations stay reachable for
the debugger, as the specification's split between continuation and activation
allows; MIT Scheme's bounded history of eliminated frames is the prior art for
keeping the recent ones visible without keeping all of them. How much is kept is
for the design to settle.

**One constraint is fixed already:** an activation the exception machinery marks
— `on:do:`, whose `^self value` is a tail send — is never skipped, or `signal`
would no longer find its handler. `ensure:` is never in tail position, since
`onUnwind value` follows `self value`.

### Where

- [execution.md](../design/execution.md), "Tail calls, skipped but kept"
- `r[semantics.gap.tail-calls]`
