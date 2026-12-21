---
title: "`Decimal` and its literal are not built"
kind: spec-deviation
areas: [library, syntax]
priority: P2
status: open
opened: 2026-11-23
origin: "Decided with the user on 2026-11-23; `specification.md`, \"The second batch's deviations\", decision 1."
related: [421]
---

### What the specification says

The book's gap `r[semantics.gap.decimal]` (Bracha §5.1.1, "Numeric Literals",
`newspeak-spec.pdf` p. 23): "An exact decimal number has no class and no literal
in ns-next yet. A `Decimal` class, reached by a protected accessor on `Object`,
and its literal -- a decimal number followed by `s` and an optional scale,
`2.50s`, `2.5s2`, `3s2`, `-0.1s`, never with a radix -- are decided and not
built: `2.5s2` is today the number `2.5` followed by the unary message `s2`."

### What ns-next does

**`Decimal` and its literal** (decided with the user on 2026-11-23). An exact
decimal is a kernel class of its own, `Decimal`, reached through a protected
accessor on `Object`, with the literal `2.50s`, `2.5s2`, `3s2`, `-0.1s` (no
radix); today `2.5s2` is `2.5` and the send `s2`. Open for the batch that builds
it: what a scale below the digits written means (`3.14159s2`). The
specification's gap `semantics.gap.decimal`;
[specification.md](../design/specification.md), "The second batch's deviations",
decision 1.

### Where

- [specification.md](../design/specification.md), "The second batch's
  deviations"
- `r[semantics.gap.decimal]`
