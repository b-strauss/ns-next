---
title: "No test pins a debugger evaluation at the install's collection safepoint"
kind: missing-test
areas: [debugger, library]
priority: P2
status: open
opened: 2026-11-27
origin: "2026-11-27, the complete install."
related: [405, 406]
---

### What to do

**A debugger evaluation at the install's collection safepoint** (2026-11-27).
The Installer has a full collection served at a safepoint so that only class
objects the program reaches are evaluated; a debugger stopped there could
evaluate an expression that makes and drops a class object of the changed
declaration, which the preparation after it would then evaluate. No test pins
it. [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install", "The three rows".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install", "The three rows"
