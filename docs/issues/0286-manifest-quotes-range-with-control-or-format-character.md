---
title: "The manifest quotes a range with a control or format character raw"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-11-19
origin: "Noted 2026-11-19."
---

### What happens

`Manifest.ns`'s `rangeDefect:` follows `VersionRange::parse`'s rules but for its
first, `check_printable`, so a range holding such a character is answered "major
`…` is not a number" with the character unescaped. Only the program's own string
reaches the message.

### What should happen

As the loader says: "holds a control character".

### Where

`crates/ns-runtime/core-library/Manifest.ns`, `rangeDefect:`; `modules.rs`,
`VersionRange::parse`, `check_printable`.
