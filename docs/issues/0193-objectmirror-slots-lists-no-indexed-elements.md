---
title: "`ObjectMirror slots` lists no indexed elements"
kind: enhancement
areas: [library]
priority: P3
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### Motivation

**The indexed elements in `ObjectMirror slots`** (2026-10-18): `slots` lists
named slots only, so a mirror on an `Array`, a `ByteArray`, a `WeakArray` or a
`String` lists none, and a program instance of any other shape answers an empty
group. Primordial Soup's `slots` lists an indexed object's elements
(`Mirrors.ns:1667-1676`, `slotsIndexed`).

### Where

- `Mirrors.ns:1667-1676`
