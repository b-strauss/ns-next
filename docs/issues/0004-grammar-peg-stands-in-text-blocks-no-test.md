---
title: "The grammar's PEG stands in `text` blocks no test holds to the parser"
kind: specification
areas: [syntax, tooling]
priority: P3
status: open
opened: 2026-11-23
origin: "Noted 2026-11-23, with the specification's book; decision 5 of `docs/design/specification.md`."
---

### What to do

**The grammar as a machine-readable block** (2026-11-23). Decision 5 of
[specification.md](../design/specification.md) has the grammar, the instruction
table and the tag table stand in blocks tests hold to the code; the lexical
structure's three tables do, but the PEG of `docs/spec/language/grammar.md`
stands in `text` blocks nothing reads, so a production and the parser can drift
apart unnoticed. What a test would check against it -- the parser's productions,
or a parser generated from it run over the corpus -- is undecided.

### Where

- [specification.md](../design/specification.md)
- `docs/spec/language/grammar.md`

### Why

A production and the parser can drift apart unnoticed.
