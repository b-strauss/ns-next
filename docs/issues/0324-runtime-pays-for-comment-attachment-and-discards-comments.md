---
title: "The runtime pays for comment attachment and discards the comments"
kind: performance
areas: [syntax, interpreter]
priority: P2
status: open
opened: 2026-10-17
origin: "Measured 2026-10-17."
related: [101]
---

### What is slow or unexplained

The attachment is linear in the source and in the comments (an `Inner` count is
two binary searches over prefix sums built once per holder; the oracle tests
check its numbers, and `the_work_grows_linearly_along_a_chain` and
`the_work_grows_linearly_with_comments_among_many_children` hold the descent and
the prepass linear). What stays is that `parse` attaches every comment and the
runtime throws them away. That is paid on every boot that compiles the shipped
source (`interpreter/kernel.rs`, `interpreter/core_library.rs` call
`ns_syntax::parse`); an optimized boot from the embedded shipped code parses
nothing ([issue 101](0101-boot-from-source-spends-3-4-ms-parsing.md)).

### Measurement

Under mimalloc, the allocator of both binaries, `parse` of `Kernel.ns`
takes 0.81-0.84 ms, and 0.51 ms with its 3,230 lines of `///` comments stripped,
so the comments cost about 0.3 ms, 38 % of the parse (each file timed
on its own over 100 rounds under mimalloc; 2026-10-17, the measuring
workstation, Windows 11, release with the alignment pin).
`ns-next-analyzer bench-parse --per-file --rounds 100 <directory>`
measures it again ([frontend.md](../design/frontend.md),
"Benchmarks").

### Proposal or hypotheses

A `parse` that skips the attachment for the runtime would recover it.

### Where

`crates/ns-syntax/src/attach.rs`; [frontend.md](../design/frontend.md),
"Comments".
