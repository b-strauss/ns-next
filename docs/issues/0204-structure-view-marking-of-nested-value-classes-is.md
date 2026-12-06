---
title: "The structure view's marking of nested value classes is a one-file approximation"
kind: enhancement
areas: [analyzer]
priority: P3
status: open
opened: 2026-12-06
origin: "From `editor-support.md`, \"Structure\" and \"Planned later\"."
---

### Motivation

**Project-aware analysis for the value-class marking.** The server analyses one
file at a time. With the project file -- every module, and which root is
instantiated with which arguments -- a whole-program data-flow analysis could
follow the class objects that flow into slots and factory parameters (`Value =
platform kernel Value.`) and make the structure view's marking of nested value
classes, an approximation today
([editor-support.md](../design/editor-support.md), "Structure"), right in most
real cases; navigation needs the same analysis. It cannot be exact in general: a
superclass clause is an expression evaluated in the enclosing object and a
module can be instantiated with different arguments, so only running the
instantiation knows, and the analyzer never runs a program.

### Where

- [editor-support.md](../design/editor-support.md), "Structure"
