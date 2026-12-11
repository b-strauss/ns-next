---
title: "The cells' and the application ids' verification is loose in two places"
kind: missing-test
areas: [jit]
priority: P2
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
related: [37]
---

### What to do

*Verification is loose in two places*: `verify_cells` accepts the miss stub's
address for any expected entry, not only for a method that may be compiled;
`verify_application_ids`'s check past the bound is vacuous; and no test pins why
`VACANT_GUARD` is all ones.

### Where

`InlineCaches::verify_cells`, `verify_application_ids`, `VACANT_GUARD`.

### Why

The verification is what finds a cell that does not follow its entry
(`r[vm.machine.cells-follow-entries]`) under the stress modes; where it accepts
too much, a breach passes it.
