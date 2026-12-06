---
title: "Three small code issues left by the debugger's stage 2"
kind: code-quality
areas: [debugger, compiler, syntax]
priority: P3
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What to do

*Code*: the reference lowering's send entry tells a send was emitted by the
code's length rather than by the `BodyTooLarge` check; a local initializer's
statement span includes its period, which no comment says; and the selector-span
tests sit at the end of `declaration.rs`'s tests rather than beside the
expression tests.

### Where

- `declaration.rs`
