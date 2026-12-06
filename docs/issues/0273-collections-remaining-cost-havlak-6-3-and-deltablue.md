---
title: "The collections' remaining cost: Havlak +6.3% and DeltaBlue +4.7%"
kind: performance
areas: [library]
priority: P2
status: open
opened: 2026-10-10
origin: "The collections' measurement; accepted with the user on 2026-10-10."
related: [110]
---

### What is slow or unexplained

With `List`, `Map` and `Set` written here and their modification count, Havlak and DeltaBlue run slower. The remainder is the read of a private slot per element, a getter send in this VM, and the modification check after every block, which is all of DeltaBlue's loss. Accepted with the user on 2026-10-10.

### Measurement

Measured at `119b1fc1` against `master` `eed93663` (release builds, three builds by three rounds): Havlak 3,491 ms to 3,711 ms, +6.3%, and DeltaBlue 670.5 ms to 702.3 ms, +4.7%, both separated; the other fourteen within noise, -1.7% to +2.3%. Before `Map`'s probes sent `hash` and `=` inline, the tables were filled by `whileTrue:` and the data array became the removed mark, Havlak was +23.4%. Removing the per-block checks was measured at Havlak +4.0% and DeltaBlue -2.2%, and was not done, since the check is the decided semantics.

### Proposal or hypotheses

Two ways out were identified and not measured: a compiler-side direct load for a read of a private slot, in place of the getter send, and an inlined `to:do:` ([issue 110](0110-to-do-and-to-by-do-are-sent.md)). Those benchmarks now carry the SOM collection library of their own (`benchmarks/are-we-fast-yet/newspeak/Som.ns`), so measuring either way out needs a program that uses `List`, `Map` and `Set` (a microbenchmark, or the benchmarks at a commit before `Som.ns`).

### Where

`CollectionsFactory.ns`; [core-library.md](../design/core-library.md), "What is measured".
