---
title: "`Array new:` leaves machine code through two leaf calls"
kind: performance
areas: [jit, library]
priority: P2
status: closed
opened: 2026-12-05
closed: 2026-12-07
resolution: "Closed by the branch feature/allocating-row-stubs: the send of `Array` answered by its builtin class's stub (`Node::BuiltinClass` in optimized code), and `new:` of a size from 0 to 253 by the row stub `ArrayNew`, which allocates in eden, and by `Node::NewArray` in optimized code, which leaves for a full eden by an exit that is no trap and is laid only at a site that recorded no decline; one iteration's mirror method leaf and leaf stub calls fall to none and none in Storage, 99 and none at the `Vector` initializer in DeltaBlue, 508 and 15 in CD, 1,336 and 13,750 (none of them `Array`'s) in Havlak, and the programs run 66.6%, 12.9%, 6.3% and 13.4% faster (execution.md, \"What the profile's findings moved\")"
origin: "2026-12-05, the profile's readings after its findings."
related: [15, 80, 240, 241]
---

### What is slow or unexplained

**`Array new:` through two leaf calls** (2026-12-05, the profile's readings
after its findings; [execution.md](../design/execution.md), "What the profile's
findings moved"). It is now the largest count of calls leaving machine code in
the object-heavy programs: the send of the lexical name `Array` -- `Som`'s
`Vector` initializer reaches it at depth 0 (`SendLexical #Array`) -- goes
through the leaf stub (`Leaf::Act`), and the `new:` sent to the class through
its mirror method leaf (`arrayClass:new:ifFail:`), which allocates. Timed
readings (`--timed --warm-up 1000 --measure 5000`): Storage 22.2 million of
each, DeltaBlue 10.6 million, CD 1.71 million; Havlak 737,276 an iteration.

### Proposal or hypotheses

Why the send of `Array` is not served by a stub -- which target its cell
records -- was not established; the allocation wants a row stub that allocates
in eden, as a `Float` row's box is allocated
([execution.md](../design/execution.md), "Floats in machine code"), and a node
in optimized code beside the existing `MakeArray`'s allocation.

### Where

- [execution.md](../design/execution.md), "What the profile's findings moved"
- [execution.md](../design/execution.md), "Floats in machine code"
- `Leaf::Act`

### Resolution

Fixed on the branch feature/allocating-row-stubs (pull request #22,
merged as `766e7bc8`). Both leaf calls are gone from machine code:

- The send of the lexical name `Array` is a builtin class's accessor,
  which went through the leaf stub's `act`. Every builtin class now has
  a machine word (`MachineWord::BuiltinClassWord`), the accessor a stub
  of its own that loads it, and optimized code reads the same word as
  `Node::BuiltinClass` (`00d69225`).
- `new:` of a size from 0 to 253 sent to the kernel's `Array` class is
  the row stub `ArrayNew`, which allocates a nil-filled `Array` in eden
  (`MacroAssembler::allocate_nil_array`) and goes on to the row's leaf
  for every other receiver and size and for an eden without room
  (`4e94d9c5`). Optimized code expresses the row as `Node::NewArray`
  (`092c0f10`), which leaves for a full eden by an exit that is no trap
  (`3ff68bbf`), laid only at a site that recorded no decline
  (`e0bebefe`).

One iteration's mirror method leaf calls and leaf stub calls fell to
none and none in Storage, 99 and none at `Vector`'s initializer in
DeltaBlue, 508 and 15 in CD, and 1,336 and 13,750 in Havlak, none of
them `Array`'s. Storage ran 66.6%, DeltaBlue 12.9%, CD 6.3% and Havlak
13.4% faster by the final protocol ([execution.md](../design/execution.md),
"What the profile's findings moved"). The row stubs are described in
[execution.md](../design/execution.md), "Sends, returns and the exit
that materializes".

### Rationale

The allocation went where the issue's proposal put it, beside the
`Float` row's box: a row stub that allocates in eden and gives up to the
leaf for everything else, so that the leaf stays the one place that
decides an `Array new:` and the stub only does what the leaf would.

The builtin class's accessor reads a machine word, since the class
object it answers is per heap and moves: a word the movers rewrite
keeps the handle out of the code
(`r[vm.machine.code-holds-no-handle]`).

Two choices were decided with the user on 2026-12-07, after the first
readings:

- **A full eden is an exit, not a trap.** An allocating node finds eden
  full once every few scavenges however right its speculation is.
  Counted as a trap, it retired the copy: Storage's
  `buildTreeDepth:with:` trapped three times and then made its 38
  million Arrays through the row stub.
- **A decline seen at a site is feedback.** No cache entry records the
  sizes a site sends, so the node had no way to know a site that sends
  `new:` a size past 253 or another class. The cold paths now set the
  site's declined bit, and the plan sends `new:` at such a site instead
  of laying a trap that would fire at once.
