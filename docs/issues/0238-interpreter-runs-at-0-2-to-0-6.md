---
title: "The interpreter runs at 0.2× to 0.6× Primordial Soup's"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-11-24
origin: "The outside measurement of 2026-11-24."
related: [237]
---

### What is slow or unexplained

ns-next's interpreter runs well behind Primordial Soup's, a bytecode interpreter
in C++ with its own primitives. What makes the gap -- the send's path, the push
and return, the leaves, allocation -- is unmeasured, and matters for every body
the JIT has not compiled yet, and on Windows on ARM and macOS on x86_64, which
run interpreted.

### Measurement

The same outside measurement as [issue
237](0237-parsercombinators-and-splay-run-slower-than-primordial-soup.md)
(2026-11-24, Primordial Soup's `BenchmarkRunner` on an Apple M1 Max). With
`NS_NEXT_NO_JIT=1`, ns-next made 24.5 against psoup's 65.7 on
ClosureDefFibonacci (0.37×), 40.3 against 135 on ClosureFibonacci (0.30×), 87.8
against 261 on DeltaBlue (0.34×), 59.2 against 140 on MethodFibonacci
(0.42×), 9.5 against 28.6 on ParserCombinators (0.33×), 139 against 233 on
Richards (0.60×) and 211 against 387 on Splay (0.55×).

### Proposal or hypotheses

A profile of the interpreted runs that splits the time between the send's path,
the push and return, the leaves and allocation.

Design record: [execution.md](../design/execution.md), the new subsection
"Against Primordial Soup".
