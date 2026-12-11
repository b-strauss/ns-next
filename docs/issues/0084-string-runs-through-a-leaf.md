---
title: "`String`'s `,` runs through a leaf"
kind: performance
areas: [jit, library]
priority: P2
status: closed
opened: 2026-12-05
closed: 2026-12-07
resolution: "Closed by the branch feature/allocating-row-stubs: the row stub `StringConcatenate` concatenates two strings of any of the four width combinations whose result holds at most 253 words inline in eden; the Splay driver's 5,631,992 calls of `string:concatenate:ifFail:` are 74, and it runs 39.4% faster (execution.md, \"What the profile's findings moved\")"
origin: "2026-12-05, the profile's readings after its findings."
related: [237, 386]
---

### What is slow or unexplained

**`String`'s `,` through a leaf** (2026-12-05). The Splay driver's 5.6 million
calls of `string:concatenate:ifFail:`, two at each of `Leaf`'s initializers, are
95% of what it does through a leaf after the profile's findings ([issue
237](0237-parsercombinators-and-splay-run-slower-than-primordial-soup.md));
DeltaBlueTon80 makes 297 an iteration.

### Proposal or hypotheses

A row stub would allocate the result in eden and copy both receivers' units,
wide or byte, as the leaf does (`builtins::text`), and go on to the leaf for any
other argument.

### Where

- `builtins::text`

### Resolution

Fixed on the branch feature/allocating-row-stubs (pull request #22,
merged as `766e7bc8`; the work in `0b9e1d1f`), as proposed. The row
stub `StringConcatenate` concatenates two strings, each of either
width, whose result holds at most 253 words. It allocates the result in
eden and copies the receiver's code points, then the argument's
(`MacroAssembler::concatenate_strings`). Any other argument or a longer
result goes on to the leaf `string:concatenate:ifFail:`
(`builtins::text`), which answers as before.

The Splay driver's 5,631,992 leaf calls an iteration fell to 74, and
Splay ran 39.4% faster, measured by the final protocol
([execution.md](../design/execution.md), "What the profile's findings
moved"). Issue 237, Splay and the parser combinators against Primordial
Soup, stays open for the rest of its gap.

### Rationale

As proposed: a row stub that does the leaf's work for the common case
and gives up to the leaf for every other, so that the leaf stays the one
place that decides `,`. The bound of 253 words is the largest result
whose header holds its count inline, the same bound as `Array new:`'s
stub on the same branch, so that the stub writes one header form and the
movers see an object of the ordinary layout. Every width combination is
taken, since the driver's strings are of either width and a stub that
took one would still send the others through the leaf.
