---
title: "The reflective checks of the representation are not in goldens"
kind: missing-test
areas: [library]
priority: P3
status: open
opened: 2026-10-18
origin: "2026-10-18, after road step 5a's mirrors."
---

### What to do

**The reflective checks back in goldens** (2026-10-18): what only the
representation showed while `class` and `Object`'s class accessors are
protected -- the boundary between `Integer` and `LargeInteger`, chains of
metaclasses, the identity of class objects -- is checked from the host by
`crates/ns-runtime/tests/representation.rs`. The mirrors of road step 5a can
check it from goldens (`getClass name`, `isMeta`, a class mirror's `=`), but for
`Metaclass` refusing instantiation, which a mirror does not hand out; those
goldens are not written. [core-library.md](../design/core-library.md), "`class`
and the class accessors are protected".

### Where

- [core-library.md](../design/core-library.md), "`class` and the class accessors
  are protected"
- `crates/ns-runtime/tests/representation.rs`
