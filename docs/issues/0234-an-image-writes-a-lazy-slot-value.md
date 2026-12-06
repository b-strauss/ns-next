---
title: "An image writes a lazy slot's value, so a filled hash table can outlive its keys' hashes"
kind: design-question
areas: [image, library]
priority: P2
status: open
opened: 2026-10-01
origin: "Planning the Are We Fast Yet benchmarks' stage 3, with the user, 2026-10-01"
---

### The question

**Whether an image carries a lazy slot's value.** §6.3.3 intends that lazy slots
"need never be persisted or synchronized": they are reset to **nil** and
recomputed on demand. Primordial Soup's `transient` slot, the same getter under
its own keyword, is skipped by its serializer (`newspeak/Serialization.ns`,
line 645), which is what lets its `Map` and `Set` rebuild their hash table after
a load (`newspeak/Collections.ns`, `hashtable_ ::= rehash`). ns-next's image
writes a lazy slot's value like any other slot's. A `Map` or `Set` whose table
was filled before a snapshot would then answer wrongly after the load wherever a
key's hash does not survive it, as a `Symbol`'s does not
([core-library.md](../design/core-library.md), "What exists"). `Map`,
`IdentityMap` and `Set` exist and remove
([core-library.md](../design/core-library.md), "The collections module
(plan 2)"), their table still the lazy `hashtable_ ::= rehash`, but nothing
reaches this yet: no image holds one, and the benchmarks build theirs at run
time. `rehash`, which the lazy `hashtable_` runs when the slot is nil, therefore
runs today only when the data array is full, where it is the growth that drops
removed entries and their tombstones; the path that rebuilds a table after a
load has no test, and gets one when this item is settled.

### Options

- **Reset the slot**, as §6.3.3 intends and Primordial Soup's serializer does: a
  decoded `Map` or `Set` would reach the program unfilled, and a hover's first
  lookup in it, which fills the slot of an object made before the hover, would
  be refused ([debugger.md](../design/debugger.md), "Evaluation").
- **Write the value**, as today: an image written today would carry the filled
  table, which `createTable:` stores at the factory.

### What decides it

§6.3.3 (`newspeak-spec.pdf`). Noted with the user on 2026-10-01, while planning
the Are We Fast Yet benchmarks' stage 3.

### Where

- [core-library.md](../design/core-library.md), "What exists", "The collections
  module (plan 2)"
- [debugger.md](../design/debugger.md), "Evaluation"
- `CollectionsFactory.ns`, `hashtable_`, `rehash`, `createTable:`
