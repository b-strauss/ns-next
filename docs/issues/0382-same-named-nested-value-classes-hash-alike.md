---
title: "Same-named nested value classes under different enclosing values hash alike"
kind: design-question
areas: [library]
priority: P3
status: open
opened: 2026-10-03
origin: "Code quality follow-ups, 2026-10-03"
---

### The question

`builtins/value.rs`: the hash of a value class object, from its mixin's
name alone (`Behavior>>hash`), collides for same-named nested classes
under different enclosing values. A collision breaks no contract.

### Options

- Keep the hash from the mixin's name alone.
- Fold in the enclosing value. It is not plainly safe: the leaf would
  unfold it and decline at any node there whose `hash` is its own -- a
  slot of a value class that declares `hash` -- and `Behavior>>hash`'s
  fallback answers the identity hash, so two equal class objects would
  hash apart. Distinguishing them needs that fallback to walk the
  unfolding as `Value>>valueHashOfSlots` does, sending each such node
  its own `hash`.

### What decides it

A design decision, the user's.

### Where

- `builtins/value.rs`
- `Kernel.ns`, `Behavior>>hash`, `Value>>valueHashOfSlots`
