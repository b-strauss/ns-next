---
title: "An object mirror cannot `evaluate:` or `perform:`"
kind: enhancement
areas: [library]
priority: P2
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### Motivation

**`evaluate:` and `perform:` through a mirror** (2026-10-18): an object mirror
that evaluates an expression in the reflectee's scope, or sends it a message,
answering a mirror on the result, as Primordial Soup's `ObjectMirror>>evaluate:`
(`Mirrors.ns:1600-1606`) and the canonical `perform:with:ifFail:`
(`prior-art/newspeak/MirrorsForSqueak.ns:1345`) do; §8.2's "modify itself"
covers it. `evaluate:` needs the compiler reachable at run time, and both run
the program's code, unlike every mirror operation built.

### Prior art

Named in the item: `prior-art/newspeak/MirrorsForSqueak.ns:1345`.

### Where

- `Mirrors.ns:1600-1606`
