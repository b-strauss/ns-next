---
title: "Every `<:` level gets a metaclass no program sends to"
kind: design-question
areas: [interpreter, image]
priority: P3
status: open
opened: 2026-10-03
origin: "Code quality follow-ups, 2026-10-03"
---

### The question

Every `<:` level gets a metaclass (`Mutator::new_applied_level` calls
`attach_metaclass`) that no program sends to, part of the eager cost of
building levels.

### Options

- Keep the metaclass.
- Remove it. Removing it is a design point, not a clean-up: the
  metaclass takes part in class-object equality (`class_state_pairs`)
  and in what the image encoder walks.

### What decides it

A design point, the user's.

### Where

- `Mutator::new_applied_level`, `attach_metaclass`
- `class_state_pairs`
- [object-model.md](../design/object-model.md), "Mixin application"
