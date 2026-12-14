---
title: "NewspeakNext has no syntax of its own"
kind: design-question
areas: [syntax]
priority: P2
status: open
opened: 2026-12-11
origin: "Design discussion on the formal model's second batch, 2026-12-11 and 2026-12-12, branch feature/lean-grammar"
related: [417]
---

### The question

The language id selects the dialect (`r[syntax.language-id]`,
`r[syntax.dialect]`; decided with the user on 2026-12-11):
`Newspeak3` or none, the grammar of today, or `NewspeakNext`, whose
grammar is for now identical to Newspeak3's. A later batch gives
NewspeakNext productions of its own (`formal-model.md`, decision 33).
The question is which syntax that is.

The user's observation of 2026-12-12 frames the answer: most of the
special rules the second batch had to build come from places where
Newspeak3's syntax is ambiguous, and a syntax with delimiters that mean
one thing each would not need them. The rules and their causes, as
built on the branch `feature/lean-grammar`:

- A class header has two readings, tried in order with a commit
  (`r[syntax.class-declaration]`, decision 25): `=` separates both the
  factory's message pattern and the superclass clause, so
  `class A = p = S foo bar () ()` and `class Pair = other = Object new
  () ()` differ only past the second `=`. `ns-syntax` parses the first
  reading over the whole class body and memoizes it per position, and
  the book needs a labeled choice around it so that its error labels
  stay safe (decision 36).
- `|` and `||` are both delimiters and the characters of binary
  selectors: a `||` is split into two `|` where a `|` is expected
  (`r[syntax.vertical-bar]`), a simultaneous slot section may be
  written `| | … | |`, a selector that begins with `||` and goes on is
  joined from several tokens (`r[syntax.double-bar-selector]`), and the
  simultaneous and the sequential slot sections need a labeled choice
  and a memo of their own.
- `<` and `>` are both a type annotation's brackets and binary
  operators: a closing `>` touching what follows is split
  (`r[syntax.closing-angle]`, decision 28).
- A reserved word may stand where a name stands and is refused after
  the parse (`r[syntax.reserved-word]`, decision 4), which matters only
  because the readings above have to be chosen between.
- A keyword token ending a block type's parameter or a where clause's
  bound is read as a name and a `:` (decisions 30 and 35).

### Options

Ideas the user raised on 2026-12-11, none decided:

- Bodies and closures in braces instead of parentheses and brackets,
  which Gilad Bracha considered for Newspeak.
- `extends` (or another keyword) instead of the second `=` for the
  superclass clause, and possibly no `=` before a method's or a
  factory's body.
- Tuples and arrays written with `[]`.
- Map literals.

A goal that would decide among the shapes: no production needs to look
back over more than one token, so that every error label of the PEG is
safe without an argument and no labeled choice or memo is needed.

### What decides it

- Every NewspeakNext program stays a program of the same semantics as
  Newspeak3: only the surface changes, and one module of each dialect
  can use the other.
- The grammar is checked by the formal model like Newspeak3's
  (`formal-model.md`), so it is one the model's PEG can state, the
  model proves unambiguous, and the book generates from.
- The prior art: Bracha's writing on a brace syntax for Newspeak, and
  the syntaxes of languages whose grammar is LL(1) or close to it.
- Where a NewspeakNext form and a Newspeak3 form mean the same, the
  printer can write either from the same tree.

### Where

- `docs/spec/language/grammar.md`: `r[syntax.dialect]`, which every
  production holds in both dialects until a production says otherwise.
- `docs/design/formal-model.md`, decisions 25, 28, 33 and 36.
- `crates/ns-syntax/src/parser/`: the parser carries the dialect as one
  field and branches on it nowhere yet.
