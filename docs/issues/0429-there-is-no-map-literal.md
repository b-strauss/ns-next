---
title: "There is no map literal"
kind: enhancement
areas: [syntax, library]
priority: P3
status: open
opened: 2026-12-15
origin: "Design of NewspeakNext's syntax, issue 421, decided with the user on 2026-12-15 on the branch `feature/newspeaknext-syntax`: no map literal in NewspeakNext, the question an issue of its own."
related: [140, 421]
---

### Motivation

Neither dialect has a literal for a map: a program builds one through
the library, `(Map new) at: k put: v; yourself`. Most languages today
write one directly -- `{'a': 1}` in Python, JavaScript and Dart,
`["a": 1]` in Swift, `mapOf("a" to 1)` in Kotlin's library.

### Proposal

None is decided. NewspeakNext's syntax (issue 421) left the literal out
on 2026-12-15, because every shape considered breaks a condition of that
issue or a principle of `docs/design/README.md`:

- `[k: v]` and `{k: v}` cannot be read: `k:` lexes as a keyword, and `{`
  opens a closure.
- An arrow, `[k => v. …]` or `[k -> v]`, is made of a binary selector's
  characters, so `[a => b]` is also a tuple of one send. Telling the two
  apart refuses `=>` as an operator in NewspeakNext -- a Newspeak3 method
  `=>` could no longer be sent infix from it, against the condition that
  each dialect can use the other -- or makes `=>` a token of its own.
- The literal would be mutable: `Map` in `CollectionsFactory.ns` is, and
  no immutable map exists, while §5.1 wants literals to be value objects
  and issue 140 already counts the mutable tuple a defect.
- §5.1 leaves open whether a literal names a fixed class of the platform
  or is an implicit receiver send a program may override, and Bracha
  means to investigate the second; a map literal's meaning rests on that
  answer.

What would decide it: the literals' semantics of §5.1, an immutable map,
and a separator no binary selector can be, now that NewspeakNext has a
lexical structure of its own (issue 421).

### Prior art

- Neither the specification nor Bracha's trees (`prior-art/newspeak`,
  Eurasia, Eastasia) have a map literal or a draft of one.
- Python, JavaScript and Dart write `{k: v}`; Swift `[k: v]`; Ruby
  `{k => v}` and `{k: v}`; Smalltalk has none and builds a `Dictionary`
  with `->` associations, which ns-next's kernel does not have.

### Where

- `docs/spec/language/grammar.md`, the literals.
- `crates/ns-runtime/core-library/platform/CollectionsFactory.ns`,
  `Map`.
