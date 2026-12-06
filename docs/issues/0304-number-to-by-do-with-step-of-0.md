---
title: "`Number>>to:by:do:` with a step of 0 never ends from a receiver at most `stop`"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-10-01
origin: "Noted 2026-10-01."
---

### What happens

`Kernel.ns`'s body, Primordial Soup's, counts up for any step that is not negative and has no guard against 0, so `1 to: 5 by: 0 do:` loops forever, while `5 to: 1 by: 0 do:` never runs its block; the method's comment says only that a zero step never ends.

### What should happen

One rule for a zero step, the body and its comment agreeing.

### Where

`Kernel.ns`, `Number>>to:by:do:`; [core-library.md](../design/core-library.md), "What exists".
