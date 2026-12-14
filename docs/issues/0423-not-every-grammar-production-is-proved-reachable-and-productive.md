---
title: "Not every grammar production is proved reachable and productive"
kind: enhancement
areas: [syntax, tooling]
priority: P2
status: open
opened: 2026-12-14
origin: "Issue 417's first layer, the grammar, closed on the branch feature/lean-grammar on 2026-12-14 without this proof, which its proposal named; filed at the user's word"
related: [417, 424]
---

### Motivation

The formal model's grammar (`formal-model/FormalModel/Grammar/`,
[formal-model.md](../design/formal-model.md)) is proved unambiguous and
its reference parser sound and strongly complete for the declarative
relation `Derives` (`parse_sound`, `parse_complete`, `valid_unique`),
but nothing proves that every production of the book's grammar is
reachable from the start symbol and derives some text. A production
nothing reaches, or one that derives nothing, is dead text in the book
that every proof carries along and no program meets; the differential
runs would not notice it, since no program exercises it.
[Issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)'s
first layer proposed it beside the grammar's unambiguity and the
lexical structure's one segmentation; the layer closed without it,
since neither the parser's theorems nor the unambiguity rests on it.

### Proposal

For each dialect and each nonterminal of the relation, a theorem that
it is productive -- some token sequence derives it -- and, for each but
`objectLiteral`, that it is reachable -- it stands in a valid module's
tree --, stated over `Derives` and `Valid` so that a production the
book adds later fails the build until it is reachable and productive
too. `objectLiteral` is unreachable by decision 14
([formal-model.md](../design/formal-model.md), "The gaps are
refused"): no production of the book reaches Bracha §5.1.10's object
literal, and `WellFormed` refuses its node
(`WellFormed.no_object_literal`), so no valid tree holds it; the
theorem exempts it by name, and its unreachability is the theorem
`WellFormed.no_object_literal` already states. The generated programs'
cost table (`Grammar/Generate.lean`, `unreachableCost`) already
computes a least cost for every nonterminal over the PEG's table,
which is a witness of productivity for the PEG, not yet a proof for the
relation.

### Where

- `formal-model/FormalModel/Grammar/Derivation.lean`, `Conditions.lean`,
  `Generate.lean`
- [formal-model.md](../design/formal-model.md), "The grammar as a
  declarative relation"
