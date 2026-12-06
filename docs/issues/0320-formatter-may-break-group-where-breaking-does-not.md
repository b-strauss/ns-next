---
title: "The formatter may break a group where breaking does not shorten the line"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-12
origin: "Noted 2026-10-12."
---

### What happens

A group is measured up to the next place a line may break, the text after it included, so a short inner group breaks when what follows it is what makes the line too long; its own part gets no shorter, the line still overflows, and the break reads as one for nothing -- `(outer` and `MixinInitializerOrder` split apart in `goldens/language/class/mixin/mixin_initializer_order.ns`, and two nested levels continuing at the same +4 column.

### Where

`crates/ns-syntax/src/printer/`; [formatting.md](../design/formatting.md), "Outside in, all or nothing".
