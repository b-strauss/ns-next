---
title: "Road step 3a left test gaps in the application cache, the formats and the closures"
kind: missing-test
areas: [interpreter, memory, image]
priority: P2
status: open
opened: 2026-10-03
origin: "Noted 2026-10-03, road step 3a."
---

### What to do

- [ ] The application cache's key in its three cases (a root, two superclasses,
  sharing).
- [ ] The resolver's push of the clause-count error, of which only the pure
  function is tested.
- [ ] A direct pin of `Format::Class` and `Format::Closure` on a class object
  and a closure.
- [ ] A heap-level test of an odd 32-bit string longer than one unit.
- [ ] A closure's code id and feedback base surviving a move and a collection.
- [ ] A closure record whose captured frame names a record that is no frame.
- [ ] The assertion that the largest builtin tag packs into a non-negative
  clause, which holds only while `BuiltinClass::ALL` has fewer than 32 entries.

### Where

`interpreter/`, `heap/object.rs`, `image/decode.rs`;
`r[vm.dispatch.application-cache-key]`.

### Why

The application cache's key is an invariant `CLAUDE.md` lists
(`r[vm.dispatch.application-cache-key]`).
