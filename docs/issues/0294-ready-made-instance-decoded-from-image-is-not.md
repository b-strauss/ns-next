---
title: "A ready-made instance decoded from an image is not re-checked against §3.1.1's value conditions"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What happens

A ready-made instance decoded from an image is not re-checked against §3.1.1's value conditions (a decoded class is).

Also unchecked: a value class nothing instantiates, agreement of `=` and `hash`, and global uniqueness of identity (two equal `String`s are distinct objects). [core-library.md](../design/core-library.md), "What is still unchecked", records these three as deliberate -- a value class nothing instantiates is never refused, `=` and `hash` are expected to agree, not checked, and canonicalization was left out -- so closing this issue is the decoded instance's check alone.

### What should happen

The loader checks a decoded value instance as it checks a decoded class.

### Where

`crates/ns-runtime/src/image/`; [core-library.md](../design/core-library.md), "What is still unchecked".
