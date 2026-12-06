---
title: "Which application's private slot a lower method reads is unpinned for a mixin applied twice"
kind: design-question
areas: [interpreter, compiler]
priority: P2
status: open
opened: 2026-09-28
origin: "Mixin application, 2026-09-28"
---

### The question

**A private slot of a mixin applied twice in one chain.** Which application's
slot a lower method reads has no pinned answer; §5.9 does not say.

### Options

Either application's slot: the one of the application the method's own mixin
level belongs to, or another of the chain's; no option has been written down.

### What decides it

Settle it from the specification and SOMns, then add a golden beside
`goldens/language/class/mixin/mixin_same_mixin_applied_twice_in_one_chain.ns`.

### Where

- `goldens/language/class/mixin/mixin_same_mixin_applied_twice_in_one_chain.ns`
- §5.9 (`newspeak-spec.pdf`)
