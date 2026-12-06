---
title: "An object mirror's `getSlot:` refuses a lazy slot's name"
kind: investigation
areas: [library]
priority: P3
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### What is slow or unexplained

**`getSlot:` of a lazy slot** (2026-10-18): an object mirror's `slots` leaves a
lazy slot out and `getSlot:` refuses its name, since reading the field would
answer `nil` for a slot not yet computed and forcing it would run the program's
initializer; §6.3.3 makes a lazy slot's value the slot's on first use.
Primordial Soup's `getSlot:` reads a slot by its index (`Mirrors.ns:1628-1638`).
Which of the two a mirror answers is undecided.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "No mirror
hands out a value it reached through a shipped level".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "No mirror
  hands out a value it reached through a shipped level"
- `Mirrors.ns:1628-1638`
