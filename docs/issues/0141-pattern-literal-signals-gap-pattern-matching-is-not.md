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
design of pattern matching is open: how a variable pattern `?y` is bound in the
block an application runs, `=>`, `case:otherwise:`, the combinators, a
subject's `match:` deciding what it reveals, as Felix Geller's
`NSPatternMatching.ns` in Bracha's canonical implementation has them, weighed
against Scala's extractors, Rust's `match` and Java's record patterns. The
shape of a literal's lowering to §5.1.9's `Pattern` sends was noted on
2026-09-28 (below). [specification.md](../design/specification.md), "The
second batch's deviations", decision 6; [frontend.md](../design/frontend.md),
"What is kept but ignored, and what a reprint drops".

The lowering noted with the user on 2026-09-28, not built: a pattern literal
is to lower to the send §5.1.9 defines. `<_>` becomes `Pattern wildcard`,
`<l>` becomes `Pattern literal: l`, and a keyword pattern `<x: 1 y: ?z>` becomes
`Pattern keywords: kws patterns: pats`, with `kws` the list of its keyword
symbols and `pats` the list of its values -- `_`, a literal, a `?name`
variable pattern or a nested pattern, each lowered the same way. `Pattern` is
an implicit-receiver send, so whatever the environment binds it to answers: by
default `Object`'s accessor to the library's class. The note's fallback --
until a library provides one, a `doesNotUnderstand: #Pattern` instead of the
gap's error -- is superseded by decision 6 of 2026-11-24: until pattern
matching is built, an evaluated pattern literal signals the error naming the
gap, so the lowering keeps the gap's error until pattern matching exists. This
needs a pattern AST in place of today's source text, which
`parse_pattern_literal` already walks; the library side has prior art in the
corpus, `corpus/modules/NSPatternMatching.ns` (`<val: ?y> => [ y ]`). Closing
it closes the gap `r[semantics.gap.pattern]`.

### Where

- [specification.md](../design/specification.md), "The second batch's
  deviations"
- [frontend.md](../design/frontend.md), "What is kept but ignored, and what a
  reprint drops"
- `NSPatternMatching.ns`
- `r[semantics.gap.pattern]`
