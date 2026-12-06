---
title: "The debugger metadata oracle does not check several cases"
kind: missing-test
areas: [debugger]
priority: P3
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What to do

*The oracle's gaps*: a golden that does not parse or resolve, and one whose
`build` fails, passes its `debug_metadata` trial without being held to its
recorded failure; a statement range's end, a factory's send completeness
(skipped by member), the factory of an unapplied nested declaration without a
class side, and a vector slot's index (the tables record no vector's size) are
not checked (`debugger/metadata/check.rs`).

### Where

- `debugger/metadata/check.rs`
