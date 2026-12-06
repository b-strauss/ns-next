---
title: "A block handed on through a local loses its inlining bonus"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
---

### What is slow or unexplained

The snapshot tree weighs a callee against `METHOD_LIMIT` plus the block
argument bonus only for an argument a `MakeClosure` wrote, or a
parameter or copied value (`tree::block_registers`), while the plan
counts every register that may hold a block of the compile, through
moves. A block stored in a named temporary and then handed to `do:` --
`| add = [...] | collection do: add` -- leaves the tree recording a
callee heavier than `METHOD_LIMIT` alone (`Array`'s `do:` weighs 47
where its loop never ran) as one no plan could inline
(`CalleeFacts::Other`), so the plan never sees it and the block escapes
into the send.

### Where

`tree::block_registers`, `METHOD_LIMIT`, `CalleeFacts::Other` (`crates/ns-runtime/src/jit/optimizing/tree.rs`).
