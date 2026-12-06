---
title: "The inlining corpus's tests hang on the order symbols are interned in"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-11-25
origin: "Noted 2026-11-25."
---

### What to do

Walk the methods sorted by selector text, so that the corpus is independent of
the interning order.

### Where

`jit::optimizing::inlining_corpus`; `bodies_of`.

### Why

`jit::optimizing::inlining_corpus` pairs the sites of the JIT goldens' bodies
with callees by the order of their code ids, which follows the order `bodies_of`
walks a mixin's methods, an `IdentityMap` keyed by `Symbol` -- the order the
symbols were interned in. A resolver change that interned one more name per
implicit-receiver keyword send left the corpus the same bodies but paired
otherwise, and `an_inlined_body_assembles_for_aapcs64` found 2 eliminated blocks
where it asks for more than 5.
