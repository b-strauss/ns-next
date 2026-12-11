---
title: "ParserCombinators and Splay run slower than Primordial Soup's interpreter"
kind: investigation
areas: [jit, interpreter]
priority: P2
status: open
opened: 2026-11-24
origin: "An outside measurement, 2026-11-24; the profile reading at `master` of 2026-12-03 and at `8642a576` after the profile's findings (2026-12-05)."
related: [84, 238]
---

### What is slow or unexplained

**ParserCombinators and Splay run slower than Primordial Soup's interpreter**
(an outside measurement, 2026-11-24). On the eleven benchmarks of Primordial
Soup's `BenchmarkRunner` on an Apple M1 Max -- a 5 s warm-up, the median of
three windows of at least a second, in runs a second -- ns-next's JIT made
ParserCombinators 10.5 against psoup's 28.6 (0.37×) and Splay 296 against 387
(0.77×), where the other five non-micro benchmarks ran 2.3× to 14× psoup's; its
JIT barely helps either over its own interpreter (9.5 and 211). Both allocate
heavily, and ParserCombinators leaves blocks by non-local returns.

### Measurement

The run predates `repeat`, unary `whileFalse` and `valueWithArguments:`: the
sources were rewritten around them, ParserCombinators with a helper that
dispatches `valueWithArguments:` by the argument count.

The trace's `profile` category counts what leaves machine code, not time
([developer-tool.md](../design/developer-tool.md), "The profile"); on a release
build, Splay's unmodified source (`prior-art/newspeak-benchmarks/Splay.ns`) run
through `bench` 1,000 times (a driver project, `SplayDriver.ns`, beside it) left
machine code most often, at `master` of 2026-12-03, for the initializer
leaf, 12.1 million calls, the step leaf, 5.6 million, `String`'s `,`, 5.6
million, `nil = x`, 4.8 million, and the `Integer` bit operations, 1.6 million.
The profile's findings (2026-12-05; [execution.md](../design/execution.md),
"What the profile's findings moved") took all of them but `,`: the same reading
at `8642a576` counts 8 initializer and 21 step leaf calls and none of the
others, and of its 5.9 million calls in all, 5.6 million are `,`'s mirror method
leaf (`string:concatenate:ifFail:`), two at each of `Leaf`'s initializers
([issue 84](0084-string-runs-through-a-leaf.md)), then 196,477 remembered-set
leaf calls and 87,997 `Float>>printString`s; the collector's share is not in it.
One pinned build a side, `bench --iterations 3` of the driver, three rounds:
medians 2.94 to 3.79 s on `master` against 1.97 to 2.37 s, each side's rounds
spreading widely. Since the allocating row stubs (2026-12-07; [issue
84](0084-string-runs-through-a-leaf.md)) the reading counts 74 calls of
`string:concatenate:ifFail:`, leaving the remembered-set leaf and
`Float>>printString` the most frequent, and three pinned builds a side, the
protocol's final measurement with a driver that instantiates `Splay` once and
sends its `bench` 1,000 times, pool 960.1 ms against 1,585.4 ms on `master`,
39.4% faster ([execution.md](../design/execution.md), "What the profile's
findings moved"). Whether that closes the gap to Primordial Soup is unmeasured:
the outside measurement has not been repeated. ParserCombinators was not
profiled.

### Proposal or hypotheses

A measurement of the unmodified sources is the first step; then a profile of
each on a release build -- the share in optimized code, baseline code, the
interpreter, the leaves, the unwinder and the collector -- says where the time
goes. The benchmarks are not in the repository: adopting them is a licensing
decision of its own.

### Where

- [developer-tool.md](../design/developer-tool.md), "The profile"
- [execution.md](../design/execution.md), "What the profile's findings moved"
- `prior-art/newspeak-benchmarks/Splay.ns`
