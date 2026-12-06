---
title: "`Object>>printString` answers `an Object` for every object whose class does not override it"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-10-01
origin: "Noted 2026-10-01; the refusal texts noted 2026-10-13."
---

### What happens

`Object>>printString` answers `an Object` whatever its class: the leaf (`crates/ns-runtime/src/builtins/object_class.rs`, `PrintString`) reads nothing off the receiver, where Primordial Soup's answers `'instance of '` followed by the class's name. A program that prints its own objects cannot tell them apart.

`Array` and `ByteArray` take it too, so a refusal text the kernel builds in Newspeak, with the argument's `printString`, says "got an Object" for an `Array` or a `ByteArray` (`StringBuilder>>add: (ByteArray new: 2)`, "add: requires a String, got an Object"), where a leaf's, built with `Heap::describe`, says "a ByteArray of 2".

### What should happen

A text naming the class; a `printString` of their own for `Array` and `ByteArray`, or the refusals routed through `describe`, would close the second shape.

### Where

`crates/ns-runtime/src/builtins/object_class.rs`, `PrintString`; `Kernel.ns`, `Object>>printString`; [core-library.md](../design/core-library.md), "Errors and tests".
