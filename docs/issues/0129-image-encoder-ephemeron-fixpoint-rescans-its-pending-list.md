---
title: "The image encoder's ephemeron fixpoint rescans its pending list each round"
kind: performance
areas: [image]
priority: P3
status: open
opened: 2026-10-16
origin: "Noted 2026-10-16."
---

### What is slow or unexplained

**The image encoder's ephemeron fixpoint rescans its pending list each round.** `GraphTable::build` walks every waiting ephemeron in every round until a round finds no key newly reached, so a chain of ephemerons each keyed by the previous one's value costs time quadratic in its length. Both collectors index their pending ephemerons by key instead (`heap/pending.rs`); the encoder could do the same, worth it only if a measurement shows an image meets such chains. Noted 2026-10-16. [core-library.md](../design/core-library.md), "The heap and the collectors".

### Where

- [core-library.md](../design/core-library.md), "The heap and the collectors"
- `GraphTable::build`
- `heap/pending.rs`
