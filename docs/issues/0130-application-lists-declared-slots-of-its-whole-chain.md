---
title: "An application lists the declared slots of its whole chain, quadratic in its depth"
kind: bug
areas: [interpreter, memory]
priority: P1
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What happens

**An application lists the declared slots of its whole chain.**
`MixinApplication::declared_slots` (`mixin::declared_slots_of`) copies the
superclass's list and extends it, so a chain of *n* levels with a slot each
holds about *n*²/2 entries in all: about 5 x 10⁹ for the 101,001 levels
`goldens/language/class/instantiation/a_chain_deeper_than_the_depth_limit_overflows.ns`
builds, which is why that golden's levels use initializer expressions instead. A
list shared with the superclass's (a persistent list, or the level's own slots
and a link) would keep it linear. Noted 2026-10-22.
[object-model.md](../design/object-model.md), "Instantiation".

### What should happen

A chain of any depth the depth limit allows instantiates within memory linear in
its length: a list shared with the superclass's (a persistent list, or the
level's own slots and a link) keeps it so.

### Program that shows it

A chain of 101,001 levels with a slot each, as
`goldens/language/class/instantiation/a_chain_deeper_than_the_depth_limit_overflows.ns`
builds them but with slots instead of initializer expressions, holds about 5 x
10⁹ entries and aborts the process for lack of memory.

### Where

- [object-model.md](../design/object-model.md), "Instantiation"
- `MixinApplication::declared_slots`
- `mixin::declared_slots_of`
- `goldens/language/class/instantiation/a_chain_deeper_than_the_depth_limit_overflows.ns`
