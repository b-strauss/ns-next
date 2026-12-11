---
title: "Debug builds' reference-lowered boot compiles the shipped source instead of decoding an artifact"
kind: design-question
areas: [compiler, tooling]
priority: P3
status: open
opened: 2026-11-30
origin: "Left open by the user on 2026-11-30"
related: [131, 229]
---

### The question

**A reference-lowered shipped artifact in debug builds**, left open by the user
on 2026-11-30: a reference-lowered boot compiles the shipped source by design,
about 18 ms of a debug process's in-process boot before the round (a whole
reference-lowered run of `hello.ns` 32.5 ms of process time after it).

### Options

- **An embedded artifact compiled by the reference lowering** would save about
  300 s summed by the profile's estimate, about 2% of the group's summed time,
  but the goldens, run under both lowerings, would no longer hold a boot from
  the artifact to a boot from source, and the reference lowering would no longer
  be an oracle that compiles everything afresh.
- **The boot from source**, as built.

### What decides it

The stress runs' time against the reference lowering's role as an oracle that
compiles everything afresh; the user's decision.

### Where

- `shipped_code/mod.rs`, the documentation of where a boot takes the shipped
  modules' mixins from
- [core-library.md](../design/core-library.md), "The embedded shipped code"
