---
title: "A mirror on a future the program resolved answers by when the collector ran"
kind: bug
wrong-output: true
areas: [library, memory]
priority: P1
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### What happens

**A mirror on a future that the program resolves** (2026-10-18): a mirror forces
no future and reflects an unresolved one as the future object itself, its anchor
and reflectee included (pinned by
`goldens/library/mirror/a_mirror_on_a_future_runs_nothing.ns`). Once the program
resolves the future, the mirror goes on reflecting the future object until the
next full collection replaces its slots with the value, and reflects the value
from then on, so what it answers in between depends on when the collector ran.
Whether a mirror should see a resolved future as its value at once -- as every
other leaf does -- is undecided, and no test pins the window.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "A mirror
forces no future".

### What should happen

A mirror on a resolved future answers the same whenever the collector runs: the
collector is invisible to a program. Which of the two deterministic answers it
gives -- the value at once, as every other leaf does, or the future object until
something else decides -- is to be decided with this issue.

### Program that shows it

A program that resolves a future, then asks a mirror on it for its reflectee
before and after a full collection, gets the future object before and the value
after.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "A mirror
  forces no future"
- `goldens/library/mirror/a_mirror_on_a_future_runs_nothing.ns`
