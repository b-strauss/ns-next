---
title: "A host's `Interpreter::instantiate` builds its factory body afresh on every call"
kind: performance
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What is slow or unexplained

`decide_instantiation` builds `factory_body` of the argument count instead of
reading the class's factory entry. It is a cold path that only a host reaches.
Past the argument limit of 255 the arity is checked first, so a wrong count
raises the arity error, as a send's does. Only a class whose factory itself
takes more than 255 parameters raises "factory too large".

### Where

`crates/ns-runtime/src/interpreter/instantiate.rs`, `decide_instantiation`;
[object-model.md](../design/object-model.md), "Instantiation".
