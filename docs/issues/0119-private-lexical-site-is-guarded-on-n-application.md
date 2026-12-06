---
title: "A private lexical site is guarded on N's application, not its mixin"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "From `dispatch.md`, \"Decisions\"; `MixinId` exists since road step 3a. In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### What is slow or unexplained

**Guarding a private lexical site on N's mixin** rather than its application —
kept open until a program has such a site (a mixin under several superclasses)
to measure; the per-mixin id it wants, `MixinId`, exists since road step 3a.
[dispatch.md](../design/dispatch.md), "Decisions".

### Where

- [dispatch.md](../design/dispatch.md), "Decisions"
