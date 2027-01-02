---
title: "A baseline body that makes a block is compiled twice"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-26
origin: "The user's question on `feature/standing-frames`, 2026-12-26, whether the baseline tier can do with one body as the optimizing tier does"
related: [247, 444]
---

### What is slow or unexplained

A baseline body whose `MakeClosure` runs is compiled a second time as its
reifying twin, and the activation moves into the twin there. The pair costs
the twin's code, its compile, the transfer words the zone writes afresh at
every compaction, and the rules that keep the two together
(`r[vm.machine.reify-only-in-twin]`).

One body was slower as the runtime stood on 2026-10-31. Nearly every body with
an `ifTrue:` holds a `MakeClosure`, on the path a receiver that is no Boolean
takes, so nearly every activation paid for a block it never made: the
prologue's words of a reified frame, a program counter stored before each send
and a test of the reified word at each return.

Standing frames (issue 444) take away the grounds for two of the three:

- a frame can leave its code at its return by a swapped return address
  (`leave_at_return`, planned with optimized frames that survive a
  collection), which costs only the activation it is done to;
- return addresses lie in the frames, so a program counter may be read from
  the return site instead of being stored before each send.

### Measurement

Of the one body against the twin, 2026-10-31 (one pinned release build a side,
three rounds, `--iterations 15`): `bench_recursion.ns` 0.704 ms with one
reifying body, 0.674 ms with the twin; `bench_block.ns` 2% and Richards 3%
faster with the twin, `bench_while.ns` level. With three builds a side
`bench_recursion.ns` stayed 0.7% behind `master` (issue 247), and DeltaBlue
1.9%, which the lookup's remembered answers recovered. Few twins are compiled:
DeltaBlue 15, Havlak 23.

One body over standing frames is unmeasured.

### Proposal or hypotheses

One baseline body, once optimized frames survive a collection:

- **A block made on a path that never ran**, above all an inlined
  conditional's fallback: the `MakeClosure` makes the frame's object and swaps
  the frame's return address, so that the object is ended at that return and no
  other return tests anything.
- **A block made on an ordinary path**: the detour at the return costs more
  than a test and mispredicts the return, so such a body's returns test the
  word, as an optimized copy's with a `MakeClosure` do. Which of the two a body
  takes is known when it is compiled, from where its `MakeClosure`s stand.
- **The program counter** a reified frame shows is read from its callee's
  return address, and no send stores it.
- **A frame the runtime reifies**, by a sender walk, takes the swapped return
  address too.

To be settled: whether every reader of a reified frame's program counter can
take it from the return site; what a body costs that makes its blocks on a
path the compile took for a rare one; how the cut ends an object whose
frame has a swapped return address. It pays only if `bench_recursion.ns`,
`bench_block.ns`, Richards and DeltaBlue are no slower than with the twin.

### Where

- `BodyCopy` (`crates/ns-runtime/src/jit/baseline.rs`), `transfer_to_twin`
  (`jit/closures.rs`), `compile_twin` and `entry_of_frame` (`jit/mod.rs`),
  `jit/zone.rs`
- [execution.md](../design/execution.md), "A frame reifies only in its body's
  twin", "Standing optimized frames", "What reclamation moved"
