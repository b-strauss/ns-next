---
title: "CD runs 20.6 times behind Java"
kind: investigation
areas: [jit]
priority: P2
status: open
opened: 2026-11-10
origin: "The three-language comparison of 2026-11-10, narrowed by the profile's findings on 2026-12-05."
related: [83, 90, 92, 468]
---

### What is slow or unexplained

**CD runs 20.6 times behind Java** (2026-11-10, narrowed 2026-12-05). In the
three-language comparison of 2026-11-10 CD made 0.4 runs a second on
ns-next, 1.1 on CPython 3.15's interpreter and 64.7 on the JVM
([execution.md](../design/execution.md), "Against Java and CPython"). The
trace's `profile` category, which counts what leaves machine code and the
interpreter's sends but not time
([developer-tool.md](../design/developer-tool.md), "The profile"), found why:
most of its sends ran interpreted, in bodies abandoned through the refused calls
of its private nested classes' accessors, its `RedBlackTree` loops real
`whileTrue:` sends since their blocks declare temporaries, and every
instantiation through the initializer leaf. The profile's findings removed those
causes (2026-12-05; [execution.md](../design/execution.md), "What the profile's
findings moved"): CD runs 8.1 times faster, 3.14 runs a second in the same
protocol, 2.9 times CPython's score of that comparison, which was not measured
again, and 20.6 times behind Java's.

### Measurement

A release build's reading, `--timed --warm-up 1000 --measure 5000`, counts 2,450
sends the interpreter makes (66.5 million cache hits alone before) and 4.2
million calls that leave machine code: 1.71 million each of the leaf stub at the
send of `Array` and of `Array new:`'s mirror method leaf, in `Som`'s
`Vector>>append:` and `growTo:` ([issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md)), and 0.4 million
each of `Float`'s `sin` and `cos` through their mirror method leaves. Since
the allocating row stubs (2026-12-07; [issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md)) the same reading
counts 15 leaf stub calls and 10,651 of `Array new:`'s mirror method leaf, each
in `Vector>>growTo:` past 253 elements, beside 0.52 million each of `sin` and
`cos`, and CD runs 6.3% faster, 304.1 ms a run against 324.3 ms
([execution.md](../design/execution.md), "What the profile's findings moved").

### Proposal or hypotheses

What the reading cannot say is where the time goes -- optimized code, baseline
code, allocation, the collector --, which a sampling profile of CD would, beside
CPython's and Java's on the same program.

### Where

- [execution.md](../design/execution.md), "Against Java and CPython"
- [execution.md](../design/execution.md), "What the profile's findings moved"
- [developer-tool.md](../design/developer-tool.md), "The profile"
- `benchmarks/are-we-fast-yet/newspeak/Som.ns`
