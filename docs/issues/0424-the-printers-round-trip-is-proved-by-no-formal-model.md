---
title: "The printer's round trip is proved by no formal model"
kind: enhancement
areas: [syntax, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's second item, closed on the branch feature/lean-grammar on 2026-12-14 with the reference parser built and the printer's round trip left for later, as its proposal said; filed at the user's word"
related: [417, 423]
---

### Motivation

`ns-next-analyzer fmt` rewrites sources in the formatter's layout
(`ns_syntax::print_module`, `format`;
[formatting.md](../design/formatting.md)) and relies on the printed
text meaning what the source meant: `parse (print tree) = tree` for
every tree, up to layout and the parts the printer's rules drop. Today
the formatting gate holds every `.ns` of the repository to be the
printer's fixed point, which shows it for
the programs the repository has and says nothing of the others.
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)'s
second item named the round trip as the reference parser's later step;
the reference parser, its differential tests and the abstract syntax
were built and the round trip was not.

### Proposal

The round trip stated against the model: the formal model has the
abstract syntax (`Grammar/Syntax.lean`), a derivation tree's abstract
syntax (`abstractOf`) and the composed reader `parseText`, proved to
accept exactly the valid trees (`parseText_spec`), and the generated
programs already print a tree as a text read back as exactly that tree
(`parseText_print`). A printer of the abstract syntax in the model,
proved to print a text `parseText` reads back as the same abstract
syntax up to the normal form the printer's rules make, and
`ns-syntax`'s printer held to it by a differential run -- the printed
text of every source and generated program compared with the model's
reading -- as the parser is held to the reference parser. The round
trip is not the identity: rule 8 of
[formatting.md](../design/formatting.md), "Empty parts", drops an
empty class side, so `class A = B () () : ()` prints as `class A = B
() ()`, whose `class_side` reads back absent rather than empty. The
theorem states `parseText (print tree)`'s abstract syntax equal to
`normalize tree`, a function of the model that makes every empty class
side absent and names, for each further normalization a printer's rule
makes, that rule; the differential run compares the same way.

### Where

- `crates/ns-syntax/src/printer/`
- `formal-model/FormalModel/Grammar/Abstract.lean`, `Composition.lean`,
  `GenerateProofs.lean`
- [formatting.md](../design/formatting.md),
  [formal-model.md](../design/formal-model.md)
