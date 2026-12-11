---
title: "A leaf call decides its send again and finds its call site by a hash lookup"
kind: performance
areas: [jit, interpreter]
priority: P2
status: open
opened: 2026-10-31
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01; extended by the row stubs, 2026-12-05"
related: [81, 83, 86, 412]
---

### What is slow or unexplained

**A leaf call costs more than the interpreter's step for the same target**: the
leaf stub's leaf decides the send again (`inline_cache::act_at`) for every
target but a slot accessor its send hit on its site's own cell directly -- a
builtin class's accessor, a slot accessor whose field lies past the stubs
`jit::stub_entry` assembles -- writing a frame for a sender machine code pushed,
and the mirror method leaf finds its send's selector and argument count by a
hash lookup of the call's return address (`JitState::call_site`).

### Measurement

Such a call costs about 3.4 ns (measured 2026-10-31, when 83 million of CD's 85
million leaf calls a run were `Float`'s); `Float`'s operations no longer make
it, run by row stubs and nodes instead ("Floats in machine code" in
[execution.md](../design/execution.md)), nor do `Integer`'s bit operations,
sizes, identities and a String's `at:` since their row stubs (2026-12-05), nor
`Array`, `Array new:` up to 253 elements and `String`'s `,` since the
allocating row stubs (2026-12-07; [issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md)). Of what still
does, one iteration's `--trace=profile` reading on a release build of
`0bbefcf8` counts most leaf stub calls (`Leaf::Act`) in DeltaBlue, 139,462 of
`Som`'s `Vector` methods reading their slots on a `Plan` (`append:`, `growTo:`,
`forEach:`), nearly all in the first iteration and as many as `master`'s --
before a decline of `Array new:` was recorded at its site they were 232,266,
the `Plan` copy of `Vector>>append:` retired at its inlined `growTo:`'s first
size past 253 ([execution.md](../design/execution.md), "What the profile's
findings moved") -- and 13,750 in Havlak, `Som`'s
`Set>>forEach:` and its neighbours on an `IdentitySet`; of the mirror method
leaf, CD's `Float` `sin` and `cos`, 24,999 each, and the Splay driver's
`Float>>printString`, 87,997 in 1,000 sends of its `bench`; and an `Array new:`
past 253 elements, CD's 508 and Havlak's 1,336 (what else leaves machine code:
[issue 86](0086-several-sends-still-leave-machine-code-after-profile.md)).

### Proposal or hypotheses

Reading the selector and argument count where the leaf can reach them without a
lookup would remove most of what remains.

### Where

- `inline_cache::act_at`, `jit::stub_entry`, `JitState::call_site`
- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes", "Floats in machine code"
