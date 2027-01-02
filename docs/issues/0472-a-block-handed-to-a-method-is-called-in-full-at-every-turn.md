---
title: "A block handed to a method is called in full at every turn of its loop"
kind: performance
areas: [jit]
priority: P2
status: open
opened: 2027-01-02
origin: "The user's order of 2027-01-02, on branch feature/standing-frames: a block handed on and called ten times is to cost under 10 ns; shown by a prototype, and left for after that branch by the user's decision the same day"
related: [49, 114, 465]
---

### What is slow or unexplained

The optimizer inlines a block's body at `value:` only where the compile sees
the `MakeClosure` that made it (`CandidateKind::Block` in
`crates/ns-runtime/src/jit/optimizing/plan.rs`). A block that arrives as an
argument is a full send to `Closure` each time, so a method that is too long to
be inlined and calls its block in a loop, or a `do:` many callers share, pays a
call a turn for a body of a few instructions.

The user's goal (2027-01-02): a block made, handed to such a method and called
there ten times costs under 10 ns. It costs 32.5 ns, 36.8 ns when it assigns a
variable of the method that made it.

### Measurement

The 32.5 and 36.8 ns: release builds of 2ba322854, x64, Windows, three builds,
seven rounds, `bench_passed_block`'s shape less the same method with its own
loop. Everything below is from one release build a side, five alternating
rounds of 20 iterations, the minimum, while other work ran on the machine: a
direction, no separated figure. ns for the block made, handed on and called ten
times:

| Case | 2ba322854 | prototype of step 1 |
|---|---|---|
| one block | 30.7 | 4.7 |
| one block, assigning | 34.6 | 4.9 |
| two blocks at the one site | 36.3 | 11.2 |
| two blocks, assigning | 43.0 | 17.1 to 19.1 |
| three blocks | 36.8 | 21.5 |
| eight blocks | 36.1 to 39.5 | 33.8 to 37.8 |
| eight blocks, assigning | 38.0 to 42.0 | 36.3 to 38.5 |

The receiving method is called, not inlined, in every row, and no size limit
was raised. The machine code of the method grew from 6,246 to 6,362 bytes.

Where the 30.7 ns go: making the block and passing it 1.8, the ten calls 28.6.
Of a call's 2.9 ns the send is 2.1, the guard and the reads from the closure
0.5, the body 0.25. The parts inside the send were not timed one by one. So
escape analysis alone ([issue
49](0049-the-optimizing-tier-has-no-escape-analysis-and.md)) saves at most
1.8 ns here.

What a copy of the method per block would give was emulated by copies written
by hand in Newspeak, eight blocks, one a copy:

| Eight blocks | one method, 2ba322854 | a copy a block | with a megamorphic send among the copies |
|---|---|---|---|
| a method of 24 statements, 2.6 KB a copy | 33.2 | 5.2 | 6.6 |
| the same, assigning | 37.4 | 7.0 | 8.3 |
| a method of 160 statements, 6.3 KB a copy | 36 to 39 | 17.4 | 19.0 |
| the same, assigning | 38 to 42 | 18.6 | 19.7 |

The long method's eight copies leave the first-level instruction cache: without
any block, its loop in eight copies costs 12.7 ns more than in one.

### Proposal or hypotheses

Two steps that belong together. The first alone answers the microbenchmark and
not a shared collection method, whose `do:` sees many blocks; the second
without the first inlines nothing.

1. **The body inlined at the `value:` site, guarded by the block's code id.**
   The site records which bodies it entered; the plan makes a type-case on the
   code id with up to two arms, and reads the receiver, the captured frame, the
   copied values and the vectors from the closure. Inlining alone gave 10.4 ns
   (13.2 assigning), reading and writing a vector as graph nodes 9.6 (12.0),
   and checking and reading a block that is an argument never written once,
   before the loop, 4.7 (4.9).
2. **A copy of the method per block it is handed**, the code id of the block
   argument a third part of the copy's key (`CustomizationKey`). Only for a hot
   method whose own `value:` site, on an argument never written, saw more than
   one block; at most a fixed number of copies a method and a limit on the
   bytes they take, every further block in the general copy, so that code and
   compile time grow by a constant factor a method and never by blocks times
   receivers. A caller that made the block knows the copy and calls it without
   a dispatch.

A cheaper call of a block that is not inlined serves the sites past those
limits. It does not reach the goal alone: with half the send's cost, ten calls
still take about 20 ns, by arithmetic on the parts above.

What the prototype of step 1 left open, and a build has to settle:

- A block with `^`, one that makes blocks and one that reaches a register of a
  standing frame were sent as before. An inlined handed block's home is a frame
  of another copy, named by the closure's captured frame and never by the
  scope's parent; how a return goes into an inlined scope is settled by Task 32
  of the plan of [issue
  444](0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md).
- A copy that reads the block at its entry had no way back in at a poll, nor
  from a loop already running, so that a long loop over a handed block would
  get slower. Those values have to be read again there.
- The check belongs before the loop and not at the method's entry, or a method
  often handed `nil` traps without need.
- The ids a site saw lay in the spare bits of its cache cell, and the check
  that holds a cell to its entry had to be loosened for it. They need a region
  of their own.
- The debugger has to show and step into an inlined handed block.

The prototype's programs answered as before with one to eight blocks, after a
failed guard, and with overflow, errors, `ensure:`, `^`, nested and allocating
blocks, two of them under 13 stress modes. The test suite, the goldens, the
benchmark programs, AArch64 and the compile time were not looked at.

What others do, read on 2027-01-02: HotSpot inlines at a call by the receiver
types its profile saw, one or two, else it traps or calls
(`prior-art/jdk`, `opto/doCall.cpp:259-330`); V8 by the one feedback cell of
the closure, its context read from the closure
(`prior-art/v8/src/compiler/js-call-reducer.cc:5389-5410`,
`prior-art/v8/src/maglev/maglev-graph-builder.cc:11569-11598`), and expands
`forEach` into its caller; Strongtalk inlines a block made within the compile
and gives a method with a block argument a higher limit
(`prior-art/strongtalk`, `vm/compiler/inliner.cpp:197-201, 1058-1080`). None of
them was seen to keep a copy of a method per block: their answer to many blocks
is to inline the method into its caller. Not read: what Sista and Truffle, which
decides SOMns' splitting, do.

It is designed together with the other questions of ordinary blocks, [issue
114](0114-clean-block-is-made-afresh-with-reified-frame.md) and [issue
465](0465-a-block-keeps-every-variable-of-the-vector-it-shares.md) among them.

### Where

- `crates/ns-runtime/src/jit/optimizing/plan.rs`, `CandidateKind::Block`,
  `decide_blocks`; `build.rs`, `tree.rs` and `metadata.rs` beside it
- `crates/ns-runtime/src/jit/targets.rs`, the closure stubs
- `crates/ns-runtime/src/jit/mod.rs`, `CustomizationKey`
- `benchmarks/micro/bench_passed_block.ns`
