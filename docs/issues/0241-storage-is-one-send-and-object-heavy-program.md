---
title: "Storage is the one send- and object-heavy program still near CPython"
kind: investigation
areas: [jit, memory]
priority: P2
status: open
opened: 2026-11-10
origin: "The comparison of 2026-11-10, narrowed by the profile's findings on 2026-12-05."
related: [83]
---

### What is slow or unexplained

**Storage is the one send- and object-heavy program still near CPython**
(2026-11-10, narrowed 2026-12-05). In the comparison of 2026-11-10 Richards
was 1.2 times, DeltaBlue 1.4 times and Storage 1.5 times faster on ns-next than
on CPython's interpreter, Havlak, Json and Sieve 1.7 times. After the profile's
findings, in the same protocol against the same CPython scores, not measured
again ([execution.md](../design/execution.md), "What the profile's findings
moved"): Richards 4.6 times, DeltaBlue 5.4 times, Havlak 4.1 times, Json 4.5
times, Sieve 5.8 times, and Storage 1.8 times.

### Measurement

Release builds' readings, `--timed --warm-up 1000 --measure 5000`: Richards
leaves machine code 37,809 times in all, 18,358 of them `Array new:` in its
setup, and of its interpreter's 17,153 sends most are the harness's stopwatch's;
DeltaBlue's 21.4 million are 10.8 million calls of the leaf stub and 10.6
million of `Array new:`'s mirror method leaf, nearly all at `Som`'s `Vector`
initializer; Storage's 44.4 million are 22.2 million of each at
`buildTreeDepth:with:`'s two `Array new:` -- the whole of what Storage does
through a leaf ([issue
83](0083-array-new-leaves-machine-code-through-two-leaf.md)). Since the
allocating row stubs (2026-12-07) Storage makes no leaf stub call and 2,893 of
`Array new:`'s mirror method leaf in such a reading, each where eden was full,
and runs 67.7% faster, 0.139 ms a run against 0.432 ms; DeltaBlue makes 17,291
of the mirror method leaf and 233,184 of the leaf stub, nearly all its `Vector`
methods' slot reads on a `Plan` in the first iteration, and runs 12.0% faster
([execution.md](../design/execution.md), "What the profile's findings moved").

### Proposal or hypotheses

What an allocation costs in machine code beside CPython's, and the collector's
share, are not measured.

### Where

- [execution.md](../design/execution.md), "What the profile's findings moved"
- [execution.md](../design/execution.md), "Against Java and CPython"
- `benchmarks/are-we-fast-yet/newspeak/Som.ns`
