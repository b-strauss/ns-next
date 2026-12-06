---
title: "The syntax tree allocates every node and moves large nodes by value"
kind: performance
areas: [syntax]
priority: P3
status: open
opened: 2026-10-17
origin: "Measured and decided with the user on 2026-10-17"
---

### What is slow or unexplained

**Fewer allocations in the syntax tree: measured, and not worth it
yet** (decided with the user on 2026-10-17).

### Measurement

Under mimalloc a samply profile of `parse` and `parse_for_editor` over
the corpus puts the parser at 46 % (its own work 25, allocation 8,
`memcpy` 13), the attachment at 20, the lexer at 18 and dropping the
module at 15 (drop glue 10, the allocator 4). The `memcpy` is the nodes'
size: an `Expression` is 160 bytes, a `Send` 296, a `Statement` 200, a
`MethodDeclaration` 320, moved by value as they are built. A throwaway
global allocator that bumps a pointer during each parse and frees
nothing measured the corpus's `parse` at 40.6 ms against 45.0 ms when
the module is still dropped (10 % less) and at 34.3 ms when it is not
walked at all (24 % less; `Kernel.ns` 0.66 ms against 0.85 ms; 13 MB
for the largest parse; three runs, release with the alignment pin).

### Proposal or hypotheses

- **An arena of nodes without `Drop`**, as oxc's: the second figure is
  what it would approach; it puts a lifetime on every AST type through
  `ns-runtime`, `ns-tooling`, `ns-analyzer` and `ns-cli`, and makes the
  language server hold source, arena and tree together. No user notices
  0.25 ms on the largest file, so it waits for a workload where parsing
  dominates -- a language server reading large workspaces, say.
- **Smaller nodes** (rare, large parts behind a `Box`) need no lifetime
  and aim at the 13 % of `memcpy`, an estimated 5-8 %, not measured.
- **A different parsing algorithm** would not help: the fastest parsers
  (V8, Clang, swc, oxc) are hand-written recursive descent too, and the
  cost is building the tree, which any algorithm building this AST pays;
  how much the parser's speculative parses re-read on a clean source is
  not measured.

### Where

- `crates/ns-syntax` (`parse`, `parse_for_editor`, `attach.rs`)
- [frontend.md](../design/frontend.md), "AST"
