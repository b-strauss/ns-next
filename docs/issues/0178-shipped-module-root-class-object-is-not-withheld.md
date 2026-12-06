---
title: "A shipped module's root class object is not withheld everywhere"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What happens

*A shipped module's root class is not withheld everywhere*:
`Mutator::is_withheld` holds for the VM mirror, its class and metaclass and a
recorded shipped module's instance, but not for that instance's class object and
metaclass, which the memory view withholds by their class alone
([debugger.md](../design/debugger.md), "Marking objects", "The memory view").

### Where

- [debugger.md](../design/debugger.md), "Marking objects", "The memory view"
- `Mutator::is_withheld`
