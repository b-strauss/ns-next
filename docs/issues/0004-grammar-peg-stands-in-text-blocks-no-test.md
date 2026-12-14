---
title: "The grammar's PEG stands in `text` blocks no test holds to the parser"
kind: specification
areas: [syntax, tooling]
priority: P3
status: closed
opened: 2026-11-23
closed: 2026-12-14
resolution: "Closed by the branch feature/lean-grammar: every grammar block of the book is printed from the formal model -- the grammar from the constructors of `Derives`, the PEG from `grammarTable` -- and every lexical block from the model's productions, each proved equal to the segmentation's relation for its rule, by `lake exe generate-grammar`, and the `lean` gate fails naming each region that differs (formal-model.md, \"The book\")"
origin: "Noted 2026-11-23, with the specification's book; decision 5 of `docs/design/specification.md`."
related: [417]
---

### What to do

**The grammar as a machine-readable block** (2026-11-23). Decision 5 of
[specification.md](../design/specification.md) has the grammar, the instruction
table and the tag table stand in blocks tests hold to the code; the lexical
structure's three tables do, but the PEG of `docs/spec/language/grammar.md`
stands in `text` blocks nothing reads, so a production and the parser can drift
apart unnoticed. What a test would check against it -- the parser's productions,
or a parser generated from it run over the corpus -- is undecided.

Taken up by [issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md)
(with the user on 2026-12-08): the grammar as a relation in Lean, proved
unambiguous, and a reference parser proved for it that `ns-syntax`'s parser
is tested against; the work that builds it closes this issue.

### Where

- [specification.md](../design/specification.md)
- `docs/spec/language/grammar.md`

### Why

A production and the parser can drift apart unnoticed.

### Resolution

Every grammar block of `docs/spec/language/grammar.md` is generated from
the formal model. Each rule with productions holds one region, between
`<!-- generated: <rule> -->` and `<!-- end generated -->` under the
rule's identifier line, of two `text` blocks: the declarative grammar,
`nonterminal → …`, the normative form, and the PEG beside it,
`nonterminal ← …` (decision 9).
`formal-model/Differential/GenerateGrammar.lean`, the executable
`generate-grammar`, prints them: the grammar from `Derives` itself, an
elaborator reading each constructor's items, dialect and premises when
the module is built, each premise written where it reads the tokens as
its predicate in `formal-model/FormalModel/Grammar/Lookaheads.lean`,
proved to hold exactly where the premise does both read declaratively,
as a condition on the tokens that follow, and evaluated as the PEG
(decision 43), a constructor or premise it cannot print failing the
build; the PEG from `grammarTable`, labels, throws, predicates and the
nesting limit's levels included; a production the dialects state
differently once for each, marked with its dialect; the named predicates
`messageBegins` and `operandBegins` defined in both blocks. Four
`#guard`s hold the generator to the model: every nonterminal under one
rule, every named predicate defined once, the constructors numbering the
PEG's alternatives in each dialect, and every constructor printed in
each dialect. The `lean` gate's step `grammar blocks`
(`xtask/src/grammar_blocks.rs`) compares the book's regions with the
printed ones and fails naming each that differs, each the book has that
the model does not print and each it lacks; `cargo xtask grammar-blocks`
writes them, both refusing a region under another rule and a code block
outside every region, read as mdBook reads the book, and `cargo xtask
spec` builds the book from the committed text without Lean. The book's
notation, `r[syntax.peg]` and `r[syntax.dialect]` were rewritten for the
two forms, `→` throughout the book a production read declaratively and
`←` one read as a PEG, the lexical chapter's productions included, and
the appendix of differences records the declarative grammar as a
departure from Bracha's PEG. The generated blocks name every
nonterminal, the number's and the object literal's among them, which no
block showed before. The lexical chapter's blocks are generated too
(decision 45): its productions are values of a type of the chapter's
notation, `CharacterExpression` in
`formal-model/FormalModel/Lexical/Productions.lean`, read as a PEG over
characters, each proved equal to the segmentation's relation for its
rule, which the lexer is proved against
(`ProductionsEquivalence.lean`), and `generate-grammar` prints one
region for each lexical rule with productions, which the same step
checks; the chapter's three tables, `reserved-words`,
`words-with-tokens` and `special-characters`, which `ns-syntax`'s tests
read and hold to the lexer and the parser, are the only blocks outside
a region, and the step refuses a table of any other name. The
metadata comment's production was restated over the comment's text,
`metadataText`, so that it says what the model decides. Built on the
branch feature/lean-grammar, batch 2 of [issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md);
[formal-model.md](../design/formal-model.md), "The book", describes the
mechanism.

### Rationale

A block that nothing reads drifts from the parser; a block printed from
the model cannot drift from the model, and the model is held to
`ns-syntax` by the differential runs and to its own PEG by the
reference parser's theorems, so the book, the model and the parser say
one thing. Reading the relation's constructors off the elaborated
inductive, rather than writing a table of them beside it, keeps a second
copy of the grammar from existing at all. The premises' predicates are
the one hand-written part, each a value whose type proves it says what
its premise says in both readings, and the generator reads both the
predicates and the two premises written through another function's
predicate off those values, so that no table pairs a premise with its
predicate by hand and an unknown premise fails the build. The
committed text keeps the book buildable without Lean, as decision 9
asks, and the gate's check keeps it current. Decided with the user on
2026-12-08 and 2026-12-09 ([formal-model.md](../design/formal-model.md),
"The book", decision 9).
