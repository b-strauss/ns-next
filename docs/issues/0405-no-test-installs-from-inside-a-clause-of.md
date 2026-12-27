---
title: "No test installs from inside a clause of a creation in progress"
kind: missing-test
areas: [interpreter, library]
priority: P2
status: open
opened: 2026-11-27
origin: "2026-11-27, the complete install (`liveness-and-reflection.md`, \"Its limits\")"
related: [186, 406, 439]
---

### What to do

**An install from inside a clause of a creation in progress**: a
superclass clause or an initializer that, while a class object is being
created, commits an install changing the declaration being created. The
complete install's tests and the check of `VERIFY_CACHES` leave it out, so
nothing holds the caches, the cells and the half-made class object to
the install's rules in that case.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install", "Its limits"
- `crates/ns-runtime/src/interpreter/install.rs`

### Why

An install is a change of the running program; one made while a
creation of the changed class runs is a valid program's, so the rules
the install keeps (`r[vm.dispatch.invalidation-after-change]`) hold
there too and want a test.
