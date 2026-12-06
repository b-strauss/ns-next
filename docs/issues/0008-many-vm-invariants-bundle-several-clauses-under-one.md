---
title: "Many VM invariants bundle several clauses under one identifier"
kind: specification
areas: [tooling]
priority: P3
status: open
opened: 2026-11-27
origin: "Noted 2026-11-27, with the VM invariants."
---

### What to do

**Many VM invariants bundle several clauses under one identifier** (2026-11-27,
with the VM invariants). A rule such as
`r[vm.heap.id-reclaimed-only-when-unnamed]` or
`r[vm.machine.safepoint-request-bits]` states several independent clauses, so a
test or a detector that names it may check one clause of it and leave the others
unchecked, while the book lists the rule as tested. Splitting each such rule
into one rule a clause, each clause with a test or a detector of its own, is
future work.

### Where

- `r[vm.heap.id-reclaimed-only-when-unnamed]`
- `r[vm.machine.safepoint-request-bits]`
