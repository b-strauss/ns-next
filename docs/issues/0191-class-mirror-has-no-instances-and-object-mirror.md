---
title: "A class mirror has no `instances` and an object mirror no `referringObjects`"
kind: enhancement
areas: [library]
priority: P3
status: open
opened: 2026-10-18
origin: "2026-10-18."
---

### Motivation

**`instances` and `referringObjects`** (2026-10-18): a class mirror's instances
and an object mirror's referrers, Primordial Soup's `ClassMirror>>instances`
(`Mirrors.ns:915-916`) and `ObjectMirror>>referringObjects` (`:1655`), each a
walk of the heap. Both must keep the shipped-level rule: an instance of a
shipped class or a referrer that is a shipped module's root or the VM mirror is
not a value a mirror may hand out. The walk exists, the debugger's memory view's
(`Heap::each_object`, `Heap::refers_to`; [debugger.md](../design/debugger.md),
"The memory view").

### Where

- [debugger.md](../design/debugger.md), "The memory view"
- `Mirrors.ns:915-916`
- `Heap::each_object`
- `Heap::refers_to`
