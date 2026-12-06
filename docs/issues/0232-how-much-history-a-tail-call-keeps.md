---
title: "How much history a tail call keeps is undecided"
kind: design-question
areas: [interpreter, debugger]
priority: P3
status: open
opened: 2026-09-25
origin: "Tail calls, a direction the user set on 2026-09-25"
related: [107]
---

### The question

**How much history a tail call keeps.** When tail calls are built
([issue 107](0107-tail-send-keeps-its-sender-tail-calls-are.md)), a tail send skips the sender in the continuation
while the skipped activations stay reachable for the debugger, as §3.6's
split between continuation and activation allows; how much is kept is
for the design to settle ([execution.md](../design/execution.md),
"Planned: tail calls, skipped but kept").

### Options

- MIT Scheme's bounded history of eliminated frames is the prior art for
  keeping the recent ones visible without keeping all of them.
- Every skipped activation kept.

### What decides it

§3.6 requires that "programming environments must always allow
developers to retain activations during debugging"; one constraint is
fixed already: an activation the exception machinery marks -- `on:do:` --
is never skipped.

### Where

- [execution.md](../design/execution.md), "Planned: tail calls, skipped but kept"
- `r[semantics.gap.tail-calls]`
