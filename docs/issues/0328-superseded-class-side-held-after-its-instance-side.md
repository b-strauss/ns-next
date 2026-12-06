---
title: "A superseded class side held after its instance side was dropped names itself `class side`"
kind: bug
areas: [interpreter, memory]
priority: P2
status: open
opened: 2026-10-20
origin: "Noted 2026-10-20."
---

### What happens

A full collection drops a superseded instance side that only the table holds
while a Rust holder may still keep its class side; the class side's `Weak` link
to its instance side then no longer upgrades, so `Mixin::reflected_name` answers
the bare class-side name instead of `Foo class`. No reader a program reaches
meets such a version, since reflection goes through the id to the current
version.

### Where

`Mixin::reflected_name`; [object-model.md](../design/object-model.md), "An
application has two ids".
