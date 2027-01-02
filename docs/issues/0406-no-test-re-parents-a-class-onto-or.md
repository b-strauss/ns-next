---
title: "No test re-parents a class onto or off a builtin with a native representation"
kind: missing-test
areas: [interpreter, library, memory]
priority: P2
status: open
opened: 2026-11-27
origin: "2026-11-27, the complete install (`liveness-and-reflection.md`, \"Its limits\")"
related: [186, 405, 430]
---

### What to do

**A re-parenting onto or off a builtin with a native representation**:
an install that changes a class's superclass clause so that it comes to
inherit from, or stops inheriting from, a builtin class whose instances
have a native format (`String`, `Array`, `ByteArray`, …). The complete
install's tests and the check of `VERIFY_CACHES` leave it out, so nothing
holds the instances' format and the commit's re-parenting in place to
each other in that case.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install", "Its limits"
- `crates/ns-runtime/src/interpreter/install.rs`,
  `crates/ns-runtime/src/interpreter/install/superclasses.rs`

### Why

A changed superclass clause is a valid edit; whether the install
refuses it or carries the instances over, a test pins which.
