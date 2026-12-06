---
title: "An instance of a program's subclass of `String` passes the String checks it then fails"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-11-01
origin: "Checked with a probe, 2026-11-01; found by a review of the doc comments."
related: [305]
---

### What happens

Such an instance holds no code points, and the leaves decline it, but `isKindOfString` answers true for it, so the members that check an argument with it let it through: `StringBuilder>>add:` ends in a `MessageNotUnderstood` of `utf8Size` (`String>>utf8Size`'s leaf declines and `super` has none), and `String>>startsWith:` reaches `lastIndexOf:startingAt:`, whose `ArgumentError` names `lastIndexOf:startingAt:` rather than the 'startsWith: requires a String argument' its comment says. `String>>indexOf:` refuses it with its own `ArgumentError`, as for any argument that is no String.

### What should happen

Each member refuses it with its own `ArgumentError`, as `indexOf:` does.

### Where

`Kernel.ns`, `StringBuilder>>add:`, `String>>startsWith:`; [core-library.md](../design/core-library.md), "What exists".
