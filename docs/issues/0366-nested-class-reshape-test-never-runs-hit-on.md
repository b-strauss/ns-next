---
title: "The nested-class reshape test never runs a hit on a stale guard"
kind: missing-test
areas: [interpreter]
priority: P2
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22, `new` as compiled code."
---

### What to do

A test that runs a nested-class hit on a stale guard.

### Where

`interpreter/inline_cache.rs`,
`a_nested_class_hit_after_the_enclosing_object_was_reshaped_takes_the_slow_path`;
`r[vm.dispatch.slot-guard-checked]`.

### Why

The reshape test never runs a hit on a stale guard, since every forward and
every edit invalidates the caches before the next send; the guard is an
invariant `CLAUDE.md` lists.
