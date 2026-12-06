---
title: "The class side shares one member set with the instance side"
kind: design-question
areas: [compiler, interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "Dispatch design, 2026-09-28"
---

### The question

**The class side's own scope.** Instance-side methods and class-side
declarations share one member set; canonical Newspeak scopes the class
side apart (`compileClassSide:`).

### Options

- Leave the one member set, as is.
- Scope the class side apart, as canonical Newspeak does
  (`compileClassSide:`).

### What decides it

The specification is silent; left as is until a program depends on it.

### Where

- [dispatch.md](../design/dispatch.md), "Open: the class side's scope"
