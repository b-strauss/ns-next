---
title: "The hints cover no class header slot"
kind: enhancement
areas: [analyzer]
priority: P3
status: open
opened: 2026-10-14
origin: "Deferred with the user on 2026-10-14."
---

### Motivation

**Hints for a class's header slots**, deferred (decided with the user on
2026-10-14): the hints are given for the locals of methods and closures only. A
header slot needs more than its class's text to prove a fix
behaviour-preserving: a non-private `::=` slot has a setter its clients and
subclasses can send; a header's `x:: e` is a setter send a subclass can
override, which an initializer does not send; and a private slot's read-only fix
could lift a value object's refusal of a mutable slot, while whether a class's
instances are values is not in its declaration
([editor-support.md](../design/editor-support.md), "Hints").

### Where

- [editor-support.md](../design/editor-support.md), "Hints"
- `::=`
- `x:: e`
