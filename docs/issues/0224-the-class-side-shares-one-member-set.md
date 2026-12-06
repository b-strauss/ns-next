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
declarations share one member set; canonical Newspeak scopes the class side
apart (`compileClassSide:`).

### Options

- Leave the one member set, as is.
- Scope the class side apart, as canonical Newspeak does (`compileClassSide:`).

### What decides it

The specification is silent on whether an instance-side method sees class-side
declarations lexically. Nothing on `corpus/runnable.toml` or among the fixtures
depends on the difference, so it is left as is until a program does.

### Where

- [dispatch.md](../design/dispatch.md), "Resolution"
