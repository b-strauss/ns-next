---
title: "Each stop walks every method family per frame"
kind: performance
areas: [debugger]
priority: P3
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What is slow or unexplained

*Each stop walks every method family per frame*: `stack::origin_of` finds a
block's member by walking the families of its current class's level, and of each
version of it an install superseded that the heap still holds when the current
one holds none, every frame at every stop; the pause stress mode's time is where
it would show.

### Where

- `stack::origin_of`
