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
related: [237]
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
