---
title: "`IndexedCollection`'s range checks refuse a non-Integer bound with another receiver"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
---

### What happens

`copyFrom:to:` and `replaceFrom:to:with:startingAt:` in the kernel mixin, which `TypedArray` and a source of another kind reach, check a bound that is no `Integer` by sending the same message to an empty `Array` made for the purpose, so that the text is `Array`'s leaf's; the `ArgumentError`'s text is right, but the receiver it records, which an unhandled error reports to the host (`Exception>>hostReceiver`), is that `Array`, not the collection the program sent to.

### What should happen

The error records the program's collection. A text built in Newspeak would end the detour.

### Where

`Kernel.ns`, `IndexedCollection`, `checkRangeFrom:to:keyword:ifNoInteger:`; [core-library.md](../design/core-library.md), "The sequence protocol is a mixin".
