---
title: "`disasm --initializer` leaves out the factory of a class that declares none"
kind: bug
areas: [analyzer]
priority: P2
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What happens

**`disasm --initializer` leaves out the factory of a class that declares none**
(noted 2026-10-22). It lists a factory entry's body only when the mixin declares
a factory (`crates/ns-analyzer/src/commands/disasm.rs`), so a class with §6's
default `new` shows no `method <Name> factory new`, though its metaclass's entry
carries the same synthesized body. [compiler.md](../design/compiler.md),
"Reading the output".

### Where

- [compiler.md](../design/compiler.md), "Reading the output"
- `crates/ns-analyzer/src/commands/disasm.rs`
