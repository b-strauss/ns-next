---
title: "A pattern literal signals the gap: pattern matching is not built"
kind: spec-deviation
areas: [library, compiler]
priority: P2
status: open
opened: 2026-11-24
origin: "Decided with the user on 2026-11-24 to be a topic of its own; `specification.md`, \"The second batch's deviations\", decision 6."
---

### What the specification says

§5.1.9 "Pattern Literals" (`newspeak-spec.pdf` p. 27): "*Experimental*. A
pattern literal is either a wildcard pattern, a literal pattern or a keyword
pattern. The exact meaning depends on the binding of the message `Pattern` in
the environment where the literal is evaluated." The book records the gap as
`r[semantics.gap.pattern]`.

### What ns-next does

**Pattern matching** (decided with the user on 2026-11-24 to be a topic of its
own). A pattern literal signals the gap `semantics.gap.pattern` today. The
design is open: how a variable pattern `?y` is bound in the block an application
runs, `=>`, `case:otherwise:`, the combinators, a subject's `match:` deciding
what it reveals, as Felix Geller's `NSPatternMatching.ns` in Bracha's canonical
implementation has them, weighed against Scala's extractors, Rust's `match` and
Java's record patterns; lowering a literal to §5.1.9's `Pattern` sends is part
of it. [specification.md](../design/specification.md), "The second batch's
deviations", decision 6; [frontend.md](../design/frontend.md), "What is kept but
ignored, and what a reprint drops".

### Where

- [specification.md](../design/specification.md), "The second batch's
  deviations"
- [frontend.md](../design/frontend.md), "What is kept but ignored, and what a
  reprint drops"
- `NSPatternMatching.ns`
- `r[semantics.gap.pattern]`
