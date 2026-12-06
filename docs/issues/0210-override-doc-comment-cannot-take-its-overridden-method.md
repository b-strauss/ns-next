---
title: "An override's doc comment cannot take its overridden method's documentation"
kind: enhancement
areas: [analyzer, plugin, library]
priority: P3
status: open
opened: 2026-11-01
origin: "From `editor-support.md`, \"Doc comments\"; whether to add `{@inheritDoc}` is undecided. In `docs/OPEN-WORK.md` at the latest since `b01bccd3` (2026-11-01)."
---

### Motivation

**`{@inheritDoc}`, undecided.** An override's comment cannot take its overridden
method's documentation, so an override in the core library repeats or rephrases
it; whether to add Javadoc's `{@inheritDoc}` (or to inherit a missing comment,
as Javadoc does) is not decided, and both need the superclass's members, which
the server sees only within one file.
