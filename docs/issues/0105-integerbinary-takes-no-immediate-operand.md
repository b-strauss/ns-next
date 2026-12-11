---
title: "`IntegerBinary` takes no immediate operand"
kind: performance
areas: [compiler, interpreter]
priority: P3
status: open
opened: 2026-10-02
origin: "Noted with the user on 2026-10-02."
related: [51]
---

### What is slow or unexplained

**`IntegerBinary` with an immediate operand.** `i + 1` loads the `1` into a
register before the inlined operation reads it, one more dispatch on every
iteration of a counting loop; a form that carries a small integer operand in the
slot would drop it: a compiler change and one more eight-byte form of the
compact instruction encoding (noted with the user on 2026-10-02).
[compiler.md](../design/compiler.md), "Arithmetic inlining".

### Where

- [compiler.md](../design/compiler.md), "Arithmetic inlining"
