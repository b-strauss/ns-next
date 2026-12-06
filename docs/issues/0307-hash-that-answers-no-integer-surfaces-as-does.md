---
title: "A `hash` that answers no Integer surfaces as \"does not understand `#\\\\`\" from a `Map` or a `Set`"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-10-10
origin: "Found by the collections and strings sub-project's review, 2026-10-10."
---

### What happens

The probes (`CollectionsFactory.ns`, `scanFor:in:` and `emptyBucketFor:in:`) send the answer of `hash` `\\` with the table's size, so a `hash` answering `1.5` ends in a `MessageNotUnderstood` of `\\` from inside the probe, which names neither `hash` nor the collection. The program's `hash` is the defect, and the probes' comments say what is signalled.

### What should happen

An `ArgumentError` naming `hash` and the answer would read better, at the cost of a check on every probe.

### Where

`CollectionsFactory.ns`, `scanFor:in:`, `emptyBucketFor:in:`; [core-library.md](../design/core-library.md), "The collections module (plan 2)".
